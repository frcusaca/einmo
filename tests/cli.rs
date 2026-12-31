//! The `einmo` binary, run for real against scratch suites.
//!
//! Every command is run as a person would run it, and what it prints and
//! the code it exits with are checked. Unit tests cover the parts; these
//! cover that the parts are wired to the commands (a command replaced by
//! "do nothing, exit 0" passed every unit test before this file existed).

#![cfg(unix)]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

struct Ran {
    code: i32,
    out: String,
    err: String,
}

struct Suite {
    dir: tempfile::TempDir,
    journal: tempfile::TempDir,
}

impl Suite {
    /// A suite with inputs `a.txt` ("one") and `b.txt` ("two"); the
    /// evaluator used throughout is `cat`.
    fn new() -> Suite {
        let suite = Suite {
            dir: tempfile::tempdir().unwrap(),
            journal: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(suite.path().join("input")).unwrap();
        suite.write_input("a.txt", "one\n");
        suite.write_input("b.txt", "two\n");
        suite
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn write_input(&self, name: &str, content: &str) {
        std::fs::write(self.path().join("input").join(name), content).unwrap();
    }

    fn run(&self, args: &[&str]) -> Ran {
        self.run_with_stdin(args, "")
    }

    fn run_with_stdin(&self, args: &[&str], stdin: &str) -> Ran {
        let mut child = Command::new(env!("CARGO_BIN_EXE_einmo"))
            .args(args)
            .current_dir(self.path())
            .env("EINMO_JOURNAL_DIR", self.journal.path())
            .env_remove("EINMO_PASSPHRASE")
            .env_remove("EINMO_PARALLEL")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        Ran {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    /// Run, and require success.
    fn ok(&self, args: &[&str]) -> Ran {
        let ran = self.run(args);
        assert_eq!(ran.code, 0, "einmo {args:?}\n{}\n{}", ran.out, ran.err);
        ran
    }

    fn generate(&self) -> Ran {
        self.ok(&["generate", ".", "--command", "cat"])
    }

    /// Generated and accepted as the baseline.
    fn at_output() -> Suite {
        let suite = Suite::new();
        suite.generate();
        suite.ok(&[
            "promote",
            "generated",
            "to",
            "output",
            ".",
            "--passphrase",
            "",
        ]);
        suite
    }

    /// As [`Suite::at_output`], then promoted to `checked` by the computer key.
    fn at_checked() -> Suite {
        let suite = Suite::at_output();
        suite.ok(&[
            "promote",
            "output",
            "to",
            "checked",
            ".",
            "--passphrase",
            "",
        ]);
        suite
    }

    fn exists(&self, rel: &str) -> bool {
        self.path().join(rel).exists()
    }
}

/// The first eight hex digits of the key that signed `stamp` in `shown`
/// (the output of `einmo show`).
fn key_of(shown: &str, stamp: &str) -> String {
    let line = shown
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with(stamp))
        .unwrap_or_else(|| panic!("no {stamp} stamp in:\n{shown}"));
    let after = line.split("pubkey=").nth(1).unwrap();
    after.chars().take(8).collect()
}

#[test]
fn generate_promote_list_and_the_gates_from_an_empty_suite() {
    let suite = Suite::new();
    let generated = suite.generate();
    assert!(
        generated.out.contains("  ✓ a.txt.einmo\n"),
        "{}",
        generated.out
    );
    assert!(generated.out.contains("generated 2 file(s), 0 failure(s)"));
    assert!(suite.exists("generated/a.txt.einmo"));
    assert!(
        !suite.exists("output/a.txt.einmo"),
        "generate never writes output/"
    );

    let promoted = suite.ok(&[
        "promote",
        "generated",
        "to",
        "output",
        ".",
        "--passphrase",
        "",
    ]);
    assert!(
        promoted
            .out
            .contains("promoted 2 file(s) generated to output")
    );

    let listed = suite.ok(&["list", "."]);
    assert_eq!(
        listed.out,
        "a.txt.einmo\tincomplete\tgenerated:ok output:ok checked:— verified:—\n\
         b.txt.einmo\tincomplete\tgenerated:ok output:ok checked:— verified:—\n"
    );
    assert!(listed.err.contains("2 test(s)"), "{}", listed.err);

    let gate = suite.ok(&["verify", ".", "--level", "output", "--command", "cat"]);
    assert!(
        gate.out.contains("signatures: 4 of 4 file(s)"),
        "{}",
        gate.out
    );
    assert!(gate.out.contains("output gate: passed"), "{}", gate.out);

    // Nothing is checked yet, so the checked gate is not satisfied.
    let unchecked = suite.run(&["verify", ".", "--level", "checked"]);
    assert_eq!(unchecked.code, 1);
    assert!(
        unchecked.out.contains("checked gate: FAILED"),
        "{}",
        unchecked.out
    );
    assert!(
        unchecked
            .err
            .contains("the checked gate found 2 problem(s)"),
        "{}",
        unchecked.err
    );

    suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "",
    ]);
    let checked = suite.ok(&["verify", ".", "--level", "checked"]);
    assert!(
        checked.out.contains("checked gate: passed"),
        "{}",
        checked.out
    );
    assert_eq!(checked.err, "", "a clean gate says nothing on stderr");

    let json = suite.ok(&["verify", ".", "--level", "checked", "--json"]);
    assert_eq!(
        json.out,
        "{\"failures\":0,\"files\":6,\"flagged\":0,\"gate\":\"passed\",\
         \"integrity_violations\":[],\"level\":\"checked\"}\n"
    );
}

/// `--filter` is documented as a glob. It was matched as a substring, so
/// `--filter 'a*'` selected nothing — and a promotion of nothing exits 0.
#[test]
fn a_filter_with_a_star_selects_by_glob() {
    let suite = Suite::at_output();
    let promoted = suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--filter",
        "a*",
        "--passphrase",
        "",
    ]);
    assert!(
        promoted.out.contains("promoted 1 file(s)"),
        "{}",
        promoted.out
    );
    assert!(suite.path().join("checked/a.txt.einmo").exists());
    assert!(!suite.path().join("checked/b.txt.einmo").exists());
    let listed = suite.ok(&["list", ".", "--filter", "*.txt"]);
    assert_eq!(listed.out.lines().count(), 2, "{}", listed.out);
    // The artifact's name, as the README's own example gives it.
    let flagged = suite.ok(&[
        "flag",
        ".",
        "checked",
        "--filter",
        "a.txt.einmo",
        "--reason",
        "x",
    ]);
    assert!(flagged.out.contains("1 file(s)"), "{}", flagged.out);
}

#[test]
fn list_filters_and_reports_only_what_differs() {
    let suite = Suite::at_checked();
    let filtered = suite.ok(&["list", ".", "--filter", "b.txt"]);
    assert!(
        filtered.out.starts_with("b.txt.einmo\t"),
        "{}",
        filtered.out
    );
    assert_eq!(filtered.out.lines().count(), 1);
    assert!(filtered.err.contains("1 test(s)"));

    let json = suite.ok(&["list", ".", "--json"]);
    assert_eq!(json.out.lines().count(), 2);
    assert!(
        json.out.contains("\"test\":\"a.txt.einmo\""),
        "{}",
        json.out
    );
    assert_eq!(json.err, "", "--json prints no count line");

    // Absent at verified, so both still count as differing.
    let differing = suite.ok(&["list", ".", "--differing"]);
    assert_eq!(differing.out.lines().count(), 2);

    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        "a long passphrase a person would type",
    ]);
    let all = suite.ok(&["list", "."]);
    assert!(
        all.out
            .contains("a.txt.einmo\tsame\tgenerated:ok output:ok checked:ok verified:ok"),
        "{}",
        all.out
    );
    let differing = suite.ok(&["list", ".", "--differing"]);
    assert_eq!(differing.out, "");
    assert!(differing.err.contains("0 test(s)"));
}

#[test]
fn compare_reports_differences_and_fails_only_when_asked_to() {
    let suite = Suite::at_output();
    let same = suite.ok(&["compare", "generated", "output", ".", "--require-match"]);
    assert!(same.out.contains("2 matching, 0 differing"), "{}", same.out);

    suite.write_input("b.txt", "TWO\n");
    suite.generate();
    let plain = suite.ok(&["compare", "generated", "output", "."]);
    assert!(
        plain.out.contains("1 matching, 1 differing"),
        "{}",
        plain.out
    );
    assert!(
        plain
            .out
            .contains("  differing b.txt.einmo [INPUT, OUTPUT]"),
        "{}",
        plain.out
    );
    assert!(!plain.out.contains("+two"), "no diff unless asked");

    let diff = suite.ok(&["compare", "generated", "output", ".", "--diff"]);
    for line in [
        "--- generated OUTPUT",
        "+++ output OUTPUT",
        "    -TWO",
        "    +two",
    ] {
        assert!(diff.out.contains(line), "missing {line:?} in\n{}", diff.out);
    }

    let required = suite.run(&["compare", "generated", "output", ".", "--require-match"]);
    assert_eq!(required.code, 1);
    assert!(
        required.err.contains("generated does not match output"),
        "{}",
        required.err
    );

    // The output gate sees the same difference.
    let gate = suite.run(&["verify", ".", "--level", "output", "--command", "cat"]);
    assert_eq!(gate.code, 1);
    assert!(
        gate.out.contains("output gate: FAILED: 2 problem(s)"),
        "{}",
        gate.out
    );
    assert!(
        gate.err
            .contains("b.txt.einmo: section OUTPUT differs between generated/ and output/"),
        "{}",
        gate.err
    );
}

#[test]
fn show_and_body_print_a_verified_artifact_and_refuse_a_changed_one() {
    let suite = Suite::at_output();
    let shown = suite.ok(&["show", "output/a.txt.einmo"]);
    for line in [
        "test:     a.txt",
        "status:   normal",
        "sections: INPUT, OUTPUT, COMMENTS, STAMPS",
    ] {
        assert!(
            shown.out.contains(line),
            "missing {line:?} in\n{}",
            shown.out
        );
    }
    assert!(
        shown.out.contains("  stage:output pubkey=5b846599"),
        "{}",
        shown.out
    );
    assert!(
        !shown.out.contains("reference:"),
        "no reference, so no line for it"
    );
    assert!(!shown.out.contains("advisory"), "{}", shown.out);

    let body = suite.ok(&["body", "output/a.txt.einmo"]);
    assert!(body.out.starts_with("=== INPUT ===\none\n"), "{}", body.out);
    assert!(body.out.contains("=== OUTPUT ===\none\n"), "{}", body.out);
    let section = suite.ok(&["body", "output/a.txt.einmo", "--section", "output"]);
    assert_eq!(section.out, "=== OUTPUT ===\none\n\n");
    let bare = suite.ok(&[
        "body",
        "output/a.txt.einmo",
        "--section",
        "output",
        "--bare",
    ]);
    assert!(!bare.out.contains("==="), "{}", bare.out);
    assert!(bare.out.starts_with("one\n"), "{:?}", bare.out);
    let missing = suite.run(&["body", "output/a.txt.einmo", "--section", "nope"]);
    assert_eq!(missing.code, 1);
    assert!(
        missing.err.contains("no section \"nope\""),
        "{}",
        missing.err
    );

    // One byte of signed content changed by hand.
    let path = suite.path().join("output/a.txt.einmo");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replacen("\none\n", "\nonf\n", 1)).unwrap();
    for command in ["show", "body"] {
        let refused = suite.run(&[command, "output/a.txt.einmo"]);
        assert_eq!(refused.code, 1, "{command}");
        assert_eq!(
            refused.out, "",
            "{command} prints nothing it could not verify"
        );
        assert!(
            refused.err.contains("signature verification failed"),
            "{}",
            refused.err
        );
    }
    let gate = suite.run(&["verify", "."]);
    assert_eq!(gate.code, 1);
    assert!(
        gate.out.contains("signatures: 3 of 4 file(s)"),
        "{}",
        gate.out
    );
    assert!(
        gate.out
            .contains("  FAILED a.txt.einmo (signature verification failed"),
        "{}",
        gate.out
    );
    assert_eq!(
        gate.out.matches("FAILED ").count(),
        1,
        "only the file that failed is listed:\n{}",
        gate.out
    );
    let json = suite.run(&["verify", ".", "--json"]);
    assert_eq!(json.code, 1);
    assert!(json.out.contains("\"failures\":1"), "{}", json.out);
    assert!(json.out.contains("\"gate\":\"failed\""), "{}", json.out);
}

