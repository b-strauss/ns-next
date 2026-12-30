//! Where every value of a copy of optimized code lies at every address
//! somebody may meet its frame at (`docs/design/execution.md`, "The
//! descriptions"): at each call's return address, and at each address its
//! code hands an exit or a leaf, the scopes the frame stands for, each
//! register they still need and its place, the blocks the compile
//! eliminated, and which words of the frame are tagged; and apart from
//! those, where only the run knows whether a scope made a block that names
//! its registers by reference, what the frame holds for such a block alone
//! and the word that says whether it does. `Descriptions` is one a copy,
//! and counts from the copy's start and from the frame's register 0 only:
//! it holds no address and no handle, so that neither a compaction of the
//! code zone nor a collection changes it.
//!
//! The form is a stream of variable-length numbers in which equal records
//! -- a scope's with the scopes it is inlined into, a point's objects, a
//! whole point -- share one place, and a pool of bitmaps in which equal ones
//! do (`shared_or_added`). A point lists registers times scopes, and neighbouring
//! points differ in the innermost scope alone, so that what a caller's
//! registers take is paid once a send, not once a point inside it.

use std::collections::hash_map::Entry;
use std::hash::{BuildHasher, BuildHasherDefault, Hash, Hasher};

use super::liveness::Resumes;
use crate::bytecode::UnwindMarker;
use crate::hash::{IdentityMap, MULTIPLIER};
use crate::heap::CodeId;
use crate::heap::walk::{PhysicalFrame, StackPosition};

/// A word of a frame of optimized code, counted from the frame's register
/// 0. A type of its own beside `StackPosition`, which counts from the
/// stack's outermost end: a description is one a copy and does not know
/// where a frame of it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FrameSlot(pub(crate) u16);

impl FrameSlot {
    /// Where the word lies in `frame`, whose body takes `argument_count`
    /// arguments.
    pub(crate) fn position(self, frame: PhysicalFrame, argument_count: u16) -> StackPosition {
        frame
            .register_base(argument_count)
            .register(u32::from(self.0))
    }
}

/// A word of a frame's raw area, counted as `Location::RawSlot` counts it.
/// It lies in the frame past every register of it and of its inlined scopes
/// (`r[vm.machine.raw-area]`), where no `FrameSlot` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawSlot(pub(crate) u16);

/// Where a value of a frame of optimized code lies. `walk::Place` for a
/// frame whose position is not known; a register that is nowhere because
/// the frame needs it no more is not named, and a field of a frame object
/// is no place of a frame that stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DescribedPlace {
    /// In the tagged word.
    Tagged(FrameSlot),
    /// In the raw word, a `Float64`'s bits.
    Raw(RawSlot),
    /// Nowhere: its value is always the word of these bits, which names no
    /// object.
    Constant(u64),
    /// In the machine register of this number.
    Register(u8),
    /// In the float register of this number.
    FloatRegister(u8),
    /// Nowhere: its value is the point's object of this number, which the
    /// code has not made.
    Virtual(u16),
}

/// What the value of the call a point stands in becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultKind {
    /// Nothing: the point is no call's return.
    None,
    /// Nothing: the point is the code's entry, where the frame holds what its
    /// call handed over and no register past its header. What the
    /// interpreter's push fills those with fills them there
    /// (`Heap::fill_registers_as_pushed`).
    Entered,
    /// The tagged value of this register of the innermost scope.
    Tagged(u16),
}

/// An object the code has not made, which a rebuilt frame needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VirtualObject {
    /// The block of the body `code_id` whose `MakeClosure` the scope `home`
    /// runs, over the values at `copied`, each with the register of `home`
    /// it was copied from, which keeps the value while the block is not
    /// made.
    Block {
        code_id: CodeId,
        home: u16,
        copied: Vec<(u16, DescribedPlace)>,
    },
}

/// An unwind marker's scope inlined into the scope that lists it: which
/// kind it is, and where the registers its marker names lie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProtectedScope {
    pub(crate) scope: u16,
    pub(crate) marker: UnwindMarker,
    pub(crate) registers: Vec<(u16, FrameSlot)>,
}

/// The word of a frame that says at run time whether a scope of it made a
/// block naming its registers by reference, and the bit of the tagged word
/// that does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NotedWord {
    pub(crate) slot: FrameSlot,
    pub(crate) bit: u8,
}

/// What a scope needs beside its registers where its frame made a block
/// naming some by reference, and only there
/// (`r[runtime.memory.variable-lifetime]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RetainedRegisters {
    /// Whether it made one.
    pub(crate) noted: NotedWord,
    /// Each register only such a block still reads, ascending, and its
    /// place, in the scope's numbering: the arguments of the callee it
    /// waits for among them, which are its own registers too.
    pub(crate) registers: Vec<(u16, DescribedPlace)>,
}

