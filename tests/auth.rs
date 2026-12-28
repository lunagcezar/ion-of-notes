//! Session authentication tests (spec-039).

mod common;

use ion_of_notes::auth::{
    Account, AuthStore, LoginInput, MemoryAuthStore, Session, SessionInfo, SessionResponse,
    hash_password, hash_token, new_session_token, read_password_file, verify_password,
};
use ion_of_notes::collab::{CollabState, Role};
use ion_of_notes::model::{Workspace, now_iso};
use ion_of_notes::server::{ApiError, ApiResponse, Method, RequestTransport, WorkspaceServer};
use ion_of_notes::store::{CollabStore, NoCollabStore, NoStore, SqliteStore};

fn owner_account(collab: &CollabState, password: &str) -> Account {
    let owner = collab
        .members
        .iter()
        .find(|member| member.role == Role::Owner)
        .expect("seed owner");
    Account {
        id: format!("account-{}", owner.id),
        member_id: owner.id.clone(),
        email: owner.email.to_lowercase(),
        password_hash: hash_password(password).expect("hash"),
        created_at: now_iso(),
    }
}

fn server_with_account() -> (WorkspaceServer, MemoryAuthStore) {
    let workspace = Workspace::seed("auth-tests");
    let collab = CollabState::new();
    let store = MemoryAuthStore::default();
    store
        .upsert_account(&owner_account(&collab, "secret"))
        .expect("seed account");
    let server = WorkspaceServer::with_stores_and_auth(
        workspace,
        collab,
        NoStore,
        NoCollabStore,
        store.clone(),
    );
    (server, store)
}

fn login(server: &mut WorkspaceServer, email: &str, password: &str) -> ApiResponse {
    let body = serde_json::to_string(&LoginInput {
        email: email.to_string(),
        password: password.to_string(),
    })
    .unwrap();
    server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/login",
        Some(body),
    ))
}

#[test]
fn email_test_queues_only_for_the_signed_in_account_and_reports_acceptance() {
    let (mut server, _) = server_with_account();
    let session: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let path = "/api/v2/auth/account/email-test";
    assert_eq!(
        server
            .handle(&common::v2_request(Method::Post, path, None))
            .status,
        401
    );
    let post = common::v2_request_as(&session.token, Method::Post, path, None);
    assert_eq!(server.handle(&post).status, 409);
    let (sender, receiver) = std::sync::mpsc::sync_channel(2);
    server.set_notification_email_queue(sender);
    let forged = common::v2_request_as(
        &session.token,
        Method::Post,
        path,
        Some(r#"{"to":"external@example.com"}"#.into()),
    );
    assert_eq!(server.handle(&forged).status, 400);
    assert!(receiver.try_recv().is_err());
    let response = server.handle(&post);
    assert_eq!(response.status, 202, "{}", response.body);
    let queued: serde_json::Value = common::data(&response);
    assert_eq!(queued, "queued");
    let notice = receiver.try_recv().unwrap();
    assert_eq!(notice.recipient, session.email);
    assert_eq!(server.handle(&post).status, 429);
    assert!(receiver.try_recv().is_err());
    notice.finish_test(ion_of_notes::auth::EmailTestStatus::Accepted);
    let profile: serde_json::Value = common::data(&server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/auth/account",
        None,
    )));
    assert_eq!(profile["email_test"], "accepted");
    assert_eq!(profile["email_notifications"], false);
}

fn error(response: &ApiResponse) -> ApiError {
    serde_json::from_str(&response.body).expect("structured error")
}

#[test]
fn push_subscription_uses_an_authenticated_session_and_rejects_private_endpoints() {
    let (mut server, auth) = server_with_account();
    server.collab.members[1].role = Role::Member;
    let guest = server.collab.members[1].clone();
    auth.upsert_account(&Account {
        id: "push-writer".into(),
        member_id: guest.id,
        email: guest.email.clone(),
        password_hash: hash_password("guest-secret").unwrap(),
        created_at: now_iso(),
    })
    .unwrap();
    let session: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let response = server.handle(&common::v2_request_as(
        &session.token,
        Method::Post,
        "/api/v2/auth/push",
        Some(
            serde_json::json!({
                "endpoint": "https://127.0.0.1/private",
                "keys": {"auth": "invalid", "p256dh": "invalid"}
            })
            .to_string(),
        ),
    ));
    assert_eq!(response.status, 400);
    let settings = server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/auth/push",
        None,
    ));
    let status: serde_json::Value = common::data(&settings);
    assert!(status["public_key"].is_null());

    let writer: SessionResponse = common::data(&login(&mut server, &guest.email, "guest-secret"));
    let (send, receive) = std::sync::mpsc::sync_channel(4);
    let key = webpush::VapidKey::generate();
    server.set_browser_push_queue(key.public_key().into(), send);
    let browser = webpush::UserAgent::generate();
    let subscription = browser.subscription("https://fcm.googleapis.com/fcm/send/test");
    let registered = server.handle(&common::v2_request_as(
        &session.token,
        Method::Post,
        "/api/v2/auth/push",
        Some(serde_json::to_string(&subscription).unwrap()),
    ));
    assert_eq!(registered.status, 200, "{}", registered.body);
    let mention = serde_json::json!({
        "parent": { "type": "page_id", "page_id": "p-home" },
        "rich_text": [{
            "type": "mention", "mention": { "type": "user", "id": session.member_id },
            "annotations": ion_of_notes::model::Annotations::default(), "plain_text": "@owner"
        }]
    })
    .to_string();
    let post = |server: &mut WorkspaceServer| {
        server.handle(&common::v2_request_as(
            &writer.token,
            Method::Post,
            "/api/v2/comments",
            Some(mention.clone()),
        ))
    };
    assert_eq!(post(&mut server).status, 201);
    assert_eq!(receive.try_recv().unwrap().1, "p-home");
    assert_eq!(
        server
            .handle(&common::v2_request_as(
                &session.token,
                Method::Delete,
                "/api/v2/auth/push",
                None,
            ))
            .status,
        200
    );
    assert_eq!(post(&mut server).status, 201);
    assert!(receive.try_recv().is_err());
}

