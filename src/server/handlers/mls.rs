//! Atomic MLS delivery, page ciphertext and permission transitions.

use std::collections::{BTreeMap, BTreeSet};

use super::super::error::{HandlerError, HandlerResult, body, ok};
use super::super::response::json;
use super::super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use crate::collab::{Access, CollabState};
use crate::e2ee::sharing::{
    MlsAction, MlsChange, MlsGroupState, MlsMutationResult, MlsPackage, MlsRequest, MlsSaveReceipt,
    MlsSharedPage, MlsTransition,
};
use crate::model::{
    DeviceRecord, EncryptedBlob, EncryptedE2eePage, WorkspaceContentMode, now_iso,
    validate_mls_commit, validate_mls_key_package, validate_mls_welcome,
};

const MAX_TRANSITION_CHANGES: usize = 64;
const MAX_SAVE_RECEIPTS: usize = 64;

impl WorkspaceServer {
    pub(super) fn handle_mls_request(
        &mut self,
        request: &ApiRequest,
        path: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        if self.workspace.settings.content_mode != WorkspaceContentMode::E2ee {
            return Err(HandlerError::validation(
                "MLS requires an encrypted workspace",
            ));
        }
        let workspace = &self.workspace.settings.id;
        match (request.method, path) {
            (Method::Get, "/api/v2/e2ee/mls/pages") => {
                let pages: Vec<_> = self
                    .collab
                    .mls_pages
                    .iter()
                    .filter_map(|(page, group)| {
                        group_readable(&self.collab, workspace, group, &connection.member_id)
                            .then(|| shared_page(&self.collab, page))
                            .flatten()
                    })
                    .collect();
                ok(json(200, Envelope::ok(pages)))
            }
            (Method::Get, "/api/v2/e2ee/mls/key-packages") => {
                let packages: Vec<_> = self
                    .collab
                    .mls_packages
                    .values()
                    .filter(|package| {
                        active_device(&self.collab, workspace, &package.device_id).is_some()
                    })
                    .collect();
                ok(json(200, Envelope::ok(packages)))
            }
            (Method::Post, "/api/v2/e2ee/mls/mutations") => {
                let request: MlsRequest = body(request)?;
                let device = active_device(&self.collab, workspace, &request.device_id)
                    .filter(|device| device.member_id == connection.member_id)
                    .ok_or_else(|| restricted("trusted device", &request.device_id))?;
                request
                    .verify(device)
                    .map_err(|_| restricted("device signature", &request.device_id))?;
                let shared = self.apply_mls_request(connection, &request)?;
                ok(json(200, Envelope::ok(MlsMutationResult { page: shared })))
            }
            _ => Ok(None),
        }
    }

