//! Compiling a declaration's level again for the debugger's metadata
//! (`docs/design/debugger.md`, decisions 5, 11 and 12, "Compiling the
//! metadata again"). The level is found by its declaration's path in its
//! module's current text, compiled with a `MetadataCollector`, and each
//! running body paired with the body compiled again in the same place; a
//! pair gets the tables only when the two compile alike
//! (`bytecode::compiles_alike`). What is compiled is only compared and its
//! tables kept: it is registered nowhere, installed nowhere and never run.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ns_syntax::{Span, ast};

use super::{
    BodyMetadata, EnclosingVariables, ItemRange, MetadataCollector, VariableEntry, VariablePlace,
    address,
};
use crate::Symbol;
use crate::bytecode::{CompiledCode, compiles_alike};
use crate::compiler::Lowering;
use crate::heap::MixinId;
use crate::interpreter::Mutator;
use crate::interpreter::core_library::{
    KERNEL_MODULE, SHIPPED_MODULES, resolved_shipped_module, shipped_module_text,
};
use crate::interpreter::edit::find_declaration;
use crate::interpreter::instantiate::{InitializerBody, ModuleSource, pattern_parameter_count};
use crate::mixin::{MethodEntry, Mixin};
use crate::types::{ResolvedModule, SourceOrigin};

/// Which body of which declaration a frame runs.
pub(crate) struct BodyOrigin {
    /// The version of the mixin the frame's level applies -- possibly one
    /// an edit superseded, which keeps its id (`Heap::known_mixin_id`).
    /// Held while the metadata is looked up, by a step's recorded call
    /// (`stepping::RecordedCall`) until the step's stop names it, and by
    /// the names a stop keeps (`StopValues::bodies`) until the stop runs
    /// anything or ends: no other cache keeps a mixin, so that a
    /// superseded version is dropped as soon as nothing runs it and no
    /// step in progress names a call of it. A stop's names delay that
    /// for no version: the stopped frame runs the version they hold, and
    /// no full collection runs while they stand.
    pub(crate) mixin: Rc<Mixin>,
    pub(crate) member: Member,
}

/// The member of a mixin a body belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Member {
    /// A method, or a lazy slot's getter, of the mixin's side.
    Method(Symbol),
    Initializer(InitializerBody),
    /// An inheritance clause's body, by its index in `Mixin::clause_codes`.
    Clause(usize),
    /// The primary factory, whose body is synthesized from its arity
    /// (`compiler::factory_body`), so that a frame of it may run a body no
    /// mixin holds: a host's `instantiate` builds its own.
    Factory,
}

/// Each running body of a level, blocks included, with its metadata, or
/// `None` where the body compiled again differs.
pub(crate) type PairedBodies = Vec<(Rc<CompiledCode>, Option<Rc<BodyMetadata>>)>;

/// A level compiled again: its paired bodies, the factory's metadata,
/// which any body of the factory's arity takes, and the module's text it
/// was compiled from, which every span of the metadata counts in.
pub(crate) struct LevelAgain {
    pub(crate) pairs: PairedBodies,
    /// The inline items' ranges of each running body paired alike, by its
    /// address, where the level was compiled again by a collector that
    /// keeps them (`compile_level_checked`): the oracle's ground truth.
    pub(crate) item_ranges: HashMap<usize, Rc<[ItemRange]>>,
    pub(crate) factory: FactoryAgain,
    pub(crate) text: Rc<str>,
}

/// The factory's metadata as the class header gives it (decision 12), and
/// the arity of the body it belongs to.
pub(crate) struct FactoryAgain {
    pub(crate) argument_count: usize,
    pub(crate) metadata: Rc<BodyMetadata>,
}

impl FactoryAgain {
    /// The factory's metadata when `code` is the factory body of its
    /// arity, as every factory of that arity runs.
    pub(crate) fn metadata_of(&self, code: &CompiledCode) -> Option<Rc<BodyMetadata>> {
        let body =
            crate::compiler::factory_body(u16::try_from(self.argument_count).unwrap_or(u16::MAX));
        compiles_alike(code, &body).then(|| Rc::clone(&self.metadata))
    }
}

