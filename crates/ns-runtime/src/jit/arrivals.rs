//! What a refused switch into optimized code says of the frames that reach a
//! loop's head, and the record of it a body keeps
//! (`docs/design/execution.md`, "A refused switch leads to a copy that takes
//! the frame").
//!
//! A copy compiled while a loop's variable held one kind of value takes no
//! frame that comes to the loop's head with another: the code past the head
//! rests on the kind. The refusal is feedback, as a trap is. It names every
//! register of the head that failed and what the frame brought in it, and the
//! next compile for the same key takes that for one more way into the loop.
//!
//! So does what a frame shares its registers with. Where a copy keeps a loop
//! apart by it (`optimizing::split`) and has no way for the frame, the next
//! compile lays one out.
//!
//! A record only climbs: a register's `Arrived` in its lattice, a head's
//! registers by one more, `reached` from false to true, `sharing` by its
//! order. A compile that read
//! it therefore never takes less than one that read it earlier.

#[cfg(ns_jit)]
use super::CustomizationKey;
use super::optimizing::graph::{SharingState, ValueKind};

/// What refused frames brought in a register at a loop's head: a kind they all
/// had, or `Any`, above every kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arrived {
    SmallInteger,
    Boolean,
    Float,
    Any,
}

impl Arrived {
    /// The least that says both: one kind where they agree, `Any` otherwise.
    fn joined(self, other: Arrived) -> Arrived {
        if self == other { self } else { Arrived::Any }
    }

    /// The kind a value that may have come this way has at most.
    pub(crate) fn kind(self) -> ValueKind {
        match self {
            Arrived::SmallInteger => ValueKind::SmallInteger,
            Arrived::Boolean => ValueKind::Boolean,
            Arrived::Float | Arrived::Any => ValueKind::Unknown,
        }
    }
}

/// What a compile knows of the refused frames at one loop's head of the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoopArrivals {
    /// The program counter of the loop's head.
    pub(crate) head: u32,
    /// Whether a frame stood at the head while the copy had no poll there: the
    /// code before the loop ran, whatever its sites say
    /// (`Snapshot::run_to_reached_loops`).
    pub(crate) reached: bool,
    /// The registers a frame failed a fact of, each once and ascending, and what
    /// came in it.
    pub(crate) registers: Vec<(u16, Arrived)>,
    /// The most a frame that no poll of the head takes shares its registers
    /// with a block (`RefusedAt::NoSharingWay`).
    pub(crate) sharing: SharingState,
}

impl LoopArrivals {
    #[cfg(any(ns_jit, test))]
    fn join(&mut self, refused: &RefusedAt) {
        let failed = match refused {
            RefusedAt::NoPoll(sharing) => {
                self.reached = true;
                self.sharing = self.sharing.max(*sharing);
                return;
            }
            RefusedAt::NoSharingWay(sharing) => {
                self.sharing = self.sharing.max(*sharing);
                return;
            }
            RefusedAt::Values(failed) => failed,
        };
        debug_assert!(
            failed.is_sorted_by(|(first, _), (second, _)| first < second),
            "internal: a refusal names each register once, ascending"
        );
        // One walk over both, since a frame refused at every run-out joins again
        // each time.
        let mut known = std::mem::take(&mut self.registers).into_iter().peekable();
        let mut failed = failed.iter().copied().peekable();
        loop {
            #[cfg(test)]
            tests::count_a_step();
            let next = match (known.peek(), failed.peek()) {
                (Some((first, _)), Some((second, _))) if first == second => known
                    .next()
                    .zip(failed.next())
                    .map(|((register, known), (_, arrived))| (register, known.joined(arrived))),
                (Some((first, _)), Some((second, _))) if second < first => failed.next(),
                (Some(_), _) => known.next(),
                (None, _) => failed.next(),
            };
            let Some(joined) = next else { break };
            self.registers.push(joined);
        }
    }
}

/// Why a body's own copy refused a frame at a loop's head, where another copy
/// could take it.
#[cfg(any(ns_jit, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RefusedAt {
    /// The copy lays out no way around the loop, or, for a frame that shares
    /// its registers with nothing, none before a block is made; with what the
    /// frame shares them with.
    NoPoll(SharingState),
    /// Every way around the loop is one of frames that share their registers
    /// otherwise than this one, as said.
    NoSharingWay(SharingState),
    /// Every register that failed a fact, each once and ascending, and what it
    /// held.
    Values(Vec<(u16, Arrived)>),
}

/// The most replacing compiles a loop's head asks for, for one key: each waits
/// four times the last wait, so that a loop whose variables keep changing costs
/// two compiles and no more.
#[cfg(ns_jit)]
pub(crate) const MOST_REPLACEMENTS: u8 = 2;

/// A body's record of one loop's head for one key of its copies, `None` for
/// its uncustomized one: read by that key's compiles alone.
#[cfg(ns_jit)]
#[derive(Debug, Clone)]
struct HeadRecord {
    key: Option<CustomizationKey>,
    arrivals: LoopArrivals,
    /// Whether a frame was refused since the copy that stands was compiled, so
    /// that the next run-out at the head asks for one in its place.
    wanted: bool,
    /// The replacing compiles the head has asked for.
    replacements: u8,
}

