//! `zweimomo-eval` driven the way a reviewer drives it: through
//! `einmo generate --command`, against the committed baselines.
//!
//! The unit tests in `src/eval_cli.rs` cover the command's own behavior; these
//! cover the claim that matters to someone working by hand — that the command
//! path reproduces what the Rust [`einmo::Evaluator`] impls signed.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use einmo::{
    EinmoFile, FailurePolicy, Problem, TestConfig, ValidationLevel, check_suite_integrity, cli_main,
};

/// A scratch copy of a committed suite, so nothing signed is touched.
fn scratch_copy(suite: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("suite");
    copy_dir_recursive(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("suites")
            .join(suite),
        &dir,
    );
    (tmp, dir)
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let target = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir_recursive(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// `einmo generate <dir> --command 'zweimomo-eval <language>'`, then the names
/// of the cases whose `generated/` differs from the committed `output/`.
fn generate_and_list_divergent_cases(dir: &Path, language: &str) -> Vec<String> {
    let command = format!("'{}' {language}", env!("CARGO_BIN_EXE_zweimomo-eval"));
    let args: Vec<OsString> = vec![
        "einmo".into(),
        "generate".into(),
        dir.into(),
        "--command".into(),
        command.into(),
    ];
    // The exit code only says generation ran; the gate below is the judge.
    let _ = cli_main(args);

    let config = TestConfig::new(dir, ValidationLevel::Output);
    let report = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();
    let mut divergent: Vec<String> = report
        .problems
        .iter()
        .map(|problem| match problem {
            // A dependent case's DIFF is computed from its OUTPUT, so it
            // diverges exactly when the OUTPUT does.
            Problem::SectionDifference { path, section, .. }
                if section == "OUTPUT" || section == "DIFF" =>
            {
                path.to_string_lossy().into_owned()
            }
            other => panic!("only OUTPUT/DIFF divergence is expected here, got {other:?}"),
        })
        .collect();
    divergent.sort();
    divergent.dedup();
    divergent
}

#[test]
fn the_command_path_reproduces_every_committed_javascript_baseline() {
    let (_tmp, dir) = scratch_copy("javascript/day.1");
    assert_eq!(
        generate_and_list_divergent_cases(&dir, "javascript"),
        Vec::<String>::new()
    );
}

/// The Python suite reproduces too, **except** its two error cases — and the
/// difference is einmo's, not the evaluator's. A failing `--command` is
/// recorded as `evaluator exited <code>: <stderr>`, where the Rust
/// `Evaluator` path records the evaluator's message alone. Pinned here so the
/// gap is a documented fact rather than a surprise during a manual run; if
/// einmo ever closes it, this test is the one that should change.
///
/// The dependent case diverges in its DIFF section too, since `einmo
/// generate` now writes one (as the output gate's regeneration always did)
/// and the DIFF quotes the same prefixed message.
#[test]
fn the_command_path_reproduces_python_baselines_except_the_exit_code_prefix_on_errors() {
    let (_tmp, dir) = scratch_copy("python");
    assert_eq!(
        generate_and_list_divergent_cases(&dir, "python"),
        [
            "division_by_zero.py.einmo",
            "nested_expressions++divisionByZero.py.einmo"
        ]
    );

    let output_of = |stage: &str| {
        EinmoFile::from_file(&dir.join(stage).join("division_by_zero.py.einmo"))
            .unwrap()
            .section("OUTPUT")
            .unwrap()
            .body()
            .to_string()
    };
    let committed = output_of("output");
    let message = committed
        .strip_prefix("INPUT ERROR: ")
        .expect("the committed baseline records an input error");
    assert_eq!(
        output_of("generated"),
        format!("INPUT ERROR: evaluator exited 1: {message}"),
        "the only difference is the exit-code prefix"
    );
}
