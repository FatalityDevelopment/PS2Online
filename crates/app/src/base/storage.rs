//! UI state per user (the layout, the recent files): one JSON object in `%APPDATA%\PS2Online\state.json`, written
//! whenever a value changes. It is never written over blindly: another PS2Online's changes are read first, a file that
//! does not parse is kept aside (and the copy made when PS2Online last started is used), and one that cannot be read is
//! left alone until it can.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde_json::{Map, Value};

use super::safe_file;

type State = Map<String, Value>;

#[derive(Default)]
struct Store {
    /// None: kept in memory only.
    path: Option<PathBuf>,
    state: State,
    /// The file as last read or written here: another PS2Online changed it when this differs.
    seen: Option<(SystemTime, u64)>,
    /// Values set here that the file does not have yet (None: removed).
    pending: BTreeMap<String, Option<Value>>,
}

impl Store {
    fn open(path: Option<PathBuf>) -> Self {
        let mut store = Self { path, ..Self::default() };
        if let Some(path) = store.path.clone() {
            let _lock = lock(&path);
            if store.read(&path) && store.seen.is_some() {
                let _ = std::fs::copy(&path, backup(&path));
            }
        }
        store
    }

    /// Brings `state` up to the file, with the values not written yet on top. False when the file is there and cannot
    /// be read now, so it must not be written either.
    fn read(&mut self, path: &Path) -> bool {
        let stamp = stamp(path);
        if stamp.is_some() && stamp == self.seen {
            return true;
        }
        let state = match std::fs::read(path) {
            Ok(bytes) => match parse(&bytes) {
                Some(state) => state,
                None => {
                    if !keep_aside(path) {
                        return false;
                    }
                    std::fs::read(backup(path))
                        .ok()
                        .and_then(|b| parse(&b))
                        .unwrap_or_else(|| self.state.clone())
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.state.clone(),
            Err(_) => return false,
        };
        self.state = state;
        self.seen = stamp;
        for (key, value) in &self.pending {
            put(&mut self.state, key, value.clone());
        }
        true
    }

    /// Takes a value the file gets with the next `write`. False when the file has it already.
    fn stage(&mut self, key: &str, value: Option<Value>) -> bool {
        if self.state.get(key) == value.as_ref()
            && !self.pending.contains_key(key)
            && self.path.as_deref().is_none_or(|p| stamp(p) == self.seen)
        {
            return false;
        }
        put(&mut self.state, key, value.clone());
        if self.path.is_some() {
            self.pending.insert(key.to_owned(), value);
        }
        true
    }

    fn set(&mut self, key: &str, value: Option<Value>) {
        if self.stage(key, value) {
            self.write();
        }
    }

    /// Writes what the file does not have yet, if anything.
    fn write(&mut self) {
        let Some(path) = self.path.clone().filter(|_| !self.pending.is_empty()) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _lock = lock(&path);
        if !self.read(&path) {
            return;
        }
        let text = serde_json::to_string_pretty(&self.state).unwrap_or_default();
        // What could not be written goes with the next value set.
        if safe_file::write_quick(&path, text.as_bytes()).is_ok() {
            self.seen = stamp(&path);
            self.pending.clear();
        }
    }
}

fn put(state: &mut State, key: &str, value: Option<Value>) {
    match value {
        Some(v) => state.insert(key.to_owned(), v),
        None => state.remove(key),
    };
}

fn parse(bytes: &[u8]) -> Option<State> {
    match serde_json::from_slice(bytes) {
        Ok(Value::Object(state)) => Some(state),
        _ => None,
    }
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The copy made each time PS2Online starts and reads the file.
fn backup(path: &Path) -> PathBuf {
    path.with_extension("backup.json")
}

/// Renames a file that does not parse, so nothing in it is lost.
fn keep_aside(path: &Path) -> bool {
    let now =
        SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    std::fs::rename(path, path.with_extension(format!("damaged-{now}.json"))).is_ok()
}

/// Holds the file for this PS2Online until dropped, so two of them do not write between each other's read and write.
fn lock(path: &Path) -> Option<std::fs::File> {
    let file = std::fs::File::create(path.with_extension("lock")).ok()?;
    file.lock().ok()?;
    Some(file)
}

thread_local! {
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

/// None in tests: they must not change the settings of whoever runs them.
fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(super::app_folder::folder()?.join("state.json"))
}

fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    STORE.with(|cell| f(cell.borrow_mut().get_or_insert_with(|| Store::open(path()))))
}

pub fn get(key: &str) -> Option<Value> {
    with_store(|s| s.state.get(key).cloned())
}

pub fn get_bool(key: &str, default: bool) -> bool {
    get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

pub fn get_f32(key: &str, default: f32) -> f32 {
    get(key).and_then(|v| v.as_f64()).map(|v| v as f32).unwrap_or(default)
}

pub fn get_string(key: &str) -> Option<String> {
    get(key).and_then(|v| v.as_str().map(str::to_owned))
}

/// Sets `key` (or removes it for `Value::Null`) and writes the file.
pub fn set(key: &str, value: impl Into<Value>) {
    let value = Some(value.into()).filter(|v| !v.is_null());
    with_store(|s| s.set(key, value));
}

/// Sets several values, writing the file once.
pub fn set_all<const N: usize>(values: [(&str, Value); N]) {
    with_store(|s| {
        for (key, value) in values {
            s.stage(key, Some(value).filter(|v| !v.is_null()));
        }
        s.write();
    });
}

/// Writes what is still not in the file (PS2Online closes).
pub fn flush() {
    with_store(Store::write);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cds-storage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("native-state.json")
    }

    fn on_disk(path: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn two_studios_keep_each_others_values() {
        let path = file("two");
        let mut a = Store::open(Some(path.clone()));
        let mut b = Store::open(Some(path.clone()));
        a.set("labels.one", Some(json!(["main"])));
        b.set("layout", Some(json!(300)));
        a.set("folder", Some(json!("C:/game")));
        a.set("folder", None);
        assert_eq!(on_disk(&path), json!({ "labels.one": ["main"], "layout": 300 }));
        assert_eq!(a.state.get("layout"), Some(&json!(300)));
    }

    #[test]
    fn a_damaged_file_is_kept_and_the_backup_used() {
        let path = file("damaged");
        Store::open(Some(path.clone())).set("labels", Some(json!(["main"])));
        // Started again (which makes the backup), then the file is cut short.
        drop(Store::open(Some(path.clone())));
        std::fs::write(&path, "{ \"labels\": [\"ma").unwrap();
        let mut store = Store::open(Some(path.clone()));
        store.set("layout", Some(json!(1)));
        assert_eq!(on_disk(&path), json!({ "labels": ["main"], "layout": 1 }));
        let kept = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().contains("damaged-"))
            .expect("the damaged file is kept");
        assert_eq!(std::fs::read_to_string(kept.path()).unwrap(), "{ \"labels\": [\"ma");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_read_is_left_alone_until_it_can() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = file("held");
        std::fs::write(&path, r#"{"labels":["main"]}"#).unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let mut store = Store::open(Some(path.clone()));
        store.set("layout", Some(json!(1)));
        drop(held);
        assert_eq!(on_disk(&path), json!({ "labels": ["main"] }));
        store.set("folder", Some(json!("C:/game")));
        assert_eq!(on_disk(&path), json!({ "labels": ["main"], "layout": 1, "folder": "C:/game" }));
    }

    #[test]
    fn staged_values_are_read_at_once_and_written_together() {
        let path = file("staged");
        let mut store = Store::open(Some(path.clone()));
        store.set("kept", Some(json!(1)));
        let before = std::fs::read(&path).unwrap();
        assert!(store.stage("a", Some(json!("typed"))));
        assert!(store.stage("b", Some(json!(2))));
        assert_eq!(store.state["a"], "typed");
        assert_eq!(std::fs::read(&path).unwrap(), before);
        store.write();
        assert_eq!(on_disk(&path), json!({"kept": 1, "a": "typed", "b": 2}));
        // The file has it: nothing to write.
        assert!(!store.stage("b", Some(json!(2))));
        // Another PS2Online changed it since: what is set here is written again.
        std::fs::write(&path, r#"{"b": 33}"#).unwrap();
        store.set("b", Some(json!(2)));
        assert_eq!(on_disk(&path)["b"], 2);
    }
}
