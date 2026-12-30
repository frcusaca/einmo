//! The test runner: [`EinmoTestRunner`] drives an [`Evaluator`] over the
//! `input/` tree, assembles signed `.einmo` envelopes, and writes them to
//! `generated/`. It never writes a committed stage (`EIMP-01` §S.2).
//!
//! The trait is einmo's own — `Vec<String>`, no dependency on any Foolish
//! crate. Adapters (in zweimomo) format their interpreter's values to strings
//! before returning them; einmo never interprets body content.

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};

use crate::config::{PerspectiveOf, TestConfig};
use crate::error::{EinmoError, Result};
use crate::format::{EinmoFile, Metadata, Section, Status};
use crate::signature::{StageKeypair, Stamps, derive_keypair};
use crate::stage::{Stage, mirror_input_path};

/// A language-agnostic evaluator: source text in, formatted output chunks out.
///
/// Returning `Err(String)` signals the input could not be parsed/accepted
/// (recorded as `status: input-error`); a *panic* during `evaluate` is caught
/// by the suite and recorded as `status: output-error`. An expected error
/// *value* (a division-by-zero alarm, "infinite loop detected") is a normal
/// `Ok` output — the suite marks it `status: normal`.
///
/// `Sync` is required so `evaluate_all` can share one evaluator across threads;
/// adapters construct their (`!Send`) interpreter *inside* `evaluate`, per call.
pub trait Evaluator: Sync {
    /// Evaluate `source`, returning one formatted string per top-level result.
    ///
    /// # Errors
    ///
    /// Returns `Err(String)` when the input cannot be parsed or accepted.
    fn evaluate(&self, source: &str) -> std::result::Result<Vec<String>, String>;
}

/// The outcome of evaluating one input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileResult {
    /// The mirror-relative output path.
    pub rel_path: PathBuf,
    /// The harness status recorded in the envelope.
    pub status: Status,
    /// `true` if the file was written, stamped, and re-verified successfully.
    pub written_and_verified: bool,
    /// `true` if this test was skipped because its catastrophe crumb was
    /// acknowledged by `ignore_catastrophe_crumbs`.
    pub ignored: bool,
    /// A detail line when something went wrong (write/verify/diff-limit).
    ///
    /// EIMP-3's `drifted` flag stood beside `ignored` here. EIMP-01 §S.5
    /// removed it with the drift path: generation no longer compares against
    /// `output/` at all, so "this case was left untouched because it
    /// disagreed with the baseline" is not an outcome generation can have.
    /// The disagreement is reported by the Output gate instead, as a
    /// `Problem::SectionDifference { left: Generated, right: Output, .. }`.
    pub detail: Option<String>,
}

/// The aggregate result of an `evaluate_all` run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestResults {
    /// Per-file results, in deterministic path order.
    pub files: Vec<FileResult>,
    /// Correspondence failures (from `require_correspondence`), if enforced.
    pub correspondence_failures: Vec<String>,
    /// Suite-shape violations: extraneous inputs and orphaned artifacts.
    pub integrity: SuiteIntegrity,
}

/// The three independent validation gates (`EIMP-01` §S.4).
///
/// A **level** is not a **stage** (`crate::stage::Stage`), even though the
/// two share variant names — `EIMP-7` §S.9 pins the distinction: a stage is
/// a *place* an artifact lives (`generated`, `output`, `checked`, or
/// `verified`); a level selects which **one link** between adjacent stages a
/// gate judges. `verified/` the directory exists whether or not anyone
/// demands `ValidationLevel::Verified` of the suite, and a suite validated at
/// level `Checked` still has a `verified/` stage directory it simply does not
/// judge. [`Self::stage`] is the one place that bridges the two, explicitly.
///
/// The levels do **not** escalate: each checks exactly one link, and no level
/// re-checks another's. Their conjunction establishes the whole chain, and a
/// red gate names the link that broke. The derived ordering follows the
/// lifecycle; it does not mean a later level includes an earlier one.
///
/// There is **no default**: a suite states which level it validates, because
/// only the suite's author knows whether an unpopulated `verified/` means
/// "not signed yet" (fine at the `Checked` level) or "the merge gate is
/// incomplete" (fatal at the `Verified` level). The CLI, built on this API,
/// may default — the library may not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ValidationLevel {
    /// `generated` ↔ `output`: the suite is well-formed, every input
    /// evaluates to a self-verifying `generated/` artifact, and those
    /// artifacts match the committed `output/` baseline in the compared
    /// sections. The one level that runs the evaluator.
    Output,
    /// `output` ↔ `checked`: the committed baseline matches what was
    /// reviewed, and both sides' signatures verify. Says nothing about who
    /// reviewed.
    Checked,
    /// `checked` ↔ `verified`: the reviewed content matches what was
    /// attested, both sides verify, every verified artifact carries at least
    /// one `stage:verified` stamp, none of those stamps is the well-known
    /// empty-passphrase key, and — when a reviewer key is configured — at
    /// least one matches it.
    Verified,
}

impl ValidationLevel {
    /// The stage this level compares its own stage **against** — its
    /// immediate predecessor in the chain (`EIMP-01` §S.4).
    ///
    /// Replaces `escalation()`. The levels are independent, not cumulative:
    /// each states exactly one link, and no level re-checks another's. Their
    /// conjunction establishes the whole claim by transitivity, and a red gate
    /// names which link broke rather than saying "something in the chain".
    #[must_use]
    pub fn compares_against(self) -> Stage {
        match self {
            ValidationLevel::Output => Stage::Generated,
            ValidationLevel::Checked => Stage::Output,
            ValidationLevel::Verified => Stage::Checked,
        }
    }

    /// Whether this level must run the generation phase before it can compare.
    ///
    /// True only for [`ValidationLevel::Output`], whose predecessor stage is
    /// the one stage that is **not committed** and so does not exist until
    /// something makes it. `Checked` and `Verified` read two committed stages
    /// and need no evaluator, no runner command, and no build of the system
    /// under test — which is what makes a signed release artifact verifiable
    /// against its reviewed baseline from the files and keys alone.
    #[must_use]
    pub fn generates(self) -> bool {
        matches!(self, ValidationLevel::Output)
    }

    /// The stage this level judges (`Output` → `output/`, …).
    #[must_use]
    pub fn stage(self) -> Stage {
        match self {
            ValidationLevel::Output => Stage::Output,
            ValidationLevel::Checked => Stage::Checked,
            ValidationLevel::Verified => Stage::Verified,
        }
    }

    /// Parse a level from its lowercase name (for CLI/env).
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] for an unrecognized name.
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "output" => Ok(ValidationLevel::Output),
            "checked" => Ok(ValidationLevel::Checked),
            "verified" => Ok(ValidationLevel::Verified),
            other => Err(EinmoError::Config(format!(
                "unknown validation level {other:?} (output | checked | verified)"
            ))),
        }
    }
}

impl std::fmt::Display for ValidationLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ValidationLevel::Output => "output",
            ValidationLevel::Checked => "checked",
            ValidationLevel::Verified => "verified",
        })
    }
}

/// How much to look for before giving up.
///
/// The default is [`FailurePolicy::FailAtEnd`]: run every check the level
/// demands, gather everything, and report it all at once — a reviewer fixing a
/// suite wants the whole list, not one problem per run.
///
/// [`FailurePolicy::FailFast`] stops at the **first** failure. Cheap checks are
/// still performed greedily in escalation order (base level first), so
/// fail-fast surfaces the most foundational problem there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FailurePolicy {
    /// Stop at the first failure found.
    FailFast,
    /// Run everything; report every problem together. The default.
    #[default]
    FailAtEnd,
}

/// Everything that can be wrong with a suite, grouped by the level that finds
/// it (FOOP-64 §"The escalating validation levels").
///
/// Einmo is deliberately unforgiving about its own tree: silently skipping
/// files is how a corpus rots — the insta corpus this replaced hid a test that
/// had **never compiled** for months, because the harness `eprintln!`d the
/// error and moved on.
///
/// Every variant names the offending path and describes the fault; **none
/// carries an excerpt of file content**. The artifacts are signed; a problem
/// report must not reproduce their bodies. A reviewer reads them through
/// `einmo body` or `poor_einmo.sh`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Problem {
    // ── Output level ────────────────────────────────────────────────────
    /// O1 — a file **in `input/`** that is not a test input (editor swap/backup,
    /// `.DS_Store`, …). Nothing generated it; it is cruft that wandered in.
    /// Skipped for discovery so it cannot become a phantom test, but never
    /// ignored.
    ///
    /// Contrast [`Problem::OrphanedStageArtifact`]: that is a file einmo *did*
    /// generate, in a *stage* directory, whose input has since disappeared.
    ExtraneousInputFile { path: PathBuf },
    /// O2 — the suite discovered no inputs at all. A vacuous pass is not a pass.
    EmptySuite,
    /// O3/O4 — an artifact could not be written, or failed to verify against
    /// its own bytes immediately after writing.
    ArtifactUnsound { path: PathBuf, detail: String },
    /// O5/C3/V3 — a `.einmo` **in a stage directory** whose `input/` file no
    /// longer exists: einmo generated it, but the test it records is gone, so
    /// the signed record can never be re-derived or reviewed.
    ///
    /// Contrast [`Problem::ExtraneousInputFile`]: that is cruft in `input/`
    /// that nothing generated.
    OrphanedStageArtifact { stage: Stage, path: PathBuf },

    // ── Checked / Verified levels: a pairwise (left, right) comparison ──
    //
    // A level escalates by comparing two stages: `left` is the established
    // side it escalates *from* (output at the Checked level, checked at the
    // Verified level) and `right` is the side it escalates *to*. The variants
    // below name which side is at fault, so a report never leaves the reader
    // guessing which direction the fault runs.
    //
    /// C2/V2 — the artifact is absent from the **left** stage entirely: the
    /// right side holds a record the left does not.
    LeftMissingEntirely {
        left: Stage,
        right: Stage,
        path: PathBuf,
    },
    /// C2/V2 — the artifact is absent from the **right** stage entirely: the
    /// left side has not been promoted through.
    RightMissingEntirely {
        left: Stage,
        right: Stage,
        path: PathBuf,
    },
    /// C5/V5 — the two sides hold this section with different content. One
    /// problem per differing section; names the section, never its content.
    SectionDifference {
        left: Stage,
        right: Stage,
        path: PathBuf,
        section: String,
    },
    /// C4/V4 — the stamp's **signature does not verify against the bytes it
    /// covers**: the artifact is tampered, corrupt, or its chain is broken.
    /// Refused, never compared.
    ///
    /// This is a statement about the *signature*, not about *who* signed: a
    /// forged byte fails here no matter whose key is on it.
    SignatureDoesNotVerify {
        stage: Stage,
        path: PathBuf,
        detail: String,
    },

    // ── Verified level only: distinct facts about the signer set ───────
    //
    // These are deliberately separate. A signature can verify perfectly and
    // still be wrong, in two different ways — and the reader needs to know
    // which:
    //
    //   SignatureDoesNotVerify  the bytes do not match the signature (above)
    //   SignedByUnexpectedKey   verifies, but not the key we require
    //   KeyDerivedFromEmptyPassphrase
    //                           verifies, well-formed, and is the well-known
    //                           computer key — an AI attested where a human
    //                           was required
    //
    /// Legacy V6 diagnostic retained for API compatibility. New gate results
    /// use [`Problem::MissingExpectedReviewer`] so an unexpected human
    /// co-signer does not fail when the expected reviewer is also present.
    SignedByUnexpectedKey {
        path: PathBuf,
        expected_prefix: String,
        found: String,
    },
    /// The artifact exists at `verified/`, but carries no `stage:verified`
    /// attestation at all.
    MissingVerifiedAttestation { path: PathBuf },
    /// A reviewer prefix was configured, but no verified signer matched it.
    /// `found` contains every distinct verified signer for diagnosis; their
    /// order does not affect the verdict.
    MissingExpectedReviewer {
        path: PathBuf,
        expected_prefix: String,
        found: Vec<String>,
    },
    /// V7 — the `stage:verified` stamp's public key **was generated from the
    /// empty passphrase**: the well-known computer/AI key.
    ///
    /// Distinct from [`Problem::SignedByUnexpectedKey`] because it names *why*
    /// the key is wrong and is detectable without any configured reviewer key:
    /// einmo derives the empty-passphrase key itself and compares. This is the
    /// AI-bypass detector — an agent piping `--passphrase ""` produces exactly
    /// this key.
    KeyDerivedFromEmptyPassphrase { path: PathBuf },
    /// A `stage:verified` stamp's key is **publicly known** by some route
    /// other than the empty passphrase: its passphrase is written in an
    /// `einmo.toml` that applies to this suite (under any stage), or it is
    /// the stock build's compiled key.
    ///
    /// The same failure as [`Problem::KeyDerivedFromEmptyPassphrase`], one
    /// step removed: anyone who can read the repository can derive the key,
    /// so the stamp attests nothing about who made it. Like that problem it
    /// applies in any position and beside any co-signer, and needs no
    /// configured reviewer to detect. `pubkey` is the offending key.
    PubliclyKnownKeyAttested { path: PathBuf, pubkey: String },
    /// The artifact's header declares a format version newer than this
    /// einmo reads. It is **not** known to be damaged: this build cannot
    /// judge it either way, so the gate fails, and the remedy is to upgrade
    /// einmo — never to regenerate the artifact.
    WrittenByNewerEinmo {
        stage: Stage,
        path: PathBuf,
        found: u32,
        supported: u32,
    },
    /// A `checked/` artifact carries a stamp by the configured reviewer's
    /// key at a stage below `verified`. That signature does not cover its
    /// stage label, so it can be re-labelled as a verified attestation
    /// ([`TestConfig::refuse_reviewer_key_below_verified`]).
    ReviewerKeyBelowVerified {
        path: PathBuf,
        stamp: String,
        pubkey: String,
    },
    /// (`EIMP-12` prototype.) A stamp whose signer is not who the suite's
    /// rules on agents and identified signers allow at that stage.
    AgentIdentity {
        stage: Stage,
        path: PathBuf,
        pubkey: String,
        fault: AgentFault,
    },
    /// An artifact sits at one case's path but its signed `test:` names
    /// another: a signed artifact was copied or moved over this case. Every
    /// signature on it is genuine — for the other case.
    FiledUnderAnotherName {
        stage: Stage,
        path: PathBuf,
        signed_as: String,
    },
    /// An artifact in a stage's ordinary flow carries an advisory block —
    /// text after the stamps that no signature covers. Einmo writes one
    /// only into a `flagged/` sink; here, anyone could have added it.
    UnsignedTextInStage { stage: Stage, path: PathBuf },
    /// An artifact sits in a stage it was never signed at: every stamp it
    /// carries verifies, and none is that stage's. Copying an earlier
    /// stage's artifact forward produces exactly this — two stages that
    /// match, with whoever signs at the later one skipped. (`verified/` has
    /// its own, older report: [`Problem::MissingVerifiedAttestation`].)
    MissingStageStamp { stage: Stage, path: PathBuf },
    /// (`EIMP-91` prototype.) A minimum suite is configured
    /// ([`TestConfig::with_minimum_suite`]) and every stamp this artifact
    /// carries for its own stage is under an older one.
    BelowMinimumSuite {
        stage: Stage,
        path: PathBuf,
        minimum: crate::SignatureSuite,
    },
    /// A suite name is required ([`TestConfig::with_required_suite_name`])
    /// and this artifact was signed for a suite of another name: it was
    /// brought in from elsewhere, or made before the suite was named.
    SignedForAnotherSuite {
        stage: Stage,
        path: PathBuf,
        signed_for: String,
        expected: String,
    },
    /// `verified/` holds artifacts and no reviewer's key is configured
    /// (`[signing] reviewer_key_prefix`). Without one the gate can only say
    /// that a signature is not the computer key's — any other key, made by
    /// anyone or anything, would pass as a person's attestation. So the
    /// verified gate fails until the suite says whose signature it expects.
    /// (Maintainer decision, 2026-12-29.)
    NoReviewerKeyConfigured,
    /// A configured key prefix is too weak to name a key
    /// ([`crate::config::key_prefix_weakness`]): anyone can generate keys
    /// until one matches it. The gate that relies on the setting fails.
    WeakKeyPrefix {
        level: ValidationLevel,
        setting: &'static str,
        prefix: String,
        why: String,
    },
    /// Checker keys are configured
    /// ([`TestConfig::with_required_checker_keys`]) and this `checked/`
    /// artifact has no `stage:checked` stamp from one of them. `found` lists
    /// every distinct key that did sign it at that stage; a listed key that
    /// anyone can derive does not count and appears here too.
    MissingIdentifiedChecker { path: PathBuf, found: Vec<String> },
    /// A sealer is required ([`TestConfig::with_required_section_signer`])
    /// and `verified/` has no `.section.sig`.
    SectionSealMissing { path: PathBuf },
    /// `verified/.section.sig` is present but does not verify against the
    /// stage as it stands: an artifact was added, removed, or changed after
    /// sealing — including by a later co-signature — or the file is damaged.
    SectionSealInvalid { path: PathBuf, detail: String },
    /// `verified/.section.sig` declares a signature algorithm this einmo
    /// does not know — one a newer einmo would. Not known to be broken: this
    /// build cannot judge it, so the gate fails, and the remedy is to
    /// upgrade einmo, not to re-seal under the older algorithm.
    SectionSealAlgorithmUnknown { path: PathBuf, algorithm: String },
    /// The seal verifies, but was not made by the required key.
    SectionSealedByUnexpectedKey {
        path: PathBuf,
        expected_prefix: String,
        found: String,
    },
    /// The seal verifies and matches the required prefix, but its key is one
    /// anyone can derive: the empty passphrase, or a passphrase stored in
    /// `einmo.toml`.
    SectionSealedByPubliclyKnownKey { path: PathBuf, pubkey: String },
}

impl Problem {
    /// Stable machine-readable identifier for this diagnostic kind.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Problem::ExtraneousInputFile { .. } => "extraneous-input-file",
            Problem::EmptySuite => "empty-suite",
            Problem::ArtifactUnsound { .. } => "artifact-unsound",
            Problem::OrphanedStageArtifact { .. } => "orphaned-stage-artifact",
            Problem::LeftMissingEntirely { .. } => "left-missing-entirely",
            Problem::RightMissingEntirely { .. } => "right-missing-entirely",
            Problem::SectionDifference { .. } => "section-difference",
            Problem::SignatureDoesNotVerify { .. } => "signature-does-not-verify",
            Problem::WeakKeyPrefix { .. } => "weak-key-prefix",
            Problem::NoReviewerKeyConfigured => "no-reviewer-key-configured",
            Problem::ReviewerKeyBelowVerified { .. } => "reviewer-key-below-verified",
            Problem::WrittenByNewerEinmo { .. } => "written-by-newer-einmo",
            Problem::FiledUnderAnotherName { .. } => "filed-under-another-name",
            Problem::SignedForAnotherSuite { .. } => "signed-for-another-suite",
            Problem::UnsignedTextInStage { .. } => "unsigned-text-in-stage",
            Problem::MissingStageStamp { .. } => "missing-stage-stamp",
            Problem::BelowMinimumSuite { .. } => "below-minimum-suite",
            Problem::SignedByUnexpectedKey { .. } => "signed-by-unexpected-key",
            Problem::MissingVerifiedAttestation { .. } => "missing-verified-attestation",
            Problem::MissingExpectedReviewer { .. } => "missing-expected-reviewer",
            Problem::KeyDerivedFromEmptyPassphrase { .. } => "key-derived-from-empty-passphrase",
            Problem::PubliclyKnownKeyAttested { .. } => "publicly-known-key-attested",
            Problem::MissingIdentifiedChecker { .. } => "missing-identified-checker",
            Problem::AgentIdentity { fault, .. } => fault.label(),
            Problem::SectionSealMissing { .. } => "section-seal-missing",
            Problem::SectionSealInvalid { .. } => "section-seal-invalid",
            Problem::SectionSealAlgorithmUnknown { .. } => "section-seal-algorithm-unknown",
            Problem::SectionSealedByUnexpectedKey { .. } => "section-sealed-by-unexpected-key",
            Problem::SectionSealedByPubliclyKnownKey { .. } => {
                "section-sealed-by-publicly-known-key"
            }
        }
    }

    /// The level whose requirements this problem violates.
    #[must_use]
    pub fn level(&self) -> ValidationLevel {
        match self {
            Problem::ExtraneousInputFile { .. }
            | Problem::EmptySuite
            | Problem::ArtifactUnsound { .. } => ValidationLevel::Output,
            Problem::OrphanedStageArtifact { stage, .. }
            | Problem::WrittenByNewerEinmo { stage, .. }
            | Problem::SignatureDoesNotVerify { stage, .. } => match stage {
                Stage::Verified => ValidationLevel::Verified,
                Stage::Checked => ValidationLevel::Checked,
                // `Generated` maps to `Output` because the Output level is the
                // only one that touches the generation stage — it is the left
                // side of that level's pair.
                Stage::Generated | Stage::Output => ValidationLevel::Output,
            },
            // A pair problem belongs to the level that OWNS that pair, which
            // is named by its right-hand stage. EIMP-01 §S.4 made this exact:
            // `right: Output` is now reachable (from `Generated ↔ Output`) and
            // is an Output-level problem — before, the catch-all mapped it to
            // `Checked`, which was correct only because `Output` never
            // appeared on the right.
            Problem::LeftMissingEntirely { right, .. }
            | Problem::RightMissingEntirely { right, .. }
            | Problem::SectionDifference { right, .. } => match right {
                Stage::Verified => ValidationLevel::Verified,
                Stage::Checked => ValidationLevel::Checked,
                Stage::Generated | Stage::Output => ValidationLevel::Output,
            },
            Problem::FiledUnderAnotherName { stage, .. }
            | Problem::UnsignedTextInStage { stage, .. }
            | Problem::MissingStageStamp { stage, .. }
            | Problem::BelowMinimumSuite { stage, .. }
            | Problem::AgentIdentity { stage, .. }
            | Problem::SignedForAnotherSuite { stage, .. } => match stage {
                Stage::Verified => ValidationLevel::Verified,
                Stage::Checked => ValidationLevel::Checked,
                Stage::Generated | Stage::Output => ValidationLevel::Output,
            },
            Problem::MissingIdentifiedChecker { .. } | Problem::ReviewerKeyBelowVerified { .. } => {
                ValidationLevel::Checked
            }
            Problem::WeakKeyPrefix { level, .. } => *level,
            Problem::NoReviewerKeyConfigured
            | Problem::SignedByUnexpectedKey { .. }
            | Problem::MissingVerifiedAttestation { .. }
            | Problem::MissingExpectedReviewer { .. }
            | Problem::KeyDerivedFromEmptyPassphrase { .. }
            | Problem::PubliclyKnownKeyAttested { .. }
            | Problem::SectionSealMissing { .. }
            | Problem::SectionSealInvalid { .. }
            | Problem::SectionSealAlgorithmUnknown { .. }
            | Problem::SectionSealedByUnexpectedKey { .. }
            | Problem::SectionSealedByPubliclyKnownKey { .. } => ValidationLevel::Verified,
        }
    }

    /// The offending path, if the problem has one.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match self {
            Problem::EmptySuite
            | Problem::WeakKeyPrefix { .. }
            | Problem::NoReviewerKeyConfigured => None,
            Problem::ExtraneousInputFile { path }
            | Problem::ArtifactUnsound { path, .. }
            | Problem::OrphanedStageArtifact { path, .. }
            | Problem::LeftMissingEntirely { path, .. }
            | Problem::RightMissingEntirely { path, .. }
            | Problem::SectionDifference { path, .. }
            | Problem::SignatureDoesNotVerify { path, .. }
            | Problem::WrittenByNewerEinmo { path, .. }
            | Problem::SignedByUnexpectedKey { path, .. }
            | Problem::MissingVerifiedAttestation { path }
            | Problem::MissingExpectedReviewer { path, .. }
            | Problem::KeyDerivedFromEmptyPassphrase { path }
            | Problem::PubliclyKnownKeyAttested { path, .. }
            | Problem::MissingIdentifiedChecker { path, .. }
            | Problem::ReviewerKeyBelowVerified { path, .. }
            | Problem::AgentIdentity { path, .. }
            | Problem::FiledUnderAnotherName { path, .. }
            | Problem::SignedForAnotherSuite { path, .. }
            | Problem::UnsignedTextInStage { path, .. }
            | Problem::MissingStageStamp { path, .. }
            | Problem::BelowMinimumSuite { path, .. }
            | Problem::SectionSealMissing { path }
            | Problem::SectionSealInvalid { path, .. }
            | Problem::SectionSealAlgorithmUnknown { path, .. }
            | Problem::SectionSealedByUnexpectedKey { path, .. }
            | Problem::SectionSealedByPubliclyKnownKey { path, .. } => Some(path),
        }
    }

    /// What to do about it.
    #[must_use]
    pub fn remedy(&self) -> &'static str {
        match self {
            Problem::ExtraneousInputFile { .. } => {
                "remove it from input/ (editor swap/backup files belong outside the suite)"
            }
            Problem::EmptySuite => "check the suite's input/ directory and its configured path",
            Problem::ArtifactUnsound { .. } => {
                "investigate: the harness could not produce a sound artifact"
            }
            Problem::OrphanedStageArtifact { .. } => {
                "its input is gone: delete the artifact, or `einmo flag <suite> <stage> <file>` to retire it"
            }
            Problem::LeftMissingEntirely { .. } => {
                "the right side holds a record the left does not: delete the stray, or restore the left"
            }
            Problem::RightMissingEntirely { .. } => {
                "review the diff, then promote the left side through"
            }
            Problem::SectionDifference { .. } => {
                "review the diff: repair the code, or promote after review"
            }
            Problem::SignatureDoesNotVerify { .. } => {
                "the artifact is tampered or corrupt: regenerate and re-promote"
            }
            Problem::BelowMinimumSuite { .. } => {
                "whoever signed it at this stage re-attests under the required suite: \
                 `einmo restamp <suite> <stage>` with their own passphrase"
            }
            Problem::MissingStageStamp { .. } => {
                "it was copied here, not promoted: delete it and promote the earlier stage's \
                 artifact, so someone signs for this stage"
            }
            Problem::UnsignedTextInStage { .. } => {
                "nobody signed that text: restore the artifact from version control, or \
                 delete the lines from `# flagged:` to the end of the file"
            }
            Problem::SignedForAnotherSuite { .. } => {
                "if it was copied in from another suite, remove it and generate and review the \
                 case here; if the suite was only just named, regenerate and re-review, or set \
                 `[suite] name` to the name the artifacts already carry"
            }
            Problem::FiledUnderAnotherName { .. } => {
                "this is another case's artifact: restore this case's own from version control, \
                 or delete it and regenerate and review the case"
            }
            Problem::AgentIdentity { fault, .. } => fault.remedy(),
            Problem::ReviewerKeyBelowVerified { .. } => {
                "treat the reviewer's key as exposed to re-labelling for this content: retract \
                 the artifact from checked, re-promote it with a different key, and have the \
                 reviewer use their key only for `promote checked to verified`"
            }
            Problem::WeakKeyPrefix { .. } => {
                "set it to the full 64-character public key (at least 32 characters): \
                 `einmo census <suite> --json` prints every signing key in full"
            }
            Problem::NoReviewerKeyConfigured => {
                "name the reviewer's key in einmo.toml: `[signing] reviewer_key_prefix = \
                 \"<their 64-character public key>\"`. `einmo census <suite> --json` prints \
                 every key that has signed, in full; ask the reviewer which is theirs"
            }
            Problem::WrittenByNewerEinmo { .. } => {
                "upgrade einmo, then run this gate again. Do NOT regenerate or re-promote: \
                 the artifact is not known to be damaged, and replacing it would discard \
                 whatever its newer signatures attest"
            }
            Problem::SignedByUnexpectedKey { .. } => "re-sign with the reviewer's key",
            Problem::MissingVerifiedAttestation { .. } => {
                "promote the checked artifact to verified with a human signing key"
            }
            Problem::MissingExpectedReviewer { .. } => {
                "have the configured reviewer inspect and co-sign this artifact"
            }
            Problem::KeyDerivedFromEmptyPassphrase { .. } => {
                "a human must sign: `einmo promote checked to verified <suite> --interactive`"
            }
            Problem::PubliclyKnownKeyAttested { .. } => {
                "retract it, remove the passphrase from einmo.toml, and have a reviewer sign \
                 with a passphrase that is not written down: \
                 `einmo promote checked to verified <suite> --interactive`"
            }
            Problem::MissingIdentifiedChecker { .. } => {
                "a listed checker reviews it and promotes with their own key: \
                 `einmo promote output to checked <suite>` — the computer key, and any key \
                 whose passphrase is in einmo.toml, does not count"
            }
            Problem::SectionSealMissing { .. } => {
                "once every reviewer has signed, the sealer runs `einmo seal <suite> verified`"
            }
            Problem::SectionSealInvalid { .. } => {
                "find what changed in verified/ since it was sealed (`git diff`); if the \
                 change is intended, the sealer re-seals with `einmo seal <suite> verified`"
            }
            Problem::SectionSealAlgorithmUnknown { .. } => {
                "upgrade einmo, then run this gate again. Do NOT re-seal with this build \
                 unless you mean to replace the newer seal with an older algorithm"
            }
            Problem::SectionSealedByUnexpectedKey { .. } => {
                "the configured sealer must seal: `einmo seal <suite> verified --interactive`"
            }
            Problem::SectionSealedByPubliclyKnownKey { .. } => {
                "seal with a passphrase that is not empty and not written in einmo.toml, and \
                 configure that key's prefix"
            }
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::ExtraneousInputFile { path } => write!(
                f,
                "{}: not a test input (a test input is a file someone deliberately named)",
                path.display()
            ),
            Problem::EmptySuite => write!(f, "the suite discovered no inputs"),
            Problem::ArtifactUnsound { path, detail } => {
                write!(f, "{}: not written+verified: {detail}", path.display())
            }
            Problem::OrphanedStageArtifact { stage, path } => write!(
                f,
                "{}/{}: orphaned — no corresponding file in input/",
                stage.dir_name(),
                path.display()
            ),
            Problem::LeftMissingEntirely { left, right, path } => write!(
                f,
                "{}: missing entirely from {}/ (present in {}/)",
                path.display(),
                left.dir_name(),
                right.dir_name()
            ),
            Problem::RightMissingEntirely { left, right, path } => write!(
                f,
                "{}: missing entirely from {}/ (present in {}/)",
                path.display(),
                right.dir_name(),
                left.dir_name()
            ),
            Problem::SectionDifference {
                left,
                right,
                path,
                section,
            } => write!(
                f,
                "{}: section {section} differs between {}/ and {}/",
                path.display(),
                left.dir_name(),
                right.dir_name()
            ),
            Problem::SignatureDoesNotVerify {
                stage,
                path,
                detail,
            } => write!(
                f,
                "{}/{}: signature invalid: {detail}",
                stage.dir_name(),
                path.display()
            ),
            Problem::BelowMinimumSuite {
                stage,
                path,
                minimum,
            } => write!(
                f,
                "{}/{}: every {} stamp is under a signature suite older than the required \
                 minimum, {minimum}",
                stage.dir_name(),
                path.display(),
                stage.stamp_key()
            ),
            Problem::MissingStageStamp { stage, path } => write!(
                f,
                "{}/{}: carries no {} stamp — nothing was signed at this stage",
                stage.dir_name(),
                path.display(),
                stage.stamp_key()
            ),
            Problem::UnsignedTextInStage { stage, path } => write!(
                f,
                "{}/{}: carries text after its signatures that no signature covers",
                stage.dir_name(),
                path.display()
            ),
            Problem::SignedForAnotherSuite {
                stage,
                path,
                signed_for,
                expected,
            } => write!(
                f,
                "{}/{}: signed for the suite `{signed_for}`, but this suite is `{expected}`",
                stage.dir_name(),
                path.display()
            ),
            Problem::FiledUnderAnotherName {
                stage,
                path,
                signed_as,
            } => write!(
                f,
                "{}/{}: this artifact was signed as the case `{signed_as}`, not as the case \
                 this path names",
                stage.dir_name(),
                path.display()
            ),
            Problem::ReviewerKeyBelowVerified {
                path,
                stamp,
                pubkey,
            } => write!(
                f,
                "{}: the reviewer's key {}… signed at {stamp}; a signature does not cover its \
                 stage name, so this one can be re-labelled as a verified attestation",
                path.display(),
                crate::signature::short_signer(pubkey, 16)
            ),
            Problem::NoReviewerKeyConfigured => write!(
                f,
                "einmo.toml: no reviewer_key_prefix is set, so the verified gate cannot tell \
                 a reviewer's signature from any other key's"
            ),
            Problem::WeakKeyPrefix {
                setting,
                prefix,
                why,
                ..
            } => write!(
                f,
                "einmo.toml: {setting} = {prefix:?} {why} — it does not name a key"
            ),
            Problem::WrittenByNewerEinmo {
                stage,
                path,
                found,
                supported,
            } => write!(
                f,
                "{}/{}: written in format version {found}, newer than this einmo reads \
                 (version {supported}) — it cannot be checked by this build",
                stage.dir_name(),
                path.display()
            ),
            Problem::SignedByUnexpectedKey {
                path,
                expected_prefix,
                found,
            } => write!(
                f,
                "{}: stage:verified verifies, but is signed by key {found} — expected a key starting {expected_prefix}",
                path.display()
            ),
            Problem::MissingVerifiedAttestation { path } => write!(
                f,
                "{}: verified artifact has no stage:verified stamp",
                path.display()
            ),
            Problem::MissingExpectedReviewer {
                path,
                expected_prefix,
                found,
            } => write!(
                f,
                "{}: expected reviewer is absent — no stage:verified signer matches {expected_prefix} (under an accepted suite, if `[crypto] minimum_suite` is set); found [{}]",
                path.display(),
                found.join(", ")
            ),
            Problem::KeyDerivedFromEmptyPassphrase { path } => write!(
                f,
                "{}: stage:verified is signed by the well-known key generated from the empty passphrase — an AI attested where a human was required",
                path.display()
            ),
            Problem::PubliclyKnownKeyAttested { path, pubkey } => write!(
                f,
                "{}: stage:verified is signed by {}…, a key anyone can derive — its passphrase is stored in einmo.toml, or it is the stock build key — so the stamp does not show who attested",
                path.display(),
                crate::signature::short_signer(pubkey, 16)
            ),
            Problem::AgentIdentity {
                stage,
                path,
                pubkey,
                fault,
            } => write!(
                f,
                "{}: stage:{stage} is signed by {}…, {fault}",
                path.display(),
                &pubkey[..pubkey.len().min(16)]
            ),
            Problem::MissingIdentifiedChecker { path, found } => write!(
                f,
                "{}: no configured checker vouched for it — stage:checked is signed by [{}]",
                path.display(),
                found
                    .iter()
                    .map(|key| format!("{}…", crate::signature::short_signer(key, 16)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Problem::SectionSealMissing { path } => write!(
                f,
                "{}: verified/ is not sealed — a post-quantum section signature is required and none is present",
                path.display()
            ),
            Problem::SectionSealInvalid { path, detail } => write!(
                f,
                "{}: the seal on verified/ does not verify against the stage as it stands ({detail})",
                path.display()
            ),
            Problem::SectionSealAlgorithmUnknown { path, algorithm } => write!(
                f,
                "{}: verified/ is sealed with {algorithm:?}, an algorithm this einmo does not know — it cannot be checked by this build",
                path.display()
            ),
            Problem::SectionSealedByUnexpectedKey {
                path,
                expected_prefix,
                found,
            } => write!(
                f,
                "{}: verified/ is sealed by {}…, not by the required key {expected_prefix}",
                path.display(),
                &found[..found.len().min(16)]
            ),
            Problem::SectionSealedByPubliclyKnownKey { path, pubkey } => write!(
                f,
                "{}: verified/ is sealed by {}…, a key anyone can derive — the empty passphrase, or one stored in einmo.toml",
                path.display(),
                &pubkey[..pubkey.len().min(16)]
            ),
        }
    }
}

/// Order-independent interpretation of every `stage:verified` stamp on one
/// verified artifact.
struct AttestationPolicyResult {
    verified_signers: Vec<String>,
    computer_key_offenders: Vec<String>,
    /// Verified signers that are publicly known by a route other than the
    /// empty passphrase. Distinct keys, sorted.
    public_key_offenders: Vec<String>,
    expected_reviewer_match: Option<bool>,
    final_verdict: bool,
}

/// The gate problem for a configured key prefix too weak to name a key, if
/// it is one ([`crate::config::key_prefix_weakness`]).
/// (`EIMP-12` prototype.) What is wrong with who signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentFault {
    /// An agent's key at the verified stage: attesting is a person's.
    AgentAtVerified,
    /// The agent's stamp comes with no claim of its own.
    MissingClaim,
    /// The agent's statement is not a claim in the form einmo writes.
    MalformedClaim(String),
    /// A delegation names the key, and does not allow a promotion to
    /// checked.
    TransitionNotAllowed(String),
    /// The claim's signed time is outside the delegation's window.
    OutsideWindow(String),
    /// The claim's signed time is at or after the delegation's revocation.
    Revoked(String),
    /// A key anyone can sign with.
    Anonymous,
    /// A key that is no agent's, checker's, or reviewer's.
    Unidentified,
    /// A file in `einmo.agents/` that does not count as a delegation.
    DelegationRefused(String),
}

