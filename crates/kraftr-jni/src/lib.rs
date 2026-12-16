use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jdouble, jint};
use jni::JNIEnv;
use kraftr_core::auth::AccountStore;
use kraftr_core::config::{GameProfile, GlobalSettings, ModLoaderKind, ProfileStore};
use kraftr_core::content::{
    install_local_content_file, install_mrpack_modpack, list_content, toggle_content_enabled,
    ContentCategory,
};
use kraftr_core::controls::TouchLayout;
use kraftr_core::downloader::{prepare_version_downloads, run_download_batch, DownloadProgress};
use kraftr_core::jre::{ensure_java_runtime, inspect_installed_runtime, recommended_java_major};
use kraftr_core::launch::{build_launch_plan, LaunchPlan};
use kraftr_core::loaders::{fetch_loader_versions, install_mod_loader_profile};
use kraftr_core::logger::{LogEntry, LogLevel, Logger};
use kraftr_core::versions::{fetch_version_manifest, resolve_effective_version};
use kraftr_core::LauncherPaths;
use serde::Serialize;
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CString};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct KraftrInputEvent {
    pub kind: i32, // 1 = key, 2 = mouse_btn, 3 = cursor_pos, 4 = scroll
    pub code: i32,
    pub action: i32, // 0 = release, 1 = press
    pub x: f64,
    pub y: f64,
}

static INPUT_QUEUE: OnceLock<Mutex<VecDeque<KraftrInputEvent>>> = OnceLock::new();
static ACTIVE_WINDOW: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static LAUNCHER: OnceLock<Arc<LauncherEngine>> = OnceLock::new();

struct LauncherEngine {
    paths: LauncherPaths,
    logger: Logger,
    runtime: Runtime,
    http: reqwest::Client,
    state: Mutex<LauncherState>,
    latest_progress: Mutex<Option<DownloadProgress>>,
}

struct LauncherState {
    accounts: AccountStore,
    settings: GlobalSettings,
    profiles: ProfileStore,
    touch_layout: TouchLayout,
}

#[derive(Serialize)]
struct StateSnapshot {
    ok: bool,
    error: Option<String>,
    accounts: AccountStore,
    settings: GlobalSettings,
    profiles: ProfileStore,
    touch_layout: TouchLayout,
    installed_jre: Vec<u32>,
}

#[derive(Serialize)]
struct TelemetrySnapshot {
    progress: Option<DownloadProgress>,
    logs: Vec<LogEntry>,
}

fn queue() -> &'static Mutex<VecDeque<KraftrInputEvent>> {
    INPUT_QUEUE.get_or_init(|| Mutex::new(VecDeque::with_capacity(512)))
}

fn push_event(ev: KraftrInputEvent) {
    if let Ok(mut q) = queue().lock() {
        if q.len() >= 1024 {
            q.pop_front();
        }
        q.push_back(ev);
    }
}

fn engine() -> Result<&'static Arc<LauncherEngine>, String> {
    LAUNCHER
        .get()
        .ok_or_else(|| "Kraftr Rust engine not initialized. Call nativeBootstrap first.".to_string())
}

fn to_jstring<'a>(env: &mut JNIEnv<'a>, json: String) -> JString<'a> {
    env.new_string(&json)
        .unwrap_or_else(|_| env.new_string("{\"ok\":false,\"error\":\"JNI string error\"}").unwrap())
}

fn err_json(msg: impl Into<String>) -> String {
    serde_json::json!({ "ok": false, "error": msg.into() }).to_string()
}

fn snapshot_json(eng: &LauncherEngine, error: Option<String>) -> String {
    let installed_jre = [8_u32, 17, 21]
        .into_iter()
        .filter(|&m| inspect_installed_runtime(&eng.paths, m).is_some())
        .collect();
    let guard = eng.state.lock().expect("state poisoned");
    let snap = StateSnapshot {
        ok: error.is_none(),
        error,
        accounts: guard.accounts.clone(),
        settings: guard.settings.clone(),
        profiles: guard.profiles.clone(),
        touch_layout: guard.touch_layout.clone(),
        installed_jre,
    };
    serde_json::to_string(&snap).unwrap_or_else(|e| err_json(e.to_string()))
}

