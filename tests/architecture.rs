//! Guard the architecture rules most likely to regress during local edits.

use std::path::Path;

fn check_sources(path: &Path, check: &impl Fn(&Path, &str)) {
    if path.is_dir() {
        for entry in path.read_dir().unwrap() {
            check_sources(&entry.unwrap().path(), check);
        }
    } else if path.extension().is_some_and(|extension| extension == "rs") {
        let source = std::fs::read_to_string(path).unwrap();
        check(path, &source);
    }
}

#[test]
fn domain_and_store_keep_desktop_dependencies_out() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (layer, forbidden) in [
        (
            "model",
            &[
                "egui::",
                "eframe::",
                "crate::ui",
                "crate::store",
                "crate::server",
            ][..],
        ),
        ("store", &["egui::", "eframe::", "crate::ui"][..]),
    ] {
        for path in [format!("src/{layer}.rs"), format!("src/{layer}")] {
            check_sources(&root.join(path), &|path, source| {
                for line in source
                    .lines()
                    .filter(|line| !line.trim_start().starts_with("//"))
                {
                    for import in forbidden {
                        assert!(
                            !line.contains(import),
                            "{} refers to {import}",
                            path.display()
                        );
                    }
                }
            });
        }
    }
}

#[test]
fn shared_controls_use_palette_and_spacing_tokens() {
    for (name, source) in [
        ("controls", include_str!("../src/ui/widgets/controls.rs")),
        ("forms", include_str!("../src/ui/widgets/forms.rs")),
    ] {
        for line in source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            assert!(!line.contains("Color32::from_rgb"), "{name}: {line}");
            if line.contains("spacing_mut().item_spacing")
                && let Some((_, value)) = line.split_once('=')
            {
                assert!(
                    value.contains("SPACE_") || value.contains("_GAP"),
                    "{name} uses a spacing override without a token: {line}"
                );
            }
        }
    }
}

#[test]
fn desktop_dispatch_applies_shared_command_policy() {
    let source = include_str!("../src/ui/apply.rs");
    let dispatcher = source.split_once("fn apply_commands(").unwrap().1;
    assert!(dispatcher.contains(".any(Command::forces_flush)"));
    assert!(dispatcher.contains("locked && command.blocked_when_locked()"));
}

#[test]
fn server_does_not_silently_discard_direct_store_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    check_sources(&root.join("src/server"), &|path, source| {
        for line in source.lines().map(str::trim) {
            assert!(
                !(line.starts_with("let _ = ")
                    && line.contains("self.persistence.")
                    && line.contains("_store.")),
                "{} discards a store result: {line}",
                path.display()
            );
        }
    });
}
