//! The servers' process (`ps2-online`): started with the settings, followed on the control port it reports in the port
//! file, its log put in the "PS2 Online" output channel, and stopped by closing its input. One runs at a time.

use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use futures::{StreamExt, channel::mpsc};
use gpui_kit::{App, AsyncApp, Global};

use super::{
    client::{self, Client, pb},
    settings,
};
use crate::platform::{configuration, host, output};

/// The output channel with the servers' log.
pub const CHANNEL: &str = "PS2 Online";
/// How long the servers have to report their control port.
const PORT_FILE_WAIT: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Default)]
pub enum RunState {
    #[default]
    Idle,
    Starting,
    Running,
    Stopped,
    Failed(String),
}

#[derive(Default)]
struct Server {
    state: RunState,
    child: Option<Arc<Mutex<Child>>>,
    port_file: Option<PathBuf>,
    port: Option<u16>,
    client: Option<Client>,
    /// Bumped on each start and stop, so what an earlier process still says is ignored.
    generation: u64,
    started: Option<Instant>,
}
impl Global for Server {}

pub fn state(cx: &App) -> RunState {
    cx.try_global::<Server>().map(|s| s.state.clone()).unwrap_or_default()
}

/// Whether it runs or is about to.
pub fn is_up(cx: &App) -> bool {
    matches!(state(cx), RunState::Starting | RunState::Running)
}

/// The control channel while the servers run.
pub fn client(cx: &App) -> Option<Client> {
    cx.try_global::<Server>()?.client.clone()
}

/// The control port while the servers run (the Packet Viewer in Code Designer Studio reads their traffic there).
pub fn control_port(cx: &App) -> Option<u16> {
    cx.try_global::<Server>().filter(|s| s.state == RunState::Running)?.port
}

pub fn uptime(cx: &App) -> Option<Duration> {
    let server = cx.try_global::<Server>().filter(|s| s.state == RunState::Running)?;
    server.started.map(|at| at.elapsed())
}

/// `ps2-online` beside this program (or what the setting names), and its settings in a file.
fn own_program(cx: &App) -> Result<(PathBuf, PathBuf), String> {
    let named = configuration::get_string(cx, "ps2Online.serverPath");
    let program = if named.is_empty() {
        let own = std::env::current_exe().map_err(|e| e.to_string())?;
        own.with_file_name(format!("ps2-online{}", std::env::consts::EXE_SUFFIX))
    } else {
        PathBuf::from(named.as_ref())
    };
    let file = own_settings_file();
    std::fs::write(&file, settings::json(cx))
        .map_err(|e| format!("The settings could not be written to {}: {e}", file.display()))?;
    Ok((program, file))
}

fn own_settings_file() -> PathBuf {
    std::env::temp_dir().join(format!("ps2online-{}-settings.json", std::process::id()))
}

/// The port in a port file (`{"port":N,"pid":P}`).
fn read_port(text: &str) -> Option<u16> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    v["port"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p != 0)
}

/// What went wrong, from the line `ps2-online` ends with. Ports are taken when the servers already run somewhere else.
fn explain(last: &str, code: Option<i32>) -> String {
    match last.strip_prefix("ps2-online: ") {
        Some(why) if why.contains("cannot listen on") => format!(
            "The servers may already be running, here or in Code Designer Studio: a port they need is taken ({why})"
        ),
        Some(why) => why.to_owned(),
        None => format!("It exited with code {}.", code.map_or("?".into(), |c| c.to_string())),
    }
}

fn fail(cx: &mut App, why: String) {
    output::append(cx, CHANNEL, format!("[error] {why}"));
    cx.default_global::<Server>().state = RunState::Failed(why);
    cx.refresh_windows();
}

/// Whether `generation` is still the one that is starting or running.
fn is_current(cx: &App, generation: u64) -> bool {
    is_up(cx) && cx.try_global::<Server>().is_some_and(|s| s.generation == generation)
}

