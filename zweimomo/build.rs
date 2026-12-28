//! Extracts the root README's compile-checked Rust examples into `OUT_DIR`,
//! where `tests/readme_examples.rs` includes and type-checks them.
//!
//! A README block opts in with a marker line directly above its fence:
//!
//! ```text
//! <!-- compile-checked: NAME -->
//! ```rust
//! ```
//!
//! and is written to `OUT_DIR/readme_NAME.rs`. One transformation is applied:
//! `#[test]` is removed and the function it marked is made `pub`, so the test
//! harness can name it — which type-checks the body — without ever running
//! it. (The examples open suites that do not exist here.) Left as `#[test]`,
//! the functions would run; removed without `pub`, they would be dead code.
//!
//! A build script panics to report failure; these messages name the README
//! line to fix.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const MARKER_PREFIX: &str = "<!-- compile-checked: ";
const MARKER_SUFFIX: &str = " -->";

fn main() {
    let readme_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../README.md");
    println!("cargo:rerun-if-changed={}", readme_path.display());
    println!("cargo:rerun-if-changed=build.rs");

    let readme = std::fs::read_to_string(&readme_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", readme_path.display()));
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));

    let mut names = String::new();
    let mut lines = readme.lines().enumerate();
    while let Some((index, line)) = lines.next() {
        let Some(name) = line
            .trim()
            .strip_prefix(MARKER_PREFIX)
            .and_then(|rest| rest.strip_suffix(MARKER_SUFFIX))
        else {
            continue;
        };
        let marker_line = index + 1;
        assert!(
            !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "README.md:{marker_line}: example name {name:?} must be lowercase_snake_case"
        );
        assert!(
            matches!(lines.next(), Some((_, fence)) if fence.trim() == "```rust"),
            "README.md:{marker_line}: a compile-checked marker must sit directly above a ```rust fence"
        );

        let mut code = String::new();
        let mut make_next_fn_public = false;
        let mut closed = false;
        for (_, body_line) in lines.by_ref() {
            if body_line.trim() == "```" {
                closed = true;
                break;
            }
            if body_line.trim() == "#[test]" {
                make_next_fn_public = true;
                continue;
            }
            if make_next_fn_public {
                let indent_len = body_line.len() - body_line.trim_start().len();
                let (indent, rest) = body_line.split_at(indent_len);
                assert!(
                    rest.starts_with("fn "),
                    "README.md:{marker_line}: `#[test]` in example {name:?} must be followed by `fn`"
                );
                writeln!(code, "{indent}pub {rest}").expect("writing to a String");
                make_next_fn_public = false;
                continue;
            }
            code.push_str(body_line);
            code.push('\n');
        }
        assert!(
            closed,
            "README.md:{marker_line}: example {name:?} has no closing fence"
        );

        let path = out_dir.join(format!("readme_{name}.rs"));
        std::fs::write(&path, code)
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
        names.push_str(name);
        names.push('\n');
    }

    let list = out_dir.join("readme_examples.list");
    std::fs::write(&list, names).unwrap_or_else(|e| panic!("cannot write {}: {e}", list.display()));
}
