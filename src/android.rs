//! Android NativeActivity entry point (spec-361).
//!
//! The tablet target keeps the full desktop sidebar/content layout; the phone
//! layout is a later, separate adaptation. NativeActivity avoids a WebView or
//! Java UI layer.

use winit::platform::android::activity::AndroidApp;

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};

use accesskit_android::InjectingAdapter;
use accesskit_android::jni::{
    self as android_jni, JavaVM, jni_sig, jni_str, objects::JClass, objects::JObject,
};
use egui::accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};

static INSET_LEFT: AtomicI32 = AtomicI32::new(0);
static INSET_TOP: AtomicI32 = AtomicI32::new(0);
static INSET_RIGHT: AtomicI32 = AtomicI32::new(0);
static INSET_BOTTOM: AtomicI32 = AtomicI32::new(0);
static KEYBOARD_OPENED: AtomicBool = AtomicBool::new(false);

/// Called by the Android `IonActivity` shell with window safe-area insets in
/// physical pixels. The UI filters these into egui safe-area insets so system
/// bars and cutouts never cover app chrome (spec 0675).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ionofnotes_app_IonActivity_onInsetsChanged(
    _env: *mut core::ffi::c_void,
    _class: *mut core::ffi::c_void,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    INSET_LEFT.store(left.max(0), Ordering::Relaxed);
    INSET_TOP.store(top.max(0), Ordering::Relaxed);
    INSET_RIGHT.store(right.max(0), Ordering::Relaxed);
    let bottom = bottom.max(0);
    let previous_bottom = INSET_BOTTOM.swap(bottom, Ordering::Relaxed);
    if bottom > previous_bottom + 100 {
        KEYBOARD_OPENED.store(true, Ordering::Relaxed);
    }
}

/// True once after the soft keyboard opened so the page can bring the focused
/// block above the keyboard (spec 0679).
pub(crate) fn take_keyboard_opened() -> bool {
    KEYBOARD_OPENED.swap(false, Ordering::Relaxed)
}

pub(crate) fn clear_keyboard_opened() {
    KEYBOARD_OPENED.store(false, Ordering::Relaxed);
}

/// Whether the bottom safe-area inset looks like a soft keyboard rather than
/// only the navigation bar.
pub(crate) fn keyboard_visible() -> bool {
    INSET_BOTTOM.load(Ordering::Relaxed) > 200
}

pub(crate) fn safe_area_insets(pixels_per_point: f32) -> egui::SafeAreaInsets {
    let scale = if pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let left = INSET_LEFT.load(Ordering::Relaxed) as f32 / scale;
    let right = INSET_RIGHT.load(Ordering::Relaxed) as f32 / scale;
    let top = INSET_TOP.load(Ordering::Relaxed) as f32 / scale;
    let bottom = INSET_BOTTOM.load(Ordering::Relaxed) as f32 / scale;
    egui::SafeAreaInsets(egui::epaint::MarginF32 {
        left,
        right,
        top,
        bottom,
    })
}

