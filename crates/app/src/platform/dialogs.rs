//! Windows' own dialogs (file pickers, save-as, questions such as "Save changes?"), as features open them. They are
//! the one part of the program the MCP server's tools cannot click, so an answer can be given ahead
//! (ui_dialog_answer): the next dialog the program opens, within a minute, takes it instead of showing.

use std::{
    future::Future,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use futures::future::{Either, ready};
use gpui_kit::{App, Global, PathPromptOptions, PromptLevel, Window};

/// How a dialog is answered ahead.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// A file or folder (file pickers and save-as).
    Path(PathBuf),
    /// A question's button, by its label.
    Button(String),
    /// Cancel it.
    Cancel,
}

const VALID_FOR: Duration = Duration::from_secs(60);

/// A kind of file a dialog offers: "Packet captures (*.pcapng;*.pcap)".
#[derive(Clone, Debug, PartialEq)]
pub struct FileType {
    pub name: String,
    /// Without dots.
    pub extensions: Vec<String>,
}

impl FileType {
    pub fn new(name: impl Into<String>, extensions: &[&str]) -> Self {
        Self { name: name.into(), extensions: extensions.iter().map(|e| (*e).to_owned()).collect() }
    }
}

#[derive(Default)]
struct Dialogs {
    preset: Option<(Answer, Instant)>,
    /// The last dialog opened, and whether it was answered ahead.
    last: Option<String>,
}

impl Global for Dialogs {}

/// Answers the next dialog (within a minute).
pub fn preset(cx: &mut App, answer: Answer) {
    cx.default_global::<Dialogs>().preset = Some((answer, Instant::now()));
}

/// The answer waiting for a dialog, if any (for ui_state).
pub fn pending(cx: &App) -> Option<Answer> {
    cx.try_global::<Dialogs>()
        .and_then(|d| d.preset.clone())
        .filter(|(_, at)| at.elapsed() < VALID_FOR)
        .map(|(a, _)| a)
}

/// The last dialog the program opened (for ui_state).
pub fn last(cx: &App) -> Option<String> {
    cx.try_global::<Dialogs>().and_then(|d| d.last.clone())
}

fn take(cx: &mut App, what: String) -> Option<Answer> {
    let d = cx.default_global::<Dialogs>();
    let answer = d.preset.take().filter(|(_, at)| at.elapsed() < VALID_FOR).map(|(a, _)| a);
    d.last = Some(match &answer {
        Some(a) => format!("{what} (answered ahead: {a:?})"),
        None => what,
    });
    answer
}

type Paths = Result<Result<Option<Vec<PathBuf>>, ()>, ()>;

/// A file or folder picker: as `App::prompt_for_paths`.
pub(crate) fn prompt_for_paths(
    cx: &mut App,
    options: PathPromptOptions,
) -> impl Future<Output = Paths> + use<> {
    let what = format!("file dialog: {}", options.prompt.as_deref().unwrap_or("Open"));
    match take(cx, what) {
        Some(Answer::Path(p)) => Either::Left(ready(Ok(Ok(Some(vec![p]))))),
        Some(_) => Either::Left(ready(Ok(Ok(None)))),
        None => {
            let answer = cx.prompt_for_paths(options);
            Either::Right(async move {
                match answer.await {
                    Ok(Ok(paths)) => Ok(Ok(paths)),
                    Ok(Err(_)) => Ok(Err(())),
                    Err(_) => Err(()),
                }
            })
        }
    }
}

/// A question with buttons: as `Window::prompt`; the answer is the button's index.
pub(crate) fn prompt(
    window: &mut Window,
    cx: &mut App,
    level: PromptLevel,
    message: &str,
    detail: Option<&str>,
    buttons: &[&str],
) -> impl Future<Output = Result<usize, ()>> + use<> {
    let what = format!("question: {message} [{}]", buttons.join(" / "));
    match take(cx, what) {
        Some(Answer::Button(label)) => {
            let ix = buttons.iter().position(|b| b.eq_ignore_ascii_case(label.trim()));
            Either::Left(ready(ix.ok_or(())))
        }
        Some(_) => Either::Left(ready(Err(()))),
        None => {
            let answer = window.prompt(level, message, detail, buttons, cx);
            Either::Right(async move { answer.await.map_err(|_| ()) })
        }
    }
}

// ── Dialogs that offer kinds of files ────────────────────────────────────────