#[test]
fn a_flag_moves_the_artifact_aside_fails_the_gate_and_is_announced() {
    let suite = Suite::at_checked();
    let flagged = suite.ok(&["flag", ".", "checked", "a.txt", "--reason", "looks odd"]);
    assert!(
        flagged.out.contains("flagged 1 file(s) from checked"),
        "{}",
        flagged.out
    );
    assert!(!suite.exists("checked/a.txt.einmo"));
    assert!(suite.exists("checked/flagged/a.txt.einmo"));
    assert!(
        suite.exists("checked/b.txt.einmo"),
        "only the named case is flagged"
    );

    let shown = suite.ok(&["show", "checked/flagged/a.txt.einmo"]);
    assert!(
        shown.out.contains(
            "advisory (UNSIGNED: anyone can add or change this text): # flagged: looks odd"
        ),
        "{}",
        shown.out
    );

    let gate = suite.run(&["verify", ".", "--level", "checked"]);
    assert_eq!(gate.code, 1);
    assert!(gate.out.contains("1 flagged artifact(s)"), "{}", gate.out);
    assert!(
        gate.err.contains("warning: 1 flagged artifact(s) present:"),
        "{}",
        gate.err
    );
    assert!(
        gate.err.contains("  a.txt.einmo (checked stage)"),
        "{}",
        gate.err
    );

    // A run scoped to one file checks that file's signatures and makes no
    // claim about the suite: no gate verdict, no flag warning.
    let scoped = suite.ok(&["verify", ".", "b.txt"]);
    assert!(
        scoped.out.contains("checked gate: not evaluated"),
        "{}",
        scoped.out
    );
    assert_eq!(scoped.err, "");

    // The file list can come from standard input.
    let piped = suite.run_with_stdin(
        &["flag", ".", "output", "-", "--reason", "piped"],
        "b.txt\n",
    );
    assert_eq!(piped.code, 0, "{}", piped.err);
    assert!(
        piped.out.contains("flagged 1 file(s) from output"),
        "{}",
        piped.out
    );
    assert!(suite.exists("output/flagged/b.txt.einmo"));
    assert!(suite.exists("output/a.txt.einmo"));
}

#[test]
fn a_flag_downgraded_to_a_warning_is_still_announced() {
    let suite = Suite::at_checked();
    suite.write_input("c.txt", "three\n");
    suite.generate();
    suite.ok(&["flag", ".", "generated", "c.txt", "--reason", "not ready"]);
    let strict = suite.run(&["verify", ".", "--level", "checked"]);
    assert_eq!(strict.code, 1);
    let lenient = suite.ok(&["verify", ".", "--level", "checked", "--flag-is-not-failure"]);
    assert!(
        lenient.out.contains("checked gate: passed"),
        "{}",
        lenient.out
    );
    assert!(
        lenient
            .err
            .contains("warning: 1 flagged artifact(s) present:"),
        "{}",
        lenient.err
    );
}

/// An artifact copied forward instead of promoted, and one with its
/// signatures cut off: neither passes a gate, is shown, or is promoted.
#[test]
fn an_artifact_nobody_signed_at_its_stage_is_refused_everywhere() {
    let suite = Suite::at_output();
    std::fs::create_dir_all(suite.path().join("checked")).unwrap();
    for name in ["a.txt.einmo", "b.txt.einmo"] {
        std::fs::copy(
            suite.path().join("output").join(name),
            suite.path().join("checked").join(name),
        )
        .unwrap();
    }
    let gate = suite.run(&["verify", ".", "--level", "checked"]);
    assert_eq!(gate.code, 1, "{}", gate.out);
    assert!(
        gate.err
            .contains("checked/a.txt.einmo: carries no stage:checked stamp"),
        "{}",
        gate.err
    );
    let promote = suite.run(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        "a long passphrase a person would type",
    ]);
    assert_ne!(promote.code, 0);
    assert!(
        promote.err.contains("was not signed at checked"),
        "{}",
        promote.err
    );
    assert!(!suite.exists("verified/a.txt.einmo"));

    // Every signature cut off, and the content changed.
    let path = suite.path().join("output/a.txt.einmo");
    let text = std::fs::read_to_string(&path).unwrap();
    let stamps_at = text.find("{\"key\"").unwrap();
    std::fs::write(&path, text[..stamps_at].replace("\none\n", "\nEVIL\n")).unwrap();
    for command in ["show", "body"] {
        let refused = suite.run(&[command, "output/a.txt.einmo"]);
        assert_eq!(refused.code, 1, "{command}");
        assert_eq!(refused.out, "");
        assert!(refused.err.contains("it is unsigned"), "{}", refused.err);
    }
    let gate = suite.run(&["verify", "."]);
    assert_eq!(gate.code, 1);
    assert!(gate.out.contains("  FAILED a.txt.einmo"), "{}", gate.out);
}

/// Each stage keeps flagged artifacts in a `flagged/` directory of its own.
/// An input directory of the same name would put its cases' artifacts in
/// that very place, where they read as flags nobody raised — so it is
/// refused before anything is written or signed.
#[test]
fn an_input_directory_named_like_the_flagged_sink_is_refused() {
    let suite = Suite::new();
    std::fs::create_dir_all(suite.path().join("input/flagged")).unwrap();
    suite.write_input("flagged/a.txt", "hidden\n");
    for args in [
        &["generate", ".", "--command", "cat"][..],
        &["generate", ".", "--command", "cat", "--filter", "a"][..],
        &["verify", ".", "--level", "checked"][..],
        &[
            "promote",
            "generated",
            "to",
            "output",
            ".",
            "--passphrase",
            "",
        ][..],
    ] {
        let ran = suite.run(args);
        assert_ne!(ran.code, 0, "einmo {args:?}\n{}", ran.out);
        assert!(
            ran.err.contains("input/flagged") && ran.err.contains("reserved"),
            "einmo {args:?}\n{}",
            ran.err
        );
    }
    assert!(!suite.exists("generated/flagged"), "nothing was written");

    // Renamed, the same inputs are an ordinary subdirectory.
    std::fs::rename(
        suite.path().join("input/flagged"),
        suite.path().join("input/marked"),
    )
    .unwrap();
    let generated = suite.generate();
    assert!(
        generated.out.contains("  ✓ marked/a.txt.einmo"),
        "{}",
        generated.out
    );
}

#[test]
fn retract_removes_the_named_case_even_after_its_input_is_gone() {
    let suite = Suite::at_checked();
    std::fs::remove_file(suite.path().join("input/b.txt")).unwrap();
    let retracted = suite.ok(&["retract", ".", "checked", "b.txt"]);
    assert!(
        retracted.out.contains("retracted 1 artifact(s):"),
        "{}",
        retracted.out
    );
    assert!(
        retracted.out.contains("  checked/b.txt.einmo"),
        "{}",
        retracted.out
    );
    assert!(!suite.exists("checked/b.txt.einmo"));
    assert!(suite.exists("checked/a.txt.einmo"));
    assert!(
        suite.exists("output/b.txt.einmo"),
        "retraction cascades forward only"
    );

    let unknown = suite.run(&["retract", ".", "checked", "nothing.txt"]);
    assert_ne!(unknown.code, 0);
    assert!(
        unknown.err.contains("is not a case of this suite"),
        "{}",
        unknown.err
    );
}

/// `show` abbreviates keys to read at a glance; confirming who signed
/// needs the whole key, which `--full-keys` prints.
#[test]
fn show_prints_whole_keys_when_asked() {
    let suite = Suite::at_output();
    let computer = "5b846599cda83acb9a67774f4d6970a396e0efb72cb508e544ef3c94c90e4853";
    let short = suite.ok(&["show", "output/a.txt.einmo"]);
    assert!(
        short.out.contains("stage:output pubkey=5b846599… "),
        "{}",
        short.out
    );
    assert!(!short.out.contains(computer));
    let full = suite.ok(&["show", "output/a.txt.einmo", "--full-keys"]);
    assert!(
        full.out
            .contains(&format!("stage:output pubkey={computer} ")),
        "{}",
        full.out
    );
}

#[test]
fn confirm_signatures_counts_matches_and_fails_only_when_all_are_required() {
    let suite = Suite::at_output();
    let computer = "5b846599cda83acb9a67774f4d6970a396e0efb72cb508e544ef3c94c90e4853";
    let all = suite.ok(&["confirm-signatures", ".", computer, "--require-all"]);
    assert!(
        all.out.contains("4 file(s) match prefix") && all.out.contains(", 0 do not"),
        "{}",
        all.out
    );
    // A check a release rests on does not pass on nothing: a prefix anyone
    // could make a key to match (the empty one matches every key), a path
    // that is not there, a directory with no artifacts.
    for weak in ["", "5", "5b846599"] {
        let refused = suite.run(&["confirm-signatures", ".", weak, "--require-all"]);
        assert_eq!(refused.code, 1, "{weak:?}: {}", refused.out);
        assert!(refused.err.contains("names one key"), "{}", refused.err);
    }
    let missing = suite.run(&["confirm-signatures", "no/such/dir", computer]);
    assert_ne!(missing.code, 0, "{}", missing.out);
    assert!(missing.err.contains("no such file"), "{}", missing.err);
    std::fs::create_dir(suite.path().join("empty")).unwrap();
    let empty = suite.run(&["confirm-signatures", "empty", computer, "--require-all"]);
    assert_ne!(empty.code, 0, "{}", empty.out);
    assert!(empty.err.contains("nothing --require-all could confirm"));
    let none = suite.ok(&["confirm-signatures", ".", "ffff"]);
    assert!(
        none.out
            .contains("0 file(s) match prefix \"ffff\", 4 do not"),
        "{}",
        none.out
    );
    let stranger = "f".repeat(64);
    let required = suite.run(&["confirm-signatures", ".", &stranger, "--require-all"]);
    assert_eq!(required.code, 1);

    // `--stage` counts only that stage's stamp. A reviewer signs checked/;
    // the computer key signed the earlier stages of the same files, and
    // must not "confirm" them as checked.
    suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "a reviewer's own",
    ]);
    let anywhere = suite.ok(&["confirm-signatures", "checked", computer, "--require-all"]);
    assert!(anywhere.out.contains("2 file(s) match"), "{}", anywhere.out);
    let as_checked = suite.run(&[
        "confirm-signatures",
        "checked",
        computer,
        "--require-all",
        "--stage",
        "checked",
    ]);
    assert_eq!(as_checked.code, 1, "{}", as_checked.out);
    assert!(
        as_checked.out.contains("0 file(s) match"),
        "{}",
        as_checked.out
    );
    let as_output = suite.ok(&[
        "confirm-signatures",
        "checked",
        computer,
        "--require-all",
        "--stage",
        "output",
    ]);
    assert!(
        as_output.out.contains("2 file(s) match"),
        "{}",
        as_output.out
    );
}

#[test]
fn a_passphrase_from_standard_input_derives_the_same_key_as_one_given_directly() {
    let direct = Suite::at_output();
    direct.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "a checker's phrase",
    ]);
    let piped = Suite::at_output();
    let ran = piped.run_with_stdin(
        &[
            "promote",
            "output",
            "to",
            "checked",
            ".",
            "--stdin-passphrase",
        ],
        "a checker's phrase\r\n",
    );
    assert_eq!(ran.code, 0, "{}", ran.err);

    let key = |suite: &Suite| {
        key_of(
            &suite.ok(&["show", "checked/a.txt.einmo"]).out,
            "stage:checked",
        )
    };
    assert_eq!(key(&direct), key(&piped));
    assert_ne!(key(&piped), "5b846599", "not the empty passphrase's key");
}

#[test]
fn a_short_passphrase_is_warned_about_only_when_signing_for_a_person() {
    let suite = Suite::at_output();
    let checked = suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "short",
    ]);
    assert!(!checked.err.contains("warning"), "{}", checked.err);
    let verified = suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        "short",
    ]);
    assert!(
        verified
            .err
            .contains("einmo: warning: this passphrase has 5 character(s)"),
        "{}",
        verified.err
    );
    let long = Suite::at_checked();
    let verified = long.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        "a long passphrase a person would type",
    ]);
    assert!(!verified.err.contains("warning"), "{}", verified.err);
}

