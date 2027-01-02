//! The shipped core-library modules' compiled mixins, as bytes the binary
//! embeds (`docs/design/core-library.md`, "The embedded shipped code").
//! A codec of its own rather than the image's: the image decoder reads
//! untrusted input and refuses a mirror send (the VM mirror's lock (6):
//! `SendMirror` has no wire tag), while these bytes are the binary's own
//! and carry the kernel's mirror sends. The two share nothing.
//!
//! **The format.** `MAGIC`, `FORMAT_VERSION` (`u16`), the fingerprint
//! (`u64`), the module count (`u32`), then per module its name (`str`), its
//! section's byte length (`u32`) and the section, `Kernel` first and then
//! the `SHIPPED_MODULES` in order. A section is the symbol count (`u32`)
//! and each symbol (`str`), in order of first use, then the root mixin with
//! every nested one. A symbol in a mixin or a body is its `u32` index in its
//! section's table, and a block's body stands where the first `MakeClosure`
//! of it does, every other one naming it by its number among the section's
//! blocks. An own initializer part that is the full initializer's body, as a
//! class side's is, is a `1` byte and no body, any other a `0` byte and the
//! `Option` of its body. Numbers are little-endian and fixed-width, a `str` its
//! `u32` byte length and its UTF-8, an `Option` a `0`/`1` byte and the
//! value. Its length lets a section be skipped and decoded on its own.
//!
//! **No verification.** Bytes that do not decode are a defect of the
//! binary, as a shipped module that does not parse is, and panic; the
//! decoder has no error type.

use std::rc::Rc;

use crate::compiler::{Lowering, primitive_method};
use crate::interpreter::Interpreter;
use crate::interpreter::core_library::{KERNEL_MODULE, SHIPPED_MODULES};
use crate::mixin::Mixin;

mod bytes;
mod decode;
mod encode;
#[doc(hidden)]
pub mod fingerprint;

pub(crate) use encode::encode;

use bytes::ByteReader;

pub(crate) const MAGIC: [u8; 4] = *b"NSSC";
pub(crate) const FORMAT_VERSION: u16 = 12;

// `SHIPPED_CODE_FINGERPRINT` is the fingerprint of the sources and the
// compiler the artifact was generated from, which the boot compares against
// the binary's own; `CORE_LIBRARY_FINGERPRINT` covers the shipped modules'
// sources alone.
include!(concat!(env!("OUT_DIR"), "/fingerprints.rs"));

/// The artifact `cargo xtask shipped-code` wrote, embedded when the crate
/// was built; empty when the tree had none.
pub(crate) fn embedded() -> &'static [u8] {
    include_bytes!(concat!(env!("OUT_DIR"), "/shipped-code.bin"))
}

/// Where a boot takes the shipped modules' compiled mixins from: the
/// artifact the binary embeds, or their source, compiled and checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShippedCodePath {
    Embedded,
    Source,
}

/// Whether `bytes` is an artifact this binary may decode: one written for
/// exactly the sources it was built from.
pub(crate) fn usable(bytes: &[u8]) -> bool {
    written_for(bytes, SHIPPED_CODE_FINGERPRINT)
}

/// Whether `bytes` is an artifact written for the sources whose code
/// fingerprint (`fingerprint::Fingerprints::code`) is `fingerprint`: the
/// boot's judgement, and the gates', which compute the fingerprint of the
/// sources as they are before building anything and leave an artifact this
/// answers `true` for alone.
#[doc(hidden)]
pub fn written_for(bytes: &[u8], fingerprint: u64) -> bool {
    // The magic, the format version and the fingerprint.
    let header_length = MAGIC.len() + size_of::<u16>() + size_of::<u64>();
    if bytes.len() < header_length {
        return false;
    }
    let mut reader = ByteReader::new(bytes);
    reader.raw(MAGIC.len()) == MAGIC
        && reader.u16() == FORMAT_VERSION
        && reader.u64() == fingerprint
}

