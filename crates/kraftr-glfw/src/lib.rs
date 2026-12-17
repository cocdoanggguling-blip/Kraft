//! Native Android EGL + ANativeWindow GLFW 3 shim (`libglfw.so`) written in Rust.
//! Loaded by LWJGL 3 inside Minecraft: Java Edition (`-Dorg.lwjgl.glfw.libname=.../libglfw.so`).
//! Resolves `kraftr_get_native_window` and `kraftr_poll_input_event` dynamically from `libkraftr_jni.so`.

use std::ffi::{c_char, c_double, c_int, c_uint, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct KraftrInputEvent {
    kind: i32, // 1 = key, 2 = mouse_btn, 3 = cursor_pos, 4 = scroll
    code: i32,
    action: i32, // 0 = release, 1 = press
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GLFWvidmode {
    pub width: c_int,
    pub height: c_int,
    pub red_bits: c_int,
    pub green_bits: c_int,
    pub blue_bits: c_int,
    pub refresh_rate: c_int,
}

type GetWindowFn = unsafe extern "C" fn() -> *mut c_void;
type PollInputFn = unsafe extern "C" fn(*mut KraftrInputEvent) -> c_int;

type EglGetDisplayFn = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type EglInitializeFn = unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_uint;
type EglChooseConfigFn =
    unsafe extern "C" fn(*mut c_void, *const c_int, *mut *mut c_void, c_int, *mut c_int) -> c_uint;
type EglCreateWindowSurfaceFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *const c_int) -> *mut c_void;
type EglCreateContextFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *const c_int) -> *mut c_void;
type EglMakeCurrentFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> c_uint;
type EglSwapBuffersFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
type EglSwapIntervalFn = unsafe extern "C" fn(*mut c_void, c_int) -> c_uint;
type EglGetProcAddressFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type EglDestroySurfaceFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
type EglDestroyContextFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
type EglTerminateFn = unsafe extern "C" fn(*mut c_void) -> c_uint;

type KeyCallback = unsafe extern "C" fn(*mut c_void, c_int, c_int, c_int, c_int);
type CharCallback = unsafe extern "C" fn(*mut c_void, c_uint);
type CharModsCallback = unsafe extern "C" fn(*mut c_void, c_uint, c_int);
type MouseButtonCallback = unsafe extern "C" fn(*mut c_void, c_int, c_int, c_int);
type CursorPosCallback = unsafe extern "C" fn(*mut c_void, c_double, c_double);
type CursorEnterCallback = unsafe extern "C" fn(*mut c_void, c_int);
type ScrollCallback = unsafe extern "C" fn(*mut c_void, c_double, c_double);
type FramebufferSizeCallback = unsafe extern "C" fn(*mut c_void, c_int, c_int);
type WindowSizeCallback = unsafe extern "C" fn(*mut c_void, c_int, c_int);
type WindowPosCallback = unsafe extern "C" fn(*mut c_void, c_int, c_int);
type WindowIconifyCallback = unsafe extern "C" fn(*mut c_void, c_int);
type WindowFocusCallback = unsafe extern "C" fn(*mut c_void, c_int);
type DropCallback = unsafe extern "C" fn(*mut c_void, c_int, *mut *const c_char);
type ErrorCallback = unsafe extern "C" fn(c_int, *const c_char);

struct EglApi {
    _egl_lib: *mut c_void,
    _gles_lib: *mut c_void,
    _jni_lib: *mut c_void,
    get_display: EglGetDisplayFn,
    initialize: EglInitializeFn,
    choose_config: EglChooseConfigFn,
    create_window_surface: EglCreateWindowSurfaceFn,
    create_context: EglCreateContextFn,
    make_current: EglMakeCurrentFn,
    swap_buffers: EglSwapBuffersFn,
    swap_interval: EglSwapIntervalFn,
    get_proc_address: EglGetProcAddressFn,
    destroy_surface: EglDestroySurfaceFn,
    destroy_context: EglDestroyContextFn,
    terminate: EglTerminateFn,
    display: *mut c_void,
    config: *mut c_void,
    surface: *mut c_void,
    context: *mut c_void,
}

unsafe impl Send for EglApi {}
unsafe impl Sync for EglApi {}

