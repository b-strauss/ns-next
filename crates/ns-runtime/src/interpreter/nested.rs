//! The implicit nested-class accessor: `newspeak-spec.pdf` §6.
//!
//! "A declaration of a nested class N nested directly within another class OC
//! implicitly defines a method with the same name and accessibility in OC.
//! The first time this method is invoked on a given receiver r, it evaluates
//! the class declaration, using r as the enclosing object, and returns the
//! resulting class as its result. Subsequent calls on r always return the
//! same class object."
//!
//! Two consequences shape this module. Identity is per receiver -- "each
//! nested class has one piece of state, its enclosing object, and so there
//! must be a distinct class per instance of the enclosing class" -- so the
//! result is cached in a hidden slot of `r` itself (`nested_slot`).
//! Behaviour is per mixin application (§6.2), so the class object is built
//! around whatever `Mutator::apply_mixin` returns, which is shared by
//! every enclosing instance that resolves the clause to the same superclass.
//!
//! This lives under `interpreter/` rather than in `mixin.rs` because it is
//! the one part of nesting that *evaluates Newspeak code*: the superclass
//! clause. That code runs compiled, in an activation of its own -- a
//! `Step::SuperclassClause` continuing with `Continuation::NestedClass`.

use std::rc::Rc;

use ns_syntax::ast;

use crate::Symbol;
use crate::mixin::{Mixin, MixinApplication};
use crate::types::*;

use super::{Mutator, Signal, Step};

/// What a superclass clause evaluates: the `ec` of `newspeak-spec.pdf` §6.1,
/// as an ordinary expression.
///
/// The clause's trailing factory message (`new` in `Object new`) is *not*
/// part of this: `ec` fixes the superclass when the declaration is
/// evaluated, while the message is deferred to every instantiation
/// (`superclass_clause_message` below).
///
/// The resolver already recorded a `Binding` at `clause.receiver.span` for
/// every prefix form (`self`/`super`/`outer X`/bare), computed against the
/// chain of classes *enclosing* the declaration -- so evaluating this
/// expression in a frame whose receiver is the enclosing object is exactly
/// the spec's "as if it occurred inside an instance method of the enclosing
/// class". That is also why this is a plain `ast::Expression` rather than a
/// bespoke evaluation: `compiler::lower`'s identifier lowering already
/// handles every such form, so a clause receiver that is anything other than
/// a builtin class name needs no lowering of its own.
///
/// A declaration that applies mixins (§6.2) evaluates each `<:` clause's
/// receiver by the same rule -- §6.2 builds each clause from §6.1's very
/// `inheritanceClause` production, each "as if it occurred inside an
/// instance method of the enclosing class" -- so each clause is a body of
/// its own (`Mixin::clause_codes`), run in an activation of its own, left
/// to right after the superclass's: a `return` in a block of one ends that
/// clause alone, its value that clause's class, and the next clause is
/// evaluated as usual (`r[semantics.superclass.clause]`).
pub(crate) fn clause_receiver(clause: &ast::SuperclassClause) -> ast::Expression {
    match &clause.receiver {
        ast::SuperclassReceiver::Name { name, .. } => {
            ast::Expression::bare(ast::ExpressionKind::Identifier(name.clone()), name.span)
        }
        // NewspeakNext's `(expression) Name`: the name sent to what the
        // parentheses evaluate to, an ordinary unary send, so that the
        // expression runs here, in the clause's activation
        // (`r[semantics.superclass.parenthesized-receiver]`).
        ast::SuperclassReceiver::Parenthesized { expression, name } => {
            let span = expression.span.merge(name.span);
            let send = ast::Send {
                receiver: (**expression).clone(),
                message: ast::MessageSend {
                    selector: ast::Selector::Unary(name.name.clone()),
                    arguments: Vec::new(),
                    eventual: false,
                    type_arguments: None,
                    comments: Vec::new(),
                    selector_spans: vec![name.span],
                    span: name.span,
                },
                span,
            };
            ast::Expression::bare(ast::ExpressionKind::Send(Box::new(send)), span)
        }
    }
}

/// A declaration's inheritance clauses, its `superclass` clause and its
/// `mixin_applications`, in the order they are evaluated and their bodies
/// stand in `Mixin::clause_codes`: the superclass clause, then each `<:`
/// clause in source order. None for a declaration without a superclass
/// clause, which has no `<:` clause either.
pub(crate) fn inheritance_clauses<'a>(
    superclass: Option<&'a ast::SuperclassClause>,
    mixin_applications: &'a [ast::SuperclassClause],
) -> impl Iterator<Item = &'a ast::SuperclassClause> {
    superclass
        .into_iter()
        .chain(superclass.into_iter().flat_map(move |_| mixin_applications))
}

/// The name the tools give the body of a declaration's clause `index`,
/// its index in `Mixin::clause_codes`: `<owner> superclass clause` for the
/// clause before `with` or `<:`, and `<owner> mixin clause <n>` for the
/// n-th after it, counted from 1 in source order -- the one spelling the
/// debugger's frames and the trace's bodies share.
pub(crate) fn clause_name(owner: &str, index: usize) -> String {
    format!("{owner} {}", clause_label(index))
}

