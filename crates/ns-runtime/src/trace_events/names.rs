//! A trace event's bodies named as the debugger names a frame
//! (`debugger/stack.rs`'s `frame_name`): the owner qualified from its
//! module down (`qualified_name`, `docs/design/modules.md`, decision 8),
//! then `>>` and the selector, ` initializer` (`, own part` or
//! `, standalone` after it for the other two initializer bodies,
//! `instantiate::initializer_name`) or ` superclass clause`, a block
//! `[] in ` and the name of the body it is created in -- and numbered,
//! since a name does not identify a body: every block of a method is
//! `[] in <method>` (`docs/design/developer-tool.md`, decision 18).
//!
//! A pending event holds a body as its code alone, and code knows neither
//! its mixin nor its member, so a body is found by an index over every
//! body of every mixin the heap holds, kept between flushes and extended
//! when a body is not in it by the mixins it has not indexed yet.

use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use super::BodyName;
use crate::bytecode::CompiledCode;
use crate::debugger::metadata::again::{BodyOrigin, Member};
use crate::interpreter::Mutator;
use crate::interpreter::instantiate::{InitializerBody, initializer_name};
use crate::mixin::{MethodEntry, Mixin};

/// The name of a body no mixin of the heap holds.
const UNNAMED: &str = "(unnamed)";

/// The name of every body found so far, keyed by its address, and the
/// number of every body a delivery named.
#[derive(Default)]
pub(crate) struct BodyNames {
    /// Each body's address and its entry, the body itself held weakly --
    /// so that the index keeps no body alive and an address a dropped
    /// body's successor reuses is never answered the dropped one's name
    /// or number.
    names: HashMap<usize, Named>,
    /// Each side whose bodies `names` holds, by its address, held weakly
    /// as the bodies are: a miss names the bodies of the sides not among
    /// them alone -- a mixin registered since, as nested classes register
    /// one by one while a traced run goes on, or a version an edit
    /// superseded -- so that each side is walked once, not at every miss.
    indexed: HashMap<usize, Weak<Mixin>>,
    /// The generations of the heap's mixin tables and of the synthesized
    /// class sides (`Heap::mixin_generation`, `MetaclassMixins::generation`)
    /// when the sides were last looked through: while both stay, no side
    /// is new, and a miss looks through none.
    indexed_at: Option<(u64, u64)>,
    /// How many entries `names` and `indexed` may hold before the dead
    /// ones are dropped: twice what lived at the last drop, so that the
    /// drops cost as much as the inserts, and no more.
    prune_at: usize,
    /// The last number given a body, 0 before the first, which is 1.
    /// Never given twice in a run, so that a body that dies never lends
    /// its number to the body that takes its address.
    last_number: u32,
    /// Whether the bodies numbered are described
    /// (`TraceSettings::describe_bodies`), so that `minted` is kept.
    describing: bool,
    /// Each body numbered since a flush last took them, in the order of
    /// its number, held strongly until that flush describes it.
    minted: Vec<Minted>,
    /// Whether bytecode is listed (`Printing::bytecode`), so that
    /// `unlisted` is kept.
    listing_bytecode: bool,
    /// The roots of the sides a name looked up outside a flush's bytecode
    /// step indexed first -- the profile names the bodies it counts at in
    /// a leaf -- held until the next flush lists them with the sides it
    /// indexes itself, so that turning on a category loses no listing.
    unlisted: Vec<NamedRoot>,
    /// How many sides were walked: what a test reads to see that a miss
    /// walks only the sides it has not indexed.
    #[cfg(test)]
    sides_named: usize,
}

/// One body's entry: the body, its name, its number once a delivery named
/// it, and where it comes from, which its description is made from.
struct Named {
    body: Weak<CompiledCode>,
    name: String,
    number: Option<u32>,
    /// The side and member the body belongs to, the side held weakly as
    /// the body is; `None` for a body no mixin holds.
    origin: Option<(Weak<Mixin>, Member)>,
    /// A block's family root -- the method, factory, initializer or
    /// superclass clause whose body created it, at any depth; `None` for a
    /// root and a body no mixin holds.
    root: Option<FamilyRoot>,
}

/// A block's family root, held weakly as the block is, with its name: a
/// block may outlive its root -- a collection reclaims the version that
/// held the root while an event of the block waits for its flush -- and
/// still names its family by the root's number, which the cache
/// transitions of its sites carry. The `Weak` keeps the root's
/// allocation, so that no other body takes the address the root's entry
/// is kept under while the block's entry lives.
#[derive(Clone)]
struct FamilyRoot {
    code: Weak<CompiledCode>,
    /// Shared by every block of the family, one allocation per root.
    name: Rc<str>,
}

/// A body numbered and not yet described, with what its description is
/// made from.
pub(crate) struct Minted {
    pub(crate) code: Rc<CompiledCode>,
    pub(crate) body: BodyName,
    /// `None` for a body no mixin holds: nothing describes it.
    pub(crate) origin: Option<BodyOrigin>,
    /// A block's family root, numbered before the block, so that its
    /// description goes first; `None` for a root.
    pub(crate) family: Option<BodyName>,
}

