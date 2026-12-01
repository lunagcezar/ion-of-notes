//! Comments, users and file-upload tests (spec-035).

mod common;

use common::{data, list_data, v2_request, v2_request_as};
use ion_of_notes::client::Client;
use ion_of_notes::model::{
    AttachmentInput, CommentAnchor, CommentDisplayName, CommentDto, CommentInput, CommentRange,
    CommentReactionToggle, CommentStateInput, FileObject, FileUpload, FileUploadInput, ParentDto,
    RichText, UploadStatus, UserDto, UserType, Workspace,
};
use ion_of_notes::server::{
    Capability, Connection, ListResponse, Method, RequestTransport, WorkspaceServer,
};

fn upload(server: &mut WorkspaceServer, filename: &str) -> String {
    server.use_uploads_dir(common::temp_dir("uploads"));
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/file_uploads",
        Some(
            serde_json::to_string(&FileUploadInput {
                filename: Some(filename.to_string()),
                content_type: Some("image/png".to_string()),
                content_length: None,
                page_id: None,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(response.status, 201);
    let upload: FileUpload = data(&response);
    assert_eq!(upload.status, UploadStatus::Pending);

    let response = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/file_uploads/{}/send", upload.id),
        Some("file bytes".to_string()),
    ));
    assert_eq!(response.status, 200);
    let upload: FileUpload = data(&response);
    assert_eq!(upload.status, UploadStatus::Uploaded);
    upload.id
}

fn comment_input(parent: ParentDto, text: &str) -> CommentInput {
    CommentInput {
        parent,
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text(text)],
        attachments: Vec::new(),
        display_name: Some(CommentDisplayName::Custom {
            name: "Test bot".to_string(),
        }),
    }
}

#[test]
fn local_client_can_comment_on_a_block_without_a_token() {
    let server = WorkspaceServer::new(Workspace::seed("local-comments"));
    let mut client = Client::new(server);
    let input = CommentInput {
        parent: ParentDto::Block {
            block_id: "h2".to_string(),
        },
        discussion_id: None,
        property_id: None,
        anchor: Some(CommentAnchor {
            block_id: "h2".to_string(),
            start: 0,
            end: 4,
            ranges: vec![CommentRange {
                block_id: "h2".to_string(),
                start: 0,
                end: 4,
            }],
        }),
        rich_text: vec![RichText::text("Local inline")],
        attachments: Vec::new(),
        display_name: Some(CommentDisplayName::Custom {
            name: "Local user".to_string(),
        }),
    };
    let comment = client
        .create_comment_v2(&input)
        .expect("a local NoAuthStore server resolves the owner without a token");
    assert_eq!(
        comment.parent,
        ParentDto::Block {
            block_id: "h2".to_string()
        }
    );
    assert_eq!(client.list_comments_v2(None, Some("h2")).unwrap().len(), 1);
}

#[test]
fn comment_anchor_is_validated_against_the_block_text() {
    let mut server = WorkspaceServer::new(Workspace::seed("anchors"));
    let mut input = comment_input(
        ParentDto::Block {
            block_id: "h2".to_string(),
        },
        "Inline note",
    );
    input.anchor = Some(CommentAnchor {
        block_id: "h2".to_string(),
        start: 0,
        end: 4,
        ranges: Vec::new(),
    });
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 201);
    let comment: CommentDto = data(&response);
    assert_eq!(
        comment.anchor,
        Some(CommentAnchor {
            block_id: "h2".to_string(),
            start: 0,
            end: 4,
            ranges: vec![CommentRange {
                block_id: "h2".to_string(),
                start: 0,
                end: 4,
            }],
        })
    );

    input.anchor = Some(CommentAnchor {
        block_id: "h2".to_string(),
        start: 2,
        end: 999,
        ranges: Vec::new(),
    });
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 400);

    // The anchor block must belong to the page named by the parent.
    let mut cross_page = comment_input(
        ParentDto::Page {
            page_id: "p-home".to_string(),
        },
        "Wrong block",
    );
    cross_page.anchor = Some(CommentAnchor {
        block_id: "s1".to_string(),
        start: 0,
        end: 1,
        ranges: Vec::new(),
    });
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&cross_page).unwrap()),
    ));
    assert_eq!(response.status, 400);
}