/// The clause at `index` of a declaration's inheritance clauses by itself,
/// `superclass clause` or `mixin clause N`, as `clause_name` writes it
/// after its owner.
pub(crate) fn clause_label(index: usize) -> String {
    match index {
        0 => "superclass clause".to_string(),
        mixin => format!("mixin clause {mixin}"),
    }
}

/// The clause's deferred factory message -- `newspeak-spec.pdf` §6.1's
/// "message determined by the inheritance clause". `None` means the clause
/// wrote none, which §6.1 reads as `new`; the callers name that default
/// themselves rather than synthesizing a `MessageSend` with no source span.
///
/// `last()` rather than a whole chain because the grammar admits exactly one
/// message here (`NewspeakGrammar.ns`: `superclassClause = superclassPrefix
/// opt , unaryMsg , message opt`, and `message` is a single keyword, binary
/// or unary send). `parser::declaration::parse_trailing_sends` is more permissive
/// than that -- it loops `unary* binary* keyword?` -- but a clause it accepts
/// with more than one message already fails earlier, when `ec` (the receiver
/// alone, above) turns out not to be a class object.
pub(crate) fn superclass_clause_message(
    clause: &ast::SuperclassClause,
) -> Option<&ast::MessageSend> {
    clause.messages.last()
}

/// The clause message's argument list as one expression: `{a. b. c}`, whose
/// value is an array of the evaluated arguments. `None` for a message with no
/// arguments (`Object new`, and every clause in the corpus but a handful).
///
/// Only `ClauseMessage::has_arguments` is read off it: the initializers lower
/// the arguments inline, one by one.
pub(crate) fn superclass_clause_message_arguments_expression(
    clause: &ast::SuperclassClause,
) -> Option<ast::Expression> {
    let message = superclass_clause_message(clause)?;
    if message.arguments.is_empty() {
        return None;
    }
    let arguments = ast::ExpressionKind::DynamicArray {
        elements: message.arguments.clone(),
        span: message.span,
    };
    Some(ast::Expression::bare(arguments, message.span))
}

/// The `cached_field` of a send that brings no hidden slot's index: the
/// lookup's, and a hit whose guard does not fix the receiver's application.
pub(crate) const NO_CACHED_FIELD: u32 = u32::MAX;

/// The implicit accessor for `nested` on `receiver`. `receiver` is the
/// enclosing object `r`; `nested` is the declaration `dispatch` found on
/// `r`'s class chain; `declaring_class` is the class object of the level
/// that declares it -- the `ClassReference` `Lookup::NestedClass` carries.
///
/// Decides the accessor without running anything: `receiver`'s own cache if
/// it is already filled, or -- for a declaration with no clause at all --
/// `Object` as a value outright, and otherwise the clause's activation, with
/// steps 3-5 in its continuation (`after_clause`).
///
/// `declaring_class` is *not* `r`'s own class whenever the declaration is
/// inherited, and the difference is observable: the clause is lexically
/// part of the declaring class, so a `super`-prefixed clause receiver
/// (`resolver::resolve_superclass_clause` binds it as `Binding::SuperSend`)
/// must start its lookup at the declaring class's superclass, not at the
/// receiver's dynamic class's superclass -- which for an inherited
/// declaration is one or more levels too deep.
///
/// `cached_field` is the hidden slot's absolute index a cache hit brings,
/// `NO_CACHED_FIELD` for every other send: the hit's guard fixed the
/// receiver's application, and so the index, so a filled slot answers with
/// one load and no hash lookup. An empty slot, or one whose creation is
/// underway, takes the steps below as if nothing had been cached.
pub(crate) fn nested_class<'gc>(
    mutator: &mut Mutator<'gc>,
    receiver: Value<'gc>,
    nested: &Rc<Mixin>,
    declaring_class: ClassReference<'gc>,
    cached_field: u32,
) -> Result<Step<'gc>, Signal<'gc>> {
    if cached_field != NO_CACHED_FIELD
        && let Some(cached) = receiver
            .as_object()
            .and_then(|object| mutator.heap.instance_field(object, cached_field as usize))
        && !cached.is_nil()
        && !is_creation_in_progress(cached)
    {
        return Ok(Step::Value(cached));
    }
    let Some((receiver_object, index, cached)) = cache_slot(mutator, receiver, nested) else {
        return Err(no_cache_slot_error(receiver, nested.name));
    };
    // Step 1: the receiver's own cache. `Nil` is "not yet" -- `instantiate`
    // fills every slot, hidden ones included, with `Nil`, and a materialized
    // class object is never `Nil` -- and a serial is "underway,
    // further down the stack", so the slot answers both questions and no
    // side table is needed.
    match cached {
        cached if cached.is_nil() => {}
        cached if is_creation_in_progress(cached) => {
            return Err(cyclic_definition_error(receiver, nested.name));
        }
        cached => return Ok(Step::Value(cached)),
    }
    // Step 2: the superclass clause, evaluated in the receiver's context.
    // Taken even by a declaration without a clause, which never marks: the
    // number is simply never read there.
    let serial = mutator.next_creation_serial;
    mutator.next_creation_serial += 1;
    let creation = NestedClassCreation {
        enclosing: receiver_object,
        index,
        nested: nested.clone(),
        declaring_class,
        serial,
        clause: 0,
        classes: Vec::new(),
    };
    // Whether there is a clause at all is read off the mixin, not off its
    // declaration: a mixin decoded from an image has no declaration, and the
    // answer decides whether any code runs.
    if nested.superclass.is_none() {
        // No clause at all (`class N = (...)`): `Object`, the same default
        // `Mutator::load_root_class` gives a root class.
        let object = Value::object(mutator.builtin_class(BuiltinClass::Object));
        let mut creation = creation;
        creation.classes.push(object);
        return after_clause(mutator, creation);
    }
    Ok(Step::SuperclassClause(Box::new(creation)))
}

