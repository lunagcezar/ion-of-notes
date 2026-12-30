//! Desktop-client orchestration for package publication, delivery and access changes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::client::{Client, ClientError};
use crate::collab::{Access, Member};
use crate::credential_store::CredentialStore;
use crate::e2ee::{
    load_active_device_identity, load_mls_device, store_active_device_id, store_device_identity,
    store_mls_device,
};
use crate::model::{
    DeviceIdentity, DeviceRecord, HpkeEnvelope, MlsDevice, Page, validate_mls_key_package,
};
use ion_contract::RequestTransport;

use super::delivery::synchronize;
use super::{
    EncryptedPageState, MlsAction, MlsChange, MlsPackage, MlsRequest, MlsSharedPage,
    SharedPageIssue,
};

pub type SessionResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A pending save was acknowledged, but a peer confirmed another revision
/// before this draft was submitted (spec 0698).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MlsSaveConflict;

impl std::fmt::Display for MlsSaveConflict {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(
            "Encrypted page changed while saving; resolve the conflict before saving this draft",
        )
    }
}

impl std::error::Error for MlsSaveConflict {}

#[derive(Debug, Clone)]
pub enum PermissionChange {
    Set { member_id: String, access: Access },
    Reconcile,
}

pub struct SharedPageDraft {
    pub page: Page,
    pub shared: MlsSharedPage,
}

pub struct SharingCatalog {
    pub pages: Vec<SharedPageDraft>,
    pub issues: Vec<SharedPageIssue>,
    pub devices: Vec<DeviceRecord>,
    pub members: Vec<Member>,
    /// A pending save was reconciled after the caller's snapshot/delta cursor
    /// was read, so the caller must reload a fresh catalog (spec 0699).
    pub catalog_stale: bool,
}

#[derive(Serialize, Deserialize)]
struct PendingTransition {
    request: MlsRequest,
    checkpoint: HpkeEnvelope,
}

#[derive(Serialize, Deserialize)]
struct PendingSave {
    request: MlsRequest,
    checkpoint: HpkeEnvelope,
    #[serde(default)]
    page_fingerprint: String,
}

/// One desktop account and device's access to the signed MLS transport.
pub struct SharingSession<'a, A> {
    client: &'a mut Client<A>,
    store: &'a dyn CredentialStore,
    workspace: &'a str,
    member: &'a str,
}

impl<'a, A: RequestTransport> SharingSession<'a, A> {
    pub fn new(
        client: &'a mut Client<A>,
        store: &'a dyn CredentialStore,
        workspace: &'a str,
        member: &'a str,
    ) -> Self {
        Self {
            client,
            store,
            workspace,
            member,
        }
    }

    /// Enroll a first device for a recipient without handing it the legacy workspace key.
    pub fn enable(&mut self) -> SessionResult<DeviceRecord> {
        let identity = match load_active_device_identity(self.store, self.workspace, self.member)? {
            Some(identity) => identity,
            None => {
                let identity = DeviceIdentity::generate(
                    self.workspace,
                    self.member,
                    &uuid::Uuid::new_v4().to_string(),
                    "Desktop",
                )?;
                store_device_identity(self.store, &identity)?;
                store_active_device_id(
                    self.store,
                    self.workspace,
                    self.member,
                    &identity.device_id,
                )?;
                identity
            }
        };
        let directory = self.client.list_e2ee_devices_v2()?;
        let enrolled = directory
            .iter()
            .find(|record| record.device_id == identity.device_id);
        let record = if let Some(record) = enrolled {
            record.clone()
        } else {
            self.client
                .enroll_e2ee_device_v2(&identity.enrollment(None)?)?
        };
        check_identity(&identity, &record)?;
        let device = load_mls_device(self.store, identity)?;
        let packages = self.client.list_mls_packages_v2()?;
        self.publish_if_needed(&device, &record, &packages)?;
        Ok(record)
    }

    pub fn refresh(&mut self) -> SessionResult<SharingCatalog> {
        let devices = self.client.list_e2ee_devices_v2()?;
        let packages = self.client.list_mls_packages_v2()?;
        let shared_pages = self.client.list_mls_pages_v2()?;
        let members = self.client.list_members()?;
        self.refresh_catalog(devices, packages, shared_pages, members, false)
    }