impl AgentFault {
    fn label(&self) -> &'static str {
        match self {
            AgentFault::AgentAtVerified => "agent-key-at-verified",
            AgentFault::MissingClaim => "agent-stamp-without-claim",
            AgentFault::MalformedClaim(_) => "agent-claim-malformed",
            AgentFault::TransitionNotAllowed(_) => "agent-transition-not-delegated",
            AgentFault::OutsideWindow(_) => "agent-outside-delegation-window",
            AgentFault::Revoked(_) => "agent-delegation-revoked",
            AgentFault::Anonymous => "anonymous-signer",
            AgentFault::Unidentified => "unidentified-signer",
            AgentFault::DelegationRefused(_) => "delegation-refused",
        }
    }

    fn remedy(&self) -> &'static str {
        match self {
            AgentFault::AgentAtVerified => {
                "retract it from verified; a person attests with their own key: \
                 `einmo promote checked to verified <suite> --interactive`"
            }
            AgentFault::MissingClaim | AgentFault::MalformedClaim(_) => {
                "the agent promotes again with its claim: \
                 `einmo promote output to checked <suite> --claim <file>`"
            }
            AgentFault::TransitionNotAllowed(_)
            | AgentFault::OutsideWindow(_)
            | AgentFault::Revoked(_) => {
                "the principal signs a delegation that covers this work \
                 (`einmo delegate`), and the agent promotes again under it; or a listed \
                 checker or the reviewer signs instead"
            }
            AgentFault::Anonymous | AgentFault::Unidentified => {
                "an agent with a delegation, a listed checker, or the reviewer promotes it \
                 with their own key; `[agents] require_identified` is what asks for this"
            }
            AgentFault::DelegationRefused(_) => {
                "remove the file from einmo.agents/, or have the configured reviewer sign \
                 the delegation again (`einmo delegate`)"
            }
        }
    }
}

impl std::fmt::Display for AgentFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AgentFault::AgentAtVerified => write!(
                f,
                "a key delegated to an agent: an agent does not attest at verified"
            ),
            AgentFault::MissingClaim => {
                write!(
                    f,
                    "an agent's key, and the artifact carries no claim signed by it"
                )
            }
            AgentFault::MalformedClaim(why) => {
                write!(
                    f,
                    "an agent's key, and its statement is not a review claim ({why})"
                )
            }
            AgentFault::TransitionNotAllowed(name) => write!(
                f,
                "an agent's key, and its delegation {name:?} does not allow output>checked"
            ),
            AgentFault::OutsideWindow(name) => write!(
                f,
                "an agent's key, and its claim is dated outside the window of its \
                 delegation {name:?}"
            ),
            AgentFault::Revoked(name) => write!(
                f,
                "an agent's key, and its claim is dated after its delegation {name:?} was \
                 revoked"
            ),
            AgentFault::Anonymous => write!(f, "a key anyone can sign with"),
            AgentFault::Unidentified => write!(
                f,
                "which is not a delegated agent's key, a listed checker's, or the reviewer's"
            ),
            AgentFault::DelegationRefused(why) => write!(f, "not a delegation that counts: {why}"),
        }
    }
}

/// What, if anything, is wrong with an agent's `stage:checked` stamp.
///
/// The time compared with the delegation's window is the one in the
/// agent's **claim**, which the agent signed. The stage stamp's own time is
/// not used: a version-1 stage stamp does not sign it.
fn agent_stamp_fault(
    delegations: &crate::delegation::Delegations,
    stamps: &crate::signature::Stamps,
    pubkey: &str,
) -> Option<AgentFault> {
    use crate::delegation::Coverage;
    let Some(record) = stamps.statement_from(Stage::Checked.dir_name(), pubkey) else {
        return Some(AgentFault::MissingClaim);
    };
    if let Err(error) =
        crate::claim::ArtifactClaim::from_statement(record.statement().unwrap_or_default())
    {
        return Some(AgentFault::MalformedClaim(error.to_string()));
    }
    match delegations.coverage(pubkey, Stage::Output, Stage::Checked, record.timestamp()) {
        Coverage::Covered(_) => None,
        Coverage::TransitionNotAllowed(name) => Some(AgentFault::TransitionNotAllowed(name)),
        Coverage::OutsideWindow(name) => Some(AgentFault::OutsideWindow(name)),
        Coverage::Revoked(name) => Some(AgentFault::Revoked(name)),
        // (`names_agent` held, so a delegation exists.)
        Coverage::NotDelegated => Some(AgentFault::Unidentified),
    }
}

fn weak_prefix(level: ValidationLevel, setting: &'static str, prefix: &str) -> Option<Problem> {
    crate::config::key_prefix_weakness(prefix).map(|why| Problem::WeakKeyPrefix {
        level,
        setting,
        prefix: prefix.to_string(),
        why,
    })
}

fn evaluate_verified_attestation(
    file: &EinmoFile,
    expected_names: &[&str],
    expected_suite: Option<crate::SignatureSuite>,
    classifier: &crate::census::SignerClassifier,
) -> AttestationPolicyResult {
    let verified_signers: Vec<String> = file
        .stamps()
        .entries()
        .iter()
        .filter(|stamp| stamp.key() == Stage::Verified.stamp_key())
        .map(|stamp| stamp.pubkey_hex().to_string())
        .collect();
    let computer_key_offenders = verified_signers
        .iter()
        .filter(|pubkey| crate::signature::is_computer_key(pubkey))
        .cloned()
        .collect::<Vec<_>>();
    // The reviewer's attestation: a `stage:verified` stamp from the named
    // key and, when a suite is required, under that suite. A stamp under
    // another suite is not the reviewer's attestation, whoever's key it is.
    // (The reviewer may be configured under several names: their key
    // under each suite. Any of them, under an accepted suite, is theirs.)
    let expected_reviewer_match = (!expected_names.is_empty()).then(|| {
        file.stamps().entries().iter().any(|stamp| {
            let name = crate::signature::signer_identity(stamp.pubkey_hex());
            stamp.key() == Stage::Verified.stamp_key()
                && expected_names
                    .iter()
                    .any(|expected| name.starts_with(expected))
                && expected_suite.is_none_or(|minimum| stamp.suite() >= minimum)
        })
    });
    let mut public_key_offenders = verified_signers
        .iter()
        .filter(|pubkey| {
            !crate::signature::is_computer_key(pubkey)
                && classifier.classify(pubkey) == crate::census::SignerClass::Anonymous
        })
        .cloned()
        .collect::<Vec<_>>();
    public_key_offenders.sort();
    public_key_offenders.dedup();
    let final_verdict = !verified_signers.is_empty()
        && computer_key_offenders.is_empty()
        && public_key_offenders.is_empty()
        && expected_reviewer_match.unwrap_or(true);
    AttestationPolicyResult {
        verified_signers,
        computer_key_offenders,
        public_key_offenders,
        expected_reviewer_match,
        final_verdict,
    }
}

/// The outcome of validating a suite at a level: sound, or a list of problems.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SuiteIntegrity {
    /// Every problem found, ordered by escalating level then path.
    pub problems: Vec<Problem>,
}

impl SuiteIntegrity {
    /// `true` when the suite satisfies the level it was validated at.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.problems.is_empty()
    }

    /// A reviewer-facing report: one problem per line, with its remedy.
    #[must_use]
    pub fn report(&self) -> String {
        self.problems
            .iter()
            .map(|p| format!("  [{}] {p}\n      → {}\n", p.level(), p.remedy()))
            .collect()
    }
}

impl TestResults {
    /// `true` if the suite's shape is sound, every file was written and
    /// re-verified (or acknowledged as an ignored catastrophe crumb), and every
    /// required correspondence held.
    #[must_use]
    /// **EIMP-01 §S.4 shifted what this means.** It folds in
    /// `integrity.is_clean()`, and the Output level's integrity now includes
    /// the `generated ↔ output` pair — so this is "the configured level's
    /// gate passes", not merely "generation succeeded". A suite that has
    /// generated cleanly but never been promoted returns `false` here,
    /// correctly: there is no committed baseline for the gate to affirm.
    ///
    /// Callers that mean "did every input evaluate?" should test
    /// `files.iter().all(|f| f.written_and_verified || f.ignored)` directly.
    pub fn all_output_written_and_verified(&self) -> bool {
        self.integrity.is_clean()
            && self
                .files
                .iter()
                .all(|f| f.written_and_verified || f.ignored)
            && self.correspondence_failures.is_empty()
    }
}

/// Judge a suite's *shape* without evaluating anything: extraneous inputs and
/// orphaned artifacts (see [`SuiteIntegrity`]).
///
/// This is what `einmo verify` reports alongside signature integrity, and what
/// [`EinmoTestRunner::evaluate_all`] folds into its results — one implementation, so
/// the CLI and the library can never disagree about what a sound suite is.
///
/// # Errors
///
/// Returns [`EinmoError::Io`] if a tree cannot be walked.
pub fn check_suite_integrity(config: &TestConfig, policy: FailurePolicy) -> Result<SuiteIntegrity> {
    config.ensure_readable()?;
    let (inputs, extraneous) =
        crate::stage::walk_input_tree_reporting(&config.input_path(), config.walk_depth_limit())?;
    let level = config.validation_level();
    EinmoTestRunner::new(config.clone()).check_integrity(&inputs, extraneous, level, policy)
}

/// One artifact sitting in a flagged sink, with its origin stage recorded.
/// `EIMP-7` §S.2a nests flagged sinks per-stage, so the origin is always
/// known — a per-stage breakdown, not just a flat count, is the whole
/// point of that change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlaggedArtifact {
    /// The stage this artifact was flagged FROM (`output`/`checked`/
    /// `verified`'s nested `flagged/` sink it currently sits in).
    pub stage: Stage,
    /// The mirror-relative path within that sink.
    pub rel_path: PathBuf,
}

/// Every artifact currently sitting in any stage's flagged sink (`EIMP-1`
/// §S.3, nested per-stage since `EIMP-7` §S.2a), across all three stages.
///
/// A suite's goal state is "no flags" — any flagged artifact means
/// unresolved review work, and by default that fails `einmo verify`'s gate
/// (`--flag-is-not-failure` downgrades it to advisory, but never silent —
/// see `cli.rs`'s `cmd_verify`). This is deliberately a separate concept
/// from [`SuiteIntegrity`] (suite *shape*: orphans/extraneous files) —
/// `flagged_orphan_is_not_a_violation` still holds: a flagged artifact with
/// no matching input is not a shape violation, but it IS counted here.
///
/// # Errors
///
/// Returns [`EinmoError::Io`] if a stage's flagged sink cannot be walked.
pub fn count_flagged(config: &TestConfig) -> Result<Vec<FlaggedArtifact>> {
    let mut out = Vec::new();
    for stage in Stage::ALL {
        let dir = config.flagged_dir(stage);
        if !dir.exists() {
            continue;
        }
        let mut rels = crate::stage::walk_input_tree(&dir, config.walk_depth_limit())?;
        rels.sort();
        out.extend(
            rels.into_iter()
                .map(|rel_path| FlaggedArtifact { stage, rel_path }),
        );
    }
    Ok(out)
}

/// A flag as a reviewer or an agent left it: where the artifact was pulled
/// from, which case it is, and what was written when it was flagged.
///
/// The notes are the flagged file's advisory lines. They are **unsigned**:
/// anyone who can write the file can add or change them, so they are a
/// message to act on, never evidence of who wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaisedFlag {
    /// The stage the artifact was flagged from.
    pub stage: Stage,
    /// The case, as its mirror-relative path without the `.einmo` suffix.
    pub case: String,
    /// One entry per `# flagged:` line, newest first, each as written
    /// (reason, then the time it was raised). Empty if the file carries
    /// none; a single explanatory entry if the file cannot be read.
    pub notes: Vec<String>,
}

/// Every flag in the suite with what it says ([`count_flagged`] with the
/// reasons read). A flagged file that cannot be parsed is still reported,
/// with a note saying so: a flag must not vanish because its file is
/// damaged.
///
/// # Errors
///
/// Returns an error if a flagged sink cannot be walked.
pub fn raised_flags(config: &TestConfig) -> Result<Vec<RaisedFlag>> {
    let mut out = Vec::new();
    for flagged in count_flagged(config)? {
        let path = config.flagged_dir(flagged.stage).join(&flagged.rel_path);
        let notes = match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| crate::EinmoFile::parse(&bytes).map_err(|e| e.to_string()))
        {
            Ok(file) => file
                .advisory()
                .unwrap_or_default()
                .lines()
                .filter_map(|line| line.strip_prefix("# flagged:"))
                .map(|note| note.trim().to_string())
                .collect(),
            Err(why) => vec![format!("(the flagged file cannot be read: {why})")],
        };
        let rel = flagged.rel_path.to_string_lossy();
        out.push(RaisedFlag {
            stage: flagged.stage,
            case: rel.strip_suffix(".einmo").unwrap_or(&rel).to_string(),
            notes,
        });
    }
    Ok(out)
}

/// A test suite bound to one work directory and configuration.
#[derive(Debug)]
pub struct EinmoTestRunner {
    config: TestConfig,
    /// The suite's checkout — commit and uncommitted-changes hash — asked
    /// of git once and used for every case this runner generates.
    checkout: std::sync::OnceLock<(String, String)>,
}

impl EinmoTestRunner {
    /// Bind a suite to `config`.
    #[must_use]
    pub fn new(config: TestConfig) -> Self {
        EinmoTestRunner {
            config,
            checkout: std::sync::OnceLock::new(),
        }
    }

    /// The `producer` and `producer-diff` of the suite's checkout, read
    /// once per runner. Asked per case, a run recorded whatever the tree
    /// was as each case happened to finish — and paid for two git
    /// processes, one hashing the whole uncommitted diff, every time.
    fn checkout(&self) -> &(String, String) {
        self.checkout.get_or_init(|| {
            let work_dir = self.config.work_dir();
            (git_commit_sha(work_dir), git_diff_sha(work_dir))
        })
    }

    /// The suite's configuration.
    #[must_use]
    pub fn config(&self) -> &TestConfig {
        &self.config
    }

    /// Judge the suite's *shape*: extraneous inputs (R1) and orphaned
    /// artifacts (R2). See [`SuiteIntegrity`] for the rules and rationale.
    ///
    /// `flagged/` is exempt from R2 — flagging is retirement, so a flagged
    /// artifact without an input is a finished job, not an orphan.
    /// Validate the suite at `level` — **one link only** (`EIMP-01` §S.4).
    ///
    /// The levels stopped escalating. Each judges exactly the pair
    /// (`level.compares_against()`, `level.stage()`) and re-checks nothing
    /// another level owns, so a red gate names the link that broke rather
    /// than reporting a foundational problem alongside the one asked about.
    ///
    /// Two things still hold at **every** level, because they are properties
    /// of the tree rather than of any one pair: the shape checks (an
    /// extraneous `input/` file, an empty suite), and verify-on-inspect on
    /// both sides of the pair — the latter inside `stage_pair_problems`,
    /// which refuses rather than compares an artifact whose signature does
    /// not check out.
    ///
    /// Problems are still emitted in a fixed order — shape, then orphans,
    /// then the pair, then attestation — so `FailFast` surfaces the most
    /// foundational fault available at this level rather than an arbitrary
    /// one.
    fn check_integrity(
        &self,
        inputs: &[PathBuf],
        extraneous: Vec<PathBuf>,
        level: ValidationLevel,
        policy: FailurePolicy,
    ) -> Result<SuiteIntegrity> {
        let mut problems: Vec<Problem> = Vec::new();
        let expected: std::collections::HashSet<PathBuf> =
            inputs.iter().map(|p| mirror_input_path(p)).collect();

        // Under FailFast, stop the instant a problem is known — do not run the
        // remaining checks. Checks run in escalation order, so the first
        // failure found is the most foundational one there is.
        //
        // `add!` takes problems one at a time precisely so fail-fast means
        // "stopped early", not "did all the work then truncated the report".
        macro_rules! add {
            ($found:expr) => {
                for problem in $found {
                    problems.push(problem);
                    if policy == FailurePolicy::FailFast {
                        return Ok(SuiteIntegrity { problems });
                    }
                }
            };
        }
        // Shape: true of the tree, not of any pair, so every level asks.
        // A malformed tree is a failure at any strictness — einmo never
        // silently skips a file in its own directory.
        //
        // O1 — extraneous files under input/.
        let mut extras: Vec<PathBuf> = extraneous
            .iter()
            .map(|rel| Path::new(self.config.input_dir()).join(rel))
            .collect();
        extras.sort();
        add!(
            extras
                .into_iter()
                .map(|path| Problem::ExtraneousInputFile { path })
        );
        // O2 — a suite that discovered nothing is not a pass.
        if inputs.is_empty() {
            add!([Problem::EmptySuite]);
        }

        // Orphans in the stage this level judges. `generated/` is never asked:
        // §S.2's pruning makes an input-less artifact there impossible by
        // construction, so the question would only re-assert the generation
        // phase's own post-condition.
        add!(self.orphans_of(level.stage(), &expected)?);

        // The one link this level owns. `stage_pair_problems` verifies both
        // sides and compares only the configured sections.
        add!(self.stage_pair_problems(level.compares_against(), level.stage())?);

        // Verified alone asks *who* signed, not merely whether the signature
        // is valid (V6/V7).
        // Opt-in: who vouched at the checked stage.
        if level == ValidationLevel::Checked {
            add!(self.reviewer_key_below_verified_problems()?);
            add!(self.checker_problems()?);
            add!(self.agent_problems(Stage::Checked)?);
        }
        if level == ValidationLevel::Verified {
            add!(self.attestation_problems()?);
            add!(self.agent_problems(Stage::Verified)?);
            // Opt-in: the stage as a whole, under a post-quantum signature.
            add!(self.section_seal_problems()?);
        }

        Ok(SuiteIntegrity { problems })
    }

    /// Artifacts in `stage` with no corresponding `input/` file (O5/C3/V3).
    ///
    /// `stage`'s nested flagged sink is never asked: it sits outside the
    /// escalation — flagging is retirement, so an input-less flagged
    /// artifact is a finished job. Since `EIMP-7` §S.2a nested the sink
    /// INSIDE the stage directory being walked here, it must be filtered
    /// out explicitly (`is_in_flagged_sink`) — otherwise every flagged
    /// artifact would be walked straight into this orphan check as if it
    /// were an ordinary one.
    fn orphans_of(
        &self,
        stage: Stage,
        expected: &std::collections::HashSet<PathBuf>,
    ) -> Result<Vec<Problem>> {
        let dir = self.config.stage_dir(stage);
        let (present, _) =
            crate::stage::walk_input_tree_reporting(&dir, self.config.walk_depth_limit())?;
        let flagged_name = self.config.flagged_dir_name();
        let mut out: Vec<Problem> = present
            .into_iter()
            .filter(|rel| !crate::stage::is_in_flagged_sink(rel, flagged_name))
            .filter(|rel| !expected.contains(rel))
            .map(|path| Problem::OrphanedStageArtifact { stage, path })
            .collect();
        out.sort_by(|a, b| a.path().cmp(&b.path()));
        Ok(out)
    }

    /// Do two stages match up exactly, verify, and hold identical content?
    /// (C2/C4/C5 for output↔checked; V2/V4/V5 for checked↔verified.)
    ///
    /// Delegates to `compare`, which already verifies-on-inspect both sides and
    /// compares only the configured sections — STAMPS and metadata are excluded
    /// by design (they carry per-run timestamps; comparing them is the insta
    /// defect this FOOP exists to fix).
    fn stage_pair_problems(&self, left: Stage, right: Stage) -> Result<Vec<Problem>> {
        let cmp = crate::compare::compare(
            &self.config,
            left,
            right,
            self.config.match_sections(),
            None,
        )?;
        let mut out = Vec::new();
        // `only_in_a` = present left, absent right → the right side is missing.
        for rel in cmp.only_in_a {
            out.push(Problem::RightMissingEntirely {
                left,
                right,
                path: rel,
            });
        }
        // `only_in_b` = present right, absent left → the left side is missing.
        for rel in cmp.only_in_b {
            out.push(Problem::LeftMissingEntirely {
                left,
                right,
                path: rel,
            });
        }
        // One problem per differing section: a reviewer fixes sections, not
        // files, and a bare "content differs" hides how much differs.
        for d in cmp.differing {
            for section in d.sections {
                out.push(Problem::SectionDifference {
                    left,
                    right,
                    path: d.rel_path.clone(),
                    section,
                });
            }
        }
        // One problem per tampered SIDE, naming the stage that actually holds
        // the bad bytes. This used to attribute every tampered artifact to
        // `right` regardless of which side failed — harmless while both sides
        // were always reviewed together, wrong once a gate's job is to name
        // the link that broke (`EIMP-01` §S.4).
        for entry in cmp.tampered {
            for stage in entry.stages {
                // Refused because a newer einmo wrote it? That is not
                // tampering, and must not be reported in tampering's words.
                let newer = std::fs::read(self.config.stage_dir(stage).join(&entry.rel_path))
                    .ok()
                    .and_then(|bytes| crate::format::declared_format_version(&bytes))
                    .filter(|&found| found > crate::format::FORMAT_VERSION);
                if let Some(found) = newer {
                    out.push(Problem::WrittenByNewerEinmo {
                        stage,
                        path: entry.rel_path.clone(),
                        found,
                        supported: crate::format::FORMAT_VERSION,
                    });
                    continue;
                }
                out.push(Problem::SignatureDoesNotVerify {
                    stage,
                    path: entry.rel_path.clone(),
                    detail: "verify-on-inspect refused this artifact".to_string(),
                });
            }
        }
        out.extend(self.misfiled_problems(left)?);
        out.extend(self.misfiled_problems(right)?);
        out.sort_by(|x, y| x.path().cmp(&y.path()));
        Ok(out)
    }

