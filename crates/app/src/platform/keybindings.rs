//! Keybindings by command id with VS Code's key syntax (`ctrl+shift+p`) and
//! the user's own: `keybindings.json` beside settings.json, in VS Code's form. A rule adds a key for a command; one
//! whose command starts with `-` takes a default key away. `when` is kept but not read.

use std::{collections::HashMap, path::PathBuf};

use gpui_kit::{App, Global, KeyBinding, Keystroke, SharedString};
use serde_json::{Value, json};

use super::commands::RunCommand;
use crate::base::{jsonc, safe_file};

/// VS Code's `ctrl+shift+p` as GPUI's `ctrl-shift-p` (a chord's parts are space separated in both).
fn to_gpui(key: &str) -> String {
    key.split(' ').map(|part| part.replace('+', "-")).collect::<Vec<_>>().join(" ")
}

/// A key as VS Code shows it on Windows: `ctrl+k ctrl+o` is "Ctrl+K Ctrl+O".
pub fn format(key: &str) -> String {
    key.split(' ')
        .map(|chord| {
            chord
                .split('+')
                .map(|k| match k {
                    "ctrl" => "Ctrl".to_owned(),
                    "shift" => "Shift".to_owned(),
                    "alt" => "Alt".to_owned(),
                    "win" | "meta" | "cmd" => "Win".to_owned(),
                    "pageup" => "PageUp".to_owned(),
                    "pagedown" => "PageDown".to_owned(),
                    "enter" => "Enter".to_owned(),
                    "tab" => "Tab".to_owned(),
                    "escape" => "Escape".to_owned(),
                    other => {
                        let mut c = other.chars();
                        match c.next() {
                            Some(first) => first.to_uppercase().chain(c).collect(),
                            None => String::new(),
                        }
                    }
                })
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every command's keys, in the order registered (the first is its main key).
#[derive(Default)]
pub struct Keys {
    pub by_command: HashMap<SharedString, Vec<String>>,
    /// (key, command) in registration order: the defaults.
    all: Vec<(String, SharedString)>,
    /// The rules of keybindings.json, in its order.
    rules: Vec<Value>,
    /// GPUI's bindings before any rule, once there were rules.
    base: Option<Vec<KeyBinding>>,
}

impl Global for Keys {}

/// Binds `key` to run `command` anywhere in the workbench. Focused widgets with their own binding for the same
/// key (the text editor's Ctrl+Z) win, as in VS Code.
pub fn register(cx: &mut App, key: &str, command: &str) {
    let keys = cx.default_global::<Keys>();
    keys.by_command
        .entry(SharedString::from(command.to_owned()))
        .or_default()
        .insert(0, key.to_owned());
    keys.all.push((key.to_owned(), SharedString::from(command.to_owned())));
    // GPUI keeps keystroke strings for the program's life; bindings are registered once at startup.
    let gpui_keys: &'static str = Box::leak(to_gpui(key).into_boxed_str());
    cx.bind_keys([KeyBinding::new(gpui_keys, RunCommand::new(command.to_owned()), None)]);
}

// ── The user's own ──────────────────────────────────────────────────────────

pub fn user_path() -> PathBuf {
    super::configuration::settings_path().with_file_name("keybindings.json")
}

fn key_of(rule: &Value) -> Option<&str> {
    rule["key"].as_str().map(str::trim).filter(|k| !k.is_empty())
}

fn command_of(rule: &Value) -> &str {
    rule["command"].as_str().unwrap_or_default()
}

/// A key as a keystroke makes it: `ctrl+shift+p`.
pub fn of_keystroke(k: &Keystroke) -> String {
    let m = &k.modifiers;
    [(m.control, "ctrl+"), (m.shift, "shift+"), (m.alt, "alt+"), (m.platform, "win+")]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| *name)
        .chain([k.key.as_str()])
        .collect()
}

/// Every command's keys with the rules in effect, its main key first.
fn effective(
    defaults: &[(String, SharedString)],
    rules: &[Value],
) -> HashMap<SharedString, Vec<String>> {
    let mut keys: HashMap<SharedString, Vec<String>> = HashMap::new();
    for (key, command) in defaults {
        keys.entry(command.clone()).or_default().insert(0, key.clone());
    }
    for rule in rules {
        match (command_of(rule).strip_prefix('-'), key_of(rule)) {
            (Some(command), key) => {
                if let Some(list) = keys.get_mut(command) {
                    list.retain(|k| key.is_some_and(|key| !key.eq_ignore_ascii_case(k)));
                }
            }
            (None, Some(key)) if !command_of(rule).is_empty() => {
                let list = keys.entry(SharedString::from(command_of(rule).to_owned())).or_default();
                list.retain(|k| !k.eq_ignore_ascii_case(key));
                list.insert(0, key.to_owned());
            }
            _ => {}
        }
    }
    keys
}

/// The rules with `command`'s key `old` (None: it gets one more) changed to `new` (None: taken away).
fn changed(
    defaults: &[(String, SharedString)],
    rules: &[Value],
    command: &str,
    old: Option<&str>,
    new: Option<&str>,
) -> Vec<Value> {
    let mut rules = rules.to_vec();
    let is = |rule: &Value, key: &str, command: &str| {
        key_of(rule).is_some_and(|k| k.eq_ignore_ascii_case(key)) && command_of(rule) == command
    };
    let default = |key: &str| {
        defaults.iter().any(|(k, c)| c.as_ref() == command && k.eq_ignore_ascii_case(key))
    };
    let without = format!("-{command}");
    if let Some(old) = old {
        rules.retain(|r| !is(r, old, command));
        if default(old) && !rules.iter().any(|r| is(r, old, &without)) {
            rules.push(json!({ "key": old, "command": without }));
        }
    }
    if let Some(new) = new {
        rules.retain(|r| !is(r, new, &without) && !is(r, new, command));
        if !default(new) || old.is_some() {
            rules.push(json!({ "key": new, "command": command }));
        }
    }
    rules
}

fn is_default(cx: &App, command: &str) -> bool {
    let without = format!("-{command}");
    cx.try_global::<Keys>().is_none_or(|k| {
        !k.rules.iter().any(|r| command_of(r) == command || command_of(r) == without)
    })
}

/// Whether the user changed the command's keys.
pub fn is_changed(cx: &App, command: &str) -> bool {
    !is_default(cx, command)
}

/// The rules in keybindings.json (none while there is no file), or why it cannot be read.
fn read_rules() -> Result<Vec<Value>, String> {
    let text = match std::fs::read_to_string(user_path()) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("keybindings.json could not be read: {e}")),
    };
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    match jsonc::parse(&text) {
        Ok(Value::Array(rules)) => Ok(rules),
        Ok(_) => Err("keybindings.json does not hold a list".into()),
        Err(e) => Err(format!("keybindings.json has an error: {e}")),
    }
}

