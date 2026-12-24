//! The program the servers' page is in, when that is not PS2Online itself: Code Designer Studio shows it in a tab of its
//! own window. What the page asks of its window (open a tab, run a command, a setting) then goes to that program.
//! Without a host, the default, all of it is answered here.

use std::path::PathBuf;

use gpui_kit::{App, Global, SharedString, Window};
use serde_json::Value;

use super::contributions::EditorInput;

#[derive(Clone)]
pub struct Host {
    /// Opens a tab; its editor type is one registered here.
    pub open_editor: fn(EditorInput, bool, &mut Window, &mut App),
    pub run_command: fn(SharedString, Option<SharedString>, &mut Window, &mut App),
    /// Adds a line to an output channel.
    pub append: fn(&mut App, &str, SharedString),
    pub setting: fn(&App, &str) -> Value,
    /// The servers' program, and the file its settings were written to for this start; or what is missing.
    pub program: fn(&App) -> Result<(PathBuf, PathBuf), String>,
    /// Whose servers they are, in the page's toolbar ("Studio's server").
    pub whose: &'static str,
}

impl Global for Host {}

pub fn get(cx: &App) -> Option<Host> {
    cx.try_global::<Host>().cloned()
}