#[test]
fn email_activity_requires_opt_in_and_an_authorized_relevant_comment() {
    let (mut server, auth) = server_with_account();
    server.collab.members[1].role = Role::Member;
    let guest = server.collab().members[1].clone();
    auth.upsert_account(&Account {
        id: "account-guest".into(),
        member_id: guest.id.clone(),
        email: guest.email.clone(),
        password_hash: hash_password("guest-secret").unwrap(),
        created_at: now_iso(),
    })
    .unwrap();
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let guest_session: SessionResponse =
        common::data(&login(&mut server, &guest.email, "guest-secret"));
    let (sender, emails) = std::sync::mpsc::sync_channel(8);
    server.set_notification_email_queue(sender);
    let update = |server: &mut WorkspaceServer, enabled| {
        server.handle(&common::v2_request_as(
            &owner.token,
            Method::Patch,
            "/api/v2/auth/account",
            Some(serde_json::json!({ "email_notifications": enabled }).to_string()),
        ))
    };
    let comment = |server: &mut WorkspaceServer, mention| {
        let rich_text = if mention {
            serde_json::json!([{
                "type": "mention", "mention": { "type": "user", "id": owner.member_id },
                "annotations": ion_of_notes::model::Annotations::default(), "plain_text": "@owner"
            }])
        } else {
            serde_json::json!([ion_of_notes::model::RichText::text("A comment")])
        };
        let response = server.handle(&common::v2_request_as(
            &guest_session.token,
            Method::Post,
            "/api/v2/comments",
            Some(
                serde_json::json!({
                "parent": { "type": "page_id", "page_id": "p-home" }, "rich_text": rich_text
                })
                .to_string(),
            ),
        ));
        assert_eq!(response.status, 201, "{}", response.body);
    };
    comment(&mut server, true);
    assert!(emails.try_recv().is_err());
    assert_eq!(update(&mut server, true).status, 200);
    comment(&mut server, false);
    assert!(emails.try_recv().is_err());
    comment(&mut server, true);
    assert_eq!(emails.try_recv().unwrap().recipient, owner.email);
    assert_eq!(update(&mut server, false).status, 200);
    comment(&mut server, true);
    assert!(emails.try_recv().is_err());
}

#[test]
fn weekly_digest_filters_activity_and_keeps_a_stable_retry_across_restart() {
    use ion_of_notes::auth::AccountProfile;
    use ion_of_notes::collab::{Access, Change, ChangeOp, Share};
    use jiff::{SignedDuration as Duration, Timestamp};

    let database = common::temp_path("weekly-digest", "sqlite3");
    let store = SqliteStore::open(&database).unwrap();
    let collab = CollabState::new();
    let guest = collab.members[1].clone();
    store
        .upsert_account(&Account {
            id: "digest-member".into(),
            member_id: guest.id.clone(),
            email: guest.email.clone(),
            password_hash: hash_password("guest-secret").unwrap(),
            created_at: now_iso(),
        })
        .unwrap();
    let mut workspace = Workspace::seed("weekly-digest");
    let mut authored = ion_of_notes::model::Page::new("guest-page", "Guest page", "");
    authored.created_by = guest.id.clone();
    workspace.add_page(authored).unwrap();
    let make_server_for = |workspace: Workspace, collab| {
        WorkspaceServer::with_stores_and_auth(
            workspace,
            collab,
            store.clone(),
            store.clone(),
            store.clone(),
        )
    };
    let make_server = |collab| make_server_for(workspace.clone(), collab);
    let mut server = make_server(collab);
    let session: SessionResponse = common::data(&login(&mut server, &guest.email, "guest-secret"));
    let update = |server: &mut WorkspaceServer, enabled| {
        server.handle(&common::v2_request_as(
            &session.token,
            Method::Patch,
            "/api/v2/auth/account",
            Some(serde_json::json!({ "weekly_digest": enabled }).to_string()),
        ))
    };
    assert_eq!(update(&mut server, true).status, 409);
    let (sender, _mail) = std::sync::mpsc::sync_channel(2);
    server.set_notification_email_queue(sender);
    assert_eq!(update(&mut server, true).status, 200);
    assert_eq!(update(&mut server, true).status, 200);
    let follow = server.handle(&common::v2_request_as(
        &session.token,
        Method::Patch,
        "/api/v2/auth/account",
        Some(
            serde_json::json!({
                "page_update_digest": true,
                "page_follow": { "page_id": "p-home", "enabled": true }
            })
            .to_string(),
        ),
    ));
    assert_eq!(follow.status, 200);
    let profile: AccountProfile = common::data(&server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/auth/account",
        None,
    )));
    assert!(profile.weekly_digest);
    assert!(profile.page_update_digest);
    assert_eq!(profile.followed_pages, ["p-home"]);
    assert!(!profile.email_notifications);

    let due = "2026-12-14T08:00:00Z".parse::<Timestamp>().unwrap();
    let mut fixture = serde_json::to_value(store.load_collab().unwrap().unwrap()).unwrap();
    fixture["weekly_digests"][&guest.id] = serde_json::json!({
        "start": (due - Duration::from_hours(6 * 24)).as_second(), "due": due.as_second(),
    });
    fixture["page_update_digests"][&guest.id] = fixture["weekly_digests"][&guest.id].clone();
    let mut collab: CollabState = serde_json::from_value(fixture).unwrap();
    collab.shares = ["p-home", "p-projects", "guest-page"]
        .into_iter()
        .map(|page| Share {
            page_id: page.into(),
            subject: guest.id.clone(),
            access: Access::View,
        })
        .collect();
    let entry = |seq, page: &str, actor: &str| Change {
        seq,
        page_id: page.into(),
        actor: actor.into(),
        op: ChangeOp::Update,
        occurred_at: Some((due - Duration::from_hours(1)).as_second()),
    };
    collab.changes = [
        entry(1, "p-home", "m-owner"),
        entry(2, "p-home", "m-owner"),
        entry(3, "p-home", &guest.id),
        entry(4, "p-tasks", "m-owner"),
        entry(5, "p-projects", "m-owner"),
        entry(6, "guest-page", "m-owner"),
    ]
    .into();
    let mut disabled = workspace.clone();
    disabled.settings.allow_workspace_digest = false;
    disabled.settings.allow_page_update_digest = false;
    assert!(
        make_server_for(disabled.clone(), collab.clone())
            .claim_page_update_digest(due)
            .unwrap()
            .is_none()
    );
    assert!(
        make_server_for(disabled, collab.clone())
            .claim_weekly_digest(due)
            .unwrap()
            .is_none()
    );
    let mut server = make_server(collab);
    assert!(
        server
            .claim_weekly_digest(due - Duration::from_secs(1))
            .unwrap()
            .is_none()
    );
    let first = server.claim_weekly_digest(due).unwrap().unwrap();
    assert_eq!(first.recipient, guest.email);
    assert_eq!(first.updated_pages, 3);
    let pages = server.claim_page_update_digest(due).unwrap().unwrap();
    assert_eq!(pages.updated_pages, 2);
    assert_ne!(pages.idempotency_key, first.idempotency_key);
    server.complete_weekly_digest(&pages).unwrap();

    assert!(server.claim_weekly_digest(due).unwrap().is_none());
    drop(server);

    let mut server = make_server(store.load_collab().unwrap().unwrap());
    let retry = server
        .claim_weekly_digest(due + Duration::from_mins(5))
        .unwrap()
        .unwrap();
    assert_eq!(retry.idempotency_key, first.idempotency_key);
    assert_eq!(retry.updated_pages, first.updated_pages);
    server.complete_weekly_digest(&retry).unwrap();
    assert!(
        server
            .claim_weekly_digest(due + Duration::from_hours(1))
            .unwrap()
            .is_none()
    );
    assert!(
        server
            .claim_weekly_digest(due + Duration::from_hours(7 * 24))
            .unwrap()
            .is_none()
    );
    assert_eq!(update(&mut server, false).status, 200);
    let profile: AccountProfile = common::data(&server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/auth/account",
        None,
    )));
    assert!(!profile.weekly_digest);
    drop(server);
    drop(store);
    let _ = std::fs::remove_file(database);
}

