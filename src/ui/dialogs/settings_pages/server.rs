//! Settings page: server.

use super::super::super::commands::Command;
use super::super::super::palette::{Palette, strong_font};
use super::super::super::view::ServerView;
use crate::ui::commands::ServerCommand;
use crate::ui::constants as metrics;
pub(in crate::ui::dialogs) fn render_server_settings(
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
        egui::RichText::new(
            "Connect to a running --serve instance. The password is sent only to that server and is not stored.",
        )
        .size(metrics::FONT_CAPTION)
        .color(palette.muted),
    );
    ui.add_space(metrics::SPACE_14);

    ui.label(
        egui::RichText::new(crate::i18n::ui_text("Server URL"))
            .size(metrics::FONT_CAPTION)
            .color(palette.text),
    );
    let mut url = server.url.clone();
    if ui
        .add(
            crate::ui::widgets::text_field(&mut url)
                .desired_width(360.0)
                .hint_text("http://127.0.0.1:8787")
                .text_color(palette.text),
        )
        .changed()
    {
        commands.push(Command::Server(ServerCommand::SetServerUrl(url)));
    }
    ui.add_space(metrics::SPACE_10);

    ui.label(
        egui::RichText::new(crate::i18n::ui_text("Email"))
            .size(metrics::FONT_CAPTION)
            .color(palette.text),
    );
    let mut email = server.email.clone();
    if ui
        .add(
            crate::ui::widgets::text_field(&mut email)
                .desired_width(360.0)
                .hint_text("owner@workspace.local")
                .text_color(palette.text),
        )
        .changed()
    {
        commands.push(Command::Server(ServerCommand::SetServerEmail(email)));
    }
    ui.add_space(metrics::SPACE_10);

    ui.label(
        egui::RichText::new(crate::i18n::ui_text("Password"))
            .size(metrics::FONT_CAPTION)
            .color(palette.text),
    );
    credential_field(ui, &mut credentials.password, String::new(), palette);
    ui.add_space(metrics::SPACE_16);

    if !server.connected {
        let mut register = server.register;
        if ui
            .checkbox(
                &mut register,
                crate::i18n::ui_text("Create an account for an invited email"),
            )
            .changed()
        {
            commands.push(Command::Server(ServerCommand::SetServerRegister(register)));
        }
        if server.register {
            credential_field(
                ui,
                &mut credentials.invite_token,
                crate::i18n::ui_text("Invitation token (inv_...)"),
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
            &mut credentials.current_password,
            crate::i18n::ui_text("Current password"),
            palette,
        );
        ui.add_space(metrics::SPACE_8);
        credential_field(
            ui,
            &mut credentials.new_password,
            crate::i18n::ui_text("New password (8+ characters)"),
            palette,
        );
        ui.add_space(metrics::SPACE_8);
        credential_field(
            ui,
            &mut credentials.confirm_password,
            crate::i18n::ui_text("Repeat the new password"),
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
        ui.add(
            crate::ui::widgets::text_field(&mut credentials.reset_email)
                .desired_width(360.0)
                .hint_text("member@workspace.local")
                .text_color(palette.text),
        );
        ui.add_space(metrics::SPACE_8);
        credential_field(
            ui,
            &mut credentials.reset_password,
            crate::i18n::ui_text("New password (8+ characters)"),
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
            "Connecting..."
        } else {
            "Connect"
        };
        if ui
            .add_enabled_ui(!server.busy, |ui| {
                crate::ui::widgets::action_button(
                    ui,
                    label,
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

    if let Some(status) = &server.status {
        ui.add_space(metrics::SPACE_10);
        ui.label(
            egui::RichText::new(status)
                .size(metrics::FONT_CAPTION)
                .color(palette.muted),
        );
    }

    ui.add_space(metrics::SECTION_GAP);
    ui.label(
        egui::RichText::new(
            "Tip: start the server with `--serve 127.0.0.1:8787 --database data/ion-of-notes.sqlite3`.",
        )
        .size(metrics::FONT_MICRO)
        .color(palette.muted),
    );
}

fn credential_field(ui: &mut egui::Ui, buffer: &mut String, hint: String, palette: &Palette) {
    let mut output = crate::ui::widgets::text_field(buffer)
        .desired_width(360.0)
        .password(true)
        .hint_text(hint)
        .text_color(palette.text)
        .show(ui);
    output.state.clear_undoer();
    output.state.store(ui.ctx(), output.response.id);
}