/// A passphrase stored in `einmo.toml` signs for `verified` without anyone
/// typing it. The promotion says so, and the gate then refuses the stamp.
#[test]
fn a_stored_verified_passphrase_is_announced_and_fails_the_gate() {
    let suite = Suite::at_checked();
    std::fs::write(
        suite.path().join("einmo.toml"),
        "[signing]\nverified = \"a phrase somebody wrote down\"\n",
    )
    .unwrap();
    let promoted = suite.ok(&["promote", "checked", "to", "verified", "."]);
    assert!(
        promoted
            .err
            .contains("note: signing for verified with the passphrase from"),
        "{}",
        promoted.err
    );
    assert!(promoted.err.contains("einmo.toml"), "{}", promoted.err);
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 1);
    assert!(gate.err.contains("a key anyone can derive"), "{}", gate.err);
}

/// A suite that holds verified artifacts and names no reviewer fails the
/// verified gate: "not the computer key" is not an attestation. Naming the
/// key that signed makes it pass.
#[test]
fn the_verified_gate_fails_until_a_reviewer_key_is_named() {
    let suite = Suite::at_checked();
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        "a long phrase only the reviewer knows",
    ]);
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(
        gate.err.contains("no reviewer_key_prefix is set"),
        "{}",
        gate.err
    );
    assert!(gate.err.contains("einmo census"), "{}", gate.err);

    // The key that signed, as census reports it.
    let census = suite.ok(&["census", ".", "--json"]);
    let key = census
        .out
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .flat_map(|value| find_pubkeys(&value))
        .next_back()
        .unwrap_or_else(|| panic!("no key in census output:\n{}", census.out));
    std::fs::write(
        suite.path().join("einmo.toml"),
        format!("[signing]\nreviewer_key_prefix = \"{key}\"\n"),
    )
    .unwrap();
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 0, "{}\n{}", gate.out, gate.err);
}

/// Every `"pubkey"` string anywhere in `value`, in document order.
fn find_pubkeys(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Object(map) => map
            .iter()
            .flat_map(|(name, inner)| match inner {
                serde_json::Value::String(key) if name == "pubkey" => vec![key.clone()],
                other => find_pubkeys(other),
            })
            .collect(),
        serde_json::Value::Array(items) => items.iter().flat_map(find_pubkeys).collect(),
        _ => Vec::new(),
    }
}

/// Naming a case that has nothing at the stage a command acts on is an
/// error, not "0 file(s)" and success — and nothing is done to the other
/// cases named beside it.
#[test]
fn naming_a_case_with_nothing_at_the_stage_is_refused() {
    let suite = Suite::new();
    suite.generate();
    suite.ok(&[
        "promote",
        "generated",
        "to",
        "output",
        ".",
        "a.txt",
        "--passphrase",
        "",
    ]);

    let promote = suite.run(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "a.txt",
        "b.txt",
        "--passphrase",
        "",
    ]);
    assert_eq!(promote.code, 1, "{}", promote.out);
    assert!(
        promote.err.contains("`b.txt` has no artifact at output"),
        "{}",
        promote.err
    );
    assert!(!suite.exists("checked/a.txt.einmo"), "nothing was promoted");

    let flag = suite.run(&["flag", ".", "checked", "a.txt", "--reason", "x"]);
    assert_eq!(flag.code, 1);
    assert!(flag.err.contains("nothing to flag"), "{}", flag.err);

    let retract = suite.run(&["retract", ".", "checked", "a.txt"]);
    assert_eq!(retract.code, 1);
    assert!(
        retract.err.contains("nothing to retract"),
        "{}",
        retract.err
    );

    let compare = suite.run(&["compare", "output", "checked", ".", "b.txt"]);
    assert_eq!(compare.code, 1);
    assert!(
        compare.err.contains("nothing to compare"),
        "{}",
        compare.err
    );

    // A flagged case says where it went.
    suite.ok(&["flag", ".", "output", "a.txt", "--reason", "looks wrong"]);
    let promote = suite.run(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "a.txt",
        "--passphrase",
        "",
    ]);
    assert_eq!(promote.code, 1);
    assert!(promote.err.contains("output/flagged/"), "{}", promote.err);

    // Without names, an empty batch is still not an error.
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        "x",
    ]);
}

/// A path that is not a suite is refused by every command; none reports an
/// empty success over a mistyped path.
#[test]
fn a_path_that_is_not_a_suite_is_refused() {
    let suite = Suite::at_output();
    for command in [
        vec!["list", "nosuch"],
        vec!["census", "nosuch"],
        vec!["generate", "nosuch", "--command", "cat"],
        vec![
            "promote",
            "generated",
            "to",
            "output",
            "nosuch",
            "--passphrase",
            "",
        ],
        vec!["compare", "generated", "output", "nosuch"],
        vec!["verify", "nosuch", "--level", "checked"],
        vec!["flag", "nosuch", "output", "--reason", "x"],
        vec!["retract", "nosuch", "output"],
    ] {
        let ran = suite.run(&command);
        assert_eq!(ran.code, 1, "{command:?}: {}", ran.out);
        assert!(
            ran.err.contains("`nosuch` does not exist"),
            "{command:?}: {}",
            ran.err
        );
    }
    // A stage directory is not the suite; the message says which one is.
    let ran = suite.run(&["verify-signatures", "output"]);
    assert_eq!(ran.code, 1);
    assert!(ran.err.contains("is not an einmo suite"), "{}", ran.err);
    assert!(ran.err.contains("inside the suite at"), "{}", ran.err);
    // Nor is one artifact.
    let ran = suite.run(&["list", "output/a.txt.einmo"]);
    assert_eq!(ran.code, 1);
    assert!(ran.err.contains("is a file"), "{}", ran.err);
}

/// Before signing for `verified`, the reviewer is told what the signature
/// will cover — and what each case does to what is verified already.
#[test]
fn a_verified_promotion_first_says_what_it_will_sign() {
    let suite = Suite::at_checked();
    let phrase = "a long phrase only the reviewer knows";
    let first = suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "a.txt",
        "--passphrase",
        phrase,
    ]);
    assert!(
        first.err.contains("about to sign 1 case(s) for verified"),
        "{}",
        first.err
    );
    assert!(first.err.contains("  a.txt  (new)"), "{}", first.err);

    // Change b's input, carry it through, and sign everything.
    suite.write_input("a.txt", "one, changed\n");
    suite.generate();
    suite.ok(&[
        "promote",
        "generated",
        "to",
        "output",
        ".",
        "--passphrase",
        "",
    ]);
    suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "",
    ]);
    let second = suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        phrase,
    ]);
    assert!(
        second.err.contains("about to sign 2 case(s)"),
        "{}",
        second.err
    );
    assert_eq!(
        second.out.matches("passphrase score:").count(),
        1,
        "one passphrase, one score: {}",
        second.out
    );
    assert!(
        second
            .err
            .contains("  a.txt  (REPLACES a different verified result)"),
        "{}",
        second.err
    );
    assert!(second.err.contains("  b.txt  (new)"), "{}", second.err);

    // Promotions below verified say nothing of the kind.
    let lower = suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "",
    ]);
    assert!(!lower.err.contains("about to sign"), "{}", lower.err);
}

/// A run the suite's time limit cut short says so and fails; it does not
/// report the cases it reached as though they were the whole suite.
#[test]
fn a_run_cut_short_by_the_suite_time_limit_is_a_failure() {
    let suite = Suite::new();
    std::fs::write(
        suite.path().join("einmo.toml"),
        "[suite]\nsuite_duration_limit = 1\nparallel = 1\n",
    )
    .unwrap();
    let ran = suite.run(&["generate", ".", "--command", "sleep 2; cat"]);
    assert_eq!(ran.code, 1, "{}\n{}", ran.out, ran.err);
    assert!(ran.out.contains("generated 1 file(s)"), "{}", ran.out);
    assert!(ran.err.contains("the run is incomplete"), "{}", ran.err);
    assert!(ran.err.contains("skipped 1 remaining"), "{}", ran.err);
    assert!(suite.exists("generated/a.txt.einmo"));
    assert!(!suite.exists("generated/b.txt.einmo"));

    // The output gate regenerates the same way: it fails, and says the
    // missing cases were never reached rather than only calling them strays.
    std::fs::remove_file(suite.path().join("einmo.toml")).unwrap();
    suite.generate();
    suite.ok(&[
        "promote",
        "generated",
        "to",
        "output",
        ".",
        "--passphrase",
        "",
    ]);
    std::fs::write(
        suite.path().join("einmo.toml"),
        "[suite]\nsuite_duration_limit = 1\nparallel = 1\n",
    )
    .unwrap();
    std::fs::remove_dir_all(suite.path().join("generated")).unwrap();
    let gate = suite.run(&[
        "verify",
        ".",
        "--level",
        "output",
        "--command",
        "sleep 2; cat",
    ]);
    assert_eq!(gate.code, 1);
    assert!(
        gate.err.contains("regeneration is incomplete"),
        "{}",
        gate.err
    );

    // And it fails when `generated/` still holds an earlier run's results
    // for the case not reached. Those match the baseline perfectly (they
    // are what it was made from) and say nothing about the code now.
    std::fs::remove_file(suite.path().join("einmo.toml")).unwrap();
    suite.generate();
    std::fs::write(
        suite.path().join("einmo.toml"),
        "[suite]\nsuite_duration_limit = 1\nparallel = 1\n",
    )
    .unwrap();
    for json in [false, true] {
        let mut args = vec![
            "verify",
            ".",
            "--level",
            "output",
            "--command",
            "sleep 2; cat",
        ];
        if json {
            args.push("--json");
        }
        assert!(suite.exists("generated/b.txt.einmo"), "left from before");
        let gate = suite.run(&args);
        assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
        if json {
            let report: serde_json::Value = serde_json::from_str(gate.out.trim()).unwrap();
            assert_eq!(report["gate"], "failed", "{report}");
            assert_eq!(report["not_regenerated"].as_array().unwrap().len(), 1);
            assert_eq!(report["integrity_violations"].as_array().unwrap().len(), 0);
        } else {
            assert!(
                gate.out
                    .contains("output gate: FAILED: the code was not run for every case"),
                "{}",
                gate.out
            );
        }
    }
}

/// `list --json` is valid JSON whatever a case is named.
#[test]
fn list_json_quotes_an_awkward_case_name() {
    let suite = Suite::new();
    suite.write_input("quo\"te.txt", "three\n");
    suite.generate();
    let listed = suite.ok(&["list", ".", "--json"]);
    let names: Vec<String> = listed
        .out
        .lines()
        .map(|line| {
            let row: serde_json::Value =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
            row["test"].as_str().unwrap().to_string()
        })
        .collect();
    assert_eq!(names, ["a.txt.einmo", "b.txt.einmo", "quo\"te.txt.einmo"]);
}

