//! The version stands in several files, which have to agree.

use std::path::Path;

#[test]
fn every_file_has_the_same_version() {
    let version = env!("CARGO_PKG_VERSION");
    for (file, line) in [
        ("cli/Cargo.toml", format!("version = \"{version}\"")),
        ("capi/Cargo.toml", format!("version = \"{version}\"")),
        ("MODULE.bazel", format!("version = \"{version}\"")),
        ("BUILD.bazel", format!("\"CARGO_PKG_VERSION\": \"{version}\"")),
        ("bindings/python/pyproject.toml", format!("version = \"{version}\"")),
        ("bindings/node/package.json", format!("\"version\": \"{version}\"")),
        ("CHANGELOG.md", format!("## [{version}]")),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(text.contains(&line), "{file} has no {line}");
    }
}
