//! The features: each puts itself into the workbench through the registries in `platform`.

pub mod online;
mod output;
pub mod settings;
mod workbench_actions;

use gpui_kit::App;

pub fn activate_contributions(cx: &mut App) {
    online::settings::register(cx);
    settings::activate(cx);
    workbench_actions::activate(cx);
    output::activate(cx);
    online::activate(cx);
    // After every feature registered its containers.
    workbench_actions::activate_container_commands(cx);
}
