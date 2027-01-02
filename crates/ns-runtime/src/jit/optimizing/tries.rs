//! Sets and maps that thousands of a body's points keep, each a little
//! different from the last: the values live at every block's top, those
//! stored where the code enters it, what its registers are bound to
//! (`docs/design/execution.md`, "One tier, an SSA graph, the macro
//! assembler"). Kept one beside another they are the body's blocks times its
//! values; here two that differ in one entry differ in one path.
//!
//! A tree is a binary trie over 64-bit words, every tree of a store as high
//! as the next. A store keeps each subtree once (`Tries::numbered`), so that
//! two trees that hold the same are one number, and whatever joins, meets or
//! compares two of them leaves out what they share: it costs what is
//! different, and a path to it.
use std::collections::HashMap;
use std::ops::Range;

use super::graph::ValueId;
use crate::hash::IdentityBuildHasher;

/// A tree of a `Tries`, or a subtree, by its number: the node of a word, or
/// of the two halves below. Every subtree without a bit set is `EMPTY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Tree(u32);

impl Tree {
    const EMPTY: Tree = Tree(0);
}

/// How `Tries::combined` makes one tree of two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combine {
    /// What either holds.
    Union,
    /// What both hold.
    Intersection,
    /// What the first holds and the second does not.
    Difference,
    /// Each half word both hold alike, and zero for one they do not.
    Agreement,
}

impl Combine {
    /// What is known without a look into the two: what keeps an operation
    /// from every subtree its operands share.
    fn known(self, first: Tree, second: Tree) -> Option<Tree> {
        let empty = first == Tree::EMPTY || second == Tree::EMPTY;
        match self {
            Combine::Union if first == second || second == Tree::EMPTY => Some(first),
            Combine::Union if first == Tree::EMPTY => Some(second),
            Combine::Intersection | Combine::Agreement if first == second => Some(first),
            Combine::Intersection | Combine::Agreement if empty => Some(Tree::EMPTY),
            Combine::Difference if first == second || first == Tree::EMPTY => Some(Tree::EMPTY),
            Combine::Difference if second == Tree::EMPTY => Some(first),
            _ => None,
        }
    }

    fn of_words(self, first: u64, second: u64) -> u64 {
        match self {
            Combine::Union => first | second,
            Combine::Intersection => first & second,
            Combine::Difference => first & !second,
            Combine::Agreement => {
                let (first, second) = (halves(first), halves(second));
                let agreed = |one: u32, other: u32| if one == other { one } else { 0 };
                joined(agreed(first.0, second.0), agreed(first.1, second.1))
            }
        }
    }
}

/// The two halves of a word, the lower first.
#[expect(
    clippy::cast_possible_truncation,
    reason = "each half is the 32 bits it takes"
)]
fn halves(word: u64) -> (u32, u32) {
    (word as u32, (word >> 32) as u32)
}

fn joined(lower: u32, upper: u32) -> u64 {
    u64::from(lower) | u64::from(upper) << 32
}

/// The two subtrees of an inner node.
fn below(node: u64) -> (Tree, Tree) {
    let (first, second) = halves(node);
    (Tree(first), Tree(second))
}

/// The trees of one height. A node is a word at the lowest level and the
/// numbers of its two subtrees above it: which one it is, the level it is
/// met at says, so that one number may stand for both.
#[derive(Debug, Clone, PartialEq)]
struct Tries {
    nodes: Vec<u64>,
    /// The number of each node.
    numbers: HashMap<u64, Tree, IdentityBuildHasher>,
    /// How many levels lie above the words.
    levels: u32,
}

impl Tries {
    /// A store for trees of `words` words.
    fn over(words: usize) -> Tries {
        Tries {
            nodes: vec![0],
            numbers: HashMap::from_iter([(0, Tree::EMPTY)]),
            levels: words.max(1).next_power_of_two().trailing_zeros(),
        }
    }

    fn node(&self, tree: Tree) -> u64 {
        self.nodes[tree.0 as usize]
    }

