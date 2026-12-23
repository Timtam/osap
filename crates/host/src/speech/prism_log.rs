//! What prism itself reports, in this application's log.
//!
//! Prism's speech engines take a line, answer success and say it on a thread of their own. When
//! that fails there, the reason goes into prism's own log and nowhere else, so without this a line
//! that was never heard would leave no trace.
//!
//! It is written the way every other library's warnings are, through the `log` facade as
//! `[dep:prism] error: OneCore: …`, with their budget per minute (`logging::DependencyLog`). In
//! front of that stands the count of repeats the module errors have ([`Repeats`]): an engine that
//! has lost its device can report the same failure for every line for the rest of the session, and
//! that is one line in full and at most one a minute after it.
//!
//! Prism's messages name operations, devices, voices and error codes, never the text of a line:
//! every one that this build can write was read for that (`docs/prism-speech-design.md`).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use prism_sys::log::Level;

use crate::logging::{Repeats, Said};

/// Between the parts of a key: the level, and the message with its source in front.
const APART: char = '\u{1}';

static REPEATS: Mutex<Option<Repeats>> = Mutex::new(None);

/// Asks prism for its warnings and errors. Called before every library is opened; the first call
/// in the process is the one that counts.
pub(super) fn listen() {
    prism_sys::log::listen(on_message);
}

/// Prism's handler. It runs on the thread prism keeps for its log, so what it takes holds up no
/// speech; and nothing in it speaks, calls prism, or waits for a thread that might.
fn on_message(level: Level, source: &str, message: &str) {
    if let Some(line) = with_repeats(|r| noted(r, level, source, message, Instant::now())).flatten() {
        write(level, &line);
    }
}

/// Writes the counts of messages that stopped coming before their minute was up. Called from the
/// event loop once a second, with the module errors' (`log_housekeeping`).
pub fn write_due_counts() {
    for (level, line) in with_repeats(|r| owed(r, Instant::now())).unwrap_or_default() {
        write(level, &line);
    }
}

/// The lock is let go before anything is written. `None` when a panic has poisoned it, which
/// nothing under it can cause: a message then goes unwritten rather than further.
fn with_repeats<R>(f: impl FnOnce(&mut Repeats) -> R) -> Option<R> {
    let mut slot = REPEATS.lock().ok()?;
    Some(f(slot.get_or_insert_with(Repeats::default)))
}

fn write(level: Level, line: &str) {
    match level {
        Level::Warning => log::warn!(target: "prism", "{line}"),
        Level::Error => log::error!(target: "prism", "{line}"),
    }
}

/// What to write for one message, if anything.
fn noted(repeats: &mut Repeats, level: Level, source: &str, message: &str, now: Instant) -> Option<String> {
    let text = format!("{source}: {message}");
    let mark = match level {
        Level::Warning => 'w',
        Level::Error => 'e',
    };
    match repeats.note(&format!("{mark}{APART}{text}"), now) {
        Said::Line => Some(text),
        Said::Counted => None,
        Said::Summary { count, over } => Some(summary(&text, count, over)),
    }
}

/// The counts due now, each with the level of its message.
fn owed(repeats: &mut Repeats, now: Instant) -> Vec<(Level, String)> {
    repeats
        .due(now)
        .into_iter()
        .map(|(key, count, over)| {
            let (mark, text) = key.split_once(APART).unwrap_or(("e", &key));
            let level = if mark == "w" { Level::Warning } else { Level::Error };
            (level, summary(text, count, over))
        })
        .collect()
}

fn summary(text: &str, count: u64, over: Duration) -> String {
    format!(
        "the same message came {count} more time(s) in the last {} s (written in full the first \
         time, counted after that): {text}",
        over.as_secs()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failure on every line of a long session is one line in full and one count a minute, and
    /// the count of the last minute is written although nothing more comes.
    #[test]
    fn a_message_for_every_line_does_not_flood_the_log() {
        let mut repeats = Repeats::default();
        let began = Instant::now();
        let mut written = Vec::new();
        // One line a second for an hour.
        for s in 0..3600 {
            let now = began + Duration::from_secs(s);
            written.extend(noted(&mut repeats, Level::Error, "SAPI", "Failed to play", now));
        }
        assert_eq!(written[0], "SAPI: Failed to play");
        assert_eq!(written.len(), 60, "{written:?}");
        assert!(written[1].starts_with("the same message came 60 more time(s) in the last 60 s"), "{}", written[1]);
        assert!(written[1].ends_with("SAPI: Failed to play"), "{}", written[1]);

        assert_eq!(owed(&mut repeats, began + Duration::from_secs(3599)), vec![]);
        let last = owed(&mut repeats, began + Duration::from_secs(3601));
        assert_eq!(last.len(), 1);
        assert_eq!(last[0].0, Level::Error);
        assert!(last[0].1.contains("59 more time(s)"), "{}", last[0].1);
    }

    /// The same words from another engine, or as a warning, are news of their own.
    #[test]
    fn messages_are_told_apart_by_source_and_level() {
        let mut repeats = Repeats::default();
        let now = Instant::now();
        assert!(noted(&mut repeats, Level::Error, "SAPI", "x", now).is_some());
        assert!(noted(&mut repeats, Level::Error, "OneCore", "x", now).is_some());
        assert!(noted(&mut repeats, Level::Warning, "SAPI", "x", now).is_some());
        assert!(noted(&mut repeats, Level::Warning, "SAPI", "x", now).is_none());
        let due = owed(&mut repeats, now + Duration::from_secs(61));
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].0, Level::Warning);
    }
}
