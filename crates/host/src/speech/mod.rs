//! Where what the overlay says comes out.
//!
//! One place, because the choice of voice is not the caller's business: a control announces
//! itself, and something else decides whether that reaches a screen reader's own queue or a
//! second synthesiser talking over it.
//!
//! Both platforms have the same shape: a preferred path that reaches the user's own screen
//! reader — prism on Windows, VoiceOver on macOS — and behind it a plain synthesiser for
//! when the preferred one is not there or has stopped answering. The preferred path is
//! preferred because it speaks in the user's voice, at their rate, into their reading order,
//! and on their braille display, which nothing else can do.
//!
//! Most of the design here is about the second half: a preferred path that can fail has to
//! fail **loudly into the fallback** rather than quietly into silence. So a line the screen
//! reader turns down comes back through [`Speech::pump`] and is said the other way, once,
//! rather than being lost — because a screen reader that goes quiet without explanation is
//! worse than one that says the wrong thing.

#[cfg(target_os = "macos")]
mod avspeech;
#[cfg(target_os = "macos")]
mod voiceover;
#[cfg(windows)]
mod fallback;
/// How soon a screen reader that turned us down is tried again: prism's schedule, which the
/// VoiceOver path keeps as well. Pure; see the file.
#[cfg(any(windows, target_os = "macos", test))]
mod pace;
#[cfg(windows)]
mod prism;
/// What prism itself reports, in our log.
#[cfg(windows)]
pub(crate) mod prism_log;
/// Which lines, waiting or come back, are still worth saying. Pure; see the file.
#[cfg(windows)]
mod queue;
/// When the VoiceOver path is tried again after a refusal, and which refusals park it for the
/// session. Pure, so its tests run where `cargo test` runs; see the file.
#[cfg(any(target_os = "macos", test))]
mod vo_park;
/// Whether VoiceOver accepts AppleScript — "Allow VoiceOver to be controlled with AppleScript" —
/// how that is known, and what the transport does while it does not. Pure; see the file.
#[cfg(any(target_os = "macos", test))]
mod vo_script;

#[cfg(any(windows, target_os = "macos"))]
use std::cell::Cell;
#[cfg(any(windows, target_os = "macos"))]
use std::collections::HashMap;
#[cfg(any(windows, target_os = "macos"))]
use std::cell::RefCell;

use anyhow::Result;

#[cfg(any(windows, target_os = "macos"))]
use crate::errors::{speech as reasons, HostError};

/// What `use("voiceover")` names, and the one id on macOS that is a TRANSPORT rather than a
/// voice: it hands the line to the user's screen reader instead of choosing how to say it.
#[cfg(target_os = "macos")]
const VOICEOVER_ID: &str = "voiceover";

/// One thing that can speak, described without naming any platform's machinery.
///
/// The shape is what macOS has to fit into later, so nothing here is prism's: an `id` a
/// module can compare and store, a `name` meant to be SAID rather than parsed, whether it is
/// the user's own screen reader or a plain voice, and whether it could speak right now.
///
/// `id` is the only field with a stability promise. `name` is whatever the thing calls
/// itself and may change with the version of somebody's screen reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Engine {
    pub id: String,
    pub name: String,
    /// The user's own reader — their voice, their rate, their reading order, and their
    /// braille display. A plain voice is none of those things.
    pub screen_reader: bool,
    /// Whether it could speak right now. Not "is it installed": a screen reader that is not
    /// running cannot be spoken through, and saying otherwise would invite a module to pick
    /// something that will never answer.
    pub available: bool,
}

/// Why `id` is not in `engines`, the list as it stands: it has not been read yet (`not_ready`) — on
/// Windows the speech worker's first look, which lists every engine of this build; on macOS the
/// system voices, of which every Mac has some, VoiceOver alone being listed before they are read
/// — or no engine of this build has that id (`not_found`).
#[cfg(any(windows, target_os = "macos"))]
fn unlisted(id: &str, engines: &[Engine]) -> HostError {
    #[cfg(windows)]
    let known = !engines.is_empty() || !fallback::builds(id);
    #[cfg(target_os = "macos")]
    let known = engines.iter().any(|e| !e.screen_reader);
    if known {
        HostError::with(&reasons::NO_ENGINE, format!("no speech engine '{id}' in this build"))
    } else {
        HostError::of(&reasons::NOT_KNOWN_YET)
    }
}

