//! Verify-on-inspect: the pure verification path plus the `verify` walk.
//!
//! The core verification functions ([`verify_bytes`], [`verify_all`]) touch
//! **no filesystem, no tty, and no Argon2** — they only re-check Ed25519
//! signatures already present in a parsed [`EinmoFile`]. That keeps them
//! WASM-targetable (FOOP-92 Proposal C). The single fs-touching convenience,
//! [`EinmoFile::from_file`], is a thin `fs::read` + [`verify_bytes`] wrapper and
//! is the *only* item here that reads a file.

use std::path::{Path, PathBuf};

use crate::config::TestConfig;
use crate::error::{EinmoError, Result};
use crate::format::EinmoFile;
use crate::signature::StampCheck;
use crate::stage::{Stage, walk_input_tree};
use crate::transitions::normalize_file_path;

// ---------------------------------------------------------------------------
// Pure verification (no fs / tty / argon2 — WASM-targetable)
// ---------------------------------------------------------------------------

/// Per-stamp verification verdict for an [`EinmoFile`].
pub type StampVerification = StampCheck;

/// The result of observing an optional artifact at a mutation boundary.
///
/// Keeping invalid bytes distinct from absence prevents callers from turning
/// verification failure into permission to overwrite an existing artifact.
pub(crate) enum ReadState<T> {
    Absent,
    Verified(T),
    Invalid(ArtifactInvalidity),
}

/// Why bytes present at an artifact location failed verify-on-inspect.
pub(crate) enum ArtifactInvalidity {
    Malformed(String),
    SignatureInvalid(String),
}

impl ArtifactInvalidity {
    pub(crate) fn into_error(self, context: impl std::fmt::Display) -> EinmoError {
        match self {
            Self::Malformed(detail) => EinmoError::Parse(format!("{context}: {detail}")),
            Self::SignatureInvalid(detail) => {
                EinmoError::Verification(format!("{context}: {detail}"))
            }
        }
    }
}

/// Verify optional artifact bytes without collapsing invalid content into
/// absence.
pub(crate) fn classify_optional_bytes(bytes: Option<Vec<u8>>) -> ReadState<EinmoFile> {
    let Some(bytes) = bytes else {
        return ReadState::Absent;
    };
    match verify_bytes(&bytes) {
        Ok(file) => ReadState::Verified(file),
        Err(EinmoError::Verification(detail)) => {
            ReadState::Invalid(ArtifactInvalidity::SignatureInvalid(detail))
        }
        Err(EinmoError::Parse(detail)) => ReadState::Invalid(ArtifactInvalidity::Malformed(detail)),
        Err(other) => ReadState::Invalid(ArtifactInvalidity::Malformed(other.to_string())),
    }
}

/// Verify every stamp of an already-parsed file against its own signed prefix.
#[must_use]
pub fn verify_all(file: &EinmoFile) -> Vec<StampVerification> {
    file.verify_all()
}

/// Parse `bytes` and verify all stamps; return the file only if the chain is
/// fully valid (verify-on-inspect).
///
/// # Errors
///
/// Returns [`EinmoError::Parse`] on a malformed envelope, or
/// [`EinmoError::Verification`] if any stamp fails.
pub fn verify_bytes(bytes: &[u8]) -> Result<EinmoFile> {
    let file = EinmoFile::parse(bytes)?;
    // A file with no stage stamp is not a signed file. Every stamp it has
    // may be genuine — the certification stamps sign keys — and still no
    // signature covers a byte of its content.
    if !file
        .stamps()
        .entries()
        .iter()
        .any(crate::signature::Stamp::signs_content)
    {
        return Err(EinmoError::Verification(
            "no stamp signs this file's content: it is unsigned".into(),
        ));
    }
    // Verify against the ACTUAL file bytes up to the STAMPS section, not the
    // recomputed canonical form. This detects metadata whitespace tampering
    // that `parse()` would normalize away (e.g. extra spaces after a `key:`).
    let raw_prefix = raw_signed_prefix(bytes, &file)?;
    let checks = file.stamps().verify_chain(raw_prefix);
    let failed: Vec<&str> = checks
        .iter()
        .filter(|c| !c.ok)
        .map(|c| c.key.as_str())
        .collect();
    if !failed.is_empty() {
        return Err(EinmoError::Verification(format!(
            "stamp(s) failed: {}",
            failed.join(", ")
        )));
    }
    refuse_unless_canonical(bytes, &file)?;
    Ok(file)
}

