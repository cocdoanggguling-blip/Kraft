package com.kraftr.launcher

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.Bundle
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.widget.FrameLayout
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import org.json.JSONObject
import java.io.File
import kotlin.concurrent.thread
import kotlin.math.hypot

class MinecraftGameActivity : AppCompatActivity(), SurfaceHolder.Callback {

    companion object {
        const val EXTRA_LAUNCH_PLAN = "kraftr.extra.LAUNCH_PLAN"
        const val EXTRA_TOUCH_LAYOUT = "kraftr.extra.TOUCH_LAYOUT"
    }

    private lateinit var gameSurface: SurfaceView
    private lateinit var overlayView: TouchControlsOverlayView
    private var launchPlanJson: String = ""
    private var targetWidth: Int = 1280
    private var targetHeight: Int = 720
    private var jvmStarted = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val previousHandler = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { t, e ->
            runCatching {
                val logDir = File(filesDir, "kraftr/logs").apply { mkdirs() }
                File(logDir, "game-crash.log").writeText(e.stackTraceToString())
            }
            previousHandler?.uncaughtException(t, e)
        }

        launchPlanJson = intent.getStringExtra(EXTRA_LAUNCH_PLAN) ?: return finish()
        val touchLayoutJson = intent.getStringExtra(EXTRA_TOUCH_LAYOUT) ?: "{}"

        val planObj = JSONObject(launchPlanJson)
        val resArr = planObj.optJSONArray("resolution")
        if (resArr != null && resArr.length() == 2) {
            targetWidth = resArr.optInt(0, 1280)
            targetHeight = resArr.optInt(1, 720)
        }

        val logPath = File(filesDir, "kraftr/logs/kraftr-latest.log").absolutePath
        JvmBridge.nativeInit(logPath)

        val root = FrameLayout(this)
        gameSurface = SurfaceView(this).apply {
            holder.addCallback(this@MinecraftGameActivity)
            holder.setFixedSize(targetWidth, targetHeight)
        }
        overlayView = TouchControlsOverlayView(this, touchLayoutJson)

        root.addView(gameSurface)
        root.addView(overlayView)
        setContentView(root)
    }

    // Immersive mode so the navigation bar does not cover the touch controls.
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus) return
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        JvmBridge.nativeSetSurface(holder.surface, targetWidth, targetHeight)
        if (!jvmStarted) {
            jvmStarted = true
            thread(name = "KraftrJVM", isDaemon = false) {
                val exitCode = JvmBridge.nativeLaunchJvm(launchPlanJson)
                runOnUiThread {
                    if (exitCode != 0) {
                        Toast.makeText(
                            this,
                            "Minecraft JVM exited with code $exitCode (check Logs tab)",
                            Toast.LENGTH_LONG
                        ).show()
                    }
                    if (!isFinishing) {
                        finish()
                    }
                }
            }
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        JvmBridge.nativeSetSurface(holder.surface, targetWidth, targetHeight)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        JvmBridge.nativeClearSurface()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        val mapped = androidKeyToGlfw(keyCode)
        if (mapped != 0) {
            JvmBridge.nativeSendKey(mapped, true)
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent?): Boolean {
        val mapped = androidKeyToGlfw(keyCode)
        if (mapped != 0) {
            JvmBridge.nativeSendKey(mapped, false)
            return true
        }
        return super.onKeyUp(keyCode, event)
    }

    private fun androidKeyToGlfw(keyCode: Int): Int = when (keyCode) {
        KeyEvent.KEYCODE_W -> 87
        KeyEvent.KEYCODE_A -> 65
        KeyEvent.KEYCODE_S -> 83
        KeyEvent.KEYCODE_D -> 68
        KeyEvent.KEYCODE_SPACE -> 32
        KeyEvent.KEYCODE_SHIFT_LEFT -> 340
        KeyEvent.KEYCODE_CTRL_LEFT -> 341
        KeyEvent.KEYCODE_E -> 69
        KeyEvent.KEYCODE_Q -> 81
        KeyEvent.KEYCODE_T -> 84
        KeyEvent.KEYCODE_ESCAPE, KeyEvent.KEYCODE_BACK -> 256
        else -> 0
    }
}

