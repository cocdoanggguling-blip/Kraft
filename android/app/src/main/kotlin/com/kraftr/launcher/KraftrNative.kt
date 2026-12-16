package com.kraftr.launcher

object KraftrNative {
    init {
        System.loadLibrary("kraftr_jni")
    }

    external fun nativeBootstrap(dataDir: String): String

    external fun nativeLoginOffline(username: String): String

    external fun nativeSelectAccount(accountId: String): String

    external fun nativeFetchManifest(): String

    external fun nativeFetchLoaders(loader: String, mcVersion: String): String

    external fun nativeCreateProfile(
        name: String,
        mcVersion: String,
        loader: String,
        loaderVersion: String
    ): String

    external fun nativeSelectProfile(profileId: String): String

    external fun nativeDeleteProfile(profileId: String): String

    external fun nativeUpdateProfile(profileJson: String): String

    external fun nativeUpdateSettings(settingsJson: String): String

    external fun nativeListContent(category: String): String

    external fun nativeImportContent(sourcePath: String, category: String): String

    external fun nativeToggleContent(path: String): String

    external fun nativeDeleteContent(path: String): String

    external fun nativeSaveTouchLayout(layoutJson: String): String

    external fun nativeResetTouchLayout(presetId: String): String

    external fun nativeInstallJre(major: Int): String

    external fun nativePrepareLaunch(
        nativeLibDir: String,
        screenW: Int,
        screenH: Int,
        downloadOnly: Boolean
    ): String

    external fun nativePollTelemetry(): String

    external fun nativeClearLogs(): String
}