/// A scope a frame stands for at a point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopeDescription {
    /// Its number among the copy's scopes (`graph::ScopeId`).
    pub(crate) scope: u16,
    pub(crate) program_counter: u32,
    pub(crate) resumes: Resumes,
    pub(crate) receiver: DescribedPlace,
    /// The word its recorded guard lies in, for a scope whose code
    /// addresses its own slots.
    pub(crate) guard: Option<FrameSlot>,
    /// For a block's scope, its activation's closure: the object of a
    /// block that was never made, or the frame word the call of one that
    /// was wrote it into.
    pub(crate) runs: Option<DescribedPlace>,
    pub(crate) protected: Vec<ProtectedScope>,
    /// Each register the frame still needs whichever blocks it made,
    /// ascending, and its place; one named neither here nor in `retained`
    /// is dead.
    pub(crate) registers: Vec<(u16, DescribedPlace)>,
    /// Those it needs only where it made a block naming them by reference,
    /// for a scope whose run decides whether it does; `None` for one of which
    /// the code itself says it (`retains`).
    pub(crate) retained: Option<RetainedRegisters>,
    /// Whether it made such a block, where the code itself says so
    /// (`graph::Retention::Made`): `registers` then are all it needs.
    pub(crate) retains: bool,
}

/// What a frame is at one address of its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Point {
    pub(crate) result: ResultKind,
    /// Innermost first, the body's own last.
    pub(crate) scopes: Vec<ScopeDescription>,
    /// The objects its places name by number.
    pub(crate) objects: Vec<VirtualObject>,
}

/// Hands `visit` each of `places` but the blocks among `objects` they name,
/// and for those the places of what they copied.
fn each_place(
    places: impl Iterator<Item = DescribedPlace>,
    objects: &[VirtualObject],
    mut visit: impl FnMut(DescribedPlace),
) {
    let mut followed = vec![false; objects.len()];
    // The blocks named and not followed yet.
    let mut pending: Vec<u16> = Vec::new();
    let mut meet = |pending: &mut Vec<u16>, place: DescribedPlace| match place {
        DescribedPlace::Virtual(number) => pending.push(number),
        place => visit(place),
    };
    for place in places {
        meet(&mut pending, place);
    }
    while let Some(number) = pending.pop() {
        let number = usize::from(number);
        if !std::mem::replace(&mut followed[number], true) {
            let VirtualObject::Block { copied, .. } = &objects[number];
            for (_, place) in copied {
                meet(&mut pending, *place);
            }
        }
    }
}

/// The map of the tagged words of the frame that `places` and the blocks
/// among `objects` they name lie in.
fn tagged_words_of(
    places: impl Iterator<Item = DescribedPlace>,
    objects: &[VirtualObject],
) -> Vec<u64> {
    let mut map = Vec::new();
    each_place(places, objects, |place| {
        if let DescribedPlace::Tagged(slot) = place {
            add_slot(&mut map, slot);
        }
    });
    map
}

impl Point {
    /// Every place the point names, but for those only a retaining scope
    /// needs.
    fn places(&self) -> impl Iterator<Item = DescribedPlace> + '_ {
        self.scopes.iter().flat_map(|scope| {
            std::iter::once(scope.receiver)
                .chain(scope.runs)
                .chain(scope.registers.iter().map(|(_, place)| *place))
                .chain(scope.protected.iter().flat_map(|protected| {
                    protected
                        .registers
                        .iter()
                        .map(|(_, slot)| DescribedPlace::Tagged(*slot))
                }))
        })
    }

    /// The map of every tagged word of the frame a place of the point
    /// names, but for those only a retaining scope needs.
    fn tagged_words(&self) -> Vec<u64> {
        tagged_words_of(self.places(), &self.objects)
    }

    /// For each scope whose run decides whether it retains its registers,
    /// the word that says so and the map of the tagged words it then needs.
    fn retained_words(&self) -> impl Iterator<Item = (NotedWord, Vec<u64>)> + '_ {
        self.scopes
            .iter()
            .filter_map(|scope| scope.retained.as_ref())
            .map(|retained| {
                let places = retained.registers.iter().map(|(_, place)| *place);
                (retained.noted, tagged_words_of(places, &self.objects))
            })
    }
}

impl Point {
    /// Hands `visit` every tagged word of the frame a place of the point
    /// names, those only a scope that made a block needs where `holds` says
    /// of the word that notes it that it made one: some more than once.
    /// Decoded from the point, for the one address in two that has no map of
    /// its own, the refused call's (`Descriptions::refused`).
    pub(crate) fn each_tagged_word(
        &self,
        holds: impl Fn(NotedWord) -> bool,
        mut visit: impl FnMut(FrameSlot),
    ) {
        let mut visit_all = |words: &[u64]| SlotMap { words }.slots().for_each(&mut visit);
        visit_all(&self.tagged_words());
        for (noted, words) in self.retained_words() {
            if holds(noted) {
                visit_all(&words);
            }
        }
    }

