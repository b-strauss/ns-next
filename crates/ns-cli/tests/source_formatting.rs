//! The repository's own Newspeak sources are commented with `///`, the one
//! rule of their form `ns-next-analyzer fmt` does not enforce (the formatter
//! keeps every comment as written; `formatting_gate.rs` in `ns-analyzer`
//! holds the layout). `corpus/` is excluded because it is upstream's verbatim
//! copy (`corpus/PROVENANCE.md`).

use std::path::{Path, PathBuf};
use std::process::Command;

/// The one source that keeps a `(* … *)`: the golden that pins both forms.
const BLOCK_COMMENT_GOLDEN: &str = "goldens/language/syntax/line_comment.ns";

/// The texts the formal model's gate generates for the plugin's lexer
/// comparison (`docs/design/formal-model.md`, "The differential run").
const GENERATED_LEXER_INPUTS: &str = "editors/jetbrains/src/test/resources/generated-lexer-inputs/";

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every tracked `.ns` file outside `corpus/`, the formal model's
/// fixtures and the plugin's generated lexer inputs, relative to `root`:
/// the fixtures and the generated texts are texts for the lexers'
/// comparison, block comments and refused text among them, not sources
/// in the house style.
fn tracked_sources_outside_the_corpus(root: &Path) -> Vec<String> {
    let output = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "*.ns"])
        .output()
        .expect("git ls-files runs");
    assert!(output.status.success(), "git ls-files failed");
    let listing = String::from_utf8(output.stdout).expect("file names are UTF-8");
    listing
        .lines()
        .filter(|name| {
            !name.starts_with("corpus/")
                && !name.starts_with("formal-model/fixtures/")
                && !name.starts_with(GENERATED_LEXER_INPUTS)
        })
        .map(str::to_string)
        .collect()
}

/// The house style is the `///` line comment, whose text an editor reads;
/// `(* … *)` stays valid Newspeak and is pinned by one golden. A metadata
/// comment (§4.3), such as a module's `(* :module: … *)`, is no offence:
/// metadata has no other form. The check lexes rather than searches, so a
/// `(*` in a string is no offence.
#[test]
fn newspeak_sources_outside_the_corpus_comment_with_line_comments() {
    let root = repository_root();
    let mut offences = Vec::new();
    for name in tracked_sources_outside_the_corpus(&root) {
        if name == BLOCK_COMMENT_GOLDEN {
            continue;
        }
        let text = std::fs::read_to_string(root.join(&name)).expect("a tracked file reads");
        for comment in ns_syntax::lexer::Lexer::new(&text)
            .run_keeping_comments()
            .comments
        {
            if comment.kind == ns_syntax::CommentKind::Block
                && ns_syntax::Metadata::read(comment.span, &text).is_none()
            {
                let line = text[..comment.span.start as usize].matches('\n').count() + 1;
                offences.push(format!("{name}:{line}"));
            }
        }
    }
    assert!(
        offences.is_empty(),
        "(* … *) comments in Newspeak sources (write /// lines):\n{}",
        offences.join("\n")
    );
}
