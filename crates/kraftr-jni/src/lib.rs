use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jdouble, jint};
use jni::JNIEnv;
use kraftr_core::launch::LaunchPlan;
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CString};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock};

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
static LOG_PATH: OnceLock<Mutex<Option<String>>> = OnceLock::new();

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

/// Exported C symbol polled by LWJGL / GLFW Android shim (`libglfw_kraftr.so`).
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

/// Exported C symbol returning the active `ANativeWindow*` for EGL / GL4ES / Zink surface creation.
#[no_mangle]
pub extern "C" fn kraftr_get_native_window() -> *mut c_void {
    ACTIVE_WINDOW.load(Ordering::Acquire)
}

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
        let lock = LOG_PATH.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(p.clone());
        }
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

    // Load libjli.so dynamically from the selected Java runtime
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

    // Keep library loaded for the lifetime of the :game process
    std::mem::forget(jli);
    rc as jint
}
