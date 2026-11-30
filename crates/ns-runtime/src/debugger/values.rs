//! The values a stop hands out (`docs/design/debugger.md`, "Values the IDE
//! holds"): each held as a `Root` in the stop's table and named to the
//! agent by a `ValueId`, described by the heap's accessors alone -- no
//! Newspeak code runs while the program is stopped. Each value carries
//! whether it is withheld, decided by the way it came, and the label of
//! its mark, if the agent marked it (`docs/design/debugger.md`, "Marking
//! objects").

use std::rc::{Rc, Weak};

use super::remote::{ModuleName, ValueDescription, ValueId, Variable, VariableValue};
use super::stack::{BodyKey, NamedBody};
use super::{NO_SUCH_VALUE, WITHHELD};
use crate::builtins::object_class::identical;
use crate::bytecode::CompiledCode;
use crate::heap::{ClassReference, MixinId, ObjectReference, ObjectShape};
use crate::interpreter::Mutator;
use crate::mixin::{FieldName, MixinApplication};
use crate::{Root, Symbol, Value, ValueKind};

/// Why a label is refused, after the label: `"<label> is not a label"`.
const NOT_A_LABEL: &str = "is not a label";

/// What an expression appends to a label to name the marked object: a
/// label is an identifier that does not end in it, so that the name is
/// one no program is expected to spell and shadows nothing
/// (`docs/design/debugger.md`, "Marking objects").
pub(crate) const LABEL_SUFFIX: &str = "_DebugLabel";

/// An object the agent marked (`Command::Mark`): its label and the object,
/// held as a `Root` across stops until it is unmarked or the debugger
/// detaches (`Breakpoints::marks`).
#[derive(Clone)]
pub(crate) struct Mark {
    pub(crate) label: String,
    pub(crate) value: Root,
}

/// One value a stop handed out: held, and whether it is withheld, which
/// its children inherit.
struct Held {
    root: Root,
    withheld: bool,
}

/// The values one stop handed out, by id. Its ids continue those of the
/// stop before (`first`), so that an id of an earlier stop, whose table
/// is gone, names nothing here rather than another value; the table goes
/// with its stop, releasing every `Root`. It holds the attachment's marks
/// as they stand, which every description it makes shows, and which
/// `mark` and `unmark` change for the debugger to keep
/// (`Breakpoints::set_marks`), and what it computed once to answer
/// again: the field labels it laid out (`layouts`), the classes it named
/// (`class_names`) and the bodies of the frames it named (`bodies`).
pub(crate) struct StopValues {
    /// The id of the table's first value.
    first: u32,
    held: Vec<Held>,
    marks: Vec<Mark>,
    /// The field labels of each application this stop laid out, by the
    /// application's address and the field count asked: a deep stack's
    /// frames often share a receiver, or receivers of one class, and a
    /// class's layout walks its whole chain. Nothing changes a layout,
    /// a mixin's name or a module's identity while the program stands
    /// stopped but what the stop runs -- an evaluation, a variable set,
    /// a frame restarted or forced to return -- each of which forgets
    /// them (`forget_cached`), so that a label is always what laying
    /// the application out afresh would answer. An application's address
    /// alone would not do: an install keeps the application of a chain
    /// that holds no declaration it replaces, though a label of it may
    /// change -- a level whose declaration it removed runs on obsolete
    /// there, named by a path through classes it renamed. An entry holds its
    /// application weakly: its address stays its own while the entry
    /// stands, and a full collection still reclaims an application
    /// nothing else holds, which counts the application's strong
    /// references (`interpreter/reclaim.rs`).
    layouts: crate::hash::IdentityMap<(usize, usize), LaidOut>,
    /// The name each class object a description named is shown by
    /// (`Heap::class_display_name`), by the class object's identity key:
    /// a deep stack's values are mostly of a few classes. The key is the
    /// object's offset, which stays its own while the entries stand: no
    /// Newspeak code runs and nothing collects or moves an object while
    /// the stop serves its commands (a safepoint collects after serving
    /// its stop), so only what an evaluation runs could, and its push
    /// forgets them. A rename an install makes keeps the class object, so
    /// the entries are forgotten with the layouts.
    class_names: crate::hash::IdentityMap<usize, String>,
    /// What the stop named each body by, by what decides it
    /// (`stack::BodyKey`): a recursion's frames run the same body with
    /// the same class, and finding a body's declaration and naming it
    /// walks the heap's tables. Forgotten with the layouts, since an
    /// install renames a declaration without changing a frame's key.
    bodies: crate::hash::IdentityMap<BodyKey, NamedEntry>,
}

