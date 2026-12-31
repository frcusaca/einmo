//! Einmo — directory-based, cryptographically signed snapshot testing with a
//! four-stage promotion pipeline (`generated` → `output` → `checked` →
//! `verified`), with a nested `flagged/` sink at every stage.
//!
//! Einmo implements its envelope format and signing machinery itself, on
//! audited cryptographic crates, and depends on nothing from the Foolish
//! project it was extracted from.
//!
//! # The four stages
//!
//! Each test suite has a work directory with an `input/` tree and four stage
//! directories (`generated/`, `output/`, `checked/`, `verified/`) that mirror
//! the `input/` tree at any depth. Every generated output is timestamped and
//! signed; promotion between stages appends a stamp and is a deliberate act,
//! never an automated `accept`. The legal promotions are exactly the three
//! adjacent ones; stages cannot be skipped.
//!
//! # What a signature establishes
//!
//! A valid stamp proves that its public key signed the bytes the format
//! defines. It does not by itself prove who holds that key, a source
//! repository or commit, CI or release approval, or filesystem durability.
//! The `Verified` gate additionally requires a `stage:verified` stamp on every
//! artifact, rejects the well-known empty-passphrase key on any of them, and
//! matches a configured reviewer key when one is set — see `README.md`
//! §"Current integrity claims and boundaries" for the full statement.
//!
//! # Verify-on-inspect
//!
//! Any operation that reads a `.einmo` file verifies *all* its stamps first;
//! a tampered file is refused, never operated on. The pure verification path
//! lives in [`verify`] with no filesystem/tty/Argon2 dependency (WASM-ready).

mod case;
mod census;
pub mod claim;
mod cli;
mod collation;
mod compare;
pub mod composite;
mod config;
mod corpus_signer;
pub mod delegation;
mod einmo_suite;
mod error;
mod format;
mod journal;
pub mod render;
mod review;
mod review_server;
mod signature;
mod signature_suite;
mod stage;
mod storage;
mod suite;
mod suite_lock;
mod transitions;
mod verify;

pub use case::{EinmoCase, PromoteOutcome, StageAgreement, StagePairAgreement};
pub use census::{
    LEGACY_SIGNATURE_SUITE, SignerClass, SignerClassifier, SignerCount, StageCensus, StampCensus,
    classify_signer, stamp_census,
};
pub use cli::{cli_main, quiet_on_a_closed_pipe};
pub use collation::Collation;
pub use compare::{ComparisonResult, DiffEntry, MatchSections, compare};
pub use config::{
    KeyCascadeInputs, KeySource, Perspective, PerspectiveOf, StageDirs, TestConfig,
    resolve_stage_key,
};
pub use config::{
    MIN_KEY_PREFIX_HEX, SHORT_PASSPHRASE_CHARS, key_prefix_weakness, passphrase_guessability,
};
pub use corpus_signer::{CorpusSigner, SectionDigest, SectionManifest, SectionSig};
pub use einmo_suite::{
    EinmoTestRunner, Evaluator, FailurePolicy, FileResult, Problem, RaisedFlag, SuiteIntegrity,
    TestResults, ValidationLevel, check_suite_integrity, count_flagged, raised_flags,
};
pub use error::EinmoError;
pub use format::{EinmoFile, Metadata, Section, Status};
pub use journal::{
    Journal, JournalDecision, JournalEvent, JournalLevel, JournalLine, journal_dir, journal_path,
};
pub use review::{
    ActiveClaim, Coverage, CoveredCase, Decision, DiffHunks, DiffLine, EinmoReview, Executed,
    ExecutionPlan, ExecutionReport, PlannedAction, Provenance, ReviewItem, ReviewMode, ReviewOpts,
    SectionDiff, SignerSet, StampSummary, VerifiedBody,
};
pub use review_server::{
    ApiError, AppState, DiffLineResponse, DiffResponse, SectionDiffResponse, SessionId, bind_tcp,
    private_socket_path, router, router_tcp, serve_tcp, serve_tcp_on, serve_uds,
};
pub use signature::{Stamp, StampRole, Stamps};
pub use signature_suite::{SignatureSuite, SuiteStatus};
pub use stage::{EinmoId, Stage};
pub use storage::{ArtifactLocation, EinmoDirectory, EinmoStorage};
pub use suite::{
    CorpusSignatureUpdate, DirectoryNode, EinmoSuite, PromotionEffect, PromotionTerms,
};
pub use suite_lock::{SuiteLock, live_review_socket, suite_lock_path};
pub use transitions::{
    FlagReport, NoteReport, PromotionReport, RestampReport, RetractReport, SignatureReport,
    confirm_signatures, confirm_stage_signatures, promote_flag_to_note,
};
pub use verify::{
    FileVerification, StampVerification, VerificationReport, verify, verify_all, verify_bytes,
};

#[cfg(test)]
mod documentation_tests {
    use std::path::{Path, PathBuf};

    /// Every `](destination)` in `markdown` that points inside the repository
    /// (not a URL, a same-page anchor, or a mail link).
    fn local_markdown_destinations(markdown: &str) -> impl Iterator<Item = &str> {
        markdown.split("](").skip(1).filter_map(|tail| {
            let destination = tail.split_once(')')?.0;
            (!destination.starts_with("http://")
                && !destination.starts_with("https://")
                && !destination.starts_with('#')
                && !destination.starts_with("mailto:"))
            .then_some(destination)
        })
    }

    /// The documents that state einmo's current claims (`EIMP-41` §S.6) must
    /// not point a reader at a file that is not there.
    #[test]
    fn documentation_links_resolve() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let documents = [
            (root.join("README.md"), include_str!("../README.md")),
            (
                root.join("zweimomo/README.md"),
                include_str!("../zweimomo/README.md"),
            ),
            (
                root.join("docs/eimp/EIMP-41.md"),
                include_str!("../docs/eimp/EIMP-41.md"),
            ),
            (
                root.join("docs/eimp/EIMP-41.plan.md"),
                include_str!("../docs/eimp/EIMP-41.plan.md"),
            ),
        ];

        for (document, markdown) in documents {
            let parent = document.parent().expect("document path has a parent");
            for destination in local_markdown_destinations(markdown) {
                let path_only = destination
                    .split_once('#')
                    .map_or(destination, |(path, _)| path);
                let resolved = parent.join(Path::new(path_only));
                assert!(
                    resolved.exists(),
                    "{} links to missing local target {destination:?}",
                    document.display()
                );
            }
        }
    }
}