/// The fewest entries the index holds before it drops dead ones.
const FIRST_PRUNE: usize = 1024;

impl BodyNames {
    /// Keeps, from here on, every body numbered for a flush to describe.
    pub(crate) fn describe_bodies(&mut self) {
        self.describing = true;
    }

    /// Keeps, from here on, the roots a name's lookup indexes for the
    /// next flush to list (`take_unlisted`).
    pub(crate) fn list_bytecode(&mut self) {
        self.listing_bytecode = true;
    }

    /// The roots indexed outside a flush's bytecode step since the last
    /// call, which that step lists before the sides it indexes itself.
    pub(crate) fn take_unlisted(&mut self) -> Vec<NamedRoot> {
        std::mem::take(&mut self.unlisted)
    }

    /// The bodies numbered since the last call, in the order of their
    /// numbers; empty unless the bodies are described.
    pub(crate) fn take_minted(&mut self) -> Vec<Minted> {
        std::mem::take(&mut self.minted)
    }

    /// Whether a body was numbered since `take_minted` last took them.
    pub(crate) fn has_minted(&self) -> bool {
        !self.minted.is_empty()
    }

    /// How many bodies were numbered since `take_minted` last took them:
    /// what a flush reads after each delivery it makes, so that a body's
    /// description goes before the first delivery that names it.
    pub(crate) fn minted_count(&self) -> usize {
        self.minted.len()
    }

    /// The name and number of `code`, numbered now if no delivery named
    /// it before: what every delivery names a body by.
    pub(crate) fn name(&mut self, mutator: &Mutator<'_>, code: &Rc<CompiledCode>) -> BodyName {
        self.text(mutator, code);
        // A block described names its family's root, which the cache
        // transitions of its sites name: numbered first, so that the root
        // is described before the block names it. Not otherwise, so that a
        // trace without descriptions numbers what it delivers alone.
        let root = match self.names.get(&address(code)) {
            Some(named) if self.describing && named.number.is_none() => named.root.clone(),
            _ => None,
        };
        let family = root.map(|root| match root.code.upgrade() {
            Some(alive) => self.name(mutator, &alive),
            None => self.dead_root_name(&root),
        });
        let Some(named) = self.names.get_mut(&address(code)) else {
            unreachable!("internal: `text` made the body's entry");
        };
        let number = match named.number {
            Some(number) => number,
            None => {
                self.last_number += 1;
                let number = self.last_number;
                named.number = Some(number);
                if self.describing {
                    let origin = named.origin.as_ref().and_then(|(side, member)| {
                        Some(BodyOrigin {
                            mixin: side.upgrade()?,
                            member: member.clone(),
                        })
                    });
                    self.minted.push(Minted {
                        code: Rc::clone(code),
                        body: BodyName {
                            number,
                            name: named.name.clone(),
                        },
                        origin,
                        family,
                    });
                }
                number
            }
        };
        BodyName {
            number,
            name: named.name.clone(),
        }
    }

    /// The name and number of `root`, whose code is gone: the number its
    /// entry was given while it lived, or one given now, kept in its entry
    /// for the family's other blocks. Never described -- a description is
    /// made from the code -- so a reader takes the number as one it has no
    /// description of.
    fn dead_root_name(&mut self, root: &FamilyRoot) -> BodyName {
        let key = Weak::as_ptr(&root.code) as usize;
        let fresh = || Named {
            body: Weak::clone(&root.code),
            name: root.name.to_string(),
            number: None,
            origin: None,
            root: None,
        };
        let named = self.names.entry(key).or_insert_with(fresh);
        if !Weak::ptr_eq(&named.body, &root.code) {
            *named = fresh();
        }
        let number = match named.number {
            Some(number) => number,
            None => {
                self.last_number += 1;
                named.number = Some(self.last_number);
                self.last_number
            }
        };
        BodyName {
            number,
            name: named.name.clone(),
        }
    }

    /// The name of `code`, numbering nothing: cached, or found by indexing
    /// the mixins of the heap not indexed yet, `(unnamed)` where none
    /// holds it. What a filter reads, so that a body only refused events
    /// name takes no number.
    pub(crate) fn text(&mut self, mutator: &Mutator<'_>, code: &Rc<CompiledCode>) -> String {
        if let Some(named) = self.cached(code) {
            return named.name.clone();
        }
        let made = self.index_new_sides(mutator);
        if self.listing_bytecode {
            self.unlisted.extend(made);
        }
        if let Some(named) = self.cached(code) {
            return named.name.clone();
        }
        // A body no mixin holds -- a factory body a host's instantiation
        // built for itself -- comes to be held by none later, so its name
        // is kept rather than looked for at every event.
        self.names.insert(
            address(code),
            Named {
                body: Rc::downgrade(code),
                name: UNNAMED.to_string(),
                number: None,
                origin: None,
                root: None,
            },
        );
        UNNAMED.to_string()
    }