/// The class `nested_class` answers for the same arguments when it
/// answers one without running or raising anything: the receiver's
/// hidden slot holding a made class, read at `cached_field` or found as
/// the lookup finds it. `None` where `nested_class` would make the class,
/// a creation is underway or the receiver has no slot for `nested` --
/// the interpreter's to run (`Mutator::act_for_machine_code`).
pub(crate) fn made_class<'gc>(
    mutator: &Mutator<'gc>,
    receiver: Value<'gc>,
    nested: &Rc<Mixin>,
    cached_field: u32,
) -> Option<Value<'gc>> {
    let made = |cached: Value<'gc>| !cached.is_nil() && !is_creation_in_progress(cached);
    if cached_field != NO_CACHED_FIELD
        && let Some(cached) = receiver
            .as_object()
            .and_then(|object| mutator.heap.instance_field(object, cached_field as usize))
        && made(cached)
    {
        return Some(cached);
    }
    cache_slot(mutator, receiver, nested)
        .map(|(_, _, cached)| cached)
        .filter(|cached| made(*cached))
}

/// The compiled body of `nested`'s clause `index`, a declaration with a
/// clause: the superclass clause's for 0, each `<:` clause's after it.
///
/// Its activation (`Mutator::push_step`) runs as part of the class that
/// *declares* it: the clause is resolved against that declaration's
/// enclosing chain, and `super`-prefixed forms look up from that class's
/// superclass -- which is why the activation's class is the declaring class
/// rather than the receiver's own (dynamic) class, the two differing exactly
/// when the declaration is inherited. Its kind, `FrameKind::SuperclassClause`,
/// makes it a return target (`Mutator::catches_return`), so that a `return`
/// in a block of one clause ends that clause alone, as a method's ends its
/// method; which clause a frame runs its body says.
pub(super) fn clause_code(nested: &Mixin, index: usize) -> Rc<crate::bytecode::CompiledCode> {
    nested.clause_codes.get(index).cloned().unwrap_or_else(|| {
        panic!("internal: mixin with a clause carries no compiled form for it (a mixin built from source always does; verify_mixins refuses a decoded one)")
    })
}

/// A clause of `creation` returned `class`: the next clause's activation,
/// under the same marker, or once the last has returned, the end of the
/// creation's clauses and steps 3-5 (`after_clause`). `Mutator::resume`
/// calls this when a clause's activation returns.
pub(crate) fn clause_answered<'gc>(
    mutator: &mut Mutator<'gc>,
    mut creation: Box<NestedClassCreation<'gc>>,
    class: Value<'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    creation.classes.push(class);
    if creation.classes.len() < creation.nested.clause_codes.len() {
        creation.clause += 1;
        return Ok(Step::SuperclassClause(creation));
    }
    end_creation(mutator, &creation);
    after_clause(mutator, *creation)
}

