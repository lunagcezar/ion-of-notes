//! Render sidebar tabs and their shared icon picker.

use super::customize::open_sidebar_menu;
use crate::i18n;
use crate::model::SidebarLayout;
use crate::model::SidebarTab;
use crate::ui::commands::Command;
use crate::ui::commands::SidebarCmd;
use crate::ui::commands::SidebarMenu;
use crate::ui::palette::Palette;
use crate::ui::widgets::ButtonStyle;
use crate::ui::widgets::action_button;
use crate::ui::widgets::tab_strip;
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::ICON_ADD;
use egui_material_icons::icons::ICON_CLOCK_LOADER_10;
use egui_material_icons::icons::ICON_HOME;

pub(in crate::ui) fn sidebar_tab_icon(tab: &SidebarTab) -> MaterialIcon {
    if tab.id == "workspace" {
        return ICON_HOME;
    }
    tab.icon
        .as_deref()
        .and_then(|icon| icon.strip_prefix("icon:"))
        .and_then(|name| {
            crate::ui::icon_catalog::ICONS
                .iter()
                .find(|entry| entry.name == name)
        })
        .map_or(ICON_CLOCK_LOADER_10, |entry| entry.icon)
}

/// Shared Material icon picker for preset and personal tab metadata.
pub(in crate::ui) fn sidebar_icon_picker(
    ui: &mut egui::Ui,
    tab: &SidebarTab,
    palette: &Palette,
) -> Option<Option<String>> {
    use crate::ui::widgets::{input_field, menu_popup, select_option};
    let icon = action_button(
        ui,
        "",
        ButtonStyle::Small,
        Some(sidebar_tab_icon(tab)),
        palette,
    )
    .on_hover_text(i18n::ui_text("Choose tab icon"));
    if tab.id == "workspace" {
        return None;
    }
    menu_popup(&icon, palette)
        .show(|ui| {
            ui.set_width(crate::ui::constants::WORKSPACE_EMOJI_PICKER_WIDTH);
            let id = ui.scope_id().with("tab_icon_filter");
            let mut query: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
            if input_field(
                ui,
                &mut query,
                &i18n::ui_text("Filter icons..."),
                ui.available_width(),
                true,
                128,
                palette,
            )
            .changed()
            {
                ui.data_mut(|data| data.insert_temp(id, query.clone()));
            }
            if let Some(icon) = crate::ui::icon_picker::icon_grid(
                ui,
                &query,
                tab.icon.as_deref().unwrap_or_default(),
                palette,
                220.0,
            ) {
                ui.close();
                return Some(Some(icon));
            }
            if tab.icon.is_some() && select_option(ui, &i18n::ui_text("Reset icon"), false, palette)
            {
                return Some(None);
            }
            None
        })
        .and_then(|popup| popup.inner)
}

pub(super) fn render_sidebar_tabs(
    ui: &mut egui::Ui,
    layout: &SidebarLayout,
    customize: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    tab_strip(ui, |ui| {
        for (index, tab) in layout.tabs.iter().enumerate() {
            let active = tab.id == layout.active_tab;
            let label = i18n::ui_text(&tab.title);
            let id = ui.scope_id().with(("sidebar_tab", &tab.id));
            // A fully collapsed tab keeps its icon and tooltip interactive.
            let width_fraction = ui.ctx().animate_bool_with_time(id, active, 0.15);
            let response = crate::ui::widgets::animated_icon_tab(
                ui,
                &label,
                active,
                sidebar_tab_icon(tab),
                width_fraction,
                palette,
            );
            let tooltip = if index < 9 {
                format!("{label} · Alt+{}", index + 1)
            } else {
                label
            };
            let response = response.on_hover_text(tooltip);
            if response.clicked() {
                if active {
                    open_sidebar_menu(
                        ui,
                        response.rect,
                        SidebarMenu::Tab(tab.id.clone()),
                        commands,
                    );
                } else {
                    commands.push(Command::CloseSidebarMenu);
                    commands.push(Command::Sidebar(SidebarCmd::SwitchTab(tab.id.clone())));
                }
            }
        }
        if customize {
            let add = action_button(ui, "", ButtonStyle::Small, Some(ICON_ADD), palette)
                .on_hover_text(i18n::ui_text("Add tab"));
            if add.clicked() {
                open_sidebar_menu(ui, add.rect, SidebarMenu::AddTab, commands);
            }
        }
    });
}
