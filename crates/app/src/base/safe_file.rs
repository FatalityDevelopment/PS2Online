//! Writing a file so that it is never left half written: the new content goes to a file beside it, which then takes
//! its place. A full disk, a crash or another program holding the file leaves the old content.

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// Writes `bytes` to `path`, on the disk when this returns.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace(path, bytes, true)
}

/// As `write`, without waiting for the disk: for files written as the user types.
pub fn write_quick(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace(path, bytes, false)
}

/// A name beside `path` nothing else uses.
fn beside(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn replace(path: &Path, bytes: &[u8], sync: bool) -> io::Result<()> {
    // A link's target is written, not the link.
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    if std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the file is read-only"));
    }
    let temporary = beside(path);
    let written = std::fs::File::create_new(&temporary).and_then(|mut f| {
        f.write_all(bytes)?;
        if sync { f.sync_all() } else { Ok(()) }
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(e);
    }
    if std::fs::rename(&temporary, path).is_ok() {
        return Ok(());
    }
    // Another program has the file open so that it cannot be replaced: write into it, when it allows that.
    let mut file = match std::fs::OpenOptions::new().write(true).open(path) {
        Ok(file) => file,
        Err(e) => {
            let _ = std::fs::remove_file(&temporary);
            return Err(e);
        }
    };
    file.write_all(bytes)?;
    file.set_len(bytes.len() as u64)?;
    if sync {
        file.sync_all()?;
    }
    // Only now: had the writing failed, the whole content would be in this one.
    let _ = std::fs::remove_file(&temporary);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cds-safe-file-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn replaces_a_file_and_leaves_nothing_beside_it() {
        let dir = folder("replace");
        let path = dir.join("a.json");
        write(&path, b"a long first content").unwrap();
        write_quick(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert_eq!(names(&dir), ["a.json"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_keeps_its_content() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = folder("held");
        let path = dir.join("a.json");
        std::fs::write(&path, "the old content").unwrap();
        const SHARE_READ: u32 = 1;
        const SHARE_READ_WRITE: u32 = 3;
        let open =
            |share| std::fs::OpenOptions::new().read(true).share_mode(share).open(&path).unwrap();
        let held = open(SHARE_READ);
        assert!(write(&path, b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"the old content");
        drop(held);
        // Held, but writable: written in place.
        let held = open(SHARE_READ_WRITE);
        write(&path, b"new").unwrap();
        drop(held);
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(names(&dir), ["a.json"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