/// Steps 3-5, once every clause has answered, `creation.classes` the
/// superclass and each `<:` clause's class in clause order:
/// `clause_answered` calls this when the last clause's activation returns,
/// and `nested_class` directly for a declaration with no clause, `Object`
/// its one class. By value, not boxed: only the continuation needs the box.
pub(crate) fn after_clause<'gc>(
    mutator: &mut Mutator<'gc>,
    creation: NestedClassCreation<'gc>,
) -> Result<Step<'gc>, Signal<'gc>> {
    let NestedClassCreation {
        enclosing,
        index: _,
        nested,
        declaring_class,
        serial: _,
        clause: _,
        mut classes,
    } = creation;
    debug_assert_eq!(
        classes.len(),
        nested.clause_codes.len().max(1),
        "internal: every clause answered"
    );
    let applied = classes.split_off(1);
    let superclass = classes[0];
    // A declaration that applies mixins builds its levels out of line, so a
    // declaration without `<:` takes only the two tests it always took.
    let (superclass, super_application) = if nested.mixin_applications.is_empty() {
        let Some(superclass) = superclass.as_object() else {
            return Err(not_a_class_error(nested.name, superclass));
        };
        let Some(super_application) = mutator.heap.class_application(superclass) else {
            return Err(not_a_class_error(nested.name, Value::object(superclass)));
        };
        if is_metaclass(mutator, superclass) {
            return Err(metaclass_error(nested.name, superclass));
        }
        (superclass, super_application)
    } else {
        superclass_with_applied_levels(mutator, &nested, superclass, applied)?
    };
    // The clause was user code on `enclosing`, and the bulk forward may have
    // replaced it meanwhile: the slot and the declaring level are looked up
    // again in its current chain, and an object that no longer has the
    // declaring level's slots gets no class, as an own-slot access on such
    // a receiver raises.
    let Some((index, cached)) = current_cache(mutator, enclosing, &nested) else {
        return Err(no_longer_caches_error(
            mutator,
            enclosing,
            &nested,
            declaring_class,
        ));
    };
    // What the slot holds now is the accessor's step 1 again: a replacement
    // may have its own class cached, which stays the one class of the
    // declaration for it, or its own creation underway further down the
    // stack, whose clause this one would race. Only an empty slot -- every
    // creation's, once `end_creation` has reset its own marker -- takes the
    // class built here.
    match cached {
        cached if cached.is_nil() => {}
        cached if is_creation_in_progress(cached) => {
            return Err(cyclic_definition_error(
                Value::object(enclosing),
                nested.name,
            ));
        }
        cached => return Ok(Step::Value(cached)),
    }
    let Some(declaring_class) =
        current_declaring_class(mutator, enclosing, &nested, declaring_class)
    else {
        return Err(no_longer_caches_error(
            mutator,
            enclosing,
            &nested,
            declaring_class,
        ));
    };
    // A declaration without a body is the mixin application it writes
    // (§6; `object-model.md`, "Mixin application"): its class object is the
    // top level `superclass_with_applied_levels` built, with no level of
    // its own over it.
    if !nested.has_body {
        return Ok(Step::Value(Value::object(body_less_class(
            mutator,
            enclosing,
            declaring_class,
            &nested,
            index,
            superclass,
        ))));
    }
    // Step 3: the application cache decides whether this behaviour already
    // exists. Two enclosing instances whose clauses land on the same
    // superclass application share one application, and therefore one
    // compiled body and one instance layout (§6.2).
    let application = mutator.apply_mixin(&nested, Some(&super_application));
    // §3.1.1's enclosing-object condition, asked once, where this class
    // object comes into being; a class that is no value pays this one
    // test. Only *decided* here -- `allocate_for_factory` is what refuses,
    // once the verdict is recorded on the class object below
    // (`value_class.rs`'s doc comment says why). The other class-level
    // condition, no identity method, is already folded into `application`'s
    // own `instantiation_refusal` by `apply_mixin` above, so it needs no
    // call here.
    let value_class_refusal = if application.inherits_value {
        crate::interpreter::value_class::check_value_class(mutator, enclosing, superclass)
    } else {
        None
    };
    // Step 4: identity is per receiver. The class object's superclass chain
    // and its application's superclass chain are linked together here --
    // `dispatch::next_level` steps both and stops if either is missing.
    // `declaring_class` records the level this declaration is written in,
    // which is what `dispatch::kth_enclosing_object` steps out along; unlike
    // the superclass chain it does not follow inheritance.
    let class = mutator.new_class_object(
        application,
        Some(enclosing),
        Some(declaring_class),
        Some(superclass),
    );
    if let Some(refusal) = value_class_refusal
        && !mutator.record_value_class_refusal(class, refusal)
    {
        unreachable!("internal: a nested class is a class object");
    }
    // Step 5: cache before answering, so step 1 hits from now on.
    crate::interpreter::locals::store_instance_field(
        &mut mutator.heap,
        Value::object(enclosing),
        index,
        Value::object(class),
    );
    // A shipped module's class gets its shipped names when it comes into
    // being, so that an encoder, which can reach only a class that exists,
    // meets no shipped class without a name. Only shipped source pays more
    // than this one test.
    if nested.shipped {
        name_a_shipped_class(mutator, enclosing, &nested, class);
    }
    Ok(Step::Value(Value::object(class)))
}

/// Steps 4 and 5 for a body-less declaration (`Mixin::has_body`), whose
/// class object `class` is the level its last `<:` clause added, already
/// built: the declaration's own scope recorded on it -- `enclosing` and
/// `declaring_class`, which the declaration's own code walks out from
/// (`interpreter::sends::lexical_origin`) where the level's are the named
/// class's (§6.2) -- then §3.1.1's enclosing-object condition decided on
/// it, on the declaration's enclosing object and the level's both
/// (`value_class::check_body_less_value_class`), then the class cached in
/// `enclosing`'s hidden slot `index` and, for a shipped module's, named.
#[cold]
#[inline(never)]
fn body_less_class<'gc>(
    mutator: &mut Mutator<'gc>,
    enclosing: ObjectReference<'gc>,
    declaring_class: ClassReference<'gc>,
    nested: &Rc<Mixin>,
    index: usize,
    class: ClassReference<'gc>,
) -> ClassReference<'gc> {
    let scope = crate::heap::DeclarationScope {
        enclosing: Some(enclosing),
        declaring_class: Some(declaring_class),
    };
    if !mutator.heap.class_set_declaration_scope(class, scope) {
        unreachable!("internal: a body-less declaration's class object keeps its scope");
    }
    let value_class_refusal = if mutator.heap.class_inherits_value(class) {
        crate::interpreter::value_class::check_body_less_value_class(mutator, enclosing, class)
    } else {
        None
    };
    if let Some(refusal) = value_class_refusal
        && !mutator.record_value_class_refusal(class, refusal)
    {
        unreachable!("internal: a nested class is a class object");
    }
    crate::interpreter::locals::store_instance_field(
        &mut mutator.heap,
        Value::object(enclosing),
        index,
        Value::object(class),
    );
    if nested.shipped {
        name_a_shipped_class(mutator, enclosing, nested, class);
    }
    class
}

