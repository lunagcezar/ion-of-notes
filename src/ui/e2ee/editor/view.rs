//! Page list and text fields for the decrypted desktop projection.

use crate::collab::Access;
use crate::e2ee::sharing::{EncryptedPageState, PermissionChange};
use crate::i18n::{t, ui_text};
use crate::model::{Block, BlockKind, Page};
use crate::ui::commands::Command;
use crate::ui::constants::SPACE_24;

use super::{Editor, Entry};

impl Editor {
    pub(in crate::ui) fn render(
        &mut self,
        ui: &mut egui::Ui,
        unlocked: bool,
        shared_access: bool,
        verified: bool,
        commands: &mut Vec<Command>,
    ) -> Intent {
        let mut intent = Intent::None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(SPACE_24 as i8)
                .show(ui, |ui| {
                    let has_page = self.pages.as_ref().is_some_and(|pages| !pages.is_empty());
                    if ui.button(t("share")).clicked() {
                        if has_page && (unlocked || shared_access) && !self.members.is_empty() {
                            self.access_open = !self.access_open;
                        } else {
                            commands.push(Command::OpenShare);
                        }
                    }
                    if let Some(error) = &self.error {
                        ui.label(error.message());
                    }
                    for issue in &self.issues {
                        ui.label(format!("{}: {}", issue.page_id, issue.message));
                        if issue.state == EncryptedPageState::AwaitingEnrollment
                            && ui
                                .add_enabled(
                                    self.job.is_none(),
                                    egui::Button::new(ui_text("Request recovery")),
                                )
                                .clicked()
                        {
                            intent = Intent::Enable;
                        }
                    }
                    if !unlocked && !shared_access {
                        ui.label(ui_text("Unlock this workspace to open encrypted pages."));
                        if ui.button(ui_text("Open encryption settings")).clicked() {
                            commands.push(Command::OpenE2eeSettings);
                        }
                        if ui
                            .add_enabled(
                                self.job.is_none(),
                                egui::Button::new(ui_text("Enable shared encrypted pages")),
                            )
                            .clicked()
                        {
                            intent = Intent::Enable;
                        }
                        return;
                    }
                    if !verified {
                        ui.label(ui_text("Waiting for trusted device confirmation."));
                        return;
                    }
                    let idle = !self.dirty() && self.job.is_none();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                unlocked && idle && self.pages.is_some(),
                                egui::Button::new(ui_text("New encrypted page")),
                            )
                            .clicked()
                        {
                            let page = Page::new(uuid::Uuid::new_v4().to_string(), "", "");
                            if let Some(pages) = &mut self.pages {
                                self.selected = pages.len();
                                pages.push(Entry::draft(page));
                                let now = ui.input(|input| input.time);
                                self.dirty_since = Some(now);
                                self.edit_generation = self.edit_generation.wrapping_add(1);
                                self.invalidate_conflict_comparison();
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
                                && self.selected != index
                            {
                                self.selected = index;
                                self.recipient = None;
                                self.access_open = false;
                                self.conflict_cache.borrow_mut().take();
                            }
                        }
                    });
                    if self.entry().is_none() {
                        return;
                    }
                    if self.access_open
                        && let Some(action) = self.render_access(ui)
                    {
                        intent = match action {
                            AccessAction::Permission(change) => Intent::Permission(change),
                            AccessAction::RecoverDevice { page_id, device_id } => {
                                Intent::RecoverDevice { page_id, device_id }
                            }
                        };
                    }
                    let conflicted = self.has_conflict();
                    let now = ui.input(|input| input.time);
                    if !conflicted && (self.conflict_compare || self.confirm_reload) {
                        self.conflict_compare = false;
                        self.confirm_reload = false;
                        self.invalidate_conflict_comparison();
                    }
                    if conflicted && self.job.is_none() && self.entry().is_some() {
                        ui.heading(ui_text("Resolve encrypted page conflict"));
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(ui_text("Compare versions")).clicked() {
                                self.toggle_conflict_compare();
                            }
                            if ui
                                .add_enabled(
                                    self.can_save_as_private_copy(unlocked),
                                    egui::Button::new(ui_text("Save draft as new page")),
                                )
                                .clicked()
                            {
                                self.apply_conflict_resolution(
                                    crate::model::ConflictResolution::SaveAsCopy,
                                    now,
                                    unlocked,
                                );
                            }
                            if ui
                                .add_enabled(
                                    self.job.is_none() && !self.confirm_reload,
                                    egui::Button::new(ui_text("Reload remote version")),
                                )
                                .clicked()
                            {
                                self.apply_conflict_resolution(
                                    crate::model::ConflictResolution::KeepRemote,
                                    now,
                                    unlocked,
                                );
                            }
                        });
                        if self.confirm_reload {
                            ui.label(ui_text(
                                "Discard local changes and load the remote version?",
                            ));
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(
                                        self.job.is_none(),
                                        egui::Button::new(ui_text("Confirm reload remote version")),
                                    )
                                    .clicked()
                                {
                                    self.apply_conflict_resolution(
                                        crate::model::ConflictResolution::KeepRemote,
                                        now,
                                        unlocked,
                                    );
                                }
                                if ui.button(ui_text("Cancel")).clicked() {
                                    self.cancel_reload_conflict_remote_version();
                                }
                            });
                        }
                        if self.conflict_compare
                            && let Some(comparison) = self.conflict_comparison()
                        {
                            ui.label(ui_text("Local draft"));
                            render_conflict_version(
                                ui,
                                &comparison.local_title,
                                &comparison.local_blocks,
                            );
                            ui.label(ui_text("Remote version"));
                            render_conflict_version(
                                ui,
                                &comparison.remote_title,
                                &comparison.remote_blocks,
                            );
                            for difference in &comparison.changed_blocks {
                                ui.label(format!(
                                    "{} {}: {} -> {}",
                                    difference.kind.label(),
                                    difference.block_id,
                                    difference.local.as_deref().unwrap_or(""),
                                    difference.remote.as_deref().unwrap_or("")
                                ));
                            }
                        }
                    }
                    ui.separator();
                    if let Some(entry) = self.entry() {
                        if !entry.state.editable() {
                            ui.label(ui_text(
                                "Showing the last available version of this encrypted page.",
                            ));
                        }
                        let editable = entry.editable();
                        let page = &mut entry.page;
                        let changed = ui
                            .add_enabled_ui(editable, |ui| render_page(ui, page))
                            .inner;
                        if changed {
                            self.dirty_since = Some(now);
                            self.edit_generation = self.edit_generation.wrapping_add(1);
                            self.invalidate_conflict_comparison();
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
                            self.can_save(),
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

    fn render_access(&mut self, ui: &mut egui::Ui) -> Option<AccessAction> {
        let entry = self.pages.as_ref()?.get(self.selected)?;
        ui.heading(ui_text("Encrypted page access"));
        if let Some(group) = &entry.group {
            for (member_id, access) in &group.grants {
                let label = self
                    .members
                    .iter()
                    .find(|member| member.id == *member_id)
                    .map_or(member_id.as_str(), |member| member.name.as_str());
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.label(access_label(*access));
                });
            }
        }
        if entry.access != Access::Full {
            return None;
        }
        let busy = self.job.is_some();
        let ready = !busy && !self.dirty() && self.error.is_none() && entry.page == entry.remote;
        ui.label(format!(
            "{}: {}",
            ui_text("Sharing revision"),
            entry.revision
        ));
        if !ready {
            ui.label(ui_text("Save the encrypted page before changing access."));
        }
        let mut intent = None;
        ui.add_enabled_ui(ready, |ui| {
            if let Some(group) = &entry.group {
                let stale = group.devices.iter().any(|id| {
                    !self.devices.iter().any(|device| {
                        device.device_id == *id
                            && device.is_trusted()
                            && self
                                .members
                                .iter()
                                .any(|member| member.id == device.member_id)
                    })
                });
                let label = if stale {
                    ui_text("Rotate keys for remaining devices")
                } else {
                    ui_text("Rotate page keys")
                };
                if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                    intent = Some(AccessAction::Permission(PermissionChange::Reconcile));
                }
                for device_id in group.devices.iter().filter(|id| {
                    !self.devices.iter().any(|device| {
                        device.device_id == **id
                            && device.is_trusted()
                            && self
                                .members
                                .iter()
                                .any(|member| member.id == device.member_id)
                    })
                }) {
                    let label = self
                        .devices
                        .iter()
                        .find(|device| device.device_id == *device_id)
                        .map_or(device_id.as_str(), |device| device.label.as_str());
                    ui.horizontal(|ui| {
                        ui.label(label);
                        if ui
                            .add_enabled(!busy, egui::Button::new(ui_text("Recover device")))
                            .clicked()
                        {
                            intent = Some(AccessAction::RecoverDevice {
                                page_id: entry.page.id.clone(),
                                device_id: device_id.clone(),
                            });
                        }
                    });
                }
            }
            let selected = self
                .recipient
                .as_ref()
                .and_then(|id| self.members.iter().find(|member| member.id == *id));
            egui::ComboBox::from_id_salt("encrypted_member")
                .selected_text(
                    selected
                        .map(|member| member.name.clone())
                        .unwrap_or_else(|| ui_text("Choose a workspace member")),
                )
                .show_ui(ui, |ui| {
                    for member in &self.members {
                        if ui
                            .selectable_value(
                                &mut self.recipient,
                                Some(member.id.clone()),
                                &member.name,
                            )
                            .clicked()
                        {
                            self.access = entry
                                .group
                                .as_ref()
                                .and_then(|group| group.grants.get(&member.id).copied());
                        }
                    }
                });
            egui::ComboBox::from_id_salt("encrypted_access")
                .selected_text(access_label(self.access.unwrap_or(Access::View)))
                .show_ui(ui, |ui| {
                    for access in [Access::View, Access::Edit, Access::Full, Access::None] {
                        ui.selectable_value(&mut self.access, Some(access), access_label(access));
                    }
                });
            if ui
                .add_enabled(
                    !busy && self.recipient.is_some(),
                    egui::Button::new(ui_text("Apply encrypted access")),
                )
                .clicked()
                && let Some(recipient) = self.recipient.clone()
            {
                intent = Some(AccessAction::Permission(PermissionChange::Set {
                    member_id: recipient,
                    access: self.access.unwrap_or(Access::View),
                }));
            }
        });
        intent
    }
}

fn access_label(access: Access) -> String {
    t(match access {
        Access::View => "access_view",
        Access::Edit => "access_edit",
        Access::Full => "access_full",
        Access::None => "access_none",
    })
}

enum AccessAction {
    Permission(PermissionChange),
    RecoverDevice { page_id: String, device_id: String },
}

pub(in crate::ui) enum Intent {
    None,
    Enable,
    Permission(PermissionChange),
    RecoverDevice { page_id: String, device_id: String },
    Refresh,
    Save,
}

fn render_conflict_version(ui: &mut egui::Ui, title: &str, blocks: &[String]) {
    ui.label(title);
    for text in blocks {
        if !text.trim().is_empty() {
            ui.label(text);
        }
    }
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
    if !block.supports_plain_text_editing() {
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