    /// Refresh only the changed MLS shared pages from an incremental delta.
    pub fn refresh_changed(
        &mut self,
        shared_pages: Vec<MlsSharedPage>,
    ) -> SessionResult<SharingCatalog> {
        let devices = self.client.list_e2ee_devices_v2()?;
        let packages = self.client.list_mls_packages_v2()?;
        let members = self.client.list_members()?;
        self.refresh_catalog(devices, packages, shared_pages, members, true)
    }

    /// Refresh MLS pages from an already consistent catalog snapshot.
    pub fn refresh_from_parts(
        &mut self,
        devices: Vec<DeviceRecord>,
        packages: Vec<MlsPackage>,
        shared_pages: Vec<MlsSharedPage>,
        members: Vec<Member>,
    ) -> SessionResult<SharingCatalog> {
        self.refresh_catalog(devices, packages, shared_pages, members, true)
    }

    fn refresh_catalog(
        &mut self,
        devices: Vec<DeviceRecord>,
        packages: Vec<MlsPackage>,
        mut shared_pages: Vec<MlsSharedPage>,
        members: Vec<Member>,
        cursor_bound: bool,
    ) -> SessionResult<SharingCatalog> {
        let mut device = self.load_verified_device(&devices)?;
        let record = devices
            .iter()
            .find(|record| record.device_id == device.identity().device_id)
            .ok_or("MLS device is not enrolled")?;
        self.publish_if_needed(&device, record, &packages)?;
        let mut pages = Vec::new();
        let mut issues = Vec::new();
        let mut changed = false;
        let mut pending_touched = false;
        let device_id = device.identity().device_id.clone();
        for shared in &shared_pages {
            let page_id = shared.page.page_id.clone();
            let pending_key = self.pending_save_key_for(&device_id, &page_id);
            if let Some(value) = self.store.get_private_blob(&pending_key)? {
                let pending: PendingSave = serde_json::from_str(&value)?;
                let identity = self.identity()?;
                pending_touched = true;
                match self.finish_pending_save(identity, &page_id, pending) {
                    Ok((reconciled, _)) => device = reconciled,
                    Err(error) => {
                        issues.push(SharedPageIssue {
                            page_id,
                            state: EncryptedPageState::RecoveryRequired,
                            message: error.to_string(),
                        });
                    }
                }
            }
        }
        if pending_touched {
            shared_pages = self.client.list_mls_pages_v2()?;
        }
        // Take one baseline checkpoint per refresh instead of copying the
        // complete device state before every page. On a failure restore the
        // baseline and replay only the pages that already succeeded, preserving
        // failure isolation without quadratic checkpoint cost (spec 0690).
        let baseline = device
            .seal_checkpoint()
            .map_err(|error| error.to_string())?;
        let mut applied: Vec<MlsSharedPage> = Vec::new();
        for shared in shared_pages {
            let page_id = shared.page.page_id.clone();
            if !shared.group.grants.contains_key(self.member) {
                issues.push(SharedPageIssue {
                    page_id,
                    state: EncryptedPageState::AccessRemoved,
                    message: ui_message("Access to this encrypted page was removed."),
                });
                continue;
            }
            if !shared.group.devices.contains(&device.identity().device_id) {
                issues.push(SharedPageIssue {
                    page_id,
                    state: EncryptedPageState::AwaitingEnrollment,
                    message: ui_message(
                        "This device needs to be admitted to the encrypted page again.",
                    ),
                });
                continue;
            }
            match synchronize(&mut device, self.workspace, &shared, &devices) {
                Ok(page_changed) => {
                    changed |= page_changed;
                    applied.push(shared.clone());
                    match device.open_group_page(&shared.page) {
                        Ok(page) => pages.push(SharedPageDraft { page, shared }),
                        Err(error) => issues.push(SharedPageIssue {
                            page_id,
                            state: EncryptedPageState::Unavailable,
                            message: error.to_string(),
                        }),
                    }
                }
                Err(error) => {
                    let message = error.to_string();
                    device = device
                        .restore_checkpoint(&baseline)
                        .map_err(|restore| restore.to_string())?;
                    for previous in &applied {
                        let replayed = synchronize(&mut device, self.workspace, previous, &devices)
                            .map_err(|replay| replay.to_string())?;
                        changed |= replayed;
                    }
                    issues.push(SharedPageIssue {
                        page_id,
                        state: EncryptedPageState::RecoveryRequired,
                        message,
                    });
                }
            }
        }
        if changed {
            store_mls_device(self.store, &device)?;
        }
        Ok(SharingCatalog {
            pages,
            issues,
            devices,
            members,
            catalog_stale: cursor_bound && pending_touched,
        })
    }

