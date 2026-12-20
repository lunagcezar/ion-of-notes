//! Shared validated media pipeline (spec-169, spec-342, spec-346, spec-349).
//!
//! Raster images become static WebP at quality 90. The only lossless exception
//! is a 1-bit grayscale/indexed PNG up to 5 MB, which keeps its PNG encoding.
//! SVG/SVGZ is checked, parsed with external resolution disabled and
//! re-serialized as static sanitized SVG. This module has no egui dependency so
//! desktop and server clients share exactly one validation policy.

use std::collections::HashSet;
use std::io::Read;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use zenpixels_convert::PixelConvertExt as _;

use crate::model::{ImageAsset, ImageAssetKind, Workspace};

pub const MAX_BYTES: usize = 5 * 1024 * 1024;
/// Largest non-video attachment accepted by file-upload endpoints.
pub const MAX_ATTACHMENT_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_DIMENSION: u32 = 2048;
pub const EMOJI_DIMENSION: u32 = 256;
pub const WEBP_QUALITY: u8 = 90;
pub const PNG_MIME: &str = "image/png";
pub const WEBP_MIME: &str = "image/webp";
pub const SVG_MIME: &str = "image/svg+xml";

/// The extensions accepted by the media pipeline and picker.
pub const EXTENSIONS: &[&str] = &[
    "pjp", "jfif", "jpe", "pjpeg", "jpeg", "jpg", "png", "gif", "webp", "avif", "svgz", "svg",
];

/// One decoded, normalized media asset ready to store.
#[derive(Debug, Clone)]
pub struct ValidatedImage {
    pub data: Vec<u8>,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub url: Option<String>,
}

impl ValidatedImage {
    pub fn extension(&self) -> &'static str {
        extension_for_mime(self.mime)
    }
}

pub fn extension_allowed(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            let ext = ext.to_ascii_lowercase();
            EXTENSIONS.contains(&ext.as_str())
        })
        .unwrap_or(false)
}

fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(256)];
    head.windows(4)
        .any(|window| window.eq_ignore_ascii_case(b"<svg"))
        || head
            .windows(5)
            .any(|window| window.eq_ignore_ascii_case(b"<?xml"))
}

fn is_gzip_svg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1f, 0x8b]) && is_svg_gzip_payload(bytes)
}

fn is_svg_gzip_payload(bytes: &[u8]) -> bool {
    let mut decoder = flate2::read::GzDecoder::new(bytes);
    let mut head = vec![0u8; 512];
    match decoder.read(&mut head) {
        Ok(read) => is_svg(&head[..read]),
        Err(_) => false,
    }
}

fn decode_svg_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if is_gzip_svg(bytes) {
        let mut decoder = flate2::read::GzDecoder::new(bytes);
        let mut decoded = Vec::new();
        decoder
            .by_ref()
            .take((MAX_BYTES + 1) as u64)
            .read_to_end(&mut decoded)
            .map_err(|error| format!("Could not read the SVG: {error}"))?;
        if decoded.len() > MAX_BYTES {
            return Err(format!(
                "The image is too large (max {} MB).",
                MAX_BYTES / (1024 * 1024)
            ));
        }
        Ok(decoded)
    } else {
        Ok(bytes.to_vec())
    }
}

fn svg_is_safe(svg: &[u8]) -> bool {
    let text = String::from_utf8_lossy(svg).to_ascii_lowercase();
    let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    let blocked = [
        "<script",
        "javascript:",
        "vbscript:",
        "data:text/html",
        "data:image/svg",
        "<foreignobject",
        "<iframe",
        "<object",
        "<embed",
        "<link",
        "<meta",
        "<base",
        "<form",
        "<animate",
        "<set",
        "<handler",
        "<!entity",
        "<!doctype",
        "<!element",
        "<?xml-stylesheet",
        "xlink:href=\"http",
        "xlink:href='http",
        "href=\"http",
        "href='http",
        "href=\"file:",
        "href='file:",
        "url(http",
        "@import",
        "expression(",
        "-moz-binding",
        "behavior:",
    ];
    if blocked
        .iter()
        .any(|marker| text.contains(marker) || compact.contains(marker))
    {
        return false;
    }
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while let Some(offset) = text[index..].find("on") {
        let start = index + offset;
        let before_ok = start == 0
            || matches!(
                bytes.get(start.saturating_sub(1)),
                Some(b'<' | b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'"' | b'\'')
            );
        let mut cursor = start + 2;
        while bytes.get(cursor).is_some_and(u8::is_ascii_alphabetic) {
            cursor += 1;
        }
        let mut assignment = cursor;
        while bytes
            .get(assignment)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            assignment += 1;
        }
        if before_ok && cursor > start + 2 && bytes.get(assignment) == Some(&b'=') {
            return false;
        }
        index = start + 2;
    }
    true
}

