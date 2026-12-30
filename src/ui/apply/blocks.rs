//! Command family: blocks.

use crate::model::{Block, BlockKind, TableRow};
use std::collections::HashSet;
use uuid::Uuid;

use super::super::app::IonOfNotesApp;
use super::super::block_selection::{
    clear_text_format, mark_text_equation, selected_block_ranges, set_text_color, set_text_link,
    toggle_block_reaction, toggle_text_format,
};
use super::super::commands::{BlockToolbarPanel, Command};
impl IonOfNotesApp {
    pub(in crate::ui) fn can_move_image_between_pages(&self) -> bool {
        !self.remote.is_remote() || self.roster_role() == Some(crate::collab::Role::Owner)
    }

    pub(super) fn apply_blocks(&mut self, command: Command, ctx: &egui::Context) {
        match command {
            Command::OpenSlash {
                block,
                pos,
                query,
                actions,
            } => {
                if actions {
                    super::super::dialogs::block_actions::clear_search(ctx, &block);
                }
                self.slash_for = Some(block);
                self.slash_pos = pos;
                self.slash_query = query;
                self.slash_actions = actions;
            }
            Command::CloseSlash => {
                // Dismissing keeps the typed "/" text and stops the menu from
                // reopening until the slash is removed (spec-057).
                self.slash_dismissed = self.slash_for.take();
                self.slash_actions = false;
                self.slash_query.clear();
            }
            Command::ClearSlashDismissed => self.slash_dismissed = None,
            Command::SetBlockColor {
                block,
                color,
                background,
            } => {
                if super::super::palette::TEXT_COLOR_NAMES.contains(&color.as_str())
                    && let Some(block) = self.find_block_mut(&block)
                {
                    let slot = if background {
                        &mut block.colors.background
                    } else {
                        &mut block.colors.foreground
                    };
                    *slot = (color != "default").then_some(color);
                }
            }
            Command::DropImageFiles(target, files) => self.load_dropped_images(target, files, ctx),
            Command::RelocateImage {
                page,
                block,
                destination,
            } => {
                if destination.is_some() && !self.can_move_image_between_pages() {
                    return;
                }
                if self
                    .workspace
                    .relocate_image(&page, &block, destination.as_deref())
                {
                    if self.open_comment_block.as_deref() == Some(&block) {
                        self.open_comment_block = None;
                        self.inline_comment_block = None;
                    }
                    self.sync_crdt_structure();
                }
            }
            Command::InsertImageBlocks(target, images) => {
                if let Some(page) = self
                    .workspace
                    .page_mut(&target.page)
                    .filter(|page| page.editable())
                {
                    let index = target
                        .before
                        .and_then(|id| page.blocks.iter().position(|block| block.id == id))
                        .unwrap_or(page.blocks.len());
                    page.blocks.splice(
                        index..index,
                        images.into_iter().map(|image| {
                            let mut block =
                                Block::new(Uuid::new_v4().to_string(), BlockKind::Image, "");
                            block.image = Some(image);
                            block
                        }),
                    );
                }
                if target.page == self.current_page {
                    self.sync_crdt_structure();
                }
            }
            Command::ResizeImageBlock {
                page,
                block,
                width_percent,
            } => {
                if let Some(page) = self
                    .workspace
                    .page_mut(&page)
                    .filter(|page| page.editable())
                    && let Some(block) = page.blocks.iter_mut().find(|item| item.id == block)
                    && let Some(image) = &mut block.image
                {
                    image.width_percent = width_percent.clamp(10, 100);
                }
            }
            Command::OpenImageViewer { page, block, crop } => {
                self.open_image_viewer(page, block, crop)
            }
            Command::CloseImageViewer => self.image_viewer = None,
            Command::OpenVideoViewer => self.open_video_viewer(),
            Command::CloseVideoViewer => self.video_viewer = None,
            Command::UploadPageVideo => self.upload_page_video(),
            Command::PlayPageVideo(id) => self.play_page_video(&id),
            Command::DownloadImageBlock { page, block } => self.download_image_block(&page, &block),
            Command::SetImageCrop { page, block, crop } => {
                if let Some(page) = self
                    .workspace
                    .page_mut(&page)
                    .filter(|page| page.editable())
                    && let Some(block) = page.blocks.iter_mut().find(|item| item.id == block)
                    && let Some(image) = &mut block.image
                {
                    image.crop = crop;
                }
                self.image_viewer = None;
            }
            Command::SetBlockKind(block, kind) => {
                let clear_slash_input = !self.slash_actions;
                if let Some(b) = self.find_block_mut(&block) {
                    b.set_kind(kind);
                    if kind.is_divider() || (clear_slash_input && b.text.starts_with('/')) {
                        b.text.clear();
                    }
                }
                self.slash_for = None;
                self.slash_actions = false;
                self.slash_query.clear();
            }
            Command::ApplyMarkdown {
                block,
                kind,
                prefix,
            } => {
                if let Some(b) = self.find_block_mut(&block) {
                    if let Some(rest) = b.text.strip_prefix(&prefix) {
                        b.text = rest.to_string();
                    }
                    b.set_kind(kind);
                    if kind.is_divider() {
                        b.text.clear();
                    }
                }
            }
            Command::InsertBlockAfter(block_id) => {
                if let Some(page) = self.editable_page_mut()
                    && let Some(index) = page.blocks.iter().position(|b| b.id == block_id)
                {
                    page.blocks.insert(
                        index + 1,
                        Block::new(Uuid::new_v4().to_string(), BlockKind::Paragraph, ""),
                    );
                }
                self.sync_crdt_structure();
            }
            Command::AppendBlock => {
                if let Some(page) = self.editable_page_mut() {
                    page.blocks.push(Block::new(
                        Uuid::new_v4().to_string(),
                        BlockKind::Paragraph,
                        "",
                    ));
                }
                self.sync_crdt_structure();
            }
            Command::AddBlock { block, above, pos } => {
                // The "+" beside a block adds a new block below (or above
                // with Alt) and immediately opens the block menu for it.
                let new_id = Uuid::new_v4().to_string();
                if let Some(page) = self.editable_page_mut()
                    && let Some(index) = page.blocks.iter().position(|b| b.id == block)
                {
                    let at = if above { index } else { index + 1 };
                    page.blocks
                        .insert(at, Block::new(new_id.clone(), BlockKind::Paragraph, ""));
                    self.slash_for = Some(new_id);
                    self.slash_actions = false;
                    self.slash_pos = pos;
                    self.slash_query.clear();
                }
                self.sync_crdt_structure();
            }
            Command::StartBlockDrag(id) => {
                self.drag_from = Some(id);
                self.drag_to = None;
                self.drag_before = false;
            }
            Command::HoverBlockDrag { block, before } => {
                // Only track a target while a drag is actually in progress;
                // this also prevents a late hover command (pushed later in
                // the same frame as the drop) from leaving stale state.
                if self.drag_from.is_some() && self.drag_from.as_deref() != Some(block.as_str()) {
                    self.drag_to = Some(block);
                    self.drag_before = before;
                }
            }
            Command::DropBlock => {
                let from = self.drag_from.take();
                let to = self.drag_to.take();
                let before = self.drag_before;
                if let Some(from) = from
                    && let Some(page) = self.editable_page_mut()
                    && let Some(from_idx) = page.blocks.iter().position(|b| b.id == from)
                {
                    if to.as_deref() == Some(from.as_str()) {
                        return;
                    }
                    let block = page.blocks.remove(from_idx);
                    let target = to
                        .as_deref()
                        .and_then(|id| page.blocks.iter().position(|block| block.id == id));
                    let target =
                        crate::ui::block_ops::drop_index(page.blocks.len(), target, before);
                    page.blocks.insert(target, block);
                }
                self.sync_crdt_structure();
            }
            Command::CancelBlockDrag => {
                self.drag_from = None;
                self.drag_to = None;
                self.drag_before = false;
            }
            Command::SplitBlock(block_id) => {
                if let Some(page) = self.editable_page_mut()
                    && let Some(index) = page.blocks.iter().position(|b| b.id == block_id)
                    && let Some(at) = crate::ui::block_ops::split_index(page.blocks.len(), index)
                {
                    let new_id = Uuid::new_v4().to_string();
                    page.blocks
                        .insert(at, Block::new(new_id.clone(), BlockKind::Paragraph, ""));
                    self.focus_block = Some(new_id);
                    self.focus_block_at_end = false;
                }
                self.sync_crdt_structure();
            }
            Command::BackspaceEmptyBlock(block_id) => {
                let mut target = None;
                if let Some(page) = self.editable_page_mut()
                    && let Some(index) = page.blocks.iter().position(|b| b.id == block_id)
                    && let Some((focus_index, at_end)) =
                        crate::ui::block_ops::backspace_target(page.blocks.len(), index)
                {
                    target = Some((page.blocks[focus_index].id.clone(), at_end));
                    page.blocks.remove(index);
                }
                if let Some((id, at_end)) = target {
                    self.focus_block = Some(id);
                    self.focus_block_at_end = at_end;
                }
                self.sync_crdt_structure();
            }
            Command::ClearBlockFocus => {
                self.focus_block = None;
                self.focus_block_at_end = false;
            }
            Command::DeleteBlock(block_id) => {
                let child = self
                    .find_block(&block_id)
                    .filter(|block| block.kind.is_child_page())
                    .map(|block| block.text.clone());
                if let Some(child) = child {
                    self.workspace.trash_page(&child);
                }
                if let Some(page) = self.editable_page_mut() {
                    page.blocks.retain(|b| b.id != block_id);
                }
                self.sync_crdt_structure();
            }
            Command::ToggleTodo(block_id) => {
                if let Some(b) = self.find_block_mut(&block_id) {
                    b.toggle_todo();
                }
            }
            Command::CycleStatus(row_id) => {
                for page in &mut self.workspace.pages {
                    for row in &mut page.rows {
                        if row.id == row_id {
                            row.status = match row.status.as_str() {
                                "Not started" => "In progress",
                                "In progress" => "Done",
                                _ => "Not started",
                            }
                            .to_string();
                        }
                    }
                }
            }
            Command::AddRow => {
                if let Some(page) = self.editable_page_mut() {
                    page.rows.push(TableRow::new(
                        Uuid::new_v4().to_string(),
                        "New task",
                        "Not started",
                        "",
                        "",
                    ));
                }
            }
            Command::SetDatabaseCell {
                row_id,
                property_id,
                value,
            } => {
                self.workspace
                    .set_database_cell(&row_id, &property_id, value);
            }
            Command::AddDatabaseRow { data_source_id } => {
                self.workspace.add_database_row(&data_source_id);
            }
            Command::DeleteDatabaseRow {
                data_source_id,
                row_id,
            } => {
                self.workspace.delete_database_row(&data_source_id, &row_id);
            }
            Command::AddDatabaseProperty {
                data_source_id,
                name,
                kind,
            } => {
                self.workspace
                    .add_data_source_property(&data_source_id, &name, kind);
            }
            Command::RenameDatabaseProperty {
                data_source_id,
                property_id,
                name,
            } => {
                self.workspace
                    .rename_data_source_property(&data_source_id, &property_id, &name);
            }
            Command::DeleteDatabaseProperty {
                data_source_id,
                property_id,
            } => {
                self.workspace
                    .delete_data_source_property(&data_source_id, &property_id);
            }
            Command::AddDatabaseOption {
                data_source_id,
                property_id,
                name,
            } => {
                self.workspace
                    .add_property_option(&data_source_id, &property_id, &name);
            }
            Command::AddRelationProperty {
                data_source_id,
                name,
                target_data_source_id,
                single_property,
            } => {
                self.workspace.add_relation_property(
                    &data_source_id,
                    &name,
                    &target_data_source_id,
                    single_property,
                );
            }
            Command::SetFormulaExpression {
                data_source_id,
                property_id,
                expression,
            } => {
                self.workspace
                    .set_formula_expression(&data_source_id, &property_id, &expression);
            }
            Command::SetRollupConfig {
                data_source_id,
                property_id,
                relation_property_id,
                rollup_property_id,
                function,
            } => {
                self.workspace.set_rollup_config(
                    &data_source_id,
                    &property_id,
                    &relation_property_id,
                    &rollup_property_id,
                    &function,
                );
            }
            Command::CreateDatabaseView {
                data_source_id,
                kind,
            } => {
                self.workspace.add_database_view(&data_source_id, kind);
            }
            Command::SelectAllBlocks => {
                self.page_selection = self
                    .workspace
                    .page(&self.current_page)
                    .map(|page| page.blocks.iter().map(|b| b.id.clone()).collect())
                    .unwrap_or_default();
                self.block_text_selection = None;
                self.block_toolbar_panel = None;
                self.inline_selection = None;
            }
            Command::DragBlockSelection(selection) => {
                let spans_blocks = selection.spans_blocks();
                self.page_selection = self
                    .workspace
                    .page(&self.current_page)
                    .map(|page| {
                        selection
                            .ranges(&page.blocks)
                            .into_iter()
                            .filter(|(_, range)| !range.is_empty())
                            .map(|(index, _)| page.blocks[index].id.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                self.inline_selection = None;
                self.block_toolbar_panel = None;
                self.block_text_selection =
                    (selection.dragging || spans_blocks || !self.page_selection.is_empty())
                        .then_some(selection);
            }
            Command::ClearBlockSelection => {
                self.page_selection.clear();
                self.block_text_selection = None;
                self.block_toolbar_panel = None;
                self.inline_selection = None;
            }
            Command::SetSelectedBlocksKind(kind) => {
                let selection: HashSet<String> = self.page_selection.iter().cloned().collect();
                if let Some(page) = self.editable_page_mut() {
                    for block in &mut page.blocks {
                        if selection.contains(&block.id) {
                            block.set_kind(kind);
                            if kind.is_divider() {
                                block.text.clear();
                            }
                        }
                    }
                }
                self.block_toolbar_panel = None;
                self.inline_selection = None;
                self.sync_crdt_structure();
            }
            Command::DuplicateBlockSelection | Command::DuplicateBlock(_) => {
                let selection: HashSet<String> = match command {
                    Command::DuplicateBlock(id) => HashSet::from([id]),
                    _ => self.page_selection.iter().cloned().collect(),
                };
                let mut duplicates = Vec::new();
                if let Some(page) = self.editable_page_mut() {
                    let mut index = 0;
                    while index < page.blocks.len() {
                        if selection.contains(&page.blocks[index].id) {
                            let mut copy = page.blocks[index].clone();
                            copy.id = Uuid::new_v4().to_string();
                            page.blocks.insert(index + 1, copy);
                            duplicates.push(page.blocks[index + 1].id.clone());
                            index += 2;
                        } else {
                            index += 1;
                        }
                    }
                }
                if duplicates.is_empty() {
                    self.page_selection.clear();
                } else {
                    self.page_selection = duplicates;
                }
                self.block_text_selection = None;
                self.block_toolbar_panel = None;
                self.inline_selection = None;
                self.sync_crdt_structure();
            }
            Command::DeleteBlockSelection => {
                if let Some(selection) = self.block_text_selection.take() {
                    self.delete_selected_text(&selection, ctx);
                    return;
                }
                let selection: HashSet<String> = self.page_selection.iter().cloned().collect();
                let child_pages: Vec<String> = self
                    .workspace
                    .pages
                    .iter()
                    .flat_map(|page| page.blocks.iter())
                    .filter(|block| block.kind.is_child_page() && selection.contains(&block.id))
                    .map(|block| block.text.clone())
                    .collect();
                for child in child_pages {
                    self.workspace.trash_page(&child);
                }
                if let Some(page) = self.editable_page_mut() {
                    page.blocks.retain(|block| !selection.contains(&block.id));
                    if page.blocks.is_empty() {
                        page.blocks.push(Block::new(
                            Uuid::new_v4().to_string(),
                            BlockKind::Paragraph,
                            "",
                        ));
                    }
                }
                self.page_selection.clear();
                self.block_text_selection = None;
                self.block_toolbar_panel = None;
                self.inline_selection = None;
                self.sync_crdt_structure();
            }
            Command::ToggleBlockToolbarPanel(panel) => {
                self.block_toolbar_panel = if self.block_toolbar_panel == Some(panel) {
                    None
                } else {
                    Some(panel)
                };
                if self.block_toolbar_panel == Some(BlockToolbarPanel::Comment) {
                    self.refresh_members();
                }
            }
            Command::CloseBlockToolbarPanel => self.block_toolbar_panel = None,
            Command::ToggleBlockTextFormat {
                block,
                start,
                end,
                format,
            } => {
                if let Some(block) = self.find_block_mut(&block) {
                    toggle_text_format(block, start, end, format);
                }
            }
            Command::SetBlockTextColor {
                block,
                start,
                end,
                color,
            } => {
                if let Some(block) = self.find_block_mut(&block) {
                    set_text_color(block, start, end, &color);
                }
            }
            Command::SetSelectedBlocksTextColor(color) => {
                let ranges = self.selected_text_ranges();
                if let Some(page) = self.editable_page_mut() {
                    for (index, range) in ranges {
                        set_text_color(&mut page.blocks[index], range.start, range.end, &color);
                    }
                }
            }
            Command::ClearSelectedBlocksFormatting => {
                let ranges = self.selected_text_ranges();
                if let Some(page) = self.editable_page_mut() {
                    for (index, range) in ranges {
                        clear_text_format(&mut page.blocks[index], range.start, range.end);
                    }
                }
            }
            Command::ClearBlockTextFormatting { block, start, end } => {
                if let Some(block) = self.find_block_mut(&block) {
                    clear_text_format(block, start, end);
                }
            }
            Command::SetBlockTextLink {
                block,
                start,
                end,
                url,
            } => {
                if let Some(block) = self.find_block_mut(&block) {
                    set_text_link(block, start, end, &url);
                }
            }
            Command::SetSelectedBlocksLink(url) => {
                let ranges = self.selected_text_ranges();
                if let Some(page) = self.editable_page_mut() {
                    for (index, range) in ranges {
                        set_text_link(&mut page.blocks[index], range.start, range.end, &url);
                    }
                }
            }
            Command::MarkBlockTextEquation { block, start, end } => {
                if let Some(block) = self.find_block_mut(&block) {
                    mark_text_equation(block, start, end);
                }
            }
            Command::ToggleBlockReaction {
                block,
                start,
                end,
                emoji,
            } => {
                if let Some(block) = self.find_block_mut(&block) {
                    toggle_block_reaction(block, start, end, &emoji, "Local user");
                }
            }
            Command::ToggleSelectedBlocksReaction(emoji) => {
                let ranges = self.selected_text_ranges();
                let text_selection = self.block_text_selection.is_some();
                if let Some(page) = self.editable_page_mut() {
                    for (index, range) in ranges
                        .into_iter()
                        .filter(|(_, range)| !text_selection || !range.is_empty())
                    {
                        toggle_block_reaction(
                            &mut page.blocks[index],
                            range.start,
                            range.end,
                            &emoji,
                            "Local user",
                        );
                    }
                }
            }
            Command::SetInlineLinkInput(input) => self.inline_link_input = input,
            Command::SetInlineSelection { block, start, end } => {
                self.inline_selection = Some((block, start, end));
                self.inline_comment_block = None;
                self.inline_comment_status = None;
            }
            Command::ClearInlineSelection => {
                self.inline_selection = None;
                self.block_toolbar_panel = None;
            }
            Command::SetInlineCommentAttachment(path) => self.inline_comment_attachment = path,
            Command::SetInlineCommentStatus(status) => self.inline_comment_status = Some(status),
            Command::ToggleInlineCommentMentions => {
                self.inline_comment_mention_open = !self.inline_comment_mention_open;
            }
            Command::MentionInlineComment(name) => {
                if !self.inline_comment_input.is_empty()
                    && !self.inline_comment_input.ends_with(' ')
                {
                    self.inline_comment_input.push(' ');
                }
                self.inline_comment_input.push('@');
                self.inline_comment_input.push_str(&name);
                self.inline_comment_input.push(' ');
            }
            Command::CopyBlockText { block, start, end } => {
                if let Some(block) = self.workspace.block(&block) {
                    let chars: Vec<char> = block.text.chars().collect();
                    let start = start.min(chars.len());
                    let end = end.min(chars.len());
                    let (start, end) = if start <= end {
                        (start, end)
                    } else {
                        (end, start)
                    };
                    if start < end {
                        ctx.copy_text(chars[start..end].iter().collect());
                    }
                }
            }
            Command::CopyBlockSelection => {
                if let Some(page) = self.workspace.page(&self.current_page) {
                    let text = self
                        .selected_text_ranges()
                        .into_iter()
                        .map(|(index, range)| {
                            page.blocks[index]
                                .text
                                .chars()
                                .skip(range.start)
                                .take(range.len())
                                .collect::<String>()
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !text.is_empty() {
                        ctx.copy_text(text);
                    }
                }
            }
            other => debug_assert!(false, "unexpected blocks command: {other:?}"),
        }
    }

    fn selected_text_ranges(&self) -> Vec<(usize, std::ops::Range<usize>)> {
        self.workspace
            .page(&self.current_page)
            .map(|page| {
                selected_block_ranges(
                    &page.blocks,
                    &self.page_selection,
                    self.block_text_selection.as_ref(),
                )
            })
            .unwrap_or_default()
    }

    fn delete_selected_text(
        &mut self,
        selection: &super::super::block_selection::BlockTextSelection,
        ctx: &egui::Context,
    ) {
        self.page_selection.clear();
        self.block_toolbar_panel = None;
        self.inline_selection = None;
        let page_id = self.current_page.clone();
        let Some(page) = self.editable_page_mut() else {
            return;
        };
        let ranges = selection.ranges(&page.blocks);
        let Some((first, first_range)) = ranges.first() else {
            return;
        };
        let first_index = *first;
        let caret = first_range.start;
        let result =
            super::super::block_selection::delete_cross_block_ranges(&mut page.blocks, ranges);
        if page.blocks.is_empty() {
            page.blocks.push(Block::new(
                Uuid::new_v4().to_string(),
                BlockKind::Paragraph,
                "",
            ));
        }
        let index = first_index.min(page.blocks.len() - 1);
        let block = &page.blocks[index];
        if !block.kind.is_child_page() && !block.kind.is_divider() {
            let id = egui::Id::unique(("block_edit", &block.id, index));
            let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(caret.min(block.text.chars().count())),
                )));
            state.store(ctx, id);
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        for (block_id, text) in result.changed_text {
            self.apply_crdt(Command::CrdtTextChanged {
                page_id: page_id.clone(),
                block_id,
                text,
            });
        }
        if result.structure_changed {
            self.sync_crdt_structure();
        }
    }
}