/// The records of a body (`JitSlot::arrivals`): one a loop's head and key at
/// most, made at the head's first refusal, each of at most the body's
/// registers. Each question walks them once.
#[cfg(ns_jit)]
#[derive(Debug, Default)]
pub(crate) struct ArrivalRecords(Vec<HeadRecord>);

#[cfg(ns_jit)]
impl ArrivalRecords {
    fn find(&mut self, key: Option<CustomizationKey>, head: u32) -> Option<&mut HeadRecord> {
        self.0
            .iter_mut()
            .find(|record| record.key == key && record.arrivals.head == head)
    }

    /// Joins `refused` with what is known of `head` for `key`. Answers how many
    /// waits, each four times the last, the replacing compile it now asks for
    /// has to wait beyond the copy's own, where no refusal asked for one since
    /// the copy was compiled; `None` where one did, or the head has had every
    /// compile it gets.
    pub(crate) fn note(
        &mut self,
        key: Option<CustomizationKey>,
        head: u32,
        refused: &RefusedAt,
    ) -> Option<u8> {
        if self.find(key, head).is_none() {
            self.0.push(HeadRecord {
                key,
                arrivals: LoopArrivals {
                    head,
                    reached: false,
                    registers: Vec::new(),
                    sharing: SharingState::Free,
                },
                wanted: false,
                replacements: 0,
            });
        }
        let record = self.find(key, head).expect("internal: made above");
        record.arrivals.join(refused);
        if record.wanted || record.replacements >= MOST_REPLACEMENTS {
            return None;
        }
        record.wanted = true;
        Some(record.replacements + 1)
    }

    /// What the head `head` may still ask for, for `key`.
    pub(crate) fn asks(&self, key: Option<CustomizationKey>, head: u32) -> Asks {
        let record = self
            .0
            .iter()
            .find(|record| record.key == key && record.arrivals.head == head);
        match record {
            Some(record) if record.wanted => Asks::Replacement,
            Some(record) if record.replacements >= MOST_REPLACEMENTS => Asks::Nothing,
            _ => Asks::Refusal,
        }
    }

    /// What a compile for `key` reads, by ascending head.
    pub(crate) fn of_key(&self, key: Option<CustomizationKey>) -> Vec<LoopArrivals> {
        let mut arrivals: Vec<LoopArrivals> = (self.0.iter())
            .filter(|record| record.key == key)
            .map(|record| record.arrivals.clone())
            .collect();
        arrivals.sort_unstable_by_key(|arrivals| arrivals.head);
        arrivals
    }

    /// Settles every head of `key` that wanted a replacement: a copy compiled
    /// from the records stands, or, where the compiler refused it, `closed`
    /// keeps the heads from asking again. `counts` where it was a replacing
    /// compile. A head the copy still takes not every frame at that its record
    /// speaks of, as `takes` says, is closed too: another compile would do no
    /// better.
    pub(crate) fn settle(
        &mut self,
        key: Option<CustomizationKey>,
        counts: bool,
        closed: bool,
        takes: impl Fn(&LoopArrivals) -> bool,
    ) {
        for record in self.0.iter_mut().filter(|record| record.key == key) {
            let hopeless = !takes(&record.arrivals);
            if record.wanted {
                record.wanted = false;
                record.replacements += u8::from(counts);
                if closed {
                    record.replacements = MOST_REPLACEMENTS;
                }
            }
            if hopeless {
                record.replacements = MOST_REPLACEMENTS;
            }
        }
    }

    /// Drops the records of every key `stale` names, whose ids another
    /// application may be minted.
    pub(crate) fn forget(&mut self, stale: impl Fn(CustomizationKey) -> bool) {
        self.0
            .retain(|record| record.key.is_none_or(|key| !stale(key)));
    }
}