fn svg_options() -> resvg::usvg::Options<'static> {
    resvg::usvg::Options {
        image_href_resolver: resvg::usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    }
}

fn is_one_bit_png(bytes: &[u8]) -> bool {
    bytes.len() >= 26
        && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        && &bytes[12..16] == b"IHDR"
        && bytes[24] == 1
        && matches!(bytes[25], 0 | 3)
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

fn sanitize_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if !bytes.starts_with(SIGNATURE) {
        return Err("Could not read the image: invalid PNG signature.".to_string());
    }
    let mut output = Vec::with_capacity(bytes.len());
    output.extend_from_slice(SIGNATURE);
    let mut offset = 8usize;
    let mut saw_ihdr = false;
    let mut saw_idat = false;
    while offset + 12 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let end = offset
            .checked_add(12)
            .and_then(|value| value.checked_add(length))
            .ok_or_else(|| "Could not read the image: invalid PNG chunk.".to_string())?;
        if end > bytes.len() {
            return Err("Could not read the image: truncated PNG chunk.".to_string());
        }
        let kind = &bytes[offset + 4..offset + 8];
        match kind {
            b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" => {
                saw_ihdr |= kind == b"IHDR";
                saw_idat |= kind == b"IDAT";
                output.extend_from_slice(&bytes[offset..end]);
            }
            b"IEND" => {
                output.extend_from_slice(&bytes[offset..end]);
                if !saw_ihdr || !saw_idat {
                    return Err("Could not read the image: incomplete PNG.".to_string());
                }
                return Ok(output);
            }
            _ => {}
        }
        offset = end;
    }
    Err("Could not read the image: missing PNG IEND chunk.".to_string())
}

fn scale_to_limit(rgba: RgbaImage, max_dimension: u32) -> RgbaImage {
    let (width, height) = rgba.dimensions();
    if width <= max_dimension && height <= max_dimension {
        return rgba;
    }
    let scale = max_dimension as f32 / width.max(height) as f32;
    let target_w = (width as f32 * scale).round().max(1.0) as u32;
    let target_h = (height as f32 * scale).round().max(1.0) as u32;
    image::imageops::resize(
        &rgba,
        target_w,
        target_h,
        image::imageops::FilterType::Triangle,
    )
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("The image has no pixels.".to_string());
    }
    Ok(())
}

fn decode_avif(bytes: &[u8]) -> Result<RgbaImage, String> {
    let config = zenavif::DecoderConfig::new().threads(1);
    let pixels = zenavif::decode_with(bytes, &config, &zenavif::Unstoppable)
        .map_err(|error| format!("Could not decode the image: {error}"))?;
    let (width, height) = (pixels.width(), pixels.height());
    validate_dimensions(width, height)?;
    let rgba = pixels
        .to_rgba8()
        .map_err(|error| format!("Could not convert the image: {error}"))?;
    let bytes = rgba.as_view().rows().flatten().copied().collect();
    RgbaImage::from_raw(width, height, bytes).ok_or_else(|| "Invalid AVIF pixel data.".to_string())
}

fn normalize_svg(svg: &[u8], max_dimension: u32) -> Result<ValidatedImage, String> {
    let options = svg_options();
    let tree = resvg::usvg::Tree::from_data(svg, &options)
        .map_err(|error| format!("Could not parse the SVG: {error}"))?;
    let size = tree.size();
    let width = size.width().max(1.0);
    let height = size.height().max(1.0);
    if !width.is_finite() || !height.is_finite() || width > 10_000.0 || height > 10_000.0 {
        return Err("The SVG dimensions are invalid.".to_string());
    }
    let scale = (max_dimension as f32 / width.max(height)).min(1.0);
    let target_w = (width * scale).round().max(1.0) as u32;
    let target_h = (height * scale).round().max(1.0) as u32;
    let sanitized = tree
        .to_string(&resvg::usvg::WriteOptions::default())
        .into_bytes();
    if sanitized.len() > MAX_BYTES {
        return Err(format!(
            "The image is too large (max {} MB).",
            MAX_BYTES / (1024 * 1024)
        ));
    }
    Ok(ValidatedImage {
        data: sanitized,
        mime: SVG_MIME,
        width: target_w,
        height: target_h,
        url: None,
    })
}

