//! The online servers: their page, the commands that start and stop them, and their settings. Shown in PS2Online's own
//! window, or in Code Designer Studio's (see [`activate_in`]).

mod client;
pub mod server;
pub mod settings;
pub mod view;

use gpui_kit::{App, Window};

use crate::platform::{
    commands::{self, Command},
    contributions,
    host::Host,
    menus::{self, MenuEntry},
};

/// Puts the page and the commands into the registries here, for `host` to take over.
pub fn activate_in(host: Host, cx: &mut App) {
    cx.set_global(host);
    activate_pages(cx);
}

/// PS2Online's own window: the page, the commands and their menu.
pub fn activate(cx: &mut App) {
    activate_pages(cx);
    for (order, command) in
        [(1., "online.startServer"), (2., "online.stopServer"), (3., "ps2Online.log")]
    {
        menus::register(cx, MenuEntry::new("file", "1_server", order, command));
    }
    menus::register(
        cx,
        MenuEntry::new("view", "1_open", 2., "ps2Online.servers").title("Online Servers"),
    );
    cx.on_app_quit(|cx| {
        server::stop_and_wait(cx);
        async {}
    })
    .detach();
}

/// The window shows the servers' page.
pub fn open_at_start(window: &mut Window, cx: &mut App) {
    view::show(window, cx);
}

fn activate_pages(cx: &mut App) {
    contributions::register_editor_type(cx, view::ONLINE_SERVERS, |_, _, cx| view::create(cx));
    for command in [
        Command::new("ps2Online.servers", "Online Servers", view::show),
        Command::new("online.startServer", "Start the Online Server", |_, cx| server::start(cx))
            .enabled(|cx| !server::is_up(cx)),
        Command::new("online.stopServer", "Stop the Online Server", |_, cx| server::stop(cx))
            .enabled(server::is_up),
        Command::new("ps2Online.log", "Show the Online Servers' Log", |window, cx| {
            commands::execute_with(
                "workbench.action.output.selectChannel",
                Some(server::CHANNEL.into()),
                window,
                cx,
            )
        }),
    ] {
        commands::register(cx, command.category("Online"));
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::platform::output::Channels;

    #[gpui_kit::test]
    fn in_a_host_its_log_and_what_is_missing_go_there(cx: &mut TestAppContext) {
        #[derive(Default)]
        struct Said(Vec<String>);
        impl gpui_kit::Global for Said {}
        cx.update(|cx| {
            activate_in(
                Host {
                    open_editor: |_, _, _, _| {},
                    run_command: |_, _, _, _| {},
                    append: |cx, channel, line| {
                        cx.default_global::<Said>().0.push(format!("{channel}: {line}"))
                    },
                    setting: |_, _| serde_json::Value::Null,
                    program: |_| Ok(("no-such-program.exe".into(), "settings.json".into())),
                    whose: "Its server",
                },
                cx,
            );
            assert!(contributions::editor_type(cx, view::ONLINE_SERVERS).is_some());
            let can = |id: &str, cx: &App| commands::get(cx, id).unwrap().is_enabled(cx);
            assert!(can("online.startServer", cx) && !can("online.stopServer", cx));
            server::start(cx);
            let server::RunState::Failed(why) = server::state(cx) else {
                panic!("{:?}", server::state(cx))
            };
            assert!(why.contains("no-such-program.exe was not found"));
            assert!(cx.global::<Said>().0[0].starts_with("PS2 Online: [error] no-such"));
            assert!(cx.try_global::<Channels>().is_none());
            assert!(can("online.startServer", cx));
        });
    }
}