    fn apply_mls_request(
        &mut self,
        connection: &Connection,
        request: &MlsRequest,
    ) -> HandlerResult<Option<MlsSharedPage>> {
        let workspace = &self.workspace.settings.id;
        let mut candidate = self.collab.clone();
        let page = match &request.action {
            MlsAction::PublishPackage { package } => {
                publish_package(&mut candidate, workspace, &request.device_id, package)?;
                None
            }
            MlsAction::Advance {
                page_id,
                expected_revision,
                expected_epoch,
                grants,
                changes,
                blob,
            } => {
                let previous = self.collab.mls_pages.get(page_id);
                if let Some(group) = previous {
                    require_group_access(group, connection, request, page_id, Access::Full)?;
                    if group.transitions.iter().any(|step| {
                        step.request_id == request.id && step.signature == request.signature
                    }) {
                        return Ok(shared_page(&self.collab, page_id));
                    }
                } else if !self.is_owner(connection) {
                    return Err(restricted("initialize group", page_id));
                }
                if previous.map(|group| group.epoch) != *expected_epoch {
                    return Err(conflict("MLS group epoch changed"));
                }
                validate_page_id(page_id)?;
                if previous.is_none() && has_legacy_page_objects(&self.collab, page_id) {
                    return Err(conflict(
                        "page has legacy encrypted attachments or sync history",
                    ));
                }
                let mut group = previous.cloned().unwrap_or_else(|| MlsGroupState {
                    epoch: 0,
                    grants: BTreeMap::new(),
                    devices: BTreeSet::from([request.device_id.clone()]),
                    transitions: Vec::new(),
                    save_receipts: Vec::new(),
                });
                let start_epoch = group.epoch;
                apply_changes(
                    &mut candidate,
                    workspace,
                    page_id,
                    &request.device_id,
                    &mut group,
                    changes,
                )?;
                group.grants.clone_from(grants);
                require_group_access(&group, connection, request, page_id, Access::Full)?;
                validate_roster(&candidate, workspace, &group)?;
                write_page(
                    &mut candidate,
                    connection,
                    page_id,
                    *expected_revision,
                    blob,
                )?;
                group.transitions.push(MlsTransition {
                    request_id: request.id,
                    signature: request.signature.clone(),
                    start_epoch,
                    changes: changes.clone(),
                });
                candidate.mls_pages.insert(page_id.clone(), group);
                Some(page_id)
            }
            MlsAction::Save {
                page_id,
                expected_revision,
                epoch,
                blob,
            } => {
                let mut group = self
                    .collab
                    .mls_pages
                    .get(page_id)
                    .cloned()
                    .ok_or_else(|| HandlerError::not_found("MLS page not found"))?;
                require_group_access(&group, connection, request, page_id, Access::Edit)?;
                if let Some(receipt) = group
                    .save_receipts
                    .iter()
                    .find(|receipt| receipt.request_id == request.id)
                {
                    if receipt.signature == request.signature {
                        return Ok(shared_page(&self.collab, page_id));
                    }
                    return Err(conflict("MLS mutation id was reused with another request"));
                }
                if *epoch != group.epoch {
                    return Err(conflict("MLS group epoch changed"));
                }
                validate_roster(&candidate, workspace, &group)?;
                write_page(
                    &mut candidate,
                    connection,
                    page_id,
                    *expected_revision,
                    blob,
                )?;
                let revision = candidate
                    .e2ee_pages
                    .get(page_id)
                    .map(|page| page.revision)
                    .unwrap_or_default();
                group.save_receipts.push(MlsSaveReceipt {
                    request_id: request.id,
                    signature: request.signature.clone(),
                    expected_revision: *expected_revision,
                    epoch: *epoch,
                    revision,
                });
                if group.save_receipts.len() > MAX_SAVE_RECEIPTS {
                    let excess = group.save_receipts.len() - MAX_SAVE_RECEIPTS;
                    group.save_receipts.drain(..excess);
                }
                candidate.mls_pages.insert(page_id.clone(), group);
                Some(page_id)
            }
        };
        let response = page.and_then(|page| shared_page(&candidate, page));
        let event = self.access_changed_event("encrypted MLS state changed");
        self.commit_collab_candidate(candidate, event)
            .map_err(|error| HandlerError::internal(error.to_string()))?;
        Ok(response)
    }
}

fn validate_page_id(page: &str) -> HandlerResult<()> {
    if page.len() > 128 || page.is_empty() || page.contains(['/', '\0']) || page == "*" {
        return Err(HandlerError::validation("invalid MLS page identifier"));
    }
    Ok(())
}

fn active_device<'a>(
    state: &'a CollabState,
    workspace: &str,
    device: &str,
) -> Option<&'a DeviceRecord> {
    state.e2ee_devices.iter().find(|record| {
        record.workspace_id == workspace
            && record.device_id == device
            && record.is_trusted()
            && state
                .members
                .iter()
                .any(|member| member.id == record.member_id)
    })
}

fn group_readable(
    state: &CollabState,
    workspace: &str,
    group: &MlsGroupState,
    member: &str,
) -> bool {
    group.grants.contains_key(member)
        && group.devices.iter().any(|id| {
            active_device(state, workspace, id).is_some_and(|record| record.member_id == member)
        })
}

fn require_group_access(
    group: &MlsGroupState,
    connection: &Connection,
    request: &MlsRequest,
    page_id: &str,
    access: Access,
) -> HandlerResult<()> {
    let grant = group
        .grants
        .get(&connection.member_id)
        .copied()
        .unwrap_or(Access::None);
    if !group.devices.contains(&request.device_id)
        || (access == Access::Full && grant != Access::Full)
        || (access == Access::Edit && !grant.can_write())
    {
        return Err(restricted(access.label(), page_id));
    }
    Ok(())
}

