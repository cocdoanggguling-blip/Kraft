package com.kraftr.launcher

import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Spinner
import android.widget.Switch
import android.widget.TextView
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

class MainActivity : AppCompatActivity() {

    private enum class Tab(val label: String) {
        DASHBOARD("Play"),
        VERSIONS("Versions"),
        MODS("Mods"),
        CONTROLS("Controls"),
        SETTINGS("Settings"),
        DOWNLOADS("Logs")
    }

    private val bgExecutor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())

    private var currentTab = Tab.DASHBOARD
    private var appState: JSONObject = JSONObject()
    private var manifestVersions: List<JSONObject> = emptyList()
    private var versionFilterKind: String = "release"
    private var versionSearchQuery: String = ""
    private var selectedMcVersion: String = "1.21.4"
    private var selectedLoader: String = "vanilla"
    private var availableLoaders: List<JSONObject> = emptyList()
    private var selectedLoaderVersion: String = ""

    private var contentCategory: String = "mod"
    private var contentItems: List<JSONObject> = emptyList()

    private var busyStatus: String? = null
    private lateinit var headerSubtitle: TextView
    private lateinit var busyBanner: TextView
    private lateinit var contentContainer: FrameLayout
    private val navButtons = mutableMapOf<Tab, Button>()

    // Telemetry views on Downloads/Logs tab
    private var progressBarView: ProgressBar? = null
    private var progressTextView: TextView? = null
    private var logsTextView: TextView? = null

    private val pickContentLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri: Uri? ->
        if (uri != null) {
            importPickedDocument(uri)
        }
    }

    private val telemetryTicker = object : Runnable {
        override fun run() {
            if (currentTab == Tab.DOWNLOADS || busyStatus != null) {
                pollTelemetryAsync()
            }
            mainHandler.postDelayed(this, 350)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        installCrashLogger()

        buildRootShell()

        val bootResult = runCatching {
            val raw = KraftrNative.nativeBootstrap(filesDir.absolutePath)
            JSONObject(raw)
        }

        bootResult.onSuccess { json ->
            appState = json
            renderActiveTab()
            fetchManifestAsync()
            refreshContentAsync()
        }.onFailure { err ->
            showErrorFallback("Rust engine initialization failed: ${err.message}")
        }

        mainHandler.postDelayed(telemetryTicker, 500)
    }

    override fun onDestroy() {
        mainHandler.removeCallbacks(telemetryTicker)
        super.onDestroy()
    }

    private fun installCrashLogger() {
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { t, e ->
            runCatching {
                val logDir = File(filesDir, "kraftr/logs").apply { mkdirs() }
                File(logDir, "crash.log").writeText(e.stackTraceToString())
            }
            previous?.uncaughtException(t, e)
        }
    }

    private fun buildRootShell() {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#090D14"))
        }

        // Top Bar
        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#0C111B"))
            setPadding(dp(16), dp(14), dp(16), dp(12))
        }
        val titleRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(this).apply {
            text = "Kraftr"
            textSize = 20f
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.parseColor("#F1F5F9"))
        }
        headerSubtitle = TextView(this).apply {
            text = "Initializing..."
            textSize = 13f
            setTextColor(Color.parseColor("#94A3B8"))
            setPadding(dp(12), 0, 0, 0)
        }
        titleRow.addView(title)
        titleRow.addView(headerSubtitle)
        topBar.addView(titleRow)

        busyBanner = TextView(this).apply {
            visibility = View.GONE
            textSize = 12f
            setTextColor(Color.parseColor("#F59E0B"))
            setPadding(0, dp(6), 0, 0)
        }
        topBar.addView(busyBanner)
        root.addView(topBar)

        // Main Scrollable Content
        contentContainer = FrameLayout(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                0,
                1f
            )
        }
        root.addView(contentContainer)

        // Bottom Navigation Bar
        val navBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setBackgroundColor(Color.parseColor("#0C111B"))
            setPadding(dp(6), dp(6), dp(6), dp(8))
        }
        for (tab in Tab.entries) {
            val btn = Button(this).apply {
                text = tab.label
                isAllCaps = false
                textSize = 12f
                minHeight = dp(44)
                setPadding(dp(4), dp(8), dp(4), dp(8))
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                setOnClickListener {
                    currentTab = tab
                    renderActiveTab()
                }
            }
            navButtons[tab] = btn
            navBar.addView(btn)
        }
        root.addView(navBar)
        setContentView(root)

        // Android 15 draws apps edge-to-edge: keep buttons clear of the system bars.
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or
                    WindowInsetsCompat.Type.displayCutout() or
                    WindowInsetsCompat.Type.ime()
            )
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            WindowInsetsCompat.CONSUMED
        }
    }

    private fun updateHeaderAndNav() {
        val acc = activeAccount()
        val prof = activeProfile()
        val user = acc?.optString("username") ?: "Offline"
        val ver = prof?.optString("minecraft_version") ?: "-"
        headerSubtitle.text = "$user · MC $ver"

        if (busyStatus != null) {
            busyBanner.visibility = View.VISIBLE
            busyBanner.text = busyStatus
        } else {
            busyBanner.visibility = View.GONE
        }

        for ((tab, btn) in navButtons) {
            val active = tab == currentTab
            btn.setBackgroundColor(
                if (active) Color.parseColor("#16A34A") else Color.TRANSPARENT
            )
            btn.setTextColor(
                if (active) Color.WHITE else Color.parseColor("#94A3B8")
            )
        }
    }

    private fun renderActiveTab() {
        updateHeaderAndNav()
        contentContainer.removeAllViews()
        progressBarView = null
        progressTextView = null
        logsTextView = null

        val scroll = ScrollView(this)
        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(14), dp(16), dp(24))
        }

        when (currentTab) {
            Tab.DASHBOARD -> buildDashboard(body)
            Tab.VERSIONS -> buildVersions(body)
            Tab.MODS -> buildMods(body)
            Tab.CONTROLS -> buildControls(body)
            Tab.SETTINGS -> buildSettings(body)
            Tab.DOWNLOADS -> buildDownloadsAndLogs(body)
        }

        scroll.addView(body)
        contentContainer.addView(scroll)
    }

    // ------------------------------------------------------------------------
    // 1. Dashboard Screen
    // ------------------------------------------------------------------------
    private fun buildDashboard(root: LinearLayout) {
        val authCard = cardLayout()
        authCard.addView(sectionTitle("Offline Player"))

        val acc = activeAccount()
        if (acc != null) {
            authCard.addView(
                mutedText("${acc.optString("username")} · UUID ${acc.optString("uuid").take(8)}...")
            )
        }

        val userRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(8), 0, 0)
        }
        val userInput = EditText(this).apply {
            hint = "Username (3-16 chars)"
            setText(acc?.optString("username") ?: "Steve")
            setTextColor(Color.WHITE)
            setHintTextColor(Color.parseColor("#64748B"))
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        val loginBtn = actionButton("Set Username", "#1E293B") {
            val name = userInput.text.toString()
            runAsyncState("Updating offline account...") {
                KraftrNative.nativeLoginOffline(name)
            }
        }
        userRow.addView(userInput)
        userRow.addView(spaceW(8))
        userRow.addView(loginBtn)
        authCard.addView(userRow)

        val accountsArr = appState.optJSONObject("accounts")?.optJSONArray("accounts")
        if (accountsArr != null && accountsArr.length() > 1) {
            val switcherRow = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                setPadding(0, dp(8), 0, 0)
            }
            for (i in 0 until accountsArr.length()) {
                val a = accountsArr.optJSONObject(i) ?: continue
                val id = a.optString("id")
                val uname = a.optString("username")
                val isCurrent = id == acc?.optString("id")
                val chip = actionButton(uname, if (isCurrent) "#16A34A" else "#1E293B") {
                    runAsyncState("Switching account...") {
                        KraftrNative.nativeSelectAccount(id)
                    }
                }
                switcherRow.addView(chip)
                switcherRow.addView(spaceW(6))
            }
            authCard.addView(switcherRow)
        }
        root.addView(authCard)
        root.addView(spaceH(12))

        // Profile & Play Card
        val profCard = cardLayout()
        profCard.addView(sectionTitle("Active Minecraft Profile"))

        val profilesArr = appState.optJSONObject("profiles")?.optJSONArray("profiles")
        val currentProfile = activeProfile()
        if (profilesArr != null && profilesArr.length() > 0) {
            val names = mutableListOf<String>()
            val ids = mutableListOf<String>()
            var selIdx = 0
            for (i in 0 until profilesArr.length()) {
                val p = profilesArr.optJSONObject(i) ?: continue
                val pid = p.optString("id")
                names.add("${p.optString("name")} (${p.optString("minecraft_version")} · ${p.optString("loader")})")
                ids.add(pid)
                if (pid == currentProfile?.optString("id")) selIdx = i
            }
            val spinner = Spinner(this).apply {
                adapter = ArrayAdapter(this@MainActivity, android.R.layout.simple_spinner_dropdown_item, names)
                setSelection(selIdx, false)
                onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                    override fun onItemSelected(parent: AdapterView<*>?, view: View?, pos: Int, id: Long) {
                        val chosenId = ids[pos]
                        if (chosenId != currentProfile?.optString("id")) {
                            runAsyncState("Switching profile...") {
                                KraftrNative.nativeSelectProfile(chosenId)
                            }
                        }
                    }
                    override fun onNothingSelected(parent: AdapterView<*>?) {}
                }
            }
            profCard.addView(spinner)
        }

        if (currentProfile != null) {
            val resolved = currentProfile.optString("resolved_version_id")
            val renderer = currentProfile.optString("renderer")
            val ram = currentProfile.optInt("ram_mb", 2048)
            profCard.addView(mutedText("Version: $resolved · Renderer: $renderer · RAM: ${ram} MB"))
            profCard.addView(spaceH(12))

            val playBtn = actionButton("PLAY MINECRAFT", "#16A34A") {
                prepareAndLaunch(downloadOnly = false)
            }
            playBtn.textSize = 16f
            playBtn.minHeight = dp(52)
            profCard.addView(playBtn)
            profCard.addView(spaceH(8))

            val verifyBtn = actionButton("Verify / Download Game Files", "#1E293B") {
                prepareAndLaunch(downloadOnly = true)
            }
            profCard.addView(verifyBtn)
        } else {
            profCard.addView(mutedText("No profile selected. Create one in Versions."))
        }
        root.addView(profCard)
    }

    // ------------------------------------------------------------------------
    // 2. Versions & Loaders Screen
    // ------------------------------------------------------------------------
    private fun buildVersions(root: LinearLayout) {
        val createCard = cardLayout()
        createCard.addView(sectionTitle("Create Instance Profile"))
        createCard.addView(mutedText("Selected Minecraft: $selectedMcVersion · Loader: $selectedLoader"))

        val profileNameEt = EditText(this).apply {
            hint = "Profile name (optional)"
            setTextColor(Color.WHITE)
            setHintTextColor(Color.parseColor("#64748B"))
        }
        createCard.addView(profileNameEt)

        val loaderRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(8), 0, dp(8))
        }
        for (ldr in listOf("vanilla", "fabric", "quilt", "forge", "neoforge")) {
            val b = actionButton(
                ldr.replaceFirstChar { it.uppercase() },
                if (selectedLoader == ldr) "#16A34A" else "#1E293B"
            ) {
                selectedLoader = ldr
                availableLoaders = emptyList()
                selectedLoaderVersion = ""
                if (ldr != "vanilla") {
                    fetchLoadersAsync(ldr, selectedMcVersion)
                } else {
                    renderActiveTab()
                }
            }
            b.layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            loaderRow.addView(b)
            loaderRow.addView(spaceW(4))
        }
        createCard.addView(loaderRow)

        if (selectedLoader != "vanilla") {
            if (availableLoaders.isEmpty()) {
                createCard.addView(actionButton("Load $selectedLoader Versions", "#1E293B") {
                    fetchLoadersAsync(selectedLoader, selectedMcVersion)
                })
            } else {
                val loaderNames = availableLoaders.map {
                    val v = it.optString("version")
                    if (it.optBoolean("stable")) "$v (Stable)" else v
                }
                val lSpinner = Spinner(this).apply {
                    adapter = ArrayAdapter(this@MainActivity, android.R.layout.simple_spinner_dropdown_item, loaderNames)
                    onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
                        override fun onItemSelected(p: AdapterView<*>?, v: View?, pos: Int, id: Long) {
                            selectedLoaderVersion = availableLoaders[pos].optString("version")
                        }
                        override fun onNothingSelected(p: AdapterView<*>?) {}
                    }
                }
                createCard.addView(lSpinner)
            }
        }

        createCard.addView(spaceH(8))
        createCard.addView(actionButton("Create & Download Profile", "#16A34A") {
            val rawName = profileNameEt.text.toString().trim()
            val finalName = rawName.ifEmpty { "$selectedLoader $selectedMcVersion" }
            runAsyncState("Creating profile $finalName...") {
                KraftrNative.nativeCreateProfile(
                    finalName,
                    selectedMcVersion,
                    selectedLoader,
                    selectedLoaderVersion
                )
            }
            currentTab = Tab.DASHBOARD
        })
        root.addView(createCard)
        root.addView(spaceH(12))

        // Manifest Filter & List
        val filterCard = cardLayout()
        filterCard.addView(sectionTitle("Minecraft Java Versions"))

        val kindRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for ((k, label) in listOf(
            "release" to "Release",
            "snapshot" to "Snapshot",
            "old_beta" to "Beta",
            "old_alpha" to "Alpha"
        )) {
            val btn = actionButton(label, if (versionFilterKind == k) "#16A34A" else "#1E293B") {
                versionFilterKind = k
                renderActiveTab()
            }
            btn.layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            kindRow.addView(btn)
            kindRow.addView(spaceW(4))
        }
        filterCard.addView(kindRow)

        val searchRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(8), 0, dp(8))
        }
        val searchEt = EditText(this).apply {
            hint = "Search version (e.g. 1.20.1)"
            setText(versionSearchQuery)
            setTextColor(Color.WHITE)
            setHintTextColor(Color.parseColor("#64748B"))
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        searchRow.addView(searchEt)
        searchRow.addView(spaceW(6))
        searchRow.addView(actionButton("Filter", "#1E293B") {
            versionSearchQuery = searchEt.text.toString().trim()
            renderActiveTab()
        })
        searchRow.addView(spaceW(6))
        searchRow.addView(actionButton("Refresh", "#1E293B") {
            fetchManifestAsync()
        })
        filterCard.addView(searchRow)

        val filtered = manifestVersions.filter {
            it.optString("type") == versionFilterKind &&
                (versionSearchQuery.isEmpty() || it.optString("id").contains(versionSearchQuery, ignoreCase = true))
        }.take(40)

        if (filtered.isEmpty()) {
            filterCard.addView(mutedText("No versions loaded yet. Tap Refresh while online."))
        } else {
            for (ver in filtered) {
                val id = ver.optString("id")
                val rowBtn = actionButton(
                    if (id == selectedMcVersion) "$id  (Selected)" else id,
                    if (id == selectedMcVersion) "#16A34A" else "#111827"
                ) {
                    selectedMcVersion = id
                    if (selectedLoader != "vanilla") {
                        fetchLoadersAsync(selectedLoader, id)
                    } else {
                        renderActiveTab()
                    }
                }
                filterCard.addView(rowBtn)
                filterCard.addView(spaceH(4))
            }
        }
        root.addView(filterCard)
    }

    // ------------------------------------------------------------------------
    // 3. Mods, Resource Packs, Shaders & Modpacks Screen
    // ------------------------------------------------------------------------
    private fun buildMods(root: LinearLayout) {
        val topCard = cardLayout()
        topCard.addView(sectionTitle("Mods, Resource Packs, Shaders & .mrpack"))

        val catRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for ((cat, label) in listOf(
            "mod" to "Mods (.jar)",
            "resourcepack" to "Resource Packs",
            "shaderpack" to "Shaders"
        )) {
            val btn = actionButton(label, if (contentCategory == cat) "#16A34A" else "#1E293B") {
                contentCategory = cat
                refreshContentAsync()
            }
            btn.layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            catRow.addView(btn)
            catRow.addView(spaceW(4))
        }
        topCard.addView(catRow)
        topCard.addView(spaceH(10))

        topCard.addView(actionButton("Pick .jar / .zip / .mrpack File", "#16A34A") {
            pickContentLauncher.launch(arrayOf("*/*"))
        })
        root.addView(topCard)
        root.addView(spaceH(12))

        if (contentItems.isEmpty()) {
            val emptyCard = cardLayout()
            emptyCard.addView(mutedText("No installed items in this category yet."))
            root.addView(emptyCard)
        } else {
            for (item in contentItems) {
                val itemCard = cardLayout()
                val name = item.optString("display_name")
                val file = item.optString("file_name")
                val path = item.optString("path")
                val enabled = item.optBoolean("enabled", true)
                val kb = item.optLong("size_bytes", 0) / 1024

                itemCard.addView(sectionTitle(name))
                itemCard.addView(mutedText("$file · ${kb} KB · ${if (enabled) "Enabled" else "Disabled"}"))
                itemCard.addView(spaceH(8))

                val actions = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
                actions.addView(actionButton(if (enabled) "Disable" else "Enable", "#1E293B") {
                    bgExecutor.execute {
                        KraftrNative.nativeToggleContent(path)
                        refreshContentAsync()
                    }
                })
                actions.addView(spaceW(8))
                actions.addView(actionButton("Delete", "#DC2626") {
                    bgExecutor.execute {
                        KraftrNative.nativeDeleteContent(path)
                        refreshContentAsync()
                    }
                })
                itemCard.addView(actions)
                root.addView(itemCard)
                root.addView(spaceH(8))
            }
        }
    }

    // ------------------------------------------------------------------------
    // 4. Touch Controls Editor Screen
    // ------------------------------------------------------------------------
    private fun buildControls(root: LinearLayout) {
        val card = cardLayout()
        card.addView(sectionTitle("Customizable Touch Controls"))
        card.addView(mutedText("Drag buttons or joystick to reposition. Tap a button to adjust size & opacity."))

        val editor = TouchEditorView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                dp(230)
            )
        }
        val layoutObj = appState.optJSONObject("touch_layout") ?: JSONObject()
        editor.setLayoutJson(layoutObj)

        val inspectorBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, dp(10), 0, 0)
        }

        editor.onButtonSelected = { btn ->
            inspectorBox.removeAllViews()
            if (btn != null) {
                inspectorBox.addView(mutedText("Selected: ${btn.optString("label")}"))
                val sizeSeek = SeekBar(this).apply {
                    max = 16
                    progress = ((btn.optDouble("width", 0.09) - 0.04) * 100.0).toInt().coerceIn(0, 16)
                    setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                        override fun onProgressChanged(sb: SeekBar?, p: Int, fromUser: Boolean) {
                            val w = 0.04 + (p / 100.0)
                            btn.put("width", w)
                            btn.put("height", w)
                            editor.invalidate()
                        }
                        override fun onStartTrackingTouch(sb: SeekBar?) {}
                        override fun onStopTrackingTouch(sb: SeekBar?) {}
                    })
                }
                inspectorBox.addView(mutedText("Button Size"))
                inspectorBox.addView(sizeSeek)

                val opSeek = SeekBar(this).apply {
                    max = 80
                    progress = ((btn.optDouble("opacity", 0.75) - 0.2) * 100.0).toInt().coerceIn(0, 80)
                    setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                        override fun onProgressChanged(sb: SeekBar?, p: Int, fromUser: Boolean) {
                            btn.put("opacity", 0.2 + (p / 100.0))
                            editor.invalidate()
                        }
                        override fun onStartTrackingTouch(sb: SeekBar?) {}
                        override fun onStopTrackingTouch(sb: SeekBar?) {}
                    })
                }
                inspectorBox.addView(mutedText("Opacity"))
                inspectorBox.addView(opSeek)
            }
        }

        val toolRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(8), 0, dp(8))
        }
        toolRow.addView(actionButton("Standard", "#1E293B") {
            runAsyncState("Resetting Standard controls...") {
                KraftrNative.nativeResetTouchLayout("default")
            }
        })
        toolRow.addView(spaceW(6))
        toolRow.addView(actionButton("PvP Claw", "#1E293B") {
            runAsyncState("Loading PvP Claw preset...") {
                KraftrNative.nativeResetTouchLayout("pvp_claw")
            }
        })
        toolRow.addView(spaceW(6))
        toolRow.addView(actionButton("+ Hotbar", "#1E293B") {
            editor.addCustomHotbarButton()
        })
        toolRow.addView(spaceW(6))
        toolRow.addView(actionButton("Save", "#16A34A") {
            val payload = editor.getLayoutJson().toString()
            runAsyncState("Saving touch layout...") {
                KraftrNative.nativeSaveTouchLayout(payload)
            }
        })

        card.addView(toolRow)
        card.addView(editor)
        card.addView(inspectorBox)
        root.addView(card)
    }

    // ------------------------------------------------------------------------
    // 5. Settings & Java Runtimes Screen
    // ------------------------------------------------------------------------
    private fun buildSettings(root: LinearLayout) {
        val prof = activeProfile()
        if (prof != null) {
            val profCopy = JSONObject(prof.toString())
            val card = cardLayout()
            card.addView(sectionTitle("Profile Settings: ${profCopy.optString("name")}"))

            val ramLabel = mutedText("RAM Allocation: ${profCopy.optInt("ram_mb", 2048)} MB")
            card.addView(ramLabel)
            val ramSeek = SeekBar(this).apply {
                max = 7680
                progress = (profCopy.optInt("ram_mb", 2048) - 512).coerceIn(0, 7680)
                setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                    override fun onProgressChanged(sb: SeekBar?, p: Int, fromUser: Boolean) {
                        val mb = ((512 + p) / 128) * 128
                        profCopy.put("ram_mb", mb)
                        ramLabel.text = "RAM Allocation: $mb MB"
                    }
                    override fun onStartTrackingTouch(sb: SeekBar?) {}
                    override fun onStopTrackingTouch(sb: SeekBar?) {}
                })
            }
            card.addView(ramSeek)
            card.addView(spaceH(8))

            val resObj = profCopy.optJSONObject("resolution") ?: JSONObject()
            val scaleLabel = mutedText("Resolution Scale: ${resObj.optInt("scale_percent", 75)}%")
            card.addView(scaleLabel)
            val scaleSeek = SeekBar(this).apply {
                max = 75
                progress = (resObj.optInt("scale_percent", 75) - 25).coerceIn(0, 75)
                setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                    override fun onProgressChanged(sb: SeekBar?, p: Int, fromUser: Boolean) {
                        val pct = 25 + p
                        resObj.put("scale_percent", pct)
                        profCopy.put("resolution", resObj)
                        scaleLabel.text = "Resolution Scale: $pct%"
                    }
                    override fun onStartTrackingTouch(sb: SeekBar?) {}
                    override fun onStopTrackingTouch(sb: SeekBar?) {}
                })
            }
            card.addView(scaleSeek)
            card.addView(spaceH(8))

            card.addView(mutedText("Graphics Renderer Backend"))
            val currentRenderer = profCopy.optString("renderer", "gl4es")
            val radioGroup = RadioGroup(this)
            for ((key, label) in listOf(
                "gl4es" to "GL4ES (OpenGL ES 3.0)",
                "zink" to "Zink (Mesa Vulkan GL 4.6)",
                "virgl" to "VirGL (OpenGL 4.3)",
                "angle" to "ANGLE (Vulkan ES)"
            )) {
                val rb = RadioButton(this).apply {
                    text = label
                    setTextColor(Color.WHITE)
                    isChecked = currentRenderer == key
                    setOnClickListener { profCopy.put("renderer", key) }
                }
                radioGroup.addView(rb)
            }
            card.addView(radioGroup)
            card.addView(spaceH(8))

            card.addView(mutedText("Java Arguments"))
            val jvmArgsEt = EditText(this).apply {
                setText(profCopy.optString("java_args"))
                setTextColor(Color.WHITE)
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            }
            card.addView(jvmArgsEt)
            card.addView(spaceH(8))

            card.addView(actionButton("Save Profile Settings", "#16A34A") {
                profCopy.put("java_args", jvmArgsEt.text.toString())
                runAsyncState("Saving profile settings...") {
                    KraftrNative.nativeUpdateProfile(profCopy.toString())
                }
            })
            root.addView(card)
            root.addView(spaceH(12))
        }

        // Java Runtime Manager + Global Offline Settings
        val jreCard = cardLayout()
        jreCard.addView(sectionTitle("Java Runtimes & Global Options"))
        val installedArr = appState.optJSONArray("installed_jre") ?: JSONArray()
        val installedSet = mutableSetOf<Int>()
        for (i in 0 until installedArr.length()) {
            installedSet.add(installedArr.optInt(i))
        }

        for (major in listOf(8, 17, 21)) {
            val ready = installedSet.contains(major)
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(0, dp(4), 0, dp(4))
            }
            val tv = mutedText("Java $major (Android OpenJDK): ${if (ready) "Installed" else "Not Installed"}").apply {
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }
            row.addView(tv)
            if (!ready) {
                row.addView(actionButton("Install", "#1E293B") {
                    currentTab = Tab.DOWNLOADS
                    runAsyncState("Downloading Java $major runtime...") {
                        KraftrNative.nativeInstallJre(major)
                    }
                })
            }
            jreCard.addView(row)
        }

        val settingsObj = JSONObject((appState.optJSONObject("settings") ?: JSONObject()).toString())
        val offlineSwitch = Switch(this).apply {
            text = "Prefer Offline Mode when manifest is cached"
            setTextColor(Color.WHITE)
            isChecked = settingsObj.optBoolean("offline_mode", true)
            setOnCheckedChangeListener { _, checked ->
                settingsObj.put("offline_mode", checked)
                runAsyncState("Updating global settings...") {
                    KraftrNative.nativeUpdateSettings(settingsObj.toString())
                }
            }
        }
        jreCard.addView(spaceH(8))
        jreCard.addView(offlineSwitch)
        root.addView(jreCard)
    }

    // ------------------------------------------------------------------------
    // 6. Downloads & Logs Screen
    // ------------------------------------------------------------------------
    private fun buildDownloadsAndLogs(root: LinearLayout) {
        val progCard = cardLayout()
        progCard.addView(sectionTitle("Download Progress"))
        val pText = mutedText("Idle")
        val pBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 0
        }
        progressTextView = pText
        progressBarView = pBar
        progCard.addView(pText)
        progCard.addView(spaceH(6))
        progCard.addView(pBar)
        root.addView(progCard)
        root.addView(spaceH(12))

        val logCard = cardLayout()
        val headerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = sectionTitle("Launcher & JVM Logs").apply {
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        headerRow.addView(title)
        headerRow.addView(actionButton("Clear", "#1E293B") {
            bgExecutor.execute {
                KraftrNative.nativeClearLogs()
                pollTelemetryAsync()
            }
        })
        logCard.addView(headerRow)
        logCard.addView(spaceH(8))

        val logTv = TextView(this).apply {
            typeface = Typeface.MONOSPACE
            textSize = 11f
            setTextColor(Color.parseColor("#CBD5E1"))
            text = "Loading logs..."
        }
        logsTextView = logTv
        logCard.addView(logTv)
        root.addView(logCard)

        pollTelemetryAsync()
    }

    // ------------------------------------------------------------------------
    // Async Rust JNI Operations
    // ------------------------------------------------------------------------
    private fun runAsyncState(status: String, block: () -> String) {
        busyStatus = status
        updateHeaderAndNav()
        bgExecutor.execute {
            val raw = runCatching { block() }.getOrElse {
                JSONObject().put("ok", false).put("error", it.message).toString()
            }
            val parsed = runCatching { JSONObject(raw) }.getOrNull()
            mainHandler.post {
                busyStatus = null
                if (parsed != null && parsed.has("accounts")) {
                    appState = parsed
                }
                val err = parsed?.optString("error")?.takeIf { it.isNotEmpty() && !parsed.optBoolean("ok", true) }
                if (err != null) {
                    Toast.makeText(this, err, Toast.LENGTH_LONG).show()
                }
                renderActiveTab()
            }
        }
    }

    private fun fetchManifestAsync() {
        bgExecutor.execute {
            val raw = runCatching { KraftrNative.nativeFetchManifest() }.getOrNull() ?: return@execute
            val obj = runCatching { JSONObject(raw) }.getOrNull() ?: return@execute
            if (obj.optBoolean("ok")) {
                val arr = obj.optJSONArray("versions") ?: return@execute
                val list = mutableListOf<JSONObject>()
                for (i in 0 until arr.length()) {
                    arr.optJSONObject(i)?.let { list.add(it) }
                }
                mainHandler.post {
                    manifestVersions = list
                    if (currentTab == Tab.VERSIONS) renderActiveTab()
                }
            }
        }
    }

    private fun fetchLoadersAsync(loader: String, mcVersion: String) {
        busyStatus = "Fetching $loader versions..."
        updateHeaderAndNav()
        bgExecutor.execute {
            val raw = runCatching { KraftrNative.nativeFetchLoaders(loader, mcVersion) }.getOrNull()
            val obj = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
            val list = mutableListOf<JSONObject>()
            if (obj?.optBoolean("ok") == true) {
                val arr = obj.optJSONArray("loaders")
                if (arr != null) {
                    for (i in 0 until arr.length()) {
                        arr.optJSONObject(i)?.let { list.add(it) }
                    }
                }
            }
            mainHandler.post {
                busyStatus = null
                availableLoaders = list
                selectedLoaderVersion = list.firstOrNull()?.optString("version") ?: ""
                renderActiveTab()
            }
        }
    }

    private fun refreshContentAsync() {
        bgExecutor.execute {
            val raw = runCatching { KraftrNative.nativeListContent(contentCategory) }.getOrNull() ?: return@execute
            val obj = runCatching { JSONObject(raw) }.getOrNull() ?: return@execute
            val list = mutableListOf<JSONObject>()
            val arr = obj.optJSONArray("items")
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    arr.optJSONObject(i)?.let { list.add(it) }
                }
            }
            mainHandler.post {
                contentItems = list
                if (currentTab == Tab.MODS) renderActiveTab()
            }
        }
    }

    private fun importPickedDocument(uri: Uri) {
        val fileName = queryFileName(uri) ?: "imported_content.jar"
        busyStatus = "Importing $fileName..."
        updateHeaderAndNav()
        bgExecutor.execute {
            val cacheFile = File(cacheDir, fileName)
            runCatching {
                contentResolver.openInputStream(uri)?.use { input ->
                    cacheFile.outputStream().use { output -> input.copyTo(output) }
                }
                KraftrNative.nativeImportContent(cacheFile.absolutePath, contentCategory)
            }.onSuccess { raw ->
                val obj = runCatching { JSONObject(raw) }.getOrNull()
                mainHandler.post {
                    busyStatus = null
                    if (obj?.optBoolean("ok") == true) {
                        Toast.makeText(this, "Imported $fileName", Toast.LENGTH_SHORT).show()
                        refreshContentAsync()
                    } else {
                        Toast.makeText(this, obj?.optString("error") ?: "Import failed", Toast.LENGTH_LONG).show()
                    }
                    renderActiveTab()
                }
            }.onFailure { err ->
                mainHandler.post {
                    busyStatus = null
                    Toast.makeText(this, err.message, Toast.LENGTH_LONG).show()
                    renderActiveTab()
                }
            }
        }
    }

    private fun prepareAndLaunch(downloadOnly: Boolean) {
        busyStatus = "Preparing JRE, assets, and libraries..."
        currentTab = Tab.DOWNLOADS
        renderActiveTab()

        val dm = resources.displayMetrics
        val w = maxOf(dm.widthPixels, dm.heightPixels)
        val h = minOf(dm.widthPixels, dm.heightPixels)
        val nativeDir = applicationInfo.nativeLibraryDir

        bgExecutor.execute {
            val raw = runCatching {
                KraftrNative.nativePrepareLaunch(nativeDir, w, h, downloadOnly)
            }.getOrElse {
                JSONObject().put("ok", false).put("error", it.message).toString()
            }
            val obj = runCatching { JSONObject(raw) }.getOrNull()
            mainHandler.post {
                busyStatus = null
                if (obj?.optBoolean("ok") == true) {
                    if (downloadOnly) {
                        Toast.makeText(this, "All files verified and ready.", Toast.LENGTH_SHORT).show()
                        renderActiveTab()
                    } else {
                        val planJson = obj.optJSONObject("launch_plan")?.toString() ?: return@post
                        val layoutJson = obj.optJSONObject("touch_layout")?.toString() ?: "{}"
                        val intent = Intent(this, MinecraftGameActivity::class.java).apply {
                            putExtra(MinecraftGameActivity.EXTRA_LAUNCH_PLAN, planJson)
                            putExtra(MinecraftGameActivity.EXTRA_TOUCH_LAYOUT, layoutJson)
                        }
                        startActivity(intent)
                    }
                } else {
                    Toast.makeText(this, obj?.optString("error") ?: "Launch preparation failed", Toast.LENGTH_LONG).show()
                    renderActiveTab()
                }
            }
        }
    }

    private fun pollTelemetryAsync() {
        bgExecutor.execute {
            val raw = runCatching { KraftrNative.nativePollTelemetry() }.getOrNull() ?: return@execute
            val obj = runCatching { JSONObject(raw) }.getOrNull() ?: return@execute
            mainHandler.post {
                val prog = obj.optJSONObject("progress")
                if (prog != null) {
                    val stage = prog.optString("stage")
                    val item = prog.optString("current_item")
                    val done = prog.optInt("completed_files")
                    val total = prog.optInt("total_files")
                    val dlBytes = prog.optLong("downloaded_bytes")
                    val totBytes = prog.optLong("total_bytes")
                    val pct = when {
                        total > 0 -> (done * 100) / total
                        totBytes > 0 -> ((dlBytes * 100) / totBytes).toInt()
                        else -> 0
                    }.coerceIn(0, 100)
                    progressBarView?.progress = pct
                    progressTextView?.text = "$stage · $item ($done/$total)"
                }

                val logsArr = obj.optJSONArray("logs")
                if (logsArr != null && logsTextView != null) {
                    val sb = StringBuilder()
                    val start = maxOf(0, logsArr.length() - 120)
                    for (i in logsArr.length() - 1 downTo start) {
                        val l = logsArr.optJSONObject(i) ?: continue
                        sb.append("[")
                            .append(l.optString("tag"))
                            .append("] ")
                            .append(l.optString("message"))
                            .append("\n")
                    }
                    logsTextView?.text = if (sb.isEmpty()) "No log entries yet." else sb.toString()
                }
            }
        }
    }

    private fun queryFileName(uri: Uri): String? {
        contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (idx >= 0 && cursor.moveToFirst()) return cursor.getString(idx)
        }
        return uri.lastPathSegment
    }

    private fun activeAccount(): JSONObject? {
        val accObj = appState.optJSONObject("accounts") ?: return null
        val activeId = accObj.optString("active_account_id")
        val arr = accObj.optJSONArray("accounts") ?: return null
        for (i in 0 until arr.length()) {
            val a = arr.optJSONObject(i) ?: continue
            if (a.optString("id") == activeId) return a
        }
        return arr.optJSONObject(0)
    }

    private fun activeProfile(): JSONObject? {
        val profObj = appState.optJSONObject("profiles") ?: return null
        val activeId = profObj.optString("active_profile_id")
        val arr = profObj.optJSONArray("profiles") ?: return null
        for (i in 0 until arr.length()) {
            val p = arr.optJSONObject(i) ?: continue
            if (p.optString("id") == activeId) return p
        }
        return arr.optJSONObject(0)
    }

    private fun showErrorFallback(message: String) {
        val tv = TextView(this).apply {
            text = message
            setTextColor(Color.parseColor("#F87171"))
            setPadding(dp(20), dp(20), dp(20), dp(20))
        }
        contentContainer.removeAllViews()
        contentContainer.addView(tv)
    }

    private fun cardLayout(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(dp(16), dp(14), dp(16), dp(14))
        background = GradientDrawable().apply {
            setColor(Color.parseColor("#111827"))
            cornerRadius = dp(12).toFloat()
            setStroke(1, Color.parseColor("#1F2937"))
        }
    }

    private fun sectionTitle(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 15f
        setTypeface(null, Typeface.BOLD)
        setTextColor(Color.parseColor("#F1F5F9"))
    }

    private fun mutedText(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 12f
        setTextColor(Color.parseColor("#94A3B8"))
        setPadding(0, dp(3), 0, 0)
    }

    private fun actionButton(label: String, bgHex: String, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            textSize = 13f
            setTextColor(Color.WHITE)
            background = GradientDrawable().apply {
                setColor(Color.parseColor(bgHex))
                cornerRadius = dp(8).toFloat()
            }
            setPadding(dp(12), dp(8), dp(12), dp(8))
            minHeight = dp(42)
            setOnClickListener { onClick() }
        }

    private fun spaceH(dpVal: Int) = View(this).apply {
        layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(dpVal))
    }

    private fun spaceW(dpVal: Int) = View(this).apply {
        layoutParams = LinearLayout.LayoutParams(dp(dpVal), 1)
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