    /// Hands `visit` every machine register a place of the point names a
    /// tagged word in, as `each_tagged_word` does the words of the frame:
    /// what a frame node's template takes an operand in, which only its exits
    /// and a refused call find there.
    pub(crate) fn each_tagged_register(
        &self,
        holds: impl Fn(NotedWord) -> bool,
        mut visit: impl FnMut(u8),
    ) {
        let retained = (self.scopes.iter())
            .filter_map(|scope| scope.retained.as_ref())
            .filter(|retained| holds(retained.noted))
            .flat_map(|retained| retained.registers.iter().map(|(_, place)| *place));
        each_place(self.places().chain(retained), &self.objects, |place| {
            if let DescribedPlace::Register(number) = place {
                visit(number);
            }
        });
    }
}

/// How many slots a word of a `SlotMap` covers.
const SLOTS_A_WORD: u16 = 64;

/// Tagged words of a frame, a bit a word from the frame's register 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SlotMap<'descriptions> {
    words: &'descriptions [u64],
}

impl<'descriptions> SlotMap<'descriptions> {
    /// The map itself: bit `n` of word `m` is slot `m * SLOTS_A_WORD + n`.
    pub(crate) fn words(self) -> &'descriptions [u64] {
        self.words
    }

    /// The slots, ascending.
    pub(crate) fn slots(self) -> impl Iterator<Item = FrameSlot> + 'descriptions {
        (0_u16..).zip(self.words).flat_map(|(index, word)| {
            let mut left = *word;
            std::iter::from_fn(move || {
                if left == 0 {
                    return None;
                }
                let bit = u16::try_from(left.trailing_zeros())
                    .expect("internal: a word has sixty-four bits");
                left &= left - 1;
                Some(FrameSlot(index * SLOTS_A_WORD + bit))
            })
        })
    }
}

/// The tagged words of a frame at one address of its code, as the pool of
/// maps holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaggedWords<'descriptions> {
    /// Those it holds whichever blocks it made.
    pub(crate) always: SlotMap<'descriptions>,
    /// How many maps of retained registers follow, and they.
    retained_count: u64,
    retained: &'descriptions [u64],
}

impl<'descriptions> TaggedWords<'descriptions> {
    /// Beside those, for each scope whose registers only a block naming
    /// them by reference may keep, the word that says whether the frame
    /// made one and the tagged words it then holds too, none of which
    /// `always` names. A scope no word is kept for so has none.
    pub(crate) fn retained(
        self,
    ) -> impl Iterator<Item = (NotedWord, SlotMap<'descriptions>)> + 'descriptions {
        let mut left = self.retained;
        (0..self.retained_count).map(move |_| {
            let (head, rest) = left.split_first().expect(AS_WRITTEN);
            let (length, noted) = read_map_head(*head);
            let (words, rest) = rest.split_at(length);
            left = rest;
            let narrow = |bits: u64| u16::try_from(bits & u64::from(u16::MAX)).expect(AS_WRITTEN);
            let noted = NotedWord {
                slot: FrameSlot(narrow(noted)),
                bit: u8::try_from(narrow(noted >> u16::BITS)).expect(AS_WRITTEN),
            };
            (noted, SlotMap { words })
        })
    }
}

/// Which of the two things that can become of a point an address stands
/// for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// The point's instruction runs again: every address but a call's
    /// return, and the call refused before its callee was pushed.
    Again,
    /// The value of the call there is delivered.
    Delivered,
}

/// Where a point's record and its map lie in the stream and the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Described {
    point: u32,
    map: u32,
}

/// The descriptions of a compile's interrupt points, by their number,
/// before the code's addresses are known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PointDescriptions {
    stream: Vec<u8>,
    maps: Vec<u64>,
    points: Vec<(Described, Option<Described>)>,
}

impl PointDescriptions {
    fn described(&self, number: usize, way: Way) -> Option<Described> {
        let (again, delivered) = *self.points.get(number)?;
        match way {
            Way::Again => Some(again),
            Way::Delivered => delivered,
        }
    }

    /// The point `number` as it was recorded for `way`; `None` for one no
    /// call returns at, asked as delivered.
    pub(crate) fn point(&self, number: usize, way: Way) -> Option<Point> {
        let described = self.described(number, way)?;
        Some(read_point(&self.stream, described.point))
    }

    /// The tagged words of the frame at the point `number`.
    pub(crate) fn tagged_slots(&self, number: usize, way: Way) -> Option<TaggedWords<'_>> {
        let described = self.described(number, way)?;
        Some(read_maps(&self.maps, described.map))
    }
}

/// One address of a copy's code: its offset from the copy's start and
/// what the frame is there; for a call's return address also what it is
/// where the callee's push is refused, which leaves through the same
/// address with nothing called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DescribedAddress {
    code_offset: u32,
    here: Described,
    refused: Option<u32>,
}

