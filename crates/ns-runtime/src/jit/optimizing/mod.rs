//! The optimizing compiler (`docs/design/execution.md`, "The
//! optimizing JIT"): it compiles from a snapshot of a body, taken at the
//! run loop's safepoint, so that its work reads nothing the interpreter can
//! change.

#[cfg(ns_jit)]
pub(crate) mod allocate;
pub(crate) mod build;
#[cfg(test)]
mod corpus;
#[cfg(ns_jit)]
pub(crate) mod description;
#[cfg(ns_jit)]
pub(crate) mod emit;
#[cfg(ns_jit)]
pub(crate) mod evidence;
pub(crate) mod graph;
#[cfg(ns_jit)]
pub(crate) mod internal_failures;
pub(crate) mod liveness;
#[cfg(ns_jit)]
pub(crate) mod metadata;
pub(crate) mod places;
pub(crate) mod plan;
pub(crate) mod represent;
pub(crate) mod snapshot;
pub(crate) mod split;
pub(crate) mod tree;
pub(crate) mod tries;
pub(crate) mod verify;
pub(crate) mod ways;

#[cfg(ns_jit)]
use crate::jit::FrameLayout;

/// How far a compile speculates (`docs/design/execution.md`, "Speculation",
/// "Guards and traps", "Versions and the refusal for good").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speculation {
    /// Every site the feedback says never ran is a guard that traps: an
    /// integer fast path with no fallback, a conditional with no third
    /// way, a send that exits before it is made (`build::build`).
    Traps,
    /// No guard: every fast path keeps its fallback send, every
    /// conditional its third way and every send its call, and no value
    /// is of a known kind -- stage 1's code, which can never trap, for a
    /// copy past its last version.
    None,
}

impl Speculation {
    /// How far a copy at `version` speculates: with traps up to
    /// `jit::LAST_VERSION`, without past it, so that the copy a key ends
    /// with can never be made not entrant (`docs/design/execution.md`,
    /// "Speculation", "Versions and the refusal for good").
    pub(crate) fn at_version(version: u8) -> Speculation {
        if version <= crate::jit::LAST_VERSION {
            Speculation::Traps
        } else {
            Speculation::None
        }
    }
}

/// The optimized code of `snapshot`'s body alone, inlining nothing
/// (`compile_tree`): the passes' tests' compile of a hand-written body.
#[cfg(all(test, ns_jit))]
pub(crate) fn compile(
    snapshot: &snapshot::Snapshot,
    macro_assembler: crate::jit::macro_assembler::MacroAssembler,
    role: crate::jit::baseline::BodyRole,
    futures_exit: bool,
    speculation: Speculation,
) -> Result<emit::OptimizedBody, crate::jit::Refusal> {
    compile_tree(
        &tree::SnapshotTree::alone(snapshot.clone()),
        macro_assembler,
        role,
        futures_exit,
        speculation,
    )
}

/// The optimized code of `tree`'s root, compiled as `role` with
/// `macro_assembler` (`docs/design/execution.md`, "The
/// optimizing JIT"): the callees the inlining plan takes inlined
/// (`plan::plan`), its graph built (and, in a debug build, verified),
/// its values allocated to registers and its interrupt points described
/// (the allocation verified in a debug build), then emitted. A refusal is
/// one the baseline makes of the same body: too many instructions, or
/// code the assembler cannot lay out. `futures_exit` is the setting its
/// baseline code was compiled under (`JitState::set_futures_exit`), so
/// that both tiers are the same lowering. `speculation` says which sites
/// the feedback says never ran become guards. The JIT itself compiles
/// through `compile_tree_explained`, which answers the plan's decisions
/// too; the passes' tests compile through this.
#[cfg(all(test, ns_jit))]
pub(crate) fn compile_tree(
    tree: &tree::SnapshotTree,
    macro_assembler: crate::jit::macro_assembler::MacroAssembler,
    role: crate::jit::baseline::BodyRole,
    futures_exit: bool,
    speculation: Speculation,
) -> Result<emit::OptimizedBody, crate::jit::Refusal> {
    let mut decisions = None;
    compile_planned(
        tree,
        macro_assembler,
        (role, futures_exit, speculation),
        &mut decisions,
    )
}

/// `compile_tree`, answering beside its outcome the inlining plan's
/// decisions (`PlanDecisions`), which the trace reports whether the copy
/// was emitted or refused; `None` only for a body refused before its
/// plan was made -- one with more instructions than a program counter of
/// the map holds -- of which the plan says nothing.
#[cfg(ns_jit)]
pub(crate) fn compile_tree_explained(
    tree: &tree::SnapshotTree,
    macro_assembler: crate::jit::macro_assembler::MacroAssembler,
    role: crate::jit::baseline::BodyRole,
    futures_exit: bool,
    speculation: Speculation,
) -> (
    Result<emit::OptimizedBody, crate::jit::Refusal>,
    Option<PlanDecisions>,
) {
    let mut decisions = None;
    let compiled = compile_planned(
        tree,
        macro_assembler,
        (role, futures_exit, speculation),
        &mut decisions,
    );
    (compiled, decisions)
}

/// What the inlining plan of a compile decided, for the trace's
/// `inlining` category: each scope the code lays out below the body's
/// own -- its sender scope's body, the program counter of the send there
/// and its own body -- and every callee the plan sent rather than inline,
/// with why (`plan::InliningPlan::declined`), its scope numbered as the
/// plan numbers it; and for a listing, the tree of the scopes the code
/// lays out, the body's own first, numbered as the listing's positions
/// name them (`scopes`, `number_of`).
#[cfg(ns_jit)]
pub(crate) struct PlanDecisions {
    pub(crate) inlined: Vec<(crate::heap::CodeId, u32, crate::heap::CodeId)>,
    pub(crate) declined: Vec<plan::Declined>,
    /// The body of each scope that makes a block naming its registers, or that
    /// a frame sharing them arrives in, and whether the graph keeps the scope's
    /// ways apart (`split`), not where that would be over the limit.
    pub(crate) splits: Vec<(crate::heap::CodeId, bool)>,
    /// The scopes the code lays out, in the order of the plan's scopes,
    /// numbered from 0 without a gap.
    pub(crate) scopes: Vec<PlannedScope>,
    /// Each arm of the plan's type-cases, by its site's scope as the plan
    /// numbers it and the send's program counter, in that order, then the
    /// cache's: its receiver's dispatch id and what it runs, a scope by
    /// its number among `scopes`. An arm whose callee's scope the code
    /// lays out nothing for -- the graph sends instead -- has no number to
    /// name it and is left out.
    pub(crate) arms: Vec<(
        graph::ScopeId,
        u32,
        crate::mixin::DispatchId,
        crate::trace_events::ArmKind,
    )>,
    /// The number of each of the plan's scopes among `scopes`, by its
    /// `ScopeId`; `None` for a scope the code lays out nothing for.
    numbers: Vec<Option<u32>>,
}

#[cfg(ns_jit)]
impl PlanDecisions {
    /// The number among `scopes` of the plan's scope `scope` -- a
    /// `plan::Declined`'s -- or `None` for one the code lays out nothing
    /// for (`laid_out_scopes`).
    pub(crate) fn number_of(&self, scope: graph::ScopeId) -> Option<u32> {
        self.numbers.get(scope.0 as usize).copied().flatten()
    }
}

/// A scope the code of a compile lays out: its number, its body and the
/// scope it is inlined into, by number, with the program counter of the
/// send there; `None` for the body's own, `s0`.
#[cfg(ns_jit)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlannedScope {
    pub(crate) number: u32,
    pub(crate) code_id: crate::heap::CodeId,
    pub(crate) parent: Option<(u32, u32)>,
}

/// The numbers of the scopes of `graph` that `laid_out` says the code
/// lays out, by their `ScopeId`, from 0 without a gap -- a scope the
/// graph sends instead has no code to name it -- and each such scope
/// with its parent by number.
#[cfg(ns_jit)]
fn planned_scopes(
    graph: &graph::Graph,
    laid_out: &[bool],
) -> (Vec<PlannedScope>, Vec<Option<u32>>) {
    let mut numbers = Vec::with_capacity(laid_out.len());
    let mut next = 0_u32;
    for laid_out in laid_out {
        numbers.push(laid_out.then(|| {
            next += 1;
            next - 1
        }));
    }
    let scopes = graph
        .scopes
        .iter()
        .zip(&numbers)
        .filter_map(|(scope, number)| {
            Some(PlannedScope {
                number: (*number)?,
                code_id: scope.code_id,
                // A scope laid out lies in code of its sender's, which is
                // laid out too.
                parent: scope.parent.and_then(|(sender, program_counter)| {
                    Some((numbers[sender.0 as usize]?, program_counter))
                }),
            })
        })
        .collect();
    (scopes, numbers)
}

