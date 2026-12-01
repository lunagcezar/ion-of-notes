//! Page-level comments and the comment display-name rule.

use serde::{Deserialize, Serialize};

use super::block::BlockReaction;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CommentDisplayName {
    Connection,
    User,
    Custom { name: String },
}

/// One page-level discussion comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub author: String,
    pub text: String,
    pub created_at: String,
    #[serde(default)]
    pub resolved: bool,
    #[serde(default)]
    pub read: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub reactions: Vec<BlockReaction>,
    /// Local file paths attached to this page comment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
    /// Parent comment id when this comment is a reply inside a discussion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

impl Comment {
    pub fn new(
        id: impl Into<String>,
        author: impl Into<String>,
        text: impl Into<String>,
        created_at: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            author: author.into(),
            text: text.into(),
            created_at: created_at.into(),
            resolved: false,
            read: false,
            muted: false,
            reactions: Vec::new(),
            attachments: Vec::new(),
            reply_to: None,
        }
    }

    /// Build a reply to another comment in the same discussion.
    pub fn reply(
        parent: impl Into<String>,
        id: impl Into<String>,
        author: impl Into<String>,
        text: impl Into<String>,
        created_at: impl Into<String>,
    ) -> Self {
        Self {
            reply_to: Some(parent.into()),
            ..Self::new(id, author, text, created_at)
        }
    }
}
