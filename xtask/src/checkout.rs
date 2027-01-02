//! What xtask's tests read of the checkout.
//!
//! Git gives a checkout on Windows carriage returns where the repository has
//! line feeds, all but for the files `.gitattributes` keeps as they are, and a
//! test that looks for `\n` in such a text finds nothing there. So every test
//! reads the repository's texts here.

use std::path::Path;

/// The repository's text at `path`, with line feeds whatever the checkout has.
/// Panics on a file that cannot be read, for tests alone.
pub(crate) fn text(path: impl AsRef<Path>) -> String {
    let path = path.as_ref();
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
        .replace("\r\n", "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_has_line_feeds_whatever_the_checkout_has() {
        let directory = std::env::temp_dir().join(format!("xtask-checkout-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("a scratch directory");
        let file = directory.join("workflow.yml");
        let written = "jobs:\n  gate:\n    steps: []\n";
        for checked_out in [written.to_string(), written.replace('\n', "\r\n")] {
            std::fs::write(&file, checked_out).expect("a text");
            assert_eq!(text(&file), written);
        }
        std::fs::remove_dir_all(&directory).expect("the scratch directory goes");
    }

    /// No test reads a file otherwise, but for what it wrote itself and the two
    /// lists whose line feeds are what the test is about.
    #[test]
    fn every_test_reads_the_checkout_here() {
        const READ_OTHERWISE: [(&str, usize); 6] = [
            ("checkout.rs", 1),
            ("issues.rs", 1),
            ("lean_paths.rs", 3),
            ("mcp.rs", 2),
            ("runtime_paths.rs", 1),
            ("spec/invariants.rs", 1),
        ];
        let reading = "read_to_string(";
        let sources = crate::repository_root().join("xtask/src");
        let mut pending = vec![sources.clone()];
        let mut found = Vec::new();
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(&directory).expect("a directory") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                let source = text(&path);
                let Some((_, tests)) = source.split_once("mod tests {\n") else {
                    continue;
                };
                let name = path
                    .strip_prefix(&sources)
                    .expect("a source of xtask")
                    .to_string_lossy()
                    .replace('\\', "/");
                let expected = READ_OTHERWISE
                    .iter()
                    .find(|(file, _)| *file == name)
                    .map_or(0, |(_, count)| *count);
                let count = tests.matches(reading).count();
                if count != expected {
                    found.push(format!("{name}: {count}, not {expected}"));
                }
            }
        }
        assert!(
            found.is_empty(),
            "xtask's tests read the repository's texts through `checkout::text`:\n  {}",
            found.join("\n  ")
        );
    }
}
