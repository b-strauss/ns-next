//! The oracle over every body (`docs/design/debugger.md`, decision 14):
//! every body of every loaded declaration compiled again, held to its
//! running counterpart, and its tables held to their invariants. A test's
//! tool, never run by the debugger itself.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ns_syntax::Span;

use super::again::{BodyOrigin, Member, compile_level_again};
use super::{BlockPlace, BodyMetadata, Cache, VariablePlace, VectorHolder, address};
use crate::bytecode::{CompiledCode, Instruction, Literal};
use crate::compiler::Lowering;
use crate::heap::MixinId;
use crate::interpreter::Mutator;
use crate::interpreter::core_library::{LAZY_SHIPPED_MODULES, shipped_module_text};
use crate::interpreter::instantiate::{InitializerBody, initializer_member};
use crate::mixin::{MethodEntry, Mixin};
use crate::{Interpreter, Symbol};

impl Interpreter {
    /// Compiles every body of every mixin of the modules this interpreter
    /// loaded -- the shipped ones too when `shipped`, each lazy shipped
    /// module built first where this interpreter has not built it yet --
    /// again and checks each is alike and its tables hold their
    /// invariants: every statement range within the body and every
    /// `statement_program_counter` range starting at a statement start;
    /// every send entry's index a send's of exactly that call site (a
    /// `SendMirror` for None), and every send named by one; every
    /// variable's registers below the reading body's `local_count` and
    /// every `Outer` hop within its lexical depth; a variable copied by
    /// closures one of the body's own registers, named by exactly the
    /// `MakeClosure`s that copy that register; every span within the
    /// module's text. Answers how many bodies it checked, or the first
    /// failure.
    ///
    /// A level is compiled again under the interpreter's lowering, and
    /// under the other one only when the first leaves one of its bodies
    /// unpaired -- an image's code, which either may have compiled
    /// (decision 5) -- and one of the two must pair every body of the
    /// level. Each body's tables are then read through `Cache::metadata`,
    /// the path a stopped frame takes, so that the check holds what the
    /// debugger reads. Only a body past a compiler limit, which compiles
    /// to a body that raises `Literal::BodyTooLarge` first and records no
    /// tables, may have none.
    #[doc(hidden)]
    pub fn check_debug_metadata(&mut self, shipped: bool) -> Result<usize, String> {
        if shipped {
            for name in LAZY_SHIPPED_MODULES {
                let built = self.enter(|mutator| {
                    let symbol = Symbol::intern(name);
                    mutator.shipped_world.module_instance(symbol).is_some()
                        || mutator.shipped_world.pending_class(symbol).is_some()
                });
                if !built {
                    self.build_shipped_module(name, None);
                }
            }
        }
        self.enter(|mutator| check_every_level(mutator, shipped))
    }
}

/// `check_debug_metadata`'s walk over the heap's mixins, inside an entry.
fn check_every_level(mutator: &mut Mutator<'_>, shipped: bool) -> Result<usize, String> {
    let mut count = 0;
    for id in mutator.heap.mixin_ids() {
        let Some(mixin) = mutator.heap.mixin(id) else {
            continue;
        };
        // A class side is checked with its instance side, whose
        // declaration it is compiled again from.
        if mixin.is_class_side() {
            continue;
        }
        // An obsolete declaration's text is in no module's text any more,
        // so there is none to compile it again from.
        if mutator.heap.is_obsolete(id) {
            continue;
        }
        let (module_root, _) = mutator.path_from_module_root(id);
        let Some(root) = mutator.heap.mixin(module_root) else {
            return Err(format!("{}'s module has no root", mixin.name));
        };
        if root.shipped && !shipped {
            continue;
        }
        let bodies = level_bodies(mutator, id, &mixin);
        // The placeholder a builtin class is applied over before the
        // kernel fills it, and the mirror's class, are declared in no
        // module: they hold no text and no body but the factory a class
        // side synthesizes from its arity. A declaration that lost its
        // text while it holds a body of its own is a failure.
        let synthesized_only = bodies
            .iter()
            .all(|body| matches!(body.member, Member::Factory));
        if mixin.text.is_none() && synthesized_only {
            continue;
        }
        let text: Rc<str> = if root.shipped {
            shipped_module_text(root.name.as_str())
        } else {
            match mutator.heap.module_source(module_root) {
                Some(text) => Rc::from(text),
                None => return Err(format!("{}'s module has no text", mixin.name)),
            }
        };
        count += check_level(mutator, &mixin, &bodies, &text)?;
    }
    Ok(count)
}

