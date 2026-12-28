//! Generic workspace image assets (spec-169).
//!
//! One shape serves custom emoji now and page covers/profile photos later.
//! Uploaded bytes are stored as base64 so JSON, SQLite and PostgreSQL all use
//! the same serialization; `url` keeps the original remote address for display
//! and attribution. Decoding and validation live in the UI adapter.

use serde::{Deserialize, Serialize};

/// What an asset is used for. New surfaces add a variant, not a new table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ImageAssetKind {
    #[default]
    CustomEmoji,
    PageIcon,
    PageCover,
    ProfilePhoto,
    WorkspaceIcon,
    BlockImage,
}

/// Media stored with its owning page through the block contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageBlock {
    pub asset: std::sync::Arc<ImageAsset>,
    pub width_percent: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<ImageCrop>,
}

impl ImageBlock {
    pub fn new(asset: ImageAsset) -> Self {
        Self {
            asset: std::sync::Arc::new(asset),
            width_percent: 100,
            crop: None,
        }
    }
}

/// Normalized bounds in thousandths of the original image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ImageCrop([u16; 4]);

impl ImageCrop {
    pub fn from_edges(left: u16, top: u16, right: u16, bottom: u16) -> Self {
        Self(Self::normalize([left, top, right, bottom]))
    }

    pub fn edges(self) -> [u16; 4] {
        Self::normalize(self.0)
    }

    fn normalize([left, top, right, bottom]: [u16; 4]) -> [u16; 4] {
        let l = left.min(right).min(990);
        let t = top.min(bottom).min(990);
        [
            l,
            t,
            left.max(right).clamp(l + 10, 1000),
            top.max(bottom).clamp(t + 10, 1000),
        ]
    }
}

/// One validated image stored with the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ImageAsset {
    pub id: String,
    pub name: String,
    pub mime: String,
    /// Base64 of the validated source bytes (or of the fetched URL body).
    pub data: String,
    #[serde(default)]
    pub url: Option<String>,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub kind: ImageAssetKind,
    /// Page that owns this asset. Legacy/unowned assets are owner-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
}

impl ImageAsset {
    /// Bind this asset to its owning page.
    pub fn with_page_id(mut self, page_id: Option<&str>) -> Self {
        self.page_id = page_id.map(str::to_string);
        self
    }

    /// A custom emoji asset with a workspace-unique id.
    pub fn custom_emoji(
        id: impl Into<String>,
        name: impl Into<String>,
        mime: impl Into<String>,
        data: impl Into<String>,
        width: u32,
        height: u32,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            mime: mime.into(),
            data: data.into(),
            url: None,
            width,
            height,
            kind: ImageAssetKind::CustomEmoji,
            page_id: None,
        }
    }
}
