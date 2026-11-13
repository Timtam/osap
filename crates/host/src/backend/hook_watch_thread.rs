//! The keyboard hook's watch on Windows: one thread named `keyboard-watch`, started with the
//! event loop whether or not a hook is ever installed. Its message-only window hears four things
//! and, once the hook is installed, asks the hook's thread to install it again when one of them
//! says it is needed; the session and power notifications among them, and the display
//! broadcasts a second, hidden top-level window hears, are also the host's system events (the
//! last section below). Two more things are only told to the log: this process's menus, and keys
//! that reached the hook late. The decisions are in [`super::hook_watch`]; this file is the
//! plumbing around them.
//!
//! - **Raw Input from the keyboard** (usage page 1, usage 6, `RIDEV_INPUTSINK`, so it arrives
//!   whichever window is in front). Posted to this window, never waited for, so no timeout can
//!   take it away — the witness the hook's own silence cannot be. Only the physical key-downs
//!   are compared with the hook's calls ([`note_hook_call`]), and of those only the ones raw
//!   input does not report as pressed while this process had the foreground, which Windows does
//!   not call the hook for (`hook_watch::counts`).
//! - **Session changes** (`WTSRegisterSessionNotification`): unlocked, connected to the console
//!   or to a remote client again.
//! - **Suspend and resume** (`RegisterSuspendResumeNotification` with a callback: a
//!   message-only window "does not receive broadcast messages", which is how `WM_POWERBROADCAST`
//!   reaches ordinary windows, and the callback needs no window at all).
//! - **The window in front** (`SetWinEventHook`, `EVENT_SYSTEM_FOREGROUND` and
//!   `EVENT_OBJECT_FOCUS`, out of context, so delivered here). Not for the hook's survival: for
//!   what it recorded as held, and for where it is. When a window the hook is not called for comes
//!   to the front — one above this process's integrity level, or one of this process's own
//!   ([`front_came`]) — and at every session change and suspend above, a key it saw go down can go
//!   up unseen, and the backend forgets what it recorded from key-downs alone
//!   ([`super::windows::forget_keys_held_out_of_sight`]). While one of this process's own windows
//!   is in front the hook's thread is asked to take the hook out of the chain, and while a window
//!   of another program is, to install it again, first in the chain ([`converge`],
//!   `hook_watch::Place` for why). Decided by the window in front now, not by the window an event
//!   names, at every foreground and focus event, at every answer of the hook's thread, at a key raw
//!   input reports from the other side, and at a resume or an unlock. Here rather than on the
//!   pump, whose events can wait behind a long OCR call: a record forgotten late could be one the
//!   user has made since, and a hook taken out late cuts the hooks behind it off from every key
//!   typed into the module manager meanwhile.
//! - **This process's menus** (`SetWinEventHook`, `EVENT_SYSTEM_MENUPOPUPSTART` to
//!   `EVENT_SYSTEM_MENUPOPUPEND`, out of context, for this process only), from the start, hook or
//!   not: the `[gui]` lines for the tray menu and any other menu of ours opening and closing, with
//!   the pump iterations that ran inside it (`crate::modal_spans`). Here because the tray's menu
//!   is opened by wxWidgets itself, inside its own loop, where nothing of ours is told. A menu
//!   whose end the system does not report is closed once none of its popups is shown, at the next
//!   popup and, once the hook's part is armed, at the next foreground event ([`settle_menus`]).
//! - **Keys that reached the hook late**: the hook keeps a key-down that reached it 250 ms or
//!   more after it was pressed and posts one message for the first since the last message
//!   ([`note_late_key`]); the line is written here, at most one a minute, with a timer on this
//!   window for the ones kept meanwhile ([`say_late_keys`]).
//!
//! **Why a thread of its own, and not the hook's or the pump's.** The hook's thread must do
//! nothing but answer the hook: every keystroke on the machine waits for it. The pump stalls for
//! whole OCR calls, and a witness that reads the hook's state late would — were it comparing
//! counts — take a live hook for a dead one; [`super::hook_watch::Witness`] judges each key by
//! its own timestamp so lateness does not matter, but it still has no business on the thread
//! that runs every module. This thread runs for microseconds per key-down.
//!
//! **Why no crate.** `multiinput` (0.1.0, MIT) is the one maintained-looking Raw Input crate on
//! crates.io that covers keyboards; its thread polls a channel with a one-nanosecond sleep in a
//! loop — a core kept busy for as long as the application runs, which is days — it panics on a
//! failed `GetRawInputBuffer`, brings a second binding crate (`winapi`), and owns its window, so
//! the session and power notifications would need a second one. What is needed here is one
//! `RegisterRawInputDevices` call and one `GetRawInputData` per message, in the `windows-sys`
//! bindings the backend already uses. `dhc` is XInput and joysticks only.
//!
//! **Nothing here writes on the hook's thread.** The hook's thread swaps the hooks and posts the
//! outcome back here ([`report`]); the log line is written on this thread, because a file write
//! on the hook's thread just after a resume — with the disk still spinning up — is exactly the
//! kind of delay that gets a hook removed.
//!
//! **The host's system events come from here too** (`crate::system_events`). The session and
//! suspend/resume notifications are the ones the watch already registers, so they are not
//! registered twice: each is also pushed for the event loop, which writes the `[system]` line
//! and re-checks what it caches. So the thread starts with the event loop ([`start_system`]),
//! whether or not a hook is ever installed, and the hook's part — raw input, the foreground
//! events, the witness — is armed when the hook is ([`start`]). The display, scale, work-area and
//! taskbar changes are broadcast to top-level windows only, which a message-only window is not,
//! so the thread has a second window for them: top-level, hidden, never shown and never
//! activated (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`), which window enumeration skips as it skips
//! every invisible window. Broadcasts are sent messages, so a program that broadcasts waits for
//! this thread — which does nothing else, rather than for the event loop, which can be inside an
//! OCR call.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel, TokenUIAccess,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{
    RegisterSuspendResumeNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS,
};
use windows_sys::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetThreadDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_READOBJECTS,
    HDESK, UOI_NAME,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEKEYBOARD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetAncestor, GetClassNameW,
    GetForegroundWindow, GetMessageTime, GetMessageW, GetWindowThreadProcessId,
    InternalGetWindowText, IsWindowVisible, KillTimer, PostMessageW, PostThreadMessageW,
    RegisterClassW, RegisterWindowMessageW, SetTimer, DEVICE_NOTIFY_CALLBACK, EVENT_OBJECT_FOCUS,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MENUPOPUPEND, EVENT_SYSTEM_MENUPOPUPSTART, GA_ROOTOWNER,
    HWND_MESSAGE, MSG, WINEVENT_OUTOFCONTEXT, WM_APP, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION,
    WM_INPUT, WM_QUERYENDSESSION, WM_SETTINGCHANGE, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use super::hook_watch::{self, Change, HookAt, Move, Outcome, Place, Reason, Verdict, Witness};
use crate::system_events::{self, SystemEvent};

/// Posted to the hook's thread (a thread message, no window): install the hook again. `WPARAM`
/// is the [`Reason`], encoded. Handled in `keyboard_hook_thread`'s loop.
pub(super) const WM_APP_REHOOK: u32 = WM_APP + 0x51;
/// Posted to the hook's thread like [`WM_APP_REHOOK`]: take the hook out of the chain, one of
/// this process's own windows being in front. `WPARAM` is [`Reason::Out`], encoded; the answer
/// comes back as a re-install's does.
pub(super) const WM_APP_UNHOOK: u32 = WM_APP + 0x55;
/// Posted here by the suspend/resume callback; `WPARAM` is the `PBT_*` event.
const WM_APP_POWER: u32 = WM_APP + 0x52;
/// Posted here by the hook's thread: `WPARAM` the reason as it was asked, `LPARAM` the
/// [`Outcome`], encoded.
const WM_APP_REHOOKED: u32 = WM_APP + 0x53;
/// Posted here by [`start`] when the thread was already running for the system events: arm the
/// hook's part now.
const WM_APP_ARM_KEYS: u32 = WM_APP + 0x54;
/// Posted here by the hook ([`note_late_key`]): key-downs reached it late; write the line, or keep
/// them for the next ([`say_late_keys`]).
const WM_APP_LATE_KEY: u32 = WM_APP + 0x56;
/// The id of the timer on this thread's window that says the late key-downs kept since the last
/// line, a minute after it ([`late_keys_due`]).
const LATE_TIMER: usize = 1;

/// The hook exists and its part of the watch is wanted: set by [`start`] before it posts
/// [`WM_APP_ARM_KEYS`], read by the thread once its window exists, so whichever comes first the
/// part is armed (and armed once: `arm_keys` does nothing the second time).
static KEYS_WANTED: AtomicBool = AtomicBool::new(false);
/// The message id `RegisterWindowMessageW("TaskbarCreated")` gave, 0 until the thread asked.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

/// The tick of the hook's latest call, with the lowest bit set so that 0 means "never called".
/// One relaxed store per call, from inside the hook; a millisecond of precision lost against a
/// comparison with a second of slack.
static HOOK_CALLED_AT: AtomicU32 = AtomicU32::new(0);
/// How often the hook procedure was entered, for any code, wrapping: one relaxed add as its
/// first statement, before anything else. Read only for the re-install line, which says how often
/// the hook was entered while it missed key-downs (`hook_watch::MissedRun`).
pub(super) static HOOK_ENTERED: AtomicU32 = AtomicU32::new(0);
/// The hook's thread, where re-installs are asked for.
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
/// This thread's message-only window, 0 until it exists.
static WATCH_HWND: AtomicIsize = AtomicIsize::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
/// A reply the hook's thread could not post here (`hook_watch::pack_reply`), a re-install's or a
/// move's, 0 when there is none; a later one takes an earlier one's place. Looked at before every
/// key-down and every change the watch handles, so a reply lost to a full queue is read late
/// rather than never: the watch asks for no second re-install for a session change while it waits
/// for one, and a move's reply answers a re-install whose own was overwritten (`settle_move`).
static LOST_REPLY: AtomicU64 = AtomicU64::new(0);
/// Where the hook's thread left the hook (`hook_watch::HookAt`, encoded): how many of the watch's
/// requests it has handled, and whether a hook of ours is in the chain after them. Written only by
/// the hook's thread ([`report`]), before each answer; read here before a move is asked
/// ([`converge`]). It starts as the hook's thread starts, with its first hook installed: the
/// hook's part of the watch is armed only once that hook is in.
static HOOK_AT: AtomicU64 = AtomicU64::new(HookAt::START.encode());

