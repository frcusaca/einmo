//! The `zweimomo-eval` command: zweimomo's evaluators behind the one interface
//! `einmo generate --command` speaks — source on stdin, value on stdout.
//!
//! The evaluators in [`crate::evaluators`] are Rust-only, so without this a
//! reviewer working through the `einmo` CLI by hand has no command that
//! reproduces the committed baselines:
//!
//! ```text
//! einmo generate suites/python --command 'zweimomo-eval python'
//! ```
//!
//! Everything testable lives in [`run`], which takes its streams as
//! arguments; the binary is a thin wrapper that supplies the real ones.

use std::io::{Read, Write};
use std::process::ExitCode;
use std::str::FromStr;

use einmo::Evaluator;

use crate::evaluators::{BoaEvaluator, Pyo3Evaluator};

/// A language `zweimomo-eval` can evaluate, named as on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// JavaScript, via [`BoaEvaluator`].
    JavaScript,
    /// Python, via [`Pyo3Evaluator`].
    Python,
}

impl Language {
    /// Every accepted command-line name, for the usage message.
    const NAMES: &'static str = "javascript, python";

    /// Evaluate `source` with this language's evaluator.
    fn evaluate(self, source: &str) -> Result<Vec<String>, String> {
        match self {
            Self::JavaScript => BoaEvaluator.evaluate(source),
            Self::Python => Pyo3Evaluator.evaluate(source),
        }
    }
}

impl FromStr for Language {
    type Err = String;

    /// Exact, case-sensitive names only: one spelling per language keeps a
    /// recorded `--command` line unambiguous.
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "javascript" => Ok(Self::JavaScript),
            "python" => Ok(Self::Python),
            other => Err(format!(
                "unknown language `{other}` (expected one of: {})",
                Self::NAMES
            )),
        }
    }
}

/// How one `zweimomo-eval` invocation ended.
///
/// A distinct type rather than a bare [`ExitCode`] because `ExitCode` has no
/// equality check on stable Rust, and the tests need to tell the outcomes
/// apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The source evaluated; its value is on stdout.
    Evaluated,
    /// The evaluator rejected the source; the reason is on stderr.
    EvaluationFailed,
    /// The command line was wrong; usage is on stderr.
    Usage,
}

impl Outcome {
    /// The process exit code: 0 on success, 1 when evaluation failed, 2 for a
    /// usage error. `einmo --command` treats any non-zero code as a failed
    /// case, with stderr as the detail.
    #[must_use = "the exit code is the only report of whether evaluation succeeded"]
    pub fn exit_code(self) -> ExitCode {
        match self {
            Self::Evaluated => ExitCode::SUCCESS,
            Self::EvaluationFailed => ExitCode::FAILURE,
            Self::Usage => ExitCode::from(2),
        }
    }
}