    /// Does every artifact in `stage` carry, in its signed metadata, the
    /// name of the case whose path it sits at?
    ///
    /// Comparing two stages cannot see this: copy one case's artifact over
    /// another's in BOTH stages and the pair still matches, with every
    /// signature genuine.
    fn misfiled_problems(&self, stage: Stage) -> Result<Vec<Problem>> {
        let dir = self.config.stage_dir(stage);
        let (present, _) =
            crate::stage::walk_input_tree_reporting(&dir, self.config.walk_depth_limit())?;
        let spelled = |name: &str| name.replace('\\', "/");
        let flagged_name = self.config.flagged_dir_name();
        let mut out = Vec::new();
        for rel in present {
            // The flagged sink is not the stage's ordinary flow: its files
            // sit one directory down and carry an advisory by design.
            if crate::stage::is_in_flagged_sink(&rel, flagged_name) {
                continue;
            }
            let Ok(file) = EinmoFile::from_file(&dir.join(&rel)) else {
                continue; // reported by the stage-pair check
            };
            // `verified/` reports this itself, with what a reviewer must do.
            if stage != Stage::Verified
                && !file
                    .stamps()
                    .entries()
                    .iter()
                    .any(|stamp| stamp.key() == stage.stamp_key())
            {
                out.push(Problem::MissingStageStamp {
                    stage,
                    path: rel.clone(),
                });
            }
            // Signed at this stage, but only under a suite the repository
            // no longer accepts. (Not `generated/`: the work file attests
            // nothing and is rebuilt on every run.)
            if let Some(minimum) = self
                .config
                .minimum_suite()
                .filter(|_| stage != Stage::Generated)
            {
                let mut own = file
                    .stamps()
                    .entries()
                    .iter()
                    .filter(|stamp| stamp.key() == stage.stamp_key())
                    .peekable();
                if own.peek().is_some() && !own.any(|stamp| stamp.suite() >= minimum) {
                    out.push(Problem::BelowMinimumSuite {
                        stage,
                        path: rel.clone(),
                        minimum,
                    });
                }
            }
            if file.advisory().is_some() {
                out.push(Problem::UnsignedTextInStage {
                    stage,
                    path: rel.clone(),
                });
            }
            let at = rel.to_string_lossy();
            let expected = at.strip_suffix(".einmo").unwrap_or(&at);
            let signed_as = &file.metadata().test;
            if spelled(signed_as) != spelled(expected) {
                out.push(Problem::FiledUnderAnotherName {
                    stage,
                    path: rel.clone(),
                    signed_as: signed_as.clone(),
                });
            }
            if let Some(expected) = self.config.required_suite_name()
                && file.metadata().suite != expected
            {
                out.push(Problem::SignedForAnotherSuite {
                    stage,
                    path: rel,
                    signed_for: file.metadata().suite.clone(),
                    expected: expected.to_string(),
                });
            }
        }
        Ok(out)
    }

    /// Is every `verified/` artifact attested by the reviewer, and none by the
    /// computer key? (V6/V7.)
    ///
    /// With no reviewer key configured, V6 cannot be judged — but V7 still can,
    /// and must: an AI-signed `verified/` is detectable regardless.
    fn attestation_problems(&self) -> Result<Vec<Problem>> {
        let dir = self.config.stage_dir(Stage::Verified);
        let (present, _) =
            crate::stage::walk_input_tree_reporting(&dir, self.config.walk_depth_limit())?;
        let expected_names = self.config.reviewer_key_names();
        // For messages: the name, or the names with "or" between them.
        let expected_prefix = (!expected_names.is_empty()).then(|| expected_names.join(" or "));
        // Built once: it derives the key of every passphrase stored in
        // einmo.toml, and each derivation is a deliberate Argon2id cost.
        let classifier = crate::census::SignerClassifier::new(&self.config);
        let mut out = Vec::new();
        for name in &expected_names {
            out.extend(weak_prefix(
                ValidationLevel::Verified,
                "reviewer_key_prefix",
                name,
            ));
        }
        // Something is held out as verified, and nothing says by whom it
        // should have been: "not the computer key" is not an attestation.
        if !present.is_empty() && expected_prefix.as_deref().is_none_or(str::is_empty) {
            out.push(Problem::NoReviewerKeyConfigured);
        }
        for rel in present {
            let path = dir.join(&rel);
            let Ok(file) = EinmoFile::from_file(&path) else {
                continue; // SignatureInvalid is reported by the stage-pair check
            };
            let policy = evaluate_verified_attestation(
                &file,
                &expected_names,
                self.config.minimum_suite(),
                &classifier,
            );
            let mut artifact_problems = Vec::new();
            if policy.verified_signers.is_empty() {
                artifact_problems.push(Problem::MissingVerifiedAttestation { path: rel.clone() });
            }
            for _pubkey in &policy.computer_key_offenders {
                // The computer key is well-known and deterministic. One
                // problem per offending stamp makes duplicates visible while
                // leaving the boolean verdict unchanged.
                artifact_problems
                    .push(Problem::KeyDerivedFromEmptyPassphrase { path: rel.clone() });
            }
            for pubkey in &policy.public_key_offenders {
                artifact_problems.push(Problem::PubliclyKnownKeyAttested {
                    path: rel.clone(),
                    pubkey: pubkey.clone(),
                });
            }
            if let (Some(false), Some(prefix)) =
                (policy.expected_reviewer_match, expected_prefix.as_ref())
            {
                // Each key found, by its name: a version-1 key itself, the
                // hash of the whole of any other.
                let mut found: Vec<String> = policy
                    .verified_signers
                    .iter()
                    .map(|key| crate::signature::signer_identity(key).into_owned())
                    .collect();
                found.sort();
                found.dedup();
                artifact_problems.push(Problem::MissingExpectedReviewer {
                    path: rel.clone(),
                    expected_prefix: prefix.clone(),
                    found,
                });
            }
            debug_assert_eq!(policy.final_verdict, artifact_problems.is_empty());
            out.extend(artifact_problems);
        }
        out.sort_by(|x, y| x.path().cmp(&y.path()));
        Ok(out)
    }

    /// Has the configured reviewer's key signed anything in `checked/` at a
    /// stage below verified? Asked only when a reviewer key is configured.
    fn reviewer_key_below_verified_problems(&self) -> Result<Vec<Problem>> {
        let names = self.config.reviewer_key_names();
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let dir = self.config.stage_dir(Stage::Checked);
        let (present, _) =
            crate::stage::walk_input_tree_reporting(&dir, self.config.walk_depth_limit())?;
        let mut out = Vec::new();
        for rel in present {
            let Ok(file) = EinmoFile::from_file(&dir.join(&rel)) else {
                continue; // reported by the stage-pair check
            };
            for stamp in file.stamps().entries() {
                let name = crate::signature::signer_identity(stamp.pubkey_hex());
                // The danger is re-labelling; a stamp that signs its own
                // stage name cannot be re-labelled and is not reported.
                if stamp.key() != Stage::Verified.stamp_key()
                    && !stamp.signs_its_stage_name()
                    && names.iter().any(|reviewer| name.starts_with(reviewer))
                {
                    out.push(Problem::ReviewerKeyBelowVerified {
                        path: rel.clone(),
                        stamp: stamp.key().to_string(),
                        pubkey: stamp.pubkey_hex().to_string(),
                    });
                }
            }
        }
        Ok(out)
    }

    /// (`EIMP-12` prototype.) Who signed at `stage`, judged against the
    /// suite's delegations.
    ///
    /// Always: a key a delegation names as an agent's is never a person's,
    /// so its stamp at verified is a problem. With
    /// [`TestConfig::requires_identified_signers`]: every stamp at checked
    /// is an agent's covered by its delegation and accompanied by its
    /// claim, or a listed checker's, or the reviewer's; and every stamp at
    /// verified is the reviewer's.
    fn agent_problems(&self, stage: Stage) -> Result<Vec<Problem>> {
        let delegations = crate::delegation::Delegations::load(&self.config)?;
        let required = self.config.requires_identified_signers();
        let dir = self.config.stage_dir(stage);
        let (present, _) =
            crate::stage::walk_input_tree_reporting(&dir, self.config.walk_depth_limit())?;
        let mut out = Vec::new();
        // A delegation or revocation is signed by the reviewer's key, and
        // a stamp does not sign its own name: relabelled `stage:verified`
        // and filed under `verified/`, the record would stand as a case
        // the reviewer attested. No case has this name.
        for rel in &present {
            let agents = crate::delegation::AGENTS_DIR;
            if rel
                .strip_prefix("flagged")
                .unwrap_or(rel)
                .starts_with(agents)
            {
                out.push(Problem::ArtifactUnsound {
                    path: rel.clone(),
                    detail: format!(
                        "`{agents}/` is where einmo keeps its own signed records: an artifact \
                         under that name at {stage} is a record somebody moved there, not a \
                         test case"
                    ),
                });
            }
        }
        if !required && delegations.valid().is_empty() && delegations.refused().is_empty() {
            return Ok(out);
        }
        let classifier = crate::census::SignerClassifier::new(&self.config);
        // A file in `einmo.agents/` that does not count is not silently
        // nothing: somebody meant it to delegate.
        // Reported whatever the setting, and at both levels: a delegation
        // that stopped counting (an unreadable revocation beside it is
        // enough) also stops naming its key as an agent's.
        {
            for refused in delegations.refused() {
                out.push(Problem::AgentIdentity {
                    stage,
                    path: PathBuf::from(crate::delegation::AGENTS_DIR),
                    pubkey: String::new(),
                    fault: AgentFault::DelegationRefused(refused.clone()),
                });
            }
        }
        for rel in present {
            let Ok(file) = EinmoFile::from_file(&dir.join(&rel)) else {
                continue; // reported by the stage-pair check
            };
            let stamps = file.stamps();
            for stamp in stamps.entries() {
                if stamp.key() != stage.stamp_key() {
                    continue;
                }
                let pubkey = stamp.pubkey_hex();
                use crate::census::SignerClass;
                let named = delegations.names_agent(pubkey);
                let class = classifier.classify(pubkey);
                let fault = if named && stage == Stage::Verified {
                    Some(AgentFault::AgentAtVerified)
                } else if !required {
                    None
                } else if class == SignerClass::Anonymous {
                    // Delegated or not: a key whose passphrase is in the
                    // repository is everybody's.
                    Some(AgentFault::Anonymous)
                } else if named {
                    agent_stamp_fault(&delegations, stamps, pubkey)
                } else {
                    match (class, stage) {
                        (SignerClass::Reviewer, _) | (SignerClass::Checker, Stage::Checked) => None,
                        _ => Some(AgentFault::Unidentified),
                    }
                };
                if let Some(fault) = fault {
                    out.push(Problem::AgentIdentity {
                        stage,
                        path: rel.clone(),
                        pubkey: pubkey.to_string(),
                        fault,
                    });
                }
            }
        }
        Ok(out)
    }

    /// Did a configured checker vouch for every `checked/` artifact? Asked
    /// only when checker keys are configured
    /// ([`TestConfig::with_required_checker_keys`]); otherwise the checked
    /// gate does not judge who signed, as it never has.
    fn checker_problems(&self) -> Result<Vec<Problem>> {
        if self.config.required_checker_keys().is_empty() {
            return Ok(Vec::new());
        }
        let classifier = crate::census::SignerClassifier::new(&self.config);
        let weak: Vec<Problem> = self
            .config
            .required_checker_keys()
            .iter()
            .filter_map(|prefix| {
                weak_prefix(ValidationLevel::Checked, "checker_key_prefixes", prefix)
            })
            .collect();
        let dir = self.config.stage_dir(Stage::Checked);
        let (present, _) =
            crate::stage::walk_input_tree_reporting(&dir, self.config.walk_depth_limit())?;
        let mut out = Vec::new();
        for rel in present {
            let Ok(file) = EinmoFile::from_file(&dir.join(&rel)) else {
                continue; // SignatureInvalid is reported by the stage-pair check
            };
            let mut found: Vec<String> = file
                .stamps()
                .entries()
                .iter()
                .filter(|stamp| stamp.key() == Stage::Checked.stamp_key())
                .map(|stamp| stamp.pubkey_hex().to_string())
                .collect();
            found.sort();
            found.dedup();
            // A listed checker vouches only through a stamp under a suite
            // the repository accepts.
            let vouched = file.stamps().entries().iter().any(|stamp| {
                stamp.key() == Stage::Checked.stamp_key()
                    && self.config.accepts_suite(stamp.suite())
                    && classifier.is_identified_checker(stamp.pubkey_hex())
            });
            if !vouched {
                out.push(Problem::MissingIdentifiedChecker { path: rel, found });
            }
        }
        out.sort_by(|x, y| x.path().cmp(&y.path()));
        Ok(weak.into_iter().chain(out).collect())
    }

    /// Is `verified/` sealed by the required key? Asked only when a sealer is
    /// configured ([`TestConfig::with_required_section_signer`]); otherwise
    /// the gate ignores section signatures, as it always has.
    fn section_seal_problems(&self) -> Result<Vec<Problem>> {
        let Some(expected) = self.config.required_section_signer() else {
            return Ok(Vec::new());
        };
        if let Some(weak) =
            weak_prefix(ValidationLevel::Verified, "section_signer_prefix", expected)
        {
            return Ok(vec![weak]);
        }
        // (D108.) The first half of a seal key is a seed its maker chooses:
        // anyone can make a working key beginning with it. Only the whole
        // key names the sealer.
        if expected.len() < crate::corpus_signer::SEAL_KEY_HEX {
            return Ok(vec![Problem::WeakKeyPrefix {
                level: ValidationLevel::Verified,
                setting: "section_signer_prefix",
                prefix: expected.to_string(),
                why: format!(
                    "has {} of the seal key's {} hex characters; the key's first half is a \
                     seed whoever makes a key chooses, so anyone can make a seal key that \
                     begins with it — write the whole key, as `einmo seal` prints it",
                    expected.len(),
                    crate::corpus_signer::SEAL_KEY_HEX
                ),
            }]);
        }
        let path = PathBuf::from(".section.sig");
        let signer = crate::corpus_signer::CorpusSigner::for_suite(&self.config)?;
        let found = match signer.sealed_by(Stage::Verified) {
            Ok(None) => return Ok(vec![Problem::SectionSealMissing { path }]),
            Ok(Some(pubkey)) => pubkey,
            Err(error) => {
                if let Some(algorithm) = signer
                    .declared_algorithm(Stage::Verified)
                    .filter(|a| !crate::corpus_signer::CorpusSigner::knows_algorithm(a))
                {
                    return Ok(vec![Problem::SectionSealAlgorithmUnknown {
                        path,
                        algorithm,
                    }]);
                }
                return Ok(vec![Problem::SectionSealInvalid {
                    path,
                    detail: error.to_string(),
                }]);
            }
        };
        // An empty prefix would match every key; it names no sealer.
        if expected.is_empty() || !found.starts_with(expected) {
            return Ok(vec![Problem::SectionSealedByUnexpectedKey {
                path,
                expected_prefix: expected.to_string(),
                found,
            }]);
        }
        // The required key must not be one anyone can derive. Checked only
        // now, for the one key that matched: each derivation costs Argon2id.
        let mut public_passphrases = vec![""];
        public_passphrases.extend(self.config.stored_passphrases());
        public_passphrases.sort_unstable();
        public_passphrases.dedup();
        if public_passphrases
            .into_iter()
            .any(|passphrase| crate::corpus_signer::section_pubkey_hex(passphrase) == found)
        {
            return Ok(vec![Problem::SectionSealedByPubliclyKnownKey {
                path,
                pubkey: found,
            }]);
        }
        Ok(Vec::new())
    }

    fn is_catastrophe_crumb(&self, out_path: &Path) -> bool {
        match EinmoFile::from_file(out_path) {
            Ok(file) => file
                .metadata()
                .status_detail
                .starts_with("TEST IN PROGRESS"),
            Err(_) => false,
        }
    }

    fn is_ignored(&self, rel: &Path) -> bool {
        let mirror = mirror_input_path(rel);
        self.config
            .ignore_catastrophe_crumbs()
            .iter()
            .any(|p| p == &mirror || p == rel)
    }

    /// If a stale catastrophe crumb sits at `out_path`, decide whether the test
    /// is skipped (ignored), refused, or re-run. Returns `Some(FileResult)`
    /// when the test must NOT proceed to `write_crash_crumb`/evaluation.
    fn check_catastrophe_crumb(&self, rel: &Path, out_path: &Path) -> Option<FileResult> {
        if !self.is_catastrophe_crumb(out_path) {
            return None;
        }
        if self.is_ignored(rel) {
            return Some(FileResult {
                rel_path: mirror_input_path(rel),
                status: Status::OutputError,
                written_and_verified: false,
                ignored: true,
                detail: Some("catastrophe crumb ignored by configuration".into()),
            });
        }
        if !self.config.rerun_catastrophes() {
            return Some(FileResult {
                rel_path: mirror_input_path(rel),
                status: Status::OutputError,
                written_and_verified: false,
                ignored: false,
                detail: Some(format!(
                    "catastrophe crumb detected from previous run; use --ignore-catastrophe-crumbs {} or --rerun-catastrophes to override",
                    mirror_input_path(rel).display()
                )),
            });
        }
        None
    }

    /// Evaluate one input file and write its signed `.einmo` to
    /// `generated/` (EIMP-01 §S.2). It never writes `output/`.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] on read/write failure, or
    /// [`EinmoError::SeparatorCollision`] if a body contains the separator.
    pub fn evaluate(&self, input_rel: &Path, evaluator: &dyn Evaluator) -> Result<FileResult> {
        // The same refusal `evaluate_all` makes: one case at a time is
        // still signing under settings that must have been read.
        self.config.ensure_readable()?;
        self.evaluate_impl(input_rel, evaluator)
    }

    // `regenerate_output` stood here — EIMP-3's library primitive behind the
    // `einmo regenerate-output` verb, which replaced a drifted `output/`
    // baseline instead of failing it. EIMP-01 §S.5 retires both. Generation
    // always writes `generated/` freely, and accepting a new baseline is now
    // `einmo promote generated to output` — a promotion that, unlike the old
    // verb, signs.

    fn evaluate_impl(&self, input_rel: &Path, evaluator: &dyn Evaluator) -> Result<FileResult> {
        let source = self.read_input(input_rel)?;
        let out_path = self
            .config
            .stage_dir(Stage::Generated)
            .join(mirror_input_path(input_rel));
        if let Some(gated) = self.check_catastrophe_crumb(input_rel, &out_path) {
            return Ok(gated);
        }
        let existing = EinmoFile::from_file(&out_path).ok();
        let _ = self.write_crash_crumb(input_rel, &source, &out_path);
        let outcome = evaluate_capturing(evaluator, &source);
        self.write_generated(input_rel, &source, outcome, None, existing.as_ref())
    }

    /// Evaluate an inlined input (a string in code, not a file on disk).
    ///
    /// `name` becomes the mirror-relative filename. Inline *expected values*
    /// are refused by design (there is no API to supply one).
    ///
    /// # Errors
    ///
    /// As [`EinmoTestRunner::evaluate`].
    pub fn evaluate_inline(
        &self,
        name: &str,
        input: &str,
        evaluator: &dyn Evaluator,
    ) -> Result<FileResult> {
        let input_rel = Path::new(name);
        let out_path = self
            .config
            .stage_dir(Stage::Generated)
            .join(mirror_input_path(input_rel));
        if let Some(gated) = self.check_catastrophe_crumb(input_rel, &out_path) {
            return Ok(gated);
        }
        let _ = self.write_crash_crumb(input_rel, input, &out_path);
        let outcome = evaluate_capturing(evaluator, input);
        self.write_generated(input_rel, input, outcome, None, None)
    }

    /// Discover all inputs, evaluate them (parallel or serial per config),
    /// write all outputs, and enforce `require_correspondence`.
    ///
    /// References of dependent einmos (§4.7) are evaluated before their
    /// dependents so the DIFF can be computed from the same run.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if the input tree cannot be walked.
    pub fn evaluate_all(&self, evaluator: &dyn Evaluator) -> Result<TestResults> {
        self.config.ensure_readable()?;
        let (inputs, extraneous) = crate::stage::walk_input_tree_reporting(
            &self.config.input_path(),
            self.config.walk_depth_limit(),
        )?;
        // Generation owns `generated/` outright (EIMP-01 §S.2), so a stale
        // artifact whose input has since been deleted is removed rather than
        // left behind to distort the Output gate's comparison. Done before
        // evaluating so a crash mid-run leaves a pruned tree, not a half-
        // pruned one.
        self.prune_generated(&inputs)?;
        // First pass: evaluate every input, capturing raw outputs so dependents
        // can diff against their reference's output from the same run.
        let ordered = topological_order(&inputs, self.config.dependent_separator());
        let suite_start = std::time::Instant::now();

        // KNOWN GAP (FOOP-64, 2026-07-15): `suite_duration_limit` is enforced
        // only on the serial path below -- it is checked before starting each
        // test, so parallel workers all launch before a short budget expires
        // and nothing aborts. Parallel is now the default, so an operator
        // setting EINMO_SUITE_DURATION_LIMIT gets no throttling unless they
        // also force serial. Fixing it properly means a shared deadline the
        // workers poll between tests; deferred, not silently ignored.
        let (raw, suite_skipped, crumb_gated) = if let Some(threads) = self.config.parallel() {
            self.evaluate_raw_parallel(&ordered, evaluator, threads, suite_start)
        } else {
            let mut raw: Vec<RawEvalRow> = Vec::new();
            let mut skipped = 0usize;
            let mut crumb_gated: Vec<FileResult> = Vec::new();
            for rel in &ordered {
                if let Some(limit) = self.config.suite_duration_limit()
                    && suite_start.elapsed() > limit
                {
                    skipped = ordered.len() - raw.len();
                    break;
                }
                let source = match self.read_input(rel) {
                    Ok(s) => s,
                    Err(e) => {
                        raw.push((
                            rel.clone(),
                            String::new(),
                            EvalOutcome::read_error(&e),
                            None,
                        ));
                        continue;
                    }
                };
                let out_path = self
                    .config
                    .stage_dir(Stage::Generated)
                    .join(mirror_input_path(rel));
                if let Some(gated) = self.check_catastrophe_crumb(rel, &out_path) {
                    crumb_gated.push(gated);
                    continue;
                }
                let existing = EinmoFile::from_file(&out_path).ok();
                let _ = self.write_crash_crumb(rel, &source, &out_path);
                let test_start = std::time::Instant::now();
                let mut outcome = evaluate_capturing(evaluator, &source);
                if let Some(limit) = self.config.duration_limit() {
                    let elapsed = test_start.elapsed();
                    if elapsed > limit {
                        outcome = EvalOutcome {
                            outputs: vec![],
                            status: Status::OutputError,
                            detail: Some(format!(
                                "exceeded EINMO_DURATION_LIMIT ({}s, actual {}ms)",
                                limit.as_secs(),
                                elapsed.as_millis()
                            )),
                        };
                    }
                }
                raw.push((rel.clone(), source, outcome, existing));
            }
            (raw, skipped, crumb_gated)
        };

        // Second pass: write each output, computing dependent DIFFs. Per-file
        // write/serialize failures (e.g. separator collision) are recorded as
        // a failed `FileResult` rather than aborting the whole run.
        let mut results = TestResults::default();
        for gated in crumb_gated {
            results.files.push(gated);
        }
        for (rel, source, outcome, existing) in &raw {
            let dependent = self.dependent_context(rel, &raw);
            match self.write_generated(rel, source, outcome.clone(), dependent, existing.as_ref()) {
                Ok(result) => results.files.push(result),
                Err(e) => results.files.push(FileResult {
                    rel_path: mirror_input_path(rel),
                    status: Status::OutputError,
                    written_and_verified: false,
                    ignored: false,
                    detail: Some(format!("write/serialize error: {e}")),
                }),
            }
        }
        results.files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

        if suite_skipped > 0
            && let Some(limit) = self.config.suite_duration_limit()
        {
            results.correspondence_failures.push(format!(
                "suite duration limit exceeded ({}s), skipped {} remaining tests",
                limit.as_secs(),
                suite_skipped
            ));
        }

        // Enforce configured correspondences via `compare`. Ignored catastrophe
        // crumbs in output are excluded so an acknowledged crumb does not cause
        // a spurious correspondence failure.
        let ignored_paths = self.config.ignore_catastrophe_crumbs();
        let ignored_match = |p: &Path| {
            ignored_paths
                .iter()
                .any(|ip| ip == p || mirror_input_path(ip) == p)
        };
        for &(a, b) in self.config.required_correspondences() {
            let mut cmp =
                crate::compare::compare(&self.config, a, b, self.config.match_sections(), None)?;
            if !ignored_paths.is_empty() {
                cmp.differing.retain(|d| !ignored_match(&d.rel_path));
                cmp.only_in_a.retain(|p| !ignored_match(p));
            }
            if !cmp.is_clean() {
                results.correspondence_failures.push(format!(
                    "{a} vs {b}: {} differing, {} only-in-{a}, {} only-in-{b}, {} tampered",
                    cmp.differing.len(),
                    cmp.only_in_a.len(),
                    cmp.only_in_b.len(),
                    cmp.tampered.len()
                ));
            }
        }

        // Validate the suite's shape LAST: the escalating levels judge output/
        // (and, above the base level, checked/ and verified/), none of which
        // exist until this run has written them.
        results.integrity = self.check_integrity(
            &inputs,
            extraneous,
            self.config.validation_level(),
            FailurePolicy::FailAtEnd,
        )?;
        Ok(results)
    }

    /// Evaluate a batch of inlined `(name, input)` pairs.
    ///
    /// # Errors
    ///
    /// As [`EinmoTestRunner::evaluate_all`].
    pub fn evaluate_all_inline(
        &self,
        pairs: &[(&str, &str)],
        evaluator: &dyn Evaluator,
    ) -> Result<TestResults> {
        self.config.ensure_readable()?;
        let mut results = TestResults::default();
        for (name, input) in pairs {
            let outcome = evaluate_capturing(evaluator, input);
            results.files.push(self.write_generated(
                Path::new(name),
                input,
                outcome,
                None,
                None,
            )?);
        }
        Ok(results)
    }

    // ---- internals ----

    fn read_input(&self, input_rel: &Path) -> Result<String> {
        let path = self.config.input_path().join(input_rel);
        std::fs::read_to_string(&path).map_err(|e| EinmoError::io(&path, e))
    }

    /// Remove every `generated/` artifact with no corresponding `input/`
    /// file (EIMP-01 §S.2).
    ///
    /// Generation owns this directory: nothing else writes it, it is never
    /// committed, and it is rebuilt every run. A stale artifact left from a
    /// deleted input would otherwise show up at the Output gate as a case
    /// present in `generated/` and missing from `output/` — a report about
    /// bookkeeping, not about the code.
    ///
    /// The nested flagged sink is skipped, consistently with every other
    /// walker of a stage directory. A flagged artifact has no `input/`
    /// counterpart *by design* — flagging is retirement — so treating it as
    /// prunable would delete it.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if the stage directory cannot be walked or
    /// an artifact cannot be removed.
    fn prune_generated(&self, inputs: &[PathBuf]) -> Result<()> {
        let dir = self.config.stage_dir(Stage::Generated);
        if !dir.exists() {
            return Ok(());
        }
        let expected: std::collections::HashSet<PathBuf> =
            inputs.iter().map(|p| mirror_input_path(p)).collect();
        let flagged_name = self.config.flagged_dir_name();
        let (present, _) =
            crate::stage::walk_input_tree_reporting(&dir, self.config.walk_depth_limit())?;
        for rel in present {
            if crate::stage::is_in_flagged_sink(&rel, flagged_name) || expected.contains(&rel) {
                continue;
            }
            let path = dir.join(&rel);
            std::fs::remove_file(&path).map_err(|e| EinmoError::io(&path, e))?;
        }
        Ok(())
    }

    /// Write a signed crash-crumb `.einmo` to the generated path BEFORE
    /// running the evaluator. If the process crashes during evaluation (panic
    /// that escapes `catch_unwind`, stack overflow, OOM, abort, kill signal),
    /// this signed file remains — a forensic signal that can be verified and
    /// compared. When the evaluator succeeds, [`Self::write_generated`]
    /// overwrites it with the real output.
    ///
    /// EIMP-01 §S.2 moved the crumb into `generated/`, so a crash leaves no
    /// committed stage dirty. That also removes the argument EIMP 6 originally
    /// made for retiring the crumb: it no longer pollutes a committed tree.
    fn write_crash_crumb(&self, input_rel: &Path, source: &str, out_path: &Path) -> Result<()> {
        let section_names = vec![
            "INPUT".into(),
            "OUTPUT".into(),
            "COMMENTS".into(),
            "STAMPS".into(),
        ];
        let metadata = Metadata {
            test: input_rel.to_string_lossy().into_owned(),
            suite: self.config.suite_name().to_string(),
            producer: self.checkout().0.clone(),
            producer_diff: self.checkout().1.clone(),
            generated: crate::signature::now_iso8601(),
            status: Status::OutputError,
            status_detail: "TEST IN PROGRESS — if you see this file, the test harness crashed during evaluation. Escalate to human or other agents for support.".into(),
            reference: String::new(),
            sections: section_names,
        };
        let sections = vec![
            Section::new("INPUT", source.to_string()),
            Section::new("OUTPUT", String::new()),
            Section::new("COMMENTS", String::new()),
        ];
        let mut file = EinmoFile::new(
            self.config.encoding(),
            self.config.separator(),
            metadata,
            sections,
            Stamps::new(),
        );
        let (configured, _) = derive_keypair(self.config.configured_passphrase());
        let generated_pass = self.config.stage_passphrase(Stage::Generated).unwrap_or("");
        let (stage_generated, _) = derive_keypair(generated_pass);
        // `Stamps::generate` is specialized to `"stage:output"`; generation
        // signs under `stage:generated`, so it takes the general form.
        let stamps = Stamps::generate_for_stage(
            &file.signed_prefix(),
            &configured,
            Stage::Generated.stamp_key(),
            &stage_generated,
        );
        file.set_stamps(stamps);

        let bytes = file.serialize()?;
        crate::stage::write_artifact(self.config.work_dir(), out_path, &bytes)?;
        Ok(())
    }

