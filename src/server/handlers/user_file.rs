//! Users and file-upload use cases (the spec-035 resource family).

use super::super::contract::{
    CODE_INTERNAL, CODE_INVALID_JSON, CODE_NOT_FOUND, CODE_RESTRICTED_RESOURCE,
    CODE_VALIDATION_ERROR,
};
use super::super::error::{HandlerResult, fail, ok};
use super::super::events::DomainEvent;
use super::super::pagination::PageRequest;
use super::super::response::{json, parse_body, v2_error, v2_list_response};
use super::super::{
    ApiRequest, ApiResponse, Capability, Connection, Envelope, Method, WorkspaceServer,
};
use crate::collab::{ChangeOp, Member};
use crate::model::{FileUpload, FileUploadInput, Person, UploadStatus, UserDto, UserType, now_iso};

impl WorkspaceServer {
    pub(in crate::server) fn handle_v2_user_file(
        &mut self,
        request: &ApiRequest,
        path: &str,
        query: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        if path == "/api/v2/users" && request.method == Method::Get {
            let level = user_info_level(connection);
            let mut users: Vec<UserDto> = self
                .collab
                .members
                .iter()
                .map(|member| user_dto(member, level))
                .collect();
            users.push(UserDto::bot(
                connection.id.clone(),
                connection.workspace_id.clone(),
                Some(self.workspace.name.clone()),
            ));
            ok(json(200, Envelope::ok(users)))
        } else if let Some(id) = path.strip_prefix("/api/v2/users/") {
            if request.method != Method::Get || id.is_empty() || id.contains('/') {
                return fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "user not found",
                    request_id,
                    None,
                ));
            }
            if let Some(member) = self.collab.members.iter().find(|member| member.id == id) {
                return ok(json(
                    200,
                    Envelope::ok(user_dto(member, user_info_level(connection))),
                ));
            }
            if id == connection.id {
                return ok(json(
                    200,
                    Envelope::ok(UserDto::bot(
                        connection.id.clone(),
                        connection.workspace_id.clone(),
                        Some(self.workspace.name.clone()),
                    )),
                ));
            }
            fail(v2_error(
                404,
                CODE_NOT_FOUND,
                "user not found",
                request_id,
                None,
            ))
        } else if path == "/api/v2/file_uploads" && request.method == Method::Get {
            let page = match PageRequest::from_query(query) {
                Ok(page) => page,
                Err(error) => {
                    return fail(v2_error(
                        400,
                        error.code(),
                        error.message(),
                        request_id,
                        None,
                    ));
                }
            };
            ok(v2_list_response(
                self.workspace.file_uploads.clone(),
                &page,
                "file_uploads",
                "file_upload",
                request_id,
            ))
        } else if path == "/api/v2/file_uploads" && request.method == Method::Post {
            let input = match parse_body::<FileUploadInput>(request) {
                Ok(input) => input,
                Err(message) => {
                    return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                }
            };
            if let Some(page_id) = input.page_id.as_deref() {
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
            let now_timestamp = jiff::Timestamp::now();
            let active_pending = self
                .workspace
                .file_uploads
                .iter()
                .filter(|upload| {
                    upload.status == UploadStatus::Pending
                        && upload
                            .expiry_time
                            .as_deref()
                            .and_then(|value| value.parse::<jiff::Timestamp>().ok())
                            .is_none_or(|expiry| expiry >= now_timestamp)
                })
                .count();
            if active_pending >= crate::server::MAX_PENDING_UPLOADS {
                return fail(v2_error(
                    429,
                    crate::server::contract::CODE_RATE_LIMITED,
                    "too many pending uploads; complete or expire them first",
                    request_id,
                    Some(serde_json::json!({ "retry_after": "60" })),
                ));
            }
            // Expired-upload maintenance is part of this single workspace
            // commit, never a separate write that could record the request's
            // outcome before the new upload exists (spec 0742).
            self.prune_uploads();
            let now = now_iso();
            let id = format!("upload-{}", uuid::Uuid::new_v4());
            let upload = FileUpload {
                object: "file_upload".to_string(),
                id: id.clone(),
                created_time: now.clone(),
                last_edited_time: now,
                expiry_time: Some(crate::model::format_timestamp_rfc3339(
                    jiff::Timestamp::now() + jiff::SignedDuration::from_hours(1),
                )),
                status: UploadStatus::Pending,
                completed: false,
                filename: input.filename,
                content_type: input.content_type,
                content_length: input.content_length,
                upload_url: Some(format!("local://file_uploads/{id}/send")),
                complete_url: None,
                created_by: Some(connection.member_id.clone()),
                page_id: input.page_id,
            };
            self.workspace.file_uploads.push(upload.clone());
            self.prepare_mutation_response(201, &upload);
            if let Err(error) = self.write(ChangeOp::Create, "__file_upload__") {
                return fail(v2_error(
                    500,
                    CODE_INTERNAL,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            self.notify(DomainEvent::FileUploadCreated {
                upload_id: upload.id.clone(),
            });
            ok(json(201, Envelope::ok(upload)))
        } else if let Some(rest) = path.strip_prefix("/api/v2/file_uploads/") {
            if let Some(id) = rest.strip_suffix("/send") {
                if request.method != Method::Post {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "unknown route",
                        request_id,
                        None,
                    ));
                }
                let content = request
                    .body_bytes
                    .as_deref()
                    .or_else(|| request.body.as_deref().map(str::as_bytes));
                let Some(content) = content else {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        "file content is required",
                        request_id,
                        None,
                    ));
                };
                let Some(existing) = self
                    .workspace
                    .file_uploads
                    .iter()
                    .find(|upload| upload.id == id)
                    .cloned()
                else {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "file upload not found",
                        request_id,
                        None,
                    ));
                };
                if !upload_writable(self, connection, &existing) {
                    return fail(v2_error(
                        403,
                        CODE_RESTRICTED_RESOURCE,
                        "this file upload belongs to another member",
                        request_id,
                        None,
                    ));
                }
                if existing.status != UploadStatus::Pending {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        "file upload is not pending",
                        request_id,
                        None,
                    ));
                }
                if let Some(declared) = existing.content_length
                    && declared != content.len() as u64
                {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        "file content length does not match the declared length",
                        request_id,
                        None,
                    ));
                }
                let length = match self.store_upload_content(&existing.id, content) {
                    Ok(length) => length,
                    Err(error) => {
                        let status = match error.kind() {
                            std::io::ErrorKind::InvalidInput | std::io::ErrorKind::StorageFull => {
                                400
                            }
                            _ => 500,
                        };
                        return fail(v2_error(
                            status,
                            if status == 400 {
                                CODE_VALIDATION_ERROR
                            } else {
                                CODE_INTERNAL
                            },
                            error.to_string(),
                            request_id,
                            None,
                        ));
                    }
                };
                let dto = {
                    let Some(upload) = self
                        .workspace
                        .file_uploads
                        .iter_mut()
                        .find(|upload| upload.id == id)
                    else {
                        return fail(v2_error(
                            404,
                            CODE_NOT_FOUND,
                            "file upload not found",
                            request_id,
                            None,
                        ));
                    };
                    upload.status = UploadStatus::Uploaded;
                    upload.completed = false;
                    upload.content_length = Some(length);
                    upload.upload_url = None;
                    upload.expiry_time = None;
                    upload.last_edited_time = now_iso();
                    upload.clone()
                };
                self.prepare_mutation_response(200, &dto);
                if let Err(error) = self.write(ChangeOp::Update, "__file_upload__") {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
                self.notify(DomainEvent::FileUploadCompleted {
                    upload_id: dto.id.clone(),
                });
                return ok(json(200, Envelope::ok(dto)));
            }
            if let Some(id) = rest.strip_suffix("/complete") {
                if request.method != Method::Post {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "unknown route",
                        request_id,
                        None,
                    ));
                }
                let Some(existing) = self
                    .workspace
                    .file_uploads
                    .iter()
                    .find(|upload| upload.id == id)
                    .cloned()
                else {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "file upload not found",
                        request_id,
                        None,
                    ));
                };
                if !upload_writable(self, connection, &existing) {
                    return fail(v2_error(
                        403,
                        CODE_RESTRICTED_RESOURCE,
                        "this file upload belongs to another member",
                        request_id,
                        None,
                    ));
                }
                if existing.status != UploadStatus::Uploaded {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        "file content has not been uploaded",
                        request_id,
                        None,
                    ));
                }
                if existing.completed {
                    self.prepare_mutation_response(200, &existing);
                    return ok(json(200, Envelope::ok(existing)));
                }
                let Some(stored) = self.upload_content_len(&existing.id) else {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        "file content has not been uploaded",
                        request_id,
                        None,
                    ));
                };
                if existing.content_length != Some(stored) {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        "stored file content does not match the upload record",
                        request_id,
                        None,
                    ));
                }
                let dto = {
                    let Some(upload) = self
                        .workspace
                        .file_uploads
                        .iter_mut()
                        .find(|upload| upload.id == id)
                    else {
                        return fail(v2_error(
                            404,
                            CODE_NOT_FOUND,
                            "file upload not found",
                            request_id,
                            None,
                        ));
                    };
                    upload.status = UploadStatus::Uploaded;
                    upload.completed = true;
                    upload.upload_url = None;
                    upload.complete_url = None;
                    upload.expiry_time = None;
                    upload.last_edited_time = now_iso();
                    upload.clone()
                };
                self.prepare_mutation_response(200, &dto);
                if let Err(error) = self.write(ChangeOp::Update, "__file_upload__") {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
                self.notify(DomainEvent::FileUploadCompleted {
                    upload_id: dto.id.clone(),
                });
                return ok(json(200, Envelope::ok(dto)));
            }
            if request.method == Method::Get && !rest.is_empty() && !rest.contains('/') {
                return match self
                    .workspace
                    .file_uploads
                    .iter()
                    .find(|upload| upload.id == rest)
                {
                    Some(upload) => ok(json(200, Envelope::ok(upload.clone()))),
                    None => fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "file upload not found",
                        request_id,
                        None,
                    )),
                };
            }
            Ok(None)
        } else {
            Ok(None)
        }
    }
}
fn user_info_level(connection: &Connection) -> u8 {
    if connection.has(Capability::UserInfoWithEmail) {
        2
    } else if connection.has(Capability::UserInfoWithoutEmail) {
        1
    } else {
        0
    }
}

fn user_dto(member: &Member, level: u8) -> UserDto {
    if level == 0 {
        return UserDto {
            object: "user".to_string(),
            id: member.id.clone(),
            r#type: None,
            name: None,
            avatar_url: None,
            person: None,
            bot: None,
        };
    }
    UserDto {
        object: "user".to_string(),
        id: member.id.clone(),
        r#type: Some(UserType::Person),
        name: Some(member.name.clone()),
        avatar_url: None,
        person: Some(Person {
            email: (level >= 2).then(|| member.email.clone()),
            email_verified: level >= 2,
        }),
        bot: None,
    }
}

/// Whether this connection may mutate an upload record (spec-138).
///
/// The creator keeps control of its upload; the owner may always manage it.
/// Uploads created before ownership existed (no `created_by`) keep the legacy
/// behavior so stored workspaces stay usable.
fn upload_writable(server: &WorkspaceServer, connection: &Connection, upload: &FileUpload) -> bool {
    let creator = upload.created_by.as_deref();
    let is_creator = creator.is_none_or(|id| id == connection.member_id);
    let page_allowed = upload
        .page_id
        .as_deref()
        .is_none_or(|page_id| server.can_write_page(connection, page_id));
    (server.is_owner(connection) || is_creator) && page_allowed
}