#[test]
fn account_settings_confirm_deletion_and_revoke_only_the_callers_sessions() {
    let database = common::temp_path("account-settings", "sqlite3");
    let mut collab = CollabState::new();
    collab.shares.clear();
    collab.shares.push(ion_of_notes::collab::Share {
        page_id: "p-home".into(),
        subject: "Sam Lee".into(),
        access: ion_of_notes::collab::Access::Full,
    });
    let store = SqliteStore::open(&database).expect("open account store");
    store.persist_collab(&collab).expect("seed members");
    store
        .upsert_account(&owner_account(&collab, "secret"))
        .unwrap();
    let guest = &collab.members[1];
    let email = guest.email.clone();
    store
        .upsert_account(&Account {
            id: "account-guest".into(),
            member_id: guest.id.clone(),
            email: email.clone(),
            password_hash: hash_password("guest-secret").unwrap(),
            created_at: now_iso(),
        })
        .unwrap();
    let mut server = WorkspaceServer::with_stores_and_auth(
        Workspace::seed("account-settings"),
        collab,
        store.clone(),
        store.clone(),
        store.clone(),
    );
    let first: SessionResponse = common::data(&login(&mut server, &email, "guest-secret"));
    let second: SessionResponse = common::data(&login(&mut server, &email, "guest-secret"));
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let mut account = |token: &str, method, path, body: Option<serde_json::Value>| {
        server.handle(&common::v2_request_as(
            token,
            method,
            path,
            body.map(|value| value.to_string()),
        ))
    };
    let path = "/api/v2/auth/account";
    let profile = account(&first.token, Method::Get, path, None);
    assert_eq!(profile.status, 200);
    let profile: ion_of_notes::auth::AccountProfile = common::data(&profile);
    assert_eq!(profile.sessions.len(), 2);
    let other = profile
        .sessions
        .iter()
        .find(|session| !session.current)
        .unwrap();
    assert_eq!(
        account(
            &first.token,
            Method::Post,
            "/api/v2/auth/account/sessions",
            Some(serde_json::json!({ "session_id": other.id })),
        )
        .status,
        200
    );
    assert_eq!(account(&second.token, Method::Get, path, None).status, 401);
    assert_eq!(account(&first.token, Method::Get, path, None).status, 200);
    assert_eq!(
        account(
            &first.token,
            Method::Patch,
            path,
            Some(serde_json::json!({
                "name": "Sam Lee"
            }))
        )
        .status,
        200
    );
    let profile = account(&first.token, Method::Get, path, None);
    assert_eq!(
        common::data::<serde_json::Value>(&profile)["name"],
        "Sam Lee"
    );
    assert_eq!(
        account(&first.token, Method::Get, "/api/v2/pages/p-home", None).status,
        403
    );
    let confirmation = |email: &str| Some(serde_json::json!({ "email": email }));
    assert_eq!(
        account(
            &first.token,
            Method::Delete,
            path,
            confirmation("wrong@example.com")
        )
        .status,
        400
    );
    assert_eq!(
        account(
            &owner.token,
            Method::Delete,
            path,
            confirmation(&owner.email)
        )
        .status,
        409
    );
    assert_eq!(
        account(&first.token, Method::Delete, path, confirmation(&email)).status,
        200
    );
    assert_eq!(account(&first.token, Method::Get, path, None).status, 401);
    assert_eq!(account(&second.token, Method::Get, path, None).status, 401);
    assert_eq!(account(&owner.token, Method::Get, path, None).status, 200);
    assert_eq!(login(&mut server, &email, "guest-secret").status, 401);
    drop(server);
    drop(store);
    let reopened = SqliteStore::open(&database).expect("reopen account store");
    assert!(reopened.find_account(&email).unwrap().is_none());
    assert!(
        reopened
            .member_sessions(&first.member_id)
            .unwrap()
            .is_empty()
    );
    assert!(
        !reopened
            .load_collab()
            .unwrap()
            .unwrap()
            .members
            .iter()
            .any(|member| member.id == first.member_id)
    );
    drop(reopened);
    let _ = std::fs::remove_file(database);
}

#[test]
fn argon2id_hash_roundtrip_rejects_wrong_passwords() {
    let hash = hash_password("secret").expect("hash");
    assert!(hash.starts_with("$argon2id$"));
    assert!(verify_password(&hash, "secret"));
    assert!(!verify_password(&hash, "wrong"));
}

#[test]
fn login_rejects_bad_credentials() {
    let (mut server, _store) = server_with_account();

    let unknown = login(&mut server, "nobody@workspace.local", "secret");
    assert_eq!(unknown.status, 401);
    assert_eq!(error(&unknown).code, "unauthorized");

    let wrong = login(&mut server, "owner@workspace.local", "wrong");
    assert_eq!(wrong.status, 401);
    assert_eq!(error(&wrong).code, "unauthorized");
}

#[test]
fn session_token_authenticates_v2_and_logout_revokes_it() {
    let (mut server, _store) = server_with_account();

    let response = login(&mut server, "owner@workspace.local", "secret");
    assert_eq!(response.status, 200);
    let session: SessionResponse = common::data(&response);
    assert!(session.token.starts_with("sess_"));
    assert!(!session.expires_at.is_empty());
    assert_eq!(session.email, "owner@workspace.local");

    let me = server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/auth/session",
        None,
    ));
    assert_eq!(me.status, 200);
    let info: SessionInfo = common::data(&me);
    assert_eq!(info.member_id, session.member_id);

    let workspace = server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/workspace",
        None,
    ));
    assert_eq!(workspace.status, 200);

    let logout = server.handle(&common::v2_request_as(
        &session.token,
        Method::Post,
        "/api/v2/auth/logout",
        None,
    ));
    assert_eq!(logout.status, 200);

    let after = server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/workspace",
        None,
    ));
    assert_eq!(after.status, 401);
}

