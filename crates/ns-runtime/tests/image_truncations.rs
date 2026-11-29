//! Every truncation of an image is refused with an error, never a panic:
//! an image is untrusted input (`docs/design/image-format.md`,
//! "Verification"). Five images -- a snapshot holding a closure and a
//! `ByteArray`, its packaged application, a second packaged application,
//! a snapshot holding a weak array and an ephemeron, and one holding
//! reified mixins -- each cut at every length short of its own. Their
//! modules are named every way a module record can name one: a path in
//! the project and a `core:` path, an id with and without a namespace, a
//! version with and without a pre-release, and none.
//!
//! One trial per image and per part of its lengths (`libtest-mimic`, so
//! `harness = false`): as one test, the loads of every length ran alone at
//! the end of the suite while the other cores idled. Each trial builds the
//! one image it cuts.

#![expect(
    clippy::cast_possible_truncation,
    reason = "a test's values are small literals and lengths it built"
)]

use std::path::PathBuf;
use std::rc::Rc;

use indoc::indoc;
use libtest_mimic::{Arguments, Trial};
use ns_runtime::image;
use ns_runtime::modules::{ModuleId, ModuleIdentity, Version};
use ns_runtime::{
    ClassReference, HostResult, HostSignal, Interpreter, Mutator, Root, SourceOrigin, Value,
    ValueKind,
};

/// How many trials share one image's lengths.
const PARTS: usize = 8;

/// Builds one image.
type Build = fn() -> Vec<u8>;

/// The images, by name, each with the function that builds it.
const IMAGES: [(&str, Build); 5] = [
    ("snapshot", snapshot),
    ("packaged", packaged),
    ("packaged_application", packaged_application),
    ("weak", weak),
    ("reified_mixin", reified_mixin),
];

fn main() {
    let arguments = Arguments::from_args();
    let mut trials = Vec::new();
    for (image_name, build) in IMAGES {
        for part in 0..PARTS {
            trials.push(Trial::test(
                format!("every_truncation_is_refused::{image_name}::part_{part}_of_{PARTS}"),
                move || {
                    let bytes = build();
                    let length = bytes.len().div_ceil(PARTS);
                    let cuts = part * length..((part + 1) * length).min(bytes.len());
                    for cut in cuts {
                        // Never `{:?}` the `Ok` side: `LoadedImage` has no
                        // `Debug` impl at all (its `Interpreter` field has
                        // none either).
                        assert!(
                            image::load(&bytes[..cut]).is_err(),
                            "{image_name} cut at {cut} bytes loaded"
                        );
                    }
                    Ok(())
                },
            ));
        }
        trials.push(Trial::test(
            format!("the_untruncated_image_still_loads::{image_name}"),
            move || {
                if image::load(&build()).is_err() {
                    return Err(format!("{image_name} does not load").into());
                }
                Ok(())
            },
        ));
    }
    libtest_mimic::run(&arguments, trials).exit();
}