private data class RuntimeTouchButton(
    val id: String,
    val label: String,
    val x: Float,
    val y: Float,
    val w: Float,
    val h: Float,
    val opacity: Float,
    val isCircle: Boolean,
    val keycode: Int,
    val toggleable: Boolean,
    var toggled: Boolean = false
)

@SuppressLint("ViewConstructor")
private class TouchControlsOverlayView(
    context: Context,
    layoutJson: String
) : View(context) {

    private val buttons = mutableListOf<RuntimeTouchButton>()
    private var joyEnabled = true
    private var joyX = 0.14f
    private var joyY = 0.72f
    private var joyRadius = 0.13f
    private var joyDeadzone = 0.18f

    private var joyPointerId = -1
    private var joyKnobX = 0f
    private var joyKnobY = 0f
    private var cameraPointerId = -1
    private var lastCamX = 0f
    private var lastCamY = 0f
    private var virtualCursorX = 640.0
    private var virtualCursorY = 360.0
    private val pointerButtonMap = mutableMapOf<Int, RuntimeTouchButton>()
    private val wasdState = booleanArrayOf(false, false, false, false)

    private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 3f
    }
    private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.WHITE
        textAlign = Paint.Align.CENTER
        textSize = 28f
    }

    init {
        parseLayout(layoutJson)
    }

    private fun parseLayout(json: String) {
        val root = runCatching { JSONObject(json) }.getOrNull() ?: return
        root.optJSONObject("joystick")?.let { j ->
            joyEnabled = j.optBoolean("enabled", true)
            joyX = j.optDouble("x", 0.14).toFloat()
            joyY = j.optDouble("y", 0.72).toFloat()
            joyRadius = j.optDouble("radius", 0.13).toFloat()
            joyDeadzone = j.optDouble("deadzone", 0.18).toFloat()
        }
        val arr = root.optJSONArray("buttons") ?: return
        for (i in 0 until arr.length()) {
            val b = arr.optJSONObject(i) ?: continue
            buttons.add(
                RuntimeTouchButton(
                    id = b.optString("id"),
                    label = b.optString("label"),
                    x = b.optDouble("x").toFloat(),
                    y = b.optDouble("y").toFloat(),
                    w = b.optDouble("width").toFloat(),
                    h = b.optDouble("height").toFloat(),
                    opacity = b.optDouble("opacity", 0.75).toFloat(),
                    isCircle = b.optString("shape") == "circle",
                    keycode = b.optInt("keycode"),
                    toggleable = b.optBoolean("toggleable", false)
                )
            )
        }
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        if (joyEnabled) {
            val cx = joyX * w
            val cy = joyY * h
            val r = joyRadius * h
            strokePaint.color = Color.argb(170, 22, 163, 74)
            canvas.drawCircle(cx, cy, r, strokePaint)
            fillPaint.color = Color.argb(120, 22, 163, 74)
            canvas.drawCircle(cx + joyKnobX * r, cy + joyKnobY * r, r * 0.36f, fillPaint)
        }

        for (btn in buttons) {
            val cx = btn.x * w
            val cy = btn.y * h
            val bw = btn.w * h
            val bh = btn.h * h
            val alpha = (btn.opacity * 190).toInt().coerceIn(30, 230)
            fillPaint.color = if (btn.toggled) {
                Color.argb(alpha, 22, 163, 74)
            } else {
                Color.argb(alpha, 24, 32, 46)
            }
            strokePaint.color = Color.argb(180, 148, 163, 184)
            if (btn.isCircle) {
                canvas.drawCircle(cx, cy, bw * 0.5f, fillPaint)
                canvas.drawCircle(cx, cy, bw * 0.5f, strokePaint)
            } else {
                canvas.drawRoundRect(
                    cx - bw * 0.5f,
                    cy - bh * 0.5f,
                    cx + bw * 0.5f,
                    cy + bh * 0.5f,
                    14f,
                    14f,
                    fillPaint
                )
            }
            canvas.drawText(btn.label, cx, cy + 10f, textPaint)
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val w = width.toFloat().coerceAtLeast(1f)
        val h = height.toFloat().coerceAtLeast(1f)
        val idx = event.actionIndex
        val pointerId = event.getPointerId(idx)

        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val tx = event.getX(idx)
                val ty = event.getY(idx)
                val hit = buttons.firstOrNull { btn ->
                    val cx = btn.x * w
                    val cy = btn.y * h
                    val bw = btn.w * h * 0.5f
                    val bh = btn.h * h * 0.5f
                    tx in (cx - bw)..(cx + bw) && ty in (cy - bh)..(cy + bh)
                }
                if (hit != null) {
                    pointerButtonMap[pointerId] = hit
                    if (hit.toggleable) {
                        hit.toggled = !hit.toggled
                        dispatchKeyOrMouse(hit.keycode, hit.toggled)
                    } else {
                        dispatchKeyOrMouse(hit.keycode, true)
                    }
                    invalidate()
                    return true
                }

                if (joyEnabled && joyPointerId == -1) {
                    val jcx = joyX * w
                    val jcy = joyY * h
                    val jr = joyRadius * h * 1.25f
                    if (hypot((tx - jcx).toDouble(), (ty - jcy).toDouble()) <= jr) {
                        joyPointerId = pointerId
                        updateJoystick(tx, ty, w, h)
                        return true
                    }
                }

                if (cameraPointerId == -1) {
                    cameraPointerId = pointerId
                    lastCamX = tx
                    lastCamY = ty
                }
            }

            MotionEvent.ACTION_MOVE -> {
                for (p in 0 until event.pointerCount) {
                    val pid = event.getPointerId(p)
                    val px = event.getX(p)
                    val py = event.getY(p)
                    if (pid == joyPointerId) {
                        updateJoystick(px, py, w, h)
                    } else if (pid == cameraPointerId) {
                        val dx = (px - lastCamX).toDouble()
                        val dy = (py - lastCamY).toDouble()
                        lastCamX = px
                        lastCamY = py
                        virtualCursorX += dx * 1.4
                        virtualCursorY += dy * 1.4
                        JvmBridge.nativeSendCursorPos(virtualCursorX, virtualCursorY)
                    }
                }
            }

            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_CANCEL -> {
                val btn = pointerButtonMap.remove(pointerId)
                if (btn != null && !btn.toggleable) {
                    dispatchKeyOrMouse(btn.keycode, false)
                }
                if (pointerId == joyPointerId) {
                    joyPointerId = -1
                    joyKnobX = 0f
                    joyKnobY = 0f
                    updateWasd(0f, 0f)
                }
                if (pointerId == cameraPointerId) {
                    cameraPointerId = -1
                }
                invalidate()
            }
        }
        return true
    }

    private fun updateJoystick(tx: Float, ty: Float, w: Float, h: Float) {
        val r = (joyRadius * h).coerceAtLeast(1f)
        val dx = (tx - joyX * w) / r
        val dy = (ty - joyY * h) / r
        val mag = hypot(dx.toDouble(), dy.toDouble()).toFloat().coerceAtLeast(1f)
        joyKnobX = dx / mag
        joyKnobY = dy / mag
        updateWasd(joyKnobX, joyKnobY)
        invalidate()
    }

    private fun updateWasd(dx: Float, dy: Float) {
        val next = booleanArrayOf(
            dy < -joyDeadzone,
            dy > joyDeadzone,
            dx < -joyDeadzone,
            dx > joyDeadzone
        )
        val keys = intArrayOf(87, 83, 65, 68) // W, S, A, D
        for (i in 0..3) {
            if (next[i] != wasdState[i]) {
                wasdState[i] = next[i]
                JvmBridge.nativeSendKey(keys[i], next[i])
            }
        }
    }

    private fun dispatchKeyOrMouse(code: Int, pressed: Boolean) {
        when (code) {
            -1 -> JvmBridge.nativeSendMouseButton(0, pressed)
            -2 -> JvmBridge.nativeSendMouseButton(1, pressed)
            else -> JvmBridge.nativeSendKey(code, pressed)
        }
    }
}