#[test]
fn integration_tokens_are_scoped_listed_hashed_and_revocable() {
    let (mut server, _) = server_with_account();
    let session: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));

    let invalid_scope = server.handle(&common::v2_request_as(
        &session.token,
        Method::Post,
        "/api/v2/auth/tokens",
        Some(r#"{"name":"bad","scopes":["admin:*"]}"#.to_string()),
    ));
    assert_eq!(invalid_scope.status, 400);
    let invalid_expiry = server.handle(&common::v2_request_as(
        &session.token,
        Method::Post,
        "/api/v2/auth/tokens",
        Some(r#"{"name":"bad","scopes":["content:read"],"expires_in_days":0}"#.to_string()),
    ));
    assert_eq!(invalid_expiry.status, 400);

    let read_response = server.handle(&common::v2_request_as(
        &session.token,
        Method::Post,
        "/api/v2/auth/tokens",
        Some(
            serde_json::json!({
                "name": "readonly integration",
                "scopes": ["content:read"],
                "expires_in_days": 30
            })
            .to_string(),
        ),
    ));
    assert_eq!(read_response.status, 201, "{}", read_response.body);
    let created: serde_json::Value = common::data(&read_response);
    let raw = created["token"].as_str().expect("raw token").to_string();
    assert!(raw.starts_with("ion_tok_"));
    let id = created["id"].as_str().expect("token id").to_string();
    assert!(created.get("token_hash").is_none());
    assert!(raw != auth_hash(&raw));

    let workspace = server.handle(&common::v2_request_as(
        &raw,
        Method::Get,
        "/api/v2/workspace",
        None,
    ));
    assert_eq!(workspace.status, 200, "{}", workspace.body);
    let denied = server.handle(&common::v2_request_as(
        &raw,
        Method::Post,
        "/api/v2/pages",
        Some(common::page_draft_json("Writer page", None)),
    ));
    assert_eq!(denied.status, 403, "{}", denied.body);

    let write_response = server.handle(&common::v2_request_as(
        &session.token,
        Method::Post,
        "/api/v2/auth/tokens",
        Some(r#"{"name":"writer","scopes":["content:write"]}"#.to_string()),
    ));
    assert_eq!(write_response.status, 201);
    let write_created: serde_json::Value = common::data(&write_response);
    let write_raw = write_created["token"].as_str().unwrap();
    let created_page = server.handle(&common::v2_request_as(
        write_raw,
        Method::Post,
        "/api/v2/pages",
        Some(common::page_draft_json("Writer page", None)),
    ));
    assert_eq!(created_page.status, 201, "{}", created_page.body);
    let api_token_manage = server.handle(&common::v2_request_as(
        write_raw,
        Method::Get,
        "/api/v2/auth/tokens",
        None,
    ));
    assert_eq!(api_token_manage.status, 403);

    let list_response = server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/auth/tokens",
        None,
    ));
    assert_eq!(list_response.status, 200);
    assert!(!list_response.body.contains(&raw));
    assert!(!list_response.body.contains("token_hash"));
    let listed: Vec<serde_json::Value> = common::data(&list_response);
    assert!(listed.iter().any(|token| token["id"] == id));

    let delete = server.handle(&common::v2_request_as(
        &session.token,
        Method::Delete,
        &format!("/api/v2/auth/tokens/{id}"),
        None,
    ));
    assert_eq!(delete.status, 200, "{}", delete.body);
    let revoked = server.handle(&common::v2_request_as(
        &raw,
        Method::Get,
        "/api/v2/workspace",
        None,
    ));
    assert_eq!(revoked.status, 401);
}

fn auth_hash(token: &str) -> String {
    hash_token(token)
}

#[test]
fn sqlite_integration_tokens_survive_reopen_and_expire() {
    let db = common::temp_path("auth-tokens", "sqlite3");
    let workspace = Workspace::seed("auth-tokens");
    let collab = CollabState::new();
    let account = owner_account(&collab, "secret");
    let store = SqliteStore::open(&db).expect("open");
    store.persist_workspace(&workspace).expect("workspace");
    store.persist_collab(&collab).expect("collab");
    store.upsert_account(&account).expect("account");
    let token = "ion_tok_sqlite_test";
    let record = ion_of_notes::auth::ApiToken {
        id: "tok-sqlite".to_string(),
        member_id: collab.owner_id(),
        name: "sqlite integration".to_string(),
        token_hash: hash_token(token),
        scopes: vec!["content:read".to_string()],
        created_at: now_iso(),
        expires_at: None,
    };
    store.save_api_token(&record).expect("save token");
    drop(store);
    let reopened = SqliteStore::open(&db).expect("reopen");
    let found = reopened
        .find_api_token(&hash_token(token))
        .expect("find token")
        .expect("token record");
    assert_eq!(found, record);
    assert_eq!(
        reopened
            .list_api_tokens(&collab.owner_id())
            .expect("list")
            .len(),
        1
    );
    assert!(
        reopened
            .delete_api_token(&collab.owner_id(), "tok-sqlite")
            .expect("delete")
    );
    assert!(
        reopened
            .find_api_token(&hash_token(token))
            .expect("find after delete")
            .is_none()
    );
    common::remove(&db);
}

#[test]
fn demo_owner_token_survives_logout() {
    let mut server = WorkspaceServer::new(Workspace::seed("auth-tests"));
    let logout = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/logout",
        None,
    ));
    assert_eq!(logout.status, 200);
    let workspace = server.handle(&common::v2_request(Method::Get, "/api/v2/workspace", None));
    assert_eq!(workspace.status, 200);
}

#[test]
fn session_table_stores_hashes_not_raw_tokens() {
    let store = MemoryAuthStore::default();
    let token = new_session_token();
    let hash = hash_token(&token);
    assert_ne!(token, hash);
    let session = Session {
        token_hash: hash.clone(),
        member_id: "m-owner".to_string(),
        created_at: now_iso(),
        expires_at: (jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24)).to_string(),
    };
    store.save_session(&session).expect("save");
    assert!(store.find_session(&hash).expect("find").is_some());
    assert!(store.find_session(&token).expect("find raw").is_none());
}

