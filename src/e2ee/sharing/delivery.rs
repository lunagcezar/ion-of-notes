//! Apply ordered OpenMLS delivery and check the resulting device roster.

use std::collections::BTreeMap;

use crate::model::{DeviceRecord, MlsDevice, MlsGroupWelcome, MlsProcessed};

use super::{MlsChange, MlsSharedPage, SessionResult};

pub(super) fn synchronize(
    device: &mut MlsDevice,
    workspace: &str,
    shared: &MlsSharedPage,
    directory: &[DeviceRecord],
) -> SessionResult<bool> {
    let page = &shared.page.page_id;
    let original = device.page_epoch(page).ok();
    let recipient = device.identity().device_id.clone();
    let steps = shared.group.transitions.iter().flat_map(|transition| {
        transition
            .changes
            .iter()
            .enumerate()
            .map(move |(index, change)| {
                (transition.start_epoch.saturating_add(index as u64), change)
            })
    });
    if original.is_none_or(|epoch| epoch < shared.group.epoch) {
        let latest_welcome = steps
            .clone()
            .filter_map(|(epoch, change)| match change {
                MlsChange::Add {
                    device_id,
                    commit,
                    welcome,
                    ..
                } if *device_id == recipient && original.is_none_or(|local| epoch >= local) => {
                    Some((
                        epoch,
                        MlsGroupWelcome {
                            commit: commit.clone(),
                            welcome: welcome.clone(),
                        },
                    ))
                }
                _ => None,
            })
            .next_back();
        let joined = if let Some((epoch, welcome)) = latest_welcome {
            device.join_page_group(workspace, page, &welcome)?;
            if device.page_epoch(page)? != epoch.saturating_add(1) {
                return Err("MLS Welcome epoch does not match delivery".into());
            }
            true
        } else {
            false
        };
        if !joined && original.is_none_or(|local| local < shared.group.history_floor) {
            return Err(
                "MLS delivery history was pruned; this device needs explicit readmission".into(),
            );
        }
        if !joined && original.is_none() && shared.group.history_floor > 0 {
            return Err("MLS delivery history was pruned; this device needs enrollment".into());
        }
        for (epoch, change) in steps {
            let local_epoch = device.page_epoch(page)?;
            if epoch < local_epoch {
                continue;
            }
            if epoch != local_epoch
                || device.process_page_message(workspace, page, change.commit())?
                    != MlsProcessed::Commit
            {
                return Err("MLS delivery epoch is discontinuous".into());
            }
        }
    }
    if device.page_epoch(page)? != shared.group.epoch {
        return Err("MLS delivery is stale or incomplete".into());
    }
    let expected = shared
        .group
        .devices
        .iter()
        .map(|id| {
            let record = directory
                .iter()
                .find(|record| record.device_id == *id && record.workspace_id == workspace)
                .ok_or("MLS device binding is missing")?;
            Ok((
                format!("{}:{}", record.member_id, record.device_id),
                record.signing_key.clone(),
            ))
        })
        .collect::<SessionResult<BTreeMap<_, _>>>()?;
    if expected.len() != shared.group.devices.len() || expected != device.page_signing_keys(page)? {
        return Err("MLS leaf credentials do not match enrolled devices".into());
    }
    Ok(original != Some(shared.group.epoch))
}
