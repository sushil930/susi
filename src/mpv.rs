use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::utils::{TrackInfo, TrackKind};

const RTLD_NOW: c_int = 2;
const RTLD_LOCAL: c_int = 0;
const LC_NUMERIC: c_int = 1;
const RTLD_DEFAULT: *mut c_void = ptr::null_mut();

const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_SHUTDOWN: c_int = 1;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_FILE_LOADED: c_int = 8;

const MPV_END_FILE_REASON_EOF: c_int = 0;
const MPV_END_FILE_REASON_ERROR: c_int = 4;

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;

const GL_FRAMEBUFFER_BINDING: c_int = 0x8CA6;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
}

#[repr(C)]
struct MpvEventRaw {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
    playlist_insert_id: i64,
    playlist_insert_num_entries: c_int,
}

#[repr(C)]
struct MpvRenderParam {
    param_type: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct MpvOpenGlInitParams {
    get_proc_address: Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
    get_proc_address_ctx: *mut c_void,
    extra_exts: *const c_char,
}

#[repr(C)]
struct MpvOpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

type MpvHandle = *mut c_void;
type MpvRenderContext = *mut c_void;

#[cfg(test)]
type FnMpvClientApiVersion = unsafe extern "C" fn() -> u64;
type FnMpvErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnMpvCreate = unsafe extern "C" fn() -> MpvHandle;
type FnMpvInitialize = unsafe extern "C" fn(MpvHandle) -> c_int;
type FnMpvTerminateDestroy = unsafe extern "C" fn(MpvHandle);
type FnMpvFree = unsafe extern "C" fn(*mut c_void);
type FnMpvSetOptionString = unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int;
type FnMpvSetPropertyString =
    unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int;
type FnMpvSetProperty = unsafe extern "C" fn(MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnMpvGetProperty = unsafe extern "C" fn(MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnMpvGetPropertyString = unsafe extern "C" fn(MpvHandle, *const c_char) -> *mut c_char;
type FnMpvCommand = unsafe extern "C" fn(MpvHandle, *mut *const c_char) -> c_int;
type FnMpvWaitEvent = unsafe extern "C" fn(MpvHandle, c_double) -> *mut MpvEventRaw;
type FnMpvRenderContextCreate =
    unsafe extern "C" fn(*mut MpvRenderContext, MpvHandle, *mut MpvRenderParam) -> c_int;
type FnMpvRenderContextSetUpdateCallback =
    unsafe extern "C" fn(MpvRenderContext, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void);
type FnMpvRenderContextUpdate = unsafe extern "C" fn(MpvRenderContext) -> u64;
type FnMpvRenderContextRender = unsafe extern "C" fn(MpvRenderContext, *mut MpvRenderParam) -> c_int;
type FnMpvRenderContextReportSwap = unsafe extern "C" fn(MpvRenderContext);
type FnMpvRenderContextFree = unsafe extern "C" fn(MpvRenderContext);

type FnGetProcAddress = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type FnGlGetIntegerv = unsafe extern "C" fn(c_int, *mut c_int);

struct MpvFns {
    #[cfg(test)]
    client_api_version: FnMpvClientApiVersion,
    error_string: FnMpvErrorString,
    create: FnMpvCreate,
    initialize: FnMpvInitialize,
    terminate_destroy: FnMpvTerminateDestroy,
    free: FnMpvFree,
    set_option_string: FnMpvSetOptionString,
    set_property_string: FnMpvSetPropertyString,
    set_property: FnMpvSetProperty,
    get_property: FnMpvGetProperty,
    get_property_string: FnMpvGetPropertyString,
    command: FnMpvCommand,
    wait_event: FnMpvWaitEvent,
    render_context_create: FnMpvRenderContextCreate,
    render_context_set_update_callback: FnMpvRenderContextSetUpdateCallback,
    render_context_update: FnMpvRenderContextUpdate,
    render_context_render: FnMpvRenderContextRender,
    render_context_report_swap: FnMpvRenderContextReportSwap,
    render_context_free: FnMpvRenderContextFree,
}

unsafe impl Send for MpvFns {}
unsafe impl Sync for MpvFns {}

struct GlLoader {
    egl_get_proc_address: Option<FnGetProcAddress>,
    glx_get_proc_address: Option<FnGetProcAddress>,
    libgl_handle: usize,
    libgles_handle: usize,
    gl_get_integerv: Option<FnGlGetIntegerv>,
}

unsafe impl Send for GlLoader {}
unsafe impl Sync for GlLoader {}

unsafe fn load_symbol<T: Copy>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
    let ptr = unsafe { dlsym(handle, name.as_ptr()) };
    if ptr.is_null() {
        return Err(format!("missing symbol {}", name.to_string_lossy()));
    }
    Ok(unsafe { std::mem::transmute_copy(&ptr) })
}

fn mpv_fns() -> Result<&'static MpvFns, String> {
    static LIB: OnceLock<Result<MpvFns, String>> = OnceLock::new();
    LIB.get_or_init(|| unsafe {
        let handle = [c"libmpv.so.2", c"libmpv.so.1"]
            .into_iter()
            .map(|name| dlopen(name.as_ptr(), RTLD_NOW | RTLD_LOCAL))
            .find(|h| !h.is_null())
            .unwrap_or(ptr::null_mut());
        if handle.is_null() {
            return Err("libmpv (libmpv.so.2 / libmpv.so.1) not found on system".into());
        }
        Ok(MpvFns {
            #[cfg(test)]
            client_api_version: load_symbol(handle, c"mpv_client_api_version")?,
            error_string: load_symbol(handle, c"mpv_error_string")?,
            create: load_symbol(handle, c"mpv_create")?,
            initialize: load_symbol(handle, c"mpv_initialize")?,
            terminate_destroy: load_symbol(handle, c"mpv_terminate_destroy")?,
            free: load_symbol(handle, c"mpv_free")?,
            set_option_string: load_symbol(handle, c"mpv_set_option_string")?,
            set_property_string: load_symbol(handle, c"mpv_set_property_string")?,
            set_property: load_symbol(handle, c"mpv_set_property")?,
            get_property: load_symbol(handle, c"mpv_get_property")?,
            get_property_string: load_symbol(handle, c"mpv_get_property_string")?,
            command: load_symbol(handle, c"mpv_command")?,
            wait_event: load_symbol(handle, c"mpv_wait_event")?,
            render_context_create: load_symbol(handle, c"mpv_render_context_create")?,
            render_context_set_update_callback: load_symbol(
                handle,
                c"mpv_render_context_set_update_callback",
            )?,
            render_context_update: load_symbol(handle, c"mpv_render_context_update")?,
            render_context_render: load_symbol(handle, c"mpv_render_context_render")?,
            render_context_report_swap: load_symbol(handle, c"mpv_render_context_report_swap")?,
            render_context_free: load_symbol(handle, c"mpv_render_context_free")?,
        })
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn gl_loader() -> &'static GlLoader {
    static GL: OnceLock<GlLoader> = OnceLock::new();
    GL.get_or_init(|| unsafe {
        let egl_handle = dlopen(c"libEGL.so.1".as_ptr(), RTLD_NOW | RTLD_LOCAL);
        let egl_get_proc_address = if !egl_handle.is_null() {
            load_symbol::<FnGetProcAddress>(egl_handle, c"eglGetProcAddress").ok()
        } else {
            None
        };

        let libgl_handle = dlopen(c"libGL.so.1".as_ptr(), RTLD_NOW | RTLD_LOCAL);
        let glx_get_proc_address = if !libgl_handle.is_null() {
            load_symbol::<FnGetProcAddress>(libgl_handle, c"glXGetProcAddressARB")
                .or_else(|_| load_symbol::<FnGetProcAddress>(libgl_handle, c"glXGetProcAddress"))
                .ok()
        } else {
            None
        };

        let libgles_handle = dlopen(c"libGLESv2.so.2".as_ptr(), RTLD_NOW | RTLD_LOCAL);
        let gl_get_integerv = egl_get_proc_address
            .into_iter()
            .chain(glx_get_proc_address)
            .find_map(|gpa| {
                let p = gpa(c"glGetIntegerv".as_ptr());
                if p.is_null() {
                    None
                } else {
                    Some(std::mem::transmute_copy::<*mut c_void, FnGlGetIntegerv>(&p))
                }
            })
            .or_else(|| {
                if !libgl_handle.is_null() {
                    load_symbol::<FnGlGetIntegerv>(libgl_handle, c"glGetIntegerv").ok()
                } else {
                    None
                }
            })
            .or_else(|| {
                if !libgles_handle.is_null() {
                    load_symbol::<FnGlGetIntegerv>(libgles_handle, c"glGetIntegerv").ok()
                } else {
                    None
                }
            });

        GlLoader {
            egl_get_proc_address,
            glx_get_proc_address,
            libgl_handle: libgl_handle as usize,
            libgles_handle: libgles_handle as usize,
            gl_get_integerv,
        }
    })
}

unsafe extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let loader = gl_loader();
    for gpa in [loader.egl_get_proc_address, loader.glx_get_proc_address]
        .into_iter()
        .flatten()
    {
        let p = unsafe { gpa(name) };
        if !p.is_null() {
            return p;
        }
    }
    for handle in [loader.libgl_handle, loader.libgles_handle] {
        if handle != 0 {
            let p = unsafe { dlsym(handle as *mut c_void, name) };
            if !p.is_null() {
                return p;
            }
        }
    }
    unsafe { dlsym(RTLD_DEFAULT, name) }
}

struct RenderCallbackState {
    pending: AtomicBool,
    on_update: Box<dyn Fn() + Send + Sync>,
}

unsafe extern "C" fn render_update_trampoline(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let state = unsafe { &*(ctx as *const RenderCallbackState) };
        if !state.pending.swap(true, Ordering::AcqRel) {
            (state.on_update)();
        }
    }));
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MpvEvent {
    FileLoaded,
    EndOfFile,
    Error(String),
    Shutdown,
}