/// A body a stop named, and the body, held weakly.
struct NamedEntry {
    /// Keeps the body's allocation, and so the address its key names,
    /// from being freed and reused by another body while the entry
    /// stands, as `LaidOut::application` keeps an application's: held for
    /// that alone, whatever `named` holds -- its origin's mixin, or the
    /// frame, may keep the body alive too, but the key does not rely on
    /// either.
    #[expect(dead_code, reason = "held for its address, never read")]
    code: Weak<CompiledCode>,
    named: Rc<NamedBody>,
}

/// The field labels a stop laid out for one application, and the
/// application, held weakly.
struct LaidOut {
    /// Keeps the application's allocation, and so the address the entry
    /// is keyed by, from being freed and reused by another application
    /// while the entry stands.
    #[expect(dead_code, reason = "held for its address, never read")]
    application: Weak<MixinApplication>,
    labels: Rc<[FieldLabel]>,
}

impl StopValues {
    /// An empty table whose first id is `first`, its descriptions showing
    /// `marks`.
    pub(crate) fn starting_at(first: u32, marks: Vec<Mark>) -> StopValues {
        StopValues {
            first,
            held: Vec::new(),
            marks,
            layouts: crate::hash::IdentityMap::default(),
            class_names: crate::hash::IdentityMap::default(),
            bodies: crate::hash::IdentityMap::default(),
        }
    }

    /// Forgets everything the stop computed once to answer again -- the
    /// layouts, the class names and the bodies' names: what the stop runs
    /// next -- an evaluation, which may install, a variable set, a restart
    /// or a forced return -- may change the applications, the names of
    /// the mixins they name and their modules' identities, and may move
    /// every object.
    pub(crate) fn forget_cached(&mut self) {
        self.layouts.clear();
        self.class_names.clear();
        self.bodies.clear();
    }

    /// What the stop named a body by under `key`, if it named one.
    pub(crate) fn named_body(&self, key: &BodyKey) -> Option<Rc<NamedBody>> {
        self.bodies.get(key).map(|entry| Rc::clone(&entry.named))
    }

    /// Keeps what the stop named `code` by under `key`.
    pub(crate) fn remember_body(
        &mut self,
        key: BodyKey,
        code: &Rc<CompiledCode>,
        named: Rc<NamedBody>,
    ) {
        self.bodies.insert(
            key,
            NamedEntry {
                code: Rc::downgrade(code),
                named,
            },
        );
    }