    /// The number of `node`, kept once.
    fn numbered(&mut self, node: u64) -> Tree {
        let next = u32::try_from(self.nodes.len()).expect("internal: a body's nodes fit a u32");
        let number = *self.numbers.entry(node).or_insert(Tree(next));
        if number == Tree(next) {
            #[cfg(test)]
            tests::count_steps(1);
            self.nodes.push(node);
        }
        number
    }

    fn combined(&mut self, how: Combine, first: Tree, second: Tree) -> Tree {
        self.combined_at(self.levels, how, first, second)
    }

    fn combined_at(&mut self, level: u32, how: Combine, first: Tree, second: Tree) -> Tree {
        #[cfg(test)]
        tests::count_steps(1);
        if let Some(known) = how.known(first, second) {
            return known;
        }
        let (one, other) = (self.node(first), self.node(second));
        if level == 0 {
            return self.numbered(how.of_words(one, other));
        }
        let ((lower, upper), (other_lower, other_upper)) = (below(one), below(other));
        let lower = self.combined_at(level - 1, how, lower, other_lower);
        let upper = self.combined_at(level - 1, how, upper, other_upper);
        self.numbered(joined(lower.0, upper.0))
    }

    /// The word of `tree` at `index`.
    fn word(&self, tree: Tree, index: u32) -> u64 {
        let mut tree = tree;
        #[cfg(test)]
        tests::count_a_look_up();
        for level in (0..self.levels).rev() {
            if tree == Tree::EMPTY {
                return 0;
            }
            let (lower, upper) = below(self.node(tree));
            tree = if index >> level & 1 == 0 {
                lower
            } else {
                upper
            };
        }
        self.node(tree)
    }

    /// `tree` with `word` at `index`.
    fn with_word(&mut self, tree: Tree, index: u32, word: u64) -> Tree {
        self.with_word_at(self.levels, tree, index, word)
    }

    fn with_word_at(&mut self, level: u32, tree: Tree, index: u32, word: u64) -> Tree {
        #[cfg(test)]
        tests::count_steps(1);
        if level == 0 {
            return self.numbered(word);
        }
        let (mut lower, mut upper) = below(self.node(tree));
        let into = if index >> (level - 1) & 1 == 0 {
            &mut lower
        } else {
            &mut upper
        };
        *into = self.with_word_at(level - 1, *into, index, word);
        self.numbered(joined(lower.0, upper.0))
    }

    /// Hands `visit` each index at which the words of `first` and `second`
    /// differ, ascending, with both.
    fn apart(&self, first: Tree, second: Tree, visit: &mut dyn FnMut(u32, u64, u64)) {
        let wanted = |one, other| {
            #[cfg(test)]
            tests::count_steps(1);
            one != other
        };
        self.walk((self.levels, 0), (first, second), &wanted, visit);
    }

    /// Hands `visit` each index at which neither word of `first` and `second`
    /// is zero, ascending, with both.
    fn shared(&self, first: Tree, second: Tree, visit: &mut dyn FnMut(u32, u64, u64)) {
        let wanted = |one, other| {
            #[cfg(test)]
            tests::count_steps(1);
            one != Tree::EMPTY && other != Tree::EMPTY
        };
        self.walk((self.levels, 0), (first, second), &wanted, visit);
    }

    /// Hands `visit` the words below every two subtrees that `wanted` asks
    /// for, those `index` words into the trees.
    fn walk(
        &self,
        (level, index): (u32, u32),
        (first, second): (Tree, Tree),
        wanted: &dyn Fn(Tree, Tree) -> bool,
        visit: &mut dyn FnMut(u32, u64, u64),
    ) {
        if !wanted(first, second) {
            return;
        }
        let (one, other) = (self.node(first), self.node(second));
        if level == 0 {
            visit(index, one, other);
            return;
        }
        let ((lower, upper), (other_lower, other_upper)) = (below(one), below(other));
        let half = 1 << (level - 1);
        self.walk((level - 1, index), (lower, other_lower), wanted, visit);
        let place = (level - 1, index + half);
        self.walk(place, (upper, other_upper), wanted, visit);
    }
}