/// Starts the servers. Ones still running are stopped first, and have let go of their ports before the new start.
pub fn start(cx: &mut App) {
    let old = let_go(cx);
    let server = cx.default_global::<Server>();
    server.state = RunState::Starting;
    let generation = server.generation;
    cx.refresh_windows();
    let Some(old) = old else {
        return launch(generation, cx);
    };
    let ended = cx.background_executor().spawn(async move { end(&old) });
    cx.spawn(async move |cx: &mut AsyncApp| {
        ended.await;
        cx.update(|cx| {
            if is_current(cx, generation) {
                launch(generation, cx);
            }
        });
    })
    .detach();
}

/// The process, then its control channel and its log.
fn launch(generation: u64, cx: &mut App) {
    let found = match host::get(cx) {
        Some(host) => (host.program)(cx),
        None => own_program(cx),
    };
    let (program, settings) = match found {
        Ok((program, _)) if !program.is_file() => {
            let why = "Set where ps2-online is in Settings (PS2 Online: Server Path).";
            return fail(cx, format!("{} was not found. {why}", program.display()));
        }
        Ok(found) => found,
        Err(e) => return fail(cx, e),
    };
    let port_file =
        std::env::temp_dir().join(format!("ps2online-{}-{generation}.json", std::process::id()));
    let _ = std::fs::remove_file(&port_file);
    let args = [
        "--settings".into(),
        settings.display().to_string(),
        "--control-port".into(),
        "0".into(),
        "--port-file".into(),
        port_file.display().to_string(),
    ];
    let line = format!("> {} {}", program.display(), args.join(" "));
    output::append(cx, CHANNEL, line);
    let mut command = Command::new(&program);
    command.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::piped());
    if let Some(dir) = program.parent().filter(|d| d.is_dir()) {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return fail(cx, format!("Could not start {}: {e}", program.display())),
    };
    let lines = follow_output(&mut child);
    let server = cx.default_global::<Server>();
    server.child = Some(Arc::new(Mutex::new(child)));
    server.port_file = Some(port_file.clone());
    watch_output(lines, generation, cx);
    connect(port_file, generation, cx);
}

/// What the process writes, line by line. It ends once the process has closed both its outputs: it has exited.
fn follow_output(child: &mut Child) -> mpsc::UnboundedReceiver<String> {
    let (tx, rx) = mpsc::unbounded();
    let out = child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>);
    let err = child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>);
    for pipe in [out, err].into_iter().flatten() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if tx.unbounded_send(line).is_err() {
                    break;
                }
            }
        });
    }
    rx
}

/// Its output into the channel (until the log stream carries the same lines), and its exit.
fn watch_output(mut lines: mpsc::UnboundedReceiver<String>, generation: u64, cx: &mut App) {
    let child = cx.default_global::<Server>().child.clone();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let mut why = String::new();
        while let Some(line) = lines.next().await {
            if line.starts_with("ps2-online: ") {
                why.clone_from(&line);
            }
            cx.update(|cx| {
                let logged = is_current(cx, generation) && client(cx).is_some();
                if !logged {
                    output::append(cx, CHANNEL, line);
                }
            });
        }
        let exit = cx.background_executor().spawn(async move {
            let status = child?.lock().ok()?.wait().ok()?;
            Some((status.success(), status.code()))
        });
        let (success, code) = exit.await.unwrap_or((false, None));
        cx.update(|cx| {
            // Stopped here, or started anew: how it ended says nothing more.
            if !is_current(cx, generation) {
                return;
            }
            let_go(cx);
            if success {
                output::append(cx, CHANNEL, "The servers stopped.");
                cx.refresh_windows();
            } else {
                fail(cx, explain(&why, code));
            }
        });
    })
    .detach();
}

/// Waits for the port file, then opens the control channel and follows the log.
fn connect(port_file: PathBuf, generation: u64, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        let deadline = Instant::now() + PORT_FILE_WAIT;
        let opened = loop {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            if !cx.update(|cx| is_current(cx, generation)) {
                return;
            }
            let port = std::fs::read_to_string(&port_file).ok().as_deref().and_then(read_port);
            if let Some(port) = port {
                break client::run(async move { Ok((port, Client::open(port).await?)) }).await;
            }
            if Instant::now() > deadline {
                break Err("The server did not report its control port within 20 seconds.".into());
            }
        };
        cx.update(|cx| {
            if !is_current(cx, generation) {
                return;
            }
            match opened {
                Ok((port, client)) => {
                    let server = cx.default_global::<Server>();
                    server.client = Some(client.clone());
                    server.port = Some(port);
                    server.state = RunState::Running;
                    server.started = Some(Instant::now());
                    cx.refresh_windows();
                    follow_log(client, cx);
                }
                // One that cannot be reached is not left running unseen.
                Err(e) => {
                    stop(cx);
                    fail(cx, e);
                }
            }
        });
    })
    .detach();
}

