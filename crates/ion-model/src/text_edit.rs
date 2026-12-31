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
    /// preserves unchanged middle runs in ordinary edits (specs 0701 and
    /// 0714). Changes outside the search budget recursively preserve the
    /// longest unchanged internal anchors before replacing unmatched regions
    /// (spec 0727).
    pub fn diff_between(old: &str, new: &str) -> Vec<Self> {
        let Some(replacement) = Self::between(old, new) else {
            return Vec::new();
        };
        if replacement.delete == 0 || replacement.insert.is_empty() {
            return vec![replacement];
        }
        let old_chars: Vec<char> = old.chars().collect();
        let old_slice = &old_chars[replacement.at..replacement.at + replacement.delete];
        let new_chars: Vec<char> = replacement.insert.chars().collect();
        if let Some(ops) = shortest_edit(old_slice, &new_chars) {
            return ops_to_edits(&ops, replacement.at);
        }
        let mut edits = Vec::new();
        let mut anchors = 0usize;
        anchor_diff(
            old_slice,
            &new_chars,
            replacement.at,
            &mut edits,
            MAX_ANCHOR_DEPTH,
            &mut anchors,
        );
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

fn ops_to_edits(ops: &[DiffOp], base_old: usize) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    let mut old_pos = base_old;
    let mut pending: Option<TextEdit> = None;
    let flush = |edits: &mut Vec<TextEdit>, pending: &mut Option<TextEdit>| {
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
                let edit = pending.get_or_insert_with(|| TextEdit {
                    at: old_pos,
                    delete: 0,
                    insert: String::new(),
                });
                edit.delete += 1;
                old_pos += 1;
            }
            DiffOp::Insert(ch) => {
                let edit = pending.get_or_insert_with(|| TextEdit {
                    at: old_pos,
                    delete: 0,
                    insert: String::new(),
                });
                edit.insert.push(*ch);
            }
        }
    }
    flush(&mut edits, &mut pending);
    edits
}

const MAX_ANCHOR_DEPTH: usize = 16;
const MAX_ANCHORS: usize = 64;

/// Hierarchical fallback for changes outside the Myers distance budget.
///
/// Trim common edges and recursively preserve the longest unchanged internal
/// substring before replacing only unmatched regions. This keeps unchanged
/// CRDT item identities for large prefix/suffix edits without increasing the
/// bounded Myers trace (spec 0727).
fn anchor_diff(
    old: &[char],
    new: &[char],
    base_old: usize,
    edits: &mut Vec<TextEdit>,
    depth: usize,
    anchors: &mut usize,
) {
    if old.is_empty() {
        if !new.is_empty() {
            edits.push(TextEdit {
                at: base_old,
                delete: 0,
                insert: new.iter().collect(),
            });
        }
        return;
    }
    if new.is_empty() {
        edits.push(TextEdit {
            at: base_old,
            delete: old.len(),
            insert: String::new(),
        });
        return;
    }
    let mut prefix = 0;
    while prefix < old.len() && prefix < new.len() && old[prefix] == new[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < old.len().saturating_sub(prefix)
        && suffix < new.len().saturating_sub(prefix)
        && old[old.len() - 1 - suffix] == new[new.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let old_mid = &old[prefix..old.len() - suffix];
    let new_mid = &new[prefix..new.len() - suffix];
    let mid_base = base_old + prefix;
    if old_mid.is_empty() {
        if !new_mid.is_empty() {
            edits.push(TextEdit {
                at: mid_base,
                delete: 0,
                insert: new_mid.iter().collect(),
            });
        }
        return;
    }
    if new_mid.is_empty() {
        edits.push(TextEdit {
            at: mid_base,
            delete: old_mid.len(),
            insert: String::new(),
        });
        return;
    }
    if let Some(ops) = shortest_edit(old_mid, new_mid) {
        edits.extend(ops_to_edits(&ops, mid_base));
        return;
    }
    if depth == 0 || *anchors >= MAX_ANCHORS {
        edits.push(TextEdit {
            at: mid_base,
            delete: old_mid.len(),
            insert: new_mid.iter().collect(),
        });
        return;
    }
    let Some((old_at, new_at, length)) = longest_common_substring(old_mid, new_mid) else {
        edits.push(TextEdit {
            at: mid_base,
            delete: old_mid.len(),
            insert: new_mid.iter().collect(),
        });
        return;
    };
    if length == 0 {
        edits.push(TextEdit {
            at: mid_base,
            delete: old_mid.len(),
            insert: new_mid.iter().collect(),
        });
        return;
    }
    *anchors += 1;
    anchor_diff(
        &old_mid[..old_at],
        &new_mid[..new_at],
        mid_base,
        edits,
        depth.saturating_sub(1),
        anchors,
    );
    anchor_diff(
        &old_mid[old_at + length..],
        &new_mid[new_at + length..],
        mid_base + old_at + length,
        edits,
        depth.saturating_sub(1),
        anchors,
    );
}

struct SuffixState {
    next: std::collections::HashMap<char, usize>,
    link: isize,
    len: usize,
    first_pos: usize,
}

fn longest_common_substring(old: &[char], new: &[char]) -> Option<(usize, usize, usize)> {
    if old.is_empty() || new.is_empty() {
        return None;
    }
    let mut states = vec![SuffixState {
        next: std::collections::HashMap::new(),
        link: -1,
        len: 0,
        first_pos: 0,
    }];
    let mut last = 0usize;
    for (pos, &ch) in new.iter().enumerate() {
        let cur = states.len();
        let cur_len = states[last].len + 1;
        states.push(SuffixState {
            next: std::collections::HashMap::new(),
            link: 0,
            len: cur_len,
            first_pos: pos,
        });
        let mut p = last as isize;
        while p >= 0 && !states[p as usize].next.contains_key(&ch) {
            states[p as usize].next.insert(ch, cur);
            p = states[p as usize].link;
        }
        if p < 0 {
            states[cur].link = 0;
        } else {
            let q = states[p as usize].next[&ch];
            if states[p as usize].len + 1 == states[q].len {
                states[cur].link = q as isize;
            } else {
                let clone_len = states[p as usize].len + 1;
                let clone_next = states[q].next.clone();
                let clone_link = states[q].link;
                let clone_first = states[q].first_pos;
                let clone = states.len();
                states.push(SuffixState {
                    next: clone_next,
                    link: clone_link,
                    len: clone_len,
                    first_pos: clone_first,
                });
                while p >= 0 && states[p as usize].next.get(&ch) == Some(&q) {
                    states[p as usize].next.insert(ch, clone);
                    p = states[p as usize].link;
                }
                states[q].link = clone as isize;
                states[cur].link = clone as isize;
            }
        }
        last = cur;
    }
    let mut state = 0usize;
    let mut length = 0usize;
    let mut best = (0usize, 0usize, 0usize);
    for (index, &ch) in old.iter().enumerate() {
        while state != 0 && !states[state].next.contains_key(&ch) {
            state = states[state].link as usize;
            length = length.min(states[state].len);
        }
        if let Some(&next) = states[state].next.get(&ch) {
            state = next;
            length += 1;
        } else {
            state = 0;
            length = 0;
        }
        if length > best.2 {
            let new_start = states[state].first_pos + 1 - length;
            let old_start = index + 1 - length;
            best = (old_start, new_start, length);
        }
    }
    (best.2 > 0).then_some(best)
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
