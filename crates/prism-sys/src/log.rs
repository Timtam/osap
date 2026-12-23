//! What prism itself logs.
//!
//! In this version that is the only place some failures appear at all. A speech engine takes a
//! line, answers success, and says it on a thread of its own; when synthesising or playing it
//! fails there, `speak` has long returned, and prism's log is where the reason goes. Its threshold
//! starts at "nothing", so without [`listen`] a lost line leaves no trace.

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::OnceLock;

use crate::sys;

/// How serious prism calls a message. The levels below a warning are never asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Warning,
    Error,
}

/// Where a message goes: how serious it is, the part of prism it comes from (`OneCore`, `SAPI`,
/// or `prism` for the library itself), and the message.
pub type Handler = fn(Level, &str, &str);

static HANDLER: OnceLock<Handler> = OnceLock::new();

/// Sends prism's warnings and errors to `handler` from now on. The first handler given in a
/// process stays; a later call changes nothing.
///
/// Call it before the first [`Context::open`](crate::Context::open), so that a failure in the
/// first engine is heard.
///
/// The handler runs on a thread prism keeps for its log, not on the one the failure happened on,
/// and a moment after it. It must not call into prism. A panic in it is caught here and goes no
/// further than the panic hook: unwinding into C++ would end the process.
///
/// Prism also reads an environment variable of its own, `PRISM_LOG`, when the first library is
/// opened, and then writes to the standard error stream instead. A screen reader reads the console
/// it is in, so that must not happen in this application: every opening asks for the handler here
/// again, after prism has looked at the variable.
pub fn listen(handler: Handler) {
    let _ = HANDLER.set(handler);
    ask_for_messages();
}

/// Points prism's log at the handler, when there is one. Cheap: a lock nobody holds for long, and
/// an atomic store.
pub(crate) fn ask_for_messages() {
    if HANDLER.get().is_none() {
        return;
    }
    // SAFETY: the function below lives as long as the process and accepts any user data, which is
    // unused; both calls may be made from any thread.
    unsafe {
        sys::prism_set_log_handler(sys::PrismLogHandler {
            fn_: Some(receive),
            userdata: std::ptr::null_mut(),
        });
        sys::prism_set_log_level(sys::PrismLogLevel_PRISM_LOG_LEVEL_WARN);
    }
}

/// What prism calls.
unsafe extern "C" fn receive(
    _userdata: *mut c_void,
    level: sys::PrismLogLevel,
    source: *const c_char,
    message: *const c_char,
) {
    let level = match level {
        sys::PrismLogLevel_PRISM_LOG_LEVEL_WARN => Level::Warning,
        sys::PrismLogLevel_PRISM_LOG_LEVEL_ERROR => Level::Error,
        // Below the threshold, so not expected.
        _ => return,
    };
    let _ = std::panic::catch_unwind(|| {
        let Some(handler) = HANDLER.get() else { return };
        // SAFETY: prism hands over two NUL-terminated strings that live until this returns.
        let (source, message) = unsafe { (text(source), text(message)) };
        handler(level, &source, &message);
    });
}

/// # Safety
/// `ptr` is null, or a NUL-terminated string that outlives the result.
unsafe fn text<'a>(ptr: *const c_char) -> std::borrow::Cow<'a, str> {
    if ptr.is_null() {
        return "".into();
    }
    // SAFETY: the caller's.
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy()
}

/// Writes a message through prism's own log, as its backends do.
///
/// For tests. None of prism's real errors can be provoked on every machine, and this one takes the
/// same way to the handler as they do.
pub fn write(level: Level, source: &str, message: &str) {
    let level = match level {
        Level::Warning => sys::PrismLogLevel_PRISM_LOG_LEVEL_WARN,
        Level::Error => sys::PrismLogLevel_PRISM_LOG_LEVEL_ERROR,
    };
    let (Ok(source), Ok(message)) = (CString::new(source), CString::new(message)) else {
        return;
    };
    // SAFETY: two NUL-terminated strings that outlive the call, which copies them.
    unsafe { sys::prism_log(level, source.as_ptr(), message.as_ptr()) };
}
