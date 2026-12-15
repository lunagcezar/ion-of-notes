use crate::model::{Block, BlockKind};

pub(super) fn block(kind: BlockKind, value: impl Into<String>) -> Block {
    Block::new(uuid::Uuid::new_v4().to_string(), kind, value)
}

pub(super) fn utf8(bytes: &[u8]) -> Result<&str, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    std::str::from_utf8(bytes).map_err(|_| "Text and Markdown files must use UTF-8.".to_string())
}

pub(super) fn paragraphs(value: &str) -> Vec<Block> {
    value
        .replace("\r\n", "\n")
        .split("\n\n")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| block(BlockKind::Paragraph, value))
        .collect()
}

pub(super) fn markdown(value: &str, title: &mut String) -> Vec<Block> {
    let mut paragraphs = Vec::new();
    let mut lines = value.lines().peekable();
    while lines.peek().is_some_and(|line| line.trim().is_empty()) {
        lines.next();
    }
    if let Some(first) = lines.peek().and_then(|line| line.strip_prefix("# "))
        && !first.trim().is_empty()
    {
        *title = first.trim().to_owned();
        lines.next();
    }
    let mut pending = Vec::new();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            flush(&mut paragraphs, &mut pending);
            let marker = &trimmed[..3];
            let code = lines
                .by_ref()
                .take_while(|line| !line.trim_start().starts_with(marker))
                .collect::<Vec<_>>()
                .join("\n");
            paragraphs.push(block(BlockKind::Code, code));
        } else if let Some(item) = markdown_line(trimmed) {
            flush(&mut paragraphs, &mut pending);
            paragraphs.push(item);
        } else if trimmed.is_empty() {
            flush(&mut paragraphs, &mut pending);
        } else {
            pending.push(line);
        }
    }
    flush(&mut paragraphs, &mut pending);
    if paragraphs.is_empty() {
        paragraphs.push(block(BlockKind::Paragraph, ""));
    }
    paragraphs
}

fn flush(blocks: &mut Vec<Block>, pending: &mut Vec<&str>) {
    if !pending.is_empty() {
        blocks.push(block(BlockKind::Paragraph, pending.join("\n")));
        pending.clear();
    }
}

fn markdown_line(line: &str) -> Option<Block> {
    if matches!(line, "---" | "***" | "___") {
        return Some(block(BlockKind::Divider, ""));
    }
    for (prefix, kind) in [
        ("# ", BlockKind::Heading1),
        ("## ", BlockKind::Heading2),
        ("### ", BlockKind::Heading3),
        ("#### ", BlockKind::Heading4),
        ("> ", BlockKind::Quote),
    ] {
        if let Some(value) = line.strip_prefix(prefix) {
            return Some(block(kind, value));
        }
    }
    let numbered = line
        .split_once(". ")
        .filter(|(number, _)| !number.is_empty() && number.bytes().all(|ch| ch.is_ascii_digit()));
    if let Some((_, value)) = numbered {
        return Some(block(BlockKind::Numbered, value));
    }
    let item = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("+ "))?;
    for (prefix, checked) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
        if let Some(text) = item.strip_prefix(prefix) {
            let mut item = block(BlockKind::Todo, text);
            item.checked = checked;
            return Some(item);
        }
    }
    Some(block(BlockKind::Bulleted, item))
}

pub(super) fn csv(bytes: &[u8]) -> Result<Vec<Block>, String> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(bytes);
    let records: Vec<_> = reader
        .records()
        .collect::<Result<_, _>>()
        .map_err(super::message)?;
    let Some(width) = records.iter().map(csv::StringRecord::len).max() else {
        return Ok(Vec::new());
    };
    let escape = |cell: &str| cell.replace('|', "\\|").replace(['\r', '\n'], " ");
    let mut table = String::new();
    for (index, record) in records.iter().enumerate() {
        table.push_str("| ");
        for col in 0..width {
            table.push_str(&escape(record.get(col).unwrap_or_default()));
            table.push_str(" | ");
        }
        table.push('\n');
        if index == 0 {
            table.push('|');
            table.push_str(&" --- |".repeat(width));
            table.push('\n');
        }
    }
    Ok(vec![block(BlockKind::Code, table)])
}
