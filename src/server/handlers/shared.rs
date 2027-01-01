//! v2 adapters for the page, workspace and sharing use cases.

use super::super::authorization::ResourceAccess;
use super::super::error::{HandlerError, HandlerResult, body, ok};
use super::super::response::{json, query_value};
use super::super::usecases::{
    self, UseCaseError, create_page, delete_page, duplicate_page, get_page, invite_member,
    issue_invite, reorder_pages, replace_workspace, restore_page, set_share, trash_page,
};
use super::super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use super::encrypted_pages::write_encrypted_page;
use super::mls::{group_readable, shared_page};
use crate::collab::MemberDraft;
use crate::e2ee::catalog::{EncryptedCatalogDelta, EncryptedCatalogSnapshot};
use crate::model::{
    E2eeModeInput, EncryptedE2eePage, EncryptedE2eePageInput, EncryptedRecoveryInput, Page,
    PageDraft, Workspace, WorkspaceContentMode, recovery_record,
};

impl WorkspaceServer {
    /// v2 shared routes that are not cursor-paginated lists.
    pub(in crate::server) fn handle_v2_shared(
        &mut self,
        request: &ApiRequest,
        path: &str,
        query: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        if path.starts_with("/api/v2/e2ee/mls/") {
            return self.handle_mls_request(request, path, connection);
        }
        match (request.method, path) {
            (Method::Get, "/api/v2/e2ee/catalog/snapshot") => {
                require_e2ee_workspace(self)?;
                let workspace = self.workspace.settings.id.clone();
                let pages = self
                    .collab
                    .e2ee_pages
                    .values()
                    .filter(|page| {
                        !self.collab.mls_pages.contains_key(&page.page_id)
                            && self.can_read_page(connection, &page.page_id)
                    })
                    .cloned()
                    .collect();
                let shared_pages = self
                    .collab
                    .mls_pages
                    .iter()
                    .filter_map(|(page_id, group)| {
                        group_readable(&self.collab, &workspace, group, &connection.member_id)
                            .then(|| shared_page(&self.collab, page_id))
                            .flatten()
                    })
                    .collect();
                let mls_packages = self
                    .collab
                    .mls_packages
                    .values()
                    .filter(|package| {
                        self.collab.e2ee_devices.iter().any(|record| {
                            record.workspace_id == workspace
                                && record.device_id == package.device_id
                                && record.is_trusted()
                                && self
                                    .collab
                                    .members
                                    .iter()
                                    .any(|member| member.id == record.member_id)
                        })
                    })
                    .cloned()
                    .collect();
                let snapshot = EncryptedCatalogSnapshot {
                    cursor: self.collab.encrypted_catalog_seq,
                    pages,
                    shared_pages,
                    members: self.collab.members.clone(),
                    devices: self.collab.e2ee_devices.clone(),
                    mls_packages,
                };
                ok(json(200, Envelope::ok(snapshot)))
            }
            (Method::Get, "/api/v2/e2ee/catalog") => {
                require_e2ee_workspace(self)?;
                let since_value = query_value(query, "since");
                let since = if since_value.is_empty() {
                    0
                } else {
                    since_value.parse::<u64>().map_err(|_| {
                        HandlerError::validation("since must be a non-negative integer")
                    })?
                };
                let workspace = self.workspace.settings.id.clone();
                let (cursor, reset_required, ids) = self.collab.encrypted_catalog_since(since);
                let mut delta = EncryptedCatalogDelta {
                    cursor,
                    reset_required,
                    changed_pages: Vec::new(),
                    mls_pages: Vec::new(),
                    removed_pages: Vec::new(),
                };
                if !reset_required {
                    for page_id in ids {
                        if let Some(group) = self.collab.mls_pages.get(&page_id) {
                            if group_readable(
                                &self.collab,
                                &workspace,
                                group,
                                &connection.member_id,
                            ) {
                                if let Some(shared) = shared_page(&self.collab, &page_id) {
                                    delta.mls_pages.push(shared);
                                }
                            } else {
                                delta.removed_pages.push(page_id);
                            }
                        } else if let Some(page) = self.collab.e2ee_pages.get(&page_id) {
                            if self.can_read_page(connection, &page_id) {
                                delta.changed_pages.push(page.clone());
                            } else {
                                delta.removed_pages.push(page_id);
                            }
                        } else {
                            delta.removed_pages.push(page_id);
                        }
                    }
                }
                ok(json(200, Envelope::ok(delta)))
            }
            (_, _)
                if path.starts_with("/api/v2/e2ee/devices")
                    || path.starts_with("/api/v2/e2ee/verifications") =>
            {
                self.handle_device_request(request, path, connection)
            }
            (Method::Get, "/api/v2/e2ee/recovery") => {
                let Some(record) = self.collab.e2ee_recovery.clone() else {
                    return Err(HandlerError::not_found(
                        "encrypted recovery record is not configured",
                    ));
                };
                ok(json(200, Envelope::ok(record)))
            }
            (Method::Put, "/api/v2/e2ee/recovery") => {
                let input: EncryptedRecoveryInput = body(request)?;
                input
                    .envelope
                    .validate_structure()
                    .map_err(|error| HandlerError::validation(error.to_string()))?;
                let record = recovery_record(input.envelope, &connection.member_id);
                let mut candidate = self.collab.clone();
                candidate.e2ee_recovery = Some(record.clone());
                let event = self.access_changed_event("encrypted recovery record updated");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(200, Envelope::ok(record)))
            }
            (Method::Delete, "/api/v2/e2ee/recovery") => {
                if self.collab.e2ee_recovery.is_none() {
                    return Err(HandlerError::not_found(
                        "encrypted recovery record is not configured",
                    ));
                }
                let mut candidate = self.collab.clone();
                candidate.e2ee_recovery = None;
                let event = self.access_changed_event("encrypted recovery record removed");
                self.commit_collab_candidate(candidate, event)
                    .map_err(|error| HandlerError::internal(error.to_string()))?;
                ok(json(200, Envelope::ok("deleted".to_string())))
            }
            (Method::Get, "/api/v2/e2ee/mode") => ok(json(
                200,
                Envelope::ok(serde_json::json!({
                    "mode": self.workspace.settings.content_mode.as_str()
                })),
            )),
            (Method::Put, "/api/v2/e2ee/mode") => {
                let input: E2eeModeInput = body(request)?;
                if input.mode == self.workspace.settings.content_mode {
                    return ok(json(
                        200,
                        Envelope::ok(serde_json::json!({
                            "mode": input.mode.as_str()
                        })),
                    ));
                }
                match input.mode {
                    WorkspaceContentMode::E2ee => {
                        if !self.workspace.pages.is_empty()
                            || !self.collab.versions.is_empty()
                            || !self.collab.e2ee_pages.is_empty()
                            || !self.workspace.comments.is_empty()
                            || !self.workspace.file_uploads.is_empty()
                            || !self.workspace.databases.is_empty()
                            || !self.workspace.assets.is_empty()
                        {
                            return Err(HandlerError::validation(
                                "workspace content must be empty before enabling E2EE mode",
                            ));
                        }
                    }
                    WorkspaceContentMode::Conventional => {
                        if !self.collab.e2ee_pages.is_empty() {
                            return Err(HandlerError::validation(
                                "delete encrypted pages before switching to conventional mode",
                            ));
                        }
                    }
                }
                let previous = self.workspace.settings.content_mode;
                let previous_version = self.workspace.version;
                let previous_digest = self.workspace.revision_digest.clone();
                self.workspace.settings.content_mode = input.mode;
                self.workspace.bump_version();
                if let Err(error) = self.write(crate::collab::ChangeOp::Update, "__e2ee_mode__") {
                    self.workspace.settings.content_mode = previous;
                    self.workspace.version = previous_version;
                    self.workspace.revision_digest = previous_digest;
                    return Err(HandlerError::internal(error.to_string()));
                }
                ok(json(
                    200,
                    Envelope::ok(serde_json::json!({
                        "mode": input.mode.as_str()
                    })),
                ))
            }
            (Method::Get, "/api/v2/e2ee/pages") => {
                require_e2ee_workspace(self)?;
                let pages: Vec<EncryptedE2eePage> = self
                    .collab
                    .e2ee_pages
                    .values()
                    .filter(|page| {
                        !self.collab.mls_pages.contains_key(&page.page_id)
                            && self.can_read_page(connection, &page.page_id)
                    })
                    .cloned()
                    .collect();
                ok(json(200, Envelope::ok(pages)))
            }
            (method, _) if path.starts_with("/api/v2/e2ee/pages/") => {
                let page_id = path.trim_start_matches("/api/v2/e2ee/pages/");
                if page_id.is_empty() || page_id.contains('/') {
                    return Ok(None);
                }
                require_e2ee_workspace(self)?;
                if self.collab.mls_pages.contains_key(page_id) {
                    return Err(HandlerError::new(
                        409,
                        crate::server::contract::CODE_CONFLICT,
                        "page uses MLS snapshots",
                    ));
                }
                match method {
                    Method::Get => {
                        if !self.can_read_page(connection, page_id) {
                            return Err(HandlerError::restricted(
                                "read access to this encrypted page is not allowed",
                                page_id,
                                "read",
                            ));
                        }
                        let Some(page) = self.collab.e2ee_pages.get(page_id).cloned() else {
                            return Err(HandlerError::not_found("encrypted page not found"));
                        };
                        ok(json(200, Envelope::ok(page)))
                    }
                    Method::Put => {
                        if !self.can_write_page(connection, page_id) {
                            return Err(HandlerError::restricted(
                                "write access to this encrypted page is not allowed",
                                page_id,
                                "write",
                            ));
                        }
                        let input: EncryptedE2eePageInput = body(request)?;
                        let current_revision = self
                            .collab
                            .e2ee_pages
                            .get(page_id)
                            .map(|page| page.revision)
                            .unwrap_or(0);
                        let expected_revision = input.expected_revision.unwrap_or(current_revision);
                        let mut candidate = self.collab.clone();
                        let record = write_encrypted_page(
                            &mut candidate,
                            connection,
                            page_id,
                            expected_revision,
                            &input.blob,
                        )?;
                        let event = self.access_changed_event("encrypted page updated");
                        self.commit_collab_candidate(candidate, event)
                            .map_err(|error| HandlerError::internal(error.to_string()))?;
                        self.notify(super::super::events::DomainEvent::PageContentUpdated {
                            page_id: page_id.to_string(),
                        });
                        ok(json(200, Envelope::ok(record)))
                    }
                    Method::Delete => {
                        if !self.can_write_page(connection, page_id) {
                            return Err(HandlerError::restricted(
                                "write access to this encrypted page is not allowed",
                                page_id,
                                "write",
                            ));
                        }
                        if !self.collab.e2ee_pages.contains_key(page_id) {
                            return Err(HandlerError::not_found("encrypted page not found"));
                        }
                        let mut candidate = self.collab.clone();
                        candidate.e2ee_pages.remove(page_id);
                        let event = self.access_changed_event("encrypted page deleted");
                        self.commit_collab_candidate(candidate, event)
                            .map_err(|error| HandlerError::internal(error.to_string()))?;
                        ok(json(200, Envelope::ok("deleted".to_string())))
                    }
                    _ => Ok(None),
                }
            }
            (Method::Get, "/api/v2/workspace") => Ok(Some(json(
                200,
                Envelope::ok(self.project_workspace(connection)),
            ))),
            (Method::Get, "/api/v2/workspace/confirmation") => {
                let since = query
                    .split('&')
                    .find_map(|pair| pair.strip_prefix("since="))
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(0);
                let projected = self.project_workspace(connection);
                let batch = self.collab.changes_since(since);
                let cursor = batch.cursor;
                let mut reset_required = batch.reset_required || since > cursor;
                let mut changed_ids = Vec::new();
                for change in &batch.changes {
                    if change.page_id.starts_with("__")
                        || matches!(change.op, crate::collab::ChangeOp::Delete)
                    {
                        reset_required = true;
                    } else if !changed_ids.contains(&change.page_id) {
                        changed_ids.push(change.page_id.clone());
                    }
                }
                let mut pages = Vec::new();
                if !reset_required {
                    for id in &changed_ids {
                        let Some(page) = projected.page(id) else {
                            reset_required = true;
                            break;
                        };
                        pages.push(page.clone());
                    }
                }
                if reset_required {
                    pages.clear();
                }
                let page_order = if reset_required {
                    Vec::new()
                } else {
                    projected.pages.iter().map(|page| page.id.clone()).collect()
                };
                let mut metadata = projected;
                metadata.replace_pages(Vec::new());
                ok(json(
                    200,
                    Envelope::ok(crate::model::WorkspaceConfirmation {
                        workspace_version: self.workspace.version,
                        revision_digest: self.workspace.revision_digest.clone(),
                        collaboration_cursor: cursor,
                        reset_required,
                        metadata,
                        page_order,
                        pages,
                        removed_pages: Vec::new(),
                    }),
                ))
            }
            (Method::Post, "/api/v2/realtime/ticket") => {
                let ticket = self.issue_realtime_ticket(connection);
                ok(json(
                    200,
                    Envelope::ok(serde_json::json!({
                        "ticket": ticket,
                        "expires_in": crate::server::REALTIME_TICKET_TTL_SECS,
                    })),
                ))
            }
            (Method::Put, "/api/v2/workspace") => {
                let workspace: Workspace = body(request)?;
                match replace_workspace(self, workspace) {
                    Ok(workspace) => ok(json(200, Envelope::ok(workspace))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Post, "/api/v2/pages") => {
                let draft: PageDraft = body(request)?;
                if let Some(parent) = draft.parent.as_deref()
                    && !self.can_access_resource(connection, Some(parent), ResourceAccess::Write)
                {
                    return Err(HandlerError::restricted(
                        "write access to the parent page is not allowed",
                        parent,
                        "write",
                    ));
                }
                match create_page(self, draft) {
                    Ok(page) => ok(json(201, Envelope::ok(page))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Get, "/api/v2/export") => {
                Ok(Some(json(200, Envelope::ok(usecases::export(self)))))
            }
            (Method::Get, "/api/v2/realtime") => {
                Ok(Some(json(200, Envelope::ok(usecases::realtime_contract()))))
            }
            (Method::Post, "/api/v2/members") => {
                let draft: MemberDraft = body(request)?;
                match invite_member(self, draft) {
                    Ok(member) => ok(json(201, Envelope::ok(member))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Post, "/api/v2/members/invitations") => {
                let invitation = self.invite_to_workspace(connection, body(request)?)?;
                ok(json(201, Envelope::ok(invitation)))
            }
            (method @ (Method::Patch | Method::Delete), _)
                if path.starts_with("/api/v2/members/") =>
            {
                let id = path.trim_start_matches("/api/v2/members/");
                if id.is_empty() || id.contains('/') {
                    return Ok(None);
                }
                if method == Method::Delete {
                    self.remove_workspace_guest(connection, id)?;
                    return ok(json(200, Envelope::ok("removed")));
                }
                #[derive(serde::Deserialize)]
                struct RoleUpdate {
                    role: crate::collab::Role,
                }
                let input: RoleUpdate = body(request)?;
                let member = self.update_workspace_role(connection, id, input.role)?;
                ok(json(200, Envelope::ok(member)))
            }
            (Method::Post, _) if path.starts_with("/api/v2/members/") => {
                let Some(member_id) = path
                    .strip_prefix("/api/v2/members/")
                    .and_then(|rest| rest.strip_suffix("/invite"))
                else {
                    return Ok(None);
                };
                if member_id.is_empty() || member_id.contains('/') {
                    return Ok(None);
                }
                match issue_invite(self, member_id) {
                    Ok((token, expires_at)) => ok(json(
                        201,
                        Envelope::ok(serde_json::json!({
                            "member_id": member_id,
                            "token": token,
                            "expires_at": expires_at,
                        })),
                    )),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Post, "/api/v2/pages/reorder") => {
                #[derive(serde::Deserialize)]
                struct ReorderPagesInput {
                    ids: Vec<String>,
                }
                let input: ReorderPagesInput = body(request)?;
                match reorder_pages(self, input.ids) {
                    Ok(ids) => ok(json(200, Envelope::ok(ids))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Post, _)
                if path.starts_with("/api/v2/pages/")
                    && (path.ends_with("/duplicate")
                        || path.ends_with("/trash")
                        || path.ends_with("/restore")) =>
            {
                let action = if path.ends_with("/duplicate") {
                    "duplicate"
                } else if path.ends_with("/trash") {
                    "trash"
                } else {
                    "restore"
                };
                let suffix = format!("/{action}");
                let Some(id) = path
                    .strip_prefix("/api/v2/pages/")
                    .and_then(|rest| rest.strip_suffix(&suffix))
                else {
                    return Ok(None);
                };
                if id.is_empty() || id.contains('/') {
                    return Ok(None);
                }
                if !self.can_access_resource(connection, Some(id), ResourceAccess::Write) {
                    return Err(HandlerError::restricted(
                        "write access to this page is not allowed",
                        id,
                        "write",
                    ));
                }
                match action {
                    "duplicate" => match duplicate_page(self, id) {
                        Ok(page) => ok(json(201, Envelope::ok(page))),
                        Err(error) => Err(use_case_error(error)),
                    },
                    "trash" => match trash_page(self, id) {
                        Ok(ids) => ok(json(200, Envelope::ok(ids))),
                        Err(error) => Err(use_case_error(error)),
                    },
                    _ => match restore_page(self, id) {
                        Ok(ids) => ok(json(200, Envelope::ok(ids))),
                        Err(error) => Err(use_case_error(error)),
                    },
                }
            }
            (Method::Post, _) if path.starts_with("/api/v2/pages/") && path.ends_with("/move") => {
                let Some(id) = path
                    .strip_prefix("/api/v2/pages/")
                    .and_then(|rest| rest.strip_suffix("/move"))
                else {
                    return Ok(None);
                };
                if id.is_empty() || id.contains('/') {
                    return Ok(None);
                }
                if !self.can_access_resource(connection, Some(id), ResourceAccess::Write) {
                    return Err(HandlerError::restricted(
                        "write access to this page is not allowed",
                        id,
                        "write",
                    ));
                }
                #[derive(serde::Deserialize)]
                struct MovePageInput {
                    parent: Option<String>,
                }
                let input: MovePageInput = body(request)?;
                if let Some(parent) = input.parent.as_deref()
                    && !self.can_access_resource(connection, Some(parent), ResourceAccess::Write)
                {
                    return Err(HandlerError::restricted(
                        "write access to the destination page is not allowed",
                        parent,
                        "write",
                    ));
                }
                match usecases::move_page(self, id, input.parent.as_deref()) {
                    Ok(page) => ok(json(200, Envelope::ok(page))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            (Method::Put, "/api/v2/shares") => {
                let share: crate::collab::Share = body(request)?;
                match set_share(self, share) {
                    Ok(share) => ok(json(200, Envelope::ok(share))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            _ => self.handle_v2_page(request, path, request_id),
        }
    }

    /// `/api/v2/pages/{id}` and its versions; list routes stay in `lists.rs`.
    fn handle_v2_page(
        &mut self,
        request: &ApiRequest,
        path: &str,
        _request_id: &str,
    ) -> HandlerResult<Option<ApiResponse>> {
        let Some(rest) = path.strip_prefix("/api/v2/pages/") else {
            return Ok(None);
        };
        if rest.is_empty() || rest.contains('/') {
            return Ok(None);
        }
        match request.method {
            Method::Get => match get_page(self, rest) {
                Ok(page) => ok(json(200, Envelope::ok(page))),
                Err(error) => Err(use_case_error(error)),
            },
            Method::Patch => {
                let page: Page = body(request)?;
                match usecases::update_page(self, rest, page) {
                    Ok(page) => ok(json(200, Envelope::ok(page))),
                    Err(error) => Err(use_case_error(error)),
                }
            }
            Method::Delete => match delete_page(self, rest) {
                Ok(removed) => ok(json(200, Envelope::ok(removed))),
                Err(error) => Err(use_case_error(error)),
            },
            _ => Ok(None),
        }
    }
}

/// Map one application error to the typed handler error.
fn use_case_error(error: UseCaseError) -> HandlerError {
    match error {
        UseCaseError::Invalid(message) => HandlerError::validation(message),
        UseCaseError::NotFound(message) => HandlerError::not_found(message),
        UseCaseError::Storage(message) => HandlerError::internal(message),
    }
}

fn require_e2ee_workspace(server: &WorkspaceServer) -> Result<(), HandlerError> {
    if server.workspace.settings.content_mode != WorkspaceContentMode::E2ee {
        return Err(HandlerError::validation("workspace is not in E2EE mode"));
    }
    Ok(())
}
