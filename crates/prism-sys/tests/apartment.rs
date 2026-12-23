//! Which COM apartment a thread is in while it owns a prism library, and after.
//!
//! JAWS's interface is created on the calling thread only when that thread is a single-threaded
//! apartment; anywhere else COM puts it on one thread the whole process shares, and one call into
//! a hung JAWS then blocks every other. Prism arranged this itself until 0.18.2; now
//! `src/apartment.rs` does, and nothing but these tests would notice if it stopped.
//!
//! Nothing here opens a speech engine or a screen reader.
#![cfg(windows)]

use prism_sys::{Context, BACKENDS};
use windows_sys::Win32::System::Com::{
    CoGetApartmentType, CoInitializeEx, CoUninitialize, APTTYPE, APTTYPEQUALIFIER, APTTYPE_MAINSTA,
    APTTYPE_MTA, APTTYPE_STA, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
};

/// What COM says about a thread, reduced to what matters here.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Thread {
    /// A single-threaded apartment of its own.
    Single,
    /// Entered the multithreaded apartment itself.
    Multi,
    /// In no apartment, but counted as part of the multithreaded one because somebody in the
    /// process keeps that alive.
    MultiByDefault,
    /// In no apartment, and COM calls on it would fail.
    None,
}

fn this_thread() -> Thread {
    let (mut kind, mut qualifier): (APTTYPE, APTTYPEQUALIFIER) = (0, 0);
    // SAFETY: two outputs that outlive the call.
    let hr = unsafe { CoGetApartmentType(&mut kind, &mut qualifier) };
    // APTTYPEQUALIFIER_IMPLICIT_MTA is 1, and the only qualifier that matters here.
    match (hr >= 0, kind, qualifier) {
        (false, ..) => Thread::None,
        (true, APTTYPE_STA | APTTYPE_MAINSTA, _) => Thread::Single,
        (true, APTTYPE_MTA, 1) => Thread::MultiByDefault,
        (true, APTTYPE_MTA, _) => Thread::Multi,
        other => panic!("an apartment nobody expected: {other:?}"),
    }
}

/// Runs `f` on a thread nobody has touched.
fn on_a_fresh_thread(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(f).join().expect("the thread died");
}

/// A thread nobody prepared, which is what every thread of ours that opens prism is.
#[test]
fn a_library_makes_its_thread_single_threaded_and_leaves_it_as_it_was() {
    on_a_fresh_thread(|| {
        let ctx = Context::open().expect("prism did not initialise");
        assert_eq!(this_thread(), Thread::Single, "a JAWS opened here would live on a shared thread");
        drop(ctx);
        // Not `None`: COM itself must go on running under what OneCore has cached.
        assert_eq!(this_thread(), Thread::MultiByDefault, "the apartment was not left, or COM shut down");
    });
}

/// Two libraries on one thread: the first to close must not take the apartment from the second.
#[test]
fn the_last_library_on_a_thread_leaves_the_apartment() {
    on_a_fresh_thread(|| {
        let first = Context::open().expect("first");
        let second = Context::open().expect("second");
        drop(first);
        assert_eq!(this_thread(), Thread::Single);
        drop(second);
        assert_eq!(this_thread(), Thread::MultiByDefault);
    });
}

/// A thread that is one already keeps it when the library closes.
#[test]
fn a_thread_that_was_single_threaded_before_stays_so() {
    on_a_fresh_thread(|| {
        // SAFETY: paired below, on this thread.
        assert!(unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) } >= 0);
        let ctx = Context::open().expect("prism did not initialise");
        assert_eq!(this_thread(), Thread::Single);
        drop(ctx);
        assert_eq!(this_thread(), Thread::Single, "closing the library took somebody else's apartment");
        // SAFETY: pairs the call above.
        unsafe { CoUninitialize() };
        assert_eq!(this_thread(), Thread::MultiByDefault);
    });
}

/// A thread somebody put into the multithreaded apartment cannot be changed: prism opens there
/// all the same, and leaves alone what it did not enter.
#[test]
fn a_multithreaded_thread_is_left_alone() {
    on_a_fresh_thread(|| {
        // SAFETY: paired below, on this thread.
        assert!(unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) } >= 0);
        let ctx = Context::open().expect("prism refused a multithreaded thread");
        assert_eq!(ctx.backend_names().len(), BACKENDS.len());
        assert_eq!(this_thread(), Thread::Multi);
        drop(ctx);
        assert_eq!(this_thread(), Thread::Multi, "an apartment prism never entered was left");
        // SAFETY: pairs the call above.
        unsafe { CoUninitialize() };
        assert_eq!(this_thread(), Thread::MultiByDefault);
    });
}

/// A thread that has never seen prism can use COM once a library has been opened anywhere: the
/// sign that the process holds the multithreaded apartment open, here with no library left.
#[test]
fn com_goes_on_running_after_the_last_library() {
    on_a_fresh_thread(|| drop(Context::open().expect("prism did not initialise")));
    on_a_fresh_thread(|| assert_eq!(this_thread(), Thread::MultiByDefault));
}