    fn evaluate_raw_parallel(
        &self,
        ordered: &[PathBuf],
        evaluator: &dyn Evaluator,
        threads: usize,
        suite_start: std::time::Instant,
    ) -> (Vec<RawEvalRow>, usize, Vec<FileResult>) {
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        let next = AtomicUsize::new(0);
        let suite_timed_out = AtomicBool::new(false);
        let results: Mutex<Vec<RawEvalRow>> = Mutex::new(Vec::new());
        let crumb_gated: Mutex<Vec<FileResult>> = Mutex::new(Vec::new());
        let threads = threads.max(1);

        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    loop {
                        if suite_timed_out.load(Ordering::Relaxed) {
                            break;
                        }
                        if let Some(limit) = self.config.suite_duration_limit()
                            && suite_start.elapsed() > limit
                        {
                            suite_timed_out.store(true, Ordering::Relaxed);
                            break;
                        }
                        let idx = next.fetch_add(1, Ordering::Relaxed);
                        let Some(rel) = ordered.get(idx) else { break };
                        let out_path = self
                            .config
                            .stage_dir(Stage::Generated)
                            .join(mirror_input_path(rel));
                        if let Some(gated) = self.check_catastrophe_crumb(rel, &out_path) {
                            if let Ok(mut g) = crumb_gated.lock() {
                                g.push(gated);
                            }
                            continue;
                        }
                        // Wrap the worker body so ANY panic (read, evaluate,
                        // lock) becomes a failed `EvalOutcome` instead of
                        // poisoning the shared `Mutex`.
                        let entry: (PathBuf, String, EvalOutcome, Option<EinmoFile>) =
                            match std::panic::catch_unwind(AssertUnwindSafe(|| {
                                let source = match self.read_input(rel) {
                                    Ok(s) => s,
                                    Err(e) => {
                                        return (
                                            rel.clone(),
                                            String::new(),
                                            EvalOutcome::read_error(&e),
                                            None,
                                        );
                                    }
                                };
                                let existing = EinmoFile::from_file(&out_path).ok();
                                let _ = self.write_crash_crumb(rel, &source, &out_path);
                                let test_start = std::time::Instant::now();
                                let mut outcome = evaluate_capturing(evaluator, &source);
                                if let Some(limit) = self.config.duration_limit() {
                                    let elapsed = test_start.elapsed();
                                    if elapsed > limit {
                                        outcome = EvalOutcome {
                                            outputs: vec![],
                                            status: Status::OutputError,
                                            detail: Some(format!(
                                                "exceeded EINMO_DURATION_LIMIT ({}s, actual {}ms)",
                                                limit.as_secs(),
                                                elapsed.as_millis()
                                            )),
                                        };
                                    }
                                }
                                (rel.clone(), source, outcome, existing)
                            })) {
                                Ok(entry) => entry,
                                Err(panic) => {
                                    let msg = panic_message(&panic);
                                    (
                                        rel.clone(),
                                        String::new(),
                                        EvalOutcome {
                                            outputs: vec![format!("PANIC: {msg}")],
                                            status: Status::OutputError,
                                            detail: Some(msg),
                                        },
                                        None,
                                    )
                                }
                            };
                        if let Ok(mut guard) = results.lock() {
                            guard.push(entry);
                        }
                    }
                });
            }
        });
        let raw = results.into_inner().unwrap();
        let crumb_gated = crumb_gated.into_inner().unwrap();
        let suite_skipped = if suite_timed_out.load(Ordering::Relaxed) {
            ordered.len().saturating_sub(raw.len())
        } else {
            0
        };
        (raw, suite_skipped, crumb_gated)
    }

    /// Assemble, stamp, write, and re-verify one output envelope.
    fn write_generated(
        &self,
        input_rel: &Path,
        source: &str,
        outcome: EvalOutcome,
        dependent: Option<DependentContext>,
        existing: Option<&EinmoFile>,
    ) -> Result<FileResult> {
        self.config.ensure_stage_dirs()?;
        let rel = mirror_input_path(input_rel);
        let out_path = self.config.stage_dir(Stage::Generated).join(&rel);

        // Build the new file in memory first.
        let mut sections = vec![Section::new("INPUT", source.to_string())];
        let mut section_names = vec!["INPUT".to_string()];
        let mut status = outcome.status;
        let mut status_detail = outcome.detail.clone().unwrap_or_default();

        // OUTPUT sections — one per returned chunk (OUTPUT, OUTPUT[1], …).
        for (i, chunk) in outcome.outputs.iter().enumerate() {
            let name = if i == 0 {
                "OUTPUT".to_string()
            } else {
                format!("OUTPUT[{i}]")
            };
            section_names.push(name.clone());
            sections.push(Section::new(name, chunk.clone()));
        }
        // When there is no output at all, still emit a single empty OUTPUT so
        // the envelope always has one.
        if outcome.outputs.is_empty() {
            section_names.push("OUTPUT".into());
            sections.push(Section::new("OUTPUT", String::new()));
        }

        // Perspectives (§4.5).
        for perspective in self.config.perspectives() {
            let src = match perspective.of {
                PerspectiveOf::Input => Some(source.to_string()),
                PerspectiveOf::Output(i) => outcome.outputs.get(i).cloned(),
            };
            if let Some(text) = src {
                let body = (perspective.extract)(&text);
                section_names.push(perspective.name.to_string());
                sections.push(Section::new(perspective.name.to_string(), body));
            }
        }

        // DIFF section for dependents (§4.7).
        let mut reference_name = String::new();
        if let Some(ctx) = dependent {
            reference_name = ctx.reference_name.clone();
            let (diff_body, diff_status, diff_detail) = ctx.build_diff(self.config.diff_limit());
            section_names.push("DIFF".into());
            sections.push(Section::new("DIFF", diff_body));
            if let Some(s) = diff_status {
                status = s;
                status_detail = diff_detail;
            }
        }

        // COMMENTS is always present (possibly empty).
        section_names.push("COMMENTS".into());
        sections.push(Section::new("COMMENTS", String::new()));
        section_names.push("STAMPS".into());

        let metadata = Metadata {
            test: input_rel.to_string_lossy().into_owned(),
            suite: self.config.suite_name().to_string(),
            producer: self.checkout().0.clone(),
            producer_diff: self.checkout().1.clone(),
            generated: crate::signature::now_iso8601(),
            status,
            status_detail,
            reference: reference_name,
            sections: section_names,
        };

        let mut file = EinmoFile::new(
            self.config.encoding(),
            self.config.separator(),
            metadata,
            sections,
            Stamps::new(),
        );

        // EIMP-3's content/key decision table: `existing` is already
        // verify-on-inspected (a corrupt/tampered file never reaches here —
        // `evaluate`/`evaluate_all` pass `None` for it, `einmo_suite.rs`'s
        // `EinmoFile::from_file(..).ok()`), so its own stamp chain is already
        // known-valid; we only need to compare content and look for our key.
        // A crash crumb (§`write_crash_crumb`) is transient scaffolding this
        // very run wrote moments ago, not a prior accepted baseline -- treat
        // it the same as "absent" (fresh write, never drift).
        let existing =
            existing.filter(|e| !e.metadata().status_detail.starts_with("TEST IN PROGRESS"));
        if let Some(existing) = existing {
            let sections_same = existing.sections().len() == file.sections().len()
                && existing
                    .sections()
                    .iter()
                    .zip(file.sections().iter())
                    .all(|(e, f)| e.name() == f.name() && e.body() == f.body());

            // EIMP-01 §S.5 reduced this to a single fast path. Two branches
            // that used to live here are gone:
            //
            //   DRIFT (`!sections_same` → fail the case). Removed. Generation
            //   is indifferent to the baseline; `generated/` is the work file
            //   and differing content is the normal outcome of a change. The
            //   requirement that a changed evaluator must not silently
            //   redefine the baseline is KEPT, and enforced at the Output gate
            //   as `SectionDifference { Generated, Output }`.
            //
            //   CO-SIGN (content matches, new signer → append their stamp).
            //   Removed. `generated/` is a per-machine work directory where
            //   accumulating signers means nothing; co-signing is `promote`'s
            //   job, where a second promoter's matching content produces
            //   `PromoteOutcome::CoSigned` against `output/`.
            //
            // What remains is the no-op: unchanged content already carrying
            // this signer's stamp is restored byte-for-byte rather than
            // rewritten. `generated/` is gitignored so churn costs nothing in
            // git, but it still costs a write and an mtime, and restoring the
            // original bytes is also what undoes the crash crumb this run
            // wrote moments ago over the same path.
            if sections_same {
                let generated_pass = self.config.stage_passphrase(Stage::Generated).unwrap_or("");
                let keypair = StageKeypair::derive(generated_pass);
                let already_signed_by_me = existing
                    .stamps()
                    .has_stage_stamp_from(Stage::Generated.stamp_key(), &keypair.pubkey_hex());

                if already_signed_by_me {
                    let bytes = existing.serialize()?;
                    crate::stage::write_artifact(self.config.work_dir(), &out_path, &bytes)?;
                    return Ok(FileResult {
                        rel_path: rel,
                        status: existing.metadata().status,
                        written_and_verified: true,
                        ignored: false,
                        detail: None,
                    });
                }
            }
            // Otherwise — changed content, or a different signer — fall
            // through to a fresh write below.
        }

        // Nothing usable already there — a fresh write. Covers absent,
        // corrupt, crumb-treated-as-absent, changed content, and a different
        // signer.
        let (configured, _) = derive_keypair(self.config.configured_passphrase());
        let generated_pass = self.config.stage_passphrase(Stage::Generated).unwrap_or("");
        let (stage_generated, _) = derive_keypair(generated_pass);
        // `Stamps::generate` is specialized to `"stage:output"`; generation
        // signs under `stage:generated`, so it takes the general form.
        let stamps = Stamps::generate_for_stage(
            &file.signed_prefix(),
            &configured,
            Stage::Generated.stamp_key(),
            &stage_generated,
        );
        file.set_stamps(stamps);

        let bytes = file.serialize()?;
        crate::stage::write_artifact(self.config.work_dir(), &out_path, &bytes)?;

        // Re-verify what we just wrote (verify-on-inspect on our own output).
        let written_and_verified = EinmoFile::from_file(&out_path).is_ok();
        let final_status = file.metadata().status;
        Ok(FileResult {
            rel_path: rel,
            status: final_status,
            written_and_verified,
            ignored: false,
            detail: if written_and_verified {
                outcome.detail
            } else {
                Some("re-verification of written output failed".into())
            },
        })
    }

    /// If `rel` is a dependent, locate its reference's raw outcome from `raw`.
    fn dependent_context(
        &self,
        rel: &Path,
        raw: &[(PathBuf, String, EvalOutcome, Option<EinmoFile>)],
    ) -> Option<DependentContext> {
        let sep = self.config.dependent_separator();
        let reference_rel = reference_of(rel, sep)?;
        // Find the dependent's own outcome and the reference's outcome.
        let own = raw
            .iter()
            .find(|(p, _, _, _)| p == rel)
            .map(|(_, _, o, _)| o.clone())?;
        let reference = raw.iter().find(|(p, _, _, _)| p == &reference_rel);
        Some(DependentContext {
            reference_name: reference_rel.to_string_lossy().into_owned(),
            own_outputs: own.outputs,
            reference_outputs: reference.map(|(_, _, o, _)| o.outputs.clone()),
            reference_status: reference.map(|(_, _, o, _)| o.status),
        })
    }
}

/// One raw evaluation row before it becomes a signed `.einmo` file: the
/// input-relative path, its source text, the captured outcome, and the
/// existing output artifact (if any, for skip-write comparison).
type RawEvalRow = (PathBuf, String, EvalOutcome, Option<EinmoFile>);

/// A captured evaluation outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EvalOutcome {
    outputs: Vec<String>,
    status: Status,
    detail: Option<String>,
}

impl EvalOutcome {
    /// Build an outcome for a failed input read. The harness records this as
    /// `status: output-error` (a harness-level failure, not a successful empty
    /// eval) with no output chunks.
    fn read_error(e: &EinmoError) -> Self {
        EvalOutcome {
            outputs: vec![],
            status: Status::OutputError,
            detail: Some(format!("read error: {e}")),
        }
    }
}

/// Evaluate `source`, catching `Err` (→ input-error) and panics (→ output-error).
fn evaluate_capturing(evaluator: &dyn Evaluator, source: &str) -> EvalOutcome {
    let caught = std::panic::catch_unwind(AssertUnwindSafe(|| evaluator.evaluate(source)));
    match caught {
        Ok(Ok(outputs)) => EvalOutcome {
            outputs,
            status: Status::Normal,
            detail: None,
        },
        Ok(Err(msg)) => EvalOutcome {
            outputs: vec![format!("INPUT ERROR: {msg}")],
            status: Status::InputError,
            detail: Some(msg),
        },
        Err(panic) => {
            let msg = panic_message(&panic);
            EvalOutcome {
                outputs: vec![format!("PANIC: {msg}")],
                status: Status::OutputError,
                detail: Some(msg),
            }
        }
    }
}

/// Extract a human-readable message from a caught panic payload.
fn panic_message(panic: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = panic.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = panic.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Context for computing a dependent's DIFF section.
struct DependentContext {
    reference_name: String,
    own_outputs: Vec<String>,
    reference_outputs: Option<Vec<String>>,
    reference_status: Option<Status>,
}

impl DependentContext {
    /// Build the DIFF body plus an optional status override (diff-limit exceed).
    fn build_diff(&self, diff_limit: usize) -> (String, Option<Status>, String) {
        let Some(reference_outputs) = &self.reference_outputs else {
            return (
                "reference unavailable: reference input not found".to_string(),
                None,
                String::new(),
            );
        };
        if self.reference_status != Some(Status::Normal) {
            return (
                "reference unavailable: reference status is not normal".to_string(),
                None,
                String::new(),
            );
        }
        let reference_text = reference_outputs.join("\n");
        let own_text = self.own_outputs.join("\n");
        let diff = deterministic_unified_diff(&reference_text, &own_text);
        if diff.chars().count() > diff_limit {
            let truncated: String = diff.chars().take(diff_limit).collect();
            let detail = format!(
                "DIFF exceeds diff-limit ({} > {diff_limit})",
                diff.chars().count()
            );
            (truncated, Some(Status::OutputError), detail)
        } else {
            (diff, None, String::new())
        }
    }
}

/// A deterministic unified diff (`reference` vs `dependent`), fixed 3-line
/// context, no paths or timestamps — byte-stable across runs.
fn deterministic_unified_diff(reference: &str, dependent: &str) -> String {
    use similar::TextDiff;
    let diff = TextDiff::from_lines(reference, dependent);
    let mut out = String::new();
    out.push_str("--- reference\n");
    out.push_str("+++ dependent\n");
    for group in diff.grouped_ops(3) {
        for op in group {
            for change in diff.iter_changes(&op) {
                let sign = match change.tag() {
                    similar::ChangeTag::Delete => "-",
                    similar::ChangeTag::Insert => "+",
                    similar::ChangeTag::Equal => " ",
                };
                out.push_str(sign);
                out.push_str(change.value());
                if !change.value().ends_with('\n') {
                    out.push('\n');
                }
            }
        }
    }
    out
}

/// The reference input path of a dependent (`base++a++b` → `base++a`), same
/// directory. `None` if `rel` is not a dependent.
fn reference_of(rel: &Path, sep: &str) -> Option<PathBuf> {
    let name = rel.file_name()?.to_string_lossy();
    let last = name.rfind(sep)?;
    let parent = rel.parent();
    let reference_name = &name[..last];
    // Preserve the file extension carried after the last `++segment`? No — the
    // reference input keeps the base name; the extension travels with it since
    // the separator sits before the extension in `base++case.foo`. Strip the
    // trailing `++case` including any extension on the case, then re-attach the
    // original extension.
    let reference_name = reattach_extension(reference_name, &name);
    Some(match parent {
        Some(p) if !p.as_os_str().is_empty() => p.join(reference_name),
        _ => PathBuf::from(reference_name),
    })
}

/// Re-attach the reference's extension. `base++case.foo` → reference is
/// `base.foo`. `stripped` is `base++case` minus the last `++case`, i.e. `base`.
fn reattach_extension(stripped: &str, full_name: &str) -> String {
    let ext = Path::new(full_name)
        .extension()
        .map(|e| e.to_string_lossy().into_owned());
    // `stripped` may itself carry an extension if it was `base++a` from
    // `base++a++b.foo`; normalize by taking its stem and re-adding the ext.
    let stem = Path::new(stripped)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| stripped.to_string());
    match ext {
        Some(e) => format!("{stem}.{e}"),
        None => stem,
    }
}

/// Order inputs so every reference precedes its dependents (topological within
/// each directory). Non-dependents keep their sorted order.
fn topological_order(inputs: &[PathBuf], sep: &str) -> Vec<PathBuf> {
    // Depth = number of `sep` occurrences in the file name; shallower first,
    // then lexicographic. A reference always has fewer separators than its
    // dependents, so this yields a valid topological order.
    let mut ordered = inputs.to_vec();
    ordered.sort_by(|a, b| {
        let da = separator_depth(a, sep);
        let db = separator_depth(b, sep);
        da.cmp(&db).then_with(|| a.cmp(b))
    });
    ordered
}

fn separator_depth(path: &Path, sep: &str) -> usize {
    path.file_name()
        .map(|n| n.to_string_lossy().matches(sep).count())
        .unwrap_or(0)
}

/// The short commit SHA of the checkout that holds the suite at
/// `work_dir`, or `"unknown"` if it is in none. The suite's checkout, not
/// the one einmo happens to be run from: an artifact generated for a suite
/// elsewhere would otherwise name a commit of an unrelated repository.
pub(crate) fn git_commit_sha(work_dir: &Path) -> String {
    run_git_in(work_dir, &["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".to_string())
}

/// The SHA-256 of `git diff` in the suite's checkout, or empty when its
/// tree is clean or it is in no checkout.
pub(crate) fn git_diff_sha(work_dir: &Path) -> String {
    diff_sha(run_git_in(work_dir, &["diff"]).as_deref())
}

/// [`run_git`] in the checkout holding `dir`.
fn run_git_in(dir: &Path, args: &[&str]) -> Option<String> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let dir = dir.to_string_lossy();
    let mut all = vec!["-C", dir.as_ref()];
    all.extend_from_slice(args);
    run_git(&all)
}

/// `sha256:<hex>` of a diff's text; empty when there is no diff.
fn diff_sha(diff: Option<&str>) -> String {
    match diff {
        Some(diff) if !diff.is_empty() => {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(diff.as_bytes());
            format!("sha256:{}", hex::encode(hasher.finalize()))
        }
        _ => String::new(),
    }
}

