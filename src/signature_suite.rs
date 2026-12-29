//! The registry of signature suites (`EIMP-91` §S.2, §S.3).
//!
//! **Prototype.** `EIMP-91` is a Draft; this module exists on a prototype
//! branch for the maintainer's review and changes no signed byte by itself.
//!
//! A *suite* is one immutable bundle: signature algorithm and parameter
//! set, hash, key-derivation function and its parameters, and the
//! domain-separation labels. Its identifier is the wire form. An identifier
//! einmo does not know is an error, never something to skip: a verifier
//! that passes over a stamp it cannot check has checked nothing.

use crate::error::{EinmoError, Result};

/// A registered signature suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum SignatureSuite {
    /// Ed25519 under an Argon2id-derived key. The only suite of format
    /// version 1, where it is implicit: a version-1 stamp names no suite.
    /// Not post-quantum.
    Ed25519Argon2idV1,
    /// The composite of ML-DSA-65 (FIPS 204) and Ed25519 that RFC 10073
    /// defines as `id-MLDSA65-Ed25519-SHA512`, both keys derived from one
    /// Argon2id output. A stamp under it verifies only if both component
    /// signatures do.
    MlDsa65Ed25519Argon2idV1,
}

/// Where a suite stands (`EIMP-91` §S.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SuiteStatus {
    /// New stamps are made under it. At most one suite is `Current`.
    Current,
    /// Verifies without comment.
    Accepted,
    /// Verifies, and is reported.
    Deprecated,
    /// Fails the gate.
    Disallowed,
}

impl SignatureSuite {
    /// Every registered suite, oldest first.
    pub const ALL: [SignatureSuite; 2] = [
        SignatureSuite::Ed25519Argon2idV1,
        SignatureSuite::MlDsa65Ed25519Argon2idV1,
    ];

    /// The identifier written into, and signed by, a stamp.
    #[must_use]
    pub fn identifier(self) -> &'static str {
        match self {
            SignatureSuite::Ed25519Argon2idV1 => crate::census::LEGACY_SIGNATURE_SUITE,
            SignatureSuite::MlDsa65Ed25519Argon2idV1 => "mldsa65-ed25519-sha512-argon2id-v1",
        }
    }

    /// The suite's standing in this build.
    ///
    /// On this prototype branch the composite is registered but not yet
    /// what new stamps are made under: it is `Accepted`, the step
    /// `EIMP-91` §S.2 item 6 gives a newly added suite. Making it `Current`
    /// is the format change the maintainer has not approved.
    #[must_use]
    pub fn status(self) -> SuiteStatus {
        match self {
            SignatureSuite::Ed25519Argon2idV1 => SuiteStatus::Current,
            SignatureSuite::MlDsa65Ed25519Argon2idV1 => SuiteStatus::Accepted,
        }
    }

    /// Whether a quantum adversary is believed unable to forge under it.
    #[must_use]
    pub fn is_post_quantum(self) -> bool {
        match self {
            SignatureSuite::Ed25519Argon2idV1 => false,
            SignatureSuite::MlDsa65Ed25519Argon2idV1 => true,
        }
    }

    /// The suite `identifier` names.
    ///
    /// # Errors
    ///
    /// Returns an error for an identifier this build does not register. The
    /// message says so, rather than calling the artifact damaged: it may
    /// have been written by a newer einmo.
    pub fn from_identifier(identifier: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|suite| suite.identifier() == identifier)
            .ok_or_else(|| {
                EinmoError::Verification(format!(
                    "unknown signature suite {identifier:?}: this einmo registers {}. \
                     A stamp under a suite einmo cannot check is refused, not skipped",
                    Self::ALL.map(SignatureSuite::identifier).join(", ")
                ))
            })
    }

    /// The suite new stamps are made under.
    #[must_use]
    pub fn current() -> Self {
        Self::ALL
            .into_iter()
            .find(|suite| suite.status() == SuiteStatus::Current)
            .expect("exactly one suite is Current (tested)")
    }
}

impl std::fmt::Display for SignatureSuite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.identifier())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_identifier_round_trips_and_is_distinct() {
        let mut seen = std::collections::BTreeSet::new();
        for suite in SignatureSuite::ALL {
            assert_eq!(
                SignatureSuite::from_identifier(suite.identifier()).unwrap(),
                suite
            );
            assert_eq!(suite.to_string(), suite.identifier());
            assert!(seen.insert(suite.identifier()), "{suite} is listed twice");
        }
    }

    /// An identifier is ASCII, lower case, and ends in a version: it is
    /// written into signed bytes and compared exactly.
    #[test]
    fn identifiers_are_plain_and_versioned() {
        for suite in SignatureSuite::ALL {
            let id = suite.identifier();
            assert!(
                id.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "{id}"
            );
            let version = id.rsplit('-').next().unwrap();
            assert!(
                version.starts_with('v') && version[1..].parse::<u32>().is_ok(),
                "{id}"
            );
        }
    }

    #[test]
    fn an_unknown_suite_is_an_error_that_does_not_say_damaged() {
        for unknown in [
            "",
            "ed25519",
            "ED25519-ARGON2ID-V1",
            "ed25519-argon2id-v1 ",
            "mldsa87-ed448-v1",
        ] {
            let error = SignatureSuite::from_identifier(unknown)
                .unwrap_err()
                .to_string();
            assert!(error.contains("unknown signature suite"), "{error}");
            assert!(error.contains("ed25519-argon2id-v1"), "{error}");
            assert!(!error.contains("tamper"), "{error}");
        }
    }

    #[test]
    fn exactly_one_suite_is_current() {
        let current: Vec<_> = SignatureSuite::ALL
            .into_iter()
            .filter(|suite| suite.status() == SuiteStatus::Current)
            .collect();
        assert_eq!(current, [SignatureSuite::current()]);
    }

    /// The legacy identifier is the one the census has always printed.
    #[test]
    fn the_legacy_suite_keeps_its_name_and_is_not_post_quantum() {
        assert_eq!(
            SignatureSuite::Ed25519Argon2idV1.identifier(),
            "ed25519-argon2id-v1"
        );
        assert!(!SignatureSuite::Ed25519Argon2idV1.is_post_quantum());
        assert!(SignatureSuite::MlDsa65Ed25519Argon2idV1.is_post_quantum());
    }
}