/// Records `class`, which the declaration `nested` just evaluated to with
/// `enclosing` as its enclosing object, under its shipped names when
/// `enclosing` is a recorded shipped module's instance and `nested` one of
/// the declarations of that module's root. A class built before its
/// module's instance is recorded -- by the module's own initializer, or by
/// the kernel's phase of the boot -- is named when the instance is
/// recorded (`Mutator::name_built_shipped_classes`, which the boot's
/// `complete_shipped_world` and the mirror's `recordShippedModule:` both
/// run).
#[cold]
#[inline(never)]
fn name_a_shipped_class<'gc>(
    mutator: &mut Mutator<'gc>,
    enclosing: ObjectReference<'gc>,
    nested: &Rc<Mixin>,
    class: ClassReference<'gc>,
) {
    let Some(module) = mutator.shipped_world.module_of_instance(enclosing) else {
        return;
    };
    let Some(root) = mutator
        .heap
        .class_application(mutator.heap.object_class(enclosing))
    else {
        return;
    };
    let declared_in_root = mutator
        .heap
        .known_mixin_id(&root.mixin)
        .zip(mutator.heap.known_mixin_id(nested))
        .is_some_and(|(root_id, nested_id)| mutator.heap.nested_of(root_id).contains(&nested_id));
    if declared_in_root {
        mutator.record_shipped_class(module, nested, class);
    }
}