/// One body to check: the side that holds it, the member it belongs to,
/// and the `local_count` of each body lexically around it, innermost
/// first, which its `Outer` places reach.
struct Checked {
    code: Rc<CompiledCode>,
    side: Rc<Mixin>,
    member: Member,
    enclosing: Rc<[u16]>,
}

/// Every body of the level of the instance side `mixin`, the mixin `id`
/// names, and of its class side, declared or synthesized.
fn level_bodies(mutator: &Mutator<'_>, id: MixinId, mixin: &Rc<Mixin>) -> Vec<Checked> {
    let class_side = mixin
        .class_side
        .clone()
        .or_else(|| mutator.metaclass_mixins.get(&id).cloned());
    let mut bodies = Vec::new();
    let mut seen = HashSet::new();
    collect_side(mixin, &mut bodies, &mut seen);
    if let Some(class_side) = &class_side {
        collect_side(class_side, &mut bodies, &mut seen);
    }
    bodies
}

/// Checks `bodies`, every body of the level of the instance side `mixin`
/// and of its class side; answers how many it checked.
fn check_level(
    mutator: &mut Mutator<'_>,
    mixin: &Rc<Mixin>,
    bodies: &[Checked],
    text: &str,
) -> Result<usize, String> {
    let level = format!("{}", mixin.name);
    let first = mutator.lowering;
    let other = match first {
        Lowering::Optimized => Lowering::Reference,
        Lowering::Reference => Lowering::Optimized,
    };
    let mut unpaired = None;
    for lowering in [first, other] {
        let Some(pairs) = compile_level_again(mutator, mixin, lowering) else {
            return Err(format!(
                "{level}: its declaration is not found in its module's text"
            ));
        };
        let paired: HashMap<usize, bool> = pairs
            .iter()
            .map(|(code, metadata)| (address(code), metadata.is_some()))
            .collect();
        unpaired = bodies
            .iter()
            .find(|body| !too_large(&body.code) && paired.get(&address(&body.code)) != Some(&true))
            .map(|body| describe(&level, body));
        if unpaired.is_none() {
            break;
        }
    }
    if let Some(body) = unpaired {
        return Err(format!(
            "{body} does not compile again alike under either lowering"
        ));
    }
    for body in bodies {
        let origin = BodyOrigin {
            mixin: Rc::clone(&body.side),
            member: body.member.clone(),
        };
        let metadata = Cache::metadata(mutator, &body.code, &origin);
        match metadata {
            Some(metadata) => check_tables(body, &metadata, text)
                .map_err(|failure| format!("{}: {failure}", describe(&level, body)))?,
            None if too_large(&body.code) => {}
            None => {
                return Err(format!(
                    "{} has no metadata through the debugger's cache",
                    describe(&level, body)
                ));
            }
        }
    }
    Ok(bodies.len())
}

/// Every body of `side` -- its methods, its factory, its three
/// initializer bodies, its superclass clause -- and the blocks each
/// creates, transitively, each once.
fn collect_side(side: &Rc<Mixin>, bodies: &mut Vec<Checked>, seen: &mut HashSet<usize>) {
    let mut roots: Vec<(Rc<CompiledCode>, Member)> = Vec::new();
    for (selector, entry) in &side.methods {
        match entry {
            MethodEntry::Compiled(method) => {
                roots.push((Rc::clone(&method.code), Member::Method(*selector)));
            }
            MethodEntry::Factory(factory) => {
                roots.push((Rc::clone(&factory.code), Member::Factory));
            }
            MethodEntry::SlotAccessor(_) | MethodEntry::Primitive(_) => {}
        }
    }
    for kind in [
        InitializerBody::Full,
        InitializerBody::OwnPart,
        InitializerBody::Standalone,
    ] {
        if let Some(code) = kind.code_of(side) {
            roots.push((code, Member::Initializer(kind)));
        }
    }
    if let Some(code) = &side.superclass_clause_code {
        roots.push((Rc::clone(code), Member::SuperclassClause));
    }
    for (root, member) in roots {
        // A worklist: an image's body chooses how deep its blocks nest.
        let mut pending = vec![(root, Rc::<[u16]>::from([]))];
        while let Some((code, enclosing)) = pending.pop() {
            if !seen.insert(address(&code)) {
                continue;
            }
            let inside: Rc<[u16]> = std::iter::once(code.local_count)
                .chain(enclosing.iter().copied())
                .collect();
            pending.extend(
                code.body()
                    .created_blocks()
                    .map(|block| (Rc::clone(block.code), Rc::clone(&inside))),
            );
            bodies.push(Checked {
                code,
                side: Rc::clone(side),
                member: member.clone(),
                enclosing,
            });
        }
    }
}