/// Compiles the level of `running`'s declaration again -- its own methods,
/// initializer bodies, clause and class side, never its nested
/// declarations -- under `lowering`, collecting, and answers each running
/// body of that level, blocks included, paired with its metadata: those of
/// `running`'s side, and for an instance side those of its class side too.
/// `None` when the module has no text, or the text does not parse, resolve
/// or hold the declaration -- an image's text is untrusted, so none of them
/// panics.
#[cfg(test)]
pub(crate) fn compile_level_again(
    mutator: &mut Mutator<'_>,
    running: &Rc<Mixin>,
    lowering: Lowering,
) -> Option<PairedBodies> {
    compile_level(mutator, running, lowering).map(|level| level.pairs)
}

/// `compile_level_again`, with the factory's metadata beside the pairs.
pub(crate) fn compile_level(
    mutator: &mut Mutator<'_>,
    running: &Rc<Mixin>,
    lowering: Lowering,
) -> Option<LevelAgain> {
    compile_level_in(mutator, running, lowering, None).map(|(level, _)| level)
}

/// `compile_level`, from `text` in place of the module's current text
/// where it is given -- a program module's text with one member's source
/// replaced, which no cache keeps -- with the level compiled again beside
/// it, which says where each member stands in the text. A shipped
/// module's text is the binary's and is never replaced: `None` for one
/// given another.
pub(crate) fn compile_level_in(
    mutator: &mut Mutator<'_>,
    running: &Rc<Mixin>,
    lowering: Lowering,
    text: Option<String>,
) -> Option<(LevelAgain, Mixin)> {
    compile_level_collecting(mutator, running, lowering, text, MetadataCollector::new())
}

/// `compile_level`, keeping beside the pairs the inline items' ranges of
/// each body paired alike, measured by the lowering
/// (`super::ItemRange`): what the metadata oracle holds each inline
/// statement's record to.
pub(crate) fn compile_level_checked(
    mutator: &mut Mutator<'_>,
    running: &Rc<Mixin>,
    lowering: Lowering,
) -> Option<LevelAgain> {
    compile_level_collecting(
        mutator,
        running,
        lowering,
        None,
        MetadataCollector::keeping_item_ranges(),
    )
    .map(|(level, _)| level)
}

/// `compile_level_in` through `collector`.
fn compile_level_collecting(
    mutator: &mut Mutator<'_>,
    running: &Rc<Mixin>,
    lowering: Lowering,
    text: Option<String>,
    collector: MetadataCollector,
) -> Option<(LevelAgain, Mixin)> {
    let instance_id = declaration_id(mutator, running)?;
    let (module_root, path) = mutator.path_from_module_root(instance_id);
    // Asked of the module's root, not of `running`: a class side
    // synthesized for a shipped declaration is not marked shipped.
    let root_mixin = mutator.heap.mixin(module_root)?;
    let (resolved, source, module_text) = if root_mixin.shipped {
        if text.is_some() {
            return None;
        }
        shipped_resolution(root_mixin.name.as_str())?
    } else {
        let (text, given) = match text {
            Some(text) => (text, true),
            None => (mutator.heap.module_source(module_root)?, false),
        };
        let module = ns_syntax::parse(&text).ok()?;
        let text = if given {
            Rc::from(text)
        } else {
            mutator.debug_metadata.module_text(module_root, text)
        };
        // Never `resolve_kernel`: only shipped source records mirror
        // sends.
        let resolved = crate::resolver::resolve(
            module,
            Rc::clone(&text),
            SourceOrigin::Embedded("<debugger>".into()),
        )
        .ok()?;
        (Rc::new(resolved), ModuleSource::User, text)
    };
    let root = &resolved.module.root_class;
    let declaration = find_declaration(root, &path)?;
    let fresh = mutator.mixin_level(
        declaration,
        root,
        &resolved.bindings,
        source,
        &module_text,
        lowering,
        Some(&collector),
        |_| Vec::new(),
    );
    let factory = factory_again(declaration);
    let mut pairing = Pairing {
        collector: &collector,
        taken: HashMap::new(),
        taken_ranges: HashMap::new(),
        item_ranges: HashMap::new(),
        seen: HashSet::new(),
        factory: &factory,
        pairs: Vec::new(),
    };
    if running.is_class_side() {
        pairing.side(running, fresh.class_side.as_deref());
    } else {
        pairing.side(running, Some(&fresh));
        // A declared class side, or the one synthesized for a declaration
        // that declares none, which holds the factory alone.
        let class_side = running
            .class_side
            .clone()
            .or_else(|| mutator.metaclass_mixins.get(&instance_id).cloned());
        if let Some(class_side) = class_side {
            pairing.side(&class_side, fresh.class_side.as_deref());
        }
    }
    let pairs = pairing.pairs;
    let item_ranges = pairing.item_ranges;
    Some((
        LevelAgain {
            pairs,
            item_ranges,
            factory,
            text: module_text,
        },
        fresh,
    ))
}

