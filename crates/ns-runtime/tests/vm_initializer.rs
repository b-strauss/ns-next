//! Instance initializers: a class's slot initializers and `initExprs`,
//! compiled into one body per mixin and run on each level's own activation.

use indoc::indoc;
use std::path::PathBuf;
use std::rc::Rc;

use ns_runtime::{
    BuiltinClass, FrameKind, HostResult, HostSignal, Interpreter, Mixin, MixinApplication,
    NewClass, Root, SourceOrigin, Symbol, Value, ValueKind,
};
use ns_syntax::Span;

fn load(source: &str) -> (Interpreter, Root) {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = ns_runtime::resolve(
        module,
        Rc::from(source),
        SourceOrigin::File(PathBuf::from("t.ns")),
    )
    .expect("resolve");
    let mut interpreter = Interpreter::bootstrap();
    let class = interpreter.load_module(&resolved);
    (interpreter, class)
}

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

fn integer_of<'gc>(value: Value<'gc>) -> i64 {
    match value.kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("expected a SmallInteger"),
    }
}

/// Instantiates with `factory_arguments`, sends `getter`, returns the
/// `SmallInteger` it answers.
fn instantiate_and_get(source: &str, factory_arguments: Vec<Value<'static>>, getter: &str) -> i64 {
    let (mut interpreter, class) = load(source);
    let factory_arguments: Vec<Root> = factory_arguments
        .into_iter()
        .map(|argument| interpreter.stash(argument))
        .collect();
    let instance = expect_ok(
        interpreter.instantiate(&class, &factory_arguments),
        "instantiate",
    );
    let result = expect_ok(
        interpreter.send(&instance, Symbol::intern(getter), &[]),
        getter,
    );
    interpreter.enter(|mutator| integer_of(mutator.fetch(&result)))
}