pub struct Speech {
    /// The plain voice on macOS: AVFoundation directly, on a thread, built on first use.
    ///
    /// Replaced `tts`, and not to save a dependency — `tts` cannot reach Personal Voice, and
    /// a voice the user recorded of themselves is not a novelty to somebody who listens to a
    /// synthesiser all day. See `avspeech.rs`.
    #[cfg(target_os = "macos")]
    av: avspeech::AvSpeech,
    /// The plain voice on Windows: a prism speech engine opened in the background on a
    /// thread that cannot be wedged by the screen-reader path, since the moment it is needed
    /// is usually the moment that path has stopped answering.
    #[cfg(windows)]
    fallback: fallback::Fallback,
    /// Whether the plain voice was last told that a screen reader speaks, so that it hears of
    /// changes only.
    #[cfg(windows)]
    stand_by: Cell<bool>,
    /// The Windows screen reader. `RefCell` because re-arming after a failure replaces the
    /// whole worker: the backend it spoke through is dead, and prism's binding to it is
    /// fixed for the lifetime of the instance and never retried.
    #[cfg(windows)]
    prism: RefCell<prism::Prism>,
    /// When the ordinary way was last given a line that interrupts. What was handed over before it
    /// and comes back unsaid is not said any more (`queue::not_overtaken`).
    #[cfg(windows)]
    interrupted: Cell<Option<std::time::Instant>>,
    #[cfg(target_os = "macos")]
    vo: voiceover::VoiceOver,
    /// The switch as it was last seen, so ticking it again re-arms a path that had failed.
    #[cfg(any(windows, target_os = "macos"))]
    last_switch: Cell<bool>,
    /// The Personal Voice switch as it was last seen.
    ///
    /// Watched rather than wired to the checkbox, because the checkbox cannot reach here:
    /// `run_gui` is handed closures, not the host. A rising edge is the deliberate act this
    /// permission needs, and `pump` sees it on the next tick.
    #[cfg(target_os = "macos")]
    last_personal: Cell<bool>,
    /// Which way the last line went out, so a CHANGE can be logged without a line per line.
    ///
    /// 0 nothing yet, 1 VoiceOver, 2 the system voice. The tester reported a launch on which
    /// he heard nothing at all with "Speak through VoiceOver" on; from the log it was
    /// impossible to tell whether the line had gone to VoiceOver and vanished there, or gone
    /// to the system voice and been inaudible for some other reason. Those are different
    /// faults and this is the one bit that separates them.
    #[cfg(target_os = "macos")]
    last_route: Cell<u8>,
    /// Which engine each module VM has chosen for itself, by engine id.
    ///
    /// Keyed by the VM, because that is the unit the API can honestly promise. `host.speech`
    /// falls through to the VM owner rather than to the module that defined the code, so a
    /// choice made inside a shared framework belongs to whichever module inherited it — which
    /// is the module somebody installed and enabled, and therefore the right owner of the
    /// decision.
    #[cfg(any(windows, target_os = "macos"))]
    chosen: RefCell<HashMap<usize, String>>,
    /// One long-lived worker per chosen engine, shared by every VM that chose it.
    ///
    /// Never torn down: a module that chose a voice speaks through it for as long as it runs,
    /// and the first line after a pause must not wait for the engine to open again. The price is
    /// that the engine keeps an audio output running until the application ends (`fallback.rs`),
    /// which is why the plain voice, chosen by nobody, does not do this.
    #[cfg(windows)]
    voices: RefCell<HashMap<String, fallback::Fallback>>,
}

impl Speech {
    pub fn new() -> Result<Self> {
        let speech = Self {
            #[cfg(target_os = "macos")]
            av: avspeech::AvSpeech::new(),
            #[cfg(windows)]
            fallback: fallback::Fallback::new(),
            #[cfg(windows)]
            stand_by: Cell::new(false),
            #[cfg(windows)]
            prism: RefCell::new(prism::Prism::new()),
            #[cfg(windows)]
            interrupted: Cell::new(None),
            #[cfg(target_os = "macos")]
            vo: voiceover::VoiceOver::new(),
            #[cfg(target_os = "macos")]
            last_switch: Cell::new(crate::appcfg::voiceover_speech()),
            #[cfg(target_os = "macos")]
            last_route: Cell::new(0),
            // Seeded with the STORED value, so a switch that was already on when the
            // application started does not count as a rising edge and put a dialog up at
            // launch — which is the one thing this whole arrangement exists to avoid.
            #[cfg(target_os = "macos")]
            last_personal: Cell::new(crate::appcfg::personal_voice()),
            #[cfg(windows)]
            last_switch: Cell::new(crate::appcfg::screen_reader_speech()),
            #[cfg(any(windows, target_os = "macos"))]
            chosen: RefCell::new(HashMap::new()),
            #[cfg(windows)]
            voices: RefCell::new(HashMap::new()),
        };
        // With the setting on and VoiceOver up, whether VoiceOver accepts AppleScript is asked
        // now, before the first line: unticked, it would drop that line — the start-up
        // announcement — without a word (`vo_script.rs`).
        #[cfg(target_os = "macos")]
        if crate::appcfg::voiceover_speech() {
            speech.vo.note_pid(voiceover::running_pid());
        }
        Ok(speech)
    }

    /// Says `text` for a particular module VM, honouring whatever engine it chose.
    ///
    /// A choice that cannot speak — its engine gone, or one that would not open — falls through
    /// to the ordinary path rather than to silence. The module hears its own voice when it
    /// can and the user's when it cannot, which is the right way round. On Windows an engine still
    /// opening takes the line, and gives it back if the opening fails ([`Speech::pump`]).
    #[cfg(any(windows, target_os = "macos"))]
    pub fn say_for(&self, vm: usize, text: &str, interrupt: bool) {
        let chosen = self.chosen.borrow().get(&vm).cloned();
        if let Some(id) = chosen {
            #[cfg(windows)]
            {
                let taken = self.voices.borrow().get(&id).map(|v| v.say(text, interrupt));
                if taken == Some(fallback::Taken::Queued) {
                    return;
                }
                // What it gave back is older than this line, so it is said first; and not at all
                // if this line interrupts, which `say` notes and the next pass acts on.
                if !interrupt {
                    self.say_returned();
                }
            }
            // macOS needs no worker per voice, because the voice is a property of the
            // UTTERANCE rather than of the synthesiser: one thread says everything, in
            // whichever voice each line asks for. VoiceOver is the exception — it is a
            // different transport, not a different voice — so it goes the ordinary way.
            #[cfg(target_os = "macos")]
            {
                if id == VOICEOVER_ID {
                    let pid = voiceover::running_pid();
                    self.vo.note_pid(pid);
                    if pid.is_some() && self.vo.say(text, interrupt) {
                        return;
                    }
                } else if self.av.say(text, interrupt, Some(&id)) {
                    return;
                }
            }
        }
        self.say(text, interrupt);
    }

