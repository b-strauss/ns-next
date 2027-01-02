//! What holds the sharing of a block literal's body among the bodies that
//! make it (`Lowerer::lower_block_literal`): every maker would lower the
//! literal to the same body, and the work of a compile grows with its source.

use std::cell::Cell;

use crate::bytecode::{CallSite, CompiledCode, Instruction};
use crate::debugger::metadata::BodyMetadata;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comparing {
    Off,
    Armed,
    /// Inside a comparison, whose nested literals are not compared again:
    /// each is where its own makers are lowered.
    Within,
}

thread_local! {
    static COMPARING: Cell<Comparing> = const { Cell::new(Comparing::Off) };
    static COMPARED: Cell<usize> = const { Cell::new(0) };
}

/// Runs `run` with every further maker of a literal lowering it afresh and
/// comparing; answers how many comparisons were made.
fn comparing_makers(run: impl FnOnce()) -> usize {
    COMPARED.set(0);
    COMPARING.set(Comparing::Armed);
    run();
    COMPARING.set(Comparing::Off);
    COMPARED.get()
}

/// Runs `compare` where a test compares, once a maker and never nested.
pub(super) fn compare_once(compare: impl FnOnce()) {
    if COMPARING.get() == Comparing::Armed {
        COMPARING.set(Comparing::Within);
        compare();
        COMPARED.set(COMPARED.get() + 1);
        COMPARING.set(Comparing::Armed);
    }
}

/// `instruction` with its call site's number, which the order of lowering
/// decides, taken out.
fn unnumbered(mut instruction: Instruction) -> Instruction {
    if let Some(site) = instruction.feedback_site_mut() {
        *site = CallSite::UNCACHED;
    }
    instruction
}

/// Holds `again`, a literal's body lowered by a further maker, to `first`,
/// the one its first maker lowered: every field and every instruction, a
/// nested literal's body the very same one.
pub(super) fn assert_alike(first: &CompiledCode, again: &CompiledCode) {
    let shape = |code: &CompiledCode| {
        format!(
            "{:?}",
            (
                (code.kind, code.stands_in(), &code.source),
                (code.argument_count, code.register_count),
                (code.copied_count, code.local_count, code.outer_reach),
                (&code.statement_program_counter, &code.inlined_lifetimes),
                code.addresses_own_slots,
            )
        )
    };
    assert_eq!(shape(first), shape(again));
    let (first, again) = (first.instructions(), again.instructions());
    assert_eq!(first.len(), again.len());
    for (first, again) in first.into_iter().zip(again) {
        let alike = match (&first, &again) {
            (
                Instruction::MakeClosure {
                    destination,
                    parameters,
                    code,
                    copied,
                },
                Instruction::MakeClosure {
                    destination: again_destination,
                    parameters: again_parameters,
                    code: again_code,
                    copied: again_copied,
                },
            ) => {
                destination == again_destination
                    && parameters == again_parameters
                    && copied == again_copied
                    && std::rc::Rc::ptr_eq(code, again_code)
            }
            _ => unnumbered(first.clone()).is_identical_to(&unnumbered(again.clone())),
        };
        assert!(alike, "two makers lower one literal differently");
    }
}