#[derive(Default)]
struct GlfwState {
    width: c_int,
    height: c_int,
    should_close: bool,
    has_current_context: bool,
    cursor_x: f64,
    cursor_y: f64,
    clipboard: Vec<u8>,
    key_cb: Option<KeyCallback>,
    char_cb: Option<CharCallback>,
    char_mods_cb: Option<CharModsCallback>,
    mouse_cb: Option<MouseButtonCallback>,
    cursor_cb: Option<CursorPosCallback>,
    cursor_enter_cb: Option<CursorEnterCallback>,
    scroll_cb: Option<ScrollCallback>,
    fb_cb: Option<FramebufferSizeCallback>,
    win_cb: Option<WindowSizeCallback>,
    win_pos_cb: Option<WindowPosCallback>,
    win_iconify_cb: Option<WindowIconifyCallback>,
    win_focus_cb: Option<WindowFocusCallback>,
    drop_cb: Option<DropCallback>,
    err_cb: Option<ErrorCallback>,
    egl: Option<EglApi>,
    get_native_window: Option<GetWindowFn>,
    poll_input: Option<PollInputFn>,
}

static STATE: OnceLock<Mutex<GlfwState>> = OnceLock::new();
static INITIALIZED: AtomicBool = AtomicBool::new(false);
static WINDOW_SENTINEL: AtomicI32 = AtomicI32::new(1);
static mut VIDEO_MODE: GLFWvidmode = GLFWvidmode {
    width: 1280,
    height: 720,
    red_bits: 8,
    green_bits: 8,
    blue_bits: 8,
    refresh_rate: 60,
};

fn state() -> &'static Mutex<GlfwState> {
    STATE.get_or_init(|| Mutex::new(GlfwState::default()))
}

fn window_ptr() -> *mut c_void {
    std::ptr::addr_of!(WINDOW_SENTINEL) as *mut c_void
}

unsafe fn sym<T>(lib: *mut c_void, name: &[u8]) -> Option<T> {
    let ptr = libc::dlsym(lib, name.as_ptr().cast());
    if ptr.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy(&ptr))
    }
}

#[no_mangle]
pub extern "C" fn glfwInitHint(_hint: c_int, _value: c_int) {}

#[no_mangle]
pub extern "C" fn glfwInit() -> c_int {
    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("KraftrGLFW"),
    );

    if INITIALIZED.swap(true, Ordering::AcqRel) {
        return 1;
    }

    if let Ok(mut st) = state().lock() {
        unsafe {
            // System.loadLibrary("kraftr_jni") loads with RTLD_LOCAL on Android,
            // so resolve libkraftr_jni.so explicitly via RTLD_NOLOAD before falling back to RTLD_DEFAULT.
            let jni_name = CString::new("libkraftr_jni.so").unwrap();
            let mut jni_lib = libc::dlopen(jni_name.as_ptr(), libc::RTLD_NOLOAD | libc::RTLD_LAZY);
            if jni_lib.is_null() {
                jni_lib = libc::dlopen(jni_name.as_ptr(), libc::RTLD_NOW);
            }
            let sym_source = if !jni_lib.is_null() {
                jni_lib
            } else {
                libc::RTLD_DEFAULT
            };

            st.get_native_window = sym(sym_source, b"kraftr_get_native_window\0")
                .or_else(|| sym(libc::RTLD_DEFAULT, b"kraftr_get_native_window\0"));
            st.poll_input = sym(sym_source, b"kraftr_poll_input_event\0")
                .or_else(|| sym(libc::RTLD_DEFAULT, b"kraftr_poll_input_event\0"));

            let egl_name = CString::new("libEGL.so").unwrap();
            let gles_name = CString::new("libGLESv2.so").unwrap();
            let egl_lib = libc::dlopen(egl_name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL);
            let gles_lib = libc::dlopen(gles_name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL);
            if !egl_lib.is_null() {
                if let (
                    Some(get_display),
                    Some(initialize),
                    Some(choose_config),
                    Some(create_window_surface),
                    Some(create_context),
                    Some(make_current),
                    Some(swap_buffers),
                    Some(swap_interval),
                    Some(get_proc_address),
                    Some(destroy_surface),
                    Some(destroy_context),
                    Some(terminate),
                ) = (
                    sym::<EglGetDisplayFn>(egl_lib, b"eglGetDisplay\0"),
                    sym::<EglInitializeFn>(egl_lib, b"eglInitialize\0"),
                    sym::<EglChooseConfigFn>(egl_lib, b"eglChooseConfig\0"),
                    sym::<EglCreateWindowSurfaceFn>(egl_lib, b"eglCreateWindowSurface\0"),
                    sym::<EglCreateContextFn>(egl_lib, b"eglCreateContext\0"),
                    sym::<EglMakeCurrentFn>(egl_lib, b"eglMakeCurrent\0"),
                    sym::<EglSwapBuffersFn>(egl_lib, b"eglSwapBuffers\0"),
                    sym::<EglSwapIntervalFn>(egl_lib, b"eglSwapInterval\0"),
                    sym::<EglGetProcAddressFn>(egl_lib, b"eglGetProcAddress\0"),
                    sym::<EglDestroySurfaceFn>(egl_lib, b"eglDestroySurface\0"),
                    sym::<EglDestroyContextFn>(egl_lib, b"eglDestroyContext\0"),
                    sym::<EglTerminateFn>(egl_lib, b"eglTerminate\0"),
                ) {
                    let display = (get_display)(std::ptr::null_mut());
                    let mut maj = 0;
                    let mut min = 0;
                    (initialize)(display, &mut maj, &mut min);
                    st.egl = Some(EglApi {
                        _egl_lib: egl_lib,
                        _gles_lib: gles_lib,
                        _jni_lib: jni_lib,
                        get_display,
                        initialize,
                        choose_config,
                        create_window_surface,
                        create_context,
                        make_current,
                        swap_buffers,
                        swap_interval,
                        get_proc_address,
                        destroy_surface,
                        destroy_context,
                        terminate,
                        display,
                        config: std::ptr::null_mut(),
                        surface: std::ptr::null_mut(),
                        context: std::ptr::null_mut(),
                    });
                }
            }
        }
    }
    1
}

