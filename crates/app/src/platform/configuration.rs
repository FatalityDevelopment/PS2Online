//! Settings: features register theirs (a schema per key, grouped under a title), the user's values live in
//! `%APPDATA%\PS2Online\settings.json`, and every read falls back to the default when the user's value is missing or of
//! the wrong kind.

use std::path::PathBuf;

use gpui_kit::{App, Global, SharedString};
use serde_json::{Map, Value};

use crate::base::{app_folder, jsonc, safe_file};

/// "defaultProfile" as "Default Profile".
fn words(part: &str) -> String {
    let mut out = String::new();
    for (i, c) in part.chars().enumerate() {
        if i == 0 {
            out.extend(c.to_uppercase());
        } else if c.is_uppercase() {
            out.push(' ');
            out.push(c);
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Boolean,
    Number {
        min: Option<f64>,
        max: Option<f64>,
        integer: bool,
    },
    String,
    /// A list, written in settings.json.
    List,
    /// One of these values; the descriptions (when given) explain each.
    Enum(Vec<(&'static str, Option<&'static str>)>),
}

#[derive(Clone, Debug)]
pub struct Setting {
    pub key: &'static str,
    pub kind: Kind,
    pub default: Value,
    pub description: &'static str,
    pub order: i32,
    /// Shown under Commonly Used.
    pub common: bool,
    /// A path: the Settings editor puts a Browse button beside it.
    pub browse: Option<Browse>,
}

/// What a path setting's Browse button picks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Browse {
    File,
    Folder,
}

impl Setting {
    pub fn new(key: &'static str, kind: Kind, default: Value, description: &'static str) -> Self {
        Self { key, kind, default, description, order: 0, common: false, browse: None }
    }

    /// A path to a file or folder.
    pub fn browse(mut self, browse: Browse) -> Self {
        self.browse = Some(browse);
        self
    }

    pub fn order(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    pub fn common(mut self) -> Self {
        self.common = true;
        self
    }

    /// "editor.wordWrap" → "Word Wrap", as VS Code names a setting from its key.
    /// The key's last part as words: "editor.wordWrap" is "Word Wrap".
    pub fn title(&self) -> String {
        words(self.key.rsplit('.').next().unwrap_or(self.key))
    }

    /// The key's other parts, as VS Code shows them before the title: "Editor" for "editor.wordWrap",
    /// "Terminal › Integrated › Default Profile" for "terminal.integrated.defaultProfile.windows".
    pub fn category(&self) -> String {
        let parts: Vec<&str> = self.key.split('.').collect();
        parts[..parts.len().saturating_sub(1)]
            .iter()
            .map(|p| words(p))
            .collect::<Vec<_>>()
            .join(" › ")
    }

    fn accepts(&self, v: &Value) -> bool {
        match &self.kind {
            Kind::Boolean => v.is_boolean(),
            Kind::Number { .. } => v.is_number(),
            Kind::String => v.is_string(),
            Kind::List => v.is_array(),
            Kind::Enum(values) => v.as_str().is_some_and(|s| values.iter().any(|(e, _)| *e == s)),
        }
    }
}

pub struct Section {
    pub id: &'static str,
    pub title: &'static str,
    /// Among the sections beside it (under the same parent).
    pub order: i32,
    pub settings: Vec<Setting>,
    /// The section it sits under in the Settings editor's table of contents A parent that is not registered puts it at the top.
    pub parent: Option<&'static str>,
}

/// The sections as the table of contents shows them: each under its parent, in order, with its depth.
pub fn section_tree(sections: &[Section]) -> Vec<(usize, usize)> {
    let parent_of = |s: &Section| s.parent.filter(|p| sections.iter().any(|o| o.id == *p));
    let mut out = Vec::new();
    fn walk(
        sections: &[Section],
        parent_of: &dyn Fn(&Section) -> Option<&'static str>,
        parent: Option<&str>,
        depth: usize,
        seen: &mut Vec<&'static str>,
        out: &mut Vec<(usize, usize)>,
    ) {
        let mut children: Vec<usize> =
            (0..sections.len()).filter(|&i| parent_of(&sections[i]) == parent).collect();
        children.sort_by_key(|&i| sections[i].order);
        for i in children {
            let id = sections[i].id;
            if seen.contains(&id) {
                continue;
            }
            out.push((i, depth));
            seen.push(id);
            walk(sections, parent_of, Some(id), depth + 1, seen, out);
            seen.pop();
        }
    }
    walk(sections, &parent_of, None, 0, &mut Vec::new(), &mut out);
    out
}

#[derive(Default)]
pub struct Configuration {
    pub sections: Vec<Section>,
    pub user: Map<String, Value>,
    pub error: Option<String>,
}

impl Global for Configuration {}

pub fn settings_path() -> PathBuf {
    app_folder::folder().unwrap_or_default().join("settings.json")
}

/// Adds a section. One with an id already registered adds its settings to that section.
pub fn register(cx: &mut App, section: Section) {
    let c = cx.default_global::<Configuration>();
    if let Some(existing) = c.sections.iter_mut().find(|s| s.id == section.id) {
        existing.settings.extend(section.settings);
        return;
    }
    c.sections.push(section);
    c.sections.sort_by_key(|s| s.order);
}

/// Reads settings.json (missing is fine: every setting is its default).
/// The text of settings.json ("" while there is none), or why it cannot be read.
fn read_settings(path: &std::path::Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("settings.json could not be read: {e}")),
    }
}