/// Ensures `LC_NUMERIC=C` before libmpv initializes (GTK's `gtk_init` resets `LC_ALL`).
pub fn ensure_c_numeric_locale() {
    static LOCALE_LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCALE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        let cur = setlocale(LC_NUMERIC, ptr::null());
        let is_c = !cur.is_null() && CStr::from_ptr(cur) == c"C";
        if !is_c {
            setlocale(LC_NUMERIC, c"C".as_ptr());
        }
    }
}

struct RenderState {
    ctx: MpvRenderContext,
    cb: Option<Box<RenderCallbackState>>,
}

/// Wrapper around `libmpv.so.2`.
///
/// Invariant: if a render context was initialized, callers must invoke
/// `destroy_render_context()` while the owning OpenGL context is current
/// before `Drop` runs.
pub struct MpvPlayer {
    fns: &'static MpvFns,
    handle: MpvHandle,
    render: RefCell<RenderState>,
}

impl MpvPlayer {
    pub fn new() -> Result<Self, String> {
        let fns = mpv_fns()?;
        ensure_c_numeric_locale();
        unsafe {
            let handle = (fns.create)();
            if handle.is_null() {
                return Err("mpv_create returned null".into());
            }

            let options = [
                ("vo", "libmpv"),
                ("hwdec", "auto-safe"),
                ("sub-auto", "no"),
                ("osc", "no"),
                ("osd-level", "0"),
                ("input-default-bindings", "no"),
                ("input-vo-keyboard", "no"),
                ("ytdl", "no"),
                ("terminal", "no"),
                ("volume-max", "100"),
                ("audio-display", "attachment"),
                ("screenshot-format", "png"),
            ];

            for (key, val) in options {
                if let (Ok(ck), Ok(cv)) = (CString::new(key), CString::new(val)) {
                    (fns.set_option_string)(handle, ck.as_ptr(), cv.as_ptr());
                }
            }

            let rc = (fns.initialize)(handle);
            if rc < 0 {
                let err = Self::err_msg(fns, rc);
                (fns.terminate_destroy)(handle);
                return Err(format!("mpv_initialize failed: {err}"));
            }

            Ok(Self {
                fns,
                handle,
                render: RefCell::new(RenderState {
                    ctx: ptr::null_mut(),
                    cb: None,
                }),
            })
        }
    }

