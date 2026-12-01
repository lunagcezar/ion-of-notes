//! Inline comment thread projection for the page panel.
//!
//! The workspace stores v2 `CommentDto` records with an optional block/text
//! anchor. This module groups them per discussion and resolves the quoted block
//! text so the renderer stays independent of the comment model.

use crate::model::{
    Block, BlockReaction, CommentAnchor, CommentDisplayName, CommentDto, CommentInput, ParentDto,
    RichText, Workspace,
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
            text: comment.text.clone(),
            created_at: comment.created_at.clone(),
            resolved: comment.resolved,
            read: comment.read,
            muted: comment.muted,
            reactions: comment.reactions.clone(),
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

/// Group anchored comments for one page by discussion. Every range of a
/// multi-block selection contributes one quoted line to the same thread, so the
/// comment reads as one comment with line breaks.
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

    let mut threads: Vec<InlineThreadView> = Vec::new();
    for comment in &workspace.comments {
        if comment_page(workspace, comment).as_deref() != Some(page_id) {
            continue;
        }
        let Some(anchor) = &comment.anchor else {
            continue;
        };
        let mut ranges = anchor.all_ranges();
        ranges.retain(|range| workspace.block(&range.block_id).is_some());
        ranges.sort_by_key(|range| {
            (
                block_order
                    .get(range.block_id.as_str())
                    .copied()
                    .unwrap_or(usize::MAX),
                range.start,
            )
        });
        ranges.dedup_by(|a, b| a.block_id == b.block_id && a.start == b.start && a.end == b.end);
        let Some(first) = ranges.first() else {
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
            attachments: Vec::new(),
            block_level: true,
            reply_to: None,
        };
        let thread = match threads
            .iter_mut()
            .find(|thread| thread.discussion_id == comment.discussion_id)
        {
            Some(thread) => thread,
            None => {
                threads.push(InlineThreadView {
                    discussion_id: comment.discussion_id.clone(),
                    block_id: first.block_id.clone(),
                    block_ids: Vec::new(),
                    excerpt: String::new(),
                    comments: Vec::new(),
                });
                threads.last_mut().expect("just pushed")
            }
        };
        for range in &ranges {
            if !thread.block_ids.iter().any(|id| id == &range.block_id) {
                thread.block_ids.push(range.block_id.clone());
            }
            let Some(block) = workspace.block(&range.block_id) else {
                continue;
            };
            let line = excerpt(&block.text, range.start, range.end);
            if line.trim().is_empty() || thread.excerpt.lines().any(|existing| existing == line) {
                continue;
            }
            if !thread.excerpt.is_empty() {
                thread.excerpt.push('\n');
            }
            thread.excerpt.push_str(&line);
        }
        if !thread
            .comments
            .iter()
            .any(|view| view.id == comment_view.id)
        {
            thread.comments.push(comment_view);
        }
    }

    for thread in &mut threads {
        thread
            .comments
            .sort_by(|a, b| a.created_at.cmp(&b.created_at));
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
) -> std::collections::BTreeMap<String, Vec<CommentMark>> {
    let mut by_block: std::collections::BTreeMap<String, Vec<CommentMark>> =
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
                    .push(CommentMark {
                        comment_id: comment.id.clone(),
                        start: range.start,
                        end: range.end,
                    });
            }
        }
    }
    for marks in by_block.values_mut() {
        marks.sort_by(|a, b| {
            (a.start, a.end, a.comment_id.as_str()).cmp(&(b.start, b.end, b.comment_id.as_str()))
        });
        marks.dedup();
    }
    by_block
}

/// Comment marker ranges grouped by block for one page.
pub fn comment_ranges_by_block(
    workspace: &Workspace,
    page_id: &str,
) -> std::collections::BTreeMap<String, Vec<(usize, usize)>> {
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

/// Toggle the local user's single reaction on a comment. Notion keeps at most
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