fn parse_loader(s: &str) -> ModLoaderKind {
    match s.to_lowercase().as_str() {
        "fabric" => ModLoaderKind::Fabric,
        "quilt" => ModLoaderKind::Quilt,
        "forge" => ModLoaderKind::Forge,
        "neoforge" => ModLoaderKind::NeoForge,
        _ => ModLoaderKind::Vanilla,
    }
}

fn parse_category(s: &str) -> ContentCategory {
    match s.to_lowercase().as_str() {
        "resourcepack" | "resource_pack" => ContentCategory::ResourcePack,
        "shaderpack" | "shader_pack" => ContentCategory::ShaderPack,
        _ => ContentCategory::Mod,
    }
}

// ============================================================================
// C ABI Symbols for `libglfw.so` (`crates/kraftr-glfw`)
// ============================================================================

#[no_mangle]
pub extern "C" fn kraftr_poll_input_event(out: *mut KraftrInputEvent) -> c_int {
    if out.is_null() {
        return 0;
    }
    if let Ok(mut q) = queue().lock() {
        if let Some(ev) = q.pop_front() {
            unsafe {
                *out = ev;
            }
            return 1;
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn kraftr_get_native_window() -> *mut c_void {
    ACTIVE_WINDOW.load(Ordering::Acquire)
}

// ============================================================================
// `com.kraftr.launcher.KraftrNative` JNI Launcher API
// ============================================================================

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeBootstrap<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    data_dir: JString<'a>,
) -> JString<'a> {
    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("KraftrCore"),
    );

    let root_str: String = match env.get_string(&data_dir) {
        Ok(s) => s.into(),
        Err(e) => return to_jstring(&mut env, err_json(e.to_string())),
    };

    let eng = LAUNCHER.get_or_init(|| {
        let paths = LauncherPaths::new(PathBuf::from(root_str).join("kraftr"));
        let _ = paths.ensure_all();
        let logger = Logger::new(Some(paths.logs_dir().join("kraftr-latest.log")), 1200);
        logger.log(
            LogLevel::Info,
            "Launcher",
            format!("Kraftr native Rust core ready at {}", paths.root.display()),
        );

        let settings = GlobalSettings::load(&paths.settings_file()).unwrap_or_default();
        let mut accounts = AccountStore::load(&paths.accounts_file()).unwrap_or_default();
        if accounts.accounts.is_empty() {
            let _ = accounts.login_offline("Steve");
            let _ = accounts.save(&paths.accounts_file());
        }
        let profiles = ProfileStore::load_or_seed(&paths, &settings).unwrap_or_default();
        let layout_id = profiles
            .active_profile()
            .map(|p| p.touch_layout_id.clone())
            .unwrap_or_else(|| "default".to_string());
        let touch_layout = TouchLayout::load_or_default(&paths.controls_dir(), &layout_id)
            .unwrap_or_else(|_| TouchLayout::default_preset());

        let runtime = Runtime::new().expect("Failed to start Tokio runtime");
        let http = reqwest::Client::builder()
            .user_agent("KraftrLauncher/0.1.0 (Android)")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Arc::new(LauncherEngine {
            paths,
            logger,
            runtime,
            http,
            state: Mutex::new(LauncherState {
                accounts,
                settings,
                profiles,
                touch_layout,
            }),
            latest_progress: Mutex::new(None),
        })
    });

    let out = snapshot_json(eng, None);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeLoginOffline<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    username: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let uname: String = env.get_string(&username).map(Into::into).unwrap_or_default();
    let res = {
        let mut st = eng.state.lock().unwrap();
        match st.accounts.login_offline(&uname) {
            Ok(acc) => {
                let _ = st.accounts.save(&eng.paths.accounts_file());
                eng.logger.log(
                    LogLevel::Info,
                    "Auth",
                    format!("Logged in offline as {} ({})", acc.username, acc.uuid),
                );
                None
            }
            Err(e) => Some(e.to_string()),
        }
    };
    let out = snapshot_json(eng, res);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeSelectAccount<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    account_id: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let id: String = env.get_string(&account_id).map(Into::into).unwrap_or_default();
    {
        let mut st = eng.state.lock().unwrap();
        st.accounts.active_account_id = Some(id);
        let _ = st.accounts.save(&eng.paths.accounts_file());
    }
    let out = snapshot_json(eng, None);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeFetchManifest<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let res = eng
        .runtime
        .block_on(fetch_version_manifest(&eng.http, &eng.paths));
    let out = match res {
        Ok(m) => serde_json::json!({ "ok": true, "versions": m.versions }).to_string(),
        Err(e) => {
            eng.logger.log(LogLevel::Error, "Versions", e.to_string());
            err_json(e.to_string())
        }
    };
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeFetchLoaders<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    loader: JString<'a>,
    mc_version: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let l_str: String = env.get_string(&loader).map(Into::into).unwrap_or_default();
    let mc: String = env.get_string(&mc_version).map(Into::into).unwrap_or_default();
    let kind = parse_loader(&l_str);
    let res = eng
        .runtime
        .block_on(fetch_loader_versions(&eng.http, kind, &mc));
    let out = match res {
        Ok(items) => serde_json::json!({ "ok": true, "loaders": items }).to_string(),
        Err(e) => err_json(e.to_string()),
    };
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeCreateProfile<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    name: JString<'a>,
    mc_version: JString<'a>,
    loader: JString<'a>,
    loader_version: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let pname: String = env.get_string(&name).map(Into::into).unwrap_or_default();
    let mc: String = env.get_string(&mc_version).map(Into::into).unwrap_or_default();
    let l_str: String = env.get_string(&loader).map(Into::into).unwrap_or_default();
    let lv_str: String = env.get_string(&loader_version).map(Into::into).unwrap_or_default();
    let lv = if lv_str.trim().is_empty() {
        None
    } else {
        Some(lv_str)
    };
    let kind = parse_loader(&l_str);

    let err = {
        let mut st = eng.state.lock().unwrap();
        let settings_clone = st.settings.clone();
        match st
            .profiles
            .create_profile(&eng.paths, &pname, &mc, kind, lv, &settings_clone)
        {
            Ok(p) => {
                let _ = st.profiles.save(&eng.paths.profiles_file());
                eng.logger.log(
                    LogLevel::Info,
                    "Profiles",
                    format!("Created profile {} ({})", p.name, p.resolved_version_id),
                );
                None
            }
            Err(e) => Some(e.to_string()),
        }
    };
    let out = snapshot_json(eng, err);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeSelectProfile<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    profile_id: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let id: String = env.get_string(&profile_id).map(Into::into).unwrap_or_default();
    {
        let mut st = eng.state.lock().unwrap();
        st.profiles.active_profile_id = Some(id);
        let _ = st.profiles.save(&eng.paths.profiles_file());
        if let Some(p) = st.profiles.active_profile().cloned() {
            if let Ok(layout) = TouchLayout::load_or_default(&eng.paths.controls_dir(), &p.touch_layout_id) {
                st.touch_layout = layout;
            }
        }
    }
    let out = snapshot_json(eng, None);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeDeleteProfile<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    profile_id: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let id: String = env.get_string(&profile_id).map(Into::into).unwrap_or_default();
    let err = {
        let mut st = eng.state.lock().unwrap();
        match st.profiles.delete_profile(&id) {
            Ok(()) => {
                let _ = st.profiles.save(&eng.paths.profiles_file());
                None
            }
            Err(e) => Some(e.to_string()),
        }
    };
    let out = snapshot_json(eng, err);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeUpdateProfile<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    profile_json: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let raw: String = env.get_string(&profile_json).map(Into::into).unwrap_or_default();
    let err = match serde_json::from_str::<GameProfile>(&raw) {
        Ok(updated) => {
            let mut st = eng.state.lock().unwrap();
            if let Some(pos) = st.profiles.profiles.iter().position(|p| p.id == updated.id) {
                st.profiles.profiles[pos] = updated;
                let _ = st.profiles.save(&eng.paths.profiles_file());
                None
            } else {
                Some("Profile not found".to_string())
            }
        }
        Err(e) => Some(e.to_string()),
    };
    let out = snapshot_json(eng, err);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeUpdateSettings<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    settings_json: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let raw: String = env.get_string(&settings_json).map(Into::into).unwrap_or_default();
    let err = match serde_json::from_str::<GlobalSettings>(&raw) {
        Ok(s) => {
            let mut st = eng.state.lock().unwrap();
            st.settings = s;
            let _ = st.settings.save(&eng.paths.settings_file());
            None
        }
        Err(e) => Some(e.to_string()),
    };
    let out = snapshot_json(eng, err);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeListContent<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    category: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let cat_str: String = env.get_string(&category).map(Into::into).unwrap_or_default();
    let cat = parse_category(&cat_str);
    let game_dir = {
        let st = eng.state.lock().unwrap();
        st.profiles
            .active_profile()
            .map(|p| PathBuf::from(&p.game_dir))
    };
    let out = match game_dir {
        Some(dir) => match list_content(&dir, cat) {
            Ok(items) => serde_json::json!({ "ok": true, "items": items }).to_string(),
            Err(e) => err_json(e.to_string()),
        },
        None => serde_json::json!({ "ok": true, "items": [] }).to_string(),
    };
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeImportContent<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    source_path: JString<'a>,
    category: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let src_str: String = env.get_string(&source_path).map(Into::into).unwrap_or_default();
    let cat_str: String = env.get_string(&category).map(Into::into).unwrap_or_default();
    let src = PathBuf::from(src_str.trim());
    let cat = parse_category(&cat_str);

    let (game_dir, concurrency) = {
        let st = eng.state.lock().unwrap();
        (
            st.profiles.active_profile().map(|p| PathBuf::from(&p.game_dir)),
            st.settings.max_concurrent_downloads,
        )
    };
    let Some(gd) = game_dir else {
        return to_jstring(&mut env, err_json("No active profile selected."));
    };

    let out = if src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("mrpack"))
        .unwrap_or(false)
    {
        let (ptx, mut prx) = mpsc::unbounded_channel();
        let eng_ref = Arc::clone(eng);
        let forward = eng.runtime.spawn(async move {
            while let Some(p) = prx.recv().await {
                if let Ok(mut lp) = eng_ref.latest_progress.lock() {
                    *lp = Some(p);
                }
            }
        });
        let res = eng.runtime.block_on(install_mrpack_modpack(
            &eng.http,
            &src,
            &gd,
            concurrency,
            &eng.logger,
            Some(ptx),
        ));
        forward.abort();
        match res {
            Ok(idx) => serde_json::json!({ "ok": true, "installed": idx.name }).to_string(),
            Err(e) => err_json(e.to_string()),
        }
    } else {
        match install_local_content_file(&src, &gd, cat) {
            Ok(dest) => serde_json::json!({ "ok": true, "installed": dest }).to_string(),
            Err(e) => err_json(e.to_string()),
        }
    };
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeToggleContent<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    path: JString<'a>,
) -> JString<'a> {
    let p_str: String = env.get_string(&path).map(Into::into).unwrap_or_default();
    let out = match toggle_content_enabled(&PathBuf::from(p_str)) {
        Ok(dest) => serde_json::json!({ "ok": true, "path": dest }).to_string(),
        Err(e) => err_json(e.to_string()),
    };
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeDeleteContent<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    path: JString<'a>,
) -> JString<'a> {
    let p_str: String = env.get_string(&path).map(Into::into).unwrap_or_default();
    let out = match std::fs::remove_file(PathBuf::from(p_str)) {
        Ok(()) => serde_json::json!({ "ok": true }).to_string(),
        Err(e) => err_json(e.to_string()),
    };
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeSaveTouchLayout<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    layout_json: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let raw: String = env.get_string(&layout_json).map(Into::into).unwrap_or_default();
    let err = match serde_json::from_str::<TouchLayout>(&raw) {
        Ok(layout) => {
            let mut st = eng.state.lock().unwrap();
            let _ = layout.save(&eng.paths.controls_dir());
            if let Some(p) = st.profiles.active_profile_mut() {
                p.touch_layout_id = layout.id.clone();
                let _ = st.profiles.save(&eng.paths.profiles_file());
            }
            st.touch_layout = layout;
            None
        }
        Err(e) => Some(e.to_string()),
    };
    let out = snapshot_json(eng, err);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeResetTouchLayout<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    preset_id: JString<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let pid: String = env.get_string(&preset_id).map(Into::into).unwrap_or_default();
    {
        let mut st = eng.state.lock().unwrap();
        let layout = if pid == "pvp_claw" {
            TouchLayout::pvp_claw_preset()
        } else {
            TouchLayout::default_preset()
        };
        let _ = layout.save(&eng.paths.controls_dir());
        if let Some(p) = st.profiles.active_profile_mut() {
            p.touch_layout_id = layout.id.clone();
            let _ = st.profiles.save(&eng.paths.profiles_file());
        }
        st.touch_layout = layout;
    }
    let out = snapshot_json(eng, None);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeInstallJre<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    major: jint,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let m = major as u32;
    let res = eng
        .runtime
        .block_on(ensure_java_runtime(&eng.http, &eng.paths, m, &eng.logger, |done, total, label| {
            if let Ok(mut lp) = eng.latest_progress.lock() {
                *lp = Some(DownloadProgress {
                    stage: format!("Java {m} Runtime"),
                    current_item: label.to_string(),
                    completed_files: if total == Some(done) { 1 } else { 0 },
                    total_files: 1,
                    downloaded_bytes: done,
                    total_bytes: total.unwrap_or(done),
                    error: None,
                });
            }
        }));
    let err = res.err().map(|e| e.to_string());
    let out = snapshot_json(eng, err);
    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativePrepareLaunch<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    native_lib_dir: JString<'a>,
    screen_w: jint,
    screen_h: jint,
    download_only: jboolean,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let nlib_str: String = env
        .get_string(&native_lib_dir)
        .map(Into::into)
        .unwrap_or_default();

    let (profile, account, settings, touch_layout) = {
        let st = eng.state.lock().unwrap();
        let Some(p) = st.profiles.active_profile().cloned() else {
            return to_jstring(&mut env, err_json("No active profile selected."));
        };
        let Some(a) = st.accounts.active_account().cloned() else {
            return to_jstring(&mut env, err_json("Login with an offline username first."));
        };
        (p, a, st.settings.clone(), st.touch_layout.clone())
    };

    let (ptx, mut prx) = mpsc::unbounded_channel();
    let eng_ref = Arc::clone(eng);
    let forward = eng.runtime.spawn(async move {
        while let Some(p) = prx.recv().await {
            if let Ok(mut lp) = eng_ref.latest_progress.lock() {
                *lp = Some(p);
            }
        }
    });

    let prepare_res = eng.runtime.block_on(async {
        let manifest = if settings.offline_mode {
            fetch_version_manifest(&eng.http, &eng.paths).await.ok()
        } else {
            Some(fetch_version_manifest(&eng.http, &eng.paths).await?)
        };

        let resolved_id = if let Some(lv) = &profile.loader_version {
            let json_file = eng
                .paths
                .version_dir(&profile.resolved_version_id)
                .join(format!("{}.json", profile.resolved_version_id));
            if json_file.exists() {
                profile.resolved_version_id.clone()
            } else {
                install_mod_loader_profile(
                    &eng.http,
                    &eng.paths,
                    profile.loader,
                    &profile.minecraft_version,
                    lv,
                )
                .await?
            }
        } else {
            profile.minecraft_version.clone()
        };

        let effective = resolve_effective_version(
            &eng.http,
            &eng.paths,
            &resolved_id,
            manifest.as_ref(),
        )
        .await?;

        let java_major = profile.java_major_override.unwrap_or_else(|| {
            recommended_java_major(
                effective.java_version.as_ref().map(|j| j.major_version),
                &profile.minecraft_version,
            )
        });

        let runtime = ensure_java_runtime(
            &eng.http,
            &eng.paths,
            java_major,
            &eng.logger,
            |done, total, label| {
                let _ = ptx.send(DownloadProgress {
                    stage: format!("Java {java_major}"),
                    current_item: label.to_string(),
                    completed_files: 0,
                    total_files: 1,
                    downloaded_bytes: done,
                    total_bytes: total.unwrap_or(done),
                    error: None,
                });
            },
        )
        .await?;

        let tasks = prepare_version_downloads(
            &eng.http,
            &eng.paths,
            &effective,
            &profile.minecraft_version,
        )
        .await?;

        if !tasks.is_empty() {
            run_download_batch(
                &eng.http,
                tasks,
                settings.max_concurrent_downloads,
                &format!("Minecraft {}", effective.id),
                &eng.logger,
                Some(ptx.clone()),
            )
            .await?;
        }

        let plan = build_launch_plan(
            &eng.paths,
            &profile,
            &account,
            &effective,
            &runtime,
            &PathBuf::from(&nlib_str),
            (screen_w.max(640) as u32, screen_h.max(480) as u32),
        )?;

        Ok::<(String, LaunchPlan), kraftr_core::KraftrError>((effective.id, plan))
    });

    forward.abort();

    let out = match prepare_res {
        Ok((resolved_id, plan)) => {
            {
                let mut st = eng.state.lock().unwrap();
                if let Some(p) = st.profiles.profiles.iter_mut().find(|p| p.id == profile.id) {
                    p.resolved_version_id = resolved_id;
                    if download_only == 0 {
                        p.last_played_at = Some(chrono::Utc::now());
                    }
                }
                let _ = st.profiles.save(&eng.paths.profiles_file());
            }
            eng.logger.log(
                LogLevel::Info,
                "Launch",
                format!(
                    "Prepared {} ({}x{})",
                    plan.main_class, plan.resolution.0, plan.resolution.1
                ),
            );
            serde_json::json!({
                "ok": true,
                "launch_plan": plan,
                "touch_layout": touch_layout
            })
            .to_string()
        }
        Err(e) => {
            eng.logger.log(LogLevel::Error, "Launch", e.to_string());
            err_json(e.to_string())
        }
    };

    to_jstring(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativePollTelemetry<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
) -> JString<'a> {
    let eng = match engine() {
        Ok(e) => e,
        Err(err) => return to_jstring(&mut env, err_json(err)),
    };
    let progress = eng.latest_progress.lock().ok().and_then(|g| g.clone());
    let logs = eng.logger.snapshot();
    let payload = TelemetrySnapshot { progress, logs };
    let json = serde_json::to_string(&payload).unwrap_or_else(|e| err_json(e.to_string()));
    to_jstring(&mut env, json)
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_KraftrNative_nativeClearLogs<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
) -> JString<'a> {
    if let Ok(eng) = engine() {
        eng.logger.clear();
    }
    to_jstring(&mut env, serde_json::json!({ "ok": true }).to_string())
}