/// A set of a graph's values, one of the `ValueSets` that made it: two sets of
/// one store are equal where they hold the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ValueSet(Tree);

/// The sets of a graph's values, a bit a value (this module's comment).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueSets {
    tries: Tries,
    /// The words `extend` adds to a set, all zero between two calls.
    gathered: Vec<u64>,
}

/// The word `value` has its bit in, and the bit.
fn bit_of(value: ValueId) -> (u32, u64) {
    (value.0 / u64::BITS, 1 << (value.0 % u64::BITS))
}

/// Hands `visit` the value of each bit of `word`, the one at `index`.
fn values_of(index: u32, mut word: u64, visit: &mut dyn FnMut(ValueId)) {
    while word != 0 {
        visit(ValueId(index * u64::BITS + word.trailing_zeros()));
        word &= word - 1;
    }
}

impl ValueSets {
    /// A store for sets of the first `count` values.
    pub(crate) fn over(count: usize) -> ValueSets {
        let words = count.div_ceil(u64::BITS as usize);
        ValueSets {
            tries: Tries::over(words),
            gathered: vec![0; words],
        }
    }

    /// Adds `values` to `set`, with one look at each word of theirs, however
    /// many of them it holds.
    pub(crate) fn extend(&mut self, set: &mut ValueSet, values: impl Iterator<Item = ValueId>) {
        let mut written = Vec::new();
        for value in values {
            let (index, bit) = bit_of(value);
            let word = &mut self.gathered[index as usize];
            if *word == 0 {
                written.push(index);
            }
            *word |= bit;
        }
        for index in written {
            #[cfg(test)]
            tests::count_a_gathered_word();
            let word = std::mem::take(&mut self.gathered[index as usize]);
            let held = self.tries.word(set.0, index);
            if word & !held != 0 {
                set.0 = self.tries.with_word(set.0, index, held | word);
            }
        }
    }

    pub(crate) fn contains(&self, set: ValueSet, value: ValueId) -> bool {
        let (index, bit) = bit_of(value);
        self.tries.word(set.0, index) & bit != 0
    }

    pub(crate) fn insert(&mut self, set: &mut ValueSet, value: ValueId) {
        let (index, bit) = bit_of(value);
        let word = self.tries.word(set.0, index);
        if word & bit == 0 {
            set.0 = self.tries.with_word(set.0, index, word | bit);
        }
    }

    pub(crate) fn remove(&mut self, set: &mut ValueSet, value: ValueId) {
        let (index, bit) = bit_of(value);
        let word = self.tries.word(set.0, index);
        if word & bit != 0 {
            set.0 = self.tries.with_word(set.0, index, word & !bit);
        }
    }

    pub(crate) fn union(&mut self, first: ValueSet, second: ValueSet) -> ValueSet {
        ValueSet(self.tries.combined(Combine::Union, first.0, second.0))
    }

    pub(crate) fn intersection(&mut self, first: ValueSet, second: ValueSet) -> ValueSet {
        ValueSet(
            self.tries
                .combined(Combine::Intersection, first.0, second.0),
        )
    }

    pub(crate) fn difference(&mut self, first: ValueSet, second: ValueSet) -> ValueSet {
        ValueSet(self.tries.combined(Combine::Difference, first.0, second.0))
    }

    /// The values of `first` that `second` does not hold, ascending: found
    /// without a set made of them.
    pub(crate) fn beyond(&self, first: ValueSet, second: ValueSet) -> Vec<ValueId> {
        let mut found = Vec::new();
        self.tries
            .apart(first.0, second.0, &mut |index, one, other| {
                values_of(index, one & !other, &mut |value| found.push(value));
            });
        found
    }

    /// The values both hold, ascending, found without a set made of them.
    pub(crate) fn common(&self, first: ValueSet, second: ValueSet) -> Vec<ValueId> {
        let mut found = Vec::new();
        self.tries
            .shared(first.0, second.0, &mut |index, one, other| {
                values_of(index, one & other, &mut |value| found.push(value));
            });
        found
    }