/// Reads keybindings.json and binds its keys. One with an error leaves the keys as they are.
pub fn load_user(cx: &mut App) {
    match read_rules() {
        Ok(rules) => apply(rules, cx),
        Err(e) => super::output::log(cx, format!("[warning] {e}")),
    }
}

fn apply(rules: Vec<Value>, cx: &mut App) {
    let keys = cx.default_global::<Keys>();
    if rules == keys.rules {
        return;
    }
    let base = keys.base.take().unwrap_or_else(|| {
        let bound = cx.key_bindings();
        let bound = bound.borrow();
        bound.bindings().cloned().collect()
    });
    let bind = |key: &str, command: &str, cx: &App| {
        let action = Box::new(RunCommand::new(command.to_owned()));
        KeyBinding::load(&to_gpui(key), action, None, false, None, cx)
    };
    let mut bindings = base.clone();
    let mut wrong = Vec::new();
    for rule in &rules {
        let command = command_of(rule);
        let binding = match key_of(rule).map(|key| bind(key, command, cx)) {
            Some(Ok(binding)) => Some(binding),
            // A default taken away with all its keys needs none.
            None if command.starts_with('-') => None,
            _ => {
                wrong.push(rule.to_string());
                continue;
            }
        };
        match (command.strip_prefix('-'), binding) {
            (Some(command), taken) => bindings.retain(|b| {
                let runs = b.action().as_any().downcast_ref::<RunCommand>();
                runs.is_none_or(|r| r.id != command || r.arg.is_some())
                    || taken.as_ref().is_some_and(|t| t.keystrokes() != b.keystrokes())
            }),
            (None, Some(binding)) if !command.is_empty() => bindings.push(binding),
            _ => wrong.push(rule.to_string()),
        }
    }
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
    for rule in wrong {
        super::output::log(
            cx,
            format!("[warning] keybindings.json: this rule is not understood: {rule}"),
        );
    }
    let keys = cx.default_global::<Keys>();
    keys.base = Some(base);
    keys.by_command = effective(&keys.all, &rules);
    keys.rules = rules;
    cx.refresh_windows();
}

/// Writes the rules `f` makes of those in keybindings.json, and binds them.
fn change(
    cx: &mut App,
    f: impl FnOnce(&[(String, SharedString)], &[Value]) -> Vec<Value>,
) -> Result<(), String> {
    // From the file: it may have been edited since, and one with an error is not written over.
    let rules = read_rules()?;
    let rules = f(&cx.default_global::<Keys>().all, &rules);
    let list: Vec<String> = rules.iter().map(|r| format!("    {r}")).collect();
    let text =
        format!("// Your keyboard shortcuts, over the default ones\n[\n{}\n]\n", list.join(",\n"));
    let path = user_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    safe_file::write(&path, text.as_bytes()).map_err(|e| e.to_string())?;
    apply(rules, cx);
    Ok(())
}

/// Gives `command` the key `new` in place of `old` (None: besides those it has); no `new` takes `old` away.
pub fn set_key(
    cx: &mut App,
    command: &str,
    old: Option<&str>,
    new: Option<&str>,
) -> Result<(), String> {
    change(cx, |defaults, rules| changed(defaults, rules, command, old, new))
}

/// Gives the command its default keys back.
pub fn reset(cx: &mut App, command: &str) -> Result<(), String> {
    let without = format!("-{command}");
    change(cx, |_, rules| {
        let kept = rules.iter().filter(|r| command_of(r) != command && command_of(r) != without);
        kept.cloned().collect()
    })
}

