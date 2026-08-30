//! Einmo — directory-based, cryptographically signed snapshot testing with a
//! four-stage promotion pipeline (`generated` → `output` → `checked` →
//! `verified`), with a nested `flagged/` sink at every stage.
//!
//! Einmo is **standalone**: it depends on no other workspace crate and
//! reimplements its signing/format machinery from scratch, so it can be
//! promoted to its own repository later (FOOP-92 §1).
//!
//! # The four stages
//!
//! Each test suite has a work directory with an `input/` tree and four stage
//! directories (`generated/`, `output/`, `checked/`, `verified/`) that mirror
//! the `input/` tree at any depth. Every generated output is timestamped and
//! signed; promotion between stages appends a stamp and is a deliberate act,
//! never an automated `accept`.
//!
//! A valid stamp proves that its public key signed the format-defined bytes.
//! It does not by itself prove human identity, repository provenance, CI or
//! release approval, or filesystem durability (EIMP 31).
//!
//! # Verify-on-inspect
//!
//! Any operation that reads a `.einmo` file verifies *all* its stamps first;
//! a tampered file is refused, never operated on. The pure verification path
//! lives in [`verify`] with no filesystem/tty/Argon2 dependency (WASM-ready).

mod case;
mod cli;
mod collation;
mod compare;
mod config;
mod corpus_signer;
mod einmo_suite;
mod error;
mod format;
mod journal;
mod review;
mod review_server;
mod signature;
mod stage;
mod storage;
mod suite;
mod suite_lock;
mod transitions;
mod verify;

pub use case::{EinmoCase, PromoteOutcome, StageAgreement, StagePairAgreement};
pub use cli::cli_main;
pub use collation::Collation;
pub use compare::{ComparisonResult, DiffEntry, MatchSections, compare};
pub use config::{
    KeyCascadeInputs, KeySource, Perspective, PerspectiveOf, StageDirs, TestConfig,
    resolve_stage_key,
};
pub use corpus_signer::{CorpusSigner, SectionDigest, SectionManifest, SectionSig};
pub use einmo_suite::{
    EinmoTestRunner, Evaluator, FailurePolicy, FileResult, Problem, SuiteIntegrity, TestResults,
    ValidationLevel, check_suite_integrity, count_flagged,
};
pub use error::EinmoError;
pub use format::{EinmoFile, Metadata, Section, Status};
pub use journal::{
    Journal, JournalDecision, JournalEvent, JournalLevel, JournalLine, journal_dir, journal_path,
};
pub use review::{
    ActiveClaim, Decision, DiffHunks, DiffLine, EinmoReview, Executed, ExecutionPlan,
    ExecutionReport, PlannedAction, ReviewItem, ReviewMode, ReviewOpts, SectionDiff, SignerSet,
    VerifiedBody,
};
pub use review_server::{
    ApiError, AppState, DiffLineResponse, DiffResponse, SectionDiffResponse, SessionId,
    private_socket_path, router, router_tcp, serve_tcp, serve_uds,
};
pub use signature::{Stamp, StampRole, Stamps};
pub use stage::{EinmoId, Stage};
pub use storage::{ArtifactLocation, EinmoDirectory, EinmoStorage};
pub use suite::{CorpusSignatureUpdate, DirectoryNode, EinmoSuite};
pub use suite_lock::{SuiteLock, suite_lock_path};
pub use transitions::{
    FlagReport, NoteReport, PromotionReport, RetractReport, SignatureReport, confirm_signatures,
    promote_flag_to_note,
};
pub use verify::{
    FileVerification, StampVerification, VerificationReport, verify, verify_all, verify_bytes,
};

#[cfg(test)]
mod documentation_tests {
    use std::path::{Path, PathBuf};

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

    #[test]
    fn documentation_links_resolve() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let documents = [
            (root.join("README.md"), include_str!("../README.md")),
            (
                root.join("docs/eimp/EIMP-31.md"),
                include_str!("../docs/eimp/EIMP-31.md"),
            ),
            (
                root.join("docs/eimp/EIMP-31.plan.md"),
                include_str!("../docs/eimp/EIMP-31.plan.md"),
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