/// The class a declaration that applies mixins builds its own class on, and
/// that class's application: §6.2's levels, one per `<:` clause, stacked on
/// the superclass `value` names, the declaration's own class going on top of
/// the last -- or, for a declaration without a body, the last itself, which
/// is its class (`Mixin::has_body`). `value` is the superclass clause's
/// answer and `applied` each `<:` clause's, in clause order.
#[cold]
#[inline(never)]
fn superclass_with_applied_levels<'gc>(
    mutator: &mut Mutator<'gc>,
    nested: &Rc<Mixin>,
    value: Value<'gc>,
    applied: Vec<Value<'gc>>,
) -> Result<(ClassReference<'gc>, Rc<MixinApplication>), Signal<'gc>> {
    let Some(superclass) = value.as_object() else {
        return Err(not_a_class_error(nested.name, value));
    };
    let Some(super_application) = mutator.heap.class_application(superclass) else {
        return Err(not_a_class_error(nested.name, Value::object(superclass)));
    };
    if is_metaclass(mutator, superclass) {
        return Err(metaclass_error(nested.name, superclass));
    }
    let applied: Vec<(usize, Value<'gc>)> = applied.into_iter().enumerate().collect();
    let top = build_applied_levels(
        mutator,
        nested,
        Some((superclass, super_application)),
        &applied,
    )?;
    Ok(top.expect("internal: build_applied_levels answers a level over a superclass"))
}

/// The levels §6.2 adds between `declaration`'s own class and `superclass`,
/// built from `applied`: each `<:` clause's index into
/// `declaration.mixin_applications` with the class its receiver evaluated to,
/// in clause order. Answers the top level -- the superclass the
/// declaration's own class is built on, or for a body-less declaration its
/// class itself -- which is `superclass` itself when `applied` is empty. Each class travels with its application, so that
/// neither the caller nor the next level looks up one already in hand.
///
/// The one place a level is built, for a module's root class
/// (`Mutator::load_root_class`) and for a nested one (`after_clause`) alike.
/// Each level is an ordinary class object: the applied class's mixin applied
/// to the level below (§6.2: "a class *I* with mixin *M* and superclass
/// *S*"), so lookup, `super` and the instantiation walk step through it like
/// any other. Its enclosing object is the applied class's -- "the enclosing
/// object of *I* is the enclosing object of *C*" -- and so is its declaring
/// class, the class `outer` continues from past that first hop: a method of
/// the applied mixin was written where the applied class is declared, and
/// resolves `outer` from there, not from the declaration applying it.
///
/// Only the named class's own mixin is applied, not its superclass chain:
/// §6.2 applies *C*'s mixin *M*, and a class's mixin is what its own
/// declaration contributes.
pub(crate) fn build_applied_levels<'gc>(
    mutator: &mut Mutator<'gc>,
    declaration: &Rc<Mixin>,
    superclass: Option<(ClassReference<'gc>, Rc<MixinApplication>)>,
    applied: &[(usize, Value<'gc>)],
) -> Result<Option<(ClassReference<'gc>, Rc<MixinApplication>)>, Signal<'gc>> {
    let mut below = superclass;
    for &(index, applied_class) in applied {
        assert!(
            index < declaration.mixin_applications.len(),
            "internal: a caller indexes the clauses it read off this mixin"
        );
        let named = match applied_class.as_object() {
            Some(object) => mutator
                .heap
                .class_application(object)
                .map(|application| (object, application)),
            _ => None,
        };
        // §6.2's clause is §6.1's `inheritanceClause`, and §6.1: "It is a run
        // time error if ec does not evaluate to a class object C."
        let Some((named_class, named_application)) = named else {
            return Err(not_a_mixin_error(declaration.name, index, applied_class));
        };
        let (below_class, below_application) = match below {
            Some((class, application)) => (Some(class), Some(application)),
            None => (None, None),
        };
        let application = mutator.apply_mixin(&named_application.mixin, below_application.as_ref());
        let enclosing = mutator.heap.class_enclosing(named_class);
        let declaring_class = mutator.heap.class_declaring(named_class);
        let clause = crate::mixin::AppliedClause {
            declaration: declaration.clone(),
            index,
            named_builtin: mutator.heap.class_builtin(named_class),
        };
        // A body-less declaration's last clause adds its own class object
        // (`object-model.md`, "Mixin application"), which has the
        // declaration's factory and name; every other level the named
        // class's.
        let class_side =
            if !declaration.has_body && index + 1 == declaration.mixin_applications.len() {
                mutator.metaclass_mixin(declaration)
            } else {
                mutator.class_side_of(named_class, &named_application.mixin)
            };
        let level = mutator.new_applied_level(
            super::AppliedLevel {
                application: application.clone(),
                enclosing,
                declaring_class,
                superclass: below_class,
            },
            clause,
            named_class,
            class_side,
        );
        below = Some((level, application));
    }
    Ok(below)
}

/// `receiver`'s own object handle together with the absolute index of
/// `nested`'s hidden cache slot in its layout and what that slot holds, or
/// `None` when `receiver`
/// has no such slot -- either because its class's application does not
/// know the declaration (an internal inconsistency) or because its payload
/// is not an `Instance` at all, which a user class inheriting `Array`'s
/// representation really is:
/// `allocate_for_factory` gives those an `ObjectShape::Array` payload with no
/// fields to cache into. Handing back the handle, not just the index,
/// means every caller downstream already holds proof that `receiver` is an
/// object instead of re-deriving it from `receiver` a second time --
/// `NestedClassCreation` is exactly that: it holds an `ObjectReference`, not a
/// `Value`, so a non-object receiver cannot reach it at all.
///
/// The declaration itself, not its name: `MixinApplication::nested_slot` is
/// keyed by the declaration's id so that a subclass's `class N` and the
/// inherited `class N` it shadows cache into different slots.
fn cache_slot<'gc>(
    mutator: &Mutator<'gc>,
    receiver: Value<'gc>,
    nested: &Rc<Mixin>,
) -> Option<(ObjectReference<'gc>, usize, Value<'gc>)> {
    let index = hidden_slot_index(mutator, mutator.class_of(receiver), nested)?;
    match receiver.as_object() {
        Some(object) => mutator
            .heap
            .instance_field(object, index)
            .map(|cached| (object, index, cached)),
        _ => None,
    }
}

/// Whether the accessor of `nested` sent to `receiver` would make the
/// class object and cache it in `receiver` (`nested_class`'s step 2): its
/// hidden slot is `Nil`. A filled slot answers the class, a creation
/// underway answers an error, and a receiver without the slot answers
/// one too, none of them writing anything (`checked::allows_nested_class`).
pub(crate) fn would_make<'gc>(
    mutator: &Mutator<'gc>,
    receiver: Value<'gc>,
    nested: &Rc<Mixin>,
) -> bool {
    cache_slot(mutator, receiver, nested).is_some_and(|(_, _, cached)| cached.is_nil())
}

/// The absolute index of `nested`'s hidden slot in the layout of `class`'s
/// application, or `None` when that application reserves none for it: the
/// one place the index is decided, for the accessor's lookup and for the
/// cache entry that records it (`inline_cache::record`).
pub(crate) fn hidden_slot_index<'gc>(
    mutator: &Mutator<'gc>,
    class: ClassReference<'gc>,
    nested: &Rc<Mixin>,
) -> Option<usize> {
    let id = mutator.heap.known_mixin_id(nested)?;
    mutator
        .heap
        .class_application(class)?
        .nested_slot
        .get(&id)
        .copied()
}

/// The absolute index of `nested`'s cache slot in `enclosing`'s current
/// layout and what the slot holds, or `None` when `enclosing` no longer has
/// one: what `cache_slot` answers, asked again once a superclass clause --
/// user code on `enclosing`, which the bulk forward can replace -- has run,
/// since the index the creation began with was decided from the layout
/// before it.
fn current_cache<'gc>(
    mutator: &Mutator<'gc>,
    enclosing: ObjectReference<'gc>,
    nested: &Rc<Mixin>,
) -> Option<(usize, Value<'gc>)> {
    cache_slot(mutator, Value::object(enclosing), nested).map(|(_, index, cached)| (index, cached))
}

/// The class object of the level of `enclosing`'s current chain whose
/// mixin declares `nested`, by the declaration's id: the declaring class a
/// class created after its superclass clause ran takes, so that its
/// `outer` walk follows the chain of the object it is cached in. A forward
/// during the clause can put an object of another chain there -- an
/// instance of a subclass built in another enclosing instance has another
/// class object at that level, over the same application. `None` only for
/// a chain that lost the level, which `current_cache` has refused already.
///
/// `found`, the declaring class the lookup found before the clause ran, is
/// asked first, by identity alone, since only a forward changes the
/// answer: every creation of a nested class comes here, and it should
/// not pay the walk by id for the forward's rare case.
fn current_declaring_class<'gc>(
    mutator: &Mutator<'gc>,
    enclosing: ObjectReference<'gc>,
    nested: &Rc<Mixin>,
    found: ClassReference<'gc>,
) -> Option<ClassReference<'gc>> {
    let own_class = mutator.class_of(Value::object(enclosing));
    let mut current = Some(own_class);
    while let Some(class) = current {
        if class.same(found) {
            return Some(found);
        }
        current = mutator.heap.class_superclass(class);
    }
    let id = mutator.heap.known_mixin_id(nested)?;
    let mut current = Some(own_class);
    while let Some(class) = current {
        let declares = mutator
            .heap
            .class_application(class)
            .is_some_and(|application| {
                mutator
                    .heap
                    .known_mixin_id(&application.mixin)
                    .is_some_and(|application_id| {
                        mutator.heap.nested_of(application_id).contains(&id)
                    })
            });
        if declares {
            return Some(class);
        }
        current = mutator.heap.class_superclass(class);
    }
    None
}

