//! Where a frame of a graph stands (`docs/design/execution.md`, "The graph splits
//! where a block shares its variables").
//!
//! One instruction stands in a split graph on several ways, and an instruction,
//! the scope it is of and the way there say something of a frame together alone:
//! the place past a making, described on the way before it, names registers the
//! making wrote as what they held before. So the three are one value
//! (`StandingPlace`), whose parts nobody outside this module puts together. The
//! builder has one of each step it lays out (`Flat::stands_at`), a block keeps
//! that of its first (`Block::stands_at`) and of each (`Block::step_starts`), and
//! whoever needs another asks the block: which instruction an exit runs again at
//! a node, inside a step or at the end, on whose way. The frame there
//! (`Graph::frame_at`), the points and their descriptions take the whole value.

use super::graph::{Block, BlockId, End, Graph, Node, ValueKind};
use super::plan::ScopeId;
use super::ways::SharingWay;

/// Where a frame stands in a graph: at an instruction of a scope, on a way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StandingPlace {
    scope: ScopeId,
    program_counter: u32,
    way: SharingWay,
}

impl StandingPlace {
    /// Where a frame stands before a step laid out on `way`: at the instruction
    /// `at` names, the step's own or, for one that enters an inlined scope, the
    /// send it is inlined at, since the scope's frame is not laid yet. The
    /// builder's `Flat::stands_at` alone asks, which has the step
    /// (`nobody_puts_a_place_together` holds it to that).
    pub(super) fn before_a_step(
        (scope, program_counter): (ScopeId, u32),
        way: SharingWay,
    ) -> StandingPlace {
        StandingPlace {
            scope,
            program_counter,
            way,
        }
    }

    pub(crate) fn scope(self) -> ScopeId {
        self.scope
    }

    pub(crate) fn program_counter(self) -> u32 {
        self.program_counter
    }

    pub(crate) fn way(self) -> SharingWay {
        self.way
    }

    /// The instruction `program_counter` of the body's own scope, in a graph made
    /// by hand, which has one way.
    #[cfg(test)]
    pub(crate) fn by_hand(program_counter: u32) -> StandingPlace {
        StandingPlace::before_a_step((ScopeId::ROOT, program_counter), SharingWay::default())
    }

    /// The same instruction on another way, which a test doctors a graph with.
    #[cfg(all(test, ns_jit, debug_assertions))]
    pub(crate) fn doctored(self, way: SharingWay) -> StandingPlace {
        StandingPlace { way, ..self }
    }
}

impl Block {
    /// The place at the instruction `program_counter` of the block's own scope,
    /// which one of its nodes, or its end, says it is of.
    fn at_own(&self, program_counter: u32) -> StandingPlace {
        StandingPlace {
            scope: self.scope,
            program_counter,
            way: self.stands_at.way,
        }
    }

    /// Whether the block runs `place`'s scope on `place`'s way, so that a frame
    /// that has run the block's every step may stand there.
    pub(crate) fn leads_to(&self, place: StandingPlace) -> bool {
        (self.scope, self.stands_at.way) == (place.scope, place.way)
    }

    /// Where the frame stands at the node at `index`: at the instruction a frame
    /// node is, or an exit of it runs again. `None` for one that has neither.
    ///
    /// A conversion says it itself, since a pass placed it, for a use in another
    /// step or past the block.
    pub(crate) fn place_of_node(&self, index: usize) -> Option<StandingPlace> {
        match &self.nodes[index] {
            Node::FloatToTagged { stands_at, .. } | Node::TaggedToFloat { stands_at, .. } => {
                Some(*stands_at)
            }
            Node::Frame {
                program_counter, ..
            } => Some(self.at_own(*program_counter)),
            node => node
                .trap()
                .map(|program_counter| self.at_own(program_counter)),
        }
    }

    /// Where an exit at `position` of the nodes runs on, and where a conversion
    /// for a use there goes: the step the position lies in, before its first node,
    /// so that no part of the step is done when the exit is taken
    /// (`Block::step_starts`). Before the first step, and in a block made by hand
    /// or by a pass, that is where the frame stands at the top, before every node.
    pub(crate) fn step_at(&self, position: usize) -> (usize, StandingPlace) {
        let begun = self.step_starts.iter().rev();
        let mut begun = begun.filter(|(start, _)| *start <= position);
        begun.next().copied().unwrap_or((0, self.stands_at))
    }

    /// Where an exit at the block's end runs on, on the way out to `successor`,
    /// and where a conversion for it goes.
    ///
    /// Where the end is a step's own -- a jump, a branch, a return, a
    /// type-case, none of which has done anything before control leaves -- that
    /// is the step. Otherwise the last step is done, and past every node the
    /// frame stands where the successor begins, if that is of the block's scope
    /// and way. On another way the block's end is not where that begins: a
    /// register the last step wrote is what it wrote there, and here lies in
    /// its own word. And another scope's begins only where an inlined scope
    /// returns or is entered. The conversion is then made before the last step,
    /// whose exit runs that step again.
    pub(crate) fn exit_at_end(&self, successor: Option<&Block>) -> (usize, StandingPlace) {
        let length = self.nodes.len();
        (successor.map(|successor| successor.stands_at))
            .filter(|next| !self.end_is_step && self.leads_to(*next))
            .map_or_else(|| self.step_at(length), |next| (length, next))
    }
}

impl Graph {
    /// Where the frame stands where `block`'s end traps, whose instruction runs
    /// again, if it does: a send never executed, or a conditional with no third
    /// way whose condition is not known to be a Boolean, which any other value
    /// fails.
    pub(crate) fn end_trap(&self, block: BlockId) -> Option<StandingPlace> {
        let block = self.block(block);
        let program_counter = match block.end {
            End::Trap {
                program_counter, ..
            }
            | End::TypeCase {
                program_counter,
                fall_through: None,
                ..
            } => program_counter,
            End::Branch {
                program_counter,
                condition,
                not_boolean: None,
                ..
            } if self.kind(condition) != ValueKind::Boolean => program_counter,
            _ => return None,
        };
        Some(block.at_own(program_counter))
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    /// Every `.rs` file under `directory`.
    fn sources(directory: &Path) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(directory).expect("the sources are there");
        let paths = entries.map(|entry| entry.expect("an entry").path());
        paths
            .flat_map(|path| {
                if path.is_dir() {
                    sources(&path)
                } else {
                    vec![path]
                }
            })
            .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
            .collect()
    }

    /// Outside this module a place comes of a step the builder laid out, asked in
    /// one function, and of nothing else.
    // spec: vm.activation.registers-apart
    #[test]
    fn nobody_puts_a_place_together() {
        let jit = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("jit");
        let makers: Vec<(String, usize)> = (sources(&jit).iter())
            .filter(|path| !path.ends_with("places.rs"))
            .filter_map(|path| {
                let text = std::fs::read_to_string(path).expect("a source");
                let made = text.matches("before_a_step(").count();
                let name = path.file_name().expect("a file").to_string_lossy();
                (made > 0).then(|| (name.into_owned(), made))
            })
            .collect();
        assert_eq!(makers, [("build.rs".to_owned(), 1)]);
    }
}
