//! What each application last said about which of its own windows is in front.
//!
//! Its own file for the reason `keys.rs` has one: this is bookkeeping rather than
//! accessibility, so it compiles — and runs its tests — on a platform that has no
//! accessibility API at all. `backend/mod.rs` borrows it by `#[path]` under `cfg(test)`, and
//! that is the only compiler this project can run at home. Every rule below was got wrong at
//! least once under review, and a rule that can be executed is worth more than one that can
//! only be read.
//!
//! **Why the memory exists.** Every reading in `ax.rs` is a synchronous call into another
//! application. One that is mid-repaint does not answer, so it is quarantined for five
//! seconds and not asked again. On its own that turns a two-second stall into an instant
//! "there is no active window" — which is what an overlay gates its own activation on, so
//! the overlay switches itself off and on again every time a plug-in is briefly busy. The
//! application is still in front; it is simply not talking. This is what gets served meanwhile.
//!
//! **Why it is dangerous.** What a caller reads out of the answer is a rectangle, and an
//! overlay places its synthetic clicks inside that rectangle for somebody who cannot see
//! where they land. So a remembered answer is served only while it can still be true: for
//! the window the application itself last named, and not past [`STALE_LIMIT`].
//!
//! **And while the host holds a mouse button down in the application** ([`Presses`],
//! [`front_question`]) it is served without asking at all. The application is then in its own
//! tracking loop, following the press, and answers accessibility late: the developer's Mac test
//! (2026-11-11) had Logic answer the frontmost-window question after 961 and 985 ms while VPS
//! Avenger's amount gesture held its left button, stalling the event loop for 966 and 1,012 ms,
//! and Page Up presses waited up to 946 ms for it — slow successes under the messaging timeout,
//! which the quarantine never sees. What it is busy with is the host's own press, which moves no
//! window of its own accord, so what it last described is served for as long as the press is held,
//! under the same ceiling; with nothing to serve it is asked as before.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::backend::{MouseButton, WinInfo};

/// How old a remembered window may be before it stops being served.
///
/// A guess, and said to be one. The quarantine re-arms itself every few seconds against an
/// application that has stopped answering for good, so without a ceiling here a plug-in that
/// wedged once would have its last geometry served for the rest of the session — and the
/// project's own rule is that a wrong answer is worse than "I do not know" for somebody who
/// cannot check it against the screen.
///
/// Thirty seconds because the two failures it sits between are asymmetric. Below it are the
/// ordinary ones this memory is for: a plug-in repainting, a menu closing, a dialog coming
/// up — none of which last seconds, and none of which move the window. Above it is an
/// application that has been unable to describe its own window for half a minute, which is
/// not a state a user is working in; going quiet is then the honest answer and the one that
/// tells them something is wrong. Nobody has measured where the line really falls, and the
/// log says how old every served answer was, which is what would move it.
pub(crate) const STALE_LIMIT: Duration = Duration::from_secs(30);

/// The size at which the map is first pruned of applications that have exited.
const FIRST_PRUNE: usize = 32;

/// What was learned the last time an application answered the frontmost-window question.
#[derive(Clone)]
pub(crate) struct LastFront {
    /// The interned handle of the window it named.
    pub handle: isize,
    /// The full snapshot, where somebody took one. `active_window` cannot rebuild this from
    /// the handle without asking the application a dozen further questions, which is
    /// precisely the cost being avoided.
    pub info: Option<WinInfo>,
    /// When the SNAPSHOT was taken — not when the handle was last confirmed.
    ///
    /// The distinction is the whole of one review finding. A caller that wants identity only
    /// refreshes the handle without taking a new snapshot, and stamping the time there would
    /// have made the age reported in the log the age of the last question rather than the
    /// age of the geometry being served. Since that question is asked on every tick, the
    /// reported age would have been near zero for arbitrarily old coordinates.
    pub at: Instant,
}