    fn err_msg(fns: &'static MpvFns, code: c_int) -> String {
        unsafe {
            let ptr = (fns.error_string)(code);
            if ptr.is_null() {
                format!("error {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    #[cfg(test)]
    pub fn client_api_version(&self) -> u64 {
        unsafe { (self.fns.client_api_version)() }
    }

    pub fn has_render_context(&self) -> bool {
        !self.render.borrow().ctx.is_null()
    }

    pub fn init_render_context<F>(&self, on_update: F) -> Result<(), String>
    where
        F: Fn() + Send + Sync + 'static,
    {
        if !self.render.borrow().ctx.is_null() {
            return Ok(());
        }

        let _ = gl_loader();
        let mut init_params = MpvOpenGlInitParams {
            get_proc_address: Some(get_proc_address),
            get_proc_address_ctx: ptr::null_mut(),
            extra_exts: ptr::null(),
        };
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_API_TYPE,
                data: c"opengl".as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: (&mut init_params as *mut MpvOpenGlInitParams).cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        let mut render_ctx: MpvRenderContext = ptr::null_mut();
        let rc = unsafe {
            (self.fns.render_context_create)(&mut render_ctx, self.handle, params.as_mut_ptr())
        };
        if rc < 0 || render_ctx.is_null() {
            return Err(format!(
                "mpv_render_context_create failed: {}",
                Self::err_msg(self.fns, rc)
            ));
        }

        let cb_state = Box::new(RenderCallbackState {
            pending: AtomicBool::new(false),
            on_update: Box::new(on_update),
        });
        let cb_ptr: *const RenderCallbackState = &*cb_state;
        unsafe {
            (self.fns.render_context_set_update_callback)(
                render_ctx,
                Some(render_update_trampoline),
                cb_ptr as *mut c_void,
            );
        }

        let mut render = self.render.borrow_mut();
        render.ctx = render_ctx;
        render.cb = Some(cb_state);
        Ok(())
    }

    pub fn render(&self, width: i32, height: i32) {
        let render_ctx = {
            let render = self.render.borrow();
            if render.ctx.is_null() {
                return;
            }
            if let Some(cb) = &render.cb {
                cb.pending.store(false, Ordering::Release);
            }
            render.ctx
        };
        let Some(gl_get_integerv) = gl_loader().gl_get_integerv else {
            return;
        };

        let mut fbo_id: c_int = 0;
        unsafe { gl_get_integerv(GL_FRAMEBUFFER_BINDING, &mut fbo_id) };

        let mut fbo = MpvOpenGlFbo {
            fbo: fbo_id,
            w: width.max(1),
            h: height.max(1),
            internal_format: 0,
        };
        let mut flip_y: c_int = 1;
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_OPENGL_FBO,
                data: (&mut fbo as *mut MpvOpenGlFbo).cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_FLIP_Y,
                data: (&mut flip_y as *mut c_int).cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        unsafe {
            let _ = (self.fns.render_context_update)(render_ctx);
            if (self.fns.render_context_render)(render_ctx, params.as_mut_ptr()) >= 0 {
                (self.fns.render_context_report_swap)(render_ctx);
            }
        }
    }

    pub fn destroy_render_context(&self) {
        let mut render = self.render.borrow_mut();
        if !render.ctx.is_null() {
            unsafe {
                (self.fns.render_context_set_update_callback)(render.ctx, None, ptr::null_mut());
                (self.fns.render_context_free)(render.ctx);
            }
            render.ctx = ptr::null_mut();
        }
        render.cb = None;
    }

    fn command(&self, args: &[&str]) -> Result<(), String> {
        let mut cstrings = Vec::with_capacity(args.len());
        for arg in args {
            cstrings.push(CString::new(*arg).map_err(|e| e.to_string())?);
        }
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());

        let rc = unsafe { (self.fns.command)(self.handle, ptrs.as_mut_ptr()) };
        if rc < 0 {
            Err(Self::err_msg(self.fns, rc))
        } else {
            Ok(())
        }
    }

    fn set_prop_string(&self, name: &str, value: &str) {
        if let (Ok(cn), Ok(cv)) = (CString::new(name), CString::new(value)) {
            unsafe {
                (self.fns.set_property_string)(self.handle, cn.as_ptr(), cv.as_ptr());
            }
        }
    }

    fn set_prop_flag(&self, name: &str, value: bool) {
        if let Ok(cn) = CString::new(name) {
            let mut flag: c_int = if value { 1 } else { 0 };
            unsafe {
                (self.fns.set_property)(
                    self.handle,
                    cn.as_ptr(),
                    MPV_FORMAT_FLAG,
                    (&mut flag as *mut c_int).cast(),
                );
            }
        }
    }

    fn set_prop_double(&self, name: &str, value: f64) {
        if let Ok(cn) = CString::new(name) {
            let mut val: c_double = value;
            unsafe {
                (self.fns.set_property)(
                    self.handle,
                    cn.as_ptr(),
                    MPV_FORMAT_DOUBLE,
                    (&mut val as *mut c_double).cast(),
                );
            }
        }
    }

    fn get_prop_flag(&self, name: &str) -> Option<bool> {
        let cn = CString::new(name).ok()?;
        let mut flag: c_int = 0;
        let rc = unsafe {
            (self.fns.get_property)(
                self.handle,
                cn.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut flag as *mut c_int).cast(),
            )
        };
        if rc < 0 { None } else { Some(flag != 0) }
    }

    fn get_prop_i64(&self, name: &str) -> Option<i64> {
        let cn = CString::new(name).ok()?;
        let mut val: i64 = 0;
        let rc = unsafe {
            (self.fns.get_property)(
                self.handle,
                cn.as_ptr(),
                MPV_FORMAT_INT64,
                (&mut val as *mut i64).cast(),
            )
        };
        if rc < 0 { None } else { Some(val) }
    }

    fn get_prop_double(&self, name: &str) -> Option<f64> {
        let cn = CString::new(name).ok()?;
        let mut val: c_double = 0.0;
        let rc = unsafe {
            (self.fns.get_property)(
                self.handle,
                cn.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut c_double).cast(),
            )
        };
        if rc < 0 { None } else { Some(val) }
    }

    fn get_prop_string(&self, name: &str) -> Option<String> {
        let cn = CString::new(name).ok()?;
        let ptr = unsafe { (self.fns.get_property_string)(self.handle, cn.as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
        unsafe { (self.fns.free)(ptr.cast()) };
        Some(s)
    }

    pub fn current_path(&self) -> Option<String> {
        self.get_prop_string("path")
    }

    pub fn load_file(&self, uri_or_path: &str) -> Result<(), String> {
        self.command(&["loadfile", uri_or_path, "replace"])
    }

    pub fn add_subtitle(&self, path: &str, select: bool) -> Result<(), String> {
        let mode = if select { "select" } else { "auto" };
        self.command(&["sub-add", path, mode])?;
        if select {
            self.set_prop_string("sub-visibility", "yes");
        }
        Ok(())
    }

    pub fn set_paused(&self, paused: bool) {
        self.set_prop_flag("pause", paused);
    }

    pub fn is_paused(&self) -> bool {
        self.get_prop_flag("pause").unwrap_or(true)
    }

    pub fn seek_absolute(&self, secs: f64) {
        let target = secs.max(0.0);
        let target_str = format!("{target:.3}");
        let _ = self.command(&["seek", &target_str, "absolute"]);
    }

    pub fn seek_relative(&self, delta_secs: f64) {
        let delta_str = format!("{delta_secs:.3}");
        let _ = self.command(&["seek", &delta_str, "relative"]);
    }

    pub fn position(&self) -> f64 {
        self.get_prop_double("time-pos").unwrap_or(0.0).max(0.0)
    }

    pub fn duration(&self) -> f64 {
        self.get_prop_double("duration").unwrap_or(0.0).max(0.0)
    }

    pub fn set_volume(&self, volume_0_to_1: f64) {
        let pct = (volume_0_to_1.clamp(0.0, 1.0)) * 100.0;
        self.set_prop_double("volume", pct);
    }

    #[cfg(test)]
    pub fn volume(&self) -> f64 {
        self.get_prop_double("volume").unwrap_or(0.0) / 100.0
    }

    pub fn set_muted(&self, muted: bool) {
        self.set_prop_flag("mute", muted);
    }

    #[cfg(test)]
    pub fn is_muted(&self) -> bool {
        self.get_prop_flag("mute").unwrap_or(false)
    }

    pub fn set_loop_file(&self, enabled: bool) {
        self.set_prop_string("loop-file", if enabled { "inf" } else { "no" });
    }

    pub fn set_speed(&self, speed: f64) {
        self.set_prop_double("speed", speed.clamp(0.25, 4.0));
    }

    #[cfg(test)]
    pub fn speed(&self) -> f64 {
        self.get_prop_double("speed").unwrap_or(1.0)
    }

    pub fn reset_tracks_to_auto(&self) {
        self.set_prop_string("aid", "auto");
        self.set_prop_string("sid", "auto");
        self.set_prop_string("sub-visibility", "yes");
    }

    pub fn set_audio_track(&self, id: i64) {
        self.set_prop_string("aid", &id.to_string());
    }

    pub fn set_subtitle_track(&self, id: Option<i64>) {
        match id {
            Some(track_id) => {
                self.set_prop_string("sid", &track_id.to_string());
                self.set_prop_string("sub-visibility", "yes");
            }
            None => {
                self.set_prop_string("sid", "no");
                self.set_prop_string("sub-visibility", "no");
            }
        }
    }

    pub fn tracks(&self) -> Vec<TrackInfo> {
        let count = self.get_prop_i64("track-list/count").unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..count {
            let kind_str = self.get_prop_string(&format!("track-list/{i}/type"));
            let kind = match kind_str.as_deref() {
                Some("audio") => TrackKind::Audio,
                Some("sub") => TrackKind::Subtitle,
                _ => continue,
            };
            let Some(id) = self.get_prop_i64(&format!("track-list/{i}/id")) else {
                continue;
            };
            let title = self.get_prop_string(&format!("track-list/{i}/title"));
            let lang = self.get_prop_string(&format!("track-list/{i}/lang"));
            let selected = self
                .get_prop_flag(&format!("track-list/{i}/selected"))
                .unwrap_or(false);
            let external = self
                .get_prop_flag(&format!("track-list/{i}/external"))
                .unwrap_or(false);
            out.push(TrackInfo {
                id,
                kind,
                title,
                lang,
                selected,
                external,
            });
        }
        out
    }

    pub fn screenshot_to_file(&self, path: &str) -> Result<(), String> {
        self.command(&["screenshot-to-file", path, "subtitles"])
    }

    pub fn poll_event(&self) -> Option<MpvEvent> {
        let ev_ptr = unsafe { (self.fns.wait_event)(self.handle, 0.0) };
        if ev_ptr.is_null() {
            return None;
        }
        let ev = unsafe { &*ev_ptr };
        match ev.event_id {
            MPV_EVENT_NONE => None,
            MPV_EVENT_FILE_LOADED => Some(MpvEvent::FileLoaded),
            MPV_EVENT_SHUTDOWN => Some(MpvEvent::Shutdown),
            MPV_EVENT_END_FILE => {
                if ev.data.is_null() {
                    return None;
                }
                let end = unsafe { &*(ev.data as *const MpvEventEndFile) };
                if end.reason == MPV_END_FILE_REASON_EOF {
                    Some(MpvEvent::EndOfFile)
                } else if end.reason == MPV_END_FILE_REASON_ERROR {
                    Some(MpvEvent::Error(Self::err_msg(self.fns, end.error)))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        self.destroy_render_context();
        if !self.handle.is_null() {
            unsafe {
                (self.fns.terminate_destroy)(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static MPV_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn mpv_recovers_if_locale_was_changed_after_initial_setup() {
        let _guard = MPV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        ensure_c_numeric_locale();
        unsafe {
            setlocale(LC_NUMERIC, c"en_US.UTF-8".as_ptr());
        }
        let player = MpvPlayer::new();
        assert!(
            player.is_ok(),
            "MpvPlayer::new should reset LC_NUMERIC=C even if changed later: {:?}",
            player.err()
        );
    }

    #[test]
    fn mpv_loads_and_supports_core_properties() {
        let _guard = MPV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let player = MpvPlayer::new().expect("libmpv should initialize");
        assert!(player.client_api_version() >= ((1 << 16) | 109));

        player.set_speed(1.5);
        assert!((player.speed() - 1.5).abs() < 0.01);

        player.set_paused(true);
        assert!(player.is_paused());
        player.set_paused(false);
        assert!(!player.is_paused());

        player.set_volume(0.65);
        assert!((player.volume() - 0.65).abs() < 0.02);

        player.set_muted(true);
        assert!(player.is_muted());
        player.set_muted(false);
        assert!(!player.is_muted());

        player.set_loop_file(true);
        player.set_audio_track(2);
        player.set_subtitle_track(None);
        player.reset_tracks_to_auto();
        assert_eq!(player.get_prop_string("aid").as_deref(), Some("auto"));
        assert_eq!(player.get_prop_string("sid").as_deref(), Some("auto"));
        assert_eq!(
            player.get_prop_string("sub-visibility").as_deref(),
            Some("yes")
        );
        assert_eq!(
            player.get_prop_string("screenshot-format").as_deref(),
            Some("png")
        );

        assert!(player.tracks().is_empty());
        assert_eq!(player.poll_event(), None);

        let shared = std::rc::Rc::new(player);
        assert!(!shared.has_render_context());
        shared.destroy_render_context();
        assert!(!shared.has_render_context());
    }

    #[test]
    fn mpv_loads_real_media_switches_tracks_and_loads_external_subtitles() {
        let _guard = MPV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::fs;
        use std::path::PathBuf;
        use std::process::Command;
        use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("fedora_player_mpv_it_{nanos}"));
        fs::create_dir_all(&dir).unwrap();

        let emb_srt = dir.join("embedded.srt");
        let ext_srt = dir.join("sample.fr.srt");
        let video = dir.join("sample.mkv");
        fs::write(&emb_srt, "1\n00:00:00,000 --> 00:00:01,500\nHello embedded\n").unwrap();
        fs::write(&ext_srt, "1\n00:00:00,000 --> 00:00:01,500\nBonjour externe\n").unwrap();

        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=160x120:d=1.5:r=15",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1.5",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=880:duration=1.5",
                "-i",
                emb_srt.to_str().unwrap(),
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-map",
                "2:a",
                "-map",
                "3:s",
                "-c:v",
                "libvpx",
                "-c:a",
                "libvorbis",
                "-c:s",
                "srt",
                "-metadata:s:a:0",
                "language=eng",
                "-metadata:s:a:0",
                "title=English",
                "-metadata:s:a:1",
                "language=jpn",
                "-metadata:s:a:1",
                "title=Japanese",
                "-metadata:s:s:0",
                "language=eng",
                "-metadata:s:s:0",
                "title=English Sub",
                video.to_str().unwrap(),
            ])
            .status()
            .expect("ffmpeg should be available for integration test");
        assert!(status.success(), "ffmpeg muxing sample.mkv failed");

        let player = MpvPlayer::new().expect("libmpv should initialize");
        player.set_prop_string("ao", "null");
        player.set_prop_string("vo", "null");
        player.set_paused(true);
        player
            .load_file(video.to_str().unwrap())
            .expect("load_file should succeed");

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut loaded = false;
        while Instant::now() < deadline {
            if let Some(ev) = player.poll_event() {
                match ev {
                    MpvEvent::FileLoaded => {
                        loaded = true;
                        break;
                    }
                    MpvEvent::Error(e) => panic!("unexpected mpv error: {e}"),
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(loaded, "mpv should emit FileLoaded for real mkv");
        assert!(player.duration() > 1.0);

        // Verify audio tracks and switching
        let tracks = player.tracks();
        let audio_tracks: Vec<_> = tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Audio)
            .collect();
        assert_eq!(audio_tracks.len(), 2);
        player.set_audio_track(audio_tracks[1].id);
        std::thread::sleep(Duration::from_millis(50));
        let audio_after = player.tracks();
        assert!(
            audio_after
                .iter()
                .any(|t| t.kind == TrackKind::Audio && t.id == audio_tracks[1].id && t.selected)
        );

        // Verify external subtitle loading and toggling off
        player
            .add_subtitle(ext_srt.to_str().unwrap(), true)
            .expect("add_subtitle should succeed");
        std::thread::sleep(Duration::from_millis(50));
        let subs: Vec<_> = player
            .tracks()
            .into_iter()
            .filter(|t| t.kind == TrackKind::Subtitle)
            .collect();
        assert_eq!(subs.len(), 2);
        assert!(subs.iter().any(|t| t.external && t.selected));

        player.set_subtitle_track(None);
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            player
                .tracks()
                .into_iter()
                .filter(|t| t.kind == TrackKind::Subtitle)
                .all(|t| !t.selected)
        );

        // Verify seeking updates position
        player.seek_absolute(0.8);
        std::thread::sleep(Duration::from_millis(100));
        assert!(player.position() >= 0.4);

        // Verify EndOfFile triggers when playing to end
        player.set_paused(false);
        let eof_deadline = Instant::now() + Duration::from_secs(5);
        let mut got_eof = false;
        while Instant::now() < eof_deadline {
            if let Some(MpvEvent::EndOfFile) = player.poll_event() {
                got_eof = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(got_eof, "mpv should emit EndOfFile at end of video");

        let _ = fs::remove_dir_all(PathBuf::from(dir));
    }
}