/// The root body of `member` in `side`; `None` for the factory, whose
/// body is synthesized from its arity and has no source.
pub(crate) fn member_code(side: &Mixin, member: &Member) -> Option<Rc<CompiledCode>> {
    match member {
        Member::Method(selector) => side
            .compiled_method(*selector)
            .map(|method| Rc::clone(&method.code)),
        Member::Initializer(kind) => kind.code_of(side),
        Member::Clause(index) => side.clause_codes.get(*index).cloned(),
        Member::Factory => None,
    }
}

/// Every body of `declaration`'s level -- its methods, initializer
/// bodies, clause and class side, never its nested declarations -- and
/// every block they create, compiled from a resolution no interpreter
/// loaded, each with the metadata collected for it: the bodies a module's
/// `SetBreakpoints` would resolve against had it been loaded, compiled by
/// the same function `compile_level` compiles a loaded level again with.
/// Each body is paired with itself, so that what is answered is exactly
/// what a pairing would keep. `source` is the kind the module is compiled
/// as when it is loaded: a shipped module's is its boot's
/// (`shipped_resolution`). Registers nothing and runs nothing.
pub(crate) fn compile_unloaded_level(
    mutator: &mut Mutator<'_>,
    resolved: &ResolvedModule,
    declaration: &ast::ClassDeclaration,
    source: ModuleSource,
    lowering: Lowering,
) -> PairedBodies {
    let collector = MetadataCollector::new();
    let fresh = mutator.mixin_level(
        declaration,
        &resolved.module.root_class,
        &resolved.bindings,
        source,
        &resolved.source,
        lowering,
        Some(&collector),
        |_| Vec::new(),
    );
    let factory = factory_again(declaration);
    let mut pairing = Pairing {
        collector: &collector,
        taken: HashMap::new(),
        taken_ranges: HashMap::new(),
        item_ranges: HashMap::new(),
        seen: HashSet::new(),
        factory: &factory,
        pairs: Vec::new(),
    };
    pairing.side(&fresh, Some(&fresh));
    if let Some(class_side) = fresh.class_side.as_deref() {
        pairing.side(class_side, Some(class_side));
    }
    pairing.pairs
}

/// The id of the declaration `running` is a version of, or of whose
/// class side it is a version; `None` for a mixin no heap registered.
fn declaration_id(mutator: &Mutator<'_>, running: &Rc<Mixin>) -> Option<MixinId> {
    // A class side's declaration is its instance side's. A class side no
    // metaclass applies yet has no id of its own, but its instance side
    // has one.
    if running.is_class_side() {
        match mutator.heap.known_mixin_id(running) {
            Some(id) => mutator.heap.enclosing_mixin_id(id),
            None => mutator.heap.known_mixin_id(&running.enclosing_mixin()?),
        }
    } else {
        mutator.heap.known_mixin_id(running)
    }
}

/// The module `running` is declared in, as a frame's location names it;
/// `None` for a mixin no heap registered.
pub(crate) fn module_name(
    mutator: &Mutator<'_>,
    running: &Rc<Mixin>,
) -> Option<crate::debugger::ModuleName> {
    let (root, _) = declaration_path(mutator, running)?;
    Some(crate::debugger::ModuleName::of_root(&root))
}

/// Whether the module `running` is declared in is one the binary ships:
/// decided by its root (`Mixin::shipped`), never by its name, since what
/// a shipped frame withholds and refuses is a capability. `None` for a
/// mixin no heap registered.
pub(crate) fn module_is_shipped(mutator: &Mutator<'_>, running: &Rc<Mixin>) -> Option<bool> {
    let (root, _) = declaration_path(mutator, running)?;
    Some(root.shipped)
}

