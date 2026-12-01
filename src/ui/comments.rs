//! Inline comment thread projection for the page panel.
//!
//! The workspace stores v2 `CommentDto` records with an optional block/text
//! anchor. This module groups them per discussion and resolves the quoted block
//! text so the renderer stays independent of the comment model.
//!
//! One [`PageCommentProjection`] is built per page and cached by
//! [`CommentCache`]. Threads, counts, marks and page-level rows therefore share
//! a single workspace pass instead of four independent scans per frame
//! (spec-182).

use crate::model::{
    Block, BlockReaction, CommentAnchor, CommentDisplayName, CommentDto, CommentInput,
    CommentRange, FileObject, ParentDto, RichText, Workspace,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Pre-aggregated reaction chip. Computing this once per projection avoids a
/// linear scan per reaction row on every frame (spec-182).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionSummary {
    pub emoji: String,
    pub count: usize,
    pub mine: bool,
}

impl ReactionSummary {
    fn summarize(reactions: &[BlockReaction], current_member_id: &str) -> Vec<Self> {
        let mut summary: Vec<Self> = Vec::new();
        for reaction in reactions {
            if let Some(chip) = summary.iter_mut().find(|chip| chip.emoji == reaction.emoji) {
                chip.count += 1;
                chip.mine |= reaction.created_by.as_deref() == Some(current_member_id);
            } else {
                summary.push(Self {
                    emoji: reaction.emoji.clone(),
                    count: 1,
                    mine: reaction.created_by.as_deref() == Some(current_member_id),
                });
            }
        }
        summary
    }
}

/// One rendered comment inside an inline thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineCommentView {
    pub id: String,
    pub author: String,
    /// Stable identity used for authorization and reaction ownership.
    pub author_id: String,
    pub text: String,
    pub created_at: String,
    pub resolved: bool,
    pub read: bool,
    pub muted: bool,
    pub reactions: Vec<crate::model::BlockReaction>,
    pub reaction_chips: Vec<ReactionSummary>,
    pub attachments: Vec<String>,
    pub block_level: bool,
    /// Parent comment id when this row is a reply.
    pub reply_to: Option<String>,
}

/// Project page-level comments into the shared comment row shape.
pub fn page_comment_views(page: &crate::model::Page) -> Vec<InlineCommentView> {
    page.comments
        .iter()
        .map(|comment| InlineCommentView {
            id: comment.id.clone(),
            author: comment.author.clone(),
            author_id: comment.author.clone(),
            text: comment.text.clone(),
            created_at: comment.created_at.clone(),
            resolved: comment.resolved,
            read: comment.read,
            muted: comment.muted,
            reactions: comment.reactions.clone(),
            reaction_chips: ReactionSummary::summarize(&comment.reactions, "Local user"),
            attachments: comment.attachments.clone(),
            block_level: false,
            reply_to: comment.reply_to.clone(),
        })
        .collect()
}

/// One discussion anchored to one or more block ranges. A selection that
/// crosses blocks stays one thread; `excerpt` joins the touched lines with a
/// newline (spec-176).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineThreadView {
    pub discussion_id: String,
    pub block_id: String,
    pub block_ids: Vec<String>,
    pub excerpt: String,
    pub comments: Vec<InlineCommentView>,
}

/// Everything the page renderer needs from the comment collection. Built once
/// per data revision, then read by the editor, counters, block popup, page
/// discussion and the side peek.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageCommentProjection {
    pub page_id: String,
    pub threads: Vec<InlineThreadView>,
    pub threads_by_block: HashMap<String, Vec<usize>>,
    pub counts: BTreeMap<String, usize>,
    pub marks: BTreeMap<String, Vec<CommentMark>>,
    /// Page-level conversation rows (legacy page comments plus v2 comments
    /// whose parent is the page), already ordered by thread.
    pub page_rows: Vec<InlineCommentView>,
    pub mention_pages: Vec<(String, String)>,
}

