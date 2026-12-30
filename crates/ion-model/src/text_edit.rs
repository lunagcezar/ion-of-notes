//! Character-offset text edits and comment-anchor rebasing (spec-183).
//!
//! The editor and the server both need to know what changed in a block so a
//! comment highlight can follow the text instead of drifting. The edit is
//! expressed in character offsets, the same unit as `CommentAnchor`.

use super::dto::CommentDto;

/// One replacement at a character offset: `delete` old characters are removed
/// and `insert` is placed at the same position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub at: usize,
    pub delete: usize,
    pub insert: String,
}

impl TextEdit {
    /// Derive the smallest character edit between two strings, or `None` when
    /// they are equal. The common append and backspace paths avoid scanning
    /// the whole text.
    pub fn between(old: &str, new: &str) -> Option<Self> {
        if old == new {
            return None;
        }
        let old_chars = old.chars().count();
        let new_chars = new.chars().count();
        if let Some(insert) = new.strip_prefix(old) {
            return Some(Self {
                at: old_chars,
                delete: 0,
                insert: insert.to_string(),
            });
        }
        if old.starts_with(new) {
            return Some(Self {
                at: new_chars,
                delete: old_chars.saturating_sub(new_chars),
                insert: String::new(),
            });
        }
        let prefix = old
            .chars()
            .zip(new.chars())
            .take_while(|(left, right)| left == right)
            .count();
        let suffix = old
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take_while(|(left, right)| left == right)
            .count()
            .min(old_chars.min(new_chars).saturating_sub(prefix));
        let delete = old_chars - prefix - suffix;
        let insert_chars = new_chars - prefix - suffix;
        let start = char_byte_index(new, prefix);
        let end = char_byte_index(new, prefix + insert_chars);
        Some(Self {
            at: prefix,
            delete,
            insert: new[start..end].to_string(),
        })
    }

    /// Derive character edits between two strings. A bounded Myers search
    /// preserves unchanged middle runs in ordinary edits (spec 0701). Changes
    /// outside the search budget replace the changed interval in one edit.
    pub fn diff_between(old: &str, new: &str) -> Vec<Self> {
        let Some(replacement) = Self::between(old, new) else {
            return Vec::new();
        };
        if replacement.delete == 0 || replacement.insert.is_empty() {
            return vec![replacement];
        }
        let old_chars: Vec<char> = old
            .chars()
            .skip(replacement.at)
            .take(replacement.delete)
            .collect();
        let new_chars: Vec<char> = replacement.insert.chars().collect();
        let Some(ops) = shortest_edit(&old_chars, &new_chars) else {
            return vec![replacement];
        };
        let mut edits = Vec::new();
        let mut old_pos = replacement.at;
        let mut pending: Option<Self> = None;
        let flush = |edits: &mut Vec<Self>, pending: &mut Option<Self>| {
            if let Some(edit) = pending.take() {
                edits.push(edit);
            }
        };
        for op in ops {
            match op {
                DiffOp::Equal => {
                    flush(&mut edits, &mut pending);
                    old_pos += 1;
                }
                DiffOp::Delete => {
                    let edit = pending.get_or_insert_with(|| Self {
                        at: old_pos,
                        delete: 0,
                        insert: String::new(),
                    });
                    edit.delete += 1;
                    old_pos += 1;
                }
                DiffOp::Insert(ch) => {
                    let edit = pending.get_or_insert_with(|| Self {
                        at: old_pos,
                        delete: 0,
                        insert: String::new(),
                    });
                    edit.insert.push(ch);
                }
            }
        }
        flush(&mut edits, &mut pending);
        edits
    }

    /// Number of characters inserted.
    pub fn insert_len(&self) -> usize {
        self.insert.chars().count()
    }
}

enum DiffOp {
    Equal,
    Delete,
    Insert(char),
}

// The search trace stores at most 257 rows of 514 offsets (about 1 MiB
// with 64-bit offsets), independently of the size of the changed interval.
const MAX_EDIT_DISTANCE: usize = 256;

