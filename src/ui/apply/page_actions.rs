//! Command family: page_actions.

use crate::collab::page_markdown;
use crate::i18n;
use crate::model::{
    AttachmentInput, BlockReaction, Comment, CommentAnchor, CommentDisplayName, CommentInput,
    CommentRange, FileUploadInput, ImageAssetKind, Page, ParentDto, RichText, now_label,
};
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

use super::super::app::NotionApp;
use super::super::commands::{Command, IconTab};
use super::super::emoji_categories::EmojiCategory;
use super::super::image_asset;
impl NotionApp {
    pub(super) fn apply_page_actions(&mut self, command: Command, ctx: &egui::Context) {
        match command {
            // ---- Page icon customization (spec-013) ---------------------
            Command::OpenIconPicker => {
                self.close_overlays();
                self.icon_picker_open = true;
                self.icon_picker_query.clear();
                self.icon_picker_tab = IconTab::Emoji;
                self.icon_category = if self.icon_recent.is_empty() {
                    super::super::emoji_categories::EmojiCategory::People
                } else {
                    super::super::emoji_categories::EmojiCategory::Recent
                };
            }
            Command::CloseIconPicker => self.icon_picker_open = false,
            Command::SetIconTab(tab) => self.icon_picker_tab = tab,
            Command::SetIconQuery(query) => self.icon_picker_query = query,
            Command::SetIconCategory(category) => self.icon_category = category,
            Command::PushRecentEmoji(glyph) => {
                self.icon_recent.retain(|entry| entry != &glyph);
                self.icon_recent.insert(0, glyph);
                self.icon_recent.truncate(16);
            }
            Command::SetPageIcon(icon) => {
                if let Some(page) = self.current_page_mut() {
                    page.icon = icon;
                }
                self.icon_picker_open = false;
                self.icon_picker_query.clear();
            }
            Command::OpenCustomEmoji => {
                self.custom_emoji_open = true;
                self.custom_emoji_name.clear();
                self.custom_emoji_source.clear();
                self.custom_emoji_status = None;
                self.custom_emoji_pending = None;
            }
            Command::CloseCustomEmoji => {
                self.custom_emoji_open = false;
                self.custom_emoji_pending = None;
            }
            Command::SetCustomEmojiName(name) => self.custom_emoji_name = name,
            Command::SetCustomEmojiSource(source) => self.custom_emoji_source = source,
            Command::PickCustomEmojiFile => {
                if let Some(path) = image_asset::pick_file() {
                    self.custom_emoji_source = path.to_string_lossy().to_string();
                    self.custom_emoji_status = Some(i18n::t("image_selected"));
                }
            }
            Command::PasteCustomEmoji => {
                if let Ok(Some(image)) = image_asset::clipboard_image(image_asset::EMOJI_DIMENSION)
                {
                    self.custom_emoji_pending = Some(image);
                    self.custom_emoji_status = Some(i18n::t("image_pasted"));
                } else if let Some(text) = image_asset::clipboard_text() {
                    self.custom_emoji_source = text;
                    self.custom_emoji_status = Some(i18n::t("link_pasted"));
                } else {
                    self.custom_emoji_status = Some(i18n::t("clipboard_empty"));
                }
            }
            Command::SaveCustomEmoji => {
                let name = self.custom_emoji_name.trim().to_string();
                if name.is_empty() {
                    self.custom_emoji_status = Some(i18n::t("emoji_name_required"));
                    return;
                }
                let image = if let Some(image) = self.custom_emoji_pending.take() {
                    Ok(image)
                } else {
                    load_source(&self.custom_emoji_source, image_asset::EMOJI_DIMENSION)
                };
                match image {
                    Ok(image) => {
                        let asset = image_asset::asset_from_image(
                            &name,
                            ImageAssetKind::CustomEmoji,
                            image,
                        );
                        let id = asset.id.clone();
                        self.workspace.upsert_asset(asset);
                        if let Some(page) = self.current_page_mut() {
                            page.icon = format!("asset:{id}");
                        }
                        self.custom_emoji_open = false;
                        self.icon_picker_tab = IconTab::Emoji;
                        self.icon_category = EmojiCategory::Custom;
                        self.icon_picker_query.clear();
                        self.custom_emoji_status = Some(i18n::t("custom_emoji_saved"));
                    }
                    Err(error) => self.custom_emoji_status = Some(error),
                }
            }
            Command::SetUploadSource(source) => self.upload_source = source,
            Command::PickPageIconFile => {
                if let Some(path) = image_asset::pick_file() {
                    match image_asset::read_file(&path, image_asset::MAX_DIMENSION) {
                        Ok(image) => {
                            let name = path
                                .file_stem()
                                .and_then(|name| name.to_str())
                                .unwrap_or("Image")
                                .to_string();
                            self.install_page_image(name, image);
                        }
                        Err(error) => self.upload_status = Some(error),
                    }
                }
            }
            Command::PastePageIcon => {
                if let Ok(Some(image)) = image_asset::clipboard_image(image_asset::MAX_DIMENSION) {
                    self.install_page_image("Pasted image".to_string(), image);
                } else if let Some(text) = image_asset::clipboard_text() {
                    self.upload_source = text;
                    self.upload_status = Some(i18n::t("link_pasted"));
                } else {
                    self.upload_status = Some(i18n::t("clipboard_empty"));
                }
            }
            Command::UploadPageIcon => {
                match load_source(&self.upload_source, image_asset::MAX_DIMENSION) {
                    Ok(image) => self.install_page_image("Image".to_string(), image),
                    Err(error) => self.upload_status = Some(error),
                }
            }
            Command::OpenDiscussion(page_id) => {
                self.close_overlays();
                self.library_open = false;
                self.discussion_page = Some(page_id);
            }
            Command::CloseDiscussion => self.discussion_page = None,
            Command::OpenBlockComments(block_id) => {
                self.open_comment_block = Some(block_id.clone());
                self.open_comment_focus = None;
                self.inline_comment_block = Some(block_id);
                self.inline_selection = None;
            }
            Command::OpenBlockCommentsAt(block_id, comment_id) => {
                self.open_comment_block = Some(block_id.clone());
                self.open_comment_focus = Some(comment_id);
                self.inline_comment_block = Some(block_id);
                self.inline_selection = None;
            }
            Command::CloseBlockComments => {
                self.open_comment_block = None;
                self.open_comment_focus = None;
            }
            Command::PickCommentAttachment => {
                if let Some(path) = image_asset::pick_file() {
                    self.inline_comment_attachment = path.to_string_lossy().to_string();
                }
            }
            Command::PickPageCover => {
                if let Some(path) = image_asset::pick_file() {
                    match image_asset::read_file(&path, image_asset::MAX_DIMENSION) {
                        Ok(image) => {
                            let asset = image_asset::asset_from_image(
                                "Cover",
                                ImageAssetKind::PageCover,
                                image,
                            );
                            let id = asset.id.clone();
                            self.workspace.upsert_asset(asset);
                            if let Some(page) = self.current_page_mut() {
                                page.cover = Some(format!("asset:{id}"));
                            }
                        }
                        Err(error) => self.page_status = Some(error),
                    }
                }
            }
            Command::RemovePageCover => {
                if let Some(page) = self.current_page_mut() {
                    page.cover = None;
                }
            }
            Command::ToggleCommentResolved(id) => {
                self.update_comment(&id, |resolved, _, _, _| *resolved = !*resolved);
            }
            Command::ToggleCommentRead(id) => {
                self.update_comment(&id, |_, read, _, _| *read = !*read);
            }
            Command::ToggleCommentMuted(id) => {
                self.update_comment(&id, |_, _, muted, _| *muted = !*muted);
            }
            Command::CopyCommentLink(id) => {
                ctx.copy_text(format!("ion-of-notes://comment/{id}"));
                self.page_status = Some(i18n::t("comment_link_copied"));
            }
            Command::ToggleCommentReaction { id, emoji } => {
                self.update_comment(&id, |_, _, _, reactions| {
                    crate::ui::comments::toggle_user_reaction(reactions, &emoji, "Local user");
                });
            }
            Command::BeginEditComment(id) => {
                if let Some(text) = self.comment_text(&id) {
                    self.editing_comment = Some((id, text));
                }
            }
            Command::SetEditCommentInput(text) => {
                if let Some((_, input)) = &mut self.editing_comment {
                    *input = text;
                }
            }
            Command::SaveCommentEdit => {
                if let Some((id, text)) = self.editing_comment.take() {
                    let text = text.trim().to_string();
                    if !text.is_empty() {
                        self.update_comment_text(&id, text);
                    }
                }
            }
            Command::CancelCommentEdit => self.editing_comment = None,
            // ---- Page actions / appearance (spec-013) -------------------
            Command::OpenPageActions => {
                self.close_overlays();
                self.page_status = None;
                self.page_actions_open = true;
            }
            Command::ClosePageActions => self.page_actions_open = false,
            Command::CopyPageContents => {
                if let Some(page) = self.workspace.page(&self.current_page) {
                    ctx.copy_text(page_markdown(page));
                    self.page_status = Some(i18n::t("copied_contents"));
                }
            }
            Command::TogglePageToc => {
                if let Some(page) = self.current_page_mut() {
                    page.show_toc = !page.show_toc;
                }
            }
            Command::TogglePageDiscussions => {
                if let Some(page) = self.current_page_mut() {
                    page.discussions = !page.discussions;
                }
            }
            Command::TogglePageInlineComments => {
                if let Some(page) = self.current_page_mut() {
                    page.inline_comments = !page.inline_comments;
                }
            }
            Command::BeginRenamePage(id) => {
                let title = self
                    .workspace
                    .page(&id)
                    .map(|page| page.title.clone())
                    .unwrap_or_default();
                self.page_rename = Some((id, title));
            }
            Command::SetPageRenameInput(title) => {
                if let Some((_, input)) = &mut self.page_rename {
                    *input = title;
                }
            }
            Command::CommitPageRename => {
                if let Some((id, title)) = self.page_rename.take() {
                    let title = title.trim().to_string();
                    if !title.is_empty()
                        && let Some(page) = self.workspace.page_mut(&id)
                    {
                        page.title = title;
                    }
                }
            }
            Command::CancelPageRename => self.page_rename = None,
            Command::TogglePageArchive => {
                if let Some(page) = self.current_page_mut() {
                    page.archived = !page.archived;
                    self.page_status = Some(if page.archived {
                        i18n::t("page_archived")
                    } else {
                        i18n::t("page_restored")
                    });
                }
            }
            Command::OpenPageComment => self.page_comment_open = true,
            Command::ClosePageComment => self.page_comment_open = false,
            Command::SetCommentInput(input) => self.comment_input = input,
            Command::BeginReply(id) => {
                self.reply_to = Some(id);
                self.page_comment_open = true;
            }
            Command::CancelReply => self.reply_to = None,
            Command::HoverComment(id) => self.hovered_comment = id,
            Command::AddPageComment => {
                let text = self.comment_input.trim().to_string();
                let attachment = self.inline_comment_attachment.trim().to_string();
                let reply_to = self.reply_to.clone();
                if text.is_empty() && attachment.is_empty() {
                    self.page_status = Some(i18n::t("write_comment_first"));
                    return;
                }
                if let Some(page) = self.current_page_mut() {
                    let id = Uuid::new_v4().to_string();
                    let mut comment = match reply_to {
                        Some(parent) => Comment::reply(parent, id, "Local user", text, now_label()),
                        None => Comment::new(id, "Local user", text, now_label()),
                    };
                    if !attachment.is_empty() {
                        comment.attachments.push(attachment);
                    }
                    page.comments.push(comment);
                    self.comment_input.clear();
                    self.inline_comment_attachment.clear();
                    self.reply_to = None;
                    self.page_comment_open = true;
                    self.page_status = Some(i18n::t("comment_added"));
                }
            }
            Command::SetInlineCommentBlock(block) => {
                self.inline_comment_block = block;
                self.inline_selection = None;
            }
            Command::SetInlineCommentInput(input) => self.inline_comment_input = input,
            Command::AddInlineComment => {
                let text = self.inline_comment_input.trim().to_string();
                if text.is_empty() {
                    self.page_status = Some(i18n::t("write_comment_first"));
                    return;
                }
                let target = self.inline_selection.clone().or_else(|| {
                    self.inline_comment_block.clone().map(|block_id| {
                        let end = self
                            .workspace
                            .block(&block_id)
                            .map(|block| block.text.chars().count())
                            .unwrap_or(0);
                        (block_id, 0, end)
                    })
                });
                let Some((block_id, start, end)) = target else {
                    self.page_status = Some(i18n::t("write_comment_first"));
                    return;
                };
                if self.workspace.block(&block_id).is_none() {
                    self.page_status = Some(i18n::t("write_comment_first"));
                    return;
                }
                let mut ranges: Vec<CommentRange> = Vec::new();
                if self.page_selection.len() > 1 {
                    for selected in &self.page_selection {
                        if let Some(block) = self.workspace.block(selected) {
                            let length = block.text.chars().count();
                            if length > 0 {
                                ranges.push(CommentRange {
                                    block_id: selected.clone(),
                                    start: 0,
                                    end: length,
                                });
                            }
                        }
                    }
                }
                if ranges.is_empty() {
                    ranges.push(CommentRange {
                        block_id: block_id.clone(),
                        start,
                        end,
                    });
                }
                let first = ranges[0].clone();
                let parent = if ranges.len() > 1 {
                    ParentDto::Page {
                        page_id: self.current_page.clone(),
                    }
                } else {
                    ParentDto::Block {
                        block_id: first.block_id.clone(),
                    }
                };
                let mut attachments = Vec::new();
                let attachment_path = self.inline_comment_attachment.trim().to_string();
                if !attachment_path.is_empty() {
                    let bytes = match std::fs::read(&attachment_path) {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            self.inline_comment_status = Some(error.to_string());
                            return;
                        }
                    };
                    let filename = Path::new(&attachment_path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(str::to_string);
                    let upload_input = FileUploadInput {
                        filename,
                        content_type: None,
                        content_length: Some(bytes.len() as u64),
                        page_id: Some(self.current_page.clone()),
                    };
                    let upload = match self.client.create_file_upload_v2(&upload_input) {
                        Ok(upload) => upload,
                        Err(error) => {
                            self.inline_comment_status = Some(error.to_string());
                            return;
                        }
                    };
                    if let Err(error) = self.client.send_file_upload_bytes_v2(&upload.id, &bytes) {
                        self.inline_comment_status = Some(error.to_string());
                        return;
                    }
                    match self.client.complete_file_upload_v2(&upload.id) {
                        Ok(upload) => {
                            self.workspace.file_uploads.push(upload.clone());
                            self.last_committed.file_uploads.push(upload.clone());
                            attachments.push(AttachmentInput {
                                file_upload_id: upload.id,
                            });
                        }
                        Err(error) => {
                            self.inline_comment_status = Some(error.to_string());
                            return;
                        }
                    }
                }
                let input = CommentInput {
                    parent,
                    discussion_id: None,
                    property_id: None,
                    anchor: Some(CommentAnchor {
                        block_id: first.block_id,
                        start: first.start,
                        end: first.end,
                        ranges,
                    }),
                    rich_text: vec![RichText::text(text)],
                    attachments,
                    display_name: Some(CommentDisplayName::Custom {
                        name: "Local user".to_string(),
                    }),
                };
                match self.client.create_comment_v2(&input) {
                    Ok(comment) => {
                        self.workspace.comments.push(comment.clone());
                        self.last_committed.comments.push(comment);
                        self.inline_comment_input.clear();
                        self.inline_comment_attachment.clear();
                        if self.open_comment_block.is_none() {
                            self.inline_comment_block = None;
                        }
                        self.inline_selection = None;
                        self.page_selection.clear();
                        self.block_toolbar_panel = None;
                        self.inline_comment_status = Some(i18n::t("comment_added"));
                        self.page_status = Some(i18n::t("comment_added"));
                    }
                    Err(error) => self.inline_comment_status = Some(error.to_string()),
                }
            }
            Command::DeletePageComment(id) => {
                if let Some(page) = self.current_page_mut() {
                    page.comments.retain(|comment| comment.id != id);
                }
            }
            Command::DeleteInlineComment(id) => {
                if self.client.delete_comment_v2(&id).is_ok() {
                    self.workspace.comments.retain(|comment| comment.id != id);
                    self.last_committed
                        .comments
                        .retain(|comment| comment.id != id);
                    self.page_status = Some(i18n::t("comment_deleted"));
                }
            }
            Command::SetPageStatus(message) => self.page_status = Some(message),
            Command::OpenVersionHistory => {
                self.close_overlays();
                self.versions = Arc::new(
                    self.client
                        .page_versions(&self.current_page)
                        .unwrap_or_default(),
                );
                self.version_selected = 0;
                self.version_history_open = true;
            }
            Command::CloseVersionHistory => self.version_history_open = false,
            Command::SetVersionSelected(index) => self.version_selected = index,
            Command::RestoreVersion(index) => {
                if let Some(version) = self.versions.get(index).cloned()
                    && let Ok(mut page) = serde_json::from_str::<Page>(&version.snapshot)
                {
                    page.id = self.current_page.clone();
                    if self.remote.is_remote() {
                        if self.dispatch_save(page) {
                            self.pending_reload = true;
                        }
                    } else if self.client.update_page(&page).is_ok() {
                        self.pending_reload = true;
                    }
                }
                self.version_history_open = false;
            }
            Command::ToggleAvailableOffline => {
                if let Some(page) = self.current_page_mut() {
                    page.available_offline = !page.available_offline;
                }
            }
            Command::ToggleLockPage => {
                if let Some(page) = self.current_page_mut() {
                    page.locked = !page.locked;
                }
            }
            other => debug_assert!(false, "unexpected page_actions command: {other:?}"),
        }
    }