/// The descriptions of a copy, by the offset of each address from the
/// copy's start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Descriptions {
    /// Ascending by offset.
    addresses: Box<[DescribedAddress]>,
    stream: Box<[u8]>,
    maps: Box<[u64]>,
}

impl Descriptions {
    /// The descriptions of the code whose addresses `sites` are, each with
    /// the number of its point in `points`, `returns` naming the calls'
    /// return addresses among them, ascending.
    pub(crate) fn of_code(
        points: PointDescriptions,
        sites: &[(u32, u32)],
        returns: &[u32],
    ) -> Descriptions {
        let mut addresses: Vec<DescribedAddress> = sites
            .iter()
            .map(|(offset, number)| {
                let number = *number as usize;
                let described = |way| {
                    points
                        .described(number, way)
                        .expect("internal: every address names a point described its way")
                };
                let again = described(Way::Again);
                if returns.binary_search(offset).is_ok() {
                    DescribedAddress {
                        code_offset: *offset,
                        here: described(Way::Delivered),
                        refused: Some(again.point),
                    }
                } else {
                    DescribedAddress {
                        code_offset: *offset,
                        here: again,
                        refused: None,
                    }
                }
            })
            .collect();
        addresses.sort_unstable_by_key(|address| address.code_offset);
        assert!(
            addresses
                .windows(2)
                .all(|pair| pair[0].code_offset < pair[1].code_offset),
            "internal: an address of the code has one description"
        );
        assert_eq!(
            addresses
                .iter()
                .filter(|address| address.refused.is_some())
                .count(),
            returns.len(),
            "internal: every call's return address is described"
        );
        Descriptions {
            addresses: addresses.into(),
            stream: points.stream.into(),
            maps: points.maps.into(),
        }
    }

    fn address(&self, return_offset: u32) -> Option<&DescribedAddress> {
        self.addresses
            .binary_search_by_key(&return_offset, |address| address.code_offset)
            .ok()
            .map(|index| &self.addresses[index])
    }

    /// The words of the frame that are tagged while it stands at
    /// `return_offset`; `None` for an offset no frame is met at.
    pub(crate) fn tagged_slots(&self, return_offset: u32) -> Option<TaggedWords<'_>> {
        self.address(return_offset)
            .map(|address| read_maps(&self.maps, address.here.map))
    }

    /// What a frame is at `return_offset`: at a call's return address, one
    /// waiting for the call's value.
    pub(crate) fn point(&self, return_offset: u32) -> Option<Point> {
        self.address(return_offset)
            .map(|address| read_point(&self.stream, address.here.point))
    }

    /// What a frame is whose call returning at `return_offset` was refused
    /// before its callee was pushed (`ExitKind::PushRefused`): the send
    /// runs again and still needs its arguments. `None` for any other
    /// address.
    pub(crate) fn refused(&self, return_offset: u32) -> Option<Point> {
        self.address(return_offset)?
            .refused
            .map(|point| read_point(&self.stream, point))
    }
}

/// The bits of a place's kind in a run's and a place's head, the rest of
/// which counts a run's registers.
const KIND_BITS: u32 = 3;

/// The kinds of a place, as its head's low bits say them.
mod kind {
    pub(super) const TAGGED: u64 = 0;
    pub(super) const RAW: u64 = 1;
    pub(super) const CONSTANT: u64 = 2;
    pub(super) const REGISTER: u64 = 3;
    pub(super) const FLOAT_REGISTER: u64 = 4;
    pub(super) const VIRTUAL: u64 = 5;
}

/// The bits of a scope record's flags.
mod flag {
    pub(super) const DELIVERS: u64 = 1;
    pub(super) const GUARD: u64 = 1 << 1;
    pub(super) const RUNS: u64 = 1 << 2;
    pub(super) const RETAINED: u64 = 1 << 3;
    pub(super) const RETAINS: u64 = 1 << 4;
}

/// The unwind markers, by number.
mod marker {
    pub(super) const HANDLER: u64 = 0;
    pub(super) const ENSURE: u64 = 1;
    pub(super) const IF_CURTAILED: u64 = 2;
}

/// The bits of a number a byte of the stream holds, the byte's highest
/// saying whether more follow.
const NUMBER_BITS: u32 = 7;
const MORE_FOLLOWS: u8 = 1 << NUMBER_BITS;

fn write_number(into: &mut Vec<u8>, mut number: u64) {
    loop {
        let [low, ..] = number.to_le_bytes();
        number >>= NUMBER_BITS;
        if number == 0 {
            into.push(low);
            return;
        }
        into.push(low | MORE_FOLLOWS);
    }
}

/// Writes how far `slot` lies from the register `register`, as a number
/// that is small either way.
fn write_distance(into: &mut Vec<u8>, slot: FrameSlot, register: u16) {
    let distance = i32::from(slot.0) - i32::from(register);
    write_number(
        into,
        u64::from(((distance << 1) ^ (distance >> 31)).cast_unsigned()),
    );
}

