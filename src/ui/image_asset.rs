//! Validated, generic media assets for custom emoji, covers, icons, block
//! images and future video (spec-169, spec-346).
//!
//! Raster images are normalized to static WebP at quality 90. The only
//! lossless exception is a 1-bit PNG (black/white line art) up to 5 MB, which
//! keeps its PNG encoding and palette. Uploaded bytes are stored as base64 so
//! JSON, SQLite and PostgreSQL share one serialization.

use std::collections::HashSet;
use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use egui::{ColorImage, TextureHandle, TextureOptions};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use zenpixels_convert::PixelConvertExt as _;

use crate::model::{ImageAsset, ImageAssetKind, Workspace};

pub const MAX_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_DIMENSION: u32 = 2048;
pub const EMOJI_DIMENSION: u32 = 256;
pub const URL_TIMEOUT: Duration = Duration::from_secs(5);
pub const WEBP_QUALITY: u8 = 90;
pub const PNG_MIME: &str = "image/png";
pub const WEBP_MIME: &str = "image/webp";
pub const SVG_MIME: &str = "image/svg+xml";

/// The extensions accepted by the picker and the file dialog.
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

pub(super) fn compact(
    mut image: ValidatedImage,
    max_bytes: usize,
) -> Result<ValidatedImage, String> {
    if image.data.len() <= max_bytes || image.mime == PNG_MIME {
        return Ok(image);
    }
    let mut bitmap = ::image::load_from_memory(&image.data)
        .map_err(|error| error.to_string())?
        .to_rgba8();
    while image.data.len() > max_bytes && (bitmap.width() > 1 || bitmap.height() > 1) {
        bitmap = ::image::imageops::resize(
            &bitmap,
            (bitmap.width() * 3 / 4).max(1),
            (bitmap.height() * 3 / 4).max(1),
            ::image::imageops::FilterType::Triangle,
        );
        image.data = encode_webp(&bitmap, WEBP_QUALITY)?;
    }
    if image.data.len() > max_bytes {
        return Err("The normalized image exceeds the storage limit.".into());
    }
    image.width = bitmap.width();
    image.height = bitmap.height();
    Ok(image)
}

pub fn extension_allowed(path: &str) -> bool {
    Path::new(path)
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
    // usvg handles gzip, but a malicious SVG must still pass the text checks.
    // Decompress a bounded prefix and look for the marker.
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

/// True for a static PNG using a 1-bit grayscale or indexed representation.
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

/// Rewrite a validated PNG with only essential static chunks, preserving its
/// 1-bit/palette encoding while stripping metadata and animation chunks.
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

/// Validate and normalize a source image. Raster images become static WebP at
/// 90% quality; 1-bit PNGs stay lossless PNG within the 5 MB input cap.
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

/// Reject empty images and accept any pixel dimensions within the byte limit.
/// Oversized sides are scaled to the caller's target dimension below.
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
    // Re-serialize from the parsed static tree: scripts, events, animations
    // and external references are removed by the parser, leaving clean markup.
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

fn rasterize_svg_rgba(bytes: &[u8], width: u32, height: u32) -> Result<RgbaImage, String> {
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

pub(super) fn encode_png(rgba: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(rgba.clone())
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|error| format!("Could not encode the image: {error}"))?;
    Ok(bytes)
}

pub(super) fn encode_webp(rgba: &RgbaImage, quality: u8) -> Result<Vec<u8>, String> {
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

/// Build a task-independent media filename such as
/// `workspace-page-subpage-20261218.webp`, appending a numeric suffix on
/// collisions with `existing`.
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

/// Read a local file and validate it.
pub fn read_file(path: &Path, max_dimension: u32) -> Result<ValidatedImage, String> {
    if !extension_allowed(&path.to_string_lossy()) {
        return Err("Unsupported image extension.".to_string());
    }
    let metadata =
        std::fs::metadata(path).map_err(|error| format!("Could not read the file: {error}"))?;
    if metadata.len() as usize > MAX_BYTES {
        return Err(format!(
            "The file is too large (max {} MB).",
            MAX_BYTES / (1024 * 1024)
        ));
    }
    let bytes = std::fs::read(path).map_err(|error| format!("Could not read the file: {error}"))?;
    validate_bytes(&bytes, max_dimension)
}

/// Open the native image picker.
pub fn pick_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Images", EXTENSIONS)
        .pick_file()
}

/// Read an image from the clipboard, if present.
pub fn clipboard_image(max_dimension: u32) -> Result<Option<ValidatedImage>, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|error| format!("Clipboard unavailable: {error}"))?;
    let image = clipboard
        .get_image()
        .map_err(|error| format!("Could not read the clipboard image: {error}"))?;
    let rgba = RgbaImage::from_raw(
        image.width as u32,
        image.height as u32,
        image.bytes.to_vec(),
    )
    .ok_or_else(|| "The clipboard image is malformed.".to_string())?;
    let png = encode_png(&rgba)?;
    validate_bytes(&png, max_dimension).map(Some)
}

