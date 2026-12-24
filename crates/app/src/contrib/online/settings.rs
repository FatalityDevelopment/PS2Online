//! The servers' settings, as `extension.json` declares them (Code Designer Studio's pack is the same file), and the file
//! the servers read them from.

use gpui_kit::App;
use serde_json::{Map, Value};

use crate::platform::configuration::{self, Browse, Configuration, Kind, Section, Setting};

/// The extension's manifest: what it adds to Code Designer Studio, and its settings.
pub const EXTENSION: &str = include_str!("../../../extension.json");

const PREFIX: &str = "ps2Online.";

/// The manifest's texts, which last as long as the program does.
fn text(v: &Value) -> &'static str {
    v.as_str().unwrap_or_default().to_owned().leak()
}

fn setting(key: &str, v: &Value) -> Setting {
    let kind = match (v["type"].as_str(), v["enum"].as_array()) {
        (_, Some(values)) => Kind::Enum(values.iter().map(|e| (text(e), None)).collect()),
        (Some("boolean"), _) => Kind::Boolean,
        (Some("array"), _) => Kind::List,
        (Some(number @ ("number" | "integer")), _) => Kind::Number {
            min: v["minimum"].as_f64(),
            max: v["maximum"].as_f64(),
            integer: number == "integer",
        },
        _ => Kind::String,
    };
    let mut s =
        Setting::new(key.to_owned().leak(), kind, v["default"].clone(), text(&v["description"]))
            .order(v["order"].as_i64().unwrap_or(0) as i32);
    if v["common"].as_bool() == Some(true) {
        s = s.common();
    }
    match v["path"].as_str() {
        Some("file") => s.browse(Browse::File),
        Some("folder") => s.browse(Browse::Folder),
        _ => s,
    }
}

fn manifest() -> Value {
    serde_json::from_str(EXTENSION).unwrap_or_default()
}

pub fn register(cx: &mut App) {
    let manifest = manifest();
    let settings = manifest["contributes"]["configuration"]["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, v)| setting(key, v))
        .collect();
    configuration::register(
        cx,
        Section { id: "ps2Online", title: "PS2 Online", order: 0, settings, parent: None },
    );
}

/// The settings as the servers read them (`--settings`): keyed without `ps2Online.`, defaults included, except those
/// left empty with an empty default.
pub fn json(cx: &App) -> String {
    let empty = |v: &Value| {
        v.is_null() || v.as_str() == Some("") || v.as_array().is_some_and(Vec::is_empty)
    };
    let all: Vec<Setting> = cx
        .try_global::<Configuration>()
        .map(|c| c.sections.iter().flat_map(|s| s.settings.clone()).collect())
        .unwrap_or_default();
    let values: Map<String, Value> = all
        .into_iter()
        .filter_map(|s| {
            let name = s.key.strip_prefix(PREFIX)?;
            let value = configuration::get(cx, s.key);
            (!(empty(&value) && empty(&s.default))).then(|| (name.to_owned(), value))
        })
        .collect();
    serde_json::to_string_pretty(&values).unwrap_or_else(|_| "{}".into())
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use serde_json::json;

    use super::*;

    #[gpui_kit::test]
    fn the_manifests_settings_reach_the_servers(cx: &mut TestAppContext) {
        cx.update(|cx| {
            register(cx);
            assert_eq!(cx.global::<Configuration>().sections[0].settings.len(), 31);
            let port = configuration::find(cx, "ps2Online.debugApiPort").unwrap();
            let whole = Kind::Number { min: Some(1.), max: Some(65535.), integer: true };
            assert_eq!(port.kind, whole);
            assert_eq!(
                configuration::find(cx, "ps2Online.briefingRooms").unwrap().kind,
                Kind::List
            );
            configuration::set_unsaved(cx, "ps2Online.allowedAppIds", json!([10472]));
            // Of the wrong kind: the default counts.
            configuration::set_unsaved(cx, "ps2Online.debugApiPort", json!("x"));
            let v: Value = serde_json::from_str(&super::json(cx)).unwrap();
            assert_eq!(v["allowedAppIds"], json!([10472]));
            assert_eq!(v["debugApiPort"], json!(10090));
            assert_eq!(v["logLevel"], json!("info"));
            assert!(v.get("serverIp").is_none() && v.get("announcements").is_none());
        });
    }
}