fn kind_of(place: DescribedPlace) -> u64 {
    match place {
        DescribedPlace::Tagged(_) => kind::TAGGED,
        DescribedPlace::Raw(_) => kind::RAW,
        DescribedPlace::Constant(_) => kind::CONSTANT,
        DescribedPlace::Register(_) => kind::REGISTER,
        DescribedPlace::FloatRegister(_) => kind::FLOAT_REGISTER,
        DescribedPlace::Virtual(_) => kind::VIRTUAL,
    }
}

/// Writes what `place`, the value of `register`, holds beside its kind.
fn write_place(into: &mut Vec<u8>, place: DescribedPlace, register: u16) {
    match place {
        DescribedPlace::Tagged(slot) => write_distance(into, slot, register),
        DescribedPlace::Raw(raw) => write_number(into, u64::from(raw.0)),
        DescribedPlace::Constant(bits) => write_number(into, bits),
        DescribedPlace::Register(number) | DescribedPlace::FloatRegister(number) => {
            into.push(number);
        }
        DescribedPlace::Virtual(number) => write_number(into, u64::from(number)),
    }
}

/// Writes `place` alone, as a run of one that counts from register 0.
fn write_single(into: &mut Vec<u8>, place: DescribedPlace) {
    write_number(into, kind_of(place));
    write_place(into, place, 0);
}

/// Whether `next` goes on in the run `last` stands in: the register after
/// it in a place of the same kind, a tagged one as far from its register,
/// so that a run of tagged words says that distance once.
fn goes_on(last: (u16, DescribedPlace), next: (u16, DescribedPlace)) -> bool {
    if u32::from(last.0) + 1 != u32::from(next.0) {
        return false;
    }
    match (last.1, next.1) {
        (DescribedPlace::Tagged(before), DescribedPlace::Tagged(after)) => {
            u32::from(before.0) + 1 == u32::from(after.0)
        }
        (before, after) => {
            kind_of(before) == kind_of(after) && !matches!(before, DescribedPlace::Tagged(_))
        }
    }
}

/// Writes `registers`, ascending, as runs of registers next to one another
/// whose places are of one kind: how many runs, then for each the registers
/// left out before it, its length and kind, and its places.
fn write_registers(into: &mut Vec<u8>, registers: &[(u16, DescribedPlace)]) {
    let runs = || registers.chunk_by(|last, next| goes_on(*last, *next));
    write_number(into, runs().count() as u64);
    let mut next = 0;
    for run in runs() {
        let (first, place) = run[0];
        assert!(
            u32::from(first) >= next,
            "internal: a scope's registers ascend"
        );
        write_number(into, u64::from(u32::from(first) - next));
        write_number(into, (run.len() as u64) << KIND_BITS | kind_of(place));
        if let DescribedPlace::Tagged(slot) = place {
            write_distance(into, slot, first);
        } else {
            for (register, place) in run {
                write_place(into, *place, *register);
            }
        }
        next = u32::from(run[run.len() - 1].0) + 1;
    }
}

fn write_protected(into: &mut Vec<u8>, protected: &ProtectedScope) {
    write_number(into, u64::from(protected.scope));
    let (kind, named) = match protected.marker {
        UnwindMarker::Handler {
            class_register,
            block_register,
            active_register,
        } => (
            marker::HANDLER,
            [
                Some(class_register),
                Some(block_register),
                Some(active_register),
            ],
        ),
        UnwindMarker::Ensure {
            block_register,
            complete_register,
        } => (
            marker::ENSURE,
            [Some(block_register), Some(complete_register), None],
        ),
        UnwindMarker::IfCurtailed {
            block_register,
            complete_register,
        } => (
            marker::IF_CURTAILED,
            [Some(block_register), Some(complete_register), None],
        ),
    };
    write_number(into, kind);
    for register in named.into_iter().flatten() {
        write_number(into, u64::from(register));
    }
    write_number(into, protected.registers.len() as u64);
    for (register, slot) in &protected.registers {
        write_number(into, u64::from(*register));
        write_distance(into, *slot, *register);
    }
}

/// Writes `scope`'s record, `sender` naming the record of the scope it is
/// inlined into: one more than where that begins, 0 for the body's own.
fn write_scope(into: &mut Vec<u8>, scope: &ScopeDescription, sender: u64) {
    write_number(into, sender);
    write_number(into, u64::from(scope.scope));
    write_number(into, u64::from(scope.program_counter));
    let mut flags = match scope.resumes {
        Resumes::Deliver => flag::DELIVERS,
        Resumes::Reexecute => 0,
    };
    if scope.guard.is_some() {
        flags |= flag::GUARD;
    }
    if scope.runs.is_some() {
        flags |= flag::RUNS;
    }
    if scope.retained.is_some() {
        flags |= flag::RETAINED;
    }
    if scope.retains {
        flags |= flag::RETAINS;
    }
    write_number(into, flags);
    write_single(into, scope.receiver);
    if let Some(guard) = scope.guard {
        write_number(into, u64::from(guard.0));
    }
    if let Some(closure) = scope.runs {
        write_single(into, closure);
    }
    write_number(into, scope.protected.len() as u64);
    for protected in &scope.protected {
        write_protected(into, protected);
    }
    write_registers(into, &scope.registers);
    if let Some(retained) = &scope.retained {
        write_number(into, u64::from(retained.noted.slot.0));
        into.push(retained.noted.bit);
        write_registers(into, &retained.registers);
    }
}

