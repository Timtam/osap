//! What it costs to look for a screen reader that is not there.
//!
//! The speech layer does this on a timer after losing one, so the interval has to be chosen
//! against a measured number rather than a guess. The backends that are absent on this
//! machine are the honest sample: every one of them does the full "are you there" work and
//! answers no, which is exactly the case being timed.
//!
//! A look is what `look` in `crates/host/src/speech/prism.rs` does when nothing opens: each screen
//! reader is opened, and then each is asked whether it runs.
#![cfg(windows)]

use std::time::{Duration, Instant};

use prism_sys::{Context, SCREEN_READERS};

/// Several rounds, each with a library of its own as a new search has, and the cheapest of each
/// number is the one that counts: whatever else the machine is doing makes a round slower and never
/// faster.
#[test]
fn looking_for_an_absent_screen_reader_is_cheap() {
    let (mut library, mut look) = (Duration::MAX, Duration::MAX);
    for round in 1..=3 {
        let start = Instant::now();
        let ctx = Context::open().expect("prism did not initialise");
        let opened = start.elapsed();
        library = library.min(opened);

        let start = Instant::now();
        let mut each = Vec::new();
        for name in SCREEN_READERS {
            let one = Instant::now();
            let found = ctx.open_backend(name).is_ok();
            each.push(format!("{name} {:.2?}{}", one.elapsed(), if found { " OPEN" } else { "" }));
        }
        let opening = start.elapsed();
        for name in SCREEN_READERS {
            ctx.is_available(name);
        }
        let took = start.elapsed();
        look = look.min(took);
        println!(
            "  round {round}: the library {opened:.2?}, the look {took:.2?}, of which opening \
             {opening:.2?} ({})",
            each.join(", ")
        );
    }

    // The number the retry interval is chosen against. Generous, because this is a shared machine
    // and not a benchmark — it is here to catch a backend that starts doing something expensive,
    // not to police milliseconds.
    assert!(
        library + look < Duration::from_millis(250),
        "opening the library took {library:?} and looking for a screen reader {look:?}, which is \
         too much to do on a timer"
    );
}