    /// Chooses the engine this module VM speaks through, or returns to the ordinary path.
    ///
    /// Refused when the engine is not there, with why (`host.speech.use`'s error value): no
    /// engine with that id in this build (`not_found`), the list not read yet (`not_ready`), or
    /// its screen reader not running (`unavailable`). Refusing is the honest answer: accepting
    /// and then quietly speaking somewhere else would be a control claiming what it cannot honour.
    ///
    /// On Windows the first line after a choice may wait for the engine to open: 0.13 s once an
    /// engine has been open in this process, and 4 to 5 s before (`fallback.rs`). That happens on
    /// the new voice's own thread, so nothing else waits with it, and the lines queue rather than
    /// being lost.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn use_engine(&self, vm: usize, id: Option<&str>) -> Result<(), HostError> {
        let Some(id) = id else {
            self.chosen.borrow_mut().remove(&vm);
            return Ok(());
        };
        let engines = self.engines();
        let Some(engine) = engines.iter().find(|e| e.id == id).cloned() else {
            return Err(unlisted(id, &engines));
        };
        if !engine.available {
            return Err(HostError::with(&reasons::NOT_RUNNING, format!("'{}' is not running", engine.name)));
        }
        #[cfg(windows)]
        self.voices
            .borrow_mut()
            .entry(engine.id.clone())
            .or_insert_with(|| fallback::Fallback::for_engine(&engine.name));
        // Nothing to ask for here, and an earlier draft asked in exactly the wrong place: it
        // requested authorisation when the chosen voice was already marked personal — but
        // macOS does not put a Personal Voice into `speechVoices()` UNTIL it is authorised,
        // so the condition could never be true and the feature was unreachable. The request
        // is a deliberate act by the user now, on the Personal Voice switch, and by the time
        // one appears in this list it is already usable.
        self.chosen.borrow_mut().insert(vm, engine.id);
        Ok(())
    }

    /// The engine this module VM chose, if it chose one.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn chosen_engine(&self, vm: usize) -> Option<String> {
        self.chosen.borrow().get(&vm).cloned()
    }

    /// Says `text`. `interrupt` drops whatever has not been said yet.
    /// Says where speech is going, but only when that changes.
    ///
    /// A line per line would bury the log — an overlay speaks on every focus step. A line per
    /// change is one at start-up and one whenever the answer moves, which is exactly the
    /// number of times it is news.
    #[cfg(target_os = "macos")]
    fn note_route(&self, route: u8, why: &str) {
        if self.last_route.replace(route) != route {
            crate::logging::line("speech", &format!("speech is going to {why}"));
        }
    }

    pub fn say(&self, text: &str, interrupt: bool) {
        #[cfg(target_os = "macos")]
        {
            let on = crate::appcfg::voiceover_speech();
            // Ticking the setting again asks for another try: a failure earlier in the
            // session parks the path, and this is the only way back without a restart.
            if on && !self.last_switch.replace(on) {
                self.vo.rearm();
            } else {
                self.last_switch.set(on);
            }
            // Asked here rather than on the worker, and asked EVERY time. `tell application
            // "VoiceOver"` starts VoiceOver if it is not running, and this setting is on by
            // default — so without this the first thing the overlay ever said would switch a
            // screen reader on for somebody who had not asked for one. Not a failure either:
            // VoiceOver can be started later in the session and this simply starts working.
            // Its process id also opens a path parked after a refusal, for a VoiceOver that has
            // started or restarted since (`vo_park.rs`), before this line is handed over.
            let pid = voiceover::running_pid();
            if on {
                self.vo.note_pid(pid);
            }
            let running = pid.is_some();
            if on && running && self.vo.say(text, interrupt) {
                self.note_route(1, "VoiceOver");
                return;
            }
            self.note_route(
                2,
                if !on {
                    "the system voice — \"Speak through VoiceOver\" is off"
                } else if !running {
                    "the system voice — the setting is on but VoiceOver is not running"
                } else if !self.vo.accepts_applescript() {
                    "the system voice — the setting is on and VoiceOver is running, but VoiceOver \
                     does not accept AppleScript (\"Allow VoiceOver to be controlled with \
                     AppleScript\" in VoiceOver Utility), so it would drop every line"
                } else {
                    "the system voice — the setting is on and VoiceOver is running, but the \
                     transport is parked after VoiceOver would not take a line"
                },
            );
        }
        #[cfg(windows)]
        {
            if interrupt {
                self.interrupted.set(Some(std::time::Instant::now()));
            }
            let on = crate::appcfg::screen_reader_speech();
            // Ticking the setting again asks for another try. Unlike VoiceOver's re-arm this
            // cannot simply raise a flag: the backend is dead and prism's binding to it is
            // fixed for the instance's lifetime, so the whole worker is replaced. `pump` watches
            // the same edge on every pass, so a tick with nothing said is seen too.
            if on && !self.last_switch.replace(on) {
                self.prism.borrow_mut().rearm();
            } else {
                self.last_switch.set(on);
            }
            // No "is it running" question first, unlike VoiceOver: that one exists only
            // because `tell application` STARTS VoiceOver. prism's NVDA backend probes an RPC
            // endpoint and starts nothing, so a backend that will not initialise IS the
            // answer, and asking twice would only cost time.
            if on && self.prism.borrow().say(text, interrupt) {
                return;
            }
            // A line it refused since the last pass is older than this one: said after it, a
            // control's name would follow its value.
            self.say_refused();
            self.say_plainly(text, interrupt);
            return;
        }
        #[cfg(target_os = "macos")]
        if !self.av.say(text, interrupt, None) {
            // Nowhere left to fall, the same as the Windows arm above. Written down rather
            // than dropped: an application that has gone completely mute should at least be
            // able to say why afterwards.
            crate::logging::line("speech", &format!("nothing could say: {text}"));
        }
    }

    /// Says `text` through the plain voice, behind which there is nothing.
    ///
    /// Written down when it cannot be said, because an application that has gone completely mute
    /// should at least be able to say why afterwards. That goes for a line that is kept for a
    /// voice opening later as well: the next one replaces it, so it is usually never heard.
    #[cfg(windows)]
    fn say_plainly(&self, text: &str, interrupt: bool) {
        use fallback::Taken;
        match self.fallback.say(text, interrupt) {
            Taken::Queued => {}
            Taken::Kept => crate::logging::line(
                "speech",
                &format!("nothing could say this yet, since no voice is open: {text}"),
            ),
            Taken::Refused => crate::logging::line("speech", &format!("nothing could say: {text}")),
        }
    }

    /// Says plainly what the screen reader's worker has given back since this was last asked, unless
    /// a line that interrupts has gone out since.
    ///
    /// Not `interrupt`: these are lines said late, and cutting off what the voice is in the middle
    /// of would lose a second line to recover a first.
    #[cfg(windows)]
    fn say_refused(&self) {
        // Collected first: `refused` borrows mutably, since it forgets the channels of replaced
        // workers once they are done.
        let refused = self.prism.borrow_mut().refused();
        for text in queue::not_overtaken(refused, self.interrupted.get()) {
            self.say_plainly(&text, false);
        }
    }

    /// Says the ordinary way what the chosen engines took and then could not say, by the same
    /// rules.
    #[cfg(windows)]
    fn say_returned(&self) {
        let returned = self.voices.borrow().values().flat_map(fallback::Fallback::returned).collect();
        for text in queue::not_overtaken(returned, self.interrupted.get()) {
            self.say(&text, false);
        }
    }

    /// Everything that could speak on this machine, whether or not it can right now.
    ///
    /// Answered without opening anything: opening a speech engine costs seconds, and this is
    /// a question a module may ask. See `prism_sys::Context::is_available` for how.
    ///
    /// The list is the same for every caller and carries no notion of "mine" — a module's own
    /// choice is asked for separately, so this record can be logged, cached or handed on
    /// without carrying somebody else's preference with it.
    pub fn engines(&self) -> Vec<Engine> {
        #[cfg(windows)]
        {
            self.fallback.engines()
        }
        #[cfg(target_os = "macos")]
        {
            // VoiceOver first, because it is the one that is not a voice but a reader: the
            // user's own rate, reading order and braille display. Then every installed
            // system voice, Personal ones included — those are listed before they are
            // authorised, because choosing one is what asks, and a list that hid them would
            // make an unavailable feature invisible rather than merely unavailable.
            let mut out = vec![Engine {
                id: VOICEOVER_ID.to_string(),
                name: "VoiceOver".to_string(),
                screen_reader: true,
                available: voiceover::is_running(),
            }];
            for v in self.av.voices() {
                // Every voice in this list is usable, Personal ones included: macOS only
                // shows a Personal Voice at all once it has been authorised, so its presence
                // IS its availability. Listing one as unavailable would describe a state that
                // cannot occur.
                out.push(Engine {
                    id: v.id,
                    name: v.name,
                    screen_reader: false,
                    available: true,
                });
            }
            out
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            Vec::new()
        }
    }

    /// Whether a screen reader is RUNNING — not whether we speak through it.
    ///
    /// Asked in one place only: when the application has something to say on its own behalf
    /// and there was no notification to show it in. Those words are addressed to somebody
    /// who cannot see the screen, so with nobody listening they are not said at all. A
    /// module that calls `host.speech` is never asked — whoever installed and enabled it
    /// decided that already.
    ///
    /// **Presence and transport are two questions**, and this used to ask both at once as
    /// `via_screen_reader`, which cost the macOS tester his startup announcement. "Speak
    /// through VoiceOver" chooses a transport; whether anybody is listening is a separate
    /// fact. With that switch off and VoiceOver running the honest answer is "yes, somebody
    /// is there" — and the line then goes out through the system voice, which is what a
    /// plain-voice user asked for by leaving the switch alone. On macOS there is no balloon
    /// and no Dock icon either, so that announcement was the only signal the application had
    /// started, and it was silent on every Mac by default.
    ///
    /// The rule this protects is unchanged: with no reader running, the application stays
    /// quiet. Somebody who never asked for speech is not spoken at.
    pub fn a_reader_is_present(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            voiceover::is_running()
        }
        #[cfg(windows)]
        {
            self.prism.borrow().via_screen_reader()
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            false
        }
    }

    /// Whether anything is still waiting to be said, or on Windows being said by an engine of this
    /// process, which the end of the process would cut off. For a screen reader this is only ever
    /// a lower bound: once it has been handed a line, its own queue is not ours to inspect.
    pub fn is_speaking(&self) -> bool {
        #[cfg(target_os = "macos")]
        if self.vo.pending() {
            return true;
        }
        #[cfg(windows)]
        {
            return self.prism.borrow().pending()
                || self.fallback.busy()
                || self.voices.borrow().values().any(fallback::Fallback::busy);
        }
        #[cfg(target_os = "macos")]
        return self.av.pending();
        #[cfg(not(any(windows, target_os = "macos")))]
        false
    }

    /// Speaks anything the preferred path turned down. Called from the event loop.
    ///
    /// A line handed to a helper that then fails would otherwise simply never be said, and a
    /// screen reader that goes silent without explanation is worse than one that says the
    /// wrong thing. So the refusal comes back here and the fallback says it instead.
    pub fn pump(&self) {
        // The rising edge of the Personal Voice switch is the request. Falling is not the
        // reverse: macOS keeps the grant, and nothing here should try to hand it back.
        #[cfg(target_os = "macos")]
        {
            let on = crate::appcfg::personal_voice();
            if on && !self.last_personal.replace(on) {
                // What the status says decides whether there is anything to ask. Asking again
                // when it is already granted would put a dialog up for nothing, and macOS
                // answers `denied` and `unsupported` without any dialog — so those two are
                // explained instead, in the same words the settings switch puts in a dialog
                // of its own. Same shape as the VoiceOver Automation permission next door.
                //
                // Read now rather than from a snapshot taken at launch, because the answer can
                // change under a running session — a voice recorded, applications allowed to
                // ask — and this edge is the one moment it decides anything. A property read,
                // not the request: the request still goes to the worker.
                let status = avspeech::personal_status();
                if let Some(why) = status.explanation() {
                    // Rare since the settings switch reads the status itself before turning
                    // on (gui.rs), and refuses to on these two answers: this runs only when the
                    // status changed between that click and this pump.
                    crate::logging::line("speech", &format!("Personal Voice: {status:?} — {why}"));
                } else if status == avspeech::PersonalVoice::Granted {
                    // Re-read, because the grant may have come from somewhere the list was not
                    // re-read after: System Settings, while the switch was off. The list is read
                    // at start and after a grant from the dialog, and nowhere else.
                    self.av.refresh();
                    crate::logging::line(
                        "speech",
                        "Personal Voice: already granted — re-reading the voices, so it is among \
                         those a module can choose",
                    );
                } else if !avspeech::supported() {
                    // The settings switch has already put up its dialog for this case; the
                    // log must not then promise a system dialog the worker knows cannot come.
                    crate::logging::line(
                        "speech",
                        "Personal Voice: this macOS has no such API — it arrived in macOS 14 — \
                         so there is nothing to ask for.",
                    );
                } else {
                    crate::logging::line(
                        "speech",
                        "Personal Voice was switched on — asking macOS, on the speech worker so \
                         the dialog cannot hold the event loop",
                    );
                    self.av.authorise_personal();
                }
            } else {
                self.last_personal.set(on);
            }
        }
        // A request that was not granted: the switch goes back off, and that is said as well as
        // logged. The user ticked a box and would otherwise hear nothing — the same "checkbox
        // ticked, nothing happens" two testers have reported — and a box left ticked over no
        // grant was the other half of that report. Off is safe to store: the switch gates
        // nothing but its own rising edge, so ticking it again asks macOS again. The visible
        // checkbox follows on the settings window's next tick, which also stores the "off"
        // (gui.rs) — the settings store is the interface's, not this module's.
        #[cfg(target_os = "macos")]
        if let Some(why) = self.av.take_personal_note() {
            crate::appcfg::set("personal_voice", false);
            crate::logging::line(
                "speech",
                &format!("Personal Voice: {why} The switch is off again."),
            );
            self.av.say(&format!("{why} The box has been unticked."), false, None);
        }
        // Ticking "Speak through VoiceOver" again, watched here as well as in `say`, as the
        // Windows switch is below: ticking a box makes the application say nothing, and the
        // AppleScript box is to be asked about — and its answer heard — at once, not at the next
        // line. Whichever of the two sees the edge first re-arms; the other then sees no edge.
        #[cfg(target_os = "macos")]
        {
            let on = crate::appcfg::voiceover_speech();
            if on && !self.last_switch.replace(on) {
                self.vo.rearm();
                self.vo.note_pid(voiceover::running_pid());
            } else {
                self.last_switch.set(on);
            }
        }
        // Whether VoiceOver is wanted at all: the setting, or a module that chose it. The
        // AppleScript box is looked after only then, and its sentences said only then.
        #[cfg(target_os = "macos")]
        let wanted = crate::appcfg::voiceover_speech()
            || self.chosen.borrow().values().any(|id| id == VOICEOVER_ID);
        // What the VoiceOver worker said about refusals since the last pass, and whether a
        // parked path's next look has come due — before the refused lines are said, so the
        // log's line about the refusal comes first.
        #[cfg(target_os = "macos")]
        self.vo.tick(wanted);
        // What the AppleScript box's answer has for the user, before the lines it kept from
        // VoiceOver: why the system voice speaks — once per episode, in the system voice, since
        // VoiceOver would drop it — or, once VoiceOver has answered that the box is ticked after
        // that, a word through VoiceOver that it works. Neither once VoiceOver is no longer
        // wanted (switched off while the question was out). The word only through VoiceOver
        // itself, never through the system voice, where it would be untrue: handed to VoiceOver
        // or dropped, and the log says which.
        #[cfg(target_os = "macos")]
        {
            if let Some(text) = self.vo.take_tell() {
                if wanted {
                    self.av.say(text, false, None);
                } else {
                    crate::logging::line(
                        "speech",
                        "not said why the system voice speaks: VoiceOver is no longer wanted",
                    );
                }
            }
            if let Some(text) = self.vo.take_confirm() {
                let said = wanted && voiceover::running_pid().is_some() && self.vo.say(text, false);
                crate::logging::line(
                    "speech",
                    if said {
                        "handed VoiceOver the word that this application speaks through it now"
                    } else {
                        "not said that this application speaks through VoiceOver now: VoiceOver is                          no longer wanted, not running, or its path is parked — and the system voice                          would be the wrong one to say it"
                    },
                );
            }
        }
        #[cfg(target_os = "macos")]
        for text in self.vo.refused() {
            // Not `interrupt`: these are lines VoiceOver turned down, said late and out of
            // order already. Cutting off whatever the system voice is in the middle of would
            // lose a second line to recover a first.
            self.av.say(&text, false, None);
        }
        // Also where the Windows stall deadline is enforced, because this runs on the event
        // loop while the speech thread may be stuck inside a call that cannot be cancelled —
        // and where the screen reader is looked for again after it has gone.
        #[cfg(windows)]
        {
            let on = crate::appcfg::screen_reader_speech();
            // Ticking the setting again, watched here on every pass and not only when a line
            // is said (`say`): ticking the box off and on with nothing said in between — the
            // usual case, since ticking a box makes the application say nothing — must look
            // at once, not at a sleeping searcher's next look up to 30 s later. Whichever of
            // the two sees the edge first re-arms; the other then sees no edge.
            if on && !self.last_switch.replace(on) {
                self.prism.borrow_mut().rearm();
            } else {
                self.last_switch.set(on);
            }
            self.say_refused();
            self.say_returned();
            // Only while the setting is on: switched off, the screen-reader path is not
            // wanted, and starting a worker every few seconds to look for one would be work
            // done against the user's explicit answer.
            if on {
                self.prism.borrow_mut().retry_if_due();
            }
            // The plain voice is open only while it is needed (`fallback.rs`).
            let stand_by = on && self.prism.borrow().via_screen_reader();
            if stand_by != self.stand_by.replace(stand_by) {
                self.fallback.stand_by(stand_by);
            }
        }
    }
}