/// The error of a nested class whose superclass clause left its enclosing
/// object without the slots of the level that declares it -- the bulk
/// forward replaced it -- so the class has nowhere to be cached and no
/// enclosing object to run in. The same error, in the same words, as an
/// own-slot access whose receiver no longer has its level's slots
/// (`interpreter::locals::check_own_slots`).
#[cold]
fn no_longer_caches_error<'gc>(
    mutator: &Mutator<'gc>,
    enclosing: ObjectReference<'gc>,
    nested: &Mixin,
    declaring_class: ClassReference<'gc>,
) -> Signal<'gc> {
    let enclosing = Value::object(enclosing);
    let class = mutator.heap.class_application(declaring_class).map_or_else(
        || "its class".to_string(),
        |application| application.mixin.reflected_name(),
    );
    Signal::Error(NewspeakError::error(
        nested.name,
        enclosing,
        format!(
            "{} no longer has the slots of {class}, which the nested class {} is cached in",
            mutator.heap.describe(enclosing),
            nested.name
        ),
    ))
}
/// Whether a nested class's cache slot says a creation is underway -- exactly
/// while the activation evaluating its superclass clause is on the stack: it
/// holds the serial of that creation (`begin_creation`), a `SmallInteger`,
/// which a class object never is. An access that finds it is a cycle
/// (`cyclic_definition_error`). An image that stores any `SmallInteger` in a
/// hidden slot gets a cyclic-definition error on access, the same
/// wrong-but-safe answer as for any other non-class value it puts there.
///
/// The slot itself, rather than a list of the creations underway, because
/// the slot is already keyed by exactly the pair a cycle is: the enclosing
/// object and the declaration's identity (`MixinApplication::nested_slot`), so
/// `class N = super N (...)`, a subclass redeclaring what it inherits, has a
/// slot of its own and is not reported as a cycle. The check is one read the
/// accessor makes anyway, where a list was scanned in full at every level of
/// a deep chain of creations -- quadratic in that depth -- and nothing here
/// is an object identity a moving collector would have to rewrite. SOMns
/// likewise keeps a class slot's whole state in the slot
/// (`ClassSlotAccessNode`, where nil means "create").
///
/// A primitive, not a new kind of `Value`: it is written only over `Nil` and
/// only by `begin_creation`, and replaced by the class or by `Nil` again when
/// the clause's activation is popped, so no Newspeak code ever reads it --
/// nothing but this accessor reads a hidden slot -- and no image holds it,
/// since only a host snapshots, between runs.
fn is_creation_in_progress<'gc>(value: Value<'gc>) -> bool {
    value.as_small_integer().is_some()
}

/// The clause activation of a creation has just been pushed: mark its class
/// as being created, in slot `index` of `enclosing`, where it will be cached,
/// with the creation's `serial`. Only a slot `nested_class` found `Nil` gets
/// here.
pub(super) fn begin_creation<'gc>(
    mutator: &mut Mutator<'gc>,
    enclosing: ObjectReference<'gc>,
    index: usize,
    serial: u64,
) {
    let marker = i64::try_from(serial)
        .ok()
        .map(Value::small_integer)
        .expect("internal: a creation serial fits a SmallInteger");
    mutator.heap.instance_set_field(enclosing, index, marker);
    #[cfg(debug_assertions)]
    {
        mutator.creations_in_progress += 1;
    }
}

