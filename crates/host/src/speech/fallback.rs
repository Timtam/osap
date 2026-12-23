//! A voice on a thread of its own: the plain one behind everything, and any engine a module
//! has chosen for itself.
//!
//! The plain voice is for when no screen reader is listening or the one that was has gone. It is
//! deliberately a second worker with its own prism library rather than a second backend on the
//! first one: the screen-reader path is usually lost by the **stall deadline**, which means its
//! thread is wedged inside a call that will never return, and that is precisely the moment this
//! has to speak. Anything sharing that thread would be wedged with it.
//!
//! A chosen engine is the same machinery pointed at one name, with one difference: behind it there
//! is the ordinary way of speaking, and behind the plain voice there is nothing. So a chosen
//! engine that cannot speak says so, and its lines go the ordinary way; the plain voice keeps the
//! newest announcement for the moment a voice opens after all.
//!
//! **It opens in the background, and what arrives meanwhile waits.** On the machine this was
//! measured on, the first opening of an engine in a process takes 4 to 5 seconds, and 17 were seen
//! twice; every later one takes 0.13. So the first one is done at start, whether or not a
//! screen reader speaks: at the moment the screen reader is lost, seconds of silence would be the
//! worst answer there is.
//!
//! **It does not stay open while a screen reader speaks.** An open engine keeps an audio output
//! running for as long as it is open, silent or not, and a running audio output is what stops
//! Windows from putting the computer to sleep. A voice that never says a word must not cost that,
//! so it is closed when a screen reader speaks and opened again when it is needed.
//!
//! **An opening that fails is tried again** ([`Failing`]), since what stops it is usually passing:
//! no audio device yet at a login, a headset just unplugged.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use prism_sys::{Context, SCREEN_READERS, SYNTHESISERS};

use super::{pace, queue};

/// How often an engine that is speaking is asked whether it still is. Quitting waits for the
/// answer (`Speech::is_speaking`), looking just as often.
const POLL: Duration = Duration::from_millis(50);

/// How long after its last line the plain voice is closed once a screen reader speaks again. Not
/// at once, because a screen reader that is being restarted, or that fails line by line, goes and
/// comes several times within a minute.
const REST_AFTER: Duration = Duration::from_secs(60);

/// How long the newest announcement is kept for a voice that would not open. After that it says
/// where the user was and not where they are.
const KEEP_FOR: Duration = pace::RUNNING_FAST_FOR;

/// How soon after the first line of an announcement a line still belongs to it, as a control's
/// value belongs to the name said just before.
const TOGETHER: Duration = Duration::from_secs(1);

/// A line for the voice.
struct Line {
    text: String,
    /// Whether it displaces what is already waiting and what is being said.
    interrupt: bool,
    /// When it was handed over.
    at: Instant,
    /// Whether it is in [`State::pending`]. A line that nothing could say when it was handed over
    /// is not: nobody may wait for it.
    counted: bool,
}

/// What this worker is being asked for.
///
/// It answers questions as well as speaking: whoever asks prism something needs a library on a
/// thread that stays, and this worker has one. The screen reader's worker has one too, but that
/// one can be wedged inside a screen reader, and this one speaks through an engine of its own
/// process.
enum Job {
    Say(Line),
    /// Look at what can speak and leave the answer in the shared slot.
    Refresh,
    /// Whether a screen reader says the lines for now, so that this voice is only held ready.
    StandBy(bool),
}

/// What became of a line handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// It is said, or waits its turn.
    Queued,
    /// No voice is open and the last opening failed. The line is said if one opens within
    /// [`KEEP_FOR`] and nothing newer has come by then. Only the plain voice answers this.
    Kept,
    /// It is not said here, so the caller has to say it another way.
    Refused,
}

/// What the worker shares with the thread that hands lines over.
#[derive(Default)]
struct State {
    /// Handed over, counted, and not yet given to an engine.
    pending: AtomicUsize,
    /// Whether the engine is saying something, as of the last time it was asked. An engine takes a
    /// line and returns at once, so a line it has is not a line that was heard.
    speaking: AtomicBool,
    /// Whether the last attempt to open a voice failed. False while the first one is under way.
    failing: AtomicBool,
    /// What could speak, as of the last time the worker looked. Empty before the first look, which
    /// follows the first attempt to open a voice, however that one ends.
    known: Mutex<Vec<super::Engine>>,
}

/// A speech engine on a thread of its own.
pub struct Fallback {
    to_worker: Sender<Job>,
    state: Arc<State>,
    /// What a chosen engine gives back to be said the ordinary way; `None` for the plain voice,
    /// which is the ordinary way's own end.
    returned: Option<Receiver<String>>,
}