#[test]
fn session_survives_a_sqlite_reopen() {
    let db = common::temp_path("auth", "sqlite3");
    let workspace = Workspace::seed("auth-tests");
    let collab = CollabState::new();
    let account = owner_account(&collab, "secret");

    let store = SqliteStore::open(&db).expect("open");
    store.persist_workspace(&workspace).expect("workspace");
    store.persist_collab(&collab).expect("collab");
    store.upsert_account(&account).expect("account");
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace.clone(),
        collab.clone(),
        store.clone(),
        store.clone(),
        store.clone(),
    );

    let response = login(&mut server, "owner@workspace.local", "secret");
    assert_eq!(response.status, 200);
    let session: SessionResponse = common::data(&response);
    let avatar = {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(vec![80_u8; 32 * 32 * 4])
    };
    let set_avatar = |server: &mut WorkspaceServer, image: &str| {
        server.handle(&common::v2_request_as(
            &session.token,
            Method::Patch,
            "/api/v2/auth/account",
            Some(serde_json::json!({ "avatar": image }).to_string()),
        ))
    };
    assert_eq!(set_avatar(&mut server, "invalid-image").status, 400);
    assert_eq!(set_avatar(&mut server, &avatar).status, 200);
    drop(server);

    let reopened = SqliteStore::open(&db).expect("reopen");
    let workspace = reopened.load_workspace().expect("load").expect("workspace");
    let collab = reopened.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace,
        collab,
        reopened.clone(),
        reopened.clone(),
        reopened,
    );
    let profile = |server: &mut WorkspaceServer| {
        common::data::<serde_json::Value>(&server.handle(&common::v2_request_as(
            &session.token,
            Method::Get,
            "/api/v2/auth/account",
            None,
        )))
    };
    assert_eq!(profile(&mut server)["avatar"], avatar);
    assert_eq!(set_avatar(&mut server, "").status, 200);
    assert!(profile(&mut server)["avatar"].is_null());
    let response = server.handle(&common::v2_request_as(
        &session.token,
        Method::Get,
        "/api/v2/workspace",
        None,
    ));
    assert_eq!(response.status, 200);

    common::remove(&db);
}

#[test]
fn owner_password_file_is_trimmed_and_empty_is_rejected() {
    let path = common::temp_path("owner-password", "txt");
    std::fs::write(&path, "secret\r\n").expect("write secret");
    assert_eq!(read_password_file(&path).expect("read secret"), "secret");

    std::fs::write(&path, "\r\n").expect("write empty secret");
    assert!(read_password_file(&path).is_err());

    common::remove(&path);
}

#[derive(Default)]
struct CountingAuthStore {
    inner: MemoryAuthStore,
    lookups: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl AuthStore for CountingAuthStore {
    fn find_account(&self, email: &str) -> std::io::Result<Option<Account>> {
        self.inner.find_account(email)
    }
    fn upsert_account(&self, account: &Account) -> std::io::Result<()> {
        self.inner.upsert_account(account)
    }
    fn save_session(&self, session: &Session) -> std::io::Result<()> {
        self.inner.save_session(session)
    }
    fn find_session(&self, token_hash: &str) -> std::io::Result<Option<Session>> {
        self.lookups
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.inner.find_session(token_hash)
    }
    fn delete_session(&self, token_hash: &str) -> std::io::Result<()> {
        self.inner.delete_session(token_hash)
    }
    fn delete_member_sessions(&self, member_id: &str) -> std::io::Result<()> {
        self.inner.delete_member_sessions(member_id)
    }
    fn prune_sessions(&self, now: &str) -> std::io::Result<()> {
        self.inner.prune_sessions(now)
    }
}

#[test]
fn resolved_sessions_are_cached_and_invalidated_on_logout() {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    let workspace = Workspace::seed("session-cache");
    let collab = CollabState::new();
    let store = CountingAuthStore::default();
    let lookups = Arc::clone(&store.lookups);
    let token = "sess_cache_test";
    store
        .save_session(&Session {
            token_hash: hash_token(token),
            member_id: collab.owner_id(),
            created_at: now_iso(),
            expires_at: (jiff::Timestamp::now() + jiff::SignedDuration::from_hours(1)).to_string(),
        })
        .expect("session");
    let server =
        WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, NoCollabStore, store);

    assert!(server.resolve_connection(token).expect("first").is_some());
    assert!(server.resolve_connection(token).expect("cached").is_some());
    assert_eq!(
        lookups.load(Ordering::Relaxed),
        1,
        "second lookup is cached"
    );

    server.invalidate_session(token);
    assert!(
        server
            .resolve_connection(token)
            .expect("after logout")
            .is_some()
    );
    assert_eq!(
        lookups.load(Ordering::Relaxed),
        2,
        "invalidated session goes back to the store"
    );
}

