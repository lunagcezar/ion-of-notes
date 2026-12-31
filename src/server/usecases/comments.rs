//! Comment use cases shared by the v1 and v2 adapters.

use super::super::WorkspaceServer;
use super::super::events::DomainEvent;
use super::UseCaseError;
use crate::collab::ChangeOp;
use crate::model::{
    AttachmentInput, BlockReaction, CommentAnchor, CommentAttachment, CommentDisplayName,
    CommentDisplayNameDto, CommentDto, CommentInput, CommentStateInput, FileObject, ParentDto,
    UploadStatus, now_iso,
};

/// The documented per-comment attachment limit.
pub(in crate::server) const MAX_COMMENT_ATTACHMENTS: usize = 3;

pub(in crate::server) fn list_comments(
    server: &WorkspaceServer,
    page_filter: &str,
    block_filter: &str,
) -> Vec<CommentDto> {
    let mut comments: Vec<CommentDto> = server
        .workspace
        .comments
        .iter()
        .filter(|comment| {
            if !page_filter.is_empty() {
                return matches!(
                    &comment.parent,
                    ParentDto::Page { page_id } if page_id == page_filter
                );
            }
            if !block_filter.is_empty() {
                return matches!(
                    &comment.parent,
                    ParentDto::Block { block_id } if block_id == block_filter
                );
            }
            true
        })
        .cloned()
        .collect();
    comments.sort_by(|a, b| a.created_time.cmp(&b.created_time));
    comments
}

pub(in crate::server) fn create_comment(
    server: &mut WorkspaceServer,
    input: CommentInput,
) -> Result<CommentDto, UseCaseError> {
    if input.attachments.len() > MAX_COMMENT_ATTACHMENTS {
        return Err(UseCaseError::Invalid(format!(
            "a comment supports at most {MAX_COMMENT_ATTACHMENTS} attachments"
        )));
    }
    let page_id = resolve_parent_page(server, &input.parent)?;
    let anchor = validate_anchor(server, &input.parent, &page_id, input.anchor)?;
    let attachments = resolve_attachments(server, &input.attachments)?;
    if input.rich_text.is_empty() && attachments.is_empty() {
        return Err(UseCaseError::Invalid(
            "a comment needs text or an attachment".to_string(),
        ));
    }
    let now = now_iso();
    let comment = CommentDto {
        object: "comment".to_string(),
        id: format!("comment-{}", uuid::Uuid::new_v4()),
        parent: input.parent,
        discussion_id: input
            .discussion_id
            .unwrap_or_else(|| format!("discussion-{}", uuid::Uuid::new_v4())),
        property_id: input.property_id,
        anchor,
        created_time: now.clone(),
        last_edited_time: now,
        created_by: crate::model::UserRef::new(server.current_actor()),
        rich_text: input.rich_text,
        attachments,
        display_name: input
            .display_name
            .as_ref()
            .map(|display| resolve_display_name(server, display)),
        has_pending_attachments: false,
        resolved: false,
        read: false,
        muted: false,
        reactions: Vec::new(),
    };
    server.workspace.comments.push(comment.clone());
    server.prepare_mutation_response(201, &comment);
    server.prepare_committed_resource("comment", &comment.id);
    server
        .write(ChangeOp::Create, &page_id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::CommentCreated {
        comment_id: comment.id.clone(),
        data: serde_json::json!({ "page_id": page_id, "parent": comment.parent }).to_string(),
    });
    server.enqueue_comment_email(&page_id, &comment);
    server.publish_comment_realtime(
        page_id,
        comment.created_by.id.clone(),
        comment.id.clone(),
    );
    Ok(comment)
}