    /// The values of `set`, ascending: what names every one of them, a point's
    /// description, asks for.
    pub(crate) fn values(&self, set: ValueSet) -> Vec<ValueId> {
        let mut found = Vec::new();
        let top = (self.tries.levels, 0);
        let wanted = |tree, _| tree != Tree::EMPTY;
        (self.tries).walk(top, (set.0, Tree::EMPTY), &wanted, &mut |index, word, _| {
            values_of(index, word, &mut |value| found.push(value));
        });
        found
    }
}

/// The value each bytecode register is bound to, one of the `BindingMaps` that
/// made it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct BindingMap(Tree);

/// What a graph's registers are bound to at many points, two registers a word
/// (this module's comment): each half one past its register's value, and zero
/// for a register bound to none.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BindingMaps(Tries);

/// How many registers a word holds.
const REGISTERS_A_WORD: u32 = 2;

fn half_of(value: Option<ValueId>) -> u32 {
    value.map_or(0, |value| value.0 + 1)
}

fn value_of(half: u32) -> Option<ValueId> {
    half.checked_sub(1).map(ValueId)
}

impl BindingMaps {
    /// A store for maps of the first `count` registers.
    pub(crate) fn over(count: usize) -> BindingMaps {
        BindingMaps(Tries::over(count.div_ceil(REGISTERS_A_WORD as usize)))
    }

    pub(crate) fn get(&self, map: BindingMap, register: u16) -> Option<ValueId> {
        let register = u32::from(register);
        let (even, odd) = halves(self.0.word(map.0, register / REGISTERS_A_WORD));
        value_of(if register.is_multiple_of(REGISTERS_A_WORD) {
            even
        } else {
            odd
        })
    }

    pub(crate) fn set(&mut self, map: &mut BindingMap, register: u16, value: Option<ValueId>) {
        let register = u32::from(register);
        let index = register / REGISTERS_A_WORD;
        let held = self.0.word(map.0, index);
        let (mut even, mut odd) = halves(held);
        *if register.is_multiple_of(REGISTERS_A_WORD) {
            &mut even
        } else {
            &mut odd
        } = half_of(value);
        let word = joined(even, odd);
        if word != held {
            map.0 = self.0.with_word(map.0, index, word);
        }
    }

    /// What both maps bind to one value.
    pub(crate) fn agreed(&mut self, first: BindingMap, second: BindingMap) -> BindingMap {
        BindingMap(self.0.combined(Combine::Agreement, first.0, second.0))
    }

    /// Hands `visit` each register the two maps bind apart, or a neighbour of
    /// one, ascending, with what the second binds it to.
    pub(crate) fn changes(
        &self,
        from: BindingMap,
        into: BindingMap,
        mut visit: impl FnMut(u16, Option<ValueId>),
    ) {
        self.0.apart(from.0, into.0, &mut |index, _, word| {
            let register = u16::try_from(index * REGISTERS_A_WORD)
                .expect("internal: a map holds a frame's registers");
            let (even, odd) = halves(word);
            visit(register, value_of(even));
            if let Some(register) = register.checked_add(1) {
                visit(register, value_of(odd));
            }
        });
    }

    /// `map` without the registers of `ranges`, ascending and disjoint.
    pub(crate) fn without(&mut self, map: BindingMap, ranges: &[Range<u16>]) -> BindingMap {
        BindingMap(self.without_at((self.0.levels, 0), map.0, ranges))
    }