    pub fn save(&mut self, page: &Page, revision: u64, epoch: u64) -> SessionResult<MlsSharedPage> {
        let identity = self.identity()?;
        let fingerprint = page_fingerprint(page)?;
        let pending_key = self.pending_save_key(&identity, &page.id);
        let mut reconciled_device = None;
        let mut effective_revision = revision;
        if let Some(value) = self.store.get_private_blob(&pending_key)? {
            let pending: PendingSave = serde_json::from_str(&value)?;
            let request_id = pending.request.id;
            let same_request = pending_save_matches(&pending.request, &page.id, revision, epoch)
                && !pending.page_fingerprint.is_empty()
                && pending.page_fingerprint == fingerprint;
            let same_content =
                !pending.page_fingerprint.is_empty() && pending.page_fingerprint == fingerprint;
            let (device, accepted) = self.finish_pending_save(identity, &page.id, pending)?;
            let acknowledged_revision = accepted
                .group
                .save_receipts
                .iter()
                .find(|receipt| receipt.request_id == request_id)
                .map(|receipt| receipt.revision)
                .unwrap_or(accepted.page.revision);
            let current_revision = accepted.page.revision;
            if current_revision > acknowledged_revision && revision < current_revision {
                return Err(MlsSaveConflict.into());
            }
            if same_request {
                return Ok(accepted);
            }
            if same_content && current_revision == revision {
                return Ok(accepted);
            }
            effective_revision = if current_revision > acknowledged_revision {
                revision
            } else {
                acknowledged_revision.max(revision)
            };
            reconciled_device = Some(device);
        }
        let device = match reconciled_device {
            Some(device) => device,
            None => self.load_device()?,
        };
        if device.page_epoch(&page.id)? != epoch {
            return Err("MLS group changed while editing".into());
        }
        let blob = device.seal_group_page(page, next_revision(effective_revision)?)?;
        let request = MlsRequest::sign(
            device.identity(),
            MlsAction::Save {
                page_id: page.id.clone(),
                expected_revision: effective_revision,
                epoch,
                blob,
            },
        )?;
        let pending = PendingSave {
            request,
            checkpoint: device.seal_checkpoint()?,
            page_fingerprint: fingerprint,
        };
        self.store
            .set_private_blob(&pending_key, &serde_json::to_string(&pending)?)?;
        let identity = self.identity()?;
        self.finish_pending_save(identity, &page.id, pending)
            .map(|(_, shared)| shared)
    }

    fn finish_pending_save(
        &mut self,
        identity: DeviceIdentity,
        page_id: &str,
        pending: PendingSave,
    ) -> SessionResult<(MlsDevice, MlsSharedPage)> {
        let key = self.pending_save_key(&identity, page_id);
        let accepted = match self.client.mutate_mls_v2(&pending.request) {
            Ok(page) => page,
            Err(error) if rejected(&error) => {
                let accepted = self
                    .client
                    .list_mls_pages_v2()?
                    .into_iter()
                    .find(|shared| accepted_save(shared, &pending.request));
                if accepted.is_none() {
                    self.store.delete_private_blob(&key)?;
                    return Err(error.into());
                }
                accepted
            }
            Err(error) => return Err(error.into()),
        };
        let shared = accepted
            .filter(|shared| accepted_save(shared, &pending.request))
            .ok_or("MLS save acknowledgement is missing")?;
        let device = MlsDevice::open_checkpoint(identity, &pending.checkpoint)?;
        store_mls_device(self.store, &device)?;
        self.store.delete_private_blob(&key)?;
        Ok((device, shared))
    }

    fn pending_save_key(&self, identity: &DeviceIdentity, page_id: &str) -> String {
        self.pending_save_key_for(&identity.device_id, page_id)
    }

