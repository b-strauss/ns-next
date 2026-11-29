//! Every integration test binary of `ns-runtime` allocates through mimalloc,
//! as the shipped binaries do: a file that does not declare `mod support;`
//! silently runs on the system heap, which made the stress modes' debugger
//! tests several times slower.

use std::path::Path;

#[test]
fn every_integration_test_file_declares_the_allocator_module() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&directory).expect("the tests directory is readable") {
        let path = entry.expect("a directory entry").path();
        if path.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a test file is readable");
        if !text.lines().any(|line| line == "mod support;") {
            missing.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    missing.sort();
    assert!(
        missing.is_empty(),
        "these files do not declare `mod support;` and run on the system heap: {missing:?}"
    );
}

mod support;
