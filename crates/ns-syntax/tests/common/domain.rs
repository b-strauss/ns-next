//! The modules the measuring run and the promises run over, and the
//! single damages of a module: the construct modules written for every
//! bracketing construct, every module of the repository's sources that
//! `parse` accepts within a bound, and the formal model's generated
//! programs.

use std::path::{Path, PathBuf};

use super::reference_repair::{Edit, EditKind, Inserted, applied, well_formed};

/// The longest module, in tokens, whose single damages the default
/// domain takes: the reference's search at cost 2 grows with the cube
/// of a module's length, so that the measuring run over every module of
/// the sources below up to 40 tokens takes minutes in a release build.
pub const TOKEN_BOUND: usize = 40;

/// Small modules of both dialects, each with the constructs named below: nested classes,
/// class sides, header slots, lazy slots, keyword and binary patterns,
/// blocks, closures, tuples, a block type, an interpolation, empty
/// instance sides before a class side and classes nested three deep.
pub const MODULES: [&str; 15] = [
    "class A = () ( m = ( ^1 ) n: x = ( ^x ) ) : ( k = ( ^3 ) )",
    "class A = () ( class B = () ( b = ( ^1 ) ) c = ( ^2 ) )",
    "class A = ( | x = 1. | ) ( m = ( ^[:y | y] ) )",
    "class A = () ( m = ( ^{1. 2} ) + y = ( ^(y + 1) ) )",
    "class A = () ( class C = () ( a = ( ^1 ) ) : ( b = ( ^2 ) ) z = ( ^5 ) )",
    "class A = () ( lazy l = 3. m = ( ^l ) )",
    "NewspeakNext class A {} { method m { return 1 } method n: x { return x } } : { method k { return 3 } }",
    "NewspeakNext class A {} { class B {} { method b { return 1 } } method c { return 2 } }",
    "NewspeakNext class A { | x = 1. | } { method m { return {:y | y} } }",
    "NewspeakNext class A {} { method m { return [1. 2] } method f: g <{:Integer | Integer}> { return g } }",
    "NewspeakNext class A {} { method m { return 'a\\(1)b' } }",
    "NewspeakNext class A {} { class C {} { method a { return 1 } } : { method b { return 2 } } method z { return 5 } }",
    "class A = () ( class C = () () : ( k = ( ^3 ) ) z = ( ^5 ) )",
    "NewspeakNext class A {} { class C {} {} : { method k { return 3 } } method z { return 5 } }",
    "class A = () ( class B = () ( class D = () ( d = ( ^1 ) ) x = ( ^2 ) ) y = ( ^3 ) )",
];

/// Modules written for the constructs a bracket closes or delimits, each
/// beside the others: nested classes and class sides at every depth,
/// slot sections and their types in headers and code bodies, block and
/// tuple types in heads, return types, where clauses, object literals
/// and interpolations holding groups.
pub const CONSTRUCTS: [&str; 24] = [
    "class A = () ( class B = ( | s = 1. | ) ( b = ( ^s ) ) : ( make = ( ^2 ) ) c = ( ^3 ) )",
    "class A = () ( m = ( ^1 ) ) : ( k = ( ^2 ) j = ( ^3 ) )",
    "class A = () ( f: g <[:Integer | Integer]> = ( ^g ) h ^<{Integer. Integer}> = ( ^{1. 2} ) )",
    "class A = ( | x ::= 1. y = 2. | ) ( m = ( | t | t:: x. ^t ) )",
    "class A = () ( m = ( | add <[:Integer | Integer]> = [:a | a]. | ^add ) )",
    "class A = () ( m = ( ^[ | t | t:: 1. {t. 2} ] ) )",
    "class A = () ( m = ( ^((1 + 2) max: (3 min: 4)) ) )",
    "class A = () ( class B = () ( class C = () () : ( c = ( ^1 ) ) ) : ( b = ( ^2 ) ) ) : ( a = ( ^3 ) )",
    "class A = () ( at: i <Integer> put: v <Object> = ( ^v ) ) : ( with: x <Integer> = ( ^x ) )",
    "class A = ( | x <[:Integer | Integer]> = [:a | a]. | ) ( m = ( ^x ) )",
    "class A = () ( m ^<Integer> where { E <: B:: arg 1 } = ( ^1 ) n = ( ^2 ) )",
    "NewspeakNext class A {} { class B { | s = 1. | } { method b { return s } } : { method make { return 2 } } method c { return 3 } }",
    "NewspeakNext class A {} { method m { return 1 } } : { method k { return 2 } method j { return 3 } }",
    "NewspeakNext class A {} { method f: g <{:Integer | Integer}> { return g } method h -> <[Integer. Integer]> { return [1. 2] } }",
    "NewspeakNext class A { | x ::= 1. y = 2. | } { method m { | t | t:: x. return t } }",
    "NewspeakNext class A {} { method m { | add <{:Integer | Integer}> = {:a | a}. | return add } }",
    "NewspeakNext class A {} { method m { return object { | x = 1. | } { method y { return x } } } }",
    "NewspeakNext class A {} { method m: x { return 'a\\(x + (1))b\\({:y | y} value: 2)c' } }",
    "NewspeakNext class A {} { method m { return { | t | t:: 1. [t. 2] } } }",
    "NewspeakNext class A {} { class B {} { class C {} {} : { method c { return 1 } } } : { method b { return 2 } } } : { method a { return 3 } }",
    "NewspeakNext class A {} { method at: i <Integer> put: v <Object> { return v } } : { method with: x <Integer> { return x } }",
    "NewspeakNext class A { | x <{:Integer | Integer}> = {:a | a}. | } { method m { return x } }",
    "NewspeakNext class A {} { method m -> <Integer> where { E satisfies B:: arg 1 } { return 1 } method n { return 2 } }",
    "NewspeakNext class A {} { method m { return object extends Object { } { method y { return 1 } } : { method z { return 2 } } } }",
];

