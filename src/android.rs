//! Android NativeActivity entry point (spec-361).
//!
//! The tablet target keeps the full desktop sidebar/content layout; the phone
//! layout is a later, separate adaptation. NativeActivity avoids a WebView or
//! Java UI layer.

use winit::platform::android::activity::AndroidApp;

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
    let options = eframe::NativeOptions {
        android_app: Some(app),
        viewport: egui::ViewportBuilder::default()
            .with_title("ion-of-notes")
            .with_decorations(false),
        ..Default::default()
    };
    let creator: eframe::AppCreator<'_> = Box::new(|cc| {
        let app = crate::ui::IonOfNotesApp::new(cc, None);
        Ok(Box::new(app) as Box<dyn eframe::App>)
    });
    if let Err(error) = eframe::run_native("ion-of-notes", options, creator) {
        eprintln!("ion-of-notes Android startup failed: {error}");
    }
}
