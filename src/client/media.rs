use super::*;
use serde::{Deserialize, Serialize};

/// Result of uploading one validated video through the shared media endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadedVideo {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub extension: String,
    pub size: usize,
    pub stream_url: String,
}

impl<A: RequestTransport> Client<A> {
    /// Upload one validated video blob (MP4/WebM, max 50 MB) (spec-352).
    pub fn upload_video_v2(
        &mut self,
        bytes: &[u8],
        page_id: Option<&str>,
    ) -> Result<UploadedVideo, ClientError> {
        let path = match page_id {
            Some(page_id) => format!("/api/v2/media/video?page_id={}", url_encode(page_id)),
            None => "/api/v2/media/video".to_string(),
        };
        let mut request = self.v2_request(Method::Post, path, None)?;
        request.body_bytes = Some(bytes.to_vec());
        self.call_v2(request)
    }
}