/// Key-downs that reached the hook late ([`note_late_key`]) since the last message, wrapping.
static LATE_KEYS: AtomicU32 = AtomicU32::new(0);
/// The one most late of them: how late in the high 32 bits, its virtual key in the low ones.
static LATE_WORST: AtomicU64 = AtomicU64::new(0);
/// The window in front at the first of them.
static LATE_FRONT: AtomicIsize = AtomicIsize::new(0);
/// A message for them is on its way here; cleared as it is handled.
static LATE_POSTED: AtomicBool = AtomicBool::new(false);

/// The hook was called, at `now` (`GetTickCount`). Called in the hook for every key event of every
/// kind, before anything but the count of its entries ([`HOOK_ENTERED`]).
pub(super) fn note_hook_call(now: u32) {
    HOOK_CALLED_AT.store(record_of_call(now), Ordering::Relaxed);
}

fn last_hook_call() -> Option<u32> {
    call_of_record(HOOK_CALLED_AT.load(Ordering::Relaxed))
}

/// [`HOOK_CALLED_AT`]'s encoding: the tick with its lowest bit set, so no call is ever 0.
fn record_of_call(now: u32) -> u32 {
    now | 1
}

fn call_of_record(record: u32) -> Option<u32> {
    (record != 0).then_some(record)
}

/// A key-down reached the hook `late` ms after it was pressed (`hook_watch::late_key_said`).
/// Called inside the hook: kept in atomics, and for the first such key since the last message
/// the window in front is noted and one message posted here, where the line is written or the
/// keys kept for the next ([`say_late_keys`]). Neither `GetForegroundWindow` nor `PostMessageW`
/// waits for anybody. A message that cannot be posted is posted at the next late key.
pub(super) fn note_late_key(vk: u32, late: u32) {
    LATE_KEYS.fetch_add(1, Ordering::Relaxed);
    LATE_WORST.fetch_max((u64::from(late) << 32) | u64::from(vk), Ordering::Relaxed);
    if LATE_POSTED.swap(true, Ordering::AcqRel) {
        return;
    }
    // SAFETY: a plain query.
    LATE_FRONT.store(unsafe { GetForegroundWindow() } as isize, Ordering::Relaxed);
    let hwnd = WATCH_HWND.load(Ordering::SeqCst);
    // SAFETY: posting to our own message-only window.
    let posted = hwnd != 0 && unsafe { PostMessageW(hwnd as HWND, WM_APP_LATE_KEY, 0, 0) } != 0;
    if !posted {
        LATE_POSTED.store(false, Ordering::Release);
    }
}

thread_local! {
    /// How the lines about late key-downs are spaced (`hook_watch::LateKeys`).
    static LATE: RefCell<hook_watch::LateKeys> = RefCell::new(hook_watch::LateKeys::default());
}

/// The key-downs that reached the hook late since the last message (`hook_watch::LateBatch`): the
/// one most late, the window in front at the first, and how many. Said now, or kept for one line a
/// minute after the last, with a timer for the first kept ([`late_keys_due`]) — see
/// `hook_watch::LateKeys`. Nothing when another message took them already.
fn say_late_keys() {
    LATE_POSTED.store(false, Ordering::Release);
    let count = LATE_KEYS.swap(0, Ordering::AcqRel);
    let worst = LATE_WORST.swap(0, Ordering::AcqRel);
    if count == 0 {
        return;
    }
    let front = LATE_FRONT.load(Ordering::Relaxed) as HWND;
    let mut pid = 0u32;
    // SAFETY: a plain query; 0 for a window that is gone.
    unsafe { GetWindowThreadProcessId(front, &mut pid) };
    let words = window_named(front, (pid != std::process::id()).then_some(pid));
    let batch = hook_watch::LateBatch { count, late: (worst >> 32) as u32, vk: worst as u32, front: words };
    // SAFETY: reads the tick clock.
    let now = unsafe { GetTickCount() };
    match LATE.with(|l| l.borrow_mut().came(now, batch)) {
        hook_watch::LateSay::Now(batch) => write_late_keys(batch),
        hook_watch::LateSay::Kept(Some(ms)) => {
            let hwnd = WATCH_HWND.load(Ordering::SeqCst) as HWND;
            // SAFETY: a timer on this thread's own window; its WM_TIMER comes to `watch_wndproc`.
            // Should it fail, the keys kept are said with the next late one after the minute.
            unsafe { SetTimer(hwnd, LATE_TIMER, ms, None) };
        }
        hook_watch::LateSay::Kept(None) => {}
    }
}

/// The minute after the last line about late key-downs is over ([`LATE_TIMER`]): the ones kept
/// since, in one line.
fn late_keys_due() {
    let hwnd = WATCH_HWND.load(Ordering::SeqCst) as HWND;
    // SAFETY: this thread's own timer, on its own window.
    unsafe { KillTimer(hwnd, LATE_TIMER) };
    // SAFETY: reads the tick clock.
    let now = unsafe { GetTickCount() };
    if let Some(batch) = LATE.with(|l| l.borrow_mut().due(now)) {
        write_late_keys(batch);
    }
}

/// The line for late key-downs (`hook_watch::late_key_line`): the most late, and how many more.
fn write_late_keys(b: hook_watch::LateBatch) {
    crate::logging::line(
        "keys",
        &hook_watch::late_key_line(b.late, b.vk, &b.front, b.count.saturating_sub(1)),
    );
}

/// Starts the watch for the hook installed on `hook_thread`: the thread, if the system events
/// have not started it already, and the hook's part of it. Later calls change the thread asked
/// for re-installs and nothing else. Does not wait for the thread: nothing the caller does
/// depends on it, and the pump is the caller.
pub(super) fn start(hook_thread: u32) {
    HOOK_THREAD.store(hook_thread, Ordering::SeqCst);
    KEYS_WANTED.store(true, Ordering::SeqCst);
    if !STARTED.swap(true, Ordering::SeqCst) {
        spawn();
        return;
    }
    // Running already, for the system events. Its window may not exist yet; then the thread
    // reads KEYS_WANTED itself once it does.
    let hwnd = WATCH_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        // SAFETY: posting to our own message-only window.
        unsafe { PostMessageW(hwnd as HWND, WM_APP_ARM_KEYS, 0, 0) };
    }
}

/// Starts the thread for the system events alone (`crate::system_events`), when the hook has
/// not started it already. Once per process; installs no hook and registers no raw input — the
/// hook's part waits for [`start`].
pub(super) fn start_system() {
    if !STARTED.swap(true, Ordering::SeqCst) {
        spawn();
    }
}

fn spawn() {
    let spawned = std::thread::Builder::new().name("keyboard-watch".to_string()).spawn(|| {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        WATCH_HWND.store(0, Ordering::SeqCst);
        if let Err(p) = outcome {
            let text = p
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "no message".to_string());
            crate::logging::line(
                "keys",
                &format!(
                    "the keyboard watch stopped after a panic ({text}); a keyboard hook Windows \
                     removes is not installed again, and sleep, lock and display changes are not \
                     heard, until the application restarts"
                ),
            );
        }
    });
    if let Err(e) = spawned {
        crate::logging::line(
            "keys",
            &format!(
                "could not start the keyboard watch's thread ({e}); a keyboard hook Windows \
                 removes is not installed again, and sleep, lock and display changes are not \
                 heard, until the application restarts"
            ),
        );
    }
}

/// The hook's thread reports a re-install, or a move out of the chain or back into it, asked with
/// `reason` (as it came, encoded), after which a hook of ours is in the chain or not (`in_chain`).
/// Where the hook is goes into [`HOOK_AT`] first, one more request handled; then the reply is
/// posted here and the call returns: no log line is written on the hook's thread. A reply that
/// cannot be posted — the watch's queue full, after the watch was held up — is left in
/// [`LOST_REPLY`] for the watch to pick up; where the hook is does not depend on it.
pub(super) fn report(reason: usize, outcome: Outcome, in_chain: bool) {
    // The hook's thread is the only writer, so a load and a store make no lost update.
    let at = HookAt::decode(HOOK_AT.load(Ordering::SeqCst)).after(in_chain);
    HOOK_AT.store(at.encode(), Ordering::SeqCst);
    let hwnd = WATCH_HWND.load(Ordering::SeqCst);
    // SAFETY: posting to our own message-only window.
    let posted =
        hwnd != 0 && unsafe { PostMessageW(hwnd as HWND, WM_APP_REHOOKED, reason, outcome.encode()) } != 0;
    if !posted {
        LOST_REPLY.store(hook_watch::pack_reply(reason, outcome), Ordering::SeqCst);
    }
}

/// What the witness needs to decide whether the hook could have seen a key.
struct Look {
    /// This process's integrity level (the RID of its mandatory label).
    own_level: Option<u32>,
    /// The name of the desktop this thread — and the hook, and the process — is on.
    desktop: Option<Vec<u16>>,
    /// The last window in front that was asked about: (window, process, its level).
    cache: Option<(isize, u32, Option<u32>)>,
}

