use super::*;
use crate::model::ParentDto;
use std::path::Path;

/// Largest comment attachment accepted before reading it into memory. The
/// workspace bot limit is the same value (spec-182).
pub const MAX_COMMENT_ATTACHMENT_BYTES: u64 = crate::media::MAX_ATTACHMENT_BYTES;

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
    let upload = client.create_file_upload_v2(&FileUploadInput {
        filename,
        content_type: None,
        content_length: Some(bytes.len() as u64),
        page_id: page_id.map(str::to_string),
    })?;
    client.send_file_upload_bytes_v2(&upload.id, &bytes)?;
    let upload = client.complete_file_upload_v2(&upload.id)?;
    Ok((
        AttachmentInput {
            file_upload_id: upload.id.clone(),
        },
        upload,
    ))
}

impl<A: RequestTransport> Client<A> {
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
        let request = self.v2_request(Method::Post, "/api/v2/comments", Some(body))?;
        match self.call_v2(request) {
            Ok(comment) => Ok(comment),
            Err(error @ ClientError::CommittedWithoutResponse { .. }) => {
                let (page, block) = match &input.parent {
                    ParentDto::Page { page_id } => (Some(page_id.as_str()), None),
                    ParentDto::Block { block_id } => (None, Some(block_id.as_str())),
                    _ => (None, None),
                };
                let comments = self.list_comments_v2(page, block)?;
                comments
                    .into_iter()
                    .rev()
                    .find(|comment| {
                        comment.parent == input.parent
                            && comment.rich_text == input.rich_text
                            && comment.attachments.is_empty() == input.attachments.is_empty()
                    })
                    .ok_or(error)
            }
            Err(error) => Err(error),
        }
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
        self.call_v2(request)
    }

    /// Persist a state-only comment change (resolve, read, mute, reaction or
    /// text edit) without re-sending the body contract (spec-182).
    pub fn update_comment_state_v2(
        &mut self,
        id: &str,
        input: &CommentStateInput,
    ) -> Result<CommentDto, ClientError> {
        let body = encode_body(input)?;
        let request = self.v2_request(
            Method::Patch,
            format!("/api/v2/comments/{id}/state"),
            Some(body),
        )?;
        self.call_v2(request)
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
        let mut request = self.v2_request(
            Method::Post,
            format!("/api/v2/file_uploads/{id}/send"),
            None,
        )?;
        request.body_bytes = Some(content.to_vec());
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