impl PageCommentProjection {
    /// Threads touching one block, in page order.
    pub fn threads_for_block(&self, block_id: &str) -> Vec<&InlineThreadView> {
        self.threads_by_block
            .get(block_id)
            .map(|indices| {
                indices
                    .iter()
                    .filter_map(|index| self.threads.get(*index))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn has_page_comments(&self) -> bool {
        !self.page_rows.is_empty()
    }
}

/// Build the complete comment projection for one page with a single pass over
/// `workspace.comments` and the page blocks.
pub fn build_page_comments(
    workspace: &Workspace,
    page_id: &str,
    current_member_id: &str,
) -> PageCommentProjection {
    let Some(page) = workspace.page(page_id) else {
        return PageCommentProjection::default();
    };
    let mut block_order: HashMap<&str, usize> = HashMap::new();
    let mut block_text: HashMap<&str, &str> = HashMap::new();
    collect_block_index(page, &mut block_order, &mut block_text);

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut marks: BTreeMap<String, Vec<CommentMark>> = BTreeMap::new();
    let mut threads: Vec<InlineThreadView> = Vec::new();
    let mut thread_index: HashMap<String, usize> = HashMap::new();
    let mut page_rows: Vec<InlineCommentView> = page_comment_views(page);

    for comment in &workspace.comments {
        if !comment_belongs_to_page(comment, page_id, &block_order) {
            continue;
        }
        let summary = ReactionSummary::summarize(&comment.reactions, current_member_id);
        let view = comment_view(workspace, comment, summary);
        if matches!(comment.parent, ParentDto::Page { .. }) {
            page_rows.push(view.clone());
        }
        let Some(anchor) = &comment.anchor else {
            continue;
        };
        let mut ranges = ordered_ranges(anchor, &block_order);
        ranges.dedup_by(|a, b| a.block_id == b.block_id && a.start == b.start && a.end == b.end);
        let Some(first) = ranges.first().cloned() else {
            continue;
        };

        // Counts and marks per block are derived from the same ranges.
        let mut touched: HashSet<&str> = HashSet::new();
        for range in &ranges {
            if touched.insert(range.block_id.as_str()) {
                *counts.entry(range.block_id.clone()).or_insert(0) += 1;
            }
            if range.start < range.end {
                marks
                    .entry(range.block_id.clone())
                    .or_default()
                    .push(CommentMark {
                        comment_id: comment.id.clone(),
                        start: range.start,
                        end: range.end,
                    });
            }
        }

        let index = match thread_index.get(&comment.discussion_id).copied() {
            Some(index) => index,
            None => {
                let index = threads.len();
                thread_index.insert(comment.discussion_id.clone(), index);
                threads.push(InlineThreadView {
                    discussion_id: comment.discussion_id.clone(),
                    block_id: first.block_id.clone(),
                    block_ids: Vec::new(),
                    excerpt: String::new(),
                    comments: Vec::new(),
                });
                index
            }
        };
        let thread = &mut threads[index];
        for range in &ranges {
            if !thread.block_ids.iter().any(|id| id == &range.block_id) {
                thread.block_ids.push(range.block_id.clone());
            }
            let Some(text) = block_text.get(range.block_id.as_str()).copied() else {
                continue;
            };
            let line = excerpt(text, range.start, range.end);
            if line.trim().is_empty() || thread.excerpt.lines().any(|existing| existing == line) {
                continue;
            }
            if !thread.excerpt.is_empty() {
                thread.excerpt.push('\n');
            }
            thread.excerpt.push_str(&line);
        }
        if !thread.comments.iter().any(|view| view.id == comment.id) {
            thread.comments.push(view);
        }
    }

    // Replies are ordered below their discussion root. The first comment of a
    // discussion becomes the root and later comments become replies, so inline
    // v2 threads render with the same shape as the legacy page conversation.
    for thread in &mut threads {
        thread
            .comments
            .sort_by(|a, b| a.created_at.cmp(&b.created_at));
        if let Some(root) = thread.comments.first().map(|comment| comment.id.clone()) {
            for comment in thread.comments.iter_mut().skip(1) {
                if comment.reply_to.is_none() {
                    comment.reply_to = Some(root.clone());
                }
            }
        }
    }
    threads.sort_by_key(|thread| {
        (
            thread
                .block_ids
                .iter()
                .filter_map(|id| block_order.get(id.as_str()).copied())
                .min()
                .unwrap_or(usize::MAX),
            thread.discussion_id.clone(),
        )
    });

    let mut threads_by_block: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, thread) in threads.iter().enumerate() {
        for block_id in &thread.block_ids {
            threads_by_block
                .entry(block_id.clone())
                .or_default()
                .push(index);
        }
    }
    for block_marks in marks.values_mut() {
        block_marks.sort_by(|a, b| {
            (a.start, a.end, a.comment_id.as_str()).cmp(&(b.start, b.end, b.comment_id.as_str()))
        });
        block_marks.dedup();
    }
    page_rows = ordered_comments(&page_rows);
    let mention_pages = workspace
        .pages
        .iter()
        .map(|page| (page.id.clone(), page.title.clone()))
        .collect();

    PageCommentProjection {
        page_id: page_id.to_string(),
        threads,
        threads_by_block,
        counts,
        marks,
        page_rows,
        mention_pages,
    }
}

/// Cache keyed by page and a cheap content fingerprint. A frame with no
/// comment or draft change reuses the same projection without allocating.
#[derive(Default)]
pub struct CommentCache {
    key: Option<(String, u64)>,
    projection: Arc<PageCommentProjection>,
}

impl CommentCache {
    pub fn get(
        &mut self,
        workspace: &Workspace,
        page_id: &str,
        current_member_id: &str,
    ) -> Arc<PageCommentProjection> {
        let key = (
            page_id.to_string(),
            comment_fingerprint(workspace, page_id, current_member_id),
        );
        if self.key.as_ref() != Some(&key) {
            self.projection = Arc::new(build_page_comments(workspace, page_id, current_member_id));
            self.key = Some(key);
        }
        Arc::clone(&self.projection)
    }

    /// Drop the projection after a text, structure or comment mutation that the
    /// fingerprint cannot see cheaply.
    pub fn invalidate(&mut self) {
        self.key = None;
    }
}

fn comment_fingerprint(workspace: &Workspace, page_id: &str, current_member_id: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    page_id.hash(&mut hasher);
    current_member_id.hash(&mut hasher);
    for page in &workspace.pages {
        page.id.hash(&mut hasher);
        page.title.hash(&mut hasher);
    }
    if let Some(page) = workspace.page(page_id) {
        page.blocks.len().hash(&mut hasher);
        for comment in &page.comments {
            comment.id.hash(&mut hasher);
            comment.author.hash(&mut hasher);
            comment.text.hash(&mut hasher);
            comment.created_at.hash(&mut hasher);
            comment.resolved.hash(&mut hasher);
            comment.read.hash(&mut hasher);
            comment.muted.hash(&mut hasher);
            comment.reactions.len().hash(&mut hasher);
            comment.reply_to.hash(&mut hasher);
        }
    }
    for comment in &workspace.comments {
        comment.id.hash(&mut hasher);
        comment.discussion_id.hash(&mut hasher);
        comment.created_time.hash(&mut hasher);
        comment.last_edited_time.hash(&mut hasher);
        comment.resolved.hash(&mut hasher);
        comment.read.hash(&mut hasher);
        comment.muted.hash(&mut hasher);
        comment.reactions.len().hash(&mut hasher);
        for reaction in &comment.reactions {
            reaction.emoji.hash(&mut hasher);
            reaction.created_by.hash(&mut hasher);
        }
        for text in &comment.rich_text {
            text.plain_text().hash(&mut hasher);
        }
        for attachment in &comment.attachments {
            attachment.category.hash(&mut hasher);
        }
        match &comment.parent {
            ParentDto::Page { page_id } => page_id.hash(&mut hasher),
            ParentDto::Block { block_id } => block_id.hash(&mut hasher),
            _ => 0u8.hash(&mut hasher),
        }
        if let Some(anchor) = &comment.anchor {
            anchor.block_id.hash(&mut hasher);
            anchor.start.hash(&mut hasher);
            anchor.end.hash(&mut hasher);
            anchor.ranges.len().hash(&mut hasher);
            for range in &anchor.ranges {
                range.block_id.hash(&mut hasher);
                range.start.hash(&mut hasher);
                range.end.hash(&mut hasher);
            }
        }
    }
    hasher.finish()
}

fn comment_belongs_to_page(
    comment: &CommentDto,
    page_id: &str,
    block_order: &HashMap<&str, usize>,
) -> bool {
    match &comment.parent {
        ParentDto::Page { page_id: parent } => parent == page_id,
        ParentDto::Block { block_id } => block_order.contains_key(block_id.as_str()),
        _ => false,
    }
}

fn comment_view(
    workspace: &Workspace,
    comment: &CommentDto,
    reaction_chips: Vec<ReactionSummary>,
) -> InlineCommentView {
    InlineCommentView {
        id: comment.id.clone(),
        author: comment
            .display_name
            .as_ref()
            .map(|display| display.resolved_name.clone())
            .unwrap_or_else(|| comment.created_by.id.clone()),
        author_id: comment.created_by.id.clone(),
        text: comment
            .rich_text
            .iter()
            .map(RichText::plain_text)
            .collect::<Vec<_>>()
            .join(""),
        created_at: comment.created_time.clone(),
        resolved: comment.resolved,
        read: comment.read,
        muted: comment.muted,
        reactions: comment.reactions.clone(),
        reaction_chips,
        attachments: comment
            .attachments
            .iter()
            .map(|attachment| attachment_label(workspace, attachment))
            .collect(),
        block_level: true,
        reply_to: None,
    }
}

fn attachment_label(workspace: &Workspace, attachment: &crate::model::CommentAttachment) -> String {
    match &attachment.file {
        FileObject::File { url, .. } | FileObject::External { url } => {
            let id = url.rsplit('/').next().unwrap_or(url);
            workspace
                .file_uploads
                .iter()
                .find(|upload| upload.id == id)
                .and_then(|upload| upload.filename.clone())
                .unwrap_or_else(|| id.to_string())
        }
        FileObject::FileUpload { id } => workspace
            .file_uploads
            .iter()
            .find(|upload| upload.id == *id)
            .and_then(|upload| upload.filename.clone())
            .unwrap_or_else(|| id.clone()),
    }
}

fn collect_block_index<'a>(
    page: &'a crate::model::Page,
    order: &mut HashMap<&'a str, usize>,
    text: &mut HashMap<&'a str, &'a str>,
) {
    fn walk<'a>(
        blocks: &'a [Block],
        order: &mut HashMap<&'a str, usize>,
        text: &mut HashMap<&'a str, &'a str>,
    ) {
        for block in blocks {
            let index = order.len();
            order.insert(block.id.as_str(), index);
            text.insert(block.id.as_str(), block.text.as_str());
            walk(&block.children, order, text);
        }
    }
    walk(&page.blocks, order, text);
}

