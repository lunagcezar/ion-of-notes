mod common;

use ion_of_notes::auth::{
    Account, AuthStore, EmailToken, EmailTokenPurpose, LoginInput, MemoryAuthStore,
    SessionResponse, hash_password, hash_token, new_email_token,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Workspace, now_iso};
use ion_of_notes::server::{ApiResponse, Method, RequestTransport, WorkspaceServer};
use ion_of_notes::store::{NoCollabStore, NoStore, SqliteStore};

fn owner_account(collab: &CollabState, password: &str) -> Account {
    let owner = collab
        .members
        .iter()
        .find(|member| member.role == ion_of_notes::collab::Role::Owner)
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
    let workspace = Workspace::seed("email-token-tests");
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

fn token_from_link<'a>(body: &'a str, key: &str) -> &'a str {
    let marker = format!("{key}=");
    let start = body.find(&marker).expect("link marker") + marker.len();
    let tail = &body[start..];
    let end = tail
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or(tail.len());
    &tail[..end]
}

#[test]
fn invited_registration_issues_a_single_use_verification_email() {
    let (mut server, _store) = server_with_account();
    server.configure_login_rate_limits(100, 100, std::time::Duration::from_secs(60));
    server.set_public_url("https://notes.example.com/");
    let (sender, receiver) = std::sync::mpsc::sync_channel(8);
    server.set_notification_email_queue(sender);

    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let invite = server.handle(&common::v2_request_as(
        &owner.token,
        Method::Post,
        "/api/v2/members/m-guest-1/invite",
        None,
    ));
    assert_eq!(invite.status, 201, "{}", invite.body);
    let invite_data: serde_json::Value = common::data(&invite);
    let invite_token = invite_data["token"]
        .as_str()
        .expect("invite token")
        .to_string();

    let register = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/register",
        Some(
            serde_json::json!({
                "email": "alex@workspace.local",
                "password": "alexpass1",
                "invite_token": invite_token,
            })
            .to_string(),
        ),
    ));
    assert_eq!(register.status, 200, "{}", register.body);

    let mut verification = None;
    while let Ok(notice) = receiver.try_recv() {
        if notice.subject.contains("Verify") {
            verification = Some(notice);
        }
    }
    let notice = verification.expect("verification email queued");
    assert_eq!(notice.recipient, "alex@workspace.local");
    assert!(
        notice
            .body
            .contains("https://notes.example.com/app?verify_email=")
    );
    assert!(!notice.body.contains("/app/app"));
    let token = token_from_link(&notice.body, "verify_email").to_string();

    let verify = |token: &str| {
        common::v2_request(
            Method::Post,
            "/api/v2/auth/verify-email",
            Some(serde_json::json!({ "token": token }).to_string()),
        )
    };
    let response = server.handle(&verify(&token));
    assert_eq!(response.status, 200, "{}", response.body);
    let reused = server.handle(&verify(&token));
    assert_eq!(reused.status, 400, "verification token is single-use");

    let guest_login = login(&mut server, "alex@workspace.local", "alexpass1");
    assert_eq!(guest_login.status, 200);
    let guest: SessionResponse = common::data(&guest_login);
    let profile: serde_json::Value = common::data(&server.handle(&common::v2_request_as(
        &guest.token,
        Method::Get,
        "/api/v2/auth/account",
        None,
    )));
    assert_eq!(profile["email_verified"], true);
}

#[test]
fn password_reset_is_non_enumerating_rate_limited_and_revokes_sessions() {
    let (mut server, _store) = server_with_account();
    server.set_public_url("https://notes.example.com");
    let (sender, receiver) = std::sync::mpsc::sync_channel(8);
    server.set_notification_email_queue(sender);
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));

    let forgot = |email: &str| {
        common::v2_request(
            Method::Post,
            "/api/v2/auth/password/forgot",
            Some(serde_json::json!({ "email": email }).to_string()),
        )
    };
    let unknown = server.handle(&forgot("nobody@example.com"));
    assert_eq!(unknown.status, 200, "{}", unknown.body);
    assert!(receiver.try_recv().is_err(), "unknown email sends nothing");

    let known = server.handle(&forgot("OWNER@workspace.local"));
    assert_eq!(known.status, 200);
    assert_eq!(
        common::data::<serde_json::Value>(&unknown),
        common::data::<serde_json::Value>(&known),
        "the acknowledgement does not enumerate accounts"
    );
    let notice = receiver.try_recv().expect("reset email queued");
    assert_eq!(notice.recipient, "owner@workspace.local");
    assert!(notice.subject.contains("Reset"));
    assert!(
        notice
            .body
            .contains("https://notes.example.com/app?reset_password=")
    );
    let token = token_from_link(&notice.body, "reset_password").to_string();

    let repeated = server.handle(&forgot("owner@workspace.local"));
    assert_eq!(repeated.status, 200);
    assert!(
        receiver.try_recv().is_err(),
        "request cooldown suppresses resends"
    );

    let reset = |token: &str, password: &str| {
        common::v2_request(
            Method::Post,
            "/api/v2/auth/password/reset",
            Some(serde_json::json!({ "token": token, "new_password": password }).to_string()),
        )
    };
    assert_eq!(server.handle(&reset(&token, "short")).status, 400);
    let response = server.handle(&reset(&token, "newpass123"));
    assert_eq!(response.status, 200, "{}", response.body);
    assert_eq!(server.handle(&reset(&token, "another123")).status, 400);
    assert!(
        server
            .resolve_connection(&owner.token)
            .expect("resolve")
            .is_none(),
        "reset revokes existing sessions"
    );
    assert_eq!(
        login(&mut server, "owner@workspace.local", "secret").status,
        401
    );
    assert_eq!(
        login(&mut server, "owner@workspace.local", "newpass123").status,
        200
    );
}

