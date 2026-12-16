//! Preserve page history without serializing the full page during an edit.

use std::fmt;
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::model::Page;

/// The historical page could not be encoded as its persisted JSON string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotEncodingError(String);

impl SnapshotEncodingError {
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SnapshotEncodingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "could not encode page snapshot: {}", self.0)
    }
}

impl std::error::Error for SnapshotEncodingError {}

/// A page revision whose persisted representation is a JSON string.
#[derive(Debug)]
pub struct PageSnapshot(SnapshotContent);

#[derive(Debug)]
enum SnapshotContent {
    Page {
        page: Page,
        json: OnceLock<Result<Box<str>, SnapshotEncodingError>>,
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
    ///
    /// A failure is returned explicitly; it is never replaced by an empty
    /// persisted snapshot while the in-memory page remains recoverable.
    pub fn encoded(&self) -> Result<&str, SnapshotEncodingError> {
        match &self.0 {
            SnapshotContent::Page { page, json } => {
                let cached = json.get_or_init(|| {
                    serde_json::to_string(page)
                        .map(String::into_boxed_str)
                        .map_err(|error| SnapshotEncodingError(error.to_string()))
                });
                cached.as_deref().map_err(Clone::clone)
            }
            SnapshotContent::Json(json) => Ok(json),
        }
    }
}

impl PartialEq for PageSnapshot {
    fn eq(&self, other: &Self) -> bool {
        match (self.encoded(), other.encoded()) {
            (Ok(left), Ok(right)) => left == right,
            (Err(left), Err(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for PageSnapshot {}

impl Serialize for PageSnapshot {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let encoded = self.encoded().map_err(serde::ser::Error::custom)?;
        serializer.serialize_str(encoded)
    }
}

impl<'de> Deserialize<'de> for PageSnapshot {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Box::<str>::deserialize(deserializer).map(|json| Self(SnapshotContent::Json(json)))
    }
}