/// What the memory has to say about an application that has stopped answering.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Recall {
    /// Nothing is remembered, or nothing with a snapshot in it. A plug-in that was wedged the
    /// first time it was ever asked has told us nothing, and inventing a window is worse than
    /// admitting there is none.
    Nothing,
    /// The application named a window, then stopped describing it — and it is not the window
    /// remembered. Not an old answer but a wrong one: a plug-in opening a dialog names it
    /// immediately, and the dialog is the likeliest thing to stall while it comes up. Serving
    /// the main window's rectangle would put an overlay's clicks underneath it.
    Mismatch { remembered: isize },
    /// Remembered, and too old to stand behind. See [`STALE_LIMIT`].
    TooOld { age: Duration },
    /// Serve this. `age` is for the log, so a session can be explained afterwards.
    Serve { info: WinInfo, age: Duration },
}

/// The per-application memory. One per thread, held by `ax.rs`.
pub(crate) struct Memory {
    entries: HashMap<i32, LastFront>,
    /// The size at which the next prune happens. A watermark rather than a constant, exactly
    /// as `handles::sweep` uses one and for the same reason: with a bare threshold, a session
    /// that reaches it with every application still alive stays above it for ever, and every
    /// subsequent write pays a full rebuild plus a syscall per process.
    next_prune: usize,
}

impl Default for Memory {
    fn default() -> Self {
        Memory { entries: HashMap::new(), next_prune: FIRST_PRUNE }
    }
}

impl Memory {
    /// Records what an application answered.
    ///
    /// `alive` decides which processes are still running; it is passed in rather than called
    /// directly because the test build has no `libc::kill` to call.
    pub(crate) fn remember(
        &mut self,
        pid: i32,
        handle: isize,
        info: Option<WinInfo>,
        now: Instant,
        alive: impl Fn(i32) -> bool,
    ) {
        if pid <= 0 || handle == 0 {
            return;
        }
        let (info, at) = match (info, self.entries.get(&pid)) {
            // An identity-only refresh of the SAME window carries the snapshot over, and its
            // timestamp with it. A caller that only wanted the handle does not erase a
            // snapshot somebody else took — and does not make it look newer than it is.
            (None, Some(prev)) if prev.handle == handle => (prev.info.clone(), prev.at),
            // A DIFFERENT window: the previous snapshot describes something else, and
            // dropping it here is what stops `recall` answering the new window with the old
            // one's rectangle for the rest of the quarantine.
            (info, _) => (info, now),
        };
        if self.entries.len() >= self.next_prune {
            self.prune(&alive);
        }
        self.entries.insert(pid, LastFront { handle, info, at });
    }

    fn prune(&mut self, alive: &impl Fn(i32) -> bool) {
        self.entries.retain(|&pid, _| alive(pid));
        self.next_prune = FIRST_PRUNE.max(self.entries.len() * 2);
    }

    /// What can be served for this application, and why not, when it cannot.
    ///
    /// `named` is the window the application managed to name before it went quiet, where the
    /// caller got that far. `None` means it was never asked — it was already in the
    /// quarantine — so there is no identity to check against and the memory is the best that
    /// exists.
    pub(crate) fn recall(&self, pid: i32, named: Option<isize>, now: Instant) -> Recall {
        let Some(last) = self.entries.get(&pid) else {
            return Recall::Nothing;
        };
        if let Some(named) = named {
            if last.handle != named {
                return Recall::Mismatch { remembered: last.handle };
            }
        }
        let Some(info) = last.info.clone() else {
            return Recall::Nothing;
        };
        let age = now.saturating_duration_since(last.at);
        if age > STALE_LIMIT {
            return Recall::TooOld { age };
        }
        Recall::Serve { info, age }
    }

