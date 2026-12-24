//! Notifications, as VS Code's: a feature says something happened, and the workbench shows it for a moment in the
//! corner and keeps it in the list its bell opens. Errors written to an output channel come here by themselves
//! (`output::log`).

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{App, Global, SharedString, Window};

/// What a notification's button does.
pub type Run = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Error,
}

#[derive(Clone)]
pub struct Notification {
    pub id: u64,
    pub severity: Severity,
    pub text: SharedString,
    /// The output channel that says more.
    pub channel: Option<&'static str>,
    pub action: Option<(&'static str, Run)>,
    /// How many times it was said.
    pub count: u32,
    /// Shown in the corner until then.
    until: Option<Instant>,
}

/// The list keeps this many, the newest.
const MOST: usize = 50;
/// At most this many in the corner at once.
const MOST_SHOWN: usize = 3;

#[derive(Default)]
struct Notifications {
    list: Vec<Notification>,
    next: u64,
    unread: bool,
    open: bool,
}

impl Global for Notifications {}

/// How long one stays in the corner.
fn shown_for(severity: Severity, has_action: bool) -> Duration {
    Duration::from_secs(match (severity, has_action) {
        (Severity::Info, false) => 6,
        (_, true) => 12,
        (Severity::Error, _) => 10,
    })
}

pub fn info(cx: &mut App, text: impl Into<SharedString>) {
    push(cx, Severity::Info, text.into(), None, None);
}

/// Something failed; `channel` is the output channel with the rest of it.
pub fn error(cx: &mut App, text: impl Into<SharedString>, channel: &'static str) {
    push(cx, Severity::Error, text.into(), Some(channel), None);
}

/// With a button, which can be pressed once ("Deleted X", Undo).
pub fn with_action(
    cx: &mut App,
    text: impl Into<SharedString>,
    label: &'static str,
    run: impl Fn(&mut Window, &mut App) + 'static,
) {
    push(cx, Severity::Info, text.into(), None, Some((label, Rc::new(run))));
}

fn push(
    cx: &mut App,
    severity: Severity,
    text: SharedString,
    channel: Option<&'static str>,
    action: Option<(&'static str, Run)>,
) {
    let stay = shown_for(severity, action.is_some());
    let state = cx.default_global::<Notifications>();
    // Said again (a call that keeps failing): counted, not shown over and over.
    if action.is_none()
        && let Some(i) = state
            .list
            .iter()
            .position(|n| n.severity == severity && n.text == text && n.action.is_none())
    {
        let mut again = state.list.remove(i);
        again.count = again.count.saturating_add(1);
        // What the user did again is answered again; a failing call that repeats by itself stays quiet.
        let answer = severity == Severity::Info;
        if answer {
            again.until = Some(Instant::now() + stay);
            redraw_after(cx, stay);
        }
        let state = cx.default_global::<Notifications>();
        state.list.push(again);
        state.unread |= !state.open;
        cx.refresh_windows();
        return;
    }
    state.next += 1;
    let until = Instant::now() + stay;
    state.list.push(Notification {
        id: state.next,
        severity,
        text,
        channel,
        action,
        count: 1,
        until: Some(until),
    });
    if state.list.len() > MOST {
        state.list.remove(0);
    }
    state.unread |= !state.open;
    redraw_after(cx, stay);
    cx.refresh_windows();
}

/// Has the windows drawn again once a notification has been shown long enough.
fn redraw_after(cx: &mut App, stay: Duration) {
    let wait = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        wait.timer(stay + Duration::from_millis(50)).await;
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

/// Every notification kept, the newest first.
pub fn all(cx: &App) -> Vec<Notification> {
    cx.try_global::<Notifications>()
        .map(|n| n.list.iter().rev().cloned().collect())
        .unwrap_or_default()
}

/// Those in the corner now, the newest first.
pub fn shown(cx: &App) -> Vec<Notification> {
    let now = Instant::now();
    all(cx).into_iter().filter(|n| n.until.is_some_and(|t| t > now)).take(MOST_SHOWN).collect()
}

pub fn has_unread(cx: &App) -> bool {
    cx.try_global::<Notifications>().is_some_and(|n| n.unread)
}

pub fn is_open(cx: &App) -> bool {
    cx.try_global::<Notifications>().is_some_and(|n| n.open)
}

/// Opens or closes the list; opened, everything in it has been seen and leaves the corner.
pub fn set_open(cx: &mut App, open: bool) {
    let state = cx.default_global::<Notifications>();
    state.open = open;
    if open {
        state.unread = false;
        hide_shown(cx);
    }
    cx.refresh_windows();
}

/// Takes those in the corner away; the list keeps them.
pub fn hide_shown(cx: &mut App) {
    for n in &mut cx.default_global::<Notifications>().list {
        n.until = None;
    }
    cx.refresh_windows();
}

/// Removes one.
pub fn dismiss(cx: &mut App, id: u64) {
    let state = cx.default_global::<Notifications>();
    state.list.retain(|n| n.id != id);
    state.unread &= !state.list.is_empty();
    cx.refresh_windows();
}

pub fn clear(cx: &mut App) {
    let state = cx.default_global::<Notifications>();
    state.list.clear();
    state.unread = false;
    state.open = false;
    cx.refresh_windows();
}

/// Does what a notification offers, and removes it.
pub fn run_action(id: u64, window: &mut Window, cx: &mut App) {
    let run = all(cx).into_iter().find(|n| n.id == id).and_then(|n| n.action);
    dismiss(cx, id);
    if let Some((_, run)) = run {
        run(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn errors_logged_are_shown_once_and_counted(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            super::super::output::log(cx, "Fine.");
            assert!(all(cx).is_empty());
            super::super::output::log(cx, "[error] It broke.");
            super::super::output::log(cx, "[error] It broke.");
            info(cx, "Saved.");
            let list = all(cx);
            assert_eq!(list.len(), 2);
            assert_eq!((list[1].text.as_ref(), list[1].count), ("It broke.", 2));
            assert_eq!(shown(cx).len(), 2);
            assert!(has_unread(cx));
            set_open(cx, true);
            assert!(shown(cx).is_empty() && !has_unread(cx));
            dismiss(cx, list[0].id);
            assert_eq!(all(cx).len(), 1);
            clear(cx);
            assert!(all(cx).is_empty() && !is_open(cx));
        });
    }

    #[gpui_kit::test]
    fn an_answer_given_again_is_shown_again(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            info(cx, "Slot 1 is empty.");
            hide_shown(cx);
            assert!(shown(cx).is_empty());
            info(cx, "Slot 1 is empty.");
            assert_eq!((shown(cx).len(), all(cx)[0].count), (1, 2));
        });
    }

    #[gpui_kit::test]
    fn the_list_keeps_the_newest(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            for i in 0..MOST + 5 {
                info(cx, i.to_string());
            }
            let list = all(cx);
            assert_eq!(list.len(), MOST);
            assert_eq!(list[0].text.as_ref(), (MOST + 4).to_string());
            assert_eq!(shown(cx).len(), MOST_SHOWN);
        });
    }
}
