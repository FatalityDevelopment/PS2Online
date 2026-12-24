//! The program: PS2Online in a window of its own.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ps2_online_app::{
    base,
    contrib::{self, online, settings},
    theme, workbench,
};

fn main() {
    base::app_folder::bring_from_studio();
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(|cx| {
        gpui_kit::init(cx);
        theme::apply(cx);
        contrib::activate_contributions(cx);
        cx.on_app_quit(|_| {
            base::storage::flush();
            async {}
        })
        .detach();
        workbench::title_bar::install_menus(cx);
        workbench::open_window(cx, |window, cx| {
            settings::follow_files(window, cx);
            online::open_at_start(window, cx);
        });
        cx.activate(true);
    });
}
