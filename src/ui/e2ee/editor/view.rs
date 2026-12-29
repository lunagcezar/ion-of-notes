//! Page list and text fields for the decrypted desktop projection.

use crate::i18n::ui_text;
use crate::model::{Block, BlockKind, Page};
use crate::ui::commands::Command;
use crate::ui::constants::SPACE_24;

use super::{Editor, Entry, Failure};

impl Editor {
    pub(in crate::ui) fn render(
        &mut self,
        ui: &mut egui::Ui,
        unlocked: bool,
        verified: bool,
        commands: &mut Vec<Command>,
    ) -> Intent {
        let mut intent = Intent::None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(SPACE_24 as i8)
                .show(ui, |ui| {
                    if ui.button(crate::i18n::t("share")).clicked() {
                        commands.push(Command::OpenShare);
                    }
                    if !unlocked {
                        ui.label(ui_text("Unlock this workspace to open encrypted pages."));
                        if ui.button(ui_text("Open encryption settings")).clicked() {
                            commands.push(Command::OpenE2eeSettings);
                        }
                        return;
                    }
                    if !verified {
                        ui.label(ui_text("Waiting for trusted device confirmation."));
                        return;
                    }
                    if let Some(error) = &self.error {
                        ui.label(error.message());
                    }
                    let idle = !self.dirty() && self.job.is_none();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                idle && self.pages.is_some(),
                                egui::Button::new(ui_text("New encrypted page")),
                            )
                            .clicked()
                        {
                            let page = Page::new(uuid::Uuid::new_v4().to_string(), "", "");
                            if let Some(pages) = &mut self.pages {
                                self.selected = pages.len();
                                pages.push(Entry { page, revision: 0 });
                                self.dirty_since = Some(ui.input(|input| input.time));
                            }
                        }
                        if ui
                            .add_enabled(
                                idle,
                                egui::Button::new(ui_text("Refresh encrypted pages")),
                            )
                            .clicked()
                        {
                            intent = Intent::Refresh;
                        }
                    });
                    let Some(pages) = &self.pages else {
                        if self.job.is_some() {
                            ui.spinner();
                        }
                        return;
                    };
                    ui.horizontal_wrapped(|ui| {
                        for (index, entry) in pages.iter().enumerate() {
                            let label = if entry.page.title.trim().is_empty() {
                                crate::i18n::t("untitled")
                            } else {
                                entry.page.title.clone()
                            };
                            if ui
                                .add_enabled(
                                    idle,
                                    egui::Button::selectable(self.selected == index, label),
                                )
                                .clicked()
                            {
                                self.selected = index;
                            }
                        }
                    });
                    if self.entry().is_none() {
                        return;
                    }
                    ui.separator();
                    let conflicted = matches!(self.error, Some(Failure::Conflict));
                    let now = ui.input(|input| input.time);
                    if let Some(entry) = self.entry() {
                        let page = &mut entry.page;
                        let editable = !page.locked && !page.trashed;
                        let changed = ui
                            .add_enabled_ui(editable, |ui| render_page(ui, page))
                            .inner;
                        if changed {
                            self.dirty_since = Some(now);
                            if !conflicted {
                                self.error = None;
                            }
                        }
                    }
                    if self.job.is_some() {
                        ui.spinner();
                    }
                    if ui
                        .add_enabled(
                            self.dirty() && self.job.is_none(),
                            egui::Button::new(ui_text("Save encrypted page")),
                        )
                        .clicked()
                    {
                        intent = Intent::Save;
                    }
                });
        });
        intent
    }
}

pub(in crate::ui) enum Intent {
    None,
    Refresh,
    Save,
}

fn render_page(ui: &mut egui::Ui, page: &mut Page) -> bool {
    let page_id = page.id.clone();
    let title = egui::TextEdit::singleline(&mut page.title)
        .id(egui::Id::unique(("encrypted_title", &page_id)))
        .font(egui::TextStyle::Heading)
        .hint_text(ui_text("Encrypted page title"))
        .desired_width(f32::INFINITY);
    let mut changed = private_text_edit(ui, title);
    for block in &mut page.blocks {
        if block.kind == BlockKind::Divider {
            ui.separator();
            continue;
        }
        if block.kind == BlockKind::Paragraph || BlockKind::all().contains(&block.kind) {
            changed |= render_text_block(ui, &page_id, block);
        } else {
            ui.label(ui_text(block.kind.label()));
            ui.label(block.plain_text());
        }
    }
    if ui.button(ui_text("Add text block")).clicked() {
        page.blocks.push(Block::new(
            uuid::Uuid::new_v4().to_string(),
            BlockKind::Paragraph,
            "",
        ));
        changed = true;
    }
    changed
}

fn render_text_block(ui: &mut egui::Ui, page_id: &str, block: &mut Block) -> bool {
    let mut text = block.plain_text();
    if block.rich_text.len() > 1
        || block
            .rich_text
            .first()
            .is_some_and(|span| !span.is_plain_text())
    {
        ui.label(text);
        return false;
    }
    let id = egui::Id::unique(("encrypted_block", page_id, &block.id));
    let edit = egui::TextEdit::multiline(&mut text)
        .id(id)
        .font(if block.kind.is_heading() {
            egui::TextStyle::Heading
        } else {
            egui::TextStyle::Body
        })
        .hint_text(ui_text("Encrypted block text"))
        .desired_rows(1)
        .desired_width(f32::INFINITY);
    if !private_text_edit(ui, edit) {
        return false;
    }
    if let Some(span) = block.rich_text.first_mut() {
        span.set_plain_text(&text);
        block.text = text;
    } else {
        block.apply_plain_text(text);
    }
    true
}

fn private_text_edit(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> bool {
    let mut output = edit.show(ui);
    // TextEdit keeps undo history outside the page; avoid retaining a copy
    // there when the workspace drops its decrypted projection.
    output.state.clear_undoer();
    output.response.changed()
}