#[test]
fn invitation_message_is_delivered_safely_and_validated() {
    let (mut server, _store) = server_with_account();
    server.configure_login_rate_limits(100, 100, std::time::Duration::from_secs(60));
    let (sender, receiver) = std::sync::mpsc::sync_channel(8);
    server.set_notification_email_queue(sender);
    let owner: SessionResponse =
        common::data(&login(&mut server, "owner@workspace.local", "secret"));
    let mut invite = |message: &str| {
        server.handle(&common::v2_request_as(
            &owner.token,
            Method::Post,
            "/api/v2/members/invitations",
            Some(
                serde_json::json!({
                    "email": "alex@workspace.local",
                    "role": "Guest",
                    "message": message,
                })
                .to_string(),
            ),
        ))
    };
    let response = invite("Welcome\r\nSee you soon");
    assert_eq!(response.status, 201, "{}", response.body);
    let notice = receiver.try_recv().expect("invitation email");
    assert!(notice.body.contains("Welcome\nSee you soon"));
    assert!(!notice.body.contains("Welcome\r\nSee you soon"));

    let injected = invite("Hi\u{0007}there");
    assert_eq!(injected.status, 400, "{}", injected.body);
    let too_long = invite(&"x".repeat(1001));
    assert_eq!(too_long.status, 400, "{}", too_long.body);
}

#[test]
fn tokens_are_bound_to_purpose_and_expiry() {
    let (mut server, store) = server_with_account();
    let raw = new_email_token();
    store
        .save_email_token(&EmailToken {
            token_hash: hash_token(&raw),
            email: "owner@workspace.local".into(),
            purpose: EmailTokenPurpose::VerifyEmail,
            created_at: now_iso(),
            expires_at: ion_of_notes::auth::email_token_expiry(5),
            consumed_at: None,
        })
        .unwrap();
    let reset = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/password/reset",
        Some(serde_json::json!({ "token": raw, "new_password": "newpass123" }).to_string()),
    ));
    assert_eq!(reset.status, 400, "a verify token cannot reset a password");

    let expired_raw = new_email_token();
    store
        .save_email_token(&EmailToken {
            token_hash: hash_token(&expired_raw),
            email: "owner@workspace.local".into(),
            purpose: EmailTokenPurpose::ResetPassword,
            created_at: "2020-01-01T00:00:00Z".into(),
            expires_at: "2020-01-01T01:00:00Z".into(),
            consumed_at: None,
        })
        .unwrap();
    let expired = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/password/reset",
        Some(serde_json::json!({ "token": expired_raw, "new_password": "newpass123" }).to_string()),
    ));
    assert_eq!(expired.status, 400);
}

#[test]
fn email_tokens_and_verification_persist_in_sqlite() {
    let dir = common::temp_dir("email-tokens-sqlite");
    let path = dir.join("data.db");
    let raw = new_email_token();
    {
        let store = SqliteStore::open(&path).expect("open sqlite");
        store
            .save_email_token(&EmailToken {
                token_hash: hash_token(&raw),
                email: "person@example.com".into(),
                purpose: EmailTokenPurpose::ResetPassword,
                created_at: now_iso(),
                expires_at: ion_of_notes::auth::email_token_expiry(30),
                consumed_at: None,
            })
            .unwrap();
        assert!(!store.email_verified("person@example.com").unwrap());
        store.set_email_verified("person@example.com").unwrap();
        assert!(store.email_verified("PERSON@example.com").unwrap());
    }
    {
        let store = SqliteStore::open(&path).expect("reopen sqlite");
        assert!(store.email_verified("person@example.com").unwrap());
        assert!(
            store
                .consume_email_token(
                    &hash_token(&raw),
                    EmailTokenPurpose::VerifyEmail,
                    &now_iso(),
                )
                .unwrap()
                .is_none(),
            "wrong purpose cannot consume"
        );
        assert!(
            store
                .consume_email_token(
                    &hash_token(&raw),
                    EmailTokenPurpose::ResetPassword,
                    &now_iso(),
                )
                .unwrap()
                .is_some()
        );
        assert!(
            store
                .consume_email_token(
                    &hash_token(&raw),
                    EmailTokenPurpose::ResetPassword,
                    &now_iso(),
                )
                .unwrap()
                .is_none(),
            "single use survives restart"
        );
        store.prune_email_tokens(&now_iso()).unwrap();
    }
    let _ = std::fs::remove_dir_all(dir);
}
