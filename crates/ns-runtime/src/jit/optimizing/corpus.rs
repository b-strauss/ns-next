//! What draws the synthetic feedback of the inlining corpus
//! (`super::inlining_corpus`): a hash of what a body holds, never of a
//! number it was given. A code id, a place in the corpus and the number of
//! bodies all move when any body comes or goes, and a code id with the
//! stress mode too, so that a draw from them makes every tree anew at an
//! unrelated commit, and what the sweeps find and how long they take says
//! nothing of the compiler.
//!
//! A site's callees are those of the highest hash of the site and the
//! callee's content (rendezvous hashing), so that a body that comes or
//! goes moves only the sites that name it.

use std::collections::HashMap;
use std::fmt::{self, Write};

use super::snapshot::{BodyFacts, Snapshot, SnapshotInstruction};
use crate::bytecode::CallSite;
use crate::heap::CodeId;

/// The hash of a text, FNV-1a's over 64 bits: written out, since std
/// promises of none of its hashers that a later one answers the same.
struct TextHash(u64);

impl TextHash {
    /// FNV-1a's offset basis.
    const START: TextHash = TextHash(0xcbf2_9ce4_8422_2325);
    /// FNV's prime for 64 bits.
    const PRIME: u64 = 0x0000_0100_0000_01b3;
}

impl Write for TextHash {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(TextHash::PRIME);
        }
        Ok(())
    }
}

/// `word` with every bit spread over all: a step of `SplitMix64`. A
/// bijection, so that two words never meet in one.
fn mixed(word: u64) -> u64 {
    let word = word.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    word ^ (word >> 31)
}

/// The hash of `left` and then `right`: for one `left`, different for every
/// `right`.
fn combined(left: u64, right: u64) -> u64 {
    mixed(left ^ mixed(right))
}

/// `instruction` without the numbers that follow what stands around its
/// body: a call site's, counted through the whole family, and a block's
/// code id, whose content its maker's takes in instead.
fn without_numbers(instruction: &SnapshotInstruction) -> SnapshotInstruction {
    let mut instruction = instruction.clone();
    match &mut instruction {
        SnapshotInstruction::SendLexical { call_site, .. }
        | SnapshotInstruction::SendPublic { call_site, .. }
        | SnapshotInstruction::SendInlinable { call_site, .. }
        | SnapshotInstruction::SendSuper { call_site, .. }
        | SnapshotInstruction::InitializeInstance { call_site, .. }
        | SnapshotInstruction::InitializeSuperclass { call_site, .. }
        | SnapshotInstruction::InitializeAppliedLevel { call_site, .. } => {
            *call_site = CallSite { number: 0 };
        }
        SnapshotInstruction::MakeClosure { block, .. } => *block = CodeId::from_raw(0),
        _ => {}
    }
    instruction
}

/// The hash of what each of `bodies` holds, each block before the body that
/// makes it: its facts, the stretches of its inlined blocks' registers and
/// its instructions as they print -- a selector and a literal by their text
/// -- and for each block it makes that block's own hash. Left out are what
/// a run or a stress mode decides and what follows from the rest: the
/// feedback, the literal table's rows, the dead registers, the checks a
/// breakpoint may have patched and the size of the family.
///
/// An instruction whose fields are renamed or added to, or a toolchain that
/// prints a derived `Debug` otherwise, draws the corpus anew. The goldens'
/// bodies hold no mirror send, whose row prints as its number.
pub(super) fn contents_of(bodies: &[Snapshot]) -> HashMap<CodeId, u64> {
    let mut contents = HashMap::new();
    for body in bodies {
        let mut hash = TextHash::START;
        let facts = BodyFacts {
            family_size: 0,
            clause_checks: 0,
            ..body.facts
        };
        write!(hash, "{facts:?} {:?}", body.inlined_lifetimes).expect("a hash takes any text");
        for instruction in &body.instructions {
            write!(hash, "\n{:?}", without_numbers(instruction)).expect("a hash takes any text");
            if let SnapshotInstruction::MakeClosure { block, .. } = instruction {
                let block: u64 = contents[block];
                write!(hash, " {block:x}").expect("a hash takes any text");
            }
        }
        contents.insert(body.code_id, mixed(hash.0));
    }
    contents
}

/// The methods of one argument count a site may be given, each under a hash
/// of its content and of how many of the same content came before it in the
/// corpus: the copies of a body, which the hash of its content alone would
/// tie, are drawn as often as other bodies are, and one more or less of them
/// moves only the sites of the last.
#[derive(Default)]
pub(super) struct Pool {
    methods: Vec<(u64, CodeId)>,
    copies: HashMap<u64, u64>,
}

impl Pool {
    pub(super) fn add(&mut self, content: u64, code_id: CodeId) {
        let copies = self.copies.entry(content).or_default();
        self.methods.push((combined(content, *copies), code_id));
        *copies += 1;
    }
}

/// What the content of a body and the place of a send in it draw for the
/// send's site.
pub(super) struct SiteDraw(u64);

impl SiteDraw {
    /// The draw of the send at `index` of the body of `content`.
    pub(super) fn of_send(content: u64, index: usize) -> SiteDraw {
        SiteDraw(combined(content, index as u64))
    }

