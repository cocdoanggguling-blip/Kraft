# Kraftr — Native Rust Minecraft Java Launcher for Android

Kraftr is a PojavLauncher-inspired **Minecraft: Java Edition** launcher powered by a **Rust core engine** (`kraftr-core` + `kraftr-jni` + `kraftr-glfw`), targeting **native Android APKs** (no WebView, no Node.js runtime on device) with Android NDK, JNI JVM launching (`libjli.so` / `JLI_Launch`), OpenGL ES / Vulkan renderer backends, customizable touch controls, and automated GitHub Actions APK builds.

## Workspace Architecture

- `crates/kraftr-core` — Pure Rust launcher engine:
  - `auth.rs`: Offline username login and deterministic RFC 4122 UUID v3 (`OfflinePlayer:<username>`).
  - `versions.rs`: Mojang Piston v2 manifest parser, OS/arch rule evaluator, Maven coordinate resolver, `inheritsFrom` merger.
  - `loaders.rs`: Fabric Meta v2, Quilt Meta v3, Forge, and NeoForge profile installation.
  - `jre.rs`: Automatic Android OpenJDK 8 / 17 / 21 (`tar.xz`) downloader, extractor, and `libjli.so` / `libjvm.so` locator.
  - `downloader.rs`: Concurrent SHA-1 verified async downloader for client JARs, libraries, and Minecraft assets.
  - `content.rs`: Mods (`.jar` metadata + `.disabled` toggle), Resource Packs, Shaders, and `.mrpack` modpack installer.
  - `renderer.rs`: Renderer environment & library selection (`GL4ES`, `VirGL`, `Zink`, `ANGLE`).
  - `controls.rs`: Customizable touchscreen layout presets, drag/resize schema, and joystick-to-GLFW mapping.
  - `launch.rs`: Full JVM + game argument plan builder (`-Dorg.lwjgl.glfw.libname=.../libglfw.so`) and `options.txt` patching.
- `crates/kraftr-jni` — `cdylib` (`libkraftr_jni.so`) Android NDK JNI bridge exposing both `KraftrNative` (full launcher engine state, async downloads, profile/content/JRE management) and `JvmBridge` (`ANativeWindow` surface binding, `pipe` stdout/stderr redirection, GLFW input queue, `libjvm.so` preloading, and `JLI_Launch`).
- `crates/kraftr-glfw` — `cdylib` (`libglfw.so`) native Rust GLFW 3 C ABI shim backed by Android `libEGL.so`, `libGLESv2.so`, `ANativeWindow`, and `libkraftr_jni.so` input/surface symbols for LWJGL 3.
- `android/` — Native Android Material 3 host (`MainActivity` + `TouchEditorView` + `KraftrNative` and isolated `:game` process `MinecraftGameActivity` with `SurfaceView` + multi-touch overlay).
- `.github/workflows/android-apk.yml` — Automated CI pipeline testing `kraftr-core`, cross-compiling `kraftr-jni` and `kraftr-glfw` for `arm64-v8a`, `armeabi-v7a`, and `x86_64` with `cargo-ndk`, and assembling installable Debug + Release APKs.

## Base APK Size Note

The compiled APK (`~12-14 MB`) contains the native Rust engine (`libkraftr_jni.so` + `libglfw.so`) and Android host UI. OpenJDK 8/17/21 runtimes (40–60 MB) and Minecraft Java Edition JARs/libraries/assets are downloaded automatically on demand into app storage.

## Local Build Prerequisites

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk --locked
cargo test -p kraftr-core
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o android/app/src/main/jniLibs build --release -p kraftr-jni -p kraftr-glfw
cd android && gradle assembleDebug assembleRelease
```