#[test]
fn comment_roundtrip_with_attachment() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    let upload_id = upload(&mut server, "note.png");
    let mut input = comment_input(
        ParentDto::Page {
            page_id: "p-home".to_string(),
        },
        "Hello comment",
    );
    input.attachments = vec![AttachmentInput {
        file_upload_id: upload_id,
    }];

    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 201);
    let comment: CommentDto = data(&response);
    assert_eq!(comment.object, "comment");
    assert_eq!(
        comment.parent,
        ParentDto::Page {
            page_id: "p-home".to_string()
        }
    );
    assert_eq!(comment.attachments.len(), 1);
    assert_eq!(comment.attachments[0].category, "image");
    assert!(matches!(
        comment.attachments[0].file,
        FileObject::File { .. }
    ));
    assert_eq!(
        comment
            .display_name
            .as_ref()
            .map(|name| name.resolved_name.as_str()),
        Some("Test bot")
    );

    let response = server.handle(&v2_request(
        Method::Get,
        &format!("/api/v2/comments/{}", comment.id),
        None,
    ));
    assert_eq!(response.status, 200);
    let fetched: CommentDto = data(&response);
    assert_eq!(fetched.id, comment.id);
}

#[test]
fn comment_can_target_a_block() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    let input = comment_input(
        ParentDto::Block {
            block_id: "h1".to_string(),
        },
        "Block comment",
    );
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 201);
    let comment: CommentDto = data(&response);
    assert_eq!(
        comment.parent,
        ParentDto::Block {
            block_id: "h1".to_string()
        }
    );
}

#[test]
fn comments_are_paginated_and_deletable() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    for text in ["First", "Second"] {
        let input = comment_input(
            ParentDto::Page {
                page_id: "p-home".to_string(),
            },
            text,
        );
        let response = server.handle(&v2_request(
            Method::Post,
            "/api/v2/comments",
            Some(serde_json::to_string(&input).unwrap()),
        ));
        assert_eq!(response.status, 201);
    }

    let response = server.handle(&v2_request(
        Method::Get,
        "/api/v2/comments?page=p-home&page_size=1",
        None,
    ));
    assert_eq!(response.status, 200);
    let first: ListResponse<CommentDto> = list_data(&response);
    assert_eq!(first.results.len(), 1);
    assert!(first.has_more);

    let response = server.handle(&v2_request(
        Method::Get,
        &format!(
            "/api/v2/comments?page=p-home&page_size=1&start_cursor={}",
            first.next_cursor.unwrap()
        ),
        None,
    ));
    let second: ListResponse<CommentDto> = list_data(&response);
    assert_eq!(second.results.len(), 1);

    let id = first.results[0].id.clone();
    let response = server.handle(&v2_request(
        Method::Delete,
        &format!("/api/v2/comments/{id}"),
        None,
    ));
    assert_eq!(response.status, 200);
    let response = server.handle(&v2_request(
        Method::Get,
        &format!("/api/v2/comments/{id}"),
        None,
    ));
    assert_eq!(response.status, 404);
}

#[test]
fn comment_rejects_pending_attachments_and_too_many() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/file_uploads",
        Some(
            serde_json::to_string(&FileUploadInput {
                filename: Some("pending.txt".to_string()),
                content_type: None,
                content_length: None,
                page_id: None,
            })
            .unwrap(),
        ),
    ));
    let pending: FileUpload = data(&response);
    let mut input = comment_input(
        ParentDto::Page {
            page_id: "p-home".to_string(),
        },
        "Pending",
    );
    input.attachments = vec![AttachmentInput {
        file_upload_id: pending.id,
    }];
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 400);

    let upload_id = upload(&mut server, "a.txt");
    input.attachments = (0..4)
        .map(|_| AttachmentInput {
            file_upload_id: upload_id.clone(),
        })
        .collect();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 400);
}