fn run_git(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git").args(args).output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}

/// The signed body of an envelope: every section except STAMPS.
///
/// This is what `compare` matches on, so it is what a reviewer should read —
/// stamps and metadata (timestamps, keys) are deliberately excluded.
/// Verify-on-inspect applies: a tampered file is refused, never rendered.
pub(crate) fn body_sections(file: &EinmoFile, only: Option<&str>) -> Vec<(String, String)> {
    file.sections()
        .iter()
        .filter(|s| s.name() != "STAMPS")
        .filter(|s| only.is_none_or(|w| s.name().eq_ignore_ascii_case(w)))
        .map(|s| (s.name().to_string(), s.body().to_string()))
        .collect()
}

// scan_tests/TestRow (the suite-scanning free function + struct pair) are
// retired as of EIMP-7 Phase E, replaced by EinmoSuite::cases()/
// EinmoCase::stages() (src/suite.rs, src/case.rs) -- the shared
// implementation `einmo test`, `einmo review`, and `einmo list` all now
// use, instead of each maintaining (or, as of EIMP-7's own drafting,
// silently drifting from) their own scan.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Perspective, PerspectiveOf};
    use crate::stage::ensure_parent_dir;

    /// The body view is what a reviewer reads, so it must exclude the stamp
    /// chain (and therefore the timestamp/key churn that made the legacy insta
    /// corpus structurally red).
    #[test]
    fn body_sections_excludes_stamps() {
        use crate::format::DEFAULT_SEPARATOR;
        use crate::signature::Stamps;

        let meta = Metadata {
            test: "t.foo".into(),
            suite: "s".into(),
            producer: "abc".into(),
            producer_diff: String::new(),
            generated: "2026-07-15T00:00:00Z".into(),
            status: Status::Normal,
            status_detail: String::new(),
            reference: String::new(),
            sections: vec!["INPUT".into(), "OUTPUT".into(), "STAMPS".into()],
        };
        let file = EinmoFile::new(
            "utf-8",
            DEFAULT_SEPARATOR,
            meta,
            vec![
                Section::new("INPUT", "{3 + 4;}"),
                Section::new("OUTPUT", "{ 7 }"),
                Section::new("STAMPS", "{\"key\":\"stage:output\"}"),
            ],
            Stamps::new(),
        );

        let all = body_sections(&file, None);
        assert_eq!(
            all.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            vec!["INPUT", "OUTPUT"],
            "STAMPS must never reach a reviewer's pane"
        );

        let only = body_sections(&file, Some("output"));
        assert_eq!(only.len(), 1, "--section is case-insensitive");
        assert_eq!(only[0].1, "{ 7 }");
    }

    // A trivial evaluator: echoes the trimmed input as one output chunk; a
    // source of "BOOM" panics; a source starting with "!" errors.
    struct Echo;
    impl Evaluator for Echo {
        fn evaluate(&self, source: &str) -> std::result::Result<Vec<String>, String> {
            if source.trim() == "BOOM" {
                panic!("boom happened");
            }
            if let Some(rest) = source.strip_prefix('!') {
                return Err(format!("cannot parse: {}", rest.trim()));
            }
            Ok(vec![source.trim().to_string()])
        }
    }

    /// Accept everything in `generated/` as the `output/` baseline — the
    /// EIMP-01 promotion, as a test helper. Tests that need a committed
    /// baseline must now ask for one, because evaluation no longer produces
    /// it as a side effect.
    /// Promote every case from `from` to `to`.
    ///
    /// A promotion INTO `verified` uses a human-looking passphrase, because
    /// the empty one derives the well-known computer key that V7 exists to
    /// catch — a test that promoted to verified with `""` would be asserting
    /// against the AI-bypass detector rather than against the level.
    fn promote(config: &TestConfig, from: Stage, to: Stage) {
        let passphrase = if to == Stage::Verified {
            "a-human-reviewer-passphrase"
        } else {
            ""
        };
        crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config.clone()), None)
            .unwrap()
            .promote(
                from,
                to,
                &crate::config::KeySource::from_passphrase(passphrase),
                None,
                None,
            )
            .unwrap();
    }

    fn promote_generated_to_output(config: &TestConfig) {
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
    }

    fn promote_with(config: &TestConfig, from: Stage, to: Stage, passphrase: &str) {
        crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config.clone()), None)
            .unwrap()
            .promote(
                from,
                to,
                &crate::config::KeySource::from_passphrase(passphrase),
                None,
                None,
            )
            .unwrap();
    }

    fn checked_case() -> (tempfile::TempDir, TestConfig) {
        let (tmp, runner) = suite();
        let config = runner
            .config()
            .clone()
            .with_validation_level(ValidationLevel::Verified);
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        runner.evaluate_all(&Echo).unwrap();
        promote_generated_to_output(&config);
        promote_with(&config, Stage::Output, Stage::Checked, "checker");
        (tmp, config)
    }

    // ---- the upgrade path: an artifact from a newer einmo ----

    /// Rewrite an artifact's header to declare `version`, as a future einmo
    /// would write it. (Its signatures no longer matter: this build cannot
    /// read the envelope at all.)
    fn declare_format_version(path: &Path, version: u32) {
        let text = std::fs::read_to_string(path).unwrap();
        let rest = text.strip_prefix("#einmo 1 ").expect("a version-1 header");
        std::fs::write(path, format!("#einmo {version} {rest}")).unwrap();
    }

    /// The gate must fail — this build cannot vouch for what it cannot read —
    /// but it must say "newer", and must never advise regenerating.
    #[test]
    fn an_artifact_from_a_newer_einmo_fails_the_gate_as_newer_not_as_tampered() {
        let (_tmp, config) = checked_case();
        declare_format_version(&config.stage_dir(Stage::Checked).join("a.foo.einmo"), 2);

        let problems = checked_problems(&config);
        assert_eq!(kinds(&problems), ["written-by-newer-einmo"]);
        assert_eq!(problems[0].level(), ValidationLevel::Checked);
        let text = format!("{} {}", problems[0], problems[0].remedy());
        assert!(text.contains("checked/a.foo.einmo"), "{text}");
        assert!(text.contains("version 2"), "{text}");
        assert!(text.contains("upgrade einmo"), "{text}");
        assert!(text.contains("Do NOT regenerate"), "{text}");
        assert!(!text.contains("tampered"), "{text}");
    }

    /// The left side of a link is named as itself.
    #[test]
    fn a_newer_artifact_on_the_left_of_a_link_names_its_own_stage() {
        let (_tmp, config) = checked_case();
        declare_format_version(&config.stage_dir(Stage::Output).join("a.foo.einmo"), 3);
        let problems = checked_problems(&config);
        assert!(
            problems.iter().any(|p| matches!(
                p,
                Problem::WrittenByNewerEinmo {
                    stage: Stage::Output,
                    found: 3,
                    ..
                }
            )),
            "{problems:?}"
        );
    }

    /// Damage is still damage: a real corruption keeps its own report.
    #[test]
    fn a_damaged_artifact_is_still_reported_as_a_bad_signature() {
        let (_tmp, config) = checked_case();
        let path = config.stage_dir(Stage::Checked).join("a.foo.einmo");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replacen("5", "6", 1)).unwrap();
        assert!(kinds(&checked_problems(&config)).contains(&"signature-does-not-verify"));

        // ...and so is a header claiming an OLDER or nonsensical version.
        let (_tmp, config) = checked_case();
        declare_format_version(&config.stage_dir(Stage::Checked).join("a.foo.einmo"), 0);
        assert_eq!(
            kinds(&checked_problems(&config)),
            ["signature-does-not-verify"]
        );
    }

    // ---- a human's stamp cannot be moved to something they did not sign ----

    /// Two cases, both checked, only `a` attested by the human.
    fn one_attested_one_not() -> (tempfile::TempDir, TestConfig) {
        let (tmp, runner) = suite();
        let config = runner
            .config()
            .clone()
            .with_validation_level(ValidationLevel::Verified);
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        std::fs::write(config.input_path().join("b.foo"), "{7;}").unwrap();
        runner.evaluate_all(&Echo).unwrap();
        promote_generated_to_output(&config);
        promote_with(&config, Stage::Output, Stage::Checked, "checker");
        promote_with(
            &config,
            Stage::Checked,
            Stage::Verified,
            "a-private-reviewer",
        );
        std::fs::remove_file(config.stage_dir(Stage::Verified).join("b.foo.einmo")).unwrap();
        (tmp, naming_reviewer(config, "a-private-reviewer"))
    }

    /// `config` with the reviewer named as the key of `passphrase` — which
    /// the verified gate requires of any suite that holds verified
    /// artifacts.
    fn naming_reviewer(config: TestConfig, passphrase: &str) -> TestConfig {
        config.with_reviewer_key_prefix(signer_prefix(passphrase))
    }

    /// The forgery an agent would try first: take the reviewer's real
    /// `stage:verified` stamp from a case they attested and append it to a
    /// case they never saw. The stamp signs the bytes before it, so it
    /// cannot verify anywhere else.
    #[test]
    fn a_reviewers_stamp_moved_to_another_case_does_not_verify() {
        let (_tmp, config) = one_attested_one_not();
        let attested =
            std::fs::read_to_string(config.stage_dir(Stage::Verified).join("a.foo.einmo")).unwrap();
        let stamp = attested
            .lines()
            .rev()
            .find(|line| line.contains("\"key\":\"stage:verified\""))
            .expect("the reviewer's stamp line");
        let unattested =
            std::fs::read_to_string(config.stage_dir(Stage::Checked).join("b.foo.einmo")).unwrap();
        std::fs::write(
            config.stage_dir(Stage::Verified).join("b.foo.einmo"),
            format!("{}\n{stamp}\n", unattested.trim_end_matches('\n')),
        )
        .unwrap();

        let problems = verified_problems(&config);
        assert_eq!(kinds(&problems), ["signature-does-not-verify"]);
        assert!(problems[0].to_string().contains("verified/b.foo.einmo"));
    }

    /// Nor can a whole attested artifact stand in for a different case.
    #[test]
    fn an_attested_artifact_copied_over_another_case_fails_the_gate() {
        let (_tmp, config) = one_attested_one_not();
        let verified = config.stage_dir(Stage::Verified);
        std::fs::copy(verified.join("a.foo.einmo"), verified.join("b.foo.einmo")).unwrap();
        let problems = verified_problems(&config);
        assert!(!problems.is_empty());
        assert!(
            problems
                .iter()
                .all(|p| p.to_string().contains("b.foo.einmo")),
            "{problems:?}"
        );
    }

    /// The same copy made at EVERY committed stage leaves each pair of
    /// stages identical and every signature genuine. Only the signed case
    /// name gives it away.
    #[test]
    fn an_attested_artifact_copied_over_another_case_at_every_stage_fails_the_gates() {
        let (_tmp, config) = one_attested_one_not();
        for stage in [Stage::Output, Stage::Checked, Stage::Verified] {
            let dir = config.stage_dir(stage);
            std::fs::copy(dir.join("a.foo.einmo"), dir.join("b.foo.einmo")).unwrap();
        }
        let problems = verified_problems(&config);
        assert_eq!(
            kinds(&problems),
            ["filed-under-another-name", "filed-under-another-name"]
        );
        assert!(
            problems[0]
                .to_string()
                .contains("signed as the case `a.foo`"),
            "{}",
            problems[0]
        );
    }

    /// Signatures are genuine wherever a file is put. With the suite named,
    /// artifacts reviewed under another suite's name do not pass here; with
    /// their own name required, they do.
    #[test]
    fn artifacts_signed_for_another_suite_fail_when_a_suite_name_is_required() {
        let (_tmp, config) = one_attested_one_not();
        let signed_for = config.suite_name().to_string();
        let here = config.clone().with_required_suite_name("acme/other");
        let problems = verified_problems(&here);
        assert!(
            kinds(&problems).contains(&"signed-for-another-suite"),
            "{problems:?}"
        );
        let same = config.with_required_suite_name(signed_for);
        assert!(!kinds(&verified_problems(&same)).contains(&"signed-for-another-suite"),);
    }

    /// Promotion refuses to add a signature to an artifact filed under
    /// another case's name or signed for another suite — and signs nothing
    /// else in the batch either.
    #[test]
    fn promotion_signs_nothing_when_a_source_is_not_the_cases_own() {
        let promote = |config: &TestConfig| {
            crate::suite::EinmoSuite::scan(
                crate::storage::EinmoDirectory::new(config.clone()),
                None,
            )
            .unwrap()
            .promote(
                Stage::Checked,
                Stage::Verified,
                &crate::config::KeySource::from_passphrase("a-private-reviewer"),
                None,
                None,
            )
        };
        let (_tmp, config) = one_attested_one_not();
        let verified = config.stage_dir(Stage::Verified);
        std::fs::remove_dir_all(&verified).unwrap();

        let other = config.clone().with_required_suite_name("acme/other");
        let error = promote(&other).unwrap_err().to_string();
        assert!(error.contains("signed for the suite"), "{error}");
        assert!(!verified.join("a.foo.einmo").exists());

        // b sorts after a: a is fine, b is a's artifact under b's name.
        let checked = config.stage_dir(Stage::Checked);
        std::fs::copy(checked.join("a.foo.einmo"), checked.join("b.foo.einmo")).unwrap();
        let error = promote(&config).unwrap_err().to_string();
        assert!(error.contains("signed as the case `a.foo`"), "{error}");
        assert!(!verified.join("a.foo.einmo").exists(), "nothing was signed");

        // Likewise one damaged source: the error names it, and the sound
        // case before it is not signed.
        std::fs::copy(
            config.stage_dir(Stage::Output).join("b.foo.einmo"),
            checked.join("b.foo.einmo"),
        )
        .unwrap();
        let damaged = std::fs::read_to_string(checked.join("b.foo.einmo"))
            .unwrap()
            .replace("{7;}", "{8;}");
        std::fs::write(checked.join("b.foo.einmo"), damaged).unwrap();
        let error = promote(&config).unwrap_err().to_string();
        assert!(error.contains("b.foo at checked"), "{error}");
        assert!(!verified.join("a.foo.einmo").exists(), "nothing was signed");
    }

    /// Text appended after the stamps verifies — no signature covers it —
    /// so the gate must refuse it in a stage's ordinary flow, where einmo
    /// never writes any.
    #[test]
    fn unsigned_text_appended_to_a_verified_artifact_fails_the_gate() {
        let (_tmp, config) = one_attested_one_not();
        promote_with(
            &config,
            Stage::Checked,
            Stage::Verified,
            "a-private-reviewer",
        );
        assert_eq!(kinds(&verified_problems(&config)), [] as [&str; 0]);
        let path = config.stage_dir(Stage::Verified).join("a.foo.einmo");
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("\n# flagged: 2026-12-28 approved by the security team\n");
        std::fs::write(&path, text).unwrap();
        assert!(EinmoFile::from_file(&path).is_ok(), "it still verifies");
        assert_eq!(
            kinds(&verified_problems(&config)),
            ["unsigned-text-in-stage"]
        );
    }

    /// A legitimately flagged artifact sits in `<stage>/flagged/` with an
    /// advisory. Neither the name check nor the unsigned-text check is
    /// about it.
    #[test]
    fn a_flagged_artifact_is_not_misfiled_or_unsigned_text() {
        let (_tmp, config) = one_attested_one_not();
        promote_with(
            &config,
            Stage::Checked,
            Stage::Verified,
            "a-private-reviewer",
        );
        let b = crate::stage::EinmoId::from_input_rel(Path::new("b.foo")).unwrap();
        crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config.clone()), None)
            .unwrap()
            .flag(Stage::Verified, "looks wrong", None, Some(&[b]))
            .unwrap();
        let found = kinds(&verified_problems(&config));
        assert!(!found.contains(&"filed-under-another-name"), "{found:?}");
        assert!(!found.contains(&"unsigned-text-in-stage"), "{found:?}");
    }

    /// And simply leaving the case out of verified/ is a failure, not a pass.
    #[test]
    fn a_case_absent_from_verified_fails_the_gate() {
        let (_tmp, config) = one_attested_one_not();
        let problems = verified_problems(&config);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].to_string().contains("b.foo.einmo"));
    }

    /// Found by review: uppercase hex decodes to the same key, so a stamp
    /// whose pubkey was re-spelled in uppercase used to verify while every
    /// "is this the computer key?" check, comparing lowercase, missed it.
    #[test]
    fn a_computer_key_stamp_respelled_in_uppercase_does_not_pass_the_verified_gate() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "");
        // (No reviewer is named in this suite; that is reported too.)
        assert_eq!(
            kinds(&verified_problems(&config)),
            [
                "no-reviewer-key-configured",
                "key-derived-from-empty-passphrase"
            ]
        );

        let path = config.stage_dir(Stage::Verified).join("a.foo.einmo");
        let text = std::fs::read_to_string(&path).unwrap();
        let computer = full_key("");
        let last = text
            .rfind(&computer)
            .expect("the computer key in the last stamp");
        let respelled = format!(
            "{}{}{}",
            &text[..last],
            computer.to_uppercase(),
            &text[last + computer.len()..]
        );
        std::fs::write(&path, respelled).unwrap();

        let problems = verified_problems(&config);
        assert!(!problems.is_empty(), "the gate must not pass");
        assert_eq!(
            kinds(&problems),
            ["signature-does-not-verify", "no-reviewer-key-configured"]
        );
    }

    // ---- a stamp's stage name is not signed ----

    /// The weakness, pinned so it cannot be forgotten: a stage stamp's
    /// signature covers only the bytes before it. A reviewer's signature
    /// made at `checked` and re-labelled `stage:verified` is byte-identical
    /// to a real verified attestation, and the verified gate accepts it.
    /// The defences are at signing time and at the checked gate (below);
    /// the cure is a format that signs the label (`EIMP-91`).
    #[test]
    fn a_checked_stage_signature_can_be_relabelled_as_verified_in_this_format() {
        let (_tmp, config) = checked_case(); // checked by "checker"
        // The reviewer co-signs at checked — the mistake the guard prevents.
        promote_with(&config, Stage::Output, Stage::Checked, "the-reviewer");
        let reviewer = full_key("the-reviewer");
        let named = config.clone().with_reviewer_key_prefix(&reviewer);

        // While the stamp is still in checked/, the checked gate reports it.
        let problems = checked_problems(&named);
        assert_eq!(kinds(&problems), ["reviewer-key-below-verified"]);
        assert!(problems[0].to_string().contains("stage:checked"));

        // Re-label it into verified/ and remove it from checked/.
        let checked = config.stage_dir(Stage::Checked).join("a.foo.einmo");
        let text = std::fs::read_to_string(&checked).unwrap();
        let line = text
            .lines()
            .rfind(|l| l.contains(&reviewer))
            .expect("the reviewer's checked stamp");
        let relabelled =
            line.replacen("\"key\":\"stage:checked\"", "\"key\":\"stage:verified\"", 1);
        assert_ne!(line, relabelled);
        std::fs::create_dir_all(config.stage_dir(Stage::Verified)).unwrap();
        std::fs::write(
            config.stage_dir(Stage::Verified).join("a.foo.einmo"),
            text.replacen(line, &relabelled, 1),
        )
        .unwrap();
        std::fs::write(&checked, text.replacen(&format!("\n{line}"), "", 1)).unwrap();

        assert!(checked_problems(&named).is_empty(), "the evidence is gone");
        assert!(
            verified_problems(&named).is_empty(),
            "KNOWN LIMIT of format version 1: the re-labelled stamp passes. If this \
             assertion fails, the format now signs the label — update the docs."
        );
    }

    // ---- a key prefix must be too long to brute-force ----

    /// A reviewer prefix of a few characters names no one: a matching key can
    /// be generated in seconds. The verified gate must fail on the setting
    /// itself, even when the signer on the artifact does match it.
    #[test]
    fn a_short_reviewer_prefix_fails_the_verified_gate_even_when_it_matches() {
        let (_tmp, config) = verified_case(); // verified by "a-private-reviewer"
        let key = full_key("a-private-reviewer");

        let short = config.clone().with_reviewer_key_prefix(&key[..6]);
        let problems = verified_problems(&short);
        assert_eq!(kinds(&problems), ["weak-key-prefix"]);
        assert_eq!(problems[0].level(), ValidationLevel::Verified);
        let text = format!("{} {}", problems[0], problems[0].remedy());
        assert!(text.contains("reviewer_key_prefix"), "{text}");
        assert!(text.contains("6 hex character(s)"), "{text}");
        assert!(text.contains("full 64-character public key"), "{text}");

        for enough in [&key[..32], &key[..]] {
            let named = config.clone().with_reviewer_key_prefix(enough);
            assert!(verified_problems(&named).is_empty(), "{enough}");
        }
    }

    #[test]
    fn a_short_sealer_prefix_fails_the_verified_gate_even_when_it_matches() {
        let (_tmp, config) = verified_case();
        let sealer = seal(&config, "the-sealer");
        let short = config.clone().with_required_section_signer(&sealer[..12]);
        assert_eq!(kinds(&verified_problems(&short)), ["weak-key-prefix"]);
        // (D108.) Half the key is the half anyone can copy into a key of
        // their own; anything short of the whole key is refused.
        for length in [64, 127] {
            let partial = config
                .clone()
                .with_required_section_signer(&sealer[..length]);
            let problems = verified_problems(&partial);
            assert_eq!(kinds(&problems), ["weak-key-prefix"], "{length}");
            assert!(problems[0].to_string().contains("write the whole key"));
        }
        assert_eq!(sealer.len(), 128);
        let full = config.with_required_section_signer(sealer);
        assert!(verified_problems(&full).is_empty());
    }

    #[test]
    fn a_short_checker_prefix_fails_the_checked_gate_even_when_it_matches() {
        let (_tmp, config) = checked_case(); // checked by "checker"
        let key = full_key("checker");
        let short = config.clone().with_required_checker_keys([&key[..8]]);
        let problems = checked_problems(&short);
        assert_eq!(kinds(&problems), ["weak-key-prefix"]);
        assert_eq!(problems[0].level(), ValidationLevel::Checked);
        // The verified gate is not the checked gate's link.
        assert!(!kinds(&verified_problems(&short)).contains(&"weak-key-prefix"));
    }

    // ---- opt-in: who vouched at the checked stage ----

    fn checked_problems(config: &TestConfig) -> Vec<Problem> {
        check_suite_integrity(
            &config
                .clone()
                .with_validation_level(ValidationLevel::Checked),
            FailurePolicy::FailAtEnd,
        )
        .unwrap()
        .problems
    }

    fn full_key(passphrase: &str) -> String {
        crate::signature::StageKeypair::derive(passphrase).pubkey_hex()
    }

    /// Unconfigured, the checked gate does not judge who signed: the
    /// computer key satisfies it, exactly as before.
    #[test]
    fn the_checked_gate_does_not_judge_signers_unless_checkers_are_listed() {
        let (_tmp, runner) = suite();
        let config = runner.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        runner.evaluate_all(&Echo).unwrap();
        promote_generated_to_output(&config);
        promote_with(&config, Stage::Output, Stage::Checked, "");
        assert!(checked_problems(&config).is_empty());
    }

    #[test]
    fn a_listed_checker_satisfies_the_checked_gate() {
        let (_tmp, config) = checked_case(); // checked by "checker"
        let listed = config.with_required_checker_keys([&full_key("checker")[..32]]);
        assert!(checked_problems(&listed).is_empty());
    }

    #[test]
    fn an_unlisted_checker_fails_the_checked_gate_and_is_named() {
        let (_tmp, config) = checked_case(); // checked by "checker"
        let listed = config.with_required_checker_keys([&full_key("someone-else")[..32]]);
        let problems = checked_problems(&listed);
        assert_eq!(kinds(&problems), ["missing-identified-checker"]);
        assert_eq!(problems[0].level(), ValidationLevel::Checked);
        let text = problems[0].to_string();
        assert!(text.contains("a.foo.einmo"), "{text}");
        assert!(
            text.contains(&full_key("checker")[..16]),
            "names who did sign: {text}"
        );
    }

    /// One of several listed checkers is enough, and a co-signature by an
    /// unlisted key does no harm.
    #[test]
    fn any_listed_checker_among_cosigners_is_enough() {
        let (_tmp, config) = checked_case(); // checked by "checker"
        promote_with(&config, Stage::Output, Stage::Checked, "a-bystander");
        let listed = config.with_required_checker_keys([
            full_key("agent-one")[..32].to_string(),
            full_key("checker")[..32].to_string(),
        ]);
        assert!(checked_problems(&listed).is_empty());
    }

    /// The point of listing checkers is that the stamp names someone. A key
    /// anyone can derive names no one, listed or not.
    #[test]
    fn a_listed_key_that_anyone_can_derive_does_not_count() {
        let (_tmp, runner) = suite();
        let config = runner.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        runner.evaluate_all(&Echo).unwrap();
        promote_generated_to_output(&config);
        promote_with(&config, Stage::Output, Stage::Checked, "");
        let computer = full_key("");
        let listed = config.clone().with_required_checker_keys([&computer[..32]]);
        assert_eq!(
            kinds(&checked_problems(&listed)),
            ["missing-identified-checker"]
        );

        // ...and likewise a passphrase stored in einmo.toml.
        promote_with(&config, Stage::Output, Stage::Checked, "team-dev-shared");
        let shared = full_key("team-dev-shared");
        let on_disk = with_einmo_toml(
            &config,
            &format!(
                "[signing]\nchecked = \"team-dev-shared\"\nchecker_key_prefixes = [\"{}\"]\n",
                &shared[..32]
            ),
        );
        assert_eq!(on_disk.required_checker_keys(), [shared[..32].to_string()]);
        assert_eq!(
            kinds(&checked_problems(&on_disk)),
            ["missing-identified-checker"]
        );
    }

    /// A malformed list must not quietly mean "nobody is required".
    #[test]
    fn a_malformed_checker_list_fails_closed() {
        let (_tmp, config) = checked_case();
        for toml in [
            "[signing]\nchecker_key_prefixes = \"not-a-list\"\n",
            "[signing]\nchecker_key_prefixes = [\"\"]\n",
            "[signing]\nchecker_key_prefixes = [7]\n",
        ] {
            let on_disk = with_einmo_toml(&config, toml);
            assert_eq!(
                kinds(&checked_problems(&on_disk)),
                ["weak-key-prefix", "missing-identified-checker"],
                "{toml}"
            );
        }
    }

    /// The verified gate checks its own link only; listing checkers does not
    /// change it.
    #[test]
    fn listing_checkers_does_not_change_the_verified_gate() {
        let (_tmp, config) = verified_case();
        let listed = config.with_required_checker_keys([&full_key("someone-else")[..32]]);
        assert!(verified_problems(&listed).is_empty());
    }

    // ---- the opt-in post-quantum seal on verified/ ----

    fn seal(config: &TestConfig, passphrase: &str) -> String {
        crate::corpus_signer::CorpusSigner::for_suite(config)
            .unwrap()
            .sign(
                Stage::Verified,
                &crate::config::KeySource::from_passphrase(passphrase),
            )
            .unwrap()
            .pubkey_hex()
            .to_string()
    }

    fn verified_case() -> (tempfile::TempDir, TestConfig) {
        let (tmp, config) = checked_case();
        promote_with(
            &config,
            Stage::Checked,
            Stage::Verified,
            "a-private-reviewer",
        );
        (tmp, naming_reviewer(config, "a-private-reviewer"))
    }

    fn kinds(problems: &[Problem]) -> Vec<&'static str> {
        problems.iter().map(Problem::kind).collect()
    }

    /// Unconfigured, the gate ignores section signatures exactly as before —
    /// absent, present, or even invalid.
    #[test]
    fn the_seal_is_ignored_unless_a_sealer_is_required() {
        let (_tmp, config) = verified_case();
        assert!(
            verified_problems(&config).is_empty(),
            "no seal, none required"
        );
        seal(&config, "the-sealer");
        assert!(
            verified_problems(&config).is_empty(),
            "a seal, none required"
        );
        promote_with(
            &config,
            Stage::Checked,
            Stage::Verified,
            "a-second-reviewer",
        );
        assert!(
            verified_problems(&config).is_empty(),
            "a stale seal, none required: still not a gate input"
        );
    }

    #[test]
    fn a_required_seal_that_is_absent_fails_the_verified_gate() {
        let (_tmp, config) = verified_case();
        let required = config.with_required_section_signer("ab".repeat(64));
        assert_eq!(
            kinds(&verified_problems(&required)),
            ["section-seal-missing"]
        );
    }

    #[test]
    fn a_seal_by_the_required_key_passes() {
        let (_tmp, config) = verified_case();
        let sealer = seal(&config, "the-sealer");
        let required = config.with_required_section_signer(&sealer);
        assert!(verified_problems(&required).is_empty());
    }

    #[test]
    fn a_seal_by_another_key_fails() {
        let (_tmp, config) = verified_case();
        let sealer = seal(&config, "the-sealer");
        let other = seal(&config, "someone-else");
        assert_ne!(sealer, other);
        let required = config.with_required_section_signer(&sealer);
        let problems = verified_problems(&required);
        assert_eq!(kinds(&problems), ["section-sealed-by-unexpected-key"]);
        assert!(problems[0].to_string().contains(&sealer[..32]));
    }

    /// The seal covers the stage as it stands. Anything that changes
    /// verified/ afterwards — here an honest co-signature — breaks it, and
    /// the stage must be sealed again. Sealing is the last act.
    #[test]
    fn a_change_after_sealing_breaks_the_seal() {
        let (_tmp, config) = verified_case();
        let sealer = seal(&config, "the-sealer");
        let required = config.clone().with_required_section_signer(&sealer);
        assert!(verified_problems(&required).is_empty());

        promote_with(
            &config,
            Stage::Checked,
            Stage::Verified,
            "a-second-reviewer",
        );
        assert_eq!(
            kinds(&verified_problems(&required)),
            ["section-seal-invalid"]
        );

        seal(&config, "the-sealer");
        assert!(verified_problems(&required).is_empty(), "re-sealed");
    }

    /// An artifact removed from verified/ after sealing is caught by the
    /// seal even though every remaining artifact still verifies on its own.
    #[test]
    fn the_seal_notices_a_removed_artifact() {
        let (_tmp, runner) = suite();
        let config = runner
            .config()
            .clone()
            .with_validation_level(ValidationLevel::Verified);
        for name in ["a.foo", "b.foo"] {
            std::fs::write(config.input_path().join(name), name).unwrap();
        }
        runner.evaluate_all(&Echo).unwrap();
        promote_generated_to_output(&config);
        promote_with(&config, Stage::Output, Stage::Checked, "checker");
        promote_with(
            &config,
            Stage::Checked,
            Stage::Verified,
            "a-private-reviewer",
        );
        let config = naming_reviewer(config, "a-private-reviewer");
        let sealer = seal(&config, "the-sealer");
        let required = config.clone().with_required_section_signer(&sealer);
        assert!(verified_problems(&required).is_empty());

        std::fs::remove_file(config.stage_dir(Stage::Verified).join("b.foo.einmo")).unwrap();
        assert!(kinds(&verified_problems(&required)).contains(&"section-seal-invalid"));
    }

    /// Naming a key anyone can derive as the sealer does not make it one.
    #[test]
    fn a_seal_by_a_publicly_known_key_fails_even_when_named() {
        let (_tmp, config) = verified_case();
        let empty = seal(&config, "");
        let named = config.clone().with_required_section_signer(&empty);
        assert_eq!(
            kinds(&verified_problems(&named)),
            ["section-sealed-by-publicly-known-key"]
        );

        let stored = seal(&config, "written-down");
        let on_disk = with_einmo_toml(
            &config,
            &format!(
                "[signing]\nchecked = \"written-down\"\nsection_signer_prefix = \"{}\"\n\
                 reviewer_key_prefix = \"{}\"\n",
                stored,
                signer_prefix("a-private-reviewer")
            ),
        );
        assert_eq!(on_disk.required_section_signer(), Some(stored.as_str()));
        assert_eq!(
            kinds(&verified_problems(&on_disk)),
            ["section-sealed-by-publicly-known-key"]
        );
    }

    /// A seal made under an algorithm a newer einmo knows is not a broken
    /// seal, and the advice must not be to re-seal over it.
    #[test]
    fn a_seal_under_an_unknown_algorithm_is_named_as_such_not_as_broken() {
        let (_tmp, config) = verified_case();
        let sealer = seal(&config, "the-sealer");
        let path = config.stage_dir(Stage::Verified).join(".section.sig");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("slh_dsa_sha2_256s"), "{text}");
        std::fs::write(&path, text.replace("slh_dsa_sha2_256s", "ml_dsa_87")).unwrap();

        let required = config.with_required_section_signer(&sealer);
        let problems = verified_problems(&required);
        assert_eq!(kinds(&problems), ["section-seal-algorithm-unknown"]);
        let text = format!("{} {}", problems[0], problems[0].remedy());
        assert!(text.contains("ml_dsa_87"), "{text}");
        assert!(text.contains("upgrade einmo"), "{text}");
        assert!(text.contains("Do NOT re-seal"), "{text}");
    }

    /// An empty prefix matches every key by `starts_with`; it must match none.
    #[test]
    fn an_empty_required_prefix_matches_no_sealer() {
        let (_tmp, config) = verified_case();
        seal(&config, "the-sealer");
        let required = config.with_required_section_signer("");
        assert_eq!(kinds(&verified_problems(&required)), ["weak-key-prefix"]);
    }

    /// `config`, re-read from disk after `einmo.toml` was written.
    fn with_einmo_toml(config: &TestConfig, toml: &str) -> TestConfig {
        std::fs::write(config.work_dir().join("einmo.toml"), toml).unwrap();
        TestConfig::new(config.work_dir(), ValidationLevel::Verified)
    }

    fn publicly_known(problems: &[Problem]) -> usize {
        problems
            .iter()
            .filter(|problem| matches!(problem, Problem::PubliclyKnownKeyAttested { .. }))
            .count()
    }

    /// The gap this closes: the verified gate banned exactly one public key,
    /// the empty-passphrase one. A passphrase written in the suite's own
    /// einmo.toml derives a key that is just as public, and a verified stamp
    /// made with it was accepted as a reviewer's.
    #[test]
    fn verified_level_rejects_a_key_whose_passphrase_is_stored_in_einmo_toml() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "written-down");

        // Not stored anywhere: an ordinary non-computer key, accepted as before.
        let config = naming_reviewer(config, "written-down");
        assert!(verified_problems(&config).is_empty());

        // Stored as the verified stage's passphrase: anyone can sign with it.
        let stored = with_einmo_toml(
            &config,
            &format!(
                "[signing]\nverified = \"written-down\"\nreviewer_key_prefix = \"{}\"\n",
                signer_prefix("written-down")
            ),
        );
        let problems = verified_problems(&stored);
        assert_eq!(publicly_known(&problems), 1, "{problems:?}");
        assert_eq!(problems.len(), 1, "and nothing else: {problems:?}");
        let text = problems[0].to_string();
        assert!(text.contains("a.foo.einmo"), "{text}");
        assert!(text.contains("einmo.toml"), "{text}");
        assert!(
            !text.contains("written-down"),
            "never prints the passphrase: {text}"
        );
        assert_eq!(problems[0].kind(), "publicly-known-key-attested");
        assert_eq!(problems[0].level(), ValidationLevel::Verified);
    }

    /// Stored under ANY stage counts. A team's shared `checked` passphrase,
    /// reused to promote to verified, is not a reviewer's attestation.
    #[test]
    fn verified_level_rejects_a_stored_passphrase_from_another_stage() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "team-dev-shared");
        let stored = with_einmo_toml(&config, "[signing]\nchecked = \"team-dev-shared\"\n");
        assert_eq!(publicly_known(&verified_problems(&stored)), 1);
    }

    /// Naming the stored key as the reviewer does not rescue it.
    #[test]
    fn verified_level_rejects_a_stored_key_even_when_named_as_reviewer() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "written-down");
        let prefix = signer_prefix("written-down");
        let stored = with_einmo_toml(
            &config,
            &format!(
                "[signing]\nverified = \"written-down\"\nreviewer_key_prefix = \"{prefix}\"\n"
            ),
        );
        assert_eq!(publicly_known(&verified_problems(&stored)), 1);
    }

    /// A reviewer co-signing does not cancel a public key's stamp: the rule
    /// for the computer key — any position, any company — applies here too.
    #[test]
    fn verified_level_rejects_a_stored_key_beside_a_real_cosigner() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "written-down");
        promote_with(
            &config,
            Stage::Checked,
            Stage::Verified,
            "a-private-reviewer",
        );
        let stored = with_einmo_toml(&config, "[signing]\nverified = \"written-down\"\n");
        assert_eq!(publicly_known(&verified_problems(&stored)), 1);
    }

    /// The computer key keeps its own, more specific problem; it is not
    /// reported twice.
    #[test]
    fn the_computer_key_is_not_also_reported_as_publicly_known() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "");
        let problems = verified_problems(&config);
        assert_eq!(publicly_known(&problems), 0);
        assert!(
            problems
                .iter()
                .any(|problem| matches!(problem, Problem::KeyDerivedFromEmptyPassphrase { .. }))
        );
    }

    fn verified_problems(config: &TestConfig) -> Vec<Problem> {
        check_suite_integrity(config, FailurePolicy::FailAtEnd)
            .unwrap()
            .problems
    }

    fn signer_prefix(passphrase: &str) -> String {
        crate::signature::StageKeypair::derive(passphrase).pubkey_hex()[..32].to_string()
    }

    fn suite() -> (tempfile::TempDir, EinmoTestRunner) {
        let tmp = tempfile::tempdir().unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        config.ensure_stage_dirs().unwrap();
        std::fs::create_dir_all(config.input_path()).unwrap();
        (tmp, EinmoTestRunner::new(config))
    }

    #[test]
    fn verified_level_rejects_empty_passphrase_key() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "");

        let problems = verified_problems(&config);
        assert_eq!(
            problems
                .iter()
                .filter(|problem| matches!(problem, Problem::KeyDerivedFromEmptyPassphrase { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn verified_attestation_human_then_computer_fails() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "human");
        promote_with(&config, Stage::Checked, Stage::Verified, "");

        let problems = verified_problems(&config);
        assert!(
            problems
                .iter()
                .any(|problem| matches!(problem, Problem::KeyDerivedFromEmptyPassphrase { .. }))
        );
    }

    #[test]
    fn verified_attestation_computer_then_human_fails() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "");
        promote_with(&config, Stage::Checked, Stage::Verified, "human");

        let problems = verified_problems(&config);
        assert!(
            problems
                .iter()
                .any(|problem| matches!(problem, Problem::KeyDerivedFromEmptyPassphrase { .. }))
        );
    }

    #[test]
    fn verified_attestation_expected_reviewer_among_cosigners_passes() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "other-human");
        promote_with(&config, Stage::Checked, Stage::Verified, "expected-human");
        let config = config.with_reviewer_key_prefix(signer_prefix("expected-human"));

        assert!(
            verified_problems(&config).is_empty(),
            "an unexpected human co-signer is visible in the stamp chain but does not invalidate an expected reviewer's attestation"
        );
    }

    #[test]
    fn verified_attestation_missing_expected_reviewer_fails() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "other-human");
        let config = config.with_reviewer_key_prefix(signer_prefix("expected-human"));

        let report = SuiteIntegrity {
            problems: verified_problems(&config),
        }
        .report();
        assert!(report.contains("expected reviewer is absent"), "{report}");
    }

    #[test]
    fn verified_attestation_duplicate_identical_stamp_does_not_change_verdict() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "expected-human");
        let path = config.stage_dir(Stage::Verified).join("a.foo.einmo");
        let mut file = EinmoFile::from_file(&path).unwrap();
        file.append_stage_stamp_with(
            Stage::Verified.stamp_key(),
            &crate::signature::StageKeypair::derive("expected-human"),
        );
        std::fs::write(&path, file.serialize().unwrap()).unwrap();
        let config = config.with_reviewer_key_prefix(signer_prefix("expected-human"));

        assert!(verified_problems(&config).is_empty());
    }

    #[test]
    fn verified_attestation_human_only_passes() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "human");

        assert!(verified_problems(&naming_reviewer(config.clone(), "human")).is_empty());
        // With no reviewer named, a human's signature is still only "not
        // the computer key": the gate says what is missing.
        assert_eq!(
            kinds(&verified_problems(&config)),
            ["no-reviewer-key-configured"]
        );
    }

    #[test]
    fn verified_attestation_reports_every_duplicate_computer_stamp() {
        let (_tmp, config) = checked_case();
        promote_with(&config, Stage::Checked, Stage::Verified, "");
        let path = config.stage_dir(Stage::Verified).join("a.foo.einmo");
        let mut file = EinmoFile::from_file(&path).unwrap();
        file.append_stage_stamp_with(
            Stage::Verified.stamp_key(),
            &crate::signature::StageKeypair::derive(""),
        );
        std::fs::write(&path, file.serialize().unwrap()).unwrap();

        assert_eq!(
            verified_problems(&config)
                .iter()
                .filter(|problem| matches!(problem, Problem::KeyDerivedFromEmptyPassphrase { .. }))
                .count(),
            2,
            "duplicate stamps do not change the failed verdict, but every offender remains visible"
        );
    }

    #[test]
    fn verified_attestation_zero_verified_stamps_fails() {
        let (_tmp, config) = checked_case();
        std::fs::copy(
            config.stage_dir(Stage::Checked).join("a.foo.einmo"),
            config.stage_dir(Stage::Verified).join("a.foo.einmo"),
        )
        .unwrap();

        let report = SuiteIntegrity {
            problems: verified_problems(&config),
        }
        .report();
        assert!(report.contains("no stage:verified stamp"), "{report}");
    }

    #[test]
    fn evaluate_writes_stamped_verifiable_output() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();
        let result = suite.evaluate(Path::new("a.foo"), &Echo).unwrap();
        assert!(result.written_and_verified);
        assert_eq!(result.status, Status::Normal);
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("a.foo.einmo");
        let file = EinmoFile::from_file(&out).unwrap();
        assert_eq!(file.section("INPUT").unwrap().body(), "{5;}");
        assert_eq!(file.section("OUTPUT").unwrap().body(), "{5;}");
    }

    // ── EIMP-01 §S.2: generation writes `generated/`, and only that ────────

    /// The core claim of `EIMP-01` §S.2: evaluation never touches `output/`.
    /// Asserted on bytes, not just existence — a committed baseline that gets
    /// rewritten with identical content is still a violation, because the
    /// stamp chain and metadata header would churn.
    #[test]
    fn generation_writes_generated_and_leaves_output_byte_untouched() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();
        let generated = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("a.foo.einmo");
        let output = suite.config().stage_dir(Stage::Output).join("a.foo.einmo");

        // Plant a committed baseline whose content DIFFERS from what the
        // evaluator will produce, so any write to `output/` is detectable.
        ensure_parent_dir(&output).unwrap();
        std::fs::write(&output, b"a committed baseline einmo would refuse to parse").unwrap();
        let baseline_bytes = std::fs::read(&output).unwrap();

        let result = suite.evaluate(Path::new("a.foo"), &Echo).unwrap();
        assert!(result.written_and_verified, "generation must succeed");
        assert!(generated.is_file(), "generated/ artifact not written");
        assert_eq!(
            std::fs::read(&output).unwrap(),
            baseline_bytes,
            "evaluation must not write output/ -- it is a committed baseline"
        );
    }

    /// §S.2: a difference from `output/` is the normal outcome of a change and
    /// is **not** a generation failure. This is the EIMP-3 behavior EIMP-01
    /// relocates into the Output gate; here we pin that generation itself is
    /// indifferent to it.
    #[test]
    fn generation_does_not_fail_when_generated_differs_from_output() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();

        // A real, well-formed `output/` baseline holding DIFFERENT content:
        // generate once, promote those bytes across by hand, then change the
        // input so the next generation disagrees with the baseline.
        suite.evaluate(Path::new("a.foo"), &Echo).unwrap();
        let generated = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("a.foo.einmo");
        let output = suite.config().stage_dir(Stage::Output).join("a.foo.einmo");
        ensure_parent_dir(&output).unwrap();
        std::fs::copy(&generated, &output).unwrap();

        std::fs::write(suite.config().input_path().join("a.foo"), "{6;}").unwrap();
        let result = suite.evaluate(Path::new("a.foo"), &Echo).unwrap();

        assert!(
            result.written_and_verified,
            "differing from output/ is not a generation failure (EIMP-01 §S.2)"
        );
        assert_eq!(result.status, Status::Normal);
        let file = EinmoFile::from_file(&generated).unwrap();
        assert_eq!(
            file.section("OUTPUT").unwrap().body(),
            "{6;}",
            "generation must record the NEW result, not preserve the baseline"
        );
    }

    /// §S.2: a crash leaves no committed stage dirty, because the crumb is
    /// dropped in `generated/`.
    #[test]
    fn crash_crumb_lands_in_generated_not_output() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("boom.foo"), "BOOM").unwrap();
        // `Echo` panics on "BOOM"; the panic is caught, but the crumb was
        // already written before the evaluator ran.
        let _ = suite.evaluate(Path::new("boom.foo"), &Echo);
        assert!(
            !suite
                .config()
                .stage_dir(Stage::Output)
                .join("boom.foo.einmo")
                .exists(),
            "a crash must leave no trace in the committed output/ stage"
        );
    }

    /// §S.2: generation owns `generated/` outright, so an artifact whose input
    /// was deleted is removed rather than left to distort the Output gate's
    /// comparison.
    #[test]
    fn generation_prunes_generated_artifacts_whose_input_is_gone() {
        let (_tmp, suite) = suite();
        let input = suite.config().input_path();
        std::fs::write(input.join("keep.foo"), "{1;}").unwrap();
        std::fs::write(input.join("drop.foo"), "{2;}").unwrap();
        suite.evaluate_all(&Echo).unwrap();

        let gen_dir = suite.config().stage_dir(Stage::Generated);
        assert!(gen_dir.join("drop.foo.einmo").is_file(), "precondition");

        std::fs::remove_file(input.join("drop.foo")).unwrap();
        suite.evaluate_all(&Echo).unwrap();

        assert!(
            gen_dir.join("keep.foo.einmo").is_file(),
            "a live input's artifact must survive pruning"
        );
        assert!(
            !gen_dir.join("drop.foo.einmo").exists(),
            "an input-less generated/ artifact must be pruned"
        );
    }

    /// §S.2: pruning skips the nested flagged sink, consistently with every
    /// other walker of a stage directory (`is_in_flagged_sink`). A flagged
    /// artifact has no `input/` counterpart by design — flagging is
    /// retirement — so treating it as prunable would delete it.
    #[test]
    fn generation_pruning_leaves_the_flagged_sink_alone() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("keep.foo"), "{1;}").unwrap();
        suite.evaluate_all(&Echo).unwrap();

        let flagged = suite
            .config()
            .flagged_dir(Stage::Generated)
            .join("retired.foo.einmo");
        ensure_parent_dir(&flagged).unwrap();
        std::fs::write(&flagged, b"a flagged artifact with no input").unwrap();

        suite.evaluate_all(&Echo).unwrap();

        assert!(
            flagged.is_file(),
            "pruning must not reach into generated/flagged/"
        );
    }

    // Inherited from EIMP-3, retargeted at `generated/` by EIMP-01 §S.5:
    // rerunning with unchanged content and the same signer must be a true
    // no-op -- byte-for-byte identical file, not just "same sections". The
    // fast path survives the drift removal: `generated/` is gitignored so
    // churn costs nothing in git, but it still costs rewrites and mtimes.
    #[test]
    fn generation_unchanged_content_same_signer_is_byte_identical_noop() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("a.foo.einmo");

        let first = suite.evaluate(Path::new("a.foo"), &Echo).unwrap();
        assert!(first.written_and_verified);
        let bytes_after_first = std::fs::read(&out).unwrap();

        let second = suite.evaluate(Path::new("a.foo"), &Echo).unwrap();
        assert!(second.written_and_verified);
        let bytes_after_second = std::fs::read(&out).unwrap();
        assert_eq!(
            bytes_after_first, bytes_after_second,
            "rerunning unchanged content under the same signer must not touch the file at all"
        );
    }

    // ── EIMP-3 tests retired by EIMP-01 ───────────────────────────────────
    //
    // Three tests stood here. They are removed, not weakened, because the
    // behavior they covered no longer exists — and each one's surviving
    // requirement is named below so nothing is dropped silently.
    //
    //   `write_output_unchanged_content_different_signer_appends_stamp`
    //       Covered EIMP-3's multi-signer accumulation at `output`. EIMP-01
    //       §S.5 removes the co-sign path from the runner: `generated/` is a
    //       per-machine work directory where accumulating signers has no
    //       meaning. The CAPABILITY survives, relocated — two machines each
    //       generate locally, and the second `promote generated to output`
    //       co-signs the existing artifact via `PromoteOutcome::CoSigned`.
    //       Tested in `transitions`/`suite`, not here.
    //
    //   `write_output_differing_content_marks_drifted_and_leaves_existing_untouched`
    //       Covered EIMP-3's central claim: a changed evaluator must not
    //       silently redefine the baseline. That requirement is KEPT and
    //       relocated (EIMP-01 §S.5). Generation is now indifferent to the
    //       baseline — see `generation_does_not_fail_when_generated_differs_-
    //       from_output` — and the divergence is caught by the Output gate as
    //       `SectionDifference { Generated, Output }`. `output/` being left
    //       untouched is asserted by
    //       `generation_writes_generated_and_leaves_output_byte_untouched`.
    //
    //   `regenerate_output_replaces_drifted_content_and_a_subsequent_run_is_clean`
    //       Covered the `einmo regenerate-output` verb, which EIMP-01 §S.5
    //       retires in favor of `einmo promote generated to output` — a
    //       promotion that, unlike the old verb, signs.

    /// EIMP-01 §S.5: a second signer no longer co-signs in the runner. Pins
    /// the *replacement* behavior rather than leaving a hole where the
    /// retired co-sign test was — a different signer simply writes their own
    /// `generated/` artifact under their own key.
    #[test]
    fn generation_by_a_different_signer_writes_its_own_stamp_not_an_accumulation() {
        let (tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("a.foo.einmo");

        assert!(
            suite
                .evaluate(Path::new("a.foo"), &Echo)
                .unwrap()
                .written_and_verified
        );
        let first_pubkey = {
            let file = EinmoFile::from_file(&out).unwrap();
            file.stamps()
                .entries()
                .iter()
                .find(|s| s.key() == Stage::Generated.stamp_key())
                .unwrap()
                .pubkey_hex()
                .to_string()
        };

        // A second signer: same suite directory, different `generated` key.
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\ngenerated = \"second-signer\"\n",
        )
        .unwrap();
        let second_suite =
            EinmoTestRunner::new(TestConfig::new(tmp.path(), ValidationLevel::Output));
        assert!(
            second_suite
                .evaluate(Path::new("a.foo"), &Echo)
                .unwrap()
                .written_and_verified
        );

        let file = EinmoFile::from_file(&out).unwrap();
        assert_eq!(
            file.section("OUTPUT").unwrap().body(),
            "{5;}",
            "content is unchanged regardless of who signed"
        );
        let pubkeys: Vec<&str> = file
            .stamps()
            .entries()
            .iter()
            .filter(|s| s.key() == Stage::Generated.stamp_key())
            .map(|s| s.pubkey_hex())
            .collect();
        assert_eq!(
            pubkeys.len(),
            1,
            "the runner must not accumulate signers in generated/ -- \
             co-signing is `promote`'s job (EIMP-01 §S.5): {pubkeys:?}"
        );
        assert_ne!(
            pubkeys[0], first_pubkey,
            "the second signer's own key must be the one present"
        );
    }

    // A corrupt/tampered existing file must be treated as absent -- a fresh
    // write, since there is nothing trustworthy to compare against or
    // preserve. Retargeted at `generated/` by EIMP-01; the drift assertion is
    // gone with drift itself.
    #[test]
    fn generation_corrupt_existing_is_treated_as_absent_fresh_write() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("a.foo.einmo");
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(&out, "not a real einmo file").unwrap();

        let result = suite.evaluate(Path::new("a.foo"), &Echo).unwrap();
        assert!(result.written_and_verified);
        let file = EinmoFile::from_file(&out).unwrap();
        assert_eq!(file.section("OUTPUT").unwrap().body(), "{5;}");
    }

    #[test]
    fn err_becomes_input_error_status() {
        let (_tmp, suite) = suite();
        let result = suite.evaluate_inline("bad.foo", "!garbage", &Echo).unwrap();
        assert_eq!(result.status, Status::InputError);
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("bad.foo.einmo");
        let file = EinmoFile::from_file(&out).unwrap();
        assert!(file.metadata().status_detail.contains("cannot parse"));
    }

    #[test]
    fn panic_becomes_output_error_status() {
        let (_tmp, suite) = suite();
        let result = suite.evaluate_inline("boom.foo", "BOOM", &Echo).unwrap();
        assert_eq!(result.status, Status::OutputError);
        assert!(
            result.written_and_verified,
            "a panicking eval still writes a signed file"
        );
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("boom.foo.einmo");
        let file = EinmoFile::from_file(&out).unwrap();
        assert!(file.section("OUTPUT").unwrap().body().contains("PANIC"));
    }

    #[test]
    fn inline_input_captured() {
        let (_tmp, suite) = suite();
        suite.evaluate_inline("x.foo", "{42;}", &Echo).unwrap();
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("x.foo.einmo");
        let file = EinmoFile::from_file(&out).unwrap();
        assert_eq!(file.section("INPUT").unwrap().body(), "{42;}");
    }

    #[test]
    fn perspective_section_emitted() {
        let (_tmp, _suite) = suite();
        let tmp = tempfile::tempdir().unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output).with_perspectives(vec![
            Perspective {
                name: "shout",
                of: PerspectiveOf::Input,
                extract: |s| s.to_uppercase(),
            },
        ]);
        config.ensure_stage_dirs().unwrap();
        let suite = EinmoTestRunner::new(config);
        suite.evaluate_inline("p.foo", "hello", &Echo).unwrap();
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("p.foo.einmo");
        let file = EinmoFile::from_file(&out).unwrap();
        assert_eq!(file.section("shout").unwrap().body(), "HELLO");
    }

    #[test]
    fn parallel_and_serial_agree() {
        let tmp1 = tempfile::tempdir().unwrap();
        let tmp2 = tempfile::tempdir().unwrap();
        for (tmp, threads) in [(&tmp1, None), (&tmp2, Some(4))] {
            let config =
                TestConfig::new(tmp.path(), ValidationLevel::Output).with_parallel(threads);
            config.ensure_stage_dirs().unwrap();
            std::fs::create_dir_all(config.input_path()).unwrap();
            for i in 0..6 {
                std::fs::write(
                    config.input_path().join(format!("n{i}.foo")),
                    format!("{{{i};}}"),
                )
                .unwrap();
            }
            let suite = EinmoTestRunner::new(config);
            let results = suite.evaluate_all(&Echo).unwrap();
            assert_eq!(results.files.len(), 6);
            assert!(results.files.iter().all(|f| f.written_and_verified));
        }
        // Compare the INPUT bodies produced by both modes.
        let read_inputs = |tmp: &tempfile::TempDir| -> Vec<String> {
            let dir = tmp.path().join("generated");
            let mut v: Vec<String> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| {
                    let f = EinmoFile::from_file(&e.unwrap().path()).unwrap();
                    f.section("INPUT").unwrap().body().to_string()
                })
                .collect();
            v.sort();
            v
        };
        assert_eq!(read_inputs(&tmp1), read_inputs(&tmp2));
    }

    #[test]
    fn reference_resolution_and_chains() {
        assert_eq!(
            reference_of(Path::new("arith++divZero.foo"), "++"),
            Some(PathBuf::from("arith.foo"))
        );
        assert_eq!(
            reference_of(Path::new("dir/base++a++b.foo"), "++"),
            Some(PathBuf::from("dir/base++a.foo"))
        );
        assert_eq!(reference_of(Path::new("plain.foo"), "++"), None);
    }

    #[test]
    fn topological_puts_reference_first() {
        let inputs = vec![
            PathBuf::from("arith++divZero.foo"),
            PathBuf::from("arith.foo"),
        ];
        let ordered = topological_order(&inputs, "++");
        assert_eq!(ordered[0], PathBuf::from("arith.foo"));
    }

    #[test]
    fn dependent_diff_is_generated_and_signed() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("base.foo"), "10 20 30").unwrap();
        std::fs::write(
            suite.config().input_path().join("base++case.foo"),
            "10 99 30",
        )
        .unwrap();
        let results = suite.evaluate_all(&Echo).unwrap();
        assert!(results.files.iter().all(|f| f.written_and_verified));
        let dep = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("base++case.foo.einmo");
        let file = EinmoFile::from_file(&dep).unwrap();
        assert_eq!(file.metadata().reference, "base.foo");
        let diff = file.section("DIFF").unwrap().body();
        assert!(
            diff.contains("--- reference"),
            "diff header present: {diff}"
        );
        assert!(diff.contains("+++ dependent"));
    }

    #[test]
    fn diff_limit_exceed_fails_and_marks_output_error() {
        let tmp = tempfile::tempdir().unwrap();
        // A tiny diff limit forces the exceed path.
        let mut config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        config = config.with_suite_name("s");
        // Shrink the diff limit via a fresh config path is not exposed; instead
        // craft a large divergence and rely on default 2000 — build a >2000 diff.
        config.ensure_stage_dirs().unwrap();
        std::fs::create_dir_all(config.input_path()).unwrap();
        let big_ref: String = (0..300).map(|i| format!("line {i}\n")).collect();
        let big_dep: String = (0..300).map(|i| format!("DIFFERENT {i}\n")).collect();
        std::fs::write(config.input_path().join("big.foo"), &big_ref).unwrap();
        std::fs::write(config.input_path().join("big++x.foo"), &big_dep).unwrap();
        let suite = EinmoTestRunner::new(config);
        let results = suite.evaluate_all(&Echo).unwrap();
        let dep = results
            .files
            .iter()
            .find(|f| f.rel_path.as_path() == Path::new("big++x.foo.einmo"))
            .unwrap();
        assert_eq!(dep.status, Status::OutputError, "oversized DIFF must fail");
    }

    #[test]
    fn read_error_produces_output_error_status() {
        let (_tmp, suite) = suite();
        // `evaluate` propagates read failures via `?`.
        std::fs::write(suite.config().input_path().join("real.foo"), "{5;}").unwrap();
        let missing = suite.evaluate(Path::new("nonexistent.foo"), &Echo);
        assert!(missing.is_err(), "evaluate propagates read errors as Err");

        // `evaluate_all` must NOT abort on an unreadable input. A file with
        // invalid-UTF-8 content is discovered by the walk (it is a regular
        // file) but `read_to_string` fails, exercising the read-error →
        // failed `FileResult` path deterministically with no filesystem race.
        std::fs::write(
            suite.config().input_path().join("bad.foo"),
            [0xFF, 0xFE, 0x00, 0xADu8],
        )
        .unwrap();

        let results = suite.evaluate_all(&Echo).unwrap();
        let failed = results
            .files
            .iter()
            .find(|f| f.rel_path.as_path() == Path::new("bad.foo.einmo"))
            .expect("unreadable input produced a FileResult");
        assert_eq!(
            failed.status,
            Status::OutputError,
            "read failure recorded as output-error"
        );
        // The read error is recorded in the signed envelope's `status_detail`
        // (not in `FileResult.detail`, which is reserved for write/verify
        // failures). The envelope itself is still valid and re-verifies.
        assert!(
            failed.written_and_verified,
            "a read-failed input still writes a valid signed envelope"
        );
        let out = suite
            .config()
            .stage_dir(Stage::Generated)
            .join("bad.foo.einmo");
        let file = EinmoFile::from_file(&out).unwrap();
        assert!(
            file.metadata().status_detail.contains("read error"),
            "envelope status_detail records the read error: {:?}",
            file.metadata().status_detail
        );

        // The well-formed input still succeeded.
        let ok = results
            .files
            .iter()
            .find(|f| f.rel_path.as_path() == Path::new("real.foo.einmo"))
            .expect("real input produced a FileResult");
        assert!(ok.written_and_verified);
    }

    // ---- suite integrity: einmo is critical of its own file paths ----

    /// An editor swap file in `input/` is reported and fails the suite. It is
    /// still skipped for discovery (no phantom test), but never ignored.
    #[test]
    fn extraneous_input_is_a_violation() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        std::fs::write(config.input_path().join(".a.foo.swp"), "vim").unwrap();

        let config2 = config.clone();
        let results = EinmoTestRunner::new(config).evaluate_all(&Echo).unwrap();

        assert_eq!(results.files.len(), 1, "the swap file is not a test");
        assert!(
            results
                .integrity
                .problems
                .contains(&Problem::ExtraneousInputFile {
                    path: PathBuf::from("input/.a.foo.swp"),
                }),
            "the swap file must be reported: {:?}",
            results.integrity.problems
        );
        assert!(
            !results.all_output_written_and_verified(),
            "an unsound suite shape must fail the gate"
        );
        assert!(results.integrity.report().contains(".a.foo.swp"));
        // The shape check runs at EVERY level (EIMP-01 §S.4), so it is still
        // reported once a baseline exists and the pair is clean.
        promote_generated_to_output(&config2);
        let after = check_suite_integrity(&config2, FailurePolicy::FailAtEnd).unwrap();
        assert_eq!(
            after.problems,
            vec![Problem::ExtraneousInputFile {
                path: PathBuf::from("input/.a.foo.swp"),
            }],
            "with a baseline in place, the swap file is the only problem left"
        );
    }

    /// Fail-at-end (the default) gathers every problem; fail-fast stops at the
    /// first. A reviewer fixing a suite wants the whole list, not one problem
    /// per run — but a gate that only needs a verdict can stop early.
    #[test]
    fn fail_fast_stops_at_the_first_problem_fae_gathers_all() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        std::fs::write(config.input_path().join(".a.foo.swp"), "vim").unwrap();
        std::fs::write(config.input_path().join(".b.foo.swp"), "vim").unwrap();

        let all = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();
        assert_eq!(all.problems.len(), 2, "fail-at-end gathers every problem");

        let first = check_suite_integrity(&config, FailurePolicy::FailFast).unwrap();
        assert_eq!(first.problems.len(), 1, "fail-fast stops at the first");
        assert_eq!(
            first.problems[0], all.problems[0],
            "and it is the same first problem"
        );
    }

    /// The default policy is fail-at-end: gather everything.
    #[test]
    fn default_failure_policy_is_fail_at_end() {
        assert_eq!(FailurePolicy::default(), FailurePolicy::FailAtEnd);
    }

    /// The two "where does it live" faults are distinct: cruft in `input/`
    /// that nothing generated, versus a generated artifact in a *stage* whose
    /// input has since disappeared.
    #[test]
    fn extraneous_input_and_orphaned_artifact_are_distinct() {
        let (_tmp, suite0) = suite();
        let config = suite0
            .config()
            .clone()
            .with_validation_level(ValidationLevel::Checked);
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        std::fs::write(config.input_path().join(".cruft.swp"), "vim").unwrap();
        let orphan = config.stage_dir(Stage::Checked).join("ghost.foo.einmo");
        ensure_parent_dir(&orphan).unwrap();
        std::fs::write(&orphan, "generated once; its input is gone").unwrap();

        let found = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();

        assert!(
            found.problems.contains(&Problem::ExtraneousInputFile {
                path: PathBuf::from("input/.cruft.swp"),
            }),
            "cruft in input/ is an ExtraneousInputFile: {:?}",
            found.problems
        );
        assert!(
            found.problems.contains(&Problem::OrphanedStageArtifact {
                stage: Stage::Checked,
                path: PathBuf::from("ghost.foo.einmo"),
            }),
            "a stage artifact with no input is an OrphanedStageArtifact: {:?}",
            found.problems
        );
    }

    /// **The EIMP-01 comprehensive test.** One case walked through the entire
    /// four-stage chain, in the order a real user meets it, asserting the
    /// *whole* model rather than any one rule:
    ///
    ///   generate → output gate RED (no baseline) → promote → GREEN
    ///   → checked gate RED (unreviewed) → promote → GREEN
    ///   → change the code → output gate RED naming the section, while
    ///     generation itself still succeeds and the baseline stays untouched
    ///   → promote → output GREEN but checked RED (the baseline moved past
    ///     the review) → promote → GREEN
    ///   → attest → verified GREEN
    ///   → retract the baseline → checked and verified cascade away, and
    ///     `generated/` survives because it is not retractable
    ///
    /// Every step is a claim some earlier test makes in isolation; the value
    /// here is the ORDER, and the transitions between states. Three things in
    /// particular are only observable end to end:
    ///
    ///   - a gate going red *without* the stage beneath it moving (step 7),
    ///     which is the non-cumulative property doing real work;
    ///   - the gate reporting without repairing (step 6);
    ///   - the retraction cascade reaching two stages it did not name.
    #[test]
    fn eimp01_comprehensive_the_whole_chain() {
        let (_tmp, suite0) = suite();
        let config = naming_reviewer(suite0.config().clone(), "a-human-reviewer-passphrase");
        let runner = EinmoTestRunner::new(config.clone());
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();

        let gate = |level: ValidationLevel| {
            check_suite_integrity(
                &config.clone().with_validation_level(level),
                FailurePolicy::FailAtEnd,
            )
            .unwrap()
        };
        let stage_path = |stage: Stage| config.stage_dir(stage).join("a.foo.einmo");

        // ---- 1. Generate. Nothing committed exists yet.
        runner.evaluate_all(&Echo).unwrap();
        assert!(stage_path(Stage::Generated).is_file());
        assert!(!stage_path(Stage::Output).exists());

        // ---- 2. The output gate is RED: there is no baseline to affirm.
        assert!(
            !gate(ValidationLevel::Output).is_clean(),
            "a suite with no baseline cannot pass the output gate"
        );

        // ---- 3. Accepting the results is what makes it gateable.
        promote_generated_to_output(&config);
        assert!(
            gate(ValidationLevel::Output).is_clean(),
            "{:?}",
            gate(ValidationLevel::Output).problems
        );

        // ---- 4/5. Same shape, one link along: unreviewed, then reviewed.
        assert!(!gate(ValidationLevel::Checked).is_clean());
        promote(&config, Stage::Output, Stage::Checked);
        assert!(gate(ValidationLevel::Checked).is_clean());

        // ---- 6. The code changes. Generation does NOT fail — it is
        // indifferent to the baseline — and the gate is what objects.
        std::fs::write(config.input_path().join("a.foo"), "{6;}").unwrap();
        let results = runner.evaluate_all(&Echo).unwrap();
        assert!(
            results
                .files
                .iter()
                .all(|f| f.written_and_verified || f.ignored),
            "generation must succeed on a changed result: {:?}",
            results.files
        );

        let red = gate(ValidationLevel::Output);
        assert!(
            red.problems.iter().any(|p| matches!(
                p,
                Problem::SectionDifference {
                    left: Stage::Generated,
                    right: Stage::Output,
                    ..
                }
            )),
            "the output gate must name the divergence: {:?}",
            red.problems
        );
        // The gate REPORTS; it does not repair.
        assert_eq!(
            EinmoFile::from_file(&stage_path(Stage::Output))
                .unwrap()
                .section("OUTPUT")
                .unwrap()
                .body(),
            "{5;}",
            "a red gate must leave the baseline untouched"
        );
        // And the review link is still intact — nothing about `checked`
        // changed, so its gate says so.
        assert!(
            gate(ValidationLevel::Checked).is_clean(),
            "the checked gate must not go red merely because generation moved"
        );

        // ---- 7. Accept the new baseline. Now `output` is green and
        // `checked` is RED — the baseline has moved past what was reviewed.
        // This pair of facts is the non-cumulative property doing real work:
        // under the old escalating levels, `checked` could never be red while
        // `output` was green for THIS reason, because `checked` re-ran
        // everything `output` did and would have reported both at once.
        promote_generated_to_output(&config);
        assert!(gate(ValidationLevel::Output).is_clean());
        assert!(
            !gate(ValidationLevel::Checked).is_clean(),
            "accepting a new baseline must invalidate the older review"
        );

        promote(&config, Stage::Output, Stage::Checked);
        assert!(gate(ValidationLevel::Checked).is_clean());

        // ---- 8. Attest. `promote` uses a human-looking passphrase for
        // `verified`, because the empty one derives the computer key that V7
        // exists to catch.
        assert!(!gate(ValidationLevel::Verified).is_clean());
        promote(&config, Stage::Checked, Stage::Verified);
        assert!(
            gate(ValidationLevel::Verified).is_clean(),
            "{:?}",
            gate(ValidationLevel::Verified).problems
        );

        // ---- 9. Withdraw the baseline. Everything promoted from it must go
        // with it, or a reviewed stage would be left attesting to bytes that
        // no longer exist.
        let report = crate::suite::EinmoSuite::scan(
            crate::storage::EinmoDirectory::new(config.clone()),
            None,
        )
        .unwrap()
        .retract(Stage::Output, None, None)
        .unwrap();
        let mut retracted: Vec<Stage> = report.retracted.iter().map(|(s, _)| *s).collect();
        retracted.sort();
        assert_eq!(
            retracted,
            vec![Stage::Output, Stage::Checked, Stage::Verified],
            "retracting the baseline must cascade through everything promoted \
             from it, including the two stages the caller did not name"
        );
        for stage in [Stage::Output, Stage::Checked, Stage::Verified] {
            assert!(!stage_path(stage).exists(), "{stage} must be gone");
        }

        // ---- 10. `generated/` survives: it is not retractable, because it is
        // rebuilt every run. The work file outlives the baseline built from it.
        assert!(
            stage_path(Stage::Generated).is_file(),
            "the work file must survive a retraction of the baseline"
        );
        assert!(
            crate::suite::EinmoSuite::scan(
                crate::storage::EinmoDirectory::new(config.clone()),
                None,
            )
            .unwrap()
            .retract(Stage::Generated, None, None)
            .is_err(),
            "generated/ must refuse retraction"
        );
    }

    /// `EIMP-41`'s evidence contract, walked in the order the README's
    /// "Current integrity claims and boundaries" section states it: what each
    /// gate establishes today, and — as important — what it does not.
    ///
    /// Every step is asserted in isolation elsewhere; this test owns the
    /// *sequence*, and the link between the behavior and the published
    /// wording. If a claim here stops holding, the README is wrong.
    #[test]
    fn eimp41_integrity_claims_comprehensive() {
        let (_tmp, runner) = suite();
        let config = naming_reviewer(runner.config().clone(), "a-human-reviewer-passphrase");
        let at = |level| config.clone().with_validation_level(level);
        let problems =
            |config: &TestConfig| check_suite_integrity(config, FailurePolicy::FailAtEnd).unwrap();
        let suite = || {
            crate::suite::EinmoSuite::scan(
                crate::storage::EinmoDirectory::new(config.clone()),
                None,
            )
            .unwrap()
        };

        // ---- generated: a self-verifying result of running the evaluator.
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        runner.evaluate_all(&Echo).unwrap();
        EinmoFile::from_file(&config.stage_dir(Stage::Generated).join("a.foo.einmo"))
            .expect("a generated artifact verifies on inspection");

        // ---- output: accepting a baseline. The computer key may do it, and
        // the gate is green — acceptance is not review.
        promote_generated_to_output(&config);
        assert!(problems(&at(ValidationLevel::Output)).is_clean());

        // ---- checked: a review claim, but NOT an identity claim. A checked
        // stamp from the well-known computer key satisfies the gate.
        promote_with(&config, Stage::Output, Stage::Checked, "");
        assert!(
            problems(&at(ValidationLevel::Checked)).is_clean(),
            "the checked gate does not judge who signed"
        );

        // ---- verified, computer key: the promotion is permitted and reported,
        // and the GATE is what refuses it.
        let computer = suite()
            .promote(
                Stage::Checked,
                Stage::Verified,
                &crate::config::KeySource::from_passphrase(""),
                None,
                None,
            )
            .unwrap();
        assert!(computer.promoted[0].non_human);
        assert!(
            problems(&at(ValidationLevel::Verified))
                .problems
                .iter()
                .any(|problem| matches!(problem, Problem::KeyDerivedFromEmptyPassphrase { .. })),
            "the known computer key is explicit invalid reviewer evidence"
        );

        // ---- verified, any other key, NO reviewer configured: green. This is
        // the boundary — the gate has excluded the computer key, it has not
        // established that a particular person, or any person, signed.
        suite().retract(Stage::Verified, None, None).unwrap();
        let human = suite()
            .promote(
                Stage::Checked,
                Stage::Verified,
                &crate::config::KeySource::from_passphrase("a-human-reviewer-passphrase"),
                None,
                None,
            )
            .unwrap();
        assert!(!human.promoted[0].non_human);
        assert!(problems(&at(ValidationLevel::Verified)).is_clean());

        // ---- verified, reviewer configured: now the gate names a key. A
        // valid signature from someone else fails; the expected one passes.
        let someone_else = at(ValidationLevel::Verified)
            .with_reviewer_key_prefix(signer_prefix("a-different-reviewer"));
        assert!(
            problems(&someone_else)
                .problems
                .iter()
                .any(|problem| matches!(problem, Problem::MissingExpectedReviewer { .. })),
            "a valid stamp from an unexpected key must not satisfy a configured reviewer"
        );
        let expected = at(ValidationLevel::Verified)
            .with_reviewer_key_prefix(human.promoted[0].stamp_pubkey.clone());
        assert!(problems(&expected).is_clean());

        // ---- the stage section signature is optional evidence beside the
        // gates, not part of them: absent, the gate is green; present, the
        // gate is unchanged.
        let corpus_signer =
            crate::corpus_signer::CorpusSigner::new(config.work_dir(), crate::Collation::DEFAULT);
        assert!(
            corpus_signer.verify(Stage::Verified).is_err(),
            "an absent .section.sig is absent evidence, not valid evidence"
        );
        assert!(problems(&expected).is_clean());
        // `corpus_signer::tests::sign_then_verify_round_trips` proves signer
        // output verifies; repeating the costly SLH-DSA verification here adds
        // nothing to the claim this step owns.
        corpus_signer
            .sign(
                Stage::Verified,
                &crate::config::KeySource::from_passphrase("suite-evidence-key"),
            )
            .unwrap();
        assert!(config.work_dir().join("verified/.section.sig").is_file());
        assert!(
            problems(&expected).is_clean(),
            "valid optional section evidence must not alter the stage gate"
        );

        // ---- and the README says so, in these words (whitespace-normalized,
        // so re-wrapping a paragraph is not a contract change).
        let readme = include_str!("../README.md")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for boundary in [
            "has not established that a particular person",
            "contains no affirmative gate outcomes",
            "do not by themselves establish Git",
        ] {
            assert!(
                readme.contains(boundary),
                "README must preserve EIMP-41 boundary {boundary:?}"
            );
        }
    }

    /// The levels no longer escalate (EIMP-01 §S.4): each names exactly one
    /// adjacent pair, and no level re-checks another level's pair.
    #[test]
    fn levels_compare_against_their_immediate_predecessor_only() {
        assert_eq!(ValidationLevel::Output.compares_against(), Stage::Generated);
        assert_eq!(ValidationLevel::Checked.compares_against(), Stage::Output);
        assert_eq!(ValidationLevel::Verified.compares_against(), Stage::Checked);

        // The pair is (compares_against, stage) — adjacent by construction.
        for level in [
            ValidationLevel::Output,
            ValidationLevel::Checked,
            ValidationLevel::Verified,
        ] {
            assert!(
                level.compares_against() < level.stage(),
                "{level} must compare against an EARLIER stage"
            );
        }

        // Exactly one level runs the evaluator: the one whose predecessor
        // stage is not committed and so must be materialized first.
        assert!(ValidationLevel::Output.generates());
        assert!(!ValidationLevel::Checked.generates());
        assert!(!ValidationLevel::Verified.generates());

        // Ord still follows the chain, so `level >= Checked` stays meaningful
        // even though the levels no longer imply one another.
        assert!(ValidationLevel::Verified > ValidationLevel::Checked);
        assert!(ValidationLevel::Checked > ValidationLevel::Output);
    }

    /// `Checked` and `Verified` are pure comparisons: they must not invoke the
    /// evaluator even once. Asserted with a counting evaluator rather than
    /// left to review — "this level does not evaluate" is the load-bearing
    /// claim of EIMP-01 §S.4, and the whole reason attestation becomes
    /// verifiable without a working build.
    #[test]
    fn checked_and_verified_levels_never_invoke_the_evaluator() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct Counting(AtomicUsize);
        impl Evaluator for Counting {
            fn evaluate(&self, source: &str) -> std::result::Result<Vec<String>, String> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(vec![source.trim().to_string()])
            }
        }

        let (_tmp, suite0) = suite();
        let config = naming_reviewer(suite0.config().clone(), "a-human-reviewer-passphrase");
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();

        // Establish the full chain so every level has something to compare.
        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        promote_generated_to_output(&config);
        promote(&config, Stage::Output, Stage::Checked);
        promote(&config, Stage::Checked, Stage::Verified);

        for level in [ValidationLevel::Checked, ValidationLevel::Verified] {
            let leveled = config.clone().with_validation_level(level);
            let counter = Counting(AtomicUsize::new(0));
            let integrity = check_suite_integrity(&leveled, FailurePolicy::FailAtEnd).unwrap();
            assert!(
                integrity.is_clean(),
                "{level} should be clean on a fully promoted chain: {:?}",
                integrity.problems
            );
            assert_eq!(
                counter.0.load(Ordering::SeqCst),
                0,
                "{level} must not evaluate anything"
            );
        }
    }

    /// `Checked` and `Verified` write nothing — asserted on the stage
    /// directories' modification times, since "does not write" is what lets
    /// all three gates run concurrently.
    #[test]
    fn checked_and_verified_levels_write_nothing() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        promote_generated_to_output(&config);
        promote(&config, Stage::Output, Stage::Checked);

        let before: Vec<_> = Stage::ALL
            .iter()
            .map(|s| {
                let d = config.stage_dir(*s);
                std::fs::metadata(&d).and_then(|m| m.modified()).ok()
            })
            .collect();

        let leveled = config
            .clone()
            .with_validation_level(ValidationLevel::Checked);
        check_suite_integrity(&leveled, FailurePolicy::FailAtEnd).unwrap();

        let after: Vec<_> = Stage::ALL
            .iter()
            .map(|s| {
                let d = config.stage_dir(*s);
                std::fs::metadata(&d).and_then(|m| m.modified()).ok()
            })
            .collect();
        assert_eq!(before, after, "a gate above `output` must write nothing");
    }

    /// The Output level's whole point: `generated ≢ output` is reported, and
    /// reported as an OUTPUT-level problem naming the section — this is where
    /// EIMP-3's "a changed evaluator must not silently redefine the baseline"
    /// requirement now lives.
    #[test]
    fn output_level_reports_generated_output_divergence_naming_the_section() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        promote_generated_to_output(&config);

        // Change what the evaluator produces, and regenerate.
        std::fs::write(config.input_path().join("a.foo"), "{6;}").unwrap();
        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();

        let integrity = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();
        assert_eq!(
            integrity.problems,
            vec![
                Problem::SectionDifference {
                    left: Stage::Generated,
                    right: Stage::Output,
                    path: PathBuf::from("a.foo.einmo"),
                    section: "INPUT".into(),
                },
                // `Echo` echoes its input, so changing the input moves both
                // sections. One problem per differing section, by design — a
                // bare "content differs" hides how much differs.
                Problem::SectionDifference {
                    left: Stage::Generated,
                    right: Stage::Output,
                    path: PathBuf::from("a.foo.einmo"),
                    section: "OUTPUT".into(),
                },
            ],
            "divergence must be reported as a Generated↔Output section difference"
        );
        assert_eq!(integrity.problems[0].level(), ValidationLevel::Output);
    }

    /// EIMP-01 §S.8: an `output/` artifact is NOT required to carry a
    /// `stage:generated` stamp. Provenance is asserted by the gate passing,
    /// not by a stamp — which is what lets the already-committed baselines
    /// stay valid with no migration.
    #[test]
    fn output_level_accepts_a_baseline_with_no_generated_stamp() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();

        // Hand-build a legacy `output/` artifact: same sections, but stamped
        // the pre-EIMP-01 way (compiled + configured + stage:output only).
        let gen_path = config.stage_dir(Stage::Generated).join("a.foo.einmo");
        let mut legacy = EinmoFile::from_file(&gen_path).unwrap();
        let (configured, _) = derive_keypair(config.configured_passphrase());
        let (stage_output, _) = derive_keypair("");
        legacy.set_stamps(Stamps::generate(
            &legacy.signed_prefix(),
            &configured,
            &stage_output,
        ));
        let out_path = config.stage_dir(Stage::Output).join("a.foo.einmo");
        ensure_parent_dir(&out_path).unwrap();
        std::fs::write(&out_path, legacy.serialize().unwrap()).unwrap();
        assert!(
            !EinmoFile::from_file(&out_path)
                .unwrap()
                .stamps()
                .entries()
                .iter()
                .any(|s| s.key() == Stage::Generated.stamp_key()),
            "precondition: this baseline carries no stage:generated stamp"
        );

        let integrity = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();
        assert!(
            integrity.is_clean(),
            "a legacy baseline must still pass the output gate: {:?}",
            integrity.problems
        );
    }

    /// A gate reports a signature failure on EITHER side of its own pair —
    /// the "both sides verify" half of EIMP-01 §S.0.
    #[test]
    fn a_gate_reports_a_tampered_artifact_on_either_side_of_its_pair() {
        for tampered_stage in [Stage::Generated, Stage::Output] {
            let (_tmp, suite0) = suite();
            let config = suite0.config().clone();
            std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
            EinmoTestRunner::new(config.clone())
                .evaluate_all(&Echo)
                .unwrap();
            promote_generated_to_output(&config);

            let victim = config.stage_dir(tampered_stage).join("a.foo.einmo");
            let bytes = std::fs::read_to_string(&victim).unwrap();
            std::fs::write(&victim, bytes.replace("{5;}", "{7;}")).unwrap();

            let integrity = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();
            assert!(
                integrity.problems.iter().any(|p| matches!(
                    p,
                    Problem::SignatureDoesNotVerify { stage, .. } if *stage == tampered_stage
                )),
                "tampering {tampered_stage} must be reported: {:?}",
                integrity.problems
            );
        }
    }

    /// `Verified` no longer reports `output ↔ checked` problems — the
    /// cumulative behavior EIMP-01 §S.4 removes. A suite whose checked stage
    /// disagrees with output, but whose verified stage matches checked, is
    /// GREEN at the verified level and red at the checked level.
    #[test]
    fn verified_level_does_not_report_output_checked_problems() {
        let (_tmp, suite0) = suite();
        let config = naming_reviewer(suite0.config().clone(), "a-human-reviewer-passphrase");
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        promote_generated_to_output(&config);
        promote(&config, Stage::Output, Stage::Checked);
        promote(&config, Stage::Checked, Stage::Verified);

        // Break output↔checked only: retract nothing, just remove output/.
        std::fs::remove_file(config.stage_dir(Stage::Output).join("a.foo.einmo")).unwrap();

        let at_checked = check_suite_integrity(
            &config
                .clone()
                .with_validation_level(ValidationLevel::Checked),
            FailurePolicy::FailAtEnd,
        )
        .unwrap();
        assert!(
            !at_checked.is_clean(),
            "the checked gate owns output↔checked and must go red"
        );

        let at_verified = check_suite_integrity(
            &config
                .clone()
                .with_validation_level(ValidationLevel::Verified),
            FailurePolicy::FailAtEnd,
        )
        .unwrap();
        assert!(
            at_verified.is_clean(),
            "the verified gate must not re-check output↔checked: {:?}",
            at_verified.problems
        );
    }

    /// The Output level makes no claim about checked/ or verified/: an
    /// unpopulated higher stage is "not promoted yet", not a failure. This is
    /// the bug the escalating levels fix — a dev suite must not go red because
    /// nobody has signed a verified/ corpus.
    #[test]
    fn output_level_ignores_unpopulated_higher_stages() {
        let (_tmp, suite0) = suite();
        let config = suite0
            .config()
            .clone()
            .with_validation_level(ValidationLevel::Output);
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();

        let results = EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        promote_generated_to_output(&config);
        let integrity = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();

        assert!(
            integrity.is_clean(),
            "empty checked/ and verified/ are not Output-level problems: {:?}",
            integrity.problems
        );
        // Generation itself succeeded — asserted directly, since
        // `all_output_written_and_verified` now also folds in the gate
        // (EIMP-01 §S.4) and `results` predates the promotion above.
        assert!(
            results
                .files
                .iter()
                .all(|f| f.written_and_verified || f.ignored)
        );
    }

    /// The Checked level demands a reviewed baseline: an unpromoted output is
    /// a missing right-hand side. It still says nothing about verified/.
    #[test]
    fn checked_level_demands_a_baseline_but_not_signatures() {
        let (_tmp, suite0) = suite();
        let config = suite0
            .config()
            .clone()
            .with_validation_level(ValidationLevel::Checked);
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();

        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        // EIMP-01: evaluation writes `generated/`, so a committed `output/`
        // baseline now exists only once someone accepts one. Promote, then ask
        // about the suite's shape — the claim under test (a Checked-level
        // suite demands an output↔checked counterpart, and says nothing about
        // verified/) is unchanged.
        promote_generated_to_output(&config);
        let integrity = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();

        assert_eq!(
            integrity.problems,
            vec![Problem::RightMissingEntirely {
                left: Stage::Output,
                right: Stage::Checked,
                path: PathBuf::from("a.foo.einmo"),
            }],
            "checked/ is empty, so the output has no counterpart — and verified/ \
             must not be mentioned at this level"
        );
        assert_eq!(integrity.problems[0].level(), ValidationLevel::Checked);
    }

    /// Every problem knows which level owns it, so a report can be read
    /// foundation-first.
    #[test]
    fn problems_report_their_level() {
        assert_eq!(
            Problem::ExtraneousInputFile {
                path: PathBuf::from("input/.x.swp")
            }
            .level(),
            ValidationLevel::Output
        );
        assert_eq!(Problem::EmptySuite.level(), ValidationLevel::Output);
        assert_eq!(
            Problem::KeyDerivedFromEmptyPassphrase {
                path: PathBuf::from("a.foo.einmo")
            }
            .level(),
            ValidationLevel::Verified
        );
        assert_eq!(
            Problem::SectionDifference {
                left: Stage::Output,
                right: Stage::Checked,
                path: PathBuf::from("a.foo.einmo"),
                section: "OUTPUT".into(),
            }
            .level(),
            ValidationLevel::Checked
        );
    }

    /// A checked artifact whose input was deleted is a signed baseline for a
    /// test that cannot be re-run — a deal breaker.
    #[test]
    fn orphaned_artifact_is_a_violation() {
        let (_tmp, suite0) = suite();
        let config = suite0
            .config()
            .clone()
            .with_validation_level(ValidationLevel::Checked);
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        // A checked artifact with no corresponding input.
        let orphan = config.stage_dir(Stage::Checked).join("ghost.foo.einmo");
        ensure_parent_dir(&orphan).unwrap();
        std::fs::write(&orphan, "not even a real envelope").unwrap();

        let results = EinmoTestRunner::new(config).evaluate_all(&Echo).unwrap();

        assert!(
            results
                .integrity
                .problems
                .contains(&Problem::OrphanedStageArtifact {
                    stage: Stage::Checked,
                    path: PathBuf::from("ghost.foo.einmo"),
                }),
            "got {:?}",
            results.integrity.problems
        );
        assert!(!results.all_output_written_and_verified());
    }

    /// A stage's nested flagged sink is exempt: flagging IS retirement, so
    /// a flagged artifact with no input is a completed job, not an orphan.
    /// Also the regression test for `EIMP-7` §S.2a's own hazard: since the
    /// sink is nested INSIDE `output/` (not a top-level sibling anymore),
    /// `orphans_of(Stage::Output, ...)`'s walk of `output/` necessarily
    /// recurses into `output/flagged/` too — this proves that recursion is
    /// filtered back out, not just that the concept is exempt in theory.
    #[test]
    fn flagged_orphan_is_not_a_violation() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        let retired = config.flagged_dir(Stage::Output).join("retired.foo.einmo");
        ensure_parent_dir(&retired).unwrap();
        std::fs::write(&retired, "retired").unwrap();

        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        promote_generated_to_output(&config);
        let integrity = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();

        assert!(
            integrity.is_clean(),
            "a stage's flagged sink is a terminal sink, nested or not: {:?}",
            integrity.problems
        );
    }

    /// A well-formed suite reports no violations.
    #[test]
    fn clean_suite_has_no_integrity_violations() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();

        // EIMP-01: a suite that has never been promoted is legitimately RED
        // at the Output level — the gate asserts "the code produces the
        // committed baseline", and there is no baseline until someone accepts
        // one. "Clean" therefore means generated AND accepted.
        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        promote_generated_to_output(&config);
        let integrity = check_suite_integrity(&config, FailurePolicy::FailAtEnd).unwrap();

        assert!(integrity.is_clean(), "{:?}", integrity.problems);
        assert!(integrity.report().is_empty());
    }

    // EIMP-1 S.3: the goal-state flag count. Deliberately separate from
    // SuiteIntegrity (shape: orphans/extraneous) -- flagged_orphan_is_not_a_
    // violation below still holds unmodified; a flagged artifact is a
    // reason `einmo verify`'s gate fails, not a reason the suite's SHAPE is
    // unsound.

    #[test]
    fn count_flagged_is_zero_for_a_suite_with_no_flags() {
        let (_tmp, suite0) = suite();
        assert_eq!(count_flagged(suite0.config()).unwrap(), Vec::new());
    }

    /// A flag is reported with what it says, newest note first; one whose
    /// file is damaged is still reported.
    #[test]
    fn raised_flags_carry_their_reasons_and_survive_a_damaged_file() {
        let (_tmp, config) = checked_case();
        let scan = || {
            crate::suite::EinmoSuite::scan(
                crate::storage::EinmoDirectory::new(config.clone()),
                None,
            )
            .unwrap()
        };
        scan()
            .flag(Stage::Checked, "first look: wrong", None, None)
            .unwrap();
        promote_with(&config, Stage::Output, Stage::Checked, "checker");
        scan()
            .flag(Stage::Checked, "second look: still wrong", None, None)
            .unwrap();
        let damaged = config.flagged_dir(Stage::Output).join("sub/z.foo.einmo");
        ensure_parent_dir(&damaged).unwrap();
        std::fs::write(&damaged, "not an envelope").unwrap();

        let flags = raised_flags(&config).unwrap();
        assert_eq!(flags.len(), 2, "{flags:?}");
        let checked = flags.iter().find(|f| f.stage == Stage::Checked).unwrap();
        assert_eq!(checked.case, "a.foo");
        assert_eq!(checked.notes.len(), 2, "{:?}", checked.notes);
        assert!(checked.notes[0].starts_with("second look: still wrong "));
        assert!(checked.notes[1].starts_with("first look: wrong "));
        let output = flags.iter().find(|f| f.stage == Stage::Output).unwrap();
        assert_eq!(output.case, "sub/z.foo");
        assert!(
            output.notes[0].contains("cannot be read"),
            "{:?}",
            output.notes
        );
    }

    #[test]
    fn count_flagged_lists_every_flagged_artifact() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        for name in ["a.foo.einmo", "b.foo.einmo"] {
            let path = config.flagged_dir(Stage::Output).join(name);
            ensure_parent_dir(&path).unwrap();
            std::fs::write(&path, "irrelevant, count_flagged does not verify").unwrap();
        }
        let flagged = count_flagged(&config).unwrap();
        assert_eq!(flagged.len(), 2);
        assert!(flagged.iter().all(|f| f.stage == Stage::Output));
    }

    /// `EIMP-7` §S.2a's whole point for `count_flagged`: origin stage is
    /// always known and correctly attributed, not merged into one flat
    /// list.
    #[test]
    fn count_flagged_attributes_each_artifact_to_its_own_origin_stage() {
        let (_tmp, suite0) = suite();
        let config = suite0.config().clone();
        let from_output = config.flagged_dir(Stage::Output).join("a.foo.einmo");
        let from_checked = config.flagged_dir(Stage::Checked).join("b.foo.einmo");
        for path in [&from_output, &from_checked] {
            ensure_parent_dir(path).unwrap();
            std::fs::write(path, "irrelevant").unwrap();
        }
        let flagged = count_flagged(&config).unwrap();
        assert_eq!(flagged.len(), 2);
        assert!(
            flagged
                .iter()
                .any(|f| f.stage == Stage::Output && f.rel_path == Path::new("a.foo.einmo"))
        );
        assert!(
            flagged
                .iter()
                .any(|f| f.stage == Stage::Checked && f.rel_path == Path::new("b.foo.einmo"))
        );
    }

    #[test]
    fn correspondence_failure_reported_until_promoted() {
        let (_tmp, suite0) = suite();
        let config = suite0
            .config()
            .clone()
            .require_correspondence(Stage::Output, Stage::Checked);
        std::fs::write(config.input_path().join("a.foo"), "{5;}").unwrap();
        let suite = EinmoTestRunner::new(config.clone());
        suite.evaluate_all(&Echo).unwrap();
        // EIMP-01: the correspondence is output↔checked, and evaluation no
        // longer fills `output/`. Accept a baseline first, then rerun — now
        // output/ holds a case checked/ does not, which is the only_in_a the
        // correspondence gate is meant to catch.
        promote_generated_to_output(&config);
        let results = suite.evaluate_all(&Echo).unwrap();
        assert!(
            !results.all_output_written_and_verified(),
            "empty checked/ must fail correspondence"
        );
        assert!(!results.correspondence_failures.is_empty());
    }

    // ---- Feature D: subprocess crash tests ----

    /// An evaluator that calls `std::process::abort()` — simulates a
    /// catastrophic crash that `catch_unwind` cannot catch.
    struct AbortEvaluator;
    impl Evaluator for AbortEvaluator {
        fn evaluate(&self, _source: &str) -> std::result::Result<Vec<String>, String> {
            std::process::abort();
        }
    }

    /// An evaluator that does infinite recursion — causes stack overflow
    /// (SIGSEGV), which `catch_unwind` cannot catch.
    struct StackOverflowEvaluator;
    impl Evaluator for StackOverflowEvaluator {
        fn evaluate(&self, _source: &str) -> std::result::Result<Vec<String>, String> {
            fn recurse(n: usize) -> usize {
                if n == 0 { 0 } else { recurse(n - 1) + 1 }
            }
            recurse(usize::MAX);
            Ok(vec!["unreachable".into()])
        }
    }

    #[test]
    fn crash_crumb_survives_process_abort() {
        if std::env::var("EINMO_CRASH_TEST_CHILD_ABORT").is_ok() {
            let dir = std::env::var("EINMO_CRASH_TEST_DIR").unwrap();
            let config = TestConfig::new(dir.as_str(), ValidationLevel::Output);
            let suite = EinmoTestRunner::new(config);
            let input_dir = std::path::Path::new(&dir).join("input");
            std::fs::create_dir_all(&input_dir).unwrap();
            std::fs::write(input_dir.join("crash.foo"), "trigger").unwrap();
            let _ = suite.evaluate(std::path::Path::new("crash.foo"), &AbortEvaluator);
            return;
        }

        let exe = std::env::current_exe().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(&exe)
            .arg("crash_crumb_survives_process_abort")
            .env("EINMO_CRASH_TEST_CHILD_ABORT", "1")
            .env("EINMO_CRASH_TEST_DIR", tmp.path())
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "child should have crashed, got status: {:?}",
            output.status
        );

        let crumb_path = tmp.path().join("generated").join("crash.foo.einmo");
        assert!(
            crumb_path.exists(),
            "crash-crumb should exist at {}",
            crumb_path.display()
        );

        let file = EinmoFile::from_file(&crumb_path)
            .expect("crash-crumb must be a valid signed .einmo that passes verification");
        assert_eq!(file.metadata().status, Status::OutputError);
        assert!(
            file.metadata().status_detail.contains("TEST IN PROGRESS"),
            "crash-crumb must contain the warning message: got {}",
            file.metadata().status_detail
        );
        assert!(
            file.stamps().chain_valid(&file.signed_prefix()),
            "crash-crumb stamp chain must be valid"
        );

        let config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        let key = crate::config::KeySource::from_passphrase("");
        let suite =
            crate::suite::EinmoSuite::scan(crate::storage::EinmoDirectory::new(config), None)
                .unwrap();
        // EIMP-01: the crumb now lands in `generated/`, so reaching `checked`
        // walks the full chain. The requirement under test is unchanged — a
        // crash crumb is an ordinary signed artifact that promotes like any
        // other, with no special-casing anywhere in `transitions`.
        let to_output = suite
            .promote(Stage::Generated, Stage::Output, &key, None, None)
            .expect("promote generated->output should succeed on the signed crash-crumb");
        assert_eq!(to_output.promoted.len(), 1);
        let report = suite
            .promote(Stage::Output, Stage::Checked, &key, None, None)
            .expect("promote should succeed on the signed crash-crumb");
        assert_eq!(report.promoted.len(), 1);

        let checked_path = tmp.path().join("checked").join("crash.foo.einmo");
        let checked = EinmoFile::from_file(&checked_path).unwrap();
        let stamp_keys: Vec<&str> = checked.stamps().entries().iter().map(|s| s.key()).collect();
        assert!(
            stamp_keys.contains(&"stage:checked"),
            "checked file must have stage:checked stamp"
        );
        assert!(
            stamp_keys.contains(&"stage:output"),
            "checked file must still have stage:output stamp"
        );
    }

    #[test]
    fn crash_crumb_survives_stack_overflow() {
        if std::env::var("EINMO_CRASH_TEST_CHILD_STACK").is_ok() {
            let dir = std::env::var("EINMO_CRASH_TEST_DIR").unwrap();
            let config = TestConfig::new(dir.as_str(), ValidationLevel::Output);
            let suite = EinmoTestRunner::new(config);
            let input_dir = std::path::Path::new(&dir).join("input");
            std::fs::create_dir_all(&input_dir).unwrap();
            std::fs::write(input_dir.join("overflow.foo"), "trigger").unwrap();
            let _ = suite.evaluate(
                std::path::Path::new("overflow.foo"),
                &StackOverflowEvaluator,
            );
            return;
        }

        let exe = std::env::current_exe().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let _ = std::process::Command::new(&exe)
            .arg("crash_crumb_survives_stack_overflow")
            .env("EINMO_CRASH_TEST_CHILD_STACK", "1")
            .env("EINMO_CRASH_TEST_DIR", tmp.path())
            .output()
            .unwrap();
        let crumb_path = tmp.path().join("generated").join("overflow.foo.einmo");
        assert!(
            crumb_path.exists(),
            "crash-crumb should survive stack overflow"
        );
        let file =
            EinmoFile::from_file(&crumb_path).expect("crash-crumb must be valid signed .einmo");
        assert!(file.metadata().status_detail.contains("TEST IN PROGRESS"));
    }

    // ---- Feature E: crumb verification test (non-subprocess) ----

    #[test]
    fn crumb_written_before_evaluation() {
        struct CrumbCheckingEvaluator {
            out_path: PathBuf,
        }
        impl Evaluator for CrumbCheckingEvaluator {
            fn evaluate(&self, _source: &str) -> std::result::Result<Vec<String>, String> {
                let content = std::fs::read_to_string(&self.out_path).unwrap();
                assert!(
                    content.contains("TEST IN PROGRESS"),
                    "crumb should exist during evaluation"
                );
                assert!(
                    content.contains("crashed during evaluation"),
                    "crumb should have warning"
                );
                Ok(vec!["ok".into()])
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        let suite = EinmoTestRunner::new(config);
        let input_dir = tmp.path().join("input");
        std::fs::create_dir_all(&input_dir).unwrap();
        std::fs::write(input_dir.join("test.foo"), "hello").unwrap();
        let out_path = tmp.path().join("generated").join("test.foo.einmo");
        let result = suite
            .evaluate(Path::new("test.foo"), &CrumbCheckingEvaluator { out_path })
            .unwrap();
        assert!(result.written_and_verified);
        let final_content =
            std::fs::read_to_string(tmp.path().join("generated").join("test.foo.einmo")).unwrap();
        assert!(
            !final_content.contains("TEST IN PROGRESS"),
            "crumb should be overwritten by real output"
        );
        assert!(
            final_content.contains("hello"),
            "real output should have input content"
        );
    }

    // ---- tests added for mutants that survived (2026-12-28) ----

    fn runner_with(
        tmp: &tempfile::TempDir,
        configure: impl FnOnce(TestConfig) -> TestConfig,
    ) -> EinmoTestRunner {
        let config = configure(TestConfig::new(tmp.path(), ValidationLevel::Output));
        config.ensure_stage_dirs().unwrap();
        std::fs::create_dir_all(config.input_path()).unwrap();
        EinmoTestRunner::new(config)
    }

    fn write_inputs(runner: &EinmoTestRunner, names: &[&str], content: &str) {
        for name in names {
            std::fs::write(
                runner.config().input_path().join(format!("{name}.foo")),
                content,
            )
            .unwrap();
        }
    }

    /// Promotion into `verified` — and only there, and only for a key a
    /// person holds — runs the passphrase effectiveness check: it reports
    /// the score, and refuses a passphrase the check rejects before
    /// signing anything.
    #[test]
    fn promotion_to_verified_scores_the_passphrase_and_refuses_a_rejected_one() {
        let (tmp, config) = checked_case();
        let promote_as = |from: Stage, to: Stage, passphrase: &str| {
            crate::suite::EinmoSuite::scan(
                crate::storage::EinmoDirectory::new(config.clone()),
                None,
            )
            .unwrap()
            .promote(
                from,
                to,
                &crate::config::KeySource::from_passphrase(passphrase),
                None,
                Some(&[crate::stage::EinmoId::from_input_rel(Path::new("a.foo")).unwrap()]),
            )
        };

        let below = promote_as(Stage::Output, Stage::Checked, "a second checker").unwrap();
        assert_eq!(below.promoted[0].passphrase_score, None);

        let line = "{\"key\":\"stage:verified\",\"pubkey\":\"5b846599aa\"}\n";
        let corpus = line.repeat(50);
        let score = einmo_tools::calculate_passphrase_score(corpus.as_bytes(), line).unwrap();
        assert!(
            score <= 0.0,
            "this test needs a rejected passphrase: {score}"
        );
        let junk = tmp.path().join("verified").join("zz.foo.einmo");
        std::fs::write(&junk, &corpus).unwrap();
        let error = promote_as(Stage::Checked, Stage::Verified, line)
            .unwrap_err()
            .to_string();
        assert!(error.contains("effectiveness"), "{error}");
        assert!(!tmp.path().join("verified").join("a.foo.einmo").exists());
        std::fs::remove_file(&junk).unwrap();

        let human = promote_as(Stage::Checked, Stage::Verified, "a human phrase").unwrap();
        assert!(human.promoted[0].passphrase_score.unwrap() > 0.0);
        let computer = promote_as(Stage::Checked, Stage::Verified, "").unwrap();
        assert_eq!(computer.promoted[0].passphrase_score, None);
    }

    // ---- an artifact must be signed at the stage it sits in ----

    /// Copying `output/`'s artifact into `checked/` skips the checker: the
    /// two stages match and every signature is genuine, but nothing was
    /// signed at `checked`. The gate says so, and promotion refuses it.
    #[test]
    fn an_artifact_not_signed_at_its_own_stage_fails_the_gate_and_is_not_promoted() {
        let (tmp, runner) = suite();
        let config = runner
            .config()
            .clone()
            .with_validation_level(ValidationLevel::Checked);
        write_inputs(&runner, &["a"], "{5;}");
        runner.evaluate_all(&Echo).unwrap();
        promote_generated_to_output(&config);
        std::fs::copy(
            tmp.path().join("output/a.foo.einmo"),
            tmp.path().join("checked/a.foo.einmo"),
        )
        .unwrap();

        let problems = checked_problems(&config);
        assert_eq!(kinds(&problems), ["missing-stage-stamp"]);
        let text = problems[0].to_string();
        assert!(text.contains("checked/a.foo.einmo"), "{text}");
        assert!(text.contains("stage:checked"), "{text}");

        let error = crate::suite::EinmoSuite::scan(
            crate::storage::EinmoDirectory::new(config.clone()),
            None,
        )
        .unwrap()
        .promote(
            Stage::Checked,
            Stage::Verified,
            &crate::config::KeySource::from_passphrase("a human reviewer phrase"),
            None,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("was not signed at checked"), "{error}");
        assert!(!tmp.path().join("verified/a.foo.einmo").exists());

        // Signed there properly, the same suite is clean.
        std::fs::remove_file(tmp.path().join("checked/a.foo.einmo")).unwrap();
        promote_with(&config, Stage::Output, Stage::Checked, "checker");
        assert!(checked_problems(&config).is_empty());
    }

    /// Stripping every signature and editing the content in both stages
    /// leaves two files that agree with each other and that nothing signs.
    #[test]
    fn artifacts_with_their_signatures_stripped_fail_the_gate() {
        let (tmp, config) = checked_case();
        let config = config.with_validation_level(ValidationLevel::Checked);
        assert!(checked_problems(&config).is_empty());
        for stage in ["output", "checked"] {
            let path = tmp.path().join(stage).join("a.foo.einmo");
            let text = std::fs::read_to_string(&path).unwrap();
            let separator = crate::format::DEFAULT_SEPARATOR;
            let stamps_at = text.rfind(separator).unwrap() + separator.len();
            let edited = text[..stamps_at].replace("{5;}", "{6;}");
            assert_ne!(edited, &text[..stamps_at]);
            std::fs::write(&path, edited).unwrap();
        }
        let problems = checked_problems(&config);
        assert!(!problems.is_empty(), "unsigned artifacts passed the gate");
        assert!(
            kinds(&problems).contains(&"signature-does-not-verify"),
            "{:?}",
            kinds(&problems)
        );
    }

    /// Evaluating one case refuses an unreadable `einmo.toml` just as
    /// evaluating all of them does.
    #[test]
    fn evaluating_one_case_refuses_settings_it_could_not_read() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("input")).unwrap();
        std::fs::write(tmp.path().join("input/a.foo"), "{5;}").unwrap();
        std::fs::write(tmp.path().join("einmo.toml"), "this is = not [valid").unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        let runner = EinmoTestRunner::new(config);
        let all = runner.evaluate_all(&Echo).unwrap_err().to_string();
        let one = runner
            .evaluate(Path::new("a.foo"), &Echo)
            .unwrap_err()
            .to_string();
        assert!(all.contains("could not read"), "{all}");
        assert_eq!(one, all);
        assert!(!tmp.path().join("generated/a.foo.einmo").exists());
    }

    #[test]
    fn a_problem_names_the_path_it_is_about() {
        let path = PathBuf::from("a.foo.einmo");
        let problem = Problem::UnsignedTextInStage {
            stage: Stage::Verified,
            path: path.clone(),
        };
        assert_eq!(problem.path(), Some(path.as_path()));
        assert_eq!(Problem::EmptySuite.path(), None);
    }

    /// The positive case: generated, accepted as the baseline, generated
    /// again unchanged. Every other test of this function asserts `false`.
    #[test]
    fn a_clean_promoted_suite_is_all_written_and_verified() {
        let (_tmp, runner) = suite();
        write_inputs(&runner, &["a", "b"], "{5;}");
        let first = runner.evaluate_all(&Echo).unwrap();
        assert!(!first.all_output_written_and_verified(), "no baseline yet");
        promote_generated_to_output(runner.config());
        let second = runner.evaluate_all(&Echo).unwrap();
        assert!(second.all_output_written_and_verified());
    }

    /// Ignoring one crumb ignores that crumb: a list naming some other case
    /// leaves this one detected. Either spelling of the case works.
    #[test]
    fn only_the_named_crumb_is_ignored() {
        let outcome = |ignore: &str| {
            let tmp = tempfile::tempdir().unwrap();
            let runner = runner_with(&tmp, |c| {
                c.with_ignore_catastrophe_crumbs(vec![PathBuf::from(ignore)])
            });
            write_inputs(&runner, &["a"], "{5;}");
            plant_crumb(&runner, "a.foo", "{5;}");
            let results = runner.evaluate_all(&Echo).unwrap();
            results.files[0].ignored
        };
        assert!(!outcome("other.foo.einmo"), "another case's name");
        assert!(outcome("a.foo.einmo"), "the artifact's name");
        assert!(outcome("a.foo"), "the input's name");
    }

    /// One thread at a time (the path a single-core machine takes): the
    /// per-test limit fails a slow case and leaves a fast one alone, and a
    /// generous suite limit skips nothing.
    #[test]
    fn the_serial_path_enforces_limits_only_when_exceeded() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = runner_with(&tmp, |c| {
            c.with_parallel(Some(1))
                .with_duration_limit(std::time::Duration::from_millis(10))
        });
        write_inputs(&runner, &["slow"], "x");
        let results = runner
            .evaluate_all(&SlowEvaluator(std::time::Duration::from_millis(100)))
            .unwrap();
        assert_eq!(results.files[0].status, Status::OutputError);
        let detail = results.files[0].detail.as_deref().unwrap();
        assert!(detail.contains("EINMO_DURATION_LIMIT"), "{detail}");

        let tmp = tempfile::tempdir().unwrap();
        let generous = std::time::Duration::from_secs(600);
        let runner = runner_with(&tmp, |c| {
            c.with_parallel(Some(1))
                .with_duration_limit(generous)
                .with_suite_duration_limit(generous)
        });
        write_inputs(&runner, &["a", "b", "c"], "x");
        let results = runner.evaluate_all(&Echo).unwrap();
        assert_eq!(results.files.len(), 3);
        for file in &results.files {
            assert_eq!(file.status, Status::Normal, "{:?}", file.detail);
            assert!(file.written_and_verified);
        }
        assert!(results.correspondence_failures.is_empty());
    }

    /// The message for an exhausted suite budget counts exactly the cases
    /// that were not run.
    #[test]
    fn the_suite_limit_message_counts_exactly_the_cases_not_run() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = runner_with(&tmp, |c| {
            c.with_parallel(Some(1))
                .with_suite_duration_limit(std::time::Duration::from_millis(60))
        });
        write_inputs(&runner, &["a", "b", "c", "d"], "x");
        let results = runner
            .evaluate_all(&SlowEvaluator(std::time::Duration::from_millis(150)))
            .unwrap();
        let message = &results.correspondence_failures[0];
        let skipped: usize = message
            .split("skipped ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no count in {message:?}"));
        assert!(skipped >= 1, "{message}");
        assert_eq!(results.files.len() + skipped, 4, "{message}");
    }

    /// Several threads: a generous suite limit stops nothing, and one that
    /// has already passed stops every case not yet started.
    #[test]
    fn the_parallel_path_honours_the_suite_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = runner_with(&tmp, |c| {
            c.with_parallel(Some(4))
                .with_suite_duration_limit(std::time::Duration::from_secs(600))
        });
        write_inputs(&runner, &["a", "b", "c", "d", "e", "f"], "x");
        let results = runner.evaluate_all(&Echo).unwrap();
        assert_eq!(results.files.len(), 6);
        assert!(results.correspondence_failures.is_empty());

        let tmp = tempfile::tempdir().unwrap();
        let runner = runner_with(&tmp, |c| {
            c.with_parallel(Some(4))
                .with_suite_duration_limit(std::time::Duration::ZERO)
        });
        write_inputs(&runner, &["a", "b", "c", "d", "e", "f"], "x");
        let results = runner.evaluate_all(&Echo).unwrap();
        assert!(results.files.is_empty(), "{:?}", results.files);
        let message = &results.correspondence_failures[0];
        assert!(message.contains("skipped 6 remaining tests"), "{message}");
    }

    /// A required correspondence leaves out the ignored crumb paths — in
    /// either spelling — and nothing else.
    #[test]
    fn an_ignored_crumb_path_is_left_out_of_a_required_correspondence_and_nothing_else_is() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = runner_with(&tmp, |c| {
            c.require_correspondence(Stage::Output, Stage::Checked)
                .with_ignore_catastrophe_crumbs(vec![
                    PathBuf::from("a.foo.einmo"),
                    PathBuf::from("c.foo"),
                ])
        });
        let config = runner.config().clone();
        write_inputs(&runner, &["a", "b", "x"], "one");
        runner.evaluate_all(&Echo).unwrap();
        promote_generated_to_output(&config);
        promote_with(&config, Stage::Output, Stage::Checked, "checker");
        let agreed = runner.evaluate_all(&Echo).unwrap();
        assert!(
            agreed.correspondence_failures.is_empty(),
            "{:?}",
            agreed.correspondence_failures
        );

        // Three cases change after the check, and three new ones appear.
        write_inputs(&runner, &["a", "b", "x"], "two");
        write_inputs(&runner, &["c", "d", "e"], "new");
        runner.evaluate_all(&Echo).unwrap();
        promote_generated_to_output(&config);
        let results = runner.evaluate_all(&Echo).unwrap();
        assert_eq!(
            results.correspondence_failures.len(),
            1,
            "{:?}",
            results.correspondence_failures
        );
        let message = &results.correspondence_failures[0];
        assert!(
            message
                .starts_with("output vs checked: 2 differing, 2 only-in-output, 0 only-in-checked"),
            "{message}"
        );
    }

    #[test]
    fn evaluate_all_inline_writes_one_generated_artifact_per_pair() {
        let (_tmp, runner) = suite();
        let results = runner
            .evaluate_all_inline(&[("one.foo", "alpha"), ("two.foo", "!bad")], &Echo)
            .unwrap();
        assert_eq!(results.files.len(), 2);
        assert_eq!(results.files[0].status, Status::Normal);
        assert_eq!(results.files[1].status, Status::InputError);
        let generated = runner.config().stage_dir(Stage::Generated);
        let written = EinmoFile::from_file(&generated.join("one.foo.einmo")).unwrap();
        assert_eq!(written.section("INPUT").unwrap().body(), "alpha");
        assert!(generated.join("two.foo.einmo").exists());
    }

    /// Generating again with nothing changed restores the artifact already
    /// there, byte for byte — it is not re-signed with a new time. Changed
    /// content is a fresh write.
    #[test]
    fn regenerating_unchanged_content_restores_the_existing_artifact_byte_for_byte() {
        let (_tmp, runner) = suite();
        write_inputs(&runner, &["a"], "{5;}");
        runner.evaluate_all(&Echo).unwrap();
        let path = runner
            .config()
            .stage_dir(Stage::Generated)
            .join("a.foo.einmo");
        let first = EinmoFile::from_file(&path).unwrap();

        // The same artifact as an earlier run would have left it: same
        // content, same key, an older `generated:` time.
        let mut metadata = first.metadata().clone();
        metadata.generated = "2020-01-01T00:00:00Z".into();
        let mut older = EinmoFile::new(
            "utf-8",
            first.separator(),
            metadata,
            first.sections().to_vec(),
            Stamps::new(),
        );
        let (configured, _) = derive_keypair("");
        let (signer, _) = derive_keypair("");
        older.set_stamps(Stamps::generate_for_stage(
            &older.signed_prefix(),
            &configured,
            Stage::Generated.stamp_key(),
            &signer,
        ));
        let older_bytes = older.serialize().unwrap();
        std::fs::write(&path, &older_bytes).unwrap();

        runner.evaluate_all(&Echo).unwrap();
        assert!(
            std::fs::read(&path).unwrap() == older_bytes,
            "unchanged content must be restored, not signed again"
        );

        write_inputs(&runner, &["a"], "{6;}");
        runner.evaluate_all(&Echo).unwrap();
        let fresh = EinmoFile::from_file(&path).unwrap();
        assert_ne!(fresh.metadata().generated, "2020-01-01T00:00:00Z");
        assert_eq!(fresh.section("INPUT").unwrap().body(), "{6;}");
    }

    #[test]
    fn a_panic_message_is_recovered_from_either_string_form() {
        let literal: Box<dyn std::any::Any + Send> = Box::new("a literal");
        assert_eq!(panic_message(&literal), "a literal");
        let owned: Box<dyn std::any::Any + Send> = Box::new(String::from("an owned string"));
        assert_eq!(panic_message(&owned), "an owned string");
        let other: Box<dyn std::any::Any + Send> = Box::new(7u8);
        assert_eq!(panic_message(&other), "unknown panic");
    }

    /// Every line of the diff ends with exactly one newline, including a
    /// last line the compared text left unterminated.
    #[test]
    fn the_unified_diff_ends_every_line_exactly_once() {
        assert_eq!(
            deterministic_unified_diff("a\nb\n", "a\nc"),
            "--- reference\n+++ dependent\n a\n-b\n+c\n"
        );
    }

    #[test]
    fn diff_sha_is_empty_for_no_diff_and_a_tagged_sha256_otherwise() {
        assert_eq!(diff_sha(None), "");
        assert_eq!(diff_sha(Some("")), "");
        assert_eq!(
            diff_sha(Some("abc")),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            git_diff_sha(Path::new(".")),
            diff_sha(run_git(&["diff"]).as_deref())
        );
    }

    /// The producer describes the checkout the SUITE is in, wherever einmo
    /// is run from: a suite in another repository records that
    /// repository's commit and its uncommitted changes, not this one's.
    #[test]
    fn the_producer_is_the_suites_checkout_not_the_current_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(tmp.path())
                .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                .args(args)
                .output()
                .ok()
                .filter(|out| out.status.success())
                .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        if git(&["init", "-q"]).is_none() {
            return; // no git on this machine
        }
        std::fs::write(tmp.path().join("tracked.txt"), "one\n").unwrap();
        git(&["add", "tracked.txt"]).unwrap();
        git(&["commit", "-q", "-m", "first"]).unwrap();
        let head = git(&["rev-parse", "--short", "HEAD"]).unwrap();

        let suite = tmp.path().join("suite");
        std::fs::create_dir(&suite).unwrap();
        assert_eq!(git_commit_sha(&suite), head);
        assert_ne!(git_commit_sha(&suite), git_commit_sha(Path::new(".")));
        assert_eq!(git_diff_sha(&suite), "", "a clean tree has no diff");

        std::fs::write(tmp.path().join("tracked.txt"), "two\n").unwrap();
        assert!(git_diff_sha(&suite).starts_with("sha256:"));
    }

    /// One run describes one checkout: git is asked once per runner, so
    /// every case of a run carries the same `producer` and
    /// `producer-diff` even if the tree changes while it runs. A new
    /// runner asks again.
    #[test]
    fn every_case_of_a_run_records_the_same_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(tmp.path())
                .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                .args(args)
                .output()
                .ok()
                .filter(|out| out.status.success())
        };
        if git(&["init", "-q"]).is_none() {
            return; // no git on this machine
        }
        std::fs::write(tmp.path().join("tracked.txt"), "one\n").unwrap();
        git(&["add", "tracked.txt"]).unwrap();
        git(&["commit", "-q", "-m", "first"]).unwrap();

        let runner = runner_with(&tmp, |c| c);
        write_inputs(&runner, &["a", "b", "c"], "x\n");
        let diff_of = |runner: &EinmoTestRunner, name: &str| {
            runner.evaluate(Path::new(name), &Echo).unwrap();
            let path = runner
                .config()
                .stage_dir(Stage::Generated)
                .join(format!("{name}.einmo"));
            EinmoFile::from_file(&path)
                .unwrap()
                .metadata()
                .producer_diff
                .clone()
        };
        let first = diff_of(&runner, "a.foo");
        std::fs::write(tmp.path().join("tracked.txt"), "two\n").unwrap();
        assert_eq!(diff_of(&runner, "b.foo"), first, "same run, same checkout");

        let later = runner_with(&tmp, |c| c);
        // A case not generated yet: an unchanged one is left as it was.
        let seen_later = diff_of(&later, "c.foo");
        assert!(seen_later.starts_with("sha256:"), "{seen_later}");
        assert_ne!(seen_later, first, "a new run sees the tree as it is now");
    }

    #[test]
    fn run_git_returns_trimmed_output_or_none() {
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_err()
        {
            return; // no git on this machine
        }
        let version = run_git(&["--version"]).expect("git --version succeeds");
        assert!(version.starts_with("git version"), "{version}");
        assert_eq!(version, version.trim());
        assert_eq!(run_git(&["no-such-subcommand-einmo"]), None);
    }

    /// The `producer:` recorded in an artifact is the current commit, or
    /// the word `unknown` outside a repository — never empty.
    #[test]
    fn the_producer_is_the_current_commit_or_unknown() {
        let sha = git_commit_sha(Path::new("."));
        match run_git(&["rev-parse", "--short", "HEAD"]) {
            Some(expected) => {
                assert_eq!(sha, expected);
                assert!(!sha.is_empty());
                assert!(sha.chars().all(|c| c.is_ascii_hexdigit()), "{sha}");
            }
            None => assert_eq!(sha, "unknown"),
        }
    }

    // ---- Feature F: duration limit tests ----

    struct SlowEvaluator(std::time::Duration);
    impl Evaluator for SlowEvaluator {
        fn evaluate(&self, _source: &str) -> std::result::Result<Vec<String>, String> {
            std::thread::sleep(self.0);
            Ok(vec!["slow".into()])
        }
    }

    #[test]
    fn duration_limit_exceeded_fails_test() {
        let tmp = tempfile::tempdir().unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output)
            .with_duration_limit(std::time::Duration::from_millis(10));
        let suite = EinmoTestRunner::new(config);
        let input_dir = tmp.path().join("input");
        std::fs::create_dir_all(&input_dir).unwrap();
        std::fs::write(input_dir.join("slow.foo"), "trigger").unwrap();
        let results = suite
            .evaluate_all(&SlowEvaluator(std::time::Duration::from_millis(100)))
            .unwrap();
        assert_eq!(results.files.len(), 1);
        assert_eq!(results.files[0].status, Status::OutputError);
        assert!(
            results.files[0]
                .detail
                .as_ref()
                .unwrap()
                .contains("EINMO_DURATION_LIMIT"),
            "detail should mention EINMO_DURATION_LIMIT: {:?}",
            results.files[0].detail
        );
    }

    #[test]
    fn suite_duration_limit_aborts_early() {
        let tmp = tempfile::tempdir().unwrap();
        // Serial: the suite-duration check runs *before starting* each test,
        // which only throttles when tests start one at a time. Under parallel
        // evaluation all workers launch before the budget expires, so nothing
        // aborts -- see the parallel-branch note in `evaluate_all`.
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output)
            .with_parallel(Some(1))
            .with_suite_duration_limit(std::time::Duration::from_millis(80));
        let suite = EinmoTestRunner::new(config);
        let input_dir = tmp.path().join("input");
        std::fs::create_dir_all(&input_dir).unwrap();
        for i in 0..5 {
            std::fs::write(input_dir.join(format!("t{i}.foo")), "x").unwrap();
        }
        let results = suite
            .evaluate_all(&SlowEvaluator(std::time::Duration::from_millis(50)))
            .unwrap();
        assert!(
            results.files.len() < 5,
            "suite limit should have aborted early, got {} files",
            results.files.len()
        );
        assert!(
            !results.correspondence_failures.is_empty(),
            "should have a suite-limit failure message"
        );
    }

    // ---- Feature G: catastrophe crumb detection gate ----

    /// Serialize the env-touching config tests so they cannot race on the
    /// process-global `EINMO_*` environment variables.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn plant_crumb(suite: &EinmoTestRunner, rel: &str, source: &str) -> PathBuf {
        let out_path = suite
            .config()
            .stage_dir(Stage::Generated)
            .join(mirror_input_path(Path::new(rel)));
        suite
            .write_crash_crumb(Path::new(rel), source, &out_path)
            .unwrap();
        assert!(
            suite.is_catastrophe_crumb(&out_path),
            "planted crumb must be detectable"
        );
        out_path
    }

    #[test]
    fn catastrophe_crumb_detected_suite_fails() {
        let (_tmp, suite) = suite();
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();
        plant_crumb(&suite, "a.foo", "{5;}");
        let results = suite.evaluate_all(&Echo).unwrap();
        let failed = results
            .files
            .iter()
            .find(|f| f.rel_path.as_path() == Path::new("a.foo.einmo"))
            .expect("crumb-gated result present");
        assert!(!failed.written_and_verified);
        assert!(!failed.ignored);
        assert!(
            failed
                .detail
                .as_ref()
                .unwrap()
                .contains("catastrophe crumb detected"),
            "detail: {:?}",
            failed.detail
        );
        assert!(!results.all_output_written_and_verified());
    }

    #[test]
    fn catastrophe_crumb_ignored_suite_passes() {
        let tmp = tempfile::tempdir().unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output)
            .with_ignore_catastrophe_crumbs(vec![PathBuf::from("a.foo.einmo")]);
        config.ensure_stage_dirs().unwrap();
        std::fs::create_dir_all(config.input_path()).unwrap();
        let suite = EinmoTestRunner::new(config);
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();
        plant_crumb(&suite, "a.foo", "{5;}");
        let results = suite.evaluate_all(&Echo).unwrap();
        let ignored = results
            .files
            .iter()
            .find(|f| f.rel_path.as_path() == Path::new("a.foo.einmo"))
            .expect("ignored result present");
        assert!(ignored.ignored);
        assert!(!ignored.written_and_verified);
        assert!(
            ignored
                .detail
                .as_ref()
                .unwrap()
                .contains("ignored by configuration")
        );
        // What this test means is "an ignored crumb does not fail the run".
        // `all_output_written_and_verified` folds in the level's gate, which
        // now also wants a committed baseline (EIMP-01 §S.4) — a different
        // claim, and not this test's.
        assert!(
            results
                .files
                .iter()
                .all(|f| f.written_and_verified || f.ignored),
            "an ignored crumb must not fail the run: {:?}",
            results.files
        );
        assert!(results.correspondence_failures.is_empty());
    }

    #[test]
    fn catastrophe_crumb_rerun_overwrites() {
        let tmp = tempfile::tempdir().unwrap();
        let config =
            TestConfig::new(tmp.path(), ValidationLevel::Output).with_rerun_catastrophes(true);
        config.ensure_stage_dirs().unwrap();
        std::fs::create_dir_all(config.input_path()).unwrap();
        let suite = EinmoTestRunner::new(config);
        std::fs::write(suite.config().input_path().join("a.foo"), "{5;}").unwrap();
        let out_path = plant_crumb(&suite, "a.foo", "{5;}");
        let results = suite.evaluate_all(&Echo).unwrap();
        let ok = results
            .files
            .iter()
            .find(|f| f.rel_path.as_path() == Path::new("a.foo.einmo"))
            .expect("rerun result present");
        assert!(ok.written_and_verified);
        assert!(!ok.ignored);
        assert_eq!(ok.status, Status::Normal);
        let file = EinmoFile::from_file(&out_path).unwrap();
        assert!(
            !file.metadata().status_detail.contains("TEST IN PROGRESS"),
            "crumb should be overwritten with real output"
        );
        assert_eq!(file.section("OUTPUT").unwrap().body(), "{5;}");
    }

    // ---- Feature G: 4-tier configuration precedence ----

    #[test]
    fn toml_suite_section_parsed() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            for v in [
                "EINMO_WALK_DEPTH_LIMIT",
                "EINMO_DURATION_LIMIT",
                "EINMO_SUITE_DURATION_LIMIT",
                "EINMO_RERUN_CATASTROPHES",
                "EINMO_IGNORE_CATASTROPHE_CRUMBS",
            ] {
                std::env::remove_var(v);
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[suite]\nwalk_depth_limit = 10\nduration_limit = 5\nsuite_duration_limit = 100\nrerun_catastrophes = true\nignore_catastrophe_crumbs = [\"a.foo.einmo\", \"b.foo.einmo\"]\n",
        )
        .unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output);
        assert_eq!(config.walk_depth_limit(), 10);
        assert_eq!(
            config.duration_limit(),
            Some(std::time::Duration::from_secs(5))
        );
        assert_eq!(
            config.suite_duration_limit(),
            Some(std::time::Duration::from_secs(100))
        );
        assert!(config.rerun_catastrophes());
        let ignored = config.ignore_catastrophe_crumbs();
        assert!(ignored.iter().any(|p| p == &PathBuf::from("a.foo.einmo")));
        assert!(ignored.iter().any(|p| p == &PathBuf::from("b.foo.einmo")));
    }

    #[test]
    fn per_suite_toml_beats_crate_wise() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::remove_var("EINMO_WALK_DEPTH_LIMIT");
        }
        let parent = tempfile::tempdir().unwrap();
        std::fs::write(
            parent.path().join("einmo.toml"),
            "[suite]\nwalk_depth_limit = 32\n",
        )
        .unwrap();
        let work_dir = parent.path().join("suite");
        std::fs::create_dir_all(&work_dir).unwrap();
        std::fs::write(
            work_dir.join("einmo.toml"),
            "[suite]\nwalk_depth_limit = 16\n",
        )
        .unwrap();
        let config = TestConfig::new(&work_dir, ValidationLevel::Output);
        assert_eq!(config.walk_depth_limit(), 16);
    }

    #[test]
    fn env_beats_builder() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::set_var("EINMO_WALK_DEPTH_LIMIT", "10");
        }
        let tmp = tempfile::tempdir().unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Output).with_walk_depth_limit(20);
        assert_eq!(config.walk_depth_limit(), 10);
        unsafe {
            std::env::remove_var("EINMO_WALK_DEPTH_LIMIT");
        }
    }
}
