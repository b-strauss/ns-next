//! The oracle over every body (`docs/design/debugger.md`, decision 14):
//! every body of every loaded declaration compiled again, held to its
//! running counterpart, and its tables held to their invariants. A test's
//! tool, never run by the debugger itself.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ns_syntax::{Span, ast};

use super::again::{BodyOrigin, Member, compile_level_checked};
use super::{BlockPlace, BodyMetadata, Cache, ItemRange, VariablePlace, VectorHolder, address};
use crate::bytecode::{CompiledCode, Instruction, Literal};
use crate::compiler::Lowering;
use crate::heap::MixinId;
use crate::interpreter::Mutator;
use crate::interpreter::core_library::{LAZY_SHIPPED_MODULES, shipped_module_text};
use crate::interpreter::edit::find_declaration;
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
    /// module's text; no statement recorded twice.
    ///
    /// The statement records are held to the declaration's text, parsed
    /// again, never to themselves. A body's own records -- in no block it
    /// lowers inline -- are those of exactly the items its text declares,
    /// in the order it runs them (`body_items`), each the range of the
    /// statement the code lowered, abutting, with nothing around them
    /// but a body's start and end (`is_body_start`, `is_body_end`); each
    /// copy of an inline block holds runs of its items' records, each
    /// record ending where the next begins, with nothing between or
    /// around the runs but the glue its lowering emits where it emits it
    /// (`check_inline_copy`), some copy holding the block from its first
    /// item, and every send of a copy in a record of its innermost
    /// statement there; every record of an inline block's item lies in
    /// one of its copies and is exactly the range the lowering measured
    /// that item at there (`check_inline_records`, `ItemRange`), the
    /// inline counterpart of `statement_program_counter`, held by a record
    /// of the statement around its block, every jump from within a record
    /// landing in it, at its end or in another record of its statement;
    /// and every record is an item of the body or of a block it lowers
    /// inline. A fallback closure's body is its arm lowered inline and
    /// nothing else: its records are held as an inline block's are. Answers how many bodies it checked, or the
    /// first failure.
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
    // Each module's text parsed again once, the declarations its levels'
    // bodies must record the items of read from it.
    let mut parsed: HashMap<MixinId, Rc<ast::Module>> = HashMap::new();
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
        let (module_root, path) = mutator.path_from_module_root(id);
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
        let module = match parsed.get(&module_root) {
            Some(module) => Rc::clone(module),
            None => {
                let module = Rc::new(
                    ns_syntax::parse(&text)
                        .map_err(|_| format!("{}'s module's text does not parse", mixin.name))?,
                );
                parsed.insert(module_root, Rc::clone(&module));
                module
            }
        };
        let Some(declaration) = find_declaration(&module.root_class, &path) else {
            return Err(format!(
                "{}: its declaration is not found in its module's text",
                mixin.name
            ));
        };
        count += check_level(mutator, &mixin, &bodies, &text, module.dialect, declaration)?;
    }
    Ok(count)
}

