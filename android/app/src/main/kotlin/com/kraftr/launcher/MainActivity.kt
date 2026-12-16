package com.kraftr.launcher

import android.content.Intent
import android.os.Bundle
import com.google.androidgamesdk.GameActivity

class MainActivity : GameActivity() {
    companion object {
        init {
            System.loadLibrary("kraftr_ui")
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
    }

    /**
     * Invoked from Rust (`kraftr-ui`) via JNI when the user taps PLAY MINECRAFT.
     */
    @Suppress("unused")
    fun launchMinecraftActivity(launchPlanJson: String, touchLayoutJson: String) {
        runOnUiThread {
            val intent = Intent(this, MinecraftGameActivity::class.java).apply {
                putExtra(MinecraftGameActivity.EXTRA_LAUNCH_PLAN, launchPlanJson)
                putExtra(MinecraftGameActivity.EXTRA_TOUCH_LAYOUT, touchLayoutJson)
            }
            startActivity(intent)
        }
    }
}