#[no_mangle]
pub extern "C" fn glfwTerminate() {
    if let Ok(mut st) = state().lock() {
        st.has_current_context = false;
        if let Some(egl) = st.egl.take() {
            unsafe {
                if !egl.surface.is_null() {
                    (egl.destroy_surface)(egl.display, egl.surface);
                }
                if !egl.context.is_null() {
                    (egl.destroy_context)(egl.display, egl.context);
                }
                if !egl.display.is_null() {
                    (egl.terminate)(egl.display);
                }
            }
        }
    }
    INITIALIZED.store(false, Ordering::Release);
}

#[no_mangle]
pub extern "C" fn glfwDefaultWindowHints() {}

#[no_mangle]
pub extern "C" fn glfwWindowHint(_hint: c_int, _value: c_int) {}

#[no_mangle]
pub extern "C" fn glfwCreateWindow(
    width: c_int,
    height: c_int,
    _title: *const c_char,
    _monitor: *mut c_void,
    _share: *mut c_void,
) -> *mut c_void {
    let mut st = match state().lock() {
        Ok(g) => g,
        Err(_) => return std::ptr::null_mut(),
    };
    st.width = width.max(320);
    st.height = height.max(240);
    st.should_close = false;

    unsafe {
        VIDEO_MODE.width = st.width;
        VIDEO_MODE.height = st.height;
    }

    let win_ptr = st
        .get_native_window
        .map(|f| unsafe { f() })
        .unwrap_or(std::ptr::null_mut());

    if let Some(ref mut egl) = st.egl {
        if !win_ptr.is_null() && !egl.display.is_null() {
            const EGL_RENDERABLE_TYPE: c_int = 0x3040;
            const EGL_OPENGL_ES2_BIT: c_int = 0x0004;
            const EGL_SURFACE_TYPE: c_int = 0x3033;
            const EGL_WINDOW_BIT: c_int = 0x0004;
            const EGL_RED_SIZE: c_int = 0x3024;
            const EGL_GREEN_SIZE: c_int = 0x3023;
            const EGL_BLUE_SIZE: c_int = 0x3022;
            const EGL_ALPHA_SIZE: c_int = 0x3021;
            const EGL_DEPTH_SIZE: c_int = 0x3025;
            const EGL_NONE: c_int = 0x3038;
            const EGL_CONTEXT_CLIENT_VERSION: c_int = 0x3098;

            let cfg_attrs = [
                EGL_RENDERABLE_TYPE,
                EGL_OPENGL_ES2_BIT,
                EGL_SURFACE_TYPE,
                EGL_WINDOW_BIT,
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_ALPHA_SIZE,
                8,
                EGL_DEPTH_SIZE,
                24,
                EGL_NONE,
            ];
            let mut config: *mut c_void = std::ptr::null_mut();
            let mut num_cfg: c_int = 0;
            unsafe {
                (egl.choose_config)(egl.display, cfg_attrs.as_ptr(), &mut config, 1, &mut num_cfg);
                if !config.is_null() {
                    let ctx_attrs_gles3 = [EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE];
                    let mut ctx = (egl.create_context)(
                        egl.display,
                        config,
                        std::ptr::null_mut(),
                        ctx_attrs_gles3.as_ptr(),
                    );
                    if ctx.is_null() {
                        let ctx_attrs_gles2 = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
                        ctx = (egl.create_context)(
                            egl.display,
                            config,
                            std::ptr::null_mut(),
                            ctx_attrs_gles2.as_ptr(),
                        );
                    }
                    let surf = (egl.create_window_surface)(
                        egl.display,
                        config,
                        win_ptr,
                        std::ptr::null(),
                    );
                    egl.config = config;
                    egl.context = ctx;
                    egl.surface = surf;
                }
            }
        }
    }

    window_ptr()
}