    fn pending_save_key_for(&self, device_id: &str, page_id: &str) -> String {
        format!(
            "ion-mls-pending-save-v1:{}:{}:{}:{}",
            self.workspace, self.member, device_id, page_id
        )
    }

    /// Explicitly readmit a stale device by removing its old leaf and adding a
    /// fresh KeyPackage in one atomic MLS advance (spec 0661).
    pub fn recover_device(
        &mut self,
        page_id: &str,
        device_id: &str,
    ) -> SessionResult<MlsSharedPage> {
        let mut device = self.load_device()?;
        let directory = self.client.list_e2ee_devices_v2()?;
        let packages = self.client.list_mls_packages_v2()?;
        let shared = self
            .client
            .list_mls_pages_v2()?
            .into_iter()
            .find(|shared| shared.page.page_id == page_id)
            .ok_or("MLS page not found")?;
        let revision = shared.page.revision;
        synchronize(&mut device, self.workspace, &shared, &directory)?;
        if shared.group.grants.get(self.member) != Some(&Access::Full)
            || !shared.group.devices.contains(&device.identity().device_id)
        {
            return Err("a full-access group device must recover stale devices".into());
        }
        if device_id == device.identity().device_id {
            return Err("another full-access device must recover this device".into());
        }
        if !shared.group.devices.contains(device_id) {
            return Err("device is not a member of this MLS group".into());
        }
        let record = directory
            .iter()
            .find(|record| {
                record.device_id == device_id
                    && record.workspace_id == self.workspace
                    && record.is_trusted()
                    && shared.group.grants.contains_key(&record.member_id)
            })
            .ok_or("recovery target is not an active shared page member")?;
        let package = packages
            .iter()
            .find(|package| package.device_id == device_id)
            .ok_or("the stale device must publish a fresh KeyPackage before recovery")?;
        let reference = validate_mls_key_package(record, &package.package)?;
        if reference != package.reference {
            return Err("MLS package reference changed".into());
        }
        let page = device.open_group_page(&shared.page)?;
        let remove = device.remove_member_from_page(
            self.workspace,
            page_id,
            &record.member_id,
            device_id,
        )?;
        let add = device.add_device_to_page(self.workspace, page_id, &package.package)?;
        let blob = device.seal_group_page(&page, next_revision(revision)?)?;
        let request = MlsRequest::sign(
            device.identity(),
            MlsAction::Advance {
                page_id: page_id.to_owned(),
                expected_revision: revision,
                expected_epoch: Some(shared.group.epoch),
                grants: shared.group.grants.clone(),
                changes: vec![
                    MlsChange::Remove {
                        device_id: device_id.to_owned(),
                        commit: remove,
                    },
                    MlsChange::Add {
                        device_id: device_id.to_owned(),
                        package_reference: reference,
                        commit: add.commit,
                        welcome: add.welcome,
                    },
                ],
                blob,
            },
        )?;
        let pending = PendingTransition {
            request,
            checkpoint: device.seal_checkpoint()?,
        };
        self.store.set_private_blob(
            &self.pending_key(device.identity()),
            &serde_json::to_string(&pending)?,
        )?;
        self.finish_pending(self.identity()?, pending)
            .map(|(_, shared)| shared)
    }

    /// Recover a stale device and open the updated page content for the caller.
    pub fn recover_device_page(
        &mut self,
        page_id: &str,
        device_id: &str,
    ) -> SessionResult<(Page, MlsSharedPage)> {
        let shared = self.recover_device(page_id, device_id)?;
        let device = self.load_device()?;
        let page = device.open_group_page(&shared.page)?;
        Ok((page, shared))
    }