/// Where a boot takes the shipped modules' mixins from. Only the optimized
/// lowering's code is embedded, and primitive methods are decided when a
/// body is compiled, so the reference lowering and a boot without them
/// compile from source -- the reference lowering stays an oracle that
/// compiles everything afresh. A missing or stale artifact falls back
/// silently: a warning would change every golden's `stderr`, and the gates
/// regenerate the artifact before they test.
pub(crate) fn path_for(
    lowering: Lowering,
    primitive_methods_disabled: bool,
    bytes: &[u8],
) -> ShippedCodePath {
    if lowering == Lowering::Optimized && !primitive_methods_disabled && usable(bytes) {
        ShippedCodePath::Embedded
    } else {
        ShippedCodePath::Source
    }
}

/// Whether `NS_NEXT_COMPILE_SHIPPED` asks every boot to compile the
/// shipped source as a missing or stale artifact makes it: set, and
/// neither empty nor `0`. Debug builds only, read once per process. The
/// boot path is invisible to a run (`docs/design/core-library.md`, "The
/// embedded shipped code"), and this is how a test or a stress run checks
/// that with a current artifact embedded.
pub(crate) fn compiling_requested() -> bool {
    static REQUESTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(debug_assertions)
        && *REQUESTED.get_or_init(|| {
            std::env::var_os("NS_NEXT_COMPILE_SHIPPED")
                .is_some_and(|value| !value.is_empty() && value != "0")
        })
}

/// The shipped modules' names, in the artifact's order: `Kernel`, then
/// every `SHIPPED_MODULES` name.
pub(crate) fn module_names() -> impl Iterator<Item = &'static str> {
    std::iter::once(KERNEL_MODULE).chain(SHIPPED_MODULES.iter().map(|shipped| shipped.name))
}

/// The artifact: every shipped module compiled through the source path,
/// checks included, with the optimized lowering, then encoded. For
/// `cargo xtask shipped-code`. It needs the root mixins, not the world they
/// build, so it compiles each module and instantiates none.
///
/// Refuses, answering why, under `NS_NEXT_NO_PRIMITIVE_METHODS=1`: the
/// fingerprint covers the sources, not the process's environment, so an
/// artifact compiled without primitive methods would carry the binary's
/// fingerprint and every later optimized boot would decode a kernel without
/// them, silently.
#[doc(hidden)]
pub fn generate() -> Result<Vec<u8>, &'static str> {
    refuse_without_primitive_methods(primitive_method::disabled())?;
    Ok(encode(&compiled_modules(), SHIPPED_CODE_FINGERPRINT))
}

/// Every shipped module's root mixin, compiled from its source.
fn compiled_modules() -> Vec<(&'static str, Rc<Mixin>)> {
    let mut interpreter = Interpreter::bootstrap_on(Lowering::Optimized, ShippedCodePath::Source);
    interpreter.enter(|mutator| {
        module_names()
            .map(|name| (name, mutator.shipped_root_mixin_from_source(name)))
            .collect()
    })
}

/// Why `generate` would refuse in this process, if it would: so that the
/// gates, which leave a current artifact alone without generating it, still
/// refuse where `generate` does.
#[doc(hidden)]
pub fn generation_refusal() -> Option<&'static str> {
    refuse_without_primitive_methods(primitive_method::disabled()).err()
}

/// `generate`'s refusal, given whether primitive methods are disabled; a
/// function of its own because the process reads the variable once, so no
/// test of the suite could reach the refusal through `generate`.
fn refuse_without_primitive_methods(primitive_methods_disabled: bool) -> Result<(), &'static str> {
    if primitive_methods_disabled {
        Err(GENERATING_WITHOUT_PRIMITIVE_METHODS)
    } else {
        Ok(())
    }
}

/// Why `generate` refuses under `NS_NEXT_NO_PRIMITIVE_METHODS=1`.
const GENERATING_WITHOUT_PRIMITIVE_METHODS: &str = "NS_NEXT_NO_PRIMITIVE_METHODS=1 is set: the shipped code is compiled with primitive \
     methods, so it is not generated under it; unset the variable and run again";

