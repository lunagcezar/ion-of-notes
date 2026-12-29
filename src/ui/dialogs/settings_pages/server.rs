//! Settings page: server.

use super::super::super::commands::Command;
use super::super::super::palette::{Palette, strong_font};
use super::super::super::view::ServerView;
use crate::ui::commands::ServerCommand;
use crate::ui::constants as metrics;
use crate::ui::widgets::{checkbox, credential_field, form_field};

pub(in crate::ui::dialogs) fn render_server_settings(
    ui: &mut egui::Ui,
    server: &ServerView,
    credentials: &mut crate::ui::app::ServerCredentials,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    ui.add_enabled_ui(!server.busy, |ui| {
        render_server_settings_inner(ui, server, credentials, palette, commands);
    });
}

fn render_server_settings_inner(
    ui: &mut egui::Ui,
    server: &ServerView,
    credentials: &mut crate::ui::app::ServerCredentials,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    ui.label(
        egui::RichText::new(crate::i18n::ui_text("Self-hosted server"))
            .font(strong_font(metrics::FONT_SUBTITLE))
            .color(palette.text),
    );
    ui.add_space(metrics::SPACE_6);
    ui.label(
        egui::RichText::new(crate::i18n::ui_text(
            "Connect to a running --serve instance. The password is sent only to that server and is not stored.",
        ))
        .size(metrics::FONT_CAPTION)
        .color(palette.muted),
    );
    if let Some(action) = server.account_operation.action {
        let pending = crate::i18n::ui_text(action.busy_label());
        ui.add_space(metrics::SPACE_10);
        let response = ui.label(
            egui::RichText::new(&pending)
                .size(metrics::FONT_CAPTION)
                .color(palette.muted),
        );
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, pending.as_str()));
    }
    ui.add_space(metrics::SPACE_14);

    let mut url = server.url.clone();
    if form_field(
        ui,
        "Server URL",
        "http://127.0.0.1:8787",
        &mut url,
        metrics::SERVER_FORM_FIELD_WIDTH,
        palette,
    )
    .changed()
    {
        commands.push(Command::Server(ServerCommand::SetServerUrl(url)));
    }
    ui.add_space(metrics::SPACE_6);
    ui.label(
        egui::RichText::new(crate::i18n::ui_text(
            "Add comma-separated URLs for failover. The client tries them in order and remembers the last reachable node.",
        ))
        .size(metrics::FONT_CAPTION)
        .color(palette.muted),
    );
    if server.connected {
        if let Some(active) = &server.active_url {
            ui.add_space(metrics::SPACE_6);
            let mut active_label = crate::i18n::ui_text("Active node");
            active_label.push(':');
            active_label.push(' ');
            active_label.push_str(active);
            ui.label(
                egui::RichText::new(active_label)
                    .size(metrics::FONT_CAPTION)
                    .color(palette.accent),
            );
        }
        if server.endpoint_count > 1 {
            ui.label(
                egui::RichText::new(crate::i18n::ui_text(
                    "Failover ready: multiple endpoints configured.",
                ))
                .size(metrics::FONT_CAPTION)
                .color(palette.muted),
            );
        }
    }
    if let Some(status) = &server.status {
        ui.add_space(metrics::SPACE_6);
        ui.label(
            egui::RichText::new(status)
                .size(metrics::FONT_CAPTION)
                .color(palette.muted),
        );
    }
    ui.add_space(metrics::SPACE_10);

    let mut email = server.email.clone();
    if form_field(
        ui,
        "Email",
        "owner@workspace.local",
        &mut email,
        metrics::SERVER_FORM_FIELD_WIDTH,
        palette,
    )
    .changed()
    {
        commands.push(Command::Server(ServerCommand::SetServerEmail(email)));
    }
    ui.add_space(metrics::SPACE_10);

    credential_field(
        ui,
        Some("Password"),
        "",
        &mut credentials.password,
        metrics::SERVER_FORM_FIELD_WIDTH,
        palette,
    );
    ui.add_space(metrics::SPACE_16);

    if !server.connected {
        let mut register = server.register;
        if checkbox(
            ui,
            &mut register,
            &crate::i18n::ui_text("Create an account for an invited email"),
            palette,
        )
        .changed()
        {
            commands.push(Command::Server(ServerCommand::SetServerRegister(register)));
        }
        if server.register {
            credential_field(
                ui,
                Some("Invitation token (inv_...)"),
                "",
                &mut credentials.invite_token,
                metrics::SERVER_FORM_FIELD_WIDTH,
                palette,
            );
        }
    }

    if server.connected {
        ui.add_space(metrics::SECTION_GAP);
        ui.label(
            egui::RichText::new(crate::i18n::ui_text("Change password"))
                .size(metrics::FONT_CAPTION)
                .color(palette.text),
        );
        credential_field(
            ui,
            Some("Current password"),
            "",
            &mut credentials.current_password,
            metrics::SERVER_FORM_FIELD_WIDTH,
            palette,
        );
        ui.add_space(metrics::SPACE_8);
        credential_field(
            ui,
            Some("New password (8+ characters)"),
            "",
            &mut credentials.new_password,
            metrics::SERVER_FORM_FIELD_WIDTH,
            palette,
        );
        ui.add_space(metrics::SPACE_8);
        credential_field(
            ui,
            Some("Repeat the new password"),
            "",
            &mut credentials.confirm_password,
            metrics::SERVER_FORM_FIELD_WIDTH,
            palette,
        );
        ui.add_space(metrics::SPACE_8);
        if crate::ui::widgets::action_button(
            ui,
            &crate::i18n::ui_text("Change password"),
            crate::ui::widgets::ButtonStyle::Primary,
            None,
            palette,
        )
        .clicked()
        {
            commands.push(Command::Server(ServerCommand::ChangeServerPassword));
        }

        ui.add_space(metrics::SECTION_GAP);
        ui.label(
            egui::RichText::new(crate::i18n::ui_text("Reset a member password (owner)"))
                .size(metrics::FONT_CAPTION)
                .color(palette.text),
        );
        form_field(
            ui,
            "Member email",
            "member@workspace.local",
            &mut credentials.reset_email,
            metrics::SERVER_FORM_FIELD_WIDTH,
            palette,
        );
        ui.add_space(metrics::SPACE_8);
        credential_field(
            ui,
            Some("New password (8+ characters)"),
            "",
            &mut credentials.reset_password,
            metrics::SERVER_FORM_FIELD_WIDTH,
            palette,
        );
        ui.add_space(metrics::SPACE_8);
        if crate::ui::widgets::action_button(
            ui,
            &crate::i18n::ui_text("Reset member password"),
            crate::ui::widgets::ButtonStyle::Primary,
            None,
            palette,
        )
        .clicked()
        {
            commands.push(Command::Server(ServerCommand::ResetServerPassword));
        }
    }

    if server.connected {
        ui.label(
            egui::RichText::new(crate::i18n::ui_text("Connected"))
                .size(metrics::FONT_CAPTION)
                .color(palette.accent),
        );
        if crate::ui::widgets::action_button(
            ui,
            &crate::i18n::ui_text("Disconnect and use local workspace"),
            crate::ui::widgets::ButtonStyle::Primary,
            None,
            palette,
        )
        .clicked()
        {
            commands.push(Command::Server(ServerCommand::DisconnectServer));
        }
    } else {
        let label = if server.busy {
            crate::i18n::ui_text("Connecting...")
        } else {
            crate::i18n::ui_text("Connect")
        };
        if ui
            .add_enabled_ui(!server.busy, |ui| {
                crate::ui::widgets::action_button(
                    ui,
                    &label,
                    crate::ui::widgets::ButtonStyle::Primary,
                    None,
                    palette,
                )
            })
            .inner
            .clicked()
        {
            commands.push(Command::Server(ServerCommand::ConnectServer));
        }
    }

    ui.add_space(metrics::SECTION_GAP);
    ui.label(
        egui::RichText::new(crate::i18n::ui_text(
            "Tip: start the server with `--serve 127.0.0.1:8787 --database data/ion-of-notes.sqlite3`.",
        ))
        .size(metrics::FONT_MICRO)
        .color(palette.muted),
    );
}
