//! Shared deterministic command-sequence runner for adapter matrix tests
//! (specs 0835, 0855).
#![allow(dead_code)]

use ion_of_notes::client::Client;
use ion_of_notes::model::{PageDraft, Workspace, WorkspaceIntegrity};
use ion_of_notes::server::RequestTransport;
use std::collections::HashMap;

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn index(&mut self, len: usize) -> usize {
        if len == 0 {
            0
        } else {
            (self.next() as usize) % len
        }
    }
}

/// Deterministic structural/content signature independent of generated page
/// ids and timestamps, used to compare adapters running the same sequence.
fn normalize_generated_ids(text: &str) -> String {
    let is_hex = |byte: u8| byte.is_ascii_hexdigit();
    let bytes = text.as_bytes();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if index + 36 <= bytes.len()
            && (0..36).all(|offset| {
                if matches!(offset, 8 | 13 | 18 | 23) {
                    bytes[index + offset] == b'-'
                } else {
                    is_hex(bytes[index + offset])
                }
            })
        {
            output.push_str("<uuid>");
            index += 36;
        } else {
            output.push(text[index..].chars().next().unwrap());
            index += text[index..].chars().next().unwrap().len_utf8();
        }
    }
    output
}

pub fn content_signature(workspace: &Workspace) -> Vec<(String, bool, bool, Vec<String>)> {
    workspace
        .pages
        .iter()
        .map(|page| {
            let block_texts = page
                .blocks
                .iter()
                .map(|block| format!("{:?}:{}", block.kind, normalize_generated_ids(&block.text)))
                .collect();
            (
                normalize_generated_ids(&page.title),
                page.favorite,
                page.trashed,
                block_texts,
            )
        })
        .collect()
}

/// Run the seeded sequence through any typed client transport. After every
/// operation it verifies integrity, digest coherence, edit-revision
/// monotonicity, mutation-response/GET equality and incremental-confirmation
/// reconstruction. `flush` persists local async stores before reopening.
pub fn run_deterministic_sequence<A: RequestTransport>(
    client: &mut Client<A>,
    seed: u64,
    steps: usize,
    mut flush: impl FnMut(&mut Client<A>),
) -> Workspace {
    let mut previous = client.workspace_v2().expect("initial workspace");
    let mut cursor = client
        .workspace_confirmation_v2(0)
        .expect("initial confirmation")
        .collaboration_cursor;
    let mut revisions: HashMap<String, u64> = previous
        .pages
        .iter()
        .map(|page| (page.id.clone(), page.edit_revision))
        .collect();
    assert!(WorkspaceIntegrity::validate(&previous).is_ok());
    assert_eq!(previous.compute_revision_digest(), previous.revision_digest);

    let mut rng = Rng(seed);
    for step in 0..steps {
        let current = client.workspace_v2().expect("workspace before step");
        let active: Vec<String> = current
            .pages
            .iter()
            .filter(|page| !page.trashed)
            .map(|page| page.id.clone())
            .collect();
        let trashed: Vec<String> = current
            .pages
            .iter()
            .filter(|page| page.trashed)
            .map(|page| page.id.clone())
            .collect();
        match rng.index(8) {
            0 => {
                let parent = if rng.next().is_multiple_of(2) && !active.is_empty() {
                    Some(active[rng.index(active.len())].clone())
                } else {
                    None
                };
                if let Ok(created) = client.create_page_v2(&PageDraft {
                    title: format!("Generated page {step}"),
                    icon: String::new(),
                    parent,
                }) {
                    assert_eq!(
                        client.get_page_v2(&created.id).expect("GET created page"),
                        created,
                        "create response equals GET at step {step}"
                    );
                }
            }
            1 if !active.is_empty() => {
                let id = active[rng.index(active.len())].clone();
                if let Ok(mut page) = client.get_page_v2(&id) {
                    page.title = format!("Edited {step}");
                    page.favorite = !page.favorite;
                    if let Ok(saved) = client.update_page_v2(&page) {
                        assert_eq!(
                            client.get_page_v2(&saved.id).expect("GET updated page"),
                            saved,
                            "PATCH response equals GET at step {step}"
                        );
                    }
                }
            }
            2 if !active.is_empty() => {
                let id = active[rng.index(active.len())].clone();
                let _ = client.trash_page_v2(&id);
            }
            3 if !trashed.is_empty() => {
                let id = trashed[rng.index(trashed.len())].clone();
                let _ = client.restore_page_v2(&id);
            }
            4 if !active.is_empty() => {
                let id = active[rng.index(active.len())].clone();
                let moved = {
                    let subtree = current.subtree_ids(&id);
                    let candidates: Vec<String> = active
                        .iter()
                        .filter(|candidate| !subtree.contains(candidate))
                        .cloned()
                        .collect();
                    if rng.next().is_multiple_of(3) || candidates.is_empty() {
                        None
                    } else {
                        Some(candidates[rng.index(candidates.len())].clone())
                    }
                };
                if let Ok(page) = client.move_page_v2(&id, moved.as_deref()) {
                    assert_eq!(
                        client.get_page_v2(&page.id).expect("GET moved page"),
                        page,
                        "move response equals GET at step {step}"
                    );
                }
            }
            5 if !active.is_empty() => {
                let id = active[rng.index(active.len())].clone();
                if let Ok(copy) = client.duplicate_page_v2(&id) {
                    assert_eq!(
                        client.get_page_v2(&copy.id).expect("GET duplicated page"),
                        copy,
                        "duplicate response equals GET at step {step}"
                    );
                }
            }
            6 if !active.is_empty() => {
                let mut ids: Vec<String> =
                    current.pages.iter().map(|page| page.id.clone()).collect();
                let offset = 1 + rng.index(ids.len());
                ids.rotate_left(offset);
                let _ = client.reorder_pages_v2(&ids);
            }
            _ => {
                let mut replacement = current.clone();
                replacement.name = format!("Sequence name {step}");
                if let Ok(saved) = client.replace_workspace_v2(&replacement) {
                    assert_eq!(
                        client.workspace_v2().expect("GET replaced workspace"),
                        saved,
                        "replace response equals GET at step {step}"
                    );
                }
            }
        }

        flush(client);
        let workspace = client.workspace_v2().expect("workspace after step");
        WorkspaceIntegrity::validate(&workspace).expect("workspace invariant");
        assert_eq!(
            workspace.compute_revision_digest(),
            workspace.revision_digest,
            "digest coherence after step {step}"
        );
        for page in &workspace.pages {
            if let Some(previous_revision) = revisions.get(&page.id) {
                assert!(
                    page.edit_revision >= *previous_revision,
                    "edit revision regressed for {} at step {step}: {} -> {}",
                    page.id,
                    previous_revision,
                    page.edit_revision
                );
            }
            revisions.insert(page.id.clone(), page.edit_revision);
        }
        let confirmation = client
            .workspace_confirmation_v2(cursor)
            .expect("incremental confirmation");
        if !confirmation.reset_required {
            let reconstructed = confirmation
                .apply_to(&previous)
                .expect("incremental confirmation reconstructs current workspace");
            assert_eq!(
                reconstructed, workspace,
                "incremental confirmation equals full snapshot after step {step}"
            );
        }
        cursor = confirmation.collaboration_cursor;
        previous = workspace;
    }
    flush(client);
    previous
}