const SOURCE: &str = indoc! {"
    class X = Object new (
      | blk = [ 2 ]. |
    ) (
      public run = ( ^blk value )
    ) : ()
"};

/// A snapshot of an instance of `SOURCE`'s class, which holds a closure,
/// beside a `ByteArray`.
fn snapshot() -> Vec<u8> {
    let (mut interpreter, class) = load(SOURCE);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let identity = identity("libs/x-1/X.ns", "com.acme.X", Some("1.2.0-beta.1"));
    interpreter.enter(|mutator| {
        let class = class_reference(mutator, &class);
        let instance = mutator.fetch(&instance);
        let byte_array = mutator.new_byte_array(&byte_array_contents(13));
        let modules = [image::ModuleSource {
            class,
            identity: &identity,
            with_source: true,
        }];
        image::snapshot(mutator, &modules, &[instance, Value::object(byte_array)])
            .expect("snapshot")
    })
}

/// The same instance packaged as an application, its module named as the
/// one module of the binary's an image carries, the manifest.
fn packaged() -> Vec<u8> {
    let (mut interpreter, class) = load(&SOURCE.replace("class X", "class Manifest"));
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let identity = ModuleIdentity {
        path: Some("core:Manifest.ns".to_string()),
        id: ModuleId::parse("newspeak.core.Manifest", "Manifest")
            .unwrap_or_else(|error| panic!("{error}")),
        version: None,
    };
    interpreter.enter(|mutator| {
        let class = class_reference(mutator, &class);
        let instance = mutator.fetch(&instance);
        let modules = [image::ModuleSource {
            class,
            identity: &identity,
            with_source: true,
        }];
        image::package(mutator, &modules, instance).expect("package")
    })
}

fn packaged_application() -> Vec<u8> {
    let (mut interpreter, class) = load(indoc! {"
        class App = Object new (| public count ::= 41. |) (
            public main: platform args: arguments = ( count:: count + 1. ^count )
        ) : ()
    "});
    let application = expect_ok(interpreter.instantiate(&class, &[]), "App new");
    let identity = ModuleIdentity::undeclared("App.ns", "App");
    interpreter
        .enter(|mutator| {
            let modules = [image::ModuleSource {
                class: class_reference(mutator, &class),
                identity: &identity,
                with_source: false,
            }];
            image::package(mutator, &modules, mutator.fetch(&application))
        })
        .unwrap_or_else(|error| panic!("{error}"))
}

const WEAK_SOURCE: &str = indoc! {"
    class X = Object new (
      |
        held = Object new.
        weak
        ephemeron
      |
    ) (
      public fill: platform = (
        weak:: platform kernel WeakArray new: 3.
        weak at: 1 put: held.
        weak at: 3 put: 5.
        ephemeron:: platform kernel Ephemeron new.
        ephemeron
            key: held;
            value: 'a value'.
      )
    ) : ()
"};

/// A snapshot of an instance of `WEAK_SOURCE`'s class, which holds a weak
/// array and an ephemeron, so that both records are cut at every byte.
fn weak() -> Vec<u8> {
    let (mut interpreter, class) = load(WEAK_SOURCE);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let platform = interpreter.platform();
    expect_ok(
        interpreter.send(
            &instance,
            ns_runtime::Symbol::intern("fill:"),
            std::slice::from_ref(&platform),
        ),
        "fill:",
    );
    let identity = identity("../shared/X.ns", "X", Some("3.0.0"));
    interpreter.enter(|mutator| {
        let class = class_reference(mutator, &class);
        let instance = mutator.fetch(&instance);
        let modules = [image::ModuleSource {
            class,
            identity: &identity,
            with_source: true,
        }];
        image::snapshot(mutator, &modules, &[instance]).expect("snapshot")
    })
}

/// A module whose instance's `held` slot `reified_mixin` fills with
/// reified mixins: its own, its synthesized class side's and `List`'s.
const REIFIED_SOURCE: &str = indoc! {"
    class X = Object new (
      |
        public held
      |
    ) (
      public listClass: platform = (
        ^platform collections List
      )
    )
"};

/// A snapshot of an instance of `REIFIED_SOURCE`'s class holding reified
/// mixins of a row, of a synthesized class side and of a shipped class, so
/// that each kind of mixin record is cut at every byte.
fn reified_mixin() -> Vec<u8> {
    let (mut interpreter, class) = load(REIFIED_SOURCE);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let platform = interpreter.platform();
    let list = expect_ok(
        interpreter.send(
            &instance,
            ns_runtime::Symbol::intern("listClass:"),
            std::slice::from_ref(&platform),
        ),
        "listClass:",
    );
    let identity = ModuleIdentity::undeclared("X.ns", "X");
    interpreter.enter(|mutator| {
        let class = class_reference(mutator, &class);
        let list = class_reference(mutator, &list);
        let heap = mutator.heap();
        let mixin_of = |class| {
            heap.class_application(class)
                .expect("a class object")
                .mixin
                .clone()
        };
        let mixins = [
            mixin_of(class),
            mixin_of(heap.class_metaclass(class).expect("a metaclass")),
            mixin_of(list),
        ];
        let reified: Vec<Value> = mixins
            .iter()
            .map(|mixin| Value::object(mutator.reified_mixin(mixin)))
            .collect();
        let held = mutator.new_array(reified);
        let instance = mutator.fetch(&instance);
        let Some(holder) = instance.as_object() else {
            panic!("an instance is an object")
        };
        assert!(
            mutator
                .heap_mut()
                .instance_set_field(holder, 0, Value::object(held))
        );
        let modules = [image::ModuleSource {
            class,
            identity: &identity,
            with_source: true,
        }];
        image::snapshot(mutator, &modules, &[instance]).expect("snapshot")
    })
}

/// The identity of a module whose class is `X`, every one of this file's
/// but the application's.
fn identity(path: &str, id: &str, version: Option<&str>) -> ModuleIdentity {
    ModuleIdentity {
        path: Some(path.to_string()),
        id: ModuleId::parse(id, "X").unwrap_or_else(|error| panic!("{error}")),
        version: version.map(|text| Version::parse(text).unwrap_or_else(|error| panic!("{error}"))),
    }
}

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

/// `HostSignal` carries no `Debug` impl, so `Result::expect` is unusable on
/// a `HostResult` -- unwrap by hand.
fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// The class object `root` holds, fetched inside the entry that uses it.
fn class_reference<'gc>(mutator: &Mutator<'gc>, root: &Root) -> ClassReference<'gc> {
    match mutator.fetch(root).kind() {
        ValueKind::Object(class) => class,
        _ => panic!("expected a class object"),
    }
}

/// The bytes of a `ByteArray` of `size`: every value a byte takes, so that
/// a byte read from the wrong place shows.
fn byte_array_contents(size: usize) -> Vec<u8> {
    Vec::from_fn(size, |index| (index * 7 + 3) as u8)
}

mod support;