struct State {
    /// The hook's part, armed when the hook is installed ([`arm_keys`]); `None` while no hook
    /// exists, and then only the system events are heard.
    keys: Option<Keys>,
    /// `WTSRegisterSessionNotification` refused, with this error, and not accepted since. Tried
    /// again at the key-downs [`hook_watch::retry_at`] picks, counted in `keys_since_refusal`,
    /// and at every other notification the thread gets (a display change, a suspend).
    session_refused: Option<u32>,
    keys_since_refusal: u64,
    /// What `RegisterSuspendResumeNotification` answered, for the hook's line.
    power: Result<(), u32>,
    /// Said that a screen reader's modifier the hook recorded as held was forgotten (once per
    /// process: NVDA's menu alone does it every time it is opened with Insert).
    said_forgot: bool,
}

/// The hook's part of the watch.
struct Keys {
    witness: Witness,
    look: Look,
    /// The run of missed key-downs counted now, for the re-install line ([`Run`]).
    run: Run,
    /// The key-down the witness counted last — its `prev`, which the next verdict judges — as the
    /// run takes it; `None` before the first and once the count starts afresh.
    last: Option<Counted>,
    /// What the last re-install the witness asked for adds to its line, with the reason it was
    /// asked with: used by the reply for that reason.
    asked: Option<(Reason, hook_watch::MissedRun)>,
    /// A re-install asked of the hook's thread and not answered yet.
    pending: Option<Reason>,
    /// Said that the hook's thread has not answered, for the current `pending`.
    said_unanswered: bool,
    /// Said that a request could not be posted.
    said_post_failed: bool,
    /// Where the hook belongs — in the chain, or out of it while one of this process's windows is
    /// in front — and what has been asked of the hook's thread to get it there ([`converge`]).
    place: Place,
    /// The moves asked of the hook's thread and not answered yet, each with the window that was in
    /// front and what its line says after it, for its line ([`hook_watch::window_words`],
    /// [`hook_watch::move_after`]). One move at a time is asked; more wait here only while answers
    /// went missing, and then the oldest are dropped.
    moves: VecDeque<(Reason, String, String)>,
    /// Said that a move could not be posted.
    said_move_failed: bool,
    /// The last window of another program the watch saw in front, with its process: the one a
    /// move out names as in front before ours.
    before: Option<(isize, u32)>,
    /// When the move out was asked (`GetTickCount`), for how long ours were in front, said by the
    /// move back.
    out_at: Option<u32>,
}

/// The most moves kept waiting for their answer ([`Keys::moves`]).
const MOVES_KEPT: usize = 8;

/// A key-down the witness counted, as raw input reported it.
#[derive(Clone, Copy)]
struct Counted {
    /// Its time.
    at: u32,
    /// [`HOOK_ENTERED`] when raw input's report of it was handled here.
    entered: u32,
    /// Raw input reported it with `RIM_INPUT`: this process had the foreground.
    ours: bool,
}

/// What the watch notes of a run of missed key-downs, for the re-install line. Diagnostics only:
/// the witness decides by its own count.
///
/// The key-down a verdict finds missed is the one BEFORE the key it is given: `Missed` at key B
/// says the hook was not called since the previous counted key, A. So the run is made of those
/// previous keys — the first missed key-down is A, and its time is what the hook's last call is
/// measured against.
#[derive(Default)]
struct Run {
    /// The first missed key-down's time.
    first_at: u32,
    /// [`HOOK_ENTERED`] when raw input's report of the first missed key-down was handled.
    entered_at_first: u32,
    /// How many of the run's key-downs raw input reported with `RIM_INPUT`.
    foreground: u32,
}

impl Run {
    /// The witness found the key-down it counted before this one, `prev`, missed: the `nth` of
    /// its run.
    fn missed(&mut self, nth: u32, prev: Counted) {
        if nth == 1 {
            *self = Run { first_at: prev.at, entered_at_first: prev.entered, foreground: 0 };
        }
        self.foreground += u32::from(prev.ours);
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn run() {
    let hwnd = create_window();
    if hwnd.is_null() {
        // SAFETY: plain error query.
        let err = unsafe { GetLastError() };
        crate::logging::line(
            "keys",
            &format!(
                "could not create the keyboard watch's window (error {err}); a keyboard hook \
                 Windows removes is not installed again, and sleep and lock are not heard, until \
                 the application restarts"
            ),
        );
        return;
    }
    WATCH_HWND.store(hwnd as isize, Ordering::SeqCst);

    let session = register_session(hwnd);
    let power = register_power();
    let broadcasts = create_broadcast_window();
    let said = |r: &Result<(), u32>| match r {
        Ok(()) => "yes".to_string(),
        Err(e) => format!("NO (error {e})"),
    };
    crate::logging::line(
        "system",
        &format!(
            "sleep, lock, connections and display changes are heard on the keyboard watch's \
             thread: session notifications {}{}; suspend/resume notifications {}; display, \
             scale, work-area and taskbar broadcasts {} (a hidden window of its own that is \
             never shown)",
            said(&session),
            if session.is_err() { " — tried again at every other notification and key-down" } else { "" },
            said(&power),
            said(&broadcasts),
        ),
    );
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            keys: None,
            session_refused: session.err(),
            keys_since_refusal: 0,
            power,
            said_forgot: false,
        });
    });
    if KEYS_WANTED.load(Ordering::SeqCst) {
        arm_keys();
    }
    if let Err(error) = register_menus() {
        crate::logging::line(
            "gui",
            &format!(
                "this application's menus are not followed (SetWinEventHook error {error}): no \
                 line says when the tray menu or another menu of ours opens and closes"
            ),
        );
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: a standard message loop on this thread's own queue.
    unsafe {
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}

/// Arms the hook's part of the watch: raw input from the keyboard, the foreground and focus
/// events, and what the witness needs to know about this process. Once: a second call does
/// nothing.
fn arm_keys() {
    let armed = STATE.with(|s| s.borrow().as_ref().is_some_and(|s| s.keys.is_some()));
    if armed {
        return;
    }
    let hwnd = WATCH_HWND.load(Ordering::SeqCst) as HWND;
    let raw = register_raw_input(hwnd);
    if raw.is_ok() {
        // Every physical key-up reaches the hotkeys' record from now on (`on_raw_input`).
        super::windows::key_ups_reported_from_now();
    }
    let foreground = register_foreground().map(|_| ());
    let focus = register_focus().map(|_| ());
    // SAFETY: the pseudo-handle of this process, and this thread's own desktop; neither is
    // closed (neither needs to be).
    let (own_level, desktop) = unsafe {
        (process_level(GetCurrentProcess()), desktop_name(GetThreadDesktop(GetCurrentThreadId())))
    };
    let said = |r: &Result<(), u32>| match r {
        Ok(()) => "yes".to_string(),
        Err(e) => format!("NO (error {e})"),
    };
    with_state(|s| {
        let session: Result<(), u32> = match s.session_refused {
            Some(e) => Err(e),
            None => Ok(()),
        };
        crate::logging::line(
            "keys",
            &format!(
                "keyboard watch: raw input from the keyboard is compared with the hook's calls, \
                 and the hook is installed again after it misses {} key-downs in a row, and after \
                 a resume or an unlock. Raw input {}; session notifications {}{}; suspend/resume \
                 notifications {}; foreground events {}; focus events {}; this process's \
                 integrity level {}; desktop {}",
                hook_watch::MISSES_TO_REHOOK,
                said(&raw),
                said(&session),
                if session.is_err() { " — tried again at the 1st, 2nd, 4th, 8th … key-down" } else { "" },
                said(&s.power),
                said(&foreground),
                said(&focus),
                own_level.map_or("unknown — no key is counted".to_string(), |l| format!("{l:#06x}")),
                desktop
                    .as_ref()
                    .map_or("unknown — no key is counted".to_string(), |d| String::from_utf16_lossy(d)),
            ),
        );
        s.keys = Some(Keys {
            witness: Witness::default(),
            look: Look { own_level, desktop, cache: None },
            run: Run::default(),
            last: None,
            asked: None,
            pending: None,
            said_unanswered: false,
            said_post_failed: false,
            place: Place::default(),
            moves: VecDeque::new(),
            said_move_failed: false,
            before: None,
            out_at: None,
        });
    });
    // The hook may have been installed with one of this process's windows in front already — the
    // module manager at start, where the reload and quit keys are registered — and the foreground
    // events tell only of the next window.
    with_state(|s| {
        if let Some(k) = s.keys.as_mut() {
            converge(k);
        }
    });
}

fn create_window() -> HWND {
    // SAFETY: registering a class and creating a message-only window on this thread; the class
    // name outlives both calls.
    unsafe {
        let hmod = GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "AutomationPlatformKeyboardWatch\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(watch_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hmod,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            hmod,
            std::ptr::null(),
        )
    }
}

/// The window the broadcasts reach — display, scale, work-area and taskbar changes — which a
/// message-only window does not: top-level, hidden, never shown, never activated, no title, no
/// size. Also registers the `TaskbarCreated` message, whose id is only known once asked for.
fn create_broadcast_window() -> Result<(), u32> {
    let taskbar: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
    // SAFETY: a NUL-terminated name; the id is the same for every caller in the session.
    TASKBAR_CREATED.store(unsafe { RegisterWindowMessageW(taskbar.as_ptr()) }, Ordering::Relaxed);
    // SAFETY: registering a class and creating a window on this thread; the class name outlives
    // both calls. The window is never shown (no WS_VISIBLE, no ShowWindow), so nothing sees it,
    // and it lives as long as the process.
    let hwnd = unsafe {
        let hmod = GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "AutomationPlatformSystemWatch\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(broadcast_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hmod,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hmod,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        // SAFETY: plain error query.
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

/// The keyboard as raw input, to this window, in the background too. Without `RIDEV_NOLEGACY`
/// and without `RIDEV_NOHOTKEYS`: nothing about the keyboard changes for anybody, this process
/// included — raw input is a copy. One window per device class per process may hold this
/// registration; nothing else in the application registers the keyboard (the gamepad thread
/// deliberately uses device notifications instead of raw input).
fn register_raw_input(hwnd: HWND) -> Result<(), u32> {
    let rid = RAWINPUTDEVICE {
        usUsagePage: 0x01, // generic desktop
        usUsage: 0x06,     // keyboard
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    // SAFETY: one valid structure, its size given.
    let ok = unsafe { RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) };
    if ok != 0 {
        Ok(())
    } else {
        // SAFETY: plain error query.
        Err(unsafe { GetLastError() })
    }
}

fn register_session(hwnd: HWND) -> Result<(), u32> {
    // SAFETY: our own window, which lives as long as the process (it is never destroyed, so
    // the registration needs no matching unregistration).
    if unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) } != 0 {
        Ok(())
    } else {
        // SAFETY: plain error query. RPC_S_INVALID_BINDING (1702) when the Remote Desktop
        // services have not started yet; tried again on later key-downs.
        Err(unsafe { GetLastError() })
    }
}