fn write_objects(into: &mut Vec<u8>, objects: &[VirtualObject]) {
    write_number(into, objects.len() as u64);
    for object in objects {
        let VirtualObject::Block {
            code_id,
            home,
            copied,
        } = object;
        write_number(into, code_id.index() as u64);
        write_number(into, u64::from(*home));
        write_number(into, copied.len() as u64);
        for (register, place) in copied {
            write_number(into, u64::from(*register));
            write_number(into, kind_of(*place));
            write_place(into, *place, *register);
        }
    }
}

/// Writes a compile's points into one stream and one pool of maps, equal
/// records and equal maps sharing a place (`shared_or_added`).
#[derive(Default)]
pub(crate) struct DescriptionWriter {
    written: PointDescriptions,
    /// Where a record of the stream begins, by the hash of its bytes: the
    /// last one written of those that have it.
    records: IdentityMap<u64, u32>,
    /// Where the maps of an address begin in the pool, by the hash of their
    /// words, as `records` has it.
    maps: IdentityMap<u64, u32>,
    /// The record being written.
    scratch: Vec<u8>,
}

/// Why an offset in a compile's stream or pool fits 32 bits.
const STREAM_BOUND: &str =
    "internal: REGISTER_STEPS_LIMIT keeps a compile's descriptions below 4 GiB";

impl DescriptionWriter {
    /// Adds the next point, as its instruction runs again, and as the value
    /// of the call it makes is delivered, if it makes one. `unplaced` names
    /// the tagged words the code reads that no place names: those of the
    /// body's own header, and the `Float64`s' cached words
    /// (`Graph::float_words`).
    pub(crate) fn add(&mut self, again: &Point, delivered: Option<&Point>, unplaced: &[FrameSlot]) {
        let again = self.describe(again, unplaced);
        let delivered = delivered.map(|point| self.describe(point, unplaced));
        self.written.points.push((again, delivered));
    }

    pub(crate) fn finish(self) -> PointDescriptions {
        self.written
    }

    fn describe(&mut self, point: &Point, unplaced: &[FrameSlot]) -> Described {
        let map = self.maps(point, unplaced);
        // Outermost first: a scope's record names the one it is inlined
        // into, so that two points inside one send name one record of it.
        let mut sender = 0;
        for scope in point.scopes.iter().rev() {
            let written = self.record(|into| write_scope(into, scope, sender));
            sender = u64::from(written) + 1;
        }
        let objects = self.record(|into| write_objects(into, &point.objects));
        let point = self.record(|into| {
            write_number(
                into,
                match point.result {
                    ResultKind::None => 0,
                    ResultKind::Tagged(register) => u64::from(register) + 1,
                    ResultKind::Entered => ENTERED,
                },
            );
            write_number(into, sender);
            write_number(into, u64::from(objects));
        });
        Described { point, map }
    }

    /// Where the record `write` writes begins in the stream: an equal one's
    /// place or its own (`shared_or_added`).
    fn record(&mut self, write: impl FnOnce(&mut Vec<u8>)) -> u32 {
        self.scratch.clear();
        write(&mut self.scratch);
        shared_or_added(&mut self.written.stream, &mut self.records, &self.scratch)
    }

    /// Where the maps of `point` begin in the pool: that of the words the
    /// frame always holds, `unplaced` among them, then for each scope whose
    /// run decides whether it retains its registers that of the words it
    /// then holds beside those, left out where there is none.
    fn maps(&mut self, point: &Point, unplaced: &[FrameSlot]) -> u32 {
        let mut always = point.tagged_words();
        for slot in unplaced {
            add_slot(&mut always, *slot);
        }
        let retained: Vec<(NotedWord, Vec<u64>)> = point
            .retained_words()
            .map(|(noted, mut beside)| {
                for (word, known) in beside.iter_mut().zip(&always) {
                    *word &= !known;
                }
                // A map ends with its last word that is not 0.
                let end = beside.iter().rposition(|word| *word != 0);
                beside.truncate(end.map_or(0, |last| last + 1));
                (noted, beside)
            })
            .filter(|(_, words)| !words.is_empty())
            .collect();
        let mut words = vec![map_head(always.len(), retained.len() as u64)];
        words.extend(always);
        for (noted, map) in retained {
            let noted = u64::from(noted.slot.0) | u64::from(noted.bit) << u16::BITS;
            words.push(map_head(map.len(), noted));
            words.extend(map);
        }
        shared_or_added(&mut self.written.maps, &mut self.maps, &words)
    }
}

