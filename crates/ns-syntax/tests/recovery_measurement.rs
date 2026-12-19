//! The editor's recovery measured against the minimal-cost repair of the
//! recovery's definition (`common::reference_repair`), the measuring
//! instrument of contract A: over every single damage of the default
//! domain and, by hand, of the formal model's generated programs, the
//! run counts how the reference classifies each damage, and on how many
//! of the repaired ones the editor reads the reference's members and
//! makes the reference's edits -- R's and the parser's local repair's --
//! and, where its members differ, on how many it loses a member of the
//! reference's that lies outside the damage's reach, which contract A
//! promises never happens. It fails on no disagreement; a task that
//! changes the pass or the parser's local repair records its figures.

mod common;

use std::path::Path;

use common::domain::{default_domain, generated_domain, single_damages};
use common::promises::members_outside_reach;
use common::reference_repair::{
    Edit, EditKind, Reference, edited_stream, free_suffix, members_by_place, minimal_repair,
};
use ns_syntax::{EditorEdit, Token, TokenKind};

/// The bound the reference is searched to.
const MAXIMUM_COST: usize = 2;

/// An edit in a form both sides write: its gap, and the token inserted
/// there or `None` for the token deleted.
type Written = (usize, Option<TokenKind>);

/// The lexer's tokens of `source` without the end of input.
fn tokens_of(source: &str) -> Vec<Token> {
    ns_syntax::lex(source)
        .expect("the damaged text lexes")
        .into_iter()
        .filter(|token| token.kind != TokenKind::EndOfInput)
        .collect()
}

/// The editor's edits on `damage`, R's and the parser's local repair's.
fn editor_edits(damage: &str) -> Vec<Written> {
    normalized(
        ns_syntax::editor_edits(damage)
            .into_iter()
            .map(|edit| match edit {
                EditorEdit::Insert { gap, kind } => (gap, Some(kind)),
                EditorEdit::Delete { gap } => (gap, None),
            })
            .collect(),
    )
}

/// The reference's edits with its free closers at the end.
fn reference_edits(damage: &str, tokens: &[Token], edits: &[Edit]) -> Vec<Written> {
    let mut written: Vec<Written> = edits
        .iter()
        .map(|edit| match edit.kind {
            EditKind::Insert(inserted) => (edit.gap, Some(inserted.kind())),
            EditKind::Delete => (edit.gap, None),
        })
        .collect();
    for closer in free_suffix(&edited_stream(damage, tokens, edits)) {
        written.push((tokens.len(), Some(closer)));
    }
    normalized(written)
}

/// Edits in one order: by gap, at one gap the insertions in their order
/// before the deletion.
fn normalized(mut edits: Vec<Written>) -> Vec<Written> {
    edits.sort_by_key(|(gap, kind)| (*gap, kind.is_none()));
    edits
}

/// The counts of one run.
#[derive(Default)]
struct Counts {
    modules: usize,
    damages: usize,
    valid: usize,
    repaired_at_cost: [usize; MAXIMUM_COST + 1],
    above_bound: usize,
    lexer_refused: usize,
    members_equal: usize,
    edits_equal: usize,
    lost_outside_reach: usize,
}

impl Counts {
    fn add(&mut self, other: &Counts) {
        self.damages += other.damages;
        self.valid += other.valid;
        for (total, count) in self.repaired_at_cost.iter_mut().zip(other.repaired_at_cost) {
            *total += count;
        }
        self.above_bound += other.above_bound;
        self.lexer_refused += other.lexer_refused;
        self.members_equal += other.members_equal;
        self.edits_equal += other.edits_equal;
        self.lost_outside_reach += other.lost_outside_reach;
    }

    fn line(&self) -> String {
        let [cost_zero, cost_one, cost_two] = self.repaired_at_cost;
        let repaired = cost_zero + cost_one + cost_two;
        format!(
            "modules {}, damages {}, valid {}, repaired {repaired} (cost 0 {cost_zero}, 1 \
             {cost_one}, 2 {cost_two}), above the bound {}, lexer-refused {}; members equal {} of \
             {repaired}; edits equal {} of {repaired}; members differ where the reference's are \
             outside the reach {}",
            self.modules,
            self.damages,
            self.valid,
            self.above_bound,
            self.lexer_refused,
            self.members_equal,
            self.edits_equal,
            self.lost_outside_reach
        )
    }
}

/// One damage of `module`, `edit` making `damage`, measured.
fn measure(module: &str, edit: Edit, damage: &str, counts: &mut Counts) {
    counts.damages += 1;
    match minimal_repair(damage, MAXIMUM_COST) {
        Reference::Valid => counts.valid += 1,
        Reference::LexerRefuses => counts.lexer_refused += 1,
        Reference::AboveBound => counts.above_bound += 1,
        Reference::Repaired {
            cost,
            edits,
            members,
        } => {
            counts.repaired_at_cost[cost] += 1;
            let tokens = tokens_of(damage);
            if reference_edits(damage, &tokens, &edits) == editor_edits(damage) {
                counts.edits_equal += 1;
            }
            let found = members_by_place(&ns_syntax::parse_for_editor(damage).module);
            if found == members {
                counts.members_equal += 1;
            } else {
                let outside = members_outside_reach(module, edit);
                if members
                    .iter()
                    .any(|member| outside.contains(member) && !found.contains(member))
                {
                    counts.lost_outside_reach += 1;
                }
            }
        }
    }
}

/// Every single damage of `modules` measured, the damages shared among
/// the machine's threads.
fn measure_all(modules: &[String]) -> Counts {
    let damages: Vec<(&str, Edit, String)> = modules
        .iter()
        .flat_map(|module| {
            single_damages(module)
                .into_iter()
                .map(move |(edit, text)| (module.as_str(), edit, text))
        })
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut counts = Counts {
        modules: modules.len(),
        ..Counts::default()
    };
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut own = Counts::default();
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((module, edit, damage)) = damages.get(index) else {
                            break;
                        };
                        measure(module, *edit, damage, &mut own);
                    }
                    own
                })
            })
            .collect();
        for worker in workers {
            counts.add(&worker.join().expect("a measuring thread"));
        }
    });
    counts
}

/// The default domain measured, where `NS_NEXT_RECOVERY_MEASURE` is set:
/// run by hand, in release.
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test]
fn the_editor_recovery_measured_against_the_minimal_repair() {
    if std::env::var_os("NS_NEXT_RECOVERY_MEASURE").is_none() {
        return;
    }
    println!("{}", measure_all(&default_domain()).line());
}

/// The formal model's generated programs in the directory
/// `NS_NEXT_REPAIR_GENERATED` names measured -- those `parse` accepts
/// within the bound, a sample of `NS_NEXT_REPAIR_SAMPLE` drawn by the seed
/// `NS_NEXT_REPAIR_SEED` where set: run by hand, in release, after
/// `cargo xtask gates lean` wrote them.
// spec: syntax.compilation-unit
#[test]
fn the_generated_programs_measured_against_the_minimal_repair() {
    let Some(directory) = std::env::var_os("NS_NEXT_REPAIR_GENERATED") else {
        return;
    };
    let sample = std::env::var("NS_NEXT_REPAIR_SAMPLE")
        .ok()
        .and_then(|sample| sample.parse().ok());
    let seed = std::env::var("NS_NEXT_REPAIR_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(1);
    let modules = generated_domain(Path::new(&directory), sample, seed);
    println!("{}", measure_all(&modules).line());
}