fn ordered_ranges(anchor: &CommentAnchor, block_order: &HashMap<&str, usize>) -> Vec<CommentRange> {
    let mut ranges: Vec<CommentRange> = anchor
        .all_ranges()
        .into_iter()
        .filter(|range| block_order.contains_key(range.block_id.as_str()))
        .collect();
    ranges.sort_by_key(|range| {
        (
            block_order
                .get(range.block_id.as_str())
                .copied()
                .unwrap_or(usize::MAX),
            range.start,
        )
    });
    ranges
}

/// Order one discussion like the Notion side peek: top-level comments in time
/// order, each immediately followed by the replies that belong to it.
pub fn ordered_comments(comments: &[InlineCommentView]) -> Vec<InlineCommentView> {
    let by_id: HashMap<&str, &InlineCommentView> = comments
        .iter()
        .map(|comment| (comment.id.as_str(), comment))
        .collect();
    let mut roots: Vec<&InlineCommentView> = Vec::new();
    let mut replies: HashMap<&str, Vec<&InlineCommentView>> = HashMap::new();
    for comment in comments {
        match comment.reply_to.as_deref() {
            None => roots.push(comment),
            Some(_) => {
                let root = comment_root_id(comment, &by_id);
                if by_id.contains_key(root) && root != comment.id {
                    replies.entry(root).or_default().push(comment);
                } else {
                    // Orphan replies still render after the complete threads.
                    roots.push(comment);
                }
            }
        }
    }
    roots.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    let mut ordered = Vec::with_capacity(comments.len());
    let mut seen: HashSet<&str> = HashSet::with_capacity(comments.len());
    for root in roots {
        if seen.insert(root.id.as_str()) {
            ordered.push(root.clone());
        }
        if let Some(children) = replies.get_mut(root.id.as_str()) {
            children.sort_by(|a, b| a.created_at.cmp(&b.created_at));
            for reply in children.iter().copied() {
                if seen.insert(reply.id.as_str()) {
                    ordered.push(reply.clone());
                }
            }
        }
    }
    for comment in comments {
        if seen.insert(comment.id.as_str()) {
            ordered.push(comment.clone());
        }
    }
    ordered
}

