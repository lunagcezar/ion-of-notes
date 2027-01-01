//! Background REST worker for the remote desktop transport (spec-108).
//!
//! Blocking `ureq` calls run on one worker thread, so the egui thread only
//! enqueues commands and polls results. The command queue is bounded; the UI
//! coalesces search and commits before enqueueing so a fast typist cannot grow
//! an unbounded backlog.

use crate::app::DesktopApi;
use crate::client::Client;
use crate::collab::{Member, MemberDraft, Share};
use crate::model::{
    CommentDto, CommentInput, CommentStateInput, FileUpload, Page, PageDraft, SearchResult,
    Workspace,
};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread;

/// One blocking remote operation.
pub(super) enum RemoteCommand {
    SidebarShares,
    Members,
    PageShares(String),
    People(super::people::PeopleOperation),
    Search {
        query: String,
        version: u64,
    },
    SavePage {
        page: Box<Page>,
    },
    ReplaceWorkspace {
        workspace: Box<Workspace>,
    },
    CreatePage {
        draft: PageDraft,
        open: Option<crate::ui::commands::PeekMode>,
    },
    InviteMembers {
        drafts: Vec<MemberDraft>,
    },
    SetShare {
        share: Share,
    },
    CrdtSync {
        page_id: String,
    },
    CrdtUpdate {
        page_id: String,
        block_id: String,
        text: String,
        update: Vec<u8>,
        generation: u64,
        resync: bool,
    },
    CreateComment {
        temp_id: String,
        page_id: String,
        input: CommentInput,
        attachment_path: Option<String>,
    },
    FetchComment {
        id: String,
    },
    UpdateCommentState {
        id: String,
        input: CommentStateInput,
        previous: Option<CommentDto>,
    },
    DeleteComment {
        id: String,
        previous: CommentDto,
    },
}

/// The result of one remote operation.
pub(super) enum RemoteResult {
    SidebarShares(Result<Vec<Share>, String>),
    Members(Result<Vec<Member>, String>),
    PageShares {
        page_id: String,
        result: Result<Vec<Share>, String>,
    },
    People(super::people::PeopleOutcome),
    Search {
        query: String,
        version: u64,
        result: Result<Vec<SearchResult>, String>,
    },
    SavePage {
        page_id: String,
        result: Box<Result<Page, String>>,
        workspace_revision: Option<u64>,
    },
    ReplaceWorkspace {
        result: Box<Result<Workspace, String>>,
    },
    CreatePage {
        result: Result<Box<Page>, String>,
        open: Option<crate::ui::commands::PeekMode>,
    },
    InviteMembers {
        invited: usize,
        errors: Vec<String>,
    },
    SetShare {
        share: Share,
        result: Result<Share, String>,
    },
    CrdtSync {
        page_id: String,
        result: Result<crate::server::crdt::CrdtSyncOutcome, String>,
    },
    CrdtUpdate {
        page_id: String,
        block_id: String,
        text: String,
        update: Vec<u8>,
        generation: u64,
        resync: bool,
        result: Result<crate::server::crdt::CrdtUpdateOutcome, String>,
    },
    CommentCreated {
        temp_id: String,
        result: Result<(CommentDto, Option<FileUpload>), String>,
    },
    CommentReceived(Result<CommentDto, String>),
    CommentStateChanged {
        previous: Option<CommentDto>,
        result: Result<CommentDto, String>,
    },
    CommentDeleted {
        previous: CommentDto,
        result: Result<CommentDto, String>,
    },
}

/// Handle to the remote worker thread.
pub(super) struct RemoteWorker {
    commands: SyncSender<RemoteCommand>,
    results: Receiver<RemoteResult>,
}

impl RemoteWorker {
    /// Start one worker for a remote connection.
    pub(super) fn spawn(client: Client<DesktopApi>) -> Self {
        let (commands, command_rx) = mpsc::sync_channel(256);
        let (result_tx, results) = mpsc::channel();
        thread::spawn(move || run(client, command_rx, result_tx));
        Self { commands, results }
    }

    /// Try to enqueue a command. `false` means the bounded queue is full.
    pub(super) fn send(&self, command: RemoteCommand) -> bool {
        match self.commands.try_send(command) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => false,
            Err(TrySendError::Disconnected(_)) => false,
        }
    }

    /// Drain every finished result.
    pub(super) fn try_recv(&self) -> Option<RemoteResult> {
        self.results.try_recv().ok()
    }
}