/// Run `zweimomo-eval <language>`: read all of `stdin` as source, evaluate
/// it, and write the value to `stdout`.
///
/// `args` excludes the program name. The value is written **exactly** — no
/// trailing newline — because `einmo --command` records stdout verbatim as
/// the OUTPUT section, and the baselines produced through the Rust
/// [`Evaluator`] impls carry none. On failure nothing is written to `stdout`
/// and the evaluator's message goes to `stderr`.
pub fn run(
    args: &[String],
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Outcome {
    let language = match args {
        [name] => match name.parse::<Language>() {
            Ok(language) => language,
            Err(message) => return usage(stderr, &message),
        },
        _ => return usage(stderr, "expected exactly one argument"),
    };

    let mut source = String::new();
    if let Err(error) = stdin.read_to_string(&mut source) {
        return fail(stderr, &format!("cannot read source from stdin: {error}"));
    }

    match language.evaluate(&source) {
        Ok(chunks) => match stdout
            .write_all(chunks.concat().as_bytes())
            .and_then(|()| stdout.flush())
        {
            Ok(()) => Outcome::Evaluated,
            Err(error) => fail(stderr, &format!("cannot write value to stdout: {error}")),
        },
        Err(message) => fail(stderr, &message),
    }
}

/// Report an evaluation failure. A stderr that cannot be written to is not
/// worth a second error: the exit code still carries the outcome.
fn fail(stderr: &mut dyn Write, message: &str) -> Outcome {
    let _ = writeln!(stderr, "{message}");
    Outcome::EvaluationFailed
}

/// Report a command-line error together with the usage line.
fn usage(stderr: &mut dyn Write, message: &str) -> Outcome {
    let _ = writeln!(
        stderr,
        "zweimomo-eval: {message}\nusage: zweimomo-eval <{}>  (source on stdin, value on stdout)",
        Language::NAMES.replace(", ", "|")
    );
    Outcome::Usage
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drive [`run`] with in-memory streams; returns (outcome, stdout, stderr).
    fn run_with(args: &[&str], source: &[u8]) -> (Outcome, String, String) {
        let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
        let mut stdin = source;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let outcome = run(&args, &mut stdin, &mut stdout, &mut stderr);
        (
            outcome,
            String::from_utf8(stdout).unwrap(),
            String::from_utf8(stderr).unwrap(),
        )
    }

    #[test]
    fn javascript_value_is_written_exactly_with_no_trailing_newline() {
        let (outcome, stdout, stderr) = run_with(&["javascript"], b"1 + 2 * 3");
        assert_eq!(outcome, Outcome::Evaluated);
        assert_eq!(stdout, "7", "stdout becomes the OUTPUT section verbatim");
        assert_eq!(stderr, "");
    }

    #[test]
    fn python_value_is_written_exactly_with_no_trailing_newline() {
        let (outcome, stdout, stderr) = run_with(&["python"], b"(1 + 2) * 3");
        assert_eq!(outcome, Outcome::Evaluated);
        assert_eq!(stdout, "9");
        assert_eq!(stderr, "");
    }

    /// The input files end in a newline; it must not leak into the value.
    #[test]
    fn a_trailing_newline_in_the_source_does_not_reach_the_value() {
        let (_, js, _) = run_with(&["javascript"], b"1 + 1\n");
        let (_, py, _) = run_with(&["python"], b"1 + 1\n");
        assert_eq!((js.as_str(), py.as_str()), ("2", "2"));
    }

    #[test]
    fn an_evaluation_error_goes_to_stderr_and_leaves_stdout_empty() {
        let (outcome, stdout, stderr) = run_with(&["python"], b"10 // 0");
        assert_eq!(outcome, Outcome::EvaluationFailed);
        assert_eq!(stdout, "", "a failed case must not record a partial value");
        assert!(
            stderr.starts_with("python error: ZeroDivisionError"),
            "stderr carries the evaluator's own message: {stderr:?}"
        );
    }

    #[test]
    fn source_that_is_not_utf8_fails_evaluation_rather_than_panicking() {
        let (outcome, stdout, stderr) = run_with(&["javascript"], &[0xff, 0xfe]);
        assert_eq!(outcome, Outcome::EvaluationFailed);
        assert_eq!(stdout, "");
        assert!(
            stderr.contains("cannot read source from stdin"),
            "{stderr:?}"
        );
    }

    #[test]
    fn an_unknown_language_is_a_usage_error_naming_the_accepted_ones() {
        let (outcome, stdout, stderr) = run_with(&["ruby"], b"1");
        assert_eq!(outcome, Outcome::Usage);
        assert_eq!(stdout, "");
        assert!(stderr.contains("unknown language `ruby`"), "{stderr:?}");
        assert!(stderr.contains("javascript|python"), "{stderr:?}");
    }

    /// One spelling per language: no aliases, no case folding.
    #[test]
    fn language_names_are_exact() {
        for name in ["js", "py", "Python", "JAVASCRIPT", ""] {
            assert!(
                name.parse::<Language>().is_err(),
                "{name:?} must be refused"
            );
        }
        assert_eq!("javascript".parse(), Ok(Language::JavaScript));
        assert_eq!("python".parse(), Ok(Language::Python));
    }

    #[test]
    fn a_missing_or_extra_argument_is_a_usage_error_and_evaluates_nothing() {
        for args in [&[][..], &["python", "extra"][..]] {
            let (outcome, stdout, stderr) = run_with(args, b"1 + 1");
            assert_eq!(outcome, Outcome::Usage, "{args:?}");
            assert_eq!(stdout, "", "{args:?}");
            assert!(stderr.contains("usage: zweimomo-eval"), "{stderr:?}");
        }
    }
}