/// Suspend and resume, through a callback. The parameters are leaked: the registration lasts as
/// long as the process, and Windows keeps the pointer.
fn register_power() -> Result<(), u32> {
    let params: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS = Box::leak(Box::new(
        DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(power_changed), Context: std::ptr::null_mut() },
    ));
    // SAFETY: with DEVICE_NOTIFY_CALLBACK the recipient is a pointer to the parameters, which
    // live for the rest of the process.
    let handle = unsafe {
        RegisterSuspendResumeNotification(
            params as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS as HANDLE,
            DEVICE_NOTIFY_CALLBACK,
        )
    };
    if handle != 0 {
        Ok(())
    } else {
        // SAFETY: plain error query.
        Err(unsafe { GetLastError() })
    }
}

/// The window in front, as it changes: out of context, so the events are delivered to this
/// thread while it waits in `GetMessageW`, from every process on this desktop. Lasts as long as
/// the process.
fn register_foreground() -> Result<HWINEVENTHOOK, u32> {
    // SAFETY: an out-of-context hook with a callback of ours that lives for the process.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_null() {
        // SAFETY: plain error query (SetWinEventHook documents none; 0 then).
        Err(unsafe { GetLastError() })
    } else {
        Ok(hook)
    }
}

/// The keyboard focus, as it moves: out of context, delivered here from every process on this
/// desktop, as the foreground events are. Not for the control that has it: a focus change is one
/// more moment to look at the window in front ([`converge`]). On 2026-10-11 a page of ours came
/// to the front with no foreground event reaching the watch, while the page itself saw the focus
/// arrive in its document. Lasts as long as the process.
fn register_focus() -> Result<HWINEVENTHOOK, u32> {
    // SAFETY: an out-of-context hook with a callback of ours that lives for the process.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_FOCUS,
            EVENT_OBJECT_FOCUS,
            std::ptr::null_mut(),
            Some(focus_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_null() {
        // SAFETY: plain error query (SetWinEventHook documents none; 0 then).
        Err(unsafe { GetLastError() })
    } else {
        Ok(hook)
    }
}

/// A window came to the front. If it is one the hook is not called for, what the hook recorded
/// as held from key-downs alone is forgotten — see [`front_came`]. A menu of ours none of whose
/// popups is shown any more is closed ([`settle_menus`]). The hook is brought to where the window
/// in front now wants it ([`converge`]): the window in front now, not the window the event names,
/// which on 2026-10-11 named a page of ours that did not keep the front (`hook_watch::Place`). A
/// move the hook's thread could not make is asked for again here
/// (`hook_watch::Place::foreground_event`).
unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event != EVENT_SYSTEM_FOREGROUND {
        return;
    }
    // OBJID_WINDOW, CHILDID_SELF: the top-level window itself, the one whose keys may go by unseen.
    let window = id_object == 0 && id_child == 0 && !hwnd.is_null();
    // Unwinding out of a callback of the system's is an abort; see `watch_wndproc`.
    let caught = std::panic::catch_unwind(|| {
        settle_menus();
        take_lost_reply();
        with_state(|s| {
            let State { keys, said_forgot, .. } = s;
            let Some(k) = keys.as_mut() else { return };
            if window {
                // A window gone by now has no process: its level counts as unread.
                let process = process_of_window(&mut k.look, hwnd as isize);
                let ours = process.is_some_and(|(pid, _)| is_ours(hwnd, pid));
                front_came(k.look.own_level, ours, process.and_then(|(_, level)| level), said_forgot);
            }
            k.place.foreground_event();
            converge(k);
        });
    });
    if caught.is_err() {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            crate::logging::line("keys", "the keyboard watch panicked handling a foreground change");
        }
    }
}

/// The focus moved, in any window of any process: the hook is brought to where the window in
/// front now wants it ([`converge`]). A few queries when it is there already, which is nearly
/// always. A move the hook's thread could not make is not asked for again here, as it is at a
/// foreground event: the focus moves many times in one window.
unsafe extern "system" fn focus_changed(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event != EVENT_OBJECT_FOCUS {
        return;
    }
    // Unwinding out of a callback of the system's is an abort; see `watch_wndproc`.
    let caught = std::panic::catch_unwind(|| {
        take_lost_reply();
        with_state(|s| {
            if let Some(k) = s.keys.as_mut() {
                converge(k);
            }
        });
    });
    if caught.is_err() {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            crate::logging::line("keys", "the keyboard watch panicked handling a focus change");
        }
    }
}

/// This process's menus opening and closing, out of context, delivered to this thread: the
/// popup menus of its windows, the tray's among them. Lasts as long as the process.
fn register_menus() -> Result<HWINEVENTHOOK, u32> {
    // SAFETY: an out-of-context hook with a callback of ours that lives for the process, for this
    // process's events only.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_MENUPOPUPSTART,
            EVENT_SYSTEM_MENUPOPUPEND,
            std::ptr::null_mut(),
            Some(menu_changed),
            std::process::id(),
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_null() {
        // SAFETY: plain error query (SetWinEventHook documents none; 0 then).
        Err(unsafe { GetLastError() })
    } else {
        Ok(hook)
    }
}

/// The menus of ours as this thread follows them ([`menu_changed`], [`settle_menus`]).
#[derive(Default)]
struct Menus {
    popups: crate::modal_spans::MenuPopups,
    /// The menu open now, if one is.
    open: Option<OpenMenu>,
}

/// A menu of ours that is open: its span (`crate::modal_spans`), when it opened, and whether it is
/// the tray's.
struct OpenMenu {
    span: u64,
    opened: std::time::Instant,
    tray: bool,
}

thread_local! {
    static MENUS: RefCell<Menus> = RefCell::new(Menus::default());
}

/// A popup menu of this process, `hwnd`, opened or closed. The first to open opens the menu's span
/// and writes its line, the last to close closes both (`crate::modal_spans`): what ran inside it,
/// and the window in front now. The tray's is told by the window in front as it opens: a hidden
/// one of ours, which the tray icon puts there for its menu. A menu whose end went unheard is
/// closed as the next opens, once none of its popups is shown any more (`MenuPopups`).
unsafe extern "system" fn menu_changed(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let caught = std::panic::catch_unwind(|| {
        MENUS.with(|m| {
            let Ok(mut m) = m.try_borrow_mut() else { return };
            let Menus { popups, open } = &mut *m;
            if event == EVENT_SYSTEM_MENUPOPUPSTART {
                let (unheard, opened) = popups.popup_start(hwnd as isize, popup_shown);
                if unheard {
                    if let Some(menu) = open.take() {
                        say_menu_closed(menu);
                    }
                }
                if opened {
                    let (front, pid) = front_window();
                    let ours = pid == Some(std::process::id());
                    // SAFETY: a plain query; it sends no message.
                    let tray = ours && !front.is_null() && unsafe { IsWindowVisible(front) } == 0;
                    let words = window_named(front, pid.filter(|p| *p != std::process::id()));
                    crate::logging::line("gui", &crate::modal_spans::menu_open_line(tray, &words));
                    let span = crate::modal_spans::open();
                    *open = Some(OpenMenu { span, opened: std::time::Instant::now(), tray });
                }
            } else if event == EVENT_SYSTEM_MENUPOPUPEND && popups.popup_end(hwnd as isize) {
                if let Some(menu) = open.take() {
                    say_menu_closed(menu);
                }
            }
        });
    });
    if caught.is_err() {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            crate::logging::line("gui", "the keyboard watch panicked following a menu of ours");
        }
    }
}

/// A window came to the front ([`foreground_changed`]): a menu of ours none of whose popups is
/// shown any more is closed, its end unheard or not here yet (`MenuPopups::settle`); an end that
/// comes after it closes nothing.
fn settle_menus() {
    MENUS.with(|m| {
        let Ok(mut m) = m.try_borrow_mut() else { return };
        let Menus { popups, open } = &mut *m;
        if popups.settle(popup_shown) {
            if let Some(menu) = open.take() {
                say_menu_closed(menu);
            }
        }
    });
}

/// Whether popup menu window `hwnd` is still shown: false for one hidden, or gone.
fn popup_shown(hwnd: isize) -> bool {
    // SAFETY: a plain query, FALSE for a window that is gone; it sends no message.
    unsafe { IsWindowVisible(hwnd as HWND) != 0 }
}

/// Closes the span of `menu`, which has closed, and writes its line: how long it was open, what
/// ran inside it, and the window in front now.
fn say_menu_closed(menu: OpenMenu) {
    let OpenMenu { span, opened, tray } = menu;
    let inside = crate::modal_spans::close(span);
    let (front, pid) = front_window();
    let words = window_named(front, pid.filter(|p| *p != std::process::id()));
    let what = if tray { "the tray menu" } else { "the menu" };
    let ms = opened.elapsed().as_millis() as u64;
    crate::logging::line(
        "gui",
        &format!("{}; in front now: {words}", crate::modal_spans::closed_line(what, ms, inside)),
    );
}