impl Speech {
    /// The machine or the session did something (`system_events::SystemEvent`). On macOS a
    /// VoiceOver path parked after a refusal is tried again at once when the Mac wakes, the
    /// screen is unlocked or this session comes back — the moments VoiceOver itself is likeliest
    /// to have restarted — rather than at its next look. On Windows nothing here: prism's
    /// searcher looks on its own schedule, and a wake changes nothing it looks at.
    pub fn on_system(&self, kind: crate::system_events::SystemEvent) {
        #[cfg(target_os = "macos")]
        if kind.retries_screen_reader() {
            self.vo.retry_now(kind.words());
        }
        #[cfg(not(target_os = "macos"))]
        let _ = kind;
    }
}

/// Whether this macOS has Personal Voice at all — see [`avspeech::supported`].
///
/// Free-standing rather than a method, for the same reason
/// `backend::request_voiceover_automation` is: the caller is the settings switch in `gui.rs`,
/// which has no `Shared` in the closure that runs when a box is ticked.
#[cfg(target_os = "macos")]
pub fn personal_voice_supported() -> bool {
    avspeech::supported()
}

/// Why ticking the Personal Voice switch will put up no dialog, when it will not — see
/// [`avspeech::PersonalVoice::explanation`]. `None` when a dialog is coming or the grant is
/// already there, which is when the interface has nothing to add to what macOS does.
///
/// Free-standing for the reason `personal_voice_supported` is: the caller is the settings
/// switch in `gui.rs`, which has no `Shared` in the closure that runs when a box is ticked.
#[cfg(target_os = "macos")]
pub fn personal_voice_explanation() -> Option<String> {
    avspeech::personal_status().explanation()
}