/// Whether `code` is the body a body past a compiler limit compiled to,
/// which raises `Literal::BodyTooLarge` first and records no tables
/// (decision 14).
fn too_large(code: &CompiledCode) -> bool {
    code.instruction_count() > 0
        && matches!(
            code.instruction(0),
            Instruction::LoadLiteral {
                literal: Literal::BodyTooLarge(_),
                ..
            }
        )
}

/// `body` named for a failure.
fn describe(level: &str, body: &Checked) -> String {
    let side = if body.side.is_class_side() {
        " class"
    } else {
        ""
    };
    let member = match &body.member {
        Member::Method(selector) => format!(">>{selector}"),
        Member::Initializer(kind) => format!(" {}", initializer_member(kind.named_as(&body.side))),
        Member::SuperclassClause => " superclass clause".to_string(),
        Member::Factory => " factory".to_string(),
    };
    let block = if body.enclosing.is_empty() {
        String::new()
    } else {
        format!(" (a block at depth {})", body.enclosing.len())
    };
    format!("{level}{side}{member}{block}")
}

/// Holds `metadata`, the tables of `body`, to their invariants.
fn check_tables(body: &Checked, metadata: &BodyMetadata, text: &str) -> Result<(), String> {
    let code = &body.code;
    let length = u32::try_from(code.instruction_count()).map_err(|_| "too many instructions")?;
    let within_text = |span: Span, what: &str| -> Result<(), String> {
        let start = usize::try_from(span.start).map_err(|_| format!("{what} past the text"))?;
        let end = usize::try_from(span.end).map_err(|_| format!("{what} past the text"))?;
        if start <= end && text.get(start..end).is_some() {
            Ok(())
        } else {
            Err(format!(
                "{what} {}..{} is not within the module's text of {} bytes",
                span.start,
                span.end,
                text.len()
            ))
        }
    };

    for statement in &metadata.statements {
        if statement.instructions.start > statement.instructions.end
            || statement.instructions.end > length
        {
            return Err(format!(
                "the statement range {:?} is not within the body's {length} instructions",
                statement.instructions
            ));
        }
        within_text(statement.span, "a statement's span")?;
    }
    // A factory's tables come from its class header, not from its body,
    // which the compiler synthesizes from its arity: no statement start,
    // since the source writes none, and no send (decision 12).
    let factory = matches!(body.member, Member::Factory);
    let lowered_ranges = if factory {
        &[][..]
    } else {
        &code.statement_program_counter[..]
    };
    for (_, range) in lowered_ranges {
        let starts = metadata
            .statements
            .iter()
            .any(|statement| usize::try_from(statement.instructions.start) == Ok(range.start));
        if !starts {
            return Err(format!(
                "the statement_program_counter range {range:?} starts at no statement start"
            ));
        }
    }

    let mut previous: Option<u32> = None;
    for send in &metadata.sends {
        if previous.is_some_and(|previous| previous >= send.index) {
            return Err(format!(
                "the send entries are not ascending at {}",
                send.index
            ));
        }
        previous = Some(send.index);
        if send.index >= length {
            return Err(format!("the send entry {} is past the body", send.index));
        }
        let instruction = code.instruction(send.index as usize);
        let matches = match send.call_site {
            Some(call_site) => instruction.call_site() == Some(call_site),
            None => matches!(instruction, Instruction::SendMirror { .. }),
        };
        if !matches {
            return Err(format!(
                "the send entry {} names {:?}, but the instruction is {instruction:?}",
                send.index, send.call_site
            ));
        }
        if let Some(receiver) = send.receiver {
            within_text(receiver, "a send's receiver span")?;
        }
        if send.selector.is_empty() {
            return Err(format!(
                "the send entry {} has no selector span",
                send.index
            ));
        }
        for selector in &send.selector {
            within_text(*selector, "a send's selector span")?;
        }
        // The call names the value it answered, so that it spells the
        // whole send: every selector token, and its receiver -- or, for a
        // cascade's later message, which the source spells apart from
        // the receiver, the receiver before it.
        within_text(send.call, "a send's call span")?;
        let holds = |span: Span| send.call.start <= span.start && span.end <= send.call.end;
        let receiver_placed = send
            .receiver
            .is_none_or(|receiver| holds(receiver) || receiver.end <= send.call.start);
        if !send.selector.iter().copied().all(holds) || !receiver_placed {
            return Err(format!(
                "the send entry {}'s call span does not hold its selector, or its receiver neither holds nor follows it",
                send.index
            ));
        }
    }
    for index in 0..length {
        let instruction = code.instruction(index as usize);
        let is_send = instruction.call_site().is_some()
            || matches!(instruction, Instruction::SendMirror { .. });
        if is_send && !factory && !metadata.sends.iter().any(|send| send.index == index) {
            return Err(format!("the send at {index} has no entry"));
        }
    }

    // A step out of a block leaves its send for `after`, which every frame
    // of the body must be able to reach: a block run inline lies before
    // it, and a block run as a closure is one a `MakeClosure` of the body
    // makes before a send of the body runs it. Each inline block has a
    // copy that holds every statement of the block's own: the one that
    // runs it from its start (`complete`).
    let mut complete: HashSet<Span> = HashSet::new();
    for block_send in &metadata.block_sends {
        let after = block_send.after;
        if after >= length {
            return Err(format!(
                "a block send goes on at {after}, past the body's {length} instructions"
            ));
        }
        if block_send.blocks.is_empty() {
            return Err(format!("the block send ending at {after} takes no block"));
        }
        for taken in &block_send.blocks {
            within_text(taken.span, "a taken block's span")?;
            match taken.place {
                BlockPlace::Inline(ref instructions) => {
                    if instructions.start > instructions.end || instructions.end > after {
                        return Err(format!(
                            "the inline block {instructions:?} does not end before {after}"
                        ));
                    }
                    // Its statements are the ones a step out of it passes.
                    // A block is lowered more than once where a split
                    // block, or a loop's fragment, lowers the code around
                    // it again (`r[vm.compiler.inlined-temporaries-split]`),
                    // each lowering a copy of its own, which goes on from
                    // one of the block's statements to its end: the
                    // statements of the block's own -- in no block inside
                    // it -- that start in a copy are the block's last ones,
                    // in source order at rising instructions, and every
                    // statement of the block lies wholly in its copy, so
                    // that a statement of one copy recorded in another's
                    // range, or missing from its own, breaks the order.
                    let within =
                        |span: Span| taken.span.start <= span.start && span.end <= taken.span.end;
                    let crossing = metadata.statements.iter().find(|statement| {
                        within(statement.span)
                            && instructions.contains(&statement.instructions.start)
                            && statement.instructions.end > instructions.end
                    });
                    if let Some(statement) = crossing {
                        return Err(format!(
                            "the statement at {:?} leaves the inline block's copy {instructions:?}",
                            statement.instructions
                        ));
                    }
                    let inner: Vec<Span> = metadata
                        .block_sends
                        .iter()
                        .flat_map(|entry| entry.blocks.iter())
                        .map(|other| other.span)
                        .filter(|span| *span != taken.span && within(*span))
                        .collect();
                    let own = |span: Span| {
                        within(span)
                            && !inner
                                .iter()
                                .any(|block| block.start <= span.start && span.end <= block.end)
                    };
                    let mut items: Vec<Span> = metadata
                        .statements
                        .iter()
                        .map(|statement| statement.span)
                        .filter(|span| own(*span))
                        .collect();
                    items.sort_by_key(|span| (span.start, span.end));
                    items.dedup();
                    let mut in_copy: Vec<_> = metadata
                        .statements
                        .iter()
                        .filter(|statement| {
                            // A statement that lowers to no instruction --
                            // a variable or a literal as the block's value
                            // -- stands where the next would begin, its
                            // copy's end the last.
                            let start = statement.instructions.start;
                            own(statement.span)
                                && (instructions.contains(&start)
                                    || statement.instructions.is_empty()
                                        && start == instructions.end)
                        })
                        .collect();
                    in_copy.sort_by_key(|statement| {
                        (statement.instructions.start, statement.span.start)
                    });
                    let spans: Vec<Span> = in_copy.iter().map(|statement| statement.span).collect();
                    // The statements run in source order, one run after
                    // another -- a copy lowered inside another's range, a
                    // split block's second copy after its first, begins
                    // where the source goes back, and so does a second
                    // pass over simultaneous slots' initializers -- each
                    // run a stretch of the block's statements with none
                    // left out, the first its start and the last its end.
                    if items.is_empty() {
                        complete.insert(taken.span);
                    }
                    let runs: Vec<&[Span]> = spans
                        .chunk_by(|earlier, later| earlier.start < later.start)
                        .collect();
                    for (index, run) in runs.iter().enumerate() {
                        let placed = if index + 1 == runs.len() {
                            items.ends_with(run) && (index > 0 || items.starts_with(run))
                        } else if index == 0 {
                            items.starts_with(run)
                        } else {
                            items.windows(run.len()).any(|window| window == *run)
                        };
                        if !placed {
                            return Err(format!(
                                "the inline block's copy {instructions:?} holds {run:?}, not a stretch of its statements in order of {items:?}, the first one its start and the last its end"
                            ));
                        }
                        if run.len() == items.len() {
                            complete.insert(taken.span);
                        }
                    }
                    let held_by_a_copy = |start: u32| {
                        metadata
                            .block_sends
                            .iter()
                            .flat_map(|entry| entry.blocks.iter())
                            .any(|other| {
                                other.span == taken.span
                                    && matches!(
                                        &other.place,
                                        BlockPlace::Inline(range) if range.contains(&start)
                                    )
                            })
                    };
                    let outside = metadata.statements.iter().find(|statement| {
                        taken.span.start <= statement.span.start
                            && statement.span.end <= taken.span.end
                            && !statement.instructions.is_empty()
                            && !held_by_a_copy(statement.instructions.start)
                    });
                    if let Some(statement) = outside {
                        return Err(format!(
                            "the inline block {instructions:?} does not hold its statement at {}",
                            statement.instructions.start
                        ));
                    }
                }
                BlockPlace::Called { send, closure } => {
                    let is_send =
                        send < after && code.instruction(send as usize).call_site().is_some();
                    if !is_send {
                        return Err(format!(
                            "the block called at {send} is called by no send before {after}"
                        ));
                    }
                    let made = closure < send
                        && matches!(
                            code.instruction(closure as usize),
                            Instruction::MakeClosure { code: made, .. } if made.source == taken.span
                        );
                    if !made {
                        return Err(format!(
                            "the block called at {send} is made by no closure at {closure}"
                        ));
                    }
                }
            }
        }
    }
    let incomplete = metadata
        .block_sends
        .iter()
        .flat_map(|entry| entry.blocks.iter())
        .find(|taken| {
            matches!(taken.place, BlockPlace::Inline(_)) && !complete.contains(&taken.span)
        });
    if let Some(taken) = incomplete {
        return Err(format!(
            "no copy of the inline block at {:?} holds all its statements",
            taken.span
        ));
    }

    let depth = body.enclosing.len();
    let outer_local_count = |hops: u16| -> Result<u16, String> {
        let position = usize::from(hops)
            .checked_sub(1)
            .ok_or_else(|| "an outer place of no hops".to_string())?;
        body.enclosing.get(position).copied().ok_or_else(|| {
            format!("an outer place {hops} hops out, past the body's lexical depth {depth}")
        })
    };
    let register_below = |register: u16, local_count: u16, what: &str| -> Result<(), String> {
        if register < local_count {
            Ok(())
        } else {
            Err(format!(
                "{what} register {register} is not below the local count {local_count}"
            ))
        }
    };
    for variable in &metadata.variables {
        if usize::from(variable.depth) > depth {
            return Err(format!(
                "the variable {} is declared {} scopes out, past the lexical depth {depth}",
                variable.name, variable.depth
            ));
        }
        let what = format!("the variable {}'s", variable.name);
        // A range past the body, or an enclosing frame's variable with one,
        // would show a temporary where its block's instructions are not --
        // or hide it where they are: only a block the body lowers inline
        // bounds a variable's scope, and its end, which a frame waiting on
        // the block's last send stands at, is an instruction of the body.
        if let Some(scope) = &variable.scope
            && (variable.depth != 0 || scope.start > scope.end || scope.end >= length)
        {
            return Err(format!(
                "the variable {} is in scope over {scope:?}, not instructions of the body's own",
                variable.name
            ));
        }
        // A list that misses a copy lets the debugger assign where that
        // copy may already be stale; one that names an instruction copying
        // nothing refuses an assignment it should allow. An empty list is
        // what a read-only local has, which the table does not say, so the
        // list is held to the code only where it names a copy: a list that
        // names some copies must name exactly the code's, but a collector
        // that missed every copy of a mutable local is not caught here.
        if !variable.copied_by.is_empty() {
            let (0, VariablePlace::Register(register)) = (variable.depth, variable.place) else {
                return Err(format!(
                    "the variable {} is copied by closures but is no register of the body's own",
                    variable.name
                ));
            };
            let copying: Vec<u32> = (0..length)
                .filter(|index| {
                    matches!(
                        code.instruction(*index as usize),
                        Instruction::MakeClosure { copied, .. } if copied.contains(&register)
                    )
                })
                .collect();
            if *variable.copied_by != copying[..] {
                return Err(format!(
                    "the variable {} is copied by the closures at {copying:?}, not at {:?}",
                    variable.name, variable.copied_by
                ));
            }
        }
        match variable.place {
            VariablePlace::Register(register) => {
                register_below(register, code.local_count, &what)?;
            }
            VariablePlace::Outer { hops, register } => {
                register_below(register, outer_local_count(hops)?, &what)?;
            }
            VariablePlace::Vector { vector, .. } => match vector {
                VectorHolder::Register(register) => {
                    register_below(register, code.local_count, &what)?;
                }
                VectorHolder::Outer { hops, register } => {
                    register_below(register, outer_local_count(hops)?, &what)?;
                }
            },
            VariablePlace::Nowhere => {}
        }
    }

    match (&body.member, metadata.factory_pattern) {
        (Member::Factory, Some(pattern)) => within_text(pattern, "the factory's pattern")?,
        (Member::Factory, None) => return Err("the factory stands nowhere".to_string()),
        (_, Some(_)) => return Err("a body the lowerers compile has a factory pattern".into()),
        (_, None) => {}
    }
    // Only an initializer body stands at its header, never one of its
    // blocks, and every one does.
    let initializer = matches!(body.member, Member::Initializer(_)) && body.enclosing.is_empty();
    match (initializer, metadata.header_pattern) {
        (true, Some(header)) => within_text(header, "the initializer's header")?,
        (true, None) => return Err("the initializer stands at no header".to_string()),
        (false, Some(_)) => return Err("a body other than an initializer has a header".into()),
        (false, None) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use indoc::indoc;

    use super::super::{BlockSendEntry, TakenBlock};
    use super::*;
    use crate::bytecode::CallSite;

    const SOURCE: &str = indoc! {"
        class Root = Object new (
        ) (
          public m: x = ( | total ::= 0. | total:: x. ^[:y | total + y foo ] )
        ) : ()
    "};

    fn loaded(lowering: Lowering) -> Interpreter {
        loaded_from(SOURCE, lowering)
    }

    /// An interpreter under `lowering` that loaded the module `source`.
    fn loaded_from(source: &str, lowering: Lowering) -> Interpreter {
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = match crate::resolve(
            module,
            Rc::from(source),
            crate::SourceOrigin::File(PathBuf::from("t.ns")),
        ) {
            Ok(resolved) => resolved,
            Err(_) => panic!("does not resolve"),
        };
        let mut interpreter = Interpreter::bootstrap_with(lowering);
        interpreter.load_module(&resolved);
        interpreter
    }

    /// The block `Root>>m:` creates, as the check walks it, and its tables
    /// through the debugger's cache.
    fn the_block(mutator: &mut Mutator<'_>) -> (Checked, BodyMetadata) {
        let root = mutator
            .heap
            .mixin_ids()
            .into_iter()
            .filter_map(|id| Some((id, mutator.heap.mixin(id)?)))
            .find(|(_, mixin)| mixin.name.as_str() == "Root" && !mixin.shipped)
            .expect("the module's root");
        let block = level_bodies(mutator, root.0, &root.1)
            .into_iter()
            .find(|body| !body.enclosing.is_empty())
            .expect("the method's block");
        let origin = BodyOrigin {
            mixin: Rc::clone(&block.side),
            member: block.member.clone(),
        };
        let metadata = Cache::metadata(mutator, &block.code, &origin).expect("the block's tables");
        (block, (*metadata).clone())
    }

    crate::for_each_lowering! {
        // spec: vm.activation.debugger-reads-no-dead-register
        // spec: vm.compiler.debug-tables-describe-their-body
        fn a_program_s_bodies_are_checked(lowering) {
            let mut interpreter = loaded(lowering);
            match interpreter.check_debug_metadata(false) {
                // The method, its block, the factory and the initializer
                // bodies.
                Ok(count) => assert!(count >= 4, "{count} bodies"),
                Err(failure) => panic!("{failure}"),
            }
        }
    }

    crate::for_each_lowering! {
        // spec: vm.compiler.debug-tables-describe-their-body
        fn a_broken_table_fails_the_check(lowering) {
            let mut interpreter = loaded(lowering);
            interpreter.enter(|mutator| {
                let (block, metadata) = the_block(mutator);
                assert_eq!(check_tables(&block, &metadata, SOURCE), Ok(()));
                let length = u32::try_from(block.code.instruction_count()).expect("small");
                let past_the_text = u32::try_from(SOURCE.len() + 1).expect("small");
                let mut broken: Vec<(&str, BodyMetadata)> = Vec::new();

                let mut statement_past_the_body = metadata.clone();
                statement_past_the_body.statements[0].instructions.end = length + 1;
                broken.push(("a statement past the body", statement_past_the_body));

                let mut no_statement_start = metadata.clone();
                no_statement_start.statements = Box::new([]);
                broken.push(("a range at no statement start", no_statement_start));

                let mut span_past_the_text = metadata.clone();
                span_past_the_text.sends[0].selector = Box::new([Span::new(0, past_the_text)]);
                broken.push(("a span past the text", span_past_the_text));

                let mut call_without_its_selector = metadata.clone();
                let selector_start = call_without_its_selector.sends[0].selector[0].start;
                call_without_its_selector.sends[0].call = Span::new(0, selector_start);
                broken.push(("a call span without its selector", call_without_its_selector));

                let mut other_call_site = metadata.clone();
                other_call_site.sends[0].call_site = Some(CallSite { number: 1_000 });
                broken.push(("a send entry of another call site", other_call_site));

                let mut send_without_entry = metadata.clone();
                send_without_entry.sends = Box::new([]);
                broken.push(("a send without an entry", send_without_entry));

                let mut register_past_the_locals = metadata.clone();
                register_past_the_locals.variables[0].place =
                    VariablePlace::Register(block.code.local_count);
                broken.push(("a register past the locals", register_past_the_locals));

                let mut hops_past_the_depth = metadata.clone();
                hops_past_the_depth.variables[0].place =
                    VariablePlace::Outer { hops: 2, register: 0 };
                broken.push(("an outer place past the lexical depth", hops_past_the_depth));

                let mut scope_past_the_body = metadata.clone();
                scope_past_the_body.variables[0].scope = Some(0..length);
                broken.push(("a variable in scope past the body", scope_past_the_body));

                let mut copied_by_no_closure = metadata.clone();
                copied_by_no_closure.variables[0].copied_by = Box::new([length - 1]);
                broken.push(("a variable copied by no closure", copied_by_no_closure));

                let enclosing = metadata
                    .variables
                    .iter()
                    .position(|variable| variable.depth > 0)
                    .expect("the method's variables");
                let mut enclosing_copied = metadata.clone();
                enclosing_copied.variables[enclosing].copied_by = Box::new([0]);
                broken.push(("an enclosing variable copied by a closure", enclosing_copied));

                let taking = |place: BlockPlace, after: u32| {
                    Box::new([BlockSendEntry {
                        blocks: Box::new([TakenBlock {
                            span: Span::new(0, 1),
                            place,
                        }]),
                        inlined: true,
                        after,
                    }])
                };
                let mut block_send_past_the_body = metadata.clone();
                block_send_past_the_body.block_sends = taking(BlockPlace::Inline(0..1), length);
                broken.push(("a block send past the body", block_send_past_the_body));

                let mut inline_block_past_its_end = metadata.clone();
                inline_block_past_its_end.block_sends = taking(BlockPlace::Inline(0..2), 1);
                broken.push(("an inline block past its end", inline_block_past_its_end));

                let mut statements_outside_the_block = metadata.clone();
                let whole_text = u32::try_from(SOURCE.len()).expect("small");
                statements_outside_the_block.block_sends = Box::new([BlockSendEntry {
                    blocks: Box::new([TakenBlock {
                        span: Span::new(0, whole_text),
                        place: BlockPlace::Inline(0..0),
                    }]),
                    inlined: true,
                    after: 1,
                }]);
                broken.push((
                    "an inline block without its statements",
                    statements_outside_the_block,
                ));

                let mut called_by_no_send = metadata.clone();
                called_by_no_send.block_sends =
                    taking(BlockPlace::Called { send: 0, closure: 0 }, 1);
                broken.push(("a block called by no send", called_by_no_send));

                let mut a_factory_pattern = metadata.clone();
                a_factory_pattern.factory_pattern = Some(Span::new(0, 1));
                broken.push(("a lowered body with a factory pattern", a_factory_pattern));

                let mut a_block_s_header = metadata;
                a_block_s_header.header_pattern = Some(Span::new(0, 1));
                broken.push(("a block standing at a header", a_block_s_header));

                for (what, metadata) in broken {
                    assert!(check_tables(&block, &metadata, SOURCE).is_err(), "{what}");
                }
            });
        }
    }

    const NESTED_SPLIT: &str = indoc! {"
        class Root = Object new (
        ) (
          public m: receiver = (
            | turn ::= 0. |
            [turn < 2] whileTrue: [
              | total |
              total:: turn.
              true ifTrue: [
                | inner |
                inner:: total.
                receiver ifTrue: [inner:: inner + 1. total:: total + inner].
                inner printString.
              ].
              turn:: turn + 1.
            ].
          )
        ) : ()
    "};

    // spec: vm.compiler.debug-tables-describe-their-body
    // spec: vm.compiler.inlined-temporaries-split
    #[test]
    fn a_statement_recorded_in_another_copy_of_its_block_fails_the_check() {
        // The inner block is lowered in each copy of the split loop body,
        // a copy of its own each: a statement recorded at its twin in the
        // other copy leaves its own copy short of it, whether it sends --
        // `inner printString` -- or not -- `inner:: total`.
        let mut interpreter = loaded_from(NESTED_SPLIT, Lowering::Optimized);
        interpreter.enter(|mutator| {
            let root = mutator
                .heap
                .mixin_ids()
                .into_iter()
                .filter_map(|id| Some((id, mutator.heap.mixin(id)?)))
                .find(|(_, mixin)| mixin.name.as_str() == "Root" && !mixin.shipped)
                .expect("the module's root");
            let method = level_bodies(mutator, root.0, &root.1)
                .into_iter()
                .find(|body| matches!(&body.member, Member::Method(selector) if selector.as_str() == "m:"))
                .expect("the method");
            let origin = BodyOrigin {
                mixin: Rc::clone(&method.side),
                member: method.member.clone(),
            };
            let metadata = (*Cache::metadata(mutator, &method.code, &origin).expect("the tables")).clone();
            assert_eq!(check_tables(&method, &metadata, NESTED_SPLIT), Ok(()));
            for text in ["inner printString", "inner:: total"] {
                let copies: Vec<usize> = metadata
                    .statements
                    .iter()
                    .enumerate()
                    .filter(|(_, statement)| statement.span.text(NESTED_SPLIT) == text)
                    .map(|(index, _)| index)
                    .collect();
                assert!(copies.len() >= 2, "{text} is lowered in both copies");
                let mut moved = metadata.clone();
                let mut statements = moved.statements.to_vec();
                statements[copies[0]].instructions = statements[copies[1]].instructions.clone();
                moved.statements = statements.into();
                let failure = check_tables(&method, &moved, NESTED_SPLIT)
                    .expect_err("the moved statement is refused");
                assert!(
                    failure.contains("not a stretch of its statements in order"),
                    "{text}: {failure}"
                );
            }
        });
    }
}
