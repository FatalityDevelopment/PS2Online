//! Where PS2Online keeps what is the user's: `%APPDATA%\PS2Online`, with the settings and the layout. The servers'
//! settings made in Code Designer Studio are copied there once. Accounts are elsewhere (`ps2Online.dataDirectory`), the
//! same for both.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::jsonc;

fn app_data() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

pub fn folder() -> Option<PathBuf> {
    app_data().map(|d| d.join("PS2Online"))
}

/// Copies the servers' settings from Studio's, when PS2Online starts for the first time. Studio's file stays as it is.
pub fn bring_from_studio() {
    if let Some((data, to)) = app_data().zip(folder())
        && !to.exists()
    {
        bring(&data.join("CodeDesignerStudio"), &to);
    }
}

fn bring(studio: &Path, to: &Path) {
    let Ok(text) = fs::read_to_string(studio.join("settings.json")) else {
        return;
    };
    let own = settings_from(&jsonc::parse(&text).unwrap_or_default());
    if !own.is_empty()
        && fs::create_dir_all(to).is_ok()
        && let Ok(text) = serde_json::to_string_pretty(&own)
    {
        let _ = fs::write(to.join("settings.json"), text + "\n");
    }
}

/// The servers' settings among Studio's.
fn settings_from(studio: &Value) -> Map<String, Value> {
    studio
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, value)| key.starts_with("ps2Online.") && **value != json!(""))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_servers_settings_are_copied_from_studio() {
        let dir = std::env::temp_dir().join(format!("ps2online-bring-{}", std::process::id()));
        let (studio, to) = (dir.join("studio"), dir.join("own"));
        fs::create_dir_all(&studio).unwrap();
        let settings = json!({ "ps2Online.logLevel": "debug", "ps2Online.serverIp": "",
            "ps2Online.allowedAppIds": [10472], "editor.fontSize": 20, "ps2Emulator.path": "C:\\ps2.exe" });
        fs::write(studio.join("settings.json"), format!("// mine\n{settings}")).unwrap();
        bring(&studio, &to);
        let own: Value =
            serde_json::from_str(&fs::read_to_string(to.join("settings.json")).unwrap()).unwrap();
        assert_eq!(
            own,
            json!({ "ps2Online.logLevel": "debug", "ps2Online.allowedAppIds": [10472] })
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
