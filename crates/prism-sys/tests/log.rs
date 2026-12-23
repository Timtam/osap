//! That prism's own warnings and errors reach us, and that prism's environment variable does not
//! send them elsewhere.
//!
//! One test in a file of its own: the handler is set once per process, and so is what prism
//! makes of its variable.
#![cfg(windows)]

use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use prism_sys::log::{listen, write, Level};
use prism_sys::Context;

static HEARD: Mutex<Vec<(Level, String, String)>> = Mutex::new(Vec::new());

fn hear(level: Level, source: &str, message: &str) {
    HEARD.lock().unwrap_or_else(|e| e.into_inner()).push((level, source.into(), message.into()));
    assert!(message != "panic", "a handler that panics, as the test asked");
}

/// Waits until `n` messages have arrived: they come on a thread of prism's, a moment later.
fn heard(n: usize) -> Vec<(Level, String, String)> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let so_far = HEARD.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if so_far.len() >= n || Instant::now() > until {
            return so_far;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What prism's own variable does: every level, to the console. It is read by the first
/// `prism_init` of the process, after which our handler has to be in place again.
const VARIABLE: &str = "PRISM_LOG";

/// In a process that was started with the variable set, which is where it matters.
///
/// Setting it here would not do: prism asks the C runtime, whose copy of the environment is made
/// when the process starts, and Rust's `set_var` tells the operating system alone. So this starts
/// itself again, and the second process is the test.
#[test]
fn a_provoked_error_arrives_and_a_panic_in_the_handler_ends_nothing() {
    if std::env::var_os(VARIABLE).is_none_or(|v| v != "trace") {
        let again = Command::new(std::env::current_exe().expect("this executable"))
            .args(["--exact", "a_provoked_error_arrives_and_a_panic_in_the_handler_ends_nothing", "--nocapture"])
            .env(VARIABLE, "trace")
            .output()
            .expect("this executable started again");
        let (out, err) = (String::from_utf8_lossy(&again.stdout), String::from_utf8_lossy(&again.stderr));
        assert!(again.status.success(), "with {VARIABLE} set: {}\n{out}\n{err}", again.status);
        assert!(out.contains("1 passed"), "the second process ran no test:\n{out}");
        // The console is where a screen reader would read it.
        assert!(!err.contains("Could not speak an utterance"), "prism wrote to the console:\n{err}");
        return;
    }

    listen(hear);
    let ctx = Context::open().expect("prism did not initialise");

    write(Level::Error, "OneCore", "Could not speak an utterance: \u{e4}\u{f6}");
    write(Level::Warning, "SAPI", "Could not select voice 3 (12)");
    let two = heard(2);
    assert_eq!(
        two,
        [
            (Level::Error, "OneCore".into(), "Could not speak an utterance: \u{e4}\u{f6}".into()),
            (Level::Warning, "SAPI".into(), "Could not select voice 3 (12)".into()),
        ],
        "prism's messages did not arrive as they were written, or something below a warning did"
    );

    // Unwinding into prism would end the process here, so that the next message arrives is the
    // assertion.
    write(Level::Error, "test", "panic");
    write(Level::Error, "test", "after the panic");
    assert_eq!(heard(4).last().map(|m| m.2.clone()), Some("after the panic".into()));

    // A second handler does not replace the first.
    listen(|_, _, _| panic!("the second handler was used"));
    write(Level::Error, "test", "still the first");
    assert_eq!(heard(5).last().map(|m| m.2.clone()), Some("still the first".into()));
    drop(ctx);
}