    /// The name `class` is shown by, named once while the stop's names
    /// stand.
    fn class_display_name<'gc>(
        &mut self,
        mutator: &Mutator<'gc>,
        class: ClassReference<'gc>,
    ) -> String {
        let heap = &mutator.heap;
        self.class_names
            .entry(heap.object_identity_key(class))
            .or_insert_with(|| heap.class_display_name(class))
            .clone()
    }

    /// The marks as they stand.
    pub(crate) fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// Marks the value `id` names with `label` (`Command::Mark`): an
    /// object marked before is renamed, and a label another object had
    /// moves to this one. Refused, nothing changed, for a label that is no
    /// identifier or ends in `LABEL_SUFFIX`, an id this stop did not hand
    /// out, and a withheld value -- one whose way into the IDE passed
    /// through shipped code, which an expression naming its label would
    /// put within the program's reach.
    pub(crate) fn mark(
        &mut self,
        mutator: &Mutator<'_>,
        id: ValueId,
        label: &str,
    ) -> Result<(), String> {
        if !is_label(label) {
            return Err(format!("{label} {NOT_A_LABEL}"));
        }
        let held = self.held(id).ok_or(NO_SUCH_VALUE)?;
        if held.withheld {
            return Err(String::from(WITHHELD));
        }
        let root = held.root.clone();
        let value = mutator.heap.fetch(&root);
        self.marks.retain(|mark| {
            mark.label != label && !identical(&mutator.heap, mutator.heap.fetch(&mark.value), value)
        });
        self.marks.push(Mark {
            label: label.to_owned(),
            value: root,
        });
        Ok(())
    }

    /// Takes the mark `label` off the object it marks, if one does
    /// (`Command::Unmark`).
    pub(crate) fn unmark(&mut self, label: &str) {
        self.marks.retain(|mark| mark.label != label);
    }

    /// The value `id` names, as this stop holds it.
    fn held(&self, id: ValueId) -> Option<&Held> {
        let index = usize::try_from(id.0.wrapping_sub(self.first)).ok()?;
        self.held.get(index)
    }

    /// The id the next stop's table starts at: past every id this one
    /// handed out.
    /// Ids wrap only after 2^32 values handed out across the stops of
    /// one attachment, far past what an agent asks for.
    pub(crate) fn next_first(&self) -> u32 {
        let length = u32::try_from(self.held.len()).unwrap_or(u32::MAX);
        self.first.wrapping_add(length)
    }

    /// `value`, held for the stop and described for the agent: withheld
    /// when `through_shipped` -- it came through a shipped activation or
    /// a field a shipped mixin declares, or is a child of a withheld value
    /// -- when it is a frame object, or when the shipped world withholds
    /// it from every program (`Mutator::is_withheld`), and showing its
    /// mark.
    pub(crate) fn describe<'gc>(
        &mut self,
        mutator: &Mutator<'gc>,
        value: Value<'gc>,
        through_shipped: bool,
    ) -> ValueDescription {
        let id = ValueId(self.next_first());
        // A frame object is Kernel's private `Activation`, which no
        // program ever holds: whatever body it runs, a program reaches
        // activations only through a mirror.
        let is_frame = value
            .as_object()
            .is_some_and(|object| mutator.heap.object_frame(object).is_some());
        let withheld = through_shipped || is_frame || mutator.is_withheld(value);
        self.held.push(Held {
            root: mutator.heap.stash(value),
            withheld,
        });
        let mark = self
            .marks
            .iter()
            .find(|mark| identical(&mutator.heap, mutator.heap.fetch(&mark.value), value))
            .map(|mark| mark.label.clone());
        ValueDescription {
            id,
            label: mutator.heap.describe(value),
            class_name: self.class_display_name(mutator, mutator.class_of(value)),
            child_count: child_count(mutator, value),
            indexed: is_indexed(mutator, value),
            withheld,
            mark,
        }
    }

    /// The value `id` names, if this stop handed it out, and whether it is
    /// withheld.
    pub(crate) fn fetch<'gc>(
        &self,
        mutator: &Mutator<'gc>,
        id: ValueId,
    ) -> Option<(Value<'gc>, bool)> {
        self.held(id)
            .map(|held| (mutator.heap.fetch(&held.root), held.withheld))
    }

    /// The value `id` names, held as the stop holds it: what a reader
    /// that compiles meanwhile keeps instead of a handle
    /// (`memory::referrers`).
    pub(crate) fn root(&self, id: ValueId) -> Option<Root> {
        self.held(id).map(|held| held.root.clone())
    }

    /// `count` children of the value `id` names, from the `start`th: an
    /// instance's fields, an `Array`'s elements; `None` for an id this
    /// stop did not hand out.
    pub(crate) fn children<'gc>(
        &mut self,
        mutator: &Mutator<'gc>,
        id: ValueId,
        start: usize,
        count: usize,
    ) -> Option<Vec<Variable>> {
        let (value, withheld) = self.fetch(mutator, id)?;
        let total = child_count(mutator, value);
        let end = start.saturating_add(count).min(total);
        // An empty range names no field, so no label: a class's layout
        // walks its whole chain, however few fields it lays out.
        if start >= end {
            return Some(Vec::new());
        }
        let ValueKind::Object(object) = value.kind() else {
            return Some(Vec::new());
        };
        let is_array = mutator.heap.object_shape(object) == ObjectShape::Array;
        let labels = if is_array {
            Rc::from(Vec::new())
        } else {
            self.field_labels(mutator, object, total)
        };
        let mut children = Vec::new();
        for index in start..end {
            let (name, child, filling, shipped) = if is_array {
                (
                    format!("[{}]", index + 1),
                    mutator.heap.array_element(object, index),
                    Filling::Always,
                    false,
                )
            } else {
                let label = labels
                    .get(index)
                    .cloned()
                    .expect("internal: every field below the count is labelled");
                (
                    label.name,
                    mutator.heap.instance_field(object, index),
                    label.filling,
                    label.shipped,
                )
            };
            let Some(child) = child else {
                unreachable!("internal: a child below the count is readable")
            };
            let value = if filling.is_unfilled(child) {
                VariableValue::NotComputed
            } else {
                VariableValue::Shown(self.describe(mutator, child, withheld || shipped))
            };
            children.push(Variable { name, value });
        }
        Some(children)
    }

    /// `field_labels` of `object`'s `field_count` fields, laid out once
    /// per application and field count while the stop's layouts stand.
    fn field_labels<'gc>(
        &mut self,
        mutator: &Mutator<'gc>,
        object: ObjectReference<'gc>,
        field_count: usize,
    ) -> Rc<[FieldLabel]> {
        let heap = &mutator.heap;
        let Some(application) = heap.class_application(heap.object_class(object)) else {
            return Rc::from(field_labels(mutator, object, field_count));
        };
        let key = (Rc::as_ptr(&application).addr(), field_count);
        if let Some(laid_out) = self.layouts.get(&key) {
            return Rc::clone(&laid_out.labels);
        }
        let labels: Rc<[FieldLabel]> = Rc::from(field_labels(mutator, object, field_count));
        self.layouts.insert(
            key,
            LaidOut {
                application: Rc::downgrade(&application),
                labels: Rc::clone(&labels),
            },
        );
        labels
    }
}