#[test]
fn comment_requires_a_valid_parent() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    let input = comment_input(
        ParentDto::Page {
            page_id: "missing".to_string(),
        },
        "Orphan",
    );
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 400);
}

#[test]
fn users_respect_user_info_capabilities() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    let response = server.handle(&v2_request(Method::Get, "/api/v2/users", None));
    let users: Vec<UserDto> = data(&response);
    let owner = users.iter().find(|user| user.id == "m-owner").unwrap();
    assert_eq!(owner.r#type, Some(UserType::Person));
    assert_eq!(
        owner
            .person
            .as_ref()
            .and_then(|person| person.email.as_deref()),
        Some("owner@workspace.local")
    );
    assert!(users.iter().any(|user| user.r#type == Some(UserType::Bot)));

    server.register_connection(Connection::new(
        "no-info",
        "no-info-token",
        "m-owner",
        "local-workspace",
        [Capability::ReadContent, Capability::UserInfoNone],
    ));
    let response = server.handle(&v2_request_as(
        "no-info-token",
        Method::Get,
        "/api/v2/users",
        None,
    ));
    let users: Vec<UserDto> = data(&response);
    let owner = users.iter().find(|user| user.id == "m-owner").unwrap();
    assert_eq!(owner.name, None);
    assert!(owner.person.is_none());

    server.register_connection(Connection::new(
        "no-email",
        "no-email-token",
        "m-owner",
        "local-workspace",
        [Capability::ReadContent, Capability::UserInfoWithoutEmail],
    ));
    let response = server.handle(&v2_request_as(
        "no-email-token",
        Method::Get,
        "/api/v2/users",
        None,
    ));
    let users: Vec<UserDto> = data(&response);
    let owner = users.iter().find(|user| user.id == "m-owner").unwrap();
    assert_eq!(owner.name.as_deref(), Some("Workspace Owner"));
    assert_eq!(
        owner
            .person
            .as_ref()
            .and_then(|person| person.email.as_deref()),
        None
    );
}

#[test]
fn file_upload_lifecycle_and_listing() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    server.use_uploads_dir(common::temp_dir("uploads"));
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/file_uploads",
        Some(
            serde_json::to_string(&FileUploadInput {
                filename: Some("doc.pdf".to_string()),
                content_type: Some("application/pdf".to_string()),
                content_length: None,
                page_id: None,
            })
            .unwrap(),
        ),
    ));
    let pending: FileUpload = data(&response);
    assert_eq!(pending.status, UploadStatus::Pending);
    assert!(pending.upload_url.is_some());

    let response = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/file_uploads/{}/send", pending.id),
        Some("pdf bytes".to_string()),
    ));
    let uploaded: FileUpload = data(&response);
    assert_eq!(uploaded.status, UploadStatus::Uploaded);
    assert!(uploaded.upload_url.is_none());
    assert_eq!(uploaded.content_length, Some(9));

    let response = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/file_uploads/{}/complete", pending.id),
        None,
    ));
    assert_eq!(response.status, 200);
    let completed: FileUpload = data(&response);
    assert_eq!(completed.status, UploadStatus::Uploaded);
    assert_eq!(completed.content_length, Some(9));

    let response = server.handle(&v2_request(
        Method::Get,
        "/api/v2/file_uploads?page_size=1",
        None,
    ));
    let list: ListResponse<FileUpload> = list_data(&response);
    assert_eq!(list.results.len(), 1);
    assert!(!list.has_more);
}