/// Android entry point exported from the `cdylib` and called by NativeActivity.
#[allow(improper_ctypes_definitions)]
#[unsafe(no_mangle)]
pub extern "C" fn android_main(app: AndroidApp) {
    if let Some(path) = app.internal_data_path() {
        match crate::app::platform::prepare_data_directory(&path) {
            Ok(()) => {
                // SAFETY: called once at process start before worker threads are spawned.
                unsafe {
                    std::env::set_var("ION_OF_NOTES_DATA_DIR", &path);
                }
            }
            Err(error) => {
                eprintln!(
                    "ion-of-notes Android data directory {} is unavailable: {error}",
                    path.display()
                );
            }
        }
    }
    let mut options = eframe::NativeOptions {
        android_app: Some(app),
        viewport: egui::ViewportBuilder::default()
            .with_title("ion-of-notes")
            .with_decorations(false),
        ..Default::default()
    };
    // OpenGL ES keeps presenting frames on the Android emulator. Its Vulkan
    // backend can present the first frame and then leave the UI frozen.
    // Emulator/SwiftShader adapters can report limits below wgpu's desktop
    // defaults (for example uniform buffer binding size). Request exactly the
    // adapter-supported limits instead of failing device creation.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = eframe::wgpu::Backends::GL;
        setup.instance_descriptor.flags = eframe::wgpu::InstanceFlags::empty();
        setup.device_descriptor = std::sync::Arc::new(|adapter| {
            let supported = adapter.limits();
            eframe::wgpu::DeviceDescriptor {
                label: Some("egui wgpu device (android)"),
                required_limits: eframe::wgpu::Limits {
                    max_texture_dimension_2d: supported.max_texture_dimension_2d.min(8192),
                    ..supported
                },
                ..Default::default()
            }
        });
    }
    let creator: eframe::AppCreator<'_> = Box::new(|cc| {
        let mut app = crate::ui::IonOfNotesApp::new(cc, None);
        // Restore a remembered server session on cold start just like the
        // desktop entry point (spec 0679).
        app.resume_saved_server();
        Ok(Box::new(app) as Box<dyn eframe::App>)
    });
    if let Err(error) = eframe::run_native("ion-of-notes", options, creator) {
        eprintln!("ion-of-notes Android startup failed: {error}");
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ImeEvent {
    Preedit(String),
    Commit(String),
    Backspace,
}

fn ime_events() -> &'static Mutex<Vec<ImeEvent>> {
    static EVENTS: OnceLock<Mutex<Vec<ImeEvent>>> = OnceLock::new();
    EVENTS.get_or_init(|| Mutex::new(Vec::new()))
}

fn ime_context() -> &'static Mutex<Option<egui::Context>> {
    static CONTEXT: OnceLock<Mutex<Option<egui::Context>>> = OnceLock::new();
    CONTEXT.get_or_init(|| Mutex::new(None))
}

pub(crate) fn install_ime_context(ctx: &egui::Context) {
    if let Ok(mut guard) = ime_context().lock()
        && guard.is_none()
    {
        *guard = Some(ctx.clone());
    }
}

pub(crate) fn drain_ime_events() -> Vec<ImeEvent> {
    ime_events()
        .lock()
        .map(|mut guard| std::mem::take(&mut *guard))
        .unwrap_or_default()
}

fn push_ime_event(event: ImeEvent) {
    if let Ok(mut guard) = ime_events().lock() {
        guard.push(event);
    }
    if let Ok(guard) = ime_context().lock()
        && let Some(ctx) = guard.as_ref()
    {
        ctx.request_repaint();
    }
}

