//! The header word every object begins with, in road step 3's layout
//! (`docs/design/object-model.md`): bits 0-21 the dispatch guard, 22-26 the
//! format, 27-30 the age, 31 the remembered bit, 32 a `LargeInteger`'s
//! negative bit, an ordinary instance's under-construction mark or the mark
//! of a closure that reads registers by reference, 33 the
//! mark bit, 34-55 the identity hash and 56-63 the number of words after
//! the header (255: the count is in an overflow word). Bit 32 is shared
//! because its three meanings never meet: a `LargeInteger` is
//! `SixtyFourBit`, an instance of a value class `FixedPointers`, a closure
//! `Closure`, and each reader asks the format first.
//! The collector sets the mark bit while a collection runs and clears it as
//! it compacts, so that outside a collection no object is marked. The age
//! and the remembered bit belong to the generational collector and are
//! written by it; `Debug` prints both.

use crate::mixin::DispatchId;

/// One past the widest identity hash: the header word holds 22 bits of it.
pub(crate) const IDENTITY_HASH_LIMIT: u32 = 1 << 22;

pub(super) const GUARD_MASK: u64 = (1 << 22) - 1;
const FORMAT_SHIFT: u32 = 22;
const FORMAT_MASK: u64 = 0b1_1111;
const AGE_SHIFT: u32 = 27;
const AGE_MASK: u64 = 0b1111;
pub(super) const REMEMBERED_BIT: u64 = 1 << 31;
/// The widest age the header's four bits hold: an object this old is
/// tenured at its next scavenge whatever the threshold says.
pub(super) const MAX_AGE: u8 = 15;
const NEGATIVE_BIT: u64 = 1 << 32;
/// An instance of a value class whose factory has not returned: the sign's
/// bit, read only for a `FixedPointers` object. Machine code's completion
/// clears it (`Heap::machine_layout`).
pub(super) const UNDER_CONSTRUCTION_BIT: u64 = NEGATIVE_BIT;
/// A closure whose body reads or writes registers of frames outside it by
/// reference: the sign's bit, read only for a `Closure` object. A mark
/// rather than a format of its own, because machine code's closure stubs
/// recognize a block by its whole format (`CLOSURE_BITS`).
const READS_BY_REFERENCE_BIT: u64 = NEGATIVE_BIT;
const MARK_BIT: u64 = 1 << 33;
const HASH_SHIFT: u32 = 34;
const HASH_MASK: u64 = (IDENTITY_HASH_LIMIT as u64) - 1;
pub(super) const WORD_COUNT_SHIFT: u32 = 56;
/// The header bits that hold the format, all clear exactly for an
/// instance's (`Format::FixedPointers`), for machine code's test of one.
pub(super) const FORMAT_BITS: u64 = FORMAT_MASK << FORMAT_SHIFT;
/// The header bits of an `Array`'s format (`Format::IndexablePointers`)
/// under `FORMAT_BITS`, for machine code's test of an indirection vector.
pub(super) const INDEXABLE_POINTERS_BITS: u64 = (Format::IndexablePointers as u64) << FORMAT_SHIFT;

/// The format bits of a `LargeInteger`'s and a boxed `Float`'s header
/// (`Format::SixtyFourBit`), under `FORMAT_BITS`: what machine code's
/// recognition of a boxed `Float` tests (`MacroAssembler::load_float`).
pub(super) const SIXTY_FOUR_BIT_BITS: u64 = (Format::SixtyFourBit as u64) << FORMAT_SHIFT;

/// The format bits of a class object's header: what `AllocateInstance`'s
/// template compares its receiver's with, under `FORMAT_BITS`.
pub(super) const CLASS_BITS: u64 = (Format::Class as u64) << FORMAT_SHIFT;
/// The format bits of a closure's header: what the closure stubs compare
/// a block's receiver's with, under `FORMAT_BITS`.
pub(super) const CLOSURE_BITS: u64 = (Format::Closure as u64) << FORMAT_SHIFT;
/// The format bits of a frame object's header: what the outer-local
/// templates compare a captured frame's with, under `FORMAT_BITS`.
pub(super) const FRAME_BITS: u64 = (Format::Frame as u64) << FORMAT_SHIFT;
/// The header bits every code of a `ByteArray`'s format
/// (`Format::AlignedBytes`, 24 to 31) sets and no other format's code
/// sets all of, for machine code's test of a ByteArray.
pub(super) const ALIGNED_BYTES_BITS: u64 = (Format::AlignedBytes as u64) << FORMAT_SHIFT;
/// A String's and a Symbol's formats (`Format::ThirtyTwoBit`, 8 to 9, and
/// `Format::Bytes`, 16 to 23), each as the header bits that hold its code
/// but the unused units' and those bits' value: a header is a string's
/// exactly when, masked with one pair's first, it is that pair's second,
/// as `PackedString::new` takes it -- for machine code's test of a
/// Symbol.
pub(super) const STRING_FORMATS: [(u64, u64); 2] = [
    string_format(STRING_FORMAT_KINDS[0]),
    string_format(STRING_FORMAT_KINDS[1]),
];