/// Refuse a file that is not, byte for byte, what einmo writes for what it
/// read from it (one newline at the very end aside).
///
/// Everything einmo shows, compares and signs comes from the parsed file.
/// Bytes the parser tolerates and does not keep — a metadata line it does
/// not know, blank lines between stamps, other spacing — would sit in a
/// signed artifact and be shown by no command; and a promotion, which
/// writes einmo's own form, would sign a destination whose earlier stamps
/// no longer verify. The maintainer decided 2026-12-29 that such a file is
/// refused (ledger D98, D106).
fn refuse_unless_canonical(bytes: &[u8], file: &EinmoFile) -> Result<()> {
    let canonical = file.serialize()?;
    let trimmed = |b: &'_ [u8]| -> usize { b.strip_suffix(b"\n").map_or(b.len(), <[u8]>::len) };
    let (given, written) = (&bytes[..trimmed(bytes)], &canonical[..trimmed(&canonical)]);
    if given == written {
        return Ok(());
    }
    let at = given
        .iter()
        .zip(written)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| given.len().min(written.len()));
    let line = given[..at].iter().filter(|&&b| b == b'\n').count() + 1;
    Err(EinmoError::Verification(format!(
        "not written as einmo writes it (first difference on line {line}): the file \
         holds bytes that einmo reads past and no command shows"
    )))
}

/// Extract the raw bytes from the start of the file up to (not including) the
/// STAMPS section's content — i.e. everything up to and including the separator
/// that introduces the STAMPS section. This is the byte range that stage stamps
/// sign as "prior bytes".
///
/// The file layout is:
/// ```text
/// header_line\n
/// <metadata>
/// SEP <body1> SEP <body2> SEP ... SEP <stamps>
/// ```
/// The signed prefix includes the header, metadata, every body, and the final
/// separator that introduces STAMPS. So we must find the `(num_bodies + 1)`-th
/// occurrence of `separator` after the header line.
fn raw_signed_prefix<'a>(bytes: &'a [u8], file: &EinmoFile) -> Result<&'a [u8]> {
    let separator = file.separator().as_bytes();
    let num_bodies = file.sections().len();
    // Skip the header line (everything up to and including the first LF).
    let header_end = bytes
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| EinmoError::Parse("missing header newline".into()))?;
    let mut search_from = header_end + 1;
    let mut prefix_end = 0usize;
    for i in 0..(num_bodies + 1) {
        match find_subsequence(&bytes[search_from..], separator) {
            Some(pos) => {
                prefix_end = search_from + pos + separator.len();
                search_from = prefix_end;
            }
            None => {
                return Err(EinmoError::Parse(format!(
                    "could not find separator #{} for raw signed prefix",
                    i + 1
                )));
            }
        }
    }
    Ok(&bytes[..prefix_end])
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

// ---------------------------------------------------------------------------
// fs-touching convenience (the only item in this module that reads a file)
// ---------------------------------------------------------------------------

impl EinmoFile {
    /// Read, parse, and **verify all stamps**; refuse a tampered file.
    ///
    /// This is the verify-on-inspect entry point every reading code path uses.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if the file cannot be read,
    /// [`EinmoError::Parse`] if malformed, or [`EinmoError::Verification`] if
    /// any stamp fails.
    pub fn from_file(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).map_err(|e| EinmoError::io(path, e))?;
        verify_bytes(&bytes).map_err(|e| match e {
            // Annotate verification/parse failures with the path for the caller.
            EinmoError::Verification(msg) => {
                EinmoError::Verification(format!("{}: {msg}", path.display()))
            }
            EinmoError::Parse(msg) => EinmoError::Parse(format!("{}: {msg}", path.display())),
            other => other,
        })
    }
}

// ---------------------------------------------------------------------------
// The `verify` walk over a stage (or all stages)
// ---------------------------------------------------------------------------

