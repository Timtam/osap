//! Which lines of a speech queue are still worth saying: the rules that the screen reader's worker
//! (`prism.rs`), the plain voice's (`fallback.rs`) and the loop that hands lines from the one to
//! the other (`mod.rs`) share, pure and tested here.

use std::time::{Duration, Instant};

/// A line handed over longer ago than this is not worth saying once a screen reader says, or has
/// said, what came after it.
///
/// It matters when a wedged screen reader finally unblocks, which hands back everything queued
/// behind it at once, and when a voice that took seconds to open finds the screen reader speaking
/// by then. A control's name from two minutes ago is worse than nothing: the user moved on long
/// since, and a voice that describes the past cannot be trusted about the present.
pub(super) const STALE: Duration = Duration::from_secs(1);

/// A line that a worker took and could not say, on its way to being said another way.
pub(super) struct Unsaid {
    pub text: String,
    /// When it was handed to that worker.
    pub at: Instant,
}

/// What is still to be said of the lines that came back, `interrupted` being when the last
/// interrupting line went out.
///
/// The rule of [`drop_overtaken`], for lines that left the queue and come back to one that has
/// moved on: an interrupting line makes stale what was handed over before it. Said after it, the
/// old control would pass for the current one.
pub(super) fn not_overtaken(unsaid: Vec<Unsaid>, interrupted: Option<Instant>) -> Vec<String> {
    unsaid.into_iter().filter(|l| interrupted.is_none_or(|newest| l.at >= newest)).map(|l| l.text).collect()
}

/// Drops the lines an interrupting one has overtaken, and says how many those were.
///
/// An interrupting line makes stale everything queued BEFORE it, not after. Saying an overtaken
/// line anyway would announce where the cursor used to be, several controls late. But keeping only
/// the newest line would be just as wrong: the overlay says a control's name interrupting and its
/// value straight after, so dropping everything after the interrupt would speak a value whose name
/// was never said. So the last interrupting line stays with all that came behind it, in order, and
/// it is said interrupting still, since what the engine is in the middle of is stale as well.
pub(super) fn drop_overtaken<T>(waiting: &mut Vec<T>, interrupts: impl Fn(&T) -> bool) -> usize {
    let overtaken = waiting.iter().rposition(interrupts).unwrap_or(0);
    waiting.drain(..overtaken);
    overtaken
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The queue after the rule, and how many lines it dropped. A line that starts with `!`
    /// interrupts.
    fn left<'a>(lines: &[&'a str]) -> (Vec<&'a str>, usize) {
        let mut waiting = lines.to_vec();
        let dropped = drop_overtaken(&mut waiting, |l| l.starts_with('!'));
        (waiting, dropped)
    }

    #[test]
    fn a_name_keeps_its_value() {
        assert_eq!(left(&["!Cutoff", "440 Hz"]), (vec!["!Cutoff", "440 Hz"], 0));
    }

    #[test]
    fn of_two_controls_only_the_second_is_said_and_whole() {
        assert_eq!(
            left(&["!Cutoff", "440 Hz", "!Resonance", "12 %"]),
            (vec!["!Resonance", "12 %"], 2)
        );
    }

    #[test]
    fn a_plain_line_behind_an_interrupting_one_is_said_after_it() {
        assert_eq!(left(&["old", "!new", "plain"]), (vec!["!new", "plain"], 1));
    }

    #[test]
    fn plain_lines_alone_all_wait_their_turn() {
        assert_eq!(left(&["one", "two", "three"]), (vec!["one", "two", "three"], 0));
        assert_eq!(left(&[]), (vec![], 0));
    }

    /// A line comes back after the user has moved on: it is dropped, and so is not taken for the
    /// control they are on now. One handed over with the last interrupting line, or after it, is
    /// said.
    #[test]
    fn a_line_that_comes_back_is_said_unless_a_newer_one_interrupted() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        let back = || {
            [("Cutoff", 0), ("Resonance", 50), ("12 %", 51)]
                .map(|(text, at)| Unsaid { text: text.into(), at: t + ms(at) })
                .into()
        };
        assert_eq!(not_overtaken(back(), None), ["Cutoff", "Resonance", "12 %"]);
        assert_eq!(not_overtaken(back(), Some(t + ms(50))), ["Resonance", "12 %"]);
        assert_eq!(not_overtaken(back(), Some(t + ms(60))), [""; 0]);
    }
}
