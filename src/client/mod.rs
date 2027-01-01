//! Client facade: the typed core lives in `ion-client`; domain-specific
//! extensions for accounts, collaboration, comments, media, sharing and
//! webhooks remain here behind the same public `Client` type (spec 0657).

use crate::collab::{Change, ExportFile, Member, MemberDraft, RealtimeContract, Share, SyncBatch};
use crate::model::{
    AttachmentInput, CommentDto, CommentInput, CommentStateInput, FileUpload, FileUploadInput,
    UserDto,
};
use crate::server::{WorkspaceApi, url_encode};
use crate::webhooks::{
    WebhookCreatedDto, WebhookDelivery, WebhookSubscriptionDto, WebhookSubscriptionInput,
    WebhookVerificationInput,
};
use ion_contract::{ApiRequest, ListResponse, Method, RequestTransport};
use std::fmt;
use std::ops::{Deref, DerefMut};

pub use ion_client::{
    ClientError, PendingMutationStats, RetryDecision, RetryPolicy, encode_body, v2_response_error,
};

mod account;
mod collab;
mod comments;
mod media;
mod sharing;
mod webhooks;

pub use comments::{
    CommentErrorKind, CommentOperationError, CommentSubmission, CommentSubmissionState,
    MAX_COMMENT_ATTACHMENT_BYTES, upload_comment_attachment,
};
pub use media::{ConfirmedVideoUpload, MediaTransport, UploadedVideo};

pub struct Client<A> {
    inner: ion_client::Client<A>,
    comment_attachments: comments::CommentAttachmentCache,
}

impl<A: RequestTransport> Client<A> {
    pub fn new(api: A) -> Self {
        Self {
            inner: ion_client::Client::new(api),
            comment_attachments: comments::CommentAttachmentCache::default(),
        }
    }

    pub fn with_token(api: A, token: impl Into<String>) -> Self {
        Self {
            inner: ion_client::Client::with_token(api, token),
            comment_attachments: comments::CommentAttachmentCache::default(),
        }
    }

    pub fn into_inner(self) -> A {
        self.inner.into_inner()
    }
}

impl<A> Deref for Client<A> {
    type Target = ion_client::Client<A>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<A> DerefMut for Client<A> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl fmt::Debug for Client<()> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Client")
    }
}
