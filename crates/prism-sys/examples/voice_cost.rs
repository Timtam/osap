//! What a speech engine costs while it is open and says nothing: how long it takes to open, and
//! whether it keeps the computer awake.
//!
//! It never speaks. The numbers in `docs/prism-speech-design.md` come from it.
//!
//! ```text
//! cargo run -p prism-sys --example voice_cost -- <what to do, in order>
//!
//!   state <seconds>    what keeps the system awake, watched for that long
//!   awake <seconds>    the same with a request of this program's own in force, which shows that
//!                      such a request can be seen at all
//!   open <engine>      open it and say how long that took
//!   ask <backend>      ask whether it could speak, without opening it
//!   close              close everything open
//!   beside <reader>    open a second library with that screen reader on a thread of its own, as
//!                      the application does, and keep both
//!   mta                put this thread into the multithreaded apartment first, as a thread that
//!                      does not belong to prism would be; only as the first word
//! ```
//!
//! `voice_cost state 10 open OneCore state 30 close state 10` is the measurement.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    let mut words = std::env::args().skip(1).peekable();
    if words.peek().map(String::as_str) == Some("mta") {
        words.next();
        use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        // SAFETY: the first COM call of this thread, never paired: the process ends with it.
        let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
        println!("this thread is in the multithreaded apartment ({hr:#x})");
    }
    prism_sys::log::listen(|level, source, message| println!("  prism, {level:?}: {source}: {message}"));
    let began = std::time::Instant::now();
    let ctx = prism_sys::Context::open().expect("prism did not start");
    println!("the library: {:.1?}", began.elapsed());
    let mut open = Vec::new();
    while let Some(word) = words.next() {
        let mut value = || words.next().unwrap_or_else(|| panic!("{word} needs a value"));
        match word.as_str() {
            "state" => windows::watch("", value().parse().expect("seconds")),
            "awake" => {
                windows::keep_awake(true);
                windows::watch(" with a request of our own", value().parse().expect("seconds"));
                windows::keep_awake(false);
            }
            "open" => {
                let name = value();
                let began = std::time::Instant::now();
                let opened = ctx.open_backend(&name);
                let took = began.elapsed();
                match opened {
                    Ok(backend) => {
                        println!("open {name}: {took:.0?}");
                        open.push(backend);
                    }
                    Err(why) => println!("open {name}: {why} after {took:.0?}"),
                }
            }
            "ask" => {
                let name = value();
                let began = std::time::Instant::now();
                let there = ctx.is_available(&name);
                println!("ask {name}: {there} after {:.1?}", began.elapsed());
            }
            "close" => {
                let began = std::time::Instant::now();
                let n = open.len();
                open.clear();
                println!("close {n}: {:.0?}", began.elapsed());
            }
            "beside" => {
                let name = value();
                let (done, wait) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let ctx = prism_sys::Context::open().expect("prism did not start");
                    let reader = ctx.open_backend(&name).map(|_| ()).map_err(|e| e.to_string());
                    done.send(format!("beside, {name}: {reader:?}")).expect("the main thread");
                    loop {
                        std::thread::park();
                    }
                });
                println!("{}", wait.recv().expect("the other thread"));
            }
            other => panic!("{other}? See the head of this file."),
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Power::{
        CallNtPowerInformation, SetThreadExecutionState, SystemExecutionState, ES_CONTINUOUS,
        ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    };

    /// What the whole system is kept awake for right now, as the `ES_` flags; needs no
    /// administrator.
    fn state() -> u32 {
        let mut flags = 0u32;
        // SAFETY: no input, and an output buffer of the size named.
        let status = unsafe {
            CallNtPowerInformation(
                SystemExecutionState,
                std::ptr::null(),
                0,
                (&mut flags as *mut u32).cast(),
                size_of::<u32>() as u32,
            )
        };
        assert_eq!(status, 0, "the execution state could not be read ({status:#x})");
        flags
    }

    pub fn watch(note: &str, seconds: u64) {
        let until = Instant::now() + Duration::from_secs(seconds);
        let (mut looks, mut system, mut display) = (0u32, 0u32, 0u32);
        // The changes too, since a request that comes and goes is somebody else's.
        let mut changes = Vec::new();
        let began = Instant::now();
        while Instant::now() < until {
            let now = state();
            looks += 1;
            system += u32::from(now & ES_SYSTEM_REQUIRED != 0);
            display += u32::from(now & ES_DISPLAY_REQUIRED != 0);
            if changes.last().is_none_or(|(_, last)| *last != now) {
                changes.push((began.elapsed().as_millis(), now));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let steps: Vec<String> =
            changes.iter().take(12).map(|(at, flags)| format!("{at} ms {flags:#x}")).collect();
        println!(
            "state for {seconds} s{note}: system required in {system} of {looks} looks, display \
             required in {display}; {}{}",
            steps.join(", "),
            if changes.len() > 12 { ", …" } else { "" }
        );
    }

    pub fn keep_awake(on: bool) {
        // SAFETY: a request of this thread's own, which ends with it at the latest.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | if on { ES_SYSTEM_REQUIRED } else { 0 }) };
    }
}
