//! What the event tap's callback leaves for the run-loop observer to write down: a key, in one
//! atomic word.
//!
//! Its own file for the reason `key_age.rs` has one: arithmetic over two integers, with nothing
//! macOS about it, so `backend/mod.rs` borrows it by `#[path]` under `cfg(test)` and it runs on the
//! machine it is written on. The callback must not lock, allocate or write to the log — a file
//! write in there is the delay that gets the tap switched off (`tap.rs`) — so what a line needs is
//! stored in an atomic slot there, and the observer takes it out at the next turn of the run loop
//! and writes the line. And which key a trace line, or the line about late keys, may name
//! ([`unclaimed_note`], [`late_key_words`]).

use crate::backend::{types_no_character, PassWhy, MASK_CTRL, MASK_WIN};

/// The reasons a captured key is let through, each with a slot of its own, in the order of
/// [`slot`].
pub(crate) const REASONS: [PassWhy; 4] = [PassWhy::OutOfScope, PassWhy::MenuMode, PassWhy::MenuFlag, PassWhy::OwnWindow];

/// The slot of `why`: its place in [`REASONS`]. A new reason goes in both — the match below asks
/// for it, and the assertion after it holds the list to the slots; `tap.rs`'s slots are as many as
/// the list holds.
pub(crate) const fn slot(why: PassWhy) -> usize {
    match why {
        PassWhy::OutOfScope => 0,
        PassWhy::MenuMode => 1,
        PassWhy::MenuFlag => 2,
        PassWhy::OwnWindow => 3,
    }
}

// Each reason listed at its own slot, checked where it is built.
const _: () = {
    let mut i = 0;
    while i < REASONS.len() {
        assert!(slot(REASONS[i]) == i, "a reason not at its slot");
        i += 1;
    }
};

/// Set in every word that holds a key, so that 0 is a slot with none — vk 0 with mask 0 included.
const HELD: u64 = 1 << 40;

/// A key and its mask, as one word for a slot: never 0.
pub(crate) const fn pack(vk: u32, mask: u8) -> u64 {
    HELD | ((mask as u64) << 32) | vk as u64
}

/// The key and the mask a slot's word holds; `None` for an empty slot.
pub(crate) const fn unpack(word: u64) -> Option<(u32, u8)> {
    if word & HELD == 0 {
        return None;
    }
    Some((word as u32, (word >> 32) as u8))
}

/// What the trace says of a key-down nothing had claimed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unclaimed {
    /// Its own line, with its key and mask: `tap: saw vk 0x25 mask 0, nothing had claimed it`.
    Named,
    /// Counted, and the count said at most every ten seconds (`tap.rs`, `UNNAMED_EVERY_MS`): `tap: 3
    /// unclaimed character key(s) since the last count, not named (a count at most every 10 s)`.
    Counted,
}

/// The vk [`unclaimed_note`] is asked with for a keycode that has no Win32 key: no key's.
pub(crate) const NO_VK: u32 = 0;

/// Whether the trace names a key-down nothing had claimed — `vk` held with `mask` — or only counts
/// it.
///
/// The event tap sees every key typed on the Mac, into any application, so a trace line per
/// unclaimed key is the text being typed: the developer's Mac test (2026-11-11) logged his notes on
/// that test key by key while another application was in front and no overlay was up, and a
/// password typed anywhere would have landed in the log the same way — a log that travels. What the
/// line is for is the question the Control-Option experiment turned on (`tap.rs`): did the key
/// reach the tap at all, or did nothing claim it. A key that types no character answers that as
/// well as any, and is named (`crate::backend::types_no_character`): the arrows, Tab, Return and
/// the keypad's Enter, Escape, the F-keys, Home, End, Page Up and Page Down, and Delete and Forward
/// Delete. So is any key held with Command or Control (the Ctrl and Win roles), which types none.
/// Every other key is counted: letters, digits, punctuation, Space, the keypad's digits and signs, a
/// keycode with no Win32 key ([`NO_VK`]) — and those held with Shift or Option alone, which on a Mac
/// type characters as well (Option-L is `@` on a German keyboard).
pub(crate) const fn unclaimed_note(vk: u32, mask: u8) -> Unclaimed {
    if mask & (MASK_CTRL | MASK_WIN) != 0 || types_no_character(vk) {
        Unclaimed::Named
    } else {
        Unclaimed::Counted
    }
}