impl Fallback {
    /// The voice behind everything: whichever speech engine this machine has.
    pub fn new() -> Self {
        let candidates = SYNTHESISERS.iter().map(|s| s.to_string()).collect();
        Self::with(Times::REAL, false, move || PrismVoices { ctx: None, candidates })
    }

    /// One named engine, because a module asked for it by name.
    pub fn for_engine(name: &str) -> Self {
        let candidates = vec![name.to_string()];
        Self::with(Times::REAL, true, move || PrismVoices { ctx: None, candidates })
    }

    /// `voices` is made on the worker's thread, because prism belongs to the thread that opened it.
    fn with<V: Voices>(times: Times, chosen: bool, voices: impl FnOnce() -> V + Send + 'static) -> Self {
        let (to_worker, rx) = channel::<Job>();
        let state = Arc::new(State::default());
        let (give_back, returned) = if chosen {
            let (tx, rx) = channel();
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let shared = state.clone();
        std::thread::Builder::new()
            .name("prism-voice".into())
            .spawn(move || {
                Worker {
                    rx,
                    state: shared,
                    voices: voices(),
                    give_back,
                    times,
                    voice: None,
                    failing: None,
                    opened_late: false,
                    waiting: Vec::new(),
                    kept: Kept::default(),
                    last_said: None,
                    stand_by: false,
                    look_due: true,
                }
                .run()
            })
            // Without a thread there is nobody at the other end of the channel, and `say` refuses.
            .ok();
        Self { to_worker, state, returned }
    }

    /// What could speak, as of the last look, and ask for another.
    ///
    /// The caller gets an answer at once — a clone of a small vector — because it is the
    /// event loop, which every callback, captured key and hotkey waits for, and a fresh look takes
    /// tens of milliseconds and waits behind an opening engine. For "which screen readers are
    /// running" a moment-old answer is the right kind: it changes when somebody starts or quits
    /// one, not between two lines of Luau.
    pub fn engines(&self) -> Vec<super::Engine> {
        let snapshot = self.state.known.lock().map(|k| k.clone()).unwrap_or_default();
        let _ = self.to_worker.send(Job::Refresh);
        snapshot
    }

    /// Hands `text` over, and says what becomes of it.
    pub fn say(&self, text: &str, interrupt: bool) -> Taken {
        let failing = self.state.failing.load(Ordering::Acquire);
        if failing && self.returned.is_some() {
            return Taken::Refused;
        }
        let counted = !failing;
        if counted {
            self.state.pending.fetch_add(1, Ordering::AcqRel);
        }
        let line = Line { text: text.to_string(), interrupt, at: Instant::now(), counted };
        if self.to_worker.send(Job::Say(line)).is_err() {
            if counted {
                self.state.pending.fetch_sub(1, Ordering::AcqRel);
            }
            return Taken::Refused;
        }
        if failing {
            Taken::Kept
        } else {
            Taken::Queued
        }
    }

    /// The lines a chosen engine took and then could not say, to be said the ordinary way. Always
    /// empty for the plain voice.
    pub fn returned(&self) -> Vec<String> {
        self.returned.iter().flat_map(|rx| rx.try_iter()).collect()
    }

    /// Tells the plain voice whether a screen reader says the lines for now.
    pub fn stand_by(&self, on: bool) {
        let _ = self.to_worker.send(Job::StandBy(on));
    }

    /// Whether a line is waiting for the engine or being said by it.
    ///
    /// False while no voice opens, whatever is kept: whoever waits for this to end would wait for
    /// something that may never come.
    pub fn busy(&self) -> bool {
        // In this order: the worker says that it is speaking before it takes the line off the
        // count, so a line on its way from the one to the other is seen in at least one of them.
        self.state.pending.load(Ordering::Acquire) > 0 || self.state.speaking.load(Ordering::Acquire)
    }

    /// Whether the last attempt to open a voice failed.
    #[cfg(test)]
    pub fn is_failing(&self) -> bool {
        self.state.failing.load(Ordering::Acquire)
    }
}

/// What the worker needs from prism, so that its rules are tested without an engine and without a
/// sound.
trait Voices {
    type Voice: Voice;
    /// Opens the first engine that will open, or says for each why it would not.
    fn open(&mut self) -> Result<Self::Voice, String>;
    /// Everything that could speak, and whether it could right now.
    fn look(&mut self) -> Vec<super::Engine>;
}

/// One open engine. It keeps an audio output running until it is dropped.
trait Voice {
    fn name(&self) -> String;
    fn speak(&self, text: &str, interrupt: bool) -> Result<(), prism_sys::Error>;
    fn is_speaking(&self) -> Result<bool, prism_sys::Error>;
}

impl Voice for prism_sys::Backend {
    fn name(&self) -> String {
        prism_sys::Backend::name(self)
    }
    fn speak(&self, text: &str, interrupt: bool) -> Result<(), prism_sys::Error> {
        prism_sys::Backend::speak(self, text, interrupt)
    }
    fn is_speaking(&self) -> Result<bool, prism_sys::Error> {
        prism_sys::Backend::is_speaking(self)
    }
}

/// Prism's engines. The library is opened with the first attempt and kept, whether or not an
/// engine opens: it holds no audio output, and the questions need it.
struct PrismVoices {
    ctx: Option<Context>,
    candidates: Vec<String>,
}

impl Voices for PrismVoices {
    type Voice = prism_sys::Backend;