/// The window in front and its process (`None` when there is none, or it is gone).
fn front_window() -> (HWND, Option<u32>) {
    // SAFETY: plain queries; neither sends the window a message.
    unsafe {
        let front = GetForegroundWindow();
        let mut pid = 0u32;
        let found = !front.is_null() && GetWindowThreadProcessId(front, &mut pid) != 0;
        (front, found.then_some(pid))
    }
}

/// A window came to the front: one of this process's own (`ours`), or one of a process at `level`
/// (`None`: unread, or gone). When the hook is not called for the keys going to it — the module
/// manager or a module's dialog, NVDA's menu, an elevated program (`hook_watch::front_unseen`) —
/// what it recorded as held is forgotten, and the line names which it was.
pub(super) fn front_came(own_level: Option<u32>, ours: bool, level: Option<u32>, said_forgot: &mut bool) {
    if let Some(unseen) = hook_watch::front_unseen(own_level, ours, level) {
        forget_out_of_sight(said_forgot, &unseen.words());
    }
}

/// Brings the hook to where the window in front now wants it (`hook_watch::Place::converge`): out
/// of the chain while one of this application's own windows is in front ([`is_ours`]), in it
/// otherwise, with one request to the hook's thread at a time, compared with where that thread
/// says the hook is ([`HOOK_AT`]). The hook's thread answers here ([`settle_move`]), where the line
/// is written and this looks again. Coming back, the witness starts its count afresh, as for any
/// re-install. Called at every foreground and focus event, at every answer of the hook's thread,
/// at a key raw input reports from the other side (`hook_watch::Place::looks_at_key`), at a resume
/// or an unlock while the hook is out, and once as the watch is armed. Nothing when no window is
/// in front, or it is gone by now: the next of those looks again.
fn converge(k: &mut Keys) {
    let Some((hwnd, pid, ours)) = front_now() else { return };
    let own = std::process::id();
    if !ours {
        k.before = Some((hwnd as isize, pid));
    }
    let at = HookAt::decode(HOOK_AT.load(Ordering::SeqCst));
    let tid = HOOK_THREAD.load(Ordering::SeqCst);
    let mut failed = None;
    let moved = k.place.converge(ours, at, |m| {
        let msg = match m {
            Move::Out => WM_APP_UNHOOK,
            Move::In => WM_APP_REHOOK,
        };
        // SAFETY: a thread message to the hook's thread, which has a queue (it pumps one).
        let posted = tid != 0 && unsafe { PostThreadMessageW(tid, msg, m.reason().encode(), 0) } != 0;
        if !posted {
            // SAFETY: plain error query.
            failed = Some(unsafe { GetLastError() });
        }
        posted
    });
    let Some(m) = moved else {
        if let Some(error) = failed.filter(|_| !k.said_move_failed) {
            k.said_move_failed = true;
            crate::logging::line(
                "keys",
                &format!(
                    "could not ask the keyboard hook's thread to {} (PostThreadMessageW error \
                     {error}); asked again at the next key and the next window or focus change",
                    if ours {
                        "take the hook out of the chain while one of our windows is in front"
                    } else {
                        "put the hook back in the chain"
                    },
                ),
            );
        }
        return;
    };
    if m == Move::In {
        k.witness.restart();
    }
    let window = window_named(hwnd, (pid != own).then_some(pid));
    // What the line says after the window: the other program's window that was in front before
    // ours, or how long ours were.
    // SAFETY: reads the tick clock.
    let now = unsafe { GetTickCount() };
    let after = match m {
        Move::Out => {
            k.out_at = Some(now);
            let before = k.before.map(|(w, p)| window_named(w as HWND, Some(p)));
            hook_watch::move_after(m.reason(), before.as_deref(), None)
        }
        Move::In => {
            let ours_for = k.out_at.take().map(|at| now.wrapping_sub(at));
            hook_watch::move_after(m.reason(), None, ours_for)
        }
    };
    if k.moves.len() == MOVES_KEPT {
        k.moves.pop_front();
    }
    k.moves.push_back((m.reason(), window, after));
}

/// The window in front now, its process, and whether it is this application's ([`is_ours`]):
/// `None` when no window is in front, or it is gone by now.
fn front_now() -> Option<(HWND, u32, bool)> {
    let (front, pid) = front_window();
    let pid = pid?;
    Some((front, pid, is_ours(front, pid)))
}

/// Whether window `hwnd`, of process `pid`, is this application's as the keys go
/// (`hook_watch::front_is_ours`): its process is this one, or its root owner's is — a page's
/// WebView2 popup, a window of `msedgewebview2.exe` owned by the page's frame. Plain queries,
/// neither of which sends the window a message; a window gone answers no root owner.
fn is_ours(hwnd: HWND, pid: u32) -> bool {
    let own = std::process::id();
    if pid == own {
        return true;
    }
    // SAFETY: plain queries on any handle.
    let root_owner = unsafe {
        let root = GetAncestor(hwnd, GA_ROOTOWNER);
        let mut root_pid = 0u32;
        (!root.is_null() && GetWindowThreadProcessId(root, &mut root_pid) != 0).then_some(root_pid)
    };
    hook_watch::front_is_ours(own, Some(pid), root_owner)
}

/// The window that came to the front, as the move lines name it (`hook_watch::window_words`), with
/// its program when `pid` is another's. The title is read with `InternalGetWindowText`, which
/// takes it from the window and sends the window no message: `GetWindowTextW` sends one of this
/// process's own windows `WM_GETTEXT`, which would wait here for the event loop's thread.
fn window_named(hwnd: HWND, pid: Option<u32>) -> String {
    let mut title = [0u16; 256];
    let mut class = [0u16; 256];
    // SAFETY: both are given their buffer's length; neither sends the window a message.
    let (t, c) = unsafe {
        (
            InternalGetWindowText(hwnd, title.as_mut_ptr(), title.len() as i32),
            GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32),
        )
    };
    let title = String::from_utf16_lossy(&title[..t.max(0) as usize]);
    let class = String::from_utf16_lossy(&class[..c.max(0) as usize]);
    let exe = pid.map(|pid| super::windows::process_exe(pid).unwrap_or_default());
    hook_watch::window_words(&title, &class, exe.as_deref())
}

/// The keyboard went where the hook is not called (`what`, for the log): the backend forgets
/// what the hook recorded as held from key-downs alone. Said once per process when that
/// included a screen reader's modifier — the line that tells a session whose captured keys all
/// went to the screen reader from one whose hook Windows removed.
fn forget_out_of_sight(said_forgot: &mut bool, what: &str) {
    let Some(age) = super::windows::forget_keys_held_out_of_sight() else {
        return;
    };
    if !*said_forgot {
        *said_forgot = true;
        crate::logging::line(
            "keys",
            &format!(
                "{what} while the keyboard hook had a screen reader's modifier recorded as held \
                 (seen going down {age} ms before): forgotten, since its key-up goes where the hook \
                 is not called. Kept, it would have let every captured key through to the \
                 application, as a keystroke meant for the screen reader, until that modifier next \
                 went up in front of a window the hook sees. Said once"
            ),
        );
    }
}

/// Runs on a thread of the system's. Posts the event here and returns; nothing in it can panic.
unsafe extern "system" fn power_changed(
    _context: *const core::ffi::c_void,
    kind: u32,
    _setting: *const core::ffi::c_void,
) -> u32 {
    let hwnd = WATCH_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        PostMessageW(hwnd as HWND, WM_APP_POWER, kind as usize, 0);
    }
    0 // ERROR_SUCCESS
}

