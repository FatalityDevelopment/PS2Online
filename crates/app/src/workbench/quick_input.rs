//! Quick input: the command palette and other picks, a filtered list at the
//! top of the window. It is gpui-component's command palette; each item runs a command through `RunCommand`.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AnyElement, App, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Pixels, SharedString, Styled, Subscription, Window,
    component::{
        command::{Command, CommandItem, CommandState},
        input::{Input, InputEvent, InputState},
    },
    div,
    prelude::FluentBuilder,
    px, relative,
};

use super::{Workbench, editors, update};
use crate::{
    platform::commands::{self, RunCommand},
    theme,
};

const QUERY_HEIGHT: f32 = 37.;
const ROW_HEIGHT: f32 = 28.;
const MAX_ROWS: usize = 15;

pub struct QuickPickItem {
    pub label: SharedString,
    /// The key shown at the row's end (VS Code's format, chords in full).
    pub keys: Option<SharedString>,
    pub keywords: Vec<SharedString>,
    pub run: RunCommand,
}

enum Kind {
    Pick {
        state: Entity<CommandState>,
        items: Vec<QuickPickItem>,
        /// The items the query leaves (their indexes, at most MAX_SHOWN), and that query.
        shown: RefCell<Option<(String, Vec<usize>)>>,
    },
    Prompt {
        state: Entity<InputState>,
        _subscription: Subscription,
    },
}

pub struct QuickInput {
    kind: Kind,
    placeholder: SharedString,
}

/// Shows a quick pick of `items` at the top of the window.
pub fn show(
    placeholder: impl Into<SharedString>,
    items: Vec<QuickPickItem>,
    window: &mut Window,
    cx: &mut App,
) {
    let state = cx.new(|cx| CommandState::new(window, cx));
    state.update(cx, |s, cx| s.focus(window, cx));
    update(cx, |wb, cx| {
        wb.quick_input = Some(QuickInput {
            kind: Kind::Pick { state, items, shown: RefCell::default() },
            placeholder: placeholder.into(),
        });
        cx.notify();
    });
}

/// The items the list takes at most: it goes through all of them each time it is drawn.
const MAX_SHOWN: usize = 500;

/// The first items `query` leaves, as the list itself filters them.
fn matching(items: &[QuickPickItem], query: &str) -> Vec<usize> {
    let has = |text: &SharedString| text.to_lowercase().contains(query);
    items
        .iter()
        .enumerate()
        .filter(|(_, i)| query.is_empty() || has(&i.label) || i.keywords.iter().any(has))
        .map(|(ix, _)| ix)
        .take(MAX_SHOWN)
        .collect()
}

/// Asks for a line of text (a new file's name); Enter submits, Escape or a click outside cancels.
pub fn prompt(
    placeholder: impl Into<SharedString>,
    on_submit: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    prompt_with(placeholder, "", on_submit, window, cx)
}

/// Asks for a line of text starting from `value` (a name to rename).
pub fn prompt_with(
    placeholder: impl Into<SharedString>,
    value: impl Into<SharedString>,
    on_submit: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let placeholder: SharedString = placeholder.into();
    let value: SharedString = value.into();
    let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.clone()));
    if !value.is_empty() {
        state.update(cx, |s, cx| s.set_value(value, window, cx));
    }
    let on_submit = Rc::new(on_submit);
    let subscription =
        window.subscribe(&state, cx, move |state, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let text = state.read(cx).value().to_string();
                close(window, cx);
                on_submit(text, window, cx);
            }
        });
    state.update(cx, |s, cx| s.focus(window, cx));
    update(cx, |wb, cx| {
        wb.quick_input = Some(QuickInput {
            kind: Kind::Prompt { state, _subscription: subscription },
            placeholder,
        });
        cx.notify();
    });
}

/// The command palette (F1, Ctrl+Shift+P): every visible command, "Category: Title".
pub fn show_command_palette(window: &mut Window, cx: &mut App) {
    let mut items: Vec<QuickPickItem> = commands::all(cx)
        .into_iter()
        .filter(|c| !c.hidden && c.is_enabled(cx))
        .map(|c| QuickPickItem {
            label: c.label(),
            keys: crate::platform::keybindings::label(cx, &c.id).map(Into::into),
            keywords: vec![c.id.clone()],
            run: RunCommand::new(c.id.clone()),
        })
        .collect();
    items.sort_by(|a, b| a.label.cmp(&b.label));
    show("Type the name of a command to run.", items, window, cx);
}