/// VoiceOver's "Allow VoiceOver to be controlled with AppleScript" as the Permissions page shows
/// it, beside the permissions: its state in plain words, what it is for and where to change it —
/// see `vo_script.rs`; the evidence is in the log. `None` where there is no VoiceOver.
///
/// Free-standing for the reason `personal_voice_supported` is, and on every platform so the page
/// that calls it compiles where it is written. A `stat` and a preference read, with VoiceOver's
/// last answer when it was given on the same reads; it asks VoiceOver nothing.
pub fn voiceover_applescript_page() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        Some(vo_script::page_line(&voiceover::applescript_now()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// The value of the `[env]` line `voiceover applescript`: `allowed`, `not allowed` or `unknown`,
/// and the two reads it comes from — from those alone, so the line is the same whether or not
/// VoiceOver, asked at about the same time on the speech thread, has answered yet; its answer
/// follows in the `[speech]` lines.
#[cfg(target_os = "macos")]
pub fn voiceover_applescript_env() -> String {
    vo_script::env_value(&voiceover::read_box())
}

/// An application quit — the backend's notice of it, by bundle identifier and bundle file name,
/// either of which may be missing. VoiceOver Utility quitting makes the VoiceOver path ask again
/// whether VoiceOver accepts AppleScript.
#[cfg(target_os = "macos")]
pub fn application_quit(bundle_id: Option<&str>, bundle_file: Option<&str>) {
    voiceover::application_quit(bundle_id, bundle_file);
}

#[cfg(all(test, windows))]
mod engine_list {
    //! Honest, cheap, and repeatable — and the process has to be able to EXIT afterwards,
    //! which it could not while the query opened its library on the caller's thread.
    //!
    //! These open this machine's own engines. Nothing makes a sound: every line is empty, and
    //! `prism-sys` answers an empty line by doing nothing rather than by passing it on. They run
    //! on somebody's working machine, and on a build agent without an audio output, where no
    //! engine can open and the rest has to hold all the same.
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::reasons;

    /// The two tests below must not run beside each other.
    ///
    /// What they exercise is process-global: one speech library, one worker thread per `Speech`,
    /// and the machine's actual synthesisers. Two of them opening engines at the same time slow
    /// each other down, and in the full suite one of them once spent its entire budget that way.
    ///
    /// Serialised here rather than with `--test-threads=1`, which would slow every other test
    /// in the crate for the sake of these two. The lock is deliberately taken for the whole
    /// body, and poisoning is ignored: a panic in one test must fail that test, not turn the
    /// other into a second, confusing failure.
    static SPEECH_TESTS: Mutex<()> = Mutex::new(());

    /// Waits for the list, which the worker fills after its first attempt to open a voice,
    /// whether or not that one succeeded.
    ///
    /// Thirty seconds, because the first of the two tests pays the first opening of an engine in
    /// this process: 4 to 5 s on one machine, 17 s at worst, and a build agent is slower still.
    /// Waiting longer is honest here in a way it would not be elsewhere: the list WILL fill, the
    /// only question is when, and a test that fails because a build agent was busy is measuring
    /// the agent.
    fn wait_for_the_list(speech: &super::Speech) -> Vec<super::Engine> {
        let began = Instant::now();
        loop {
            let engines = speech.engines();
            if !engines.is_empty() {
                println!("  the list came after {:.1?}", began.elapsed());
                return engines;
            }
            assert!(began.elapsed() < Duration::from_secs(30), "there is no list after {:.1?}", began.elapsed());
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Whether this machine has anything to play sound on, which an engine has to have to open.
    /// Asked of the system; nothing is opened for it.
    fn has_an_audio_output() -> bool {
        use cpal::traits::HostTrait;
        cpal::default_host().default_output_device().is_some()
    }

    /// The cheapest of several reads, rather than one.
    ///
    /// What is being asserted is that reading the snapshot does no WORK — that the answer is
    /// not being computed on the caller's thread, which would cost the tens of milliseconds a
    /// real look takes. A single wall-clock sample cannot tell that apart from the thread simply
    /// being descheduled: `cargo test` runs its tests in parallel, on a shared CI runner with a
    /// couple of cores, and one sample there measured **6.4 ms** for a clone of a
    /// nine-element vector and turned main red for no defect at all.
    ///
    /// Scheduling can only ever inflate a sample, never deflate it, so the minimum is the
    /// honest estimator here — and the property still holds: if the work moved back onto
    /// this thread, EVERY sample would be tens of milliseconds and the minimum with them.
    fn cheapest_read(speech: &super::Speech) -> Duration {
        let mut best = Duration::from_secs(1);
        for _ in 0..5 {
            let start = Instant::now();
            let _ = speech.engines();
            best = best.min(start.elapsed());
        }
        best
    }

    #[test]
    fn what_can_speak_here() {
        let _serial = SPEECH_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let speech = super::Speech::new().expect("speech");
        let engines = wait_for_the_list(&speech);
        let took = cheapest_read(&speech);
        for e in &engines {
            println!(
                "  {:<14} {:<14} {}  {}",
                e.id,
                e.name,
                if e.screen_reader { "reader" } else { "voice " },
                if e.available { "available" } else { "-" }
            );
        }
        println!("  asked in {took:.1?}");

        // The list names every engine of this build wherever it runs.
        assert_eq!(engines.len(), prism_sys::BACKENDS.len(), "{engines:?}");
        if has_an_audio_output() {
            assert!(!speech.fallback.is_failing(), "there is an audio output, and no voice opened");
            assert!(
                engines.iter().any(|e| !e.screen_reader && e.available),
                "no plain voice is available, and Windows ships two"
            );
        } else {
            println!("  no audio output here, so no voice is demanded; failing: {}", speech.fallback.is_failing());
        }
        // The snapshot is a clone of a small vector. If this ever takes milliseconds, the
        // answer has started being computed on the caller's thread again — which is the
        // mistake this shape exists to prevent.
        assert!(
            took < Duration::from_millis(5),
            "the cheapest of five reads took {took:?}, so it is not a snapshot any more"
        );

        // Ids are the only field a module compares, so they must be unique and unsurprising.
        let mut ids: Vec<&str> = engines.iter().map(|e| e.id.as_str()).collect();
        ids.sort();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len(), "two engines share an id");
        assert!(
            engines
                .iter()
                .all(|e| e.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())),
            "an id contains something a module would have to quote"
        );

        assert_eq!(speech.engines(), engines, "the answer changed between two askings");
    }

    /// Choosing is honest about what it can honour, and never ends in silence.
    #[test]
    fn a_module_can_choose_what_speaks_for_it() {
        let _serial = SPEECH_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let speech = super::Speech::new().expect("speech");
        let engines = wait_for_the_list(&speech);
        const ME: usize = 7;
        const SOMEBODY_ELSE: usize = 8;

        assert_eq!(speech.chosen_engine(ME), None, "a module starts with no choice");

        // Something this machine does not have is refused rather than accepted and ignored.
        let absent = engines.iter().find(|e| !e.available).map(|e| e.id.clone());
        if let Some(absent) = absent {
            let why = speech.use_engine(ME, Some(&absent)).expect_err("accepted an engine that is not here");
            assert_eq!(why.reason(), &reasons::NOT_RUNNING, "{absent}: {why}");
            assert_eq!(speech.chosen_engine(ME), None, "a refused choice was remembered anyway");
        }
        let why = speech.use_engine(ME, Some("no-such-engine")).expect_err("accepted a name that does not exist");
        assert_eq!(why.reason(), &reasons::NO_ENGINE);
        assert_eq!(why.message(), "no speech engine 'no-such-engine' in this build");

        // Something it does have is taken, and belongs to this VM alone.
        let Some(present) = engines.iter().find(|e| e.available && !e.screen_reader).map(|e| e.id.clone()) else {
            assert!(!has_an_audio_output(), "no plain voice is available, and Windows ships two: {engines:?}");
            println!("  no audio output here, and no plain voice to choose");
            return;
        };
        assert_eq!(speech.use_engine(ME, Some(&present)), Ok(()), "refused {present}, which is here");
        assert_eq!(speech.chosen_engine(ME), Some(present.clone()));
        assert_eq!(speech.chosen_engine(SOMEBODY_ELSE), None, "one module's choice reached another");

        // Saying something through it must not hang, crash, or take a visible moment: the
        // opening happens on the voice's own thread and the line queues behind it.
        let start = Instant::now();
        speech.say_for(ME, "", true);
        let took = start.elapsed();
        assert!(took < Duration::from_millis(50), "handing a line over took {took:?}");

        // Whether or not the voice opens, nobody is left waiting for the line.
        let start = Instant::now();
        while speech.is_speaking() {
            assert!(start.elapsed() < Duration::from_secs(30), "the line is still waiting");
            speech.pump();
            std::thread::sleep(Duration::from_millis(20));
        }

        assert_eq!(speech.use_engine(ME, None), Ok(()), "could not go back to the ordinary path");
        assert_eq!(speech.chosen_engine(ME), None);
    }
}

#[cfg(all(test, windows))]
mod order_tests {
    //! What comes back from a voice that could not say it, among the lines said since. The engines
    //! only write down what they are given, and the screen reader's path is out of service with
    //! nobody looking for one, so nothing here opens or says anything.
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::sync::mpsc::Sender;
    use std::time::Instant;

    use super::fallback::fakes::{lines, until, Engines, LONG};
    use super::queue::Unsaid;
    use super::{prism, Speech};

    const MODULE: usize = 7;

    /// A speech layer in which `MODULE` has chosen the voice over `chosen`, the plain voice is over
    /// `plain`, and what is put into the sender comes back from the screen reader. The chosen one
    /// stays at its first opening until it is let go.
    fn speech(plain: &Engines, chosen: &Engines) -> (Speech, Sender<Unsaid>) {
        let (path, refused) = prism::Prism::out_of_service();
        (speech_over(path, plain, chosen), refused)
    }

    fn speech_over(path: prism::Prism, plain: &Engines, chosen: &Engines) -> Speech {
        chosen.with(|s| s.hold = true);
        Speech {
            fallback: plain.voice(false, LONG),
            stand_by: Cell::new(false),
            prism: RefCell::new(path),
            interrupted: Cell::new(None),
            last_switch: Cell::new(crate::appcfg::screen_reader_speech()),
            chosen: RefCell::new(HashMap::from([(MODULE, "fake".to_string())])),
            voices: RefCell::new(HashMap::from([("fake".to_string(), chosen.voice(true, LONG))])),
        }
    }

    /// The chosen engine takes a control's name while it opens, and fails.
    fn a_name_that_comes_back(chosen: &Engines, speech: &Speech) {
        speech.say_for(MODULE, "Cutoff", true);
        chosen.with(|s| s.hold = false);
        until("the name is given back", || !speech.voices.borrow()["fake"].busy());
    }

    /// The user is on the next control when the engine gives up, and the old one is not named after
    /// it: they would take it for the control they are on.
    #[test]
    fn a_line_that_comes_back_is_not_said_after_one_that_interrupted() {
        let (plain, chosen) = (Engines::new(true), Engines::new(false));
        let (speech, _refused) = speech(&plain, &chosen);
        a_name_that_comes_back(&chosen, &speech);
        speech.say_for(MODULE, "Resonance", true);
        speech.pump();
        speech.say_for(MODULE, "12 %", false);
        until("both are said", || !speech.is_speaking());
        assert_eq!(plain.said(), lines(&[("Resonance", true), ("12 %", false)]));
    }

    /// The same with another module's control, which goes the ordinary way from the start.
    #[test]
    fn a_line_that_comes_back_is_not_said_after_another_modules_either() {
        let (plain, chosen) = (Engines::new(true), Engines::new(false));
        let (speech, _refused) = speech(&plain, &chosen);
        a_name_that_comes_back(&chosen, &speech);
        speech.say_for(MODULE + 1, "Volume", true);
        speech.pump();
        until("it is said", || !speech.is_speaking());
        assert_eq!(plain.said(), lines(&[("Volume", true)]));
    }

    /// The value that follows does not overtake the name.
    #[test]
    fn a_name_that_comes_back_is_said_before_the_value_that_followed_it() {
        let (plain, chosen) = (Engines::new(true), Engines::new(false));
        let (speech, _refused) = speech(&plain, &chosen);
        a_name_that_comes_back(&chosen, &speech);
        speech.say_for(MODULE, "440 Hz", false);
        until("both are said", || !speech.is_speaking());
        assert_eq!(plain.said(), lines(&[("Cutoff", false), ("440 Hz", false)]));
    }

    /// The screen reader hangs, and the user goes on to the next control before anybody has noticed.
    /// All of it waits behind the call that hangs. What is said is the control they are on, whole:
    /// not the one they left, and above all not nothing.
    #[test]
    fn a_screen_reader_that_hangs_costs_no_line_that_still_matters() {
        assert!(crate::appcfg::screen_reader_speech(), "another test has switched the screen reader off");
        let (plain, chosen) = (Engines::new(true), Engines::new(true));
        let (path, _hangs) = prism::Prism::wedged();
        let speech = speech_over(path, &plain, &chosen);
        for (text, interrupt) in [("Cutoff", true), ("440 Hz", false), ("Resonance", true), ("12 %", false)] {
            speech.say(text, interrupt);
        }
        // Not `pump`, which would then look for a real screen reader.
        until("the deadline has passed", || {
            speech.say_refused();
            plain.said().len() == 2
        });
        assert_eq!(plain.said(), lines(&[("Resonance", false), ("12 %", false)]));
    }

    /// Both again for the screen reader's own path, whose refusals come back the same way.
    #[test]
    fn a_line_the_screen_reader_refused_keeps_its_place() {
        let (plain, chosen) = (Engines::new(true), Engines::new(true));
        let (speech, refused) = speech(&plain, &chosen);
        let name = |text: &str| refused.send(Unsaid { text: text.into(), at: Instant::now() }).unwrap();
        name("Cutoff");
        speech.say("440 Hz", false);
        name("Resonance");
        std::thread::sleep(std::time::Duration::from_millis(1));
        speech.say("Volume", true);
        name("Pan");
        speech.pump();
        until("everything is said", || !speech.is_speaking());
        let said: Vec<_> = plain.said().into_iter().map(|l| l.0).collect();
        // Whether "Volume" was taken from the queue before "440 Hz" was said is the plain voice's
        // affair; that "Resonance" is not said, and "Pan" is said last, is not.
        assert!(!said.contains(&"Resonance".to_string()), "{said:?}");
        assert_eq!(said[said.len() - 2..], ["Volume", "Pan"], "{said:?}");
        if let Some(value) = said.iter().position(|t| t == "440 Hz") {
            assert!(said[..value].contains(&"Cutoff".to_string()), "the value came before its name: {said:?}");
        }
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod unlisted_tests {
    //! Why an id is not in the list, from the list alone: nothing here opens or says anything.
    use super::{reasons, unlisted, Engine, HostError};

    /// Before the list is read, an id is `not_ready` — on Windows one an engine of this build has,
    /// on macOS any, VoiceOver alone being listed then — and once it is read, or for an id no
    /// engine of this build has, `not_found` with the id in its message.
    #[test]
    fn an_id_is_not_ready_before_the_list_is_read_and_not_found_after() {
        #[cfg(windows)]
        assert_eq!(unlisted("sapi", &[]), HostError::of(&reasons::NOT_KNOWN_YET));
        #[cfg(target_os = "macos")]
        {
            let vo = Engine { id: "voiceover".into(), name: "VoiceOver".into(), screen_reader: true, available: true };
            assert_eq!(unlisted("samantha", &[vo]), HostError::of(&reasons::NOT_KNOWN_YET));
        }
        let voice = Engine { id: "sapi".into(), name: "SAPI".into(), screen_reader: false, available: true };
        let e = unlisted("no-such", &[voice]);
        assert_eq!((e.reason(), e.message()), (&reasons::NO_ENGINE, "no speech engine 'no-such' in this build"));
        // On Windows this build's engines are known before the list is: a stranger is not_found then.
        #[cfg(windows)]
        assert_eq!(unlisted("no-such", &[]).reason(), &reasons::NO_ENGINE);
    }
}
