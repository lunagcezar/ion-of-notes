//! MLS-backed page snapshots and delivery framing.

use super::*;

impl MlsDevice {
    /// Issue an OpenMLS self-update and advance the exporter without changing the roster.
    pub fn rotate_page_key(&mut self, page: &str) -> Result<String, CryptoError> {
        let group = self
            .groups
            .get_mut(page)
            .ok_or_else(|| CryptoError::Mls("page group is unavailable".into()))?;
        let update = group
            .self_update(
                &self.provider,
                &self.identity.signing_key,
                LeafNodeParameters::default(),
            )
            .map_err(|error| CryptoError::Mls(format!("self update: {error:?}")))?;
        let commit = update
            .into_commit()
            .tls_serialize_detached()
            .map_err(|error| CryptoError::Mls(format!("serialize self update: {error:?}")))?;
        group
            .merge_pending_commit(&self.provider)
            .map_err(|error| CryptoError::Mls(format!("merge self update: {error:?}")))?;
        Ok(BASE64.encode(commit))
    }

    pub fn seal_group_page(
        &self,
        page: &Page,
        revision: u64,
    ) -> Result<EncryptedBlob, CryptoError> {
        let epoch = self.page_epoch(&page.id)?;
        let workspace = &self.identity.workspace_id;
        let key = self.export_page_key(workspace, &page.id)?;
        let bytes = serde_json::to_vec(page)
            .map_err(|_| CryptoError::Serialization("MLS page snapshot".into()))?;
        seal_with_content_key(
            &key,
            &bytes,
            &snapshot_scope(workspace, &page.id, epoch, revision),
        )
    }

    pub fn open_group_page(&self, record: &EncryptedE2eePage) -> Result<Page, CryptoError> {
        let epoch = self.page_epoch(&record.page_id)?;
        let workspace = &self.identity.workspace_id;
        let key = self.export_page_key(workspace, &record.page_id)?;
        let bytes = open_with_content_key(
            &key,
            &record.blob,
            &snapshot_scope(workspace, &record.page_id, epoch, record.revision),
        )?;
        let page: Page = serde_json::from_slice(&bytes)
            .map_err(|_| CryptoError::Deserialization("MLS page snapshot".into()))?;
        if page.id != record.page_id {
            return Err(CryptoError::InvalidEnvelope(
                "MLS snapshot page does not match".into(),
            ));
        }
        Ok(page)
    }

    /// Bind each live leaf to the enrolled signing key at the application layer.
    pub fn page_signing_keys(&self, page: &str) -> Result<BTreeMap<String, String>, CryptoError> {
        let group = self
            .groups
            .get(page)
            .filter(|group| group.is_active())
            .ok_or_else(|| CryptoError::Mls("page group is unavailable".into()))?;
        let mut keys = BTreeMap::new();
        for member in group.members() {
            let credential = std::str::from_utf8(member.credential.serialized_content())
                .map_err(|_| CryptoError::SignatureInvalid)?;
            if keys
                .insert(credential.to_owned(), BASE64.encode(member.signature_key))
                .is_some()
            {
                return Err(CryptoError::SignatureInvalid);
            }
        }
        Ok(keys)
    }
}

fn snapshot_scope(workspace: &str, page: &str, epoch: u64, revision: u64) -> Vec<u8> {
    let mut bytes = page_content_associated_data(workspace, page);
    bytes.extend_from_slice(b"\0mls-epoch-v1\0");
    bytes.extend_from_slice(&epoch.to_be_bytes());
    bytes.extend_from_slice(&revision.to_be_bytes());
    bytes
}

/// Check the visible framing of a private MLS commit before storing it for delivery.
pub fn validate_mls_commit(
    workspace: &str,
    page: &str,
    epoch: u64,
    commit: &str,
) -> Result<(), CryptoError> {
    let message = wire_message(commit)?;
    let group = MlsDevice::page_group_id(&OpenMlsRustCrypto::default(), workspace, page)?;
    match message.extract() {
        MlsMessageBodyIn::PrivateMessage(message)
            if message.group_id() == &group
                && message.epoch().as_u64() == epoch
                && message.content_type() == ContentType::Commit =>
        {
            Ok(())
        }
        _ => Err(CryptoError::Mls("unexpected MLS commit framing".into())),
    }
}

/// Check that a per-device Welcome names only the advertised, single-use KeyPackage.
pub fn validate_mls_welcome(welcome: &str, reference: &str) -> Result<(), CryptoError> {
    match wire_message(welcome)?.extract() {
        MlsMessageBodyIn::Welcome(welcome)
            if welcome.ciphersuite() == MLS_CIPHERSUITE
                && welcome.secrets().len() == 1
                && BASE64.encode(welcome.secrets()[0].new_member().as_slice()) == reference =>
        {
            Ok(())
        }
        _ => Err(CryptoError::Mls(
            "Welcome does not match the MLS KeyPackage".into(),
        )),
    }
}

fn wire_message(encoded: &str) -> Result<MlsMessageIn, CryptoError> {
    let bytes = BASE64
        .decode(encoded)
        .map_err(|_| CryptoError::Mls("invalid MLS wire encoding".into()))?;
    MlsMessageIn::tls_deserialize_exact(&bytes)
        .map_err(|_| CryptoError::Mls("invalid MLS wire message".into()))
}