unsafe fn jstring_to_string(env: *mut jni_sys::JNIEnv, value: jni_sys::jstring) -> String {
    if env.is_null() || value.is_null() {
        return String::new();
    }
    let table = unsafe { &**env };
    let v1_1 = unsafe { table.v1_1 };
    let get = v1_1.GetStringUTFChars;
    let release = v1_1.ReleaseStringUTFChars;
    let chars = unsafe { get(env, value, std::ptr::null_mut()) };
    if chars.is_null() {
        return String::new();
    }
    let text = unsafe { std::ffi::CStr::from_ptr(chars) }
        .to_string_lossy()
        .into_owned();
    unsafe { release(env, value, chars) };
    text
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ionofnotes_app_IonActivity_onImePreedit(
    env: *mut jni_sys::JNIEnv,
    _class: jni_sys::jclass,
    text: jni_sys::jstring,
) {
    push_ime_event(ImeEvent::Preedit(unsafe { jstring_to_string(env, text) }));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ionofnotes_app_IonActivity_onImeCommit(
    env: *mut jni_sys::JNIEnv,
    _class: jni_sys::jclass,
    text: jni_sys::jstring,
) {
    push_ime_event(ImeEvent::Commit(unsafe { jstring_to_string(env, text) }));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ionofnotes_app_IonActivity_onImeBackspace(
    _env: *mut jni_sys::JNIEnv,
    _class: jni_sys::jclass,
) {
    push_ime_event(ImeEvent::Backspace);
}

static ION_ACTIVITY_CLASS: std::sync::atomic::AtomicPtr<std::ffi::c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ionofnotes_app_IonActivity_onNativeReady(
    env: *mut jni_sys::JNIEnv,
    class: jni_sys::jclass,
) {
    if class.is_null() || !ION_ACTIVITY_CLASS.load(Ordering::Relaxed).is_null() {
        return;
    }
    let table = unsafe { &**env };
    let v1_1 = unsafe { table.v1_1 };
    let global = unsafe { (v1_1.NewGlobalRef)(env, class) };
    if !global.is_null() {
        ION_ACTIVITY_CLASS.store(global.cast(), Ordering::Relaxed);
    }
}

static KEYBOARD_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Ask the next frame to reopen the Android soft keyboard after egui-winit has
/// applied its own IME visibility for the tap frame (spec 0679).
pub(crate) fn request_keyboard() {
    KEYBOARD_REQUESTED.store(true, Ordering::Relaxed);
}

fn take_keyboard_request() -> bool {
    KEYBOARD_REQUESTED.swap(false, Ordering::Relaxed)
}

pub(crate) fn show_keyboard_if_requested(ctx: &egui::Context) {
    if ctx.egui_wants_keyboard_input() && take_keyboard_request() {
        show_keyboard();
    }
}

fn jni_env() -> Option<*mut jni_sys::JNIEnv> {
    let context = ndk_context::android_context();
    let vm = context.vm().cast::<jni_sys::JavaVM>();
    if vm.is_null() {
        return None;
    }
    let vm_table = unsafe { &**vm };
    let invoke = unsafe { vm_table.v1_2 };
    let mut raw_env: *mut std::ffi::c_void = std::ptr::null_mut();
    let get_env = unsafe { (invoke.GetEnv)(vm, &mut raw_env, jni_sys::JNI_VERSION_1_6) };
    if get_env != 0 || raw_env.is_null() {
        let attach =
            unsafe { (invoke.AttachCurrentThread)(vm, &mut raw_env, std::ptr::null_mut()) };
        if attach != 0 || raw_env.is_null() {
            return None;
        }
    }
    Some(raw_env.cast::<jni_sys::JNIEnv>())
}

fn ion_activity_class() -> Option<jni_sys::jclass> {
    let class = ION_ACTIVITY_CLASS
        .load(Ordering::Relaxed)
        .cast::<jni_sys::_jobject>();
    (!class.is_null()).then_some(class)
}

fn show_keyboard() {
    let Some(env) = jni_env() else {
        return;
    };
    let Some(class) = ion_activity_class() else {
        return;
    };
    let table = unsafe { &**env };
    let v1_6 = unsafe { table.v1_6 };
    let method_name = b"showKeyboardFromNative\0";
    let signature = b"()V\0";
    let method = unsafe {
        (v1_6.GetStaticMethodID)(
            env,
            class,
            method_name.as_ptr().cast(),
            signature.as_ptr().cast(),
        )
    };
    if !method.is_null() {
        unsafe { (v1_6.CallStaticVoidMethod)(env, class, method) };
    }
}

/// App-specific external files directory used for Android workspace exports
/// so the result can be inspected or pulled with `adb` (spec 0679).
pub(crate) fn external_files_dir() -> Option<String> {
    let env = jni_env()?;
    let class = ion_activity_class()?;
    let table = unsafe { &**env };
    let v1_6 = unsafe { table.v1_6 };
    let method_name = b"externalFilesDirFromNative\0";
    let signature = b"()Ljava/lang/String;\0";
    let method = unsafe {
        (v1_6.GetStaticMethodID)(
            env,
            class,
            method_name.as_ptr().cast(),
            signature.as_ptr().cast(),
        )
    };
    if method.is_null() {
        return None;
    }
    let value = unsafe { (v1_6.CallStaticObjectMethodA)(env, class, method, std::ptr::null()) };
    if value.is_null() {
        return None;
    }
    let text = unsafe { jstring_to_string(env, value) };
    (!text.is_empty()).then_some(text)
}

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(
        prio: i32,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> i32;
}

fn log_accessibility(message: &str) {
    let tag = c"ionaccessibility";
    let text = std::ffi::CString::new(message).unwrap_or_default();
    unsafe { __android_log_write(4, tag.as_ptr(), text.as_ptr()) };
}

static ACCESSIBILITY_INSTALLED: AtomicBool = AtomicBool::new(false);
static ACCESSIBILITY_INSTALLING: AtomicBool = AtomicBool::new(false);
static ACCESSIBILITY_ACTIVE: AtomicBool = AtomicBool::new(false);
static ACCESSIBILITY_ADAPTER: Mutex<Option<InjectingAdapter>> = Mutex::new(None);
static ACCESSIBILITY_ACTIONS: Mutex<Vec<ActionRequest>> = Mutex::new(Vec::new());

fn request_repaint() {
    if let Ok(guard) = ime_context().lock()
        && let Some(ctx) = guard.as_ref()
    {
        ctx.request_repaint();
    }
}

struct AndroidActivationHandler;

impl ActivationHandler for AndroidActivationHandler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        ACCESSIBILITY_ACTIVE.store(true, Ordering::Relaxed);
        request_repaint();
        None
    }
}

struct AndroidActionHandler;

impl ActionHandler for AndroidActionHandler {
    fn do_action(&mut self, request: ActionRequest) {
        if let Ok(mut queue) = ACCESSIBILITY_ACTIONS.lock() {
            queue.push(request);
        }
        request_repaint();
    }
}

/// Install the AccessKit Android accessibility delegate on the NativeActivity
/// content view (spec 0680). Retries harmlessly until the Java view exists.
pub(crate) fn ensure_accessibility_bridge() {
    if ACCESSIBILITY_INSTALLED.load(Ordering::Acquire)
        || ACCESSIBILITY_INSTALLING.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let installed = (|| {
        let context = ndk_context::android_context();
        let vm = unsafe { JavaVM::from_raw(context.vm().cast()) };
        let result = vm.attach_current_thread(|env| -> android_jni::errors::Result<bool> {
            let class_ref = ION_ACTIVITY_CLASS.load(Ordering::Relaxed);
            if class_ref.is_null() {
                return Ok(false);
            }
            let class_obj = unsafe { JObject::from_raw(env, class_ref.cast()) };
            let class = env.cast_local::<JClass>(class_obj)?;
            let host = env
                .call_static_method(
                    &class,
                    jni_str!(jni = android_jni, "accessibilityHostView"),
                    jni_sig!(jni = android_jni, "()Landroid/view/View;"),
                    &[],
                )?
                .l()?;
            if host.is_null() {
                log_accessibility("accessibility host view is not ready");
                return Ok(false);
            }
            let adapter =
                InjectingAdapter::new(env, &host, AndroidActivationHandler, AndroidActionHandler);
            if let Ok(mut guard) = ACCESSIBILITY_ADAPTER.lock() {
                *guard = Some(adapter);
            }
            Ok(true)
        });
        if let Err(error) = &result {
            log_accessibility(&format!("accessibility bridge JNI error: {error}"));
        }
        matches!(result, Ok(true))
    })();
    if installed {
        log_accessibility("accessibility bridge installed");
    }
    ACCESSIBILITY_INSTALLED.store(installed, Ordering::Release);
    ACCESSIBILITY_INSTALLING.store(false, Ordering::Release);
}

pub(crate) fn drain_accessibility_actions() -> Vec<ActionRequest> {
    ACCESSIBILITY_ACTIONS
        .lock()
        .map(|mut queue| std::mem::take(&mut *queue))
        .unwrap_or_default()
}

pub(crate) fn update_accessibility_tree(app: &crate::ui::IonOfNotesApp, ctx: &egui::Context) {
    if !ACCESSIBILITY_ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let tree = app.accessibility_tree(ctx.content_rect(), ctx.pixels_per_point());
    if let Ok(mut guard) = ACCESSIBILITY_ADAPTER.lock()
        && let Some(adapter) = guard.as_mut()
    {
        adapter.update_if_active(|| tree);
    }
}
