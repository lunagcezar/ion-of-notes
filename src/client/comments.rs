use super::*;
use crate::model::UploadStatus;
use crate::server::new_idempotency_key;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

/// Whether a comment operation failure is definitive or can be retried.
/// Shared by the local comment path and the remote worker result contract
/// (spec 0784).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentErrorKind {
    /// Definitive server-side rejection (validation/auth/not-found).
    Permanent,
    /// Failure occurred locally before any request could reach the server.
    LocalRejected,
    /// Transient/ambiguous failure whose server outcome may be unknown.
    Retryable,
}

/// Typed comment-operation failure that keeps permanent/retryable meaning
/// across the remote worker instead of only a display string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentOperationError {
    pub kind: CommentErrorKind,
    pub status: Option<u16>,
    pub message: String,
}

impl CommentOperationError {
    pub fn classify(error: &ClientError) -> Self {
        let (kind, status) = match error {
            ClientError::Api(api) => {
                let permanent = (400..500).contains(&api.status)
                    && !matches!(api.status, 408 | 409 | 425 | 429);
                (
                    if permanent {
                        CommentErrorKind::Permanent
                    } else {
                        CommentErrorKind::Retryable
                    },
                    Some(api.status),
                )
            }
            ClientError::Http(status, _) => {
                let permanent =
                    (400..500).contains(status) && !matches!(*status, 408 | 409 | 425 | 429);
                (
                    if permanent {
                        CommentErrorKind::Permanent
                    } else {
                        CommentErrorKind::Retryable
                    },
                    Some(*status),
                )
            }
            ClientError::NotFound(_) => (CommentErrorKind::Permanent, Some(404)),
            ClientError::Encode(_) => (CommentErrorKind::LocalRejected, None),
            ClientError::Decode(_) | ClientError::CommittedWithoutResponse { .. } => {
                (CommentErrorKind::Retryable, None)
            }
            ClientError::MissingToken
            | ClientError::Realtime(_)
            | ClientError::PendingLimit { .. }
            | ClientError::AttachmentCacheLimit { .. } => (CommentErrorKind::LocalRejected, None),
        };
        Self {
            kind,
            status,
            message: error.to_string(),
        }
    }

    pub fn is_permanent(&self) -> bool {
        self.kind == CommentErrorKind::Permanent
    }

    pub fn is_retryable(&self) -> bool {
        self.kind == CommentErrorKind::Retryable
    }

    pub fn is_local_rejection(&self) -> bool {
        self.kind == CommentErrorKind::LocalRejected
    }
}

impl std::fmt::Display for CommentOperationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommentOperationError {}

/// Largest comment attachment accepted before reading it into memory. The
/// workspace bot limit is the same value (spec-182).
pub const MAX_COMMENT_ATTACHMENT_BYTES: u64 = crate::media::MAX_ATTACHMENT_BYTES;
const MAX_CACHED_COMMENT_UPLOADS: usize = 256;

/// Durable lifecycle of one composite comment submission. Reusing the same
/// submission keeps its operation id and confirmed upload across retries
/// (spec 0744).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentSubmissionState {
    Prepared,
    UploadCreated,
    ContentSent,
    UploadCompleted,
    Commented,
}

#[derive(Debug, Clone)]
pub struct CommentSubmission {
    pub operation_id: String,
    /// Stable identities for the composite upload stages so a reconstructed
    /// client can replay a committed create/complete response (spec 0758).
    pub create_upload_operation_id: String,
    pub complete_upload_operation_id: String,
    /// Original send-request fingerprint used to reconcile a pending `/send`
    /// intent even when the local attachment file changed afterwards.
    pub send_pending_fingerprint: Option<[u8; 32]>,
    /// Digest of the attachment bytes accepted by the first submission read.
    pub attachment_digest: Option<[u8; 32]>,
    /// Original attachment content length selected for this submission.
    pub attachment_content_length: Option<u64>,
    /// Original page/filename/bytes cache key for the selected attachment.
    pub attachment_cache_key: Option<[u8; 32]>,
    pub input: CommentInput,
    pub attachment_path: Option<PathBuf>,
    pub created_upload: Option<FileUpload>,
    pub confirmed_upload: Option<FileUpload>,
    pub attachment: Option<AttachmentInput>,
    pub comment: Option<CommentDto>,
    pub state: CommentSubmissionState,
}