/// The name of the declaration `running` is a version of, or of whose
/// class side it is a version, as every tool writes it
/// (`docs/design/modules.md`, decision 8): its module, `/` and the
/// path from the module's root down to it, dot-separated, for a class
/// inside the module, then ` class` for a class side --
/// `com.acme.json.Json@2.1.0/Parser class`. `None` for a mixin no heap
/// registered.
pub(crate) fn qualified_name(mutator: &Mutator<'_>, running: &Rc<Mixin>) -> Option<String> {
    let (root, path) = declaration_path(mutator, running)?;
    let mut name = crate::debugger::ModuleName::of_root(&root).to_string();
    if !path.is_empty() {
        name.push('/');
        name.push_str(
            &path
                .iter()
                .map(|segment| segment.as_str())
                .collect::<Vec<&str>>()
                .join("."),
        );
    }
    if running.is_class_side() {
        name.push_str(" class");
    }
    Some(name)
}

/// The root class of the module `running` is declared in, and the names
/// of the declarations from that root down to `running`'s, the root's
/// own excluded -- empty for the root itself; a class side's is its
/// instance side's. `None` for a mixin no heap registered.
pub(crate) fn declaration_path(
    mutator: &Mutator<'_>,
    running: &Rc<Mixin>,
) -> Option<(Rc<Mixin>, Vec<Symbol>)> {
    let (module_root, path) = mutator.path_from_module_root(declaration_id(mutator, running)?);
    Some((mutator.heap.mixin(module_root)?, path))
}

/// The declarations an implicit receiver send of a body of `running`'s
/// declaration resolves against, innermost first -- the declaration's
/// own, then each enclosing one out to the module's root -- each named
/// with its members, and the dialect the module is written in, read from
/// the module's current text as the body's metadata is compiled again
/// from it. `None` for a mixin no heap
/// registered, and for a module without a text or whose text no longer
/// parses or holds the declaration.
///
/// Kept in the debugger's cache for the module's text it was read from
/// (`Cache::kept_chain`), so that a module is parsed for it at most once
/// per text it has: every evaluation at a stop reads it, and parsing a
/// long module's text again for each would cost a stop the module rather
/// than its frames.
pub(crate) fn declaration_chain(
    mutator: &mut Mutator<'_>,
    running: &Rc<Mixin>,
) -> Option<Rc<DeclarationChain>> {
    let (module_root, path) = mutator.path_from_module_root(declaration_id(mutator, running)?);
    let text = mutator.heap.module_source(module_root)?;
    if let Some(kept) = mutator.debug_metadata.kept_chain(module_root, &path, &text) {
        return kept;
    }
    let chain = chain_in(&text, &path).map(Rc::new);
    let text = mutator.debug_metadata.module_text(module_root, text);
    mutator
        .debug_metadata
        .keep_chain(module_root, path, text, chain.clone());
    chain
}

/// What an evaluation in a frame of a declaration reads of its module's
/// current text.
pub(crate) struct DeclarationChain {
    /// The dialect the module's language id selects, which the evaluated
    /// code body is read in (`r[syntax.dialect]`): taken from the text the
    /// chain is read from, so that it never stands apart from the module.
    pub(crate) dialect: ast::Dialect,
    /// The declarations an implicit receiver send resolves against,
    /// innermost first, each named with its members: the root's and those
    /// the path names from it.
    pub(crate) classes: Vec<(Symbol, HashSet<Symbol>)>,
}

/// `declaration_chain` read from `text`, the declaration at `path` below
/// the module's root.
fn chain_in(text: &str, path: &[Symbol]) -> Option<DeclarationChain> {
    let module = ns_syntax::parse(text).ok()?;
    let mut declaration = &module.root_class;
    let mut classes = vec![declared_members(declaration)];
    for name in path {
        declaration = find_declaration(declaration, std::slice::from_ref(name))?;
        classes.push(declared_members(declaration));
    }
    classes.reverse();
    Some(DeclarationChain {
        dialect: module.dialect,
        classes,
    })
}

/// `declaration`'s name and its own members (`resolver::own_member_names`).
fn declared_members(declaration: &ast::ClassDeclaration) -> (Symbol, HashSet<Symbol>) {
    (
        Symbol::intern(&declaration.name.name),
        crate::resolver::own_member_names(declaration),
    )
}

