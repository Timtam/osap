//! What the compiler cannot check about a C++ library compiled from source.
//!
//! **Every test here also proves something before its first line runs.** This is a real
//! executable linking prism statically, so if prism ever went back to importing a vendor's DLL
//! by name, it would not start at all — `0xC0000135`, before `main` — and the whole file would
//! fail rather than one assertion.
//!
//! These run on a development machine and in the Windows CI job, which runs the whole workspace.
//! They run one at a time (see `serial`), because prism's backends may not be used from two
//! threads at once and cargo runs tests in parallel.
#![cfg(windows)]

use prism_sys::{feature, Context, Error, BACKENDS};

/// One test at a time. Every member of a prism backend's vtable other than `is_supported` is
/// under the library's single-instance constraint (its thread-safety chapter), and cargo runs
/// the tests of this file on parallel threads, several of which open every backend in turn.
/// Twice that crashed the whole test process in CI with `STATUS_STACK_BUFFER_OVERRUN`
/// (2026-09-12 and 2026-09-22), and both times it passed on a re-run — a race, not a defect in
/// what the tests check. Poison-tolerant, so one failing test does not fail the rest.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// The one that catches a silent mute.
///
/// prism's backends register from static initialisers in per-backend object files, which an
/// ordinary static link keeps only because prism's own object names each of them (since 0.18.3;
/// `build.rs` used to link it `+whole-archive`). Were that lost, the library would compile,
/// link, run, exit 0 and offer **zero** backends.
///
/// Names, not a count — a count of nine passes in any configuration that happens to build
/// nine things, including the wrong nine.
#[test]
fn every_configured_backend_is_present() {
    let _serial = serial();
    let ctx = Context::open().expect("prism did not initialise");
    let mut found = ctx.backend_names();
    found.sort();
    let mut wanted: Vec<String> = BACKENDS.iter().map(|s| s.to_string()).collect();
    wanted.sort();
    assert_eq!(
        found, wanted,
        "the linked library does not offer the backends this build asked for. Zero here \
         means the linker dropped them: prism no longer names its backends, and build.rs \
         needs +whole-archive back."
    );
}

/// Nothing to say is not an error, and must never be treated as one.
///
/// Measured: `prism_backend_speak(b, "", false)` returns `INVALID_UTF8`. An empty string
/// reaches `host.speech.output` today from `modules/daw-hosts` whenever a plug-in window has
/// no title, and the speech layer demotes the screen-reader path on the first failure — so
/// without this, one untitled window would silence NVDA for the rest of the session.
#[test]
fn empty_text_never_reaches_prism() {
    let _serial = serial();
    let ctx = Context::open().expect("prism did not initialise");
    let Some(backend) = any_working_backend(&ctx) else {
        eprintln!("no backend initialises on this machine; nothing to say to");
        return;
    };
    for nothing in ["", " ", "\t\r\n", "\0"] {
        assert_eq!(
            backend.speak(nothing, false),
            Ok(()),
            "asked to say nothing, and reported a failure instead of doing nothing"
        );
    }
}

/// `is_speaking` is usually unavailable, and that is not a failure.
///
/// Measured: NVDA leaves the `IS_SPEAKING` bit clear and answers `NOT_IMPLEMENTED` unless
/// the running copy exposes a newer RPC interface. A speech layer that called it in its
/// wait loop and demoted on error would drop a perfectly healthy screen reader on the first
/// iteration, which is why the layer counts its own outstanding utterances instead.
#[test]
fn unsupported_is_speaking_is_distinguishable_from_a_real_failure() {
    let _serial = serial();
    let ctx = Context::open().expect("prism did not initialise");
    let Some(backend) = any_working_backend(&ctx) else {
        return;
    };
    match backend.is_speaking() {
        Ok(_) => assert!(
            backend.supports(feature::IS_SPEAKING),
            "answered is_speaking without advertising it"
        ),
        Err(e) => assert!(
            e.is_unsupported(),
            "is_speaking failed for a reason other than not being implemented: {e}"
        ),
    }
}