/// An evaluator under a time limit runs in a process group of its own,
/// out of reach of Ctrl-C and of a `kill` aimed at einmo. So einmo answers
/// for it: interrupted or asked to terminate, it stops the evaluator
/// before it goes, and exits as a shell reports that signal.
#[test]
fn stopping_einmo_under_a_time_limit_stops_the_evaluator_too() {
    for (signal, code, seconds) in [("-INT", 130, "86411"), ("-TERM", 143, "86413")] {
        let suite = Suite::new();
        std::fs::write(
            suite.path().join("einmo.toml"),
            "[suite]\nduration_limit = 3600\nparallel = 1\n",
        )
        .unwrap();
        let evaluator = format!("sleep {seconds}");
        let sleepers = || {
            let found = Command::new("pgrep")
                .args(["-fx", &evaluator])
                .output()
                .unwrap();
            String::from_utf8_lossy(&found.stdout).lines().count()
        };
        let einmo = Command::new(env!("CARGO_BIN_EXE_einmo"))
            .args(["generate", ".", "--command", &evaluator])
            .current_dir(suite.path())
            .env("EINMO_JOURNAL_DIR", suite.journal.path())
            .env_remove("EINMO_PARALLEL")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = std::time::Instant::now();
        while sleepers() == 0 {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(30),
                "the evaluator never started"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let sent = Command::new("kill")
            .args([signal, &einmo.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        let output = einmo.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{signal}: {err}");
        assert!(
            err.contains("stopped 1 running evaluator"),
            "{signal}: {err}"
        );
        let gone = std::time::Instant::now();
        while sleepers() != 0 {
            assert!(
                gone.elapsed() < std::time::Duration::from_secs(10),
                "{signal}: the evaluator outlived einmo"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

/// An input may itself be called `something.einmo`. Named on the command
/// line it is that case -- unless the name is also the artifact file of
/// another case, which is the reading taken, with a note saying so.
#[test]
fn an_input_named_like_an_artifact_can_still_be_named() {
    let suite = Suite::new();
    suite.write_input("y.einmo", "three\n");
    suite.write_input("a.txt.einmo", "four\n");
    suite.generate();

    // No case `y`: `y.einmo` is the case of that name.
    let ran = suite.ok(&[
        "promote",
        "generated",
        "to",
        "output",
        ".",
        "y.einmo",
        "--passphrase",
        "",
    ]);
    assert!(ran.out.contains("promoted 1 file(s)"), "{}", ran.out);
    assert!(suite.path().join("output/y.einmo.einmo").exists());
    assert!(!ran.err.contains("note:"), "{}", ran.err);

    // Both `a.txt` and `a.txt.einmo` are cases: the artifact reading wins,
    // and says so.
    let ran = suite.ok(&[
        "promote",
        "generated",
        "to",
        "output",
        ".",
        "a.txt.einmo",
        "--passphrase",
        "",
    ]);
    assert!(suite.path().join("output/a.txt.einmo").exists());
    assert!(!suite.path().join("output/a.txt.einmo.einmo").exists());
    assert!(
        ran.err
            .contains("taken as the artifact of the case `a.txt`")
            && ran.err.contains("name it `a.txt.einmo.einmo`"),
        "{}",
        ran.err
    );
    let ran = suite.ok(&[
        "promote",
        "generated",
        "to",
        "output",
        ".",
        "a.txt.einmo.einmo",
        "--passphrase",
        "",
    ]);
    assert!(suite.path().join("output/a.txt.einmo.einmo").exists());
    assert!(!ran.err.contains("note:"), "{}", ran.err);
}

/// `list` says which cases are flagged and what each flag says: a flag is
/// someone's message about the case, and a listing that leaves it out
/// hides the one thing waiting for an answer. An escape sequence in the
/// reason is shown, not obeyed.
#[test]
fn list_shows_a_flag_and_what_it_says() {
    let suite = Suite::at_checked();
    suite.ok(&[
        "flag",
        ".",
        "checked",
        "a.txt",
        "--reason",
        "the total is wrong\u{1b}[2K",
    ]);
    let listed = suite.ok(&["list", "."]);
    let line = listed
        .out
        .lines()
        .find(|line| line.contains("FLAGGED"))
        .unwrap_or_else(|| panic!("no flag line in:\n{}", listed.out));
    assert!(
        line.starts_with("\tFLAGGED from checked (unsigned note): the total is wrong\u{241b}[2K "),
        "{line:?}"
    );
    assert_eq!(listed.out.matches("FLAGGED").count(), 1, "{}", listed.out);

    let json = suite.ok(&["list", ".", "--json"]);
    let rows: Vec<serde_json::Value> = json
        .out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}")))
        .collect();
    let a = rows
        .iter()
        .find(|row| row["test"] == "a.txt.einmo")
        .unwrap();
    assert_eq!(a["flags"][0]["stage"], "checked");
    assert!(
        a["flags"][0]["notes"][0]
            .as_str()
            .unwrap()
            .starts_with("the total is wrong"),
        "{a}"
    );
    let b = rows
        .iter()
        .find(|row| row["test"] == "b.txt.einmo")
        .unwrap();
    assert_eq!(b["flags"], serde_json::json!([]));
}

/// With both `--stdin-passphrase` and `-`, standard input is the
/// passphrase line and then the file names — in that order. Read the other
/// way round, the passphrase is taken for a case name and printed in the
/// refusal.
#[test]
fn stdin_carries_the_passphrase_line_then_the_file_names() {
    let suite = Suite::at_checked();
    let phrase = "a long phrase only the reviewer knows";
    let ran = suite.run_with_stdin(
        &[
            "promote",
            "checked",
            "to",
            "verified",
            ".",
            "-",
            "--stdin-passphrase",
        ],
        &format!("{phrase}\na.txt\n"),
    );
    assert_eq!(ran.code, 0, "{}\n{}", ran.out, ran.err);
    assert!(!ran.err.contains(phrase), "{}", ran.err);
    assert!(!ran.out.contains(phrase), "{}", ran.out);
    assert!(ran.out.contains("promoted 1 file(s)"), "{}", ran.out);
    assert!(suite.exists("verified/a.txt.einmo"));
    assert!(!suite.exists("verified/b.txt.einmo"));
}

#[test]
fn seal_and_census_report_the_seal_and_who_signed() {
    let suite = Suite::at_checked();
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        "a long passphrase a person would type",
    ]);
    let before = suite.ok(&["census", "."]);
    assert!(
        before.out.contains("signature suite ed25519-argon2id-v1:"),
        "{}",
        before.out
    );
    assert!(
        before.out.contains("verified: 2 artifact(s)"),
        "{}",
        before.out
    );
    assert!(
        before
            .out
            .contains("  2 of 2 signed only by publicly known keys"),
        "{}",
        before.out
    );
    assert!(
        !before.out.contains("0 of 2 signed only"),
        "a stage signed by a private key gets no such line:\n{}",
        before.out
    );
    assert!(
        !before.out.contains("without a stage stamp"),
        "{}",
        before.out
    );
    assert!(
        !before.out.contains("failing verification"),
        "{}",
        before.out
    );
    assert!(
        !before.out.contains("sealed"),
        "no seal yet:\n{}",
        before.out
    );
    let json = suite.ok(&["census", ".", "--json"]);
    assert!(!json.out.contains("\"state\":\"valid\""), "{}", json.out);
    assert!(
        json.out
            .contains("\"seal\":{\"detail\":\"\",\"state\":\"none\"}"),
        "{}",
        json.out
    );

    let sealed = suite.ok(&[
        "seal",
        ".",
        "verified",
        "--passphrase",
        "a sealing phrase of some length",
    ]);
    assert!(
        sealed
            .out
            .contains("sealed verified: 2 artifact(s) under SLH-DSA-SHA2-256s (FIPS 205) by "),
        "{}",
        sealed.out
    );
    assert!(suite.exists("verified/.section.sig"));
    let sealer: String = sealed
        .out
        .split(" by ")
        .nth(1)
        .unwrap()
        .chars()
        .take(16)
        .collect();
    let valid = suite.ok(&["census", "."]);
    assert!(
        valid.out.contains(&format!(
            "  sealed, post-quantum (SLH-DSA-SHA2-256s) by {sealer}"
        )),
        "the census names the sealer {sealer}:\n{}",
        valid.out
    );
    assert!(!valid.out.contains("NOT VALID"), "{}", valid.out);
    let json = suite.ok(&["census", ".", "--json"]);
    assert!(json.out.contains("\"state\":\"valid\""), "{}", json.out);
    assert!(
        json.out.contains(&format!("\"detail\":\"{sealer}")),
        "{}",
        json.out
    );

    // Any change to the stage after sealing breaks the seal.
    suite.ok(&["retract", ".", "verified", "b.txt"]);
    let broken = suite.ok(&["census", "."]);
    assert!(
        broken
            .out
            .contains("seal present but NOT VALID for the stage as it stands"),
        "{}",
        broken.out
    );
    let json = suite.ok(&["census", ".", "--json"]);
    assert!(json.out.contains("\"state\":\"invalid\""), "{}", json.out);
}

#[test]
fn self_check_prints_this_binarys_hash_and_compares_it() {
    let suite = Suite::new();
    let plain = suite.ok(&["self-check"]);
    let hash = plain
        .out
        .trim()
        .rsplit("sha256:")
        .next()
        .unwrap()
        .to_string();
    assert_eq!(hash.len(), 64, "{}", plain.out);
    assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(
        plain.out.starts_with(env!("CARGO_BIN_EXE_einmo")),
        "{}",
        plain.out
    );

    // The hash is the binary's own: every artifact it signs records it.
    suite.generate();
    let shown = suite.ok(&["show", "generated/a.txt.einmo"]);
    assert!(
        shown.out.contains(&format!("sha256:{hash}]")),
        "{}",
        shown.out
    );

    let quiet = suite.ok(&["self-check", "--quiet"]);
    assert_eq!(quiet.out.trim(), hash);
    suite.ok(&["self-check", "--expected", &hash.to_uppercase()]);
    let wrong = suite.run(&["self-check", "--expected", &"0".repeat(64)]);
    assert_eq!(wrong.code, 1);
    assert!(wrong.err.contains("self-check mismatch"), "{}", wrong.err);
}

// ---- EIMP-91 prototype: `einmo restamp` ----

const PQ_SUITE: &str = "mldsa65-ed25519-sha512-argon2id-v1";

/// `output` promoted to `checked` by `passphrase`.
fn checked_by(passphrase: &str) -> Suite {
    let suite = Suite::at_output();
    suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        passphrase,
    ]);
    suite
}

/// Restamping adds a post-quantum stamp of the same stage beside the one
/// the passphrase already made. Every byte that was in the file is still
/// there, in place; the gate still passes; a second run adds nothing.
#[test]
fn restamp_adds_a_post_quantum_stamp_and_changes_nothing_else() {
    let suite = checked_by("the checker's passphrase");
    let artifact = suite.path().join("checked/a.txt.einmo");
    let before = std::fs::read_to_string(&artifact).unwrap();

    let ran = suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        "the checker's passphrase",
    ]);
    assert!(
        ran.out.contains("restamped 2 artifact(s) at checked"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains(PQ_SUITE), "{}", ran.out);

    let after = std::fs::read_to_string(&artifact).unwrap();
    assert!(
        after.starts_with(before.trim_end_matches('\n')),
        "the file as it was is a prefix of the file as it is"
    );
    let added: Vec<&str> = after[before.trim_end_matches('\n').len()..]
        .lines()
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(added.len(), 1, "exactly one line was added: {added:?}");
    assert!(
        added[0].contains("\"key\":\"stage:checked\""),
        "{}",
        added[0]
    );
    assert!(added[0].contains("\"signs\":\"claim\""), "{}", added[0]);

    let shown = suite.ok(&["show", "checked/a.txt.einmo"]);
    assert!(
        shown.out.contains(&format!("suite={PQ_SUITE}")),
        "{}",
        shown.out
    );
    suite.ok(&["verify", ".", "--level", "checked"]);
    let census = suite.ok(&["census", "."]);
    assert!(
        census.out.contains(&format!(
            "signature suite {PQ_SUITE}: 2 stamp(s), post-quantum"
        )),
        "{}",
        census.out
    );

    let again = suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        "the checker's passphrase",
    ]);
    assert!(
        again.out.contains("restamped 0 artifact(s)"),
        "{}",
        again.out
    );
    assert!(again.out.contains("2 already carried"), "{}", again.out);
    assert_eq!(std::fs::read_to_string(&artifact).unwrap(), after);
}

/// You may re-attest only what you attested: a passphrase that signed
/// nothing at the stage adds nothing, and is told which artifacts it left.
#[test]
fn restamp_leaves_alone_what_another_key_signed() {
    let suite = checked_by("the checker's passphrase");
    let artifact = suite.path().join("checked/a.txt.einmo");
    let before = std::fs::read(&artifact).unwrap();
    let ran = suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        "someone else entirely",
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_str(ran.out.trim()).unwrap();
    assert_eq!(report["restamped"].as_array().unwrap().len(), 0);
    assert_eq!(
        report["not_signed_by_this_key"].as_array().unwrap().len(),
        2
    );
    assert_eq!(report["suite"], PQ_SUITE);
    assert_eq!(std::fs::read(&artifact).unwrap(), before);

    // The checker's stamp of `checked` does not let them restamp `output`,
    // which the computer key signed.
    let ran = suite.ok(&[
        "restamp",
        ".",
        "output",
        "--passphrase",
        "the checker's passphrase",
    ]);
    assert!(ran.out.contains("restamped 0 artifact(s)"), "{}", ran.out);
    assert!(ran.out.contains("2 left alone"), "{}", ran.out);
}