#[test]
fn client_comment_and_upload_roundtrip() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    server.use_uploads_dir(common::temp_dir("uploads"));
    let mut client = Client::with_token(server, "owner-token");
    let upload = client
        .create_file_upload_v2(&FileUploadInput {
            filename: Some("client.txt".to_string()),
            content_type: Some("text/plain".to_string()),
            content_length: None,
            page_id: None,
        })
        .unwrap();
    let uploaded = client.send_file_upload_v2(&upload.id, "hello").unwrap();
    assert_eq!(uploaded.status, UploadStatus::Uploaded);

    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".to_string(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Client comment")],
        attachments: vec![AttachmentInput {
            file_upload_id: uploaded.id,
        }],
        display_name: None,
    };
    let comment = client.create_comment_v2(&input).unwrap();
    assert_eq!(client.get_comment_v2(&comment.id).unwrap().id, comment.id);
    assert_eq!(
        client.list_comments_v2(Some("p-home"), None).unwrap().len(),
        1
    );
    client.delete_comment_v2(&comment.id).unwrap();
}

#[test]
fn client_binary_upload_preserves_the_body() {
    let mut server = WorkspaceServer::new(Workspace::seed("x"));
    server.use_uploads_dir(common::temp_dir("uploads-binary"));
    let mut client = Client::with_token(server, "owner-token");
    let upload = client
        .create_file_upload_v2(&FileUploadInput {
            filename: Some("image.bin".to_string()),
            content_type: Some("application/octet-stream".to_string()),
            content_length: Some(4),
            page_id: None,
        })
        .unwrap();
    let uploaded = client
        .send_file_upload_bytes_v2(&upload.id, &[0xff, 0x00, 0xfe, 0x7f])
        .unwrap();
    assert_eq!(uploaded.status, UploadStatus::Uploaded);
    assert_eq!(uploaded.content_length, Some(4));
}

#[test]
fn upload_limits_and_expired_pending_files_are_pruned() {
    let mut server = WorkspaceServer::new(Workspace::seed("upload-limits"));
    server.use_uploads_dir(common::temp_dir("upload-limits"));
    server.configure_upload_limits(4, 10);

    let body = serde_json::to_string(&FileUploadInput {
        filename: Some("big.txt".to_string()),
        content_type: Some("text/plain".to_string()),
        content_length: None,
        page_id: None,
    })
    .unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/file_uploads",
        Some(body),
    ));
    let upload: FileUpload = data(&response);
    let response = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/file_uploads/{}/send", upload.id),
        Some("12345".to_string()),
    ));
    assert_eq!(response.status, 400, "{}", response.body);

    server.configure_upload_limits(10, 10);
    let response = server.handle(&v2_request(
        Method::Post,
        &format!("/api/v2/file_uploads/{}/send", upload.id),
        Some("12345678".to_string()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    assert_eq!(server.upload_usage(), 8);

    let body = serde_json::to_string(&FileUploadInput {
        filename: Some("expired.txt".to_string()),
        content_type: Some("text/plain".to_string()),
        content_length: None,
        page_id: None,
    })
    .unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/file_uploads",
        Some(body),
    ));
    let expired: FileUpload = data(&response);
    if let Some(slot) = server
        .workspace
        .file_uploads
        .iter_mut()
        .find(|upload| upload.id == expired.id)
    {
        slot.expiry_time = Some("2000-01-01T00:00:00Z".to_string());
    }
    server.configure_upload_limits(10, 100);
    server
        .store_upload_content(&expired.id, b"stale")
        .expect("stale file");
    assert!(server.prune_uploads());
    assert!(
        !server
            .workspace
            .file_uploads
            .iter()
            .any(|upload| upload.id == expired.id)
    );
    assert!(server.upload_content_len(&expired.id).is_none());
}