/// settings.json with `key` set (or removed, for None). A file that cannot be read, or that does not parse, is left
/// as it is: written over, the settings in it would be lost.
fn updated(path: &std::path::Path, key: &str, value: Option<&Value>) -> Result<String, String> {
    let mut text = read_settings(path)?;
    if text.trim().is_empty() {
        text = "{\n}\n".into();
    }
    match jsonc::parse(&text) {
        Ok(Value::Object(_)) => Ok(jsonc::set_property(&text, key, value)),
        Ok(_) => Err("settings.json does not hold an object".into()),
        Err(e) => Err(format!("settings.json has an error, correct it first: {e}")),
    }
}

pub fn load(cx: &mut App) {
    let text = read_settings(&settings_path());
    let c = cx.default_global::<Configuration>();
    let text = match text {
        Ok(text) => text,
        // The settings read before stay as they are.
        Err(e) => {
            c.error = Some(e);
            cx.refresh_windows();
            return;
        }
    };
    match jsonc::parse(&text) {
        Ok(Value::Object(map)) => {
            c.user = map;
            c.error = None;
        }
        Ok(_) => c.error = Some("settings.json does not hold an object".into()),
        Err(e) => c.error = Some(format!("settings.json could not be read: {e}")),
    }
    cx.refresh_windows();
}

pub fn find(cx: &App, key: &str) -> Option<Setting> {
    cx.try_global::<Configuration>()?
        .sections
        .iter()
        .flat_map(|s| &s.settings)
        .find(|s| s.key == key)
        .cloned()
}

/// The user's value when it is set and of the right kind, else the default.
pub fn get(cx: &App, key: &str) -> Value {
    if let Some(host) = super::host::get(cx) {
        return (host.setting)(cx, key);
    }
    let Some(setting) = find(cx, key) else {
        return Value::Null;
    };
    cx.try_global::<Configuration>()
        .and_then(|c| c.user.get(key))
        .filter(|v| setting.accepts(v))
        .cloned()
        .unwrap_or(setting.default)
}

pub fn get_bool(cx: &App, key: &str) -> bool {
    get(cx, key).as_bool().unwrap_or(false)
}

pub fn get_f64(cx: &App, key: &str) -> f64 {
    get(cx, key).as_f64().unwrap_or(0.)
}

pub fn get_string(cx: &App, key: &str) -> SharedString {
    get(cx, key).as_str().unwrap_or_default().to_owned().into()
}

pub fn is_modified(cx: &App, key: &str) -> bool {
    cx.try_global::<Configuration>().is_some_and(|c| c.user.contains_key(key))
}