fn comment_root_id<'a>(
    comment: &'a InlineCommentView,
    by_id: &HashMap<&'a str, &'a InlineCommentView>,
) -> &'a str {
    let mut current = comment;
    for _ in 0..16 {
        let Some(parent_id) = current.reply_to.as_deref() else {
            break;
        };
        let Some(parent) = by_id.get(parent_id) else {
            break;
        };
        current = parent;
    }
    current.id.as_str()
}

/// Group anchored comments for one page by discussion.
pub fn inline_threads(workspace: &Workspace, page_id: &str) -> Vec<InlineThreadView> {
    build_page_comments(workspace, page_id, "Local user").threads
}

/// Number of comments that touch each block of `page_id`.
pub fn comment_counts(workspace: &Workspace, page_id: &str) -> BTreeMap<String, usize> {
    build_page_comments(workspace, page_id, "Local user").counts
}

/// Character ranges on one block that carry a comment marker.
pub fn comment_ranges_for_block(
    workspace: &Workspace,
    page_id: &str,
    block_id: &str,
) -> Vec<(usize, usize)> {
    let marks = build_page_comments(workspace, page_id, "Local user").marks;
    marks
        .get(block_id)
        .map(|marks| {
            let mut ranges: Vec<(usize, usize)> =
                marks.iter().map(|mark| (mark.start, mark.end)).collect();
            ranges.sort_unstable();
            ranges.dedup();
            ranges
        })
        .unwrap_or_default()
}