/// A file picker that shows the files of these kinds first (GPUI's shows every file).
pub fn open_file(
    window: &Window,
    cx: &mut App,
    title: &str,
    types: &[FileType],
) -> impl Future<Output = Option<PathBuf>> + use<> {
    match take(cx, format!("file dialog: {title}")) {
        Some(Answer::Path(p)) => Either::Left(ready(Some(p))),
        Some(_) => Either::Left(ready(None)),
        None => Either::Right(typed::ask(
            window,
            cx,
            typed::Ask {
                save: false,
                title: title.to_owned(),
                dir: None,
                name: String::new(),
                types: types.to_vec(),
            },
        )),
    }
}

/// A save-as dialog with a choice of these kinds of files. A name typed without one of their endings gets the
/// chosen kind's.
pub fn save_file(
    window: &Window,
    cx: &mut App,
    title: &str,
    dir: &Path,
    name: &str,
    types: &[FileType],
) -> impl Future<Output = Option<PathBuf>> + use<> {
    match take(cx, format!("save dialog: {title}")) {
        Some(Answer::Path(p)) => Either::Left(ready(Some(p))),
        Some(_) => Either::Left(ready(None)),
        None => Either::Right(typed::ask(
            window,
            cx,
            typed::Ask {
                save: true,
                title: title.to_owned(),
                dir: Some(dir.to_owned()),
                name: name.to_owned(),
                types: types.to_vec(),
            },
        )),
    }
}

/// `path` with the ending of the chosen kind, unless it has one of the kinds' already.
#[cfg_attr(not(windows), allow(dead_code))]
fn with_ending(path: PathBuf, types: &[FileType], chosen: usize) -> PathBuf {
    let known = path.extension().is_some_and(|e| {
        types.iter().flat_map(|t| &t.extensions).any(|x| e.eq_ignore_ascii_case(x))
    });
    match types.get(chosen).and_then(|t| t.extensions.first()) {
        Some(ending) if !known => {
            let mut name = path.into_os_string();
            name.push(format!(".{ending}"));
            name.into()
        }
        _ => path,
    }
}

/// The list of kinds as Windows takes it: a name and its patterns, each ended by a zero, and one more zero.
#[cfg_attr(not(windows), allow(dead_code))]
fn filter_text(types: &[FileType], all: bool) -> Vec<u16> {
    let mut text = String::new();
    for t in types {
        let patterns: Vec<String> = t.extensions.iter().map(|e| format!("*.{e}")).collect();
        let patterns = patterns.join(";");
        text.push_str(&format!("{} ({patterns})\0{patterns}\0", t.name));
    }
    if all {
        text.push_str("All files (*.*)\0*.*\0");
    }
    text.push('\0');
    text.encode_utf16().collect()
}

#[cfg(windows)]
mod typed {
    use super::*;

    pub struct Ask {
        pub save: bool,
        pub title: String,
        pub dir: Option<PathBuf>,
        pub name: String,
        pub types: Vec<FileType>,
    }

