//! Tests for PNG screenshot output (public API only).

mod common;

use common::{remove, temp_path};
use egui::{Color32, ColorImage};
use ion_of_notes::screenshot;

fn sample() -> ColorImage {
    ColorImage::new(
        [2, 1],
        vec![
            Color32::from_rgba_unmultiplied(1, 2, 3, 255),
            Color32::from_rgba_unmultiplied(250, 120, 30, 255),
        ],
    )
}

#[test]
fn color_image_to_rgba_preserves_pixels_and_size() {
    let (rgba, w, h) = screenshot::color_image_to_rgba(&sample());
    assert_eq!((w, h), (2, 1));
    assert_eq!(rgba, vec![1, 2, 3, 255, 250, 120, 30, 255]);
}

#[test]
fn write_png_produces_readable_png_with_right_dimensions() {
    let path = temp_path("write", "png");
    remove(&path);
    screenshot::write_png(&path, &sample()).unwrap();
    let decoded = image::open(&path).unwrap().into_rgba8();
    assert_eq!(decoded.dimensions(), (2, 1));
    assert_eq!(decoded.get_pixel(0, 0).0, [1, 2, 3, 255]);
    assert_eq!(decoded.get_pixel(1, 0).0, [250, 120, 30, 255]);
    remove(&path);
}

#[test]
fn capture_native_desktop_visual_matrix() {
    use std::process::Command;
    use std::time::{Duration, Instant};

    if std::env::var_os("ION_OF_NOTES_VISUAL_MATRIX").as_deref() != Some(std::ffi::OsStr::new("1"))
    {
        return;
    }

    let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/visual-matrix")
        .join(std::process::id().to_string());
    for (locale, surface) in [
        ("en", "empty-block"),
        ("pt-BR", "settings-general"),
        ("eo", "iconpicker"),
        ("en", "customize-sidebar"),
        ("pt-BR", "settings-people"),
        ("en", "settings-server"),
        #[cfg(debug_assertions)]
        ("eo", "component-gallery"),
    ] {
        let name = format!("{locale}-{surface}");
        let profile = common::temp_dir(&name);
        let png = output.join(format!("{name}.png"));
        let mut child = Command::new(env!("CARGO_BIN_EXE_ion-of-notes"))
            .args(["--screenshot"])
            .arg(&png)
            .env("LOCALAPPDATA", &profile)
            .env("ION_OF_NOTES_SHOW", surface)
            .env("ION_OF_NOTES_LOCALE", locale)
            .spawn()
            .unwrap();

        let deadline = Instant::now() + Duration::from_secs(45);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("desktop capture timed out for {name}");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert!(status.success(), "capture failed for {name}: {status}");
        let image = image::open(&png).expect("captured PNG").to_rgb8();
        assert!(image.width() >= 600 && image.height() >= 400, "{name}");
        let first = image.get_pixel(0, 0);
        assert!(
            image
                .pixels()
                .filter(|pixel| *pixel != first)
                .take(100)
                .count()
                >= 100,
            "{name} is blank"
        );
        let data = profile.join("ion-of-notes");
        for name in ["workspace.json", "workspaces.json", "collab.json"] {
            common::remove(&data.join(name));
        }
        let _ = std::fs::remove_dir_all(data);
        let _ = std::fs::remove_dir_all(profile);
    }
}