    fn open(&mut self) -> Result<prism_sys::Backend, String> {
        let ctx = match &self.ctx {
            Some(ctx) => ctx,
            None => {
                super::prism_log::listen();
                let ctx = Context::open().map_err(|why| format!("prism would not start: {why}"))?;
                self.ctx.insert(ctx)
            }
        };
        let mut whys = Vec::new();
        for name in &self.candidates {
            match ctx.open_backend(name) {
                Ok(backend) => return Ok(backend),
                Err(why) => whys.push(format!("{name}: {why}")),
            }
        }
        Err(whys.join("; "))
    }

    /// Without a library every engine of this build is listed as one that cannot speak, which is
    /// then the truth.
    fn look(&mut self) -> Vec<super::Engine> {
        prism_sys::BACKENDS
            .iter()
            .map(|name| super::Engine {
                id: id_for(name),
                name: (*name).to_string(),
                screen_reader: SCREEN_READERS.contains(name),
                available: self.ctx.as_ref().is_some_and(|ctx| ctx.is_available(name)),
            })
            .collect()
    }
}

/// The waits the worker keeps, so that a test need not sit through them.
#[derive(Clone, Copy)]
struct Times {
    poll: Duration,
    rest_after: Duration,
    /// How long after an attempt that failed the next one is made: from how long none has
    /// succeeded, and whether a line is waiting for one.
    next_try: fn(Duration, bool) -> Duration,
}

impl Times {
    /// The schedule of the screen reader's search, for the same reasons: every 3 s while it is
    /// likely to help, which is five minutes when a line is waiting and one when none is, and
    /// every 10 or 30 s after that for as long as the application runs.
    const REAL: Times = Times { poll: POLL, rest_after: REST_AFTER, next_try: pace::next_look };
}

/// The schedule with no line waiting, as the log says it.
const TRIED_AGAIN: &str = "It is tried again every 3 s for a minute and every 30 s after that.";

/// No voice is open, and not by choice.
struct Failing {
    /// When the first attempt failed, or the engine that was open was lost.
    since: Instant,
    /// The end of the last attempt.
    last: Instant,
    /// The attempts that have failed since.
    tries: u32,
}

impl Failing {
    /// When the next attempt is due. A line that comes while a long wait is under way shortens it.
    fn next_try(&self, line_waiting: bool, times: &Times) -> Instant {
        self.last + (times.next_try)(self.last.saturating_duration_since(self.since), line_waiting)
    }
}

/// The newest announcement handed over while no voice would open: its first line, and what was
/// said right after it.
///
/// Only the newest, because a voice that opens after half a minute must say where the user is and
/// not read out everything they passed on the way.
#[derive(Default)]
struct Kept {
    lines: Vec<Line>,
}

impl Kept {
    fn add(&mut self, line: Line) {
        let belongs = !line.interrupt
            && self.lines.first().is_some_and(|first| line.at.saturating_duration_since(first.at) < TOGETHER);
        if !belongs {
            self.lines.clear();
        }
        self.lines.push(line);
    }

    fn forget_the_old(&mut self, now: Instant) {
        if self.lines.last().is_some_and(|l| now.saturating_duration_since(l.at) >= KEEP_FOR) {
            self.lines.clear();
        }
    }

