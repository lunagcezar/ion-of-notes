//! Device-bound checkpoint of the pinned OpenMLS storage provider.

use super::*;

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    pages: Vec<String>,
    entries: Vec<(Vec<u8>, Vec<u8>)>,
}

impl MlsDevice {
    /// Seal the provider state, including outstanding KeyPackages, to this device.
    pub fn seal_checkpoint(&self) -> Result<HpkeEnvelope, CryptoError> {
        let values = self
            .provider
            .storage()
            .values
            .read()
            .map_err(storage_error)?;
        let checkpoint = Checkpoint {
            pages: self.groups.keys().cloned().collect(),
            entries: values
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        };
        let bytes = serde_json::to_vec(&checkpoint)
            .map_err(|_| CryptoError::Serialization("MLS checkpoint".into()))?;
        hpke_seal(
            self.identity.hpke_public_key(),
            &bytes,
            &scope(&self.identity),
        )
    }

    /// Restore this device's in-memory state from a sealed checkpoint.
    pub fn restore_checkpoint(self, envelope: &HpkeEnvelope) -> Result<Self, CryptoError> {
        Self::open_checkpoint(self.identity, envelope)
    }

    /// Restore a checkpoint generated for this device identity.
    pub fn open_checkpoint(
        identity: DeviceIdentity,
        envelope: &HpkeEnvelope,
    ) -> Result<Self, CryptoError> {
        let bytes = identity.open_hpke(envelope, &scope(&identity))?;
        let Checkpoint { pages, entries } = serde_json::from_slice(&bytes)
            .map_err(|_| CryptoError::Deserialization("MLS checkpoint".into()))?;
        let mut device = Self::new(identity);
        {
            let mut values = device
                .provider
                .storage()
                .values
                .write()
                .map_err(storage_error)?;
            values.extend(entries);
        }
        for page in pages {
            let workspace = &device.identity.workspace_id;
            device.check_workspace_page(workspace, &page)?;
            let id = Self::page_group_id(&device.provider, workspace, &page)?;
            let group = MlsGroup::load(device.provider.storage(), &id)
                .map_err(storage_error)?
                .ok_or_else(|| CryptoError::Mls("checkpoint group is missing".into()))?;
            if let Some(leaf) = group.own_leaf_node() {
                let signature = device.identity.signing_key.to_public_vec();
                if leaf.signature_key().as_slice() != signature
                    || leaf.credential().serialized_content()
                        != credential_bytes(&device.identity.member_id, &device.identity.device_id)
                {
                    return Err(CryptoError::SignatureInvalid);
                }
            }
            if device.groups.insert(page, group).is_some() {
                return Err(CryptoError::Mls("duplicate checkpoint group".into()));
            }
        }
        Ok(device)
    }
}

fn storage_error(_: impl fmt::Debug) -> CryptoError {
    CryptoError::Mls("could not access OpenMLS checkpoint storage".into())
}

fn scope(identity: &DeviceIdentity) -> Vec<u8> {
    let mut bytes = b"ion-of-notes:e2ee:mls-checkpoint:v1".to_vec();
    for value in [
        &identity.workspace_id,
        &identity.member_id,
        &identity.device_id,
    ] {
        bytes.extend_from_slice(&value.len().to_be_bytes());
        bytes.extend_from_slice(value.as_bytes());
    }
    bytes
}