/// The commands a key runs now, for a warning before it is given to another.
pub fn commands_with(cx: &App, key: &str) -> Vec<SharedString> {
    let mut list: Vec<SharedString> = cx
        .try_global::<Keys>()
        .map(|k| {
            let with = k.by_command.iter();
            with.filter(|(_, keys)| keys.iter().any(|k| k.eq_ignore_ascii_case(key)))
                .map(|(c, _)| c.clone())
                .collect()
        })
        .unwrap_or_default();
    list.sort();
    list
}

/// The command's main key, as VS Code shows it.
pub fn label(cx: &App, command: &str) -> Option<String> {
    cx.try_global::<Keys>()?.by_command.get(command)?.first().map(|k| format(k))
}

/// Whether the command's main key is a chord (two keystrokes), which GPUI-drawn hints cannot show in full.
pub fn is_chord(cx: &App, command: &str) -> bool {
    cx.try_global::<Keys>()
        .and_then(|k| k.by_command.get(command)?.first().map(|k| k.contains(' ')))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_vs_code_keys() {
        assert_eq!(to_gpui("ctrl+shift+p"), "ctrl-shift-p");
        assert_eq!(to_gpui("ctrl+`"), "ctrl-`");
        assert_eq!(to_gpui("ctrl+k ctrl+s"), "ctrl-k ctrl-s");
        assert_eq!(to_gpui("f1"), "f1");
    }

    #[test]
    fn formats_keys_as_vs_code_shows_them() {
        assert_eq!(format("ctrl+k ctrl+o"), "Ctrl+K Ctrl+O");
        assert_eq!(format("ctrl+shift+`"), "Ctrl+Shift+`");
        assert_eq!(format("ctrl+pagedown"), "Ctrl+PageDown");
        assert_eq!(format("f1"), "F1");
    }

    fn defaults() -> Vec<(String, SharedString)> {
        [("ctrl+s", "save"), ("f1", "palette"), ("ctrl+p", "palette")]
            .map(|(k, c)| (k.to_owned(), c.into()))
            .to_vec()
    }

    #[test]
    fn rules_add_and_take_away_keys() {
        let rules = [
            json!({ "key": "ctrl+shift+s", "command": "save", "when": "editorFocus" }),
            json!({ "key": "F1", "command": "-palette" }),
            json!({ "nonsense": 1 }),
        ];
        let keys = effective(&defaults(), &rules);
        assert_eq!(keys["save"], ["ctrl+shift+s", "ctrl+s"]);
        assert_eq!(keys["palette"], ["ctrl+p"]);
        let all = [json!({ "command": "-palette" })];
        assert!(effective(&defaults(), &all)["palette"].is_empty());
    }

    #[test]
    fn changes_a_key_and_back() {
        let d = defaults();
        let keys = |rules: &[Value]| effective(&d, rules)["save"].clone();
        let one = changed(&d, &[], "save", Some("ctrl+s"), Some("ctrl+q"));
        assert_eq!(keys(&one), ["ctrl+q"]);
        let two = changed(&d, &one, "save", Some("ctrl+q"), Some("ctrl+r"));
        assert_eq!(keys(&two), ["ctrl+r"]);
        assert_eq!(two.len(), 2);
        let more = changed(&d, &two, "save", None, Some("ctrl+s"));
        assert!(keys(&more).contains(&"ctrl+s".to_owned()));
        let none = changed(&d, &two, "save", Some("ctrl+r"), None);
        assert!(keys(&none).is_empty());
        // The same key again changes nothing.
        let same = changed(&d, &[], "save", Some("ctrl+s"), Some("ctrl+s"));
        assert_eq!(keys(&same), ["ctrl+s"]);
    }

    #[gpui_kit::test]
    fn the_users_keys_are_bound_over_the_defaults(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            register(cx, "ctrl+s", "save");
            register(cx, "f5", "run");
            let runs = |key: &str, cx: &App| {
                let typed = [Keystroke::parse_with_os(key, cx.platform_info().os).unwrap()];
                let bound = cx.key_bindings();
                let (found, _) = bound.borrow().bindings_for_input(&typed, &[]);
                found.first().map(|b| {
                    let run = b.action().as_any().downcast_ref::<RunCommand>().unwrap();
                    run.id.to_string()
                })
            };
            let rules = vec![
                json!({ "key": "ctrl+s", "command": "-save" }),
                json!({ "key": "f5", "command": "save" }),
                json!({ "key": "ctrl+nonsense+", "command": "save" }),
            ];
            apply(rules, cx);
            assert_eq!(runs("ctrl-s", cx), None);
            assert_eq!(runs("f5", cx).as_deref(), Some("save"));
            assert!(is_changed(cx, "save") && !is_changed(cx, "run"));
            // Without rules everything is as it was.
            apply(Vec::new(), cx);
            assert_eq!(runs("ctrl-s", cx).as_deref(), Some("save"));
            assert_eq!(runs("f5", cx).as_deref(), Some("run"));
        });
    }
}
