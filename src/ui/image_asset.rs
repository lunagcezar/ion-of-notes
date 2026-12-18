//! Validated, generic image assets for custom emoji, covers and avatars
//! (spec-169).
//!
//! Everything is normalized to a static PNG before it is stored on the
//! workspace. That keeps the renderer independent of the source format, strips
//! animated/scripted payloads and makes JSON, SQLite and PostgreSQL store the
//! same bytes.

use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use egui::{ColorImage, TextureHandle, TextureOptions};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use zenpixels_convert::PixelConvertExt as _;

use crate::model::{ImageAsset, ImageAssetKind};

pub const MAX_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_DIMENSION: u32 = 2048;
pub const EMOJI_DIMENSION: u32 = 256;
pub const URL_TIMEOUT: Duration = Duration::from_secs(5);

/// The extensions accepted by the picker and the file dialog.
pub const EXTENSIONS: &[&str] = &[
    "pjp", "jfif", "jpe", "pjpeg", "jpeg", "jpg", "png", "gif", "webp", "avif", "svgz", "svg",
];

/// One decoded, normalized image ready to store.
#[derive(Debug, Clone)]
pub struct ValidatedImage {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub url: Option<String>,
}

pub(super) fn compact(
    mut image: ValidatedImage,
    max_bytes: usize,
) -> Result<ValidatedImage, String> {
    if image.png.len() <= max_bytes {
        return Ok(image);
    }
    let mut bitmap = ::image::load_from_memory(&image.png)
        .map_err(|error| error.to_string())?
        .to_rgba8();
    while image.png.len() > max_bytes && (bitmap.width() > 1 || bitmap.height() > 1) {
        bitmap = ::image::imageops::resize(
            &bitmap,
            (bitmap.width() * 3 / 4).max(1),
            (bitmap.height() * 3 / 4).max(1),
            ::image::imageops::FilterType::Triangle,
        );
        image.png = encode_png(&bitmap)?;
    }
    if image.png.len() > max_bytes {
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

fn svg_is_safe(bytes: &[u8]) -> bool {
    let mut text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    if is_gzip_svg(bytes) {
        let mut decoder = flate2::read::GzDecoder::new(bytes);
        let mut decoded = String::new();
        if decoder.read_to_string(&mut decoded).is_err() {
            return false;
        }
        text = decoded.to_ascii_lowercase();
    }
    ![
        "<script",
        "javascript:",
        "onload=",
        "onerror=",
        "onclick=",
        "<!entity",
        "<!doctype",
        "xlink:href=\"http",
        "xlink:href='http",
        "href=\"http",
        "href='http",
        "url(http",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

/// Validate and normalize a source image. The result is always a static PNG.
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
        if !svg_is_safe(bytes) {
            return Err(
                "SVG scripts, entities and external references are not allowed.".to_string(),
            );
        }
        return rasterize_svg(bytes, max_dimension);
    }
    let reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("Could not read the image: {error}"))?;
    let mut rgba = if reader.format() == Some(ImageFormat::Avif) {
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
    let (width, height) = rgba.dimensions();
    if width > max_dimension || height > max_dimension {
        let scale = max_dimension as f32 / width.max(height) as f32;
        let target_w = (width as f32 * scale).round().max(1.0) as u32;
        let target_h = (height as f32 * scale).round().max(1.0) as u32;
        rgba = image::imageops::resize(
            &rgba,
            target_w,
            target_h,
            image::imageops::FilterType::Triangle,
        );
    }
    let png = encode_png(&rgba)?;
    Ok(ValidatedImage {
        png,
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

fn rasterize_svg(bytes: &[u8], max_dimension: u32) -> Result<ValidatedImage, String> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default())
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
    Ok(ValidatedImage {
        png,
        width: target_w,
        height: target_h,
        url: None,
    })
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

/// Build a workspace asset from a validated image.
pub fn asset_from_image(
    name: impl Into<String>,
    kind: ImageAssetKind,
    image: ValidatedImage,
) -> ImageAsset {
    ImageAsset {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.into(),
        mime: "image/png".to_string(),
        data: BASE64.encode(&image.png),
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
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("Could not read the asset image: {error}"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    reader.limits(limits);
    let rgba = reader
        .decode()
        .map_err(|error| format!("Could not decode the asset image: {error}"))?
        .to_rgba8();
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