/// How a field comes to hold its value, which says what its word means
/// before it does.
#[derive(Clone, Copy, Default)]
enum Filling {
    /// Filled by the initializer, or a word no declaration names: what it
    /// holds is its value, `nil` included.
    #[default]
    Always,
    /// A lazy slot (§6.3.3), filled by its getter's first send: `nil`
    /// until then, which the getter reads as unfilled
    /// (`Instruction::ReturnSlotIfFilled`).
    Lazy,
    /// A nested class's hidden slot, filled by its accessor: `nil` until
    /// then, and a creation serial while the class is being built
    /// (`interpreter/nested.rs`).
    NestedClass,
}

impl Filling {
    /// Whether `word` says the field holds no value yet.
    fn is_unfilled(self, word: Value<'_>) -> bool {
        match self {
            Filling::Always => false,
            Filling::Lazy => word.is_nil(),
            Filling::NestedClass => word.is_nil() || word.as_small_integer().is_some(),
        }
    }
}

/// What one field of an instance is called, how it is filled and whether
/// a shipped mixin declares it -- a private field of the core library,
/// whose value is withheld.
#[derive(Clone)]
struct FieldLabel {
    name: String,
    filling: Filling,
    shipped: bool,
}

/// The names of `object`'s `field_count` fields, from the layout of its
/// class's application -- `MixinApplication::checked_field_layout`, through
/// the walk of the layout an install copies fields by, so that the two never disagree: a slot is
/// named as it was declared, a nested class's hidden slot by the nested
/// class's name -- both structure, which an image keeps without its
/// source. A name declared on more than one level (a superclass's
/// private `x` under a subclass's `x`, a nested class a subclass declares
/// again) is the plain name only on the level nearest the object's class,
/// which the program's own code there reads; each level above it is
/// `x (Super)`, its declaring mixin's name added, and where one chain
/// applies that same mixin more than once, each further one up is
/// numbered, `x (Super 2)`, counted by the mixin's id. Two different
/// mixins that share a name, each shadowing the same name, are told apart
/// by their declarations' paths from their module roots, `x
/// (Outer.Super)` and `x (Other.Super)` (`qualifiers`); a mixin whose
/// name no other shares there keeps the short form. A field no
/// declaration names is `field <index>`: an instance whose class holds no
/// application, one with more fields than its application lays out, or
/// one whose layout names a mixin the heap holds no id for, which a query
/// shows rather than fail on (`MixinApplication::checked_field_layout`).
fn field_labels<'gc>(
    mutator: &Mutator<'gc>,
    object: ObjectReference<'gc>,
    field_count: usize,
) -> Vec<FieldLabel> {
    let heap = &mutator.heap;
    let layout = heap
        .class_application(heap.object_class(object))
        .and_then(|application| application.checked_field_layout(heap))
        .unwrap_or_default();
    let declared: Vec<Option<Declared>> = (0..field_count)
        .map(|index| {
            let field = layout.get(index)?;
            match field.name {
                FieldName::Slot { level, name } => Some(Declared {
                    name,
                    declarer: level.mixin,
                    declarer_name: heap.mixin(level.mixin)?.name,
                    shipped: heap.mixin(level.mixin)?.shipped,
                    level: field.level,
                    filling: if field.lazy {
                        Filling::Lazy
                    } else {
                        Filling::Always
                    },
                }),
                FieldName::Nested { declaration, .. } => {
                    let declarer = heap.enclosing_mixin_id(declaration)?;
                    Some(Declared {
                        name: heap.mixin(declaration)?.name,
                        declarer,
                        declarer_name: heap.mixin(declarer)?.name,
                        shipped: heap.mixin(declarer)?.shipped,
                        level: field.level,
                        filling: Filling::NestedClass,
                    })
                }
            }
        })
        .collect();
    let mut nearest: crate::hash::IdentityMap<Symbol, usize> = crate::hash::IdentityMap::default();
    for field in declared.iter().flatten() {
        let level = nearest.entry(field.name).or_insert(field.level);
        *level = (*level).max(field.level);
    }
    let qualifiers = qualifiers(mutator, &declared, &nearest);
    // Numbered from the object's class upward, as the shadowed fields are
    // met reading up the chain; fields lie in level order, so that is the
    // reverse of field order.
    let mut shadowed: crate::hash::IdentityMap<(Symbol, MixinId), u32> =
        crate::hash::IdentityMap::default();
    let mut labels: Vec<FieldLabel> = Vec::with_capacity(field_count);
    for (index, field) in declared.iter().enumerate().rev() {
        let label = match field {
            // No declaration names it, so none is known to be shipped: the
            // VM lays out every instance it makes, and only a class no
            // program can make reaches here; its parent's withholding
            // still holds.
            None => FieldLabel {
                name: format!("field {index}"),
                filling: Filling::Always,
                shipped: false,
            },
            Some(field) if nearest.get(&field.name) == Some(&field.level) => FieldLabel {
                name: field.name.to_string(),
                filling: field.filling,
                shipped: field.shipped,
            },
            Some(field) => {
                let count = shadowed.entry((field.name, field.declarer)).or_insert(0);
                *count += 1;
                let declarer = qualifiers
                    .get(&(field.name, field.declarer))
                    .map_or_else(|| field.declarer_name.to_string(), Clone::clone);
                let name = match *count {
                    1 => format!("{} ({declarer})", field.name),
                    count => format!("{} ({declarer} {count})", field.name),
                };
                FieldLabel {
                    name,
                    filling: field.filling,
                    shipped: field.shipped,
                }
            }
        };
        labels.push(label);
    }
    labels.reverse();
    labels
}

