# Kraftr — Native Rust Minecraft Java Launcher for Android

Kraftr is a PojavLauncher-inspired **Minecraft: Java Edition** launcher written in **Rust**, targeting **native Android APKs** (no WebView, no Node.js runtime on device) with Android NDK, JNI JVM launching (`libjli.so` / `JLI_Launch`), OpenGL ES / Vulkan renderer backends, customizable touch controls, and automated GitHub Actions APK builds.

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
  - `launch.rs`: Full JVM + game argument plan builder and `options.txt` patching.
- `crates/kraftr-jni` — `cdylib` (`libkraftr_jni.so`) Android NDK JNI bridge for `ANativeWindow` surface binding, `pipe2` stdout/stderr redirection, GLFW input queue, and dynamic `JLI_Launch`.
- `crates/kraftr-ui` — `cdylib` (`libkraftr_ui.so`) native Rust Android UI built on `eframe` + `egui` + `android-activity` (`GameActivity`) rendered directly via OpenGL ES.
- `android/` — Android Gradle host (`MainActivity` extending `GameActivity` and isolated `:game` process `MinecraftGameActivity` with `SurfaceView` + touch overlay).
- `.github/workflows/android-apk.yml` — Automated CI pipeline building `arm64-v8a`, `armeabi-v7a`, and `x86_64` native libraries with `cargo-ndk` and assembling installable APKs.

## Local Build Prerequisites

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk --locked
cargo test -p kraftr-core
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o android/app/src/main/jniLibs build --release -p kraftr-jni -p kraftr-ui
cd android && gradle assembleDebug
```