/// Validate and normalize a source image (shared by desktop and server).
pub fn validate_bytes(bytes: &[u8], max_dimension: u32) -> Result<ValidatedImage, String> {
    if bytes.is_empty() {
        return Err("The image is empty.".to_string());
    }
    if bytes.len() > MAX_BYTES {
        return Err(format!(
            "The image is too large (max {} MB).",
            MAX_BYTES / (1024 * 1024)
        ));
    }
    if is_svg(bytes) || is_gzip_svg(bytes) {
        let svg = decode_svg_bytes(bytes)?;
        if !svg_is_safe(&svg) {
            return Err(
                "SVG scripts, entities and external references are not allowed.".to_string(),
            );
        }
        return normalize_svg(&svg, max_dimension);
    }
    if is_one_bit_png(bytes) {
        let (width, height) = png_dimensions(bytes)
            .ok_or_else(|| "Could not read the image: invalid PNG header.".to_string())?;
        validate_dimensions(width, height)?;
        image::load_from_memory_with_format(bytes, ImageFormat::Png)
            .map_err(|error| format!("Could not decode the image: {error}"))?;
        let data = sanitize_png(bytes)?;
        return Ok(ValidatedImage {
            data,
            mime: PNG_MIME,
            width,
            height,
            url: None,
        });
    }
    let reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("Could not read the image: {error}"))?;
    let rgba = if reader.format() == Some(ImageFormat::Avif) {
        decode_avif(bytes)?
    } else {
        let decoder = reader
            .into_decoder()
            .map_err(|error| format!("Could not read the image size: {error}"))?;
        let (width, height) = decoder.dimensions();
        validate_dimensions(width, height)?;
        DynamicImage::from_decoder(decoder)
            .map_err(|error| format!("Could not decode the image: {error}"))?
            .into_rgba8()
    };
    let rgba = scale_to_limit(rgba, max_dimension);
    let data = encode_webp(&rgba, WEBP_QUALITY)?;
    Ok(ValidatedImage {
        data,
        mime: WEBP_MIME,
        width: rgba.width(),
        height: rgba.height(),
        url: None,
    })
}

#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn rasterize_svg_rgba(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<RgbaImage, String> {
    if !svg_is_safe(bytes) {
        return Err("SVG scripts, entities and external references are not allowed.".to_string());
    }
    let options = svg_options();
    let tree = resvg::usvg::Tree::from_data(bytes, &options)
        .map_err(|error| format!("Could not parse the SVG: {error}"))?;
    let size = tree.size();
    let source_w = size.width().max(1.0);
    let source_h = size.height().max(1.0);
    let scale = (width as f32 / source_w).min(height as f32 / source_h);
    let target_w = (source_w * scale).round().max(1.0) as u32;
    let target_h = (source_h * scale).round().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(target_w, target_h)
        .ok_or_else(|| "Could not allocate the SVG image.".to_string())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let png = pixmap
        .encode_png()
        .map_err(|error| format!("Could not encode the SVG: {error}"))?;
    let rgba = ::image::load_from_memory_with_format(&png, ImageFormat::Png)
        .map_err(|error| format!("Could not decode the SVG: {error}"))?
        .into_rgba8();
    Ok(rgba)
}

#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn encode_png(rgba: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(rgba.clone())
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|error| format!("Could not encode the image: {error}"))?;
    Ok(bytes)
}

pub(crate) fn encode_webp(rgba: &RgbaImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut bytes);
    let mut params = image_webp::EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = quality;
    encoder.set_params(params);
    encoder
        .encode(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image_webp::ColorType::Rgba8,
        )
        .map_err(|error| format!("Could not encode the image: {error}"))?;
    Ok(bytes)
}

/// File extension matching a normalized media MIME type.
pub fn extension_for_mime(mime: &str) -> &'static str {
    match mime {
        PNG_MIME => "png",
        SVG_MIME => "svg",
        _ => "webp",
    }
}