/// The outcome of verifying one file in a stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileVerification {
    /// The mirror-relative path within the stage directory.
    pub rel_path: PathBuf,
    /// `true` if every stamp verified.
    pub ok: bool,
    /// A human-readable detail when verification failed.
    pub detail: Option<String>,
}

/// A report over one or more stages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerificationReport {
    /// Per-file verdicts, in deterministic path order.
    pub files: Vec<FileVerification>,
}

impl VerificationReport {
    /// `true` if every file verified (or the report is empty).
    #[must_use]
    pub fn all_ok(&self) -> bool {
        self.files.iter().all(|f| f.ok)
    }

    /// The count of files that failed verification.
    #[must_use]
    pub fn failures(&self) -> usize {
        self.files.iter().filter(|f| !f.ok).count()
    }
}

/// Verify every `.einmo` file in `stage` (or across all stages when `None`).
///
/// Discovery mirrors the `input/` tree: for each input, the stage's
/// corresponding `.einmo` is verified if present. When `files` is `Some`, only
/// those user-provided paths (normalized to mirror-relative) are verified.
///
/// # Errors
///
/// Returns [`EinmoError::Io`] if the input tree cannot be walked.
pub fn verify(
    config: &TestConfig,
    stage: Option<Stage>,
    files: Option<&[PathBuf]>,
) -> Result<VerificationReport> {
    config.ensure_readable()?;
    let stages: Vec<Stage> = match stage {
        Some(s) => vec![s],
        None => Stage::ALL.to_vec(),
    };
    let mut files_vec = Vec::new();
    for s in &stages {
        // Verifying a stage verifies its nested flagged sink too (`EIMP-7`
        // §S.2a): a flagged artifact still carries its original stamps and
        // must still pass verify-on-inspect, and flagging is no longer
        // independently selectable now that it isn't a `Stage` of its own.
        for dir in [config.stage_dir(*s), config.flagged_dir(*s)] {
            let rels: Vec<PathBuf> = if let Some(provided) = files {
                let mut v: Vec<PathBuf> = provided
                    .iter()
                    .map(|p| normalize_file_path(p, config))
                    .filter(|p| dir.join(p).exists())
                    .collect();
                v.sort();
                v.dedup();
                v
            } else {
                let inputs = walk_input_tree(&config.input_path(), config.walk_depth_limit())?;
                inputs
                    .into_iter()
                    .map(|p| crate::stage::mirror_input_path(&p))
                    .collect()
            };
            for rel in rels {
                let path = dir.join(&rel);
                // Absence is not a verification failure. A stage that has not
                // been promoted to yet simply has no artifact — reporting
                // "FAILED: no such file" for every unpopulated `verified/`
                // entry drowns real tampering in noise and makes `verify
                // --all` red by default. Whether an artifact *ought* to exist
                // is a correspondence question (`compare`); whether a file
                // that exists is sound is this function's question. Missing
                // inputs for existing artifacts are caught by
                // `check_suite_integrity`.
                if !path.exists() {
                    continue;
                }
                let verdict = match EinmoFile::from_file(&path) {
                    Ok(_) => FileVerification {
                        rel_path: rel,
                        ok: true,
                        detail: None,
                    },
                    Err(e) => FileVerification {
                        rel_path: rel,
                        ok: false,
                        detail: Some(e.to_string()),
                    },
                };
                files_vec.push(verdict);
            }
        }
    }
    Ok(VerificationReport { files: files_vec })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{DEFAULT_SEPARATOR, Metadata, Section, Status};
    use crate::signature::{Stamps, derive_keypair};

    fn build_valid_file() -> EinmoFile {
        let meta = Metadata {
            test: "t.foo".into(),
            suite: "s".into(),
            producer: "abc".into(),
            producer_diff: String::new(),
            generated: "2026-07-11T07:00:00Z".into(),
            status: Status::Normal,
            status_detail: String::new(),
            reference: String::new(),
            sections: vec![
                "INPUT".into(),
                "OUTPUT".into(),
                "COMMENTS".into(),
                "STAMPS".into(),
            ],
        };
        let bodies = vec![
            Section::new("INPUT", "{5;}"),
            Section::new("OUTPUT", "OUTVAL"),
            Section::new("COMMENTS", ""),
        ];
        let mut file = EinmoFile::new("utf-8", DEFAULT_SEPARATOR, meta, bodies, Stamps::new());
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        file.set_stamps(Stamps::generate(&file.signed_prefix(), &configured, &stage));
        file
    }

    // ---- exactly which bytes the signatures cover ----

    /// A file signed at two stages: generated by the computer key, then
    /// checked by a reviewer.
    fn twice_signed_bytes() -> Vec<u8> {
        let mut file = build_valid_file();
        file.append_stage_stamp_with(
            "stage:checked",
            &crate::signature::StageKeypair::derive("a reviewer"),
        );
        file.serialize().unwrap()
    }

    /// The byte ranges, within the last stamp line, of the three fields a
    /// stage stamp does not sign about itself.
    fn unsigned_fields_of_the_last_stamp(bytes: &[u8]) -> Vec<std::ops::Range<usize>> {
        let text = std::str::from_utf8(bytes).unwrap();
        let line_start = text.trim_end_matches('\n').rfind('\n').unwrap() + 1;
        ["\"key\":\"", "\"produced_by\":\"", "\"timestamp\":\""]
            .iter()
            .map(|field| {
                let start = line_start + text[line_start..].find(field).unwrap() + field.len();
                let end = start + text[start..].find('"').unwrap();
                start..end
            })
            .collect()
    }

    /// EVERY byte of a signed artifact is tried: changed to each of several
    /// other values, the file must stop verifying — everywhere except the
    /// last stamp's own name, time and producer, which a stage stamp does
    /// not sign about itself (the known gap `EIMP-91` exists to close).
    /// Nothing else may ever join that list: header, metadata, every
    /// section, every earlier stamp, every key and every signature is
    /// covered.
    #[test]
    fn every_byte_outside_the_last_stamps_own_fields_is_covered() {
        let bytes = twice_signed_bytes();
        assert!(verify_bytes(&bytes).is_ok());
        let unsigned = unsigned_fields_of_the_last_stamp(&bytes);
        let mut uncovered = Vec::new();
        for i in 0..bytes.len() {
            for other in [bytes[i] ^ 1, b'0', b'a', b'Z', b' ', b'\n', 0xff] {
                if other == bytes[i] {
                    continue;
                }
                let mut changed = bytes.clone();
                changed[i] = other;
                if verify_bytes(&changed).is_ok() {
                    uncovered.push(i);
                    break;
                }
            }
        }
        for i in &uncovered {
            assert!(
                unsigned.iter().any(|range| range.contains(i)),
                "byte {i} can be changed without verification noticing:\n{}",
                String::from_utf8_lossy(&bytes[i.saturating_sub(40)..(i + 40).min(bytes.len())])
            );
        }
    }

    /// Cut short anywhere, a file either stops verifying or is exactly the
    /// file as it stood before a later signature was added — never a file
    /// whose content nothing signs. Added to, it stops verifying.
    #[test]
    fn a_truncated_artifact_is_refused_or_is_an_earlier_signed_state() {
        let bytes = twice_signed_bytes();
        let full = verify_bytes(&bytes).unwrap().stamps().entries().len();
        let mut earlier_states = 0;
        for keep in 0..bytes.len() {
            if let Ok(file) = verify_bytes(&bytes[..keep]) {
                let stamps = file.stamps().entries();
                assert!(stamps.len() < full, "{keep} bytes");
                assert!(
                    stamps.iter().any(crate::signature::Stamp::is_stage),
                    "the first {keep} bytes verify with no stamp signing the content"
                );
                earlier_states += 1;
            }
        }
        // With and without the final newline of the earlier state.
        assert!((1..=2).contains(&earlier_states), "{earlier_states}");
        for tail in ["x", "\nextra", " x"] {
            let mut longer = bytes.clone();
            longer.extend_from_slice(tail.as_bytes());
            assert!(verify_bytes(&longer).is_err(), "{tail:?} appended");
        }
        // The one tolerance: one newline after the last stamp line (einmo
        // writes none; an editor or a checkout may add it). Anything else
        // added is refused, blank space included: it would be bytes no
        // command shows.
        assert!(!bytes.ends_with(b"\n"));
        let mut ended = bytes.clone();
        ended.push(b'\n');
        let file = verify_bytes(&ended).unwrap();
        assert_eq!(file.stamps().entries().len(), full);
        assert_eq!(file.advisory(), None);
        for tail in [" \n", "\n\n", "\r\n", "\t", " "] {
            let mut padded = bytes.clone();
            padded.extend_from_slice(tail.as_bytes());
            assert!(verify_bytes(&padded).is_err(), "{tail:?} appended");
        }
    }

    /// A file is accepted only as einmo writes it. Each of these verified
    /// before: the stamps cover the bytes, and the reader read past what
    /// it did not know. A promotion then signed einmo's own form of the
    /// file, in which the earlier stamps no longer verify.
    #[test]
    fn an_artifact_not_written_as_einmo_writes_it_is_refused() {
        let bytes = twice_signed_bytes();
        let text = String::from_utf8(bytes.clone()).unwrap();
        // Blank lines between the stamp lines, and after them.
        let stamps_at = text.rfind("{\"key\":").unwrap();
        for blank in ["\n", " \n", "\u{3000}\n"] {
            let mut padded = text.clone();
            padded.insert_str(stamps_at, blank);
            let error = verify_bytes(padded.as_bytes()).unwrap_err().to_string();
            assert!(
                error.contains("not written as einmo writes it"),
                "{blank:?}: {error}"
            );
        }
        // Space after a stamp line.
        let spaced = text.replacen("}\n", "} \n", 1);
        assert_ne!(spaced, text);
        assert!(verify_bytes(spaced.as_bytes()).is_err());
        // Untouched, it is accepted.
        assert!(verify_bytes(&bytes).is_ok());
    }

    /// Damage of any shape — bytes replaced, removed, inserted, runs
    /// duplicated, pieces of the file spliced into itself, invalid UTF-8 —
    /// is an error or a rejection, never a crash, and never a file that
    /// verifies with different content. (A fixed pseudo-random sequence, so
    /// a failure reproduces.)
    #[test]
    fn a_damaged_artifact_is_rejected_and_never_crashes_the_reader() {
        let bytes = twice_signed_bytes();
        let original = verify_bytes(&bytes).unwrap();
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % bound.max(1) as u64) as usize
        };
        let mut accepted = 0;
        for _ in 0..6000 {
            let mut damaged = bytes.clone();
            for _ in 0..=next(3) {
                let at = next(damaged.len());
                let run = 1 + next(24);
                let end = (at + run).min(damaged.len());
                match next(5) {
                    0 => damaged[at] = next(256) as u8,
                    1 => {
                        damaged.drain(at..end);
                    }
                    2 => damaged.insert(at, next(256) as u8),
                    3 => {
                        let piece = damaged[at..end].to_vec();
                        let to = next(damaged.len());
                        damaged.splice(to..to, piece);
                    }
                    _ => damaged.truncate(at),
                }
                if damaged.is_empty() {
                    break;
                }
            }
            if let Ok(file) = verify_bytes(&damaged) {
                accepted += 1;
                assert_eq!(file.metadata(), original.metadata());
                assert_eq!(file.sections(), original.sections());
            }
        }
        // Damage confined to the last stamp's unsigned fields, or to
        // trailing blank space, is all that can be accepted.
        assert!(accepted < 600, "{accepted} of 6000 damaged files verified");
    }

    /// An envelope nothing signs does not verify: not with no stamps at
    /// all, and not with only the two certification stamps, which sign
    /// keys and no content.
    #[test]
    fn an_envelope_whose_content_no_stamp_signs_does_not_verify() {
        let file = build_valid_file();
        let text = String::from_utf8(file.serialize().unwrap()).unwrap();
        let stamps_at = text.rfind(DEFAULT_SEPARATOR).unwrap() + DEFAULT_SEPARATOR.len();
        let stampless = &text[..stamps_at];
        let error = verify_bytes(stampless.as_bytes()).unwrap_err().to_string();
        assert!(error.contains("no stamp signs"), "{error}");

        let certifications: Vec<&str> = text[stamps_at..]
            .lines()
            .filter(|line| !line.contains("\"key\":\"stage:"))
            .collect();
        assert_eq!(certifications.len(), 2);
        let only_certified = format!("{stampless}{}\n", certifications.join("\n"));
        let error = verify_bytes(only_certified.as_bytes())
            .unwrap_err()
            .to_string();
        assert!(error.contains("no stamp signs"), "{error}");
    }

    /// (`EIMP-91` prototype.) A claim stamp signs the content as surely as
    /// a version-1 stage stamp does: a file whose only stage stamp is one
    /// is a signed file.
    #[test]
    fn an_envelope_signed_only_by_a_claim_stamp_verifies() {
        let file = build_valid_file();
        let text = String::from_utf8(file.serialize().unwrap()).unwrap();
        let stamps_at = text.rfind(DEFAULT_SEPARATOR).unwrap() + DEFAULT_SEPARATOR.len();
        let mut unsigned = crate::format::EinmoFile::new(
            "utf-8",
            DEFAULT_SEPARATOR,
            file.metadata().clone(),
            file.sections().to_vec(),
            crate::signature::Stamps::new(),
        );
        assert_eq!(unsigned.serialize().unwrap(), &text.as_bytes()[..stamps_at]);
        let key = crate::composite::CompositeKeypair::derive("a reviewer's passphrase");
        unsigned
            .append_stage_claim_with("stage:verified", &key)
            .unwrap();
        let bytes = unsigned.serialize().unwrap();
        let read = verify_bytes(&bytes).expect("a claim stamp signs the content");
        assert!(read.chain_valid());
        // And altered, it does not.
        let altered =
            String::from_utf8(bytes)
                .unwrap()
                .replacen("stage:verified", "stage:checked", 1);
        assert!(verify_bytes(altered.as_bytes()).is_err());
    }

    /// The known gap, pinned so it cannot be forgotten or quietly widened:
    /// the last stamp's stage name, time and producer can be rewritten and
    /// the file still verifies. A `checked` stamp relabelled `verified`
    /// verifies as a `verified` stamp. `EIMP-91` (a stamp that signs these
    /// about itself) closes it; when it lands, this test inverts.
    #[test]
    fn known_gap_the_last_stamp_does_not_sign_its_own_name_time_or_producer() {
        let text = String::from_utf8(twice_signed_bytes()).unwrap();
        let relabelled = text.replace("\"key\":\"stage:checked\"", "\"key\":\"stage:verified\"");
        assert_ne!(relabelled, text);
        let file = verify_bytes(relabelled.as_bytes()).expect("still verifies: the known gap");
        assert_eq!(
            file.stamps().entries().last().unwrap().key(),
            "stage:verified"
        );

        let ranges = unsigned_fields_of_the_last_stamp(text.as_bytes());
        let mut redated = text.clone().into_bytes();
        let year = ranges[2].start;
        redated[year..year + 4].copy_from_slice(b"1999");
        assert!(
            verify_bytes(&redated).is_ok(),
            "still verifies: the known gap"
        );
    }

    // ---- tests added for mutants that survived (2026-12-28) ----

    /// The report's two summaries are what `einmo verify` turns into its
    /// verdict and exit code. One bad file must show in both.
    #[test]
    fn a_report_with_one_bad_file_is_not_all_ok_and_counts_it() {
        let file = |ok: bool| FileVerification {
            rel_path: std::path::PathBuf::from("x.einmo"),
            ok,
            detail: None,
        };
        let clean = VerificationReport {
            files: vec![file(true), file(true)],
        };
        assert!(clean.all_ok());
        assert_eq!(clean.failures(), 0);
        let mixed = VerificationReport {
            files: vec![file(true), file(false), file(false)],
        };
        assert!(!mixed.all_ok());
        assert_eq!(mixed.failures(), 2);
        assert!(VerificationReport { files: vec![] }.all_ok());
    }

    /// The free function reports every stamp of the file it is given.
    #[test]
    fn verify_all_reports_each_stamp() {
        let file = build_valid_file();
        let checks = verify_all(&file);
        assert_eq!(checks.len(), file.stamps().entries().len());
        assert!(!checks.is_empty() && checks.iter().all(|c| c.ok));
    }

    /// The header line spells the separator out, so it CONTAINS the
    /// separator whenever that has no newline in it. The signed prefix must
    /// be found after the header, not inside it.
    #[test]
    fn a_separator_that_also_appears_in_the_header_still_verifies() {
        let template = build_valid_file();
        // One character: the header then ENDS with the separator, so a
        // search that starts even one byte early finds it there.
        let mut file = EinmoFile::new(
            "utf-8",
            "@",
            template.metadata().clone(),
            template.sections().to_vec(),
            Stamps::new(),
        );
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        file.set_stamps(Stamps::generate(&file.signed_prefix(), &configured, &stage));
        let bytes = file.serialize().unwrap();
        let header = bytes.split(|&b| b == b'\n').next().unwrap();
        assert!(header.ends_with(b"@"), "the header names the separator");
        assert!(verify_bytes(&bytes).is_ok());
        assert_eq!(
            raw_signed_prefix(&bytes, &file).unwrap(),
            file.signed_prefix().as_slice()
        );
    }

    #[test]
    fn valid_file_verifies() {
        let file = build_valid_file();
        let bytes = file.serialize().unwrap();
        assert!(verify_bytes(&bytes).is_ok());
    }

    #[test]
    fn tampered_input_refused() {
        let file = build_valid_file();
        let bytes = file.serialize().unwrap();
        let corrupted = flip_first(&bytes, b"{5;}", b"{6;}");
        let err = verify_bytes(&corrupted).unwrap_err();
        assert!(matches!(err, EinmoError::Verification(_)));
    }

    #[test]
    fn tampered_output_refused() {
        let file = build_valid_file();
        let bytes = file.serialize().unwrap();
        // Replace the distinctive OUTPUT body "OUTVAL" with "OUTBAD".
        let corrupted = flip_first(&bytes, b"OUTVAL", b"OUTBAD");
        assert!(verify_bytes(&corrupted).is_err());
    }

    #[test]
    fn tampered_metadata_refused() {
        let file = build_valid_file();
        let bytes = file.serialize().unwrap();
        let corrupted = flip_first(&bytes, b"producer: abc", b"producer: xyz");
        assert!(verify_bytes(&corrupted).is_err());
    }

    #[test]
    fn metadata_whitespace_tamper_detected() {
        // parse() trims values, so a whitespace change in metadata on disk is
        // invisible to the recomputed signed_prefix(). verify_bytes must check
        // the ACTUAL raw bytes, not the canonical recomputation — otherwise this
        // tamper silently passes.
        let file = build_valid_file();
        let bytes = file.serialize().unwrap();
        // Extra space after "producer:" — parse() trims it, so only raw-bytes
        // verification catches this tamper.
        let corrupted = String::from_utf8(bytes.clone()).unwrap();
        let corrupted = corrupted
            .replacen("producer: abc", "producer:  abc", 1)
            .into_bytes();
        let err = verify_bytes(&corrupted).unwrap_err();
        assert!(
            matches!(err, EinmoError::Verification(_)),
            "whitespace tamper must fail verification, got {err:?}"
        );
    }

    #[test]
    fn from_file_refuses_tampered() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("t.foo.einmo");
        let file = build_valid_file();
        let bytes = file.serialize().unwrap();
        let corrupted = flip_first(&bytes, b"{5;}", b"{6;}");
        std::fs::write(&path, corrupted).unwrap();
        assert!(EinmoFile::from_file(&path).is_err());
    }

    #[test]
    fn from_file_accepts_valid() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("t.foo.einmo");
        std::fs::write(&path, build_valid_file().serialize().unwrap()).unwrap();
        assert!(EinmoFile::from_file(&path).is_ok());
    }

    // Replace the first occurrence of `from` with `to` (same length assumed).
    fn flip_first(haystack: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
        assert_eq!(from.len(), to.len());
        let pos = haystack
            .windows(from.len())
            .position(|w| w == from)
            .expect("pattern present");
        let mut out = haystack.to_vec();
        out[pos..pos + to.len()].copy_from_slice(to);
        out
    }

    // EIMP-1 §Test Plan "flag breaks tests": flagged artifacts still
    // verify (they keep their original stamps), but the gate logic
    // (flags_fail_the_gate) fails the run by default.

    #[test]
    fn flagged_artifact_still_passes_verify() {
        let tmp = tempfile::tempdir().unwrap();
        let config =
            crate::config::TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Output);
        config.ensure_stage_dirs().unwrap();
        std::fs::create_dir_all(config.input_path()).unwrap();
        std::fs::write(config.input_path().join("t.foo"), "{5;}").unwrap();

        let bodies = vec![
            crate::format::Section::new("INPUT", "{5;}"),
            crate::format::Section::new("OUTPUT", "5"),
            crate::format::Section::new("COMMENTS", ""),
        ];
        let meta = crate::format::Metadata {
            test: "t.foo".into(),
            suite: "s".into(),
            producer: "abc".into(),
            producer_diff: String::new(),
            generated: "2026-07-11T07:00:00Z".into(),
            status: crate::format::Status::Normal,
            status_detail: String::new(),
            reference: String::new(),
            sections: vec![
                "INPUT".into(),
                "OUTPUT".into(),
                "COMMENTS".into(),
                "STAMPS".into(),
            ],
        };
        let mut file = crate::format::EinmoFile::new(
            "utf-8",
            crate::format::DEFAULT_SEPARATOR,
            meta,
            bodies,
            Stamps::new(),
        );
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        file.set_stamps(Stamps::generate(&file.signed_prefix(), &configured, &stage));
        let out_path = config.stage_dir(Stage::Output).join("t.foo.einmo");
        std::fs::write(&out_path, file.serialize().unwrap()).unwrap();

        // Flag the artifact (move to output/flagged/ with advisory --
        // EIMP-7 §S.2a nests the sink inside its origin stage).
        let directory = crate::storage::EinmoDirectory::new(config.clone());
        let case = crate::case::EinmoCase::new(
            crate::stage::EinmoId::from_input_rel(std::path::Path::new("t.foo")).unwrap(),
            &directory,
        );
        case.flag(Stage::Output, "broken").unwrap();
        assert!(!out_path.exists());
        let flagged_path = config.flagged_dir(Stage::Output).join("t.foo.einmo");
        assert!(flagged_path.exists());

        // Verify-all must succeed: flagged files keep their original stamps.
        // This exercises verify()'s own EIMP-7 fix directly -- without it,
        // a flagged artifact nested inside output/flagged/ would simply
        // never be looked at, and this assertion would pass VACUOUSLY
        // (report.files empty) rather than because verification actually
        // ran and passed. Assert files is non-empty to rule that out.
        let report = super::verify(&config, None, None).unwrap();
        assert!(
            !report.files.is_empty(),
            "verify must actually visit the flagged artifact, not silently skip it"
        );
        assert!(
            report.all_ok(),
            "flagged artifacts must still verify — they retain their stamps: {:?}",
            report.files
        );

        // The gate itself, driven through the PRODUCTION predicate
        // (`cli::flags_fail_the_gate`) rather than a hand-inlined copy of
        // its body. An inlined copy asserts against itself and can never
        // catch a regression in the real function -- and the copy that used
        // to live here had a hardcoded `!true` operand, making the override
        // arm a tautology that asserted nothing at all (`EIMP-8` P0).
        let flagged_count = std::fs::read_dir(config.flagged_dir(Stage::Output))
            .map(|rd| rd.count())
            .unwrap_or(0);
        assert!(flagged_count > 0, "flagged directory must have artifacts");
        // Default (flag_is_not_failure=false): any flag fails the gate.
        assert!(
            crate::cli::flags_fail_the_gate(flagged_count, false),
            "flags must fail the gate by default"
        );
        // With --flag-is-not-failure: flags are advisory only.
        assert!(
            !crate::cli::flags_fail_the_gate(flagged_count, true),
            "--flag-is-not-failure must downgrade flags to advisory"
        );
        // And the predicate must not fire when there is nothing flagged --
        // pinning both operands, so neither can be quietly hardcoded again.
        assert!(!crate::cli::flags_fail_the_gate(0, false));
        assert!(!crate::cli::flags_fail_the_gate(0, true));
    }
}