/// What the new stamp is for (ledger D31). A version-1 `checked` stamp
/// copied into `verified/` and re-labelled `stage:verified` still verifies;
/// the post-quantum stamp does not, because it signs its own stage name.
#[test]
fn a_restamped_stamp_cannot_be_relabelled_as_verified() {
    let suite = checked_by("the checker's passphrase");
    suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        "the checker's passphrase",
    ]);
    let text = std::fs::read_to_string(suite.path().join("checked/a.txt.einmo")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let claim = *lines.last().unwrap();
    let legacy = lines[lines.len() - 2];
    assert!(claim.contains("\"signs\":\"claim\""));
    assert!(legacy.contains("\"key\":\"stage:checked\"") && legacy.contains("prior-bytes"));
    let relabel =
        |line: &str| line.replacen("\"key\":\"stage:checked\"", "\"key\":\"stage:verified\"", 1);
    std::fs::create_dir_all(suite.path().join("scratch")).unwrap();

    // Version 1: drop the claim, re-label the legacy stamp — it verifies.
    let without_claim = text.replacen(&format!("\n{claim}"), "", 1);
    let forged_v1 = without_claim.replacen(legacy, &relabel(legacy), 1);
    std::fs::write(suite.path().join("scratch/v1.einmo"), forged_v1).unwrap();
    let shown = suite.run(&["show", "scratch/v1.einmo"]);
    assert_eq!(shown.code, 0, "KNOWN LIMIT of version 1: {}", shown.err);
    assert!(shown.out.contains("stage:verified"), "{}", shown.out);

    // The claim stamp, re-labelled the same way — refused.
    let forged = text.replacen(claim, &relabel(claim), 1);
    std::fs::write(suite.path().join("scratch/pq.einmo"), forged).unwrap();
    let shown = suite.run(&["show", "scratch/pq.einmo"]);
    assert_ne!(shown.code, 0, "{}", shown.out);
    assert!(shown.err.contains("stage:verified"), "{}", shown.err);
}

/// "The reviewer's key signed below verified" is about re-labelling. The
/// reviewer's version-1 stamp at `checked` can be re-labelled and is
/// reported; their post-quantum stamp beside it signs its stage name,
/// cannot be, and is not — it used to be reported in words untrue of it.
#[test]
fn only_a_stamp_that_can_be_relabelled_is_reported_below_verified() {
    let reviewer = "a long phrase only the reviewer knows";
    let suite = checked_by(reviewer);
    let ran = suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        reviewer,
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_str(ran.out.trim()).unwrap();
    let name = report["signer"].as_str().unwrap().to_string();
    // The reviewer's version-1 key, from their own `stage:checked` stamp.
    let text = std::fs::read_to_string(suite.path().join("checked/a.txt.einmo")).unwrap();
    let legacy = text
        .lines()
        .filter(|line| line.contains("\"key\":\"stage:checked\"") && line.contains("prior-bytes"))
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .flat_map(|value| find_pubkeys(&value))
        .next()
        .unwrap();
    assert_eq!(legacy.len(), 64);
    std::fs::write(
        suite.path().join("einmo.toml"),
        format!("[signing]\nreviewer_key_prefix = [\"{legacy}\", \"{name}\"]\n"),
    )
    .unwrap();
    let gate = suite.run(&["verify", ".", "--level", "checked"]);
    assert_ne!(gate.code, 0, "{}", gate.out);
    let text = format!("{}{}", gate.out, gate.err);
    // One report per artifact: the version-1 stamp's, by that key's name.
    let reports = text.matches("signed at stage:checked").count();
    let artifacts = std::fs::read_dir(suite.path().join("checked"))
        .unwrap()
        .count();
    assert_eq!(reports, artifacts, "{text}");
    assert!(text.contains(&legacy[..16]), "{text}");
    assert!(!text.contains(&name[..16]), "{text}");
}

/// A restamped artifact goes on through the pipeline: promotion carries
/// the post-quantum stamp forward, and the reviewer can restamp `verified`
/// with the verified gate still passing.
#[test]
fn a_restamped_artifact_promotes_and_the_reviewer_can_restamp_verified() {
    let reviewer = "a long phrase only the reviewer knows";
    let suite = checked_by("the checker's passphrase");
    suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        "the checker's passphrase",
    ]);
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        reviewer,
    ]);
    let census = suite.ok(&["census", ".", "--json"]);
    let key = census
        .out
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .flat_map(|value| find_pubkeys(&value))
        .next_back()
        .unwrap();
    assert_eq!(key.len(), 64, "the reviewer's version-1 key");
    std::fs::write(
        suite.path().join("einmo.toml"),
        format!("[signing]\nreviewer_key_prefix = \"{key}\"\n"),
    )
    .unwrap();
    suite.ok(&["verify", ".", "--level", "verified"]);

    let ran = suite.ok(&["restamp", ".", "verified", "--passphrase", reviewer]);
    assert!(
        ran.out.contains("restamped 2 artifact(s) at verified"),
        "{}",
        ran.out
    );
    // Found by review: at verified it says what is there before it signs,
    // because a relabelled version-1 stamp looks like an attestation.
    for said in [
        "about to re-attest",
        "(2 at verified)",
        "  a.txt.einmo\n",
        "  b.txt.einmo\n",
        "stop now",
    ] {
        assert!(ran.err.contains(said), "{said:?} not in:\n{}", ran.err);
    }
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 0, "{}\n{}", gate.out, gate.err);
    let shown = suite.ok(&["show", "verified/a.txt.einmo"]);
    assert_eq!(shown.out.matches(&format!("suite={PQ_SUITE}")).count(), 2);
}

/// The empty passphrase is the computer key under the new suite as well:
/// restamp says so, and such a stamp at `verified` fails the gate as the
/// version-1 one does.
#[test]
fn restamping_with_the_empty_passphrase_is_still_the_computer_key() {
    let suite = Suite::at_checked();
    let ran = suite.ok(&["restamp", ".", "checked", "--passphrase", ""]);
    assert!(ran.out.contains("restamped 2 artifact(s)"), "{}", ran.out);
    assert!(ran.out.contains("the computer key"), "{}", ran.out);
    let shown = suite.ok(&["show", "checked/a.txt.einmo"]);
    let claim_line = shown
        .out
        .lines()
        .find(|line| line.contains(PQ_SUITE))
        .unwrap();
    assert!(claim_line.contains("the computer key"), "{claim_line}");

    // The census counts it as a key anyone has, not as an unknown signer.
    let census = suite.ok(&["census", "."]);
    let checked = census.out.split("\nchecked:").nth(1).unwrap();
    let checked = checked.split("\nverified:").next().unwrap();
    assert!(
        checked.contains("2 of 2 signed only by publicly known keys"),
        "{}",
        census.out
    );
    assert!(!checked.contains("unknown"), "{}", census.out);
}

/// A required post-quantum minimum makes promotions stamp under it without
/// being asked: otherwise every promotion would fail the gate at once.
#[test]
fn a_post_quantum_minimum_makes_promotions_add_the_stamp() {
    let suite = Suite::at_output();
    std::fs::write(
        suite.path().join("einmo.toml"),
        format!("[crypto]\nminimum_suite = \"{PQ_SUITE}\"\n"),
    )
    .unwrap();
    suite.ok(&["restamp", ".", "output", "--passphrase", ""]);
    let ran = suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "the checker's passphrase",
    ]);
    assert!(
        ran.out.contains("post-quantum stamp added to 2"),
        "{}",
        ran.out
    );
    suite.ok(&["verify", ".", "--level", "checked"]);
}

/// The work file attests nothing and cannot be restamped.
#[test]
fn restamp_refuses_the_generation_stage() {
    let suite = Suite::at_output();
    let ran = suite.run(&["restamp", ".", "generated", "--passphrase", ""]);
    assert_eq!(ran.code, 1);
    assert!(ran.err.contains("work file"), "{}", ran.err);
}

/// The upgrade, enforced. Name the reviewer by their post-quantum key and
/// the verified gate fails on an artifact that carries only their
/// version-1 attestation, and passes once they have restamped it.
#[test]
fn naming_the_reviewers_post_quantum_key_makes_the_gate_require_it() {
    let reviewer = "a long phrase only the reviewer knows";
    let suite = checked_by("the checker's passphrase");
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        reviewer,
    ]);
    // Restamp one case, to learn the reviewer's post-quantum key.
    let ran = suite.ok(&[
        "restamp",
        ".",
        "verified",
        "a.txt",
        "--passphrase",
        reviewer,
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_str(ran.out.trim()).unwrap();
    let key = report["pubkey"].as_str().unwrap();
    assert_eq!(key.len(), 3968);
    // Named by the hash of the whole key, never by its leading bytes.
    let name = report["signer"].as_str().unwrap();
    assert_eq!(name.len(), 64);
    assert!(!key.starts_with(name));
    std::fs::write(
        suite.path().join("einmo.toml"),
        format!("[signing]\nreviewer_key_prefix = \"{name}\"\n"),
    )
    .unwrap();

    // b.txt has only the version-1 attestation.
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(gate.err.contains("b.txt"), "{}", gate.err);
    assert!(!gate.err.contains("a.txt"), "{}", gate.err);

    suite.ok(&["restamp", ".", "verified", "--passphrase", reviewer]);
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 0, "{}\n{}", gate.out, gate.err);
}
/// (The maintainer's decision of 2026-12-30.) `reviewer_key_prefix` may
/// list the reviewer's key under each suite, so the one `einmo.toml` is
/// right before the migration, during it, and after `minimum_suite` is set.
#[test]
fn one_einmo_toml_names_the_reviewer_through_a_migration() {
    let reviewer = "a long phrase only the reviewer knows";
    let suite = checked_by("the checker's passphrase");
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        reviewer,
    ]);
    let census = suite.ok(&["census", ".", "--json"]);
    let legacy = census
        .out
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .flat_map(|value| find_pubkeys(&value))
        .next_back()
        .unwrap();
    // Learn the post-quantum name from one restamped case.
    let ran = suite.ok(&[
        "restamp",
        ".",
        "verified",
        "a.txt",
        "--passphrase",
        reviewer,
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_str(ran.out.trim()).unwrap();
    let name = report["signer"].as_str().unwrap().to_string();
    let config = |minimum: &str| {
        std::fs::write(
            suite.path().join("einmo.toml"),
            format!("[signing]\nreviewer_key_prefix = [\"{legacy}\", \"{name}\"]\n{minimum}"),
        )
        .unwrap();
    };
    let gate = || suite.run(&["verify", ".", "--level", "verified"]);

    // During: one case restamped, one not; no minimum yet. Both are the
    // reviewer's.
    config("");
    let during = gate();
    assert_eq!(during.code, 0, "{}\n{}", during.out, during.err);
    let census = suite.ok(&["census", "."]);
    assert!(
        census.out.contains(&format!("{legacy} or {name}")),
        "{}",
        census.out
    );

    // The minimum is set before the migration is finished: the case with
    // only a version-1 attestation is named, the other is not.
    suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        "the checker's passphrase",
    ]);
    let minimum = format!("\n[crypto]\nminimum_suite = \"{PQ_SUITE}\"\n");
    config(&minimum);
    let early = gate();
    assert_eq!(early.code, 1, "{}\n{}", early.out, early.err);
    assert!(
        early
            .err
            .contains("b.txt.einmo: expected reviewer is absent"),
        "{}",
        early.err
    );
    assert!(
        !early.err.contains("a.txt.einmo: expected reviewer"),
        "{}",
        early.err
    );

    // After: everything restamped; the same file.
    suite.ok(&["restamp", ".", "verified", "--passphrase", reviewer]);
    let after = gate();
    assert_eq!(after.code, 0, "{}\n{}", after.out, after.err);
}