    /// The entry cached for `code`, if the entry at its address is its own.
    fn cached(&self, code: &Rc<CompiledCode>) -> Option<&Named> {
        let named = self.names.get(&address(code))?;
        let alive = named.body.upgrade()?;
        Rc::ptr_eq(&alive, code).then_some(named)
    }

    /// The index extended by every side not indexed yet of every mixin the
    /// heap holds, current versions and those an edit superseded -- a
    /// synthesized class side among the mixins by its own id, and its
    /// superseded versions among the superseded ones -- the current
    /// versions first; nothing when no mixin changed since the last look.
    /// A side is immutable, so a side indexed once stays indexed while it
    /// lives. A body found `(unnamed)` stays so while it lives: no mixin
    /// comes to hold a body that exists already, so looking for it again
    /// would only walk every mixin once more.
    ///
    /// Answers the root bodies -- methods, factories, initializers and
    /// superclass clauses, never a block -- it named for the first time,
    /// each with its name, in the order of the sides indexed: the bodies
    /// made since the last look, which `--print-bytecode` lists
    /// (`docs/design/developer-tool.md`, decision 10). A body a new version
    /// shares with the version it superseded was named with that one, and
    /// is not answered again.
    pub(crate) fn index_new_sides(&mut self, mutator: &Mutator<'_>) -> Vec<NamedRoot> {
        let generations = (
            mutator.heap.mixin_generation(),
            mutator.metaclass_mixins.generation(),
        );
        if self.indexed_at == Some(generations) {
            return Vec::new();
        }
        self.indexed_at = Some(generations);
        if self.names.len() + self.indexed.len() >= self.prune_at.max(FIRST_PRUNE) {
            // A dead root's entry stays while a block of its family lives,
            // so that the block names the family by the number the root
            // had (`dead_root_name`).
            let roots: HashSet<usize> = self
                .names
                .values()
                .filter(|named| named.body.strong_count() > 0)
                .filter_map(|named| named.root.as_ref())
                .map(|root| Weak::as_ptr(&root.code) as usize)
                .collect();
            self.names
                .retain(|key, named| named.body.strong_count() > 0 || roots.contains(key));
            self.indexed.retain(|_, side| side.strong_count() > 0);
            self.prune_at = 2 * (self.names.len() + self.indexed.len());
        }
        let heap = &mutator.heap;
        let mut sides: Vec<Rc<Mixin>> = Vec::new();
        let mut add_level = |mixin: Rc<Mixin>, synthesized: Option<Rc<Mixin>>| {
            if let Some(class_side) = mixin.class_side.clone().or(synthesized) {
                sides.push(class_side);
            }
            sides.push(mixin);
        };
        for id in heap.mixin_ids() {
            if let Some(mixin) = heap.mixin(id) {
                let synthesized = mutator.metaclass_mixins.get(&id).cloned();
                add_level(mixin, synthesized);
            }
        }
        for mixin in heap.superseded_mixins() {
            add_level(Rc::clone(mixin), None);
        }
        let mut named = Vec::new();
        for side in &sides {
            let address = Rc::as_ptr(side) as usize;
            if let Some(indexed) = self.indexed.get(&address)
                && indexed
                    .upgrade()
                    .is_some_and(|indexed| Rc::ptr_eq(&indexed, side))
            {
                continue;
            }
            self.name_side(mutator, side, &mut named);
            self.indexed.insert(address, Rc::downgrade(side));
        }
        named
    }

    /// Names every body of `side` -- its methods, its factory, its
    /// initializer bodies, its superclass clause -- and the blocks each
    /// creates, transitively, after it, adding to `named` each root body
    /// it named. A body already named keeps its name: the current
    /// version's, named first.
    fn name_side(&mut self, mutator: &Mutator<'_>, side: &Rc<Mixin>, named: &mut Vec<NamedRoot>) {
        #[cfg(test)]
        {
            self.sides_named += 1;
        }
        let owner = crate::debugger::metadata::again::qualified_name(mutator, side)
            .unwrap_or_else(|| side.reflected_name());
        let mut roots: Vec<(Rc<CompiledCode>, String, Member)> = Vec::new();
        for (selector, entry) in &side.methods {
            match entry {
                MethodEntry::Compiled(method) => roots.push((
                    Rc::clone(&method.code),
                    format!("{owner}>>{selector}"),
                    Member::Method(*selector),
                )),
                MethodEntry::Factory(factory) => roots.push((
                    Rc::clone(&factory.code),
                    format!("{owner}>>{selector}"),
                    Member::Factory,
                )),
                MethodEntry::SlotAccessor(_) | MethodEntry::Primitive(_) => {}
            }
        }
        for kind in [
            InitializerBody::Full,
            InitializerBody::OwnPart,
            InitializerBody::Standalone,
        ] {
            // A body serving as two kinds is named once, as the kind it
            // is named as, which a frame running it reads too.
            if kind.named_as(side) != kind {
                continue;
            }
            if let Some(code) = kind.code_of(side) {
                roots.push((
                    code,
                    initializer_name(&owner, kind),
                    Member::Initializer(kind),
                ));
            }
        }
        if let Some(code) = &side.superclass_clause_code {
            roots.push((
                Rc::clone(code),
                format!("{owner} superclass clause"),
                Member::SuperclassClause,
            ));
        }
        for (root, name, member) in roots {
            let block_name = format!("[] in {name}");
            let family = FamilyRoot {
                code: Rc::downgrade(&root),
                name: Rc::from(name.as_str()),
            };
            if self.insert(&root, name.clone(), side, &member, None) {
                named.push(NamedRoot {
                    code: Rc::clone(&root),
                    name,
                });
            }
            // A worklist: an image's body chooses how deep its blocks nest.
            let mut pending: Vec<Rc<CompiledCode>> = vec![Rc::clone(&root)];
            while let Some(code) = pending.pop() {
                for block in code.body().created_blocks() {
                    if self.insert(block.code, block_name.clone(), side, &member, Some(&family)) {
                        pending.push(Rc::clone(block.code));
                    }
                }
            }
        }
    }

