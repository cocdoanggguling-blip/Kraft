package com.kraftr.launcher

import android.view.Surface

object JvmBridge {
    init {
        System.loadLibrary("kraftr_jni")
    }

    external fun nativeInit(logFilePath: String)

    external fun nativeSetSurface(surface: Surface, width: Int, height: Int)

    external fun nativeClearSurface()

    external fun nativeSetEnv(key: String, value: String)

    external fun nativeSendKey(glfwKey: Int, pressed: Boolean)

    external fun nativeSendMouseButton(button: Int, pressed: Boolean)

    external fun nativeSendCursorPos(x: Double, y: Double)

    external fun nativeLaunchJvm(launchPlanJson: String): Int
}
