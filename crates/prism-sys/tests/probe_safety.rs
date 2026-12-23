//! Asking "are you there" must be safe to ask twice.
//!
//! It was not. `Context::is_available` creates a backend, reads its features and frees it,
//! which prism documents as legal without `initialize`. But OneCore's `get_features` calls
//! WinRT's `ApiInformation::IsTypePresent`, and what C++/WinRT caches for that call did not
//! survive COM shutting down when the library closed. The first question was harmless and the
//! second killed the process with STATUS_ACCESS_VIOLATION.
//!
//! Until prism 0.18.2 `is_available` therefore answered for OneCore without asking it, and this
//! test passed because of that. It asks now. What keeps it alive is the process-wide hold on
//! COM in `src/apartment.rs`, beside the one prism has while a backend exists.
//!
//! Found by measuring what a "what can speak" query would cost, which is the good luck in it:
//! an API that is safe once and fatal twice would have shipped and then crashed somebody's
//! session, on the machine of a person who cannot see the crash.
//!
//! Each test ends the whole process if it fails, so they share one lock: the last one named in
//! the output is then the one that did it.
#![cfg(windows)]

use prism_sys::{Context, BACKENDS};

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Asks everything once, and OneCore twice more: it is the one that crashed.
fn ask_everything(ctx: &Context) {
    for name in BACKENDS {
        let _ = ctx.is_available(name);
    }
    for _ in 0..2 {
        // The answer too, not only that there is one: a OneCore that was not really asked would
        // pass everything else in this file. Every Windows we run on has it.
        assert!(ctx.is_available("OneCore"), "OneCore says it is not there");
    }
}

#[test]
fn every_backend_can_be_asked_from_a_second_context_on_a_fresh_thread() {
    let _serial = serial();
    for round in 1..=3 {
        std::thread::spawn(move || {
            let ctx = Context::open().expect("context");
            ask_everything(&ctx);
        })
        .join()
        .unwrap_or_else(|_| panic!("round {round} died: a backend cannot survive being asked twice"));
    }
}

/// The same thread, one context after another: the apartment is entered and left each time.
#[test]
fn every_backend_can_be_asked_from_a_third_context_on_one_thread() {
    let _serial = serial();
    std::thread::spawn(|| {
        for _ in 1..=3 {
            let ctx = Context::open().expect("context");
            ask_everything(&ctx);
        }
    })
    .join()
    .expect("a later context on the same thread died");
}

/// The application's shape: one library that stays, and others that come and go beside it, as
/// the search for a screen reader does. Two of them ask, one after the other.
#[test]
fn asking_beside_a_library_that_stays_is_safe() {
    let _serial = serial();
    std::thread::spawn(|| {
        let stays = Context::open().expect("the one that stays");
        ask_everything(&stays);
        for _ in 1..=2 {
            std::thread::spawn(|| ask_everything(&Context::open().expect("the one that goes")))
                .join()
                .expect("the one that goes died");
            ask_everything(&stays);
        }
    })
    .join()
    .expect("the one that stays died");
}
