//! The COM apartment a prism library lives in.
//!
//! Prism decided this itself up to 0.18.2: `prism_init` made the calling thread a single-threaded
//! apartment and `prism_shutdown` left it. Since 0.18.3 it leaves the thread alone and only keeps
//! the process's multithreaded apartment alive while a backend exists. For us the first of the
//! two was worth keeping, and it is not a detail.
//!
//! JAWS registers its interface as `ThreadingModel=Apartment`. An object like that is created on
//! the calling thread when that thread is a single-threaded apartment. Anywhere else COM creates
//! it on a thread of its own that **the whole process shares**, and hands the caller a proxy. The
//! speech layer runs one library per thread so that a call into a hung screen reader costs that
//! thread and no other; on a shared thread one hung JAWS call would block every later question to
//! JAWS from every library in the process, the search for a screen reader among them.
//!
//! So [`crate::Context::open`] enters the apartment, and the thread leaves it when the library and
//! every backend opened from it are gone.

use std::marker::PhantomData;
use std::sync::Once;

use windows_sys::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows_sys::Win32::System::Com::{
    CoIncrementMTAUsage, CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    COINIT_SPEED_OVER_MEMORY,
};

/// This thread's stay in a single-threaded apartment, ended when the value is dropped.
///
/// Not `Send`: COM counts entries per thread, so the leaving has to happen on the thread that
/// entered.
pub(crate) struct Apartment {
    /// Whether this value entered, and so has to leave.
    entered: bool,
    _not_send: PhantomData<*const ()>,
}

impl Apartment {
    /// Makes the calling thread a single-threaded apartment, or `None` when COM will not start on
    /// it at all (out of memory, by its documentation).
    ///
    /// A thread that already is one enters it a second time, which COM counts. A thread that
    /// somebody made part of the multithreaded apartment stays there: COM refuses to change it,
    /// the library works all the same, and only the shared JAWS thread described above comes back.
    /// No thread of this application that opens prism is one.
    pub(crate) fn enter() -> Option<Self> {
        keep_com_running();
        // The flags prism used until 0.18.2.
        let model = (COINIT_APARTMENTTHREADED | COINIT_SPEED_OVER_MEMORY) as u32;
        // SAFETY: the reserved pointer has to be null, and the call has no other precondition.
        let result = unsafe { CoInitializeEx(std::ptr::null(), model) };
        // Both successes, S_OK and S_FALSE, are an entry to be paired with an exit.
        let entered = result >= 0;
        if entered || result == RPC_E_CHANGED_MODE {
            Some(Self { entered, _not_send: PhantomData })
        } else {
            None
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.entered {
            // SAFETY: pairs the successful CoInitializeEx above, on the same thread, which this
            // type not being `Send` guarantees.
            unsafe { CoUninitialize() };
        }
    }
}

/// Keeps COM running in this process from now until it ends.
///
/// Leaving the last apartment of a process shuts COM down: it unloads the libraries behind every
/// object, while C++/WinRT, inside prism's OneCore backend, goes on holding the factories it
/// cached. The next question to OneCore then called into memory that was gone, which is how a
/// second library ended the process with an access violation up to 0.18.2. Prism holds the
/// multithreaded apartment open while a backend exists; between two libraries nothing does. So
/// this takes one hold of its own, once, before the first library, and never gives it back.
///
/// What a thread without an apartment notices is that COM calls on it work, as part of the
/// multithreaded apartment, where they would have failed with `CO_E_NOTINITIALIZED`.
fn keep_com_running() {
    static HELD: Once = Once::new();
    HELD.call_once(|| {
        let mut cookie = std::ptr::null_mut();
        // The result is not needed. The call fails for want of memory only, and prism's own hold
        // then still covers the time a backend is open.
        // SAFETY: the cookie outlives the call. It is what giving the hold back would need, so
        // letting it go is what makes the hold last.
        let _ = unsafe { CoIncrementMTAUsage(&mut cookie) };
    });
}