/// The formats `STRING_FORMATS` tests for, in its order: a wide string's,
/// then a byte string's.
pub(super) const STRING_FORMAT_KINDS: [Format; 2] = [Format::ThirtyTwoBit, Format::Bytes];

const fn string_format(format: Format) -> (u64, u64) {
    (
        FORMAT_BITS & !((format.unused_limit() as u64) << FORMAT_SHIFT),
        (format as u64) << FORMAT_SHIFT,
    )
}

/// How far the format's low bits, a ByteArray's unused bytes in its last
/// data word (`Header::unused`), are shifted up.
pub(super) const UNUSED_SHIFT: u32 = FORMAT_SHIFT;
/// A ByteArray's unused bytes, once shifted down.
pub(super) const UNUSED_BYTES_MASK: u64 = 0b111;

const _: () = assert!(
    Format::AlignedBytes as u64 == 0b1_1000 && FORMAT_MASK == 0b1_1111,
    "the two high bits of the format code are set exactly for AlignedBytes's codes"
);
/// The word count that says the count is in an overflow word.
pub(super) const WORD_COUNT_OVERFLOW: usize = 255;

/// What a debug build writes over the nursery memory a scavenge vacated:
/// a header of the free format, which no object in the space has, so that
/// a word left naming a reclaimed young object -- a store that missed the
/// write barrier -- fails at its first read instead of answering whatever
/// is allocated there next. HotSpot's `ZapUnusedHeapArea`, without its
/// page protection, which a safe slice over the nursery rules out
/// (decided with the user on 2026-10-04).
#[cfg(debug_assertions)]
pub(super) const POISON: u64 = ((Format::Free as u64) << FORMAT_SHIFT) | 0xBAD;

/// What an object's words after the header hold, and so how the collector
/// walks them and how many units the last word leaves unused.
/// `ThirtyTwoBit`, `Bytes` and `AlignedBytes` take a range of codes: the
/// low bits of the code are the unused units of the last word
/// (`Header::unused`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Format {
    FixedPointers = 0,
    IndexablePointers = 1,
    Frame = 2,
    Closure = 3,
    SixtyFourBit = 4,
    Forwarded = 5,
    Free = 6,
    /// A class object: its own format, so that asking whether an untrusted
    /// object is a class -- the decoder's verification and lookup do --
    /// reads its header alone rather than following two class words.
    Class = 7,
    /// 8..=9: the low bit is the number of unused units.
    ThirtyTwoBit = 8,
    /// A `WeakArray`'s slots: stored words the collectors forward but do
    /// not trace, so that a slot whose object nothing else reaches reads
    /// nil after the collection that reclaims it.
    WeakPointers = 10,
    /// An `Ephemeron`'s fields, the key first: the others are traced only
    /// once the key is known to survive, and all are set to nil when it
    /// does not, so that a value never keeps its own key alive.
    Ephemeron = 11,
    /// The registers of an activation that lie off the stack, in an object
    /// only the runtime names (`Heap::allocate_register_array`). Its words
    /// hold values, but whoever marks one leaves them alone: a register only
    /// blocks may still read lives as long as a block that names it
    /// (`heap/shared_registers.rs`).
    Registers = 12,
    /// 16..=23: the low three bits are the number of unused units.
    Bytes = 16,
    /// 24..=31: a `ByteArray`'s bytes, its data at a 32-byte address; the
    /// low three bits are the unused bytes of the last word. Its own
    /// format rather than `Bytes`, which every reader takes for a string.
    AlignedBytes = 24,
}

impl Format {
    /// The format a five-bit code names. A code no format uses never comes
    /// from a header this heap wrote; it reads as `Free`, so that a corrupt
    /// word walks as a gap rather than panicking.
    fn from_code(code: u64) -> Format {
        match code {
            0 => Format::FixedPointers,
            1 => Format::IndexablePointers,
            2 => Format::Frame,
            3 => Format::Closure,
            4 => Format::SixtyFourBit,
            5 => Format::Forwarded,
            7 => Format::Class,
            8..=9 => Format::ThirtyTwoBit,
            10 => Format::WeakPointers,
            11 => Format::Ephemeron,
            12 => Format::Registers,
            16..=23 => Format::Bytes,
            24..=31 => Format::AlignedBytes,
            _ => Format::Free,
        }
    }