    fn take(&mut self, now: Instant) -> Vec<Line> {
        self.forget_the_old(now);
        std::mem::take(&mut self.lines)
    }
}

/// The thread behind a [`Fallback`].
struct Worker<V: Voices> {
    rx: Receiver<Job>,
    state: Arc<State>,
    voices: V,
    /// Where a chosen engine puts what it cannot say; `None` for the plain voice.
    give_back: Option<Sender<String>>,
    times: Times,
    voice: Option<V::Voice>,
    failing: Option<Failing>,
    /// Set by an opening that succeeded after others had failed, until the lines from before it
    /// have been dealt with.
    opened_late: bool,
    /// Read from the channel and not dealt with yet.
    waiting: Vec<Line>,
    kept: Kept,
    /// When the voice that is open now was last given a line.
    last_said: Option<Instant>,
    stand_by: bool,
    look_due: bool,
}

impl<V: Voices> Worker<V> {
    fn run(mut self) {
        // Before the first line is read from the channel, so anything said in the meantime waits
        // rather than being lost, and none of that waiting is start-up time, because nobody is
        // blocked on this thread.
        self.open();
        loop {
            self.read_what_is_there();
            if self.voice.is_none() && self.should_open(Instant::now()) {
                self.open();
                self.read_what_is_there();
            }
            self.deliver();
            self.follow_the_speaking();
            if std::mem::take(&mut self.look_due) {
                self.look();
            }
            self.close_if_not_needed();

            let job = match self.patience(Instant::now()) {
                None => self.rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(wait) => self.rx.recv_timeout(wait),
            };
            match job {
                Ok(job) => self.take(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Everything already queued in one go, so an interrupting line is judged against what is
    /// actually waiting rather than one line at a time.
    fn read_what_is_there(&mut self) {
        while let Ok(job) = self.rx.try_recv() {
            self.take(job);
        }
    }

    fn take(&mut self, job: Job) {
        match job {
            Job::Say(line) => self.waiting.push(line),
            // However many asked, one look answers them all, and behind the lines: speaking is
            // what this thread is for.
            Job::Refresh => self.look_due = true,
            Job::StandBy(on) => {
                self.stand_by = on;
                // The screen reader says what is newer than the announcement kept, so a voice that
                // opens now must not come after it with that, nor with a line read just before
                // this, which would be kept next.
                if on && self.failing.is_some() {
                    self.kept.lines.clear();
                    let counted = self.waiting.drain(..).filter(|l| l.counted).count();
                    self.state.pending.fetch_sub(counted, Ordering::AcqRel);
                }
            }
        }
    }

    /// How long to wait for the next job before something here is due; `None` when nothing is.
    fn patience(&mut self, now: Instant) -> Option<Duration> {
        self.kept.forget_the_old(now);
        if self.state.speaking.load(Ordering::Relaxed) {
            return Some(self.times.poll);
        }
        let due = match (&self.voice, &self.failing) {
            (Some(_), _) if self.stand_by => self.last_said? + self.times.rest_after,
            (None, Some(failing)) if !self.stand_by || self.is_needed() => {
                failing.next_try(self.is_needed(), &self.times)
            }
            _ => return None,
        };
        Some(due.saturating_duration_since(now))
    }

    fn is_needed(&self) -> bool {
        !self.waiting.is_empty() || !self.kept.lines.is_empty()
    }

    /// Whether a voice is to be opened now, none being open: at once when a line waits or no
    /// screen reader speaks, and at the next try when the last one failed.
    fn should_open(&self, now: Instant) -> bool {
        if self.stand_by && !self.is_needed() {
            return false;
        }
        self.failing.as_ref().is_none_or(|f| now >= f.next_try(self.is_needed(), &self.times))
    }

    fn open(&mut self) {
        let began = Instant::now();
        match self.voices.open() {
            Ok(voice) => {
                let took = began.elapsed().as_millis();
                let after = match self.failing.take() {
                    None => String::new(),
                    Some(f) => {
                        self.opened_late = true;
                        format!(
                            ", after {} s without one and {} tries that failed",
                            f.since.elapsed().as_secs(),
                            f.tries
                        )
                    }
                };
                crate::logging::line("speech", &format!("a voice opened: {} ({took} ms){after}", voice.name()));
                self.voice = Some(voice);
                self.last_said = None;
                self.state.failing.store(false, Ordering::Release);
            }
            Err(why) => {
                self.state.failing.store(true, Ordering::Release);
                let now = Instant::now();
                match &mut self.failing {
                    // The later ones say nothing: the first line named the pace, and the one that
                    // succeeds says how many there were.
                    Some(f) => {
                        f.last = now;
                        f.tries += 1;
                    }
                    None => {
                        self.failing = Some(Failing { since: now, last: now, tries: 1 });
                        let line = if self.give_back.is_some() {
                            format!(
                                "a chosen voice would not open ({why}), so its lines go the \
                                 ordinary way. {TRIED_AGAIN}"
                            )
                        } else {
                            format!(
                                "no voice would open ({why}). {TRIED_AGAIN} While a line waits to \
                                 be said, it is every 3 s for five minutes and every 10 s after \
                                 that. The newest announcement is kept, for five minutes at most, \
                                 and said when one opens"
                            )
                        };
                        crate::logging::line("speech", &line);
                    }
                }
            }
        }
    }

    /// Says what is waiting, or sees to it that it is said some other way or later.
    fn deliver(&mut self) {
        let mut lines = std::mem::take(&mut self.waiting);
        let counted = lines.iter().filter(|l| l.counted).count();
        queue::drop_overtaken(&mut lines, |l| l.interrupt);
        let late = std::mem::take(&mut self.opened_late);
        if late || self.voice.is_none() {
            lines.drain(..).for_each(|line| self.kept.add(line));
            // The plain voice goes on keeping them until one opens; behind a chosen engine there
            // is another way to say them now.
            if late || self.give_back.is_some() {
                lines = self.kept.take(Instant::now());
            }
        }
        for line in lines {
            self.say(line);
        }
        // Last, so that whoever waits for the count to reach zero finds the lines given back, and
        // the engine speaking, once it has.
        self.state.pending.fetch_sub(counted, Ordering::AcqRel);
    }

    /// Gives one line to the engine, or gives it back when there is none.
    fn say(&mut self, line: Line) {
        let Some(voice) = &self.voice else {
            if let Some(back) = &self.give_back {
                let _ = back.send(line.text);
            }
            return;
        };
        let why = match voice.speak(&line.text, line.interrupt) {
            Ok(()) => {
                self.last_said = Some(Instant::now());
                self.state.speaking.store(true, Ordering::Release);
                return;
            }
            // Something about the text, which another voice would not take either.
            Err(why) if why.is_our_fault() => return,
            Err(why) => why,
        };
        let name = voice.name();
        let Some(back) = &self.give_back else {
            // No strike for the plain voice: an engine is not going anywhere the way a screen
            // reader does, there is nothing to turn to, and refusing one line is no reason to stop
            // trying the next.
            crate::logging::line("speech", &format!("{name} would not say a line ({why})"));
            return;
        };
        // One strike for a chosen engine, which may be a screen reader: prism's binding to one that
        // was closed is never made again, so every later line would fail as this one did. Opened
        // afresh it works again once the screen reader does.
        crate::logging::line(
            "speech",
            &format!(
                "{name} would not say a line ({why}), so that line and the ones after it go the \
                 ordinary way. {TRIED_AGAIN}"
            ),
        );
        let _ = back.send(line.text);
        self.voice = None;
        let now = Instant::now();
        self.failing = Some(Failing { since: now, last: now, tries: 0 });
        self.state.failing.store(true, Ordering::Release);
    }

    /// Asks an engine that was given a line whether it is still at it. One that cannot say is
    /// taken for finished, since quitting waits for the answer.
    fn follow_the_speaking(&self) {
        if self.state.speaking.load(Ordering::Relaxed) {
            let speaking = self.voice.as_ref().is_some_and(|v| v.is_speaking().unwrap_or(false));
            self.state.speaking.store(speaking, Ordering::Release);
        }
    }

    /// Leaves what can speak where the caller will find it.
    fn look(&mut self) {
        let list = self.voices.look();
        if let Ok(mut slot) = self.state.known.lock() {
            *slot = list;
        }
    }

    /// Closes the plain voice while a screen reader speaks: at once when it has said nothing, and
    /// otherwise when its last line is [`REST_AFTER`] ago.
    fn close_if_not_needed(&mut self) {
        if !self.stand_by || self.state.speaking.load(Ordering::Relaxed) {
            return;
        }
        if self.last_said.is_some_and(|at| at.elapsed() < self.times.rest_after) {
            return;
        }
        if let Some(voice) = self.voice.take() {
            crate::logging::line(
                "speech",
                &format!(
                    "{} is closed while a screen reader speaks, because an open voice keeps an \
                     audio output running; it opens again when it is needed",
                    voice.name()
                ),
            );
        }
    }
}

/// Whether an engine of this build has the id `id`: what `host.speech.use` can be asked for, known
/// before the worker's first look lists them.
pub fn builds(id: &str) -> bool {
    prism_sys::BACKENDS.iter().any(|name| id_for(name) == id)
}

/// The name a module uses for an engine, from the name prism reports.
///
/// Lower case and without punctuation, so it survives a screen reader renaming itself between
/// versions: "PCTalker" and "PC-Talker" are the same id. This is the only string in the list
/// a module should ever compare, which is why it is derived rather than passed through.
fn id_for(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

#[cfg(test)]
mod tests {
    //! The worker with engines that only write down what they were given. Nothing here opens an
    //! engine or makes a sound.
    use super::*;

    const INTERNAL: prism_sys::Error = prism_sys::Error(9);

    /// What the engines do, and what was done with them.
    struct Stage {
        opens: bool,
        /// Keeps an opening from finishing.
        hold: bool,
        refuses: bool,
        speaking: Result<bool, prism_sys::Error>,
        tries: usize,
        open_now: usize,
        said: Vec<(String, bool)>,
    }

    #[derive(Clone)]
    struct Engines(Arc<Mutex<Stage>>);

    impl Engines {
        fn new(opens: bool) -> Self {
            Engines(Arc::new(Mutex::new(Stage {
                opens,
                hold: false,
                refuses: false,
                speaking: Ok(false),
                tries: 0,
                open_now: 0,
                said: Vec::new(),
            })))
        }

        fn with<R>(&self, f: impl FnOnce(&mut Stage) -> R) -> R {
            f(&mut self.0.lock().unwrap())
        }

        fn said(&self) -> Vec<(String, bool)> {
            self.with(|s| s.said.clone())
        }

        /// The plain voice, or a chosen one, over these engines, with waits of milliseconds.
        fn voice(&self, chosen: bool, rest_after: Duration) -> Fallback {
            let engines = self.clone();
            let times = Times {
                poll: Duration::from_millis(1),
                rest_after,
                next_try: |_, _| Duration::from_millis(2),
            };
            Fallback::with(times, chosen, move || engines)
        }
    }

    struct Open(Engines);

    impl Drop for Open {
        fn drop(&mut self) {
            self.0.with(|s| s.open_now -= 1);
        }
    }

    impl Voices for Engines {
        type Voice = Open;
        fn open(&mut self) -> Result<Open, String> {
            self.with(|s| s.tries += 1);
            until("the opening is let go", || self.with(|s| !s.hold));
            self.with(|s| {
                if s.opens {
                    s.open_now += 1;
                    Ok(Open(self.clone()))
                } else {
                    Err("no audio output".to_string())
                }
            })
        }
        fn look(&mut self) -> Vec<super::super::Engine> {
            vec![super::super::Engine {
                id: "fake".into(),
                name: "Fake".into(),
                screen_reader: false,
                available: true,
            }]
        }
    }

    impl Voice for Open {
        fn name(&self) -> String {
            "Fake".into()
        }
        fn speak(&self, text: &str, interrupt: bool) -> Result<(), prism_sys::Error> {
            self.0.with(|s| {
                if s.refuses {
                    return Err(INTERNAL);
                }
                s.said.push((text.to_string(), interrupt));
                Ok(())
            })
        }
        fn is_speaking(&self) -> Result<bool, prism_sys::Error> {
            self.0.with(|s| s.speaking)
        }
    }

    fn until(what: &str, mut reached: impl FnMut() -> bool) {
        let began = Instant::now();
        while !reached() {
            assert!(began.elapsed() < Duration::from_secs(20), "never: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn lines(of: &[(&str, bool)]) -> Vec<(String, bool)> {
        of.iter().map(|(t, i)| (t.to_string(), *i)).collect()
    }

    const LONG: Duration = Duration::from_secs(600);

    /// While the engine opens, two controls come by, name and value each: the second is said, and
    /// whole, and nothing stays counted.
    #[test]
    fn what_waits_for_the_opening_follows_the_queue_rule() {
        let engines = Engines::new(true);
        engines.with(|s| s.hold = true);
        let voice = engines.voice(false, LONG);
        for (text, interrupt) in [("Cutoff", true), ("440 Hz", false), ("Resonance", true), ("12 %", false)] {
            assert_eq!(voice.say(text, interrupt), Taken::Queued);
        }
        assert!(voice.busy());
        engines.with(|s| s.hold = false);
        until("both are said and nothing is left", || !voice.busy());
        assert_eq!(engines.said(), lines(&[("Resonance", true), ("12 %", false)]));

        // The plain line behind an interrupting one stays plain, or it would cut the first off.
        assert_eq!(voice.say("Saved", false), Taken::Queued);
        until("it is said", || engines.said().len() == 3);
        assert_eq!(engines.said()[2], ("Saved".to_string(), false));
    }

    /// No audio output: the callers are told, nobody waits, the list is there all the same, and
    /// the voice that opens in the end says the newest announcement and nothing older.
    #[test]
    fn a_voice_that_opens_late_says_only_the_newest_announcement() {
        let engines = Engines::new(false);
        let voice = engines.voice(false, LONG);
        until("the first opening has failed", || voice.is_failing());
        until("the list is filled", || !voice.engines().is_empty());
        for (text, interrupt) in [("Cutoff", true), ("440 Hz", false), ("Resonance", true), ("12 %", false)] {
            assert_eq!(voice.say(text, interrupt), Taken::Kept);
        }
        assert!(!voice.busy(), "quitting would wait for a voice that may never open");
        let tries = engines.with(|s| s.tries);
        until("it is tried again", || engines.with(|s| s.tries) > tries + 1);
        assert!(!voice.busy());
        assert_eq!(engines.said(), vec![]);

        engines.with(|s| s.opens = true);
        until("both are said", || engines.said().len() == 2);
        assert_eq!(engines.said(), lines(&[("Resonance", true), ("12 %", false)]));
        assert_eq!(voice.say("Back", true), Taken::Queued);
    }

    /// Lines counted before the first opening failed must not be waited for after it.
    #[test]
    fn a_line_from_before_the_failure_is_kept_and_no_longer_counted() {
        let engines = Engines::new(false);
        engines.with(|s| s.hold = true);
        let voice = engines.voice(false, LONG);
        assert_eq!(voice.say("Cutoff", true), Taken::Queued);
        assert!(voice.busy());
        engines.with(|s| s.hold = false);
        until("the count is settled", || !voice.busy());
        engines.with(|s| s.opens = true);
        until("it is said", || engines.said() == lines(&[("Cutoff", true)]));
    }

    /// A chosen engine that cannot open gives back what it had taken and refuses what comes after,
    /// and is the voice again once it opens.
    #[test]
    fn a_chosen_engine_that_cannot_open_sends_its_lines_the_ordinary_way() {
        let engines = Engines::new(false);
        engines.with(|s| s.hold = true);
        let voice = engines.voice(true, LONG);
        assert_eq!(voice.say("Cutoff", true), Taken::Queued);
        assert_eq!(voice.say("Resonance", true), Taken::Queued);
        assert_eq!(voice.say("12 %", false), Taken::Queued);
        engines.with(|s| s.hold = false);
        until("nobody waits any more", || !voice.busy());
        assert_eq!(voice.returned(), ["Resonance", "12 %"]);
        assert_eq!(voice.say("Volume", true), Taken::Refused);
        assert_eq!(engines.said(), vec![]);

        engines.with(|s| s.opens = true);
        until("it opens after all", || !voice.is_failing());
        assert_eq!(voice.say("Pan", true), Taken::Queued);
        until("it is said", || engines.said() == lines(&[("Pan", true)]));

        // A line an open engine turns down goes the same way with all that wait behind it, and
        // the engine is opened afresh.
        engines.with(|s| s.refuses = true);
        assert_eq!(voice.say("Width", true), Taken::Queued);
        until("it is settled", || !voice.busy());
        assert_eq!(voice.returned(), ["Width"]);
        engines.with(|s| s.refuses = false);
        until("it is open again", || !voice.is_failing());
        assert_eq!(engines.with(|s| s.open_now), 1);
        assert_eq!(voice.say("Depth", true), Taken::Queued);
        until("it is said", || engines.said() == lines(&[("Pan", true), ("Depth", true)]));
    }

    /// The plain voice has nothing behind it, so one line it refuses does not close it.
    #[test]
    fn the_plain_voice_is_not_given_up_for_a_line_it_refuses() {
        let engines = Engines::new(true);
        let voice = engines.voice(false, LONG);
        engines.with(|s| s.refuses = true);
        assert_eq!(voice.say("Width", true), Taken::Queued);
        until("it is settled", || !voice.busy());
        assert!(!voice.is_failing());
        engines.with(|s| s.refuses = false);
        assert_eq!(voice.say("Depth", true), Taken::Queued);
        until("it is said", || engines.said() == lines(&[("Depth", true)]));
        assert_eq!(engines.with(|s| s.tries), 1);
    }

    /// An engine returns from `speak` at once and speaks on: that is waited for, and an engine that
    /// answers the question with an error is not.
    #[test]
    fn busy_until_the_engine_has_finished_speaking() {
        let engines = Engines::new(true);
        engines.with(|s| s.speaking = Ok(true));
        let voice = engines.voice(false, LONG);
        voice.say("a long sentence", true);
        until("the engine has it", || engines.said().len() == 1);
        for _ in 0..20 {
            assert!(voice.busy(), "the end of the process would cut the sentence off");
            std::thread::sleep(Duration::from_millis(1));
        }
        engines.with(|s| s.speaking = Ok(false));
        until("it is finished", || !voice.busy());

        engines.with(|s| s.speaking = Err(INTERNAL));
        voice.say("another", true);
        until("an error is no reason to wait", || engines.said().len() == 2 && !voice.busy());
    }

    /// Opened at start whatever follows, closed as soon as a screen reader speaks, opened for the
    /// first line it does not take, and closed again only some time after the last one.
    #[test]
    fn the_plain_voice_is_open_only_while_it_is_needed() {
        let engines = Engines::new(true);
        let voice = engines.voice(false, Duration::from_millis(100));
        let open = || engines.with(|s| s.open_now);
        until("it opens at start", || open() == 1);
        voice.stand_by(true);
        until("it is closed while a screen reader speaks", || open() == 0);

        // The screen reader turns a line down.
        let began = Instant::now();
        assert_eq!(voice.say("Cutoff", true), Taken::Queued);
        until("the line opens it", || engines.said().len() == 1);
        until("it is closed again", || open() == 0);
        assert!(began.elapsed() >= Duration::from_millis(100), "closed before its rest was over");

        // The screen reader is gone.
        voice.stand_by(false);
        until("it opens without a line", || open() == 1);
        voice.say("Resonance", true);
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(open(), 1, "closed although nothing else speaks");
    }

    /// With a screen reader speaking, a voice that would not open is left alone until it is
    /// needed, and what was kept before the screen reader spoke is not said any more.
    #[test]
    fn nothing_is_tried_while_a_screen_reader_speaks_and_no_line_waits() {
        let engines = Engines::new(false);
        let voice = engines.voice(false, LONG);
        until("the first opening has failed", || voice.is_failing());
        assert_eq!(voice.say("Cutoff", true), Taken::Kept);
        voice.stand_by(true);
        until("it has settled", || {
            let before = engines.with(|s| s.tries);
            std::thread::sleep(Duration::from_millis(40));
            engines.with(|s| s.tries) == before
        });
        engines.with(|s| s.opens = true);
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(engines.with(|s| s.open_now), 0);

        assert_eq!(voice.say("Pan", false), Taken::Kept);
        until("it is said", || !engines.said().is_empty());
        assert_eq!(engines.said(), lines(&[("Pan", false)]));
    }

    fn line(text: &str, interrupt: bool, at: Instant) -> Line {
        Line { text: text.into(), interrupt, at, counted: false }
    }

    fn kept(of: &mut Kept, now: Instant) -> Vec<String> {
        of.take(now).into_iter().map(|l| l.text).collect()
    }

    /// One announcement: a line and what follows within a second without interrupting. Anything
    /// else replaces it, and after five minutes it is not true any more.
    #[test]
    fn only_the_newest_announcement_is_kept_and_not_for_ever() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let mut k = Kept::default();
        k.add(line("Cutoff", true, t));
        k.add(line("440 Hz", false, t + Duration::from_millis(5)));
        k.add(line("Resonance", true, t + s(2)));
        k.add(line("12 %", false, t + s(2)));
        assert_eq!(kept(&mut k, t + s(30)), ["Resonance", "12 %"]);
        assert_eq!(kept(&mut k, t + s(30)), [""; 0]);

        k.add(line("Cutoff", true, t));
        k.add(line("Preset loaded", false, t + s(1)));
        assert_eq!(kept(&mut k, t + s(30)), ["Preset loaded"]);

        k.add(line("Cutoff", true, t));
        assert_eq!(kept(&mut k, t + s(299)), ["Cutoff"]);
        k.add(line("Cutoff", true, t));
        assert_eq!(kept(&mut k, t + s(300)), [""; 0]);
    }

    /// When a failed opening is tried again: from the end of the last try, sooner when a line
    /// waits, never faster than every three seconds, and never given up.
    #[test]
    fn the_schedule_of_the_next_try() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let due_after = |failing_for: u64, line_waiting: bool| {
            let f = Failing { since: t, last: t + s(failing_for), tries: 1 };
            f.next_try(line_waiting, &Times::REAL).duration_since(f.last)
        };
        for (failing_for, line_waiting, wait) in [
            (0, false, 3),
            (59, false, 3),
            (60, false, 30),
            (86_400, false, 30),
            (0, true, 3),
            (299, true, 3),
            (300, true, 10),
            (86_400, true, 10),
        ] {
            assert_eq!(due_after(failing_for, line_waiting), s(wait), "{failing_for} s, waiting: {line_waiting}");
        }
    }
}