pub fn close(window: &mut Window, cx: &mut App) {
    update(cx, |wb, cx| {
        wb.quick_input = None;
        cx.notify();
    });
    editors::focus_active(window, cx);
}

impl QuickInput {
    /// Drawn over the command center (`anchor`), at its width, as VS Code's quick input; centred at the top when
    /// the title bar has not been drawn yet.
    pub fn render(
        &self,
        anchor: Option<Bounds<Pixels>>,
        _: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> AnyElement {
        // The palette's list fills the height it is given, so it gets one: the query row plus the matches, up to
        // fifteen rows (VS Code's quick input grows with its matches up to a limit, too).
        let height = match &self.kind {
            Kind::Pick { state, items, shown } => {
                let query = state.read(cx).query(cx).trim().to_lowercase();
                let mut shown = shown.borrow_mut();
                if shown.as_ref().is_none_or(|(q, _)| *q != query) {
                    let found = matching(items, &query);
                    *shown = Some((query, found));
                }
                let count = shown.as_ref().map_or(0, |(_, found)| found.len());
                let rows = count.clamp(1, MAX_ROWS) as f32;
                Some(px(QUERY_HEIGHT + rows * ROW_HEIGHT + 8.))
            }
            Kind::Prompt { .. } => None,
        };
        let content: AnyElement = match &self.kind {
            Kind::Pick { state, items, shown } => {
                let shown = shown.borrow();
                let shown = shown.iter().flat_map(|(_, found)| found);
                let items = shown.filter_map(|ix| items.get(*ix)).map(|i| {
                    let (label, keys) = (i.label.clone(), i.keys.clone());
                    CommandItem::new()
                        .label(i.label.clone())
                        .keywords(i.keywords.clone())
                        .action(Box::new(RunCommand { unbound: true, ..i.run.clone() }))
                        .child(move |_, _| {
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(label.clone()),
                                )
                                .children(keys.clone().map(super::parts::kbd))
                        })
                });
                Command::new(state)
                    .placeholder(self.placeholder.clone())
                    .items(items)
                    .bordered(false)
                    .max_h(px(MAX_ROWS as f32 * ROW_HEIGHT))
                    .h_full()
                    .on_confirm(|_, window, cx| close(window, cx))
                    .on_cancel(close)
                    .into_any_element()
            }
            Kind::Prompt { state, .. } => div()
                .p(px(6.))
                .on_key_down(|event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        close(window, cx);
                    }
                })
                .child(Input::new(state))
                .into_any_element(),
        };
        // A click outside closes it, as VS Code's quick input does.
        div()
            .id("quick-input-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_mouse_down(MouseButton::Left, |_, window, cx| close(window, cx))
            .child(
                div()
                    .id("quick-input")
                    .absolute()
                    .map(|d| match anchor {
                        Some(b) => d.left(b.origin.x).top(b.origin.y).w(b.size.width.max(px(400.))),
                        None => d.top(px(6.)).left(relative(0.5)).ml(px(-300.)).w(px(600.)),
                    })
                    .map(|d| match height {
                        Some(h) => d.h(h),
                        None => d.h_auto(),
                    })
                    .bg(theme::quick_input_bg())
                    .border_1()
                    .border_color(theme::widget_border())
                    .rounded(px(6.))
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(content),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_items_by_label_and_keyword_and_shows_so_many() {
        let item = |label: &str, keyword: &str| QuickPickItem {
            label: label.to_owned().into(),
            keys: None,
            keywords: vec![keyword.to_owned().into()],
            run: RunCommand::new("x"),
        };
        let mut items = vec![item("Main.rs", "src/main.rs"), item("lib.rs", "Core/lib.rs")];
        assert_eq!(matching(&items, "main"), [0]);
        assert_eq!(matching(&items, "core/"), [1]);
        assert_eq!(matching(&items, ""), [0, 1]);
        items.extend((0..MAX_SHOWN).map(|i| item(&format!("f{i}"), "")));
        items.push(item("last.txt", ""));
        assert_eq!(matching(&items, "").len(), MAX_SHOWN);
        assert_eq!(matching(&items, "last"), [items.len() - 1]);
    }
}