fn shortest_edit(old: &[char], new: &[char]) -> Option<Vec<DiffOp>> {
    if old.len().abs_diff(new.len()) > MAX_EDIT_DISTANCE {
        return None;
    }
    let n = old.len() as isize;
    let m = new.len() as isize;
    let max = (old.len() + new.len()).min(MAX_EDIT_DISTANCE);
    let offset = max as isize;
    let mut v = vec![0isize; 2 * max + 2];
    let mut trace = Vec::new();
    for d in 0..=max as isize {
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let idx = (k + offset) as usize;
            let mut x = if k == -d || (k != d && v[idx - 1] < v[idx + 1]) {
                v[idx + 1]
            } else {
                v[idx - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && old[x as usize] == new[y as usize] {
                x += 1;
                y += 1;
            }
            v[idx] = x;
            if x >= n && y >= m {
                return Some(backtrack(&trace, old, new, d, offset));
            }
            k += 2;
        }
    }
    None
}

fn backtrack(
    trace: &[Vec<isize>],
    old: &[char],
    new: &[char],
    d_max: isize,
    offset: isize,
) -> Vec<DiffOp> {
    let mut x = old.len() as isize;
    let mut y = new.len() as isize;
    let mut ops = Vec::new();
    for d in (0..=d_max).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let prev_k =
            if k == -d || (k != d && v[(k - 1 + offset) as usize] < v[(k + 1 + offset) as usize]) {
                k + 1
            } else {
                k - 1
            };
        let prev_x = v[(prev_k + offset) as usize];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            ops.push(DiffOp::Equal);
        }
        if d > 0 {
            if x == prev_x {
                y -= 1;
                ops.push(DiffOp::Insert(new[y as usize]));
            } else {
                x -= 1;
                ops.push(DiffOp::Delete);
            }
        }
    }
    ops.reverse();
    ops
}

/// Rebase every range of one comment that touches `block_id`.
///
/// The mapping treats an insertion exactly at the range start as part of the
/// range, an insertion exactly at the end as outside it, and a replacement
/// that covers the range as the range moving onto the inserted text. This
/// keeps a highlight attached to its original text without swallowing text
/// typed immediately after it (spec-183).
pub fn rebase_comment_anchor(comment: &mut CommentDto, block_id: &str, edit: &TextEdit) -> bool {
    let Some(anchor) = &mut comment.anchor else {
        return false;
    };
    let mut changed = false;
    if anchor.ranges.is_empty() {
        if anchor.block_id == block_id {
            let (start, end) = rebase_range(anchor.start, anchor.end, edit);
            changed = (start, end) != (anchor.start, anchor.end);
            anchor.start = start;
            anchor.end = end;
        }
        return changed;
    }
    let mut changed = false;
    for range in &mut anchor.ranges {
        if range.block_id != block_id {
            continue;
        }
        let (start, end) = rebase_range(range.start, range.end, edit);
        if (start, end) != (range.start, range.end) {
            changed = true;
        }
        range.start = start;
        range.end = end;
    }
    if let Some(first) = anchor.ranges.first() {
        anchor.block_id = first.block_id.clone();
        anchor.start = first.start;
        anchor.end = first.end;
    }
    changed
}

/// Rebase every comment anchored to a block. Returns the number of comments
/// that changed.
pub fn rebase_comments_for_block(
    comments: &mut [CommentDto],
    block_id: &str,
    edit: &TextEdit,
) -> usize {
    let mut changed = 0;
    for comment in comments {
        if rebase_comment_anchor(comment, block_id, edit) {
            changed += 1;
        }
    }
    changed
}

/// Rebase comments after a whole page changed. Blocks are matched by id; a
/// block whose text changed contributes one edit and all comments on it move
/// together.
pub fn rebase_comments_between_pages(
    comments: &mut [CommentDto],
    old: &super::page::Page,
    new: &super::page::Page,
) -> usize {
    use std::collections::HashMap;
    let mut old_text = HashMap::new();
    let mut new_text = HashMap::new();
    collect_texts(&old.blocks, &mut old_text);
    collect_texts(&new.blocks, &mut new_text);
    let mut changed = 0;
    for (block_id, before) in &old_text {
        let Some(after) = new_text.get(block_id) else {
            continue;
        };
        if let Some(edit) = TextEdit::between(before, after) {
            changed += rebase_comments_for_block(comments, block_id, &edit);
        }
    }
    changed
}

fn collect_texts<'a>(
    blocks: &'a [super::block::Block],
    texts: &mut std::collections::HashMap<&'a str, &'a str>,
) {
    for block in blocks {
        texts.insert(block.id.as_str(), block.text.as_str());
        collect_texts(&block.children, texts);
    }
}

fn rebase_range(start: usize, end: usize, edit: &TextEdit) -> (usize, usize) {
    let start = map_start(start, edit);
    let end = map_end(end, edit).max(start);
    (start, end)
}

fn map_start(position: usize, edit: &TextEdit) -> usize {
    let deleted_end = edit.at + edit.delete;
    let inserted = edit.insert_len();
    if position < edit.at {
        position
    } else if position > deleted_end {
        position - edit.delete + inserted
    } else if edit.delete == 0 {
        // Insertion exactly at the start belongs to the range.
        position
    } else {
        edit.at
    }
}

fn map_end(position: usize, edit: &TextEdit) -> usize {
    let deleted_end = edit.at + edit.delete;
    let inserted = edit.insert_len();
    if position <= edit.at {
        position
    } else if position >= deleted_end {
        position - edit.delete + inserted
    } else {
        edit.at + inserted
    }
}

fn char_byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}