#[test]
fn invited_member_can_register_change_and_reset_password() {
    let (mut server, _store) = server_with_account();
    server.configure_login_rate_limits(100, 100, std::time::Duration::from_secs(60));

    let without_token = serde_json::json!({
        "email": "alex@workspace.local",
        "password": "alexpass1",
    })
    .to_string();
    let response = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/register",
        Some(without_token),
    ));
    assert_eq!(response.status, 403, "registration needs an invitation");

    let owner = login(&mut server, "owner@workspace.local", "secret");
    assert_eq!(owner.status, 200);
    let owner: SessionResponse = common::data(&owner);
    let invite = server.handle(&common::v2_request_as(
        &owner.token,
        Method::Post,
        "/api/v2/members/m-guest-1/invite",
        None,
    ));
    assert_eq!(invite.status, 201, "{}", invite.body);
    let invite: serde_json::Value = common::data(&invite);
    let invite_token = invite["token"].as_str().expect("invite token").to_string();

    let body = serde_json::json!({
        "email": "alex@workspace.local",
        "password": "alexpass1",
        "invite_token": invite_token,
    })
    .to_string();
    let response = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/register",
        Some(body),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let session: SessionResponse = common::data(&response);
    assert_eq!(session.email, "alex@workspace.local");

    let repeated = serde_json::json!({
        "email": "alex@workspace.local",
        "password": "alexpass1",
        "invite_token": invite_token,
    })
    .to_string();
    let response = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/register",
        Some(repeated),
    ));
    assert_eq!(response.status, 409, "{}", response.body);

    let change = serde_json::json!({
        "current_password": "alexpass1",
        "new_password": "alexpass2",
    })
    .to_string();
    let response = server.handle(&common::v2_request_as(
        &session.token,
        Method::Post,
        "/api/v2/auth/password",
        Some(change),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let fresh: SessionResponse = common::data(&response);
    assert!(
        server
            .resolve_connection(&session.token)
            .expect("resolve")
            .is_none(),
        "changing the password revokes the previous session"
    );

    let owner = login(&mut server, "owner@workspace.local", "secret");
    assert_eq!(owner.status, 200);
    let owner: SessionResponse = common::data(&owner);
    let reset = serde_json::json!({
        "email": "alex@workspace.local",
        "new_password": "alexpass3",
    })
    .to_string();
    let response = server.handle(&common::v2_request_as(
        &owner.token,
        Method::Post,
        "/api/v2/auth/reset",
        Some(reset),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    assert!(
        server
            .resolve_connection(&fresh.token)
            .expect("resolve")
            .is_none(),
        "owner reset revokes member sessions"
    );
    let final_login = login(&mut server, "alex@workspace.local", "alexpass3");
    assert_eq!(final_login.status, 200, "{}", final_login.body);
}

#[test]
fn orphan_auth_account_is_reconciled_when_the_email_is_reinvited() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(Clone)]
    struct FailDeleteOnce {
        inner: MemoryAuthStore,
        fail: Arc<AtomicBool>,
    }
    impl AuthStore for FailDeleteOnce {
        fn find_account(&self, email: &str) -> std::io::Result<Option<Account>> {
            self.inner.find_account(email)
        }
        fn upsert_account(&self, account: &Account) -> std::io::Result<()> {
            self.inner.upsert_account(account)
        }
        fn save_session(&self, session: &Session) -> std::io::Result<()> {
            self.inner.save_session(session)
        }
        fn find_session(&self, token_hash: &str) -> std::io::Result<Option<Session>> {
            self.inner.find_session(token_hash)
        }
        fn delete_session(&self, token_hash: &str) -> std::io::Result<()> {
            self.inner.delete_session(token_hash)
        }
        fn delete_member_sessions(&self, member_id: &str) -> std::io::Result<()> {
            self.inner.delete_member_sessions(member_id)
        }
        fn member_sessions(&self, member_id: &str) -> std::io::Result<Vec<Session>> {
            self.inner.member_sessions(member_id)
        }
        fn prune_sessions(&self, now: &str) -> std::io::Result<()> {
            self.inner.prune_sessions(now)
        }
        fn delete_account(&self, member_id: &str) -> std::io::Result<()> {
            if self.fail.swap(false, Ordering::SeqCst) {
                return Err(std::io::Error::other("simulated auth deletion failure"));
            }
            self.inner.delete_account(member_id)
        }
    }

    let workspace = Workspace::seed("removal-recovery");
    let collab = CollabState::new();
    let guest = collab.members[1].clone();
    let inner = MemoryAuthStore::default();
    inner
        .upsert_account(&owner_account(&collab, "secret"))
        .unwrap();
    inner
        .upsert_account(&Account {
            id: "account-alex".into(),
            member_id: guest.id.clone(),
            email: guest.email.to_lowercase(),
            password_hash: hash_password("guest-secret").unwrap(),
            created_at: now_iso(),
        })
        .unwrap();
    let store = FailDeleteOnce {
        inner,
        fail: Arc::new(AtomicBool::new(true)),
    };
    let mut server =
        WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, NoCollabStore, store);
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let old_guest: SessionResponse =
        common::data(&login(&mut server, &guest.email, "guest-secret"));

    let removed = server.handle(&common::v2_request_as(
        &owner.token,
        Method::Delete,
        &format!("/api/v2/members/{}", guest.id),
        None,
    ));
    assert_eq!(removed.status, 500, "{}", removed.body);
    assert_eq!(
        server
            .handle(&common::v2_request_as(
                &old_guest.token,
                Method::Get,
                "/api/v2/workspace",
                None,
            ))
            .status,
        401,
        "removed member sessions must not retain workspace access"
    );
    assert_eq!(login(&mut server, &guest.email, "guest-secret").status, 401);

    let reinvited = server.handle(&common::v2_request_as(
        &owner.token,
        Method::Post,
        "/api/v2/members/invitations",
        Some(
            serde_json::json!({
                "email": guest.email,
                "role": "Guest",
                "message": "Welcome back"
            })
            .to_string(),
        ),
    ));
    assert_eq!(reinvited.status, 201, "{}", reinvited.body);
    let invitation: ion_of_notes::collab::WorkspaceInvitation = common::data(&reinvited);
    assert_ne!(invitation.member.id, guest.id);
    let login_response = login(&mut server, &guest.email, "guest-secret");
    assert_eq!(
        login_response.status, 200,
        "reconciled account should sign in without manual repair: {}",
        login_response.body
    );
    let fresh: SessionResponse = common::data(&login_response);
    assert_eq!(fresh.member_id, invitation.member.id);
    assert_eq!(
        server
            .handle(&common::v2_request_as(
                &fresh.token,
                Method::Get,
                "/api/v2/workspace",
                None,
            ))
            .status,
        200
    );
}

