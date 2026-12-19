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
        if request.method == Method::Get
            && let Some(id) = path.strip_prefix("/api/v2/media/")
        {
            if id.is_empty() || id.contains('/') {
                return Ok(None);
            }
            return match self.workspace.assets.iter().find(|asset| asset.id == id) {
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
        let asset = media::asset_from_image(name, kind, validated);
        let descriptor = MediaDescriptor {
            id: asset.id.clone(),
            name: asset.name.clone(),
            mime: mime.to_string(),
            extension,
            width: asset.width,
            height: asset.height,
            size,
            kind,
        };
        self.workspace.assets.push(asset);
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