/// The arms of `plan`'s type-cases as `PlanDecisions::arms` keeps them,
/// each inlined scope by its number in `numbers`.
#[cfg(ns_jit)]
fn planned_arms(
    plan: &plan::InliningPlan,
    numbers: &[Option<u32>],
) -> Vec<(
    graph::ScopeId,
    u32,
    crate::mixin::DispatchId,
    crate::trace_events::ArmKind,
)> {
    use crate::trace_events::ArmKind;

    let mut sites: Vec<(&(graph::ScopeId, u32), &plan::SitePlan)> = plan.sites.iter().collect();
    sites.sort_by_key(|(key, _)| **key);
    sites
        .into_iter()
        .flat_map(|(&(scope, program_counter), site)| {
            site.arms.iter().filter_map(move |(guard, _, arm)| {
                let inlined = match arm {
                    plan::ArmPlan::Inline { callee } => {
                        ArmKind::Scope(numbers.get(callee.0 as usize).copied().flatten()?)
                    }
                    plan::ArmPlan::Always(always) => ArmKind::Always(always.name()),
                };
                Some((scope, program_counter, *guard, inlined))
            })
        })
        .collect()
}

/// `compile_tree`'s work, `decisions` filled once the plan of `tree` is
/// made and its graph built, the callees the plan declined among them.
#[cfg(ns_jit)]
fn compile_planned(
    tree: &tree::SnapshotTree,
    macro_assembler: crate::jit::macro_assembler::MacroAssembler,
    (role, futures_exit, speculation): (crate::jit::baseline::BodyRole, bool, Speculation),
    decisions: &mut Option<PlanDecisions>,
) -> Result<emit::OptimizedBody, crate::jit::Refusal> {
    use crate::jit::Refusal;
    use crate::jit::baseline::{BodyRole, ScopeFacts};

    let snapshot = &tree.root;
    let roles = macro_assembler.roles();
    let mut body = crate::jit::baseline::BodyAssembler::for_optimized(
        macro_assembler,
        &snapshot.facts,
        snapshot.feedback_base,
        role,
        futures_exit,
    )?;
    let mut plan = plan::plan(tree, speculation);
    let declined = std::mem::take(&mut plan.declined);
    let plan = &plan;
    body.deepest_chain = plan.deepest_chain;
    let mut graph = build::build_inlined_copy(tree, plan, speculation)?;
    body.reifies = graph.reifying;
    let first_copied = snapshot.facts.argument_count + crate::bytecode::HEADER_REGISTERS;
    let shared_at_entry = graph.shared_in(graph::BlockId(0));
    body.copied_into_the_frame = (0..snapshot.facts.copied_count)
        .filter(|position| shared_at_entry.contains(first_copied + position))
        .collect();
    body.entered_nil = (first_copied + snapshot.facts.copied_count..snapshot.facts.local_count)
        .filter(|register| shared_at_entry.contains(*register))
        .collect();
    represent::choose_representations(&mut graph, speculation);
    #[cfg(all(test, debug_assertions))]
    if graph.reifying && !graph.makes_own_block().0 {
        crate::jit::standing_tests::record_blocks_cut_off();
    }
    // The one answer to which scopes the copy inlined: what it keeps of
    // them, what it names in a collection, what it depends on and what
    // the trace reports are all read off it, so that none of them can
    // name a scope the others miss.
    let laid_out = laid_out_scopes(&graph);
    let (laid_out_planned, numbers) = planned_scopes(&graph, &laid_out);
    *decisions = Some(PlanDecisions {
        inlined: graph
            .scopes
            .iter()
            .zip(&laid_out)
            .filter(|(_, laid_out)| **laid_out)
            .filter_map(|(scope, _)| {
                let (sender, program_counter) = scope.parent?;
                Some((graph.scope(sender).code_id, program_counter, scope.code_id))
            })
            .collect(),
        declined,
        splits: (graph.scopes.iter().zip(&laid_out))
            .filter(|(scope, laid_out)| **laid_out && scope.split != graph::Split::Never)
            .map(|(scope, _)| (scope.code_id, scope.split == graph::Split::Ways))
            .collect(),
        scopes: laid_out_planned,
        arms: planned_arms(plan, &numbers),
        numbers: numbers.clone(),
    });
    let Some((allocation, mut metadata)) = metadata::allocate_and_describe(&graph, &roles) else {
        return Err(Refusal::TooManyRegisters);
    };
    let layout = frame_layout(
        &graph,
        allocation.slots,
        most_arguments_of_a_call(&graph, snapshot, tree),
    )
    .ok_or(Refusal::TooManyRegisters)?;
    body.macro_assembler.set_frame_layout(layout);
    // Each scope's facts, as its own baseline code would read them: an
    // inlined scope is a method's, as many scopes deep as its chain.
    let scopes: Vec<emit::EmittedScope<'_>> = graph
        .scopes
        .iter()
        .enumerate()
        .map(|(index, scope)| {
            let scope_snapshot = if index == 0 {
                snapshot
            } else {
                tree.snapshot_of(scope.code_id)
                    .expect("internal: every inlined scope's body is snapshotted")
            };
            let mut depth = 0_u16;
            let mut parent = scope.parent;
            while let Some((sender, _)) = parent {
                depth += 1;
                parent = graph.scope(sender).parent;
            }
            // An inlined block's scope is lowered as a method's too: its
            // templates never return, reach an outer local or make a
            // closure, which are what a block's role changes -- its return
            // and its `^` are jumps, its outer locals its homes' registers
            // and its `MakeClosure` an exit (`build`, `emit`).
            let scope_role = if index == 0 { role } else { BodyRole::Method };
            let mut facts = ScopeFacts::of_body(
                &scope_snapshot.facts,
                scope_snapshot.feedback_base,
                scope_role,
                depth,
            );
            facts.reifies = index == 0 && graph.reifying;
            let number = graph::ScopeId(u32::try_from(index).expect("internal: scopes are few"));
            emit::EmittedScope {
                snapshot: scope_snapshot,
                facts,
                offset: scope.offset,
                words: graph.words_of(number),
            }
        })
        .collect();
    let emit::Emitted {
        push_entry,
        polls,
        stands,
        positions,
    } = emit::emit(&scopes, &graph, &allocation, &metadata, &mut body)?;
    let eliminated = eliminated_blocks(plan, tree);
    let returns = body.take_call_returns();
    let words = body.macro_assembler.body_words_label();
    let word_bytes =
        u32::try_from(body.macro_assembler.body_word_count() * 8).map_err(|_| Refusal::ZoneFull)?;
    #[cfg(test)]
    let small_integer_tag_tests = body.macro_assembler.small_integer_tag_tests();
    let crate::jit::macro_assembler::Finished {
        assembled: code,
        sites: site_labels,
        site_places,
        instructions_end,
        annotations,
        out_of_line,
    } = body
        .macro_assembler
        .finish_annotated()
        .map_err(|error| Refusal::Unassembled(Some(error)))?;
    let positions = listed_positions(&code, &positions, &out_of_line, &numbers);
    let words = words
        .and_then(|label| code.label_offsets[label.index()])
        .map(|start| start..start + word_bytes);
    let push_entry =
        code.label_offsets[push_entry.index()].expect("internal: the first block is bound");
    let sites: Vec<(u32, u32)> = site_labels
        .iter()
        .map(|(label, point)| {
            let offset =
                code.label_offsets[label.index()].expect("internal: every site's label is bound");
            (offset, *point)
        })
        .collect();
    let mut return_offsets: Vec<u32> = returns
        .iter()
        .map(|(label, _)| {
            code.label_offsets[label.index()].expect("internal: every return's label is bound")
        })
        .collect();
    return_offsets.sort_unstable();
    let bound = |label: ns_assembler::Label| {
        code.label_offsets[label.index()].expect("internal: every poll's labels are bound")
    };
    let mut stands: Vec<emit::StandingExit> = stands
        .iter()
        .map(|stand| {
            let values = &allocation.standing_at[&stand.position];
            let described = metadata
                .descriptions
                .tagged_slots(stand.point, description::Way::Again)
                .expect("internal: an exit's point is described");
            let mut listed: Vec<u16> = described.always.slots().map(|slot| slot.0).collect();
            listed.sort_unstable();
            let words = values
                .words
                .iter()
                .filter(|slot| listed.binary_search(&slot.0).is_err())
                .map(|slot| u32::from(slot.0))
                .collect();
            emit::StandingExit {
                exit: bound(stand.exit),
                resume: bound(stand.resume),
                registers: values.registers,
                words,
            }
        })
        .collect();
    stands.sort_unstable_by_key(|stand| stand.exit);
    let descriptions = description::Descriptions::of_code(
        std::mem::take(&mut metadata.descriptions),
        &sites,
        &return_offsets,
    );
    // What a frame must hold to enter the code at a loop's head, read off
    // the same graph, allocation and plan the code was emitted from.
    let known = |scope: graph::ScopeId| {
        let planned = &plan.scopes[scope.0 as usize];
        (planned.receiver, planned.entered)
    };
    let mut facts_of: std::collections::HashMap<graph::BlockId, std::rc::Rc<metadata::EntryFacts>> =
        std::collections::HashMap::new();
    let polls = polls
        .into_iter()
        .map(|poll| emit::PollEntry {
            exit: bound(poll.exit),
            entry: bound(poll.entry),
            facts: std::rc::Rc::clone(facts_of.entry(poll.head).or_insert_with(|| {
                let described = &metadata.points[poll.point as usize];
                metadata::entry_facts(&graph, &allocation, described, poll.head, &known).into()
            })),
            #[cfg(test)]
            machine_sources: poll.machine_sources,
        })
        .collect();
    Ok(emit::OptimizedBody {
        code,
        returns,
        words,
        site_places,
        instructions_end,
        reifies: graph.reifying,
        takes_kept_blocks: graph.takes_kept_blocks,
        notes_retained: (graph.scopes.first()).is_some_and(graph::GraphScope::notes_retained),
        metadata,
        descriptions,
        sites,
        scopes: scopes
            .iter()
            .zip(&laid_out)
            .zip(&graph.scopes)
            .map(|((scope, laid_out), graph_scope)| {
                laid_out.then_some(emit::LaidOutScope {
                    class: graph_scope.class,
                    code_id: scope.snapshot.code_id,
                    feedback_base: scope.snapshot.feedback_base,
                    block: graph_scope.block,
                    offset: graph_scope.offset,
                })
            })
            .collect(),
        deepest_chain: plan.deepest_chain,
        layout,
        #[cfg(debug_assertions)]
        shared: graph.shared.clone(),
        relied_on: relied_on(plan, &graph, &scopes, &laid_out, &eliminated),
        eliminated,
        push_entry,
        polls,
        stands,
        type_case_arms: type_case_arms(&graph),
        inlined_sites: graph.inlined_sites,
        annotations,
        positions,
        #[cfg(test)]
        small_integer_tag_tests,
    })
}