impl CommentSubmission {
    pub fn new(input: CommentInput, attachment_path: Option<PathBuf>) -> Self {
        Self {
            operation_id: new_idempotency_key(),
            create_upload_operation_id: new_idempotency_key(),
            complete_upload_operation_id: new_idempotency_key(),
            send_pending_fingerprint: None,
            attachment_digest: None,
            attachment_content_length: None,
            attachment_cache_key: None,
            input,
            attachment_path,
            created_upload: None,
            confirmed_upload: None,
            attachment: None,
            comment: None,
            state: CommentSubmissionState::Prepared,
        }
    }

    pub fn with_operation_id(mut self, operation_id: impl Into<String>) -> Self {
        self.operation_id = operation_id.into();
        self
    }
}

#[derive(Default)]
pub(crate) struct CommentAttachmentCache {
    entries: BTreeMap<[u8; 32], FileUpload>,
    by_upload: BTreeMap<String, [u8; 32]>,
    order: VecDeque<[u8; 32]>,
}

impl CommentAttachmentCache {
    fn get(&self, key: &[u8; 32]) -> Option<FileUpload> {
        self.entries.get(key).cloned()
    }

    fn ensure_capacity(&self, protected: impl Fn(&str) -> bool) -> Result<(), ClientError> {
        if self.entries.len() < MAX_CACHED_COMMENT_UPLOADS
            || self.entries.values().any(|upload| !protected(&upload.id))
        {
            return Ok(());
        }
        Err(ClientError::AttachmentCacheLimit {
            entries: self.entries.len(),
            max_entries: MAX_CACHED_COMMENT_UPLOADS,
        })
    }

    fn insert(
        &mut self,
        key: [u8; 32],
        upload: FileUpload,
        protected: impl Fn(&str) -> bool,
    ) -> Result<(), ClientError> {
        if let Some(existing) = self.entries.get_mut(&key) {
            if existing.id != upload.id {
                self.by_upload.remove(&existing.id);
            }
            *existing = upload.clone();
            self.by_upload.insert(upload.id.clone(), key);
            if let Some(position) = self.order.iter().position(|candidate| *candidate == key) {
                self.order.remove(position);
            }
            self.order.push_back(key);
            return Ok(());
        }
        self.ensure_capacity(&protected)?;
        while self.entries.len() >= MAX_CACHED_COMMENT_UPLOADS {
            let Some(candidate) = self.order.pop_front() else {
                break;
            };
            let Some(entry) = self.entries.get(&candidate) else {
                continue;
            };
            if protected(&entry.id) {
                self.order.push_back(candidate);
                continue;
            }
            let removed = self.entries.remove(&candidate).expect("candidate exists");
            self.by_upload.remove(&removed.id);
            break;
        }
        self.by_upload.insert(upload.id.clone(), key);
        self.entries.insert(key, upload);
        self.order.push_back(key);
        Ok(())
    }

    fn remove_upload(&mut self, upload_id: &str) {
        if let Some(key) = self.by_upload.remove(upload_id) {
            self.entries.remove(&key);
            if let Some(position) = self.order.iter().position(|candidate| *candidate == key) {
                self.order.remove(position);
            }
        }
    }
}

