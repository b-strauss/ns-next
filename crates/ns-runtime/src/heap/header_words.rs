//! Which words of the interpreter's header a compiled frame holds.

use super::frame_header;

/// Which words of the interpreter's header a frame holds while its code runs,
/// each where the interpreter has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HeaderWords(u16);

impl Default for HeaderWords {
    /// Baseline code's, whose frame is the interpreter's.
    fn default() -> Self {
        HeaderWords::ALL
    }
}

/// What optimized code does that needs a word of the header.
#[cfg(ns_jit)]
#[derive(Clone, Copy)]
pub(crate) struct HeaderUse {
    /// Its body is a block's: the closure, and whether the call counted.
    pub(crate) runs_a_block: bool,
    /// Its body is one of a class's initializers, which its flags tell apart.
    pub(crate) initializes: bool,
    /// It may reify its frame.
    pub(crate) reifies: bool,
    /// It notes that a block was made that reads its registers.
    pub(crate) notes_retained: bool,
    /// Its body addresses its own slots.
    pub(crate) addresses_own_slots: bool,
}

impl HeaderWords {
    pub(crate) const ALL: HeaderWords = HeaderWords((1 << frame_header::COUNT) - 1);

    /// The words optimized code that does what `used` says keeps.
    #[cfg(ns_jit)]
    pub(crate) fn of_optimized(used: HeaderUse) -> HeaderWords {
        let mut kept = 1 << frame_header::RETURN_ADDRESS
            | 1 << frame_header::RECEIVER
            | 1 << frame_header::CURRENT_CLASS;
        if used.runs_a_block {
            kept |= 1 << frame_header::OPERAND;
        }
        if used.runs_a_block || used.initializes || used.reifies || used.notes_retained {
            kept |= 1 << frame_header::FLAGS;
        }
        if used.reifies {
            kept |= 1 << frame_header::REIFIED | 1 << frame_header::PROGRAM_COUNTER;
        }
        if used.addresses_own_slots {
            kept |= 1 << frame_header::GUARD | 1 << frame_header::ENTERED_LEVEL;
        }
        HeaderWords(kept)
    }

    /// Whether the header word `field` is among them.
    #[cfg(ns_jit)]
    pub(crate) fn hold(self, field: usize) -> bool {
        self.0 >> field & 1 == 1
    }

    /// Those of them that hold a value.
    #[cfg(ns_jit)]
    pub(crate) fn tagged(self) -> impl Iterator<Item = usize> {
        TAGGED.into_iter().filter(move |field| self.hold(*field))
    }
}

/// The header words that hold a value and no number.
#[cfg(ns_jit)]
pub(super) const TAGGED: [usize; 4] = [
    frame_header::RECEIVER,
    frame_header::CURRENT_CLASS,
    frame_header::OPERAND,
    frame_header::REIFIED,
];