/// How the frame of the copy of `graph` is laid out whose values' slots, and
/// the words among them that are no value's, take `slots`: past them lie the
/// arguments of its calls, as many as `most_arguments`, which any call has at
/// most, and the callees' frames go on from them (`r[vm.machine.raw-area]`).
/// `None` for a frame wider than a `FrameSlot` names a word of.
#[cfg(ns_jit)]
fn frame_layout(graph: &graph::Graph, slots: u16, most_arguments: u16) -> Option<FrameLayout> {
    let mut extent = graph.raw_start + u32::from(slots) + u32::from(most_arguments);
    if graph.returns_past_a_divorce() {
        // The value waits in that word, over whatever a value or a call had
        // there (`emit::Emitter::divorce_holding`).
        extent = extent.max(graph.first_free_word() + 1);
    }
    (extent <= u32::from(u16::MAX)).then_some(FrameLayout {
        kept: graph.kept_header(),
        own_class: graph.own_class,
        extent,
        rebuilt: graph.rebuilt,
        raw_start: graph.raw_start,
        raw_words: slots,
        passes_at_the_end: true,
        // The compile's caller says otherwise, which knows the heap.
        holds_every_variable: false,
    })
}

/// The most arguments any call the code of `graph` makes lays for its
/// callee, a mirror's leaf among them: one pass over the graph's nodes.
#[cfg(ns_jit)]
fn most_arguments_of_a_call(
    graph: &graph::Graph,
    root: &snapshot::Snapshot,
    tree: &tree::SnapshotTree,
) -> u16 {
    graph
        .blocks
        .iter()
        .flat_map(|block| &block.nodes)
        .filter_map(|node| {
            let graph::Node::Frame {
                scope, instruction, ..
            } = node
            else {
                return None;
            };
            let snapshot = if *scope == graph::ScopeId::ROOT {
                root
            } else {
                tree.snapshot_of(graph.scope(*scope).code_id)
                    .expect("internal: every inlined scope's body is snapshotted")
            };
            if let snapshot::SnapshotInstruction::SendMirror { .. } = instruction {
                let (_, sources) = instruction.argument_slots()?;
                return Some(crate::heap::register_number(sources.len()));
            }
            crate::jit::sends::call_slots_of(&snapshot.facts, instruction)
                .map(|slots| slots.argument_count)
        })
        .max()
        .unwrap_or(0)
}

/// A listing's positions of `code`: each recorded at a label of
/// `emitted`, its scope numbered by `numbers`, and each start of code out
/// of line the macro assembler laid out, `out_of_line`, by offset. Where
/// two fall at one offset the later holds, since the earlier lowers no
/// byte, and a position the code before it lowers too is left out.
#[cfg(ns_jit)]
fn listed_positions(
    code: &ns_assembler::Assembled,
    emitted: &[(ns_assembler::Label, emit::EmittedPosition)],
    out_of_line: &[u32],
    numbers: &[Option<u32>],
) -> Vec<(u32, crate::trace_events::Position)> {
    use crate::trace_events::Position;

    let mut all: Vec<(u32, Position)> = emitted
        .iter()
        .map(|(label, position)| {
            let offset =
                code.label_offsets[label.index()].expect("internal: a position's label is bound");
            let position = position.map_or(Position::OutOfLine, |(scope, program_counter)| {
                let scope =
                    numbers[scope.0 as usize].expect("internal: code lowers only a scope laid out");
                Position::Instruction {
                    scope,
                    program_counter,
                }
            });
            (offset, position)
        })
        .chain(
            out_of_line
                .iter()
                .map(|offset| (*offset, Position::OutOfLine)),
        )
        .collect();
    // Stable: the labels were bound in the order of their offsets, and
    // the macro assembler's code out of line lies past them.
    all.sort_by_key(|(offset, _)| *offset);
    let mut positions: Vec<(u32, Position)> = Vec::with_capacity(all.len());
    for (offset, position) in all {
        if let Some(last) = positions.last_mut()
            && last.0 == offset
        {
            *last = (offset, position);
        } else {
            positions.push((offset, position));
        }
        // A position the one before it repeats changes nothing.
        let length = positions.len();
        if length >= 2 && positions[length - 2].1 == positions[length - 1].1 {
            positions.pop();
        }
    }
    positions
}

/// The arms of every type-case `graph` lays out.
#[cfg(ns_jit)]
fn type_case_arms(graph: &graph::Graph) -> u32 {
    graph
        .blocks
        .iter()
        .map(|block| match &block.end {
            graph::End::TypeCase { arms, .. } => u32::try_from(arms.len()).unwrap_or(u32::MAX),
            _ => 0,
        })
        .fold(0, u32::saturating_add)
}

/// Whether `graph` lays out code for each of its scopes, by its index:
/// the root always, an inlined scope only where some block holds its
/// instructions. A scope the plan made whose site the graph sends instead
/// -- a lexical send past depth 0, an arm the graph does not express --
/// is no scope of the copy: it has no interrupt point, and the copy
/// relies on its body no more than on any send's.
#[cfg(ns_jit)]
fn laid_out_scopes(graph: &graph::Graph) -> Vec<bool> {
    let mut laid_out = vec![false; graph.scopes.len()];
    if let Some(root) = laid_out.first_mut() {
        *root = true;
    }
    for block in &graph.blocks {
        laid_out[block.scope.0 as usize] = true;
    }
    laid_out
}

/// Every block `plan` eliminates, by its `EliminatedId`
/// (`emit::EliminatedBlock`): its body and its home.
#[cfg(ns_jit)]
fn eliminated_blocks(
    plan: &plan::InliningPlan,
    tree: &tree::SnapshotTree,
) -> Vec<emit::EliminatedBlock> {
    let mut eliminated: Vec<(plan::EliminatedId, emit::EliminatedBlock)> = plan
        .blocks
        .iter()
        .filter_map(|((home, program_counter), planned)| {
            let plan::BlockPlan::Eliminated(id) = planned else {
                return None;
            };
            let snapshot = tree
                .snapshot_of(plan.scopes[home.0 as usize].code_id)
                .expect("internal: the tree holds every planned scope's snapshot");
            let snapshot::SnapshotInstruction::MakeClosure { block, .. } =
                &snapshot.instructions[*program_counter as usize]
            else {
                panic!("internal: an eliminated block is a `MakeClosure`'s");
            };
            Some((
                *id,
                emit::EliminatedBlock {
                    code_id: *block,
                    home: *home,
                },
            ))
        })
        .collect();
    eliminated.sort_unstable_by_key(|(id, _)| *id);
    debug_assert!(
        eliminated
            .iter()
            .enumerate()
            .all(|(index, (id, _))| id.0 as usize == index),
        "internal: the eliminated blocks are numbered from 0 without a gap"
    );
    eliminated.into_iter().map(|(_, block)| block).collect()
}

