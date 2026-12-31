//! The single `einmo` CLI app (FOOP-92 §B.6, Phase 10).
//!
//! Every subcommand calls the library; every read verifies-on-inspect. Stage
//! pairs use the `to` keyword (`output to checked`) or a glued `:`/`..`
//! separator (`output:checked`, `output..checked`); stage names are
//! validated `[A-Za-z0-9_-]+`.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use crate::config::{KeyCascadeInputs, KeySource, MatchSections, TestConfig, resolve_stage_key};
use crate::einmo_suite::{FailurePolicy, Problem, ValidationLevel};
use crate::error::{EinmoError, Result};
use crate::format::EinmoFile;
use crate::stage::{EinmoId, Stage};
use crate::storage::EinmoDirectory;
use crate::suite::EinmoSuite;

/// The `einmo` command-line interface.
#[derive(Parser, Debug)]
#[command(
    name = "einmo",
    version,
    about = "Signed directory-based snapshot testing"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Promote files between stages (appends the destination stage's stamp).
    ///
    /// The three promotions make deliberately different claims, and the
    /// wording matters (`EIMP-01` §S.3):
    ///
    ///   generated to output   the run completed and the output looks
    ///                         REASONABLE. A sanity check — explicitly NOT a
    ///                         semantic or stylistic review.
    ///   output to checked     the results are CORRECT against the
    ///                         specification, justified statement by
    ///                         statement. The real review.
    ///   checked to verified   a reviewer ATTESTS to them under their own
    ///                         passphrase. The stamp records a signing key;
    ///                         `verify --level verified` is what rejects the
    ///                         well-known empty-passphrase key.
    ///
    /// `generated to output` is the weakest of the three by design: it is the
    /// moment a behavior change is consciously accepted as the new baseline,
    /// and nothing more.
    Promote(PromoteArgs),
    /// (`EIMP-91`; format accepted 2026-12-30.) Add a
    /// post-quantum stamp beside each stamp your passphrase already made at
    /// a stage.
    ///
    /// For every artifact at the stage that carries a stamp of that stage
    /// from your passphrase's key, appends a second stamp of the same stage
    /// from the same passphrase's post-quantum key (ML-DSA-65 with
    /// Ed25519). The new stamp signs its own stage name, time and producer
    /// along with everything before it, so it cannot be re-labelled as
    /// another stage. Nothing is removed or rewritten; artifacts someone
    /// else signed are left alone and listed; running it twice changes
    /// nothing. The stamp format may still change, and an einmo without
    /// this prototype refuses a file that carries such a stamp.
    Restamp(RestampArgs),
    /// Move files from a stage into flagged/ (advisory line, no stamp).
    Flag(FlagArgs),
    /// Retract (demote) artifacts from a stage, cascading forward through
    /// every stage promoted from it (`output` → `checked` → `verified`).
    Retract(RetractArgs),
    /// Compare two stages over the mirrored tree.
    Compare(CompareArgs),
    /// PROTOTYPE (`EIMP-22` §S.10, a draft): what would the results become?
    /// Run the evaluator on one case with another input (`--case`,
    /// `--input`), or on every case with another evaluator, and compare
    /// with what the suite holds.
    ///
    /// Nothing in the suite is touched — not its inputs, not `generated/`,
    /// not anything signed. The run goes to a directory outside the suite.
    /// What it leaves there is not part of the suite and cannot be
    /// promoted.
    WhatIf(WhatIfArgs),
    /// PROTOTYPE (`EIMP-22` §S.12, a draft): check the suite's statements —
    /// sentences about many cases at once, written in `statements/*.toml`
    /// — at every stage, and name the cases each does not hold for.
    ///
    /// Read-only, and nothing is signed. A statement holding says the
    /// check passed for the cases it names, as they stand; it says nothing
    /// about inputs that are not cases.
    State(StateArgs),
    /// PROTOTYPE (`EIMP-22` §S.11, a draft): numbers about a stage's
    /// results, to choose where to look by — how many cases, how many
    /// record an error, how large, how many are tables and what their
    /// columns hold, and how the stage compares with another.
    ///
    /// Read-only. Every number says what it is out of. A column's least,
    /// greatest and middle are cells as written; no mean is computed.
    Stats(StatsArgs),
    /// Verify signatures across a stage (or all stages).
    Verify(VerifyArgs),
    /// Verify signatures on a path (legacy-compatible subcommand name).
    VerifySignatures(VerifyArgs),
    /// Report files carrying a signer whose pubkey starts with a prefix.
    ConfirmSignatures(ConfirmArgs),
    /// Show an envelope's summary and stamp chain.
    Show(ShowArgs),
    /// List the suite's tests and which stages hold each one.
    List(ListArgs),
    /// Count who signed each stage, and under which signature suite.
    /// Read-only: it reports, and judges nothing.
    Census(CensusArgs),
    /// Seal a stage: sign its whole contents, as they stand, with a
    /// post-quantum SLH-DSA (FIPS 205) key. Any later change breaks the seal.
    Seal(SealArgs),
    /// Print an envelope's signed body sections (verify-on-inspect first).
    Body(BodyArgs),
    /// Compute the SHA-256 of this binary (self-attestation).
    SelfCheck(SelfCheckArgs),
    /// Run the evaluator over every input and write signed artifacts to
    /// `generated/`. Never writes `output/`.
    ///
    /// Passes when every input evaluated without error and every artifact
    /// written verifies against its own stamps. It compares against nothing:
    /// a result differing from `output/` is the normal outcome of a change,
    /// not a failure here.
    ///
    /// Two uses. As a test that everything still runs — no baseline needed.
    /// And as the way to materialize fresh results for direct inspection
    /// (`einmo compare generated output`, `einmo show`, `einmo body`) WITHOUT
    /// disturbing the committed `output/`; accept them with
    /// `einmo promote generated to output`.
    #[command(alias = "evaluate")]
    Generate(EvaluateArgs),
}

#[derive(Args, Debug)]
struct PromoteArgs {
    /// The stage pair, in any of:
    ///   `<from> to <to>`  (spaced — preferred; needs no quoting)
    ///   `<from>:<to>` · `<from>..<to>`  (glued)
    /// then the work directory, then any specific `.einmo` files.
    ///
    /// Legal promotions are exactly the three adjacent pipeline steps shown
    /// above. A stage cannot be skipped: in particular, `output to verified`,
    /// `generated to checked`, and `generated to verified` are refused.
    ///
    /// Parsed positionally by [`split_promote_args`].
    #[arg(required = true, num_args = 1..)]
    args: Vec<String>,
    /// Restrict to inputs matching this glob (`*` wildcard).
    #[arg(long)]
    filter: Option<String>,
    /// Explicit passphrase (tier 1). Empty string = the computer key.
    #[arg(long)]
    passphrase: Option<String>,
    /// Read one passphrase line from stdin (tier 2).
    #[arg(long)]
    stdin_passphrase: bool,
    /// Force the interactive prompt (skips tiers 1–4).
    #[arg(long)]
    interactive: bool,
    /// (`EIMP-91`.) Also add this key's post-quantum
    /// stamp to each promoted artifact, as `einmo restamp` would — one
    /// passphrase entry for both stamps.
    #[arg(long)]
    post_quantum: bool,
    /// Override the directory-walk depth limit (tier 1).
    #[arg(long)]
    walk_depth_limit: Option<usize>,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct RestampArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// The stage to re-attest (`output`, `checked`, or `verified`).
    stage: String,
    /// Specific `.einmo` files. Use `-` to read paths from stdin.
    #[arg(num_args = 0..)]
    files: Vec<PathBuf>,
    /// Restrict to inputs matching this glob.
    #[arg(long)]
    filter: Option<String>,
    /// Explicit passphrase. Empty string = the computer key.
    #[arg(long)]
    passphrase: Option<String>,
    /// Read one passphrase line from stdin.
    #[arg(long)]
    stdin_passphrase: bool,
    /// Force the interactive prompt.
    #[arg(long)]
    interactive: bool,
    /// Override the directory-walk depth limit.
    #[arg(long)]
    walk_depth_limit: Option<usize>,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct RetractArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// The stage to retract from (`output`, `checked`, or `verified`).
    ///
    /// `generated` is refused: it is rebuilt on every run, so there is
    /// nothing to un-promote. Retracting `output` withdraws a baseline and
    /// cascades through everything promoted from it, so a reviewed stage is
    /// never left attesting to bytes that no longer exist (`EIMP-01` §S.6).
    stage: String,
    /// Specific `.einmo` files to retract. Use `-` to read paths from stdin.
    #[arg(num_args = 0..)]
    files: Vec<PathBuf>,
    /// Restrict to inputs matching this glob.
    #[arg(long)]
    filter: Option<String>,
    /// Override the directory-walk depth limit.
    #[arg(long)]
    walk_depth_limit: Option<usize>,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct FlagArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// The stage to flag from.
    stage: String,
    /// Specific `.einmo` files to act on. Use `-` to read paths from stdin.
    #[arg(num_args = 0..)]
    files: Vec<PathBuf>,
    /// Restrict to inputs matching this glob.
    #[arg(long)]
    filter: Option<String>,
    /// The advisory reason recorded in the flagged file.
    #[arg(long, default_value = "")]
    reason: String,
    /// Override the directory-walk depth limit (tier 1).
    #[arg(long)]
    walk_depth_limit: Option<usize>,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct CompareArgs {
    /// Stage A.
    stage_a: String,
    /// Stage B.
    stage_b: String,
    /// The suite work directory.
    work_dir: PathBuf,
    /// Specific `.einmo` files to act on. Use `-` to read paths from stdin.
    #[arg(num_args = 0..)]
    files: Vec<PathBuf>,
    /// Require COMMENTS to match too.
    #[arg(long)]
    require_comments_match: bool,
    /// Exit non-zero if any file differs / is one-sided / is tampered.
    #[arg(long)]
    require_match: bool,
    /// Report the deepest differing descendants (root-cause diagnostic).
    #[arg(long)]
    root_cause: bool,
    /// Show what differs: a line diff of each differing section, stage A
    /// (`-`) against stage B (`+`).
    #[arg(long)]
    diff: bool,
    /// Override the directory-walk depth limit (tier 1).
    #[arg(long)]
    walk_depth_limit: Option<usize>,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct VerifyArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// The validation level to judge the suite at
    /// (`output` | `checked` | `verified`). The CLI defaults to `checked`; the
    /// library API has no default.
    ///
    /// The levels do not escalate (`EIMP-01` §S.4): each compares exactly one
    /// adjacent pair. `output` compares `generated ↔ output`, `checked`
    /// compares `output ↔ checked`, `verified` compares `checked ↔ verified`.
    #[arg(long, default_value = "checked")]
    level: String,
    /// The evaluator command, required by `--level output` and meaningless to
    /// the other levels.
    ///
    /// `--level output` asserts that the code produces the committed
    /// baseline, so it must RUN the code: it generates first, then compares.
    /// Without this it would grade whatever happens to be sitting in
    /// `generated/` — and a leftover from an earlier run compares clean
    /// against the baseline it was promoted to, so the gate would go green
    /// while asserting nothing. Refused rather than defaulted.
    #[arg(long)]
    command: Option<String>,
    /// Stop at the first failure instead of gathering every problem.
    /// The default is fail-at-end: run everything, report it all.
    #[arg(long, conflicts_with = "fail_at_end")]
    fail_fast: bool,
    /// Run every check and report all problems together (the default).
    #[arg(long)]
    fail_at_end: bool,
    /// Restrict to one stage.
    #[arg(long)]
    stage: Option<String>,
    /// Verify all stages (the default).
    #[arg(long)]
    all: bool,
    /// Specific `.einmo` files to act on. Use `-` to read paths from stdin.
    #[arg(num_args = 0..)]
    files: Vec<PathBuf>,
    /// Maximum recursion depth for directory walks.
    #[arg(long)]
    walk_depth_limit: Option<usize>,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
    /// Downgrade a flagged artifact from failing the gate to advisory-only
    /// (`EIMP-1` §S.3). A flagged artifact still ALWAYS produces stderr
    /// output announcing its presence — this flag changes the exit code,
    /// never the visibility.
    #[arg(long)]
    flag_is_not_failure: bool,
}

#[derive(Args, Debug)]
struct ConfirmArgs {
    /// A directory (or file) of `.einmo` files.
    path: PathBuf,
    /// The pubkey hex prefix to match. Supply this OR `--from-passphrase`,
    /// never both, never neither.
    pubkey_prefix: Option<String>,
    /// Derive the pubkey prefix from a passphrase instead of typing the hex:
    /// prompts for the passphrase (twice, confirmed) and matches its public
    /// key. Answers "was this signed by MY passphrase?" without exposing the
    /// key. Mutually exclusive with an explicit `<pubkey-prefix>`.
    #[arg(long)]
    from_passphrase: bool,
    /// Exit non-zero if any file lacks a matching signer.
    #[arg(long)]
    require_all: bool,
    /// Count only the stamp of this stage (`output`, `checked`,
    /// `verified`, …). Without it a key that signed a file at ANY stage
    /// matches: a reviewer's key on the `checked` stamp would "confirm" a
    /// file whose `verified` stamp is someone else's.
    #[arg(long)]
    stage: Option<String>,
    /// Override the directory-walk depth limit (tier 1).
    #[arg(long)]
    walk_depth_limit: Option<usize>,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct ShowArgs {
    /// The `.einmo` file to show.
    file: PathBuf,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
    /// Print each signer's whole public key, not its first 8 characters.
    /// Use this to confirm WHO signed: 8 characters are few enough that a
    /// key can be made to match them.
    #[arg(long)]
    full_keys: bool,
}

#[derive(Args, Debug)]
struct ListArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// Only tests whose mirror-relative path contains this substring.
    #[arg(long)]
    filter: Option<String>,
    /// Only tests whose stage bodies are not all identical (ignores stamps and
    /// metadata, exactly as `compare` does). Absent artifacts count as differing.
    #[arg(long)]
    differing: bool,
    /// Emit machine-readable JSON (one object per line).
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct SealArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// The stage to seal (normally `verified`).
    stage: String,
    /// The sealer's passphrase (prefer `--interactive`).
    #[arg(long)]
    passphrase: Option<String>,
    /// Read the passphrase from one line of stdin.
    #[arg(long)]
    stdin_passphrase: bool,
    /// Force the interactive prompt.
    #[arg(long)]
    interactive: bool,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

impl std::fmt::Debug for SealArgs {
    /// Never renders the raw passphrase.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealArgs")
            .field("work_dir", &self.work_dir)
            .field("stage", &self.stage)
            .field(
                "passphrase",
                &self.passphrase.as_ref().map(|_| "<redacted>"),
            )
            .field("stdin_passphrase", &self.stdin_passphrase)
            .field("interactive", &self.interactive)
            .field("json", &self.json)
            .finish()
    }
}

#[derive(Args, Debug)]
struct CensusArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// Emit machine-readable JSON (one object).
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct BodyArgs {
    /// The `.einmo` file whose body to print.
    file: PathBuf,
    /// Print only this section (e.g. `INPUT`, `OUTPUT`, `COMMENTS`).
    #[arg(long)]
    section: Option<String>,
    /// Do not print `=== NAME ===` headers between sections.
    #[arg(long)]
    bare: bool,
}

#[derive(Args, Debug)]
struct SelfCheckArgs {
    /// Exit non-zero if the computed hash does not match this value.
    #[arg(long)]
    expected: Option<String>,
    /// Print only the hash.
    #[arg(long)]
    quiet: bool,
}

#[derive(Args, Debug)]
struct StatsArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// The stage to count: output (default), checked or verified.
    stage: Option<String>,
    /// Also say how the stage compares with this one.
    #[arg(long)]
    against: Option<String>,
    /// List every column of every result that is a table.
    #[arg(long)]
    tables: bool,
    /// How many leading rows of each table are headings, left out of the
    /// column summaries. einmo does not guess: without this a heading is
    /// a cell like any other, and its column is not numeric.
    #[arg(long, default_value_t = 0)]
    header_rows: usize,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct StateArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// Check at this stage only: output, checked or verified. Without it,
    /// every stage that holds anything.
    stage: Option<String>,
    /// Emit machine-readable JSON, one object per statement.
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct WhatIfArgs {
    /// The suite work directory. It is only read.
    work_dir: PathBuf,
    /// The evaluator command. Receives source on stdin, outputs to stdout.
    #[arg(long)]
    command: String,
    /// Ask about this one case; needs `--input`.
    #[arg(long, requires = "input")]
    case: Option<PathBuf>,
    /// The file to run `--case` on in place of its input.
    #[arg(long, requires = "case")]
    input: Option<PathBuf>,
    /// The stage to compare with. Default: for each case, the furthest
    /// stage that holds it.
    #[arg(long)]
    against: Option<String>,
    /// Where the run goes: a directory outside the suite that does not
    /// exist yet, or is empty. Default: a new one under the system's
    /// temporary directory.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Show the line diff of every case that moved (always shown with
    /// `--case`).
    #[arg(long)]
    diff: bool,
}

#[derive(Args, Debug)]
struct EvaluateArgs {
    /// The suite work directory.
    work_dir: PathBuf,
    /// The evaluator command. Receives source on stdin, outputs to stdout.
    #[arg(long)]
    command: String,
    /// Only evaluate inputs matching this substring.
    #[arg(long)]
    filter: Option<String>,
    /// Override the directory-walk depth limit.
    #[arg(long)]
    walk_depth_limit: Option<usize>,
    /// Emit machine-readable JSON.
    #[arg(long)]
    json: bool,
}

/// The shared CLI entry point used by both the `einmo` and `cargo-einmo` bins.
///
/// Returns a process exit code; every error is reported to stderr.
/// `einmo show … | head -1` closes the pipe while einmo is still writing,
/// and `println!` panics on that with a backtrace and exit 101. Writing to
/// a reader who has left is not a fault: exit quietly, with the status a
/// shell gives a process ended by a closed pipe.
pub fn quiet_on_a_closed_pipe() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<String>()
            .map_or("", String::as_str);
        if message.starts_with("failed printing to stdout") && message.contains("Broken pipe") {
            std::process::exit(141);
        }
        usual(info);
    }));
}