fn run(
    mut client: Client<DesktopApi>,
    commands: Receiver<RemoteCommand>,
    results: mpsc::Sender<RemoteResult>,
) {
    while let Ok(command) = commands.recv() {
        let result = match command {
            RemoteCommand::Search { query, version } => RemoteResult::Search {
                result: client.search(&query).map_err(|error| error.to_string()),
                query,
                version,
            },
            RemoteCommand::SavePage { page } => {
                let page_id = page.id.clone();
                let result = client.update_page(&page).map_err(|error| error.to_string());
                let workspace_revision = result
                    .is_ok()
                    .then(|| client.workspace().ok().map(|workspace| workspace.version))
                    .flatten();
                RemoteResult::SavePage {
                    page_id,
                    result: Box::new(result),
                    workspace_revision,
                }
            }
            RemoteCommand::ReplaceWorkspace { workspace } => RemoteResult::ReplaceWorkspace {
                result: Box::new(
                    client
                        .replace_workspace(&workspace)
                        .map_err(|error| error.to_string()),
                ),
            },
            RemoteCommand::CreatePage { draft, open } => RemoteResult::CreatePage {
                result: client
                    .create_page(&draft)
                    .map(Box::new)
                    .map_err(|error| error.to_string()),
                open,
            },
            RemoteCommand::Members => {
                RemoteResult::Members(client.list_members().map_err(|error| error.to_string()))
            }
            RemoteCommand::PageShares(page_id) => {
                let result = client
                    .list_shares(Some(&page_id))
                    .map_err(|error| error.to_string());
                RemoteResult::PageShares { page_id, result }
            }
            RemoteCommand::SidebarShares => RemoteResult::SidebarShares(
                client.list_shares(None).map_err(|error| error.to_string()),
            ),
            RemoteCommand::People(operation) => {
                RemoteResult::People(operation.execute(&mut client))
            }
            RemoteCommand::InviteMembers { drafts } => {
                let mut invited = 0;
                let mut errors = Vec::new();
                for draft in drafts {
                    match client.invite_member(&draft) {
                        Ok(_) => invited += 1,
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                RemoteResult::InviteMembers { invited, errors }
            }
            RemoteCommand::SetShare { share } => {
                let result = client.set_share(&share).map_err(|error| error.to_string());
                RemoteResult::SetShare { share, result }
            }
            RemoteCommand::CrdtSync { page_id } => RemoteResult::CrdtSync {
                result: client
                    .crdt_sync_detailed(&page_id, None, None)
                    .map_err(|error| error.to_string()),
                page_id,
            },
            RemoteCommand::CrdtUpdate {
                page_id,
                block_id,
                text,
                update,
                generation,
                resync,
            } => {
                let result = client
                    .apply_crdt_update_detailed(&page_id, &update, "m-owner", Some(generation))
                    .map_err(|error| error.to_string());
                RemoteResult::CrdtUpdate {
                    result,
                    page_id,
                    block_id,
                    text,
                    update,
                    generation,
                    resync,
                }
            }
            RemoteCommand::CreateComment {
                temp_id,
                page_id,
                mut input,
                attachment_path,
            } => {
                let mut upload = None;
                let mut failure = None;
                if let Some(path) = attachment_path {
                    match crate::client::upload_comment_attachment(
                        &mut client,
                        std::path::Path::new(&path),
                        Some(&page_id),
                    ) {
                        Ok((attachment, file)) => {
                            input.attachments.push(attachment);
                            upload = Some(file);
                        }
                        Err(error) => failure = Some(error.to_string()),
                    }
                }
                let result = match failure {
                    Some(error) => Err(error),
                    None => client
                        .create_comment_v2(&input)
                        .map(|comment| (comment, upload))
                        .map_err(|error| error.to_string()),
                };
                RemoteResult::CommentCreated { temp_id, result }
            }
            RemoteCommand::UpdateCommentState {
                id,
                input,
                previous,
            } => RemoteResult::CommentStateChanged {
                result: client
                    .update_comment_state_v2(&id, &input)
                    .map_err(|error| error.to_string()),
                previous,
            },
            RemoteCommand::FetchComment { id } => RemoteResult::CommentReceived(
                client
                    .get_comment_v2(&id)
                    .map_err(|error| error.to_string()),
            ),
            RemoteCommand::DeleteComment { id, previous } => RemoteResult::CommentDeleted {
                result: client
                    .delete_comment_v2(&id)
                    .map_err(|error| error.to_string()),
                previous,
            },
        };
        if results.send(result).is_err() {
            break;
        }
    }
}