#[derive(Clone)]
struct FaultAuthStore {
    inner: MemoryAuthStore,
    fail_delete: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    fail_upsert: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    fail_sessions: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl FaultAuthStore {
    fn new(inner: MemoryAuthStore) -> Self {
        Self {
            inner,
            fail_delete: Default::default(),
            fail_upsert: Default::default(),
            fail_sessions: Default::default(),
        }
    }

    fn fail_once(counter: &std::sync::atomic::AtomicUsize) -> bool {
        counter
            .try_update(
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
                |value| value.checked_sub(1),
            )
            .is_ok()
    }
}

impl AuthStore for FaultAuthStore {
    fn find_account(&self, email: &str) -> std::io::Result<Option<Account>> {
        self.inner.find_account(email)
    }
    fn upsert_account(&self, account: &Account) -> std::io::Result<()> {
        if Self::fail_once(&self.fail_upsert) {
            return Err(std::io::Error::other(
                "simulated account reassignment failure",
            ));
        }
        self.inner.upsert_account(account)
    }
    fn save_session(&self, session: &Session) -> std::io::Result<()> {
        self.inner.save_session(session)
    }
    fn find_session(&self, token_hash: &str) -> std::io::Result<Option<Session>> {
        self.inner.find_session(token_hash)
    }
    fn delete_session(&self, token_hash: &str) -> std::io::Result<()> {
        self.inner.delete_session(token_hash)
    }
    fn delete_member_sessions(&self, member_id: &str) -> std::io::Result<()> {
        if Self::fail_once(&self.fail_sessions) {
            return Err(std::io::Error::other("simulated session cleanup failure"));
        }
        self.inner.delete_member_sessions(member_id)
    }
    fn member_sessions(&self, member_id: &str) -> std::io::Result<Vec<Session>> {
        self.inner.member_sessions(member_id)
    }
    fn prune_sessions(&self, now: &str) -> std::io::Result<()> {
        self.inner.prune_sessions(now)
    }
    fn delete_account(&self, member_id: &str) -> std::io::Result<()> {
        if Self::fail_once(&self.fail_delete) {
            return Err(std::io::Error::other("simulated account deletion failure"));
        }
        self.inner.delete_account(member_id)
    }
}

fn fault_server_with_accounts(
    workspace: &Workspace,
    path: &std::path::Path,
    auth: FaultAuthStore,
) -> WorkspaceServer {
    use ion_of_notes::store::{CollabStore, JsonCollabStore};

    let collab_store = JsonCollabStore::new(path);
    let collab = collab_store
        .load()
        .expect("load collab")
        .unwrap_or_default();
    WorkspaceServer::with_stores_and_auth(workspace.clone(), collab, NoStore, collab_store, auth)
}

fn seeded_fault_auth() -> (CollabState, FaultAuthStore) {
    let collab = CollabState::new();
    let inner = MemoryAuthStore::default();
    inner
        .upsert_account(&owner_account(&collab, "secret"))
        .unwrap();
    let guest = collab.members[1].clone();
    inner
        .upsert_account(&Account {
            id: "account-alex".into(),
            member_id: guest.id,
            email: guest.email.to_lowercase(),
            password_hash: hash_password("guest-secret").unwrap(),
            created_at: now_iso(),
        })
        .unwrap();
    (collab, FaultAuthStore::new(inner))
}

fn persisted_membership_recoveries(
    path: &std::path::Path,
) -> Vec<ion_of_notes::collab::MembershipRecovery> {
    use ion_of_notes::store::{CollabStore, JsonCollabStore};

    JsonCollabStore::new(path)
        .load()
        .expect("load collab")
        .map(|collab| collab.membership_recoveries)
        .unwrap_or_default()
}

fn invite_guest_request(owner: &str, email: &str) -> ion_of_notes::server::ApiRequest {
    common::v2_request_as(
        owner,
        Method::Post,
        "/api/v2/members/invitations",
        Some(
            serde_json::json!({
                "email": email,
                "role": "Guest",
                "message": "Welcome back"
            })
            .to_string(),
        ),
    )
}

#[test]
fn membership_removal_failure_recovers_after_restart() {
    use ion_of_notes::store::JsonCollabStore;

    let workspace = Workspace::seed("membership-removal-recovery");
    let (collab, auth) = seeded_fault_auth();
    let guest = collab.members[1].clone();
    let path = common::temp_path("membership-removal-recovery", "json");
    common::remove(&path);
    JsonCollabStore::new(&path).persist(&collab).unwrap();
    let mut server = fault_server_with_accounts(&workspace, &path, auth.clone());
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let old_guest: SessionResponse =
        common::data(&login(&mut server, &guest.email, "guest-secret"));

    auth.fail_delete
        .store(1, std::sync::atomic::Ordering::SeqCst);
    let removed = server.handle(&common::v2_request_as(
        &owner.token,
        Method::Delete,
        &format!("/api/v2/members/{}", guest.id),
        None,
    ));
    assert_eq!(removed.status, 500, "{}", removed.body);
    assert!(matches!(
        persisted_membership_recoveries(&path).as_slice(),
        [ion_of_notes::collab::MembershipRecovery::PendingAccountRemoval { member_id }]
            if member_id == &guest.id
    ));
    drop(server);

    let mut restarted = fault_server_with_accounts(&workspace, &path, auth.clone());
    let reloaded_owner: SessionResponse =
        common::data(&login(&mut restarted, "owner@workspace.local", "secret"));
    assert_eq!(reloaded_owner.member_id, owner.member_id);
    restarted
        .reconcile_membership_recoveries()
        .expect("reconcile account removal");
    assert!(persisted_membership_recoveries(&path).is_empty());
    assert_eq!(
        login(&mut restarted, &guest.email, "guest-secret").status,
        401
    );
    assert!(
        auth.member_sessions(&guest.id).unwrap().is_empty(),
        "recovered account deletion must also clear old sessions"
    );
    assert_eq!(
        restarted
            .handle(&common::v2_request_as(
                &old_guest.token,
                Method::Get,
                "/api/v2/workspace",
                None,
            ))
            .status,
        401
    );
    common::remove(&path);
}

#[test]
fn membership_reassignment_failure_persists_and_reconciles_after_restart() {
    use ion_of_notes::store::JsonCollabStore;

    let workspace = Workspace::seed("membership-reassignment-recovery");
    let (collab, auth) = seeded_fault_auth();
    let guest = collab.members[1].clone();
    let path = common::temp_path("membership-reassignment-recovery", "json");
    common::remove(&path);
    JsonCollabStore::new(&path).persist(&collab).unwrap();
    let mut server = fault_server_with_accounts(&workspace, &path, auth.clone());
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    auth.fail_delete
        .store(1, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        server
            .handle(&common::v2_request_as(
                &owner.token,
                Method::Delete,
                &format!("/api/v2/members/{}", guest.id),
                None,
            ))
            .status,
        500
    );

    // Two failed reconciliation passes before the third succeeds.
    auth.fail_upsert
        .store(3, std::sync::atomic::Ordering::SeqCst);
    let first = server.handle(&invite_guest_request(&owner.token, &guest.email));
    assert_eq!(first.status, 500, "{}", first.body);
    let recoveries = persisted_membership_recoveries(&path);
    assert!(
        matches!(
            recoveries.as_slice(),
            [ion_of_notes::collab::MembershipRecovery::PendingAccountReassignment {
                previous_member_id,
                ..
            }] if previous_member_id == &guest.id
        ),
        "{recoveries:?}"
    );
    let new_member_id = server
        .collab
        .members
        .iter()
        .find(|member| member.email.eq_ignore_ascii_case(&guest.email) && member.id != guest.id)
        .expect("reinvited member")
        .id
        .clone();

    let second = server.handle(&invite_guest_request(&owner.token, &guest.email));
    assert_eq!(second.status, 500, "{}", second.body);
    let persisted = persisted_membership_recoveries(&path);
    assert_eq!(persisted.len(), 1, "{persisted:?}");
    drop(server);

    let mut restarted = fault_server_with_accounts(&workspace, &path, auth.clone());
    let _owner: SessionResponse =
        common::data(&login(&mut restarted, "owner@workspace.local", "secret"));
    restarted
        .reconcile_membership_recoveries()
        .expect("reconcile orphan account reassignment");
    assert!(persisted_membership_recoveries(&path).is_empty());
    let account = auth
        .find_account(&guest.email)
        .unwrap()
        .expect("reconciled account");
    assert_eq!(account.member_id, new_member_id);
    assert_eq!(
        restarted
            .collab
            .members
            .iter()
            .filter(|member| member.email.eq_ignore_ascii_case(&guest.email))
            .count(),
        1,
        "repeated reinvitation must not duplicate roster members"
    );
    let login_response = login(&mut restarted, &guest.email, "guest-secret");
    assert_eq!(login_response.status, 200, "{}", login_response.body);
    let fresh: SessionResponse = common::data(&login_response);
    assert_eq!(fresh.member_id, new_member_id);
    assert_eq!(login_response.status, 200);
    common::remove(&path);
}

#[test]
fn membership_session_cleanup_failure_recovers_and_repeated_reinvitation_is_consistent() {
    use ion_of_notes::store::JsonCollabStore;

    let workspace = Workspace::seed("membership-cleanup-recovery");
    let (collab, auth) = seeded_fault_auth();
    let guest = collab.members[1].clone();
    let path = common::temp_path("membership-cleanup-recovery", "json");
    common::remove(&path);
    JsonCollabStore::new(&path).persist(&collab).unwrap();
    let mut server = fault_server_with_accounts(&workspace, &path, auth.clone());
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let old_guest: SessionResponse =
        common::data(&login(&mut server, &guest.email, "guest-secret"));
    auth.fail_delete
        .store(1, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        server
            .handle(&common::v2_request_as(
                &owner.token,
                Method::Delete,
                &format!("/api/v2/members/{}", guest.id),
                None,
            ))
            .status,
        500
    );

    auth.fail_sessions
        .store(2, std::sync::atomic::Ordering::SeqCst);
    let failed = server.handle(&invite_guest_request(&owner.token, &guest.email));
    assert_eq!(failed.status, 500, "{}", failed.body);
    let recoveries = persisted_membership_recoveries(&path);
    assert!(
        matches!(
            recoveries.as_slice(),
            [ion_of_notes::collab::MembershipRecovery::PendingSessionCleanup { member_id }]
                if member_id == &guest.id
        ),
        "{recoveries:?}"
    );
    let new_member_id = server
        .collab
        .members
        .iter()
        .find(|member| member.email.eq_ignore_ascii_case(&guest.email) && member.id != guest.id)
        .expect("reinvited member")
        .id
        .clone();

    // Repeating the invitation keeps the pending cleanup and the same member.
    let repeated = server.handle(&invite_guest_request(&owner.token, &guest.email));
    assert_eq!(repeated.status, 201, "{}", repeated.body);
    assert_eq!(persisted_membership_recoveries(&path).len(), 1);
    assert_eq!(
        server
            .collab
            .members
            .iter()
            .filter(|member| member.email.eq_ignore_ascii_case(&guest.email))
            .count(),
        1
    );
    drop(server);

    let mut restarted = fault_server_with_accounts(&workspace, &path, auth.clone());
    let _owner: SessionResponse =
        common::data(&login(&mut restarted, "owner@workspace.local", "secret"));
    restarted
        .reconcile_membership_recoveries()
        .expect("reconcile session cleanup");
    assert!(persisted_membership_recoveries(&path).is_empty());
    assert!(
        auth.member_sessions(&guest.id).unwrap().is_empty(),
        "old member sessions must be removed after reconciliation"
    );
    assert_eq!(
        restarted
            .handle(&common::v2_request_as(
                &old_guest.token,
                Method::Get,
                "/api/v2/workspace",
                None,
            ))
            .status,
        401
    );
    let account = auth.find_account(&guest.email).unwrap().expect("account");
    assert_eq!(account.member_id, new_member_id);
    let fresh: SessionResponse = common::data(&login(&mut restarted, &guest.email, "guest-secret"));
    assert_eq!(fresh.member_id, new_member_id);
    common::remove(&path);
}

#[test]
fn people_invitations_and_guest_management_are_scoped_to_the_roster() {
    let (mut server, _) = server_with_account();
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let (sender, receiver) = std::sync::mpsc::sync_channel(2);
    server.set_notification_email_queue(sender);
    let invite = common::v2_request_as(
        &owner.token,
        Method::Post,
        "/api/v2/members/invitations",
        Some(r#"{"email":"guest@example.com","role":"Guest","message":"Welcome"}"#.into()),
    );
    let response = server.handle(&invite);
    assert_eq!(response.status, 201, "{}", response.body);
    let data: serde_json::Value = common::data(&response);
    assert!(data["token"].as_str().is_some());
    assert_eq!(data["email_queued"], true);
    assert_eq!(receiver.try_recv().unwrap().recipient, "guest@example.com");
    let registration = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/register",
        Some(
            serde_json::json!({
                "email": "guest@example.com",
                "password": "new-password",
                "invite_token": data["token"],
            })
            .to_string(),
        ),
    ));
    assert_eq!(registration.status, 200, "{}", registration.body);
    let guest: SessionResponse = common::data(&registration);
    let path = format!("/api/v2/members/{}", data["member"]["id"].as_str().unwrap());
    let patch = |role: &str| {
        common::v2_request_as(
            &owner.token,
            Method::Patch,
            &path,
            Some(serde_json::json!({"role":role}).to_string()),
        )
    };
    let delete = common::v2_request_as(&owner.token, Method::Delete, &path, None);
    assert_eq!(server.handle(&patch("Admin")).status, 200);
    let owner_update = common::v2_request_as(
        &guest.token,
        Method::Patch,
        "/api/v2/members/m-owner",
        Some(r#"{"role":"Guest"}"#.to_owned()),
    );
    assert_eq!(server.handle(&owner_update).status, 403);
    let seeded_guest = |role| {
        common::v2_request_as(
            &guest.token,
            Method::Patch,
            "/api/v2/members/m-guest-1",
            Some(serde_json::json!({"role":role}).to_string()),
        )
    };
    assert_eq!(server.handle(&seeded_guest("Admin")).status, 403);
    assert_eq!(server.handle(&seeded_guest("Member")).status, 200);
    assert_eq!(server.handle(&delete).status, 403);
    assert_eq!(server.handle(&patch("Guest")).status, 200);
    assert_eq!(server.handle(&delete).status, 200);
    assert_eq!(server.handle(&patch("Admin")).status, 404);
    let account = common::v2_request_as(&guest.token, Method::Get, "/api/v2/auth/account", None);
    assert_eq!(server.handle(&account).status, 401);
}