/// How the line about keys that reached the tap late names the last of them, from its slot's word
/// ([`pack`]): by its vk where the trace would name it ([`unclaimed_note`]) — `vk 0x25` — and
/// otherwise only as a character key, which names no character typed into whatever was in front.
pub(crate) fn late_key_words(word: u64) -> String {
    match unpack(word) {
        Some((vk, mask)) if matches!(unclaimed_note(vk, mask), Unclaimed::Named) => format!("vk {vk:#04x}"),
        Some(_) => "a character key, not named".to_string(),
        None => "no key kept".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key and mask comes back as it went in, none of them as an empty slot, and an empty
    /// slot holds none.
    #[test]
    fn a_key_comes_out_of_its_slot_as_it_went_in() {
        for (vk, mask) in [(0, 0), (0x09, 0), (0x0E, 3), (0xFF, 0xFF), (u32::MAX, 1)] {
            let word = pack(vk, mask);
            assert_ne!(word, 0, "{vk:#x} {mask}");
            assert_eq!(unpack(word), Some((vk, mask)));
        }
        assert_eq!(unpack(0), None);
    }

    /// Each reason has a slot of its own, and the list holds each one at its slot.
    #[test]
    fn each_reason_has_its_own_slot() {
        for (i, why) in REASONS.iter().enumerate() {
            assert_eq!(slot(*why), i, "{why:?}");
        }
    }

    /// An unclaimed key that types a character is counted, never named — with Shift or Option too,
    /// which type characters on a Mac — and one that types none, or is held with Command or
    /// Control, is named: the Control-Option question the trace is for is still answered.
    #[test]
    fn the_trace_names_no_typed_character() {
        use crate::backend::{MASK_ALT, MASK_SHIFT};
        use Unclaimed::{Counted, Named};
        // A, Shift-A, Left, Control-Option-H, Tab.
        assert_eq!(unclaimed_note(0x41, 0), Counted);
        assert_eq!(unclaimed_note(0x41, MASK_SHIFT), Counted);
        assert_eq!(unclaimed_note(0x25, 0), Named);
        assert_eq!(unclaimed_note(0x48, MASK_WIN | MASK_ALT), Named);
        assert_eq!(unclaimed_note(0x09, 0), Named);
        // Option-L and Option-Shift-L type characters; Command-L and Control-L do not.
        assert_eq!(unclaimed_note(0x4C, MASK_ALT), Counted);
        assert_eq!(unclaimed_note(0x4C, MASK_ALT | MASK_SHIFT), Counted);
        assert_eq!(unclaimed_note(0x4C, MASK_CTRL), Named);
        assert_eq!(unclaimed_note(0x4C, MASK_WIN), Named);
        // Space, a digit, punctuation, the keypad's 0 and its plus: characters.
        for vk in [0x20, 0x31, 0xBA, 0xDE, 0x60, 0x6B] {
            assert_eq!(unclaimed_note(vk, 0), Counted, "{vk:#04x}");
            assert_eq!(unclaimed_note(vk, MASK_SHIFT), Counted, "{vk:#04x} with Shift");
        }
        // Every key that types none, bare and with Shift (Shift-Tab, Shift-Left).
        for vk in [0x08, 0x09, 0x0D, 0x0E, 0x1B, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2E, 0x70, 0x7B, 0x83, 0x87] {
            assert_eq!(unclaimed_note(vk, 0), Named, "{vk:#04x}");
            assert_eq!(unclaimed_note(vk, MASK_SHIFT), Named, "{vk:#04x} with Shift");
        }
        // Just past the ranges: Space below Page Up, Insert (the Mac's Help) after Down, F24 + 1.
        assert_eq!(unclaimed_note(0x20, 0), Counted);
        assert_eq!(unclaimed_note(0x29, 0), Counted);
        assert_eq!(unclaimed_note(0x88, 0), Counted);
        // A keycode with no Win32 key: counted, unless Command or Control is held.
        assert_eq!(unclaimed_note(NO_VK, 0), Counted);
        assert_eq!(unclaimed_note(NO_VK, MASK_ALT | MASK_SHIFT), Counted);
        assert_eq!(unclaimed_note(NO_VK, MASK_CTRL), Named);
    }

    /// The line about keys that reached the tap late names the last by the trace's rule: Left and
    /// Command-L by their vk; A, Shift-A, Option-L and a keycode with no Win32 key only as a
    /// character key — no `0x41` or `0x4c` in it.
    #[test]
    fn the_late_line_names_no_typed_character() {
        use crate::backend::{MASK_ALT, MASK_SHIFT};
        assert_eq!(late_key_words(pack(0x25, 0)), "vk 0x25");
        assert_eq!(late_key_words(pack(0x4C, MASK_CTRL)), "vk 0x4c");
        for (vk, mask) in [(0x41, 0), (0x41, MASK_SHIFT), (0x4C, MASK_ALT), (NO_VK, 0), (0x20, 0)] {
            let words = late_key_words(pack(vk, mask));
            assert_eq!(words, "a character key, not named", "{vk:#04x} mask {mask}");
        }
        assert_eq!(late_key_words(0), "no key kept");
    }

    /// And every reason there is is on the list: as many as `PassWhy` has variants (backend/mod.rs),
    /// so that none is left without a slot.
    #[test]
    fn every_reason_is_listed() {
        const BACKEND: &str = include_str!("../mod.rs");
        let at = BACKEND.find("pub enum PassWhy {").unwrap();
        let body = &BACKEND[at..at + BACKEND[at..].find("\n}\n").unwrap()];
        let variants = body
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|l| l.ends_with(',') && l.starts_with(|c: char| c.is_ascii_uppercase()))
            .count();
        assert_eq!(variants, REASONS.len());
    }
}