// ============================================================================
// `com.kraftr.launcher.JvmBridge` `:game` Process JNI Bridge
// ============================================================================

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_JvmBridge_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    log_file_path: JString,
) {
    #[cfg(target_os = "android")]
    {
        android_logger::init_once(
            android_logger::Config::default()
                .with_max_level(log::LevelFilter::Info)
                .with_tag("KraftrJNI"),
        );
    }

    if let Ok(path) = env.get_string(&log_file_path) {
        let p: String = path.into();
        setup_stdio_redirect(p);
    }
}

fn setup_stdio_redirect(log_file: String) {
    #[cfg(unix)]
    unsafe {
        let mut fds: [c_int; 2] = [0; 2];
        if libc::pipe(fds.as_mut_ptr()) == 0 {
            libc::dup2(fds[1], libc::STDOUT_FILENO);
            libc::dup2(fds[1], libc::STDERR_FILENO);
            libc::close(fds[1]);

            std::thread::spawn(move || {
                use std::os::unix::io::FromRawFd;
                let pipe_file = std::fs::File::from_raw_fd(fds[0]);
                let reader = BufReader::new(pipe_file);
                for line in reader.lines().map_while(Result::ok) {
                    log::info!("[JVM] {line}");
                    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_file) {
                        let _ = writeln!(f, "[JVM] {line}");
                    }
                }
            });
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_JvmBridge_nativeSetSurface(
    env: JNIEnv,
    _class: JClass,
    surface: JObject,
    width: jint,
    height: jint,
) {
    #[cfg(target_os = "android")]
    unsafe {
        let win = ndk_sys::ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast());
        if !win.is_null() {
            if width > 0 && height > 0 {
                ndk_sys::ANativeWindow_setBuffersGeometry(
                    win,
                    width,
                    height,
                    1, // WINDOW_FORMAT_RGBA_8888 / AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM
                );
            }
            let prev = ACTIVE_WINDOW.swap(win as *mut c_void, Ordering::AcqRel);
            if !prev.is_null() {
                ndk_sys::ANativeWindow_release(prev as *mut ndk_sys::ANativeWindow);
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (env, surface, width, height);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_JvmBridge_nativeClearSurface(
    _env: JNIEnv,
    _class: JClass,
) {
    #[cfg(target_os = "android")]
    unsafe {
        let prev = ACTIVE_WINDOW.swap(std::ptr::null_mut(), Ordering::AcqRel);
        if !prev.is_null() {
            ndk_sys::ANativeWindow_release(prev as *mut ndk_sys::ANativeWindow);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_JvmBridge_nativeSetEnv(
    mut env: JNIEnv,
    _class: JClass,
    key: JString,
    value: JString,
) {
    if let (Ok(k), Ok(v)) = (env.get_string(&key), env.get_string(&value)) {
        let ks: String = k.into();
        let vs: String = v.into();
        if let (Ok(ck), Ok(cv)) = (CString::new(ks), CString::new(vs)) {
            unsafe {
                libc::setenv(ck.as_ptr(), cv.as_ptr(), 1);
            }
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_JvmBridge_nativeSendKey(
    _env: JNIEnv,
    _class: JClass,
    glfw_key: jint,
    pressed: jboolean,
) {
    push_event(KraftrInputEvent {
        kind: 1,
        code: glfw_key,
        action: if pressed != 0 { 1 } else { 0 },
        x: 0.0,
        y: 0.0,
    });
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_JvmBridge_nativeSendMouseButton(
    _env: JNIEnv,
    _class: JClass,
    button: jint,
    pressed: jboolean,
) {
    push_event(KraftrInputEvent {
        kind: 2,
        code: button,
        action: if pressed != 0 { 1 } else { 0 },
        x: 0.0,
        y: 0.0,
    });
}

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_JvmBridge_nativeSendCursorPos(
    _env: JNIEnv,
    _class: JClass,
    x: jdouble,
    y: jdouble,
) {
    push_event(KraftrInputEvent {
        kind: 3,
        code: 0,
        action: 0,
        x,
        y,
    });
}

type JliLaunchFn = unsafe extern "C" fn(
    argc: c_int,
    argv: *const *const c_char,
    jargc: c_int,
    jargv: *const *const c_char,
    appclassc: c_int,
    appclassv: *const *const c_char,
    fullversion: *const c_char,
    dotversion: *const c_char,
    pname: *const c_char,
    lname: *const c_char,
    javaargs: c_int,
    cpwildcard: c_int,
    javaw: c_int,
    ergo: c_int,
) -> c_int;

#[no_mangle]
pub extern "system" fn Java_com_kraftr_launcher_JvmBridge_nativeLaunchJvm(
    mut env: JNIEnv,
    _class: JClass,
    launch_plan_json: JString,
) -> jint {
    let json_str: String = match env.get_string(&launch_plan_json) {
        Ok(s) => s.into(),
        Err(e) => {
            log::error!("Failed to read LaunchPlan JSON: {e}");
            return -10;
        }
    };

    let plan: LaunchPlan = match serde_json::from_str(&json_str) {
        Ok(p) => p,
        Err(e) => {
            log::error!("Invalid LaunchPlan JSON: {e}");
            return -11;
        }
    };

    for (k, v) in &plan.env_vars {
        if let (Ok(ck), Ok(cv)) = (CString::new(k.as_str()), CString::new(v.as_str())) {
            unsafe {
                libc::setenv(ck.as_ptr(), cv.as_ptr(), 1);
            }
        }
    }

    // Android bionic does not dynamically re-scan LD_LIBRARY_PATH after process startup,
    // so preload libjvm.so and companion JRE libs with RTLD_GLOBAL before dlopen(libjli.so).
    let mut preloaded_libs: Vec<*mut c_void> = Vec::new();
    if let Some(jvm_dir) = plan.libjvm_path.parent() {
        for lib_name in ["libjvm.so", "libverify.so", "libjava.so"] {
            let candidate = jvm_dir.join(lib_name);
            if candidate.exists() {
                if let Ok(cpath) = CString::new(candidate.to_string_lossy().as_bytes()) {
                    let h = unsafe { libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
                    if !h.is_null() {
                        preloaded_libs.push(h);
                    }
                }
            }
        }
    }
    if let Some(jli_dir) = plan.libjli_path.parent() {
        for lib_name in ["libverify.so", "libjava.so"] {
            let candidate = jli_dir.join(lib_name);
            if candidate.exists() {
                if let Ok(cpath) = CString::new(candidate.to_string_lossy().as_bytes()) {
                    let h = unsafe { libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
                    if !h.is_null() {
                        preloaded_libs.push(h);
                    }
                }
            }
        }
    }

    let jli = match unsafe { libloading::Library::new(&plan.libjli_path) } {
        Ok(lib) => lib,
        Err(e) => {
            log::error!(
                "Failed to dlopen libjli.so at {}: {e}",
                plan.libjli_path.display()
            );
            return -12;
        }
    };

    let jli_launch: libloading::Symbol<JliLaunchFn> = match unsafe { jli.get(b"JLI_Launch\0") } {
        Ok(sym) => sym,
        Err(e) => {
            log::error!("Failed to resolve JLI_Launch symbol: {e}");
            return -13;
        }
    };

    let mut raw_args: Vec<String> = Vec::new();
    raw_args.push("java".to_string());
    raw_args.extend(plan.jvm_args.clone());
    raw_args.push(plan.main_class.clone());
    raw_args.extend(plan.game_args.clone());

    let c_strings: Vec<CString> = raw_args
        .iter()
        .filter_map(|s| CString::new(s.as_str()).ok())
        .collect();
    let ptrs: Vec<*const c_char> = c_strings.iter().map(|s| s.as_ptr()).collect();

    let full_ver = CString::new("1.8.0").unwrap();
    let dot_ver = CString::new("1.8").unwrap();
    let pname = CString::new("java").unwrap();
    let lname = CString::new("openjdk").unwrap();

    log::info!(
        "Invoking JLI_Launch with {} arguments for main class {}",
        ptrs.len(),
        plan.main_class
    );

    let rc = unsafe {
        jli_launch(
            ptrs.len() as c_int,
            ptrs.as_ptr(),
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            full_ver.as_ptr(),
            dot_ver.as_ptr(),
            pname.as_ptr(),
            lname.as_ptr(),
            0,
            1,
            0,
            0,
        )
    };

    std::mem::forget(jli);
    rc as jint
}