/// `[crypto] minimum_suite` makes the suite part of the requirement: a
/// version-1 attestation no longer counts, even from the very key that is
/// named. (See also `one_einmo_toml_names_the_reviewer_through_a_migration`.) (Without it, a version-1 key that shared the named prefix would
/// satisfy a requirement meant for the post-quantum key.)
#[test]
fn minimum_suite_refuses_a_reviewer_attestation_under_an_older_suite() {
    let reviewer = "a long phrase only the reviewer knows";
    let suite = checked_by("the checker's passphrase");
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        reviewer,
    ]);
    let census = suite.ok(&["census", ".", "--json"]);
    let legacy_key = census
        .out
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .flat_map(|value| find_pubkeys(&value))
        .next_back()
        .unwrap();
    let config = |key: &str| {
        std::fs::write(
            suite.path().join("einmo.toml"),
            format!(
                "[signing]\nreviewer_key_prefix = \"{key}\"\n\n[crypto]\nminimum_suite = \"{PQ_SUITE}\"\n"
            ),
        )
        .unwrap();
    };

    // The lower stages are brought forward first, so that what the gate
    // reports is the reviewer's stamp alone.
    suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        "the checker's passphrase",
    ]);

    // The named key did sign — under version 1. That is not enough.
    config(&legacy_key);
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(gate.err.contains("under an accepted suite"), "{}", gate.err);

    // Restamped, and named by the post-quantum key: it passes.
    let ran = suite.ok(&[
        "restamp",
        ".",
        "verified",
        "--passphrase",
        reviewer,
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_str(ran.out.trim()).unwrap();
    config(report["signer"].as_str().unwrap());
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 0, "{}\n{}", gate.out, gate.err);
}

/// A suite einmo does not know, named in `einmo.toml`, is an error — not a
/// requirement silently dropped.
#[test]
fn an_unknown_minimum_suite_is_a_configuration_error() {
    let suite = Suite::at_output();
    std::fs::write(
        suite.path().join("einmo.toml"),
        "[crypto]\nminimum_suite = \"mldsa87-v9\"\n",
    )
    .unwrap();
    let ran = suite.run(&["verify", ".", "--level", "output", "--command", "cat"]);
    assert_ne!(ran.code, 0, "{}", ran.out);
    assert!(ran.err.contains("minimum_suite"), "{}", ran.err);
    assert!(ran.err.contains("unknown signature suite"), "{}", ran.err);
}

/// `promote --post-quantum` makes both stamps from one passphrase entry:
/// the result is what `promote` then `restamp` gives.
#[test]
fn promote_with_post_quantum_makes_both_stamps() {
    let suite = Suite::at_output();
    let ran = suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "the checker's passphrase",
        "--post-quantum",
    ]);
    assert!(
        ran.out.contains("promoted 2 file(s) output to checked"),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("post-quantum stamp added to 2 artifact(s) at checked"),
        "{}",
        ran.out
    );
    let shown = suite.ok(&["show", "checked/b.txt.einmo"]);
    let checked: Vec<&str> = shown
        .out
        .lines()
        .filter(|line| line.trim_start().starts_with("stage:checked"))
        .collect();
    assert_eq!(checked.len(), 2, "{}", shown.out);
    assert!(!checked[0].contains("suite="), "{}", checked[0]);
    assert!(
        checked[1].contains(&format!("suite={PQ_SUITE}")),
        "{}",
        checked[1]
    );
    suite.ok(&["verify", ".", "--level", "checked"]);

    // Nothing left for restamp to do.
    let again = suite.ok(&[
        "restamp",
        ".",
        "checked",
        "--passphrase",
        "the checker's passphrase",
    ]);
    assert!(
        again.out.contains("restamped 0 artifact(s)"),
        "{}",
        again.out
    );
}

/// `[signing] also_stamp_suite` makes every promotion add the second
/// stamp without being asked each time; naming the suite promotions
/// already use, or one einmo does not know, is a configuration error.
#[test]
fn also_stamp_suite_makes_every_promotion_add_the_post_quantum_stamp() {
    let suite = Suite::at_output();
    let toml = suite.path().join("einmo.toml");
    std::fs::write(
        &toml,
        format!("[signing]\nalso_stamp_suite = \"{PQ_SUITE}\"\n"),
    )
    .unwrap();
    let ran = suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "the checker's passphrase",
    ]);
    assert!(
        ran.out
            .contains("post-quantum stamp added to 2 artifact(s) at checked"),
        "{}",
        ran.out
    );
    let shown = suite.ok(&["show", "checked/a.txt.einmo"]);
    assert!(
        shown.out.contains(&format!("suite={PQ_SUITE}")),
        "{}",
        shown.out
    );

    for (value, expected) in [
        ("ed25519-argon2id-v1", "already stamps"),
        ("mldsa87-v9", "unknown signature suite"),
    ] {
        std::fs::write(
            &toml,
            format!("[signing]\nalso_stamp_suite = \"{value}\"\n"),
        )
        .unwrap();
        let ran = suite.run(&["verify", ".", "--level", "checked"]);
        assert_ne!(ran.code, 0, "{value}: {}", ran.out);
        assert!(ran.err.contains(expected), "{value}: {}", ran.err);
    }
}