/// `creation`'s clause activation has been popped, by a return or by an
/// unwind: the class is no longer being created, and its slot is `Nil` again
/// until `after_clause` caches the class there.
///
/// It resets the marker only where it still is, and only if it is this
/// creation's own serial. A slot the program can reach never changes under
/// it, but the decoder does not bound `InitializeSlot`'s field index, so an
/// image's clause body can overwrite the slot; that value is left as the
/// image wrote it, and is why this is not an assertion, which such an image
/// would turn into a panic. The clause can forward `enclosing`, so the slot
/// is looked up again (`still_the_slot`): the replacement's field at that
/// index may be one of the program's own, which may hold the same number
/// itself. And what is there may be another creation's marker -- the
/// replacement has a creation of its own underway at the same index, whose
/// clause is still on the stack -- which is left for that creation to reset.
pub(super) fn end_creation<'gc>(mutator: &mut Mutator<'gc>, creation: &NestedClassCreation<'gc>) {
    let still_the_slot = current_cache(mutator, creation.enclosing, &creation.nested)
        .is_some_and(|(index, _)| index == creation.index);
    let own_serial = i64::try_from(creation.serial).ok();
    if still_the_slot
        && mutator
            .heap
            .instance_field(creation.enclosing, creation.index)
            .is_some_and(|value| value.as_small_integer() == own_serial)
    {
        mutator
            .heap
            .instance_set_field(creation.enclosing, creation.index, Value::nil());
    }
    #[cfg(debug_assertions)]
    {
        mutator.creations_in_progress -= 1;
    }
}

/// `newspeak-spec.pdf` §6.1: "It is a run time error if ec does not evaluate
/// to a class object C." A program error, raised through the ordinary
/// `NewspeakError` channel.
fn not_a_class_error<'gc>(name: Symbol, value: Value<'gc>) -> Signal<'gc> {
    Signal::Error(NewspeakError::error(
        name,
        value,
        format!("the superclass clause of class {name} did not evaluate to a class object"),
    ))
}

/// Whether `class` is a metaclass: its class is `Metaclass` (§3.2, "All
/// metaclasses are instances of class Metaclass").
fn is_metaclass<'gc>(mutator: &Mutator<'gc>, class: ClassReference<'gc>) -> bool {
    mutator.heap.class_builtin(mutator.heap.object_class(class)) == Some(BuiltinClass::Metaclass)
}

/// `newspeak-spec.pdf` §3.2: "Metaclasses may not be subclassed." A
/// superclass clause answering a class object is checked for this before
/// the class is made, so that no class over a metaclass exists, rather
/// than one whose every instantiation fails.
fn metaclass_error<'gc>(name: Symbol, superclass: ClassReference<'gc>) -> Signal<'gc> {
    Signal::Error(NewspeakError::error(
        name,
        Value::object(superclass),
        format!(
            "the superclass clause of class {name} evaluated to a metaclass, which no class may inherit from"
        ),
    ))
}

/// §6.1's run time error for a `<:` clause (§6.2 reuses its production),
/// naming the clause by its position, since a decoded mixin keeps no
/// receiver name to name it by.
fn not_a_mixin_error<'gc>(name: Symbol, index: usize, value: Value<'gc>) -> Signal<'gc> {
    Signal::Error(NewspeakError::error(
        name,
        value,
        format!(
            "mixin application clause {} of class {name} did not evaluate to a class object",
            index + 1
        ),
    ))
}

/// A class whose own creation depends on itself: `class N = N new (...)`,
/// or any longer cycle through other nested declarations of the same
/// receiver. §6 makes the accessor evaluate the declaration, so a clause
/// naming the class being created reaches the accessor again before the
/// cache slot is filled and would otherwise recurse until the activation
/// limit stopped it -- a stack overflow that names no class, not a
/// diagnosis.
///
/// This is a cycle in class *creation*, not general user recursion: the
/// creation of one class object for one receiver happens exactly once, so a
/// second entry for the same (receiver, declaration) is unconditionally a
/// cycle. The cache slot detects it, holding the first entry's serial while its
/// clauses run. The message names the clauses together: the marker spans the
/// whole creation, from the first clause's push to the last clause's return,
/// and does not say which of them re-entered the accessor.
fn cyclic_definition_error<'gc>(receiver: Value<'gc>, name: Symbol) -> Signal<'gc> {
    Signal::Error(NewspeakError::error(
        name,
        receiver,
        format!(
            "cyclic class definition: evaluating the inheritance clauses of class {name} \
             requires class {name} itself"
        ),
    ))
}

/// A receiver with no hidden slot to cache the nested class in. Reachable
/// from a real program: a class inheriting `Array`'s payload representation
/// gets an `ObjectShape::Array` instance, which has no fields -- the same
/// known gap that already makes an
/// ordinary slot declared on such a class unwritable. Refusing here is what
/// keeps §6's "subsequent calls on r always return the same class object"
/// from silently becoming "a fresh class object every call".
fn no_cache_slot_error<'gc>(receiver: Value<'gc>, name: Symbol) -> Signal<'gc> {
    Signal::Error(NewspeakError::error(
        name,
        receiver,
        format!(
            "cannot access nested class {name}: this object has no slot storage to cache it in"
        ),
    ))
}
