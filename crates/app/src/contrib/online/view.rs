//! The Online Servers page: the servers with their state and traffic, who is online, refreshed while it is open; and
//! Start and Stop.

use std::time::Duration;

use gpui_kit::{
    AnyElement, App, AppContext, Context, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Rgba, SharedString, StatefulInteractiveElement, Styled, Window,
    component::tooltip::Tooltip, div, prelude::FluentBuilder, px, rgb, rgba,
};

use super::{
    client::{self, pb},
    server::{self, RunState},
};
use crate::{
    base::icons::{self, icon},
    platform::{
        commands,
        contributions::{EditorInput, EditorInstance},
        host,
    },
    theme,
    workbench::{editors, parts},
};

pub const ONLINE_SERVERS: &str = "ps2Online.servers";
const REFRESH: Duration = Duration::from_secs(2);

pub fn input() -> EditorInput {
    EditorInput {
        type_id: ONLINE_SERVERS,
        resource: "online-servers".into(),
        title: "Online Servers".into(),
        icon: icons::SERVER,
        description: None,
    }
}

pub fn show(window: &mut Window, cx: &mut App) {
    editors::open_editor(input(), true, window, cx);
}

pub fn create(cx: &mut App) -> EditorInstance {
    EditorInstance::new(cx.new(OnlineServersView::new))
}

/// 1.2 KB, 3.4 MB.
fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB"];
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    while value >= 1024. && unit < units.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    format!("{value:.1} {}", units[unit])
}

/// How long ago `ms` (since the Unix epoch) was: "never", "now", "12 s ago", "4 min ago", "2 h ago".
fn format_ago(ms: u64, now_ms: u64) -> String {
    if ms == 0 {
        return "never".into();
    }
    let s = (now_ms.saturating_sub(ms) as f64 / 1000.).round() as u64;
    match s {
        0..=1 => "now".into(),
        2..=59 => format!("{s} s ago"),
        60..=3599 => format!("{} min ago", (s as f64 / 60.).round() as u64),
        _ => format!("{} h ago", (s as f64 / 3600.).round() as u64),
    }
}