/// The hash records are found by. Unlike `IdentityHasher`, which it is but
/// for the shift, it folds each product's high bits into its low ones: a
/// product carries a difference up alone, so that one in a word's topmost
/// bit -- a bitmap's slot 63 -- would stay in the hash's topmost bit from
/// any word to the last, and two bitmaps that differ in which word holds
/// theirs would share a hash.
#[derive(Default)]
struct RecordHasher(u64);

impl Hasher for RecordHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            let product = (self.0 ^ u64::from_le_bytes(word)).wrapping_mul(MULTIPLIER);
            self.0 = product ^ product >> 32;
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Where `record` begins in `written`: an equal one's place, if the last
/// record added that `starts` has under its hash is one, or its own at the
/// end. A record read from its beginning says where it ends, so one is equal
/// to another where the bytes there are, whatever follows them.
fn shared_or_added<T: Copy + Eq + Hash>(
    written: &mut Vec<T>,
    starts: &mut IdentityMap<u64, u32>,
    record: &[T],
) -> u32 {
    let hash = BuildHasherDefault::<RecordHasher>::default().hash_one(record);
    shared_or_added_under(hash, written, starts, record)
}

/// `shared_or_added` of a record of `hash`. Of the records of one hash that
/// differ, `starts` names the last added alone: they are written as often as
/// they take turns, which costs room and never a wrong place.
fn shared_or_added_under<T: Copy + Eq>(
    hash: u64,
    written: &mut Vec<T>,
    starts: &mut IdentityMap<u64, u32>,
    record: &[T],
) -> u32 {
    let added = u32::try_from(written.len()).expect(STREAM_BOUND);
    match starts.entry(hash) {
        Entry::Occupied(last) if written[*last.get() as usize..].starts_with(record) => {
            return *last.get();
        }
        Entry::Occupied(mut last) => {
            last.insert(added);
        }
        Entry::Vacant(none) => {
            none.insert(added);
        }
    }
    written.extend_from_slice(record);
    added
}

/// Adds `slot` to the map `words`, which ends with its last word that is
/// not 0.
fn add_slot(words: &mut Vec<u64>, slot: FrameSlot) {
    let index = usize::from(slot.0 / SLOTS_A_WORD);
    if index >= words.len() {
        words.resize(index + 1, 0);
    }
    words[index] |= 1 << (slot.0 % SLOTS_A_WORD);
}

/// The word before a map of `length` words in the pool, which holds the
/// length, at most the 1,024 words that cover every `FrameSlot`, and above
/// it `beside`: for the first map of an address how many follow it, for
/// each of those its scope's `NotedWord`.
fn map_head(length: usize, beside: u64) -> u64 {
    length as u64 | beside << u16::BITS
}

/// The length and what stands beside it in the word `map_head` made.
fn read_map_head(head: u64) -> (usize, u64) {
    let length = usize::try_from(head & u64::from(u16::MAX)).expect(AS_WRITTEN);
    (length, head >> u16::BITS)
}

fn read_maps(maps: &[u64], start: u32) -> TaggedWords<'_> {
    let (head, rest) = maps[start as usize..].split_first().expect(AS_WRITTEN);
    let (length, retained_count) = read_map_head(*head);
    let (words, retained) = rest.split_at(length);
    TaggedWords {
        always: SlotMap { words },
        retained_count,
        retained,
    }
}

/// Reads the numbers of a stream its compile wrote.
struct Reader<'stream> {
    stream: &'stream [u8],
    next: usize,
}

/// Why a number read back is of the type it was written from.
const AS_WRITTEN: &str = "internal: a description reads back as it was written";