const FACTORY_PARAMETER: &str = indoc! {"
    class Foo x: a = Object new (
      | p = a. |
    ) (
      public p2 = ( ^p )
    ) : ()
"};
const INITIALIZER_EXPRESSIONS: &str = indoc! {"
    class Foo = Object new (
      | q ::= 5. r ::= 0. |
      r:: q + 1.
    ) (
      public r2 = ( ^r )
    ) : ()
"};

#[test]
fn a_slot_initializer_reads_a_factory_parameter() {
    let value = instantiate_and_get(FACTORY_PARAMETER, vec![Value::small_integer(7)], "p2");
    assert_eq!(value, 7);
}

#[test]
fn initializer_expressions_run_after_slot_initializers() {
    let value = instantiate_and_get(INITIALIZER_EXPRESSIONS, vec![], "r2");
    assert_eq!(value, 6);
}

#[test]
fn a_closure_created_in_a_slot_initializer_is_compiled_and_homed_at_the_initializer_frame() {
    let source = indoc! {"
        class Foo = Object new (
          | blk = [ 3 ]. |
        ) (
          public blk2 = ( ^blk )
        ) : ()
    "};
    let (mut interpreter, class) = load(source);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let value = expect_ok(
        interpreter.send(&instance, Symbol::intern("blk2"), &[]),
        "blk2",
    );
    interpreter.enter(|mutator| {
        let Some(object) = mutator.fetch(&value).as_object() else {
            panic!("expected a closure object")
        };
        let code = mutator
            .heap()
            .closure_code(object)
            .unwrap_or_else(|| panic!("expected a closure"));
        assert_eq!(code.argument_count, 0);
        let home = mutator
            .heap()
            .closure_home(object)
            .unwrap_or_else(|| panic!("expected a closure"));
        assert!(matches!(
            mutator.heap().frame_kind(home),
            FrameKind::Initializer(..)
        ));
    });
}

#[test]
fn a_return_inside_a_block_in_initializer_expressions_escapes_instantiate() {
    // A known gap (`docs/design/execution.md`, "Unwinding"): the
    // `Signal::Return` targets the initializer activation, which is still
    // running, and nothing catches it: the host receives it as
    // `HostSignal::Return`.
    let source = indoc! {"
        class Foo = Object new (
          | |
          [ ^1 ] value.
        ) (
        ) : ()
    "};
    let (mut interpreter, class) = load(source);
    let result = interpreter.instantiate(&class, &[]);
    assert!(matches!(result, Err(HostSignal::Return)));
}

/// A clause's arguments are evaluated by the initializer of the class
/// whose clause it is (§6.3: the message is evaluated "in the context of
/// *i*"), so a `^` in a block there is an initializer's `^`: it targets the
/// initializer's activation, which catches none (the known gap of
/// `a_return_inside_a_block_in_initializer_expressions_escapes_instantiate`),
/// and leaves the whole run rather than handing the block's value to the
/// superclass as its argument.
#[test]
fn a_return_inside_a_block_in_a_clause_argument_escapes_instantiate() {
    let source = indoc! {"
        class Outer = Object new () (
          class Base x: x = Object new (
            | public x = x. |
          ) ()
          public class Derived = Base x: [ ^1 ] value () ()
        ) : ()
    "};
    for lowering in [
        ns_runtime::Lowering::Optimized,
        ns_runtime::Lowering::Reference,
    ] {
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = ns_runtime::resolve(
            module,
            Rc::from(source),
            SourceOrigin::File(PathBuf::from("t.ns")),
        )
        .expect("resolve");
        let mut interpreter = Interpreter::bootstrap_with(lowering);
        let class = interpreter.load_module(&resolved);
        let outer = expect_ok(interpreter.instantiate(&class, &[]), "instantiate Outer");
        let derived = expect_ok(
            interpreter.send(&outer, Symbol::intern("Derived"), &[]),
            "Derived",
        );
        let result = interpreter.send(&derived, Symbol::NEW, &[]);
        assert!(
            matches!(result, Err(HostSignal::Return)),
            "{lowering:?}: the return escapes `Derived new`"
        );
    }
}

// spec: vm.activation.push-checks-arity
#[test]
fn a_factory_arity_mismatch_is_still_the_shared_error() {
    let (mut interpreter, class) = load(FACTORY_PARAMETER);
    match interpreter.instantiate(&class, &[]) {
        Err(HostSignal::Error(error)) => assert!(
            error.message.contains("wrong number of factory arguments"),
            "{}",
            error.message
        ),
        _ => panic!("expected the arity error"),
    }
}

// ---------------------------------------------------------------------------
// `InitializeSlot`'s field index must be relative to the mixin, not baked in
// absolute at compile time.
// ---------------------------------------------------------------------------

/// A bare `SlotDeclaration` with no initializer -- only its presence (for the
/// slot count) matters here, exactly like `tests/mixin.rs`'s own helper of the
/// same shape.
fn slot_declaration(name: &str) -> ns_runtime::mixin::MixinSlot {
    ns_runtime::mixin::MixinSlot::from_declaration(raw_slot_declaration(name))
}

fn raw_slot_declaration(name: &str) -> Rc<ns_syntax::ast::SlotDeclaration> {
    Rc::new(ns_syntax::ast::SlotDeclaration {
        access: None,
        name: ns_syntax::ast::Identifier {
            name: name.to_string(),
            span: Span::new(0, 0),
        },
        type_annotation: None,
        mutability: ns_syntax::ast::SlotMutability::Immutable,
        initializer: None,
        lazy: false,
        access_before_lazy: false,
        simultaneous: false,
        comments: Vec::new(),
        span: Span::new(0, 0),
    })
}

/// A class object wrapping `application` directly -- built without
/// `load_module`/`load_root_class` because the point of this
/// test is to apply *one* mixin to two different superclass shapes, which
/// `load_module` cannot do (it always builds a fresh `Mixin` per module).
fn make_class(
    interpreter: &mut Interpreter,
    class_of_class: BuiltinClass,
    application: Rc<MixinApplication>,
) -> Root {
    interpreter.enter(|mutator| {
        let class_of_class = mutator.builtin_class(class_of_class);
        // Deliberately no class-object superclass link: this test only
        // checks where the mixin's *own* slot lands, never a superclass
        // level's own slots, so `climb_levels` (which walks this field, not
        // the application's) finding no level above this one is exactly
        // right.
        let class = mutator.heap_mut().allocate_class(
            class_of_class,
            NewClass {
                application,
                enclosing: None,
                declaring_class: None,
                superclass: None,
                builtin: None,
            },
        );
        mutator.stash(Value::object(class))
    })
}

/// The `SmallInteger` held at `instance`'s field `index` -- `Value` has no
/// `PartialEq`, so this reads through the one variant the test needs
/// instead of comparing `Value`s directly.
fn field_at<'gc>(heap: &ns_runtime::Heap<'gc>, instance: Value<'gc>, index: usize) -> i64 {
    let Some(object) = instance.as_object() else {
        panic!("expected an instance")
    };
    match heap.instance_field(object, index) {
        Some(field) => field
            .as_small_integer()
            .unwrap_or_else(|| panic!("expected field {index} to hold a SmallInteger")),
        None => panic!("expected an Instance payload"),
    }
}

// spec: vm.compiler.mixin-relative-slot-index
#[test]
fn a_mixin_applied_to_different_superclasses_initializes_its_own_slot_at_each_ones_absolute_offset()
{
    // `InitializeSlot` must not carry an ABSOLUTE field index, baked in at
    // compile time from whichever class the compiler happens to be called
    // against: the compiled initializer is shared by *every* application of
    // its mixin (it lives on the mixin, not on a class object, per §6.2).
    // Two applications of the SAME mixin to superclasses with different
    // slot counts legitimately disagree about where the mixin's own slot
    // lands, so an absolute index could only be right for one of them. The
    // failure is general, not nested-class-only -- reproducing it needs one
    // `Rc<Mixin>` applied to two different superclasses, which only happens
    // by calling `Mutator::apply_mixin` directly (`load_module` always
    // builds a fresh `Mixin` per module, so two ordinary loaded classes
    // never share one).
    //
    // The mixin is the one `load_module` built, so the initializer it
    // compiled for it -- keyed by that mixin -- is the one both hand-made
    // applications run.
    let source = indoc! {"
        class Shared x: a = Object new (
          | v = a. |
        ) (
        ) : ()
    "};
    let (mut interpreter, loaded) = load(source);
    let shared_mixin = interpreter.enter(|mutator| {
        let Some(loaded) = mutator.fetch(&loaded).as_object() else {
            panic!("load_module answers a class object")
        };
        mutator
            .heap()
            .class_application(loaded)
            .expect("a class object")
            .mixin
            .clone()
    });

    // Two structurally different superclass shapes for the same mixin: one
    // application inherits two slots (own_slot_base must be 2), the other
    // inherits none (own_slot_base must be 0).
    let (a_application, b_application) = interpreter.enter(|mutator| {
        let two_slots = Rc::new(Mixin {
            slots: vec![slot_declaration("p"), slot_declaration("q")],
            ..Mixin::empty(Symbol::intern("TwoSlots"))
        });
        let two_slot_super = mutator.apply_mixin(&two_slots, None);
        let a_application = mutator.apply_mixin(&shared_mixin, Some(&two_slot_super));
        let b_application = mutator.apply_mixin(&shared_mixin, None);
        (a_application, b_application)
    });
    assert_ne!(
        a_application.own_slot_base, b_application.own_slot_base,
        "the setup must actually give the two applications different bases"
    );

    let a_class = make_class(
        &mut interpreter,
        BuiltinClass::Object,
        a_application.clone(),
    );
    let b_class = make_class(
        &mut interpreter,
        BuiltinClass::Object,
        b_application.clone(),
    );

    let a_instance = expect_ok(
        interpreter.instantiate(&a_class, &[interpreter.stash(Value::small_integer(11))]),
        "instantiate a",
    );
    let b_instance = expect_ok(
        interpreter.instantiate(&b_class, &[interpreter.stash(Value::small_integer(22))]),
        "instantiate b",
    );
    interpreter.enter(|mutator| {
        assert_eq!(
            field_at(
                mutator.heap(),
                mutator.fetch(&a_instance),
                a_application.own_slot_base
            ),
            11,
            "a's own slot must land at its own application's absolute offset"
        );
        assert_eq!(
            field_at(
                mutator.heap(),
                mutator.fetch(&b_instance),
                b_application.own_slot_base
            ),
            22,
            "b's own slot must land at its own application's absolute offset"
        );
    });
}

/// A real three-level chain -- `Leaf` -> `Middle` -> `Base`, each level
/// declaring two slots of its own and passing an argument up through its
/// superclass clause.
///
/// Until the clause's message was evaluated per level, no test ran two compiled
/// `InitializeSlot` bodies in one chain, so the per-level slot base a
/// mixin-relative `own_index` is offset by was only ever proven by inspection.
/// Here `Base`'s slots must land at 0-1, `Middle`'s at 2-3 and `Leaf`'s at 4-5
/// of the *same* instance: a level running with another level's base overwrites
/// its superclass's slots instead of its own.
// spec: vm.compiler.mixin-relative-slot-index
#[test]
fn a_three_level_chain_initializes_every_level_at_its_own_absolute_offsets() {
    let source = indoc! {"
        class Levels = Object new () (
            public class Base withBase: b = Object new (| b1 ::= b. b2 ::= 10. |) (
            )
            public class Middle withMiddle: m = Base withBase: m + 1 (| m1 ::= m. m2 ::= 20. |) (
            )
            public class Leaf = Middle withMiddle: 2 (| l1 ::= 3. l2 ::= 30. |) (
            )
        ) : ()
    "};
    let (mut interpreter, class) = load(source);
    let module = expect_ok(interpreter.instantiate(&class, &[]), "instantiate Levels");
    let leaf_class = expect_ok(
        interpreter.send(&module, Symbol::intern("Leaf"), &[]),
        "Leaf",
    );
    let leaf = expect_ok(
        interpreter.send(&leaf_class, Symbol::intern("new"), &[]),
        "Leaf new",
    );
    // `Middle withMiddle: 2` -> `Base withBase: 2 + 1`, so the deepest
    // level's own argument is the one its own clause computed.
    interpreter.enter(|mutator| {
        let leaf = mutator.fetch(&leaf);
        for (index, expected) in [(0, 3), (1, 10), (2, 2), (3, 20), (4, 3), (5, 30)] {
            assert_eq!(
                field_at(mutator.heap(), leaf, index),
                expected,
                "field {index} holds the wrong level's value"
            );
        }
    });
}

/// `selector` sent to `receiver`: its `SmallInteger` answer, or the text
/// of the error the send raised.
fn answer_or_error(
    interpreter: &mut Interpreter,
    receiver: &Root,
    selector: &str,
) -> Result<i64, String> {
    match interpreter.send(receiver, Symbol::intern(selector), &[]) {
        Ok(result) => Ok(interpreter.enter(|mutator| integer_of(mutator.fetch(&result)))),
        Err(HostSignal::Return) => panic!("{selector}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => Err(error.message),
    }
}

/// `selector` sent to `receiver`, which answers a `SmallInteger`.
fn answer(interpreter: &mut Interpreter, receiver: &Root, selector: &str) -> i64 {
    answer_or_error(interpreter, receiver, selector)
        .unwrap_or_else(|message| panic!("{selector}: unexpected Newspeak error: {message}"))
}

/// The cells warmed on `Derived`, whose superclass `Base` runs nothing and
/// is passed, and on `Base` itself; then an install gives `Base` a slot
/// initializer, and every instantiation after it runs it: the install
/// vacated the cells that recorded the pass (`docs/design/dispatch.md`,
/// "Invalidation").
// spec: vm.dispatch.invalidation-after-change
#[test]
fn an_install_that_gives_the_superclass_an_initializer_is_seen() {
    let source = indoc! {"
        class Subject usingPlatform: platform = Object new (
          |
            ClassMirror = platform mirrors ClassMirror.
          |
        ) (
          class Base = Object new (| public mark |) ()
          class Derived = Base new (| public own = 1. |) ()

          public marks = (
            | sum ::= 0. |
            1 to: 50 do: [:index |
              | derived = Derived new mark. base = Base new mark. |
              derived isNil ifFalse: [sum:: sum + derived].
              base isNil ifFalse: [sum:: sum + (base * 100)]].
            ^sum
          )

          public edit = (
            | builder = (ClassMirror reflecting: Base) mixin declaration asBuilder. |
            builder header source: 'class Base = Object new (| public mark ::= 7. |)'.
            builder install.
            ^0
          )
        ) : ()
    "};
    let (mut interpreter, class) = load(source);
    let platform = interpreter.platform();
    let subject = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    );
    for _ in 0..3 {
        assert_eq!(answer(&mut interpreter, &subject, "marks"), 0);
    }
    answer(&mut interpreter, &subject, "edit");
    for _ in 0..3 {
        assert_eq!(
            answer(&mut interpreter, &subject, "marks"),
            50 * 7 + 50 * 700,
            "every instantiation after the install runs Base's new initializer"
        );
    }
}

/// One nested class declared in two enclosing objects whose superclass
/// clauses name two classes, so that it has two applications: its
/// factory's one site sees them alternately, and each instantiation runs
/// its own superclass's initializer.
// spec: vm.dispatch.application-cache-key
// spec: semantics.class.per-enclosing-object
#[test]
fn a_cell_keyed_by_application_tells_two_enclosing_objects_apart() {
    let source = indoc! {"
        class Keyed = Object new () (
          class First = Object new (| public mark = 1. |) ()
          class Second = Object new (| public mark = 2. |) ()
          class Outer over: base = Object new (| Base = base. |) (
            public class Inner = Base new () ()

            public make = (
              ^Inner new
            )
          )

          public run = (
            |
              first = Outer over: First.
              second = Outer over: Second.
              sum ::= 0.
            |
            1 to: 100 do: [:index | sum:: sum + first make mark + (second make mark * 10)].
            ^sum
          )
        ) : ()
    "};
    let (mut interpreter, class) = load(source);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..3 {
        assert_eq!(answer(&mut interpreter, &instance, "run"), 2100);
    }
}

/// `Holder`'s `E` names, through `Super`, either `C`, whose factory is
/// `y:`, or the body-less `D`, whose class object is the level its clause
/// adds -- `C`'s mixin over `Object`, the application of `C`'s own class
/// object -- and whose factory is `new`. So `E` has one application in
/// both holders, and its superclass initialization targets class objects
/// of one application that decide differently: for `D` it is §6.1's
/// error.
const CHOSEN: &str = indoc! {"
    class Chosen = Object new () (
      class C y: w = Object new (| public a = w. |) ()
      class D = Object new <: C y: 7.
      class Holder pick: useC = Object new (| useC = useC. |) (
        public Super = (
          ^useC ifTrue: [C] ifFalse: [D]
        )

        public class E = Super y: 1 () ()

        public make = (
          ^E new a
        )
      )

      public touch = (
        ^D new a
      )

      public warm = (
        | holder = Holder pick: true. sum ::= 0. |
        1 to: 50 do: [:index | sum:: sum + holder make].
        ^sum
      )

      public other = (
        ^(Holder pick: false) make
      )
    ) : ()
"};

/// The text of §6.1's error `CHOSEN`'s `other` raises.
const CHOSEN_ERROR: &str =
    "the superclass clause of class E sends #y:, but the primary factory of class D is #new";

/// `CHOSEN` with `D`'s class object made before the cells are warmed:
/// `C`'s application is not regular, so the cell re-reads the class
/// object it starts at, and `D`'s, read again, misses.
// spec: vm.dispatch.key-covers-every-dependency
#[test]
fn a_class_object_of_one_application_that_decides_otherwise_is_a_miss() {
    let (mut interpreter, class) = load(CHOSEN);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    assert_eq!(answer(&mut interpreter, &instance, "touch"), 7);
    for _ in 0..3 {
        assert_eq!(answer(&mut interpreter, &instance, "warm"), 50);
    }
    let error = answer_or_error(&mut interpreter, &instance, "other")
        .expect_err("D's factory is not E's clause's");
    assert!(error.contains(CHOSEN_ERROR), "{error}");
    assert_eq!(answer(&mut interpreter, &instance, "warm"), 50);
}

/// `CHOSEN` with `D`'s class object made only after the cells are warmed
/// on `C`'s, whose application was regular until then: making it vacates
/// every initializer cell, and `D`'s is decided afresh.
// spec: vm.dispatch.key-covers-every-dependency
// spec: vm.dispatch.invalidation-after-change
#[test]
fn a_class_object_made_irregular_after_the_cell_is_warm_is_a_miss() {
    let (mut interpreter, class) = load(CHOSEN);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..3 {
        assert_eq!(answer(&mut interpreter, &instance, "warm"), 50);
    }
    let error = answer_or_error(&mut interpreter, &instance, "other")
        .expect_err("D's factory is not E's clause's");
    assert!(error.contains(CHOSEN_ERROR), "{error}");
    assert_eq!(answer(&mut interpreter, &instance, "warm"), 50);
}

/// A `<:` clause whose named class is chosen per enclosing object: for
/// `Plain` the level's own part takes the clause's one argument; for the
/// body-less `One`, whose level applies `Two`'s mixin, it takes two, and
/// the arity check raises its error after the site was warmed on
/// `Plain`'s level.
// spec: vm.dispatch.cache-records-lookup
// spec: vm.activation.push-checks-arity
#[test]
fn an_arity_error_is_raised_after_the_cell_is_warm() {
    let source = indoc! {"
        class Arity = Object new () (
          class Two x: a y: b = Object new (| public s = a + b. |) ()
          class One y: q = Object new <: Two x: q y: q.
          class Plain y: q = Object new (| public s = q. |) ()
          class Holder pick: usePlain = Object new (| usePlain = usePlain. |) (
            public Mixed = (
              ^usePlain ifTrue: [Plain] ifFalse: [One]
            )

            public class E = Object new <: Mixed y: 5 () ()

            public make = (
              ^E new s
            )
          )

          public warm = (
            | holder = Holder pick: true. sum ::= 0. |
            1 to: 50 do: [:index | sum:: sum + holder make].
            ^sum
          )

          public other = (
            ^(Holder pick: false) make
          )
        ) : ()
    "};
    let (mut interpreter, class) = load(source);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..3 {
        assert_eq!(answer(&mut interpreter, &instance, "warm"), 250);
    }
    // Twice: a decision that raised is never recorded, so the second is
    // decided again and raises again.
    for _ in 0..2 {
        let error = answer_or_error(&mut interpreter, &instance, "other")
            .expect_err("Two's own part takes two arguments");
        assert!(
            error.contains("wrong number of factory arguments: factory takes 2, got 1"),
            "{error}"
        );
    }
    assert_eq!(answer(&mut interpreter, &instance, "warm"), 250);
}

/// Whether the environment turns a stress mode on (`NS_NEXT_STRESS_*`
/// set, and neither empty nor `0`), several of which vacate the caches or
/// change the class objects a cell was recorded for.
fn a_stress_mode_is_on() -> bool {
    std::env::vars_os().any(|(name, value)| {
        name.to_string_lossy().starts_with("NS_NEXT_STRESS_") && !value.is_empty() && value != "0"
    })
}

/// How many initializer invocations `selector` took from their cells in
/// Rust, sent to `receiver` with machine code off.
fn initializer_hits_of(interpreter: &mut Interpreter, receiver: &Root, selector: &str) -> u64 {
    let before = interpreter.cache_statistics().initializer_hits;
    answer(interpreter, receiver, selector);
    interpreter.cache_statistics().initializer_hits - before
}

/// `CHOSEN`'s warm loop, interpreted, once `D`'s class object made `C`'s
/// application irregular: `E`'s factory's invocation and `E`'s superclass
/// initialization of `C` read a chain through `C`'s application, so each
/// cell records what it read of every level and each hit reads it again
/// -- and is a hit, two a turn at least.
// spec: vm.dispatch.cache-records-lookup
// spec: vm.dispatch.key-covers-every-dependency
#[test]
fn an_irregular_chain_read_again_alike_is_a_hit() {
    let (mut interpreter, class) = load(CHOSEN);
    interpreter.set_jit_enabled(false);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    assert_eq!(answer(&mut interpreter, &instance, "touch"), 7);
    assert_eq!(answer(&mut interpreter, &instance, "warm"), 50);
    let hits = initializer_hits_of(&mut interpreter, &instance, "warm");
    if !a_stress_mode_is_on() {
        assert!(hits >= 100, "{hits} hits");
    }
}

/// `a_passed_chain_to_the_top_answers_the_instance`'s loop, interpreted:
/// every decision of its warm run read regular applications alone, so
/// every one of its three invocations a turn -- `Empty`'s factory's,
/// `Leaf`'s factory's and `Leaf`'s superclass initialization of `Empty`
/// -- is taken from its cell by one compare.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn a_regular_decision_is_taken_from_its_cell() {
    let (mut interpreter, class) = load(PASSED);
    interpreter.set_jit_enabled(false);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    assert_eq!(answer(&mut interpreter, &instance, "run"), PASSED_ANSWER);
    let hits = initializer_hits_of(&mut interpreter, &instance, "run");
    if !a_stress_mode_is_on() {
        assert_eq!(hits, 3 * 200);
    }
}

/// Classes whose levels run nothing, instantiated in a loop by a factory
/// and by an initializer's superclass initialization: each passes up to
/// `Object` and `Top`, the chain's top, and answers the instance.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn a_passed_chain_to_the_top_answers_the_instance() {
    let (mut interpreter, class) = load(PASSED);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..3 {
        assert_eq!(answer(&mut interpreter, &instance, "run"), PASSED_ANSWER);
    }
}

const PASSED: &str = indoc! {"
    class Passed = Object new () (
      class Empty = Object new () (
        public one = ( ^1 )
      )
      class Leaf withTag: t = Empty new (| public tag = t. |) ()

      public run = (
        | sum ::= 0. |
        1 to: 200 do: [:index | sum:: sum + Empty new one + (Leaf withTag: index) tag].
        ^sum
      )
    ) : ()
"};

/// What `PASSED`'s `run` answers.
const PASSED_ANSWER: i64 = 200 + 200 * 201 / 2;

mod support;
