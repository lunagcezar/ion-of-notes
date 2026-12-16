//! Preserve page history without serializing the full page during an edit.

use std::ops::Deref;
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::model::Page;

/// A page revision whose persisted representation is a JSON string.
#[derive(Debug)]
pub struct PageSnapshot(SnapshotContent);

#[derive(Debug)]
enum SnapshotContent {
    Page {
        page: Page,
        json: OnceLock<Box<str>>,
    },
    Json(Box<str>),
}

impl PageSnapshot {
    pub(super) fn record(page: &Page) -> Self {
        Self(SnapshotContent::Page {
            page: page.clone(),
            json: OnceLock::new(),
        })
    }

    pub fn restore_page(&self) -> serde_json::Result<Page> {
        match &self.0 {
            SnapshotContent::Page { page, .. } => Ok(page.clone()),
            SnapshotContent::Json(json) => serde_json::from_str(json),
        }
    }

    /// Encode the immutable page once for stores and API responses.
    pub fn as_str(&self) -> &str {
        match &self.0 {
            SnapshotContent::Page { page, json } => json.get_or_init(|| {
                serde_json::to_string(page)
                    .unwrap_or_default()
                    .into_boxed_str()
            }),
            SnapshotContent::Json(json) => json,
        }
    }
}

impl Deref for PageSnapshot {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

impl PartialEq for PageSnapshot {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for PageSnapshot {}

impl Serialize for PageSnapshot {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for PageSnapshot {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Box::<str>::deserialize(deserializer).map(|json| Self(SnapshotContent::Json(json)))
    }
}
