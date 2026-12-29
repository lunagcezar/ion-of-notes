//! Android NativeActivity entry point (spec-361).
//!
//! The tablet target keeps the full desktop sidebar/content layout; the phone
//! layout is a later, separate adaptation. NativeActivity avoids a WebView or
//! Java UI layer.

use winit::platform::android::activity::AndroidApp;

use std::sync::atomic::{AtomicI32, Ordering};

static INSET_LEFT: AtomicI32 = AtomicI32::new(0);
static INSET_TOP: AtomicI32 = AtomicI32::new(0);
static INSET_RIGHT: AtomicI32 = AtomicI32::new(0);
static INSET_BOTTOM: AtomicI32 = AtomicI32::new(0);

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
    INSET_BOTTOM.store(bottom.max(0), Ordering::Relaxed);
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
        let app = crate::ui::IonOfNotesApp::new(cc, None);
        Ok(Box::new(app) as Box<dyn eframe::App>)
    });
    if let Err(error) = eframe::run_native("ion-of-notes", options, creator) {
        eprintln!("ion-of-notes Android startup failed: {error}");
    }
}