#[must_use = "the exit code is the only report of whether the command succeeded"]
pub fn cli_main(args: Vec<OsString>) -> ExitCode {
    quiet_on_a_closed_pipe();
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(e) => {
            // clap prints help/version to stdout with a success code.
            let _ = e.print();
            return if e.use_stderr() {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    match dispatch(cli.command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("einmo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch(command: Command) -> Result<ExitCode> {
    match command {
        Command::Promote(a) => cmd_promote(a),
        Command::Restamp(a) => cmd_restamp(a),
        Command::Flag(a) => cmd_flag(a),
        Command::Retract(a) => cmd_retract(a),
        Command::Compare(a) => cmd_compare(a),
        Command::WhatIf(a) => cmd_what_if(a),
        Command::State(a) => cmd_state(a),
        Command::Stats(a) => cmd_stats(a),
        Command::Verify(a) | Command::VerifySignatures(a) => cmd_verify(a),
        Command::ConfirmSignatures(a) => cmd_confirm(a),
        Command::Show(a) => cmd_show(a),
        Command::List(a) => cmd_list(a),
        Command::Census(a) => cmd_census(a),
        Command::Seal(a) => cmd_seal(a),
        Command::Body(a) => cmd_body(a),
        Command::SelfCheck(a) => cmd_self_check(a),
        Command::Generate(a) => cmd_generate(a),
    }
}

/// Parse a glued `<from>:<to>` (or `<from>..<to>`) transition into a stage pair.
fn parse_transition(s: &str) -> Result<(Stage, Stage)> {
    // `->` is no longer accepted here: it collided with shell redirection (an
    // unquoted `checked->verified` had its `>` eaten by the shell, so users
    // who forgot to quote got a baffling error) and `to` is easier to type.
    // The spaced `<from> to <to>` form (handled in `split_promote_args`) is
    // preferred; `:` and `..` remain as quoting-free glued alternatives.
    let split = ["..", ":"].iter().find_map(|sep| s.split_once(sep));
    let (from, to) = split.ok_or_else(|| {
        EinmoError::Config(format!(
            "transition {s:?} must be `<from> to <to>` (or `<from>:<to>`)."
        ))
    })?;
    Ok((Stage::parse(from.trim())?, Stage::parse(to.trim())?))
}

/// Expand any `-` entries in `files` by pulling paths from `stdin_lines` (one
/// per line, blanks skipped). Non-`-` entries are kept verbatim. An empty
/// `files` yields an empty result.
fn resolve_files_from_iter(
    files: Vec<PathBuf>,
    stdin_lines: impl Iterator<Item = String>,
) -> Vec<PathBuf> {
    if files.is_empty() {
        return Vec::new();
    }
    if !files.iter().any(|p| p.to_string_lossy() == "-") {
        return files;
    }
    let stdin_paths: Vec<PathBuf> = stdin_lines
        .filter(|line| !line.trim().is_empty())
        .map(PathBuf::from)
        .collect();
    let mut result = Vec::new();
    for f in files {
        if f.to_string_lossy() == "-" {
            result.extend(stdin_paths.clone());
        } else {
            result.push(f);
        }
    }
    result
}

/// Resolve the `files` positional list, reading stdin when `-` appears.
///
/// # Errors
///
/// Returns [`EinmoError::Io`] if stdin cannot be read.
fn resolve_files(files: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !files.iter().any(|p| p.to_string_lossy() == "-") {
        return Ok(files);
    }
    let mut input = String::new();
    std::io::stdin()
        .lock()
        .read_to_string(&mut input)
        .map_err(|e| EinmoError::io("<stdin>", e))?;
    Ok(resolve_files_from_iter(
        files,
        input.lines().map(String::from),
    ))
}

/// Convert a resolved `Vec<PathBuf>` into the `Option<&[PathBuf]>` the library
/// functions expect (`None` when empty so the walk/filter path is used).
fn files_ref(files: &[PathBuf]) -> Option<&[PathBuf]> {
    if files.is_empty() { None } else { Some(files) }
}

/// Resolve user-provided file paths (any of `test.foo`, bare/stage-relative/
/// absolute `.einmo` paths — see [`crate::transitions::normalize_file_path`])
/// into [`EinmoId`]s for [`EinmoSuite::promote`]/`flag`/`retract`'s `ids`
/// parameter. This is the one place path normalization happens: `EinmoSuite`
/// itself is storage-agnostic and knows nothing about stage-relative or
/// absolute filesystem paths, only ids — normalization is a filesystem/
/// `TestConfig` concept, so it lives here, in the CLI layer that has both.
///
/// A path that fails id validation is silently dropped — matching
/// `transitions.rs`'s prior behavior of silently producing nothing for a
/// bogus/nonexistent path rather than erroring.
///
/// # Errors
/// A name that is not a case of this suite is an error, never ignored: a
/// mistyped file would otherwise make `flag`, `retract` or `promote` report
/// success having done nothing.
fn files_ref_to_ids(files: &[PathBuf], config: &TestConfig) -> Result<Option<Vec<EinmoId>>> {
    if files.is_empty() {
        return Ok(None);
    }
    let mut ids: Vec<EinmoId> = Vec::new();
    for given in files {
        ids.push(known_case_id(given, config)?);
    }
    ids.sort();
    ids.dedup();
    Ok(Some(ids))
}

/// The case a user-supplied file name refers to, or an error if the suite
/// has no such case. Used by every command that takes file names, so that
/// none of them reports success over a name that matched nothing.
fn known_case_id(given: &Path, config: &TestConfig) -> Result<EinmoId> {
    {
        let mirror_rel = crate::transitions::normalize_file_path(given, config);
        let s = mirror_rel.to_string_lossy();
        let case_named = |name: &str| {
            EinmoId::from_input_rel(Path::new(name)).ok().filter(|id| {
                config.input_path().join(id.as_str()).exists()
                    || Stage::ALL.iter().any(|&stage| {
                        id.to_stage_path(config.work_dir(), stage).exists()
                            || config
                                .flagged_dir(stage)
                                .join(crate::stage::mirror_input_path(Path::new(id.as_str())))
                                .exists()
                    })
            })
        };
        // A name ending in `.einmo` is first read as an artifact's file
        // name (`a.txt.einmo` is the case `a.txt`). But an input may itself
        // be called `y.einmo`: if there is no case `y`, the name as given
        // is the case. When both exist the artifact reading wins, and the
        // user is told which case was taken and how to name the other.
        let known = match s.strip_suffix(".einmo") {
            None => case_named(&s),
            Some(stripped) => match (case_named(stripped), case_named(&s)) {
                (Some(by_artifact_name), Some(_)) => {
                    eprintln!(
                        "einmo: note: `{s}` is taken as the artifact of the case `{stripped}`. \
                         There is also a case `{s}`: name it `{s}.einmo`."
                    );
                    Some(by_artifact_name)
                }
                (by_artifact_name, as_given) => by_artifact_name.or(as_given),
            },
        };
        known.ok_or_else(|| {
            EinmoError::Config(format!(
                "`{}` is not a case of this suite: no input and no artifact of that name. \
                 Nothing was done. (Options go before the file names or after them, \
                 spelled `--name value`.)",
                given.display()
            ))
        })
    }
}

/// The configuration of the suite at `work_dir` — refusing a path that is
/// not a suite. Every command reported an empty success (`0 test(s)`,
/// `promoted 0 file(s)`) over a mistyped path.
fn suite_config(work_dir: &Path, level: ValidationLevel) -> Result<TestConfig> {
    let config = TestConfig::new(work_dir, level);
    config.ensure_is_suite()?;
    Ok(config)
}

/// Say so, on stderr, when a review session is live on the suite a command
/// is about to change: its reviewer may be looking at what moves. A note,
/// not a refusal.
fn note_live_review(work_dir: &Path, doing: &str) {
    if let Some(note) = live_review_note(crate::live_review_socket(work_dir), doing) {
        eprintln!("{note}");
    }
}

fn live_review_note(socket: Option<PathBuf>, doing: &str) -> Option<String> {
    socket.map(|socket| {
        format!(
            "einmo: note: a review session is live on this suite (socket {}). {doing} \
             changes what its reviewer is looking at; they will need to reload",
            socket.display()
        )
    })
}

/// Whether the case `id` has an artifact in `stage`'s ordinary flow.
fn is_at_stage(id: &EinmoId, stage: Stage, config: &TestConfig) -> bool {
    config
        .stage_dir(stage)
        .join(crate::stage::mirror_input_path(Path::new(id.as_str())))
        .exists()
}

/// Refuse, before anything is done, a command that names a case with
/// nothing at the stage it acts on. `promoted 0 file(s)` and exit 0 over a
/// case the reviewer named reads as done when nothing was.
fn require_named_at(
    ids: Option<&[EinmoId]>,
    stage: Stage,
    config: &TestConfig,
    doing: &str,
) -> Result<()> {
    for id in ids.unwrap_or_default() {
        if is_at_stage(id, stage, config) {
            continue;
        }
        let flagged = config
            .flagged_dir(stage)
            .join(crate::stage::mirror_input_path(Path::new(id.as_str())))
            .exists();
        let why = if flagged {
            format!("it is flagged there, in {stage}/flagged/")
        } else {
            "run `einmo list` to see where it is".to_string()
        };
        return Err(EinmoError::Config(format!(
            "`{id}` has no artifact at {stage}, so there is nothing to {doing} ({why}). \
             Nothing was done"
        )));
    }
    Ok(())
}

/// Split promote's positional arguments into `(from, to, work_dir, files)`.
///
/// Accepts two shapes:
///   * **spaced** — `<from> to <to> <work_dir> [files…]` (preferred; the `to`
///     keyword needs no quoting and cannot be mistaken for a shell redirect)
///   * **glued**  — `<from><sep><to> <work_dir> [files…]` where `<sep>` is
///     `:` or `..`
fn split_promote_args(raw: &[String]) -> Result<(Stage, Stage, PathBuf, Vec<PathBuf>)> {
    // Spaced form: `<from> to <to> …` — arg[1] is the literal `to`.
    if raw.len() >= 3 && raw[1].eq_ignore_ascii_case("to") {
        let from = Stage::parse(raw[0].trim())?;
        let to = Stage::parse(raw[2].trim())?;
        let work_dir = raw.get(3).cloned().ok_or_else(|| {
            EinmoError::Config("missing work directory after `<from> to <to>`".into())
        })?;
        let files = raw[4.min(raw.len())..].iter().map(PathBuf::from).collect();
        return Ok((from, to, PathBuf::from(work_dir), files));
    }
    // Glued form: `<from><sep><to> <work_dir> [files…]`.
    let (from, to) = parse_transition(&raw[0])?;
    let work_dir = raw
        .get(1)
        .cloned()
        .ok_or_else(|| EinmoError::Config("missing work directory".into()))?;
    let files = raw[2.min(raw.len())..].iter().map(PathBuf::from).collect();
    Ok((from, to, PathBuf::from(work_dir), files))
}

fn cmd_promote(args: PromoteArgs) -> Result<ExitCode> {
    let (from, to, work_dir, positional_files) = split_promote_args(&args.args)?;
    if !crate::transitions::is_legal_transition(from, to) {
        return Err(EinmoError::IllegalTransition {
            from: from.to_string(),
            to: to.to_string(),
        });
    }
    let mut config = suite_config(&work_dir, ValidationLevel::Output)?;
    if let Some(limit) = args.walk_depth_limit {
        config = config.with_walk_depth_limit(limit);
    }
    // Standard input is read in the order it is documented: the passphrase
    // line first, then any file names. Reading the names first would take
    // the passphrase for a case name — and print it in the refusal.
    let stdin_passphrase = if args.stdin_passphrase {
        Some(read_stdin_line()?)
    } else {
        None
    };
    let files = resolve_files(positional_files)?;
    let ids = files_ref_to_ids(&files, &config)?;
    require_named_at(ids.as_deref(), from, &config, "promote")?;
    note_live_review(&work_dir, "Promoting");
    let suite = EinmoSuite::scan(EinmoDirectory::new(config.clone()), None)?;
    let mut shown = None;
    // For a promotion to verified: the hash of each source as it was
    // listed. The promotion signs those bytes or nothing.
    let mut listed: Option<std::collections::BTreeMap<EinmoId, [u8; 32]>> = None;
    if to == Stage::Verified {
        // Before any passphrase is asked for: what the signature will cover.
        let preview = suite.promotion_preview(from, to, args.filter.as_deref(), ids.as_deref())?;
        eprint!("{}", attestation_preview(&work_dir, from, &preview));
        let bytes = previewed_bytes(&config, from, to, &preview);
        listed = Some(listed_sources(&preview, &bytes)?);
        shown = Some(bytes);
    }
    let key = resolve_promotion_key(
        to,
        args.passphrase.as_deref(),
        args.interactive,
        &config,
        stdin_passphrase,
        true,
    )?;
    if let Some(shown) = shown {
        // Typing a passphrase takes time. What is signed must be what was
        // listed before it was typed.
        let preview = suite.promotion_preview(from, to, args.filter.as_deref(), ids.as_deref())?;
        let changed = changed_since(&shown, &previewed_bytes(&config, from, to, &preview));
        if !changed.is_empty() {
            return Err(EinmoError::Config(format!(
                "the suite changed while the passphrase was being entered — no longer as \
                 listed: {}. Nothing was signed; run the promotion again",
                changed.join(", ")
            )));
        }
    }
    // The check above is early notice. What holds is this: deriving the
    // key takes time (deliberately), and the promotion signs only bytes
    // that hash to what was listed, hashed in the read that is signed.
    let report = suite.promote_listed(
        from,
        to,
        &key,
        args.filter.as_deref(),
        ids.as_deref(),
        listed.as_ref(),
    )?;
    // The same key and the same selection, at the stage just promoted
    // to: restamp adds the post-quantum stamp beside the one just made
    // (and beside any this key made there before; it only ever repeats
    // what the key already attested).
    let restamped = if args.post_quantum || config.also_stamp_suite().is_some() {
        Some(suite.restamp(to, &key, args.filter.as_deref(), ids.as_deref())?)
    } else {
        None
    };

    // Warn on any non-human verified attestation and print passphrase score if available.
    for promoted in &report.promoted {
        if promoted.non_human {
            eprintln!(
                "einmo: warning: {} verified under a well-known computer key (non-human attestation)",
                promoted.rel_path.display()
            );
        }
    }
    // One passphrase signed the whole batch, so the score is one number:
    // it was printed once per file.
    if let Some(score) = report.promoted.iter().find_map(|p| p.passphrase_score) {
        println!("passphrase score: {score:.4}");
    }
    if args.json {
        println!(
            "{{\"promoted\":{},\"non_human\":{}}}",
            report.promoted.len(),
            report.promoted.iter().filter(|p| p.non_human).count()
        );
    } else {
        println!("promoted {} file(s) {from} to {to}", report.promoted.len());
        if let Some(restamped) = &restamped {
            println!(
                "post-quantum stamp added to {} artifact(s) at {to} ({} already had it)",
                restamped.restamped.len(),
                restamped.already.len()
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The bytes behind a preview: for each case, the hash of its source
/// artifact and of what the destination holds (`None` when a file is absent
/// or unreadable).
type PreviewedBytes = Vec<(String, Option<String>, Option<String>)>;

fn previewed_bytes(
    config: &TestConfig,
    from: Stage,
    to: Stage,
    preview: &[(EinmoId, crate::PromotionEffect, crate::Status)],
) -> PreviewedBytes {
    let hash = |id: &EinmoId, stage: Stage| {
        let rel = crate::stage::mirror_input_path(Path::new(id.as_str()));
        sha256_file(&config.stage_dir(stage).join(rel)).ok()
    };
    preview
        .iter()
        .map(|(id, _, _)| (id.as_str().to_string(), hash(id, from), hash(id, to)))
        .collect()
}

/// For each previewed case, the SHA-256 of its source as previewed.
fn listed_sources(
    preview: &[(EinmoId, crate::PromotionEffect, crate::Status)],
    bytes: &PreviewedBytes,
) -> Result<std::collections::BTreeMap<EinmoId, [u8; 32]>> {
    preview
        .iter()
        .zip(bytes)
        .map(|((id, _, _), (_, source, _))| {
            let digest = source
                .as_deref()
                .and_then(|hex| hex::decode(hex).ok())
                .and_then(|raw| <[u8; 32]>::try_from(raw).ok())
                .ok_or_else(|| {
                    EinmoError::Verification(format!(
                        "{id}: its source artifact could not be read to be listed; nothing \
                         was signed"
                    ))
                })?;
            Ok((id.clone(), digest))
        })
        .collect()
}

/// The cases that differ between two readings of the same promotion —
/// changed bytes, or a case in one reading and not the other.
fn changed_since(before: &PreviewedBytes, after: &PreviewedBytes) -> Vec<String> {
    let mut changed: Vec<String> = before
        .iter()
        .filter(|row| !after.contains(row))
        .chain(after.iter().filter(|row| !before.contains(row)))
        .map(|(id, _, _)| id.clone())
        .collect();
    changed.sort();
    changed.dedup();
    changed
}

/// What a reviewer is told before signing for `verified`: how many cases,
/// which, and what each signature does there.
fn attestation_preview(
    work_dir: &Path,
    from: Stage,
    preview: &[(EinmoId, crate::PromotionEffect, crate::Status)],
) -> String {
    use crate::PromotionEffect::{New, Replaces, SameContent};
    use std::fmt::Write as _;
    const SHOWN: usize = 20;
    let count = |wanted| {
        preview
            .iter()
            .filter(|(_, effect, _)| *effect == wanted)
            .count()
    };
    let mut out = String::new();
    if preview.is_empty() {
        let _ = writeln!(
            out,
            "einmo: nothing at {from} to sign for verified in {}",
            work_dir.display()
        );
        return out;
    }
    let _ = writeln!(
        out,
        "einmo: about to sign {} case(s) for verified in {} — {} new, {} replacing a \
         different verified result, {} already verified with the same content:",
        preview.len(),
        work_dir.display(),
        count(New),
        count(Replaces),
        count(SameContent),
    );
    for (id, effect, _) in preview.iter().take(SHOWN) {
        let what = match effect {
            New => "new",
            Replaces => "REPLACES a different verified result",
            SameContent => "same content",
        };
        let _ = writeln!(out, "  {}  ({what})", visible_text(id.as_str()));
    }
    if preview.len() > SHOWN {
        let _ = writeln!(
            out,
            "  … and {} more: `einmo compare {from} verified {}` lists them all",
            preview.len() - SHOWN,
            work_dir.display()
        );
    }
    // A result that records an evaluator error can be exactly what is
    // meant to be verified — but nobody should sign one without knowing.
    let errors: Vec<_> = preview
        .iter()
        .filter(|(_, _, status)| *status != crate::Status::Normal)
        .collect();
    if !errors.is_empty() {
        let _ = writeln!(
            out,
            "einmo: {} of them record an evaluator error, not a normal result:",
            errors.len()
        );
        for (id, _, status) in errors.iter().take(SHOWN) {
            let _ = writeln!(out, "  {}  ({status})", visible_text(id.as_str()));
        }
        if errors.len() > SHOWN {
            let _ = writeln!(out, "  … and {} more", errors.len() - SHOWN);
        }
    }
    out
}

/// Resolve the destination stage's key (only `* to verified` truly needs one;
/// the `output to checked`/config defaults resolve without a prompt).
/// The key a command signs `to` with, by the documented cascade.
/// `new_attestation` is true for a promotion and false for `restamp`,
/// which adds no new attestation: it may only repeat one the key already
/// made, so the rule that keeps the reviewer's key out of the lower stages
/// has nothing to refuse.
fn resolve_promotion_key(
    to: Stage,
    cli_passphrase: Option<&str>,
    interactive: bool,
    config: &TestConfig,
    stdin_line: Option<String>,
    new_attestation: bool,
) -> Result<KeySource> {
    let env_pass = std::env::var("EINMO_PASSPHRASE").ok();
    let inputs = KeyCascadeInputs {
        cli_passphrase,
        stdin_passphrase: stdin_line.as_deref(),
        interactive,
        env_passphrase: env_pass.as_deref(),
    };
    let key = resolve_stage_key(to, &inputs, config, prompt_tty)?;
    if new_attestation {
        config.refuse_reviewer_key_below_verified(to, key.passphrase())?;
    }
    warn_if_guessable(to, &key);
    if let Some(warning) = config.unnamed_reviewer_warning(to, key.passphrase()) {
        eprintln!("einmo: warning: {warning}");
    }
    if let Some(source) = untyped_verified_source(to, &inputs, config) {
        eprintln!(
            "einmo: note: signing for verified with the passphrase from {source} — nobody \
             typed it for this run. If that is not what you meant, retract and promote \
             again with --interactive"
        );
    }
    Ok(key)
}

/// Where a verified-stage passphrase came from when nobody supplied it to
/// this run — the environment, or a stored `einmo.toml` value, which may sit
/// in ANY directory above the suite. `None` when it was given on the command
/// line, on standard input, or will be typed at the prompt.
fn untyped_verified_source(
    to: Stage,
    inputs: &KeyCascadeInputs<'_>,
    config: &TestConfig,
) -> Option<&'static str> {
    if to != Stage::Verified
        || inputs.interactive
        || inputs.cli_passphrase.is_some()
        || inputs.stdin_passphrase.is_some()
    {
        return None;
    }
    if inputs.env_passphrase.is_some() {
        Some("the EINMO_PASSPHRASE environment variable")
    } else if config.stage_passphrase(to).is_some() {
        Some("`[signing] verified` in an einmo.toml (this suite's, or one in a directory above it)")
    } else {
        None
    }
}

/// Warn on stderr when the key about to sign for a person — the verified
/// stage's — comes from a passphrase short enough to be guessed. Advisory.
fn warn_if_guessable(stage: Stage, key: &KeySource) {
    if stage == Stage::Verified
        && let Some(warning) = crate::config::passphrase_guessability(key.passphrase())
    {
        eprintln!("einmo: warning: {warning}");
    }
}

fn cmd_restamp(args: RestampArgs) -> Result<ExitCode> {
    let stage = Stage::parse(&args.stage)?;
    let mut config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    if let Some(limit) = args.walk_depth_limit {
        config = config.with_walk_depth_limit(limit);
    }
    // The passphrase line first, then any file names (as `promote`).
    let stdin_passphrase = if args.stdin_passphrase {
        Some(read_stdin_line()?)
    } else {
        None
    };
    let files = resolve_files(args.files)?;
    let ids = files_ref_to_ids(&files, &config)?;
    require_named_at(ids.as_deref(), stage, &config, "restamp")?;
    note_live_review(&args.work_dir, "Restamping");
    let suite = EinmoSuite::scan(EinmoDirectory::new(config.clone()), None)?;
    // At verified, say what is there BEFORE the passphrase is asked for,
    // as `promote` does. A version-1 stamp does not sign its stage name:
    // a file whose `stage:checked` stamp was relabelled looks, to this
    // command, like one this key attested, and re-attesting it makes that
    // permanent. The person is the check.
    if stage == Stage::Verified {
        let dir = config.stage_dir(stage);
        let (present, _) =
            crate::stage::walk_input_tree_reporting(&dir, config.walk_depth_limit())?;
        let named: Option<Vec<PathBuf>> = ids.as_ref().map(|ids| {
            ids.iter()
                .map(|id| crate::stage::mirror_input_path(Path::new(id.as_str())))
                .collect()
        });
        let listed: Vec<&PathBuf> = present
            .iter()
            .filter(|rel| !rel.starts_with("flagged"))
            .filter(|rel| named.as_ref().is_none_or(|named| named.contains(rel)))
            .collect();
        eprintln!(
            "einmo: about to re-attest, under your key, every artifact below that carries its \
             version-1 `stage:verified` stamp ({} at verified{}):",
            listed.len(),
            if args.filter.is_some() {
                ", before --filter"
            } else {
                ""
            }
        );
        for rel in &listed {
            eprintln!("  {}", rel.display());
        }
        eprintln!(
            "einmo: a version-1 stamp does not say which stage it was made for. If any of \
             these is one you did not attest at verified, stop now."
        );
    }
    let key = resolve_promotion_key(
        stage,
        args.passphrase.as_deref(),
        args.interactive,
        &config,
        stdin_passphrase,
        false,
    )?;
    let report = suite.restamp(stage, &key, args.filter.as_deref(), ids.as_deref())?;
    let suite_name = crate::SignatureSuite::MlDsa65Ed25519Argon2idV1.identifier();
    if args.json {
        let paths = |paths: &[PathBuf]| -> Vec<String> {
            paths.iter().map(|p| p.display().to_string()).collect()
        };
        println!(
            "{}",
            serde_json::json!({
                "stage": stage.to_string(),
                "suite": suite_name,
                "pubkey": report.pubkey_hex,
                "signer": crate::signature::signer_identity(&report.pubkey_hex),
                "non_human": report.non_human,
                "restamped": paths(&report.restamped),
                "already": paths(&report.already),
                "not_signed_by_this_key": paths(&report.not_signed_by_this_key),
            })
        );
    } else {
        println!(
            "restamped {} artifact(s) at {stage} under {suite_name} (key {}…){}",
            report.restamped.len(),
            crate::signature::short_signer(&report.pubkey_hex, 16),
            if report.non_human {
                " — the computer key: anyone can make this stamp"
            } else {
                ""
            }
        );
        if !report.already.is_empty() {
            println!(
                "{} already carried this key's stamp under that suite",
                report.already.len()
            );
        }
        if !report.not_signed_by_this_key.is_empty() {
            println!(
                "{} left alone: this key has no {stage} stamp on them, and only whoever \
                 signed them can re-attest:",
                report.not_signed_by_this_key.len()
            );
            for path in &report.not_signed_by_this_key {
                println!("  {}", visible_text(&path.display().to_string()));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_flag(args: FlagArgs) -> Result<ExitCode> {
    let stage = Stage::parse(&args.stage)?;
    let mut config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    if let Some(limit) = args.walk_depth_limit {
        config = config.with_walk_depth_limit(limit);
    }
    let files = resolve_files(args.files)?;
    let ids = files_ref_to_ids(&files, &config)?;
    require_named_at(ids.as_deref(), stage, &config, "flag")?;
    note_live_review(&args.work_dir, "Flagging");
    let suite = EinmoSuite::scan(EinmoDirectory::new(config), None)?;
    let report = suite.flag(stage, &args.reason, args.filter.as_deref(), ids.as_deref())?;
    if args.json {
        println!("{{\"flagged\":{}}}", report.flagged.len());
    } else {
        println!("flagged {} file(s) from {stage}", report.flagged.len());
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_retract(args: RetractArgs) -> Result<ExitCode> {
    let stage = Stage::parse(&args.stage)?;
    let mut config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    if let Some(limit) = args.walk_depth_limit {
        config = config.with_walk_depth_limit(limit);
    }
    let files = resolve_files(args.files)?;
    let ids = files_ref_to_ids(&files, &config)?;
    let suite = EinmoSuite::scan(EinmoDirectory::new(config), None)?;
    note_live_review(&args.work_dir, "Retracting");
    let report = suite.retract(stage, args.filter.as_deref(), ids.as_deref())?;
    if ids.is_some() && report.retracted.is_empty() {
        return Err(EinmoError::Config(format!(
            "none of the named cases has an artifact at {stage} or after it, so there is \
             nothing to retract (run `einmo list` to see where they are). Nothing was done"
        )));
    }
    if args.json {
        println!("{{\"retracted\":{}}}", report.retracted.len());
    } else {
        println!("retracted {} artifact(s):", report.retracted.len());
        for (st, path) in &report.retracted {
            println!("  {st}/{}", path.display());
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_compare(args: CompareArgs) -> Result<ExitCode> {
    let a = Stage::parse(&args.stage_a)?;
    let b = Stage::parse(&args.stage_b)?;
    let mut config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    if let Some(limit) = args.walk_depth_limit {
        config = config.with_walk_depth_limit(limit);
    }
    let sections = if args.require_comments_match {
        MatchSections::InputOutputComments
    } else {
        MatchSections::InputOutput
    };
    let files = resolve_files(args.files)?;
    for given in &files {
        let id = known_case_id(given, &config)?;
        if !is_at_stage(&id, a, &config) && !is_at_stage(&id, b, &config) {
            return Err(EinmoError::Config(format!(
                "`{id}` has no artifact at {a} or at {b}, so there is nothing to compare \
                 (run `einmo list` to see where it is)"
            )));
        }
    }
    let result = crate::compare(&config, a, b, sections, files_ref(&files))?;

    if args.json {
        println!(
            "{{\"matching\":{},\"differing\":{},\"only_in_a\":{},\"only_in_b\":{},\"tampered\":{}}}",
            result.matching.len(),
            result.differing.len(),
            result.only_in_a.len(),
            result.only_in_b.len(),
            result.tampered.len()
        );
    } else {
        println!(
            "{a} vs {b}: {} matching, {} differing, {} only-in-{a}, {} only-in-{b}, {} tampered",
            result.matching.len(),
            result.differing.len(),
            result.only_in_a.len(),
            result.only_in_b.len(),
            result.tampered.len()
        );
        for entry in &result.differing {
            println!(
                "  differing {} [{}]",
                entry.rel_path.display(),
                entry.sections.join(", ")
            );
            if args.diff {
                print!("{}", differing_sections_diff(&config, a, b, entry));
            }
        }
        if args.root_cause {
            for root in crate::compare::root_causes(&result) {
                println!(
                    "  root-cause candidate {} (no differing case lies below it)",
                    root.display()
                );
            }
        }
    }
    if args.require_match && !result.is_clean() {
        eprintln!("einmo: {a} does not match {b}.");
        eprintln!("  burden: the producer of the divergent output must repair or escalate.");
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

/// (`EIMP-22` §S.11, prototype.) `einmo stats`: numbers about one stage's
/// results. Read-only; every number names what it is out of.
fn cmd_stats(args: StatsArgs) -> Result<ExitCode> {
    use std::fmt::Write as _;
    let config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    config.ensure_readable()?;
    let held = |name: Option<&str>| -> Result<Option<Stage>> {
        let Some(name) = name else { return Ok(None) };
        let stage = Stage::parse(name)?;
        if stage == Stage::Generated {
            return Err(EinmoError::Config(
                "`generated` is the work file: give output, checked or verified. Nothing was \
                 counted"
                    .to_string(),
            ));
        }
        Ok(Some(stage))
    };
    let stage = held(args.stage.as_deref())?.unwrap_or(Stage::Output);
    let against = held(args.against.as_deref())?;
    if against == Some(stage) {
        return Err(EinmoError::Config(format!(
            "`--against {stage}` is the stage being counted: give another. Nothing was counted"
        )));
    }

    let here = StageCount::of(&config, stage)?;
    let cases = here.cases();
    let mut statuses: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let (mut bytes, mut lines) = (0usize, 0usize);
    let mut largest: Option<(String, usize)> = None;
    let mut tables: Vec<TableCount> = Vec::new();
    for (name, file) in &here.usable {
        *statuses
            .entry(file.metadata().status.to_string())
            .or_default() += 1;
        let output = file
            .section("OUTPUT")
            .map_or("", crate::format::Section::body);
        bytes += output.len();
        lines += output.lines().count();
        if largest
            .as_ref()
            .is_none_or(|(_, most)| output.len() > *most)
        {
            largest = Some((name.clone(), output.len()));
        }
        // Whether a result is a table does not depend on how many of its
        // rows the caller calls headings.
        if let Some(table) = crate::render::render(output) {
            tables.push(TableCount {
                case: name.clone(),
                renderer: table.renderer,
                headings: table.rows.iter().take(args.header_rows).cloned().collect(),
                columns: crate::stats::table_summary(output, args.header_rows),
            });
        }
    }
    let comparison = against
        .map(|other| {
            StageCount::of(&config, other).map(|there| (other, Against::of(&here, &there)))
        })
        .transpose()?;
    // Anything that kept a file out of the numbers: a script must not
    // read a clean exit as "every file was counted".
    let left_out = !here.unreadable.is_empty()
        || !here.misnamed.is_empty()
        || !here.not_cases.is_empty()
        || comparison
            .as_ref()
            .is_some_and(|(_, against)| against.not_compared > 0);
    let exit = if left_out {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    };

    if args.json {
        let column = |c: &crate::stats::ColumnSummary| {
            serde_json::json!({
                "values": c.values, "distinct_as_text": c.distinct, "empty": c.empty,
                "numeric": c.numeric.as_ref().map(|n| {
                    let middle: Vec<&String> =
                        std::iter::once(&n.middle.0).chain(n.middle.1.as_ref()).collect();
                    serde_json::json!({
                        "least": n.least, "greatest": n.greatest, "middle": middle,
                    })
                }),
            })
        };
        println!(
            "{}",
            serde_json::json!({
                "stage": stage.dir_name(),
                "stage_is_there": here.there,
                "cases": cases,
                "left_out": left_out,
                "flagged_not_counted": here.flagged.len(),
                "not_cases": here.not_cases,
                "header_rows": args.header_rows,
                "unreadable": here.unreadable,
                "signed_as_another_case": here.misnamed,
                "status": statuses,
                "output_bytes": bytes,
                "output_lines": lines,
                "largest": largest.as_ref().map(|(name, size)| serde_json::json!({"case": name, "bytes": size})),
                "tables": tables.iter().map(|table| serde_json::json!({
                    "case": table.case,
                    "divided_as": table.renderer,
                    "left_out_as_headings": table.headings,
                    "columns": table.columns.as_ref().map(|columns| columns.iter().map(column).collect::<Vec<_>>()),
                })).collect::<Vec<_>>(),
                "against": comparison.as_ref().map(|(other, against)| serde_json::json!({
                    "stage": other.dir_name(),
                    "stage_is_there": against.there,
                    "names_at_either": against.names,
                    "matching": against.same,
                    "differing": against.differ,
                    "only_here": against.only_here,
                    "only_there": against.only_there,
                    "here_and_flagged_there": against.flagged_there,
                    "there_and_flagged_here": against.flagged_here,
                    "flagged_and_at_neither": against.flagged_only,
                    "not_compared": against.not_compared,
                })),
            })
        );
        return Ok(exit);
    }

    let mut report = String::new();
    let _ = writeln!(
        report,
        "{stage}: {cases} case(s){}",
        if here.there {
            ""
        } else {
            " — the suite has no such directory"
        }
    );
    let status: Vec<String> = statuses
        .iter()
        .map(|(status, count)| format!("{status} {count} of {cases}"))
        .collect();
    if !status.is_empty() {
        let _ = writeln!(report, "  status          {}", status.join(", "));
    }
    let unusable = here.unreadable.len() + here.misnamed.len();
    let _ = writeln!(report, "  could not use   {unusable} of {cases}");
    let named = |names: &[String]| {
        names
            .iter()
            .map(|name| one_line(name))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if !here.unreadable.is_empty() {
        let _ = writeln!(
            report,
            "    unreadable              {}: {}",
            here.unreadable.len(),
            named(&here.unreadable)
        );
    }
    if !here.misnamed.is_empty() {
        let _ = writeln!(
            report,
            "    signed as another case  {}: {}",
            here.misnamed.len(),
            named(&here.misnamed)
        );
    }
    if !here.flagged.is_empty() {
        let _ = writeln!(
            report,
            "  flagged         {} more, in the stage's flagged sink, not counted above",
            here.flagged.len()
        );
    }
    if !here.not_cases.is_empty() {
        let _ = writeln!(
            report,
            "  not cases       {} entr(ies) there are not cases and were not counted: {}",
            here.not_cases.len(),
            named(&here.not_cases)
        );
    }
    let read = here.usable.len();
    if let Some((name, size)) = &largest {
        let _ = writeln!(
            report,
            "  OUTPUT          {bytes} byte(s) and {lines} line(s) in the {read} read; the \
             largest is {} ({size} byte(s))",
            visible_text(name)
        );
    }
    let _ = writeln!(
        report,
        "  tables          {} of {read} have an OUTPUT the review page draws as a table{}",
        tables.len(),
        if tables.is_empty() || args.tables {
            ""
        } else {
            " (--tables lists their columns)"
        }
    );
    if args.header_rows > 0 {
        let _ = writeln!(
            report,
            "    (--header-rows {0}: the first {0} row(s) of every table are left out of its \
             columns as headings, whether or not they are)",
            args.header_rows
        );
    }
    if args.tables && !tables.is_empty() {
        let _ = writeln!(
            report,
            "    (\"distinct\" counts cells as text; of cells equal as numbers the first \
             written is given as least and the last as greatest)"
        );
        if tables.iter().any(|table| table.renderer == "csv") {
            let _ = writeln!(
                report,
                "    (a csv result is divided at every comma: a number written with one, as \
                 1,000 or 0,95, is not one cell)"
            );
        }
    }
    if args.tables {
        for table in &tables {
            let _ = writeln!(
                report,
                "    {} ({}): {} row(s), {} column(s)",
                visible_text(&table.case),
                table.renderer,
                table
                    .columns
                    .as_ref()
                    .and_then(|columns| columns.first())
                    .map_or(0, |c| c.values),
                table
                    .columns
                    .as_ref()
                    .map_or_else(|| table.headings.first().map_or(0, Vec::len), Vec::len)
            );
            for row in &table.headings {
                let _ = writeln!(
                    report,
                    "      left out as headings: {}",
                    row.iter()
                        .map(|cell| one_line(cell))
                        .collect::<Vec<_>>()
                        .join(" | ")
                );
            }
            let Some(columns) = &table.columns else {
                let _ = writeln!(report, "      no rows are left after the headings");
                continue;
            };
            for (index, column) in columns.iter().enumerate() {
                let numbers = column.numeric.as_ref().map_or_else(
                    || "not all plain numbers".to_string(),
                    |n| {
                        let middle = match &n.middle {
                            (one, None) => format!("middle {}", visible_text(one)),
                            (low, Some(high)) => format!(
                                "middle between {} and {}",
                                visible_text(low),
                                visible_text(high)
                            ),
                        };
                        format!(
                            "least {}, greatest {}, {middle}",
                            visible_text(&n.least),
                            visible_text(&n.greatest)
                        )
                    },
                );
                let _ = writeln!(
                    report,
                    "      column {}: {} distinct of {}, {} empty; {numbers}",
                    index + 1,
                    column.distinct,
                    column.values,
                    column.empty
                );
            }
        }
    }
    if let Some((other, against)) = &comparison {
        let _ = writeln!(
            report,
            "against {other}{}, over the {} case name(s) at either:",
            if against.there {
                ""
            } else {
                " (the suite has no such directory)"
            },
            against.names
        );
        for (count, what) in [
            (against.same, "the same (INPUT and OUTPUT)".to_string()),
            (against.differ, "differ".to_string()),
            (against.only_here, format!("only at {stage}")),
            (against.only_there, format!("only at {other}")),
            (
                against.flagged_there,
                format!("at {stage}, and flagged at {other}"),
            ),
            (
                against.flagged_here,
                format!("at {other}, and flagged at {stage}"),
            ),
            (against.flagged_only, "flagged, and at neither".to_string()),
            (
                against.not_compared,
                "could not be compared (unreadable, or signed as another case, at either)"
                    .to_string(),
            ),
        ] {
            let _ = writeln!(report, "  {count:>6}  {what}");
        }
    }
    print!("{report}");
    Ok(exit)
}

/// A result that is a table, for `einmo stats`.
struct TableCount {
    case: String,
    /// `tsv` or `csv`: how the text was divided into cells.
    renderer: &'static str,
    /// The rows left out as headings, as the caller asked.
    headings: Vec<Vec<String>>,
    /// The columns of the rest; none if no rows are left.
    columns: Option<Vec<crate::stats::ColumnSummary>>,
}

/// What `einmo stats` found of one stage. Every entry of the stage's
/// directory is in exactly one of these.
struct StageCount {
    /// Whether the suite has the stage's directory at all.
    there: bool,
    /// The cases whose file reads and is signed as that case.
    usable: std::collections::BTreeMap<String, crate::EinmoFile>,
    /// The cases whose file cannot be read.
    unreadable: Vec<String>,
    /// The cases whose file reads and was signed as another case: every
    /// signature on it is genuine, for the other.
    misnamed: Vec<String>,
    /// The cases in the stage's flagged sink.
    flagged: Vec<String>,
    /// Everything else there, each with what it is.
    not_cases: Vec<String>,
}

impl StageCount {
    fn cases(&self) -> usize {
        self.usable.len() + self.unreadable.len() + self.misnamed.len()
    }

    fn of(config: &TestConfig, stage: Stage) -> Result<StageCount> {
        let dir = config.stage_dir(stage);
        let mut count = StageCount {
            there: dir.symlink_metadata().is_ok(),
            usable: std::collections::BTreeMap::new(),
            unreadable: Vec::new(),
            misnamed: Vec::new(),
            flagged: Vec::new(),
            not_cases: Vec::new(),
        };
        if !count.there {
            return Ok(count);
        }
        // A link that leads nowhere is there, and is not an empty stage.
        std::fs::read_dir(&dir).map_err(|source| EinmoError::Io {
            path: dir.clone(),
            source,
        })?;
        let (present, dotted) =
            crate::stage::walk_input_tree_reporting(&dir, config.walk_depth_limit())?;
        let name_of = |rel: &Path| rel.to_string_lossy().replace('\\', "/");
        count.not_cases = dotted.iter().map(|rel| name_of(rel)).collect();
        for rel in present {
            let artifact = name_of(&rel);
            let Some(name) = artifact.strip_suffix(".einmo") else {
                count.not_cases.push(artifact);
                continue;
            };
            if crate::stage::is_in_flagged_sink(&rel, config.flagged_dir_name()) {
                let inside: PathBuf = rel.components().skip(1).collect();
                let inside = name_of(&inside);
                count
                    .flagged
                    .push(inside.strip_suffix(".einmo").unwrap_or(&inside).to_string());
                continue;
            }
            match crate::EinmoFile::from_file(&dir.join(&rel)) {
                Err(_) => count.unreadable.push(name.to_string()),
                Ok(file) if file.metadata().test.replace('\\', "/") != name => {
                    count.misnamed.push(name.to_string());
                }
                Ok(file) => {
                    count.usable.insert(name.to_string(), file);
                }
            }
        }
        // What the walk passes over without a word: a link that leads
        // nowhere, a pipe or socket, a directory with nothing in it.
        unwalked(
            &dir,
            &dir,
            0,
            config.walk_depth_limit(),
            &mut count.not_cases,
        );
        count.not_cases.sort();
        Ok(count)
    }
}

/// The entries under `dir` that a walk for cases neither returns nor
/// reports, each with what it is. Dot-entries are the walk's to report.
fn unwalked(root: &Path, dir: &Path, depth: usize, limit: usize, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        match std::fs::metadata(&path) {
            Err(_) => out.push(format!("{rel} (a link that leads nowhere, or unreadable)")),
            Ok(kind) if kind.is_file() => {}
            Ok(kind) if kind.is_dir() => {
                let empty =
                    std::fs::read_dir(&path).is_ok_and(|mut inside| inside.next().is_none());
                if empty {
                    out.push(format!("{rel} (a directory with nothing in it)"));
                } else if depth < limit {
                    unwalked(root, &path, depth + 1, limit, out);
                }
            }
            Ok(_) => out.push(format!("{rel} (not a regular file)")),
        }
    }
}

/// How two stages compare, case name by case name. Every name at either
/// stage — flagged there or not — is in exactly one count.
struct Against {
    /// Whether the suite has the other stage's directory.
    there: bool,
    /// How many case names there are at either stage.
    names: usize,
    same: usize,
    differ: usize,
    only_here: usize,
    only_there: usize,
    /// At this stage, and in the other's flagged sink.
    flagged_there: usize,
    /// At the other stage, and in this one's flagged sink.
    flagged_here: usize,
    /// In a flagged sink and at neither stage.
    flagged_only: usize,
    /// At both or one, where a file cannot be read or was signed as
    /// another case: never counted as the same or as differing.
    not_compared: usize,
}

impl Against {
    fn of(here: &StageCount, there: &StageCount) -> Against {
        /// Where a case name stands at one stage.
        enum At<'a> {
            Usable(&'a crate::EinmoFile),
            Unusable,
            Flagged,
            Absent,
        }
        fn at<'a>(stage: &'a StageCount, name: &str) -> At<'a> {
            if let Some(file) = stage.usable.get(name) {
                At::Usable(file)
            } else if stage
                .unreadable
                .iter()
                .chain(&stage.misnamed)
                .any(|n| n == name)
            {
                At::Unusable
            } else if stage.flagged.iter().any(|n| n == name) {
                At::Flagged
            } else {
                At::Absent
            }
        }
        let names: std::collections::BTreeSet<&String> = [here, there]
            .into_iter()
            .flat_map(|stage| {
                stage
                    .usable
                    .keys()
                    .chain(&stage.unreadable)
                    .chain(&stage.misnamed)
                    .chain(&stage.flagged)
            })
            .collect();
        let mut against = Against {
            there: there.there,
            names: names.len(),
            same: 0,
            differ: 0,
            only_here: 0,
            only_there: 0,
            flagged_there: 0,
            flagged_here: 0,
            flagged_only: 0,
            not_compared: 0,
        };
        let body = |file: &crate::EinmoFile, section: &str| {
            file.section(section)
                .map(|section| section.body().to_string())
        };
        for name in names {
            match (at(here, name), at(there, name)) {
                (At::Unusable, _) | (_, At::Unusable) => against.not_compared += 1,
                (At::Usable(a), At::Usable(b)) => {
                    if body(a, "INPUT") == body(b, "INPUT")
                        && body(a, "OUTPUT") == body(b, "OUTPUT")
                    {
                        against.same += 1;
                    } else {
                        against.differ += 1;
                    }
                }
                (At::Usable(_), At::Absent) => against.only_here += 1,
                (At::Absent, At::Usable(_)) => against.only_there += 1,
                (At::Usable(_), At::Flagged) => against.flagged_there += 1,
                (At::Flagged, At::Usable(_)) => against.flagged_here += 1,
                (At::Flagged | At::Absent, At::Flagged | At::Absent) => against.flagged_only += 1,
            }
        }
        against
    }
}

/// One line of a report from text einmo did not write: what cannot be
/// seen is shown ([`visible_text`]), and a line break or tab is shown as
/// its picture, so the text cannot pass for further lines of the report.
fn one_line(text: &str) -> String {
    visible_text(text).replace('\n', "␤").replace('\t', "␉")
}

/// What `einmo state` found at one stage.
enum StageRead {
    /// The stage's directory is there and could not be walked.
    Unreadable(String),
    /// What it holds.
    Held {
        /// Each case, and its artifact or why that cannot be used.
        cases: Vec<(String, std::result::Result<crate::EinmoFile, String>)>,
        /// The cases in the stage's flagged sink, by name.
        flagged: Vec<String>,
        /// Entries the stage holds that are not cases.
        extraneous: Vec<String>,
    },
}

/// (`EIMP-22` §S.12, prototype.) `einmo state`: each statement of the
/// suite, at each stage that holds a case, with the cases it fails for.
/// Exits 1 if any statement fails at any stage or is about no case at
/// all, if a stage cannot be read, or if a stage holds what is not a case.
fn cmd_state(args: StateArgs) -> Result<ExitCode> {
    use std::fmt::Write as _;
    let config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    config.ensure_readable()?;
    let only = args.stage.as_deref().map(Stage::parse).transpose()?;
    if only == Some(Stage::Generated) {
        return Err(EinmoError::Config(
            "`generated` is the work file: give output, checked or verified. Nothing was checked"
                .to_string(),
        ));
    }
    let statements = crate::statement::load(config.work_dir())?;
    if statements.is_empty() {
        println!("no statements: this suite has no `statements/*.toml` (see `einmo state --help`)");
        return Ok(ExitCode::SUCCESS);
    }
    // Every case at every stage, read once.
    let mut held: Vec<(Stage, StageRead)> = Vec::new();
    for stage in [Stage::Output, Stage::Checked, Stage::Verified] {
        if only.is_some_and(|only| only != stage) {
            continue;
        }
        let dir = config.stage_dir(stage);
        // `symlink_metadata`: a link that leads nowhere is there.
        if dir.symlink_metadata().is_err() {
            continue;
        }
        let (present, extraneous) =
            match crate::stage::walk_input_tree_reporting(&dir, config.walk_depth_limit()) {
                Ok(found) => found,
                Err(error) => {
                    held.push((stage, StageRead::Unreadable(error.to_string())));
                    continue;
                }
            };
        let name_of = |rel: &Path| {
            let artifact = rel.to_string_lossy().replace('\\', "/");
            artifact
                .strip_suffix(".einmo")
                .unwrap_or(&artifact)
                .to_string()
        };
        let (mut cases, mut flagged) = (Vec::new(), Vec::new());
        for rel in present {
            if crate::stage::is_in_flagged_sink(&rel, config.flagged_dir_name()) {
                let inside: PathBuf = rel.components().skip(1).collect();
                flagged.push(name_of(&inside));
                continue;
            }
            let name = name_of(&rel);
            let file = crate::EinmoFile::from_file(&dir.join(&rel))
                .map_err(|e| e.to_string())
                .and_then(|file| {
                    // Every signature on a file copied over another case
                    // is genuine — for the other case.
                    let signed_as = file.metadata().test.replace('\\', "/");
                    if signed_as == name {
                        Ok(file)
                    } else {
                        Err(format!(
                            "this file was signed as the case `{signed_as}`, not as this one"
                        ))
                    }
                });
            cases.push((name, file));
        }
        let extraneous: Vec<String> = extraneous
            .iter()
            .map(|rel| rel.to_string_lossy().into_owned())
            .collect();
        if cases.is_empty() && flagged.is_empty() && extraneous.is_empty() {
            continue;
        }
        held.push((
            stage,
            StageRead::Held {
                cases,
                flagged,
                extraneous,
            },
        ));
    }

    let mut report = String::new();
    let mut failed = false;
    for statement in &statements {
        let mut about_counts: Vec<(Stage, usize)> = Vec::new();
        let mut stages = Vec::new();
        if !args.json {
            let _ = writeln!(
                report,
                "{}: {} (about {})",
                one_line(&statement.name),
                one_line(&statement.says),
                one_line(&statement.about)
            );
            let _ = writeln!(
                report,
                "  einmo checks: {}",
                one_line(&statement.check_in_words())
            );
        }
        for (stage, read) in &held {
            let name = stage.dir_name();
            let (cases, flagged) = match read {
                StageRead::Unreadable(why) => {
                    failed = true;
                    if args.json {
                        stages.push(serde_json::json!({
                            "stage": name, "state": "unreadable", "holds": false, "why": why,
                        }));
                    } else {
                        let _ = writeln!(report, "  {name:<9} CANNOT BE READ: {}", one_line(why));
                    }
                    continue;
                }
                StageRead::Held { cases, flagged, .. } => (cases, flagged),
            };
            let verdict = statement.verdict(
                cases
                    .iter()
                    .map(|(name, file)| (name.as_str(), file.as_ref().map_err(String::as_str))),
            );
            let flagged_about = flagged
                .iter()
                .filter(|case| statement.is_about(case))
                .count();
            about_counts.push((*stage, verdict.about));
            failed |= !verdict.fails.is_empty();
            let state = if verdict.about == 0 {
                "no-case"
            } else if verdict.holds() {
                "holds"
            } else {
                "fails"
            };
            if args.json {
                stages.push(serde_json::json!({
                    "stage": name,
                    "state": state,
                    "holds": verdict.holds(),
                    "about": verdict.about,
                    "of": verdict.of,
                    "flagged_about_not_looked_at": flagged_about,
                    "fails": verdict.fails.iter().map(|f| serde_json::json!({
                        "case": f.case, "why": f.why,
                    })).collect::<Vec<_>>(),
                }));
                continue;
            }
            let aside = if flagged_about == 0 {
                String::new()
            } else {
                format!("; {flagged_about} flagged case(s) it is about were not looked at")
            };
            let of = verdict.of;
            match state {
                "no-case" => {
                    let _ = writeln!(
                        report,
                        "  {name:<9} about none of the {of} case(s) there{aside}"
                    );
                }
                "holds" => {
                    let _ = writeln!(
                        report,
                        "  {name:<9} holds over {} of the {of} case(s) there{aside}",
                        verdict.about
                    );
                }
                _ => {
                    let _ = writeln!(
                        report,
                        "  {name:<9} FAILS for {} of the {} case(s) it is about ({of} there){aside}",
                        verdict.fails.len(),
                        verdict.about
                    );
                    for fail in &verdict.fails {
                        let _ = writeln!(
                            report,
                            "    {}: {}",
                            one_line(&fail.case),
                            one_line(&fail.why)
                        );
                    }
                }
            }
        }
        let about_any = about_counts.iter().any(|(_, about)| *about > 0);
        if !about_any {
            failed = true;
            if !args.json {
                let _ = writeln!(
                    report,
                    "  ABOUT NO CASE at any stage: a statement about nothing does not hold"
                );
            }
        }
        // The same sentence over fewer cases is a weaker sentence.
        let differ = about_counts.windows(2).any(|pair| pair[0].1 != pair[1].1);
        if differ && !args.json {
            let counts: Vec<String> = about_counts
                .iter()
                .map(|(stage, about)| format!("{about} at {stage}"))
                .collect();
            let _ = writeln!(
                report,
                "  note: it is about a different number of cases at each stage: {}",
                counts.join(", ")
            );
        }
        if args.json {
            let _ = writeln!(
                report,
                "{}",
                serde_json::json!({
                    "statement": statement.name,
                    "says": statement.says,
                    "about": statement.about,
                    "einmo_checks": statement.check_in_words(),
                    "about_any_case": about_any,
                    "stages": stages,
                })
            );
        }
    }
    // What a stage holds that is not a case: never passed over in silence.
    for (stage, read) in &held {
        let StageRead::Held { extraneous, .. } = read else {
            continue;
        };
        if extraneous.is_empty() {
            continue;
        }
        failed = true;
        if args.json {
            let _ = writeln!(
                report,
                "{}",
                serde_json::json!({ "stage": stage.dir_name(), "not_cases": extraneous })
            );
        } else {
            let names: Vec<String> = extraneous.iter().map(|name| one_line(name)).collect();
            let _ = writeln!(
                report,
                "{stage} holds {} entr(ies) that are not cases and were not looked at: {}",
                extraneous.len(),
                names.join(", ")
            );
        }
    }
    print!("{report}");
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// Where `path` will be once made, with every link in the part of it that
/// exists followed: the deepest ancestor that exists, canonical, and the
/// rest appended. Nothing is created.
fn resolved_before_creation(path: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| EinmoError::io(path, e))?
            .join(path)
    };
    let mut rest = Vec::new();
    let mut existing = absolute.as_path();
    // `symlink_metadata`: a dangling link exists, and is not followed.
    while existing.symlink_metadata().is_err() {
        let Some(parent) = existing.parent() else {
            break;
        };
        if let Some(name) = existing.file_name() {
            rest.push(name.to_os_string());
        }
        existing = parent;
    }
    let mut resolved = existing
        .canonicalize()
        .map_err(|e| EinmoError::io(existing, e))?;
    for name in rest.into_iter().rev() {
        if name == ".." || name == "." {
            return Err(EinmoError::Config(format!(
                "`{}` names a directory by `..` through one that does not exist. Nothing was run",
                path.display()
            )));
        }
        resolved.push(name);
    }
    Ok(resolved)
}

/// Renames a what-if run's directories away from a suite's names when
/// dropped, on every way out of the run that unwinds: what is left must
/// not be laid out as a suite.
struct NotASuite<'a>(&'a Path);

impl Drop for NotASuite<'_> {
    fn drop(&mut self) {
        let _ = std::fs::rename(self.0.join("input"), self.0.join("inputs-used"));
        let _ = std::fs::rename(self.0.join("generated"), self.0.join("results"));
        // The stage directories the run made and left empty go
        // (`remove_dir` removes nothing that holds anything).
        for stage in [Stage::Output, Stage::Checked, Stage::Verified] {
            let _ = std::fs::remove_dir(self.0.join(stage.dir_name()));
        }
    }
}

/// (`EIMP-22` §S.10, prototype.) `einmo what-if`: run the evaluator in a
/// copy of the suite's inputs made outside the suite, and say how the
/// results differ from what the suite holds. einmo itself only reads the
/// suite, and the evaluator is started in the copy.
fn cmd_what_if(args: WhatIfArgs) -> Result<ExitCode> {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;
    let config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    config.ensure_readable()?;
    let refuse = |why: String| Err(EinmoError::Config(format!("{why}. Nothing was run")));
    let against = args.against.as_deref().map(Stage::parse).transpose()?;
    if against == Some(Stage::Generated) {
        return refuse(
            "`generated` is the work file, not something a result is held at: compare with \
             output, checked or verified"
                .to_string(),
        );
    }

    // Everything is decided before anything is made, so that a refusal
    // leaves no directory behind and removes none.
    //
    // Where the run goes: outside the suite, wherever the suite's
    // directories really are (a stage directory may be a link).
    let out = args.out.clone().unwrap_or_else(|| {
        let moment = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        std::env::temp_dir().join(format!("einmo-what-if-{}-{moment}", std::process::id()))
    });
    let shown_out = out.display().to_string();
    let out = resolved_before_creation(&out)?;
    let mut of_the_suite = vec![config.work_dir().to_path_buf(), config.input_path()];
    of_the_suite.extend(Stage::ALL.iter().map(|&stage| config.stage_dir(stage)));
    of_the_suite.push(config.stage_dir_for_notes());
    for dir in of_the_suite {
        // One that does not exist holds nothing a run could touch.
        let Ok(dir) = dir.canonicalize() else {
            continue;
        };
        if out.starts_with(&dir) || dir.starts_with(&out) {
            return refuse(format!(
                "`{shown_out}` is inside the suite, or holds part of it (`{}`): a what-if run \
                 goes outside the suite",
                dir.display()
            ));
        }
    }
    match std::fs::read_dir(&out) {
        Ok(mut entries) => {
            if entries.next().is_some() {
                return refuse(format!("`{shown_out}` exists and is not empty"));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return refuse(format!("`{shown_out}` cannot be used: {e}")),
    }

    // The case asked about, and the input to run it on.
    let inputs = crate::stage::walk_input_tree(&config.input_path(), config.walk_depth_limit())?;
    let substituted = match (&args.case, &args.input) {
        (Some(case), Some(input)) => {
            let rel = crate::transitions::normalize_file_path(case, &config);
            // The name as given first: an input may itself end in `.einmo`.
            let without = rel
                .to_string_lossy()
                .strip_suffix(".einmo")
                .map(PathBuf::from);
            let rel = [Some(rel.clone()), without]
                .into_iter()
                .flatten()
                .find(|candidate| inputs.contains(candidate));
            let Some(rel) = rel else {
                return refuse(format!(
                    "`{}` is not one of the suite's inputs",
                    visible_text(&case.to_string_lossy())
                ));
            };
            let bytes = std::fs::read(input).map_err(|e| EinmoError::io(input, e))?;
            Some((rel, bytes))
        }
        _ => None,
    };

    // From here things are made, all of them under `out`.
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| EinmoError::Io { path, source }
    };
    std::fs::create_dir_all(&out).map_err(io(&out))?;
    let all = {
        let _not_a_suite = NotASuite(&out);
        for rel in &inputs {
            let to = out.join("input").join(rel);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(io(parent))?;
            }
            match &substituted {
                Some((case, bytes)) if case == rel => {
                    std::fs::write(&to, bytes).map_err(io(&to))?;
                }
                _ => {
                    std::fs::copy(config.input_path().join(rel), &to).map_err(io(&to))?;
                }
            }
        }
        let scratch = TestConfig::new(&out, ValidationLevel::Output)
            .with_walk_depth_limit(config.walk_depth_limit())
            // In every artifact the run writes: a suite that requires its
            // own name refuses these.
            .with_suite_name("what-if (not a suite)");
        let runner = crate::einmo_suite::EinmoTestRunner::new(scratch);
        // The evaluator is started in the copy: what it reads or writes by
        // a relative path is the copy's, not the suite's.
        let quoted = out.join("input").to_string_lossy().replace('\'', "'\\''");
        let evaluator = CommandEvaluator {
            command: format!("cd '{quoted}' || exit 125\n{}", args.command),
            limit: config.duration_limit(),
        };
        runner.evaluate_all(&evaluator)?
    };

    let mut report = String::new();
    let _ = writeln!(
        report,
        "what-if: not part of the suite, and nothing here is attested. einmo only read the \
         suite; the evaluator was started in the copy."
    );
    if let Some((case, bytes)) = &substituted {
        let digest: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let _ = writeln!(report, "  case {}", visible_text(&case.to_string_lossy()));
        let _ = writeln!(report, "  input sha256 {digest}");
    }
    let _ = writeln!(report, "  command {}", visible_text(&args.command));
    let _ = writeln!(report, "  results in {}", out.join("results").display());

    let stages: Vec<Stage> = [Stage::Verified, Stage::Checked, Stage::Output]
        .into_iter()
        .filter(|stage| against.is_none_or(|named| named == *stage))
        .collect();
    let (mut same, mut moved, mut new, mut gone) = (0usize, 0usize, 0usize, 0usize);
    let (mut unreadable, mut errors) = (0usize, 0usize);
    for result in &all.files {
        let artifact = result.rel_path.to_string_lossy();
        let input_rel = PathBuf::from(artifact.strip_suffix(".einmo").unwrap_or(&artifact));
        if substituted
            .as_ref()
            .is_some_and(|(case, _)| *case != input_rel)
        {
            continue;
        }
        let name = input_rel.to_string_lossy();
        let shown = visible_text(&name);
        let Ok(now) = crate::EinmoFile::from_file(&out.join("results").join(&result.rel_path))
        else {
            errors += 1;
            let _ = writeln!(report, "✗ {shown}: the run produced no result");
            continue;
        };
        // The stage to compare with: the one named, or the furthest that
        // holds this case. A file that is there and cannot be read is said
        // to be so, never passed over for a stage below it.
        let mut held = None;
        let mut could_not_read = false;
        for &stage in &stages {
            let path = config.stage_dir(stage).join(&result.rel_path);
            if path.symlink_metadata().is_err() {
                continue;
            }
            match crate::EinmoFile::from_file(&path) {
                Ok(file) => held = Some((stage, file)),
                Err(error) => {
                    could_not_read = true;
                    unreadable += 1;
                    let _ = writeln!(
                        report,
                        "! {shown}: {stage} holds a file that cannot be read, so nothing was \
                         compared: {error}"
                    );
                }
            }
            break;
        }
        if could_not_read {
            continue;
        }
        let errored = now.metadata().status != crate::format::Status::Normal;
        let note = if errored {
            format!(
                " — the what-if result records an error ({})",
                now.metadata().status
            )
        } else {
            String::new()
        };
        let Some((stage, before)) = held else {
            new += 1;
            errors += usize::from(errored);
            let nowhere = against.map_or_else(
                || "the suite holds no result to compare with".to_string(),
                |named| format!("not held at {named}"),
            );
            let _ = writeln!(report, "+ {shown}: new — {nowhere}{note}");
            continue;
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
        let mut differing: Vec<&str> = names
            .into_iter()
            .filter(|name| body(&before, name) != body(&now, name))
            .collect();
        let status_moved = before.metadata().status != now.metadata().status;
        // An error the baseline already records is the baseline; one it
        // does not is the evaluator failing.
        errors += usize::from(errored && status_moved);
        if differing.is_empty() && !status_moved {
            same += 1;
            let _ = writeln!(report, "= {shown}: same as {stage}{note}");
            continue;
        }
        moved += 1;
        let mut what = differing.join(", ");
        if status_moved {
            let _ = write!(
                what,
                "{}status {} -> {}",
                if what.is_empty() { "" } else { ", " },
                before.metadata().status,
                now.metadata().status
            );
        }
        let _ = writeln!(report, "~ {shown}: moved against {stage} ({what}){note}");
        if args.diff || substituted.is_some() {
            for name in differing.drain(..) {
                let _ = writeln!(report, "    --- {stage} {name}");
                let _ = writeln!(report, "    +++ what-if {name}");
                report.push_str(&section_line_diff(
                    &body(&before, name).unwrap_or_default(),
                    &body(&now, name).unwrap_or_default(),
                ));
            }
        }
    }
    // What the suite holds that the run did not produce.
    if substituted.is_none() {
        let produced: Vec<&PathBuf> = all.files.iter().map(|result| &result.rel_path).collect();
        let mut reported: Vec<PathBuf> = Vec::new();
        for &stage in &stages {
            let dir = config.stage_dir(stage);
            let Ok((present, _)) =
                crate::stage::walk_input_tree_reporting(&dir, config.walk_depth_limit())
            else {
                continue;
            };
            for rel in present {
                if rel.starts_with(config.flagged_dir_name())
                    || produced.contains(&&rel)
                    || reported.contains(&rel)
                {
                    continue;
                }
                gone += 1;
                let artifact = rel.to_string_lossy();
                let name = artifact.strip_suffix(".einmo").unwrap_or(&artifact);
                let _ = writeln!(
                    report,
                    "- {}: gone — held at {stage}, and the run produced nothing for it",
                    visible_text(name)
                );
                reported.push(rel);
            }
        }
    }
    let _ = writeln!(report, "{same} same, {moved} moved, {new} new, {gone} gone");
    if unreadable > 0 {
        let _ = writeln!(
            report,
            "{unreadable} held file(s) could not be read and were not compared"
        );
    }
    if errors > 0 {
        let _ = writeln!(
            report,
            "{errors} what-if result(s) records an error the suite's result does not: the \
             evaluator failed, or was stopped"
        );
    }
    print!("{report}");
    for problem in &all.correspondence_failures {
        eprintln!("einmo: the run is incomplete: {problem}");
    }
    Ok(
        if unreadable == 0 && errors == 0 && all.correspondence_failures.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        },
    )
}

/// The line diff of every section `entry` says differs, stage `a` (`-`)
/// against stage `b` (`+`), indented under the entry's own line.
///
/// A file that cannot be read is said to be unreadable rather than shown as
/// empty: an empty side would read as "everything was removed".
fn differing_sections_diff(
    config: &TestConfig,
    a: Stage,
    b: Stage,
    entry: &crate::compare::DiffEntry,
) -> String {
    use std::fmt::Write as _;
    let read =
        |stage: Stage| crate::EinmoFile::from_file(&config.stage_dir(stage).join(&entry.rel_path));
    let (file_a, file_b) = match (read(a), read(b)) {
        (Ok(file_a), Ok(file_b)) => (file_a, file_b),
        (left, right) => {
            let mut out = String::new();
            for (stage, result) in [(a, left), (b, right)] {
                if let Err(error) = result {
                    let _ = writeln!(out, "    cannot show {stage}: {error}");
                }
            }
            return out;
        }
    };
    let mut out = String::new();
    for name in &entry.sections {
        let body =
            |file: &crate::EinmoFile| file.section(name).map(|section| section.body().to_string());
        let _ = writeln!(out, "    --- {a} {name}");
        let _ = writeln!(out, "    +++ {b} {name}");
        match (body(&file_a), body(&file_b)) {
            (Some(left), Some(right)) => out.push_str(&section_line_diff(&left, &right)),
            (None, Some(right)) => {
                let _ = writeln!(out, "    (no {name} section in {a})");
                out.push_str(&section_line_diff("", &right));
            }
            (Some(left), None) => {
                let _ = writeln!(out, "    (no {name} section in {b})");
                out.push_str(&section_line_diff(&left, ""));
            }
            (None, None) => {}
        }
    }
    out
}

/// A unified line diff of two section bodies, each line indented four
/// spaces and marked `-` (only in the first), `+` (only in the second), or
/// a space. A difference that is only in line endings or trailing
/// whitespace is called out, because it is otherwise invisible.
/// `text` with every character a terminal would act on rather than show
/// made visible. A result is reviewed by reading it: an escape sequence
/// that erases the line it sits on, a carriage return that overwrites it, a
/// right-to-left override or a zero-width character would each make the
/// terminal show something other than what was signed.
///
/// Line feeds and tabs are kept. Other C0 controls and DEL become their
/// control pictures (`␛`, `␍`, …). C1 controls become `\u{…}`, and so do
/// the characters that are invisible, change direction, or are a space
/// that is not the space: soft hyphen, fillers, bidirectional marks and
/// overrides, zero-width and odd-width spaces, tag characters. The same
/// set is in `visible` in `src/dhtml/review.html`.
///
/// Not covered, and not coverable by replacing characters: combining
/// marks, look-alike letters of another script, emoji variation selectors,
/// and the two ways of composing an accented letter.
fn visible_text(text: &str) -> std::borrow::Cow<'_, str> {
    let acts = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c,
                '\u{a0}'
                | '\u{ad}'
                | '\u{34f}'
                | '\u{61c}'
                | '\u{115f}'..='\u{1160}'
                | '\u{1680}'
                | '\u{180b}'..='\u{180f}'
                | '\u{2000}'..='\u{200f}'
                | '\u{2028}'..='\u{202f}'
                | '\u{205f}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3000}'
                | '\u{3164}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}')
    };
    if !text.chars().any(acts) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            _ if !acts(c) => out.push(c),
            '\0'..='\u{1f}' => out.push(char::from_u32(0x2400 + c as u32).unwrap_or('�')),
            '\u{7f}' => out.push('␡'),
            _ => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
        }
    }
    std::borrow::Cow::Owned(out)
}

fn section_line_diff(left: &str, right: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let diff = similar::TextDiff::from_lines(left, right);
    for hunk in diff.unified_diff().context_radius(3).iter_hunks() {
        let _ = writeln!(out, "    {}", hunk.header());
        for change in hunk.iter_changes() {
            let mark = match change.tag() {
                similar::ChangeTag::Delete => '-',
                similar::ChangeTag::Insert => '+',
                similar::ChangeTag::Equal => ' ',
            };
            let line = change.value();
            // A line may end in a carriage return alone. A terminal would
            // return to the start of the line and let the next one
            // overwrite it, so it is shown (`␍`), not dropped.
            let shown = match line.strip_suffix('\n') {
                Some(rest) => visible_text(rest.trim_end_matches('\r')),
                None => visible_text(line),
            };
            let _ = writeln!(out, "    {mark}{shown}");
            if !line.ends_with(['\n', '\r']) {
                out.push_str("     (no newline at end)\n");
            }
        }
    }
    // A removed line and an added line that look the same differ only in
    // what cannot be seen. Say so, whether that is the whole difference or
    // one pair among visible changes.
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    for change in diff.iter_all_changes() {
        match change.tag() {
            similar::ChangeTag::Delete => removed.push(change.value()),
            similar::ChangeTag::Insert => added.push(change.value()),
            similar::ChangeTag::Equal => {}
        }
    }
    let invisible = removed
        .iter()
        .filter(|old| {
            added
                .iter()
                .any(|new| new != *old && new.trim_end() == old.trim_end())
        })
        .count();
    if invisible > 0 {
        let scope = if invisible == removed.len() && invisible == added.len() {
            "the difference is only in".to_string()
        } else {
            format!("{invisible} of the changed line(s) above differ only in")
        };
        let _ = writeln!(
            out,
            "    ({scope} trailing whitespace or line endings, which the lines above cannot show)"
        );
    }
    out
}

fn cmd_verify(args: VerifyArgs) -> Result<ExitCode> {
    let level = ValidationLevel::parse(&args.level)?;
    let mut config = suite_config(&args.work_dir, level)?;
    if let Some(limit) = args.walk_depth_limit {
        config = config.with_walk_depth_limit(limit);
    }

    // EIMP-01 §S.4: the Output level is the only one that runs the code, and
    // it must actually run it. Comparing a stale `generated/` would produce a
    // green gate that asserts nothing about the current tree.
    //
    // So every way the run fell short is kept and fails the gate. A case
    // the evaluator was not run for still has whatever stood in
    // `generated/` before; compared against `output/`, that says nothing
    // about the code as it is now, however well it matches.
    let mut not_regenerated: Vec<String> = Vec::new();
    match (level.generates(), &args.command) {
        (true, Some(command)) => {
            let evaluator = CommandEvaluator {
                command: command.clone(),
                limit: config.duration_limit(),
            };
            let regenerated = crate::einmo_suite::EinmoTestRunner::new(config.clone())
                .evaluate_all(&evaluator)?;
            // The gate below will report every case not reached as missing
            // from generated/; say why, so nobody deletes a baseline.
            not_regenerated.extend(regenerated.correspondence_failures.iter().cloned());
            not_regenerated.extend(
                regenerated
                    .files
                    .iter()
                    .filter(|file| !file.written_and_verified && !file.ignored)
                    .map(|file| {
                        format!(
                            "{}: {}",
                            file.rel_path.display(),
                            file.detail.as_deref().unwrap_or("not generated")
                        )
                    }),
            );
            for problem in &not_regenerated {
                eprintln!("einmo: regeneration is incomplete: {problem}");
            }
        }
        (true, None) => {
            return Err(EinmoError::Config(
                "--level output must generate before it compares, so it requires \
                 --command <evaluator>; without it the gate would grade a stale \
                 generated/ directory"
                    .into(),
            ));
        }
        (false, Some(_)) => {
            return Err(EinmoError::Config(format!(
                "--command is meaningless at --level {level}: this level compares two \
                 committed stages and runs nothing"
            )));
        }
        (false, None) => {}
    }
    let stage = match &args.stage {
        Some(s) => Some(Stage::parse(s)?),
        None => None,
    };
    let files = resolve_files(args.files)?;
    // "0 of 0 file(s) correctly signed" over a mistyped name reads as a pass.
    for given in &files {
        known_case_id(given, &config)?;
    }
    let report = crate::verify(&config, stage, files_ref(&files))?;
    // Signature integrity is only half of "is this suite sound?" — the tree's
    // shape is the other half. Checked only for a whole-suite verify: a
    // file-scoped or single-stage run is not making a claim about the tree.
    let policy = if args.fail_fast {
        FailurePolicy::FailFast
    } else {
        FailurePolicy::FailAtEnd
    };
    let integrity = if files.is_empty() && stage.is_none() {
        crate::check_suite_integrity(&config, policy)?
    } else {
        crate::SuiteIntegrity::default()
    };
    // The goal-state flag check (EIMP-1 S.3), same whole-suite-only scope as
    // integrity: a file-scoped or single-stage verify isn't making a claim
    // about the suite as a whole.
    let flagged = if files.is_empty() && stage.is_none() {
        crate::count_flagged(&config)?
    } else {
        Vec::new()
    };
    let verdict = GateVerdict {
        level,
        whole_suite: files.is_empty() && stage.is_none(),
        invalid_signatures: report.failures(),
        problems: integrity.problems.len(),
        not_regenerated: not_regenerated.len(),
        failing_flags: if flags_fail_the_gate(flagged.len(), args.flag_is_not_failure) {
            flagged.len()
        } else {
            0
        },
    };
    if args.json {
        let violations: Vec<serde_json::Value> =
            integrity.problems.iter().map(problem_json).collect();
        let mut json = serde_json::json!({
            "level": level.to_string(),
            "gate": verdict.word(),
            "files": report.files.len(),
            "failures": report.failures(),
            "integrity_violations": violations,
            "flagged": flagged.len(),
        });
        // Only the level that runs the code can fall short of running it.
        if level.generates() {
            json["not_regenerated"] = serde_json::json!(not_regenerated);
        }
        // With `--stage`, the one stage whose signatures were read:
        // `level` is the gate's, and without this the output for
        // `--stage output` named only `checked`.
        if let Some(stage) = stage {
            json["stage"] = serde_json::json!(stage.dir_name());
        }
        println!("{json}");
    } else {
        println!("{}", signature_line(report.files.len(), report.failures()));
        for f in report.files.iter().filter(|f| !f.ok) {
            println!(
                "  FAILED {} ({})",
                f.rel_path.display(),
                f.detail.as_deref().unwrap_or("")
            );
        }
        if !integrity.is_clean() {
            eprintln!(
                "einmo: the {level} gate found {} problem(s):",
                integrity.problems.len()
            );
            eprint!("{}", integrity.report());
        }
        // The verdict goes last, so it is the line a person reads last and
        // the one left on screen: it must agree with the exit code.
        println!("{}", verdict.line());
    }
    // A flag ALWAYS produces stderr output announcing its presence, in
    // EITHER json or text mode -- `--flag-is-not-failure` only changes the
    // exit code below, never whether this is printed. No silent config
    // (EIMP-1 S.3).
    if !flagged.is_empty() {
        eprintln!(
            "einmo: warning: {} flagged artifact(s) present:",
            flagged.len()
        );
        for f in &flagged {
            eprintln!("  {} ({} stage)", f.rel_path.display(), f.stage);
        }
        // A flag is meant to be resolved and removed (`EIMP-1` §S.3), and
        // re-promoting the case does not remove it. Say how, or the gate
        // stays red with no next step.
        eprintln!(
            "      → a flag stays until someone removes it. `einmo show <stage>/flagged/<file>` \
             prints why it was raised; once that is dealt with, delete the flagged file (it is \
             a set-aside copy, not the stage's artifact)"
        );
    }
    debug_assert_eq!(
        verdict.passed(),
        report.all_ok()
            && integrity.is_clean()
            && not_regenerated.is_empty()
            && !flags_fail_the_gate(flagged.len(), args.flag_is_not_failure),
        "the printed verdict and the exit code must be one decision"
    );
    Ok(if verdict.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// How many of the files `einmo verify` read carry valid signatures.
///
/// Deliberately avoids the words "verified" and "checked": both are stage
/// names, and "verified 24 file(s)" reads as a statement about the verified
/// stage. It also avoids "failure(s)" for a count that is only ever invalid
/// signatures — a gate that failed on a content difference used to print
/// "0 failure(s)" directly above the problems that failed it.
fn signature_line(files: usize, invalid: usize) -> String {
    format!(
        "signatures: {} of {files} file(s) readable and correctly signed",
        files.saturating_sub(invalid)
    )
}

/// The one decision `einmo verify` makes, in a form that can be both printed
/// and turned into the exit code — so the two cannot disagree.
struct GateVerdict {
    level: ValidationLevel,
    /// A file- or stage-scoped run checks signatures only; it evaluates no gate.
    whole_suite: bool,
    invalid_signatures: usize,
    /// Gate problems: differences, missing artifacts, attestation failures.
    problems: usize,
    /// Flagged artifacts, counted only when flags fail the gate.
    failing_flags: usize,
    /// Ways the output gate's own run of the code fell short: a case not
    /// reached, or not generated. Any one fails the gate.
    not_regenerated: usize,
}

impl GateVerdict {
    fn passed(&self) -> bool {
        self.invalid_signatures == 0
            && self.problems == 0
            && self.failing_flags == 0
            && self.not_regenerated == 0
    }

    /// `passed`, `failed`, or `not-evaluated` (the `--json` form).
    fn word(&self) -> &'static str {
        match (self.whole_suite, self.passed()) {
            (true, true) => "passed",
            (false, true) => "not-evaluated",
            (_, false) => "failed",
        }
    }

    /// The closing line of the text report.
    fn line(&self) -> String {
        let level = self.level;
        if self.passed() {
            return if self.whole_suite {
                format!("{level} gate: passed")
            } else {
                format!(
                    "{level} gate: not evaluated (a file- or stage-scoped run checks signatures only)"
                )
            };
        }
        let mut reasons = Vec::new();
        if self.not_regenerated > 0 {
            reasons.push("the code was not run for every case".to_string());
        }
        if self.problems > 0 {
            reasons.push(format!("{} problem(s)", self.problems));
        }
        if self.invalid_signatures > 0 {
            reasons.push(format!(
                "{} file(s) unreadable or incorrectly signed",
                self.invalid_signatures
            ));
        }
        if self.failing_flags > 0 {
            reasons.push(format!("{} flagged artifact(s)", self.failing_flags));
        }
        format!("{level} gate: FAILED: {}", reasons.join(", "))
    }
}

fn problem_json(problem: &Problem) -> serde_json::Value {
    serde_json::json!({
        "kind": problem.kind(),
        "level": problem.level().to_string(),
        "path": problem
            .path()
            .map_or_else(String::new, |path| path.display().to_string()),
        "problem": problem.to_string(),
        "remedy": problem.remedy(),
    })
}

/// Whether flagged artifacts should fail `einmo verify`'s gate (`EIMP-1`
/// §S.3): by default, any flag fails; `--flag-is-not-failure` downgrades
/// that to advisory-only. Kept as a small pure function, separate from
/// `cmd_verify`'s `ExitCode`/printing, so the actual decision is directly
/// unit-testable. `pub(crate)` so `verify.rs`'s own gate test exercises THIS
/// predicate rather than a hand-inlined copy of it — a copy cannot catch a
/// regression here, which is exactly what happened before (`EIMP-8` P0).
pub(crate) fn flags_fail_the_gate(flagged_count: usize, flag_is_not_failure: bool) -> bool {
    flagged_count > 0 && !flag_is_not_failure
}

fn cmd_confirm(args: ConfirmArgs) -> Result<ExitCode> {
    // Exactly one source for the prefix: an explicit hex, or the passphrase.
    let prefix = match (&args.pubkey_prefix, args.from_passphrase) {
        (Some(p), false) => p.clone(),
        (None, true) => {
            // Derive the reviewer's key from the passphrase, confirmed twice,
            // and print it so you can see (and reuse) the key you're checking
            // against. This is the only place the passphrase→pubkey mapping is
            // surfaced; the public key is not secret.
            let passphrase = prompt_tty()?;
            let hex = crate::signature::StageKeypair::derive(&passphrase).pubkey_hex();
            if !args.json {
                println!("your public key: {hex}");
            }
            hex
        }
        (Some(_), true) => {
            return Err(EinmoError::Config(
                "give a <pubkey-prefix> OR --from-passphrase, not both".into(),
            ));
        }
        (None, false) => {
            return Err(EinmoError::Config(
                "give a <pubkey-prefix> or --from-passphrase".into(),
            ));
        }
    };
    // `--require-all` is a check a release can rest on, so it has the
    // gate's protections: a prefix long enough that no one can make a key
    // to match it, a path that exists, and at least one file to speak of.
    // (An empty prefix matched every file; a missing path matched "all 0".)
    if !args.path.exists() {
        return Err(EinmoError::Config(format!(
            "{}: no such file or directory",
            args.path.display()
        )));
    }
    if args.require_all
        && let Some(weakness) = crate::config::key_prefix_weakness(&prefix)
    {
        return Err(EinmoError::Config(format!(
            "--require-all needs a key prefix that names one key, and {prefix:?} {weakness}"
        )));
    }
    let stage = match &args.stage {
        Some(name) => Some(Stage::parse(name)?),
        None => None,
    };
    let report = crate::confirm_stage_signatures(&args.path, stage, &prefix)?;
    if args.require_all && report.matched.is_empty() && report.unmatched.is_empty() {
        return Err(EinmoError::Config(format!(
            "{}: no .einmo files here, so there is nothing --require-all could confirm",
            args.path.display()
        )));
    }
    if args.json {
        println!(
            "{{\"matched\":{},\"unmatched\":{}}}",
            report.matched.len(),
            report.unmatched.len()
        );
    } else {
        println!(
            "{} file(s) match prefix {:?}, {} do not",
            report.matched.len(),
            prefix,
            report.unmatched.len()
        );
    }
    Ok(if args.require_all && !report.all_matched() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn cmd_show(args: ShowArgs) -> Result<ExitCode> {
    let file = EinmoFile::from_file(&args.file)?;
    let meta = file.metadata();
    if args.json {
        let stamps: Vec<String> = file
            .stamps()
            .entries()
            .iter()
            .map(|s| {
                format!(
                    "{{\"key\":\"{}\",\"pubkey\":\"{}\"}}",
                    s.key(),
                    s.pubkey_hex()
                )
            })
            .collect();
        println!(
            "{{\"test\":{},\"status\":\"{}\",\"stamps\":[{}]}}",
            serde_json::Value::from(meta.test.as_str()),
            file.metadata().status,
            stamps.join(",")
        );
    } else {
        println!("test:     {}", visible_text(&meta.test));
        println!("suite:    {}", visible_text(&meta.suite));
        println!("producer: {}", visible_text(&meta.producer));
        println!("status:   {}", meta.status);
        if !meta.reference.is_empty() {
            println!("reference: {}", visible_text(&meta.reference));
        }
        println!("sections: {}", meta.sections.join(", "));
        println!("stamps:");
        for stamp in file.stamps().entries() {
            // A version-1 stamp names no suite and prints as it always
            // has. Any other suite is named.
            let key = stamp.pubkey_hex();
            // A key of another suite is long, and is NAMED by a hash of
            // all of it: that name is what a key prefix in `einmo.toml`
            // is compared with, so it is what is shown.
            let suite = match stamp.suite() {
                crate::SignatureSuite::Ed25519Argon2idV1 => String::new(),
                other if args.full_keys => format!(
                    " suite={other} signer={}",
                    crate::signature::signer_identity(key)
                ),
                other => format!(" suite={other}"),
            };
            println!(
                "  {} pubkey={} {} [{}]{suite}{}",
                stamp.key(),
                if args.full_keys {
                    key.to_string()
                } else {
                    format!("{}…", crate::signature::short_signer(key, 8))
                },
                stamp.timestamp(),
                visible_text(stamp.produced_by()),
                // The one key everybody has: say so, rather than leave a
                // reader to recognise eight hex digits.
                if crate::signature::is_computer_key(stamp.pubkey_hex()) {
                    " (the computer key: anyone can sign with it)"
                } else {
                    ""
                }
            );
        }
        if let Some(adv) = file.advisory() {
            println!(
                "advisory (UNSIGNED: anyone can add or change this text): {}",
                visible_text(adv)
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_body(args: BodyArgs) -> Result<ExitCode> {
    // from_file verifies every stamp before returning (verify-on-inspect).
    let file = EinmoFile::from_file(&args.file)?;
    let sections = crate::einmo_suite::body_sections(&file, args.section.as_deref());
    if sections.is_empty()
        && let Some(want) = &args.section
    {
        return Err(EinmoError::Parse(format!(
            "no section {want:?} in {}",
            args.file.display()
        )));
    }
    // To a terminal, a body is being read: show what a terminal would act
    // on. To a pipe or a file it is being extracted: the bytes as signed.
    let to_terminal = std::io::IsTerminal::is_terminal(&std::io::stdout());
    for (name, body) in sections {
        if !args.bare {
            println!("=== {name} ===");
        }
        println!("{}", body_for(&body, to_terminal));
    }
    Ok(ExitCode::SUCCESS)
}

/// A section body as `einmo body` prints it: made visible for a terminal,
/// untouched for anything else.
fn body_for(body: &str, to_terminal: bool) -> std::borrow::Cow<'_, str> {
    if to_terminal {
        visible_text(body)
    } else {
        std::borrow::Cow::Borrowed(body)
    }
}

/// `einmo list`'s own notion of "differing" (anything but [`ListState::Same`]):
/// ALL non-STAMPS sections must be identical across ALL stages, not `MatchSections`-policy-scoped
/// — a general suite-shape overview for a human, distinct from
/// `ReviewMode::NewOrBroken`'s narrower output-vs-checked promise
/// (`EIMP-7` §S.6 fixed THAT one; this one was never overloaded the same
/// way and keeps its original all-stages, all-sections behavior exactly).
/// A tampered stage counts as absent, matching `scan_tests`'s prior
/// behavior (verify-on-inspect failure is reported via `stages()`'s own
/// `"TAMPERED"` status, but folds into `differing` the same as missing).
/// What `einmo list` says about one case across its stages.
///
/// `--differing` and the JSON `differing` field keep their documented
/// meaning — anything that is not [`ListState::Same`]. The state exists
/// because that one bit cannot tell a reader the thing they most want to
/// know: a suite that is merely waiting for its next promotion has every
/// case "differing", and the one case whose results actually disagree is
/// lost among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListState {
    /// Present in every stage, with identical bodies.
    Same,
    /// The stages that hold it agree, but some stage does not hold it yet
    /// (or holds a copy that does not verify).
    Incomplete,
    /// Two stages hold it with different bodies.
    Differ,
}

impl ListState {
    fn word(self) -> &'static str {
        match self {
            ListState::Same => "same",
            ListState::Incomplete => "incomplete",
            ListState::Differ => "differ",
        }
    }

    /// Classify from one optional body per stage, in stage order.
    fn of<T: PartialEq>(bodies: &[Option<T>]) -> Self {
        let present: Vec<&T> = bodies.iter().flatten().collect();
        if present.windows(2).any(|w| w[0] != w[1]) {
            ListState::Differ
        } else if present.len() < bodies.len() {
            ListState::Incomplete
        } else {
            ListState::Same
        }
    }
}

fn list_state<S: crate::storage::EinmoStorage>(case: &crate::case::EinmoCase<'_, S>) -> ListState {
    let bodies: Vec<Option<Vec<(String, String)>>> = Stage::ALL
        .iter()
        .map(
            |&stage| match case.read(crate::storage::ArtifactLocation::Stage(stage)) {
                Ok(Some(file)) => Some(crate::einmo_suite::body_sections(&file, None)),
                Ok(None) | Err(_) => None,
            },
        )
        .collect();
    ListState::of(&bodies)
}

fn cmd_list(args: ListArgs) -> Result<ExitCode> {
    let config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    let directory = crate::storage::EinmoDirectory::new(config);
    // Filtered by hand below, against the mirror-relative path -- ListArgs'
    // own documented contract ("mirror-relative path"), not
    // EinmoSuite::scan's built-in filter (which matches the bare id, no
    // `.einmo` suffix, EIMP-7 §S.5's own choice for the general case).
    let suite = crate::suite::EinmoSuite::scan(directory, None)?;

    struct Row<'a> {
        rel: String,
        state: ListState,
        stages: Vec<(Stage, Option<String>)>,
        flags: Vec<&'a crate::RaisedFlag>,
    }
    // A flag is somebody's message about a case; a listing that leaves it
    // out hides the one thing waiting for an answer.
    let raised = crate::raised_flags(suite.storage().config())?;
    let mut rows = Vec::new();
    for case in suite.cases() {
        let rel = crate::stage::mirror_input_path(Path::new(case.id().as_str()))
            .to_string_lossy()
            .into_owned();
        if let Some(pat) = &args.filter
            && !crate::transitions::filter_matches(case.id().as_str(), pat)
        {
            continue;
        }
        let state = list_state(&case);
        if args.differing && state == ListState::Same {
            continue;
        }
        let stages = case.stages()?;
        let flags: Vec<&crate::RaisedFlag> = raised
            .iter()
            .filter(|flag| flag.case == case.id().as_str())
            .collect();
        rows.push(Row {
            rel,
            state,
            stages,
            flags,
        });
    }

    for row in &rows {
        if args.json {
            let stages: Vec<String> = row
                .stages
                .iter()
                .map(|(s, st)| {
                    format!(
                        "\"{}\":{}",
                        s.dir_name(),
                        st.as_ref()
                            .map_or_else(|| "null".to_string(), |v| format!("\"{v}\""))
                    )
                })
                .collect();
            let flags: Vec<serde_json::Value> = row
                .flags
                .iter()
                .map(
                    |flag| serde_json::json!({"stage": flag.stage.dir_name(), "notes": flag.notes}),
                )
                .collect();
            println!(
                "{{\"test\":{},\"differing\":{},\"state\":\"{}\",{},\"flags\":{}}}",
                // Quoted as JSON: a case name may contain `"` or `\`.
                serde_json::Value::from(row.rel.to_string()),
                row.state != ListState::Same,
                row.state.word(),
                stages.join(","),
                serde_json::Value::from(flags)
            );
        } else {
            let marks: Vec<String> = row
                .stages
                .iter()
                .map(|(s, st)| {
                    let mark = st.as_ref().map_or("—", |v| match v.as_str() {
                        "normal" => "ok",
                        other => other,
                    });
                    format!("{}:{}", s.dir_name(), mark)
                })
                .collect();
            println!(
                "{}\t{}\t{}",
                visible_text(&row.rel.to_string()),
                row.state.word(),
                marks.join(" ")
            );
            // Indented under its case, and marked unsigned: the text is
            // whatever was last written into the flagged file.
            for flag in &row.flags {
                if flag.notes.is_empty() {
                    println!("\tFLAGGED from {} (no reason recorded)", flag.stage);
                }
                for note in &flag.notes {
                    println!(
                        "\tFLAGGED from {} (unsigned note): {}",
                        flag.stage,
                        visible_text(note)
                    );
                }
            }
        }
    }
    if !args.json {
        eprintln!("{} test(s)", rows.len());
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_seal(args: SealArgs) -> Result<ExitCode> {
    let stage = Stage::parse(&args.stage)?;
    let config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    // The sealer's key comes through the same cascade as any stage key, so
    // `verified_source = "interactive"` governs sealing `verified` too.
    let stdin_line = if args.stdin_passphrase {
        Some(read_stdin_line()?)
    } else {
        None
    };
    let env_pass = std::env::var("EINMO_PASSPHRASE").ok();
    let inputs = KeyCascadeInputs {
        cli_passphrase: args.passphrase.as_deref(),
        stdin_passphrase: stdin_line.as_deref(),
        interactive: args.interactive,
        env_passphrase: env_pass.as_deref(),
    };
    let key = resolve_stage_key(stage, &inputs, &config, prompt_tty)?;
    warn_if_guessable(stage, &key);
    let signer = crate::CorpusSigner::for_suite(&config)?;
    let artifacts = signer.manifest(stage)?.ids().len();
    let sig = signer.sign(stage, &key)?;
    if args.json {
        println!(
            "{}",
            serde_json::json!({
                "stage": stage.dir_name(),
                "artifacts": artifacts,
                "algorithm": "slh_dsa_sha2_256s",
                "pubkey": sig.pubkey_hex(),
            })
        );
    } else {
        println!(
            "sealed {stage}: {artifacts} artifact(s) under SLH-DSA-SHA2-256s (FIPS 205) by {}…",
            &sig.pubkey_hex()[..16]
        );
        println!(
            "to require this sealer, set `[signing] section_signer_prefix = \"{}\"`",
            sig.pubkey_hex()
        );
        println!("any later change to {stage}/ breaks the seal; seal last");
    }
    Ok(ExitCode::SUCCESS)
}

/// One stage's seal, as the census reports it: `(state, detail)`, where
/// state is `none`, `valid` (detail = the sealer's public key), or `invalid`
/// (detail = why).
fn seal_state(config: &TestConfig, stage: Stage) -> (&'static str, String) {
    let sealed = crate::CorpusSigner::for_suite(config).and_then(|signer| signer.sealed_by(stage));
    match sealed {
        Ok(None) => ("none", String::new()),
        Ok(Some(pubkey)) => ("valid", pubkey),
        Err(error) => ("invalid", error.to_string()),
    }
}

fn cmd_census(args: CensusArgs) -> Result<ExitCode> {
    let config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    let census = crate::stamp_census(&config)?;
    if args.json {
        println!("{}", census_json(&census, &config));
    } else {
        print!("{}", census_text(&census, &config));
    }
    // A census reports; it is not a gate. It succeeds whatever it found.
    Ok(ExitCode::SUCCESS)
}

fn census_json(census: &crate::StampCensus, config: &TestConfig) -> serde_json::Value {
    let ids = |ids: &[crate::EinmoId]| -> Vec<String> {
        ids.iter().map(|id| id.as_str().to_string()).collect()
    };
    serde_json::json!({
        "reviewer_key_prefix": config.reviewer_key_prefix(),
        "reviewer_key_names": config.reviewer_key_names(),
        "stamps_by_suite": census.stamps_by_suite(),
        "post_quantum_stamps": 0,
        "required_section_signer": config.required_section_signer(),
        "stages": census.stages.iter().map(|stage| {
            let (seal, seal_detail) = seal_state(config, stage.stage);
            serde_json::json!({
            "stage": stage.stage.dir_name(),
            "seal": {
                "state": seal,
                "detail": seal_detail,
            },
            "artifacts": stage.artifacts,
            "stamps": stage.stamps,
            "anonymous_only": stage.anonymous_only,
            "without_stage_stamp": ids(&stage.without_stage_stamp),
            "without_post_quantum_stage_stamp": ids(&stage.without_post_quantum_stage_stamp),
            "unverifiable": ids(&stage.unverifiable),
            "signers": stage.signers.iter().map(|signer| serde_json::json!({
                "pubkey": signer.pubkey_hex,
                "signer": crate::signature::signer_identity(&signer.pubkey_hex),
                "class": signer.class.word(),
                "artifacts": signer.artifacts,
            })).collect::<Vec<_>>(),
        })}).collect::<Vec<_>>(),
    })
}

/// The census as a person reads it. Every statement is about keys: the
/// report must never say or imply that a person signed anything.
fn census_text(census: &crate::StampCensus, config: &TestConfig) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let by_suite = census.stamps_by_suite();
    if by_suite.is_empty() {
        out.push_str("no stamps found\n");
    }
    for (suite, stamps) in &by_suite {
        let post_quantum = crate::SignatureSuite::from_identifier(suite)
            .is_ok_and(crate::SignatureSuite::is_post_quantum);
        let _ = writeln!(
            out,
            "signature suite {suite}: {stamps} stamp(s), {}",
            if post_quantum {
                "post-quantum"
            } else {
                "not post-quantum"
            }
        );
    }
    match config.required_section_signer() {
        Some(prefix) => {
            let _ = writeln!(out, "verified/ must be sealed by: {prefix}");
        }
        None => out.push_str("no sealer required: the verified gate ignores seals\n"),
    }
    match config.reviewer_key_names().join(" or ") {
        prefix if !prefix.is_empty() => {
            let _ = writeln!(out, "reviewer key prefix configured: {prefix}");
        }
        _ => out.push_str("no reviewer key configured: no key can be reported as a reviewer's\n"),
    }
    let configured_prefixes = config
        .reviewer_key_names()
        .into_iter()
        .map(|prefix| ("reviewer_key_prefix", prefix))
        .chain(
            config
                .required_section_signer()
                .map(|prefix| ("section_signer_prefix", prefix)),
        )
        .chain(
            config
                .required_checker_keys()
                .iter()
                .map(|prefix| ("checker_key_prefixes", prefix.as_str())),
        );
    for (setting, prefix) in configured_prefixes {
        if let Some(why) = crate::config::key_prefix_weakness(prefix) {
            let _ = writeln!(
                out,
                "WARNING: {setting} = {prefix:?} {why}; the gate that uses it fails"
            );
        }
    }
    for stage in &census.stages {
        let _ = writeln!(
            out,
            "{}: {} artifact(s)",
            stage.stage.dir_name(),
            stage.artifacts
        );
        for signer in &stage.signers {
            let note = match signer.class {
                crate::SignerClass::Anonymous => {
                    " (a publicly known key, or one whose passphrase is in einmo.toml: \
                     anyone can sign with it)"
                }
                crate::SignerClass::Reviewer => " (matches the configured reviewer prefix)",
                crate::SignerClass::Checker => " (a configured checker key)",
                crate::SignerClass::Unknown => " (not a key einmo knows; not evidence of a person)",
            };
            let _ = writeln!(
                out,
                "  {:<9} {:>5} artifact(s)  {}…{note}",
                signer.class.word(),
                signer.artifacts,
                crate::signature::short_signer(&signer.pubkey_hex, 16),
            );
        }
        match seal_state(config, stage.stage) {
            ("valid", pubkey) => {
                let _ = writeln!(
                    out,
                    "  sealed, post-quantum (SLH-DSA-SHA2-256s) by {}…",
                    &pubkey[..pubkey.len().min(16)]
                );
            }
            ("invalid", why) => {
                let _ = writeln!(
                    out,
                    "  seal present but NOT VALID for the stage as it stands: {why}"
                );
            }
            _ => {}
        }
        if stage.anonymous_only > 0 {
            let _ = writeln!(
                out,
                "  {} of {} signed only by publicly known keys",
                stage.anonymous_only, stage.artifacts
            );
        }
        // Said only once the corpus holds a post-quantum stamp or asks
        // for one: before that it would be every artifact, every time.
        let migrating = config.minimum_suite().is_some()
            || by_suite.keys().any(|suite| {
                crate::SignatureSuite::from_identifier(suite)
                    .is_ok_and(crate::SignatureSuite::is_post_quantum)
            });
        let none = Vec::new();
        let not_post_quantum = if migrating && stage.stage != Stage::Generated {
            &stage.without_post_quantum_stage_stamp
        } else {
            &none
        };
        for (label, ids) in [
            ("without a stage stamp", &stage.without_stage_stamp),
            ("failing verification (not counted)", &stage.unverifiable),
            (
                "with no post-quantum stamp of this stage (restamp needed)",
                not_post_quantum,
            ),
        ] {
            if !ids.is_empty() {
                let names: Vec<&str> = ids.iter().map(crate::EinmoId::as_str).collect();
                let _ = writeln!(out, "  {} {label}: {}", ids.len(), names.join(", "));
            }
        }
    }
    out
}

fn cmd_self_check(args: SelfCheckArgs) -> Result<ExitCode> {
    let exe = std::env::current_exe().map_err(|e| EinmoError::io("<current_exe>", e))?;
    let hash = sha256_file(&exe)?;
    if args.quiet {
        println!("{hash}");
    } else {
        println!("{} sha256:{hash}", exe.display());
    }
    // An expected hash may come from --expected or a sidecar `einmo.sha256`.
    let expected = args.expected.or_else(|| read_sidecar_hash(&exe));
    if let Some(expected) = expected
        && !expected.eq_ignore_ascii_case(&hash)
    {
        eprintln!("einmo: self-check mismatch (expected {expected}, got {hash})");
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

fn read_sidecar_hash(exe: &Path) -> Option<String> {
    let sidecar = exe.with_file_name("einmo.sha256");
    std::fs::read_to_string(sidecar)
        .ok()
        .map(|s| s.split_whitespace().next().unwrap_or("").to_string())
        .filter(|s| !s.is_empty())
}

fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).map_err(|e| EinmoError::io(path, e))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(hex::encode(hasher.finalize()))
}

/// Read one line from stdin (for `--stdin-passphrase`).
fn read_stdin_line() -> Result<String> {
    use std::io::BufRead;
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| EinmoError::io("<stdin>", e))?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

/// Prompt for a passphrase on the controlling terminal (cross-platform via
/// rpassword), reading it **twice** and requiring the two to match.
///
/// The passphrase derives the signing key for a `verified` stamp — a human
/// attestation that a typo would silently misdirect: a mistyped passphrase
/// yields a *different, valid* keypair, so the promotion would succeed under a
/// key nobody can reproduce, and the merge gate's reviewer-key check would then
/// reject it with no hint why. Confirming the entry catches the typo at the
/// keyboard instead. Used by the stage-key cascade's interactive tier (§B.5).
fn prompt_tty() -> Result<String> {
    loop {
        let first = rpassword::prompt_password("einmo passphrase: ")
            .map_err(|e| EinmoError::io("<tty>", e))?;
        let second = rpassword::prompt_password("einmo passphrase (again): ")
            .map_err(|e| EinmoError::io("<tty>", e))?;
        if first == second {
            return Ok(first);
        }
        eprintln!("einmo: passphrases did not match — try again (Ctrl-C to abort)");
    }
}

struct CommandEvaluator {
    command: String,
    /// The per-case time limit, if one is set. The evaluator — and
    /// everything it started — is killed when it is reached: otherwise the
    /// limit could only label a slow case after it finished, and one that
    /// never finishes would hold the whole run.
    limit: Option<std::time::Duration>,
}

/// Kill every process in the group `pgid`. Asked of the system's `kill`:
/// the standard library can signal only the one child it started, and the
/// shell's own children hold the output pipe open.
///
/// Returns whether the signal was sent. It is not when there is no `kill`
/// to run, when the evaluator was not given a group of its own, or when
/// the group is already gone.
fn kill_process_group(pgid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-KILL", "--", &format!("-{pgid}")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The process groups of the evaluators running now under a time limit.
static RUNNING_GROUPS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

/// One evaluator's process group, listed in [`RUNNING_GROUPS`] for as long
/// as this value lives.
///
/// An evaluator under a time limit runs in a process group of its own, so
/// that the limit can end everything it started. The price is that the
/// terminal's Ctrl-C, which goes to einmo's group, no longer reaches it —
/// and nor does a `kill` of einmo. So the first such evaluator starts a
/// watcher: when einmo is interrupted or asked to terminate, the watcher
/// ends every listed group and then einmo itself, with the exit status a
/// shell reports for that signal.
struct RunningGroup(u32);

impl RunningGroup {
    fn enter(pgid: u32) -> Self {
        static WATCHER: std::sync::Once = std::sync::Once::new();
        WATCHER.call_once(|| {
            // If the watcher cannot be started the run goes on as it did
            // before there was one: the limit still applies.
            let _ = std::thread::Builder::new()
                .name("einmo-interrupt".to_string())
                .spawn(stop_evaluators_when_interrupted);
        });
        if let Ok(mut groups) = RUNNING_GROUPS.lock() {
            groups.push(pgid);
        }
        RunningGroup(pgid)
    }
}

impl Drop for RunningGroup {
    fn drop(&mut self) {
        if let Ok(mut groups) = RUNNING_GROUPS.lock()
            && let Some(at) = groups.iter().position(|pgid| *pgid == self.0)
        {
            groups.swap_remove(at);
        }
    }
}

/// Wait for an interrupt or a request to terminate; then end every running
/// evaluator group and exit. Never returns otherwise.
fn stop_evaluators_when_interrupted() {
    use tokio::signal::unix::{SignalKind, signal};
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
    else {
        return;
    };
    let number = runtime.block_on(async {
        let (Ok(mut interrupt), Ok(mut terminate)) = (
            signal(SignalKind::interrupt()),
            signal(SignalKind::terminate()),
        ) else {
            return None;
        };
        tokio::select! {
            _ = interrupt.recv() => Some(SignalKind::interrupt().as_raw_value()),
            _ = terminate.recv() => Some(SignalKind::terminate().as_raw_value()),
        }
    });
    let Some(number) = number else {
        return;
    };
    let groups = RUNNING_GROUPS
        .lock()
        .map(|groups| groups.clone())
        .unwrap_or_default();
    for pgid in &groups {
        let _ = kill_process_group(*pgid);
    }
    eprintln!(
        "einmo: interrupted; stopped {} running evaluator(s)",
        groups.len()
    );
    // What a shell reports for a process ended by this signal.
    std::process::exit(128 + number);
}

/// Read `pipe` to its end on another thread, reporting on a channel.
fn read_in_background<R: std::io::Read + Send + 'static>(
    pipe: Option<R>,
) -> std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = match pipe {
            Some(mut pipe) => pipe.read_to_end(&mut bytes).map(|_| bytes),
            None => Ok(bytes),
        };
        let _ = send.send(result);
    });
    receive
}

impl crate::einmo_suite::Evaluator for CommandEvaluator {
    fn evaluate(&self, source: &str) -> std::result::Result<Vec<String>, String> {
        use std::io::Write as _;
        use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
        let mut command = std::process::Command::new("sh");
        command.arg("-c").arg(&self.command);
        if self.limit.is_some() {
            // Its own process group, so that the time limit can end the
            // shell and whatever the shell started together. Only when
            // there is a limit: a process in its own group is not reached
            // by Ctrl-C at the terminal, and without a limit nothing else
            // would ever stop it.
            command.process_group(0);
        }
        let mut child = command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("evaluator command failed: {e}"))?;
        let pgid = child.id();
        // A group of its own is out of reach of Ctrl-C at the terminal, so
        // while it runs einmo answers for it: interrupted, einmo stops it.
        let _answered_for = self.limit.is_some().then(|| RunningGroup::enter(pgid));
        // The input is written, and each output read, from its own thread.
        // Written first and read after, an evaluator that answers as it
        // reads (`cat`) fills its output pipe, stops reading, and einmo —
        // still writing — waits on it forever. Each thread reports on a
        // channel rather than being joined, so that a time limit can stop
        // waiting for a pipe some process still holds open.
        let stdin = child.stdin.take();
        let input = source.as_bytes().to_vec();
        let (wrote, written) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = match stdin {
                // Dropping `stdin` at the end of this arm closes the pipe,
                // which is what tells the evaluator its input has ended.
                Some(mut stdin) => stdin.write_all(&input),
                None => Ok(()),
            };
            let _ = wrote.send(result);
        });
        let stdout = read_in_background(child.stdout.take());
        let stderr = read_in_background(child.stderr.take());

        let deadline = self.limit.map(|limit| std::time::Instant::now() + limit);
        let left = || deadline.map(|at| at.saturating_duration_since(std::time::Instant::now()));
        // Everything a limit can reach: the group, for what the shell
        // started, and the shell itself, which needs no outside program.
        let stop = |child: &mut std::process::Child| {
            let _ = kill_process_group(pgid);
            let _ = child.kill();
            let _ = child.wait();
            format!(
                "evaluator stopped by einmo after reaching the time limit of {}s",
                self.limit.unwrap_or_default().as_secs()
            )
        };
        let failed = |e: std::io::Error| format!("evaluator command failed: {e}");

        let status = match deadline {
            None => child.wait().map_err(failed)?,
            Some(at) => {
                let mut pause = std::time::Duration::from_millis(1);
                loop {
                    if let Some(status) = child.try_wait().map_err(failed)? {
                        break status;
                    }
                    if std::time::Instant::now() >= at {
                        return Err(stop(&mut child));
                    }
                    std::thread::sleep(pause);
                    pause = (pause * 2).min(std::time::Duration::from_millis(20));
                }
            }
        };
        // The shell has ended; its output ends when every process holding
        // the pipe has. Under a limit that wait is bounded too: a process
        // that left the group and kept the pipe would otherwise hold the
        // run long after the limit.
        let mut collect = |pipe: &std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>| {
            let got = match left() {
                None => pipe.recv().ok(),
                Some(left) => pipe.recv_timeout(left).ok(),
            };
            match got {
                Some(bytes) => bytes.map_err(failed),
                None => Err(stop(&mut child)),
            }
        };
        let stdout_bytes = collect(&stdout)?;
        let stderr_bytes = collect(&stderr)?;
        let written = match left() {
            None => written.recv().ok(),
            // An evaluator that has ended and answered is not held to
            // account for input nobody read.
            Some(left) => written.recv_timeout(left).ok().or(Some(Ok(()))),
        };
        match written {
            // An evaluator may stop reading, or never read: that is its
            // answer to this input, not a failure to deliver it.
            Some(Ok(())) => {}
            Some(Err(e)) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
            Some(Err(e)) => {
                return Err(format!("could not write the input to the evaluator: {e}"));
            }
            None => return Err("could not write the input to the evaluator".to_string()),
        }
        let output = std::process::Output {
            status,
            stdout: stdout_bytes,
            stderr: stderr_bytes,
        };
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // No exit code means a signal ended it: say which, not "-1".
            return Err(match (output.status.code(), output.status.signal()) {
                (Some(code), _) => format!("evaluator exited {code}: {}", stderr.trim()),
                (None, Some(signal)) => {
                    format!("evaluator was killed by signal {signal}: {}", stderr.trim())
                }
                (None, None) => format!("evaluator ended abnormally: {}", stderr.trim()),
            });
        }
        // Never repaired: replacing a byte that is not text with `�` would
        // sign something the program did not write, and make two different
        // outputs compare equal.
        match String::from_utf8(output.stdout) {
            Ok(stdout) => Ok(vec![stdout]),
            Err(error) => Err(format!(
                "evaluator output is not valid UTF-8 (first bad byte at offset {}): einmo \
                 records text, and will not alter the output to make it text",
                error.utf8_error().valid_up_to()
            )),
        }
    }
}

/// `einmo generate` (alias `evaluate`): walk+filter the input tree, run each
/// input through the evaluator, and write signed artifacts to `generated/`.
///
/// `einmo regenerate-output` stood beside this as a second entry point,
/// selecting a `force` flag that replaced a drifted `output/` baseline
/// instead of failing it. EIMP-01 §S.5 retires both the verb and the flag:
/// generation always writes `generated/` freely, and accepting a new baseline
/// is `einmo promote generated to output`.
fn cmd_generate(args: EvaluateArgs) -> Result<ExitCode> {
    let verb = "generated";
    let mut config = suite_config(&args.work_dir, ValidationLevel::Output)?;
    if let Some(limit) = args.walk_depth_limit {
        config = config.with_walk_depth_limit(limit);
    }
    // Once, before any case runs: otherwise the filtered path would report
    // the same refusal against every case in turn.
    config.ensure_readable()?;
    let suite = crate::einmo_suite::EinmoTestRunner::new(config);
    let evaluator = CommandEvaluator {
        command: args.command,
        limit: suite.config().duration_limit(),
    };

    let inputs = crate::stage::walk_input_tree(
        &args.work_dir.join("input"),
        args.walk_depth_limit.unwrap_or(64),
    )?;
    let filtered: Vec<_> = inputs
        .into_iter()
        .filter(|p| {
            args.filter
                .as_ref()
                .is_none_or(|f| crate::transitions::filter_matches(&p.to_string_lossy(), f))
        })
        .collect();

    // The whole suite goes through `evaluate_all` — the same path the output
    // gate regenerates by — so what `generate` writes is what the gate will
    // compare against. In particular a dependent case's DIFF section needs
    // its reference's output from the same run. Evaluating one input at a
    // time (for `--filter`) cannot produce it.
    let mut results = Vec::new();
    let mut unevaluated: Vec<(PathBuf, String)> = Vec::new();
    // A run the suite's time limit cut short, said as loudly as a failed
    // case: "generated 3 file(s), 0 failure(s)" over a suite of eight reads
    // as a complete run.
    let mut cut_short: Vec<String> = Vec::new();
    if args.filter.is_none() {
        let all = suite.evaluate_all(&evaluator)?;
        cut_short = all.correspondence_failures;
        results = all.files;
    } else {
        for input_rel in &filtered {
            match suite.evaluate(input_rel, &evaluator) {
                Ok(result) => results.push(result),
                Err(e) => unevaluated.push((input_rel.clone(), e.to_string())),
            }
        }
    }
    let (report, failed) = generate_report(verb, &results, &unevaluated, args.json);
    print!("{report}");
    for problem in &cut_short {
        eprintln!("einmo: the run is incomplete: {problem}");
    }
    Ok(if failed == 0 && cut_short.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// What `einmo generate` prints, and how many cases failed to produce an
/// artifact. One line per case — `✓` generated, `!` generated but the
/// artifact records an evaluator error, `✗` not generated — then a summary.
///
/// An artifact recording an error was still generated, and may even be the
/// intended baseline, so it is not a failure; but a tick beside it would
/// read as "this case ran fine".
fn generate_report(
    verb: &str,
    results: &[crate::einmo_suite::FileResult],
    unevaluated: &[(PathBuf, String)],
    json: bool,
) -> (String, usize) {
    use std::fmt::Write as _;
    let (mut written, mut failed, mut errored) = (0usize, unevaluated.len(), 0usize);
    let mut lines = String::new();
    for result in results.iter().filter(|r| !r.ignored) {
        let name = result.rel_path.display();
        if !result.written_and_verified {
            failed += 1;
            let detail = result.detail.as_deref().unwrap_or("");
            let _ = writeln!(lines, "  ✗ {name} ({})", visible_text(detail));
        } else if result.status == crate::format::Status::Normal {
            written += 1;
            let _ = writeln!(lines, "  ✓ {name}");
        } else {
            written += 1;
            errored += 1;
            let _ = writeln!(lines, "  ! {name} ({})", result.status);
        }
    }
    for (input, why) in unevaluated {
        let _ = writeln!(lines, "  ✗ {} — {why}", input.display());
    }
    if json {
        let line = format!("{{\"{verb}\":{written},\"failed\":{failed},\"errored\":{errored}}}\n");
        return (line, failed);
    }
    let _ = write!(lines, "{verb} {written} file(s), {failed} failure(s)");
    if errored > 0 {
        let _ = write!(
            lines,
            "; {errored} of them record an evaluator error (marked `!`): \
             `einmo body generated/<file>` shows it"
        );
    }
    lines.push('\n');
    (lines, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `einmo generate` must write what the output gate regenerates: a
    /// dependent case gets its DIFF section. It did not, so a suite with a
    /// dependent case failed its output gate straight after `generate` and
    /// `promote generated to output`.
    #[test]
    fn generate_writes_a_dependent_cases_diff_like_the_output_gate_does() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("input");
        std::fs::create_dir_all(&input).unwrap();
        std::fs::write(input.join("a.foo"), "one\n").unwrap();
        std::fs::write(input.join("a++b.foo"), "two\n").unwrap();
        let code = cmd_generate(EvaluateArgs {
            work_dir: tmp.path().to_path_buf(),
            command: "cat".to_string(),
            filter: None,
            walk_depth_limit: None,
            json: true,
        })
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        let dependent =
            EinmoFile::from_file(&tmp.path().join("generated").join("a++b.foo.einmo")).unwrap();
        assert_eq!(dependent.metadata().status, crate::format::Status::Normal);
        assert!(dependent.section("DIFF").is_some());

        // And the gate agrees with it: accept, then regenerate and compare.
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config.clone()), None)
            .unwrap()
            .promote(
                Stage::Generated,
                Stage::Output,
                &crate::config::KeySource::from_passphrase(""),
                None,
                None,
            )
            .unwrap();
        let runner = crate::einmo_suite::EinmoTestRunner::new(config);
        runner
            .evaluate_all(&CommandEvaluator {
                command: "cat".to_string(),
                limit: None,
            })
            .unwrap();
        let cmp = crate::compare::compare(
            runner.config(),
            Stage::Generated,
            Stage::Output,
            runner.config().match_sections(),
            None,
        )
        .unwrap();
        assert!(cmp.differing.is_empty(), "{:?}", cmp.differing);
    }

    /// An option written after the file names is an option. It used to be
    /// taken as another file name — and a file name matching nothing was
    /// ignored — so `einmo flag … case.einmo --reason "why"` flagged the
    /// case with no reason recorded.
    #[test]
    fn an_option_after_the_file_names_is_still_an_option() {
        let cli = Cli::try_parse_from([
            "einmo", "flag", "/tmp/s", "checked", "a.einmo", "--reason", "why",
        ])
        .unwrap();
        let Command::Flag(args) = cli.command else {
            panic!("flag");
        };
        assert_eq!(args.reason, "why");
        assert_eq!(args.files, [PathBuf::from("a.einmo")]);

        let cli =
            Cli::try_parse_from(["einmo", "retract", "/tmp/s", "checked", "a.einmo", "--json"])
                .unwrap();
        let Command::Retract(args) = cli.command else {
            panic!("retract");
        };
        assert!(args.json);
        assert_eq!(args.files, [PathBuf::from("a.einmo")]);
    }

    /// A file name that is not a case of the suite stops the command.
    #[test]
    fn a_file_name_that_matches_no_case_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("input")).unwrap();
        std::fs::write(tmp.path().join("input").join("a.foo"), "x").unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        let ok = files_ref_to_ids(&[PathBuf::from("a.foo.einmo")], &config).unwrap();
        assert_eq!(ok.unwrap().len(), 1);
        for bad in ["typo.foo.einmo", "../../etc/passwd", "--reason"] {
            let error = files_ref_to_ids(&[PathBuf::from(bad)], &config)
                .unwrap_err()
                .to_string();
            assert!(error.contains("is not a case of this suite"), "{error}");
        }
        assert!(files_ref_to_ids(&[], &config).unwrap().is_none());
    }

    /// A case whose evaluator failed still gets an artifact, but not a tick.
    #[test]
    fn generate_marks_a_case_that_recorded_an_evaluator_error() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("input");
        std::fs::create_dir_all(&input).unwrap();
        std::fs::write(input.join("ok.txt"), "fine\n").unwrap();
        std::fs::write(input.join("boom.txt"), "boom\n").unwrap();
        let runner = crate::einmo_suite::EinmoTestRunner::new(TestConfig::new(
            tmp.path(),
            ValidationLevel::Output,
        ));
        // Succeeds on "fine", exits 1 on anything else.
        let evaluator = CommandEvaluator {
            command: "grep fine".to_string(),
            limit: None,
        };
        for single in [false, true] {
            let results = if single {
                ["boom.txt", "ok.txt"]
                    .iter()
                    .map(|name| runner.evaluate(Path::new(name), &evaluator).unwrap())
                    .collect()
            } else {
                runner.evaluate_all(&evaluator).unwrap().files
            };
            let (report, failed) = generate_report("generated", &results, &[], false);
            assert_eq!(failed, 0, "an artifact was written for both");
            assert!(report.contains("  ✓ ok.txt.einmo\n"), "{report}");
            assert!(
                report.contains("  ! boom.txt.einmo (input-error)\n"),
                "{report}"
            );
            assert!(
                report.contains("generated 2 file(s), 0 failure(s); 1 of them"),
                "{report}"
            );
            let (json, _) = generate_report("generated", &results, &[], true);
            assert_eq!(json, "{\"generated\":2,\"failed\":0,\"errored\":1}\n");
        }
        let (plain, _) = generate_report("generated", &[], &[], false);
        assert_eq!(plain, "generated 0 file(s), 0 failure(s)\n");
    }

    // ---- tests added for mutants that survived (2026-12-28) ----

    /// Every case that could not be written counts as a failure.
    #[test]
    fn generate_counts_every_case_that_was_not_written() {
        let failed = |name: &str| crate::einmo_suite::FileResult {
            rel_path: PathBuf::from(name),
            status: crate::Status::OutputError,
            written_and_verified: false,
            ignored: false,
            detail: Some("could not write".into()),
        };
        let results = [failed("a.einmo"), failed("b.einmo"), failed("c.einmo")];
        let (report, count) = generate_report("generated", &results, &[], false);
        assert_eq!(count, 3);
        assert!(
            report.contains("  ✗ a.einmo (could not write)\n"),
            "{report}"
        );
        assert!(
            report.contains("generated 0 file(s), 3 failure(s)"),
            "{report}"
        );
    }

    /// The expected hash beside the binary: the first word of
    /// `einmo.sha256`, or nothing when the file is absent or blank.
    #[test]
    fn the_sidecar_hash_is_the_first_word_of_the_file_beside_the_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("einmo");
        assert_eq!(read_sidecar_hash(&exe), None);
        std::fs::write(tmp.path().join("einmo.sha256"), "  \n").unwrap();
        assert_eq!(read_sidecar_hash(&exe), None);
        std::fs::write(tmp.path().join("einmo.sha256"), "abc123  einmo\n").unwrap();
        assert_eq!(read_sidecar_hash(&exe).as_deref(), Some("abc123"));
    }

    #[test]
    fn sha256_file_is_the_files_sha256() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("f");
        std::fs::write(&path, "abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(sha256_file(&tmp.path().join("absent")).is_err());
    }

    /// "Only in whitespace" is said when EVERY changed line differs only
    /// that way; otherwise the note counts the ones that do.
    #[test]
    fn the_whitespace_note_says_only_when_every_changed_line_is_invisible() {
        let all = section_line_diff("x \ny \n", "x\ny\n");
        assert!(
            all.contains("(the difference is only in trailing whitespace"),
            "{all}"
        );
        let some = section_line_diff("x \nold\n", "x\nnew\n");
        assert!(
            some.contains("(1 of the changed line(s) above differ only in trailing whitespace"),
            "{some}"
        );
        // More lines added than removed: still not "only".
        let grown = section_line_diff("x \n", "x\nextra\n");
        assert!(grown.contains("(1 of the changed line(s) above"), "{grown}");
    }

    /// A verified signature made with a passphrase nobody gave this run is
    /// announced, and says where the passphrase came from.
    #[test]
    fn a_verified_passphrase_nobody_typed_is_traced_to_its_source() {
        let tmp = tempfile::tempdir().unwrap();
        let plain = TestConfig::new(tmp.path(), ValidationLevel::Verified);
        let inputs =
            |cli: Option<&'static str>, env: Option<&'static str>, interactive| KeyCascadeInputs {
                cli_passphrase: cli,
                stdin_passphrase: None,
                interactive,
                env_passphrase: env,
            };
        let source = |to, cli, env, interactive, config: &TestConfig| {
            untyped_verified_source(to, &inputs(cli, env, interactive), config)
        };
        assert_eq!(source(Stage::Verified, None, None, false, &plain), None);
        assert_eq!(
            source(Stage::Verified, Some("typed"), Some("env"), false, &plain),
            None
        );
        assert_eq!(
            source(Stage::Verified, None, Some("env"), true, &plain),
            None
        );
        assert_eq!(
            source(Stage::Checked, None, Some("env"), false, &plain),
            None
        );
        assert!(
            source(Stage::Verified, None, Some("env"), false, &plain)
                .unwrap()
                .contains("EINMO_PASSPHRASE")
        );

        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\nverified = \"stored\"\n",
        )
        .unwrap();
        let stored = TestConfig::new(tmp.path(), ValidationLevel::Verified);
        assert!(
            source(Stage::Verified, None, None, false, &stored)
                .unwrap()
                .contains("einmo.toml")
        );
        assert_eq!(
            source(Stage::Verified, Some("typed"), None, false, &stored),
            None
        );
    }

    /// What a terminal would act on is shown, not sent: an escape sequence
    /// that erases a line, a carriage return that overwrites it, a
    /// direction override or a zero-width character would each put on the
    /// reviewer's screen something other than what was signed.
    #[test]
    fn text_shown_to_a_reviewer_cannot_drive_the_terminal() {
        assert_eq!(
            visible_text("result: 6 WRONG\u{1b}[2K\rresult: 5"),
            "result: 6 WRONG␛[2K␍result: 5"
        );
        assert_eq!(visible_text("a\u{7}b\u{7f}c\0"), "a␇b␡c␀");
        assert_eq!(visible_text("x\u{9b}2K"), "x\\u{9b}2K");
        assert_eq!(visible_text("ab\u{202e}dc"), "ab\\u{202e}dc");
        assert_eq!(visible_text("a\u{200b}b\u{feff}"), "a\\u{200b}b\\u{feff}");
        // A space that is not the space, a soft hyphen, an Arabic letter
        // mark, a deprecated format character, a tag character.
        assert_eq!(visible_text("1\u{a0}000"), "1\\u{a0}000");
        assert_eq!(
            visible_text("a\u{ad}b\u{61c}c\u{206a}d\u{3000}e"),
            "a\\u{ad}b\\u{61c}c\\u{206a}d\\u{3000}e"
        );
        assert_eq!(visible_text("ok\u{e0041}"), "ok\\u{e0041}");
        // Ordinary text — including line feeds, tabs and non-Latin text —
        // is untouched, and not copied.
        let plain = "line one\n\tindented ✓ 结果 café\n";
        assert!(matches!(visible_text(plain), std::borrow::Cow::Borrowed(_)));

        // The diff shows it; a body is made visible for a terminal only.
        let diff = section_line_diff("result: 5\n", "result: 6\u{1b}[2K\rresult: 5\n");
        assert!(diff.contains("+result: 6␛[2K␍\n"), "{diff}");
        assert!(!diff.contains('\u{1b}'), "{diff}");
        assert_eq!(body_for("a\u{1b}b", true), "a␛b");
        assert_eq!(body_for("a\u{1b}b", false), "a\u{1b}b");
    }

    /// Before signing for verified the reviewer is told what the signature
    /// covers: the count, each case, and what it does at verified.
    #[test]
    fn the_attestation_preview_says_what_is_about_to_be_signed() {
        use crate::PromotionEffect::{New, Replaces, SameContent};
        let id = |name: &str| EinmoId::from_input_rel(Path::new(name)).unwrap();
        let text = attestation_preview(
            Path::new("suite"),
            Stage::Checked,
            &[
                (id("a.foo"), New, crate::Status::Normal),
                (id("b.foo"), Replaces, crate::Status::InputError),
                (id("c.foo"), SameContent, crate::Status::Normal),
            ],
        );
        assert!(
            text.contains("about to sign 3 case(s) for verified in suite"),
            "{text}"
        );
        assert!(text.contains("1 new, 1 replacing"), "{text}");
        assert!(text.contains("  a.foo  (new)\n"), "{text}");
        assert!(text.contains("  b.foo  (REPLACES a different verified result)\n"));
        assert!(text.contains("  c.foo  (same content)\n"));
        // A result that records an evaluator error is pointed out.
        assert!(
            text.contains("1 of them record an evaluator error"),
            "{text}"
        );
        assert!(text.contains("  b.foo  (input-error)\n"), "{text}");

        let many: Vec<_> = (0..25)
            .map(|n| (id(&format!("n{n:02}.foo")), New, crate::Status::Normal))
            .collect();
        let text = attestation_preview(Path::new("suite"), Stage::Checked, &many);
        assert!(text.contains("  n19.foo"), "{text}");
        assert!(!text.contains("  n20.foo"), "{text}");
        assert!(text.contains("… and 5 more"), "{text}");
        assert!(!text.contains("evaluator error"), "{text}");

        let none = attestation_preview(Path::new("suite"), Stage::Checked, &[]);
        assert!(none.contains("nothing at checked to sign"), "{none}");
    }

    #[test]
    fn a_live_review_session_is_noted_and_its_absence_is_silent() {
        assert_eq!(live_review_note(None, "Promoting"), None);
        let note = live_review_note(Some(PathBuf::from("/run/x.sock")), "Flagging").unwrap();
        assert!(note.contains("a review session is live"), "{note}");
        assert!(note.contains("/run/x.sock"), "{note}");
        assert!(note.contains("Flagging changes"), "{note}");
    }

    /// Output that is not text is refused for that case, saying where —
    /// never recorded with the bad bytes replaced.
    #[test]
    fn evaluator_output_that_is_not_utf8_is_refused_not_repaired() {
        use crate::einmo_suite::Evaluator as _;
        let bad = CommandEvaluator {
            command: "printf 'out \\377 byte\\n'".to_string(),
            limit: None,
        };
        let error = bad.evaluate("").unwrap_err();
        assert!(error.contains("not valid UTF-8"), "{error}");
        assert!(error.contains("offset 4"), "{error}");

        let fine = CommandEvaluator {
            command: "printf 'caf\\303\\251 \\342\\234\\223\\n'".to_string(),
            limit: None,
        };
        assert_eq!(fine.evaluate("").unwrap(), ["café ✓\n"]);
    }

    /// An input larger than a pipe holds goes through an evaluator that
    /// answers as it reads, and through one that never reads at all. The
    /// first used to hang forever; the second is a normal result.
    #[test]
    fn a_large_input_neither_hangs_nor_fails_the_evaluator() {
        use crate::einmo_suite::Evaluator as _;
        let large: String = (0..200_000).map(|n| format!("{n}\n")).collect();
        assert!(large.len() > 1_000_000);

        let echo = CommandEvaluator {
            command: "cat".to_string(),
            limit: None,
        };
        assert_eq!(echo.evaluate(&large).unwrap(), std::slice::from_ref(&large));

        let deaf = CommandEvaluator {
            command: "echo heard nothing".to_string(),
            limit: None,
        };
        assert_eq!(deaf.evaluate(&large).unwrap(), ["heard nothing\n"]);

        let early = CommandEvaluator {
            command: "head -n 1".to_string(),
            limit: None,
        };
        assert_eq!(early.evaluate(&large).unwrap(), ["0\n"]);
    }

    /// A time limit ends an evaluator that reaches it — and whatever the
    /// evaluator started — instead of waiting for it; and an evaluator a
    /// signal ended is reported as that, not as "exited -1".
    #[test]
    fn the_time_limit_stops_an_evaluator_and_a_signal_is_named() {
        use crate::einmo_suite::Evaluator as _;
        let started = std::time::Instant::now();
        let hung = CommandEvaluator {
            // The shell starts a child and waits: both must go.
            command: "sleep 30; echo late".to_string(),
            limit: Some(std::time::Duration::from_secs(1)),
        };
        let error = hung.evaluate("x").unwrap_err();
        assert!(error.contains("time limit of 1s"), "{error}");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(15),
            "it was stopped, not waited for: {:?}",
            started.elapsed()
        );

        let quick = CommandEvaluator {
            command: "cat".to_string(),
            limit: Some(std::time::Duration::from_secs(30)),
        };
        assert_eq!(quick.evaluate("in time\n").unwrap(), ["in time\n"]);

        // A process that leaves the evaluator's group and keeps its output
        // open is beyond the signal, but not allowed to hold the run: the
        // shell here ends at once, and the pipe stays open for 30 seconds.
        if std::process::Command::new("setsid")
            .arg("true")
            .status()
            .is_ok_and(|status| status.success())
        {
            let started = std::time::Instant::now();
            let escaped = CommandEvaluator {
                command: "setsid sleep 30 & echo started".to_string(),
                limit: Some(std::time::Duration::from_secs(1)),
            };
            let error = escaped.evaluate("x").unwrap_err();
            assert!(error.contains("time limit of 1s"), "{error}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(15),
                "{:?}",
                started.elapsed()
            );
        }

        let killed = CommandEvaluator {
            command: "kill -9 $$".to_string(),
            limit: None,
        };
        let error = killed.evaluate("x").unwrap_err();
        assert!(error.contains("killed by signal 9"), "{error}");
    }

    /// What is signed must be what was listed: a source rewritten, a
    /// destination that appeared, or a case added or removed between the
    /// listing and the signature is named.
    #[test]
    fn a_suite_that_changed_since_the_preview_is_noticed() {
        let row = |id: &str, source: &str, destination: Option<&str>| {
            (
                id.to_string(),
                Some(source.to_string()),
                destination.map(str::to_string),
            )
        };
        let before = vec![row("a.foo", "h1", None), row("b.foo", "h2", Some("d2"))];
        assert!(changed_since(&before, &before.clone()).is_empty());

        let source_rewritten = vec![
            row("a.foo", "CHANGED", None),
            row("b.foo", "h2", Some("d2")),
        ];
        assert_eq!(changed_since(&before, &source_rewritten), ["a.foo"]);

        let destination_appeared = vec![
            row("a.foo", "h1", Some("new")),
            row("b.foo", "h2", Some("d2")),
        ];
        assert_eq!(changed_since(&before, &destination_appeared), ["a.foo"]);

        let case_added = vec![
            row("a.foo", "h1", None),
            row("b.foo", "h2", Some("d2")),
            row("c.foo", "h3", None),
        ];
        assert_eq!(changed_since(&before, &case_added), ["c.foo"]);
        assert_eq!(changed_since(&case_added, &before), ["c.foo"]);

        // And the hashes are of the files as they are on disk.
        let tmp = tempfile::tempdir().unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Verified);
        std::fs::create_dir_all(config.stage_dir(Stage::Checked)).unwrap();
        let artifact = config.stage_dir(Stage::Checked).join("a.foo.einmo");
        std::fs::write(&artifact, "one").unwrap();
        let id = EinmoId::from_input_rel(Path::new("a.foo")).unwrap();
        let preview = [(id, crate::PromotionEffect::New, crate::Status::Normal)];
        let first = previewed_bytes(&config, Stage::Checked, Stage::Verified, &preview);
        assert!(first[0].1.is_some() && first[0].2.is_none(), "{first:?}");
        std::fs::write(&artifact, "two").unwrap();
        let second = previewed_bytes(&config, Stage::Checked, Stage::Verified, &preview);
        assert_eq!(changed_since(&first, &second), ["a.foo"]);
    }

    // ---- compare --diff: showing the reviewer what changed ----

    #[test]
    fn section_diff_marks_removed_added_and_context_lines() {
        let diff = section_line_diff("one\ntwo\nthree\n", "one\n2\nthree\n");
        let lines: Vec<&str> = diff.lines().collect();
        assert!(lines[0].trim_start().starts_with("@@"), "{diff}");
        assert_eq!(
            &lines[1..],
            ["     one", "    -two", "    +2", "     three"]
        );
    }

    #[test]
    fn identical_sections_have_an_empty_diff() {
        assert_eq!(section_line_diff("same\n", "same\n"), "");
    }

    /// The reviewer attests bytes. A change they cannot see in the diff —
    /// trailing spaces, CRLF — must be announced, not silently shown as two
    /// identical-looking lines.
    #[test]
    fn an_invisible_difference_is_announced() {
        for (left, right) in [("value\n", "value \n"), ("value\n", "value\r\n")] {
            let diff = section_line_diff(left, right);
            assert!(diff.contains("-value"), "{diff}");
            assert!(diff.contains("+value"), "{diff}");
            assert!(
                diff.contains("only in trailing whitespace or line endings"),
                "{diff}"
            );
        }
        // A visible change is not given the note.
        assert!(!section_line_diff("a\n", "b\n").contains("trailing whitespace"));

        // Found by review: an invisible change beside a visible one was not
        // announced at all.
        let mixed = section_line_diff("a\nb\n", "A\nb \n");
        assert!(
            mixed.contains("1 of the changed line(s) above differ only in trailing whitespace"),
            "{mixed}"
        );
    }

    #[test]
    fn a_missing_final_newline_is_shown() {
        let diff = section_line_diff("5\n", "5");
        assert!(diff.contains("(no newline at end)"), "{diff}");
    }

    #[test]
    fn compare_accepts_the_diff_flag() {
        let cli = Cli::try_parse_from([
            "einmo",
            "compare",
            "generated",
            "output",
            "/tmp/s",
            "--diff",
        ])
        .unwrap();
        let Command::Compare(args) = cli.command else {
            panic!("expected compare");
        };
        assert!(args.diff);
    }

    #[test]
    fn seal_and_census_parse_and_seal_never_debug_prints_a_passphrase() {
        assert!(Cli::try_parse_from(["einmo", "census", "/tmp/s", "--json"]).is_ok());
        let cli = Cli::try_parse_from([
            "einmo",
            "seal",
            "/tmp/s",
            "verified",
            "--passphrase",
            "hunter2",
        ])
        .unwrap();
        let Command::Seal(args) = cli.command else {
            panic!("expected seal");
        };
        assert_eq!(args.stage, "verified");
        let shown = format!("{args:?}");
        assert!(!shown.contains("hunter2"));
        assert!(shown.contains("SealArgs"), "{shown}");
        assert!(shown.contains("<redacted>"), "{shown}");
        assert!(shown.contains("verified"), "{shown}");
    }

    /// The census describes keys. It must never say a person signed: einmo
    /// cannot know that, and `EIMP-41` pins the same boundary in the README.
    #[test]
    fn census_text_speaks_of_keys_never_of_people_signing() {
        let tmp = tempfile::tempdir().unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        let alice = "ab".repeat(32);
        let census = crate::StampCensus {
            stages: vec![crate::StageCensus {
                stage: Stage::Verified,
                artifacts: 3,
                unverifiable: Vec::new(),
                without_stage_stamp: Vec::new(),
                without_post_quantum_stage_stamp: Vec::new(),
                signers: vec![crate::SignerCount {
                    pubkey_hex: alice,
                    class: crate::SignerClass::Unknown,
                    artifacts: 3,
                }],
                anonymous_only: 0,
                stamps: 9,
                stamps_by_suite: [(crate::LEGACY_SIGNATURE_SUITE, 9)].into(),
            }],
        };
        let text = census_text(&census, &config);
        assert!(text.contains("signature suite ed25519-argon2id-v1: 9 stamp(s), not post-quantum"));
        assert!(text.contains("no reviewer key configured"));
        assert!(text.contains("not evidence of a person"));
        let lower = text.to_lowercase();
        for claim in ["human", "signed by a person", "reviewed by"] {
            assert!(
                !lower.contains(claim),
                "census must not claim `{claim}`:\n{text}"
            );
        }
        let json = census_json(&census, &config);
        assert_eq!(json["post_quantum_stamps"], 0);
        assert_eq!(json["stages"][0]["signers"][0]["class"], "unknown");
    }

    // ---- what a person reads: the verify verdict and the list state ----

    fn verdict(
        whole_suite: bool,
        invalid_signatures: usize,
        problems: usize,
        failing_flags: usize,
    ) -> GateVerdict {
        GateVerdict {
            level: ValidationLevel::Output,
            whole_suite,
            invalid_signatures,
            problems,
            failing_flags,
            not_regenerated: 0,
        }
    }

    /// A run of the code that fell short fails the output gate by itself:
    /// what is in `generated/` for a case not run is from some earlier run.
    #[test]
    fn a_gate_whose_run_fell_short_has_failed() {
        let mut short = verdict(true, 0, 0, 0);
        assert!(short.passed());
        short.not_regenerated = 1;
        assert!(!short.passed());
        assert_eq!(short.word(), "failed");
        assert_eq!(
            short.line(),
            "output gate: FAILED: the code was not run for every case"
        );
    }

    /// The defect this replaces: an output gate that failed on a content
    /// difference printed "verified 24 file(s), 0 failure(s)" and exited 1.
    /// Every signature WAS valid; the gate still failed. Both facts must be
    /// on screen, and the verdict must be the one that matches the exit code.
    #[test]
    fn a_gate_that_fails_on_differences_alone_says_failed() {
        let v = verdict(true, 0, 2, 0);
        assert!(!v.passed());
        assert_eq!(v.line(), "output gate: FAILED: 2 problem(s)");
        assert_eq!(v.word(), "failed");
        assert_eq!(
            signature_line(24, 0),
            "signatures: 24 of 24 file(s) readable and correctly signed"
        );
    }

    #[test]
    fn a_clean_whole_suite_run_says_passed() {
        let v = verdict(true, 0, 0, 0);
        assert!(v.passed());
        assert_eq!(v.line(), "output gate: passed");
        assert_eq!(v.word(), "passed");
    }

    /// A file- or stage-scoped run evaluates no gate. Saying "passed" there
    /// would claim more than was checked.
    #[test]
    fn a_scoped_run_never_claims_the_gate_passed() {
        let v = verdict(false, 0, 0, 0);
        assert!(v.passed(), "nothing failed, so the exit code is success");
        assert_eq!(v.word(), "not-evaluated");
        assert!(v.line().starts_with("output gate: not evaluated"));
        assert!(!v.line().contains("passed"));
        // ...but a bad signature in a scoped run is still a failure.
        assert_eq!(verdict(false, 1, 0, 0).word(), "failed");
    }

    #[test]
    fn every_reason_a_gate_failed_is_named() {
        assert_eq!(
            verdict(true, 1, 2, 3).line(),
            "output gate: FAILED: 2 problem(s), 1 file(s) unreadable or incorrectly signed, 3 flagged artifact(s)"
        );
        assert_eq!(
            verdict(true, 0, 0, 1).line(),
            "output gate: FAILED: 1 flagged artifact(s)"
        );
    }

    /// Stage names must not be used as verbs in the summary: "verified N
    /// file(s)" reads as a claim about the verified stage.
    #[test]
    fn the_signature_line_uses_no_stage_name() {
        let line = signature_line(8, 1);
        assert_eq!(
            line,
            "signatures: 7 of 8 file(s) readable and correctly signed"
        );
        for stage in Stage::ALL {
            assert!(!line.contains(stage.dir_name()), "{line}");
        }
    }

    /// The defect this replaces: with any stage absent — the normal state of
    /// a suite awaiting its next promotion — every case was listed `differ`,
    /// so the one case whose results really disagreed could not be found.
    #[test]
    fn list_state_separates_waiting_from_disagreeing() {
        // generated, output, checked agree; verified not yet made.
        assert_eq!(
            ListState::of(&[Some("5"), Some("5"), Some("5"), None]),
            ListState::Incomplete
        );
        // Two present stages disagree — whether or not another is absent.
        assert_eq!(
            ListState::of(&[Some("6"), Some("5"), Some("5"), None]),
            ListState::Differ
        );
        assert_eq!(
            ListState::of(&[Some("5"), Some("5"), Some("5"), Some("6")]),
            ListState::Differ
        );
        // A gap between two agreeing stages is still only incomplete.
        assert_eq!(
            ListState::of(&[Some("5"), None, Some("5"), None]),
            ListState::Incomplete
        );
        assert_eq!(
            ListState::of(&[Some("5"), Some("5"), Some("5"), Some("5")]),
            ListState::Same
        );
        // Present nowhere: nothing disagrees, nothing is complete.
        assert_eq!(ListState::of::<&str>(&[None, None]), ListState::Incomplete);
    }

    /// `--differing` and the JSON `differing` field keep their documented
    /// meaning: everything that is not `same`.
    #[test]
    fn list_state_words() {
        assert_eq!(ListState::Same.word(), "same");
        assert_eq!(ListState::Incomplete.word(), "incomplete");
        assert_eq!(ListState::Differ.word(), "differ");
    }
    use clap::CommandFactory;

    #[test]
    fn verified_attestation_json_diagnostics_have_stable_kinds_and_prose() {
        let missing = problem_json(&Problem::MissingVerifiedAttestation {
            path: PathBuf::from("a.foo.einmo"),
        });
        assert_eq!(missing["kind"], "missing-verified-attestation");
        assert_eq!(missing["level"], "verified");
        assert!(
            missing["problem"]
                .as_str()
                .unwrap()
                .contains("no stage:verified stamp")
        );

        let reviewer = problem_json(&Problem::MissingExpectedReviewer {
            path: PathBuf::from("a.foo.einmo"),
            expected_prefix: "abcd".into(),
            found: vec!["1234".into()],
        });
        assert_eq!(reviewer["kind"], "missing-expected-reviewer");
        assert!(
            reviewer["problem"]
                .as_str()
                .unwrap()
                .contains("expected reviewer is absent")
        );

        let computer = problem_json(&Problem::KeyDerivedFromEmptyPassphrase {
            path: PathBuf::from("a.foo.einmo"),
        });
        assert_eq!(computer["kind"], "key-derived-from-empty-passphrase");
    }

    #[test]
    fn non_adjacent_promotions_are_refused_by_cli_and_absent_from_help() {
        let tmp = tempfile::tempdir().unwrap();
        for (from, to) in [("output", "verified"), ("verified", "checked")] {
            let err = cmd_promote(PromoteArgs {
                args: vec![
                    from.into(),
                    "to".into(),
                    to.into(),
                    tmp.path().display().to_string(),
                ],
                filter: None,
                passphrase: Some("human".into()),
                stdin_passphrase: false,
                interactive: false,
                post_quantum: false,
                walk_depth_limit: None,
                json: false,
            })
            .unwrap_err();
            assert!(matches!(err, EinmoError::IllegalTransition { .. }));
        }

        let mut command = Cli::command();
        let help = command
            .find_subcommand_mut("promote")
            .unwrap()
            .render_long_help()
            .to_string();
        assert!(help.contains("output to verified"), "{help}");
        assert!(help.contains("are refused"), "{help}");
        assert!(!help.contains("Legal pairs:"), "{help}");
        assert!(help.contains("checked to verified"), "{help}");
        assert!(!help.contains("verified to checked"), "{help}");
    }

    #[test]
    fn parse_transition_ok_and_errors() {
        assert_eq!(
            parse_transition("output:checked").unwrap(),
            (Stage::Output, Stage::Checked)
        );
        assert!(parse_transition("output>checked").is_err());
        assert!(parse_transition("output:bogus").is_err());
    }

    /// `->` is not accepted: it collided with shell redirection (an UNQUOTED
    /// `checked->verified` on the command line had its `>` eaten by the shell
    /// — redirecting stdout to a file named `verified` — so einmo received
    /// only `checked-` and failed with a baffling `transition "checked-"`
    /// error) and `to` is easier to type. The spaced `to` keyword (handled in
    /// `split_promote_args`) is preferred; `:` and `..` remain as
    /// quoting-free glued alternatives.
    #[test]
    fn transition_accepts_redirect_safe_separators() {
        let want = (Stage::Checked, Stage::Verified);
        assert_eq!(parse_transition("checked:verified").unwrap(), want);
        assert_eq!(parse_transition("checked..verified").unwrap(), want);
        // `->` is no longer a valid separator at all.
        assert!(parse_transition("checked->verified").is_err());
    }

    #[test]
    fn split_promote_spaced_and_glued_agree() {
        let want = (Stage::Checked, Stage::Verified);
        let strs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        // Spaced form: `checked to verified <dir> [files]`.
        let (f, t, dir, files) =
            split_promote_args(&strs(&["checked", "to", "verified", "suite", "a.einmo"])).unwrap();
        assert_eq!((f, t), want);
        assert_eq!(dir, PathBuf::from("suite"));
        assert_eq!(files, vec![PathBuf::from("a.einmo")]);

        // `to` is case-insensitive.
        assert_eq!(
            split_promote_args(&strs(&["checked", "TO", "verified", "suite"]))
                .map(|(f, t, _, _)| (f, t))
                .unwrap(),
            want
        );

        // Glued forms all agree with the spaced form.
        for glued in ["checked:verified", "checked..verified"] {
            let (f, t, dir, files) = split_promote_args(&strs(&[glued, "suite"])).unwrap();
            assert_eq!((f, t), want, "{glued}");
            assert_eq!(dir, PathBuf::from("suite"));
            assert!(files.is_empty());
        }

        // `->` is no longer accepted, glued or otherwise.
        assert!(split_promote_args(&strs(&["checked->verified", "suite"])).is_err());
    }

    /// EIMP-01 §S.4: `--level output` must run the code it grades. Both
    /// refusals are asserted, because the dangerous case is the silent one —
    /// a stale `generated/` compares clean against the baseline it was
    /// promoted to, so the gate would go green while asserting nothing.
    #[test]
    fn output_level_requires_an_evaluator_and_the_others_refuse_one() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("input")).unwrap();
        let dir = tmp.path().to_string_lossy().into_owned();

        let missing = cmd_verify(VerifyArgs {
            work_dir: tmp.path().to_path_buf(),
            level: "output".into(),
            command: None,
            fail_fast: false,
            fail_at_end: false,
            stage: None,
            all: false,
            files: vec![],
            walk_depth_limit: None,
            json: false,
            flag_is_not_failure: false,
        });
        let msg = format!("{:?}", missing.unwrap_err());
        assert!(
            msg.contains("--command"),
            "the refusal must name the fix: {msg}"
        );

        let pointless = cmd_verify(VerifyArgs {
            work_dir: tmp.path().to_path_buf(),
            level: "checked".into(),
            command: Some("cat".into()),
            fail_fast: false,
            fail_at_end: false,
            stage: None,
            all: false,
            files: vec![],
            walk_depth_limit: None,
            json: false,
            flag_is_not_failure: false,
        });
        let msg = format!("{:?}", pointless.unwrap_err());
        assert!(
            msg.contains("meaningless"),
            "a non-generating level must refuse an evaluator: {msg}"
        );
        let _ = dir;
    }

    #[test]
    fn cli_parses_subcommands() {
        // Smoke: the parser accepts each subcommand shape.
        assert!(Cli::try_parse_from(["einmo", "verify", "/tmp/s", "--all"]).is_ok());
        assert!(Cli::try_parse_from(["einmo", "compare", "output", "checked", "/tmp/s"]).is_ok());
        assert!(Cli::try_parse_from(["einmo", "promote", "output:checked", "/tmp/s"]).is_ok());
        assert!(Cli::try_parse_from(["einmo", "self-check", "--quiet"]).is_ok());
        assert!(Cli::try_parse_from(["einmo", "generate", "/tmp/s", "--command", "cat"]).is_ok());
        // `evaluate` survives as an alias for `generate` (EIMP-01 §S.2).
        assert!(Cli::try_parse_from(["einmo", "evaluate", "/tmp/s", "--command", "cat"]).is_ok());
        // `regenerate-output` is gone (EIMP-01 §S.5). Asserted rather than
        // merely deleted, so a re-added verb has to be a deliberate act.
        assert!(
            Cli::try_parse_from(["einmo", "regenerate-output", "/tmp/s", "--command", "cat"])
                .is_err()
        );
        assert!(
            Cli::try_parse_from(["einmo", "verify", "/tmp/s", "--flag-is-not-failure"]).is_ok()
        );
    }

    /// The README's canonical commands (`EIMP-41` §S.6) must be present and
    /// must parse — a documented command the parser rejects is a broken
    /// promise to the first person who copies it.
    #[test]
    fn readme_cli_examples_parse() {
        const EXAMPLES: [&str; 6] = [
            "einmo generate my_suite --command ./my-evaluator",
            "einmo verify my_suite --level output --command ./my-evaluator",
            "einmo verify my_suite --level checked",
            "einmo verify my_suite --level verified",
            "einmo promote generated to output my_suite",
            "einmo promote checked to verified my_suite --interactive",
        ];
        let readme = include_str!("../README.md");

        for example in EXAMPLES {
            assert!(
                readme.contains(example),
                "README must contain canonical CLI example {example:?}"
            );
            assert!(
                Cli::try_parse_from(example.split_ascii_whitespace()).is_ok(),
                "README CLI example must parse: {example}"
            );
        }
    }

    // EIMP-1 S.3: flags break the goal-state gate by default.

    #[test]
    fn flags_fail_the_gate_by_default() {
        assert!(flags_fail_the_gate(1, false));
        assert!(flags_fail_the_gate(3, false));
    }

    #[test]
    fn flags_do_not_fail_the_gate_when_downgraded() {
        assert!(!flags_fail_the_gate(1, true));
        assert!(!flags_fail_the_gate(3, true));
    }

    #[test]
    fn no_flags_never_fails_the_gate_either_way() {
        assert!(!flags_fail_the_gate(0, false));
        assert!(!flags_fail_the_gate(0, true));
    }

    #[test]
    fn cli_parses_list_and_body() {
        assert!(Cli::try_parse_from(["einmo", "list", "/tmp/s"]).is_ok());
        assert!(Cli::try_parse_from(["einmo", "list", "/tmp/s", "--differing", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["einmo", "list", "/tmp/s", "--filter", "foop/23"]).is_ok());
        assert!(Cli::try_parse_from(["einmo", "body", "/tmp/a.einmo"]).is_ok());
        assert!(
            Cli::try_parse_from([
                "einmo",
                "body",
                "/tmp/a.einmo",
                "--section",
                "OUTPUT",
                "--bare"
            ])
            .is_ok()
        );
    }

    #[test]
    fn cli_promote_collects_positional_args() {
        // Glued + files.
        let cli = Cli::try_parse_from([
            "einmo",
            "promote",
            "output:checked",
            "/tmp/s",
            "a.einmo",
            "b.einmo",
        ])
        .unwrap();
        let Command::Promote(a) = cli.command else {
            panic!("expected Promote");
        };
        let (f, t, dir, files) = split_promote_args(&a.args).unwrap();
        assert_eq!((f, t), (Stage::Output, Stage::Checked));
        assert_eq!(dir, PathBuf::from("/tmp/s"));
        assert_eq!(
            files,
            vec![PathBuf::from("a.einmo"), PathBuf::from("b.einmo")]
        );
    }

    #[test]
    fn cli_promote_spaced_form_parses() {
        // The shell-safe spoken form, the whole point of `to`.
        let cli = Cli::try_parse_from([
            "einmo", "promote", "checked", "to", "verified", "/tmp/s", "x.einmo",
        ])
        .unwrap();
        let Command::Promote(a) = cli.command else {
            panic!("expected Promote");
        };
        let (f, t, dir, files) = split_promote_args(&a.args).unwrap();
        assert_eq!((f, t), (Stage::Checked, Stage::Verified));
        assert_eq!(dir, PathBuf::from("/tmp/s"));
        assert_eq!(files, vec![PathBuf::from("x.einmo")]);
    }

    #[test]
    fn cli_promote_no_files_is_empty() {
        let cli = Cli::try_parse_from([
            "einmo",
            "promote",
            "output:checked",
            "/tmp/s",
            "--filter",
            "*",
        ])
        .unwrap();
        let Command::Promote(a) = cli.command else {
            panic!("expected Promote");
        };
        let (_, _, _, files) = split_promote_args(&a.args).unwrap();
        assert!(files.is_empty());
        assert_eq!(a.filter.as_deref(), Some("*"));
    }

    #[test]
    fn cli_verify_accepts_positional_files() {
        let cli = Cli::try_parse_from(["einmo", "verify", "--all", "/tmp/s", "x.einmo"]).unwrap();
        let Command::Verify(a) = cli.command else {
            panic!("expected Verify");
        };
        assert_eq!(a.files, vec![PathBuf::from("x.einmo")]);
    }

    #[test]
    fn resolve_files_from_iter_empty() {
        assert!(resolve_files_from_iter(Vec::new(), std::iter::empty()).is_empty());
    }

    #[test]
    fn resolve_files_from_iter_no_dash() {
        let files = vec![PathBuf::from("a.einmo"), PathBuf::from("b.einmo")];
        let out = resolve_files_from_iter(files.clone(), ["c".into()].into_iter());
        assert_eq!(out, files);
    }

    #[test]
    fn resolve_files_from_iter_dash_replaced_by_stdin() {
        let out = resolve_files_from_iter(
            vec![PathBuf::from("-")],
            ["a.einmo", "b.einmo"].into_iter().map(String::from),
        );
        assert_eq!(
            out,
            vec![PathBuf::from("a.einmo"), PathBuf::from("b.einmo")]
        );
    }

    #[test]
    fn resolve_files_from_iter_dash_mixed_with_files() {
        let out = resolve_files_from_iter(
            vec![
                PathBuf::from("pre.einmo"),
                PathBuf::from("-"),
                PathBuf::from("post.einmo"),
            ],
            ["a.einmo", "b.einmo"].into_iter().map(String::from),
        );
        assert_eq!(
            out,
            vec![
                PathBuf::from("pre.einmo"),
                PathBuf::from("a.einmo"),
                PathBuf::from("b.einmo"),
                PathBuf::from("post.einmo"),
            ]
        );
    }

    #[test]
    fn resolve_files_from_iter_skips_blank_lines() {
        let out = resolve_files_from_iter(
            vec![PathBuf::from("-")],
            ["a.einmo", "", "  ", "b.einmo"]
                .into_iter()
                .map(String::from),
        );
        assert_eq!(
            out,
            vec![PathBuf::from("a.einmo"), PathBuf::from("b.einmo")]
        );
    }

    #[test]
    fn files_ref_empty_is_none() {
        assert!(files_ref(&[]).is_none());
        let v = vec![PathBuf::from("a.einmo")];
        assert_eq!(files_ref(&v), Some(v.as_slice()));
    }
}
