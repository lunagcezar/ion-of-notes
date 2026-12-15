use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use crate::model::Page;

mod documents;
mod text;

const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
const MAX_BATCH_BYTES: usize = 32 * 1024 * 1024;
const MAX_FILES: usize = 500;
const MAX_DEPTH: usize = 24;

pub const FILE_EXTENSIONS: &[&str] = &[
    "zip", "csv", "pdf", "txt", "md", "markdown", "html", "htm", "docx", "epub",
];

/// Read selected files and exported folders without modifying any workspace.
/// ZIP members are read in memory. No archive path is written to disk.
pub fn read_import(paths: &[PathBuf]) -> Result<Vec<Page>, String> {
    let mut pages = Vec::new();
    let mut budget = MAX_BATCH_BYTES;
    for path in paths {
        let imported = if path.is_dir() {
            let mut files = BTreeMap::new();
            read_directory(path, Path::new(""), 0, &mut files, &mut budget)
                .and_then(|()| make_pages(files))
        } else if extension(path) == "zip" {
            read_archive(path, &mut budget).and_then(make_pages)
        } else {
            fs::File::open(path)
                .map_err(message)
                .and_then(|file| bounded_read(file, &mut budget))
                .and_then(|bytes| convert(path, &bytes).map(|page| vec![page]))
        };
        pages.extend(imported.map_err(|error| format!("{}: {error}", path.display()))?);
        if pages.len() > MAX_FILES {
            return Err(format!("Select at most {MAX_FILES} pages per import."));
        }
    }
    if pages.is_empty() {
        return Err("No supported documents were found.".to_string());
    }
    Ok(pages)
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn supported(path: &Path) -> bool {
    let ext = extension(path);
    ext != "zip" && FILE_EXTENSIONS.contains(&ext.as_str())
}

fn message(error: impl ToString) -> String {
    error.to_string()
}

fn bounded_read(reader: impl Read, budget: &mut usize) -> Result<Vec<u8>, String> {
    let limit = (*budget).min(MAX_FILE_BYTES);
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(message)?;
    if bytes.len() > limit {
        return Err("Import size limit exceeded (16 MiB per file, 32 MiB per selection).".into());
    }
    *budget -= bytes.len();
    Ok(bytes)
}

fn read_directory(
    root: &Path,
    relative: &Path,
    depth: usize,
    files: &mut BTreeMap<PathBuf, Vec<u8>>,
    budget: &mut usize,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("The selected folder is nested too deeply.".to_string());
    }
    for entry in fs::read_dir(root.join(relative)).map_err(message)? {
        let entry = entry.map_err(message)?;
        let kind = entry.file_type().map_err(message)?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') || name == "__MACOSX" {
            continue;
        }
        let child = relative.join(name);
        if kind.is_dir() {
            read_directory(root, &child, depth + 1, files, budget)?;
        } else if kind.is_file() && supported(&child) {
            check_count(files.len())?;
            let input = File::open(entry.path()).map_err(message)?;
            files.insert(child, bounded_read(input, budget)?);
        }
    }
    Ok(())
}

fn check_count(count: usize) -> Result<(), String> {
    if count >= MAX_FILES {
        return Err(format!("Select at most {MAX_FILES} files per import."));
    }
    Ok(())
}

fn read_archive(path: &Path, budget: &mut usize) -> Result<BTreeMap<PathBuf, Vec<u8>>, String> {
    let mut archive = zip::ZipArchive::new(File::open(path).map_err(message)?).map_err(message)?;
    if archive.len() > MAX_FILES * 3 {
        return Err("Too many entries in the ZIP archive.".to_string());
    }
    let mut files = BTreeMap::new();
    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(message)?;
        if !file.is_file() || file.is_symlink() {
            continue;
        }
        let name = file.enclosed_name().ok_or("Invalid archive path.")?;
        if name.components().count() > MAX_DEPTH {
            return Err("The archive is nested too deeply.".to_string());
        }
        if supported(&name) && !name.starts_with("__MACOSX") {
            check_count(files.len())?;
            if files.insert(name, bounded_read(file, budget)?).is_some() {
                return Err("The archive contains two entries with the same path.".to_string());
            }
        }
    }
    Ok(files)
}