#[no_mangle]
pub extern "C" fn glfwDestroyWindow(_window: *mut c_void) {}

#[no_mangle]
pub extern "C" fn glfwMakeContextCurrent(window: *mut c_void) {
    if let Ok(mut st) = state().lock() {
        if window.is_null() {
            if let Some(ref egl) = st.egl {
                if !egl.display.is_null() {
                    unsafe {
                        (egl.make_current)(
                            egl.display,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                        );
                    }
                }
            }
            st.has_current_context = false;
            return;
        }
        if let Some(ref egl) = st.egl {
            if !egl.display.is_null() && !egl.surface.is_null() && !egl.context.is_null() {
                unsafe {
                    (egl.make_current)(egl.display, egl.surface, egl.surface, egl.context);
                }
                st.has_current_context = true;
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn glfwGetCurrentContext() -> *mut c_void {
    if let Ok(st) = state().lock() {
        if st.has_current_context {
            return window_ptr();
        }
    }
    std::ptr::null_mut()
}

#[no_mangle]
pub extern "C" fn glfwSwapBuffers(_window: *mut c_void) {
    if let Ok(st) = state().lock() {
        if let Some(ref egl) = st.egl {
            if !egl.display.is_null() && !egl.surface.is_null() {
                unsafe {
                    (egl.swap_buffers)(egl.display, egl.surface);
                }
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn glfwSwapInterval(interval: c_int) {
    if let Ok(st) = state().lock() {
        if let Some(ref egl) = st.egl {
            if !egl.display.is_null() {
                unsafe {
                    (egl.swap_interval)(egl.display, interval);
                }
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn glfwPollEvents() {
    let (poll_fn, key_cb, mouse_cb, cursor_cb, scroll_cb) = {
        let Ok(st) = state().lock() else {
            return;
        };
        (
            st.poll_input,
            st.key_cb,
            st.mouse_cb,
            st.cursor_cb,
            st.scroll_cb,
        )
    };

    let Some(poll) = poll_fn else {
        return;
    };

    let win = window_ptr();
    let mut ev = KraftrInputEvent {
        kind: 0,
        code: 0,
        action: 0,
        x: 0.0,
        y: 0.0,
    };

    while unsafe { poll(&mut ev) } != 0 {
        match ev.kind {
            1 => {
                if let Some(cb) = key_cb {
                    unsafe { cb(win, ev.code, 0, ev.action, 0) };
                }
            }
            2 => {
                if let Some(cb) = mouse_cb {
                    unsafe { cb(win, ev.code, ev.action, 0) };
                }
            }
            3 => {
                if let Ok(mut st) = state().lock() {
                    st.cursor_x = ev.x;
                    st.cursor_y = ev.y;
                }
                if let Some(cb) = cursor_cb {
                    unsafe { cb(win, ev.x, ev.y) };
                }
            }
            4 => {
                if let Some(cb) = scroll_cb {
                    unsafe { cb(win, ev.x, ev.y) };
                }
            }
            _ => {}
        }
    }
}

#[no_mangle]
pub extern "C" fn glfwWaitEvents() {
    glfwPollEvents();
}

#[no_mangle]
pub extern "C" fn glfwWindowShouldClose(_window: *mut c_void) -> c_int {
    state()
        .lock()
        .map(|s| if s.should_close { 1 } else { 0 })
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn glfwSetWindowShouldClose(_window: *mut c_void, value: c_int) {
    if let Ok(mut st) = state().lock() {
        st.should_close = value != 0;
    }
}

#[no_mangle]
pub extern "C" fn glfwGetWindowSize(_window: *mut c_void, w: *mut c_int, h: *mut c_int) {
    if let Ok(st) = state().lock() {
        unsafe {
            if !w.is_null() {
                *w = st.width;
            }
            if !h.is_null() {
                *h = st.height;
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn glfwSetWindowSize(_window: *mut c_void, w: c_int, h: c_int) {
    if let Ok(mut st) = state().lock() {
        st.width = w.max(320);
        st.height = h.max(240);
    }
}

#[no_mangle]
pub extern "C" fn glfwGetFramebufferSize(_window: *mut c_void, w: *mut c_int, h: *mut c_int) {
    glfwGetWindowSize(_window, w, h);
}

#[no_mangle]
pub extern "C" fn glfwGetWindowPos(_window: *mut c_void, x: *mut c_int, y: *mut c_int) {
    unsafe {
        if !x.is_null() {
            *x = 0;
        }
        if !y.is_null() {
            *y = 0;
        }
    }
}

#[no_mangle]
pub extern "C" fn glfwSetWindowPos(_window: *mut c_void, _x: c_int, _y: c_int) {}

#[no_mangle]
pub extern "C" fn glfwSetWindowSizeLimits(
    _window: *mut c_void,
    _minw: c_int,
    _minh: c_int,
    _maxw: c_int,
    _maxh: c_int,
) {
}

#[no_mangle]
pub extern "C" fn glfwSetWindowAspectRatio(_window: *mut c_void, _numer: c_int, _denom: c_int) {}

#[no_mangle]
pub extern "C" fn glfwSetWindowIcon(_window: *mut c_void, _count: c_int, _images: *const c_void) {}

#[no_mangle]
pub extern "C" fn glfwSetWindowMonitor(
    _window: *mut c_void,
    _monitor: *mut c_void,
    _xpos: c_int,
    _ypos: c_int,
    _width: c_int,
    _height: c_int,
    _refresh_rate: c_int,
) {
}

#[no_mangle]
pub extern "C" fn glfwGetWindowAttrib(_window: *mut c_void, attrib: c_int) -> c_int {
    const GLFW_FOCUSED: c_int = 0x00020001;
    const GLFW_VISIBLE: c_int = 0x00020004;
    match attrib {
        GLFW_FOCUSED | GLFW_VISIBLE => 1,
        _ => 0,
    }
}

#[no_mangle]
pub extern "C" fn glfwGetCursorPos(_window: *mut c_void, x: *mut c_double, y: *mut c_double) {
    if let Ok(st) = state().lock() {
        unsafe {
            if !x.is_null() {
                *x = st.cursor_x;
            }
            if !y.is_null() {
                *y = st.cursor_y;
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn glfwSetCursorPos(_window: *mut c_void, x: c_double, y: c_double) {
    if let Ok(mut st) = state().lock() {
        st.cursor_x = x;
        st.cursor_y = y;
    }
}

#[no_mangle]
pub extern "C" fn glfwGetProcAddress(procname: *const c_char) -> *mut c_void {
    if procname.is_null() {
        return std::ptr::null_mut();
    }
    if let Ok(st) = state().lock() {
        if let Some(ref egl) = st.egl {
            let p = unsafe { (egl.get_proc_address)(procname) };
            if !p.is_null() {
                return p;
            }
            if !egl._gles_lib.is_null() {
                let p2 = unsafe { libc::dlsym(egl._gles_lib, procname) };
                if !p2.is_null() {
                    return p2;
                }
            }
        }
    }
    unsafe { libc::dlsym(libc::RTLD_DEFAULT, procname) }
}

#[no_mangle]
pub extern "C" fn glfwExtensionSupported(_extension: *const c_char) -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn glfwSetInputMode(_window: *mut c_void, _mode: c_int, _value: c_int) {}

#[no_mangle]
pub extern "C" fn glfwGetInputMode(_window: *mut c_void, _mode: c_int) -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn glfwSetWindowTitle(_window: *mut c_void, _title: *const c_char) {}

#[no_mangle]
pub extern "C" fn glfwShowWindow(_window: *mut c_void) {}

#[no_mangle]
pub extern "C" fn glfwHideWindow(_window: *mut c_void) {}

#[no_mangle]
pub extern "C" fn glfwFocusWindow(_window: *mut c_void) {}

#[no_mangle]
pub extern "C" fn glfwGetPrimaryMonitor() -> *mut c_void {
    window_ptr()
}

#[no_mangle]
pub extern "C" fn glfwGetMonitors(count: *mut c_int) -> *mut *mut c_void {
    if !count.is_null() {
        unsafe { *count = 0 };
    }
    std::ptr::null_mut()
}

#[no_mangle]
pub extern "C" fn glfwGetVideoMode(_monitor: *mut c_void) -> *const GLFWvidmode {
    std::ptr::addr_of!(VIDEO_MODE)
}

#[no_mangle]
pub extern "C" fn glfwGetError(description: *mut *const c_char) -> c_int {
    if !description.is_null() {
        unsafe { *description = std::ptr::null() };
    }
    0
}

#[no_mangle]
pub extern "C" fn glfwGetClipboardString(_window: *mut c_void) -> *const c_char {
    if let Ok(st) = state().lock() {
        if !st.clipboard.is_empty() {
            return st.clipboard.as_ptr().cast();
        }
    }
    b"\0".as_ptr().cast()
}

#[no_mangle]
pub extern "C" fn glfwSetClipboardString(_window: *mut c_void, string: *const c_char) {
    if string.is_null() {
        return;
    }
    if let Ok(mut st) = state().lock() {
        let bytes = unsafe { CStr::from_ptr(string).to_bytes_with_nul() };
        st.clipboard = bytes.to_vec();
    }
}

#[no_mangle]
pub extern "C" fn glfwGetTime() -> c_double {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as f64 + (ts.tv_nsec as f64 / 1_000_000_000.0)
}

#[no_mangle]
pub extern "C" fn glfwSetKeyCallback(_w: *mut c_void, cb: Option<KeyCallback>) -> Option<KeyCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.key_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetCharCallback(_w: *mut c_void, cb: Option<CharCallback>) -> Option<CharCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.char_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetCharModsCallback(
    _w: *mut c_void,
    cb: Option<CharModsCallback>,
) -> Option<CharModsCallback> {
    state()
        .lock()
        .ok()
        .and_then(|mut s| std::mem::replace(&mut s.char_mods_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetMouseButtonCallback(
    _w: *mut c_void,
    cb: Option<MouseButtonCallback>,
) -> Option<MouseButtonCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.mouse_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetCursorPosCallback(
    _w: *mut c_void,
    cb: Option<CursorPosCallback>,
) -> Option<CursorPosCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.cursor_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetCursorEnterCallback(
    _w: *mut c_void,
    cb: Option<CursorEnterCallback>,
) -> Option<CursorEnterCallback> {
    state()
        .lock()
        .ok()
        .and_then(|mut s| std::mem::replace(&mut s.cursor_enter_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetScrollCallback(
    _w: *mut c_void,
    cb: Option<ScrollCallback>,
) -> Option<ScrollCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.scroll_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetFramebufferSizeCallback(
    _w: *mut c_void,
    cb: Option<FramebufferSizeCallback>,
) -> Option<FramebufferSizeCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.fb_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetWindowSizeCallback(
    _w: *mut c_void,
    cb: Option<WindowSizeCallback>,
) -> Option<WindowSizeCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.win_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetWindowPosCallback(
    _w: *mut c_void,
    cb: Option<WindowPosCallback>,
) -> Option<WindowPosCallback> {
    state()
        .lock()
        .ok()
        .and_then(|mut s| std::mem::replace(&mut s.win_pos_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetWindowIconifyCallback(
    _w: *mut c_void,
    cb: Option<WindowIconifyCallback>,
) -> Option<WindowIconifyCallback> {
    state()
        .lock()
        .ok()
        .and_then(|mut s| std::mem::replace(&mut s.win_iconify_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetWindowFocusCallback(
    _w: *mut c_void,
    cb: Option<WindowFocusCallback>,
) -> Option<WindowFocusCallback> {
    state()
        .lock()
        .ok()
        .and_then(|mut s| std::mem::replace(&mut s.win_focus_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetDropCallback(_w: *mut c_void, cb: Option<DropCallback>) -> Option<DropCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.drop_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwSetErrorCallback(cb: Option<ErrorCallback>) -> Option<ErrorCallback> {
    state().lock().ok().and_then(|mut s| std::mem::replace(&mut s.err_cb, cb))
}

#[no_mangle]
pub extern "C" fn glfwGetVersionString() -> *const c_char {
    static VER: &[u8] = b"3.3.8 Kraftr-Android-EGL\0";
    VER.as_ptr().cast()
}

#[no_mangle]
pub extern "C" fn glfwGetKeyName(_key: c_int, _scancode: c_int) -> *const c_char {
    let _ = CStr::from_bytes_with_nul(b"\0");
    b"\0".as_ptr().cast()
}
