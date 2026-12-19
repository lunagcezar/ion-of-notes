use super::*;
use serde::{Deserialize, Serialize};

/// Optional binary transfer capability for transports that serve stored video.
pub trait MediaTransport {
    fn download_video_content(
        &self,
        id: &str,
        bearer: Option<&str>,
    ) -> Result<Vec<u8>, ClientError>;
}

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

/// An accepted upload and the result of resolving its authoritative record.
#[derive(Debug)]
pub struct ConfirmedVideoUpload {
    pub receipt: UploadedVideo,
    pub record: Result<FileUpload, ClientError>,
}

#[derive(Deserialize)]
struct VideoUploadResponse {
    #[serde(flatten)]
    receipt: UploadedVideo,
    file_upload: Option<FileUpload>,
}

impl<A: RequestTransport> Client<A> {
    /// Upload one validated video blob (MP4/WebM, max 50 MB) (spec-352).
    pub fn upload_video_v2(
        &mut self,
        bytes: &[u8],
        page_id: Option<&str>,
    ) -> Result<UploadedVideo, ClientError> {
        let request = self.video_upload_request(bytes, page_id)?;
        self.call_v2(request)
    }

    /// Upload and resolve the server-owned record for desktop reconciliation.
    /// A metadata lookup failure after acceptance never repeats the upload.
    pub fn upload_video_with_record_v2(
        &mut self,
        bytes: &[u8],
        page_id: Option<&str>,
    ) -> Result<ConfirmedVideoUpload, ClientError> {
        let request = self.video_upload_request(bytes, page_id)?;
        let response: VideoUploadResponse = self.call_v2(request)?;
        let record = match response.file_upload {
            Some(record) => Ok(record),
            None => self.get_file_upload_v2(&response.receipt.id),
        }
        .and_then(|record| {
            if record.id != response.receipt.id {
                return Err(ClientError::Decode(
                    "upload metadata has a different ID than the receipt".into(),
                ));
            }
            Ok(record)
        });
        Ok(ConfirmedVideoUpload {
            receipt: response.receipt,
            record,
        })
    }

    fn video_upload_request(
        &self,
        bytes: &[u8],
        page_id: Option<&str>,
    ) -> Result<ApiRequest, ClientError> {
        let path = match page_id {
            Some(page_id) => format!("/api/v2/media/video?page_id={}", url_encode(page_id)),
            None => "/api/v2/media/video".to_string(),
        };
        let mut request = self.v2_request(Method::Post, path, None)?;
        request.body_bytes = Some(bytes.to_vec());
        Ok(request)
    }
}

impl<A: RequestTransport + MediaTransport> Client<A> {
    /// Download a stored video as bounded raw bytes.
    pub fn download_video(&self, id: &str) -> Result<Vec<u8>, ClientError> {
        if !crate::media::valid_video_blob_id(id) {
            return Err(ClientError::NotFound(id.to_owned()));
        }
        let bytes = self.api.download_video_content(id, self.token.as_deref())?;
        if bytes.is_empty() || bytes.len() > crate::media::MAX_VIDEO_BYTES {
            return Err(ClientError::Decode(
                "video has an invalid content length".into(),
            ));
        }
        Ok(bytes)
    }
}