unsafe extern "system" fn watch_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // An unwind out of a window procedure is an abort; whatever goes wrong in here must cost
    // the watch at most, never the process that carries the user's keyboard overlay.
    let caught = std::panic::catch_unwind(|| match msg {
        WM_INPUT => on_raw_input(wparam, lparam as HRAWINPUT),
        WM_WTSSESSION_CHANGE => {
            system(system_events::from_wts(wparam as u32));
            on_change(
                hook_watch::on_session_change(wparam as u32),
                &format!("the session changed (WTS event {})", wparam as u32),
            )
        }
        WM_APP_POWER => {
            system(system_events::from_pbt(wparam as u32));
            on_change(
                hook_watch::on_power(wparam as u32),
                &format!("the machine suspended or resumed (PBT event {:#x})", wparam as u32),
            )
        }
        WM_APP_REHOOKED => on_rehooked(wparam, lparam),
        WM_APP_ARM_KEYS => arm_keys(),
        WM_APP_LATE_KEY => say_late_keys(),
        WM_TIMER if wparam == LATE_TIMER => late_keys_due(),
        _ => {}
    });
    if caught.is_err() {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            crate::logging::line("keys", &format!("the keyboard watch panicked handling message {msg:#x}"));
        }
    }
    match msg {
        WM_APP_POWER | WM_APP_REHOOKED | WM_APP_ARM_KEYS | WM_APP_LATE_KEY => 0,
        WM_TIMER if wparam == LATE_TIMER => 0,
        // WM_INPUT goes on to DefWindowProcW as well, which is how the system frees the input.
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// The hidden top-level window's procedure: the broadcasts a message-only window does not get, and
/// the session's end, which Windows sends to every top-level window and to no message-only one.
/// Everything goes on to `DefWindowProcW` as well, which answers each as any window would.
unsafe extern "system" fn broadcast_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let caught = std::panic::catch_unwind(|| {
        let taskbar = TASKBAR_CREATED.load(Ordering::Relaxed);
        match msg {
            WM_DISPLAYCHANGE => system(Some(SystemEvent::DisplaysChanged)),
            WM_DPICHANGED => system(Some(SystemEvent::Scale)),
            WM_SETTINGCHANGE => system(system_events::from_setting(wparam as u32)),
            m if taskbar != 0 && m == taskbar => system(Some(SystemEvent::TaskbarCreated)),
            // Only told to the log, here and at once: after `WM_ENDSESSION` the process can be
            // ended at any moment, before the event loop takes anything. Answered by
            // `DefWindowProcW` below, which objects to nothing.
            WM_QUERYENDSESSION | WM_ENDSESSION => crate::logging::line(
                "system",
                &system_events::end_session_line(msg == WM_QUERYENDSESSION, wparam, lparam),
            ),
            _ => {}
        }
    });
    if caught.is_err() {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            crate::logging::line("system", &format!("the system-event window panicked handling message {msg:#x}"));
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Pushes a system event for the event loop and wakes it; `None` is a notification that means
/// nothing to the host. A session registration refused earlier is tried again here as well,
/// since without a hook no key-down comes to try it.
fn system(event: Option<SystemEvent>) {
    let Some(event) = event else { return };
    system_events::push(event);
    super::windows::wake_pump();
    with_state(retry_session);
}

/// Tries a refused session registration again, and says so when it is accepted now.
fn retry_session(s: &mut State) {
    let Some(refused) = s.session_refused else { return };
    let hwnd = WATCH_HWND.load(Ordering::SeqCst) as HWND;
    if register_session(hwnd).is_ok() {
        s.session_refused = None;
        crate::logging::line(
            "system",
            &format!(
                "session notifications registered now, after they were refused (error {refused}; \
                 {} key-down(s) since)",
                s.keys_since_refusal
            ),
        );
    }
}

/// Runs `f` on the watch's state. Skipped, rather than a panic, if it is already borrowed —
/// which would take a callback delivered while another one runs, and nothing here waits in a
/// way that delivers one.
fn with_state(f: impl FnOnce(&mut State)) {
    STATE.with(|s| {
        if let Ok(mut state) = s.try_borrow_mut() {
            if let Some(state) = state.as_mut() {
                f(state);
            }
        }
    });
}

/// A reply the hook's thread could not post ([`report`]), handled as if it had arrived.
fn take_lost_reply() {
    let packed = LOST_REPLY.swap(0, Ordering::SeqCst);
    if packed == 0 {
        return;
    }
    if let Some((reason, outcome)) = hook_watch::unpack_reply(packed) {
        settle(reason, outcome);
    }
}

/// One `WM_INPUT`: `wparam` says whether this process had the foreground when the input came
/// (`GET_RAWINPUT_CODE_WPARAM` is `RIM_INPUT`). Such a key went to one of this process's windows,
/// which Windows does not call the hook for, so it is not counted (`hook_watch::counts`); the
/// re-install line says how many of a run's keys were. Every physical key event, a key-up as much
/// as a key-down, may make the watch look at the window in front first
/// (`hook_watch::Place::looks_at_key`); only the key-downs are judged. Every physical key-up is
/// handed to the hotkeys' record of held keys (`super::windows::key_up_reported`).
fn on_raw_input(wparam: WPARAM, handle: HRAWINPUT) {
    // SAFETY: a RAWINPUT buffer on the stack, its size passed in and out; a keyboard report
    // fits (the union's largest member is the mouse's). Anything that does not fit is refused
    // by the call with (UINT)-1 and skipped.
    let (raw, got) = unsafe {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let got = GetRawInputData(
            handle,
            RID_INPUT,
            &mut raw as *mut RAWINPUT as *mut core::ffi::c_void,
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        );
        (raw, got)
    };
    if got == 0 || got == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD {
        return;
    }
    // SAFETY: the header says this is a keyboard report.
    let kb = unsafe { raw.data.keyboard };
    let device = !raw.header.hDevice.is_null();
    if !hook_watch::physical_key(device, kb.VKey, kb.MakeCode) {
        return;
    }
    let down = hook_watch::physical_down(device, kb.Flags, kb.VKey, kb.MakeCode);
    // The user's key-downs, for a landing of host.window.focus to end at (HW1): one atomic add for a
    // key that was not down already.
    crate::focus_landing::KEY_DOWNS.note(u32::from(kb.VKey), down);
    // The input's own timestamp, on the tick clock the hook's calls are stamped with — see
    // `hook_watch::event_time` for when it is not believed.
    // SAFETY: plain queries: the message being dispatched, and the tick clock.
    let time = unsafe { hook_watch::event_time(GetMessageTime() as u32, GetTickCount()) };
    if !down {
        // It ends the press the hotkeys' record holds for its key, the hook called for it or
        // not: it is not, for a key going to one of this process's windows or while it is out
        // of the chain, and this is then the only report of it. Before the watch's own state is
        // asked for, which this needs none of.
        super::windows::key_up_reported(u32::from(kb.VKey), time);
    }
    take_lost_reply();
    with_state(|s| {
        if down && s.session_refused.is_some() {
            s.keys_since_refusal += 1;
            if hook_watch::retry_at(s.keys_since_refusal) {
                retry_session(s);
            }
        }
        let Some(k) = s.keys.as_mut() else { return };
        let ours = hook_watch::to_this_process(wparam);
        // A switch the watch never heard of, or a move it could not ask for, is made up for here:
        // the window in front decides where the hook belongs before the key is judged.
        if k.place.looks_at_key(ours) {
            converge(k);
        }
        if !down {
            return;
        }
        let look = &mut k.look;
        // Not judged at all while the hook belongs out of the chain for one of this process's
        // windows.
        let Some(verdict) = k.place.key_down(&mut k.witness, time, last_hook_call(), || {
            hook_watch::counts(ours, || hook_can_see_now(look))
        }) else {
            return;
        };
        let now = Counted { at: time, entered: HOOK_ENTERED.load(Ordering::Relaxed), ours };
        if let Some(downs) = follow(&mut k.run, &mut k.last, verdict, now) {
            let reason = Reason::Missed { downs };
            k.asked = Some((reason, missed_run(&k.run)));
            request(k, reason);
        }
    });
}

/// What the witness's verdict on key-down `now` adds to the run of missed key-downs, following
/// the witness's own `prev` in `last`: every counted key becomes the one the next verdict judges,
/// and a key not counted changes nothing. The number of key-downs, when the verdict asks for a
/// re-install.
fn follow(run: &mut Run, last: &mut Option<Counted>, verdict: Verdict, now: Counted) -> Option<u32> {
    match verdict {
        Verdict::First | Verdict::Seen => *last = Some(now),
        Verdict::NotCounted => {}
        Verdict::Missed { streak } => {
            run.missed(streak, last.unwrap_or(now));
            *last = Some(now);
        }
        Verdict::Rehook { downs } => {
            run.missed(downs, last.unwrap_or(now));
            // The witness starts its count afresh: the next key-down is its first.
            *last = None;
            return Some(downs);
        }
    }
    None
}

/// What the re-install line says of the run of missed key-downs `run` that asks for it: read
/// now, on this thread, when the witness asks.
fn missed_run(run: &Run) -> hook_watch::MissedRun {
    // SAFETY: plain queries; GetClassNameW reads the class of a window of any process without
    // sending it a message, and is given its buffer's length.
    let front = unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        if fg.is_null() || GetWindowThreadProcessId(fg, &mut pid) == 0 {
            None
        } else {
            let mut buf = [0u16; 256];
            let n = GetClassNameW(fg, buf.as_mut_ptr(), buf.len() as i32);
            Some(hook_watch::FrontWindow {
                hwnd: fg as isize,
                class: String::from_utf16_lossy(&buf[..n.max(0) as usize]),
                exe: super::windows::process_exe(pid).unwrap_or_default(),
                pid,
                ours: pid == std::process::id(),
            })
        }
    };
    let entered = HOOK_ENTERED.load(Ordering::Relaxed);
    hook_watch::MissedRun {
        foreground: run.foreground,
        front,
        entered: entered.wrapping_sub(run.entered_at_first),
        entered_total: entered,
        first_at: run.first_at,
        last_call: last_hook_call(),
    }
}

/// A session change or a suspend/resume (`what`, for the log). Every one that means anything
/// took the keyboard somewhere the hook is not called, or brings it back from there, so what the
/// hook recorded as held is forgotten at each; a re-install is asked for where
/// [`hook_watch::on_session_change`] and [`hook_watch::on_power`] say so — but not while the hook
/// is out of the chain for one of this process's windows, when it is installed afresh at the next
/// window of another program anyway (`hook_watch::Place::change`): the window in front is looked
/// at instead, and the hook goes back in now if it is another program's
/// (`hook_watch::Place::looks_at_change`).
///
/// With no hook installed (the hook's part not armed) there is nothing to install again, and
/// only the system event, pushed by the caller, remains.
fn on_change(change: Change, what: &str) {
    take_lost_reply();
    with_state(|s| {
        let State { keys, said_forgot, .. } = s;
        let Some(k) = keys.as_mut() else { return };
        let looks = k.place.looks_at_change(change);
        let change = k.place.change(change);
        if change != Change::Nothing {
            forget_out_of_sight(said_forgot, what);
        }
        match change {
            Change::Rehook(reason) => {
                k.witness.restart();
                request(k, reason);
            }
            Change::Restart => k.witness.restart(),
            Change::Nothing => {}
        }
        // The keyboard is back while the hook is out, and the window in front may be another
        // program's by now, its foreground event never heard here: the hook goes back in for it.
        if looks {
            converge(k);
        }
    });
}

/// Asks the hook's thread to install the hook again.
///
/// While a request is on its way, another one for a session change adds nothing (a remote
/// connect and the unlock that follows it come together). One from the witness is posted all
/// the same: it comes only after the bar, raised by the request before it, has been reached
/// again, so a reply that went missing costs one round of missed key-downs, never the feature —
/// and a second swap does no harm. That the reply is overdue is said once.
fn request(s: &mut Keys, reason: Reason) {
    if let Some(asked) = s.pending {
        if !matches!(reason, Reason::Missed { .. }) {
            return;
        }
        if !s.said_unanswered {
            s.said_unanswered = true;
            crate::logging::line(
                "keys",
                &format!(
                    "the keyboard hook's thread has not answered the request to install the hook \
                     again ({}), and the hook has missed more key-downs since; asked again. If \
                     no \"installed again\" line follows, that thread is not being scheduled, or \
                     is stuck",
                    asked.words()
                ),
            );
        }
    }
    let tid = HOOK_THREAD.load(Ordering::SeqCst);
    // SAFETY: a thread message to the hook's thread, which has a queue (it pumps one).
    let posted = tid != 0 && unsafe { PostThreadMessageW(tid, WM_APP_REHOOK, reason.encode(), 0) } != 0;
    if posted {
        if s.pending.is_none() {
            s.said_unanswered = false;
        }
        s.pending = Some(reason);
        s.place.posted();
    } else if !s.said_post_failed {
        s.said_post_failed = true;
        // SAFETY: plain error query.
        let err = unsafe { GetLastError() };
        crate::logging::line(
            "keys",
            &format!(
                "could not ask the keyboard hook's thread to install the hook again ({}): \
                 PostThreadMessageW error {err}",
                reason.words()
            ),
        );
    }
}

fn on_rehooked(wparam: WPARAM, lparam: LPARAM) {
    match (Reason::decode(wparam), Outcome::decode(lparam)) {
        (Some(reason), Some(outcome)) => settle(reason, outcome),
        // Nothing posts one that does not decode; the request is answered all the same, so
        // the next one is not held back by it.
        _ => with_state(|s| {
            if let Some(k) = s.keys.as_mut() {
                k.pending = None;
            }
        }),
    }
}

/// A re-install's reply: the request is answered, the witness learns the outcome, and the line
/// is written; then the watch looks at the window in front again ([`converge`]), which may want
/// the hook elsewhere by now. A move's goes to [`settle_move`].
fn settle(reason: Reason, outcome: Outcome) {
    if matches!(reason, Reason::Out | Reason::Back) {
        settle_move(reason, outcome);
        return;
    }
    // SAFETY: reads the tick clock.
    let now = unsafe { GetTickCount() };
    let by_witness = matches!(reason, Reason::Missed { .. });
    let mut needed = hook_watch::MISSES_TO_REHOOK;
    let mut run = None;
    with_state(|s| {
        let Some(k) = s.keys.as_mut() else { return };
        k.pending = None;
        k.said_unanswered = false;
        k.witness.rehooked(by_witness, outcome.installed(), now);
        needed = k.witness.needed();
        if k.asked.as_ref().is_some_and(|(asked, _)| *asked == reason) {
            run = k.asked.take().map(|(_, run)| run);
        }
    });
    let mut text = hook_watch::line(reason, outcome, run.as_ref());
    if needed != hook_watch::MISSES_TO_REHOOK {
        // Only after a re-install the witness asked for, or a failed one: say how long the
        // next one takes, so a log with several of them in a row reads as the back-off it is.
        text.push_str(&format!(
            ". Until the hook is called again, the next re-install for missed keys takes {needed} \
             of them in a row"
        ));
    }
    crate::logging::line("keys", &text);
    with_state(|s| {
        if let Some(k) = s.keys.as_mut() {
            converge(k);
        }
    });
}

/// A move's reply ([`converge`]): the line is written, naming the window the move was asked
/// for, and the watch looks at the window in front again, which may have changed sides while the
/// move was on its way. Back in the chain, the witness starts its count afresh, and a hook that
/// could not be put back raises the bar as a failed re-install for a resume does
/// (`Witness::rehooked`).
///
/// A re-install still marked pending is answered with it. The hook's thread takes the requests in
/// order, so one asked before the move has been answered by now, and if its reply is still not
/// here it was lost — [`LOST_REPLY`] holds one, and a move's can take its place — and would hold
/// back every re-install for a resume or an unlock after it. One asked after a move back and not
/// answered yet is only marked answered early: a session change meanwhile asks again, and a
/// second swap does no harm. Its own reply still writes its line.
fn settle_move(reason: Reason, outcome: Outcome) {
    // SAFETY: reads the tick clock.
    let now = unsafe { GetTickCount() };
    let mut asked = None;
    with_state(|s| {
        let Some(k) = s.keys.as_mut() else { return };
        k.pending = None;
        k.said_unanswered = false;
        if let Some(i) = k.moves.iter().position(|(asked, _, _)| *asked == reason) {
            asked = k.moves.remove(i).map(|(_, w, after)| (w, after));
        }
        if reason == Reason::Back {
            k.witness.rehooked(false, outcome.installed(), now);
        }
    });
    let (window, after) = asked.unwrap_or_else(|| ("a window no longer known".to_string(), String::new()));
    crate::logging::line("keys", &hook_watch::move_line(reason, outcome, &window, &after));
    with_state(|s| {
        if let Some(k) = s.keys.as_mut() {
            converge(k);
        }
    });
}

/// Whether the hook could have seen a key pressed now: the keyboard is on our desktop, and the
/// window in front belongs to a process no higher than ours (see `hook_watch::hook_sees`).
/// Asked only while the hook looks as if it missed a key, and not for a key raw input reported
/// as gone to this process (`hook_watch::counts`).
fn hook_can_see_now(look: &mut Look) -> bool {
    if !input_desktop_is(look.desktop.as_deref()) {
        return false;
    }
    // SAFETY: a plain query.
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_null() {
        return false;
    }
    match process_of_window(look, fg as isize) {
        Some((_, level)) => hook_watch::hook_sees(look.own_level, level),
        None => false,
    }
}

/// The process a window belongs to and its integrity level: `None` when the window has no
/// process (it is gone), a level of `None` when it could not be read. The last window asked
/// about is remembered with its process, so the witness asking again and again while the same
/// window stays in front costs one query.
fn process_of_window(look: &mut Look, window: isize) -> Option<(u32, Option<u32>)> {
    let mut pid = 0u32;
    // SAFETY: a plain query; it validates the handle.
    if unsafe { GetWindowThreadProcessId(window as HWND, &mut pid) } == 0 {
        return None;
    }
    Some(match look.cache {
        Some((w, p, level)) if w == window && p == pid => (pid, level),
        _ => {
            let level = level_of_pid(pid);
            look.cache = Some((window, pid, level));
            (pid, level)
        }
    })
}

/// Whether the desktop that has the keyboard is `ours`. The lock screen and the secure desktop
/// of a UAC prompt cannot even be opened from here, which answers no as well.
fn input_desktop_is(ours: Option<&[u16]>) -> bool {
    let Some(ours) = ours else {
        return false;
    };
    // SAFETY: the handle is checked and closed; the name is read into a buffer of ours.
    unsafe {
        let input: HDESK = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if input.is_null() {
            return false;
        }
        let name = desktop_name(input);
        CloseDesktop(input);
        name.as_deref() == Some(ours)
    }
}

/// A desktop's name, as UTF-16 without the terminator.
unsafe fn desktop_name(desktop: HDESK) -> Option<Vec<u16>> {
    if desktop.is_null() {
        return None;
    }
    let mut buf = [0u16; 128];
    let mut needed = 0u32;
    let ok = GetUserObjectInformationW(
        desktop as HANDLE,
        UOI_NAME,
        buf.as_mut_ptr() as *mut core::ffi::c_void,
        (buf.len() * 2) as u32,
        &mut needed,
    );
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(buf[..len].to_vec())
}

/// The integrity level of process `pid` ([`process_level`]), `None` when it could not be read.
/// Also a click's check of the window it is made into (click_win.rs, `higher_rights`).
pub(super) fn level_of_pid(pid: u32) -> Option<u32> {
    // SAFETY: the handle is checked and closed. PROCESS_QUERY_LIMITED_INFORMATION is granted
    // for an elevated process of the same user as well; for a protected or a system process it
    // may not be, and then the level is unknown and the key is not counted.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let level = process_level(process);
        CloseHandle(process);
        level
    }
}