/// A backend that opens must claim it is supported right now.
///
/// The whole automatic return to the screen reader rests on this: prism refuses a backend
/// whose reader is not running rather than handing back a dead one. Measured on a machine
/// with NVDA up — JAWS, ZoomText, ZDSR, PC-Talker, Boy PC Reader and Sense Reader all came
/// back `BACKEND_NOT_AVAILABLE` (16), NVDA opened with `features=0xb5`. If that ever stopped
/// being true, retrying would adopt a dead backend and the user would hear nothing.
#[test]
fn a_backend_that_opens_says_it_is_available() {
    let _serial = serial();
    let ctx = Context::open().expect("prism did not initialise");
    for name in BACKENDS {
        if let Ok(b) = ctx.open_backend(name) {
            assert!(
                b.supports(feature::IS_SUPPORTED_AT_RUNTIME),
                "{name} opened without claiming to be supported at runtime, so the fact that \
                 it opened is no longer evidence that its screen reader is there"
            );
        }
    }
}

/// A rejected string and a dead screen reader must not look alike.
#[test]
fn caller_faults_are_told_apart_from_backend_faults() {
    let _serial = serial();
    assert!(Error::INVALID_UTF8.is_our_fault());
    assert!(!Error::BACKEND_NOT_AVAILABLE.is_our_fault());
    assert!(Error::NOT_IMPLEMENTED.is_unsupported());
    assert!(!Error::INVALID_UTF8.is_unsupported());
}

/// Opening the library must not cost the user a visible pause.
///
/// This is the regression test for `create_best` creeping back in. Opening OneCore takes from a
/// fifth of a second to several, and `create_best` reaches it whenever no screen reader is
/// running, which would be a freeze during start-up, before any window exists.
#[test]
fn opening_the_library_is_immediate() {
    let _serial = serial();
    let start = std::time::Instant::now();
    let ctx = Context::open().expect("prism did not initialise");
    let _ = ctx.backend_names();
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_millis(500),
        "opening prism took {elapsed:?}; something is initialising a speech engine that \
         should only be initialised when there is something to say"
    );
}

/// Whichever backend this machine can actually initialise, if any.
fn any_working_backend(ctx: &Context) -> Option<prism_sys::Backend> {
    BACKENDS
        .iter()
        .find_map(|name| ctx.open_backend(name).ok())
        .filter(|b| b.supports(feature::SPEAK))
}

/// The braille call must not reject the language this application speaks.
///
/// prism issue #68: `prism_backend_output` returned `INVALID_UTF8` for well-formed UTF-8
/// depending on the byte-length parity of a line containing a multi-byte character. It
/// shipped across four releases and was closed against v0.16.7, so it should be gone from any
/// version since. "Should" is not a thing to build braille on — German umlauts are two-byte
/// characters and the overlays say them constantly, so half the announcements would have
/// failed. The sweep is the reporter's: a multi-byte character at every offset.
///
/// Run silently, against a speech engine rather than a screen reader, because a screen reader
/// speaks at the volume its user chose and this is somebody's working machine.
#[test]
fn the_braille_call_accepts_multibyte_text() {
    let _serial = serial();
    let ctx = Context::open().expect("prism did not initialise");
    let Some(backend) = prism_sys::SYNTHESISERS.iter().find_map(|n| ctx.open_backend(n).ok())
    else {
        eprintln!("no speech engine here; nothing to test against");
        return;
    };
    if !backend.supports(feature::OUTPUT) {
        eprintln!("{} cannot do output; nothing to test", backend.name());
        return;
    }
    if backend.supports(feature::SET_VOLUME) {
        let _ = backend.set_volume(0.0);
    }
    for pad in 0..8 {
        for multibyte in ["≈", "ä", "—"] {
            let text = format!("{}{multibyte}", "x".repeat(pad));
            assert_eq!(
                backend.output(&text, false),
                Ok(()),
                "output rejected {} bytes of valid UTF-8 ({text:?}) — issue #68 is back, and \
                 with it every announcement containing an umlaut",
                text.len()
            );
        }
    }
    let _ = backend.stop();
}