    /// `OPENFILENAMEW`.
    #[repr(C)]
    struct OpenFileName {
        size: u32,
        owner: isize,
        instance: isize,
        filter: *const u16,
        custom_filter: *mut u16,
        custom_filter_length: u32,
        filter_index: u32,
        file: *mut u16,
        file_length: u32,
        file_title: *mut u16,
        file_title_length: u32,
        initial_dir: *const u16,
        title: *const u16,
        flags: u32,
        file_offset: u16,
        file_extension: u16,
        default_extension: *const u16,
        custom_data: isize,
        hook: isize,
        template: *const u16,
        reserved: *mut std::ffi::c_void,
        reserved_too: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(ask: *mut OpenFileName) -> i32;
        fn GetSaveFileNameW(ask: *mut OpenFileName) -> i32;
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut std::ffi::c_void, how: u32) -> i32;
        fn CoUninitialize();
    }

    const OVERWRITE_PROMPT: u32 = 0x2;
    const HIDE_READ_ONLY: u32 = 0x4;
    const NO_CHANGE_DIR: u32 = 0x8;
    const PATH_MUST_EXIST: u32 = 0x800;
    const FILE_MUST_EXIST: u32 = 0x1000;
    const EXPLORER: u32 = 0x8_0000;
    const APARTMENT_THREADED: u32 = 0x2;
    const LONGEST: usize = 32 << 10;

    /// Shows the dialog over the window, on a thread of its own: it only returns once it is answered.
    pub fn ask(
        window: &Window,
        _: &mut App,
        ask: Ask,
    ) -> impl Future<Output = Option<PathBuf>> + use<> {
        let owner = crate::workbench::title_bar::hwnd(window).unwrap_or(0);
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(show(owner, &ask));
        });
        async move { rx.await.ok().flatten() }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn show(owner: isize, ask: &Ask) -> Option<PathBuf> {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        let mut file: Vec<u16> = ask.name.encode_utf16().collect();
        file.resize(LONGEST, 0);
        let filter = filter_text(&ask.types, !ask.save);
        let title = wide(&ask.title);
        let dir: Option<Vec<u16>> =
            ask.dir.as_ref().map(|d| d.as_os_str().encode_wide().chain([0]).collect());
        // With a default ending the dialog changes the name's ending with the kind.
        let ending = ask.types.first().and_then(|t| t.extensions.first()).map(|e| wide(e));
        let or_null = |v: &Option<Vec<u16>>| v.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        let mut request = OpenFileName {
            size: std::mem::size_of::<OpenFileName>() as u32,
            owner,
            instance: 0,
            filter: filter.as_ptr(),
            custom_filter: std::ptr::null_mut(),
            custom_filter_length: 0,
            filter_index: 1,
            file: file.as_mut_ptr(),
            file_length: LONGEST as u32,
            file_title: std::ptr::null_mut(),
            file_title_length: 0,
            initial_dir: or_null(&dir),
            title: title.as_ptr(),
            flags: EXPLORER
                | NO_CHANGE_DIR
                | HIDE_READ_ONLY
                | PATH_MUST_EXIST
                | if ask.save { OVERWRITE_PROMPT } else { FILE_MUST_EXIST },
            file_offset: 0,
            file_extension: 0,
            default_extension: if ask.save { or_null(&ending) } else { std::ptr::null() },
            custom_data: 0,
            hook: 0,
            template: std::ptr::null(),
            reserved: std::ptr::null_mut(),
            reserved_too: 0,
            flags_ex: 0,
        };
        // SAFETY: every pointer is to a buffer above that outlives the call, ended by zeros, and `file` is as long
        // as `file_length` says.
        let answered = unsafe {
            let started = CoInitializeEx(std::ptr::null_mut(), APARTMENT_THREADED) >= 0;
            let answered = if ask.save {
                GetSaveFileNameW(&mut request)
            } else {
                GetOpenFileNameW(&mut request)
            };
            if started {
                CoUninitialize();
            }
            answered
        };
        if answered == 0 {
            return None;
        }
        let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
        let path = PathBuf::from(std::ffi::OsString::from_wide(&file[..end]));
        Some(if ask.save {
            with_ending(path, &ask.types, request.filter_index.max(1) as usize - 1)
        } else {
            path
        })
    }
}

#[cfg(not(windows))]
mod typed {
    use super::*;

    pub struct Ask {
        pub save: bool,
        pub title: String,
        pub dir: Option<PathBuf>,
        pub name: String,
        pub types: Vec<FileType>,
    }

    /// GPUI's own dialogs, which show every file.
    pub fn ask(
        _: &Window,
        cx: &mut App,
        ask: Ask,
    ) -> impl Future<Output = Option<PathBuf>> + use<> {
        let answer = if ask.save {
            let name = with_ending(ask.name.into(), &ask.types, 0);
            let dir = ask.dir.unwrap_or_default();
            Either::Left(cx.prompt_for_new_path(&dir, name.to_str()))
        } else {
            Either::Right(cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some(ask.title.into()),
            }))
        };
        async move {
            match answer {
                Either::Left(path) => path.await.ok()?.ok()?,
                Either::Right(paths) => paths.await.ok()?.ok()??.into_iter().next(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_file_gets_the_chosen_kinds_ending() {
        let types = [FileType::new("New", &["pcapng"]), FileType::new("Old", &["pcap"])];
        let named = |path: &str, chosen| with_ending(path.into(), &types, chosen);
        assert_eq!(named("C:/a/capture", 1), PathBuf::from("C:/a/capture.pcap"));
        assert_eq!(named("C:/a/x.PCAP", 0), PathBuf::from("C:/a/x.PCAP"));
        assert_eq!(named("C:/a/v1.2", 0), PathBuf::from("C:/a/v1.2.pcapng"));
    }

    #[test]
    fn kinds_are_listed_as_windows_takes_them() {
        let text = String::from_utf16(&filter_text(&[FileType::new("DS", &["nds", "srl"])], true));
        assert_eq!(text.unwrap(), "DS (*.nds;*.srl)\0*.nds;*.srl\0All files (*.*)\0*.*\0\0");
    }
}