    /// Forgets an application's window, because it has told us it no longer has one, or
    /// because what is remembered has just been ruled out.
    pub(crate) fn forget(&mut self, pid: i32) {
        self.entries.remove(&pid);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

/// The mouse buttons the host holds down, each with the application its press went to.
///
/// One word per button: the press's number above the application's pid, 0 for a button the host
/// does not hold. Atomics, because a double-click's release is made on the host's `input-gesture`
/// thread, while every question is asked on the main thread.
pub(crate) struct Presses {
    held: [AtomicU64; 3],
    /// The number the next press gets: from 1, so that 0 is a button not held.
    next: AtomicU32,
    /// The application a read of where the keyboard is went without its window in, while the host
    /// held a press there ([`Presses::focus_skipped`]); 0 for none.
    focus_after: AtomicI32,
}

/// The buttons in the order of [`Presses`]'s words.
const BUTTONS: [MouseButton; 3] = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];

const fn word_of(button: MouseButton) -> usize {
    match button {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
        MouseButton::Middle => 2,
    }
}

impl Presses {
    pub(crate) const fn new() -> Self {
        Presses {
            held: [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)],
            next: AtomicU32::new(1),
            focus_after: AtomicI32::new(0),
        }
    }

    /// The host pressed `button` down in application `pid` (`host.input.mouseDown`). A pid of 0 or
    /// less is no application's: the button then counts as not held.
    pub(crate) fn pressed(&self, button: MouseButton, pid: i32) {
        let word = if pid > 0 {
            // Wraps after four billion presses; 0 is skipped, as it is no press.
            let number = self.next.fetch_add(1, Ordering::Relaxed).max(1);
            (u64::from(number) << 32) | u64::from(pid as u32)
        } else {
            0
        };
        self.held[word_of(button)].store(word, Ordering::Relaxed);
    }

    /// The host let go of `button`: its release, or a click, a drag or a double-click of the same
    /// button, whose own release lets go of it.
    pub(crate) fn released(&self, button: MouseButton) {
        self.held[word_of(button)].store(0, Ordering::Relaxed);
    }

    /// The number of the press the host holds down in application `pid`: a button it pressed there,
    /// has not let go of since, and that is down by the system's account (`down`), so that a button
    /// the user's own hand let go of meanwhile is not held. `None` when it holds none there.
    pub(crate) fn holding(&self, pid: i32, down: impl Fn(MouseButton) -> bool) -> Option<u32> {
        if pid <= 0 {
            return None;
        }
        BUTTONS.iter().find_map(|&button| {
            let word = self.held[word_of(button)].load(Ordering::Relaxed);
            (word != 0 && word as u32 == pid as u32 && down(button)).then_some((word >> 32) as u32)
        })
    }

    /// A read of where the keyboard is in application `pid` went without its window, which was not
    /// asked for while the host held a press there (`ax::window_focus_chain`): one focus round is
    /// wanted once the host holds none there any more ([`Presses::focus_due`]), so that the chain
    /// read short meanwhile is read again, as the quarantine's end brings one. The latest replaces
    /// any before it: the latest read was of the application in front.
    pub(crate) fn focus_skipped(&self, pid: i32) {
        if pid > 0 {
            self.focus_after.store(pid, Ordering::Relaxed);
        }
    }

    /// Whether the focus round [`Presses::focus_skipped`] wanted is due now: once, as soon as the host
    /// holds no press in that application (`down` as [`Presses::holding`] takes it), let go of by the
    /// host or by the user's hand. One relaxed load while none is wanted.
    pub(crate) fn focus_due(&self, down: impl Fn(MouseButton) -> bool) -> bool {
        let pid = self.focus_after.load(Ordering::Relaxed);
        if pid == 0 || self.holding(pid, down).is_some() {
            return false;
        }
        self.focus_after.compare_exchange(pid, 0, Ordering::Relaxed, Ordering::Relaxed).is_ok()
    }
}

/// What a frontmost-window question was answered with ([`front_question`]).
#[derive(Debug, PartialEq)]
pub(crate) enum Answer<T> {
    /// From memory, without asking the application: the host holds press `press` down in it.
    /// `age` is the snapshot's, for the log.
    Held { info: WinInfo, age: Duration, press: u32 },
    /// Put to the application; what `ask` answered.
    Asked(T),
}