/// Sets a setting in settings.json (keeping the file's comments); the default value removes it, as VS Code does.
pub fn update(cx: &mut App, key: &str, value: Value) {
    let default = find(cx, key).map(|s| s.default);
    let remove = default.as_ref() == Some(&value);
    let path = settings_path();
    let written = updated(&path, key, if remove { None } else { Some(&value) }).and_then(|next| {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        safe_file::write(&path, next.as_bytes()).map_err(|e| e.to_string())
    });
    if let Err(e) = written {
        crate::platform::output::log(cx, format!("[error] {key} was not saved: {e}"));
        return;
    }
    let c = cx.default_global::<Configuration>();
    if remove {
        c.user.remove(key);
    } else {
        c.user.insert(key.to_owned(), value);
    }
    for listener in cx.try_global::<Listeners>().map(|l| l.0.clone()).unwrap_or_default() {
        listener(key, cx);
    }
    cx.refresh_windows();
}

/// Sets a value for a test, without writing the user's settings.json.
#[cfg(test)]
pub fn set_unsaved(cx: &mut App, key: &str, value: Value) {
    cx.default_global::<Configuration>().user.insert(key.to_owned(), value);
}

/// Called after a setting changes (a feature applying it: the editor font size, word wrap).
type Listener = std::rc::Rc<dyn Fn(&str, &mut App)>;

#[derive(Default)]
struct Listeners(Vec<Listener>);
impl Global for Listeners {}

pub fn on_change(cx: &mut App, listener: impl Fn(&str, &mut App) + 'static) {
    cx.default_global::<Listeners>().0.push(std::rc::Rc::new(listener));
}

/// Re-reads settings.json (after it was saved in the text editor) and tells every listener.
pub fn reload(cx: &mut App) {
    load(cx);
    let keys: Vec<&'static str> = cx
        .try_global::<Configuration>()
        .map(|c| c.sections.iter().flat_map(|s| s.settings.iter().map(|s| s.key)).collect())
        .unwrap_or_default();
    let listeners = cx.try_global::<Listeners>().map(|l| l.0.clone()).unwrap_or_default();
    for key in keys {
        for listener in &listeners {
            listener(key, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settings_file_with_an_error_is_not_written_over() {
        let path = std::env::temp_dir().join(format!("cds-settings-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let on = Value::Bool(true);
        let set = |text: &[u8]| {
            std::fs::write(&path, text).unwrap();
            updated(&path, "b", Some(&on))
        };
        assert!(updated(&path, "b", Some(&on)).unwrap().contains("\"b\": true"));
        assert!(set(b"").unwrap().contains("\"b\": true"));
        assert!(set(b"{ \"a\": 1, // kept\n}").unwrap().contains("// kept"));
        assert!(set(b"{ \"a\": 1 \"c\": 2 }").is_err());
        assert!(set(b"{ \"a\": \"\xe9\" }").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn nests_sections_under_their_parents() {
        let section =
            |id, order, parent| Section { id, title: id, order, settings: Vec::new(), parent };
        let sections = [
            section("editor", 10, None),
            section("pack.ps2", 30, Some("packs")),
            section("packs", 14, None),
            section("pack.ps2.online", 1, Some("pack.ps2")),
            section("console", 0, Some("packs")),
            section("pack.xbox", 31, Some("packs")),
            section("lost", 5, Some("nowhere")),
        ];
        let tree: Vec<(&str, usize)> =
            section_tree(&sections).into_iter().map(|(i, depth)| (sections[i].id, depth)).collect();
        assert_eq!(
            tree,
            [
                ("lost", 0),
                ("editor", 0),
                ("packs", 0),
                ("console", 1),
                ("pack.ps2", 1),
                ("pack.ps2.online", 2),
                ("pack.xbox", 1),
            ]
        );
    }

    #[test]
    fn names_settings_as_vs_code() {
        let s = Setting::new(
            "terminal.integrated.fontSize",
            Kind::Number { min: None, max: None, integer: false },
            14.into(),
            "",
        );
        assert_eq!(s.title(), "Font Size");
        assert_eq!(s.category(), "Terminal › Integrated");
        let p =
            Setting::new("terminal.integrated.defaultProfile.windows", Kind::String, "".into(), "");
        assert_eq!(p.category(), "Terminal › Integrated › Default Profile");
        assert_eq!(p.title(), "Windows");
    }
}
