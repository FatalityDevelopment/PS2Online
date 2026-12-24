//! The workbench's notifications: those that just came, in the bottom right corner, and the list the status bar's
//! bell opens there (`platform/notifications.rs` keeps them).

use gpui_kit::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, prelude::FluentBuilder, px, rgb,
};

use super::{STATUS_BAR_HEIGHT, parts};
use crate::{
    base::icons::{self, icon, icon16},
    platform::{
        commands,
        notifications::{self, Notification, Severity},
    },
    theme,
};

const WIDTH: f32 = 420.;

/// The status bar's bell, with a dot while something in the list has not been seen.
pub fn bell(cx: &App) -> impl IntoElement {
    let unread = notifications::has_unread(cx);
    div()
        .id("notifications")
        .relative()
        .flex()
        .items_center()
        .h_full()
        .px(px(5.))
        .mx(px(2.))
        .hover(|s| s.bg(theme::status_item_hover()))
        .tooltip(parts::command_tooltip("Notifications", "notifications.showList"))
        .child(icon(icons::BELL, px(14.)))
        .when(unread, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(3.))
                    .right(px(3.))
                    .size(px(7.))
                    .rounded_full()
                    .bg(theme::focus_border()),
            )
        })
        .on_click(|_, window, cx| commands::execute("notifications.showList", window, cx))
}

/// What is in the corner now: the open list, else those that just came.
pub fn render(above_status_bar: bool, cx: &App) -> Option<AnyElement> {
    let open = notifications::is_open(cx);
    let list = if open { notifications::all(cx) } else { notifications::shown(cx) };
    if list.is_empty() && !open {
        return None;
    }
    let bottom = if above_status_bar { STATUS_BAR_HEIGHT } else { 0. };
    let corner =
        div().absolute().right(px(12.)).bottom(px(bottom + 8.)).w(px(WIDTH)).flex().flex_col();
    let frame = || {
        div()
            .rounded(px(5.))
            .bg(theme::editor_widget_bg())
            .border_1()
            .border_color(theme::widget_border())
            .shadow_lg()
    };
    Some(if open {
        let title = if list.is_empty() { "No new notifications" } else { "Notifications" };
        corner
            .child(
                frame()
                    .id("notifications-list")
                    .occlude()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(32.))
                            .px(px(12.))
                            .child(div().flex_1().child(title))
                            .child(
                                parts::action_button("notifications-clear", icons::CLEAR_ALL)
                                    .tooltip(parts::command_tooltip(
                                        "Clear All Notifications",
                                        "notifications.clearAll",
                                    ))
                                    .on_click(|_, _, cx| notifications::clear(cx)),
                            )
                            .child(
                                parts::action_button("notifications-hide", icons::CHEVRON_DOWN)
                                    .tooltip(parts::command_tooltip(
                                        "Hide Notifications",
                                        "notifications.hideList",
                                    ))
                                    .on_click(|_, _, cx| notifications::set_open(cx, false)),
                            ),
                    )
                    .child(
                        div()
                            .id("notifications-rows")
                            .max_h(px(360.))
                            .overflow_y_scroll()
                            .children(list.into_iter().map(|n| {
                                row(n)
                                    .border_t_1()
                                    .border_color(theme::widget_border())
                                    .into_any_element()
                            })),
                    ),
            )
            .into_any_element()
    } else {
        // The newest at the bottom, beside the bell.
        corner
            .gap(px(6.))
            .children(
                list.into_iter().rev().map(|n| frame().id(("toast", n.id)).occlude().child(row(n))),
            )
            .into_any_element()
    })
}

fn row(n: Notification) -> gpui_kit::Div {
    let id = n.id;
    let (glyph, color) = match n.severity {
        Severity::Info => (icons::INFO, 0x3794ff),
        Severity::Error => (icons::ERROR, 0xf14c4c),
    };
    let text = if n.count > 1 { format!("{} ({} times)", n.text, n.count).into() } else { n.text };
    let button = |name: &'static str, label: &'static str| {
        parts::primary_button(format!("notification-{name}-{id}"), label)
            .text_size(px(12.))
            .cursor_pointer()
    };
    let action = n.action.map(|(label, _)| {
        button("action", label)
            .on_click(move |_, window, cx| notifications::run_action(id, window, cx))
    });
    let output = n.channel.map(|channel| {
        button("output", "Show Output").on_click(move |_, window, cx| {
            notifications::set_open(cx, false);
            commands::execute_with(
                "workbench.action.output.selectChannel",
                Some(channel.into()),
                window,
                cx,
            )
        })
    });
    let has_buttons = action.is_some() || output.is_some();
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .px(px(12.))
        .py(px(8.))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .child(div().flex_none().pt(px(2.)).child(icon16(glyph).text_color(rgb(color))))
                .child(div().flex_1().min_w_0().child(text))
                .child(
                    parts::action_button(format!("notification-close-{id}"), icons::CLOSE)
                        .on_click(move |_, _, cx| notifications::dismiss(cx, id)),
                ),
        )
        .when(has_buttons, |d| {
            d.child(div().flex().justify_end().gap(px(6.)).children(output).children(action))
        })
}