/// The directories whose modules the default suite takes, relative to
/// the repository: the formal model's syntax fixtures, written to reach
/// every rule of the grammar in both dialects, and every module of the
/// repository's own sources.
pub const SOURCE_DIRECTORIES: [&str; 5] = [
    "formal-model/fixtures/syntax/modules",
    "goldens",
    "corpus",
    "benchmarks",
    "crates/ns-runtime/core-library",
];

/// Every `.ns` file under `directory`, walked with an explicit stack.
pub fn modules_under(directory: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "ns") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Whether `source` is a module the comparison takes: `parse` accepts
/// it, and it is no longer than `TOKEN_BOUND`.
pub fn within_domain(source: &str) -> bool {
    ns_syntax::lex(source).is_ok_and(|tokens| tokens.len() - 1 <= TOKEN_BOUND)
        && well_formed(source)
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The measuring run's and the promises' modules: the construct modules
/// and every module `parse` accepts, object-literal gaps aside, of at most
/// `TOKEN_BOUND` tokens under `SOURCE_DIRECTORIES`.
pub fn default_domain() -> Vec<String> {
    let mut modules: Vec<String> = MODULES
        .iter()
        .chain(CONSTRUCTS.iter())
        .map(|module| (*module).to_string())
        .collect();
    for module in &modules {
        assert!(well_formed(module), "{module} is well formed");
    }
    for directory in SOURCE_DIRECTORIES {
        for path in modules_under(&repository().join(directory)) {
            let source = std::fs::read_to_string(&path).expect("a module reads");
            if within_domain(&source) {
                modules.push(source);
            }
        }
    }
    modules
}

/// Every text one edit from `source`: each token deleted (a NewspeakNext
/// language id kept) and each token of Σ inserted at every gap, the end
/// included; spelled by `applied`.
pub fn single_damages(source: &str) -> Vec<(Edit, String)> {
    let tokens: Vec<ns_syntax::Token> = ns_syntax::lex(source)
        .expect("the module lexes")
        .into_iter()
        .filter(|token| token.kind != ns_syntax::TokenKind::EndOfInput)
        .collect();
    let mut damages = Vec::new();
    for gap in 0..=tokens.len() {
        let language_id = gap == 0 && tokens[0].span.text(source) == "NewspeakNext";
        let mut kinds: Vec<EditKind> = Inserted::ALL
            .iter()
            .copied()
            .map(EditKind::Insert)
            .collect();
        if gap < tokens.len() && !language_id {
            kinds.push(EditKind::Delete);
        }
        for kind in kinds {
            let edit = Edit { gap, kind };
            let text = applied(source, &tokens, &[edit]);
            damages.push((edit, text));
        }
    }
    damages
}

/// SplitMix64, the seeded generator a sample is drawn by.
pub fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut mixed = *state;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

/// The modules `parse` accepts within the bound under `directory`, a
/// seeded SplitMix64 sample of `sample` of them where given.
pub fn generated_domain(directory: &Path, sample: Option<usize>, seed: u64) -> Vec<String> {
    let mut modules: Vec<String> = modules_under(directory)
        .into_iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .filter(|source| within_domain(source))
        .collect();
    if let Some(sample) = sample {
        let mut state = seed;
        // A Fisher-Yates shuffle, so that a seed names one sample.
        for index in (1..modules.len()).rev() {
            let bound = u64::try_from(index + 1).expect("an index fits");
            let other = usize::try_from(split_mix(&mut state) % bound).expect("an index");
            modules.swap(index, other);
        }
        modules.truncate(sample);
    }
    modules
}
