//! One case run on an edited input, for the review page's what-if pane
//! (`EIMP-22` §S.13, prototype).
//!
//! The same run `einmo what-if --case … --input …` makes — a copy of the
//! suite's inputs in a directory outside the suite, the evaluator started
//! in the copy, the result compared with what the suite holds — for one
//! case, with the result returned instead of printed, and the directory
//! removed afterwards. Nothing in the suite is written, and nothing the
//! run produces is signed by anyone or can be promoted.

use crate::cli::{CommandEvaluator, NotASuite, outside_the_suite, section_line_diff};
use crate::config::TestConfig;
use crate::einmo_suite::{EinmoTestRunner, ValidationLevel};
use crate::error::{EinmoError, Result};
use crate::stage::{EinmoId, Stage};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

/// What a what-if run of one case produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OneRun {
    /// The case.
    pub case: String,
    /// The command that was run: the one the server was started with.
    pub command: String,
    /// SHA-256 of the input the run was given, in hex.
    pub input_sha256: String,
    /// The status the result records (`normal`, `input-error`, …).
    pub status: String,
    /// The result's `OUTPUT` section.
    pub output: String,
    /// The stage the result was compared with — the furthest that holds
    /// the case — or none if the suite holds no result for it.
    pub against: Option<String>,
    /// Whether every section and the status are the same as at that stage.
    /// False when there was nothing to compare with.
    pub same: bool,
    /// The sections that differ, each as a line diff from the held result
    /// to the what-if result.
    pub differing: Vec<SectionDiff>,
    /// Why the held file could not be compared, if it is there and cannot
    /// be read. Nothing below it was looked at.
    pub unreadable: Option<String>,
}

/// One section that differs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionDiff {
    /// The section's name, or `status` for the recorded status.
    pub section: String,
    /// The difference, as `einmo what-if --diff` prints it.
    pub diff: String,
}

/// Run `id` on `input` with `command`, in a fresh directory outside the
/// suite, and compare the result with what the suite holds. The directory
/// is removed afterwards.
///
/// The evaluator is killed at the suite's per-case time limit, or at
/// `limit_when_unset` if the suite sets none: a pane must not wait forever.
///
/// # Errors
///
/// Returns [`EinmoError::Config`] if `id` is not one of the suite's inputs
/// or the temporary directory would lie inside the suite, and
/// [`EinmoError::Io`] if the copy cannot be made or the run's result
/// cannot be read.
pub(crate) fn run_one(
    config: &TestConfig,
    command: &str,
    id: &EinmoId,
    input: &[u8],
    limit_when_unset: Duration,
) -> Result<OneRun> {
    use sha2::{Digest, Sha256};
    config.ensure_readable()?;
    let rel = PathBuf::from(id.as_str());
    let inputs = crate::stage::walk_input_tree(&config.input_path(), config.walk_depth_limit())?;
    if !inputs.contains(&rel) {
        return Err(EinmoError::Config(format!(
            "`{id}` is not one of the suite's inputs. Nothing was run"
        )));
    }
    let moment = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let out = std::env::temp_dir().join(format!(
        "einmo-what-if-pane-{}-{moment}",
        std::process::id()
    ));
    let out = outside_the_suite(config, &out)?;

    let io = |path: &std::path::Path| {
        let path = path.to_path_buf();
        move |source| EinmoError::Io { path, source }
    };
    std::fs::create_dir_all(&out).map_err(io(&out))?;
    let artifact = PathBuf::from(format!("{}.einmo", id.as_str()));
    let produced = (|| {
        let _not_a_suite = NotASuite(&out);
        for each in &inputs {
            let to = out.join("input").join(each);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(io(parent))?;
            }
            if *each == rel {
                std::fs::write(&to, input).map_err(io(&to))?;
            } else {
                std::fs::copy(config.input_path().join(each), &to).map_err(io(&to))?;
            }
        }
        let scratch = TestConfig::new(&out, ValidationLevel::Output)
            .with_walk_depth_limit(config.walk_depth_limit())
            .with_suite_name("what-if (not a suite)");
        let quoted = out.join("input").to_string_lossy().replace('\'', "'\\''");
        let evaluator = CommandEvaluator {
            command: format!("cd '{quoted}' || exit 125\n{command}"),
            limit: Some(config.duration_limit().unwrap_or(limit_when_unset)),
        };
        EinmoTestRunner::new(scratch).evaluate(&rel, &evaluator)?;
        crate::EinmoFile::from_file(&out.join("generated").join(&artifact))
    })();
    // The copy and the result go: the pane holds what it needs.
    let _ = std::fs::remove_dir_all(&out);
    let now = produced?;

    let mut run = OneRun {
        case: id.as_str().to_string(),
        command: command.to_string(),
        input_sha256: Sha256::digest(input)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        status: now.metadata().status.to_string(),
        output: now
            .section("OUTPUT")
            .map(|section| section.body().to_string())
            .unwrap_or_default(),
        against: None,
        same: false,
        differing: Vec::new(),
        unreadable: None,
    };
    // The furthest stage that holds the case. A file that is there and
    // cannot be read is said to be so, never passed over for one below.
    for stage in [Stage::Verified, Stage::Checked, Stage::Output] {
        let path = config.stage_dir(stage).join(&artifact);
        if path.symlink_metadata().is_err() {
            continue;
        }
        run.against = Some(stage.to_string());
        let before = match crate::EinmoFile::from_file(&path) {
            Ok(before) => before,
            Err(error) => {
                run.unreadable = Some(error.to_string());
                break;
            }
        };
        let body = |file: &crate::EinmoFile, name: &str| {
            file.section(name).map(|section| section.body().to_string())
        };
        let mut names: Vec<&str> = before.sections().iter().map(|s| s.name()).collect();
        for section in now.sections() {
            if !names.contains(&section.name()) {
                names.push(section.name());
            }
        }
        for name in names {
            let (held, new) = (body(&before, name), body(&now, name));
            if held != new {
                run.differing.push(SectionDiff {
                    section: name.to_string(),
                    diff: section_line_diff(&held.unwrap_or_default(), &new.unwrap_or_default()),
                });
            }
        }
        if before.metadata().status != now.metadata().status {
            run.differing.push(SectionDiff {
                section: "status".to_string(),
                diff: format!(
                    "    {} -> {}\n",
                    before.metadata().status,
                    now.metadata().status
                ),
            });
        }
        run.same = run.differing.is_empty();
        break;
    }
    Ok(run)
}
