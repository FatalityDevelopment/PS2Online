//! Output channels: features append lines to a named channel; the Output panel
//! shows one channel at a time.

use gpui_kit::{App, Global, SharedString};

pub const MAIN_CHANNEL: &str = "PS2Online";

#[derive(Default)]
pub struct Channels {
    pub channels: Vec<(SharedString, Vec<SharedString>)>,
    /// The Output panel drew these since the last line: the next one has it drawn again.
    shown: bool,
}

/// A channel keeps about this many of its newest lines.
const MOST_LINES: usize = 10_000;
/// Lines dropped at a time, so that not every new line moves all the others.
const DROPPED: usize = 1_000;

/// The Output panel says it is showing the channels: while it is hidden, new lines redraw nothing.
pub fn note_shown(cx: &mut App) {
    cx.default_global::<Channels>().shown = true;
}

impl Global for Channels {}

pub fn timestamp() -> String {
    // Local wall time from the Windows clock, without a date crate.
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as i64 + local_offset_seconds();
    let (h, m, s) = ((secs / 3600).rem_euclid(24), (secs / 60).rem_euclid(60), secs.rem_euclid(60));
    format!("{h:02}:{m:02}:{s:02}.{:03}", now.subsec_millis())
}

#[cfg(windows)]
pub fn local_offset_seconds() -> i64 {
    #[repr(C)]
    struct TimeZoneInformation {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: [u16; 8],
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: [u16; 8],
        daylight_bias: i32,
    }
    unsafe extern "system" {
        fn GetTimeZoneInformation(info: *mut TimeZoneInformation) -> u32;
    }
    let mut info: TimeZoneInformation = unsafe { std::mem::zeroed() };
    let id = unsafe { GetTimeZoneInformation(&mut info) };
    let bias = info.bias + if id == 2 { info.daylight_bias } else { info.standard_bias };
    -(bias as i64) * 60
}

#[cfg(not(windows))]
pub fn local_offset_seconds() -> i64 {
    0
}

pub fn append(cx: &mut App, channel: &str, line: impl Into<SharedString>) {
    let text: SharedString = line.into();
    if let Some(host) = super::host::get(cx) {
        return (host.append)(cx, channel, text);
    }
    let channels = cx.default_global::<Channels>();
    let ix = channels.channels.iter().position(|(name, _)| name == channel).unwrap_or_else(|| {
        channels.channels.push((SharedString::from(channel.to_owned()), Vec::new()));
        channels.channels.len() - 1
    });
    let lines = &mut channels.channels[ix].1;
    // One row each: the panel's rows are all as high.
    if text.contains('\n') {
        lines.extend(text.lines().map(|l| SharedString::from(l.to_owned())));
    } else {
        lines.push(text);
    }
    if lines.len() >= MOST_LINES + DROPPED {
        lines.drain(..lines.len() - MOST_LINES);
    }
    if std::mem::take(&mut channels.shown) {
        cx.refresh_windows();
    }
}

/// A timestamped `[info]` line in the main channel ("2026-12-13 18:46:51.014 [info] ...").
pub fn log(cx: &mut App, message: impl AsRef<str>) {
    let message = message.as_ref();
    let line = if message.starts_with('[') {
        format!("{} {message}", timestamp())
    } else {
        format!("{} [info] {message}", timestamp())
    };
    append(cx, MAIN_CHANNEL, line);
    notify_error(cx, MAIN_CHANNEL, message);
}

/// The marker of a line that says something failed.
const ERROR: &str = "[error] ";

/// Shows an error written to a channel as a notification too, where it is seen with the panel closed.
pub fn notify_error(cx: &mut App, channel: &'static str, line: &str) {
    if let Some(text) = line.strip_prefix(ERROR) {
        super::notifications::error(cx, text.to_owned(), channel);
    }
}

pub fn clear(cx: &mut App, channel: &str) {
    if let Some((_, lines)) =
        cx.default_global::<Channels>().channels.iter_mut().find(|(name, _)| name == channel)
    {
        lines.clear();
    }
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn a_channel_keeps_its_newest_lines(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            for i in 0..MOST_LINES + DROPPED + 5 {
                append(cx, "t", i.to_string());
            }
            append(cx, "t", "a\nb\r\nc");
            let lines = &cx.global::<Channels>().channels[0].1;
            assert!(lines.len() < MOST_LINES + DROPPED);
            assert_eq!(lines[0].as_ref(), DROPPED.to_string());
            let end: Vec<&str> = lines.iter().rev().take(4).map(|l| l.as_ref()).collect();
            assert_eq!(end, ["c", "b", "a", "11004"]);
        });
    }
}
