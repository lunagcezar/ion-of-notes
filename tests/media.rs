mod common;

use base64::Engine as _;
use ion_of_notes::app::media_staging::MediaStaging;
use ion_of_notes::auth::{
    Account, AuthStore, LoginInput, MemoryAuthStore, SessionResponse, hash_password,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::media::{
    MAX_BYTES, canonical_media_name, extension_allowed, validate_bytes, validate_video,
    validate_video_info,
};
use ion_of_notes::model::{Workspace, now_iso};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};
use ion_of_notes::store::{NoCollabStore, NoStore};
use ion_of_notes::webhooks::{WebhookEventType, WebhookSubscriptionInput};

const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 1, 115, 82, 71, 66, 0, 174, 206, 28, 233, 0, 0, 0, 4, 103, 65,
    77, 65, 0, 0, 177, 143, 11, 252, 97, 5, 0, 0, 0, 9, 112, 72, 89, 115, 0, 0, 14, 195, 0, 0, 14,
    195, 1, 199, 111, 168, 100, 0, 0, 0, 13, 73, 68, 65, 84, 24, 87, 99, 248, 207, 192, 240, 31, 0,
    5, 0, 1, 255, 166, 92, 155, 93, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

#[test]
fn staged_video_is_private_and_has_a_bounded_handoff_lifecycle() {
    use std::time::{Duration, SystemTime};

    let directory = common::temp_dir("private-media-staging");
    let root = directory.join("media-staging");
    let first = MediaStaging::new(root.clone(), uuid::Uuid::new_v4());
    let second = MediaStaging::new(root.clone(), uuid::Uuid::new_v4());
    let cancelled = first
        .stage("same video.mp4", "video/mp4", b"first bytes")
        .unwrap();
    let accepted = second
        .stage("same video.mp4", "video/mp4", b"second bytes")
        .unwrap();
    let dropped_path = cancelled.path().to_owned();
    let accepted_path = accepted.path().to_owned();
    assert_ne!(
        dropped_path.parent().unwrap().parent(),
        accepted_path.parent().unwrap().parent()
    );
    assert_eq!(std::fs::read(&accepted_path).unwrap(), b"second bytes");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&accepted_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    #[cfg(windows)]
    {
        common::assert_owner_private_acl(&root);
        common::assert_owner_private_acl(&accepted_path);
    }

    drop(cancelled);
    assert!(!dropped_path.exists());
    let rejected = first
        .stage("same video.mp4", "video/mp4", b"never opened")
        .unwrap();
    let rejected_path = rejected.path().to_owned();
    assert!(rejected.hand_off(|_| Err("no player".to_owned())).is_err());
    assert!(!rejected_path.exists());
    accepted
        .hand_off(|path| {
            assert_eq!(path, accepted_path);
            Ok(())
        })
        .unwrap();
    assert!(accepted_path.exists());

    let unrelated = root.join("keep.txt");
    std::fs::write(&unrelated, b"outside the staging inventory").unwrap();
    #[cfg(unix)]
    let (linked_session, outside_video) = {
        let outside = MediaStaging::new(directory.join("outside"), uuid::Uuid::new_v4());
        let video = outside
            .stage("outside.mp4", "video/mp4", b"outside")
            .unwrap();
        let video_path = video.path().to_owned();
        video.hand_off(|_| Ok(())).unwrap();
        let link = root.join(format!("session-{}", uuid::Uuid::new_v4()));
        std::os::unix::fs::symlink(video_path.parent().unwrap().parent().unwrap(), &link).unwrap();
        (link, video_path)
    };
    assert_eq!(MediaStaging::sweep(&root, SystemTime::now()).unwrap(), 0);
    let later = SystemTime::now() + Duration::from_secs(25 * 3600);
    let unexpected = accepted_path.parent().unwrap().join("keep-also.txt");
    std::fs::write(&unexpected, b"not owned by media staging").unwrap();
    assert_eq!(MediaStaging::sweep(&root, later).unwrap(), 0);
    assert!(unexpected.is_file());
    assert!(accepted_path.exists());
    std::fs::remove_file(unexpected).unwrap();
    assert_eq!(MediaStaging::sweep(&root, later).unwrap(), 1);
    assert!(!accepted_path.exists());
    assert_eq!(
        std::fs::read(unrelated).unwrap(),
        b"outside the staging inventory"
    );
    #[cfg(unix)]
    {
        assert!(
            std::fs::symlink_metadata(linked_session)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read(outside_video).unwrap(), b"outside");
    }
    std::fs::remove_dir_all(directory).unwrap();
}