    fn update_comment(
        &mut self,
        id: &str,
        update: impl Fn(&mut bool, &mut bool, &mut bool, &mut Vec<BlockReaction>),
    ) {
        let page_id = self.current_page.clone();
        if let Some(page) = self.workspace.page_mut(&page_id)
            && let Some(comment) = page.comments.iter_mut().find(|comment| comment.id == id)
        {
            update(
                &mut comment.resolved,
                &mut comment.read,
                &mut comment.muted,
                &mut comment.reactions,
            );
            return;
        }
        if let Some(comment) = self
            .workspace
            .comments
            .iter_mut()
            .find(|comment| comment.id == id)
        {
            update(
                &mut comment.resolved,
                &mut comment.read,
                &mut comment.muted,
                &mut comment.reactions,
            );
        }
    }

    fn comment_text(&self, id: &str) -> Option<String> {
        if let Some(page) = self.workspace.page(&self.current_page)
            && let Some(comment) = page.comments.iter().find(|comment| comment.id == id)
        {
            return Some(comment.text.clone());
        }
        self.workspace
            .comments
            .iter()
            .find(|comment| comment.id == id)
            .map(|comment| {
                comment
                    .rich_text
                    .iter()
                    .map(crate::model::RichText::plain_text)
                    .collect::<Vec<_>>()
                    .join("")
            })
    }