/// One comment marker: the comment that owns a character range, so the
/// renderer can highlight only the hovered discussion (spec-176).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentMark {
    pub comment_id: String,
    pub start: usize,
    pub end: usize,
}

/// Comment markers grouped by block, keeping the owning comment id.
pub fn comment_marks_by_block(
    workspace: &Workspace,
    page_id: &str,
) -> BTreeMap<String, Vec<CommentMark>> {
    build_page_comments(workspace, page_id, "Local user").marks
}

/// Comment marker ranges grouped by block for one page.
pub fn comment_ranges_by_block(
    workspace: &Workspace,
    page_id: &str,
) -> BTreeMap<String, Vec<(usize, usize)>> {
    comment_marks_by_block(workspace, page_id)
        .into_iter()
        .map(|(block, marks)| {
            let mut ranges: Vec<(usize, usize)> = marks
                .into_iter()
                .map(|mark| (mark.start, mark.end))
                .collect();
            ranges.sort_unstable();
            ranges.dedup();
            (block, ranges)
        })
        .collect()
}

/// Toggle the current user's single reaction on a comment. Notion keeps at most
/// one reaction per user per comment: choosing another emoji replaces it and
/// choosing the same emoji removes it (spec-177).
pub fn toggle_user_reaction(reactions: &mut Vec<BlockReaction>, emoji: &str, user: &str) {
    if let Some(index) = reactions
        .iter()
        .position(|reaction| reaction.created_by.as_deref() == Some(user))
    {
        if reactions[index].emoji == emoji {
            reactions.remove(index);
        } else {
            reactions[index].emoji = emoji.to_string();
        }
    } else {
        reactions.push(BlockReaction {
            emoji: emoji.to_string(),
            start: 0,
            end: 0,
            created_by: Some(user.to_string()),
        });
    }
}

/// Build the API input for an inline comment spanning the whole block.
pub fn inline_comment_input(block: &Block, text: &str) -> CommentInput {
    CommentInput {
        parent: ParentDto::Block {
            block_id: block.id.clone(),
        },
        discussion_id: None,
        property_id: None,
        anchor: Some(CommentAnchor {
            block_id: block.id.clone(),
            start: 0,
            end: block.text.chars().count(),
            ranges: Vec::new(),
        }),
        rich_text: vec![RichText::text(text)],
        attachments: Vec::new(),
        display_name: Some(CommentDisplayName::User),
    }
}

/// The discussion id that a reply to `comment_id` must join.
pub fn discussion_for_comment(workspace: &Workspace, comment_id: &str) -> Option<String> {
    if let Some(comment) = workspace
        .comments
        .iter()
        .find(|comment| comment.id == comment_id)
    {
        return Some(comment.discussion_id.clone());
    }
    workspace
        .pages
        .iter()
        .flat_map(|page| page.comments.iter())
        .find(|comment| comment.id == comment_id)
        .and_then(|comment| comment.reply_to.clone())
        .or_else(|| Some(comment_id.to_string()))
}

/// Build a quoted excerpt without allocating the whole block text as a
/// `Vec<char>`. Only the selected range (or the first 80 characters when the
/// selection is blank) is copied (spec-182).
fn excerpt(text: &str, start: usize, end: usize) -> String {
    let mut source = String::with_capacity(80);
    let mut selected = String::new();
    let mut selected_chars = 0usize;
    for (index, ch) in text.chars().enumerate() {
        if index >= 80 && index >= end {
            break;
        }
        if index < 80 {
            source.push(ch);
        }
        if index >= start && index < end && selected_chars < 80 {
            selected.push(ch);
            selected_chars += 1;
        }
    }
    let chosen = if selected.trim().is_empty() {
        source
    } else {
        selected
    };
    let char_count = chosen.chars().count();
    let mut excerpt: String = chosen.chars().take(80).collect();
    if char_count > 80 {
        excerpt.push('…');
    }
    excerpt
}
