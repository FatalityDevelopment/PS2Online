//! The command registry: every action the workbench and features offer has a
//! VS Code command id, and menus, keybindings and the command palette all run commands by id.
//!
//! GPUI dispatches actions, so one action, [`RunCommand`], carries a command id; the workbench handles it and runs
//! the command. Menus and keybindings bind `RunCommand { id }`, which is also how GPUI finds a command's key to
//! show next to it.

use std::rc::Rc;

use gpui_kit::{Action, App, Global, SharedString, Window};

/// Runs a command; `arg` is the optional argument a caller passed (the path Quick Open picked).
pub type Run = Rc<dyn Fn(Option<SharedString>, &mut Window, &mut App)>;
pub type When = Rc<dyn Fn(&App) -> bool>;

#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = ps2_online, no_json)]
pub struct RunCommand {
    pub id: SharedString,
    pub arg: Option<SharedString>,
    /// Matches no keybinding, so GPUI shows no key next to it (see `menus::build`).
    pub unbound: bool,
}

impl RunCommand {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self { id: id.into(), arg: None, unbound: false }
    }

    pub fn with_arg(id: impl Into<SharedString>, arg: impl Into<SharedString>) -> Self {
        Self { id: id.into(), arg: Some(arg.into()), unbound: false }
    }

    pub fn unbound(id: impl Into<SharedString>) -> Self {
        Self { id: id.into(), arg: None, unbound: true }
    }
}

pub struct Command {
    pub id: SharedString,
    pub title: SharedString,
    /// Shown before the title in the palette ("View: Toggle Panel Visibility").
    pub category: Option<SharedString>,
    pub run: Run,
    pub enabled: Option<When>,
    /// Kept out of the command palette (run from a button or another command).
    pub hidden: bool,
}

impl Command {
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::with_arg(id, title, move |_, window, cx| run(window, cx))
    }

    /// A command that takes an argument (none when run from a menu, a key or the palette).
    pub fn with_arg(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        run: impl Fn(Option<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            category: None,
            run: Rc::new(run),
            enabled: None,
            hidden: false,
        }
    }

    pub fn category(mut self, category: impl Into<SharedString>) -> Self {
        self.category = Some(category.into());
        self
    }

    pub fn enabled(mut self, when: impl Fn(&App) -> bool + 'static) -> Self {
        self.enabled = Some(Rc::new(when));
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn is_enabled(&self, cx: &App) -> bool {
        self.enabled.as_ref().is_none_or(|when| when(cx))
    }

    /// "Category: Title", as the palette shows it.
    pub fn label(&self) -> SharedString {
        match &self.category {
            Some(c) => format!("{c}: {}", self.title).into(),
            None => self.title.clone(),
        }
    }
}

#[derive(Default)]
struct Registry {
    commands: Vec<Rc<Command>>,
}

impl Global for Registry {}

pub fn register(cx: &mut App, command: Command) {
    let registry = cx.default_global::<Registry>();
    registry.commands.retain(|c| c.id != command.id);
    registry.commands.push(Rc::new(command));
}

pub fn get(cx: &App, id: &str) -> Option<Rc<Command>> {
    cx.try_global::<Registry>()?.commands.iter().find(|c| c.id == id).cloned()
}

pub fn all(cx: &App) -> Vec<Rc<Command>> {
    cx.try_global::<Registry>().map(|r| r.commands.clone()).unwrap_or_default()
}

/// Runs a command if it exists and is enabled. Deferred to the end of the current effect cycle, so a command can
/// update any entity, including the one whose listener asked for it.
pub fn execute(id: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    execute_with(id, None, window, cx);
}

pub fn execute_with(
    id: impl Into<SharedString>,
    arg: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let id = id.into();
    if let Some(host) = super::host::get(cx) {
        return (host.run_command)(id, arg, window, cx);
    }
    window.defer(cx, move |window, cx| {
        let Some(command) = get(cx, &id) else {
            crate::platform::output::log(cx, format!("[warning] command '{id}' not found"));
            return;
        };
        if command.is_enabled(cx) {
            (command.run)(arg, window, cx);
            crate::platform::menus::refresh(cx);
            cx.refresh_windows();
        }
    });
}