pub fn clipboard_text() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    clipboard.get_text().ok()
}

fn private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || ip.is_documentation()
        }
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
        }
    }
}

/// Fetch an https image with no redirects, a size cap and private-address
/// rejection. The bytes are then normalized exactly like a local upload.
pub fn fetch_url(raw: &str, max_dimension: u32) -> Result<ValidatedImage, String> {
    let url = url::Url::parse(raw).map_err(|error| format!("Invalid URL: {error}"))?;
    if url.scheme() != "https" {
        return Err("Only https image links are allowed.".to_string());
    }
    let host = url
        .host_str()
        .ok_or_else(|| "The URL has no host.".to_string())?;
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|error| format!("Could not resolve the host: {error}"))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|addr| private_ip(addr.ip())) {
        return Err("The URL points to a private or loopback address.".to_string());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(URL_TIMEOUT))
        .build()
        .into();
    let response = agent
        .get(url.as_str())
        .call()
        .map_err(|error| format!("Could not fetch the image: {error}"))?;
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the image: {error}"))?;
    if bytes.len() > MAX_BYTES {
        return Err(format!(
            "The remote image is too large (max {} MB).",
            MAX_BYTES / (1024 * 1024)
        ));
    }
    let mut image = validate_bytes(&bytes, max_dimension)?;
    image.url = Some(raw.to_string());
    Ok(image)
}

/// Build a workspace asset from a validated media image.
pub fn asset_from_image(
    name: impl Into<String>,
    kind: ImageAssetKind,
    image: ValidatedImage,
) -> ImageAsset {
    ImageAsset {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.into(),
        mime: image.mime.to_string(),
        data: BASE64.encode(&image.data),
        url: image.url,
        width: image.width,
        height: image.height,
        kind,
    }
}

/// Publish the current workspace assets for painters that have no workspace
/// argument (the page icon renderer).
pub fn publish(ctx: &egui::Context, assets: &[ImageAsset]) {
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::unique("workspace_assets"), assets.to_vec());
    });
}

/// Resolve an `asset:<id>` value through the published workspace assets.
pub fn resolve(ctx: &egui::Context, value: &str) -> Option<ImageAsset> {
    let id = value.strip_prefix("asset:")?;
    let assets =
        ctx.data(|data| data.get_temp::<Vec<ImageAsset>>(egui::Id::unique("workspace_assets")))?;
    assets.into_iter().find(|asset| asset.id == id)
}

/// Decode a workspace asset and return a cached egui texture.
pub fn texture(ctx: &egui::Context, asset: &ImageAsset) -> Result<TextureHandle, String> {
    let id = egui::Id::unique(("image_asset_texture", asset.id.as_str()));
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return Ok(texture);
    }
    let bytes = BASE64
        .decode(&asset.data)
        .map_err(|error| format!("Could not decode the asset: {error}"))?;
    let rgba = if asset.mime == SVG_MIME {
        rasterize_svg_rgba(&bytes, asset.width.max(1), asset.height.max(1))?
    } else {
        let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|error| format!("Could not read the asset image: {error}"))?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_DIMENSION.max(asset.width));
        limits.max_image_height = Some(MAX_DIMENSION.max(asset.height));
        reader.limits(limits);
        reader
            .decode()
            .map_err(|error| format!("Could not decode the asset image: {error}"))?
            .to_rgba8()
    };
    let color = ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    let texture = ctx.load_texture(
        format!("image-asset-{}", asset.id),
        color,
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Ok(texture)
}

/// Draw an asset fitted into `rect` (used by the picker and page icon).
pub fn paint(painter: &egui::Painter, rect: egui::Rect, asset: &ImageAsset) -> bool {
    let Ok(texture) = texture(painter.ctx(), asset) else {
        return false;
    };
    let size = texture.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return false;
    }
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let target = egui::Rect::from_center_size(rect.center(), size * scale);
    painter.image(
        texture.id(),
        target,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
    true
}