#[test]
fn comment_state_updates_persist_resolve_read_mute_reaction_and_edit() {
    let mut client = Client::new(WorkspaceServer::new(Workspace::seed("comment-state")));
    let comment = client
        .create_comment_v2(&comment_input(
            ParentDto::Page {
                page_id: "p-home".to_string(),
            },
            "Original",
        ))
        .unwrap();
    let updated = client
        .update_comment_state_v2(
            &comment.id,
            &CommentStateInput {
                resolved: Some(true),
                read: Some(true),
                muted: Some(true),
                reaction: Some(CommentReactionToggle {
                    emoji: "👍".to_string(),
                }),
                rich_text: Some(vec![RichText::text("Edited")]),
            },
        )
        .unwrap();
    assert!(updated.resolved && updated.read && updated.muted);
    assert_eq!(updated.reactions.len(), 1);
    assert_eq!(
        updated.reactions[0].created_by.as_deref(),
        Some("m-owner"),
        "reaction ownership comes from the authenticated actor"
    );
    assert_eq!(updated.rich_text, vec![RichText::text("Edited")]);

    let reloaded = client.get_comment_v2(&comment.id).unwrap();
    assert!(reloaded.resolved && reloaded.read && reloaded.muted);
    assert_eq!(reloaded.rich_text, vec![RichText::text("Edited")]);

    let cleared = client
        .update_comment_state_v2(
            &comment.id,
            &CommentStateInput {
                reaction: Some(CommentReactionToggle {
                    emoji: "👍".to_string(),
                }),
                ..CommentStateInput::default()
            },
        )
        .unwrap();
    assert!(cleared.reactions.is_empty(), "the same emoji removes it");
}

#[test]
fn comment_state_update_rejects_an_empty_body() {
    let mut client = Client::new(WorkspaceServer::new(Workspace::seed("comment-state")));
    let comment = client
        .create_comment_v2(&comment_input(
            ParentDto::Page {
                page_id: "p-home".to_string(),
            },
            "Original",
        ))
        .unwrap();
    let error = client
        .update_comment_state_v2(&comment.id, &CommentStateInput::default())
        .unwrap_err();
    match error {
        ion_of_notes::client::ClientError::Api(api) => assert_eq!(api.status, 400),
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[test]
fn a_comment_accepts_an_attachment_without_text() {
    let mut server = WorkspaceServer::new(Workspace::seed("attachment-only"));
    let upload_id = upload(&mut server, "only.png");
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".to_string(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: Vec::new(),
        attachments: vec![AttachmentInput {
            file_upload_id: upload_id,
        }],
        display_name: None,
    };
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let comment: CommentDto = data(&response);
    assert!(comment.rich_text.is_empty());
    assert_eq!(comment.attachments.len(), 1);
}

#[test]
fn page_and_block_text_edits_rebase_comment_anchors_on_the_server() {
    let mut client = Client::new(WorkspaceServer::new(Workspace::seed("anchor-rebase")));
    let mut input = comment_input(
        ParentDto::Block {
            block_id: "h3".to_string(),
        },
        "Anchored range",
    );
    input.anchor = Some(CommentAnchor {
        block_id: "h3".to_string(),
        start: 2,
        end: 4,
        ranges: Vec::new(),
    });
    let comment = client.create_comment_v2(&input).unwrap();

    let mut page = client.get_page("p-home").unwrap();
    let before = page
        .blocks
        .iter()
        .find(|block| block.id == "h3")
        .unwrap()
        .text
        .clone();
    page.blocks
        .iter_mut()
        .find(|block| block.id == "h3")
        .unwrap()
        .text = format!("X{before}");
    client.update_page(&page).unwrap();
    let updated = client.get_comment_v2(&comment.id).unwrap();
    let anchor = updated.anchor.unwrap();
    assert_eq!((anchor.start, anchor.end), (3, 5));

    let current = client.get_block_v2("h3").unwrap();
    let text = current
        .rich_text
        .iter()
        .map(RichText::plain_text)
        .collect::<String>();
    let input = ion_of_notes::model::BlockInput {
        r#type: String::new(),
        rich_text: Vec::new(),
        text: Some(format!("Y{text}")),
        checked: false,
        collapsed: false,
        table_width: None,
        has_column_header: false,
        has_row_header: false,
        cells: Vec::new(),
        child_page_title: None,
        children: Vec::new(),
        unsupported_type: None,
    };
    client.update_block_v2("h3", &input).unwrap();
    let updated = client.get_comment_v2(&comment.id).unwrap();
    let anchor = updated.anchor.unwrap();
    assert_eq!((anchor.start, anchor.end), (4, 6));
}
