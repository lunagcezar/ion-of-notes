//! Local device identity storage for E2EE (spec 605).

use std::io;

use crate::credential_store::CredentialStore;
use crate::model::DeviceIdentity;

const DEVICE_KEY_PREFIX: &str = "ion-e2ee-device";

/// Stable credential-store key for one workspace/member/device identity.
pub fn device_credential_key(workspace_id: &str, member_id: &str, device_id: &str) -> String {
    format!("{DEVICE_KEY_PREFIX}:{workspace_id}:{member_id}:{device_id}")
}

/// Persist the private device identity through the OS credential store/fallback.
pub fn store_device_identity(
    store: &dyn CredentialStore,
    identity: &DeviceIdentity,
) -> io::Result<()> {
    let key = device_credential_key(
        &identity.workspace_id,
        &identity.member_id,
        &identity.device_id,
    );
    let payload = serde_json::to_string(identity)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    store.set(&key, &payload)
}

/// Load a device identity if it is stored locally.
pub fn load_device_identity(
    store: &dyn CredentialStore,
    workspace_id: &str,
    member_id: &str,
    device_id: &str,
) -> io::Result<Option<DeviceIdentity>> {
    let key = device_credential_key(workspace_id, member_id, device_id);
    let Some(payload) = store.get(&key)? else {
        return Ok(None);
    };
    serde_json::from_str(&payload)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Remove a locally stored device identity.
pub fn delete_device_identity(
    store: &dyn CredentialStore,
    workspace_id: &str,
    member_id: &str,
    device_id: &str,
) -> io::Result<()> {
    store.delete(&device_credential_key(workspace_id, member_id, device_id))
}