    /// The subtree whose words begin at `index` of its map without `ranges`.
    fn without_at(
        &mut self,
        (level, index): (u32, u32),
        tree: Tree,
        ranges: &[Range<u16>],
    ) -> Tree {
        #[cfg(test)]
        tests::count_steps(1);
        if tree == Tree::EMPTY {
            return tree;
        }
        let registers = index * REGISTERS_A_WORD..(index + (1 << level)) * REGISTERS_A_WORD;
        let first = ranges.partition_point(|range| u32::from(range.end) <= registers.start);
        let past = ranges.partition_point(|range| u32::from(range.start) < registers.end);
        let Some(ranges) = ranges.get(first..past).filter(|ranges| !ranges.is_empty()) else {
            return tree;
        };
        let holds = |register: u32| {
            (ranges.iter())
                .any(|range| (u32::from(range.start)..u32::from(range.end)).contains(&register))
        };
        if u32::from(ranges[0].start) <= registers.start
            && registers.end <= u32::from(ranges[0].end)
        {
            return Tree::EMPTY;
        }
        let node = self.0.node(tree);
        if level == 0 {
            let (even, odd) = halves(node);
            let kept = |register, half| if holds(register) { 0 } else { half };
            let word = joined(kept(registers.start, even), kept(registers.start + 1, odd));
            return self.0.numbered(word);
        }
        let (lower, upper) = below(node);
        let half = 1 << (level - 1);
        let lower = self.without_at((level - 1, index), lower, ranges);
        let upper = self.without_at((level - 1, index + half), upper, ranges);
        self.0.numbered(joined(lower.0, upper.0))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;
    use std::collections::{BTreeMap, BTreeSet};

    use super::{BindingMap, BindingMaps, ValueSet, ValueSets};
    use crate::bytecode::leftovers::SortedRanges;
    use crate::jit::optimizing::graph::ValueId;

    thread_local! {
        /// The nodes the stores have looked at to join, compare or change
        /// trees, and those they have kept.
        static STEPS: Cell<usize> = const { Cell::new(0) };
        /// The words asked for on their own, each a path down a tree: whether a
        /// set holds a value, what a register is bound to, and what a change
        /// begins from.
        static LOOK_UPS: Cell<usize> = const { Cell::new(0) };
        /// Those of them `ValueSets::extend` asks for, one for each word its
        /// values lie in, counted apart.
        static GATHERED: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn count_steps(steps: usize) {
        STEPS.set(STEPS.get() + steps);
    }

    pub(super) fn count_a_look_up() {
        LOOK_UPS.set(LOOK_UPS.get() + 1);
    }

    /// The look-ups counted since they were last asked for.
    pub(crate) fn taken_look_ups() -> usize {
        LOOK_UPS.take()
    }

    pub(super) fn count_a_gathered_word() {
        GATHERED.set(GATHERED.get() + 1);
    }

    /// The words `ValueSets::extend` has looked up since this was last asked:
    /// no more than the values it was given, and most of those are the names
    /// in the points' descriptions.
    pub(crate) fn taken_gathered_words() -> usize {
        GATHERED.take()
    }

    /// What was counted since it was last asked.
    pub(crate) fn taken_steps() -> usize {
        STEPS.take()
    }

    /// The numbers below `below` a fixed sequence draws, the same at every run.
    fn drawn(state: &mut u64, below: u32) -> u32 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from((*state >> 33) % u64::from(below)).expect("below a u32")
    }

    fn picked(state: &mut u64, below: usize) -> usize {
        drawn(state, u32::try_from(below).expect("a small count")) as usize
    }

    fn register_below(state: &mut u64, below: u16) -> u16 {
        u16::try_from(drawn(state, below.into())).expect("below a u16")
    }

    /// Every operation on sets answers what it does on a `BTreeSet`, for
    /// stores of one word and of many, and two that hold the same are equal
    /// however they were made.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_sets_are_those_a_tree_of_their_values_holds() {
        let mut state = 7;
        for count in [1, 64, 65, 300, 5_000] {
            let mut sets = ValueSets::over(count as usize);
            let mut made: Vec<(ValueSet, BTreeSet<ValueId>)> =
                vec![(ValueSet::default(), BTreeSet::new())];
            for _ in 0..600 {
                let one = made[picked(&mut state, made.len())].clone();
                let other = made[picked(&mut state, made.len())].clone();
                let value = ValueId(drawn(&mut state, count));
                assert_eq!(sets.contains(one.0, value), one.1.contains(&value));
                let beyond: Vec<ValueId> = one.1.difference(&other.1).copied().collect();
                assert_eq!(sets.beyond(one.0, other.0), beyond);
                let common: Vec<ValueId> = one.1.intersection(&other.1).copied().collect();
                assert_eq!(sets.common(one.0, other.0), common);
                let (mut set, mut expected) = one;
                match drawn(&mut state, 7) {
                    0 => {
                        let more: Vec<ValueId> =
                            (0..9).map(|_| ValueId(drawn(&mut state, count))).collect();
                        sets.extend(&mut set, more.iter().copied());
                        expected.extend(more);
                    }
                    1 => {
                        sets.insert(&mut set, value);
                        expected.insert(value);
                    }
                    2 => {
                        sets.remove(&mut set, value);
                        expected.remove(&value);
                    }
                    3 => {
                        set = sets.union(set, other.0);
                        expected.extend(&other.1);
                    }
                    4 | 5 => {
                        set = sets.intersection(set, other.0);
                        expected.retain(|value| other.1.contains(value));
                    }
                    _ => {
                        set = sets.difference(set, other.0);
                        expected.retain(|value| !other.1.contains(value));
                    }
                }
                let values: Vec<ValueId> = expected.iter().copied().collect();
                assert_eq!(sets.values(set), values);
                for (known, holds) in &made {
                    assert_eq!(*known == set, *holds == expected);
                }
                made.push((set, expected));
            }
        }
    }

