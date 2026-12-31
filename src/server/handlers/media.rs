//! Shared server media upload endpoint (spec-349).

use super::super::contract::{CODE_NOT_FOUND, CODE_RESTRICTED_RESOURCE, CODE_VALIDATION_ERROR};
use super::super::error::{HandlerResult, fail, ok};
use super::super::response::{json, query_value, v2_error};
use super::super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use crate::collab::ChangeOp;
use crate::media;
use crate::model::ImageAssetKind;
use serde::Serialize;

#[derive(Serialize)]
struct MediaDescriptor {
    id: String,
    name: String,
    mime: String,
    extension: &'static str,
    width: u32,
    height: u32,
    size: usize,
    kind: ImageAssetKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_id: Option<String>,
}

fn media_kind(value: &str) -> ImageAssetKind {
    match value {
        "custom_emoji" => ImageAssetKind::CustomEmoji,
        "page_cover" => ImageAssetKind::PageCover,
        "profile_photo" => ImageAssetKind::ProfilePhoto,
        "workspace_icon" => ImageAssetKind::WorkspaceIcon,
        "block_image" => ImageAssetKind::BlockImage,
        _ => ImageAssetKind::PageIcon,
    }
}

impl WorkspaceServer {
    /// `POST /api/v2/media`: validate and store one workspace image asset.
    pub(in crate::server) fn handle_v2_media(
        &mut self,
        request: &ApiRequest,
        path: &str,
        query: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        if request.method == Method::Post
            && let Some(rest) = path.strip_prefix("/api/v2/media/blob/")
            && let Some(id) = rest.strip_suffix("/ticket")
        {
            if id.is_empty() || id.contains('/') || id.contains("..") {
                return fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "media not found",
                    request_id,
                    None,
                ));
            }
            let Some(upload) = self.workspace.file_uploads.iter().find(|upload| {
                upload.id == id
                    && upload
                        .content_type
                        .as_deref()
                        .is_some_and(|mime| mime.starts_with("video/"))
            }) else {
                return fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "media not found",
                    request_id,
                    None,
                ));
            };
            if let Some(page_id) = upload.page_id.as_deref()
                && !self.can_read_page(connection, page_id)
            {
                return fail(v2_error(
                    403,
                    CODE_RESTRICTED_RESOURCE,
                    "read access to this page is not allowed",
                    request_id,
                    None,
                ));
            }
            let ticket = self.issue_media_ticket(connection, id);
            return ok(json(
                200,
                Envelope::ok(serde_json::json!({
                    "ticket": ticket,
                    "expires_in": crate::server::MEDIA_TICKET_TTL_SECS,
                    "stream_url": format!("/api/v2/media/blob/{id}"),
                })),
            ));
        }
        if request.method == Method::Get && path == "/api/v2/media/video" {
            let page_id = query_value(query, "page_id");
            let page_opt = (!page_id.is_empty()).then_some(page_id.as_str());
            if let Some(page_id) = page_opt {
                if self.workspace.page(page_id).is_none() {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "page not found",
                        request_id,
                        None,
                    ));
                }
                if !self.can_read_page(connection, page_id) {
                    return fail(v2_error(
                        403,
                        CODE_RESTRICTED_RESOURCE,
                        "read access to this page is not allowed",
                        request_id,
                        None,
                    ));
                }
            }
            let videos: Vec<serde_json::Value> = self
                .workspace
                .file_uploads
                .iter()
                .filter(|upload| {
                    upload
                        .content_type
                        .as_deref()
                        .is_some_and(|mime| mime.starts_with("video/"))
                })
                .filter(|upload| match page_opt {
                    Some(page_id) => upload.page_id.as_deref() == Some(page_id),
                    None => upload
                        .page_id
                        .as_deref()
                        .is_none_or(|page_id| self.can_read_page(connection, page_id)),
                })
                .map(|upload| {
                    serde_json::json!({
                        "id": upload.id,
                        "name": upload.filename.clone().unwrap_or_else(|| upload.id.clone()),
                        "mime": upload.content_type.clone().unwrap_or_default(),
                        "size": upload.content_length.or_else(|| self.upload_content_len(&upload.id)),
                        "stream_url": format!("/api/v2/media/blob/{}", upload.id),
                    })
                })
                .collect();
            return ok(json(200, Envelope::ok(videos)));
        }
        if request.method == Method::Post && path == "/api/v2/media/video" {
            let content = request
                .body_bytes
                .as_deref()
                .or_else(|| request.body.as_deref().map(str::as_bytes));
            let Some(content) = content.filter(|bytes| !bytes.is_empty()) else {
                return fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "video content is required",
                    request_id,
                    None,
                ));
            };
            let page_id = query_value(query, "page_id");
            let page_opt = (!page_id.is_empty()).then_some(page_id.as_str());
            if let Some(page_id) = page_opt {
                if self.workspace.page(page_id).is_none() {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "page not found",
                        request_id,
                        None,
                    ));
                }
                if !self.can_write_page(connection, page_id) {
                    return fail(v2_error(
                        403,
                        CODE_RESTRICTED_RESOURCE,
                        "write access to this page is not allowed",
                        request_id,
                        None,
                    ));
                }
            }
            let validated = match media::validate_video_info(content) {
                Ok(video) => video,
                Err(message) => {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        message,
                        request_id,
                        None,
                    ));
                }
            };
            let size = content.len() as u64;
            let existing_names: Vec<String> = self
                .workspace
                .assets
                .iter()
                .map(|asset| asset.name.clone())
                .chain(
                    self.workspace
                        .file_uploads
                        .iter()
                        .filter_map(|upload| upload.filename.clone()),
                )
                .collect();
            let title = self
                .workspace
                .page(page_opt.unwrap_or(""))
                .map(|page| page.title.clone());
            let page_titles: Vec<String> = if let Some(page_id) = page_opt {
                self.workspace.breadcrumbs(page_id)
            } else {
                Vec::new()
            };
            let date = jiff::Timestamp::now().strftime("%Y%m%d").to_string();
            let name = media::canonical_media_name(
                &self.workspace.name,
                &page_titles,
                validated.extension,
                &date,
                &existing_names,
            );
            let _ = title;
            let id = format!("media-video-{}", uuid::Uuid::new_v4());
            if let Err(error) = self.store_video_content(&id, content) {
                let status = match error.kind() {
                    std::io::ErrorKind::InvalidInput | std::io::ErrorKind::StorageFull => 400,
                    _ => 500,
                };
                return fail(v2_error(
                    status,
                    if status == 400 {
                        CODE_VALIDATION_ERROR
                    } else {
                        super::super::contract::CODE_INTERNAL
                    },
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            let now = crate::model::now_iso();
            let upload = crate::model::FileUpload {
                object: "file_upload".to_string(),
                id: id.clone(),
                created_time: now.clone(),
                last_edited_time: now,
                expiry_time: None,
                status: crate::model::UploadStatus::Uploaded,
                completed: true,
                filename: Some(name.clone()),
                content_type: Some(validated.mime.to_string()),
                content_length: Some(size),
                upload_url: None,
                complete_url: None,
                created_by: Some(connection.member_id.clone()),
                page_id: page_opt.map(str::to_string),
            };
            self.workspace.file_uploads.push(upload.clone());
            let response = serde_json::json!({
                "id": id,
                "name": name,
                "mime": validated.mime,
                "extension": validated.extension,
                "size": size,
                "stream_url": format!("/api/v2/media/blob/{id}"),
                "file_upload": upload,
            });
            self.prepare_mutation_response(201, &response);
            if let Err(error) = self.write(ChangeOp::Create, "__media__") {
                self.workspace.file_uploads.retain(|upload| upload.id != id);
                let _ = self.remove_upload_content(&id);
                return fail(v2_error(
                    500,
                    super::super::contract::CODE_INTERNAL,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            self.notify(super::super::events::DomainEvent::FileUploadCompleted {
                upload_id: id.clone(),
            });
            return ok(json(201, Envelope::ok(response)));
        }
        if request.method == Method::Get
            && let Some(id) = path.strip_prefix("/api/v2/media/")
        {
            if id.is_empty() || id.contains('/') {
                return Ok(None);
            }
            return match self.workspace.assets.iter().find(|asset| asset.id == id) {
                Some(asset) if !self.can_read_asset(connection, asset) => fail(v2_error(
                    403,
                    CODE_RESTRICTED_RESOURCE,
                    "read access to this asset's page is not allowed",
                    request_id,
                    None,
                )),
                Some(asset) => ok(json(200, Envelope::ok(asset.clone()))),
                None => fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "media asset not found",
                    request_id,
                    None,
                )),
            };
        }
        if path != "/api/v2/media" {
            return Ok(None);
        }
        if request.method != Method::Post {
            return Ok(None);
        }
        let content = request
            .body_bytes
            .as_deref()
            .or_else(|| request.body.as_deref().map(str::as_bytes));
        let Some(content) = content.filter(|bytes| !bytes.is_empty()) else {
            return fail(v2_error(
                400,
                CODE_VALIDATION_ERROR,
                "image content is required",
                request_id,
                None,
            ));
        };
        if content.len() > media::MAX_BYTES {
            return fail(v2_error(
                400,
                CODE_VALIDATION_ERROR,
                format!(
                    "The image is too large (max {} MB).",
                    media::MAX_BYTES / (1024 * 1024)
                ),
                request_id,
                None,
            ));
        }
        let page_id = query_value(query, "page_id");
        let page_opt = (!page_id.is_empty()).then_some(page_id.as_str());
        if let Some(page_id) = page_opt {
            if self.workspace.page(page_id).is_none() {
                return fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "page not found",
                    request_id,
                    None,
                ));
            }
            if !self.can_write_page(connection, page_id) {
                return fail(v2_error(
                    403,
                    CODE_RESTRICTED_RESOURCE,
                    "write access to this page is not allowed",
                    request_id,
                    None,
                ));
            }
        }
        let max_dimension = query_value(query, "max_dimension")
            .parse::<u32>()
            .ok()
            .filter(|value| (16..=4096).contains(value))
            .unwrap_or(media::MAX_DIMENSION);
        let validated = match media::validate_bytes(content, max_dimension) {
            Ok(image) => image,
            Err(message) => {
                return fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    message,
                    request_id,
                    None,
                ));
            }
        };
        let existing_assets: u64 = self
            .workspace
            .assets
            .iter()
            .map(|asset| (asset.data.len() * 3 / 4) as u64)
            .sum();
        let remaining = self
            .upload_quota_remaining()
            .saturating_sub(existing_assets);
        if validated.data.len() as u64 > remaining {
            return fail(v2_error(
                400,
                CODE_VALIDATION_ERROR,
                "workspace upload quota exhausted",
                request_id,
                None,
            ));
        }
        let mime = validated.mime;
        let size = validated.data.len();
        let extension = media::extension_for_mime(mime);
        let kind = media_kind(&query_value(query, "kind"));
        let name = media::next_media_name(&self.workspace, page_opt, mime, &[]);
        let asset = media::asset_from_image(name, kind, validated).with_page_id(page_opt);
        let descriptor = MediaDescriptor {
            id: asset.id.clone(),
            name: asset.name.clone(),
            mime: mime.to_string(),
            extension,
            width: asset.width,
            height: asset.height,
            size,
            kind,
            page_id: asset.page_id.clone(),
        };
        self.workspace.assets.push(asset);
        self.prepare_mutation_response(201, &descriptor);
        if let Err(error) = self.write(ChangeOp::Create, "__media__") {
            if let Some(id) = self
                .workspace
                .assets
                .iter()
                .position(|asset| asset.name == descriptor.name)
            {
                self.workspace.assets.remove(id);
            }
            return fail(v2_error(
                500,
                super::super::contract::CODE_INTERNAL,
                error.to_string(),
                request_id,
                None,
            ));
        }
        ok(json(201, Envelope::ok(descriptor)))
    }
}