/// How each shadowed field's declarer is named in its label, by the
/// field's name and the declarer's id: its mixin's name, unless another
/// declarer of a field shadowed under the same name shares that name --
/// then its declaration's path from its module root, `Outer.Super`, and
/// where that is shared too, as by the roots of two versions of one
/// module, that path after its module as every tool writes a class
/// (`docs/design/modules.md`, decision 8), `com.acme.Util@2.0.0/Outer.Super`,
/// the versions telling two modules of one id apart. Where two declarers
/// still read alike -- the roots of two modules a host loaded without an
/// identity, each named by its class's name alone -- each of them takes
/// its place among them in the chain, counted from the nearest, as an
/// ordinal, `Library/Outer.Super #2`, so that no two labels are alike. A
/// field of the nearest level shadows nothing and has none.
fn qualifiers(
    mutator: &Mutator<'_>,
    declared: &[Option<Declared>],
    nearest: &crate::hash::IdentityMap<Symbol, usize>,
) -> crate::hash::IdentityMap<(Symbol, MixinId), String> {
    let mut declarers: crate::hash::IdentityMap<Symbol, Vec<(MixinId, Symbol)>> =
        crate::hash::IdentityMap::default();
    for field in declared.iter().flatten() {
        if nearest.get(&field.name) == Some(&field.level) {
            continue;
        }
        let ids = declarers.entry(field.name).or_default();
        if !ids.iter().any(|(id, _)| *id == field.declarer) {
            ids.push((field.declarer, field.declarer_name));
        }
    }
    // A module root's own path is empty: it is named by its name, or,
    // qualified, by its module alone.
    let path = |id: MixinId, qualified: bool| {
        let (root, path) = mutator.path_from_module_root(id);
        let names: Vec<String> = path.iter().map(ToString::to_string).collect();
        let Some(root) = mutator.heap.mixin(root) else {
            return names.join(".");
        };
        match (qualified, names.is_empty()) {
            (true, true) => ModuleName::of_root(&root).to_string(),
            (true, false) => format!("{}/{}", ModuleName::of_root(&root), names.join(".")),
            (false, true) => root.name.to_string(),
            (false, false) => names.join("."),
        }
    };
    let mut qualifiers = crate::hash::IdentityMap::default();
    for (name, ids) in &declarers {
        let tiered: Vec<String> = ids
            .iter()
            .map(|(id, short)| {
                let sharing: Vec<MixinId> = ids
                    .iter()
                    .filter(|(other, other_short)| other != id && other_short == short)
                    .map(|(other, _)| *other)
                    .collect();
                if sharing.is_empty() {
                    return short.to_string();
                }
                let own = path(*id, false);
                if sharing.iter().all(|other| path(*other, false) != own) {
                    own
                } else {
                    path(*id, true)
                }
            })
            .collect();
        for (position, (id, _)) in ids.iter().enumerate() {
            let qualifier = &tiered[position];
            let alike: Vec<usize> = (0..tiered.len())
                .filter(|other| tiered[*other] == *qualifier)
                .collect();
            let qualifier = if alike.len() == 1 {
                qualifier.clone()
            } else {
                // The declarers lie in level order, the root's first, and
                // are numbered from the object's class upward, as a mixin
                // applied twice is.
                let ordinal = alike
                    .iter()
                    .position(|other| *other == position)
                    .map_or(0, |place| alike.len() - place);
                format!("{qualifier} #{ordinal}")
            };
            qualifiers.insert((*name, *id), qualifier);
        }
    }
    qualifiers
}

