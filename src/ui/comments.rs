//! Inline comment thread projection for the page panel.
//!
//! The workspace stores v2 `CommentDto` records with an optional block/text
//! anchor. This module groups them per discussion and resolves the quoted block
//! text so the renderer stays independent of the comment model.

use crate::model::{
    Block, CommentAnchor, CommentDisplayName, CommentDto, CommentInput, ParentDto, RichText,
    Workspace,
};
use std::collections::BTreeMap;

/// One rendered comment inside an inline thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineCommentView {
    pub id: String,
    pub author: String,
    pub text: String,
    pub created_at: String,
    pub resolved: bool,
    pub read: bool,
    pub muted: bool,
    pub reactions: Vec<crate::model::BlockReaction>,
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
            text: comment.text.clone(),
            created_at: comment.created_at.clone(),
            resolved: comment.resolved,
            read: comment.read,
            muted: comment.muted,
            reactions: comment.reactions.clone(),
            block_level: false,
            reply_to: comment.reply_to.clone(),
        })
        .collect()
}

/// One discussion anchored to a block range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineThreadView {
    pub discussion_id: String,
    pub block_id: String,
    pub excerpt: String,
    pub comments: Vec<InlineCommentView>,
}

/// Root comment of a reply chain, following `reply_to` links.
fn thread_root_id<'a>(comment: &'a InlineCommentView, all: &'a [InlineCommentView]) -> &'a str {
    let mut current = comment;
    for _ in 0..16 {
        let Some(parent_id) = current.reply_to.as_deref() else {
            break;
        };
        let Some(parent) = all.iter().find(|candidate| candidate.id == parent_id) else {
            break;
        };
        current = parent;
    }
    current.id.as_str()
}

/// Order one discussion like the Notion side peek: top-level comments in time
/// order, each immediately followed by the replies that belong to it.
pub fn ordered_comments(comments: &[InlineCommentView]) -> Vec<InlineCommentView> {
    let mut ordered: Vec<InlineCommentView> = Vec::new();
    let mut roots: Vec<&InlineCommentView> = comments
        .iter()
        .filter(|comment| comment.reply_to.is_none())
        .collect();
    roots.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    for root in roots {
        ordered.push(root.clone());
        let mut replies: Vec<&InlineCommentView> = comments
            .iter()
            .filter(|comment| {
                comment.reply_to.is_some() && thread_root_id(comment, comments) == root.id
            })
            .collect();
        replies.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        ordered.extend(replies.into_iter().cloned());
    }
    // Orphan replies (their parent is not in this list) still render, after
    // the complete threads, so nothing is silently dropped.
    for comment in comments {
        if !ordered.iter().any(|row| row.id == comment.id) {
            ordered.push(comment.clone());
        }
    }
    ordered
}

/// Group anchored comments for one page by discussion, in block order.
pub fn inline_threads(workspace: &Workspace, page_id: &str) -> Vec<InlineThreadView> {
    let Some(page) = workspace.page(page_id) else {
        return Vec::new();
    };
    let block_order: BTreeMap<&str, usize> = page
        .blocks
        .iter()
        .enumerate()
        .map(|(index, block)| (block.id.as_str(), index))
        .collect();

    let mut threads: BTreeMap<(usize, u32, String), InlineThreadView> = BTreeMap::new();
    for comment in &workspace.comments {
        if comment_page(workspace, comment).as_deref() != Some(page_id) {
            continue;
        }
        let Some(anchor) = &comment.anchor else {
            continue;
        };
        let comment_view = InlineCommentView {
            id: comment.id.clone(),
            author: comment
                .display_name
                .as_ref()
                .map(|display| display.resolved_name.clone())
                .unwrap_or_else(|| comment.created_by.id.clone()),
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
            block_level: true,
            reply_to: None,
        };
        for range in anchor.all_ranges() {
            let Some(block) = workspace.block(&range.block_id) else {
                continue;
            };
            let key = (
                block_order
                    .get(range.block_id.as_str())
                    .copied()
                    .unwrap_or(usize::MAX),
                range.start as u32,
                comment.discussion_id.clone(),
            );
            let thread = threads.entry(key).or_insert_with(|| InlineThreadView {
                discussion_id: comment.discussion_id.clone(),
                block_id: range.block_id.clone(),
                excerpt: excerpt(&block.text, range.start, range.end),
                comments: Vec::new(),
            });
            if !thread
                .comments
                .iter()
                .any(|view| view.id == comment_view.id)
            {
                thread.comments.push(comment_view.clone());
            }
        }
    }

    let mut threads: Vec<InlineThreadView> = threads.into_values().collect();
    for thread in &mut threads {
        thread
            .comments
            .sort_by(|a, b| a.created_at.cmp(&b.created_at));
    }
    threads
}

/// Number of comments that touch each block of `page_id`. A comment spanning
/// several blocks counts once on every block it touches (spec-171).
pub fn comment_counts(
    workspace: &Workspace,
    page_id: &str,
) -> std::collections::BTreeMap<String, usize> {
    let mut counts = std::collections::BTreeMap::new();
    for comment in &workspace.comments {
        if comment_page(workspace, comment).as_deref() != Some(page_id) {
            continue;
        }
        let Some(anchor) = &comment.anchor else {
            continue;
        };
        let mut blocks = std::collections::HashSet::new();
        for range in anchor.all_ranges() {
            if blocks.insert(range.block_id.clone()) {
                *counts.entry(range.block_id).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// Character ranges on one block that carry a comment marker.
pub fn comment_ranges_for_block(
    workspace: &Workspace,
    page_id: &str,
    block_id: &str,
) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    for comment in &workspace.comments {
        if comment_page(workspace, comment).as_deref() != Some(page_id) {
            continue;
        }
        let Some(anchor) = &comment.anchor else {
            continue;
        };
        for range in anchor.all_ranges() {
            if range.block_id == block_id && range.start < range.end {
                ranges.push((range.start, range.end));
            }
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    ranges
}

/// Comment marker ranges grouped by block for one page.
pub fn comment_ranges_by_block(
    workspace: &Workspace,
    page_id: &str,
) -> std::collections::BTreeMap<String, Vec<(usize, usize)>> {
    let mut by_block: std::collections::BTreeMap<String, Vec<(usize, usize)>> =
        std::collections::BTreeMap::new();
    for comment in &workspace.comments {
        if comment_page(workspace, comment).as_deref() != Some(page_id) {
            continue;
        }
        let Some(anchor) = &comment.anchor else {
            continue;
        };
        for range in anchor.all_ranges() {
            if range.start < range.end {
                by_block
                    .entry(range.block_id)
                    .or_default()
                    .push((range.start, range.end));
            }
        }
    }
    for ranges in by_block.values_mut() {
        ranges.sort_unstable();
        ranges.dedup();
    }
    by_block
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
        display_name: Some(CommentDisplayName::Custom {
            name: "Local user".to_string(),
        }),
    }
}

fn comment_page(workspace: &Workspace, comment: &CommentDto) -> Option<String> {
    match &comment.parent {
        ParentDto::Page { page_id } => Some(page_id.clone()),
        ParentDto::Block { block_id } => workspace.page_id_for_block(block_id),
        _ => None,
    }
}

fn excerpt(text: &str, start: usize, end: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = start.min(chars.len());
    let end = end.clamp(start, chars.len());
    let selected: String = chars[start..end].iter().collect();
    let source = if selected.trim().is_empty() {
        &chars[..chars.len().min(80)]
    } else {
        &chars[start..end]
    };
    let mut excerpt: String = source.iter().take(80).collect();
    if source.len() > 80 {
        excerpt.push('…');
    }
    excerpt
}