/// The whole migration (`EIMP-91` §"Migration"), from the bottom up. With
/// a minimum suite set, each gate fails on artifacts signed only under the
/// older suite and names them; each role holder restamps their own stage;
/// then that gate passes. Nobody can restamp for someone else, and the
/// work file is exempt.
#[test]
fn minimum_suite_is_met_stage_by_stage_by_each_signer_restamping() {
    let reviewer = "a long phrase only the reviewer knows";
    let checker = "the checker's passphrase";
    let suite = checked_by(checker);
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        reviewer,
    ]);
    // The reviewer restamps, which also tells us their post-quantum key.
    let ran = suite.ok(&[
        "restamp",
        ".",
        "verified",
        "--passphrase",
        reviewer,
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_str(ran.out.trim()).unwrap();
    std::fs::write(
        suite.path().join("einmo.toml"),
        format!(
            "[signing]\nreviewer_key_prefix = \"{}\"\n\n[crypto]\nminimum_suite = \"{PQ_SUITE}\"\n",
            report["signer"].as_str().unwrap()
        ),
    )
    .unwrap();

    // output: signed by the computer key under version 1 only.
    let gate = suite.run(&["verify", ".", "--level", "output", "--command", "cat"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(
        gate.err.contains("older than the required minimum"),
        "{}",
        gate.err
    );
    assert!(gate.err.contains("output/a.txt.einmo"), "{}", gate.err);
    assert!(gate.err.contains("einmo restamp"), "{}", gate.err);
    assert!(
        !gate.err.contains("generated/"),
        "the work file is exempt: {}",
        gate.err
    );
    suite.ok(&["restamp", ".", "output", "--passphrase", ""]);
    suite.ok(&["verify", ".", "--level", "output", "--command", "cat"]);

    // The census says what is left, stage by stage.
    let census = suite.ok(&["census", "."]);
    let after_checked = census.out.split("\nchecked:").nth(1).unwrap();
    let checked_part = after_checked.split("\nverified:").next().unwrap();
    assert!(
        checked_part
            .contains("2 with no post-quantum stamp of this stage (restamp needed): a.txt, b.txt"),
        "{}",
        census.out
    );
    assert_eq!(
        census.out.matches("restamp needed").count(),
        1,
        "{}",
        census.out
    );

    // checked: the reviewer cannot bring it forward — they did not sign it.
    let gate = suite.run(&["verify", ".", "--level", "checked"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(gate.err.contains("checked/a.txt.einmo"), "{}", gate.err);
    let ran = suite.ok(&["restamp", ".", "checked", "--passphrase", reviewer]);
    assert!(ran.out.contains("restamped 0 artifact(s)"), "{}", ran.out);
    assert_eq!(suite.run(&["verify", ".", "--level", "checked"]).code, 1);
    suite.ok(&["restamp", ".", "checked", "--passphrase", checker]);
    suite.ok(&["verify", ".", "--level", "checked"]);

    // verified: already restamped by the reviewer above.
    suite.ok(&["verify", ".", "--level", "verified"]);
}

// ---- EIMP-12 prototype: delegations, claims, identified signers ----

const REVIEWER: &str = "a long phrase only the reviewer knows";
const AGENT: &str = "the agent's own key, kept by its harness";

const CLAIM: &str = r#"specification = "spec.md"
not_checked = "nothing: both outputs were compared with the specification line by line"

[[case]]
id = "a.txt"
verdict = "correct"
basis = "spec"
reference = "spec.md#echo"
statement = "The output is the input, as the specification says of echo."

[[case]]
id = "b.txt"
verdict = "correct-with-note"
basis = "reasoning"
statement = "The output is the input. No section of the specification names this case."
"#;

impl Suite {
    fn key_of_passphrase(&self, passphrase: &str) -> String {
        let ran = self.run_with_stdin(&["agent-key"], &format!("{passphrase}\n"));
        assert_eq!(ran.code, 0, "{}", ran.err);
        ran.out.trim().to_string()
    }

    /// At output, with the reviewer named, identified signers required, a
    /// specification and a claim file in place. Returns the agent's key.
    fn with_identified_signers() -> (Suite, String) {
        let suite = Suite::at_output();
        let reviewer = suite.key_of_passphrase(REVIEWER);
        std::fs::write(
            suite.path().join("einmo.toml"),
            format!(
                "[signing]\nreviewer_key_prefix = \"{reviewer}\"\n\n[agents]\nrequire_identified = true\n"
            ),
        )
        .unwrap();
        std::fs::write(suite.path().join("spec.md"), "# echo\n").unwrap();
        std::fs::write(suite.path().join("claim.toml"), CLAIM).unwrap();
        let agent = suite.key_of_passphrase(AGENT);
        (suite, agent)
    }

    fn delegate(&self, name: &str, agent: &str, from: &str, until: &str) -> Ran {
        self.run(&[
            "delegate",
            ".",
            "--name",
            name,
            "--agent-key",
            agent,
            "--label",
            "coding agent, CI runner",
            "--may",
            "output>checked",
            "--valid-from",
            from,
            "--valid-until",
            until,
            "--passphrase",
            REVIEWER,
        ])
    }

    fn agent_promotes(&self, extra: &[&str]) -> Ran {
        let mut args = vec![
            "promote",
            "output",
            "to",
            "checked",
            ".",
            "--passphrase",
            AGENT,
        ];
        args.extend_from_slice(extra);
        self.run(&args)
    }
}

/// Found by review (on the human-presence branch, and true here): a
/// delegation is signed by the reviewer's key, and relabelled
/// `stage:verified` it must not stand as a case the reviewer attested.
#[test]
fn a_delegation_filed_under_verified_is_not_a_test_case() {
    let (suite, agent) = Suite::with_identified_signers();
    let delegated = suite.delegate("ci", &agent, "2026-01-01", "2999-01-01");
    assert_eq!(delegated.code, 0, "{}", delegated.err);
    let record = std::fs::read_to_string(suite.path().join("einmo.agents/ci.einmo")).unwrap();
    let relabelled = record.replace("\"stage:delegation\"", "\"stage:verified\"");
    assert_ne!(relabelled, record);
    let planted = suite.path().join("verified/einmo.agents/ci.einmo");
    std::fs::create_dir_all(planted.parent().unwrap()).unwrap();
    std::fs::write(&planted, relabelled).unwrap();
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(
        gate.err
            .contains("is where einmo keeps its own signed records"),
        "{}",
        gate.err
    );
}

/// (The maintainer's decision of 2026-12-30.) Found by review: a
/// revocation was lifted by moving its file away. Now the roster says it
/// was revoked, and nothing the agent signs counts.
#[test]
fn deleting_a_revocation_does_not_bring_the_delegation_back() {
    let (suite, agent) = Suite::with_identified_signers();
    assert_eq!(
        suite
            .delegate("ci", &agent, "2026-01-01", "2999-01-01")
            .code,
        0
    );
    let listed = suite.ok(&["delegations", "."]);
    assert!(
        listed.out.contains("roster 1, signed by the reviewer"),
        "{}",
        listed.out
    );
    suite.ok(&["undelegate", ".", "--name", "ci", "--passphrase", REVIEWER]);
    std::fs::remove_file(suite.path().join("einmo.agents/ci.revoked.einmo")).unwrap();

    let listed = suite.ok(&["delegations", "."]);
    assert!(
        listed
            .out
            .contains("was revoked, the roster says, and its revocation is missing"),
        "{}",
        listed.out
    );
    let late = suite.agent_promotes(&["--claim", "claim.toml"]);
    assert_ne!(late.code, 0, "{}", late.out);
    assert!(!suite.exists("checked/a.txt.einmo"));
    // And without the roster, nothing counts either.
    std::fs::remove_file(suite.path().join("einmo.agents/roster.einmo")).unwrap();
    let late = suite.agent_promotes(&["--claim", "claim.toml"]);
    assert_ne!(late.code, 0, "{}", late.out);
    assert!(!suite.exists("checked/a.txt.einmo"));
}

/// The whole exchange: the reviewer delegates; the agent promotes with its
/// claim; the claim is shown beside the result and the gate passes; the
/// agent cannot attest; revoking leaves what was signed standing and
/// refuses anything new; the reviewer flags one case and attests the other,
/// and the claim is under the reviewer's signature.
#[test]
fn an_agent_promotes_under_a_delegation_with_a_claim_the_reviewer_signs_over() {
    let (suite, agent) = Suite::with_identified_signers();

    // No delegation yet: the agent's key is nobody's.
    let early = suite.agent_promotes(&["--claim", "claim.toml"]);
    assert_ne!(early.code, 0);
    assert!(
        early.err.contains("requires identified signers"),
        "{}",
        early.err
    );
    assert!(!suite.exists("checked/a.txt.einmo"));

    let delegated = suite.delegate("ci", &agent, "2026-01-01", "2999-01-01");
    assert_eq!(delegated.code, 0, "{}", delegated.err);
    assert!(
        delegated
            .err
            .contains("You are about to answer for the key"),
        "{}",
        delegated.err
    );
    assert!(
        !delegated.err.contains("does not count"),
        "{}",
        delegated.err
    );
    let listed = suite.ok(&["delegations", "."]);
    assert!(
        listed.out.contains(&format!("ci: key {agent}")),
        "{}",
        listed.out
    );
    assert!(listed.out.contains("may output>checked"), "{}", listed.out);

    // The claim is owed, complete, and in form — each refusal names what
    // is wrong, and nothing is signed.
    let none = suite.agent_promotes(&[]);
    assert!(none.err.contains("--claim"), "{}", none.err);
    let write_claim = |text: &str| std::fs::write(suite.path().join("bad.toml"), text).unwrap();
    for (from, to, word) in [
        ("id = \"b.txt\"", "id = \"c.txt\"", "no entry for b.txt"),
        (
            "verdict = \"correct\"\n",
            "verdict = \"probably\"\n",
            "\"a.txt\"",
        ),
        ("spec.md#echo", "missing.md#echo", "missing.md"),
        (
            "nothing: both outputs were compared with the specification line by line",
            " ",
            "not_checked",
        ),
    ] {
        write_claim(&CLAIM.replacen(from, to, 1));
        let refused = suite.agent_promotes(&["--claim", "bad.toml"]);
        assert_ne!(refused.code, 0, "{from}");
        assert!(refused.err.contains(word), "{from}: {}", refused.err);
        assert!(!suite.exists("checked/a.txt.einmo"), "{from}");
    }

    let promoted = suite.agent_promotes(&["--claim", "claim.toml"]);
    assert_eq!(promoted.code, 0, "{}", promoted.err);
    assert!(
        promoted.out.contains("promoted 2 file(s)"),
        "{}",
        promoted.out
    );

    // Beside the result: what the agent stated, and that it is the agent's.
    let shown = suite.ok(&["show", "checked/a.txt.einmo"]);
    assert!(
        shown
            .out
            .contains(&format!("statement for checked by {}…", &agent[..8])),
        "{}",
        shown.out
    );
    assert!(
        shown.out.contains("| verdict = \"correct\""),
        "{}",
        shown.out
    );
    assert!(
        shown.out.contains("as the specification says of echo"),
        "{}",
        shown.out
    );
    assert!(
        !shown.out.contains("No section of the specification"),
        "only its own entry"
    );
    suite.ok(&["verify", ".", "--level", "checked"]);
    let census = suite.ok(&["census", "."]);
    assert!(census.out.contains("agent "), "{}", census.out);

    // An agent does not attest.
    let attest = suite.run(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        AGENT,
    ]);
    assert_ne!(attest.code, 0);
    assert!(
        attest.err.contains("an agent does not attest at verified"),
        "{}",
        attest.err
    );
    assert!(!suite.exists("verified/a.txt.einmo"));

    // Revoked: what was signed before stands, and nothing new is signed.
    let stranger = suite.run(&[
        "undelegate",
        ".",
        "--name",
        "ci",
        "--passphrase",
        "someone else's phrase",
    ]);
    assert_ne!(stranger.code, 0);
    // Times are whole seconds, and a claim dated in the very second of the
    // revocation is counted as after it: let that second pass.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    suite.ok(&["undelegate", ".", "--name", "ci", "--passphrase", REVIEWER]);
    suite.ok(&["verify", ".", "--level", "checked"]);
    assert!(suite.ok(&["delegations", "."]).out.contains("REVOKED at"));
    let late = suite.agent_promotes(&["--claim", "claim.toml"]);
    assert_ne!(late.code, 0);
    assert!(late.err.contains("was revoked"), "{}", late.err);

    // The reviewer's reply: one case flagged with a reason, the other
    // attested. The next reader of the flagged case finds both the claim
    // and the reply.
    suite.ok(&[
        "flag",
        ".",
        "checked",
        "b.txt",
        "--reason",
        "which section covers this?",
    ]);
    let flagged = suite.ok(&["show", "checked/flagged/b.txt.einmo"]);
    assert!(
        flagged.out.contains("No section of the specification"),
        "{}",
        flagged.out
    );
    assert!(
        flagged.out.contains("which section covers this?"),
        "{}",
        flagged.out
    );
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        REVIEWER,
    ]);
    assert!(suite.exists("verified/a.txt.einmo"));
    assert!(!suite.exists("verified/b.txt.einmo"));

    // The reviewer's signature is over the claim: change the claim in the
    // attested artifact and it no longer verifies.
    let path = suite.path().join("verified/a.txt.einmo");
    let attested = std::fs::read_to_string(&path).unwrap();
    let swapped = attested.replacen(
        "verdict = \\\"correct\\\"",
        "verdict = \\\"correct-with-note\\\"",
        1,
    );
    assert_ne!(swapped, attested, "{attested}");
    std::fs::write(&path, swapped).unwrap();
    let broken = suite.run(&["show", "verified/a.txt.einmo"]);
    assert_ne!(broken.code, 0, "{}", broken.out);
    // And an attestation made over a claim can be told from one made over
    // none: the record is in the file, before the reviewer's stamp.
    let record = attested.find("\"key\":\"statement:checked\"").unwrap();
    let verified = attested.find("\"key\":\"stage:verified\"").unwrap();
    assert!(record < verified);
}

/// With identified signers required, the checked gate names each stamp
/// that is nobody's, and an agent's work dated outside its delegation.
#[test]
fn the_gates_hold_signers_to_who_they_are() {
    // Signed at checked by the key anyone has.
    let (suite, agent) = Suite::with_identified_signers();
    let anonymous = suite.run(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "",
    ]);
    assert_ne!(anonymous.code, 0);
    assert!(
        anonymous.err.contains("requires identified signers"),
        "{}",
        anonymous.err
    );

    // Signed before the requirement was set: the gate says so.
    let config = std::fs::read_to_string(suite.path().join("einmo.toml")).unwrap();
    std::fs::write(
        suite.path().join("einmo.toml"),
        config.replace("require_identified = true", "require_identified = false"),
    )
    .unwrap();
    suite.ok(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "",
    ]);
    suite.ok(&["verify", ".", "--level", "checked"]);
    std::fs::write(suite.path().join("einmo.toml"), &config).unwrap();
    let gate = suite.run(&["verify", ".", "--level", "checked"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(
        gate.err.contains("a key anyone can sign with"),
        "{}",
        gate.err
    );

    // An agent's work, then its delegation replaced by one whose window
    // has passed: the claim's signed date is outside it.
    let (suite, agent2) = Suite::with_identified_signers();
    assert_eq!(agent, agent2, "one passphrase, one key");
    assert_eq!(
        suite
            .delegate("ci", &agent, "2026-01-01", "2999-01-01")
            .code,
        0
    );
    assert_eq!(suite.agent_promotes(&["--claim", "claim.toml"]).code, 0);
    suite.ok(&["verify", ".", "--level", "checked"]);
    std::fs::rename(
        suite.path().join("einmo.agents/ci.einmo"),
        suite.path().join("ci.einmo.kept"),
    )
    .unwrap();
    let gate = suite.run(&["verify", ".", "--level", "checked"]);
    assert_eq!(gate.code, 1);
    assert!(
        gate.err.contains("not a delegated agent's key"),
        "{}",
        gate.err
    );
    assert_eq!(
        suite
            .delegate("ci", &agent, "2020-01-01", "2021-01-01")
            .code,
        0
    );
    let gate = suite.run(&["verify", ".", "--level", "checked"]);
    assert_eq!(gate.code, 1);
    assert!(
        gate.err
            .contains("outside the window of its delegation \"ci\""),
        "{}",
        gate.err
    );
    let again = suite.agent_promotes(&["--claim", "claim.toml"]);
    assert!(again.err.contains("outside the window"), "{}", again.err);

    // A delegation somebody else signed does not count, and is not silent.
    let ran = suite.run(&[
        "delegate",
        ".",
        "--name",
        "mine",
        "--agent-key",
        &agent,
        "--label",
        "self-made",
        "--may",
        "output>checked",
        "--valid-from",
        "2026-01-01",
        "--valid-until",
        "2999-01-01",
        "--passphrase",
        "the agent, delegating to itself",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.err.contains("does not count yet"), "{}", ran.err);
    let gate = suite.run(&["verify", ".", "--level", "checked"]);
    assert!(
        gate.err.contains("not this suite's configured reviewer"),
        "{}",
        gate.err
    );
    assert!(
        suite
            .ok(&["delegations", "."])
            .out
            .contains("DOES NOT COUNT")
    );

    // Never to verified, whoever signs the delegation.
    let ran = suite.run(&[
        "delegate",
        ".",
        "--name",
        "attest",
        "--agent-key",
        &agent,
        "--label",
        "x",
        "--may",
        "checked>verified",
        "--valid-from",
        "2026-01-01",
        "--valid-until",
        "2999-01-01",
        "--passphrase",
        REVIEWER,
    ]);
    assert_ne!(ran.code, 0);
    assert!(ran.err.contains("cannot be delegated"), "{}", ran.err);
    assert!(!suite.exists("einmo.agents/attest.einmo"));
}

/// A claim is somebody's statement: it is not taken from the key anyone
/// has, nor on any promotion but the one that says "correct".
#[test]
fn a_claim_goes_only_with_a_checked_promotion_by_a_key_of_ones_own() {
    let suite = Suite::at_output();
    std::fs::write(suite.path().join("spec.md"), "# echo\n").unwrap();
    std::fs::write(suite.path().join("claim.toml"), CLAIM).unwrap();
    let anonymous = suite.run(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        "",
        "--claim",
        "claim.toml",
    ]);
    assert_ne!(anonymous.code, 0);
    assert!(anonymous.err.contains("anyone can"), "{}", anonymous.err);
    assert!(!suite.exists("checked/a.txt.einmo"));
    // No delegations, no requirement: any key of one's own may still state
    // its claim, and the gates ask nothing more than before.
    let own = suite.run(&[
        "promote",
        "output",
        "to",
        "checked",
        ".",
        "--passphrase",
        AGENT,
        "--claim",
        "claim.toml",
    ]);
    assert_eq!(own.code, 0, "{}", own.err);
    suite.ok(&["verify", ".", "--level", "checked"]);
    let wrong = suite.run(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        REVIEWER,
        "--claim",
        "claim.toml",
    ]);
    assert_ne!(wrong.code, 0);
    assert!(
        wrong.err.contains("--claim goes with `output to checked`"),
        "{}",
        wrong.err
    );
    let nobody = suite.run_with_stdin(&["agent-key"], "\n");
    assert_ne!(nobody.code, 0);
}

/// Both prototype settings on at once (the review's R9): with identified
/// signers required, the reviewer's own post-quantum stamp at `verified`
/// is the reviewer's only once `reviewer_key_prefix` lists their
/// post-quantum name beside their version-1 key. Until then nothing says
/// whose that key is, and the gate refuses it as it refuses any other.
#[test]
fn the_reviewers_post_quantum_stamp_is_theirs_once_their_name_is_listed() {
    let suite = Suite::at_checked();
    let reviewer = suite.key_of_passphrase(REVIEWER);
    suite.ok(&[
        "promote",
        "checked",
        "to",
        "verified",
        ".",
        "--passphrase",
        REVIEWER,
    ]);
    let ran = suite.ok(&[
        "restamp",
        ".",
        "verified",
        "--passphrase",
        REVIEWER,
        "--json",
    ]);
    let report: serde_json::Value = serde_json::from_str(ran.out.trim()).unwrap();
    let name = report["signer"].as_str().unwrap().to_string();
    let config = |names: &str| {
        std::fs::write(
            suite.path().join("einmo.toml"),
            format!(
                "[signing]\nreviewer_key_prefix = [{names}]\n\n[agents]\nrequire_identified = true\n"
            ),
        )
        .unwrap();
    };
    let gate = || suite.run(&["verify", ".", "--level", "verified"]);

    config(&format!("\"{reviewer}\""));
    let unlisted = gate();
    assert_eq!(unlisted.code, 1, "{}\n{}", unlisted.out, unlisted.err);
    assert!(
        unlisted.err.contains("or the reviewer's"),
        "{}",
        unlisted.err
    );

    config(&format!("\"{reviewer}\", \"{name}\""));
    let listed = gate();
    assert_eq!(listed.code, 0, "{}\n{}", listed.out, listed.err);
}

/// At verified an agent's key is never a person's, even beside the
/// reviewer's own attestation; and with identified signers required, nor
/// is a key einmo knows nothing about.
#[test]
fn the_verified_gate_refuses_an_agents_key_and_on_request_an_unknown_one() {
    let suite = Suite::at_checked();
    let reviewer = suite.key_of_passphrase(REVIEWER);
    let agent = suite.key_of_passphrase(AGENT);
    let config = format!("[signing]\nreviewer_key_prefix = \"{reviewer}\"\n");
    std::fs::write(suite.path().join("einmo.toml"), &config).unwrap();
    for passphrase in [AGENT, REVIEWER] {
        suite.ok(&[
            "promote",
            "checked",
            "to",
            "verified",
            ".",
            "--passphrase",
            passphrase,
        ]);
    }
    // Nothing says whose the second key is, and nothing asks.
    suite.ok(&["verify", ".", "--level", "verified"]);

    // Asked: it is nobody's.
    std::fs::write(
        suite.path().join("einmo.toml"),
        format!("{config}\n[agents]\nrequire_identified = true\n"),
    )
    .unwrap();
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(gate.err.contains("or the reviewer's"), "{}", gate.err);

    // Not asked, but the reviewer has since said the key is an agent's.
    std::fs::write(suite.path().join("einmo.toml"), &config).unwrap();
    assert_eq!(
        suite
            .delegate("ci", &agent, "2026-01-01", "2999-01-01")
            .code,
        0
    );
    let gate = suite.run(&["verify", ".", "--level", "verified"]);
    assert_eq!(gate.code, 1, "{}\n{}", gate.out, gate.err);
    assert!(
        gate.err.contains("an agent does not attest at verified"),
        "{}",
        gate.err
    );
    assert!(
        gate.err.contains("verified/a.txt") || gate.err.contains("a.txt"),
        "{}",
        gate.err
    );
}

/// Every file under `root`, by path, with its bytes.
fn tree(root: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// (`EIMP-22` §S.10, prototype.) A what-if run answers "what would the
/// results become" — for one case on another input, or for every case
/// under another evaluator — and leaves every file of the suite as it was:
/// inputs, the work file, and everything signed.
#[test]
fn a_what_if_run_shows_what_would_change_and_changes_nothing_in_the_suite() {
    let suite = Suite::at_checked();
    let elsewhere = tempfile::tempdir().unwrap();
    let variant = elsewhere.path().join("variant.txt");
    std::fs::write(&variant, "uno\n").unwrap();
    let before = tree(suite.path());

    // One case, on another input.
    let out = elsewhere.path().join("one");
    let ran = suite.ok(&[
        "what-if",
        ".",
        "--command",
        "cat",
        "--case",
        "a.txt",
        "--input",
        variant.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(ran.out.contains("against checked"), "{}", ran.out);
    assert!(
        ran.out.contains("-one") && ran.out.contains("+uno"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("1 moved"), "{}", ran.out);
    assert!(ran.out.contains("not part of the suite"), "{}", ran.out);
    // Only the case asked about is reported.
    assert!(!ran.out.contains("b.txt"), "{}", ran.out);

    // Every case, under another evaluator.
    let out = elsewhere.path().join("all");
    let ran = suite.ok(&[
        "what-if",
        ".",
        "--command",
        "tr a-z A-Z",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        ran.out.contains("0 same, 2 moved, 0 new, 0 gone"),
        "{}",
        ran.out
    );

    // The same evaluator: nothing moves.
    let out = elsewhere.path().join("same");
    let ran = suite.ok(&[
        "what-if",
        ".",
        "--command",
        "cat",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        ran.out.contains("2 same, 0 moved, 0 new, 0 gone"),
        "{}",
        ran.out
    );

    assert!(
        tree(suite.path()) == before,
        "a what-if run changed the suite"
    );
}

/// What a what-if run leaves behind is not a suite: nothing can be
/// promoted from it. And it says what it ran on, the same way each time.
#[test]
fn a_what_if_result_cannot_be_promoted_and_names_what_it_ran_on() {
    let suite = Suite::at_output();
    let elsewhere = tempfile::tempdir().unwrap();
    let variant = elsewhere.path().join("variant.txt");
    std::fs::write(&variant, "uno\n").unwrap();
    let run = |out: &str| {
        let out = elsewhere.path().join(out);
        let ran = suite.ok(&[
            "what-if",
            ".",
            "--command",
            "cat",
            "--case",
            "a.txt",
            "--input",
            variant.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ]);
        let named: Vec<String> = ran
            .out
            .lines()
            .filter(|line| line.starts_with("  input sha256 ") || line.starts_with("  command "))
            .map(str::to_string)
            .collect();
        (out, named)
    };
    let (first, named) = run("first");
    let (_, again) = run("again");
    assert_eq!(named.len(), 2, "{named:?}");
    assert_eq!(named, again);

    let promoted = suite.run(&[
        "promote",
        "generated",
        "to",
        "output",
        first.to_str().unwrap(),
        "--passphrase",
        "",
    ]);
    assert_ne!(promoted.code, 0, "{}", promoted.out);
    assert!(first.join("results/a.txt.einmo").exists());
}

/// A what-if run is refused where it could touch the suite or would be
/// ambiguous, before anything is run.
#[test]
fn a_what_if_run_is_refused_inside_the_suite_or_half_named() {
    let suite = Suite::at_output();
    let before = tree(suite.path());
    let inside = suite.run(&["what-if", ".", "--command", "cat", "--out", "scratch"]);
    assert_ne!(inside.code, 0);
    assert!(inside.err.contains("outside the suite"), "{}", inside.err);

    let elsewhere = tempfile::tempdir().unwrap();
    let out = elsewhere.path().join("o");
    let half = suite.run(&[
        "what-if",
        ".",
        "--command",
        "cat",
        "--case",
        "a.txt",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_ne!(half.code, 0);

    let unknown = suite.run(&[
        "what-if",
        ".",
        "--command",
        "cat",
        "--case",
        "nope.txt",
        "--input",
        "input/a.txt",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_ne!(unknown.code, 0);
    assert!(unknown.err.contains("nope.txt"), "{}", unknown.err);
    assert!(tree(suite.path()) == before);
}

/// Found by review: ways a what-if run could write into the suite, or
/// delete from it, while saying it had only read it.
#[test]
fn a_what_if_run_cannot_be_pointed_into_the_suite_by_a_link_or_a_refusal() {
    let suite = Suite::at_checked();
    let elsewhere = tempfile::tempdir().unwrap();
    // `verified/` is a link to a directory elsewhere (a stage directory
    // may be one); that directory is the suite's verified stage.
    let linked = elsewhere.path().join("the-verified-stage");
    std::fs::create_dir(&linked).unwrap();
    let _ = std::fs::remove_dir(suite.path().join("verified"));
    std::os::unix::fs::symlink(&linked, suite.path().join("verified")).unwrap();
    std::fs::create_dir(suite.path().join("notes")).unwrap();
    let before = tree(suite.path());
    let dirs = |root: &Path| {
        let mut found = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    found.push(path.clone());
                    pending.push(path);
                }
            }
        }
        found.sort();
        found
    };
    let dirs_before = dirs(suite.path());

    for out in [
        linked.to_str().unwrap(),
        linked.join("deeper").to_str().unwrap(),
        "notes",
        "x/y/z",
        "input/new",
    ] {
        let ran = suite.run(&["what-if", ".", "--command", "cat", "--out", out]);
        assert_ne!(ran.code, 0, "--out {out}: {}", ran.out);
        assert!(
            ran.err.contains("Nothing was run"),
            "--out {out}: {}",
            ran.err
        );
    }
    assert!(tree(suite.path()) == before);
    assert_eq!(
        dirs(suite.path()),
        dirs_before,
        "a refusal made or removed a directory"
    );
    assert!(std::fs::read_dir(&linked).unwrap().next().is_none());

    // The evaluator runs in the copy, not where einmo was started: what it
    // writes by a relative path does not land in the suite.
    let out = elsewhere.path().join("cwd");
    suite.ok(&[
        "what-if",
        ".",
        "--command",
        "echo planted > input/planted.txt; echo planted > planted-here.txt; cat",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        tree(suite.path()) == before,
        "the evaluator wrote into the suite"
    );
}

/// Found by review: the report could be wrong or silent. A held file that
/// cannot be read is said to be so; an evaluator that fails is not an
/// ordinary "moved"; a case the suite holds and the run did not produce
/// is reported; the work file is not something to compare with.
#[test]
fn a_what_if_report_says_what_it_could_not_compare_and_what_failed() {
    let elsewhere = tempfile::tempdir().unwrap();
    let out = |name: &str| elsewhere.path().join(name).to_str().unwrap().to_string();

    // The evaluator fails on every case.
    let suite = Suite::at_checked();
    let failing = suite.run(&[
        "what-if",
        ".",
        "--command",
        "exit 3",
        "--out",
        &out("failing"),
    ]);
    assert_ne!(failing.code, 0, "{}", failing.out);
    assert!(failing.out.contains("records an error"), "{}", failing.out);

    // The work file is not a stage to compare with.
    let work = suite.run(&[
        "what-if",
        ".",
        "--command",
        "cat",
        "--against",
        "generated",
        "--out",
        &out("work"),
    ]);
    assert_ne!(work.code, 0);
    assert!(work.err.contains("Nothing was run"), "{}", work.err);

    // A case the suite holds, whose input is gone.
    std::fs::remove_file(suite.path().join("input/b.txt")).unwrap();
    let gone = suite.ok(&["what-if", ".", "--command", "cat", "--out", &out("gone")]);
    assert!(gone.out.contains("- b.txt: gone"), "{}", gone.out);
    assert!(
        gone.out.contains("1 same, 0 moved, 0 new, 1 gone"),
        "{}",
        gone.out
    );

    // What `checked` holds for a case has been altered.
    let suite = Suite::at_checked();
    let artifact = suite.path().join("checked/a.txt.einmo");
    let text = std::fs::read_to_string(&artifact).unwrap();
    std::fs::write(&artifact, text.replacen("one", "onX", 1)).unwrap();
    let altered = suite.run(&["what-if", ".", "--command", "cat", "--out", &out("altered")]);
    assert_ne!(altered.code, 0, "{}", altered.out);
    assert!(
        altered
            .out
            .contains("! a.txt: checked holds a file that cannot be read"),
        "{}",
        altered.out
    );
    assert!(
        altered.out.contains("= b.txt: same as checked"),
        "{}",
        altered.out
    );
}