pub(in crate::server) fn update_comment(
    server: &mut WorkspaceServer,
    id: &str,
    input: CommentInput,
) -> Result<CommentDto, UseCaseError> {
    if input.attachments.len() > MAX_COMMENT_ATTACHMENTS {
        return Err(UseCaseError::Invalid(format!(
            "a comment supports at most {MAX_COMMENT_ATTACHMENTS} attachments"
        )));
    }
    let attachments = resolve_attachments(server, &input.attachments)?;
    let display_name = input
        .display_name
        .as_ref()
        .map(|display| resolve_display_name(server, display));
    let existing = server
        .workspace
        .comments
        .iter()
        .find(|comment| comment.id == id)
        .cloned()
        .ok_or_else(|| UseCaseError::NotFound("comment not found".to_string()))?;
    let page_id = resolve_parent_page(server, &existing.parent)?;
    let anchor = validate_anchor(server, &existing.parent, &page_id, input.anchor)?;
    let dto = {
        let Some(comment) = server.workspace.comments.iter_mut().find(|c| c.id == id) else {
            return Err(UseCaseError::NotFound("comment not found".to_string()));
        };
        comment.rich_text = input.rich_text;
        comment.attachments = attachments;
        comment.property_id = input.property_id;
        comment.anchor = anchor;
        comment.display_name = display_name;
        comment.last_edited_time = now_iso();
        comment.clone()
    };
    server.prepare_mutation_response(200, &dto);
    server
        .write(ChangeOp::Update, "__comment__")
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::CommentUpdated {
        comment_id: dto.id.clone(),
        data: serde_json::json!({ "parent": dto.parent }).to_string(),
    });
    Ok(dto)
}

/// Persist a state-only change (resolve, read, mute, reaction or edit) for one
/// comment. The actor is taken from the authenticated connection, never from
/// the request body, so reaction identity cannot be spoofed (spec-182).
pub(in crate::server) fn update_comment_state(
    server: &mut WorkspaceServer,
    id: &str,
    input: CommentStateInput,
) -> Result<CommentDto, UseCaseError> {
    if input.is_empty() {
        return Err(UseCaseError::Invalid(
            "a comment state update needs at least one field".to_string(),
        ));
    }
    let existing = server
        .workspace
        .comments
        .iter()
        .find(|comment| comment.id == id)
        .cloned()
        .ok_or_else(|| UseCaseError::NotFound("comment not found".to_string()))?;
    let page_id = resolve_parent_page(server, &existing.parent)?;
    let actor = server.current_actor();
    let dto = {
        let Some(comment) = server.workspace.comments.iter_mut().find(|c| c.id == id) else {
            return Err(UseCaseError::NotFound("comment not found".to_string()));
        };
        if let Some(resolved) = input.resolved {
            comment.resolved = resolved;
        }
        if let Some(read) = input.read {
            comment.read = read;
        }
        if let Some(muted) = input.muted {
            comment.muted = muted;
        }
        if let Some(toggle) = input.reaction {
            toggle_reaction(&mut comment.reactions, &toggle.emoji, &actor);
        }
        if let Some(rich_text) = input.rich_text {
            if rich_text.is_empty() && comment.attachments.is_empty() {
                return Err(UseCaseError::Invalid(
                    "a comment needs text or an attachment".to_string(),
                ));
            }
            comment.rich_text = rich_text;
            comment.last_edited_time = now_iso();
        }
        comment.clone()
    };
    server.prepare_mutation_response(200, &dto);
    server
        .write(ChangeOp::Update, &page_id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::CommentUpdated {
        comment_id: dto.id.clone(),
        data: serde_json::json!({ "parent": dto.parent }).to_string(),
    });
    Ok(dto)
}

/// Notion keeps at most one reaction per actor per comment: the same emoji
/// removes it and a different emoji replaces it (spec-177, spec-182).
fn toggle_reaction(reactions: &mut Vec<BlockReaction>, emoji: &str, actor: &str) {
    if let Some(index) = reactions
        .iter()
        .position(|reaction| reaction.created_by.as_deref() == Some(actor))
    {
        if reactions[index].emoji == emoji {
            reactions.remove(index);
        } else {
            reactions[index].emoji = emoji.to_string();
        }
    } else {
        reactions.push(BlockReaction {
            emoji: emoji.to_string(),
            start: 0,
            end: 0,
            created_by: Some(actor.to_string()),
        });
    }
}

pub(in crate::server) fn delete_comment(
    server: &mut WorkspaceServer,
    id: &str,
) -> Result<CommentDto, UseCaseError> {
    let Some(index) = server.workspace.comments.iter().position(|c| c.id == id) else {
        return Err(UseCaseError::NotFound("comment not found".to_string()));
    };
    let comment = server.workspace.comments.remove(index);
    server.prepare_mutation_response(200, &comment);
    server
        .write(ChangeOp::Delete, "__comment__")
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::CommentDeleted {
        comment_id: comment.id.clone(),
        data: serde_json::json!({ "parent": comment.parent }).to_string(),
    });
    Ok(comment)
}