    /// Whether the draw is one of a share of `count`, each `question` a
    /// draw of its own.
    fn is_one_in(&self, count: u64, question: u64) -> bool {
        combined(self.0, question).is_multiple_of(count)
    }

    /// Whether the site never ran: a fourteenth of them. Nothing past such a
    /// site is laid out where the copy speculates, so each takes from the
    /// sweeps the code behind it. Against the same trees with none, a
    /// fourteenth costs the speculating graphs a quarter of their blocks and
    /// type-cases and 40 % of the type-cases of two arms, a seventh more than
    /// half of the first two and 65 % of the last.
    pub(super) fn is_never_run(&self) -> bool {
        self.is_one_in(14, 0)
    }

    /// The callees of the highest hash in `pool`: two for a third of the
    /// sites, one for the others.
    pub(super) fn callees(&self, pool: &Pool) -> Vec<CodeId> {
        let count = if self.is_one_in(3, 1) { 2 } else { 1 };
        let mut highest: Vec<(u64, CodeId)> = Vec::with_capacity(count + 1);
        for (method, code_id) in &pool.methods {
            let hash = combined(self.0, *method);
            let place = highest.partition_point(|(other, _)| *other > hash);
            if place < count {
                highest.insert(place, (hash, *code_id));
                highest.truncate(count);
            }
        }
        highest.into_iter().map(|(_, code_id)| code_id).collect()
    }

    /// For a fifth of the sites, which of the two pairs of arms always
    /// inlined it has, each for half of them.
    pub(super) fn arms_always_inlined(&self) -> Option<bool> {
        self.is_one_in(5, 2).then(|| self.is_one_in(2, 3))
    }
}