    pub fn set_permission(
        &mut self,
        page: &Page,
        revision: u64,
        change: PermissionChange,
    ) -> SessionResult<MlsSharedPage> {
        let mut device = self.load_device()?;
        let directory = self.client.list_e2ee_devices_v2()?;
        let members = self.client.list_members()?;
        let packages = self.client.list_mls_packages_v2()?;
        let previous = self
            .client
            .list_mls_pages_v2()?
            .into_iter()
            .find(|shared| shared.page.page_id == page.id);
        let (expected_epoch, mut grants, known_devices) = match previous {
            Some(shared) => {
                if shared.page.revision != revision {
                    return Err("MLS page revision changed while managing access".into());
                }
                synchronize(&mut device, self.workspace, &shared, &directory)?;
                (
                    Some(shared.group.epoch),
                    shared.group.grants,
                    shared.group.devices,
                )
            }
            None => {
                device.create_page_group(self.workspace, &page.id)?;
                (
                    None,
                    BTreeMap::from([(self.member.to_owned(), Access::Full)]),
                    [device.identity().device_id.clone()].into_iter().collect(),
                )
            }
        };
        let rotate = matches!(&change, PermissionChange::Reconcile);
        let target = match change {
            PermissionChange::Set {
                member_id,
                access: Access::None,
            } => {
                grants.remove(&member_id);
                None
            }
            PermissionChange::Set { member_id, access } => {
                grants.insert(member_id.clone(), access);
                Some(member_id)
            }
            PermissionChange::Reconcile => None,
        };
        let mut changes = Vec::new();
        let mut remaining = BTreeMap::new();
        for id in &known_devices {
            let record = directory
                .iter()
                .find(|record| record.device_id == *id)
                .ok_or("MLS device record disappeared")?;
            if record.is_trusted()
                && grants.contains_key(&record.member_id)
                && members.iter().any(|member| member.id == record.member_id)
            {
                remaining.insert(id.clone(), record.member_id.clone());
            } else {
                if id == &device.identity().device_id {
                    return Err("Another full-access device must remove this device".into());
                }
                let commit = device.remove_member_from_page(
                    self.workspace,
                    &page.id,
                    &record.member_id,
                    id,
                )?;
                changes.push(MlsChange::Remove {
                    device_id: id.clone(),
                    commit,
                });
            }
        }
        if let Some(target) = target {
            for record in directory.iter().filter(|record| {
                record.member_id == target
                    && record.workspace_id == self.workspace
                    && record.is_trusted()
                    && !known_devices.contains(&record.device_id)
            }) {
                if let Some(package) = packages
                    .iter()
                    .find(|package| package.device_id == record.device_id)
                {
                    let reference = validate_mls_key_package(record, &package.package)?;
                    if reference != package.reference {
                        return Err("MLS package reference changed".into());
                    }
                    let delivery =
                        device.add_device_to_page(self.workspace, &page.id, &package.package)?;
                    changes.push(MlsChange::Add {
                        device_id: record.device_id.clone(),
                        package_reference: reference,
                        commit: delivery.commit,
                        welcome: delivery.welcome,
                    });
                    remaining.insert(record.device_id.clone(), target.clone());
                }
            }
            if !remaining.values().any(|member| member == &target) {
                return Err(
                    "The recipient needs to enable shared pages on a trusted device".into(),
                );
            }
        }
        grants.retain(|member, _| remaining.values().any(|value| value == member));
        if rotate && expected_epoch.is_some() && changes.is_empty() {
            changes.push(MlsChange::Rotate {
                commit: device.rotate_page_key(&page.id)?,
            });
        }
        let blob = device.seal_group_page(page, next_revision(revision)?)?;
        let request = MlsRequest::sign(
            device.identity(),
            MlsAction::Advance {
                page_id: page.id.clone(),
                expected_revision: revision,
                expected_epoch,
                grants,
                changes,
                blob,
            },
        )?;
        let pending = PendingTransition {
            request,
            checkpoint: device.seal_checkpoint()?,
        };
        self.store.set_private_blob(
            &self.pending_key(device.identity()),
            &serde_json::to_string(&pending)?,
        )?;
        self.finish_pending(self.identity()?, pending)
            .map(|(_, shared)| shared)
    }

    fn publish_if_needed(
        &mut self,
        device: &MlsDevice,
        record: &DeviceRecord,
        packages: &[MlsPackage],
    ) -> SessionResult<()> {
        if packages.iter().any(|item| {
            item.device_id == record.device_id
                && validate_mls_key_package(record, &item.package)
                    .is_ok_and(|reference| reference == item.reference)
        }) {
            return Ok(());
        }
        let package = device.generate_key_package()?;
        store_mls_device(self.store, device)?;
        let request = MlsRequest::sign(device.identity(), MlsAction::PublishPackage { package })?;
        self.client.mutate_mls_v2(&request)?;
        Ok(())
    }