fn validate_roster(
    state: &CollabState,
    workspace: &str,
    group: &MlsGroupState,
) -> HandlerResult<()> {
    let members = group
        .devices
        .iter()
        .map(|device| {
            active_device(state, workspace, device)
                .map(|record| record.member_id.as_str())
                .ok_or_else(|| conflict("remove stale or revoked MLS devices before writing"))
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    if group.grants.values().any(|access| *access == Access::None)
        || !members
            .iter()
            .copied()
            .eq(group.grants.keys().map(String::as_str))
    {
        return Err(conflict("MLS members and page grants must match"));
    }
    Ok(())
}

fn publish_package(
    state: &mut CollabState,
    workspace: &str,
    device: &str,
    package: &str,
) -> HandlerResult<()> {
    let record = active_device(state, workspace, device)
        .ok_or_else(|| restricted("trusted device", device))?;
    let reference = validate_mls_key_package(record, package)
        .map_err(|_| HandlerError::validation("invalid enrolled MLS KeyPackage"))?;
    if state.mls_pages.values().flat_map(|group| &group.transitions)
        .flat_map(|transition| &transition.changes).any(|change| {
            matches!(change, MlsChange::Add { package_reference, .. } if *package_reference == reference)
        })
    {
        return Err(conflict("MLS KeyPackage was already consumed"));
    }
    state.mls_packages.insert(
        device.to_owned(),
        MlsPackage {
            device_id: device.to_owned(),
            reference,
            package: package.to_owned(),
        },
    );
    Ok(())
}

fn apply_changes(
    state: &mut CollabState,
    workspace: &str,
    page: &str,
    actor: &str,
    group: &mut MlsGroupState,
    changes: &[MlsChange],
) -> HandlerResult<()> {
    if changes.len() > MAX_TRANSITION_CHANGES {
        return Err(HandlerError::validation(
            "too many changes in an MLS transaction",
        ));
    }
    for change in changes {
        validate_mls_commit(workspace, page, group.epoch, change.commit())
            .map_err(|_| HandlerError::validation("invalid MLS commit framing"))?;
        match change {
            MlsChange::Rotate { .. } => {}
            MlsChange::Add {
                device_id,
                package_reference,
                welcome,
                ..
            } => {
                if active_device(state, workspace, device_id).is_none() {
                    return Err(restricted("trusted device", device_id));
                }
                let package = state
                    .mls_packages
                    .remove(device_id)
                    .filter(|package| package.reference == *package_reference)
                    .ok_or_else(|| conflict("MLS KeyPackage is unavailable or changed"))?;
                validate_mls_welcome(welcome, &package.reference)
                    .map_err(|_| HandlerError::validation("invalid MLS Welcome framing"))?;
                if !group.devices.insert(device_id.clone()) {
                    return Err(conflict("device already belongs to this MLS group"));
                }
            }
            MlsChange::Remove { device_id, .. } => {
                if device_id == actor || !group.devices.remove(device_id) {
                    return Err(conflict(
                        "MLS removal requires another current group device",
                    ));
                }
            }
        }
        group.epoch = group
            .epoch
            .checked_add(1)
            .ok_or_else(|| conflict("MLS epoch exhausted"))?;
    }
    Ok(())
}

fn has_legacy_page_objects(state: &CollabState, page: &str) -> bool {
    state
        .e2ee_sync
        .get(page)
        .is_some_and(|updates| !updates.is_empty())
        || state
            .e2ee_attachments
            .values()
            .any(|item| item.page_id.as_deref() == Some(page))
}

fn write_page(
    state: &mut CollabState,
    connection: &Connection,
    page: &str,
    expected_revision: u64,
    blob: &EncryptedBlob,
) -> HandlerResult<()> {
    blob.validate_structure()
        .map_err(|_| HandlerError::validation("invalid MLS ciphertext"))?;
    let revision = state
        .e2ee_pages
        .get(page)
        .map(|record| record.revision)
        .unwrap_or_default();
    if revision != expected_revision {
        return Err(conflict("encrypted page revision changed"));
    }
    let revision = revision
        .checked_add(1)
        .ok_or_else(|| conflict("page revision exhausted"))?;
    state.e2ee_pages.insert(
        page.to_owned(),
        EncryptedE2eePage {
            page_id: page.to_owned(),
            revision,
            blob: blob.clone(),
            updated_at: now_iso(),
            updated_by: connection.member_id.clone(),
        },
    );
    Ok(())
}

fn shared_page(state: &CollabState, page: &str) -> Option<MlsSharedPage> {
    Some(MlsSharedPage {
        page: state.e2ee_pages.get(page)?.clone(),
        group: state.mls_pages.get(page)?.clone(),
    })
}

fn restricted(operation: &str, id: &str) -> HandlerError {
    HandlerError::restricted("MLS operation is forbidden", id, operation)
}

fn conflict(message: &str) -> HandlerError {
    HandlerError::new(409, crate::server::contract::CODE_CONFLICT, message)
}
