//! Background REST worker for the remote desktop transport (spec-108).
//!
//! Blocking `ureq` calls run on one worker thread, so the egui thread only
//! enqueues commands and polls results. The command queue is bounded; the UI
//! coalesces search and commits before enqueueing so a fast typist cannot grow
//! an unbounded backlog.

use crate::app::DesktopApi;
use crate::client::{Client, CommentOperationError};
use crate::collab::{Member, MemberDraft, Share};
use crate::model::{
    CommentDto, CommentStateInput, FileUpload, Page, PageDraft, SearchResult, Workspace,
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
        since: Option<u64>,
    },
    FetchWorkspace,
    ReplaceWorkspace {
        workspace: Box<Workspace>,
    },
    CreatePage {
        draft: PageDraft,
        open: Option<crate::ui::commands::PeekMode>,
    },
    DuplicatePage {
        source_id: String,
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
        operation_key: String,
        submission: Box<crate::client::CommentSubmission>,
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
        workspace: Option<Box<Workspace>>,
        confirmation: Option<Box<crate::model::WorkspaceConfirmation>>,
    },
    WorkspaceSnapshot {
        result: Result<Box<Workspace>, String>,
    },
    ReplaceWorkspace {
        result: Box<Result<Workspace, String>>,
    },
    CreatePage {
        result: Result<Box<Page>, String>,
        open: Option<crate::ui::commands::PeekMode>,
    },
    DuplicatePage {
        result: Result<Box<Page>, String>,
        workspace: Option<Box<Workspace>>,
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
        operation_key: String,
        submission: Box<crate::client::CommentSubmission>,
        result: Result<(CommentDto, Option<FileUpload>), CommentOperationError>,
    },
    CommentReceived(Result<CommentDto, CommentOperationError>),
    CommentStateChanged {
        previous: Option<CommentDto>,
        result: Result<CommentDto, CommentOperationError>,
    },
    CommentDeleted {
        previous: CommentDto,
        result: Result<CommentDto, CommentOperationError>,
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
            RemoteCommand::SavePage { page, since } => {
                let page_id = page.id.clone();
                let result = client
                    .update_page_v2(&page)
                    .map_err(|error| error.to_string());
                let mut workspace = None;
                let mut confirmation = None;
                if result.is_ok() {
                    match client.workspace_confirmation_since_v2(since) {
                        Ok(confirmation_value) if !confirmation_value.reset_required => {
                            confirmation = Some(Box::new(confirmation_value));
                        }
                        _ => {
                            workspace = client.workspace_v2().ok().map(Box::new);
                        }
                    }
                }
                RemoteResult::SavePage {
                    page_id,
                    result: Box::new(result),
                    workspace,
                    confirmation,
                }
            }
            RemoteCommand::FetchWorkspace => RemoteResult::WorkspaceSnapshot {
                result: client
                    .workspace_v2()
                    .map(Box::new)
                    .map_err(|error| error.to_string()),
            },
            RemoteCommand::ReplaceWorkspace { workspace } => RemoteResult::ReplaceWorkspace {
                result: Box::new(
                    client
                        .replace_workspace_v2(&workspace)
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
            RemoteCommand::DuplicatePage { source_id } => {
                let result = client
                    .duplicate_page_v2(&source_id)
                    .map(Box::new)
                    .map_err(|error| error.to_string());
                let workspace = result
                    .is_ok()
                    .then(|| client.workspace_v2().ok().map(Box::new))
                    .flatten();
                RemoteResult::DuplicatePage { result, workspace }
            }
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
                operation_key,
                submission,
            } => {
                let mut submission = *submission;
                let result = client
                    .submit_comment_submission(&mut submission)
                    .map_err(|error| CommentOperationError::classify(&error));
                RemoteResult::CommentCreated {
                    temp_id,
                    operation_key,
                    submission: Box::new(submission),
                    result,
                }
            }
            RemoteCommand::UpdateCommentState {
                id,
                input,
                previous,
            } => RemoteResult::CommentStateChanged {
                result: client
                    .update_comment_state_v2(&id, &input)
                    .map_err(|error| CommentOperationError::classify(&error)),
                previous,
            },
            RemoteCommand::FetchComment { id } => RemoteResult::CommentReceived(
                client
                    .get_comment_v2(&id)
                    .map_err(|error| CommentOperationError::classify(&error)),
            ),
            RemoteCommand::DeleteComment { id, previous } => RemoteResult::CommentDeleted {
                result: client
                    .delete_comment_v2(&id)
                    .map_err(|error| CommentOperationError::classify(&error)),
                previous,
            },
        };
        if results.send(result).is_err() {
            break;
        }
    }
}