    fn update_comment_text(&mut self, id: &str, text: String) {
        let page_id = self.current_page.clone();
        if let Some(page) = self.workspace.page_mut(&page_id)
            && let Some(comment) = page.comments.iter_mut().find(|comment| comment.id == id)
        {
            comment.text = text;
            return;
        }
        if let Some(comment) = self
            .workspace
            .comments
            .iter_mut()
            .find(|comment| comment.id == id)
        {
            comment.rich_text = vec![RichText::text(text)];
            comment.last_edited_time = crate::model::now_iso();
        }
    }

    fn install_page_image(&mut self, name: String, image: image_asset::ValidatedImage) {
        let asset = image_asset::asset_from_image(name, ImageAssetKind::PageIcon, image);
        let id = asset.id.clone();
        self.workspace.upsert_asset(asset);
        if let Some(page) = self.current_page_mut() {
            page.icon = format!("asset:{id}");
        }
        self.icon_picker_open = false;
        self.icon_picker_query.clear();
        self.upload_source.clear();
        self.upload_status = Some(i18n::t("image_uploaded"));
    }
}

fn load_source(source: &str, max_dimension: u32) -> Result<image_asset::ValidatedImage, String> {
    let source = source.trim();
    if source.is_empty() {
        return Err(i18n::t("image_source_required"));
    }
    if source.starts_with("https://") {
        image_asset::fetch_url(source, max_dimension)
    } else if source.starts_with("http://") {
        Err(i18n::t("https_only"))
    } else {
        image_asset::read_file(Path::new(source), max_dimension)
    }
}