    /// Names `code` `name`, a body of `side`'s `member` -- a block of
    /// `root`'s family where `root` is given -- unless it is named already;
    /// answers whether it was not.
    fn insert(
        &mut self,
        code: &Rc<CompiledCode>,
        name: String,
        side: &Rc<Mixin>,
        member: &Member,
        root: Option<&FamilyRoot>,
    ) -> bool {
        if self.cached(code).is_some() {
            return false;
        }
        self.names.insert(
            address(code),
            Named {
                body: Rc::downgrade(code),
                name,
                number: None,
                origin: Some((Rc::downgrade(side), member.clone())),
                root: root.cloned(),
            },
        );
        true
    }
}

/// A root body named for the first time, and its name.
pub(crate) struct NamedRoot {
    pub(crate) code: Rc<CompiledCode>,
    pub(crate) name: String,
}

/// The address `code` is keyed by.
fn address(code: &Rc<CompiledCode>) -> usize {
    Rc::as_ptr(code) as usize
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use indoc::indoc;

    use super::*;
    use crate::heap::MixinId;
    use crate::interpreter::edit::{Edit, MemberEdit};
    use crate::interpreter::{HostResult, HostSignal, Interpreter};
    use crate::types::SourceOrigin;
    use crate::{Root, Symbol};

    /// A module with a nested class, its factory, a class-side method, a
    /// slot initializer and a block.
    const DEMO: &str = indoc! {"
        class Demo = Object new () (
          public class Account named: name = Object new (
            |
              public name = name.
              public balance ::= 0.
            |
          ) (
            public deposit: amount = (
              balance:: balance + amount.
            )
          ) : (
            public opening = (
              ^self named: 'opening'.
            )
          )

          public class Plain = Object new (
            |
              public count ::= 1.
            |
          ) ()

          public main: platform args: arguments = (
            ^[ arguments ].
          )
        )
    "};

    /// A module whose class `Account` applies a mixin by a `<:` clause and
    /// has a body, so that its mixin carries all three initializer bodies.
    const APPLYING: &str = indoc! {"
        class Demo = Object new () (
          class Extra = Object new (
            |
              public extra ::= 3.
            |
          ) ()

          public class Account = Object new <: Extra new (
            |
              public balance ::= 0.
            |
          ) ()

          public class Bare = Object new <: Extra new.
        )
    "};

    /// A versioned module with a nested class.
    const UTIL: &str = indoc! {"
        (* :module: com.acme.util.Util@1.0.0 *)
        class Util = Object new () (
          public class Inner = Object new () (
            public run = (
              ^1.
            )
          )
        )
    "};

    fn expect_ok(result: HostResult, what: &str) -> Root {
        match result {
            Ok(root) => root,
            Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
            Err(HostSignal::Error(error)) => {
                panic!("{what}: unexpected Newspeak error: {}", error.message)
            }
        }
    }

    /// `source` loaded, with the identity `identity` gives it, and its
    /// nested `Inner` class reached once, so that its mixin is registered.
    fn load(source: &str, identity: Option<(&str, &str)>, inner: &str) -> (Interpreter, Root) {
        load_reaching(source, identity, &[inner])
    }

    /// `source` loaded, with the identity `identity` gives it, and each
    /// of its nested classes `inner` names reached once.
    fn load_reaching(
        source: &str,
        identity: Option<(&str, &str)>,
        inner: &[&str],
    ) -> (Interpreter, Root) {
        let module = ns_syntax::parse(source).expect("parse");
        let mut resolved = crate::resolve(
            module,
            Rc::from(source),
            SourceOrigin::File(PathBuf::from("t.ns")),
        )
        .expect("resolve");
        if let Some((id, version)) = identity {
            let class = id.rsplit('.').next().expect("a class");
            resolved.identity = Some(Rc::new(crate::modules::ModuleIdentity {
                path: Some("t.ns".to_string()),
                id: crate::modules::ModuleId::parse(id, class).expect("an id"),
                version: Some(crate::modules::Version::parse(version).expect("a version")),
            }));
        }
        let mut interpreter = Interpreter::bootstrap();
        let class = interpreter.load_module(&resolved);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "an instance");
        for inner in inner {
            expect_ok(
                interpreter.send(&instance, Symbol::intern(inner), &[]),
                inner,
            );
        }
        (interpreter, class)
    }

    /// The root mixin of the module whose class `class` is.
    fn root_mixin(mutator: &Mutator<'_>, class: &Root) -> Rc<Mixin> {
        let class = mutator.fetch(class).as_object().expect("a class object");
        Rc::clone(
            &mutator
                .heap
                .class_application(class)
                .expect("a class object")
                .mixin,
        )
    }

    /// The mixin of the declaration `name` nested in `mixin`.
    fn nested(mutator: &Mutator<'_>, mixin: &Rc<Mixin>, name: &str) -> Rc<Mixin> {
        mutator
            .heap
            .nested_mixins(mixin)
            .into_iter()
            .find(|nested| nested.name.as_str() == name)
            .expect("the declaration is nested there")
    }

    /// The class side of `mixin`, declared or synthesized.
    fn class_side(mutator: &Mutator<'_>, mixin: &Rc<Mixin>) -> Rc<Mixin> {
        mixin.class_side.clone().unwrap_or_else(|| {
            let id = mutator.heap.known_mixin_id(mixin).expect("registered");
            Rc::clone(mutator.metaclass_mixins.get(&id).expect("a class side"))
        })
    }

    /// The body of `mixin`'s method `selector`.
    fn method(mixin: &Mixin, selector: &str) -> Rc<CompiledCode> {
        Rc::clone(
            &mixin
                .compiled_method(Symbol::intern(selector))
                .expect("the method")
                .code,
        )
    }

    /// The body of `class_side`'s factory.
    fn factory(class_side: &Mixin) -> Rc<CompiledCode> {
        class_side
            .methods
            .values()
            .find_map(|entry| match entry {
                MethodEntry::Factory(factory) => Some(Rc::clone(&factory.code)),
                _ => None,
            })
            .expect("a factory")
    }

    /// An entry naming `body` `name`, unnumbered and of no mixin.
    fn entry(body: Weak<CompiledCode>, name: &str) -> Named {
        Named {
            body,
            name: name.to_string(),
            number: None,
            origin: None,
            root: None,
        }
    }

    /// The name `BodyNames` gives `code`, from an empty cache.
    fn name_of(mutator: &Mutator<'_>, code: &Rc<CompiledCode>) -> String {
        BodyNames::default().name(mutator, code).name
    }

    #[test]
    fn a_method_is_named_from_its_module_down() {
        let (mut interpreter, class) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            assert_eq!(
                name_of(mutator, &method(&account, "deposit:")),
                "Demo/Account>>deposit:"
            );
            assert_eq!(
                name_of(mutator, &method(&demo, "main:args:")),
                "Demo>>main:args:"
            );
        });
        let (mut interpreter, class) = load(UTIL, Some(("com.acme.util.Util", "1.0.0")), "Inner");
        interpreter.enter(|mutator| {
            let util = root_mixin(mutator, &class);
            let inner = nested(mutator, &util, "Inner");
            assert_eq!(
                name_of(mutator, &method(&inner, "run")),
                "com.acme.util.Util@1.0.0/Inner>>run"
            );
        });
    }

    #[test]
    fn a_class_side_method_and_a_factory() {
        let (mut interpreter, class) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            let class_side = class_side(mutator, &account);
            assert_eq!(
                name_of(mutator, &factory(&class_side)),
                "Demo/Account class>>named:"
            );
            assert_eq!(
                name_of(mutator, &method(&class_side, "opening")),
                "Demo/Account class>>opening"
            );
        });
    }

    #[test]
    fn a_block_is_named_after_its_root() {
        let (mut interpreter, class) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let main = method(&demo, "main:args:");
            let block = Rc::clone(main.body().created_blocks().next().expect("the block").code);
            assert_eq!(name_of(mutator, &block), "[] in Demo>>main:args:");
        });
    }

    #[test]
    fn an_initializer_and_a_superclass_clause() {
        let (mut interpreter, class) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            let initializer = account.initializer_code.clone().expect("an initializer");
            assert_eq!(name_of(mutator, &initializer), "Demo/Account initializer");
            let clause = account
                .superclass_clause_code
                .clone()
                .expect("a superclass clause");
            assert_eq!(name_of(mutator, &clause), "Demo/Account superclass clause");
        });
        let (mut interpreter, class) = load(APPLYING, None, "Account");
        interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            let body = |kind: InitializerBody| kind.code_of(&account).expect("each body");
            let full = name_of(mutator, &body(InitializerBody::Full));
            let own_part = name_of(mutator, &body(InitializerBody::OwnPart));
            let standalone = name_of(mutator, &body(InitializerBody::Standalone));
            assert_eq!(full, "Demo/Account initializer");
            assert_eq!(own_part, "Demo/Account initializer, own part");
            assert_eq!(standalone, "Demo/Account initializer, standalone");
            assert_eq!(
                initializer_name("Demo/Account", InitializerBody::OwnPart),
                own_part
            );
            // A body-less declaration's class object is never reached
            // outside it, so it carries no standalone body; its other two
            // are named as their kinds.
            let bare = nested(mutator, &demo, "Bare");
            assert!(InitializerBody::Standalone.code_of(&bare).is_none());
            let full = InitializerBody::Full.code_of(&bare).expect("a full body");
            let own_part = InitializerBody::OwnPart
                .code_of(&bare)
                .expect("an own part");
            assert!(!Rc::ptr_eq(&full, &own_part));
            assert_eq!(name_of(mutator, &full), "Demo/Bare initializer");
            assert_eq!(
                name_of(mutator, &own_part),
                "Demo/Bare initializer, own part"
            );
        });
    }

    /// The name the debugger gives a frame of `level` running `mixin`'s
    /// initializer body of `kind`.
    fn frame_name_of<'gc>(
        mutator: &Mutator<'gc>,
        level: crate::heap::ClassReference<'gc>,
        mixin: &Rc<Mixin>,
        kind: InitializerBody,
    ) -> String {
        let origin = BodyOrigin {
            mixin: Rc::clone(mixin),
            member: Member::Initializer(kind),
        };
        crate::debugger::stack::frame_name(
            &mutator.heap,
            crate::types::ActivationKind::Initializer(level, kind),
            Some(&origin),
            crate::debugger::metadata::again::qualified_name(mutator, mixin),
            None,
        )
    }

    /// A frame running an initializer body is named as the trace names
    /// that body, for each of the three kinds, and for a body serving as
    /// two kinds -- the own part of a mixin no declaration was read into,
    /// a class side's, which is its full body itself -- the name of the
    /// kind it is named as, whichever kind the frame runs it as.
    #[test]
    fn a_frame_and_its_traced_body_read_alike() {
        let (mut interpreter, class) = load(APPLYING, None, "Account");
        interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            let level = mutator.fetch(&class).as_object().expect("a class object");
            let frame_named = |mixin: &Rc<Mixin>, kind| frame_name_of(mutator, level, mixin, kind);
            for (kind, name) in [
                (InitializerBody::Full, "Demo/Account initializer"),
                (
                    InitializerBody::OwnPart,
                    "Demo/Account initializer, own part",
                ),
                (
                    InitializerBody::Standalone,
                    "Demo/Account initializer, standalone",
                ),
            ] {
                let body = kind.code_of(&account).expect("each body");
                assert_eq!(frame_named(&account, kind), name);
                assert_eq!(name_of(mutator, &body), name);
            }
        });
        // `DEMO`'s `Account` declares its class side, which carries the
        // bodies a declared side compiles.
        let (mut interpreter, class) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            let level = mutator.fetch(&class).as_object().expect("a class object");
            let frame_named = |mixin: &Rc<Mixin>, kind| frame_name_of(mutator, level, mixin, kind);
            let class_side = class_side(mutator, &account);
            let full = InitializerBody::Full
                .code_of(&class_side)
                .expect("a class side's full body");
            let own_part = InitializerBody::OwnPart
                .code_of(&class_side)
                .expect("a class side's own part");
            assert!(Rc::ptr_eq(&full, &own_part), "one body serves as both");
            assert_eq!(
                InitializerBody::OwnPart.named_as(&class_side),
                InitializerBody::Full
            );
            let name = name_of(mutator, &own_part);
            assert_eq!(name, "Demo/Account class initializer");
            assert_eq!(frame_named(&class_side, InitializerBody::OwnPart), name);
            assert_eq!(frame_named(&class_side, InitializerBody::Full), name);
        });
    }

    #[test]
    fn a_superseded_body_keeps_its_name() {
        let (mut interpreter, class) = load(DEMO, None, "Account");
        let (old, id): (Rc<CompiledCode>, MixinId) = interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            let id = mutator.heap.known_mixin_id(&account).expect("registered");
            (method(&account, "deposit:"), id)
        });
        let edit = Edit {
            header: None,
            instance_side: vec![MemberEdit::AddMethod(
                "public deposit: amount = ( balance:: balance + amount + 1 )".to_string(),
            )],
            class_side: Vec::new(),
            new_name: None,
        };
        if let Err(diagnostic) = interpreter.enter(|mutator| mutator.install_one(id, &edit)) {
            panic!("the install was refused: {diagnostic}");
        }
        interpreter.enter(|mutator| {
            let current = mutator.heap.mixin(id).expect("the current version");
            let new = method(&current, "deposit:");
            assert!(!Rc::ptr_eq(&old, &new), "the edit compiled a new body");
            let mut names = BodyNames::default();
            assert_eq!(names.name(mutator, &new).name, "Demo/Account>>deposit:");
            assert_eq!(names.name(mutator, &old).name, "Demo/Account>>deposit:");
        });
    }

    /// A class that declares no class side has one synthesized, which an
    /// edit of its header replaces: the factory body of the version it
    /// replaced still runs in the frames that hold it, and keeps its name.
    #[test]
    fn a_superseded_synthesized_factory_keeps_its_name() {
        let (mut interpreter, class) = load_reaching(DEMO, None, &["Account", "Plain"]);
        let (old, id): (Rc<CompiledCode>, MixinId) = interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let plain = nested(mutator, &demo, "Plain");
            assert!(plain.class_side.is_none(), "Plain declares no class side");
            let id = mutator.heap.known_mixin_id(&plain).expect("registered");
            (factory(&class_side(mutator, &plain)), id)
        });
        let edit = Edit {
            header: Some("public class Plain = Object new (| public count ::= 2. |)".to_string()),
            instance_side: Vec::new(),
            class_side: Vec::new(),
            new_name: None,
        };
        if let Err(diagnostic) = interpreter.enter(|mutator| mutator.install_one(id, &edit)) {
            panic!("the install was refused: {diagnostic}");
        }
        interpreter.enter(|mutator| {
            let current = mutator.heap.mixin(id).expect("the current version");
            let new = factory(&class_side(mutator, &current));
            assert!(
                !Rc::ptr_eq(&old, &new),
                "the edit synthesized a new class side"
            );
            let mut names = BodyNames::default();
            assert_eq!(names.name(mutator, &new).name, "Demo/Plain class>>new");
            assert_eq!(names.name(mutator, &old).name, "Demo/Plain class>>new");
        });
    }

    /// A miss walks only the sides it has not indexed: none while no
    /// mixin changed, and after an edit only the versions it made.
    #[test]
    fn a_miss_walks_only_the_sides_not_indexed() {
        let (mut interpreter, class) = load(DEMO, None, "Account");
        let id: MixinId = interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            mutator.heap.known_mixin_id(&account).expect("registered")
        });
        let mut names = BodyNames::default();
        let walked = interpreter.enter(|mutator| {
            let loose = Rc::new(crate::compiler::factory_body(3));
            assert_eq!(names.name(mutator, &loose).name, "(unnamed)");
            let walked = names.sides_named;
            assert!(walked > 2, "every side of the heap walked once");
            let another = Rc::new(crate::compiler::factory_body(4));
            assert_eq!(names.name(mutator, &another).name, "(unnamed)");
            assert_eq!(names.sides_named, walked, "no mixin changed");
            walked
        });
        let edit = Edit {
            header: None,
            instance_side: vec![MemberEdit::AddMethod(
                "public deposit: amount = ( balance:: balance + amount + 1 )".to_string(),
            )],
            class_side: Vec::new(),
            new_name: None,
        };
        if let Err(diagnostic) = interpreter.enter(|mutator| mutator.install_one(id, &edit)) {
            panic!("the install was refused: {diagnostic}");
        }
        interpreter.enter(|mutator| {
            let current = mutator.heap.mixin(id).expect("the current version");
            assert_eq!(
                names.name(mutator, &method(&current, "deposit:")).name,
                "Demo/Account>>deposit:"
            );
            let added = names.sides_named - walked;
            assert!(
                (1..=2).contains(&added),
                "only the edit's new versions walked, {added} of {walked}"
            );
        });
    }

    /// A body found unnamed is not looked for again when another body's
    /// miss extends the index.
    #[test]
    fn an_unnamed_body_survives_a_rebuild() {
        let (mut interpreter, class) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let loose = Rc::new(crate::compiler::factory_body(3));
            let mut names = BodyNames::default();
            assert_eq!(names.name(mutator, &loose).name, "(unnamed)");
            names.indexed_at = None;
            names.index_new_sides(mutator);
            assert_eq!(
                names
                    .names
                    .get(&address(&loose))
                    .map(|named| named.name.as_str()),
                Some("(unnamed)")
            );
            let demo = root_mixin(mutator, &class);
            assert_eq!(
                names.name(mutator, &method(&demo, "main:args:")).name,
                "Demo>>main:args:"
            );
        });
    }

    #[test]
    fn a_name_cached_for_a_dropped_body_is_not_reused() {
        let (mut interpreter, class) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let demo = root_mixin(mutator, &class);
            let account = nested(mutator, &demo, "Account");
            let deposit = method(&account, "deposit:");
            let mut names = BodyNames::default();
            // An entry at the body's address whose body is gone, as one a
            // body dropped before this one took its allocation leaves.
            let dropped = Rc::new(crate::compiler::factory_body(0));
            let stale = Rc::downgrade(&dropped);
            drop(dropped);
            names
                .names
                .insert(address(&deposit), entry(stale, "Demo>>dropped"));
            assert_eq!(names.name(mutator, &deposit).name, "Demo/Account>>deposit:");
            // And one whose body lives but is another, in an index not
            // built yet.
            let mut names = BodyNames::default();
            let other = method(&demo, "main:args:");
            names.names.insert(
                address(&deposit),
                entry(Rc::downgrade(&other), "Demo>>main:args:"),
            );
            assert_eq!(names.name(mutator, &deposit).name, "Demo/Account>>deposit:");
        });
    }

    #[test]
    fn a_body_no_mixin_holds_is_unnamed() {
        let (mut interpreter, _) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let loose = Rc::new(crate::compiler::factory_body(3));
            assert_eq!(name_of(mutator, &loose), "(unnamed)");
        });
    }

    /// The entry of a block of `root`'s family, named `[] in Demo>>run`.
    fn block_entry(block: &Rc<CompiledCode>, root: &Rc<CompiledCode>) -> Named {
        Named {
            root: Some(FamilyRoot {
                code: Rc::downgrade(root),
                name: Rc::from("Demo>>run"),
            }),
            ..entry(Rc::downgrade(block), "[] in Demo>>run")
        }
    }

    /// A block whose root's code is gone by the time a delivery first
    /// names it still names its family: by the number the root was given
    /// while it lived, which the cache transitions of the block's sites
    /// carry, or else by one given now, which every other block of the
    /// family shares -- and a collection's drop of dead entries keeps the
    /// root's while a block of its family lives.
    #[test]
    fn a_block_whose_root_died_names_its_family() {
        let (mut interpreter, _) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let mut names = BodyNames::default();
            names.describe_bodies();
            let root = Rc::new(crate::compiler::factory_body(0));
            let block = Rc::new(crate::compiler::factory_body(1));
            names
                .names
                .insert(address(&root), entry(Rc::downgrade(&root), "Demo>>run"));
            names
                .names
                .insert(address(&block), block_entry(&block, &root));
            let numbered = names.name(mutator, &root);
            names.take_minted();
            let root_key = address(&root);
            drop(root);
            // Enough dead entries that the next look through the sides
            // drops them.
            let dead: Vec<Weak<CompiledCode>> = (0..FIRST_PRUNE)
                .map(|_| Rc::downgrade(&Rc::new(crate::compiler::factory_body(0))))
                .collect();
            for (index, body) in dead.iter().enumerate() {
                names
                    .names
                    .insert(usize::MAX - index, entry(Weak::clone(body), "dead"));
            }
            names.indexed_at = None;
            names.index_new_sides(mutator);
            assert!(
                !names.names.contains_key(&usize::MAX),
                "the dead entries dropped"
            );
            assert!(names.names.contains_key(&root_key), "the dead root's kept");
            let block_name = names.name(mutator, &block);
            assert_ne!(block_name.number, numbered.number);
            let minted = names.take_minted();
            let described = minted
                .iter()
                .find(|minted| minted.body.number == block_name.number)
                .expect("the block minted");
            assert_eq!(described.family.as_ref(), Some(&numbered));

            // A root never numbered is numbered as its first block names it.
            let unnamed_root = Rc::new(crate::compiler::factory_body(0));
            let first = Rc::new(crate::compiler::factory_body(1));
            let second = Rc::new(crate::compiler::factory_body(2));
            for block in [&first, &second] {
                names
                    .names
                    .insert(address(block), block_entry(block, &unnamed_root));
            }
            drop(unnamed_root);
            names.name(mutator, &first);
            names.name(mutator, &second);
            let minted = names.take_minted();
            assert_eq!(minted.len(), 2, "the dead root is not described");
            let families: Vec<Option<BodyName>> =
                minted.iter().map(|minted| minted.family.clone()).collect();
            assert!(families[0].is_some(), "the family named");
            assert_eq!(families[0], families[1], "one number for the family");
            assert_eq!(
                families[0].as_ref().map(|family| family.name.as_str()),
                Some("Demo>>run")
            );
        });
    }

    /// A body named again keeps its number, and a body that takes the
    /// address a dead one held -- its entry still in the index -- gets a
    /// number of its own.
    #[test]
    fn a_dead_body_never_lends_its_number() {
        let (mut interpreter, _) = load(DEMO, None, "Account");
        interpreter.enter(|mutator| {
            let mut names = BodyNames::default();
            let dead = Rc::new(crate::compiler::factory_body(3));
            let first = names.name(mutator, &dead);
            assert_eq!(first.number, 1, "numbers start at 1");
            assert_eq!(names.name(mutator, &dead), first, "named again alike");
            let dead_address = address(&dead);
            drop(dead);
            let successor = Rc::new(crate::compiler::factory_body(3));
            // Where the allocator gave the successor another address, the
            // dead body's entry is moved to its address, as a reuse leaves
            // it.
            let entry = names
                .names
                .remove(&dead_address)
                .expect("the dead body's entry");
            assert_eq!(entry.number, Some(1));
            names.names.insert(address(&successor), entry);
            let second = names.name(mutator, &successor);
            assert_eq!(second.name, "(unnamed)");
            assert_eq!(second.number, 2, "the dead body's number not lent");
        });
    }
}