fn follow_log(client: Client, cx: &mut App) {
    let (tx, mut rx) = mpsc::unbounded();
    client::spawn(async move {
        let Some(mut stream) = client.log().await else {
            return;
        };
        while let Some(Ok(line)) = stream.next().await {
            if tx.unbounded_send(format_line(&line)).is_err() {
                break;
            }
        }
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        while let Some(line) = rx.next().await {
            cx.update(|cx| output::append(cx, CHANNEL, line));
        }
    })
    .detach();
}

/// Takes the process out of its hands: no longer running as far as is shown, but still to be ended.
fn let_go(cx: &mut App) -> Option<Arc<Mutex<Child>>> {
    let server = cx.default_global::<Server>();
    server.generation += 1;
    server.client = None;
    server.port = None;
    server.started = None;
    if let Some(path) = server.port_file.take() {
        let _ = std::fs::remove_file(path);
    }
    if matches!(server.state, RunState::Starting | RunState::Running) {
        server.state = RunState::Stopped;
    }
    server.child.take()
}

/// Ends the process: closes its input (it shuts down cleanly), then ends it if it is still there after two seconds. This
/// waits, so not on the UI thread.
fn end(child: &Mutex<Child>) {
    let Ok(mut child) = child.lock() else { return };
    drop(child.stdin.take());
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Stops the servers, without waiting for them.
pub fn stop(cx: &mut App) {
    if let Some(child) = let_go(cx) {
        output::append(cx, CHANNEL, "Stopping the servers.");
        std::thread::spawn(move || end(&child));
    }
    cx.refresh_windows();
}

/// Stops the servers and waits for them (the program is closing).
pub fn stop_and_wait(cx: &mut App) {
    if let Some(child) = let_go(cx) {
        end(&child);
    }
    if host::get(cx).is_none() {
        let _ = std::fs::remove_file(own_settings_file());
    }
}

/// A log line as the output channel shows it: `2026-12-02 10:15:03.120 [info] [MAS] text`.
fn format_line(line: &pb::OnlineLogLine) -> String {
    let secs = (line.time_ms / 1000) as i64;
    let ms = line.time_ms % 1000;
    let local = chrono_like(secs);
    format!("{local}.{ms:03} [{}] [{}] {}", line.level, line.server, line.text)
}

/// `YYYY-MM-DD HH:MM:SS` in local time for a Unix time.
fn chrono_like(secs: i64) -> String {
    // The workbench's own timestamp shows local time; this reuses its offset.
    let offset = output::local_offset_seconds();
    let t = secs + offset;
    let days = t.div_euclid(86_400);
    let rem = t.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", rem / 3600, rem / 60 % 60, rem % 60)
}

/// The calendar date of a day count since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_it_ended() {
        let taken = explain("ps2-online: MLS: cannot listen on 0.0.0.0:10078: in use", Some(1));
        assert!(taken.contains("already be running") && taken.contains("10078"));
        assert_eq!(explain("ps2-online: no such folder", Some(1)), "no such folder");
        assert_eq!(explain("", Some(3)), "It exited with code 3.");
    }

    #[test]
    fn reads_the_port_file_and_dates_log_lines() {
        assert_eq!(read_port(r#"{"port":50123,"pid":4}"#), Some(50123));
        assert_eq!(read_port(r#"{"port":0}"#), None);
        assert_eq!(read_port("{"), None);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_802), (2026, 12, 15));
    }

    #[cfg(windows)]
    #[test]
    fn a_server_ends_when_its_input_closes() {
        // sort reads its input to the end, as a server waits on its own.
        let child =
            Command::new("sort").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let child = Mutex::new(child);
        end(&child);
        let status = child.lock().unwrap().try_wait().unwrap();
        assert!(status.is_some_and(|s| s.success()));
    }
}