/// Validate an optional inline-comment anchor against the owning page and the
/// block text. Indices are character offsets, matching awareness positions.
fn validate_anchor(
    server: &WorkspaceServer,
    parent: &ParentDto,
    page_id: &str,
    anchor: Option<CommentAnchor>,
) -> Result<Option<CommentAnchor>, UseCaseError> {
    let Some(anchor) = anchor else {
        return Ok(None);
    };
    let ranges = anchor.all_ranges();
    if ranges.is_empty() {
        return Err(UseCaseError::Invalid(
            "anchor needs at least one range".to_string(),
        ));
    }
    if let ParentDto::Block { block_id } = parent
        && (ranges.len() > 1 || ranges[0].block_id != *block_id)
    {
        return Err(UseCaseError::Invalid(
            "a block comment anchor must stay inside its block".to_string(),
        ));
    }
    for range in &ranges {
        if range.block_id.trim().is_empty() {
            return Err(UseCaseError::Invalid(
                "anchor block_id must not be empty".to_string(),
            ));
        }
        let Some(block) = server.workspace.block(&range.block_id) else {
            return Err(UseCaseError::Invalid("anchor block not found".to_string()));
        };
        if server
            .workspace
            .page_id_for_block(&range.block_id)
            .as_deref()
            != Some(page_id)
        {
            return Err(UseCaseError::Invalid(
                "anchor block does not belong to the comment page".to_string(),
            ));
        }
        let length = block.text.chars().count();
        if range.start > range.end || range.end > length {
            return Err(UseCaseError::Invalid(format!(
                "anchor range must be within 0..={length}"
            )));
        }
    }
    let first = &ranges[0];
    Ok(Some(CommentAnchor {
        block_id: first.block_id.clone(),
        start: first.start,
        end: first.end,
        ranges,
    }))
}

fn resolve_parent_page(
    server: &WorkspaceServer,
    parent: &ParentDto,
) -> Result<String, UseCaseError> {
    match parent {
        ParentDto::Page { page_id } if server.workspace.page_or_row(page_id).is_some() => {
            Ok(page_id.clone())
        }
        ParentDto::Block { block_id } if server.workspace.block(block_id).is_some() => Ok(server
            .workspace
            .page_id_for_block(block_id)
            .unwrap_or_else(|| "__comment__".to_string())),
        _ => Err(UseCaseError::Invalid(
            "comment parent page or block not found".to_string(),
        )),
    }
}

fn resolve_attachments(
    server: &WorkspaceServer,
    inputs: &[AttachmentInput],
) -> Result<Vec<CommentAttachment>, UseCaseError> {
    inputs
        .iter()
        .map(|input| comment_attachment(server, input).map_err(UseCaseError::Invalid))
        .collect()
}

fn comment_attachment(
    server: &WorkspaceServer,
    input: &AttachmentInput,
) -> Result<CommentAttachment, String> {
    let upload = server
        .workspace
        .file_uploads
        .iter()
        .find(|upload| upload.id == input.file_upload_id)
        .ok_or_else(|| "file upload not found".to_string())?;
    if upload.status != UploadStatus::Uploaded {
        return Err("file upload is not uploaded".to_string());
    }
    Ok(CommentAttachment {
        category: category_for_filename(upload.filename.as_deref()),
        file: FileObject::File {
            url: format!("local://file_uploads/{}", upload.id),
            expiry_time: None,
        },
    })
}

fn resolve_display_name(
    server: &WorkspaceServer,
    display: &CommentDisplayName,
) -> CommentDisplayNameDto {
    match display {
        CommentDisplayName::Connection => CommentDisplayNameDto {
            r#type: "connection".to_string(),
            resolved_name: "Connection".to_string(),
        },
        CommentDisplayName::User => {
            let name = server
                .collab
                .members
                .iter()
                .find(|member| member.id == server.current_actor())
                .map(|member| member.name.clone())
                .unwrap_or_else(|| "User".to_string());
            CommentDisplayNameDto {
                r#type: "user".to_string(),
                resolved_name: name,
            }
        }
        CommentDisplayName::Custom { name } => CommentDisplayNameDto {
            r#type: "custom".to_string(),
            resolved_name: name.clone(),
        },
    }
}

fn category_for_filename(name: Option<&str>) -> String {
    let extension = name
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "heic" | "bmp" | "tif" | "tiff" => {
            "image"
        }
        "pdf" => "pdf",
        "mp4" | "mov" | "webm" | "mkv" => "video",
        "mp3" | "wav" | "ogg" | "oga" | "m4a" => "audio",
        _ => "productivity",
    }
    .to_string()
}