/// One body to check: the side that holds it, the member it belongs to,
/// and the `local_count` of each body lexically around it that is no
/// fallback closure's, innermost first, which its `Outer` places reach.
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
    dialect: ast::Dialect,
    declaration: &ast::ClassDeclaration,
) -> Result<usize, String> {
    let level = format!("{}", mixin.name);
    let first = mutator.lowering;
    let other = match first {
        Lowering::Optimized => Lowering::Reference,
        Lowering::Reference => Lowering::Optimized,
    };
    let mut unpaired = None;
    let mut item_ranges = HashMap::new();
    for lowering in [first, other] {
        let Some(again) = compile_level_checked(mutator, mixin, lowering) else {
            return Err(format!(
                "{level}: its declaration is not found in its module's text"
            ));
        };
        item_ranges = again.item_ranges;
        let paired: HashMap<usize, bool> = again
            .pairs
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
            Some(metadata) => check_body(
                body,
                &metadata,
                text,
                dialect,
                declaration,
                item_ranges
                    .get(&address(&body.code))
                    .map_or(&[], |ranges| ranges),
            )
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
    for (selector, entry) in side.methods_in_source_order() {
        match entry {
            MethodEntry::Compiled(method) => {
                roots.push((Rc::clone(&method.code), Member::Method(selector)));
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
    for (index, code) in side.clause_codes.iter().enumerate() {
        roots.push((Rc::clone(code), Member::Clause(index)));
    }
    for (root, member) in roots {
        // A worklist: an image's body chooses how deep its blocks nest.
        let mut pending = vec![(root, Rc::<[u16]>::from([]))];
        while let Some((code, enclosing)) = pending.pop() {
            if !seen.insert(address(&code)) {
                continue;
            }
            // No step outward counts a fallback closure's body, so a block
            // has the same bodies around it whichever makes it.
            let inside: Rc<[u16]> = if code.stands_in() {
                Rc::clone(&enclosing)
            } else {
                std::iter::once(code.local_count)
                    .chain(enclosing.iter().copied())
                    .collect()
            };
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
        Member::Clause(index) => crate::interpreter::nested::clause_name("", *index),
        Member::Factory => " factory".to_string(),
    };
    let block = if body.enclosing.is_empty() {
        String::new()
    } else {
        format!(" (a block at depth {})", body.enclosing.len())
    };
    format!("{level}{side}{member}{block}")
}

/// What the text of an inline block says its copies hold.
struct InlineBlock {
    /// Its items, by their spans (`code_body_items`).
    items: Vec<Span>,
    /// The names of its temporaries.
    temporaries: Vec<String>,
    /// Whether it answers no value of a statement -- it has none, or its
    /// last returns -- so that each copy ends in the nil its evaluation
    /// answers instead (`Lowerer::lower_inline_block_body`).
    answers_nil: bool,
}

/// The inline block whose literal stands at `block` in `text`, read from
/// its own text, parsed again in the module's `dialect`, so that what a
/// copy must record never comes from the records.
fn inline_block(text: &str, dialect: ast::Dialect, block: Span) -> Result<InlineBlock, String> {
    let unparsed = || format!("the inline block at {block:?} does not parse alone");
    // Between the brackets: an inlined block takes no parameters.
    let body_start = block.start + 1;
    let body_end = block.end.checked_sub(1).ok_or_else(unparsed)?;
    let source = text
        .get(body_start as usize..body_end as usize)
        .ok_or_else(unparsed)?;
    let body = ns_syntax::parse_code_body(source, dialect).map_err(|_| unparsed())?;
    Ok(InlineBlock {
        items: code_body_items(&body, body_start),
        temporaries: body
            .temporaries
            .iter()
            .map(|temporary| temporary.name.name.clone())
            .collect(),
        answers_nil: body
            .statements
            .last()
            .is_none_or(|statement| matches!(statement.kind, ast::StatementKind::Return(_))),
    })
}

/// The items of the code body `body`, its spans `offset` bytes before
/// the text's, in the order the lowerings record them
/// (`Lowerer::lower_local_initializers`, `Lowerer::lower_inline_items`):
/// the initializer of each temporary that has one, in declaration order,
/// then the resolution of each simultaneous one among them (§6.3.2) --
/// the one item that repeats a span --, then each statement.
fn code_body_items(body: &ast::CodeBody, offset: u32) -> Vec<Span> {
    let placed = |span: Span| Span::new(span.start + offset, span.end + offset);
    let initialized: Vec<_> = body
        .temporaries
        .iter()
        .filter(|temporary| temporary.initializer.is_some())
        .collect();
    let mut items: Vec<Span> = initialized
        .iter()
        .map(|temporary| placed(temporary.span))
        .collect();
    items.extend(
        initialized
            .iter()
            .filter(|temporary| temporary.simultaneous)
            .map(|temporary| placed(temporary.span)),
    );
    items.extend(
        body.statements
            .iter()
            .map(|statement| placed(statement.span)),
    );
    items
}

/// The items `body` records as its own -- outside every block it lowers
/// inline -- in the order it runs them, read from `declaration`, its
/// level's declaration parsed again from `text`, and from the text
/// itself: a method's code body's (`code_body_items`), a lazy slot's
/// getter's declaration, a real block's code body's, read again from
/// its literal, a simultaneous declaration's future block's initializer,
/// an initializer body's (`initializer_items`), a superclass clause's
/// one statement, and none of a factory, whose body is synthesized.
fn body_items(
    body: &Checked,
    declaration: &ast::ClassDeclaration,
    text: &str,
    dialect: ast::Dialect,
) -> Result<Vec<Span>, String> {
    // The arm a fallback closure's body lowers is an inline block of it.
    if body.code.stands_in() {
        return Ok(Vec::new());
    }
    if !body.enclosing.is_empty() {
        return block_items(declaration, text, dialect, body.code.source);
    }
    match &body.member {
        Member::Factory => Ok(Vec::new()),
        Member::Method(selector) => {
            let side = if body.side.is_class_side() {
                declaration.class_side.as_ref()
            } else {
                Some(&declaration.instance_side)
            };
            let method = side.and_then(|side| {
                side.methods()
                    .find(|method| pattern_selector(&method.pattern) == selector.as_str())
            });
            if let Some(method) = method {
                return Ok(code_body_items(&method.body, 0));
            }
            // A lazy slot's getter, whose one statement is the slot's
            // declaration (§6.3.3).
            declaration
                .instance_side
                .lazy_slots()
                .find(|slot| !body.side.is_class_side() && slot.name.name == selector.as_str())
                .map(|slot| vec![slot.span])
                .ok_or_else(|| format!("no method {selector} is declared in the text"))
        }
        Member::Initializer(kind) => Ok(if body.side.is_class_side() {
            // A class side writes no slot and no clause.
            Vec::new()
        } else {
            initializer_items(declaration, *kind)
        }),
        Member::Clause(index) => {
            let clause = crate::interpreter::nested::inheritance_clauses(
                declaration.superclass.as_ref(),
                &declaration.mixin_applications,
            )
            .nth(*index)
            .ok_or("a clause's body without its clause in the text")?;
            // The clause's receiver, one returned statement, as
            // `clause_receiver`, the one definition of what a clause
            // evaluates, builds it.
            Ok(vec![
                crate::interpreter::nested::clause_receiver(clause)
                    .kind
                    .span(),
            ])
        }
    }
}

/// A pattern's full selector, `at:put:` for a keyword pattern.
fn pattern_selector(pattern: &ast::MessagePattern) -> String {
    match pattern {
        ast::MessagePattern::Unary { selector, .. }
        | ast::MessagePattern::Binary { selector, .. } => selector.name.clone(),
        ast::MessagePattern::Keyword { parts, .. } => parts
            .iter()
            .map(|part| format!("{}:", part.keyword.name))
            .collect(),
    }
}

/// The items of the real block whose code's source is `block` in
/// `text`: a block literal's code body's, parsed again from its text, or,
/// for a simultaneous declaration's future block
/// (`simultaneous::future_block`), whose source is the declaration's,
/// the declaration's initializer, its one statement -- a slot of the
/// header read from `declaration`, a temporary parsed again alone in a
/// simultaneous clause.
fn block_items(
    declaration: &ast::ClassDeclaration,
    text: &str,
    dialect: ast::Dialect,
    block: Span,
) -> Result<Vec<Span>, String> {
    let unparsed = || format!("the block at {block:?} does not parse alone");
    let source = text
        .get(block.start as usize..block.end as usize)
        .ok_or_else(unparsed)?;
    if source.starts_with(dialect.brackets().block.open_text) {
        let body = ns_syntax::parse_code_body(source, dialect).map_err(|_| unparsed())?;
        let [statement] = &body.statements[..] else {
            return Err(unparsed());
        };
        let ast::StatementKind::Expression(expression) = &statement.kind else {
            return Err(unparsed());
        };
        let ast::ExpressionKind::Block(literal) = &expression.kind else {
            return Err(unparsed());
        };
        return Ok(code_body_items(&literal.body, block.start));
    }
    if let Some(slot) = declaration
        .instance_side
        .header_slots
        .iter()
        .find(|slot| slot.span == block)
    {
        return Ok(slot
            .initializer
            .iter()
            .map(|initializer| initializer.span)
            .collect());
    }
    const OPENING: &str = "|| ";
    let clause = format!("{OPENING}{source} ||");
    let body = ns_syntax::parse_code_body(&clause, dialect).map_err(|_| unparsed())?;
    let [temporary] = &body.temporaries[..] else {
        return Err(unparsed());
    };
    let opening = u32::try_from(OPENING.len()).map_err(|_| unparsed())?;
    Ok(temporary
        .initializer
        .iter()
        .map(|initializer| {
            Span::new(
                initializer.span.start - opening + block.start,
                initializer.span.end - opening + block.start,
            )
        })
        .collect())
}

/// The items of the instance side's initializer body `kind` of
/// `declaration`, in the order it runs them
/// (`compiler.md`, "The three initializer bodies";
/// `Lowerer::lower_instance_initialization_prologue`): the full body's
/// check of every `<:` clause, at their spans merged, then the
/// superclass clause's initialization at its span -- the declaration's
/// name where it writes none --, then each `<:` clause's level; the
/// standalone body's superclass alone; then, in every body, the own
/// part: each header slot with an initializer, in declaration order,
/// then each simultaneous one's resolution (§6.3.2) again, then each
/// `initExpr`.
fn initializer_items(declaration: &ast::ClassDeclaration, kind: InitializerBody) -> Vec<Span> {
    let mut items = Vec::new();
    let applied: &[ast::SuperclassClause] = match kind {
        InitializerBody::Full => &declaration.mixin_applications,
        InitializerBody::OwnPart | InitializerBody::Standalone => &[],
    };
    if kind != InitializerBody::OwnPart {
        if let (Some(first), Some(last)) = (applied.first(), applied.last()) {
            items.push(first.span.merge(last.span));
        }
        items.push(
            declaration
                .superclass
                .as_ref()
                .map_or(declaration.name.span, |clause| clause.span),
        );
        items.extend(applied.iter().map(|clause| clause.span));
    }
    let slots = &declaration.instance_side.header_slots;
    let initialized = || slots.iter().filter(|slot| slot.initializer.is_some());
    items.extend(initialized().map(|slot| slot.span));
    items.extend(
        initialized()
            .filter(|slot| slot.simultaneous)
            .map(|slot| slot.span),
    );
    items.extend(
        declaration
            .instance_side
            .initializer_expressions
            .iter()
            .map(|statement| statement.span),
    );
    items
}

/// Checks the records of `block`'s items that start in its copy at
/// `instructions`: taken in the order they were recorded, at rising
/// instructions none of which two of them share, they are one or more
/// runs -- none where the block has no item -- each the items from one on
/// to the block's end, each record ending where the next of its run
/// begins. The first run is the copy itself, from the block's first item
/// or from where a jump into the copy lands; each later one is a split
/// block's second copy, lowered right after the first and the `Jump` over
/// it, from where its fallback paths' jumps land. A run that does not
/// start at the first item starts with a record holding the target of a
/// jump from another lowering of the same item -- the fallback path of
/// the conditional the copy goes on from, in a record of that statement's
/// elsewhere -- so that a run is never cut short at its start: a join's or
/// a loop's exit jump into the next statement comes from the statement's
/// own record, not another's. A record that lowers to no instruction, the
/// block's value read in place, stands where the next begins or at the
/// run's end.
///
/// Outside its runs the copy holds nothing but what the lowering emits
/// around the items, where it emits it: before the first run, the
/// block's temporaries made fresh (`is_copy_glue`), a run of a block with
/// temporaries starting where one of their scopes does and lying wholly
/// in it -- its own evaluation's, not a nested block's that declares a
/// name again -- and one of a block without at the copy's start; between
/// two runs the one `Jump` over the second copy; and after the last --
/// or after the evaluation's start, where the copy records nothing --
/// the nil a block that answers no statement's value answers; no nil
/// drops a second copy's vector, which the body's inlined lifetimes leave
/// dead past the copy (`r[bytecode.register.inlined-lifetimes]`). Each record's own bounds are
/// held to the lowering's measure of its item (`check_inline_records`).
/// Answers whether a run starts at the first item.
fn check_inline_copy(
    code: &CompiledCode,
    metadata: &BodyMetadata,
    block: &InlineBlock,
    instructions: &std::ops::Range<u32>,
) -> Result<bool, String> {
    let items = &block.items[..];
    let mut records: Vec<&super::StatementEntry> = metadata
        .statements
        .iter()
        .filter(|statement| {
            let start = statement.instructions.start;
            items.contains(&statement.span)
                && (instructions.contains(&start)
                    || statement.instructions.is_empty() && start == instructions.end)
        })
        .collect();
    // Stable: records at one instruction stay in the order they were made.
    records.sort_by_key(|statement| statement.instructions.start);
    let refused = |what: &str| {
        Err(format!(
            "the inline block's copy {instructions:?} {what}: it records {:?}, its items are {items:?}",
            records
                .iter()
                .map(|statement| (statement.instructions.clone(), statement.span))
                .collect::<Vec<_>>()
        ))
    };
    if records
        .windows(2)
        .any(|pair| pair[1].instructions.start < pair[0].instructions.end)
    {
        return refused("records statements that overlap");
    }
    if records.is_empty() && !items.is_empty() {
        return refused("records none of the block's items");
    }
    let landed_in = |record: &super::StatementEntry| {
        (0..code.instruction_count()).any(|index| {
            let index_word = u32::try_from(index).unwrap_or(u32::MAX);
            !record.instructions.contains(&index_word)
                && crate::bytecode::jump_target(&code.instruction(index))
                    .is_some_and(|target| record.instructions.contains(&target))
                && metadata.statements.iter().any(|other| {
                    other.span == record.span
                        && other.instructions != record.instructions
                        && other.instructions.contains(&index_word)
                })
        })
    };
    // The scopes of variables named as the block's temporaries in this
    // copy: each evaluation's, from where they were made fresh to the end
    // of its items -- and those of a nested inline block that declares one
    // of the names again, which a run is told from by holding it whole.
    let scopes: Vec<std::ops::Range<u32>> = metadata
        .variables
        .iter()
        .filter_map(|variable| {
            let scope = variable.scope.as_ref()?;
            (variable.depth == 0
                && block
                    .temporaries
                    .iter()
                    .any(|name| name.as_str() == variable.name.as_str())
                && instructions.start <= scope.start
                && scope.end <= instructions.end)
                .then(|| scope.clone())
        })
        .collect();
    // Where the copy's first evaluation starts: past its temporaries made
    // fresh, at the outermost of their scopes, which an empty copy is
    // measured from too.
    let evaluation_start = if block.temporaries.is_empty() {
        instructions.start
    } else {
        scopes
            .iter()
            .map(|scope| scope.start)
            .min()
            .unwrap_or(instructions.start)
    };
    let mut from_the_first = false;
    let mut position = 0;
    let mut runs: Vec<(u32, u32)> = Vec::new();
    while position < records.len() {
        let rest: Vec<Span> = records[position..]
            .iter()
            .map(|statement| statement.span)
            .collect();
        // The item the run starts at: one whose items to the block's end
        // the records go on with -- a simultaneous temporary's span names
        // its initializer and its resolution alike.
        let from = (0..items.len()).find(|from| rest.starts_with(&items[*from..]));
        let Some(from) = from else {
            return refused("holds no run of the block's items to its end");
        };
        if from == 0 {
            from_the_first = true;
        } else if !landed_in(records[position]) {
            return refused("starts a run past the block's first item where no jump lands");
        }
        let run = &records[position..position + items.len() - from];
        if run
            .windows(2)
            .any(|pair| pair[0].instructions.end != pair[1].instructions.start)
        {
            return refused("holds a run whose records do not abut");
        }
        let (Some(first), Some(last)) = (run.first(), run.last()) else {
            return refused("holds an empty run");
        };
        runs.push((first.instructions.start, last.instructions.end));
        position += items.len() - from;
    }
    let glue_at = |index: u32| is_copy_glue(&code.instruction(index as usize));
    let first_start = runs.first().map_or(evaluation_start, |run| run.0);
    if !(instructions.start..first_start).all(glue_at) {
        return refused("holds an instruction of no record before its first");
    }
    for (index, run) in runs.iter().enumerate() {
        let starts_right = if block.temporaries.is_empty() {
            index == 0 && run.0 == instructions.start
        } else {
            scopes
                .iter()
                .any(|scope| scope.start == run.0 && run.1 <= scope.end)
        };
        if !starts_right {
            return refused("starts a run where the block's evaluation does not");
        }
    }
    // A split block's first copy ends in the `Jump` over its second, which
    // follows it at once.
    for pair in runs.windows(2) {
        let jumps_over = pair[1].0 == pair[0].1 + 1
            && matches!(
                code.instruction(pair[0].1 as usize),
                Instruction::Jump { .. }
            );
        if !jumps_over {
            return refused("holds more than a jump over its second copy between two runs");
        }
    }
    let last_end = runs.last().map_or(evaluation_start, |run| run.1);
    let nils = usize::from(block.answers_nil);
    let trailing = (last_end..instructions.end).collect::<Vec<_>>();
    let nil_at = |index: &u32| {
        matches!(
            code.instruction(*index as usize),
            Instruction::LoadLiteral {
                literal: Literal::Nil,
                ..
            }
        )
    };
    if trailing.len() != nils || !trailing.iter().all(nil_at) {
        return refused("holds an instruction of no record after its last");
    }
    Ok(from_the_first || items.is_empty())
}

/// Holds the body `code` of a fallback closure to its arm's text: it is the
/// arm lowered as an inline block, over the whole body
/// (`Lowerer::lower_arm`), and the return of its value, unless the arm
/// returned itself. Answers what `check_inline_copy` does.
fn check_arm(
    code: &CompiledCode,
    metadata: &BodyMetadata,
    text: &str,
    dialect: ast::Dialect,
) -> Result<bool, String> {
    let length = u32::try_from(code.instruction_count()).map_err(|_| "too many instructions")?;
    let mut arm = inline_block(text, dialect, metadata.source)?;
    let returns_the_value = length > 0
        && matches!(
            code.instruction(length as usize - 1),
            Instruction::ImplicitReturn { .. }
        );
    arm.answers_nil &= returns_the_value;
    check_inline_copy(
        code,
        metadata,
        &arm,
        &(0..length - u32::from(returns_the_value)),
    )
}

/// The registers of the frame the fallback closure's body `code` stands in
/// for whose values the blocks made in it are handed: each loaded with a
/// `LoadOuterLocal` right before the `MakeClosure` that hands it on, in this
/// body or in a fallback closure's it makes, each read once.
fn copied_through(code: &CompiledCode) -> HashSet<u16> {
    let mut registers = HashSet::new();
    let mut visited = HashSet::new();
    let mut pending = vec![code.clone()];
    while let Some(code) = pending.pop() {
        let mut loaded: HashMap<u16, u16> = HashMap::new();
        for instruction in code.instructions() {
            match instruction {
                Instruction::LoadOuterLocal {
                    destination, index, ..
                } => {
                    loaded.insert(destination, index);
                }
                Instruction::MakeClosure {
                    copied, code: made, ..
                } => {
                    registers.extend(copied.iter().filter_map(|copy| loaded.get(copy)));
                    loaded.clear();
                    if made.stands_in() && visited.insert(address(&made)) {
                        pending.push((*made).clone());
                    }
                }
                _ => loaded.clear(),
            }
        }
    }
    registers
}

/// Whether `instruction`, in an inline block's copy, may lie in none of
/// the copy's statement records: what the lowering emits around the
/// block's items rather than within one (`Lowerer::lower_inline_block_body`,
/// `Lowerer::begin_inlined_temporaries`) -- the nil each temporary in a
/// register starts an evaluation with, and the `MakeVector` of the
/// temporaries' vector, which stand before a copy's first run. None of
/// them is a statement's: no step stops at one, none sends, and none can
/// raise.
fn is_copy_glue(instruction: &Instruction) -> bool {
    matches!(
        instruction,
        Instruction::LoadLiteral {
            literal: Literal::Nil,
            ..
        } | Instruction::MakeVector { .. }
    )
}

/// Whether `instruction`, a body's first, stands before its first
/// statement: the body's own vector of the locals a block captures and
/// writes, which it makes before anything runs, or a lazy slot's getter's
/// test, which answers the filled slot before its one statement
/// (`Lowerer::lower_lazy_slot_getter`) -- one instruction at most, as the
/// debugger reads a body's start past its vector
/// (`stepping::first_statement`).
fn is_body_start(instruction: &Instruction) -> bool {
    matches!(
        instruction,
        Instruction::MakeVector { .. } | Instruction::ReturnSlotIfFilled { .. }
    )
}

/// Whether `end`, the instructions after a body's last statement -- or
/// after its start, where it has none --, is a body's end
/// (`Lowerer::finish_body`): nothing, for a lazy slot's getter, whose
/// statement returns; the `ImplicitReturn` of the last statement's value;
/// or the value fallen off the end answers, `self` or nil, and its
/// `ImplicitReturn`.
fn is_body_end(end: &[Instruction]) -> bool {
    match end {
        [] | [Instruction::ImplicitReturn { .. }] => true,
        [value, Instruction::ImplicitReturn { .. }] => matches!(
            value,
            Instruction::LoadSelf { .. }
                | Instruction::LoadLiteral {
                    literal: Literal::Nil,
                    ..
                }
        ),
        _ => false,
    }
}

/// Holds the records of `metadata` in the blocks `code` lowers inline,
/// `inline_blocks`, to the code: each is exactly the range the lowering
/// measured its item at in one copy (`item_ranges`, the inline
/// counterpart of `statement_program_counter`), one record for each, each
/// an item the block's text declares -- so that no record is dropped,
/// added, moved, widened or narrowed, its boundary with the next among
/// them; each is held by a record of the statement around its block, as
/// the lowering nests it; and every jump the code makes from within a
/// record lands in that record, at its end, or in another record of the
/// same statement -- a split block's fallback path, which goes on in the
/// second copy.
fn check_inline_records(
    code: &CompiledCode,
    metadata: &BodyMetadata,
    text: &str,
    dialect: ast::Dialect,
    inline_blocks: &[Span],
    item_ranges: &[ItemRange],
) -> Result<(), String> {
    let innermost_block = |span: Span| {
        inline_blocks
            .iter()
            .filter(|block| block.start <= span.start && span.end <= block.end)
            .min_by_key(|block| block.end - block.start)
            .copied()
    };
    let key = |instructions: &std::ops::Range<u32>, span: Span| {
        (instructions.start, instructions.end, span.start, span.end)
    };
    let mut recorded: Vec<_> = metadata
        .statements
        .iter()
        .filter(|statement| innermost_block(statement.span).is_some())
        .map(|statement| key(&statement.instructions, statement.span))
        .collect();
    recorded.sort_unstable();
    for range in item_ranges {
        let declared = inline_blocks.contains(&range.block)
            && inline_block(text, dialect, range.block)?
                .items
                .contains(&range.span);
        if !declared {
            return Err(format!(
                "the lowering measured {:?} at {:?} as an item of the inline block {:?}, which declares no such item",
                range.span, range.instructions, range.block
            ));
        }
    }
    let mut measured: Vec<_> = item_ranges
        .iter()
        .map(|range| key(&range.instructions, range.span))
        .collect();
    measured.sort_unstable();
    if recorded != measured {
        return Err(format!(
            "the inline statement records {recorded:?} are not the items' ranges the lowering measured, {measured:?}"
        ));
    }
    // A record in an inline block lies in a record of the statement around
    // the block -- not of every statement whose span holds it: a `<:`
    // clause's items hold each other's spans without being lowered nested.
    for nested in metadata.statements.iter() {
        let Some(block) = innermost_block(nested.span) else {
            continue;
        };
        // The arm of a fallback closure's body is lowered in no statement.
        if code.stands_in() && block == code.source {
            continue;
        }
        let around = metadata
            .statements
            .iter()
            .map(|statement| statement.span)
            .filter(|span| span.start <= block.start && block.end <= span.end && *span != block)
            .min_by_key(|span| span.end - span.start);
        let Some(around) = around else {
            return Err(format!(
                "the inline block {block:?} stands in no recorded statement"
            ));
        };
        let held = metadata.statements.iter().any(|statement| {
            statement.span == around
                && statement.instructions.start <= nested.instructions.start
                && nested.instructions.end <= statement.instructions.end
        });
        if !held {
            return Err(format!(
                "the record {:?} of {:?} lies in no record of {around:?}, the statement around its block",
                nested.instructions, nested.span
            ));
        }
    }
    for index in 0..code.instruction_count() {
        let Some(target) = crate::bytecode::jump_target(&code.instruction(index)) else {
            continue;
        };
        let index_word = u32::try_from(index).map_err(|_| "too many instructions")?;
        let innermost = metadata
            .statements
            .iter()
            .filter(|statement| statement.instructions.contains(&index_word))
            .min_by_key(|statement| statement.instructions.end - statement.instructions.start);
        let Some(innermost) = innermost else {
            continue;
        };
        let lands = innermost.instructions.contains(&target)
            || target == innermost.instructions.end
            || metadata.statements.iter().any(|other| {
                other.span == innermost.span
                    && other.instructions != innermost.instructions
                    && other.instructions.contains(&target)
            });
        if !lands {
            return Err(format!(
                "the jump at {index} leaves its statement {:?} at {:?} for {target}",
                innermost.span, innermost.instructions
            ));
        }
    }
    Ok(())
}

/// `check_body` for a body of the root declaration of the module `text`.
#[cfg(test)]
fn check_tables(
    body: &Checked,
    metadata: &BodyMetadata,
    text: &str,
    item_ranges: &[ItemRange],
) -> Result<(), String> {
    let module = ns_syntax::parse(text).map_err(|_| "the module's text does not parse")?;
    check_body(
        body,
        metadata,
        text,
        module.dialect,
        &module.root_class,
        item_ranges,
    )
}

/// Holds `metadata`, the tables of `body`, to their invariants;
/// `declaration` is its level's, parsed again from `text`.
fn check_body(
    body: &Checked,
    metadata: &BodyMetadata,
    text: &str,
    dialect: ast::Dialect,
    declaration: &ast::ClassDeclaration,
    item_ranges: &[ItemRange],
) -> Result<(), String> {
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
    // copy that lowers it from its first item: the one that runs it from
    // its start (`complete`).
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
                    // Its statements are the ones a step out of it passes:
                    // each copy of the block -- a block is lowered more than
                    // once where a split block, or a loop's fragment, lowers
                    // the code around it again
                    // (`r[vm.compiler.inlined-temporaries-split]`) -- holds
                    // the records of exactly the block's items its text
                    // declares, each wholly in the copy
                    // (`check_inline_copy`), and every send of the block in
                    // a copy lies in a record of the innermost statement
                    // around it in the same copy.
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
                    let block = inline_block(text, dialect, taken.span)?;
                    if check_inline_copy(code, metadata, &block, instructions)? {
                        complete.insert(taken.span);
                    }
                    for send in &metadata.sends {
                        if !instructions.contains(&send.index) || !within(send.call) {
                            continue;
                        }
                        let innermost = metadata
                            .statements
                            .iter()
                            .filter(|statement| {
                                within(statement.span)
                                    && statement.span.start <= send.call.start
                                    && send.call.end <= statement.span.end
                            })
                            .map(|statement| statement.span)
                            .min_by_key(|span| span.end - span.start);
                        let Some(innermost) = innermost else {
                            continue;
                        };
                        let held = metadata.statements.iter().any(|statement| {
                            statement.span == innermost
                                && instructions.contains(&statement.instructions.start)
                                && statement.instructions.contains(&send.index)
                        });
                        if !held {
                            return Err(format!(
                                "the send at {} lies in no statement of its copy {instructions:?} of the inline block",
                                send.index
                            ));
                        }
                    }
                    // A record lies in a copy: it starts inside it, or,
                    // lowering to nothing, at its end, as
                    // `check_inline_copy` takes it.
                    let held_by_a_copy = |held: &std::ops::Range<u32>| {
                        let start = held.start;
                        metadata
                            .block_sends
                            .iter()
                            .flat_map(|entry| entry.blocks.iter())
                            .any(|other| {
                                other.span == taken.span
                                    && matches!(
                                        &other.place,
                                        BlockPlace::Inline(range)
                                            if range.contains(&start)
                                                || held.is_empty() && start == range.end
                                    )
                            })
                    };
                    let outside = metadata.statements.iter().find(|statement| {
                        taken.span.start <= statement.span.start
                            && statement.span.end <= taken.span.end
                            && !held_by_a_copy(&statement.instructions)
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
    // A body's own records -- in no block it lowers inline -- are those
    // of exactly the items its text declares, each lowered once, in the
    // order it runs them, at rising instructions: so a record dropped,
    // moved onto another's instructions or labelled with another's span
    // is refused. And every record is one of the body's items or of a
    // block it lowers inline, whose copies `check_inline_copy` held to
    // its items.
    let expected = body_items(body, declaration, text, dialect)?;
    if code.stands_in() && !check_arm(code, metadata, text, dialect)? {
        return Err("the fallback closure's body does not hold all its arm's statements".into());
    }
    let inline_blocks: Vec<Span> = metadata
        .block_sends
        .iter()
        .flat_map(|entry| entry.blocks.iter())
        .filter(|taken| matches!(taken.place, BlockPlace::Inline(_)))
        .map(|taken| taken.span)
        .chain(code.stands_in().then_some(metadata.source))
        .collect();
    for (index, statement) in metadata.statements.iter().enumerate() {
        if metadata.statements[index + 1..].contains(statement) {
            return Err(format!(
                "the statement at {:?} is recorded twice at {:?}",
                statement.span, statement.instructions
            ));
        }
    }
    let mut own: Vec<&super::StatementEntry> = metadata
        .statements
        .iter()
        .filter(|statement| {
            !inline_blocks
                .iter()
                .any(|block| block.start <= statement.span.start && statement.span.end <= block.end)
        })
        .collect();
    own.sort_by_key(|statement| statement.instructions.start);
    if own
        .windows(2)
        .any(|pair| pair[0].instructions.end != pair[1].instructions.start)
    {
        return Err("the body's own statement records do not abut".to_string());
    }
    // Around them the body holds only what its lowering emits outside a
    // statement (`is_body_start`, `is_body_end`); a factory's body is
    // synthesized whole, and a fallback closure's is its arm
    // (`check_arm`).
    if !factory && !code.stands_in() {
        let instruction_at = |index: u32| code.instruction(index as usize);
        let index = u32::from(length > 0 && is_body_start(&instruction_at(0)));
        let own_start = own
            .first()
            .map_or(index, |statement| statement.instructions.start);
        if index != own_start {
            return Err(format!(
                "the body holds {:?} at {index}, before its first statement, in none",
                instruction_at(index.min(length.saturating_sub(1)))
            ));
        }
        let own_end = own
            .last()
            .map_or(own_start, |statement| statement.instructions.end);
        let end: Vec<Instruction> = (own_end..length).map(instruction_at).collect();
        if !is_body_end(&end) {
            return Err(format!(
                "the body holds {end:?} after its last statement, which is no body's end"
            ));
        }
    }
    let recorded: Vec<Span> = own.iter().map(|statement| statement.span).collect();
    if recorded != expected {
        return Err(format!(
            "the body records {recorded:?} as its own, where its text declares {expected:?}"
        ));
    }
    // Each of them is the statement the lowering ran, the range a step
    // stops at: the body's statement ranges, one each, in order. A fallback
    // closure's body has its arm's items for them, one of a second copy
    // with two ranges.
    if code.stands_in() {
        let mut measured: Vec<_> = item_ranges
            .iter()
            .filter(|item| item.block == metadata.source)
            .map(|item| {
                (
                    item.instructions.start as usize,
                    item.instructions.end as usize,
                )
            })
            .collect();
        let mut ranges: Vec<_> = lowered_ranges
            .iter()
            .map(|(_, range)| (range.start, range.end))
            .collect();
        measured.sort_unstable();
        ranges.sort_unstable();
        if measured != ranges {
            return Err(format!(
                "the fallback closure's statement ranges {ranges:?} are not its arm's items', {measured:?}"
            ));
        }
    }
    let lowered = lowered_ranges.iter().map(|(_, range)| range.clone());
    let own_ranges = own.iter().map(|statement| {
        statement.instructions.start as usize..statement.instructions.end as usize
    });
    if !code.stands_in() && !own_ranges.eq(lowered) {
        return Err(format!(
            "the body's own statement records {:?} are not its statement ranges {:?}",
            own.iter()
                .map(|statement| statement.instructions.clone())
                .collect::<Vec<_>>(),
            lowered_ranges
        ));
    }
    let mut declared: HashSet<Span> = expected.into_iter().collect();
    for block in &inline_blocks {
        declared.extend(inline_block(text, dialect, *block)?.items);
    }
    if let Some(statement) = metadata
        .statements
        .iter()
        .find(|statement| !declared.contains(&statement.span))
    {
        return Err(format!(
            "the statement record at {:?} names {:?}, an item of neither the body nor a block it lowers inline",
            statement.instructions, statement.span
        ));
    }
    check_inline_records(code, metadata, text, dialect, &inline_blocks, item_ranges)?;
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
    let enclosing = metadata.enclosing.list();
    if enclosing.iter().any(|variable| variable.depth == 0)
        || metadata.variables.iter().any(|variable| variable.depth > 0)
    {
        return Err("a variable stands in the wrong one of the body's two tables".to_string());
    }
    for variable in metadata.variables.iter().chain(&enclosing) {
        // The place `Maker` says that a temporary of an inlined block around
        // the body is where the frame that made the closure keeps it: only
        // such a one is looked for there, by its block. And a stop alone
        // says that a variable is nowhere.
        if variable.place == VariablePlace::Maker
            && (variable.depth == 0 || variable.block.is_none())
        {
            return Err(format!(
                "the variable {} is left to the closure's maker, but is no temporary of an inlined block around the body",
                variable.name
            ));
        }
        if variable.place == VariablePlace::Nowhere {
            return Err(format!("the variable {} is nowhere", variable.name));
        }
        // An inlined block's temporary is in scope over its block and no
        // other variable over less than the body.
        if variable.depth == 0 && variable.block.is_some() != variable.scope.is_some() {
            return Err(format!(
                "the variable {} has a block without a scope, or a scope without a block",
                variable.name
            ));
        }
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
        // bounds a variable's scope. Its end, which a frame waiting on the
        // block's last send stands at, is an instruction of the body, or
        // the body's end where a fallback closure's arm ends in a return,
        // past which no frame stands.
        if let Some(scope) = &variable.scope
            && (variable.depth != 0 || scope.start > scope.end || scope.end > length)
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
                        Instruction::MakeClosure { copied, code, .. }
                            if copied.contains(&register)
                                || code.stands_in() && copied_through(&code).contains(&register)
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
            VariablePlace::Maker | VariablePlace::Nowhere => {}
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

    use super::super::{BlockSendEntry, EnclosingVariables, TakenBlock, VariableEntry};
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

    /// The inline items' ranges the lowering measured for `body`, compiled
    /// again as the check compiles it.
    fn item_ranges_of(mutator: &mut Mutator<'_>, body: &Checked) -> Rc<[ItemRange]> {
        let lowering = mutator.lowering;
        compile_level_checked(mutator, &body.side, lowering)
            .expect("the level")
            .item_ranges
            .get(&address(&body.code))
            .cloned()
            .unwrap_or_else(|| Rc::from([]))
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
                let ranges = item_ranges_of(mutator, &block);
                assert_eq!(check_tables(&block, &metadata, SOURCE, &ranges), Ok(()));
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

                let mut listed = metadata.enclosing.list();
                assert!(!listed.is_empty(), "the method's variables");
                listed[0].copied_by = Box::new([0]);
                let mut enclosing_copied = metadata.clone();
                enclosing_copied.enclosing = EnclosingVariables::Listed(listed.into());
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
                    assert!(check_tables(&block, &metadata, SOURCE, &ranges).is_err(), "{what}");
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

    /// `NESTED_SPLIT` whose split blocks' temporaries take their first
    /// values in their declarations: each initializer an item of its
    /// block, its store the item's last instruction.
    const INITIALIZED_SPLIT: &str = indoc! {"
        class Root = Object new (
        ) (
          public m: receiver = (
            | turn ::= 0. |
            [turn < 2] whileTrue: [
              | total ::= turn. |
              true ifTrue: [
                | inner ::= total + 1. other = inner * 2. |
                receiver ifTrue: [inner:: inner + other. total:: total + inner].
                inner printString.
              ].
              turn:: turn + 1.
            ].
          )
        ) : ()
    "};

    /// A block made in an inlined block the method evaluates once, not
    /// handed the inlined block's temporary.
    const CLAIMED: &str = indoc! {"
        class Root = Object new (
        ) (
          public m: receiver = (
            | total |
            total:: 0.
            true ifTrue: [
              | turn |
              turn:: 1.
              receiver value: [total:: total + 1].
              turn
            ].
            ^total
          )
        ) : ()
    "};

    // spec: vm.compiler.debug-tables-describe-their-body
    // spec: vm.compiler.inlined-temporaries-fresh
    #[test]
    fn a_variable_wrongly_left_to_the_closures_maker_fails_the_check() {
        let mut interpreter = loaded_from(CLAIMED, Lowering::Optimized);
        interpreter.enter(|mutator| {
            let root = mutator
                .heap
                .mixin_ids()
                .into_iter()
                .filter_map(|id| Some((id, mutator.heap.mixin(id)?)))
                .find(|(_, mixin)| mixin.name.as_str() == "Root" && !mixin.shipped)
                .expect("the module's root");
            // The block made in the inlined block, by the method or by the
            // conditional's fallback closure, not that closure.
            let block = level_bodies(mutator, root.0, &root.1)
                .into_iter()
                .find(|body| {
                    body.enclosing.len() == 1
                        && body.code.source.text(CLAIMED) == "[total:: total + 1]"
                })
                .expect("the block");
            let ranges = item_ranges_of(mutator, &block);
            let origin = BodyOrigin {
                mixin: Rc::clone(&block.side),
                member: block.member.clone(),
            };
            let metadata = (*Cache::metadata(mutator, &block.code, &origin)
                .expect("the block's tables"))
            .clone();
            assert_eq!(check_tables(&block, &metadata, CLAIMED, &ranges), Ok(()));
            let turn = Symbol::intern("turn");
            let listed = metadata.enclosing.list();
            let left = listed
                .iter()
                .position(|variable| variable.name == turn)
                .expect("the block sees turn");
            assert_eq!(listed[left].place, VariablePlace::Maker);
            let changed = |change: &dyn Fn(&mut VariableEntry)| {
                let mut listed = listed.clone();
                change(&mut listed[left]);
                BodyMetadata {
                    enclosing: EnclosingVariables::Listed(listed.into()),
                    ..metadata.clone()
                }
            };
            let broken = [
                (
                    "a frame's own variable left to the maker",
                    changed(&|variable| variable.block = None),
                ),
                (
                    "a variable of the body's own left to the maker",
                    changed(&|variable| variable.depth = 0),
                ),
                (
                    "a variable nowhere",
                    changed(&|variable| variable.place = VariablePlace::Nowhere),
                ),
            ];

            for (what, broken) in broken {
                assert!(
                    check_tables(&block, &broken, CLAIMED, &ranges).is_err(),
                    "{what}"
                );
            }
        });
    }

    /// `NESTED_SPLIT` whose inner block begins with a conditional that
    /// sends nothing, whose join jumps to the next statement.
    const PREFIXED_SPLIT: &str = indoc! {"
        class Root = Object new (
        ) (
          public m: receiver = (
            | turn ::= 0. |
            [turn < 2] whileTrue: [
              | total |
              total:: turn.
              true ifTrue: [
                | inner |
                true ifTrue: [inner:: 7].
                inner:: total.
                receiver ifTrue: [inner:: inner + 1. total:: total + inner].
                inner printString.
              ].
              turn:: turn + 1.
            ].
          )
        ) : ()
    "};

    /// `PREFIXED_SPLIT` with a loop that sends nothing, whose exit jumps
    /// to the next statement, in place of the conditional.
    const LOOP_PREFIXED_SPLIT: &str = indoc! {"
        class Root = Object new (
        ) (
          public m: receiver = (
            | turn ::= 0. |
            [turn < 2] whileTrue: [
              | total |
              total:: turn.
              true ifTrue: [
                | inner |
                [inner isNil] whileTrue: [inner:: 7].
                inner:: total.
                receiver ifTrue: [inner:: inner + 1. total:: total + inner].
                inner printString.
              ].
              turn:: turn + 1.
            ].
          )
        ) : ()
    "};

    /// Methods, real blocks, a lazy slot's getter, a simultaneous clause
    /// of temporaries and of slots, and the three initializer bodies of a
    /// declaration with a superclass clause, a `<:` clause and a body.
    const EVERY_BODY: &str = indoc! {"
        class Root = Object new (
        ) (
          class Base start: value = Object new (
            ||
              public left = [right + 1].
              public right = value * 2.
            ||
          ) (
          ) : ()

          class Marker withTag: aTag = Object new (
            |
              public tag = aTag.
              public size ::= tag size.
            |
            tag printString.
            size printString.
          ) (
          ) : ()

          class Applied factor: factor = Base start: factor + 1 <: Marker withTag: factor printString (
            |
              plain = factor + 3.
              other ::= plain + 4.
            |
            plain printString.
            other printString.
          ) (
            lazy public counted = plain + 5.

            public n: receiver = (
              ||
                first = [second + 1].
                second = receiver.
              ||
              first printString.
              ^second
            )

            public m: receiver = (
              | total ::= 0. turn |
              turn:: receiver.
              [:each | each printString. total:: total + each. turn:: each] value: receiver.
              receiver ifTrue: [total:: 1. turn:: 2].
              ^total
            )
          ) : (
            public make: count = (
              | made |
              made:: self factor: count.
              ^made
            )
          )
        ) : ()
    "};

    /// Inline blocks nested in inline blocks: a conditional in a loop's
    /// body, conditionals in a conditional's arm, an arm that answers nil,
    /// an arm of a temporary and no statement, and a loop's condition that
    /// declares again a temporary of the arm around it.
    const NESTED_INLINE: &str = indoc! {"
        class Root = Object new (
        ) (
          public between: receiver = (
            | total ::= 0. |
            [total < 5] whileTrue: [
              total:: total + 1.
              receiver ifFalse: [total:: total + 2].
            ].
            receiver
                ifTrue: [
                  receiver ifFalse: [total:: 3].
                  [total > 9] whileFalse: [total:: total + 4].
                ]
                ifFalse: [nil].
            receiver ifTrue: [ | unused | ].
            receiver
                ifTrue: [
                  | shadowed |
                  [
                    | shadowed |
                    shadowed:: 1.
                    shadowed isNil
                  ] whileTrue: [total:: total + 1].
                  shadowed:: 2.
                ].
            ^total
          )
        ) : ()
    "};

    /// Every alteration of `records`, the records of a body of `length`
    /// instructions, the check is tried on, named: each record dropped,
    /// duplicated, its start or its end moved by one or to every other
    /// position, emptied at its start or its end, moved onto every other
    /// record's instructions, labelled with every other record's
    /// statement, swapped with every record of another statement, and
    /// moved at its width to every position; an extra record of each
    /// record's statement, empty or at its width, at every position; every
    /// pair of records dropped; and every boundary -- a position some
    /// record ends at -- moved to every position, the records that end and
    /// those that start there moving together, with the empty records
    /// there and without them.
    fn alterations(
        records: &[super::super::StatementEntry],
        text: &str,
        length: u32,
    ) -> Vec<(String, Vec<super::super::StatementEntry>)> {
        let named = |index: usize| {
            format!(
                "{:?} at {:?}",
                records[index].span.text(text),
                records[index].instructions
            )
        };
        let mut altered = Vec::new();
        let mut with = |what: String, change: &dyn Fn(&mut Vec<super::super::StatementEntry>)| {
            let mut statements = records.to_vec();
            change(&mut statements);
            altered.push((what, statements));
        };
        for index in 0..records.len() {
            let range = records[index].instructions.clone();
            with(format!("{} dropped", named(index)), &|statements| {
                statements.remove(index);
            });
            with(format!("{} duplicated", named(index)), &|statements| {
                statements.insert(index, statements[index].clone());
            });
            let shifted: [(&str, Option<std::ops::Range<u32>>); 6] = [
                (
                    "start moved back",
                    range.start.checked_sub(1).map(|start| start..range.end),
                ),
                (
                    "start moved on",
                    (range.start < range.end).then(|| range.start + 1..range.end),
                ),
                (
                    "end moved back",
                    (range.start < range.end).then(|| range.start..range.end - 1),
                ),
                ("end moved on", Some(range.start..range.end + 1)),
                ("emptied at its start", Some(range.start..range.start)),
                ("emptied at its end", Some(range.end..range.end)),
            ];
            for (what, moved) in shifted {
                if let Some(moved) = moved {
                    with(format!("{} {what}", named(index)), &|statements| {
                        statements[index].instructions = moved.clone();
                    });
                }
            }
            for position in 0..=length {
                if position <= range.end {
                    with(
                        format!("{} its start set to {position}", named(index)),
                        &|statements| statements[index].instructions.start = position,
                    );
                }
                if position >= range.start {
                    with(
                        format!("{} its end set to {position}", named(index)),
                        &|statements| statements[index].instructions.end = position,
                    );
                }
                with(
                    format!("{} recorded again empty at {position}", named(index)),
                    &|statements| {
                        statements.push(super::super::StatementEntry {
                            instructions: position..position,
                            span: records[index].span,
                        });
                    },
                );
                let width = range.end - range.start;
                if position + width <= length {
                    with(
                        format!("{} moved at its width to {position}", named(index)),
                        &|statements| {
                            statements[index].instructions = position..position + width;
                        },
                    );
                    with(
                        format!("{} recorded again at its width at {position}", named(index)),
                        &|statements| {
                            statements.push(super::super::StatementEntry {
                                instructions: position..position + width,
                                span: records[index].span,
                            });
                        },
                    );
                }
            }
            for other in index + 1..records.len() {
                with(
                    format!("{} and {} dropped", named(index), named(other)),
                    &|statements| {
                        statements.remove(other);
                        statements.remove(index);
                    },
                );
            }
            for other in 0..records.len() {
                if other == index {
                    continue;
                }
                with(
                    format!("{} moved onto {}", named(index), named(other)),
                    &|statements| {
                        statements[index].instructions = records[other].instructions.clone();
                    },
                );
                with(
                    format!("{} relabelled as {}", named(index), named(other)),
                    &|statements| {
                        statements[index].span = records[other].span;
                    },
                );
                if other > index && records[other].span != records[index].span {
                    with(
                        format!("{} swapped with {}", named(index), named(other)),
                        &|statements| {
                            statements[index].instructions = records[other].instructions.clone();
                            statements[other].instructions = records[index].instructions.clone();
                        },
                    );
                }
            }
        }
        let mut boundaries: Vec<u32> = records
            .iter()
            .map(|record| record.instructions.end)
            .collect();
        boundaries.sort_unstable();
        boundaries.dedup();
        for boundary in boundaries {
            for position in 0..=length {
                if position == boundary {
                    continue;
                }
                for with_empty in [true, false] {
                    with(
                        format!(
                            "the boundary at {boundary} moved to {position}{}",
                            if with_empty {
                                ", its empty records with it"
                            } else {
                                ""
                            }
                        ),
                        &|statements| {
                            for statement in statements.iter_mut() {
                                let empty = statement.instructions.is_empty();
                                if empty && !with_empty {
                                    continue;
                                }
                                if statement.instructions.end == boundary {
                                    statement.instructions.end = position;
                                }
                                if statement.instructions.start == boundary {
                                    statement.instructions.start = position;
                                }
                            }
                        },
                    );
                }
            }
        }
        altered
    }

    /// Every alteration (`alterations`) of the statement records of every
    /// body of every level of the module `source`, under `lowering`, that
    /// the check accepts, and the bodies it tried, described.
    fn accepted_alterations(source: &str, lowering: Lowering) -> (Vec<String>, HashSet<String>) {
        let module = ns_syntax::parse(source).expect("parse");
        let mut interpreter = loaded_from(source, lowering);
        interpreter.enter(|mutator| {
            let mut accepted = Vec::new();
            let mut tried = HashSet::new();
            for id in mutator.heap.mixin_ids() {
                let Some(mixin) = mutator.heap.mixin(id) else {
                    continue;
                };
                if mixin.is_class_side() {
                    continue;
                }
                let (module_root, path) = mutator.path_from_module_root(id);
                let in_the_module = mutator
                    .heap
                    .mixin(module_root)
                    .is_some_and(|root| root.name.as_str() == "Root" && !root.shipped);
                if !in_the_module {
                    continue;
                }
                let declaration =
                    find_declaration(&module.root_class, &path).expect("the declaration");
                let item_ranges = compile_level_checked(mutator, &mixin, lowering)
                    .expect("the level")
                    .item_ranges;
                for body in level_bodies(mutator, id, &mixin) {
                    let ranges = item_ranges
                        .get(&address(&body.code))
                        .map_or(&[][..], |ranges| ranges);
                    let origin = BodyOrigin {
                        mixin: Rc::clone(&body.side),
                        member: body.member.clone(),
                    };
                    let described = describe(mixin.name.as_str(), &body);
                    let Some(metadata) = Cache::metadata(mutator, &body.code, &origin) else {
                        panic!("{described} has no tables");
                    };
                    let metadata = (*metadata).clone();
                    assert_eq!(
                        check_body(
                            &body,
                            &metadata,
                            source,
                            module.dialect,
                            declaration,
                            ranges
                        ),
                        Ok(())
                    );
                    let records = metadata.statements.to_vec();
                    if !records.is_empty() {
                        tried.insert(described.clone());
                    }
                    let ordered = |statements: &[super::super::StatementEntry]| {
                        let mut keys: Vec<_> = statements
                            .iter()
                            .map(|statement| {
                                (
                                    statement.instructions.start,
                                    statement.instructions.end,
                                    statement.span.start,
                                    statement.span.end,
                                )
                            })
                            .collect();
                        keys.sort_unstable();
                        keys
                    };
                    let original = ordered(&records);
                    let length =
                        u32::try_from(body.code.instruction_count()).expect("a short body");
                    for (what, statements) in alterations(&records, source, length) {
                        // The same records in another order are the same
                        // tables.
                        if ordered(&statements) == original {
                            continue;
                        }
                        let mut altered = metadata.clone();
                        altered.statements = statements.into();
                        if check_body(&body, &altered, source, module.dialect, declaration, ranges)
                            .is_ok()
                        {
                            accepted.push(format!("{lowering:?} {described}: {what}"));
                        }
                    }
                }
            }
            (accepted, tried)
        })
    }

    // spec: vm.compiler.debug-tables-describe-their-body
    // spec: vm.compiler.inlined-temporaries-split
    #[test]
    fn a_statement_recorded_in_another_copy_of_its_block_fails_the_check() {
        // The inner block is lowered in each copy of the split loop body,
        // a copy of its own each, and twice in the second: every
        // alteration of a statement record (`alterations`) is refused,
        // whether the statement sends or not, whether a jump into the
        // next statement ends it, whether it lies in a block lowered
        // inline, nested in another, or in the method itself.
        for source in [
            NESTED_SPLIT,
            PREFIXED_SPLIT,
            LOOP_PREFIXED_SPLIT,
            INITIALIZED_SPLIT,
            NESTED_INLINE,
        ] {
            for lowering in [Lowering::Optimized, Lowering::Reference] {
                let (accepted, _) = accepted_alterations(source, lowering);
                assert!(accepted.is_empty(), "accepted: {accepted:#?}");
            }
        }
    }

    // spec: vm.compiler.debug-tables-describe-their-body
    #[test]
    fn a_statement_record_dropped_moved_swapped_or_relabelled_fails_the_check() {
        // Every body of every level -- methods, real blocks, a lazy slot's
        // getter, a future's block, the three initializer bodies and the
        // superclass clause --, each record of its tables altered
        // (`alterations`): each is refused, under both lowerings.
        for lowering in [Lowering::Optimized, Lowering::Reference] {
            let (accepted, kinds) = accepted_alterations(EVERY_BODY, lowering);
            assert!(accepted.is_empty(), "accepted: {accepted:#?}");
            for kind in [
                "Applied>>m:",
                "Applied>>n:",
                "Applied>>counted",
                "Applied class>>make:",
                "Applied superclass clause",
            ] {
                assert!(
                    kinds.contains(kind),
                    "{lowering:?}: no {kind} among {kinds:?}"
                );
            }
            let initializers = kinds
                .iter()
                .filter(|kind| kind.starts_with("Applied ") && kind.contains("initializer"))
                .count();
            assert_eq!(initializers, 3, "{lowering:?}: {kinds:?}");
            assert!(
                kinds
                    .iter()
                    .filter(|kind| kind.contains("(a block at depth"))
                    .count()
                    >= 3,
                "{lowering:?}: too few blocks among {kinds:?}"
            );
        }
    }
}