/// The guard, as `test_receiver` counts them, of the receiver a site's arm
/// was recorded for: `content` that of the arm's callee, `arm` 0 or 1, or
/// of the site's own body for an arm always inlined, `arm` 2 or 3. The four
/// of a site never meet, whatever the contents; that two bodies far apart
/// may share a guard is a class that understands both.
pub(super) fn guard_of(content: u64, arm: u32) -> u32 {
    /// As many as leave four guards each below `DispatchId::LIMIT`, those
    /// below `DispatchId::FIRST_MINTED` left out.
    const CLASSES: u64 = (crate::mixin::DispatchId::LIMIT / 4 - 1) as u64;
    let class = u32::try_from(content % CLASSES).expect("internal: fewer than a guard's bits");
    class * 4 + arm
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::sync::Arc;

    use super::contents_of;
    use crate::bytecode::CodeKind;
    use crate::heap::CodeId;
    use crate::jit::optimizing::snapshot::{Snapshot, SnapshotInstruction};
    use crate::jit::optimizing::tree::{CalleeFacts, SnapshotTree};
    use crate::jit::optimizing::{corpus_of_bodies, inlining_corpus_over};

    /// `body` with every code id it holds as `renumber` gives it.
    fn renumbered_body(body: &Snapshot, renumber: &impl Fn(CodeId) -> CodeId) -> Snapshot {
        let mut body = body.clone();
        body.code_id = renumber(body.code_id);
        for instruction in &mut body.instructions {
            if let SnapshotInstruction::MakeClosure { block, .. } = instruction {
                *block = renumber(*block);
            }
        }
        body
    }

    /// `tree` with every code id it holds as `renumber` gives it.
    fn renumbered_tree(tree: &SnapshotTree, renumber: &impl Fn(CodeId) -> CodeId) -> SnapshotTree {
        let mut renumbered = tree.clone();
        renumbered.root = renumbered_body(&tree.root, renumber);
        renumbered.sites = tree
            .sites
            .iter()
            .map(|((code_id, site), candidates)| {
                let mut candidates = candidates.clone();
                for (_, callee) in &mut candidates.arms {
                    if let CalleeFacts::Method { snapshot, .. } = callee {
                        *snapshot = Arc::new(renumbered_body(snapshot, renumber));
                    }
                }
                ((renumber(*code_id), *site), candidates)
            })
            .collect();
        renumbered.blocks = tree
            .blocks
            .iter()
            .map(|(code_id, block)| (renumber(*code_id), renumbered_body(block, renumber)))
            .collect();
        renumbered.callees = tree
            .callees
            .iter()
            .map(|(code_id, callee)| {
                let callee = renumbered_body(callee, renumber);
                (renumber(*code_id), Arc::new(callee))
            })
            .collect();
        renumbered
    }

    /// Whether two trees hold the same bodies, by code id, with the same
    /// feedback.
    fn alike(left: &SnapshotTree, right: &SnapshotTree) -> bool {
        left.root == right.root
            && left.sites == right.sites
            && left.blocks == right.blocks
            && left.callees == right.callees
    }

    /// A code id says nothing of a body: it follows how many bodies the
    /// boot registered before, which `NS_NEXT_STRESS_COLLECT_HEAP` and a stale
    /// shipped-code artifact change. The trees over the same bodies numbered
    /// otherwise -- shifted, and in the opposite order -- are the same.
    #[test]
    fn the_corpus_is_drawn_alike_however_its_bodies_are_numbered() {
        let bodies = corpus_of_bodies();
        let trees = inlining_corpus_over(&bodies);
        // The hand-written lazy getter's id is no body's of the corpus and
        // stays.
        let numbered = |new_ids: Vec<CodeId>| {
            let pairs = || bodies.iter().map(|body| body.code_id).zip(new_ids.clone());
            let there: HashMap<CodeId, CodeId> = pairs().collect();
            let back: HashMap<CodeId, CodeId> = pairs().map(|(old, new)| (new, old)).collect();
            (there, back)
        };
        let shifted = bodies.iter().map(|body| {
            CodeId::from_raw(u32::try_from(body.code_id.index() + 1_009).expect("a small id"))
        });
        let reversed = bodies.iter().rev().map(|body| body.code_id);
        let numberings = [
            ("shifted", numbered(shifted.collect())),
            ("reversed", numbered(reversed.collect())),
        ];
        for (name, (there, back)) in numberings {
            let renumber = |code_id: CodeId| *there.get(&code_id).unwrap_or(&code_id);
            let back = |code_id: CodeId| *back.get(&code_id).unwrap_or(&code_id);
            let renumbered: Vec<Snapshot> = bodies
                .iter()
                .map(|body| renumbered_body(body, &renumber))
                .collect();
            let drawn = inlining_corpus_over(&renumbered);
            assert_eq!(drawn.len(), trees.len());
            let differing = trees
                .iter()
                .zip(&drawn)
                .filter(|(tree, drawn)| !alike(tree, &renumbered_tree(drawn, &back)))
                .count();
            assert_eq!(differing, 0, "of {} trees, {name}", trees.len());
        }
    }

    /// A body left out changes the trees that hold it and no other, so that
    /// a commit that changes a few bodies changes few trees: a method of
    /// each arity the corpus has sends of, from its middle.
    #[test]
    fn a_body_left_out_changes_only_the_trees_that_hold_it() {
        let bodies = corpus_of_bodies();
        let trees = inlining_corpus_over(&bodies);
        let contents = contents_of(&bodies);
        let mut copies: HashMap<u64, usize> = HashMap::new();
        for content in contents.values() {
            *copies.entry(*content).or_default() += 1;
        }
        for argument_count in 0..3 {
            // One some tree names, and no other body is alike: which of two
            // alike a tree names follows from how many there are.
            let callees: HashSet<CodeId> = trees
                .iter()
                .flat_map(|tree| tree.callees.keys().copied())
                .collect();
            let methods: Vec<&Snapshot> = bodies
                .iter()
                .filter(|body| {
                    body.facts.kind == CodeKind::Method
                        && body.facts.argument_count == argument_count
                        && callees.contains(&body.code_id)
                        && copies[&contents[&body.code_id]] == 1
                })
                .collect();
            let left_out = methods[methods.len() / 2].code_id;
            let rest: Vec<Snapshot> = bodies
                .iter()
                .filter(|body| body.code_id != left_out)
                .cloned()
                .collect();
            let without: HashMap<CodeId, SnapshotTree> = inlining_corpus_over(&rest)
                .into_iter()
                .map(|tree| (tree.root.code_id, tree))
                .collect();
            let (holding, others): (Vec<_>, Vec<_>) = trees
                .iter()
                .partition(|tree| tree.snapshot_of(left_out).is_some());
            assert!(
                holding.len() > 1 && !others.is_empty(),
                "{} trees hold the body, {} do not",
                holding.len(),
                others.len()
            );
            let differing = others
                .iter()
                .filter(|tree| !alike(tree, &without[&tree.root.code_id]))
                .count();
            assert_eq!(
                differing,
                0,
                "of {} trees without the body of {argument_count} arguments left out",
                others.len()
            );
        }
    }

    /// The corpus holds sends that never ran, in the bodies compiled and in
    /// those inlined into them, and each is a trap where the copy speculates
    /// and a send where it does not.
    #[test]
    fn the_corpus_holds_traps_at_the_root_and_in_inlined_scopes() {
        use crate::jit::optimizing::build::build_inlined;
        use crate::jit::optimizing::graph::End;
        use crate::jit::optimizing::plan::{ScopeId, plan_with};
        use crate::jit::optimizing::{SWEEP_LIMITS, Speculation, inlining_corpus};

        let (mut at_the_root, mut inlined) = (0, 0);
        for tree in inlining_corpus() {
            for speculation in [Speculation::Traps, Speculation::None] {
                let plan = plan_with(&tree, &SWEEP_LIMITS, speculation);
                let graph = build_inlined(&tree, &plan, speculation);
                for block in &graph.blocks {
                    if !matches!(block.end, End::Trap { .. }) {
                        continue;
                    }
                    assert_eq!(speculation, Speculation::Traps, "{graph:#?}");
                    if block.scope == ScopeId::ROOT {
                        at_the_root += 1;
                    } else {
                        inlined += 1;
                    }
                }
            }
        }
        assert!(
            at_the_root > 0 && inlined > 0,
            "{at_the_root} traps at the root, {inlined} in inlined scopes"
        );
    }
}