/// The shipped resolution of the shipped module whose root is named
/// `name`, the boot's own (`interpreter::kernel::resolved_kernel`,
/// `core_library::resolved_shipped_module`), so that the bodies' mirror
/// sends are the same; `None` for a name no shipped module has.
pub(crate) fn shipped_resolution(
    name: &str,
) -> Option<(Rc<ResolvedModule>, ModuleSource, Rc<str>)> {
    if name == KERNEL_MODULE {
        return Some((
            crate::interpreter::kernel::resolved_kernel(),
            ModuleSource::Kernel,
            shipped_module_text(name),
        ));
    }
    SHIPPED_MODULES
        .iter()
        .any(|shipped| shipped.name == name)
        .then(|| {
            (
                resolved_shipped_module(name),
                ModuleSource::CoreLibrary,
                shipped_module_text(name),
            )
        })
}

/// The factory's metadata from `declaration`'s header (decision 12): its
/// parameters, named as the header names them, in the registers a factory
/// body takes its arguments in; no statement start, since the source
/// writes none, and no send; and the header's factory pattern as where it
/// stands, or the class's name for a header that writes none.
fn factory_again(declaration: &ast::ClassDeclaration) -> FactoryAgain {
    let (parameters, argument_count, position) = match &declaration.factory {
        Some(pattern) => (
            crate::resolver::pattern_parameter_names(pattern),
            pattern_parameter_count(pattern),
            pattern_span(pattern),
        ),
        None => (Vec::new(), 0, declaration.name.span),
    };
    let variables = parameters
        .into_iter()
        .enumerate()
        .map_while(|(position, name)| {
            Some(VariableEntry {
                name,
                assignable: false,
                depth: 0,
                place: VariablePlace::Register(u16::try_from(position).ok()?),
                copied_by: Box::new([]),
                scope: None,
                block: None,
                once: false,
            })
        })
        .collect();
    FactoryAgain {
        argument_count,
        metadata: Rc::new(BodyMetadata {
            // A factory body has no source (`compiler::factory_body`).
            source: Span::new(0, 0),
            statements: Box::new([]),
            sends: Box::new([]),
            block_sends: Box::new([]),
            variables,
            enclosing: EnclosingVariables::default(),
            factory_pattern: Some(position),
            header_pattern: None,
        }),
    }
}

/// From a message pattern's first name to its last.
fn pattern_span(pattern: &ast::MessagePattern) -> Span {
    match pattern {
        ast::MessagePattern::Unary { selector, .. } => selector.span,
        ast::MessagePattern::Binary {
            selector,
            parameter,
        } => selector.span.merge(parameter.name.span),
        ast::MessagePattern::Keyword { parts, .. } => parts
            .iter()
            .map(|part| part.keyword.span.merge(part.parameter.name.span))
            .reduce(Span::merge)
            .unwrap_or(Span::new(0, 0)),
    }
}

/// Pairs running bodies with the bodies compiled again, member by member.
struct Pairing<'level> {
    collector: &'level MetadataCollector,
    /// Each body compiled again whose tables were taken, by address: a
    /// mixin may hold one body in two fields (a full initializer that is
    /// its own part), and the collector answers its tables only once.
    taken: HashMap<usize, Option<Rc<BodyMetadata>>>,
    /// Each body compiled again whose inline items' ranges were taken, by
    /// address, as `taken`.
    taken_ranges: HashMap<usize, Option<Rc<[ItemRange]>>>,
    /// The inline items' ranges of each running body paired alike, by
    /// its address (`LevelAgain::item_ranges`).
    item_ranges: HashMap<usize, Rc<[ItemRange]>>,
    /// Each running body already paired, by address.
    seen: HashSet<usize>,
    factory: &'level FactoryAgain,
    pairs: PairedBodies,
}

