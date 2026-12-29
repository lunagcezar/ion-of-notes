//! Device-private OpenMLS state through the desktop credential port.

use std::io;

use crate::credential_store::CredentialStore;
use crate::model::{DeviceIdentity, MlsDevice};

fn credential_key(identity: &DeviceIdentity) -> String {
    format!(
        "ion-mls-v1:{}:{}:{}",
        identity.workspace_id, identity.member_id, identity.device_id,
    )
}

/// Restore this device's groups and KeyPackages, or initialize an empty device.
pub fn load_mls_device(
    store: &dyn CredentialStore,
    identity: DeviceIdentity,
) -> io::Result<MlsDevice> {
    let Some(payload) = store.get_private_blob(&credential_key(&identity))? else {
        return Ok(MlsDevice::new(identity));
    };
    let envelope = serde_json::from_str(&payload).map_err(io::Error::other)?;
    MlsDevice::open_checkpoint(identity, &envelope).map_err(io::Error::other)
}

/// Checkpoint before publishing KeyPackages or acknowledging applied messages.
pub fn store_mls_device(store: &dyn CredentialStore, device: &MlsDevice) -> io::Result<()> {
    let envelope = device.seal_checkpoint().map_err(io::Error::other)?;
    let payload = serde_json::to_string(&envelope).map_err(io::Error::other)?;
    store.set_private_blob(&credential_key(device.identity()), &payload)
}