fn attachment_cache_key(page_id: Option<&str>, filename: Option<&str>, bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for part in [
        page_id.unwrap_or_default().as_bytes(),
        filename.unwrap_or_default().as_bytes(),
        bytes,
    ] {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn attachment_digest(filename: Option<&str>, bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for part in [filename.unwrap_or_default().as_bytes(), bytes] {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn read_comment_attachment(path: &Path) -> Result<(Vec<u8>, Option<String>), ClientError> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| ClientError::Encode(format!("could not read attachment: {error}")))?;
    if metadata.len() > MAX_COMMENT_ATTACHMENT_BYTES {
        return Err(ClientError::Encode(format!(
            "attachment is larger than {} bytes",
            MAX_COMMENT_ATTACHMENT_BYTES
        )));
    }
    let bytes = std::fs::read(path)
        .map_err(|error| ClientError::Encode(format!("could not read attachment: {error}")))?;
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string);
    Ok((bytes, filename))
}

#[allow(clippy::too_many_arguments)]
fn progress_comment_upload<A: RequestTransport>(
    client: &mut Client<A>,
    cache_key: [u8; 32],
    created: &mut Option<FileUpload>,
    confirmed: &mut Option<FileUpload>,
    state: &mut CommentSubmissionState,
    bytes: &[u8],
    filename: Option<String>,
    page_id: Option<&str>,
    create_operation_id: Option<&str>,
    complete_operation_id: Option<&str>,
    send_fingerprint: &mut Option<[u8; 32]>,
    expected_digest: Option<[u8; 32]>,
    expected_length: Option<u64>,
) -> Result<(AttachmentInput, FileUpload), ClientError> {
    if created.is_none() {
        *created = client.comment_attachments.get(&cache_key);
        if created.is_some() {
            *state = CommentSubmissionState::UploadCreated;
        }
    }
    if created.is_none() {
        client.ensure_attachment_cache_capacity()?;
        let input = FileUploadInput {
            filename: filename.clone(),
            content_type: None,
            content_length: Some(bytes.len() as u64),
            page_id: page_id.map(str::to_string),
        };
        let upload = match create_operation_id {
            Some(operation_id) => {
                client.create_file_upload_with_operation_id_v2(&input, operation_id)?
            }
            None => client.create_file_upload_v2(&input)?,
        };
        *created = Some(upload.clone());
        *state = CommentSubmissionState::UploadCreated;
        client.remember_comment_upload(cache_key, upload)?;
    }
    let mut upload = client.get_file_upload_v2(&created.as_ref().expect("created upload").id)?;
    *created = Some(upload.clone());
    let send_path = format!("/api/v2/file_uploads/{}/send", upload.id);
    let complete_path = format!("/api/v2/file_uploads/{}/complete", upload.id);
    if upload.status == UploadStatus::Pending {
        let changed = expected_digest
            .is_some_and(|expected| attachment_digest(filename.as_deref(), bytes) != expected)
            || expected_length.is_some_and(|expected| bytes.len() as u64 != expected);
        if changed {
            return Err(ClientError::Encode(
                "attachment changed after upload creation; restore the original file to resume"
                    .to_string(),
            ));
        }
        let request = client.v2_binary_request(
            Method::Post,
            format!("/api/v2/file_uploads/{}/send", upload.id),
            bytes,
        )?;
        *send_fingerprint = Some(client.request_fingerprint(&request));
        upload = client.call_v2(request)?;
        *created = Some(upload.clone());
        *state = CommentSubmissionState::ContentSent;
        client.remember_comment_upload_best_effort(cache_key, upload.clone());
    } else if upload.status == UploadStatus::Uploaded {
        *state = CommentSubmissionState::ContentSent;
        if let Some(fingerprint) = send_fingerprint.as_ref() {
            client.reconcile_pending_fingerprint(fingerprint);
        } else {
            client.reconcile_pending_binary_mutation(Method::Post, &send_path, bytes);
        }
    }
    if upload.status != UploadStatus::Uploaded {
        return Err(ClientError::Encode(format!(
            "file upload is not available for completion: {:?}",
            upload.status
        )));
    }
    if upload.completed {
        client.reconcile_pending_mutation(Method::Post, &complete_path, None);
        *created = Some(upload.clone());
        *confirmed = Some(upload.clone());
        *state = CommentSubmissionState::UploadCompleted;
        client.remember_comment_upload_best_effort(cache_key, upload.clone());
        return Ok((
            AttachmentInput {
                file_upload_id: upload.id.clone(),
            },
            upload,
        ));
    }
    let completed = match complete_operation_id {
        Some(operation_id) => {
            client.complete_file_upload_with_operation_id_v2(&upload.id, operation_id)?
        }
        None => client.complete_file_upload_v2(&upload.id)?,
    };
    *created = Some(completed.clone());
    *confirmed = Some(completed.clone());
    *state = CommentSubmissionState::UploadCompleted;
    client.remember_comment_upload_best_effort(cache_key, completed.clone());
    Ok((
        AttachmentInput {
            file_upload_id: completed.id.clone(),
        },
        completed,
    ))
}

/// Upload one local file and return the attachment input for a comment.
///
/// The size is checked from metadata before `read`, so a huge file is rejected
/// without allocating it. The same helper is used by the UI thread (local mode)
/// and by the remote worker.
pub fn upload_comment_attachment<A: RequestTransport>(
    client: &mut Client<A>,
    path: &Path,
    page_id: Option<&str>,
) -> Result<(AttachmentInput, FileUpload), ClientError> {
    let (bytes, filename) = read_comment_attachment(path)?;
    let cache_key = attachment_cache_key(page_id, filename.as_deref(), &bytes);
    let mut created = None;
    let mut confirmed = None;
    let mut state = CommentSubmissionState::Prepared;
    let mut send_fingerprint = None;
    progress_comment_upload(
        client,
        cache_key,
        &mut created,
        &mut confirmed,
        &mut state,
        &bytes,
        filename,
        page_id,
        None,
        None,
        &mut send_fingerprint,
        None,
        None,
    )
}

impl<A: RequestTransport> Client<A> {
    fn ensure_attachment_cache_capacity(&self) -> Result<(), ClientError> {
        let inner = &self.inner;
        self.comment_attachments
            .ensure_capacity(|upload_id| inner.has_pending_reference(upload_id))
    }

    fn remember_comment_upload(
        &mut self,
        key: [u8; 32],
        upload: FileUpload,
    ) -> Result<(), ClientError> {
        let inner = &self.inner;
        self.comment_attachments.insert(key, upload, |upload_id| {
            inner.has_pending_reference(upload_id)
        })
    }

    fn remember_comment_upload_best_effort(&mut self, key: [u8; 32], upload: FileUpload) {
        let inner = &self.inner;
        let _ = self.comment_attachments.insert(key, upload, |upload_id| {
            inner.has_pending_reference(upload_id)
        });
    }

    fn comments_path(page: Option<&str>, block: Option<&str>) -> String {
        match (page, block) {
            (Some(page), _) => format!("/api/v2/comments?page={}", url_encode(page)),
            (None, Some(block)) => format!("/api/v2/comments?block={}", url_encode(block)),
            (None, None) => "/api/v2/comments".to_string(),
        }
    }

    pub fn list_comments_page_v2(
        &mut self,
        page: Option<&str>,
        block: Option<&str>,
        page_size: u16,
        cursor: Option<&str>,
    ) -> Result<ListResponse<CommentDto>, ClientError> {
        let path = Self::comments_path(page, block);
        self.list_page_v2(&path, page_size, cursor)
    }

    pub fn list_comments_v2(
        &mut self,
        page: Option<&str>,
        block: Option<&str>,
    ) -> Result<Vec<CommentDto>, ClientError> {
        let path = Self::comments_path(page, block);
        self.collect_all_v2(&path, 100)
    }

    pub fn create_comment_v2(&mut self, input: &CommentInput) -> Result<CommentDto, ClientError> {
        let body = encode_body(input)?;
        let references: Vec<String> = input
            .attachments
            .iter()
            .map(|attachment| attachment.file_upload_id.clone())
            .collect();
        let request = self.v2_request_with_metadata(
            Method::Post,
            "/api/v2/comments",
            Some(body),
            &[],
            &references,
        )?;
        let comment = match self.call_v2_with_replay::<CommentDto>(request.clone()) {
            Ok((comment, false)) => comment,
            Ok((historical, true)) => {
                let current = self.get_comment_v2(&historical.id)?;
                self.complete_pending_mutation(&request);
                current
            }
            Err(ClientError::CommittedWithoutResponse {
                resource_kind: Some(kind),
                resource_id: Some(id),
                ..
            }) if kind == "comment" => {
                let comment = self.get_comment_v2(&id)?;
                self.complete_pending_mutation(&request);
                comment
            }
            // Legacy outcomes without an explicit resource identity are
            // ambiguous; never guess by matching text or attachment presence.
            Err(error) => return Err(error),
        };
        self.release_unreferenced_uploads(&references);
        Ok(comment)
    }

    fn release_unreferenced_uploads(&mut self, references: &[String]) {
        for reference in references {
            if !self.has_pending_reference(reference) {
                self.comment_attachments.remove_upload(reference);
            }
        }
    }

    /// Execute or resume one composite comment submission. A confirmed upload
    /// and explicit operation id survive retries, reconnect and caller
    /// persistence of the submission state (spec 0744).
    pub fn submit_comment_submission(
        &mut self,
        submission: &mut CommentSubmission,
    ) -> Result<(CommentDto, Option<FileUpload>), ClientError> {
        if let Some(comment) = &submission.comment {
            return Ok((comment.clone(), submission.confirmed_upload.clone()));
        }
        let mut input = submission.input.clone();
        let upload = if let Some(path) = &submission.attachment_path {
            if let Some(attachment) = &submission.attachment {
                if !input
                    .attachments
                    .iter()
                    .any(|existing| existing.file_upload_id == attachment.file_upload_id)
                {
                    input.attachments.push(attachment.clone());
                }
                submission.confirmed_upload.clone()
            } else if let Some(upload) = &submission.confirmed_upload {
                let attachment = AttachmentInput {
                    file_upload_id: upload.id.clone(),
                };
                input.attachments.push(attachment.clone());
                submission.attachment = Some(attachment);
                submission.state = CommentSubmissionState::UploadCompleted;
                Some(upload.clone())
            } else {
                let page_id = match &submission.input.parent {
                    crate::model::ParentDto::Page { page_id } => Some(page_id.clone()),
                    _ => None,
                };
                let (bytes, filename) = match read_comment_attachment(path) {
                    Ok(read) => read,
                    Err(error) => {
                        let Some(created) = &submission.created_upload else {
                            return Err(error);
                        };
                        let upload = self.get_file_upload_v2(&created.id)?;
                        if upload.status != UploadStatus::Uploaded {
                            return Err(error);
                        }
                        // The server already owns the accepted bytes; finish the
                        // stage without requiring the local file.
                        (
                            Vec::new(),
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .map(str::to_string),
                        )
                    }
                };
                let digest = attachment_digest(filename.as_deref(), &bytes);
                let expected_digest = match submission.attachment_digest {
                    Some(existing) => Some(existing),
                    None => {
                        submission.attachment_digest = Some(digest);
                        Some(digest)
                    }
                };
                let expected_length = match submission.attachment_content_length {
                    Some(existing) => Some(existing),
                    None => {
                        let length = bytes.len() as u64;
                        submission.attachment_content_length = Some(length);
                        Some(length)
                    }
                };
                let cache_key = match submission.attachment_cache_key {
                    Some(existing) => existing,
                    None => {
                        let key =
                            attachment_cache_key(page_id.as_deref(), filename.as_deref(), &bytes);
                        submission.attachment_cache_key = Some(key);
                        key
                    }
                };
                let (attachment, upload) = progress_comment_upload(
                    self,
                    cache_key,
                    &mut submission.created_upload,
                    &mut submission.confirmed_upload,
                    &mut submission.state,
                    &bytes,
                    filename,
                    page_id.as_deref(),
                    Some(&submission.create_upload_operation_id),
                    Some(&submission.complete_upload_operation_id),
                    &mut submission.send_pending_fingerprint,
                    expected_digest,
                    expected_length,
                )?;
                input.attachments.push(attachment.clone());
                submission.attachment = Some(attachment);
                Some(upload)
            }
        } else {
            submission.confirmed_upload.clone()
        };
        let body = encode_body(&input)?;
        let request = self.v2_request_with_idempotency_key(
            Method::Post,
            "/api/v2/comments",
            Some(body),
            submission.operation_id.clone(),
        )?;
        let comment = match self.call_v2_with_replay::<CommentDto>(request.clone()) {
            Ok((comment, false)) => comment,
            Ok((historical, true)) => {
                let current = self.get_comment_v2(&historical.id)?;
                self.complete_pending_mutation(&request);
                current
            }
            Err(ClientError::CommittedWithoutResponse {
                resource_kind: Some(kind),
                resource_id: Some(id),
                ..
            }) if kind == "comment" => self.get_comment_v2(&id)?,
            Err(error) => return Err(error),
        };
        let references: Vec<String> = input
            .attachments
            .iter()
            .map(|attachment| attachment.file_upload_id.clone())
            .collect();
        self.release_unreferenced_uploads(&references);
        submission.comment = Some(comment.clone());
        submission.state = CommentSubmissionState::Commented;
        Ok((comment, upload))
    }

    pub fn get_comment_v2(&mut self, id: &str) -> Result<CommentDto, ClientError> {
        let request = self.v2_request(Method::Get, format!("/api/v2/comments/{id}"), None)?;
        self.call_v2(request)
    }

    pub fn update_comment_v2(
        &mut self,
        id: &str,
        input: &CommentInput,
    ) -> Result<CommentDto, ClientError> {
        let body = encode_body(input)?;
        let request =
            self.v2_request(Method::Patch, format!("/api/v2/comments/{id}"), Some(body))?;
        let (comment, replayed) = self.call_v2_with_replay(request.clone())?;
        if replayed {
            let current = self.get_comment_v2(id)?;
            self.complete_pending_mutation(&request);
            Ok(current)
        } else {
            Ok(comment)
        }
    }

    /// Persist a state-only comment change (resolve, read, mute, reaction or
    /// text edit) without re-sending the body contract (spec-182).
    pub fn update_comment_state_v2(
        &mut self,
        id: &str,
        input: &CommentStateInput,
    ) -> Result<CommentDto, ClientError> {
        let body = encode_body(input)?;
        let mut slots = Vec::new();
        for field in ["resolved", "read", "muted", "rich_text"] {
            let active = match field {
                "resolved" => input.resolved.is_some(),
                "read" => input.read.is_some(),
                "muted" => input.muted.is_some(),
                "rich_text" => input.rich_text.is_some(),
                _ => false,
            };
            if active {
                slots.push(format!("comment-state:{id}:{field}"));
            }
        }
        if let Some(reaction) = &input.reaction {
            slots.push(format!("comment-state:{id}:reaction:{}", reaction.emoji));
        }
        let request = self.v2_request_with_slots(
            Method::Patch,
            format!("/api/v2/comments/{id}/state"),
            Some(body),
            &slots,
        )?;
        let (comment, replayed) = self.call_v2_with_replay(request.clone())?;
        if replayed {
            // A stored response is an old historical DTO; the resource may
            // have advanced since the original commit (spec 0757). Keep the
            // pending intent open if the refresh fails (spec 0764).
            let current = self.get_comment_v2(id)?;
            self.complete_pending_mutation(&request);
            Ok(current)
        } else {
            Ok(comment)
        }
    }

    pub fn delete_comment_v2(&mut self, id: &str) -> Result<CommentDto, ClientError> {
        let request = self.v2_request(Method::Delete, format!("/api/v2/comments/{id}"), None)?;
        self.call_v2(request)
    }

    pub fn list_users_v2(&mut self) -> Result<Vec<UserDto>, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/users", None)?;
        self.call_v2(request)
    }

    pub fn get_user_v2(&mut self, id: &str) -> Result<UserDto, ClientError> {
        let request = self.v2_request(Method::Get, format!("/api/v2/users/{id}"), None)?;
        self.call_v2(request)
    }

    pub fn create_file_upload_v2(
        &mut self,
        input: &FileUploadInput,
    ) -> Result<FileUpload, ClientError> {
        let body = encode_body(input)?;
        let request = self.v2_request(Method::Post, "/api/v2/file_uploads", Some(body))?;
        self.call_v2(request)
    }

    /// Create an upload using a caller-owned operation identity so a
    /// reconstructed client can replay a committed creation response
    /// (spec 0758).
    pub fn create_file_upload_with_operation_id_v2(
        &mut self,
        input: &FileUploadInput,
        operation_id: &str,
    ) -> Result<FileUpload, ClientError> {
        let body = encode_body(input)?;
        let request = self.v2_request_with_idempotency_key(
            Method::Post,
            "/api/v2/file_uploads",
            Some(body),
            operation_id,
        )?;
        self.call_v2(request)
    }

    pub fn send_file_upload_v2(
        &mut self,
        id: &str,
        content: &str,
    ) -> Result<FileUpload, ClientError> {
        let request = self.v2_request(
            Method::Post,
            format!("/api/v2/file_uploads/{id}/send"),
            Some(content.to_string()),
        )?;
        self.call_v2(request)
    }

    /// Upload a binary body without UTF-8 conversion (spec-158).
    pub fn send_file_upload_bytes_v2(
        &mut self,
        id: &str,
        content: &[u8],
    ) -> Result<FileUpload, ClientError> {
        let request = self.v2_binary_request(
            Method::Post,
            format!("/api/v2/file_uploads/{id}/send"),
            content,
        )?;
        self.call_v2(request)
    }

    pub fn complete_file_upload_v2(&mut self, id: &str) -> Result<FileUpload, ClientError> {
        let request = self.v2_request(
            Method::Post,
            format!("/api/v2/file_uploads/{id}/complete"),
            None,
        )?;
        self.call_v2(request)
    }

    /// Complete an upload with the submission's stable stage operation id.
    pub fn complete_file_upload_with_operation_id_v2(
        &mut self,
        id: &str,
        operation_id: &str,
    ) -> Result<FileUpload, ClientError> {
        let request = self.v2_request_with_idempotency_key(
            Method::Post,
            format!("/api/v2/file_uploads/{id}/complete"),
            None,
            operation_id,
        )?;
        self.call_v2(request)
    }

    pub fn get_file_upload_v2(&mut self, id: &str) -> Result<FileUpload, ClientError> {
        let request = self.v2_request(
            Method::Get,
            format!("/api/v2/file_uploads/{}", url_encode(id)),
            None,
        )?;
        self.call_v2(request)
    }

    pub fn list_file_uploads_page_v2(
        &mut self,
        page_size: u16,
        cursor: Option<&str>,
    ) -> Result<ListResponse<FileUpload>, ClientError> {
        self.list_page_v2("/api/v2/file_uploads", page_size, cursor)
    }

    pub fn list_file_uploads_v2(&mut self) -> Result<Vec<FileUpload>, ClientError> {
        self.collect_all_v2("/api/v2/file_uploads", 100)
    }
}