/// What a run-out at a loop's head the copy refused leads to
/// (`ArrivalRecords::asks`).
#[cfg(ns_jit)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asks {
    /// The frame's try at the interpreter's next backward jump, whose refusal
    /// is recorded.
    Refusal,
    /// The compile that replaces the copy, whose wait ran out.
    Replacement,
    /// Nothing: the head has had every compile it gets.
    Nothing,
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{Arrived, LoopArrivals, RefusedAt, SharingState};

    const ALL: [Arrived; 4] = [
        Arrived::SmallInteger,
        Arrived::Boolean,
        Arrived::Float,
        Arrived::Any,
    ];

    // spec: vm.machine.refusal-is-feedback
    #[test]
    fn what_arrived_only_climbs() {
        for first in ALL {
            for second in ALL {
                let joined = first.joined(second);
                assert_eq!(joined, second.joined(first));
                assert_eq!(joined.joined(first), joined, "a join holds what it joined");
                assert_eq!(joined.joined(second), joined);
                assert!(joined == first || joined == Arrived::Any);
            }
        }
    }

    thread_local! {
        /// The steps joins have taken, each past a register of one side or both.
        static STEPS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn count_a_step() {
        STEPS.set(STEPS.get() + 1);
    }

    /// A refusal repeated at every run-out looks at each register of the record
    /// and of the refusal once, however many there are.
    // spec: vm.machine.refusal-is-feedback
    #[test]
    fn a_join_looks_at_each_register_once() {
        let every = |step: usize, kind| -> Vec<(u16, Arrived)> {
            (0..2_000)
                .step_by(step)
                .map(|register| (register, kind))
                .collect()
        };
        let mut arrivals = LoopArrivals {
            head: 5,
            reached: false,
            registers: Vec::new(),
            sharing: SharingState::Free,
        };
        let mut joined = |refused: Vec<(u16, Arrived)>| {
            // One more finds both at their end.
            let most = arrivals.registers.len() + refused.len() + 1;
            STEPS.set(0);
            arrivals.join(&RefusedAt::Values(refused));
            assert!(STEPS.get() <= most, "{} steps for {most}", STEPS.get());
            arrivals.registers.clone()
        };
        joined(every(2, Arrived::Float));
        joined(every(3, Arrived::SmallInteger));
        let first = joined(every(1, Arrived::Float));
        assert_eq!(joined(every(1, Arrived::Float)), first);
        let expected: Vec<(u16, Arrived)> = (0..2_000)
            .map(|register| {
                let turned = register % 3 == 0;
                (register, if turned { Arrived::Any } else { Arrived::Float })
            })
            .collect();
        assert_eq!(first, expected);
    }

    // spec: vm.machine.refusal-is-feedback
    #[test]
    fn a_refusal_is_joined_with_what_is_there() {
        let mut arrivals = LoopArrivals {
            head: 5,
            reached: false,
            registers: Vec::new(),
            sharing: SharingState::Free,
        };
        arrivals.join(&RefusedAt::Values(vec![
            (3, Arrived::Float),
            (4, Arrived::Boolean),
        ]));
        arrivals.join(&RefusedAt::NoPoll(SharingState::Free));
        arrivals.join(&RefusedAt::Values(vec![
            (4, Arrived::SmallInteger),
            (6, Arrived::SmallInteger),
        ]));
        assert!(arrivals.reached);
        assert_eq!(
            arrivals.registers,
            [
                (3, Arrived::Float),
                (4, Arrived::Any),
                (6, Arrived::SmallInteger)
            ]
        );
    }

    #[cfg(ns_jit)]
    // spec: vm.machine.refusal-is-feedback
    #[test]
    fn a_record_is_read_by_the_key_that_refused_alone() {
        use super::{ArrivalRecords, Asks};
        use crate::jit::CustomizationKey;
        use crate::mixin::DispatchId;

        let key = |receiver| {
            Some(CustomizationKey {
                receiver: DispatchId::from_counter(receiver),
                entered: DispatchId::from_counter(9),
            })
        };
        let refused = RefusedAt::Values(vec![(3, Arrived::Float)]);
        let mut records = ArrivalRecords::default();
        assert_eq!(records.note(key(3), 9, &refused), Some(1));
        assert_eq!(records.note(key(3), 5, &refused), Some(1));
        assert_eq!(records.note(key(3), 5, &refused), None, "asked for already");
        let heads = |records: &ArrivalRecords, key| -> Vec<u32> {
            let arrivals = records.of_key(key);
            arrivals.iter().map(|arrivals| arrivals.head).collect()
        };
        assert_eq!(heads(&records, key(3)), [5, 9]);
        assert_eq!(heads(&records, key(4)), []);
        assert_eq!(heads(&records, None), []);
        assert_eq!(records.asks(key(3), 5), Asks::Replacement);
        assert_eq!(records.asks(key(4), 5), Asks::Refusal);
        records.settle(key(3), true, false, |_| true);
        assert_eq!(records.asks(key(3), 5), Asks::Refusal);
        assert_eq!(
            records.note(key(3), 5, &refused),
            Some(2),
            "four times the last wait"
        );
        records.settle(key(3), true, false, |_| true);
        assert_eq!(records.asks(key(3), 5), Asks::Nothing);
        assert_eq!(
            records.asks(key(3), 9),
            Asks::Refusal,
            "each head has its own count"
        );
    }

    /// A head the copy compiled for it still has no poll at, or whose compile
    /// was refused, asks for no other: it would do no better.
    #[cfg(ns_jit)]
    // spec: vm.machine.refusal-is-feedback
    #[test]
    fn a_head_no_compile_helps_asks_no_more() {
        use super::{ArrivalRecords, Asks};

        for (closed, has_poll, asks) in [
            (false, true, Asks::Refusal),
            (false, false, Asks::Nothing),
            (true, true, Asks::Nothing),
        ] {
            let mut records = ArrivalRecords::default();
            records.note(None, 5, &RefusedAt::NoPoll(SharingState::Free));
            records.settle(None, true, closed, |_| has_poll);
            assert_eq!(records.asks(None, 5), asks, "{closed} {has_poll}");
        }
    }
}