    /// The most units the last word of this format can leave unused, and
    /// the mask of the format code's bits that count them.
    pub(super) const fn unused_limit(self) -> u8 {
        match self {
            Format::ThirtyTwoBit => 1,
            Format::Bytes | Format::AlignedBytes => 7,
            _ => 0,
        }
    }
}

/// An object's header word (the module's doc gives the layout).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Header(pub(super) u64);

impl Header {
    /// A header guarding on `guard`, of `format` with `unused` units unused
    /// in its last word, `word_count` words long after the header, with no
    /// identity hash and the negative bit clear. A count past 254 is stored
    /// as 255, the mark that the count lives in an overflow word.
    pub(super) fn new(guard: DispatchId, format: Format, unused: u8, word_count: usize) -> Header {
        debug_assert!(unused <= format.unused_limit());
        let code = (format as u64) + u64::from(unused & format.unused_limit());
        let count = word_count.min(WORD_COUNT_OVERFLOW) as u64;
        Header(
            (u64::from(guard.bits()) & GUARD_MASK)
                | (code << FORMAT_SHIFT)
                | (count << WORD_COUNT_SHIFT),
        )
    }

    pub(super) fn guard(self) -> DispatchId {
        DispatchId::from_bits((self.0 & GUARD_MASK) as u32)
    }

    pub(super) fn with_guard(self, guard: DispatchId) -> Header {
        Header((self.0 & !GUARD_MASK) | (u64::from(guard.bits()) & GUARD_MASK))
    }

    fn format_code(self) -> u64 {
        (self.0 >> FORMAT_SHIFT) & FORMAT_MASK
    }

    pub(super) fn format(self) -> Format {
        Format::from_code(self.format_code())
    }

    /// The units the last word leaves unused: 0 unless the format is
    /// `ThirtyTwoBit`, `Bytes` or `AlignedBytes`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the format code's distance past its format is the unused count, below 8 (`Header::new`), and the mask keeps only the bits the format uses"
    )]
    pub(super) fn unused(self) -> u8 {
        let format = self.format();
        (self.format_code() - format as u64) as u8 & format.unused_limit()
    }

    /// 0 until something asks for one.
    pub(super) fn identity_hash(self) -> u32 {
        ((self.0 >> HASH_SHIFT) & HASH_MASK) as u32
    }

    pub(super) fn with_identity_hash(self, hash: u32) -> Header {
        debug_assert!(hash < IDENTITY_HASH_LIMIT);
        Header(
            (self.0 & !(HASH_MASK << HASH_SHIFT)) | ((u64::from(hash) & HASH_MASK) << HASH_SHIFT),
        )
    }

    /// How many scavenges this object has survived in the nursery, at most
    /// `MAX_AGE`; 0 for a new object and meaningless for an old one.
    pub(super) fn age(self) -> u8 {
        ((self.0 >> AGE_SHIFT) & AGE_MASK) as u8
    }

    pub(super) fn with_age(self, age: u8) -> Header {
        debug_assert!(age <= MAX_AGE);
        Header((self.0 & !(AGE_MASK << AGE_SHIFT)) | ((u64::from(age) & AGE_MASK) << AGE_SHIFT))
    }

    /// Whether this old object is in the remembered set; never set on a
    /// young one.
    pub(super) fn remembered(self) -> bool {
        self.0 & REMEMBERED_BIT != 0
    }

    pub(super) fn with_remembered(self, remembered: bool) -> Header {
        if remembered {
            Header(self.0 | REMEMBERED_BIT)
        } else {
            Header(self.0 & !REMEMBERED_BIT)
        }
    }

    /// The header with `format`'s code and no unused units: what a scavenge
    /// leaves at a copied object's old place, the forwarded format, keeping
    /// the word count so the region stays walkable.
    pub(super) fn with_format(self, format: Format) -> Header {
        debug_assert_eq!(format.unused_limit(), 0);
        Header((self.0 & !(FORMAT_MASK << FORMAT_SHIFT)) | ((format as u64) << FORMAT_SHIFT))
    }

    /// A `LargeInteger`'s sign; clear for every other object.
    pub(super) fn negative(self) -> bool {
        self.0 & NEGATIVE_BIT != 0
    }

    pub(super) fn with_negative(self, negative: bool) -> Header {
        if negative {
            Header(self.0 | NEGATIVE_BIT)
        } else {
            Header(self.0 & !NEGATIVE_BIT)
        }
    }

    /// Whether this ordinary instance of a value class is still under
    /// construction: set by its factory's allocation, cleared by its
    /// `CompleteInstance`. Meaningful only for `Format::FixedPointers`, whose
    /// bit 32 no sign uses; `Heap::object_under_construction` asks the format.
    pub(super) fn under_construction(self) -> bool {
        self.0 & UNDER_CONSTRUCTION_BIT != 0
    }

    pub(super) fn with_under_construction(self, under_construction: bool) -> Header {
        if under_construction {
            Header(self.0 | UNDER_CONSTRUCTION_BIT)
        } else {
            Header(self.0 & !UNDER_CONSTRUCTION_BIT)
        }
    }

    /// Whether this closure's body reads or writes registers of frames
    /// outside it by reference (`CompiledCode::reads_by_reference`), so that a
    /// marking has it keep the ones it names. Meaningful only for
    /// `Format::Closure`.
    pub(super) fn reads_by_reference(self) -> bool {
        self.0 & READS_BY_REFERENCE_BIT != 0
    }

    pub(super) fn with_reads_by_reference(self, reads: bool) -> Header {
        debug_assert_eq!(self.format(), Format::Closure);
        if reads {
            Header(self.0 | READS_BY_REFERENCE_BIT)
        } else {
            Header(self.0 & !READS_BY_REFERENCE_BIT)
        }
    }

    /// Whether the running collection has reached this object; clear
    /// outside a collection.
    pub(super) fn marked(self) -> bool {
        self.0 & MARK_BIT != 0
    }

    pub(super) fn with_marked(self, marked: bool) -> Header {
        if marked {
            Header(self.0 | MARK_BIT)
        } else {
            Header(self.0 & !MARK_BIT)
        }
    }

    /// The words after the header, the class word included; 255 means the
    /// count is in an overflow word.
    pub(super) fn word_count(self) -> usize {
        (self.0 >> WORD_COUNT_SHIFT) as usize
    }

    /// `word_count` as the eight bits the header holds it in: 255 when the
    /// count is in an overflow word.
    #[inline(always)]
    pub(super) fn word_count_field(self) -> u8 {
        (self.0 >> WORD_COUNT_SHIFT) as u8
    }
}