/// "45 s", "12 min", "3 h 5 min".
fn format_uptime(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..=59 => format!("{s} s"),
        60..=3599 => format!("{} min", s / 60),
        _ => format!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

fn state_label(state: &str) -> &str {
    match state {
        "online" => "Online",
        "starting" => "Starting",
        "disabled" => "Off",
        "external" => "External",
        "failed" => "Failed",
        other => other,
    }
}

fn state_colour(state: &str) -> Rgba {
    match state {
        "online" => rgb(0x73c991),
        "starting" => rgb(0xcca700),
        "external" => rgb(0x3794ff),
        "failed" => rgb(0xf14c4c),
        _ => theme::description_foreground(),
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct OnlineServersView {
    focus: FocusHandle,
    status: Option<pb::OnlineStatus>,
    problem: String,
    /// The refresh loop runs while the view does.
    _refresh: gpui_kit::Task<()>,
}

impl OnlineServersView {
    fn new(cx: &mut Context<Self>) -> Self {
        let refresh = cx.spawn(async move |this, cx| {
            loop {
                let Ok(client) = this.update(cx, |_, cx| server::client(cx)) else {
                    return;
                };
                let status = match client {
                    Some(c) => client::run(async move { c.status().await }).await.map(Some),
                    None => Ok(None),
                };
                let shown = this.update(cx, |this, cx| {
                    (this.status, this.problem) = match status {
                        // Stopped while it answered.
                        Ok(status) => (status.filter(|_| server::is_up(cx)), String::new()),
                        Err(e) => (None, e),
                    };
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
                // Just started: soon.
                let wait = match cx.update(|cx| server::state(cx)) {
                    RunState::Starting => Duration::from_millis(250),
                    _ => REFRESH,
                };
                cx.background_executor().timer(wait).await;
            }
        });
        Self { focus: cx.focus_handle(), status: None, problem: String::new(), _refresh: refresh }
    }
}

impl Focusable for OnlineServersView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Who is logged in, and where they are.
fn players(list: &[pb::OnlinePlayer]) -> AnyElement {
    let rows = list.iter().map(|p| {
        let place = match (p.in_game, p.place.as_str()) {
            (true, "") => "In a game".to_owned(),
            (true, game) => format!("In game: {game}"),
            (false, "") => "Online".to_owned(),
            (false, lobby) => lobby.to_owned(),
        };
        div()
            .flex()
            .gap(px(10.))
            .py(px(4.))
            .child(icon(icons::ACCOUNT, px(16.)))
            .child(
                div().w(px(220.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(p.name.clone()),
            )
            .child(div().text_color(theme::description_foreground()).child(place))
    });
    div()
        .px(px(22.))
        .pb(px(16.))
        .flex()
        .flex_col()
        .child(div().pb(px(4.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Who is online"))
        .when(list.is_empty(), |d| {
            d.child(div().text_color(theme::description_foreground()).child("Nobody right now."))
        })
        .children(rows)
        .into_any_element()
}

fn secondary(
    id: &'static str,
    glyph: icons::Glyph,
    label: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(4.))
        .py(px(4.))
        .px(px(10.))
        .rounded(px(2.))
        .bg(rgb(0x3a3d41))
        .hover(|s| s.bg(rgb(0x45494e)))
        .cursor_pointer()
        .child(icon(glyph, px(14.)))
        .child(label)
}

fn stat(label: &'static str, value: u32) -> AnyElement {
    div()
        .min_w(px(110.))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgba(0xffffff1a))
        .child(
            div()
                .text_size(px(20.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(value.to_string()),
        )
        .child(div().text_color(theme::description_foreground()).child(label))
        .into_any_element()
}

fn empty(text: impl Into<SharedString>) -> AnyElement {
    div()
        .px(px(16.))
        .py(px(24.))
        .text_color(theme::description_foreground())
        .child(text.into())
        .into_any_element()
}

/// The table's columns: heading, width, right-aligned.
const COLUMNS: [(&str, f32, bool); 10] = [
    ("Server", 300., false),
    ("Port", 80., false),
    ("State", 190., false),
    ("Connected", 80., true),
    ("Total", 60., true),
    ("Requests", 75., true),
    ("Errors", 60., true),
    ("In", 75., true),
    ("Out", 75., true),
    ("Last activity", 100., false),
];

fn cell(i: usize, child: impl IntoElement) -> gpui_kit::Div {
    let (_, width, right) = COLUMNS[i];
    div()
        .w(px(width))
        .flex_none()
        .px(px(10.))
        .py(px(5.))
        .when(right, |d| d.flex().justify_end())
        .child(child)
}

fn table(status: &pb::OnlineStatus) -> AnyElement {
    let now = now_ms();
    let head = div()
        .flex()
        .border_b_1()
        .border_color(rgba(0xffffff1a))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(theme::description_foreground())
        .children(
            COLUMNS.iter().enumerate().map(|(i, (title, ..))| cell(i, *title).whitespace_nowrap()),
        );
    let rows = status.servers.iter().enumerate().map(|(n, s)| {
        let tip = if s.address.is_empty() {
            s.description.clone()
        } else {
            format!("{}, listening on {}", s.description, s.address)
        };
        let colour = state_colour(&s.state);
        div()
            .id(SharedString::from(format!("os-row-{n}")))
            .flex()
            .items_start()
            .border_b_1()
            .border_color(rgba(0xffffff1a))
            .hover(|d| d.bg(theme::list_hover()))
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            .child(cell(
                0,
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .child(div().font_weight(gpui_kit::FontWeight::SEMIBOLD).child(s.name.clone()))
                    .child(
                        div()
                            .text_color(theme::description_foreground())
                            .child(s.description.clone()),
                    ),
            ))
            .child(cell(1, format!("{} {}", s.protocol, s.port)).whitespace_nowrap())
            .child(cell(
                2,
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .when(s.state == "failed", |d| d.text_color(colour))
                            .when(s.state == "disabled", |d| {
                                d.text_color(theme::description_foreground())
                            })
                            .child(div().size(px(8.)).rounded_full().bg(colour))
                            .child(state_label(&s.state).to_owned()),
                    )
                    .when(!s.detail.is_empty(), |d| {
                        d.child(
                            div()
                                .mt(px(2.))
                                .text_color(theme::description_foreground())
                                .child(s.detail.clone()),
                        )
                    }),
            ))
            .child(cell(3, s.connections.to_string()))
            .child(cell(4, s.total_connections.to_string()))
            .child(cell(5, s.requests.to_string()))
            .child(
                cell(6, s.errors.to_string()).when(s.errors > 0, |d| d.text_color(rgb(0xf48771))),
            )
            .child(cell(7, format_bytes(s.bytes_in)))
            .child(cell(8, format_bytes(s.bytes_out)))
            .child(cell(9, format_ago(s.last_activity_ms, now)).whitespace_nowrap())
    });
    div().mx(px(12.)).mb(px(12.)).flex().flex_col().child(head).children(rows).into_any_element()
}

impl Render for OnlineServersView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = server::state(cx);
        let start_or_stop = if server::is_up(cx) {
            secondary("os-stop", icons::DEBUG_STOP, "Stop Server")
                .on_click(|_, _, cx| server::stop(cx))
                .into_any_element()
        } else {
            parts::primary_button("os-start", "Start Server")
                .items_center()
                .cursor_pointer()
                .on_click(|_, _, cx| server::start(cx))
                .into_any_element()
        };
        let whose = host::get(cx).map_or("The server", |h| h.whose);
        let grey = theme::description_foreground();
        let note = div().ml_auto().flex().gap(px(4.)).text_color(grey);
        let note = match (&state, &self.status) {
            (RunState::Starting, _) => Some(note.child("Starting the server...")),
            (RunState::Running, Some(status)) => Some(
                note.child(format!(
                    "{whose}, up {} · consoles are sent to",
                    format_uptime(server::uptime(cx).unwrap_or_default())
                ))
                .child(
                    div()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(theme::foreground())
                        .child(status.server_ip.clone()),
                ),
            ),
            _ => None,
        };
        let toolbar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(6.))
            .border_b_1()
            .border_color(rgba(0xffffff1a))
            .child(start_or_stop)
            .child(secondary("os-log", icons::OUTPUT, "Log").on_click(|_, window, cx| {
                commands::execute_with(
                    "workbench.action.output.selectChannel",
                    Some(server::CHANNEL.into()),
                    window,
                    cx,
                )
            }))
            .child(secondary("os-settings", icons::SETTINGS_GEAR, "Settings").on_click(
                |_, window, cx| commands::execute("workbench.action.openSettings", window, cx),
            ))
            .children(note);

        let body = match (&state, &self.status) {
            (RunState::Failed(why), _) => div()
                .px(px(16.))
                .py(px(24.))
                .text_color(rgb(0xf48771))
                .child(why.clone())
                .into_any_element(),
            (_, Some(status)) => {
                let a = status.activity.unwrap_or_default();
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(12.))
                            .p(px(12.))
                            .child(stat("Players online", a.players_online))
                            .child(stat("In games", a.players_in_games))
                            .child(stat("Games", a.games))
                            .child(stat("Accounts", a.accounts))
                            .child(stat("DNAS logins", a.dnas_logins)),
                    )
                    .child(players(&status.players))
                    .child(table(status))
                    .into_any_element()
            }
            (RunState::Starting | RunState::Running, None) if self.problem.is_empty() => {
                empty("The server is starting…")
            }
            (RunState::Starting | RunState::Running, None) => {
                empty(format!("The server does not say how it is ({}).", self.problem))
            }
            (RunState::Idle | RunState::Stopped, None) => empty(
                "The server is not running. Start Server runs it on this PC: real consoles and emulators then connect to it.",
            ),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .child(toolbar)
            .child(div().id("os-body").flex_1().min_h_0().overflow_scroll().child(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_sizes_and_ages_as_the_web_build() {
        assert_eq!(format_bytes(900), "900 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024 + 400_000), "3.4 MB");
        let now = 1_000_000;
        assert_eq!(format_ago(0, now), "never");
        assert_eq!(format_ago(now - 500, now), "now");
        assert_eq!(format_ago(now - 12_000, now), "12 s ago");
        assert_eq!(format_ago(now - 240_000, now), "4 min ago");
    }
}
