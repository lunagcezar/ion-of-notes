mod common;

use ion_of_notes::client::Client;
use ion_of_notes::collab::{Access, Role, Share, WorkspaceInvitationInput};
use ion_of_notes::model::Workspace;
use ion_of_notes::server::WorkspaceServer;

#[test]
fn local_mode_sharing_uses_the_client_path_and_persists_without_tokens() {
    let server = WorkspaceServer::new(Workspace::seed("local-sharing"));
    let mut client = Client::with_token(server, "owner-token");
    let share = Share {
        page_id: "p-home".to_string(),
        subject: "Everyone at workspace".to_string(),
        access: Access::View,
    };
    let saved = client.set_share(&share).expect("local share saved");
    assert_eq!(saved.access, Access::View);
    let listed = client
        .list_shares(Some("p-home"))
        .expect("local share listed");
    assert!(
        listed
            .iter()
            .any(|candidate| candidate.page_id == "p-home" && candidate.access == Access::View)
    );

    let invitation = client
        .invite_to_workspace(&WorkspaceInvitationInput {
            email: "friend@workspace.local".to_string(),
            role: Role::Guest,
            message: "Welcome".to_string(),
        })
        .expect("local invitation");
    assert_eq!(invitation.member.email, "friend@workspace.local");
    assert!(
        invitation.token.is_none(),
        "local invitations never mint remote registration tokens"
    );
    assert!(!invitation.email_queued);
    let members = client.list_members().expect("members");
    assert!(
        members
            .iter()
            .any(|member| member.email == "friend@workspace.local")
    );
}