impl std::fmt::Debug for Header {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut debug = formatter.debug_struct("Header");
        debug
            .field("guard", &self.guard())
            .field("format", &self.format())
            .field("unused", &self.unused())
            .field("age", &self.age())
            .field("remembered", &self.remembered());
        // Bit 32 is named by the format that gives it its meaning.
        match self.format() {
            Format::FixedPointers => debug.field("under_construction", &self.under_construction()),
            Format::Closure => debug.field("reads_by_reference", &self.reads_by_reference()),
            _ => debug.field("negative", &self.negative()),
        };
        debug
            .field("marked", &self.marked())
            .field("identity_hash", &self.identity_hash())
            .field("word_count", &self.word_count())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Machine code's test of a Symbol's format takes exactly the codes a
    /// string's reader takes (`PackedString::new`), every unused count of
    /// both formats among them, whatever the header's other fields hold.
    #[test]
    fn the_string_formats_are_the_string_readers_codes() {
        for code in 0..=FORMAT_MASK {
            let header = Header((code << FORMAT_SHIFT) | !FORMAT_BITS);
            let taken = STRING_FORMATS
                .iter()
                .any(|(mask, bits)| header.0 & mask == *bits);
            let string = matches!(header.format(), Format::ThirtyTwoBit | Format::Bytes);
            assert_eq!(taken, string, "format code {code}");
        }
    }