    /// Every operation on the registers' bindings answers what it does on a
    /// `BTreeMap`.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_bindings_are_those_a_map_of_their_registers_holds() {
        let mut state = 11;
        for count in [1_u16, 2, 3, 40, 1_000, u16::MAX] {
            let mut maps = BindingMaps::over(count.into());
            let mut made: Vec<(BindingMap, BTreeMap<u16, ValueId>)> =
                vec![(BindingMap::default(), BTreeMap::new())];
            for _ in 0..400 {
                let one = made[picked(&mut state, made.len())].clone();
                let other = made[picked(&mut state, made.len())].clone();
                let register = register_below(&mut state, count);
                assert_eq!(maps.get(one.0, register), one.1.get(&register).copied());
                let mut changed = one.1.clone();
                maps.changes(one.0, other.0, |register, value| {
                    match value {
                        Some(value) => changed.insert(register, value),
                        None => changed.remove(&register),
                    };
                });
                assert_eq!(changed, other.1);
                let (mut map, mut expected) = one;
                match drawn(&mut state, 5) {
                    0..=2 => {
                        let value = ValueId(drawn(&mut state, 3));
                        maps.set(&mut map, register, Some(value));
                        expected.insert(register, value);
                    }
                    3 => {
                        map = maps.agreed(map, other.0);
                        expected.retain(|register, value| other.1.get(register) == Some(value));
                    }
                    _ => {
                        let ranges = (0..3).map(|_| {
                            let start = register_below(&mut state, count);
                            start..start.saturating_add(register_below(&mut state, 9))
                        });
                        let ranges = SortedRanges::from_ranges(ranges.collect());
                        map = maps.without(map, &ranges);
                        expected.retain(|register, _| !ranges.contains(*register));
                    }
                }
                for (known, holds) in &made {
                    assert_eq!(*known == map, *holds == expected);
                }
                made.push((map, expected));
            }
        }
    }

    /// Two sets that differ in one value are joined, met and told apart by a
    /// look at the one path between them, however many values they share.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn what_two_sets_share_costs_nothing() {
        let taken = |count: u32| {
            let mut sets = ValueSets::over(count as usize);
            let mut most = ValueSet::default();
            for value in (1..count).map(ValueId) {
                sets.insert(&mut most, value);
            }
            let mut every = most;
            sets.insert(&mut every, ValueId(0));
            taken_steps();
            assert_eq!(sets.union(most, every), every);
            assert_eq!(sets.intersection(most, every), most);
            assert_eq!(sets.beyond(every, most), [ValueId(0)]);
            taken_steps()
        };
        let (few, many) = (taken(1 << 10), taken(1 << 14));
        assert!(few > 0, "the steps are counted");
        assert!(many <= few + 4 * 3 * 2, "{many} steps, {few} for the few");
    }
}