fn make_pages(files: BTreeMap<PathBuf, Vec<u8>>) -> Result<Vec<Page>, String> {
    // The export's root Markdown file is a table of contents. Its sibling
    // directory holds the pages, so the index itself is not imported.
    let indexes: Vec<_> = files
        .keys()
        .filter_map(|path| {
            let folder = path.file_name()?.to_str()?.strip_suffix(" workspace.md")?;
            let dir = path.parent()?.join(folder);
            files
                .keys()
                .any(|path| path.starts_with(&dir))
                .then_some((path, dir))
        })
        .collect();
    let mut linked_parents = HashMap::new();
    let mut entries = Vec::new();
    for (path, bytes) in &files {
        if indexes.iter().any(|(index, _)| path == *index) {
            continue;
        }
        let mut page =
            convert(path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut child_links = Vec::new();
        if matches!(extension(path).as_str(), "md" | "markdown") {
            page.blocks.retain(|block| {
                let Some((_, target)) = block
                    .text
                    .trim()
                    .strip_prefix('[')
                    .and_then(|line| line.split_once("]("))
                    .and_then(|(label, target)| {
                        target.strip_suffix(')').map(|target| (label, target))
                    })
                else {
                    return true;
                };
                let target = path
                    .parent()
                    .unwrap_or(Path::new(""))
                    .join(target.replace("%20", " "));
                if files.contains_key(&target)
                    && target.parent().and_then(Path::parent) == path.parent()
                {
                    child_links.push(target);
                    return false;
                }
                true
            });
        }
        for target in child_links {
            linked_parents.insert(target, page.id.clone());
        }
        entries.push((path, page));
    }
    entries.sort_by_key(|(path, _)| path.components().count());
    let mut available = HashMap::new();
    let mut pages = Vec::new();
    for (path, mut page) in entries {
        let parent = path.parent().unwrap_or(Path::new(""));
        page.parent = linked_parents
            .remove(path)
            .or_else(|| available.get(parent).cloned());
        let stem = path.file_stem().unwrap_or_default();
        available.insert(path.with_extension(""), page.id.clone());
        if let Some((title, _id)) = stem.to_string_lossy().rsplit_once(' ') {
            let exported_child_folder = parent.join(title);
            if !files.contains_key(&exported_child_folder.with_extension("md")) {
                available
                    .entry(exported_child_folder)
                    .or_insert_with(|| page.id.clone());
            }
        }
        pages.push(page);
    }
    Ok(pages)
}

fn convert(path: &Path, bytes: &[u8]) -> Result<Page, String> {
    let title = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("Imported page");
    let mut page = Page::new(uuid::Uuid::new_v4().to_string(), title, "");
    let mut nested_budget = MAX_BATCH_BYTES;
    page.blocks = match extension(path).as_str() {
        "txt" => text::paragraphs(text::utf8(bytes)?),
        "md" | "markdown" => text::markdown(text::utf8(bytes)?, &mut page.title),
        "csv" => text::csv(bytes)?,
        "html" | "htm" => text::paragraphs(&documents::html(bytes)?),
        "pdf" => text::paragraphs(&pdf_extract::extract_text_from_mem(bytes).map_err(message)?),
        "docx" => documents::word(Cursor::new(bytes), &mut nested_budget)?,
        "epub" => documents::epub(Cursor::new(bytes), &mut nested_budget)?,
        _ => return Err("Unsupported file format.".to_string()),
    };
    if page.blocks.is_empty() {
        return Err("No readable text was found in this document.".into());
    }
    Ok(page)
}
