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
        ("pt-BR", "settings"),
        ("en", "assistant-chat"),
        ("pt-BR", "settings-general"),
        ("eo", "iconpicker"),
        ("en", "customize-sidebar"),
        ("pt-BR", "settings-people"),
        ("en", "settings-server"),
        ("en", "workspace"),
        ("en", "storage-recovery"),
        ("en", "video-viewer"),
        ("pt-BR", "video-viewer"),
        ("eo", "video-viewer"),
        #[cfg(debug_assertions)]
        ("eo", "component-gallery"),
    ] {
        let name = format!("{locale}-{surface}");
        let profile = common::temp_dir(&name);
        let png = output.join(format!("{name}.png"));
        let data = profile.join("ion-of-notes");
        if matches!(surface, "workspace" | "video-viewer") {
            let mut workspace = ion_of_notes::model::Workspace::seed("Visual matrix");
            workspace
                .file_uploads
                .push(ion_of_notes::model::FileUpload {
                    object: "file_upload".into(),
                    id: "visual-matrix-video".into(),
                    created_time: "2026-12-19T00:00:00Z".into(),
                    last_edited_time: "2026-12-19T00:00:00Z".into(),
                    expiry_time: None,
                    status: ion_of_notes::model::UploadStatus::Uploaded,
                    completed: true,
                    filename: Some("Workspace tour.mp4".into()),
                    content_type: Some("video/mp4".into()),
                    content_length: Some(1_200_000),
                    upload_url: None,
                    complete_url: None,
                    created_by: None,
                    page_id: Some("p-home".into()),
                });
            std::fs::create_dir_all(&data).unwrap();
            std::fs::write(
                data.join("workspace.json"),
                serde_json::to_vec(&workspace).unwrap(),
            )
            .unwrap();
        }
        let invalid_database = b"desktop smoke fixture: invalid SQLite";
        let database = data.join("ion-of-notes.sqlite3");
        if surface == "storage-recovery" {
            std::fs::create_dir_all(&data).unwrap();
            std::fs::write(&database, invalid_database).unwrap();
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_ion-of-notes"))
            .args(["--screenshot"])
            .arg(&png)
            .env("ION_OF_NOTES_DATA_DIR", &profile)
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
        if surface == "storage-recovery" {
            assert_eq!(std::fs::read(&database).unwrap(), invalid_database);
        }
        for name in ["workspace.json", "workspaces.json", "collab.json"] {
            common::remove(&data.join(name));
        }
        let _ = std::fs::remove_dir_all(data);
        let _ = std::fs::remove_dir_all(profile);
    }

    let workspace = image::open(output.join("en-workspace.png"))
        .unwrap()
        .to_rgb8();
    let viewer = image::open(output.join("en-video-viewer.png"))
        .unwrap()
        .to_rgb8();
    assert_eq!(workspace.dimensions(), viewer.dimensions());
    assert!(
        workspace
            .pixels()
            .zip(viewer.pixels())
            .filter(|(before, after)| before != after)
            .take(1_000)
            .count()
            >= 1_000,
        "opening the native video viewer did not change the capture"
    );
}