    fn identity(&self) -> SessionResult<DeviceIdentity> {
        load_active_device_identity(self.store, self.workspace, self.member)?
            .ok_or_else(|| "Enable shared pages on this device first".into())
    }

    fn load_device(&mut self) -> SessionResult<MlsDevice> {
        let directory = self.client.list_e2ee_devices_v2()?;
        self.load_verified_device(&directory)
    }

    fn load_verified_device(&mut self, directory: &[DeviceRecord]) -> SessionResult<MlsDevice> {
        let identity = self.identity()?;
        let record = directory
            .iter()
            .find(|record| record.device_id == identity.device_id)
            .ok_or("MLS device is not enrolled")?;
        check_identity(&identity, record)?;
        if let Some(value) = self.store.get_private_blob(&self.pending_key(&identity))? {
            let pending = serde_json::from_str(&value)?;
            return self
                .finish_pending(identity, pending)
                .map(|(device, _)| device);
        }
        Ok(load_mls_device(self.store, identity)?)
    }

    fn finish_pending(
        &mut self,
        identity: DeviceIdentity,
        pending: PendingTransition,
    ) -> SessionResult<(MlsDevice, MlsSharedPage)> {
        let key = self.pending_key(&identity);
        let accepted = match self.client.mutate_mls_v2(&pending.request) {
            Ok(page) => page,
            Err(error) if rejected(&error) => {
                let accepted = self
                    .client
                    .list_mls_pages_v2()?
                    .into_iter()
                    .find(|shared| accepted_transition(shared, &pending.request));
                if accepted.is_none() {
                    self.store.delete_private_blob(&key)?;
                    return Err(error.into());
                }
                accepted
            }
            Err(error) => return Err(error.into()),
        };
        let shared = accepted
            .filter(|shared| accepted_transition(shared, &pending.request))
            .ok_or("MLS transition acknowledgement is missing")?;
        let device = MlsDevice::open_checkpoint(identity, &pending.checkpoint)?;
        store_mls_device(self.store, &device)?;
        self.store.delete_private_blob(&key)?;
        Ok((device, shared))
    }

    fn pending_key(&self, identity: &DeviceIdentity) -> String {
        format!(
            "ion-mls-pending-v1:{}:{}:{}",
            self.workspace, self.member, identity.device_id
        )
    }
}

fn rejected(error: &ClientError) -> bool {
    match error {
        ClientError::Api(error) => matches!(error.status, 400 | 403 | 404 | 409 | 413),
        ClientError::Http(status, _) => matches!(status, 400 | 403 | 404 | 409 | 413),
        _ => false,
    }
}

fn accepted_transition(shared: &MlsSharedPage, request: &MlsRequest) -> bool {
    shared.group.transitions.iter().any(|transition| {
        transition.request_id == request.id && transition.signature == request.signature
    })
}

fn accepted_save(shared: &MlsSharedPage, request: &MlsRequest) -> bool {
    shared
        .group
        .save_receipts
        .iter()
        .any(|receipt| receipt.request_id == request.id && receipt.signature == request.signature)
}

fn pending_save_matches(request: &MlsRequest, page_id: &str, revision: u64, epoch: u64) -> bool {
    matches!(
        &request.action,
        MlsAction::Save {
            page_id: saved_page,
            expected_revision,
            epoch: saved_epoch,
            ..
        } if saved_page == page_id && *expected_revision == revision && *saved_epoch == epoch
    )
}

fn page_fingerprint(page: &Page) -> SessionResult<String> {
    let bytes = serde_json::to_vec(page)?;
    let mut digest = Sha256::new();
    digest.update(bytes);
    Ok(format!("{:x}", digest.finalize()))
}

fn next_revision(revision: u64) -> SessionResult<u64> {
    revision
        .checked_add(1)
        .ok_or_else(|| "Encrypted page revision exhausted".into())
}

fn check_identity(identity: &DeviceIdentity, record: &DeviceRecord) -> SessionResult<()> {
    if !record.is_trusted()
        || record.workspace_id != identity.workspace_id
        || record.member_id != identity.member_id
        || record.signing_key != identity.signing_public_key()?
    {
        return Err("Shared pages require a trusted device".into());
    }
    Ok(())
}

fn ui_message(message: &str) -> String {
    crate::i18n::ui_text(message)
}
