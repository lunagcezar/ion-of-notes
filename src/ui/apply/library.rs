//! Command family: library.

use super::super::app::IonOfNotesApp;
use super::super::commands::{Command, PeekMode};
impl IonOfNotesApp {
    pub(super) fn apply_library(&mut self, command: Command) {
        match command {
            Command::OpenLibrary => {
                self.close_overlays();
                self.library_open = true;
                self.refresh_library();
            }
            Command::CloseLibrary => {
                self.library_open = false;
                self.peek_page = None;
                self.peek_mode = PeekMode::default();
            }
            Command::SetLibraryTab(tab) => self.library_tab = tab,
            Command::OpenPeek(id) => {
                self.library_open = true;
                self.peek_page = Some(id);
                self.peek_mode = PeekMode::Side;
            }
            Command::OpenShortcutPeek(id, mode) => {
                self.peek_page = Some(id);
                self.peek_mode = mode;
            }
            Command::ClosePeek => {
                self.peek_page = None;
                self.peek_mode = PeekMode::default();
            }
            Command::SetPeekMode(mode) => {
                let Some(id) = self.peek_page.clone() else {
                    self.peek_mode = mode;
                    return;
                };
                match mode {
                    PeekMode::Side | PeekMode::Center => self.peek_mode = mode,
                    PeekMode::FullPage => {
                        self.peek_page = None;
                        self.peek_mode = PeekMode::default();
                        self.library_open = false;
                        self.current_page = id.clone();
                        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                            *tab = id.clone();
                        }
                        self.push_history(id);
                    }
                    PeekMode::NewTab => {
                        self.peek_page = None;
                        self.peek_mode = PeekMode::default();
                        self.open_in_tab(id);
                    }
                }
            }
            other => debug_assert!(false, "unexpected library command: {other:?}"),
        }
    }
}
