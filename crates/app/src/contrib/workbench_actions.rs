//! The workbench's own commands, keybindings and menu entries:
//! layout toggles, editor management, the palette, with VS Code's command ids and default keys.

use gpui_kit::App;

use crate::{
    platform::{
        commands::{self, Command},
        contributions, keybindings,
        menus::{self, MenuEntry},
        notifications, output,
    },
    workbench::{self, editors, quick_input},
};

fn layout(cx: &mut App, f: impl FnOnce(&mut workbench::Workbench)) {
    workbench::update(cx, |wb, cx| {
        f(wb);
        wb.save_layout();
        cx.notify();
    });
}

fn flag(cx: &App, f: impl Fn(&workbench::Workbench) -> bool) -> bool {
    workbench::read(cx, |wb, _| f(wb)).unwrap_or(false)
}

pub fn activate(cx: &mut App) {
    let multiple_tabs = |cx: &App| editors::group_editor_count(cx) > 1;
    let has_editor = |cx: &App| editors::has_active_editor(cx);

    type Entry = (Command, &'static [&'static str], Option<MenuEntry>);
    let list: Vec<Entry> = vec![
        // The palette.
        (
            Command::new("workbench.action.showCommands", "Show All Commands", quick_input::show_command_palette),
            &["ctrl+shift+p", "f1"],
            Some(MenuEntry::new("view", "1_open", 1., "workbench.action.showCommands").title("Command Palette...")),
        ),
        // Layout.
        (
            Command::new("workbench.action.togglePanel", "Toggle Panel Visibility", |_, cx| {
                layout(cx, |wb| {
                    wb.panel_visible = !wb.panel_visible;
                    wb.panel_maximized = false;
                })
            })
            .category("View"),
            &["ctrl+j"],
            Some(
                MenuEntry::new("view", "2_appearance", 2., "workbench.action.togglePanel")
                    .title("Panel")
                    .checked(|cx| flag(cx, |wb| wb.panel_visible)),
            ),
        ),
        (
            Command::new("workbench.action.toggleMaximizedPanel", "Toggle Maximized Panel", |_, cx| {
                layout(cx, |wb| {
                    wb.panel_visible = true;
                    wb.panel_maximized = !wb.panel_maximized;
                })
            })
            .category("View"),
            &[],
            Some(
                MenuEntry::new("view", "2_appearance", 3., "workbench.action.toggleMaximizedPanel")
                    .title("Maximize Panel")
                    .checked(|cx| flag(cx, |wb| wb.panel_visible && wb.panel_maximized)),
            ),
        ),
        (
            Command::new("workbench.action.toggleStatusbarVisibility", "Toggle Status Bar Visibility", |_, cx| {
                // A setting, as in VS Code (workbench.statusBar.visible); the settings feature applies it.
                let visible = crate::platform::configuration::get_bool(cx, "workbench.statusBar.visible");
                crate::platform::configuration::update(cx, "workbench.statusBar.visible", (!visible).into());
            })
            .category("View"),
            &[],
            Some(
                MenuEntry::new("view", "2_appearance", 4., "workbench.action.toggleStatusbarVisibility")
                    .title("Status Bar")
                    .checked(|cx| flag(cx, |wb| wb.status_bar_visible)),
            ),
        ),
        (
            Command::new("notifications.showList", "Show Notifications", |_, cx| {
                // The bell closes what it opened.
                let open = notifications::is_open(cx);
                notifications::set_open(cx, !open);
            })
            .category("Notifications"),
            &["ctrl+k ctrl+shift+n"],
            None,
        ),
        (
            Command::new("notifications.hideList", "Hide Notifications", |_, cx| {
                notifications::set_open(cx, false);
                notifications::hide_shown(cx);
            })
            .category("Notifications"),
            &[],
            None,
        ),
        (
            Command::new("notifications.clearAll", "Clear All Notifications", |_, cx| {
                notifications::clear(cx)
            })
            .category("Notifications"),
            &[],
            None,
        ),
        (
            Command::new("workbench.action.resetLayout", "Reset View Locations", |_, cx| {
                layout(cx, |wb| {
                    wb.panel_visible = false;
                    wb.panel_maximized = false;
                    wb.status_bar_visible = true;
                    wb.panel_height = 250.;
                })
            })
            .category("View"),
            &[],
            Some(MenuEntry::new("view", "2_appearance", 9., "workbench.action.resetLayout").title("Reset Layout")),
        ),
        // Editors.
        (
            Command::new("workbench.action.files.save", "Save", editors::save_active).category("File").enabled(has_editor),
            &["ctrl+s"],
            Some(MenuEntry::new("file", "4_save", 1., "workbench.action.files.save")),
        ),
        (
            Command::new("workbench.action.files.saveAll", "Save All", editors::save_all).category("File").enabled(editors::any_dirty),
            &["ctrl+k s"],
            Some(MenuEntry::new("file", "4_save", 2., "workbench.action.files.saveAll")),
        ),
        (
            Command::new("workbench.action.closeActiveEditor", "Close Editor", editors::close_active_editor)
                .category("View")
                .enabled(has_editor),
            &["ctrl+w", "ctrl+f4"],
            Some(MenuEntry::new("file", "6_close", 1., "workbench.action.closeActiveEditor")),
        ),
        (
            Command::new("workbench.action.closeAllEditors", "Close All Editors", editors::close_all_editors)
                .category("View")
                .enabled(has_editor),
            &["ctrl+shift+w"],
            Some(MenuEntry::new("file", "6_close", 2., "workbench.action.closeAllEditors")),
        ),
        (
            Command::new("workbench.action.reopenClosedEditor", "Reopen Closed Editor", editors::reopen_closed)
                .category("View")
                .enabled(editors::can_reopen),
            &["ctrl+shift+t"],
            Some(MenuEntry::new("file", "6_close", 3., "workbench.action.reopenClosedEditor")),
        ),
        (
            Command::new("workbench.action.nextEditor", "Open Next Editor", |window, cx| editors::cycle_editor(1, window, cx))
                .category("View")
                .enabled(multiple_tabs),
            &["ctrl+pagedown", "ctrl+tab"],
            Some(MenuEntry::new("go", "2_editors", 1., "workbench.action.nextEditor").title("Next Editor")),
        ),
        (
            Command::new("workbench.action.previousEditor", "Open Previous Editor", |window, cx| {
                editors::cycle_editor(-1, window, cx)
            })
            .category("View")
            .enabled(multiple_tabs),
            &["ctrl+pageup", "ctrl+shift+tab"],
            Some(MenuEntry::new("go", "2_editors", 2., "workbench.action.previousEditor").title("Previous Editor")),
        ),
        (
            Command::new("workbench.action.keepEditor", "Keep Editor", |_, cx| {
                if let Some((g, ix)) = workbench::read(cx, |wb, _| wb.group().active.map(|ix| (wb.active_group, ix))).flatten() {
                    editors::pin(g, ix, cx);
                }
            })
            .category("View")
            .enabled(has_editor),
            &["ctrl+k enter"],
            None,
        ),
        // Editor groups.
        (
            Command::new("workbench.action.splitEditor", "Split Editor", editors::split_editor).category("View").enabled(has_editor),
            &["ctrl+\\"],
            Some(MenuEntry::new("view", "3_editor", 1., "workbench.action.splitEditor").title("Split Editor Right")),
        ),
        (
            Command::new("workbench.action.closeEditorsInGroup", "Close All Editors in Group", editors::close_group).category("View").enabled(has_editor),
            &["ctrl+k w"],
            None,
        ),
        (
            Command::new("workbench.action.focusFirstEditorGroup", "Focus First Editor Group", |window, cx| editors::focus_group(0, window, cx)).category("View"),
            &["ctrl+1"],
            None,
        ),
        (
            Command::new("workbench.action.focusSecondEditorGroup", "Focus Second Editor Group", |window, cx| editors::focus_group(1, window, cx))
                .category("View")
                .enabled(|cx| editors::group_count(cx) > 1),
            &["ctrl+2"],
            None,
        ),
        (
            Command::new("workbench.action.focusThirdEditorGroup", "Focus Third Editor Group", |window, cx| editors::focus_group(2, window, cx))
                .category("View")
                .enabled(|cx| editors::group_count(cx) > 2),
            &["ctrl+3"],
            None,
        ),
        // Window and Help.
        (
            Command::new("workbench.action.closeWindow", "Close Window", editors::close_window),
            &["alt+f4"],
            Some(MenuEntry::new("file", "9_exit", 1., "workbench.action.closeWindow").title("Exit")),
        ),
        (
            Command::new("workbench.action.showAboutDialog", "About", |_, cx| {
                output::log(cx, "PS2Online 0.1.0: private online servers for SOCOM II and the other Medius games.");
                workbench::update(cx, |wb, cx| wb.show_panel_container("output", cx));
            })
            .category("Help"),
            &[],
            Some(MenuEntry::new("help", "9_about", 1., "workbench.action.showAboutDialog")),
        ),
    ];
    for (command, keys, menu) in list {
        let id = command.id.clone();
        commands::register(cx, command);
        // GPUI shows the last binding of an action, so the main key (listed first) is bound last.
        for key in keys.iter().rev() {
            keybindings::register(cx, key, &id);
        }
        if let Some(menu) = menu {
            menus::register(cx, menu);
        }
    }
    menus::register(
        cx,
        MenuEntry::new("help", "1_commands", 1., "workbench.action.showCommands")
            .title("Show All Commands"),
    );
}

/// Each view container gets a `workbench.view.<id>` command (VS Code's `View: Show Output`), and a View menu
/// entry. Called after the features registered their containers.
pub fn activate_container_commands(cx: &mut App) {
    for (i, (id, title, _)) in contributions::containers(cx).into_iter().enumerate() {
        let command = format!("workbench.view.{id}");
        commands::register(
            cx,
            Command::new(command.clone(), format!("Show {title}"), move |_, cx| {
                workbench::update(cx, |wb, cx| wb.show_panel_container(id, cx));
            })
            .category("View"),
        );
        menus::register(
            cx,
            MenuEntry::new("view", "1_views_panel", i as f32, command).title(title),
        );
    }
}
