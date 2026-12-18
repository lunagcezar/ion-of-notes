use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Component, Path};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::{bounded_read, message, text};
use crate::model::{Block, BlockKind};

pub(super) fn html(bytes: &[u8]) -> Result<String, String> {
    html2text::from_read(bytes, 100).map_err(message)
}

pub(super) fn pdf(bytes: &[u8], max_decompressed_size: usize) -> Result<String, String> {
    let document = lopdf::Document::load_mem(bytes).map_err(message)?;
    let pages = document.get_pages().into_keys().collect::<Vec<_>>();
    document
        .extract_text_with_limit(&pages, max_decompressed_size)
        .map_err(message)
}

fn entry<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    budget: &mut usize,
) -> Result<Vec<u8>, String> {
    let item = archive.by_name(name).map_err(message)?;
    if !item.is_file() || item.is_symlink() {
        return Err("A document archive references an invalid file.".to_string());
    }
    bounded_read(item, budget)
}

pub(super) fn word<R: Read + Seek>(reader: R, budget: &mut usize) -> Result<Vec<Block>, String> {
    let mut archive = zip::ZipArchive::new(reader).map_err(message)?;
    let xml = entry(&mut archive, "word/document.xml", budget)?;
    let mut document = Reader::from_reader(xml.as_slice());
    let mut blocks = Vec::new();
    let mut paragraph = String::new();
    let mut in_text = false;
    loop {
        match document.read_event().map_err(message)? {
            Event::Start(node) if node.local_name().as_ref() == b"t" => in_text = true,
            Event::End(node) if node.local_name().as_ref() == b"t" => in_text = false,
            Event::Text(value) if in_text => {
                paragraph.push_str(&value.xml11_content().map_err(message)?);
            }
            Event::GeneralRef(reference) if in_text => {
                if let Some(ch) = reference.resolve_char_ref().map_err(message)? {
                    paragraph.push(ch);
                } else if let Some(entity) = quick_xml::escape::resolve_predefined_entity(
                    &reference.decode().map_err(message)?,
                ) {
                    paragraph.push_str(entity);
                }
            }
            Event::Empty(node) if node.local_name().as_ref() == b"tab" => paragraph.push('\t'),
            Event::Empty(node) if node.local_name().as_ref() == b"br" => paragraph.push('\n'),
            Event::End(node) if node.local_name().as_ref() == b"p" => {
                if !paragraph.trim().is_empty() {
                    blocks.push(text::block(
                        BlockKind::Paragraph,
                        std::mem::take(&mut paragraph),
                    ));
                } else {
                    paragraph.clear();
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(blocks)
}

pub(super) fn epub<R: Read + Seek>(reader: R, budget: &mut usize) -> Result<Vec<Block>, String> {
    let mut archive = zip::ZipArchive::new(reader).map_err(message)?;
    let container = entry(&mut archive, "META-INF/container.xml", budget)?;
    let mut root = None;
    visit_elements(&container, |name, attrs| {
        if name == b"rootfile" && root.is_none() {
            root = attrs.get("full-path").cloned();
        }
    })?;
    let root = root.ok_or("EPUB package path is missing.")?;
    let package = entry(&mut archive, &root, budget)?;
    let mut manifest = BTreeMap::new();
    let mut spine = Vec::new();
    visit_elements(&package, |name, attrs| {
        if name == b"item"
            && let (Some(id), Some(href), Some(kind)) =
                (attrs.get("id"), attrs.get("href"), attrs.get("media-type"))
            && matches!(kind.as_str(), "application/xhtml+xml" | "text/html")
        {
            manifest.insert(id.clone(), href.clone());
        }
        if name == b"itemref"
            && let Some(id) = attrs.get("idref")
        {
            spine.push(id.clone());
        }
    })?;
    let directory = Path::new(&root).parent().unwrap_or(Path::new(""));
    let mut blocks = Vec::new();
    for href in spine.iter().filter_map(|id| manifest.get(id)) {
        let chapter = resolve_relative(directory, href)?;
        let bytes = entry(&mut archive, &chapter, budget)?;
        blocks.extend(text::paragraphs(&html(&bytes)?));
    }
    Ok(blocks)
}

fn visit_elements(
    xml: &[u8],
    mut visitor: impl FnMut(&[u8], BTreeMap<String, String>),
) -> Result<(), String> {
    let mut reader = Reader::from_reader(xml);
    loop {
        match reader.read_event().map_err(message)? {
            Event::Start(node) | Event::Empty(node) => {
                let attributes = attributes(&node, reader.decoder())?;
                visitor(node.local_name().as_ref(), attributes);
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

fn attributes(
    node: &BytesStart<'_>,
    decoder: quick_xml::encoding::Decoder,
) -> Result<BTreeMap<String, String>, String> {
    node.attributes()
        .map(|attr| {
            let attr = attr.map_err(message)?;
            let key = String::from_utf8_lossy(attr.key.local_name().as_ref()).into_owned();
            let decoded = decoder.decode(&attr.value).map_err(message)?;
            let value = quick_xml::escape::unescape(&decoded)
                .map_err(message)?
                .into_owned();
            Ok((key, value))
        })
        .collect()
}

fn resolve_relative(directory: &Path, href: &str) -> Result<String, String> {
    let path = href
        .split('#')
        .next()
        .unwrap_or_default()
        .replace("%20", " ");
    if path.contains([':', '\\']) {
        return Err("An EPUB chapter must reference a document inside the archive.".into());
    }
    let joined = directory.join(path);
    let mut parts = Vec::new();
    for component in joined.components() {
        match component {
            Component::Normal(value) => parts.push(value.to_string_lossy()),
            Component::CurDir => {}
            Component::ParentDir if !parts.is_empty() => {
                parts.pop();
            }
            _ => return Err("An EPUB chapter path is invalid.".into()),
        }
    }
    Ok(parts.join("/"))
}
