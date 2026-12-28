#![cfg(feature = "desktop")]

use ion_of_notes::model::Workspace;
use ion_of_notes::ui::{DefaultDestination, SavedTabs, desktop_landing};

#[test]
fn restores_only_visible_tabs_and_keeps_the_selected_page() {
    let mut workspace = Workspace::seed("desktop");
    let first = workspace.pages[0].id.clone();
    let second = workspace.pages[1].id.clone();
    workspace.pages[2].trashed = true;
    let saved = SavedTabs {
        pages: vec![workspace.pages[2].id.clone(), first.clone(), second.clone()],
        active: 2,
    };
    let landing = desktop_landing(&workspace, DefaultDestination::Library, Some(&saved), None);
    assert_eq!(landing.pages, vec![first, second]);
    assert_eq!(landing.active, 1);
    assert_eq!(landing.surface, None);
}

#[test]
fn defaults_handle_missing_history_and_distinct_surfaces() {
    let workspace = Workspace::seed("desktop");
    let first = workspace.children(None)[0].id.clone();
    let history = workspace.pages[1].id.clone();
    for (destination, expected, surface) in [
        (DefaultDestination::TopPage, &first, None),
        (DefaultDestination::LastVisited, &history, None),
        (
            DefaultDestination::Library,
            &first,
            Some(DefaultDestination::Library),
        ),
        (
            DefaultDestination::Assistant,
            &first,
            Some(DefaultDestination::Assistant),
        ),
    ] {
        let landing = desktop_landing(&workspace, destination, None, Some(&history));
        assert_eq!(landing.pages.as_slice(), std::slice::from_ref(expected));
        assert_eq!(landing.surface, surface);
    }
}