/// One frontmost-window question of application `pid`. Not put to it while the host holds a mouse
/// button down in it (`held`, the press's number, [`Presses::holding`]) and the memory serves its
/// window — the window it last described, under [`STALE_LIMIT`] — which is the answer then, and
/// `ask` is not called. Put to it with `ask` otherwise: no press held there, or nothing the memory
/// stands behind (nothing remembered, no snapshot, or one past the ceiling), when a slow answer is
/// better than none. The memory is only read here, and its borrow ends before `ask` runs, so `ask`
/// may write to it.
pub(crate) fn front_question<T>(
    memory: &RefCell<Memory>,
    pid: i32,
    held: Option<u32>,
    now: Instant,
    ask: impl FnOnce() -> T,
) -> Answer<T> {
    if let Some(press) = held {
        let recalled = memory.borrow().recall(pid, None, now);
        if let Recall::Serve { info, age } = recalled {
            return Answer::Held { info, age, press };
        }
    }
    Answer::Asked(ask())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(hwnd: isize, x: i32) -> WinInfo {
        WinInfo {
            hwnd,
            title: "Kontakt".into(),
            class: "AXWindow//".into(),
            pid: 7,
            exe: "Kontakt".into(),
            bundle_id: "com.native-instruments.Kontakt8".into(),
            x,
            y: 0,
            w: 800,
            h: 600,
            client_x: x,
            client_y: 0,
            client_w: 800,
            client_h: 600,
        }
    }

    fn alive_always(_: i32) -> bool {
        true
    }

    fn rect_of(r: &Recall) -> i32 {
        match r {
            Recall::Serve { info, .. } => info.x,
            other => panic!("expected a served window, got {other:?}"),
        }
    }

    /// The ordinary case the memory exists for: the application answered once, then stopped.
    #[test]
    fn serves_the_window_it_last_reported() {
        let t = Instant::now();
        let mut m = Memory::default();
        m.remember(7, 100, Some(win(100, 10)), t, alive_always);
        assert_eq!(rect_of(&m.recall(7, None, t + Duration::from_secs(1))), 10);
    }

    /// An identity-only write keeps the snapshot AND its age. Getting this wrong made the log
    /// report the age of the last question instead of the age of the geometry.
    #[test]
    fn an_identity_refresh_does_not_make_the_snapshot_look_newer() {
        let t = Instant::now();
        let mut m = Memory::default();
        m.remember(7, 100, Some(win(100, 10)), t, alive_always);
        // Ten seconds later somebody asks only for the handle. Same window.
        m.remember(7, 100, None, t + Duration::from_secs(10), alive_always);
        match m.recall(7, None, t + Duration::from_secs(10)) {
            Recall::Serve { age, info } => {
                assert_eq!(info.x, 10, "the snapshot survives an identity-only write");
                assert_eq!(age, Duration::from_secs(10), "and keeps its true age");
            }
            other => panic!("expected the remembered window, got {other:?}"),
        }
    }

    /// A different window means the old snapshot describes something else. It must not be
    /// carried forward — this is the plug-in-opens-a-dialog case.
    #[test]
    fn a_different_window_drops_the_snapshot() {
        let t = Instant::now();
        let mut m = Memory::default();
        m.remember(7, 100, Some(win(100, 10)), t, alive_always);
        m.remember(7, 200, None, t + Duration::from_secs(1), alive_always);
        assert_eq!(
            m.recall(7, None, t + Duration::from_secs(1)),
            Recall::Nothing,
            "the dialog has no snapshot of its own, and the main window's will not do"
        );
    }

    /// The caller knows which window was named. A mismatch is reported as one rather than
    /// silently served.
    #[test]
    fn a_named_window_that_is_not_the_one_remembered_is_a_mismatch() {
        let t = Instant::now();
        let mut m = Memory::default();
        m.remember(7, 100, Some(win(100, 10)), t, alive_always);
        assert_eq!(
            m.recall(7, Some(200), t),
            Recall::Mismatch { remembered: 100 },
            "it named 200; what is remembered is 100"
        );
        assert!(matches!(m.recall(7, Some(100), t), Recall::Serve { .. }), "the same window is fine");
    }

    /// Past the ceiling nothing is served, however often the quarantine re-arms.
    #[test]
    fn a_window_older_than_the_ceiling_is_not_served() {
        let t = Instant::now();
        let mut m = Memory::default();
        m.remember(7, 100, Some(win(100, 10)), t, alive_always);
        assert!(matches!(m.recall(7, None, t + STALE_LIMIT), Recall::Serve { .. }), "at the limit");
        match m.recall(7, None, t + STALE_LIMIT + Duration::from_millis(1)) {
            Recall::TooOld { age } => assert!(age > STALE_LIMIT),
            other => panic!("expected TooOld, got {other:?}"),
        }
    }

    #[test]
    fn forgetting_leaves_nothing_to_serve() {
        let t = Instant::now();
        let mut m = Memory::default();
        m.remember(7, 100, Some(win(100, 10)), t, alive_always);
        m.forget(7);
        assert_eq!(m.recall(7, None, t), Recall::Nothing);
    }

    #[test]
    fn nothing_is_remembered_for_an_application_never_seen() {
        assert_eq!(Memory::default().recall(99, None, Instant::now()), Recall::Nothing);
    }

    /// A write with nothing usable in it is not a write.
    #[test]
    fn a_zero_handle_is_not_remembered() {
        let t = Instant::now();
        let mut m = Memory::default();
        m.remember(7, 0, Some(win(0, 10)), t, alive_always);
        m.remember(0, 100, Some(win(100, 10)), t, alive_always);
        assert_eq!(m.len(), 0);
    }

    /// The watermark. With a bare threshold, a session holding 32 live applications would
    /// rebuild the map and call the liveness predicate 32 times on every single write — and
    /// the write happens on every pump tick.
    #[test]
    fn a_prune_that_frees_nothing_does_not_run_again_immediately() {
        let t = Instant::now();
        let mut m = Memory::default();
        let calls = std::cell::Cell::new(0usize);
        let alive = |_: i32| {
            calls.set(calls.get() + 1);
            true
        };
        for pid in 1..=40 {
            m.remember(pid, 1000 + pid as isize, Some(win(1000 + pid as isize, 0)), t, &alive);
        }
        let after_fill = calls.get();
        assert!(after_fill > 0, "the prune ran at least once while filling");
        for pid in 1..=40 {
            m.remember(pid, 1000 + pid as isize, None, t, &alive);
        }
        assert_eq!(calls.get(), after_fill, "and not again while nothing can be reclaimed");
        assert_eq!(m.len(), 40, "nothing was dropped: every process is alive");
    }

    /// And when processes do exit, the map really does shrink.
    #[test]
    fn a_prune_drops_the_applications_that_have_gone() {
        let t = Instant::now();
        let mut m = Memory::default();
        for pid in 1..=40 {
            m.remember(pid, 1000 + pid as isize, Some(win(1000 + pid as isize, 0)), t, alive_always);
        }
        // Only pid 40 is still running when the next prune comes round.
        for pid in 41..=90 {
            m.remember(pid, 1000 + pid as isize, Some(win(1000 + pid as isize, 0)), t, |p| p >= 40);
        }
        assert!(m.len() < 90, "the dead ones were dropped");
        assert_eq!(m.recall(1, None, t), Recall::Nothing, "pid 1 is gone");
        assert!(matches!(m.recall(40, None, t), Recall::Serve { .. }), "pid 40 is not");
    }

    fn all_down(_: MouseButton) -> bool {
        true
    }

    /// A press is held in the application it went to, until the host lets go of that button or the
    /// system says it is up; each press has a number of its own, and no application's press is
    /// none.
    #[test]
    fn a_press_is_held_in_its_application_until_it_is_let_go() {
        let p = Presses::new();
        assert_eq!(p.holding(7, all_down), None, "nothing pressed yet");
        p.pressed(MouseButton::Left, 7);
        let first = p.holding(7, all_down).expect("held in 7");
        assert_eq!(p.holding(8, all_down), None, "not in another application");
        assert_eq!(p.holding(7, |_| false), None, "the system says the button is up: the user's hand let go");
        assert_eq!(p.holding(7, |b| b == MouseButton::Right), None, "another button down is not this press");
        p.released(MouseButton::Right);
        assert_eq!(p.holding(7, all_down), Some(first), "letting go of another button keeps it");
        p.released(MouseButton::Left);
        assert_eq!(p.holding(7, all_down), None, "let go of");
        p.pressed(MouseButton::Right, 7);
        let second = p.holding(7, all_down).expect("held again");
        assert_ne!(second, first, "a new press, a new number");
        assert_ne!(second, 0);
        p.pressed(MouseButton::Right, 0);
        assert_eq!(p.holding(7, all_down), None, "a press in no application holds nothing");
        assert_eq!(p.holding(0, all_down), None);
        assert_eq!(p.holding(-1, all_down), None);
    }

    /// A read of where the keyboard is that went without its window during a press wants one focus
    /// round, due once the host holds no press in that application (let go of by the host, or by the
    /// user's hand) and only once; none is due while the press is held, nor without such a read.
    #[test]
    fn a_focus_read_short_of_its_window_during_a_press_is_read_again_once_it_is_let_go() {
        let p = Presses::new();
        assert!(!p.focus_due(all_down), "nothing wanted");
        p.pressed(MouseButton::Left, 7);
        p.focus_skipped(7);
        assert!(!p.focus_due(all_down), "the press still held");
        assert!(!p.focus_due(all_down), "and still");
        p.released(MouseButton::Left);
        assert!(p.focus_due(all_down), "let go of by the host: due");
        assert!(!p.focus_due(all_down), "once");
        // The user's hand lets go: the system says the button is up.
        p.pressed(MouseButton::Right, 7);
        p.focus_skipped(7);
        assert!(!p.focus_due(all_down));
        assert!(p.focus_due(|_| false), "the button up by the system's account: due");
        assert!(!p.focus_due(|_| false));
        p.released(MouseButton::Right);
        // A press in another application holds nothing of 7's; no application's pid wants nothing.
        p.pressed(MouseButton::Left, 8);
        p.focus_skipped(7);
        assert!(p.focus_due(all_down), "no press held in 7");
        p.focus_skipped(0);
        p.focus_skipped(-1);
        assert!(!p.focus_due(all_down));
        // The latest read replaces the one before it.
        p.focus_skipped(7);
        p.focus_skipped(8);
        assert!(!p.focus_due(all_down), "8's press is held");
        p.released(MouseButton::Left);
        assert!(p.focus_due(all_down));
    }

    /// While the host holds a press in the application, its window comes out of memory and the
    /// application is not asked; without a press, or with nothing the memory stands behind, it is
    /// asked as before.
    #[test]
    fn while_the_host_holds_a_press_in_an_application_its_window_comes_from_memory() {
        let t = Instant::now();
        let m = RefCell::new(Memory::default());
        m.borrow_mut().remember(7, 100, Some(win(100, 10)), t, alive_always);
        let asked = std::cell::Cell::new(0u32);
        let ask = || {
            asked.set(asked.get() + 1);
            "asked"
        };
        let at = t + Duration::from_millis(400);
        match front_question(&m, 7, Some(3), at, ask) {
            Answer::Held { info, age, press } => {
                assert_eq!((info.x, age, press), (10, Duration::from_millis(400), 3));
            }
            other => panic!("expected the remembered window, got {other:?}"),
        }
        assert_eq!(asked.get(), 0, "the application was not asked");
        assert_eq!(front_question(&m, 7, None, at, ask), Answer::Asked("asked"), "no press held: asked");
        assert_eq!(front_question(&m, 8, Some(3), at, ask), Answer::Asked("asked"), "nothing remembered of 8: asked");
        assert_eq!(
            front_question(&m, 7, Some(3), t + STALE_LIMIT + Duration::from_millis(1), ask),
            Answer::Asked("asked"),
            "past the ceiling: asked, and the memory left as it was"
        );
        assert!(matches!(m.borrow().recall(7, None, at), Recall::Serve { .. }), "only read");
        // An identity-only memory has no window to serve.
        m.borrow_mut().remember(9, 300, None, t, alive_always);
        assert_eq!(front_question(&m, 9, Some(4), at, ask), Answer::Asked("asked"), "no snapshot: asked");
        assert_eq!(asked.get(), 4);
        // `ask` may write to the memory: the read's borrow is over by then.
        let wrote = front_question(&m, 9, None, at, || m.borrow_mut().remember(9, 300, Some(win(300, 30)), at, alive_always));
        assert_eq!(wrote, Answer::Asked(()));
        assert!(matches!(front_question(&m, 9, Some(5), at, || ()), Answer::Held { press: 5, .. }));
    }

    /// The amount gesture of the developer's Mac test (2026-11-11), against a fake accessibility
    /// API: the application answers the frontmost-window question after 900 ms while a button is
    /// down in it, as Logic did in its tracking loop, and in 3 ms otherwise. The event loop asks at
    /// every tick of 16 ms and at every Page Up the module handles; the host presses the knob, Page
    /// Up is held for a second, and the host lets go. No iteration takes more than 50 ms while the
    /// press is held, the application is not asked meanwhile, and it is asked again once the
    /// button is up. A press made with nothing remembered pays the slow answer once, and is served
    /// after it.
    #[test]
    fn the_amount_gesture_stalls_no_iteration_against_an_application_that_answers_after_900_ms() {
        const LOGIC: i32 = 31;
        let start = Instant::now();
        let clock = std::cell::Cell::new(start);
        let button_down = std::cell::Cell::new(false);
        let asked = std::cell::Cell::new(0u32);
        let memory = RefCell::new(Memory::default());
        let presses = Presses::new();
        // One question as `ax::active_window` puts it: from memory while a press is held, and
        // otherwise asked of the fake, which moves the clock on and is remembered. What it took.
        let question = || {
            let before = clock.get();
            let held = presses.holding(LOGIC, |_| button_down.get());
            let answer = front_question(&memory, LOGIC, held, clock.get(), || {
                asked.set(asked.get() + 1);
                let took = if button_down.get() { 900 } else { 3 };
                clock.set(clock.get() + Duration::from_millis(took));
                win(100, 10)
            });
            if let Answer::Asked(info) = answer {
                memory.borrow_mut().remember(LOGIC, 100, Some(info), clock.get(), alive_always);
            }
            clock.get() - before
        };
        let tick = || clock.set(clock.get() + Duration::from_millis(16));
        for _ in 0..5 {
            assert_eq!(question(), Duration::from_millis(3), "before the press: asked, quickly");
            tick();
        }
        // The press: the host's mouseDown on the knob, and the button down in the session.
        presses.pressed(MouseButton::Left, LOGIC);
        button_down.set(true);
        let before_hold = asked.get();
        let mut worst = Duration::ZERO;
        for i in 0..62 {
            worst = worst.max(question());
            if i % 3 == 0 {
                // A Page Up handled in that iteration asks too, as the second stall's did.
                worst = worst.max(question());
            }
            tick();
        }
        assert!(worst <= Duration::from_millis(50), "an iteration took {worst:?} while the press was held");
        assert_eq!(asked.get(), before_hold, "the application was asked while the host held its button");
        // The host lets go (`host.input.mouseUp`).
        presses.released(MouseButton::Left);
        button_down.set(false);
        assert_eq!(question(), Duration::from_millis(3), "asked again once the button is up");
        assert_eq!(asked.get(), before_hold + 1);

        // A press with nothing remembered of the application: the slow answer once, then served.
        memory.borrow_mut().forget(LOGIC);
        presses.pressed(MouseButton::Left, LOGIC);
        button_down.set(true);
        assert_eq!(question(), Duration::from_millis(900), "nothing to serve: asked, slowly");
        tick();
        for _ in 0..30 {
            assert_eq!(question(), Duration::ZERO, "then served");
            tick();
        }
        assert_eq!(asked.get(), before_hold + 2);
    }
}