impl Reader<'_> {
    fn byte(&mut self) -> u8 {
        let byte = self.stream[self.next];
        self.next += 1;
        byte
    }

    fn number(&mut self) -> u64 {
        let mut number = 0;
        let mut shift = 0;
        loop {
            let byte = self.byte();
            number |= u64::from(byte & !MORE_FOLLOWS) << shift;
            if byte & MORE_FOLLOWS == 0 {
                return number;
            }
            shift += NUMBER_BITS;
        }
    }

    fn narrow<T: TryFrom<u64>>(&mut self) -> T {
        T::try_from(self.number()).ok().expect(AS_WRITTEN)
    }

    fn slot(&mut self, register: u16) -> FrameSlot {
        let coded: u32 = self.narrow();
        let distance = (coded >> 1).cast_signed() ^ -(coded & 1).cast_signed();
        FrameSlot(u16::try_from(i32::from(register) + distance).expect(AS_WRITTEN))
    }

    fn place(&mut self, kind: u64, register: u16) -> DescribedPlace {
        match kind {
            kind::TAGGED => DescribedPlace::Tagged(self.slot(register)),
            kind::RAW => DescribedPlace::Raw(RawSlot(self.narrow())),
            kind::CONSTANT => DescribedPlace::Constant(self.number()),
            kind::REGISTER => DescribedPlace::Register(self.byte()),
            kind::FLOAT_REGISTER => DescribedPlace::FloatRegister(self.byte()),
            kind::VIRTUAL => DescribedPlace::Virtual(self.narrow()),
            _ => panic!("{AS_WRITTEN}"),
        }
    }

    fn single(&mut self) -> DescribedPlace {
        let kind = self.number();
        self.place(kind, 0)
    }

    fn registers(&mut self) -> Vec<(u16, DescribedPlace)> {
        let runs = self.number();
        let mut registers = Vec::new();
        let mut next: u32 = 0;
        for _ in 0..runs {
            next += self.narrow::<u32>();
            let head = self.number();
            let kind = head & ((1 << KIND_BITS) - 1);
            let count = u32::try_from(head >> KIND_BITS).expect(AS_WRITTEN);
            let numbers =
                (next..next + count).map(|number| u16::try_from(number).expect(AS_WRITTEN));
            next += count;
            if kind == kind::TAGGED {
                let mut slot = None;
                for number in numbers {
                    let here = match slot {
                        None => self.slot(number),
                        Some(FrameSlot(last)) => FrameSlot(last + 1),
                    };
                    slot = Some(here);
                    registers.push((number, DescribedPlace::Tagged(here)));
                }
            } else {
                for number in numbers {
                    registers.push((number, self.place(kind, number)));
                }
            }
        }
        registers
    }

    fn protected(&mut self) -> ProtectedScope {
        let scope = self.narrow();
        let marker = match self.number() {
            marker::HANDLER => UnwindMarker::Handler {
                class_register: self.narrow(),
                block_register: self.narrow(),
                active_register: self.narrow(),
            },
            marker::ENSURE => UnwindMarker::Ensure {
                block_register: self.narrow(),
                complete_register: self.narrow(),
            },
            marker::IF_CURTAILED => UnwindMarker::IfCurtailed {
                block_register: self.narrow(),
                complete_register: self.narrow(),
            },
            _ => panic!("{AS_WRITTEN}"),
        };
        let count = self.number();
        ProtectedScope {
            scope,
            marker,
            registers: (0..count)
                .map(|_| {
                    let register = self.narrow();
                    (register, self.slot(register))
                })
                .collect(),
        }
    }

    /// A scope's record, and what it says of its sender's.
    fn scope(&mut self) -> (ScopeDescription, u64) {
        let sender = self.number();
        let scope = self.narrow();
        let program_counter = self.narrow();
        let flags = self.number();
        let receiver = self.single();
        let guard = (flags & flag::GUARD != 0).then(|| FrameSlot(self.narrow()));
        let runs = (flags & flag::RUNS != 0).then(|| self.single());
        let protected = self.number();
        let described = ScopeDescription {
            scope,
            program_counter,
            resumes: if flags & flag::DELIVERS == 0 {
                Resumes::Reexecute
            } else {
                Resumes::Deliver
            },
            receiver,
            guard,
            runs,
            protected: (0..protected).map(|_| self.protected()).collect(),
            registers: self.registers(),
            retained: (flags & flag::RETAINED != 0).then(|| RetainedRegisters {
                noted: NotedWord {
                    slot: FrameSlot(self.narrow()),
                    bit: self.byte(),
                },
                registers: self.registers(),
            }),
            retains: flags & flag::RETAINS != 0,
        };
        (described, sender)
    }

    fn objects(&mut self) -> Vec<VirtualObject> {
        let count = self.number();
        (0..count)
            .map(|_| {
                let code_id = CodeId::from_raw(self.narrow());
                let home = self.narrow();
                let copied = self.number();
                VirtualObject::Block {
                    code_id,
                    home,
                    copied: (0..copied)
                        .map(|_| {
                            let register = self.narrow();
                            let kind = self.number();
                            (register, self.place(kind, register))
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

/// How a point's record says `ResultKind::Entered`: past every register's.
const ENTERED: u64 = 1 << 17;

/// The point whose record begins at `start`.
fn read_point(stream: &[u8], start: u32) -> Point {
    let reader_at = |start: u64| Reader {
        stream,
        next: usize::try_from(start).expect(AS_WRITTEN),
    };
    let mut reader = reader_at(u64::from(start));
    let result = match reader.number() {
        0 => ResultKind::None,
        ENTERED => ResultKind::Entered,
        register => ResultKind::Tagged(u16::try_from(register - 1).expect(AS_WRITTEN)),
    };
    let mut next = reader.number();
    let objects = reader_at(reader.number()).objects();
    let mut scopes = Vec::new();
    while next != 0 {
        let (scope, sender) = reader_at(next - 1).scope();
        scopes.push(scope);
        next = sender;
    }
    Point {
        result,
        scopes,
        objects,
    }
}

#[cfg(test)]
mod tests;
