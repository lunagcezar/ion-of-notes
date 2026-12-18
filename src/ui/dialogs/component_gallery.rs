//! Interactive examples of the shared desktop controls in development builds.

use egui::{Context, Id, Margin, RichText, Ui};
use egui_material_icons::icons::ICON_ADD;

use super::settings::nav_item;
use crate::i18n::ui_text;
use crate::ui::constants::{SETTINGS_FIELD_WIDTH, SPACE_16, SPACE_24, SPACE_28};
use crate::ui::icons::{draw_page, draw_search};
use crate::ui::palette::{Palette, apply_theme};
use crate::ui::widgets::{
    ButtonStyle, action_button, button_group_column, button_group_row, form_dialog, input_field,
    labeled_icon_button, section_heading, select_option_with_detail, select_popup, setting_row,
    tab_button, tab_button_with_detail, tab_strip, text_field, toggle_button,
};

pub(in crate::ui) struct ComponentGallery {
    dark: bool,
    selected_tab: usize,
    selected_option: usize,
    navigation_selected: bool,
    setting: bool,
    dialog_open: bool,
    filter: String,
    text: String,
}

impl ComponentGallery {
    pub(in crate::ui) fn new(dark: bool) -> Self {
        Self {
            dark,
            selected_tab: 0,
            selected_option: 0,
            navigation_selected: false,
            setting: true,
            dialog_open: false,
            filter: "Example".into(),
            text: String::new(),
        }
    }

    pub(in crate::ui) fn render(&mut self, ui: &mut Ui, ctx: &Context) -> bool {
        let palette = Palette::for_theme(self.dark);
        let mut close = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(palette.content)
                    .inner_margin(Margin::same(SPACE_24 as i8)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("component_gallery")
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.heading("Component gallery");
                            close = action_button(
                                ui,
                                "Close gallery",
                                ButtonStyle::Small,
                                None,
                                &palette,
                            )
                            .clicked();
                        });
                        self.render_buttons(ui, ctx, &palette);
                        self.render_navigation(ui, &palette);
                        self.render_fields(ui, &palette);
                        self.render_overlays(ui, &palette);
                        section_heading(ui, "Status", &palette);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Loading");
                        });
                        ui.label(RichText::new("Could not finish saving.").color(palette.danger));
                        ui.label(RichText::new("Local changes saved.").color(palette.muted));
                    });
            });
        if self.dialog_open {
            let modal = form_dialog(
                ctx,
                Id::unique("gallery_dialog"),
                SETTINGS_FIELD_WIDTH,
                &palette,
                |ui| {
                    ui.heading("Sample dialog");
                    action_button(
                        ui,
                        "Close sample dialog",
                        ButtonStyle::Primary,
                        None,
                        &palette,
                    )
                    .clicked()
                },
            );
            self.dialog_open = !(modal.inner || modal.should_close());
        }
        close
    }

    fn render_buttons(&mut self, ui: &mut Ui, ctx: &Context, palette: &Palette) {
        section_heading(ui, "Buttons", palette);
        button_group_row(ui, |ui| {
            for (label, style, icon) in [
                ("Primary action", ButtonStyle::Primary, Some(ICON_ADD)),
                ("Small action", ButtonStyle::Small, None),
                ("Danger action", ButtonStyle::Danger, None),
            ] {
                action_button(ui, label, style, icon, palette);
            }
            ui.add_enabled_ui(false, |ui| {
                action_button(ui, "Disabled action", ButtonStyle::Small, None, palette);
            });
            labeled_icon_button(ui, SPACE_28, "Search icon button", palette, draw_search);
        });
        ui.add_space(SPACE_16);
        button_group_column(ui, |ui| {
            action_button(ui, "Primary action", ButtonStyle::Primary, None, palette);
            action_button(ui, "Small action", ButtonStyle::Small, None, palette);
        });
        ui.add_space(SPACE_16);
        tab_strip(ui, |ui| {
            for (dark, name) in [(true, "Dark"), (false, "Light")] {
                if tab_button(ui, &ui_text(name), self.dark == dark, None, palette).clicked() {
                    self.dark = dark;
                    apply_theme(ctx, dark, false);
                    ctx.request_repaint();
                }
            }
        });
    }

    fn render_navigation(&mut self, ui: &mut Ui, palette: &Palette) {
        section_heading(ui, "Navigation and tabs", palette);
        if nav_item(
            ui,
            "Sample navigation row",
            self.navigation_selected,
            palette,
            draw_page,
        )
        .clicked()
        {
            self.navigation_selected = !self.navigation_selected;
        }
        tab_strip(ui, |ui| {
            for (index, (label, count)) in
                [("Guests", "2"), ("Members", "8")].into_iter().enumerate()
            {
                if tab_button_with_detail(
                    ui,
                    &ui_text(label),
                    self.selected_tab == index,
                    None,
                    Some(count),
                    palette,
                )
                .clicked()
                {
                    self.selected_tab = index;
                }
            }
        });
    }

    fn render_fields(&mut self, ui: &mut Ui, palette: &Palette) {
        section_heading(ui, "Fields and settings rows", palette);
        ui.add(
            text_field(&mut self.text)
                .hint_text("Sample text field")
                .desired_width(SETTINGS_FIELD_WIDTH),
        );
        input_field(
            ui,
            &mut self.filter,
            "Filter examples",
            SETTINGS_FIELD_WIDTH,
            true,
            65,
            palette,
        );
        setting_row(
            ui,
            "Use Enter to add a new line",
            "Use Ctrl+Enter to send a comment.",
            palette,
            |ui| {
                if toggle_button(
                    ui,
                    if self.setting { "On" } else { "Off" },
                    self.setting,
                    palette,
                )
                .clicked()
                {
                    self.setting = !self.setting;
                }
            },
        );
    }

    fn render_overlays(&mut self, ui: &mut Ui, palette: &Palette) {
        section_heading(ui, "Menus and dialogs", palette);
        let choices = [
            ("First option", "Includes a short description"),
            ("Second option", "Also shown inside the option row"),
        ];
        tab_strip(ui, |ui| {
            select_popup(ui, choices[self.selected_option].0, None, palette, |ui| {
                for (index, (label, detail)) in choices.into_iter().enumerate() {
                    if select_option_with_detail(
                        ui,
                        label,
                        Some(detail),
                        self.selected_option == index,
                        palette,
                    ) {
                        self.selected_option = index;
                    }
                }
            });
            if action_button(ui, "Open sample dialog", ButtonStyle::Small, None, palette).clicked()
            {
                self.dialog_open = true;
            }
        });
    }
}
