//! Which lines of a speech queue are still worth saying: one rule for the screen reader's worker
//! (`prism.rs`) and the plain voice's (`fallback.rs`), pure and tested here.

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
}
