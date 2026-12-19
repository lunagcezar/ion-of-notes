//! Validated, generic media assets for custom emoji, covers, icons, block
//! images and future video (spec-169, spec-346, spec-349).
//!
//! Validation, normalization and naming live in the shared `crate::media`
//! module so the server builds and the desktop use exactly one policy. This
//! adapter adds egui textures, native dialogs, clipboard and link fetching.

use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use egui::{ColorImage, TextureHandle, TextureOptions};
use image::{ImageReader, RgbaImage};

use crate::model::ImageAsset;

pub(super) use crate::media::encode_png;
pub use crate::media::{
    EMOJI_DIMENSION, EXTENSIONS, MAX_BYTES, MAX_DIMENSION, PNG_MIME, SVG_MIME, ValidatedImage,
    WEBP_QUALITY, asset_from_image, canonical_media_name, extension_allowed, extension_for_mime,
    next_media_name, validate_bytes,
};

pub const URL_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) fn compact(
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
        image.data = crate::media::encode_webp(&bitmap, WEBP_QUALITY)?;
    }
    if image.data.len() > max_bytes {
        return Err("The normalized image exceeds the storage limit.".into());
    }
    image.width = bitmap.width();
    image.height = bitmap.height();
    Ok(image)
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
    let png = crate::media::encode_png(&rgba)?;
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
        crate::media::rasterize_svg_rgba(&bytes, asset.width.max(1), asset.height.max(1))?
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

// The workspace asset builder has no egui dependency and is shared with the
// server media endpoint (re-exported above).