impl Pairing<'_> {
    /// Pairs every body of `running`, one side of a level, with `fresh`,
    /// the same side compiled again, if it has one: methods by selector,
    /// the initializer bodies and the clause by field, the factory with
    /// the header's. An initializer body stands at the header too, at its
    /// header stop (decision 12): its metadata takes the factory's place.
    fn side(&mut self, running: &Mixin, fresh: Option<&Mixin>) {
        for (selector, entry) in running.methods_in_source_order() {
            match entry {
                MethodEntry::Compiled(method) => {
                    let again = fresh
                        .and_then(|fresh| fresh.compiled_method(selector))
                        .map(|method| Rc::clone(&method.code));
                    self.family(&method.code, again, None);
                }
                MethodEntry::Factory(factory) => {
                    if self.seen.insert(address(&factory.code)) {
                        let metadata = self.factory.metadata_of(&factory.code);
                        self.pairs.push((Rc::clone(&factory.code), metadata));
                    }
                }
                MethodEntry::SlotAccessor(_) | MethodEntry::Primitive(_) => {}
            }
        }
        for kind in [
            InitializerBody::Full,
            InitializerBody::OwnPart,
            InitializerBody::Standalone,
        ] {
            if let Some(code) = kind.code_of(running) {
                let header = self.factory.metadata.factory_pattern;
                self.family(&code, fresh.and_then(|fresh| kind.code_of(fresh)), header);
            }
        }
        for (index, code) in running.clause_codes.iter().enumerate() {
            let again = fresh.and_then(|fresh| fresh.clause_codes.get(index).cloned());
            self.family(code, again, None);
        }
    }

    /// Pairs `running` and every block it creates with `again` and its
    /// blocks, in creation order. A family whose root does not compile
    /// alike gets no tables at all: a block's tables name its creators'
    /// registers, which only an equal root vouches for. A worklist, not a
    /// recursion: a running body may be an image's, whose nesting the
    /// text compiled again does not bound. `header` is where the root
    /// stands at its header stop, an initializer's; its blocks have none.
    fn family(
        &mut self,
        running: &Rc<CompiledCode>,
        again: Option<Rc<CompiledCode>>,
        header: Option<Span>,
    ) {
        let again = again.filter(|again| compiles_alike(running, again));
        let root = address(running);
        let mut pending = vec![(Rc::clone(running), again)];
        while let Some((running, again)) = pending.pop() {
            if !self.seen.insert(address(&running)) {
                continue;
            }
            let metadata = again.as_ref().and_then(|again| self.take(again));
            if let Some(ranges) = again.as_ref().and_then(|again| self.take_ranges(again)) {
                self.item_ranges.insert(address(&running), ranges);
            }
            let metadata = match (metadata, header) {
                (Some(metadata), Some(header)) if address(&running) == root => {
                    Some(Rc::new(BodyMetadata {
                        header_pattern: Some(header),
                        ..(*metadata).clone()
                    }))
                }
                (metadata, _) => metadata,
            };
            let running_blocks = running.body().created_blocks();
            match &again {
                // `compiles_alike` held every block to its counterpart.
                Some(again) => pending.extend(
                    running_blocks
                        .zip(again.body().created_blocks())
                        .map(|(block, again)| (Rc::clone(block.code), Some(Rc::clone(again.code)))),
                ),
                None => {
                    pending.extend(running_blocks.map(|block| (Rc::clone(block.code), None)));
                }
            }
            self.pairs.push((running, metadata));
        }
    }

    /// The inline items' ranges collected for `again`, once per body.
    fn take_ranges(&mut self, again: &Rc<CompiledCode>) -> Option<Rc<[ItemRange]>> {
        self.taken_ranges
            .entry(address(again))
            .or_insert_with(|| self.collector.take_item_ranges(again).map(Rc::from))
            .clone()
    }

    /// The tables collected for `again`, once per body.
    fn take(&mut self, again: &Rc<CompiledCode>) -> Option<Rc<BodyMetadata>> {
        self.taken
            .entry(address(again))
            .or_insert_with(|| self.collector.take(again).map(Rc::new))
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use indoc::indoc;

    use super::*;

    /// The chain carries the dialect of the text it was read from, which
    /// an evaluation in the module's frames is read in.
    // spec: syntax.dialect
    #[test]
    fn a_declaration_chain_carries_its_module_s_dialect() {
        let dialect_of = |text: &str| chain_in(text, &[]).map(|chain| chain.dialect);
        let newspeak_next = indoc! {"
            NewspeakNext
            class Root {} {}
        "};
        assert_eq!(dialect_of(newspeak_next), Some(ast::Dialect::NewspeakNext));
        let newspeak3 = indoc! {"
            Newspeak3
            class Root = () ()
        "};
        assert_eq!(dialect_of(newspeak3), Some(ast::Dialect::Newspeak3));
        let without_an_id = indoc! {"
            class Root = () ()
        "};
        assert_eq!(dialect_of(without_an_id), Some(ast::Dialect::Newspeak3));
    }
}