fn slug_segment(value: &str) -> String {
    let mut slug = String::new();
    let mut separator = false;
    for character in value.chars() {
        if character.is_alphanumeric() {
            for lower in character.to_lowercase() {
                slug.push(lower);
            }
            separator = false;
        } else if !slug.is_empty() && !separator {
            slug.push('-');
            separator = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.chars().count() > 48 {
        slug = slug.chars().take(48).collect();
        while slug.ends_with('-') {
            slug.pop();
        }
    }
    slug
}

pub const MAX_VIDEO_BYTES: usize = 50 * 1024 * 1024;

pub(crate) fn valid_video_blob_id(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\', '\0']) && !id.contains("..")
}
pub const MP4_MIME: &str = "video/mp4";
pub const WEBM_MIME: &str = "video/webm";

/// A validated video container ready to store as a blob reference.
#[derive(Debug, Clone)]
pub struct ValidatedVideo {
    pub data: Vec<u8>,
    pub mime: &'static str,
    pub extension: &'static str,
}

/// Borrowed video validation result: MIME and extension without copying bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedVideoInfo {
    pub mime: &'static str,
    pub extension: &'static str,
}

/// Validate an MP4 (H.264/AAC) or WebM (VP8/VP9/Opus) submission by container
/// signature and size without decoding frames or copying the buffer.
pub fn validate_video_info(bytes: &[u8]) -> Result<ValidatedVideoInfo, String> {
    if bytes.is_empty() {
        return Err("The video is empty.".to_string());
    }
    if bytes.len() > MAX_VIDEO_BYTES {
        return Err(format!(
            "The video is too large (max {} MB).",
            MAX_VIDEO_BYTES / (1024 * 1024)
        ));
    }
    let is_mp4 = bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && matches!(
            &bytes[8..12],
            b"isom" | b"iso2" | b"mp41" | b"mp42" | b"avc1" | b"M4V "
        );
    if is_mp4 {
        return Ok(ValidatedVideoInfo {
            mime: MP4_MIME,
            extension: "mp4",
        });
    }
    let is_webm = bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
        && bytes.windows(4).take(64).any(|window| window == b"webm");
    if is_webm {
        return Ok(ValidatedVideoInfo {
            mime: WEBM_MIME,
            extension: "webm",
        });
    }
    Err("Unsupported video container; use MP4 (H.264/AAC) or WebM.".to_string())
}

/// Validate an MP4 (H.264/AAC) or WebM (VP8/VP9/Opus) submission and return an
/// owned copy for callers that need one. The server upload path uses
/// [`validate_video_info`] and stores the borrowed bytes directly.
pub fn validate_video(bytes: &[u8]) -> Result<ValidatedVideo, String> {
    let info = validate_video_info(bytes)?;
    Ok(ValidatedVideo {
        data: bytes.to_vec(),
        mime: info.mime,
        extension: info.extension,
    })
}

/// Build `<workspace>-<page>-<subpage>-<date>.<ext>` with numeric collisions.
pub fn canonical_media_name(
    workspace: &str,
    page_titles: &[String],
    extension: &str,
    date: &str,
    existing: &[String],
) -> String {
    let workspace_slug = slug_segment(workspace);
    let mut parts = Vec::new();
    parts.push(if workspace_slug.is_empty() {
        "workspace".to_string()
    } else {
        workspace_slug
    });
    for title in page_titles {
        let slug = slug_segment(title);
        if !slug.is_empty() {
            parts.push(slug);
        }
    }
    let date_slug = slug_segment(date);
    parts.push(if date_slug.is_empty() {
        "image".to_string()
    } else {
        date_slug
    });
    let base: String = parts.join("-").chars().take(160).collect();
    let extension = extension.trim_start_matches('.');
    let known: HashSet<&str> = existing.iter().map(String::as_str).collect();
    let mut number = 1usize;
    loop {
        let candidate = if number == 1 {
            format!("{base}.{extension}")
        } else {
            format!("{base}-{number}.{extension}")
        };
        if !known.contains(candidate.as_str()) {
            return candidate;
        }
        number += 1;
    }
}

/// Generate the next canonical filename for a workspace/page asset.
pub fn next_media_name(
    workspace: &Workspace,
    page_id: Option<&str>,
    mime: &str,
    extra_existing: &[String],
) -> String {
    let page_titles = page_id
        .map(|id| workspace.breadcrumbs(id))
        .unwrap_or_default();
    let date = jiff::Timestamp::now().strftime("%Y%m%d").to_string();
    let mut existing: Vec<String> = workspace
        .assets
        .iter()
        .map(|asset| asset.name.clone())
        .collect();
    existing.extend(extra_existing.iter().cloned());
    canonical_media_name(
        &workspace.name,
        &page_titles,
        extension_for_mime(mime),
        &date,
        &existing,
    )
}

/// Build a workspace asset from a validated media image.
pub fn asset_from_image(
    name: impl Into<String>,
    kind: ImageAssetKind,
    image: ValidatedImage,
) -> ImageAsset {
    use base64::Engine as _;
    ImageAsset {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.into(),
        mime: image.mime.to_string(),
        data: base64::engine::general_purpose::STANDARD.encode(&image.data),
        url: image.url,
        width: image.width,
        height: image.height,
        kind,
        page_id: None,
    }
}