fn server_with_account() -> WorkspaceServer {
    let workspace = Workspace::seed("media-test");
    let collab = CollabState::new();
    let owner = collab
        .members
        .iter()
        .find(|member| member.role == ion_of_notes::collab::Role::Owner)
        .unwrap();
    let store = MemoryAuthStore::default();
    store
        .upsert_account(&Account {
            id: format!("account-{}", owner.id),
            member_id: owner.id.clone(),
            email: owner.email.to_lowercase(),
            password_hash: hash_password("secret").unwrap(),
            created_at: now_iso(),
        })
        .unwrap();
    WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, NoCollabStore, store)
}

fn login(server: &mut WorkspaceServer) -> String {
    let response = server.handle(&common::v2_request(
        Method::Post,
        "/api/v2/auth/login",
        Some(
            serde_json::to_string(&LoginInput {
                email: "owner@workspace.local".into(),
                password: "secret".into(),
            })
            .unwrap(),
        ),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    common::data::<SessionResponse>(&response).token
}

fn media_request(token: &str, path: &str, bytes: &[u8]) -> ion_of_notes::server::ApiRequest {
    let mut request = common::v2_request_as(token, Method::Post, path, None);
    request.body_bytes = Some(bytes.to_vec());
    request
}

#[test]
fn shared_media_pipeline_enforces_policy_without_desktop() {
    assert_eq!(MAX_BYTES, 5 * 1024 * 1024);
    assert!(extension_allowed("photo.PNG"));
    assert!(!extension_allowed("notes.txt"));

    let image = validate_bytes(PNG, 256).expect("valid png");
    assert_eq!(image.mime, "image/webp");
    assert!(image.data.starts_with(b"RIFF"));
    assert_eq!(&image.data[8..12], b"WEBP");

    let one_bit = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAgAAAAEAQAAAACbtkNdAAAAEElEQVR4nGNYxRDKsIohFAAIqgH/HV1+1gAAAABJRU5ErkJggg==")
        .unwrap();
    let kept = validate_bytes(&one_bit, 256).expect("valid 1-bit png");
    assert_eq!(kept.mime, "image/png");
    assert_eq!((kept.width, kept.height), (8, 4));

    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="red"/></svg>"#;
    let sanitized = validate_bytes(svg, 32).expect("valid svg");
    assert_eq!(sanitized.mime, "image/svg+xml");
    assert!(
        String::from_utf8(sanitized.data)
            .unwrap()
            .starts_with("<svg")
    );

    let unsafe_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    assert!(validate_bytes(unsafe_svg, 32).is_err());
    let event_svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onmouseover="alert(1)"><rect width="4" height="4"/></svg>"#;
    assert!(validate_bytes(event_svg, 32).is_err());
    assert!(validate_bytes(&vec![0u8; MAX_BYTES + 1], 32).is_err());

    let mp4 = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    assert_eq!(validate_video(mp4).expect("mp4").mime, "video/mp4");
    let info = validate_video_info(mp4).expect("borrowed mp4");
    assert_eq!((info.mime, info.extension), ("video/mp4", "mp4"));
    let webm = b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\xf7\x81\x01\x42\xf2\x81\x04\x42\xf3\x81\x08\x42\x82\x84webm";
    assert_eq!(validate_video(webm).expect("webm").mime, "video/webm");
    let info = validate_video_info(webm).expect("borrowed webm");
    assert_eq!((info.mime, info.extension), ("video/webm", "webm"));
    assert!(validate_video(b"not a video").is_err());
    assert!(validate_video_info(b"not a video").is_err());

    let mp4 = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    assert_eq!(validate_video(mp4).expect("mp4").mime, "video/mp4");
    let info = validate_video_info(mp4).expect("borrowed mp4");
    assert_eq!((info.mime, info.extension), ("video/mp4", "mp4"));
    let webm = b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\xf7\x81\x01\x42\xf2\x81\x04\x42\xf3\x81\x08\x42\x82\x84webm";
    assert_eq!(validate_video(webm).expect("webm").mime, "video/webm");
    let info = validate_video_info(webm).expect("borrowed webm");
    assert_eq!((info.mime, info.extension), ("video/webm", "webm"));
    assert!(validate_video(b"not a video").is_err());
    assert!(validate_video_info(b"not a video").is_err());

    let existing = vec!["ion-workspace-getting-started-subpage-20261218.webp".to_string()];
    assert_eq!(
        canonical_media_name(
            "Ion Workspace",
            &["Getting Started".into(), "Subpage".into()],
            "webp",
            "20261218",
            &[],
        ),
        "ion-workspace-getting-started-subpage-20261218.webp"
    );
    assert_eq!(
        canonical_media_name(
            "Ion Workspace",
            &["Getting Started".into(), "Subpage".into()],
            "webp",
            "20261218",
            &existing,
        ),
        "ion-workspace-getting-started-subpage-20261218-2.webp"
    );
}

#[test]
fn media_upload_requires_auth_validates_and_stores_workspace_assets() {
    let mut server = server_with_account();
    server.use_uploads_dir(common::temp_dir("media-uploads"));
    let anonymous = server.handle(&media_request("bad-token", "/api/v2/media", PNG));
    assert_eq!(anonymous.status, 401, "{}", anonymous.body);

    let token = login(&mut server);
    let response = server.handle(&media_request(
        &token,
        "/api/v2/media?page_id=p-home&kind=page_icon",
        PNG,
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let descriptor: serde_json::Value = common::data(&response);
    assert_eq!(descriptor["mime"], "image/webp");
    assert_eq!(descriptor["extension"], "webp");
    assert_eq!(descriptor["kind"], "PageIcon");
    let name = descriptor["name"].as_str().expect("name");
    assert!(name.starts_with("media-test-home-"), "{name}");
    assert!(name.ends_with(".webp"), "{name}");
    assert_eq!(server.workspace.assets.len(), 1);
    assert_eq!(
        server.workspace.assets[0].id,
        descriptor["id"].as_str().unwrap()
    );
    let asset_id = descriptor["id"].as_str().unwrap();
    let fetch = server.handle(&common::v2_request_as(
        &token,
        Method::Get,
        &format!("/api/v2/media/{asset_id}"),
        None,
    ));
    assert_eq!(fetch.status, 200, "{}", fetch.body);
    let stored: serde_json::Value = common::data(&fetch);
    assert_eq!(stored["mime"], "image/webp");
    assert!(stored["data"].as_str().is_some_and(|data| !data.is_empty()));

    server.allow_insecure_webhooks(true);
    let subscription = server
        .create_webhook(WebhookSubscriptionInput {
            url: "http://127.0.0.1:9/hook".into(),
            events: vec![WebhookEventType::FileUploadCompleted],
        })
        .unwrap();
    server
        .verify_webhook(&subscription.id, &subscription.verification_token)
        .unwrap();
    let video = server.handle(&media_request(
        &token,
        "/api/v2/media/video?page_id=p-home",
        b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2",
    ));
    assert_eq!(video.status, 201, "{}", video.body);
    let video_data: serde_json::Value = common::data(&video);
    assert_eq!(video_data["mime"], "video/mp4");
    assert!(video_data["name"].as_str().unwrap().ends_with(".mp4"));
    assert!(
        server
            .workspace
            .file_uploads
            .iter()
            .any(|upload| upload.id == video_data["id"].as_str().unwrap())
    );
    let video_id = video_data["id"].as_str().expect("video id");
    let stored = server
        .workspace
        .file_uploads
        .iter()
        .find(|upload| upload.id == video_id)
        .unwrap();
    assert_eq!(
        video_data["file_upload"],
        serde_json::to_value(stored).unwrap()
    );
    assert!(stored.created_by.is_some());
    let listed = server.handle(&common::v2_request_as(
        &token,
        Method::Get,
        "/api/v2/media/video?page_id=p-home",
        None,
    ));
    assert_eq!(listed.status, 200, "{}", listed.body);
    let listed_data: serde_json::Value = common::data(&listed);
    assert!(
        listed_data
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == video_id)
    );
    assert!(
        server.collab.webhook_queue.iter().any(|event| {
            event.r#type == WebhookEventType::FileUploadCompleted
                && event.entity.id == video_id
                && event.entity.r#type == "file_upload"
        }),
        "video upload queues file_upload.completed through DomainEvent"
    );
    let ticket = server.handle(&common::v2_request_as(
        &token,
        Method::Post,
        &format!("/api/v2/media/blob/{video_id}/ticket"),
        None,
    ));
    assert_eq!(ticket.status, 200, "{}", ticket.body);
    let ticket_data: serde_json::Value = common::data(&ticket);
    assert!(
        ticket_data["ticket"]
            .as_str()
            .is_some_and(|value| value.starts_with("mt_"))
    );
    let invalid_video = server.handle(&media_request(&token, "/api/v2/media/video", b"not video"));
    assert_eq!(invalid_video.status, 400, "{}", invalid_video.body);

    let unsafe_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    let rejected = server.handle(&media_request(&token, "/api/v2/media", unsafe_svg));
    assert_eq!(rejected.status, 400, "{}", rejected.body);
    assert_eq!(server.workspace.assets.len(), 1);

    let oversized = server.handle(&media_request(
        &token,
        "/api/v2/media",
        &vec![0u8; MAX_BYTES + 1],
    ));
    assert_eq!(oversized.status, 400, "{}", oversized.body);

    let missing_page = server.handle(&media_request(&token, "/api/v2/media?page_id=missing", PNG));
    assert_eq!(missing_page.status, 404, "{}", missing_page.body);

    server.configure_upload_limits(10, 10);
    let quota = server.handle(&media_request(&token, "/api/v2/media", PNG));
    assert_eq!(quota.status, 400, "{}", quota.body);
    assert!(quota.body.contains("quota"), "{}", quota.body);
    let _ = std::fs::remove_dir_all(server.uploads_dir());
}

#[test]
fn local_video_upload_accepts_real_sized_files_above_attachment_limits() {
    let mut server = server_with_account();
    server.use_uploads_dir(common::temp_dir("local-sized-video"));
    let token = login(&mut server);
    let mut video = vec![0u8; 3 * 1024 * 1024];
    let header = b"\x00\x00\x00\x18ftypisom\x00\x00";
    video[..header.len()].copy_from_slice(header);
    let response = server.handle(&media_request(
        &token,
        "/api/v2/media/video?page_id=p-home",
        &video,
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let data: serde_json::Value = common::data(&response);
    let id = data["id"].as_str().unwrap();
    assert_eq!(server.read_video_blob(id).unwrap(), video);
    let _ = std::fs::remove_dir_all(server.uploads_dir());
}

#[test]
fn video_validation_enforces_the_shared_five_megabyte_image_and_fifty_megabyte_video_limits() {
    assert_eq!(ion_of_notes::media::MAX_ATTACHMENT_BYTES, 5 * 1024 * 1024);
    assert_eq!(ion_of_notes::media::MAX_VIDEO_BYTES, 50 * 1024 * 1024);
    let mut oversized = vec![0u8; ion_of_notes::media::MAX_VIDEO_BYTES + 1];
    oversized[4..8].copy_from_slice(b"ftyp");
    oversized[8..12].copy_from_slice(b"isom");
    assert!(validate_video(&oversized).is_err());
}

#[test]
fn rejected_or_failed_media_staging_leaves_no_files() {
    use ion_of_notes::media::MAX_VIDEO_BYTES;

    use ion_of_notes::app::media_staging::{StagingPhase, staging_error};

    let directory = common::temp_dir("media-staging-cleanup");
    let root = directory.join("media-staging");
    let staging = MediaStaging::new(root.clone(), uuid::Uuid::new_v4());
    let invalid = staging.stage("empty.mp4", "video/mp4", b"").unwrap_err();
    assert_eq!(staging_error(&invalid), Some(StagingPhase::Validate));
    let oversized = staging
        .stage("large.mp4", "video/mp4", &vec![0u8; MAX_VIDEO_BYTES + 1])
        .unwrap_err();
    assert_eq!(staging_error(&oversized), Some(StagingPhase::Validate));
    assert!(
        !root.exists(),
        "rejected input must not create staging roots"
    );
    let blocked_root = directory.join("blocked-root");
    std::fs::write(&blocked_root, b"not a directory").unwrap();
    let blocked = MediaStaging::new(blocked_root.clone(), uuid::Uuid::new_v4());
    let root_failure = blocked
        .stage("recording.mp4", "video/mp4", b"video bytes")
        .unwrap_err();
    assert_eq!(staging_error(&root_failure), Some(StagingPhase::Root));
    assert_eq!(root_failure.kind(), std::io::ErrorKind::InvalidInput);
    std::fs::remove_file(blocked_root).unwrap();

    let staged = staging
        .stage("recording.mp4", "video/mp4", b"video bytes")
        .unwrap();
    let video = staged.path().to_owned();
    let stage = video.parent().unwrap().to_owned();
    let session = stage.parent().unwrap().to_owned();
    let failure = staged.hand_off(|_| Err("player rejected the handoff".into()));
    assert!(failure.is_err());
    assert!(!video.exists());
    assert!(!stage.exists());
    assert!(!session.exists());
    assert!(root.is_dir());
    std::fs::remove_dir_all(directory).unwrap();
}