    #[test]
    fn each_field_reads_back_what_was_written_and_disturbs_no_other() {
        let guard = DispatchId::from_counter(DispatchId::LIMIT - 1);
        let header = Header::new(guard, Format::Bytes, 7, 254)
            .with_identity_hash(IDENTITY_HASH_LIMIT - 1)
            .with_negative(true);
        assert_eq!(header.guard(), guard);
        assert_eq!(header.format(), Format::Bytes);
        assert_eq!(header.unused(), 7);
        assert_eq!(header.word_count(), 254);
        assert_eq!(header.identity_hash(), IDENTITY_HASH_LIMIT - 1);
        assert!(header.negative());
        // An instance's mark shares the sign's bit, which only a
        // `LargeInteger` reads, and disturbs no other field either.
        let instance = Header::new(guard, Format::FixedPointers, 0, 254)
            .with_identity_hash(IDENTITY_HASH_LIMIT - 1)
            .with_under_construction(true);
        assert!(instance.under_construction());
        assert_eq!(instance.guard(), guard);
        assert_eq!(instance.format(), Format::FixedPointers);
        assert_eq!(instance.word_count(), 254);
        assert_eq!(instance.identity_hash(), IDENTITY_HASH_LIMIT - 1);
        assert!(!instance.marked());
        assert!(!instance.remembered());
        // And so does a closure's, of a block that reads by reference.
        let closure = Header::new(guard, Format::Closure, 0, 4)
            .with_identity_hash(IDENTITY_HASH_LIMIT - 1)
            .with_reads_by_reference(true);
        assert!(closure.reads_by_reference());
        assert_eq!(closure.guard(), guard);
        assert_eq!(closure.format(), Format::Closure);
        assert_eq!(closure.word_count(), 4);
        assert_eq!(closure.identity_hash(), IDENTITY_HASH_LIMIT - 1);
        assert!(!closure.marked() && !closure.remembered());
        assert!(!closure.with_reads_by_reference(false).reads_by_reference());
        let completed = instance.with_under_construction(false);
        assert!(!completed.under_construction());
        assert_eq!(completed.0, instance.0 & !(1 << 32));
        let aligned = Header::new(guard, Format::AlignedBytes, 7, 12);
        assert_eq!(aligned.format(), Format::AlignedBytes);
        assert_eq!(aligned.unused(), 7);
        assert_eq!(aligned.word_count(), 12);
        for format in [Format::WeakPointers, Format::Ephemeron] {
            let weak = Header::new(guard, format, 0, 3);
            assert_eq!(weak.format(), format);
            assert_eq!(weak.unused(), 0);
            assert_eq!(weak.word_count(), 3);
        }
    }

    #[test]
    fn the_age_and_the_remembered_bit_are_bits_twenty_seven_to_thirty_one() {
        let header =
            Header::new(DispatchId::NONE, Format::FixedPointers, 0, 3).with_identity_hash(9);
        assert_eq!((header.age(), header.remembered()), (0, false));
        let aged = header.with_age(MAX_AGE).with_remembered(true);
        assert_eq!(aged.0, header.0 | 0b1111 << 27 | 1 << 31);
        assert_eq!((aged.age(), aged.remembered()), (MAX_AGE, true));
        assert_eq!(aged.with_age(0).with_remembered(false), header);
    }

    #[test]
    fn a_forwarder_keeps_every_field_but_its_format() {
        let header = Header::new(DispatchId::from_counter(7), Format::Closure, 0, 300)
            .with_identity_hash(42)
            .with_age(3);
        let forwarded = header.with_format(Format::Forwarded);
        assert_eq!(forwarded.format(), Format::Forwarded);
        assert_eq!(forwarded.word_count(), 255);
        assert_eq!(forwarded.identity_hash(), 42);
        assert_eq!(forwarded.age(), 3);
    }

    #[test]
    fn the_mark_bit_is_bit_thirty_three_and_disturbs_no_other_field() {
        let header = Header::new(DispatchId::NONE, Format::Closure, 0, 7).with_identity_hash(5);
        assert!(!header.marked(), "a new header is unmarked");
        let marked = header.with_marked(true);
        assert!(marked.marked());
        assert_eq!(marked.0, header.0 | 1 << 33);
        assert_eq!(marked.with_marked(false), header);
    }

    #[test]
    fn a_word_count_past_two_hundred_and_fifty_four_reads_as_the_overflow_mark() {
        let header = Header::new(DispatchId::NONE, Format::IndexablePointers, 0, 10_000);
        assert_eq!(header.word_count(), 255);
    }

    #[test]
    #[cfg(debug_assertions)]
    fn the_poison_is_a_free_header_of_no_words() {
        assert_eq!(Header(POISON).format(), Format::Free);
        assert_eq!(Header(POISON).word_count(), 0);
    }

    /// A code no format uses never comes from a header this heap wrote,
    /// but a crafted image can write one: it reads as a free gap, never as
    /// a class object or a format with words to trace.
    // spec: vm.heap.class-by-format
    #[test]
    fn a_format_code_no_format_uses_reads_as_a_free_gap() {
        for code in [6_u64, 13, 14, 15] {
            let header = Header(code << FORMAT_SHIFT);
            assert_eq!(header.format(), Format::Free, "code {code}");
        }
        assert_eq!(
            Header((Format::Class as u64) << FORMAT_SHIFT).format(),
            Format::Class
        );
    }

    #[test]
    fn a_zero_header_carries_no_guard() {
        assert_eq!(Header(0).guard(), DispatchId::NONE);
    }
}