/// The root mixin of the module `name` in the artifact `bytes`, every
/// mixin of it sharing `module_text`, the module's text, the root carrying
/// `module_identity` (`Mixin::module_identity`), which the artifact does
/// not hold: the boot knows it from the module's name.
pub(crate) fn decode_module(
    bytes: &[u8],
    name: &str,
    module_text: Rc<str>,
    module_identity: Option<Rc<crate::modules::ModuleIdentity>>,
) -> Rc<Mixin> {
    let mut reader = ByteReader::new(bytes);
    assert!(
        reader.raw(MAGIC.len()) == MAGIC,
        "internal: the embedded shipped code has no magic"
    );
    let version = reader.u16();
    assert!(
        version == FORMAT_VERSION,
        "internal: the embedded shipped code is format {version}, not {FORMAT_VERSION}"
    );
    // The fingerprint, which the boot compares before it decodes a module.
    reader.u64();
    for _ in 0..reader.length() {
        let module = reader.str();
        let length = reader.length();
        let section = reader.raw(length);
        if module == name {
            return decode::decode_section(section, module_text, module_identity);
        }
    }
    panic!("internal: the embedded shipped code holds no module {name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytecode::{CompiledCode, Instruction};

    fn decoded_modules(bytes: &[u8]) -> Vec<(&'static str, Rc<Mixin>)> {
        module_names()
            .map(|name| {
                let module_text = crate::interpreter::core_library::shipped_module_text(name);
                (name, decode_module(bytes, name, module_text, None))
            })
            .collect()
    }

    fn header(fingerprint: u64) -> Vec<u8> {
        let mut writer = bytes::ByteWriter::new();
        writer.raw(&MAGIC);
        writer.u16(FORMAT_VERSION);
        writer.u64(fingerprint);
        writer.u32(0);
        writer.into_bytes()
    }

    #[test]
    fn an_empty_artifact_is_not_used() {
        assert_eq!(
            path_for(Lowering::Optimized, false, &[]),
            ShippedCodePath::Source
        );
    }

    #[test]
    fn an_artifact_with_another_fingerprint_is_not_used() {
        let stale = header(SHIPPED_CODE_FINGERPRINT ^ 1);
        assert_eq!(
            path_for(Lowering::Optimized, false, &stale),
            ShippedCodePath::Source
        );
    }

    #[test]
    fn only_the_optimized_lowering_with_primitive_methods_uses_the_artifact() {
        let current = header(SHIPPED_CODE_FINGERPRINT);
        assert_eq!(
            path_for(Lowering::Optimized, false, &current),
            ShippedCodePath::Embedded
        );
        assert_eq!(
            path_for(Lowering::Reference, false, &current),
            ShippedCodePath::Source
        );
        assert_eq!(
            path_for(Lowering::Optimized, true, &current),
            ShippedCodePath::Source
        );
    }

    /// The artifact `generate` writes; a test that needs one cannot run
    /// under `NS_NEXT_NO_PRIMITIVE_METHODS=1`, and says so.
    fn generated() -> Vec<u8> {
        generate().unwrap_or_else(|refusal| panic!("{refusal}"))
    }

    // spec: vm.compiler.embedded-code-current
    #[test]
    fn the_optimized_boot_decodes_the_embedded_code() {
        assert!(
            !primitive_method::disabled(),
            "NS_NEXT_NO_PRIMITIVE_METHODS=1 is set: an optimized boot compiles the shipped code \
             from source under it"
        );
        assert!(
            usable(embedded()),
            "the embedded shipped code is missing or stale: run `cargo xtask shipped-code`"
        );
        let mut interpreter = Interpreter::bootstrap();
        let path = interpreter.enter(|mutator| mutator.shipped_code_path);
        // `NS_NEXT_COMPILE_SHIPPED` makes every boot compile the source,
        // as a stale artifact does.
        let expected = if compiling_requested() {
            ShippedCodePath::Source
        } else {
            ShippedCodePath::Embedded
        };
        assert_eq!(path, expected);
    }

    /// Counts the factories of `mixin`, every mixin nested in it and every
    /// class side among them, asserting that each carries the body its
    /// arity synthesizes and that no method table entry is one of the
    /// mixin's level initializers.
    fn count_synthesized_factories(mixin: &Mixin) -> usize {
        let initializers: Vec<&Rc<CompiledCode>> = mixin
            .initializer_code
            .iter()
            .chain(&mixin.own_initializer_code)
            .chain(&mixin.standalone_initializer_code)
            .collect();
        let mut factories = 0;
        for entry in mixin.methods.values() {
            let code = match entry {
                crate::mixin::MethodEntry::Factory(factory) => {
                    let arity = u16::try_from(factory.argument_count).unwrap_or(u16::MAX);
                    assert!(
                        crate::bytecode::compiles_alike(
                            &factory.code,
                            &crate::compiler::factory_body(arity)
                        ),
                        "{}'s factory carries another body than its arity's",
                        mixin.reflected_name()
                    );
                    factories += 1;
                    &factory.code
                }
                crate::mixin::MethodEntry::Compiled(method) => &method.code,
                _ => continue,
            };
            assert!(
                code.kind != crate::bytecode::CodeKind::Initializer
                    && !initializers
                        .iter()
                        .any(|initializer| Rc::ptr_eq(initializer, code)),
                "{}'s method table holds an initializer",
                mixin.reflected_name()
            );
        }
        factories
            + mixin
                .declared_nested()
                .iter()
                .chain(&mixin.class_side)
                .map(|nested| count_synthesized_factories(nested))
                .sum::<usize>()
    }

    /// Every factory the embedded shipped code decodes to carries the body
    /// `compiler::factory_body` synthesizes for its arity, whose bytes
    /// carry the arity alone, and every level initializer stays outside
    /// the method tables. The artifact must be current and the optimized
    /// boot must decode it, so that a stale one fails here rather than
    /// leaving every boot to compile the source.
    // spec: vm.compiler.factory-body-synthesized
    #[test]
    fn every_factory_the_embedded_code_decodes_carries_the_synthesized_body() {
        assert!(
            usable(embedded()),
            "the embedded shipped code is missing or stale: run `cargo xtask shipped-code`"
        );
        let mut interpreter = Interpreter::bootstrap();
        let path = interpreter.enter(|mutator| mutator.shipped_code_path);
        // Under `NS_NEXT_COMPILE_SHIPPED` every boot compiles the source,
        // which `the_optimized_boot_decodes_the_embedded_code` checks.
        if !compiling_requested() {
            assert_eq!(path, ShippedCodePath::Embedded);
        }
        let factories: usize = decoded_modules(embedded())
            .iter()
            .map(|(_, root)| count_synthesized_factories(root))
            .sum();
        assert!(
            factories > 0,
            "the shipped modules declare factories, `StringBuilder new:` among them"
        );
    }

    // spec: vm.compiler.embedded-code-current
    #[test]
    fn the_reference_boot_compiles_from_source() {
        let mut interpreter = Interpreter::bootstrap_with(Lowering::Reference);
        let path = interpreter.enter(|mutator| mutator.shipped_code_path);
        assert_eq!(path, ShippedCodePath::Source);
    }

    // spec: vm.compiler.reach-derived-never-read
    #[test]
    fn the_embedded_shipped_code_round_trips() {
        let bytes = embedded();
        assert!(usable(bytes), "run `cargo xtask shipped-code`");
        let decoded = decoded_modules(bytes);
        assert_eq!(encode(&decoded, SHIPPED_CODE_FINGERPRINT), bytes);
    }

    /// Asserts, for `code` and every block it creates, each once, that the
    /// flag the builder derived off the encoding is what
    /// `addresses_own_slots_of` answers over the decoded view; returns how
    /// many bodies were true.
    fn count_addressing_own_slots(code: &Rc<CompiledCode>) -> usize {
        let mut seen = std::collections::HashSet::new();
        let mut pending = vec![Rc::clone(code)];
        let mut count = 0;
        while let Some(code) = pending.pop() {
            if !seen.insert(Rc::as_ptr(&code).addr()) {
                continue;
            }
            let instructions = code.instructions();
            assert_eq!(
                code.addresses_own_slots,
                crate::bytecode::addresses_own_slots_of(&instructions)
            );
            count += usize::from(code.addresses_own_slots);
            pending.extend(
                code.body()
                    .created_blocks()
                    .map(|block| Rc::clone(block.code)),
            );
        }
        count
    }

    fn count_in_mixin(mixin: &Mixin) -> usize {
        let own = mixin
            .initializer_code
            .iter()
            .chain(&mixin.own_initializer_code)
            .chain(&mixin.standalone_initializer_code)
            .chain(&mixin.clause_codes)
            .map(count_addressing_own_slots)
            .chain(
                mixin
                    .compiled_methods()
                    .map(|method| count_addressing_own_slots(&method.code)),
            )
            .sum::<usize>();
        own + mixin
            .declared_nested()
            .iter()
            .chain(&mixin.class_side)
            .map(|nested| count_in_mixin(nested))
            .sum::<usize>()
    }

    /// The flag is exact for every body of the shipped world as the
    /// embedded artifact decodes it.
    #[test]
    fn the_flag_is_exact_for_every_body_of_the_shipped_modules() {
        let mut total = 0;
        for (_, root) in decoded_modules(&generated()) {
            total += count_in_mixin(&root);
        }
        assert!(total > 0, "no shipped body addresses its own slots");
    }

    /// The gates judge the artifact by fingerprints they compute
    /// themselves: they must be the ones this binary was built with, or a
    /// current artifact would be rewritten at every call, or worse, a stale
    /// one left alone. Generates nothing, so it runs under
    /// `NS_NEXT_NO_PRIMITIVE_METHODS=1` too.
    #[test]
    fn the_fingerprints_the_gates_compute_are_the_binarys() {
        let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fingerprints = fingerprint::compute(&workspace).expect("the sources are readable");
        assert_eq!(fingerprints.code, SHIPPED_CODE_FINGERPRINT);
        assert_eq!(fingerprints.library, CORE_LIBRARY_FINGERPRINT);
        assert!(written_for(&header(fingerprints.code), fingerprints.code));
        assert!(!written_for(
            &header(fingerprints.code),
            fingerprints.code ^ 1
        ));
    }

    /// The gates leave an artifact alone when its header carries the
    /// fingerprint, which covers the sources but not every input of the
    /// generator -- `ns-memory`, `ns-assembler`, the profiles, the compiler
    /// flags, the toolchain. An embedded artifact the binary would decode
    /// must be, byte for byte, what generating it now writes, so that a
    /// change through one of those shows here rather than nowhere.
    // spec: vm.compiler.embedded-code-current
    #[test]
    fn a_usable_embedded_artifact_is_what_generating_it_writes() {
        if primitive_method::disabled() {
            eprintln!(
                "skipped: NS_NEXT_NO_PRIMITIVE_METHODS=1 is set, under which the shipped code \
                 is not generated"
            );
            return;
        }
        if !usable(embedded()) {
            eprintln!(
                "skipped: the embedded shipped code is missing or stale, which \
                 `the_optimized_boot_decodes_the_embedded_code` reports"
            );
            return;
        }
        assert!(
            embedded() == generated().as_slice(),
            "the embedded shipped code carries this binary's fingerprint but differs from \
             what generating it writes: an input outside the fingerprint changed it"
        );
    }

    // spec: vm.compiler.embedded-code-current
    #[test]
    fn the_two_fingerprints_differ() {
        // The code's covers the Rust sources too; equal, it would cover the
        // core library alone and a compiler change would leave a stale
        // artifact in use.
        assert_ne!(SHIPPED_CODE_FINGERPRINT, CORE_LIBRARY_FINGERPRINT);
    }

    #[test]
    fn generated_shipped_code_round_trips() {
        let generated = generated();
        let decoded = decoded_modules(&generated);
        assert_eq!(encode(&decoded, SHIPPED_CODE_FINGERPRINT), generated);
    }

    /// A block several bodies of a method make is one body of the decoded
    /// module, as it is of the compiled one.
    // spec: vm.compiler.fallback-closure-by-reference
    #[test]
    fn the_shipped_code_keeps_a_shared_body_shared() {
        fn count(mixin: &Rc<Mixin>, made: &mut usize, bodies: &mut usize) {
            for method in mixin.compiled_methods() {
                let mut seen = std::collections::HashSet::new();
                let mut pending = vec![Rc::clone(&method.code)];
                while let Some(code) = pending.pop() {
                    if !seen.insert(Rc::as_ptr(&code).addr()) {
                        continue;
                    }
                    for block in code.body().created_blocks() {
                        *made += 1;
                        pending.push(Rc::clone(block.code));
                    }
                }
                *bodies += seen.len() - 1;
            }
            for nested in mixin.declared_nested().iter() {
                count(nested, made, bodies);
            }
        }
        let (mut made, mut bodies) = (0, 0);
        for (_, module) in &decoded_modules(&generated()) {
            count(module, &mut made, &mut bodies);
        }
        assert!(
            made > bodies,
            "{made} closures made of {bodies} block bodies"
        );
    }

    /// A mixin's full initializer and its own part are one body of the decoded
    /// module exactly where they are one of the compiled module, as every class
    /// side's are; no other two of its initializer bodies ever are.
    // spec: vm.compiler.boot-path-invisible
    #[test]
    fn the_shipped_code_keeps_one_initializer_body_one() {
        /// For `mixin`, its class side and every mixin nested in it, its
        /// name, whether it is a class side, and which two of its three
        /// initializer bodies are one.
        fn sharing(mixin: &Mixin, found: &mut Vec<(String, bool, [bool; 3])>) {
            let same = |first: &Option<Rc<CompiledCode>>, second: &Option<Rc<CompiledCode>>| {
                first
                    .as_ref()
                    .zip(second.as_ref())
                    .is_some_and(|(first, second)| Rc::ptr_eq(first, second))
            };
            let (full, own) = (&mixin.initializer_code, &mixin.own_initializer_code);
            let standalone = &mixin.standalone_initializer_code;
            found.push((
                mixin.name.to_string(),
                mixin.is_class_side(),
                [
                    same(full, own),
                    same(full, standalone),
                    same(own, standalone),
                ],
            ));
            if let Some(class_side) = &mixin.class_side {
                sharing(class_side, found);
            }
            for nested in mixin.declared_nested().iter() {
                sharing(nested, found);
            }
        }
        let of_modules = |modules: &[(&'static str, Rc<Mixin>)]| {
            let mut found = Vec::new();
            for (_, module) in modules {
                sharing(module, &mut found);
            }
            found
        };
        let compiled = of_modules(&compiled_modules());
        assert_eq!(of_modules(&decoded_modules(&generated())), compiled);
        for (name, class_side, shared) in &compiled {
            assert_eq!(*shared, [*class_side, false, false], "{name}");
        }
        assert!(compiled.iter().any(|(_, class_side, _)| *class_side));
    }

    #[test]
    fn generating_without_primitive_methods_is_refused() {
        assert_eq!(
            refuse_without_primitive_methods(true),
            Err(GENERATING_WITHOUT_PRIMITIVE_METHODS)
        );
        assert_eq!(refuse_without_primitive_methods(false), Ok(()));
    }

    /// Asserts that the kernel's `Object` in the artifact `bytes` keeps its
    /// mirror sends and its primitive methods' fast paths, and that the
    /// kernel root is marked shipped and carries no declaration.
    fn assert_keeps_the_mirror_sends_and_fast_paths(bytes: &[u8]) {
        let kernel = decode_module(
            bytes,
            "Kernel",
            crate::interpreter::core_library::shipped_module_text("Kernel"),
            None,
        );
        let object = kernel
            .declared_nested()
            .iter()
            .find(|nested| nested.name.as_str() == "Object")
            .cloned()
            .expect("Kernel.ns declares Object");
        let mut mirror_sends = 0;
        let mut fast_paths = 0;
        for method in object.compiled_methods() {
            fast_paths += usize::from(method.recognized_fast_path().is_some());
            mirror_sends += method
                .code
                .instructions()
                .iter()
                .filter(|instruction| matches!(instruction, Instruction::SendMirror { .. }))
                .count();
        }
        assert!(mirror_sends > 0, "the kernel's Object has no mirror send");
        assert!(
            fast_paths > 0,
            "the kernel's Object has no primitive method: was the artifact generated under \
             NS_NEXT_NO_PRIMITIVE_METHODS=1?"
        );
        assert!(kernel.shipped && kernel.declaration.is_none());
    }

    #[test]
    fn decoded_shipped_code_keeps_the_mirror_sends_and_fast_paths() {
        assert_keeps_the_mirror_sends_and_fast_paths(&generated());
    }

    // spec: vm.compiler.embedded-code-current
    // spec: vm.mirror.shipped-source-only-fast-paths
    #[test]
    fn the_embedded_shipped_code_keeps_the_mirror_sends_and_fast_paths() {
        let bytes = embedded();
        assert!(usable(bytes), "run `cargo xtask shipped-code`");
        assert_keeps_the_mirror_sends_and_fast_paths(bytes);
    }

    #[test]
    fn generated_shipped_code_is_reproducible() {
        assert_eq!(generated(), generated());
    }
}