/// The RID of a process's mandatory integrity label: 0x1000 low, 0x2000 medium, 0x2010 medium
/// with UIAccess, 0x3000 high, 0x4000 system.
pub(super) unsafe fn process_level(process: HANDLE) -> Option<u32> {
    let mut token: HANDLE = std::ptr::null_mut();
    if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
        return None;
    }
    // A TOKEN_MANDATORY_LABEL and the SID it points to; a SID is at most 68 bytes.
    let mut buf = [0u64; 16];
    let mut got = 0u32;
    let ok = GetTokenInformation(
        token,
        TokenIntegrityLevel,
        buf.as_mut_ptr() as *mut core::ffi::c_void,
        std::mem::size_of_val(&buf) as u32,
        &mut got,
    );
    CloseHandle(token);
    if ok == 0 {
        return None;
    }
    let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
    let sid = label.Label.Sid;
    if sid.is_null() {
        return None;
    }
    let count = *GetSidSubAuthorityCount(sid);
    if count == 0 {
        return None;
    }
    Some(*GetSidSubAuthority(sid, count as u32 - 1))
}

/// Whether a process's token holds UIAccess, with which its input reaches a process of higher
/// rights (`TokenUIAccess`). `false` when it could not be read.
pub(super) unsafe fn process_ui_access(process: HANDLE) -> bool {
    let mut token: HANDLE = std::ptr::null_mut();
    if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
        return false;
    }
    let mut ui_access = 0u32;
    let mut got = 0u32;
    let ok = GetTokenInformation(
        token,
        TokenUIAccess,
        (&mut ui_access as *mut u32).cast(),
        std::mem::size_of::<u32>() as u32,
        &mut got,
    );
    CloseHandle(token);
    ok != 0 && ui_access != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reading this process's own level and desktop touches no window, no input and no other
    /// process — the parts of the watch that can run headless. The level of an ordinary test
    /// process is medium or, in an elevated shell, high.
    #[test]
    fn this_process_has_a_level_and_a_desktop() {
        let (level, desktop) = unsafe {
            (process_level(GetCurrentProcess()), desktop_name(GetThreadDesktop(GetCurrentThreadId())))
        };
        let level = level.expect("the integrity level of this process");
        assert!((0x1000..=0x4000).contains(&level), "{level:#x}");
        let desktop = desktop.expect("the name of this thread's desktop");
        assert!(!desktop.is_empty());
        assert!(hook_watch::hook_sees(Some(level), level_of_pid(std::process::id())));
    }

    /// The four registrations the watch makes, on a message-only window of the test's own —
    /// invisible, never focusable — and each taken back at once. Nothing is read: no message
    /// of this thread is ever retrieved, so not one key of whoever is at the machine is seen.
    /// What it proves is that the structures, flags and sizes are ones Windows accepts, which
    /// otherwise shows only as a "NO (error …)" in a running application's log.
    #[test]
    fn the_watch_registrations_are_accepted() {
        use windows_sys::Win32::System::RemoteDesktop::WTSUnRegisterSessionNotification;
        use windows_sys::Win32::UI::Input::RIDEV_REMOVE;
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

        let hwnd = create_window();
        assert!(!hwnd.is_null(), "a message-only window");
        assert_eq!(register_raw_input(hwnd), Ok(()));
        let remove = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: std::ptr::null_mut(),
        };
        // SAFETY: one valid structure; RIDEV_REMOVE with no target, as the call requires.
        let removed =
            unsafe { RegisterRawInputDevices(&remove, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) };
        assert_ne!(removed, 0, "the raw input registration taken back");
        // The session notification needs the Remote Desktop services, which a CI machine may
        // not run; its refusal is what the watch retries on key-downs, so only an accepted one
        // is taken back here.
        if register_session(hwnd).is_ok() {
            // SAFETY: the window registered just above.
            unsafe { WTSUnRegisterSessionNotification(hwnd) };
        }
        // The suspend/resume callback: WATCH_HWND is 0 in a test, so a notification that did
        // arrive would post nothing.
        assert_eq!(register_power(), Ok(()));
        // The foreground events: delivered only while this thread waits for messages, which it
        // never does, and taken back at once.
        let events = register_foreground().expect("an out-of-context foreground hook");
        // SAFETY: the hook registered just above, on this thread.
        assert_ne!(unsafe { windows_sys::Win32::UI::Accessibility::UnhookWinEvent(events) }, 0);
        // SAFETY: our own window, on this thread.
        unsafe { DestroyWindow(hwnd) };
    }

    /// The run of missed key-downs begins at the first key the hook did not see — the key before
    /// the one the witness first found it silent at — so the line measures the hook's last call
    /// against that key, and counts the foreground and the hook's entries from it. A key that went
    /// to this process is never counted, so only that first key can be one: here it is, judged
    /// seen by the key before it.
    #[test]
    fn the_missed_run_begins_at_the_first_key_the_hook_did_not_see() {
        let mut witness = Witness::default();
        let (mut run, mut last, mut downs) = (Run::default(), None, None);
        // The hook was last called at 8000, for the key at 7990; then it is called no more.
        let call = Some(8_000);
        for (at, entered, ours) in
            [(7_990, 100, false), (10_000, 101, true), (15_000, 102, false), (16_000, 103, false), (17_000, 104, false)]
        {
            let verdict = witness.key_down(at, call, || hook_watch::counts(ours, || true));
            downs = downs.or(follow(&mut run, &mut last, verdict, Counted { at, entered, ours }));
        }
        assert_eq!(downs, Some(3), "three missed key-downs ask for a re-install");
        assert_eq!(run.first_at, 10_000, "the first key the hook did not see, not the next one");
        assert_eq!(run.entered_at_first, 101);
        assert_eq!(run.foreground, 1, "of the three missed keys, 10000, 15000 and 16000, the first");
        assert!(last.is_none(), "the count starts afresh");
    }

    /// The plumbing around `MenuPopups` and `LateKeys`, which cannot run here: the menu events
    /// follow the popups by window, every foreground event settles a menu none of whose popups is
    /// shown, and the timer a kept late key-down asks for comes back to say it.
    #[test]
    fn menus_are_settled_at_each_foreground_event_and_kept_late_keys_said_by_the_timer() {
        const FILE: &str = include_str!("hook_watch_thread.rs");
        let tests = FILE.find("#[cfg(test)]\nmod tests {").unwrap();
        let src = &FILE[..tests];
        let at = src.find("unsafe extern \"system\" fn foreground_changed(").unwrap();
        let fg = &src[at..at + src[at..].find("\n}\n").unwrap()];
        assert!(fg.contains("catch_unwind(|| {\n        settle_menus();"), "{fg}");
        assert!(src.contains("popups.popup_start(hwnd as isize, popup_shown)"));
        assert!(src.contains("popups.popup_end(hwnd as isize)"));
        assert!(src.contains("SetTimer(hwnd, LATE_TIMER, ms, None)"));
        let timer = "WM_TIMER if wparam == LATE_TIMER =>";
        assert_eq!(src.matches(timer).count(), 2, "handled, and answered 0");
        assert!(src.contains("WM_TIMER if wparam == LATE_TIMER => late_keys_due(),"));
    }

    /// The plumbing around `hook_watch::Place`, which cannot run here: the foreground and focus
    /// events, every answer of the hook's thread and every physical key, its key-up included, look
    /// at the window in front now (`converge`, by `GetForegroundWindow`), never at the window an
    /// event names; and the hook's thread says where the hook is before it answers, so a lost
    /// answer leaves the watch nothing to wait for.
    #[test]
    fn every_look_is_at_the_window_in_front_now() {
        const FILE: &str = include_str!("hook_watch_thread.rs");
        let src = &FILE[..FILE.find("#[cfg(test)]\nmod tests {").unwrap()];
        let body = |name: &str| {
            let at = src.find(name).unwrap_or_else(|| panic!("{name}"));
            &src[at..at + src[at..].find("\n}\n").unwrap()]
        };
        assert!(body("fn converge(k: &mut Keys)").contains("let Some((hwnd, pid, ours)) = front_now() else"));
        assert!(body("fn front_now()").contains("let (front, pid) = front_window();"));
        assert!(body("fn front_window()").contains("GetForegroundWindow()"));
        for f in [
            "unsafe extern \"system\" fn foreground_changed(",
            "unsafe extern \"system\" fn focus_changed(",
            "fn settle(",
            "fn settle_move(",
            "fn on_raw_input(",
            "fn arm_keys(",
        ] {
            assert!(body(f).contains("converge(k);"), "{f} looks");
        }
        assert!(src.contains("let focus = register_focus().map(|_| ());"), "the focus events are armed");
        let fg = body("unsafe extern \"system\" fn foreground_changed(");
        assert!(
            fg.find("k.place.foreground_event();").unwrap() < fg.find("converge(k);").unwrap(),
            "a window coming to the front asks again for a move that could not be made"
        );
        assert_eq!(src.matches("place.foreground_event()").count(), 1, "only there");
        let raw = body("fn on_raw_input(");
        assert!(raw.find("hook_watch::physical_key(").unwrap() < raw.find("converge(k);").unwrap());
        let judged = raw.find("if !down {\n            return;\n        }").unwrap();
        assert!(raw.find("converge(k);").unwrap() < judged, "a key-up looks too");
        let report = body("pub(super) fn report(");
        assert!(report.find("HOOK_AT.store(").unwrap() < report.find("PostMessageW(").unwrap());
    }

    /// Every physical key-up raw input reports reaches the hotkeys' record of held keys, which the
    /// test cannot drive here: the only report of a key-up the hook was not called for, in one of
    /// this process's windows or while the hook is out of the chain. Before the watch's state is
    /// borrowed, which can refuse (`with_state`) and which the key-up needs none of; and the
    /// record's judging of `RegisterHotKey` presses waits for the raw input registration.
    #[test]
    fn every_physical_key_up_reaches_the_hotkeys_record() {
        const FILE: &str = include_str!("hook_watch_thread.rs");
        let src = &FILE[..FILE.find("#[cfg(test)]\nmod tests {").unwrap()];
        let at = src.find("fn on_raw_input(").unwrap();
        let raw = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let up = raw.find("if !down {").unwrap();
        let handed = raw.find("super::windows::key_up_reported(u32::from(kb.VKey), time);").unwrap();
        assert!(raw.find("hook_watch::physical_key(").unwrap() < up, "physical keys only");
        assert!(up < handed && handed < up + raw[up..].find("\n    }\n").unwrap(), "each key-up");
        assert!(handed < raw.find("with_state(|s| {").unwrap(), "whatever the watch's state");
        let at = src.find("fn arm_keys(").unwrap();
        let arm = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let registered = arm.find("let raw = register_raw_input(hwnd);").unwrap();
        let from_now = arm.find("if raw.is_ok() {").unwrap();
        assert!(registered < from_now);
        assert!(arm[from_now..].starts_with(
            "if raw.is_ok() {\n        // Every physical key-up reaches the hotkeys' record from now on (`on_raw_input`).\n        super::windows::key_ups_reported_from_now();"
        ));
    }

    #[test]
    fn the_hook_call_record_starts_empty_and_never_reads_as_empty_again() {
        assert_eq!(call_of_record(0), None, "never called");
        // A call at tick 0 — a real tick, once every 49.7 days — is still a call.
        assert_eq!(call_of_record(record_of_call(0)), Some(1));
        assert_eq!(call_of_record(record_of_call(u32::MAX)), Some(u32::MAX));
        assert_eq!(call_of_record(record_of_call(1_000)), Some(1_001));
    }
}