/// What the code `graph` lays out relied on (`emit::ReliedOn`): the
/// guards its type-cases test, the applications its arms always inlined
/// were decided for, of every inlined scope `laid_out` says it lays out
/// the receiver's and entered applications `plan` customized it to and
/// its body, as `scopes` emitted it -- a block's scope among them -- and
/// the body of every block it eliminated, `eliminated`, whose closure an
/// exit makes.
#[cfg(ns_jit)]
fn relied_on(
    plan: &plan::InliningPlan,
    graph: &graph::Graph,
    scopes: &[emit::EmittedScope<'_>],
    laid_out: &[bool],
    eliminated: &[emit::EliminatedBlock],
) -> emit::ReliedOn {
    let mut relied_on = emit::ReliedOn::default();
    for block in &graph.blocks {
        if let graph::End::TypeCase { arms, .. } = &block.end {
            for (guard, _) in arms {
                if !relied_on.guards.contains(guard) {
                    relied_on.guards.push(*guard);
                }
            }
        }
    }
    // A field an accessor's node addresses is its arm's application's.
    for application in &graph.arm_applications {
        if !relied_on.applications.contains(application) {
            relied_on.applications.push(*application);
        }
    }
    for (index, scope_plan) in plan.scopes.iter().enumerate().skip(1) {
        if !laid_out[index] {
            continue;
        }
        for application in [scope_plan.receiver, scope_plan.entered]
            .into_iter()
            .flatten()
        {
            if !relied_on.applications.contains(&application) {
                relied_on.applications.push(application);
            }
        }
        let body = scopes[index].snapshot.code_id;
        if !relied_on.bodies.contains(&body) {
            relied_on.bodies.push(body);
        }
    }
    for block in eliminated {
        if !relied_on.bodies.contains(&block.code_id) {
            relied_on.bodies.push(block.code_id);
        }
    }
    relied_on
}

/// The snapshot of a method of `instructions`, none of which makes a
/// closure, with registers to spare: the hand-written bodies the passes'
/// tests compile. Its own registers begin at 14, past its header.
#[cfg(test)]
pub(crate) fn test_snapshot(instructions: Vec<crate::bytecode::Instruction>) -> snapshot::Snapshot {
    test_snapshot_with_arguments(instructions, 0)
}

/// How many arguments a hand-written body takes that numbers its registers
/// from 0 on: below the header, where its caller wrote each one it reads.
#[cfg(test)]
pub(crate) const LOW: u16 = 14;

/// `test_snapshot` of a method taking `argument_count` arguments.
#[cfg(test)]
pub(crate) fn test_snapshot_with_arguments(
    instructions: Vec<crate::bytecode::Instruction>,
    argument_count: u16,
) -> snapshot::Snapshot {
    test_snapshot_within(30, instructions, argument_count)
}

/// `test_snapshot_with_arguments` of a body of `register_count` registers.
#[cfg(test)]
pub(crate) fn test_snapshot_within(
    register_count: u16,
    instructions: Vec<crate::bytecode::Instruction>,
    argument_count: u16,
) -> snapshot::Snapshot {
    let code = crate::bytecode::CompiledCode::new(
        crate::bytecode::CodeKind::Method,
        instructions,
        argument_count,
        register_count,
        0,
        Vec::new(),
        ns_syntax::Span::new(0, 0),
    );
    test_snapshot_of(&code)
}

/// The snapshot of `code`, no site of which has run.
#[cfg(test)]
pub(crate) fn test_snapshot_of(code: &crate::bytecode::CompiledCode) -> snapshot::Snapshot {
    let (dead, nilled) = snapshot::dead_sets_of(
        code,
        false,
        &crate::bytecode::leftovers::KeptSets::default(),
        &mut crate::jit::optimizing::snapshot::RangesLeft::of_a_compile(),
    )
    .expect("a compiled body is snapshotted");
    snapshot::Snapshot {
        code_id: crate::heap::CodeId::from_raw(0),
        facts: snapshot::BodyFacts::of_code(code),
        feedback_base: crate::interpreter::inline_cache::FeedbackBase::NOT_ASSIGNED,
        instructions: code
            .instructions()
            .iter()
            .map(|instruction| {
                snapshot::SnapshotInstruction::of_unclosed(instruction).expect("no closure")
            })
            .collect(),
        dead,
        nilled,
        #[cfg(ns_jit)]
        evidence: snapshot::evidence_of(code, false),
        inlined_lifetimes: code.inlined_lifetimes.clone(),
        entries_trapped: Vec::new(),
        arrivals: Vec::new(),
        fallback_taken: vec![false; code.instructions().len()],
        sites: vec![None; code.instructions().len()],
        customization: None,
        #[cfg(ns_jit)]
        own_class: graph::OwnClass::Held,
        literal_rows: Vec::new(),
    }
}

/// Fails where an instruction of `snapshot` names a register its frame's
/// header takes (`bytecode::HEADER_REGISTERS`), as no lowering makes one:
/// what holds a hand-written body among the sweeps' to a body a compiler
/// could have made.
#[cfg(test)]
fn assert_names_no_header_word(snapshot: &snapshot::Snapshot) {
    let first = snapshot.facts.argument_count;
    let header = first..first.saturating_add(crate::bytecode::HEADER_REGISTERS);
    for (index, instruction) in snapshot.instructions.iter().enumerate() {
        let slots = instruction
            .argument_slots()
            .into_iter()
            .flat_map(|(base, sources)| (base..).take(sources.len().max(1)));
        for register in instruction
            .registers_read()
            .into_iter()
            .chain(instruction.register_written())
            .chain(slots)
        {
            assert!(
                !header.contains(&register),
                "instruction {index} of the body {:?} names r{register}, a word of its header",
                snapshot.code_id
            );
        }
    }
}

/// Records every site `snapshot`'s speculations rest on as never run, so
/// that under `Speculation::Traps` each is a guard: the passes' tests
/// build every trap the corpus can have.
#[cfg(test)]
pub(crate) fn unrun_every_site(snapshot: &mut snapshot::Snapshot) {
    for facts in snapshot.sites.iter_mut().flatten() {
        facts.executed = false;
        facts.trapped = false;
        facts.declined = false;
    }
}

/// Records the site the speculation of `snapshot`'s instruction at
/// `index` rests on as `site`, never run.
#[cfg(test)]
pub(crate) fn unrun_site(snapshot: &mut snapshot::Snapshot, index: usize, site: u32) {
    snapshot.sites[index] = Some(snapshot::SiteFacts {
        site,
        executed: false,
        trapped: false,
        declined: false,
    });
}

/// `receiver new: argument` into `destination`, a send for the passes'
/// tests, its argument placed past every register they name, which the
/// callee's frame leaves as they were.
#[cfg(test)]
pub(crate) fn test_send(
    receiver: u16,
    argument: u16,
    destination: u16,
) -> crate::bytecode::Instruction {
    test_send_placed(28, receiver, argument, destination)
}

/// `test_send` with its argument placed at `placed`.
#[cfg(test)]
pub(crate) fn test_send_placed(
    placed: u16,
    receiver: u16,
    argument: u16,
    destination: u16,
) -> crate::bytecode::Instruction {
    crate::bytecode::Instruction::SendPublic {
        selector: crate::Symbol::NEW,
        receiver_register: receiver,
        argument_base: placed,
        argument_sources: vec![argument],
        destination,
        call_site: crate::bytecode::CallSite { number: 0 },
    }
}

/// Records the site of `snapshot`'s instruction at `index` as `site`, run
/// and never trapped: a send the plan may inline.
#[cfg(test)]
pub(crate) fn ran_site(snapshot: &mut snapshot::Snapshot, index: usize, site: u32) {
    snapshot.sites[index] = Some(snapshot::SiteFacts {
        site,
        executed: true,
        trapped: false,
        declined: false,
    });
}

/// What a cache entry of the passes' tests records of a receiver: the
/// guard `guard`, of the application `application`, whose own slots
/// start at `own_slot_base` at its own level and its superclass's -- the
/// same application again, so that a `super` send of one of its methods
/// finds a cached arm.
#[cfg(test)]
pub(crate) fn test_receiver(
    guard: u32,
    application: u32,
    own_slot_base: u32,
) -> tree::ReceiverFacts {
    let application = crate::heap::ApplicationIndex::from_raw(application);
    tree::ReceiverFacts {
        dispatch_id: crate::mixin::DispatchId::from_counter(
            crate::mixin::DispatchId::FIRST_MINTED + guard,
        ),
        application,
        applications: vec![application, application],
        own_slot_bases: vec![own_slot_base, own_slot_base],
        small_integer: false,
        float: false,
        constant: false,
    }
}

/// A site of `test_tree`: its body's code id, its number and its arms.
#[cfg(test)]
pub(crate) type TestSite = (
    crate::heap::CodeId,
    u32,
    Vec<(tree::ReceiverFacts, tree::CalleeFacts)>,
);

/// The tree of `root` whose sites hold `sites` -- each the body's code
/// id, the site's number and its arms -- over the method bodies
/// `callees`, as the passes' tests make one by hand.
#[cfg(test)]
pub(crate) fn test_tree(
    root: snapshot::Snapshot,
    sites: Vec<TestSite>,
    callees: Vec<snapshot::Snapshot>,
) -> tree::SnapshotTree {
    tree::SnapshotTree {
        root_named: tree::named_of_snapshot(&root),
        root,
        sites: sites
            .into_iter()
            .map(|(code_id, site, arms)| {
                (
                    (code_id, site),
                    tree::SiteCandidates {
                        site,
                        megamorphic: false,
                        private: false,
                        arms,
                    },
                )
            })
            .collect(),
        blocks: std::collections::HashMap::new(),
        callees: callees
            .into_iter()
            .map(|callee| (callee.code_id, std::sync::Arc::new(callee)))
            .collect(),
        budgets: std::collections::HashMap::new(),
        root_receiver: None,
        root_entered: None,
        left: snapshot::RangesLeft::of_a_compile(),
    }
}

/// The tree of `selector`'s body on the instance side of the class
/// `source` declares, taken after one run of its `run`, so that the
/// caches hold that run's feedback.
#[cfg(test)]
pub(crate) fn tree_of_run(source: &str, selector: &str) -> tree::SnapshotTree {
    tree_of_run_within(source, selector, &plan::Limits::STANDARD)
}

/// `tree_of_run`, holding the callees `limits` lets a plan inline.
#[cfg(test)]
pub(crate) fn tree_of_run_within(
    source: &str,
    selector: &str,
    limits: &plan::Limits,
) -> tree::SnapshotTree {
    use crate::interpreter::inline_cache::MethodSide;
    use crate::{HostResult, HostSignal, Interpreter, Lowering, Root, SourceOrigin, Symbol};

    fn expect_ok(result: HostResult, what: &str) -> Root {
        match result {
            Ok(root) => root,
            Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
            Err(HostSignal::Error(error)) => {
                panic!("{what}: unexpected Newspeak error: {}", error.message)
            }
        }
    }

    let module = ns_syntax::parse(source).expect("parse");
    let resolved = crate::resolve(module, source.into(), SourceOrigin::File("tree.ns".into()))
        .unwrap_or_else(|_| panic!("the module resolves"));
    let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
    // The run's feedback is what the tree reads: the stress mode `CLEAR_CACHES`
    // would vacate it at the run's safepoints.
    #[cfg(debug_assertions)]
    interpreter.set_stress(crate::StressMode::ClearCaches, false);
    // A body the stress mode `PATCH_STATEMENTS` patched is neither optimized
    // nor inlined, and its baseline code exits at every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(crate::StressMode::PatchStatements, false);
    // The stress modes that optimize a body at its first spend compile it
    // before its sites ran: that copy traps, and a site that trapped keeps its
    // fallback send, a call the program does not lead to.
    interpreter.set_stress(crate::StressMode::OptimizeEarly, false);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    interpreter.enter(|mutator| {
        let code = crate::interpreter::method_code(
            mutator,
            &class,
            MethodSide::Instance,
            Symbol::intern(selector),
        )
        .expect("the method");
        let base = mutator.caches.known_base(&code).expect("it ran");
        tree::SnapshotTree::take(
            &code,
            &mut mutator.heap,
            &mutator.caches,
            base,
            None,
            limits,
        )
        .expect("a compiled body is snapshotted")
    })
}

/// A tree over every body of `corpus_of_bodies()` as its root, with
/// synthetic feedback: each send of each body walked a site whose cache
/// recorded a callee of the corpus that takes as many arguments -- one,
/// or for a third of the sites two, and for a fifth of those of at most
/// two arguments two arms always inlined beside them: a unary one's slot
/// getter and `class` or a lazy slot's getter, a one-argument one's
/// setter and `==` or an `Array`'s `at:` and a `SmallInteger`'s `+`, each
/// pair for half of them, and a two-argument one's `at:put:` of an
/// `Array` and of a `ByteArray` -- each arm of a site a guard's of its
/// own, all of one application, so that a `super` or lexical send in an
/// inlined scope is taken without a test; a `value`-family send a
/// closure's leaf, as a send to a block records it, every block a walked
/// body makes walked as a callee is; and a fourteenth of the sites left
/// never run, in the root and in every body walked, so that a copy that
/// speculates traps there. Walked from the root three callees deep. The
/// inlining passes' sweeps hold every scope, return, type-case and trap
/// such trees make to their checks.
///
/// Which sites those are and which callees each has is drawn from the
/// content of the bodies (`corpus`), so the shares hold on average, a run
/// under any stress mode sees the same trees, and a commit that changes a
/// body changes only the trees that hold it.
#[cfg(test)]
pub(crate) fn inlining_corpus() -> Vec<tree::SnapshotTree> {
    inlining_corpus_over(&corpus_of_bodies())
}

/// `inlining_corpus` over `bodies`, each block before the body that makes
/// it.
#[cfg(test)]
fn inlining_corpus_over(bodies: &[snapshot::Snapshot]) -> Vec<tree::SnapshotTree> {
    use std::collections::{HashMap, HashSet};

    use crate::builtins::primitive::{
        BlockPrimitive, BytePrimitive, CollectionPrimitive, IntegerPrimitive, ObjectPrimitive,
        Primitive,
    };
    use crate::bytecode::CodeKind;

    // The mark of a `value`-family send, whose one arm is a closure's leaf.
    const BLOCK_VALUE: u16 = u16::MAX;
    use crate::heap::CodeId;
    use crate::mixin::AccessorKind;
    use snapshot::Snapshot;
    use tree::CalleeFacts;

    // A lazy slot's getter, its own slot 0 filled with 1 when empty: a
    // callee the plan always inlines as a load and a test.
    let mut lazy_getter = test_snapshot(vec![
        crate::bytecode::Instruction::ReturnSlotIfFilled { own_index: 0 },
        crate::bytecode::Instruction::LoadLiteral {
            destination: crate::bytecode::HEADER_REGISTERS,
            literal: crate::bytecode::Literal::SmallInteger(1),
        },
        crate::bytecode::Instruction::InitializeSlot {
            source: crate::bytecode::HEADER_REGISTERS,
            own_index: 0,
        },
        crate::bytecode::Instruction::Return {
            register: crate::bytecode::HEADER_REGISTERS,
        },
    ]);
    lazy_getter.code_id = CodeId::from_raw(u32::MAX - 1);
    for body in bodies.iter().chain([&lazy_getter]) {
        assert_names_no_header_word(body);
    }
    let by_id: HashMap<CodeId, &Snapshot> =
        bodies.iter().map(|body| (body.code_id, body)).collect();
    let contents = corpus::contents_of(bodies);
    let mut methods: HashMap<u16, corpus::Pool> = HashMap::new();
    for body in bodies {
        if body.facts.kind == CodeKind::Method {
            methods
                .entry(body.facts.argument_count)
                .or_default()
                .add(contents[&body.code_id], body.code_id);
        }
    }
    // Each body's sends, each with the callees its synthetic cache
    // recorded, and the body with those sites run.
    let feed = |body: &Snapshot| {
        let mut fed = body.clone();
        let mut sites = Vec::new();
        for (index, instruction) in body.instructions.iter().enumerate() {
            let Some((_, sources)) = instruction.argument_slots() else {
                continue;
            };
            let Some(facts) = body.sites[index] else {
                continue;
            };
            if matches!(
                instruction,
                snapshot::SnapshotInstruction::SendMirror { .. }
                    | snapshot::SnapshotInstruction::InitializeSuperclass { .. }
                    | snapshot::SnapshotInstruction::InitializeAppliedLevel { .. }
            ) {
                continue;
            }
            let draw = corpus::SiteDraw::of_send(contents[&body.code_id], index);
            if draw.is_never_run() {
                // Whatever rests on the site: an integer operation whose
                // fallback this send is has the same record of it.
                for resting in 0..fed.sites.len() {
                    if fed.sites[resting].is_some_and(|resting| resting.site == facts.site) {
                        unrun_site(&mut fed, resting, facts.site);
                    }
                }
                continue;
            }
            let arity = u16::try_from(sources.len()).expect("a send's arguments fit a u16");
            // A `value`-family send reached a closure's leaf, as every send
            // of one to a block records it: the plan inlines the block
            // where the receiver can only be one the body makes.
            let block_value = matches!(
                instruction,
                snapshot::SnapshotInstruction::SendPublic { selector, .. }
                    if ["value", "value:", "value:value:", "value:value:value:"]
                        .contains(&selector.as_str())
            );
            if block_value {
                ran_site(&mut fed, index, facts.site);
                sites.push((facts.site, Vec::new(), Some((BLOCK_VALUE, false))));
                continue;
            }
            let Some(pool) = methods.get(&arity) else {
                continue;
            };
            ran_site(&mut fed, index, facts.site);
            sites.push((
                facts.site,
                draw.callees(pool),
                draw.arms_always_inlined().map(|first| (arity, first)),
            ));
        }
        (fed, sites)
    };
    // Drawn once a body: most trees name most callees again.
    let fed_bodies: HashMap<CodeId, _> = bodies
        .iter()
        .map(|body| (body.code_id, feed(body)))
        .collect();
    let fed = |body: &Snapshot| fed_bodies[&body.code_id].clone();
    bodies
        .iter()
        .map(|root| {
            let (fed_root, root_sites) = fed(root);
            let mut tree_sites = Vec::new();
            let mut callees: Vec<Snapshot> = Vec::new();
            let mut walked: HashSet<CodeId> = HashSet::from([root.code_id]);
            let mut pending = vec![(root.code_id, root_sites, 0)];
            let mut blocks = HashMap::new();
            while let Some((code_id, sites, depth)) = pending.pop() {
                // Its blocks, walked as its own sends are.
                for instruction in &by_id[&code_id].instructions {
                    if let snapshot::SnapshotInstruction::MakeClosure { block, .. } = instruction
                        && walked.insert(*block)
                    {
                        let (fed_block, block_sites) = fed(by_id[block]);
                        blocks.insert(*block, fed_block);
                        pending.push((*block, block_sites, depth));
                    }
                }
                for (site, arms, accessor) in sites {
                    let mut facts = Vec::new();
                    for (turn, callee) in (0_u32..).zip(&arms) {
                        let (fed_callee, callee_sites) = fed(by_id[callee]);
                        if depth < 3 && walked.insert(*callee) {
                            pending.push((*callee, callee_sites, depth + 1));
                            callees.push(fed_callee.clone());
                        }
                        facts.push((
                            test_receiver(corpus::guard_of(contents[callee], turn), 0, 2),
                            CalleeFacts::Method {
                                snapshot: std::sync::Arc::new(fed_callee),
                                level: 0,
                            },
                        ));
                    }
                    let slot = |kind| CalleeFacts::Slot {
                        field: 2,
                        kind,
                        level: crate::heap::ApplicationIndex::from_raw(0),
                    };
                    let always = match accessor {
                        Some((BLOCK_VALUE, _)) => vec![CalleeFacts::Primitive(Primitive::Block(
                            BlockPrimitive::Value,
                        ))],
                        Some((0, true)) => vec![
                            slot(AccessorKind::Getter),
                            CalleeFacts::Primitive(Primitive::Object(ObjectPrimitive::Class)),
                        ],
                        Some((0, false)) => vec![
                            slot(AccessorKind::Getter),
                            CalleeFacts::Method {
                                snapshot: std::sync::Arc::new(lazy_getter.clone()),
                                level: 0,
                            },
                        ],
                        Some((1, true)) => vec![
                            slot(AccessorKind::Setter),
                            CalleeFacts::Primitive(Primitive::Object(ObjectPrimitive::Identical)),
                        ],
                        Some((1, false)) => vec![
                            CalleeFacts::Primitive(Primitive::Collection(
                                CollectionPrimitive::ElementAt,
                            )),
                            CalleeFacts::Primitive(Primitive::Integer(IntegerPrimitive::Add)),
                        ],
                        Some((2, _)) => vec![
                            CalleeFacts::Primitive(Primitive::Collection(
                                CollectionPrimitive::ElementAtPut,
                            )),
                            CalleeFacts::Primitive(Primitive::Bytes(BytePrimitive::ElementAtPut)),
                        ],
                        _ => Vec::new(),
                    };
                    for (turn, callee) in (0_u32..).zip(always) {
                        facts.push((
                            test_receiver(corpus::guard_of(contents[&code_id], 2 + turn), 0, 2),
                            callee,
                        ));
                    }
                    tree_sites.push((code_id, site, facts));
                }
            }
            // An arm whose callee lies past the walk is snapshotted but not
            // walked: the plan takes it, and its own sends read as run with no
            // callee recorded, so they are sent, but for those left never run.
            for (_, _, arms) in &tree_sites {
                for (_, callee) in arms {
                    if let CalleeFacts::Method { snapshot, .. } = callee
                        && walked.insert(snapshot.code_id)
                    {
                        callees.push((**snapshot).clone());
                    }
                }
            }
            let mut tree = test_tree(fed_root, tree_sites, callees);
            tree.blocks = blocks;
            tree
        })
        .collect()
}

/// The limits the inlining sweeps plan under: room for more of the
/// corpus's callees than the standard method limit leaves, under the
/// standard compile limit.
#[cfg(test)]
pub(crate) const SWEEP_LIMITS: plan::Limits = plan::Limits {
    method: 200,
    ..plan::Limits::STANDARD
};

/// The snapshot of every method and block body of the modules under
/// `goldens/runtime/jit/`, compiled with the optimized lowering: the
/// bodies the optimizing compiler's tests hold each of its passes to.
#[cfg(test)]
pub(crate) fn corpus_of_bodies() -> Vec<snapshot::Snapshot> {
    use std::path::Path;
    use std::rc::Rc;

    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../goldens/runtime/jit");
    let mut files: Vec<_> = std::fs::read_dir(&directory)
        .expect("the JIT's goldens")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ns"))
        .collect();
    files.sort();
    let modules: Vec<_> = files
        .iter()
        .map(|file| {
            let source = std::fs::read_to_string(file).expect("readable");
            let module = ns_syntax::parse(&source).expect("a JIT golden parses");
            let resolved = crate::resolve(
                module,
                Rc::from(source.as_str()),
                crate::SourceOrigin::File(file.clone()),
            )
            .unwrap_or_else(|_| panic!("{} resolves", file.display()));
            Rc::new(resolved)
        })
        .collect();
    snapshots_of(&modules)
}

/// The snapshot of every method and block body of the shipped core
/// library, compiled with the optimized lowering: the only bodies that
/// hold mirror sends.
#[cfg(test)]
pub(crate) fn shipped_bodies() -> Vec<snapshot::Snapshot> {
    use crate::interpreter::core_library;
    let mut modules = vec![crate::interpreter::kernel::resolved_kernel()];
    for shipped in core_library::SHIPPED_MODULES {
        modules.push(core_library::resolved_shipped_module(shipped.name));
    }
    snapshots_of(&modules)
}

/// The snapshot of every body `modules` compile to under the optimized
/// lowering, closures' blocks included.
#[cfg(test)]
fn snapshots_of(modules: &[std::rc::Rc<crate::ResolvedModule>]) -> Vec<snapshot::Snapshot> {
    use crate::interpreter::inline_cache::FeedbackBase;

    let mut interpreter = crate::Interpreter::bootstrap_with(crate::Lowering::Optimized);
    let bodies = bodies_of(&mut interpreter, modules);
    interpreter.enter(|mutator| {
        bodies
            .iter()
            .map(|code| {
                snapshot::Snapshot::take(
                    code,
                    &mut mutator.heap,
                    &mutator.caches,
                    FeedbackBase::NOT_ASSIGNED,
                    None,
                    &mut crate::jit::optimizing::snapshot::RangesLeft::of_a_compile(),
                )
                .expect("a compiled body is snapshotted")
            })
            .collect()
    })
}

/// Every body `modules` compile to in `interpreter`, closures' blocks
/// included, each block before the body that makes it, and a mixin's
/// methods by their selectors' text: its table's own order follows the
/// numbers the selectors were interned under.
#[cfg(test)]
fn bodies_of(
    interpreter: &mut crate::Interpreter,
    modules: &[std::rc::Rc<crate::ResolvedModule>],
) -> Vec<std::rc::Rc<crate::bytecode::CompiledCode>> {
    use std::rc::Rc;

    use crate::bytecode::{CompiledCode, Instruction};
    use crate::mixin::{MethodEntry, Mixin};

    fn collect(code: &Rc<CompiledCode>, into: &mut Vec<Rc<CompiledCode>>) {
        // A block several bodies make is one body.
        if into.iter().any(|body| Rc::ptr_eq(body, code)) {
            return;
        }
        for instruction in code.instructions() {
            if let Instruction::MakeClosure { code: block, .. } = instruction {
                collect(&block, into);
            }
        }
        into.push(Rc::clone(code));
    }

    fn collect_mixin(mixin: &Rc<Mixin>, into: &mut Vec<Rc<CompiledCode>>) {
        let mut methods: Vec<_> = mixin.methods.iter().collect();
        methods.sort_unstable_by_key(|(selector, _)| selector.as_str());
        for (_, entry) in methods {
            match entry {
                MethodEntry::Compiled(method) => collect(&method.code, into),
                MethodEntry::Factory(factory) => collect(&factory.code, into),
                MethodEntry::SlotAccessor(_) | MethodEntry::Primitive(_) => {}
            }
        }
        for code in [
            &mixin.initializer_code,
            &mixin.own_initializer_code,
            &mixin.standalone_initializer_code,
        ]
        .into_iter()
        .flatten()
        .chain(&mixin.clause_codes)
        {
            collect(code, into);
        }
        if let Some(class_side) = &mixin.class_side {
            collect_mixin(class_side, into);
        }
        for nested in mixin.declared_nested().iter() {
            collect_mixin(nested, into);
        }
    }

    let mut bodies = Vec::new();
    for module in modules {
        collect_mixin(&interpreter.compile_module(module), &mut bodies);
    }
    bodies
}

#[cfg(all(test, ns_jit))]
mod tests {
    #[cfg(debug_assertions)]
    use crate::StressMode;
    use indoc::{formatdoc, indoc};

    use super::allocate::Move;
    use super::graph::Node;
    use crate::interpreter::inline_cache::MethodSide;
    use crate::{HostResult, HostSignal, Interpreter, Lowering, Root, SourceOrigin, Symbol};

    fn expect_ok(result: HostResult, what: &str) -> Root {
        match result {
            Ok(root) => root,
            Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
            Err(HostSignal::Error(error)) => {
                panic!("{what}: unexpected Newspeak error: {}", error.message)
            }
        }
    }

    /// A frame whose registers and slots just fit the words a place can name
    /// is refused where the arguments of its calls no longer do.
    // spec: vm.machine.raw-area
    #[test]
    fn a_frame_whose_calls_arguments_end_past_the_last_word_is_refused() {
        let widest = u32::from(u16::MAX);
        let scope = super::graph::GraphScope::alone(0);
        let mut graph = super::graph::Graph::with_scopes(Vec::new(), vec![scope]);
        graph.raw_start = widest - 5;
        let fits = super::frame_layout(&graph, 3, 2).expect("it fits");
        assert_eq!(
            (fits.extent, fits.callee_register(2)),
            (widest, Some(widest - 2))
        );
        assert_eq!(super::frame_layout(&graph, 3, 3), None);
    }

    /// Mandelbrot's escape loop: every operation but the counter's is on
    /// `Float`s, whose `IntegerBinary` fast path fails at every pass.
    const ESCAPE: &str = indoc! {"
        class Escape = () (
          public run = (
            |
              real
              imaginary
              realSquared
              imaginarySquared
              iteration
              notDone
            |
            real:: 0.0.
            imaginary:: 0.0.
            realSquared:: 0.0.
            imaginarySquared:: 0.0.
            iteration:: 0.
            notDone:: true.
            [notDone and: [iteration < 50]] whileTrue: [
              real:: realSquared - imaginarySquared + 0.25.
              imaginary:: 2.0 * real * imaginary + 0.5.
              realSquared:: real * real.
              imaginarySquared:: imaginary * imaginary.
              realSquared + imaginarySquared > 4.0 ifTrue: [notDone:: false].
              iteration:: iteration + 1.
            ].
            ^iteration
          )
        )
    "};

    /// With the caches' feedback of a run, every float operation of the
    /// escape loop is its send alone: no value is read again from its slot but
    /// on the way back from one of the counter's fallbacks, and each is stored
    /// once at most, however many sends it lives across.
    // spec: vm.machine.registers-held-between-frame-nodes
    #[test]
    fn the_escape_loop_sends_its_float_operations_with_nothing_stored_or_reloaded_around_them() {
        let module = ns_syntax::parse(ESCAPE).expect("parse");
        let resolved = crate::resolve(
            module,
            ESCAPE.into(),
            SourceOrigin::File("escape.ns".into()),
        )
        .unwrap_or_else(|_| panic!("the escape loop resolves"));
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Optimized);
        // The run's feedback is what the snapshot reads: the stress mode
        // `CLEAR_CACHES` would vacate it at the run's safepoints.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::ClearCaches, false);
        // A body the stress mode `PATCH_STATEMENTS` patched is neither
        // optimized nor inlined, and its baseline code exits at every
        // statement.
        #[cfg(debug_assertions)]
        interpreter.set_stress(StressMode::PatchStatements, false);
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        let snapshot = interpreter.enter(|mutator| {
            let code = crate::interpreter::method_code(
                mutator,
                &class,
                MethodSide::Instance,
                Symbol::intern("run"),
            )
            .expect("the method");
            let base = mutator.caches.known_base(&code).expect("it ran");
            super::snapshot::Snapshot::take(
                &code,
                &mut mutator.heap,
                &mutator.caches,
                base,
                None,
                &mut crate::jit::optimizing::snapshot::RangesLeft::of_a_compile(),
            )
            .expect("a compiled body is snapshotted")
        });
        let taken = snapshot
            .fallback_taken
            .iter()
            .filter(|taken| **taken)
            .count();
        assert_eq!(taken, 9, "the nine float operations, not the counter's two");
        let graph = super::build::build(&snapshot, super::Speculation::Traps);
        let integer_paths = graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .filter(|node| matches!(node, Node::IntegerBinary { .. }))
            .count();
        assert_eq!(integer_paths, 2, "`iteration < 50` and `iteration + 1`");
        let roles =
            crate::jit::macro_assembler::Roles::of_abi(crate::jit::macro_assembler::Abi::host());
        let (allocation, _) =
            super::metadata::allocate_and_describe(&graph, &roles).expect("a map names every slot");
        let fallback_ways: Vec<u32> = graph
            .blocks
            .iter()
            .flat_map(|block| &block.nodes)
            .filter_map(|node| match node {
                Node::IntegerBinary {
                    fallback: Some(fallback),
                    ..
                } => Some(allocation.positions.end_definition(*fallback)),
                _ => None,
            })
            .collect();
        let last_send = (allocation.points.iter())
            .filter(|point| matches!(point.kind, super::liveness::PointKind::Frame { .. }))
            .map(|point| point.position)
            .max()
            .expect("the loop sends");
        // Every operand of a send but the counter's lies in its slot or is a
        // constant, where the send's template reads it.
        let mut stored: std::collections::HashMap<super::graph::ValueId, usize> =
            std::collections::HashMap::new();
        for (position, moves) in &allocation.moves {
            for each in moves {
                match each {
                    // Past the sends the counter is stepped in a machine
                    // register, and the flag goes round the loop through a
                    // merge.
                    Move::LoadWord { .. } => assert!(
                        fallback_ways.contains(position) || *position > last_send,
                        "a value is read again at {position}: {each:?}"
                    ),
                    Move::StoreWord { value, .. } => *stored.entry(*value).or_default() += 1,
                    _ => {}
                }
            }
        }
        assert!(stored.values().all(|times| *times == 1), "{stored:?}");
    }

    /// The role a body's own frame is compiled in, by its kind.
    fn role_of(snapshot: &super::snapshot::Snapshot) -> crate::jit::baseline::BodyRole {
        use crate::bytecode::CodeKind;
        use crate::jit::baseline::BodyRole;

        match snapshot.facts.kind {
            CodeKind::Method => BodyRole::Method,
            CodeKind::Block => BodyRole::Block,
            CodeKind::Initializer => BodyRole::Initializer,
            CodeKind::SuperclassClause => BodyRole::EnteredOnly,
        }
    }

    /// A `Float` that two registers keep for blocks alone, one of them a slot of
    /// two activations, may be dropped from either while the other holds it. A
    /// frame enters there all the same, each register a value of its own.
    // spec: vm.machine.switch-into-optimized-code
    #[test]
    fn a_frame_enters_where_two_scopes_retain_a_float() {
        use crate::jit::macro_assembler::{Abi, Roles};

        let tree = super::tree_of_run(A_FLOAT_TWO_SCOPES_HOLD, "run:");
        let plan = super::plan::plan(&tree, super::Speculation::Traps);
        let mut graph = super::build::build_inlined_copy(&tree, &plan, super::Speculation::Traps)
            .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
        super::represent::choose_representations(&mut graph, super::Speculation::Traps);
        let (allocation, metadata) =
            super::metadata::allocate_and_describe(&graph, &Roles::of_abi(Abi::host()))
                .expect("a map names every slot");
        let entries = super::metadata::entries_where_two_registers_are_kept_for_blocks(
            &graph,
            &allocation,
            &metadata,
        );
        assert!(!entries.is_empty(), "a poll holds such registers");
        assert!(entries.iter().all(|entered| *entered), "{entries:?}");
    }

    /// A conditional inside a block split at its fallback paths makes the
    /// block's vector where its receiver was no Boolean and jumps into the
    /// block's second copy, whose first send is the one that path runs
    /// (`docs/design/execution.md`, "Splitting a block at its fallback paths").
    /// One that never ran is a trap before the vector is made, and its copy of
    /// the block no code; one that ran is built.
    // spec: vm.machine.fallback-closure-as-interpreter
    #[test]
    fn a_split_block_s_fallback_that_never_ran_is_a_trap() {
        use super::snapshot::SnapshotInstruction;

        let program = |receiver: &str| {
            formatdoc! {"
                class Splitting = Object new (| runner = Runner new. yes = true. |) (
                  class Runner = Object new () (
                    public ifTrue: block = ( ^block value )
                  )
                  public run = (
                    | turn ::= 0. sum ::= 0. |
                    [turn < 20] whileTrue: [
                      | held ::= turn. |
                      {receiver} ifTrue: [held:: held + 1].
                      sum:: sum + held.
                      turn:: turn + 1.
                    ].
                    ^sum
                  )
                )
            "}
        };
        let vectors = |receiver: &str| {
            let tree = super::tree_of_run(&program(receiver), "run");
            let made = (tree.root.instructions.iter())
                .filter(|each| matches!(each, SnapshotInstruction::MakeVector { .. }))
                .count();
            assert_eq!(made, 1, "the fallback path makes the split block's vector");
            let plan = super::plan::plan(&tree, super::Speculation::Traps);
            let graph = super::build::build_inlined_copy(&tree, &plan, super::Speculation::Traps)
                .unwrap_or_else(|refusal| panic!("refused: {refusal:?}"));
            (graph.blocks.iter())
                .flat_map(|block| &block.nodes)
                .filter(|node| {
                    let Node::Frame { instruction, .. } = node else {
                        return false;
                    };
                    matches!(instruction, SnapshotInstruction::MakeVector { .. })
                })
                .count()
        };
        assert_eq!(vectors("yes"), 0);
        assert_eq!(vectors("(turn = 9 ifTrue: [runner] ifFalse: [true])"), 1);
    }

    /// Every byte of a copy that depends on the feedback
    /// base of its body or of a body it inlines lies in a place it lists: one
    /// compiled over a tree of one set of bases and rewritten to another set
    /// is the one compiled there, under every convention.
    // spec: vm.machine.moved-base-rewrites-code
    #[test]
    fn a_copy_rewritten_to_other_bases_is_the_one_compiled_there() {
        use std::sync::Arc;

        use crate::interpreter::FeedbackBase;
        use crate::jit::macro_assembler::{Abi, MacroAssembler};
        use crate::jit::site_places::{self, SitePlaceKind};

        const SLID_BY: u32 = 100_000;
        // A tree of more instructions than this, its bodies' together, is
        // large. Every small tree is compiled, and every tenth large one in
        // the corpus's order: a place depends on its own instruction and its
        // base alone, never on the size of the code around it, and the large
        // trees, a quarter of the corpus, take most of the time.
        const LARGE: usize = 1_000;
        const LARGE_TREES_A_COMPILED_ONE: usize = 10;
        let instructions = |tree: &super::tree::SnapshotTree| {
            let blocks = tree.blocks.values().map(|block| block.instructions.len());
            let callees = tree.callees.values();
            let callees = callees.map(|callee| callee.instructions.len());
            tree.root.instructions.len() + blocks.chain(callees).sum::<usize>()
        };
        // One set of bases whose cells AArch64 names in two additions, and
        // one past 2^24 bytes, whose cells it names through a register.
        const FIRST_BASES: [u32; 2] = [1, 700_000];
        // Every body of the tree from a range of its own, `first` on.
        let at_bases = |tree: &super::tree::SnapshotTree, first: u32| {
            let mut tree = tree.clone();
            let mut bases = (first..).step_by(400).map(FeedbackBase::from_raw);
            let mut next = || bases.next().expect("a base");
            tree.root.feedback_base = next();
            let mut blocks: Vec<_> = tree.blocks.iter_mut().collect();
            blocks.sort_unstable_by_key(|(code_id, _)| code_id.index());
            for (_, block) in blocks {
                block.feedback_base = next();
            }
            let mut callees: Vec<_> = tree.callees.iter_mut().collect();
            callees.sort_unstable_by_key(|(code_id, _)| code_id.index());
            for (_, callee) in callees {
                Arc::make_mut(callee).feedback_base = next();
            }
            tree
        };
        let mut trees = super::inlining_corpus();
        trees.extend(
            super::corpus_of_bodies()
                .into_iter()
                .map(super::tree::SnapshotTree::alone),
        );
        let (mut small, mut large) = (0usize, 0usize);
        trees.retain(|tree| {
            let is_large = instructions(tree) > LARGE;
            let count = if is_large { &mut large } else { &mut small };
            *count += 1;
            !is_large || *count % LARGE_TREES_A_COMPILED_ONE == 1
        });
        assert!(
            small > 0 && large > LARGE_TREES_A_COMPILED_ONE,
            "{small} small trees, {large} large ones"
        );
        let (mut inlined_cells, mut closures) = (0usize, 0usize);
        let mut settings = FIRST_BASES
            .into_iter()
            .flat_map(|first| [Abi::Windows64, Abi::SystemV, Abi::Aapcs64].map(|abi| (first, abi)))
            .cycle();
        // The trees take turns at the conventions and bases: each compiles
        // four times as it is, and thousands of bodies share the shapes.
        for tree in &trees {
            let (first, abi) = settings.next().expect("a cycle");
            let (there, here) = (at_bases(tree, first), at_bases(tree, first + SLID_BY));
            let compiled = |tree: &super::tree::SnapshotTree| {
                let (body, _) = super::compile_tree_explained(
                    tree,
                    MacroAssembler::new(abi),
                    role_of(&tree.root),
                    false,
                    super::Speculation::Traps,
                );
                body.unwrap_or_else(|refusal| panic!("refused: {refusal:?}"))
            };
            let (mut body, expected) = (compiled(&here), compiled(&there));
            assert_eq!(body.site_places, expected.site_places);
            site_places::rewrite(
                abi,
                &mut body.code.bytes,
                &body.site_places,
                |site| site - SLID_BY,
                there.root.feedback_base,
            );
            assert!(body.code.bytes == expected.code.bytes, "{abi:?}");
            let count = |kind| {
                let places = body.site_places.iter();
                places.filter(|place| place.kind == kind).count()
            };
            if body.scopes.iter().skip(1).any(Option::is_some) {
                inlined_cells += count(SitePlaceKind::Cell);
            }
            closures += count(SitePlaceKind::ClosureBase);
        }
        assert!(
            inlined_cells > 0 && closures > 0,
            "{inlined_cells} cells beside inlined scopes, {closures} closures"
        );
    }

    /// `run:`'s loop hands `inner:turns:` its `x`, which the variable `y`
    /// there names too: `x` and `y` are each named by a block of their own
    /// scope by reference and read by nothing else at `inner:turns:`'s
    /// loop.
    const A_FLOAT_TWO_SCOPES_HOLD: &str = indoc! {"
        class Subject = Object new (
          |
            keeper = Keeper new.
            yes = true.
          |
        ) (
          class Keeper = Object new () (
            public ifTrue: block = (
              ^nil.
            )
          )
          public inner: value turns: turns = (
            |
              y ::= value.
              turn ::= 0.
            |
            yes ifTrue: [
              y:: value.
              y
            ].
            [turn < turns] whileTrue: [turn:: turn + 1].
            ^3.
          )
          public middle: value turns: turns = (
            | z ::= value. |
            keeper ifTrue: [
              z:: value.
              z
            ].
            ^self inner: z turns: turns.
          )
          public run: count = (
            |
              x ::= 0.5.
              base ::= 0.5.
              sum ::= 0.
              index ::= 0.
            |
            [index < count] whileTrue: [
              index:: index + 1.
              base:: base + 1.0.
              x:: base * 2.0.
              sum:: sum + (self middle: x turns: 4).
            ].
            ^sum.
          )
          public run = (
            ^run: 50.
          )
        )
    "};
}