/// `assert_alike` for the debugger's tables of the two.
pub(super) fn assert_tables_alike(first: Option<&BodyMetadata>, again: Option<&BodyMetadata>) {
    let unnumbered = |metadata: &BodyMetadata| {
        let mut metadata = metadata.clone();
        for send in &mut metadata.sends {
            send.call_site = send.call_site.map(|_| CallSite::UNCACHED);
        }
        metadata
    };
    assert_eq!(first.map(unnumbered), again.map(unnumbered));
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::rc::Rc;

    use super::comparing_makers;
    use crate::bytecode::{CompiledCode, Instruction, Literal, disassemble};
    use crate::compiler::lower::steps;
    use crate::debugger::metadata::MetadataCollector;

    /// The first method of the module class of `source` compiled with the
    /// debugger's tables, those tables, and the steps that took.
    fn compiled(source: &str) -> (Rc<CompiledCode>, MetadataCollector, u64) {
        compiled_with(source, crate::Lowering::Optimized)
    }

    /// `compiled` through `lowering`.
    fn compiled_with(
        source: &str,
        lowering: crate::Lowering,
    ) -> (Rc<CompiledCode>, MetadataCollector, u64) {
        let module = ns_syntax::parse(source).expect("parse");
        let origin = crate::SourceOrigin::File("t.ns".into());
        let Ok(resolved) = crate::resolve(module, Rc::from(source), origin) else {
            panic!("does not resolve");
        };
        let method = resolved
            .module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("a method");
        let collector = MetadataCollector::new();
        let (steps, code) = steps::during(|| {
            crate::compiler::compile_method(method, &resolved.bindings, lowering, Some(&collector))
        });
        (Rc::new(code), collector, steps)
    }

    /// Every body of `root`'s family, each once.
    fn bodies(root: &Rc<CompiledCode>) -> Vec<Rc<CompiledCode>> {
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        let mut pending = vec![Rc::clone(root)];
        while let Some(code) = pending.pop() {
            if seen.insert(Rc::as_ptr(&code)) {
                pending.extend(
                    code.body()
                        .created_blocks()
                        .map(|block| Rc::clone(block.code)),
                );
                found.push(code);
            }
        }
        found
    }

    /// Issue 380's program: `and:` and `or:` nested in each other `levels`
    /// times, two block literals a level.
    fn nested_conditionals(levels: usize) -> String {
        let mut body = String::from("1");
        for _ in 0..levels {
            body = format!("a and: [(b g: a) or: [{body}]]");
        }
        format!("class X = Object new () (\n  run: a with: b = ( ^{body} )\n) : ()\n")
    }

    /// One body a literal, however deep the conditionals nest, and the work
    /// and the code of a compile at most the source times its depth: twice
    /// the levels are twice the source and twice the depth, so four times
    /// the work. The few levels come first, so that a compile of a literal
    /// a maker, which doubles with each conditional, fails there.
    // spec: vm.compiler.fallback-closure-by-reference
    #[test]
    fn nested_conditionals_compile_one_body_a_literal() {
        for levels in [1, 3, 10] {
            let (code, ..) = compiled(&nested_conditionals(levels));
            assert_eq!(bodies(&code).len(), 1 + 2 * levels);
        }
        let grown = |levels: usize| {
            let (code, collector, steps) = compiled(&nested_conditionals(levels));
            let bodies = bodies(&code);
            assert_eq!(bodies.len(), 1 + 2 * levels);
            assert!(
                bodies
                    .iter()
                    .all(|body| collector.tables_of(body).is_some()),
                "every body has the debugger's tables"
            );
            let instructions: usize = bodies.iter().map(|body| body.instruction_count()).sum();
            let listed = disassemble(&code, "run:with:").lines().count();
            assert!(
                listed <= 2 * instructions + 1,
                "each body is listed once: {listed} lines of {instructions} instructions"
            );
            eprintln!(
                "{levels} levels: {steps} steps, {instructions} instructions, {listed} lines"
            );
            [steps, instructions as u64, listed as u64]
        };
        for (once, twice) in grown(30).into_iter().zip(grown(60)) {
            assert!(
                twice <= once * 4 + once / 4,
                "{once} at 30 levels, {twice} at 60"
            );
        }
    }

    /// A body printed for a failed assertion prints each body it makes once
    /// and names it wherever another makes it again: four times as long for
    /// twice the levels, as the instructions are, where a print a maker
    /// doubles with each conditional.
    #[test]
    fn a_body_printed_prints_a_shared_one_once() {
        let printed = |levels: usize| {
            let (code, ..) = compiled(&nested_conditionals(levels));
            let text = format!("{code:?}");
            assert_eq!(
                text.matches("CompiledCode {").count(),
                1 + 2 * levels,
                "each body once"
            );
            assert!(text.contains("CompiledCode printed above ("));
            assert_eq!(format!("{code:?}"), text, "a print leaves nothing behind");
            eprintln!("{levels} levels: {} characters", text.len());
            text.len()
        };
        let (once, twice) = (printed(3), printed(6));
        assert!(
            twice <= once * 4 + once / 4,
            "{once} characters at 3 levels, {twice} at 6"
        );
        let (once, twice) = (printed(15), printed(30));
        assert!(
            twice <= once * 4 + once / 4,
            "{once} characters at 15 levels, {twice} at 30"
        );
    }

    /// What a block past a limit lowered before it passed it goes with it:
    /// the call sites' numbers, and the literals that carry them with the
    /// debugger's tables of theirs, whether the inline copy of a
    /// conditional's arm or its fallback closure comes to the block again.
    /// Every send of the family has a number of its own, the first zero and
    /// none left out.
    // spec: vm.dispatch.family-range-own
    // spec: bytecode.limit.registers
    #[test]
    fn a_body_too_large_gives_its_call_sites_back() {
        let elements: String = (0..=u16::MAX).map(|_| "1. ").collect();
        let source = format!(
            "class X = Object new () (\n  foo: x = (\n    ^x ifTrue: [ x with: [ x bar. [ x baz ]. {{{elements}}} ] with: [ x qux ] ] ifFalse: [ x quux ]\n  )\n) : ()\n"
        );
        let (code, collector, _) = compiled(&source);
        let bodies = bodies(&code);
        let is_too_large = |body: &CompiledCode| {
            body.instructions().iter().any(|instruction| {
                matches!(
                    instruction,
                    Instruction::LoadLiteral {
                        literal: Literal::BodyTooLarge(_),
                        ..
                    }
                )
            })
        };
        let too_large = bodies.iter().filter(|body| is_too_large(body)).count();
        assert_eq!(too_large, 1, "the one block, which every maker shares");
        assert_eq!(bodies.len(), 5, "`[ x baz ]` went with it");
        assert_eq!(collector.held(), 4, "and its tables did");
        let instructions: Vec<Instruction> =
            bodies.iter().flat_map(|body| body.instructions()).collect();
        let sends = |name: &str| {
            instructions.iter().any(|instruction| {
                matches!(instruction, Instruction::SendPublic { selector, .. } if selector.as_str() == name)
            })
        };
        assert!(sends("qux") && !sends("bar") && !sends("baz"));
        let mut numbers: Vec<u32> = instructions
            .iter()
            .filter_map(|instruction| instruction.call_site())
            .map(|site| site.number)
            .collect();
        numbers.sort_unstable();
        let dense: Vec<u32> = (0..).take(numbers.len()).collect();
        assert_eq!(numbers, dense);
    }

    /// A method of `count` variables and as many conditionals, each of whose
    /// arms makes a block that reads one variable: twice as many take twice
    /// the steps, under either lowering, so that no literal pays for the
    /// variables it does not name -- not in the layouts around it, nor in
    /// the names a stop shows.
    // spec: vm.compiler.fallback-closure-by-reference
    #[test]
    fn many_literals_and_many_variables_compile_in_linear_steps() {
        for lowering in [crate::Lowering::Optimized, crate::Lowering::Reference] {
            let grown = |count: usize| {
                let variables: String = (0..count)
                    .map(|index| format!("v{index} ::= 1. "))
                    .collect();
                let statements: String = (0..count)
                    .map(|index| format!("a ifTrue: [ a keep: [ v{index} ] ].\n    "))
                    .collect();
                let source = format!(
                    "class X = Object new () (\n  run: a = (\n    | {variables}|\n    {statements}^a\n  )\n) : ()\n"
                );
                let (code, collector, steps) = compiled_with(&source, lowering);
                let bodies = bodies(&code);
                assert_eq!(bodies.len(), 1 + 2 * count);
                // Listed when asked for, `a` and every variable are there.
                let innermost = collector.take(bodies.last().expect("a body"));
                let names = innermost.expect("its tables").enclosing.list().len();
                assert_eq!(names, 1 + count);
                eprintln!("{lowering:?}, {count} literals and variables: {steps} steps");
                steps
            };
            let (once, twice) = (grown(200), grown(400));
            assert!(once >= 200, "{lowering:?} counts its steps");
            assert!(
                twice <= once * 2 + once / 10,
                "{lowering:?}: {once} steps at 200, {twice} at 400"
            );
        }
    }

    /// Whatever body makes a literal -- the frame that inlines the
    /// conditionals around it, or the fallback closure of any of them -- it
    /// lowers it to the same body, in every program of the repository.
    // spec: vm.compiler.fallback-closure-by-reference
    #[test]
    fn every_maker_of_a_literal_makes_the_same_body() {
        let compared = comparing_makers(|| {
            crate::bytecode::leftovers::tests::for_each_compiled_body(|_, _| {});
        });
        assert!(compared > 0, "no literal had a second maker");
        eprintln!("{compared} further makers compared");
    }

    /// And with the same tables for the debugger, which each further maker
    /// is compared by where the lowering collects them.
    // spec: vm.compiler.fallback-closure-by-reference
    #[test]
    fn every_maker_of_a_literal_records_the_same_tables() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        crate::bytecode::leftovers::tests::sources_under(&root.join("goldens"), &mut files);
        let mut interpreter = crate::Interpreter::bootstrap();
        let compared = comparing_makers(|| {
            for file in files {
                let source = std::fs::read_to_string(&file).expect("readable");
                let Ok(module) = ns_syntax::parse(&source) else {
                    continue;
                };
                let origin = crate::SourceOrigin::File(file);
                if let Ok(resolved) = crate::resolve(module, Rc::from(source), origin) {
                    interpreter.breakable_statements(&resolved);
                }
            }
        });
        assert!(compared > 0, "no literal had a second maker");
        eprintln!("{compared} further makers compared");
    }
}