/// One field a declaration names: the name it was declared with, the id
/// and the name of the mixin of the level declaring it and whether that
/// mixin is shipped, that level's place in the chain, counted from the
/// root, and how the field is filled.
struct Declared {
    name: Symbol,
    declarer: MixinId,
    declarer_name: Symbol,
    shipped: bool,
    level: usize,
    filling: Filling,
}

/// Whether `label` may label a mark: an identifier (§3, `id`: letters,
/// digits and `_`, not starting with a digit) that does not end in
/// `LABEL_SUFFIX`, so that `<label>_DebugLabel` is the one name an
/// expression gives it.
fn is_label(label: &str) -> bool {
    let mut characters = label.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
        && !label.ends_with(LABEL_SUFFIX)
}

/// The labels `text`, an expression the debugger evaluates, names as
/// `<label>_DebugLabel` that `marks` hold, each once, in the order the
/// text first names them: the parameters of the expression's block,
/// whose arguments are the marked objects (`docs/design/debugger.md`,
/// "Marking objects"). Read from the text's identifier tokens, which the
/// expression's tree holds as names, sends' selectors and declarations
/// alike: a label a unary selector or a declaration spells too is a
/// parameter nothing reads, and one a temporary of the expression
/// declares is left to the temporary. A name whose label no mark holds is
/// an ordinary name.
pub(crate) fn used_labels(text: &str, marks: &[Mark], declared: &[&str]) -> Vec<(Symbol, Root)> {
    let mut used: Vec<(Symbol, Root)> = Vec::new();
    let Ok(tokens) = ns_syntax::lex(text) else {
        return used;
    };
    for token in tokens {
        if token.kind != ns_syntax::TokenKind::Identifier {
            continue;
        }
        let Some(name) = text.get(token.span.start as usize..token.span.end as usize) else {
            continue;
        };
        let Some(label) = name.strip_suffix(LABEL_SUFFIX) else {
            continue;
        };
        if declared.contains(&name) || used.iter().any(|(used, _)| used.as_str() == name) {
            continue;
        }
        if let Some(mark) = marks.iter().find(|mark| mark.label == label) {
            used.push((Symbol::intern(name), mark.value.clone()));
        }
    }
    used
}

/// Whether `value`'s children are elements, counted from 1, rather than
/// fields: decided by its shape, as `children` names them, never by its
/// class's name, which a program's own class may share.
fn is_indexed<'gc>(mutator: &Mutator<'gc>, value: Value<'gc>) -> bool {
    let ValueKind::Object(object) = value.kind() else {
        return false;
    };
    mutator.heap.object_shape(object) == ObjectShape::Array
}

/// How many children `value` shows: an instance's fields, an `Array`'s
/// elements, none for anything else -- a reified mixin's one field is an
/// id, which tells a reader nothing (`Heap::describe`).
fn child_count<'gc>(mutator: &Mutator<'gc>, value: Value<'gc>) -> usize {
    let ValueKind::Object(object) = value.kind() else {
        return 0;
    };
    let count = match mutator.heap.object_shape(object) {
        ObjectShape::Instance => mutator.heap.instance_field_count(object),
        ObjectShape::Array => mutator.heap.array_element_count(object),
        _ => None,
    };
    count.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::field_labels;
    use crate::mixin::{DispatchIds, LevelFacts, Mixin, MixinApplication};
    use crate::{Interpreter, Symbol};

    /// An instance whose class's application names a mixin the heap holds
    /// no id for -- a class no program can make, built by hand -- shows
    /// its fields by number: a debugger query never ends the program it
    /// inspects on a layout it cannot name.
    #[test]
    fn a_layout_naming_an_unregistered_mixin_numbers_the_fields() {
        let mut interpreter = Interpreter::bootstrap();
        interpreter.enter(|mutator| {
            let mixin = Rc::new(Mixin::empty(Symbol::intern("Unregistered")));
            let level_facts = LevelFacts::of_mixin(&mixin);
            let application = mutator.heap.register_application(MixinApplication {
                index: crate::heap::ApplicationIndex::UNREGISTERED,
                mixin,
                superclass: None,
                inherits_value: false,
                first_mutable_slot: None,
                identity_method: None,
                instantiation_refusal: None,
                nested_slot: crate::hash::IdentityMap::default(),
                declared_slots: Vec::new(),
                slot_count: 0,
                own_slot_base: 0,
                dispatch_ids: DispatchIds::NONE,
                instance_header: None,
                level_facts,
            });
            let class = mutator
                .heap
                .allocate_self_referential_class(crate::heap::NewClass {
                    application,
                    enclosing: None,
                    declaring_class: None,
                    superclass: None,
                    builtin: None,
                });
            let object = mutator.heap.allocate_instance(class, 2);
            let names: Vec<String> = field_labels(mutator, object, 2)
                .into_iter()
                .map(|label| label.name)
                .collect();
            assert_eq!(names, ["field 0", "field 1"]);
        });
    }
}
