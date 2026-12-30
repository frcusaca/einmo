//! A read-only census of who signed what.
//!
//! The gates answer "does this suite pass?". They do not answer the question
//! a maintainer needs before tightening a gate or changing an algorithm:
//! *what does my corpus actually rest on?* How many attestations were made
//! with a key anyone can derive, how many by the reviewer I configured, how
//! many by a key I have never named — and under which signature algorithm.
//!
//! [`stamp_census`] reads every stage and reports exactly that. It changes
//! nothing, makes no pass/fail judgement, and has no opinion about what the
//! numbers should be.
//!
//! # What the classes mean, and do not
//!
//! A [`SignerClass`] describes a **key**, from what einmo can know about it:
//!
//! - [`SignerClass::Anonymous`] — a key that is public knowledge: the
//!   empty-passphrase computer key, the stock build's compiled key, or the
//!   key of any passphrase written in the suite's `einmo.toml`. Anyone who
//!   can read those can produce a stamp with it, so it identifies no one.
//! - [`SignerClass::Reviewer`] — a key matching the configured
//!   `reviewer_key_prefix`.
//! - [`SignerClass::Checker`] — a key listed in `checker_key_prefixes`.
//! - [`SignerClass::Unknown`] — any other key. It was derived from some
//!   non-empty passphrase; einmo knows nothing else about it. It is **not**
//!   evidence of a human: an agent given a passphrase lands here too.

use std::collections::BTreeMap;

use crate::config::TestConfig;
use crate::error::Result;
use crate::stage::{EinmoId, Stage};
use crate::storage::{ArtifactLocation, EinmoDirectory};
use crate::suite::EinmoSuite;

/// The one signature suite einmo's stamps are made under today: Ed25519, with
/// the key derived from a passphrase by Argon2id. A stamp does not record
/// this — it is implied by the `#einmo 1` envelope — so the identifier lives
/// here, as the name a census reports and a future suite would be compared
/// against (`EIMP-91`). **Not post-quantum.**
pub const LEGACY_SIGNATURE_SUITE: &str = "ed25519-argon2id-v1";

/// What einmo can say about the key behind a stamp. See the module docs for
/// what each class does and does not establish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignerClass {
    /// A publicly known key: anyone can sign with it.
    Anonymous,
    /// A key matching the configured reviewer prefix.
    Reviewer,
    /// A key listed as allowed to vouch at the checked stage
    /// ([`TestConfig::with_required_checker_keys`]).
    Checker,
    /// (`EIMP-12` prototype.) A key a delegation signed by the suite's
    /// reviewer names as an agent's. Says who answers for the key, not
    /// which program holds it.
    Agent,
    /// Any other key. Not evidence of a human.
    Unknown,
}

impl SignerClass {
    /// The lowercase word used in reports and JSON.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            SignerClass::Anonymous => "anonymous",
            SignerClass::Reviewer => "reviewer",
            SignerClass::Checker => "checker",
            SignerClass::Agent => "agent",
            SignerClass::Unknown => "unknown",
        }
    }
}

/// Classifies stamp keys against one configuration.
///
/// Built once per census: it derives the public key of every passphrase
/// stored in the suite's `einmo.toml`, and each derivation is a deliberate
/// Argon2id cost.
#[derive(Debug)]
pub struct SignerClassifier {
    /// Keys anyone can derive: the computer key, the stock compiled key, and
    /// the key of every passphrase written in `einmo.toml`.
    public: Vec<String>,
    reviewer_names: Vec<String>,
    checker_prefixes: Vec<String>,
    /// Keys the suite's delegations name as agents'.
    agents: Vec<String>,
}

impl SignerClassifier {
    /// A classifier for `config`.
    #[must_use]
    pub fn new(config: &TestConfig) -> Self {
        let (_, compiled) = crate::signature::compiled_keypair();
        let (_, computer) = crate::signature::computer_keypair();
        let mut public = vec![
            hex::encode(computer.to_bytes()),
            hex::encode(compiled.to_bytes()),
            // The empty passphrase is everyone's under the composite suite
            // too (`EIMP-91` prototype): the same list `is_computer_key`
            // answers from.
            crate::signature::composite_computer_pubkey_hex().to_string(),
        ];
        // A passphrase committed in a config file is as public as the file.
        // The key it derives identifies whoever can read the repository.
        let stored = config
            .stored_passphrases()
            .into_iter()
            .filter(|passphrase| !passphrase.is_empty());
        for passphrase in stored {
            public.push(crate::signature::StageKeypair::derive(passphrase).pubkey_hex());
            // The same passphrase is as public under the composite suite
            // (`EIMP-91` prototype).
            public.push(crate::signature::composite_pubkey_hex(passphrase));
        }
        SignerClassifier {
            // A suite whose delegations cannot be listed has none that
            // count; the gates report the directory separately.
            agents: crate::delegation::Delegations::load(config)
                .map(|delegations| {
                    delegations
                        .valid()
                        .iter()
                        .map(|delegation| delegation.terms().agent_key.clone())
                        .collect()
                })
                .unwrap_or_default(),
            public,
            reviewer_names: config
                .reviewer_key_names()
                .into_iter()
                .map(str::to_string)
                .collect(),
            // An empty prefix would match every key; it names none.
            checker_prefixes: config
                .required_checker_keys()
                .iter()
                .filter(|prefix| !prefix.is_empty())
                .cloned()
                .collect(),
        }
    }

    /// Whether `pubkey_hex` is a listed checker key that is **not** publicly
    /// known — the test the checked gate applies.
    #[must_use]
    pub fn is_identified_checker(&self, pubkey_hex: &str) -> bool {
        !self.public.iter().any(|known| known == pubkey_hex)
            && self.checker_prefixes.iter().any(|prefix| {
                crate::signature::signer_identity(pubkey_hex).starts_with(prefix.as_str())
            })
    }

    /// Classify one stamp's public key.
    ///
    /// A publicly known key is [`SignerClass::Anonymous`] even if it also
    /// matches the reviewer prefix: a prefix that names a key anyone can
    /// derive names no reviewer.
    #[must_use]
    pub fn classify(&self, pubkey_hex: &str) -> SignerClass {
        if self.public.iter().any(|known| known == pubkey_hex) {
            return SignerClass::Anonymous;
        }
        // An agent's key is an agent's whatever else it matches: it is
        // never read as a person's.
        if self.agents.iter().any(|agent| agent == pubkey_hex) {
            return SignerClass::Agent;
        }
        let name = crate::signature::signer_identity(pubkey_hex);
        match () {
            () if self
                .reviewer_names
                .iter()
                .any(|reviewer| name.starts_with(reviewer.as_str())) =>
            {
                SignerClass::Reviewer
            }
            () if self.is_identified_checker(pubkey_hex) => SignerClass::Checker,
            () => SignerClass::Unknown,
        }
    }
}

/// Classify a stamp's public key against `config`. For more than a few keys,
/// build one [`SignerClassifier`] and reuse it.
#[must_use]
pub fn classify_signer(pubkey_hex: &str, config: &TestConfig) -> SignerClass {
    SignerClassifier::new(config).classify(pubkey_hex)
}

/// One key's contribution to one stage: how many of the stage's artifacts
/// carry a stamp in that stage's own role (`stage:<name>`) from this key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignerCount {
    /// The full hex public key.
    pub pubkey_hex: String,
    /// What einmo can say about that key.
    pub class: SignerClass,
    /// Artifacts in the stage carrying a stage-role stamp from this key.
    pub artifacts: usize,
}

/// The census of one stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageCensus {
    /// The stage.
    pub stage: Stage,
    /// Artifacts present and verifying.
    pub artifacts: usize,
    /// Artifacts present that failed verify-on-inspect. Their stamps are not
    /// counted: a stamp on an artifact that does not verify says nothing.
    pub unverifiable: Vec<EinmoId>,
    /// Artifacts with no stamp in this stage's own role.
    pub without_stage_stamp: Vec<EinmoId>,
    /// Artifacts that carry this stage's stamp, but none under a
    /// post-quantum suite (`EIMP-91` prototype): what still has to be
    /// restamped before a post-quantum minimum can be required.
    pub without_post_quantum_stage_stamp: Vec<EinmoId>,
    /// Who signed this stage, most artifacts first.
    pub signers: Vec<SignerCount>,
    /// Artifacts whose stage-role stamps are *all* from publicly known keys —
    /// nothing in this stage vouches for them that anyone could not forge.
    pub anonymous_only: usize,
    /// Every stamp on this stage's artifacts, in any role.
    pub stamps: usize,
    /// Those stamps, by the signature suite each was made under.
    pub stamps_by_suite: BTreeMap<&'static str, usize>,
}

/// The census of a whole suite. See [`stamp_census`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StampCensus {
    /// One entry per stage, in stage order.
    pub stages: Vec<StageCensus>,
}

impl StampCensus {
    /// Every stamp in the corpus, in any role, on any verifying artifact.
    #[must_use]
    pub fn total_stamps(&self) -> usize {
        self.stages.iter().map(|s| s.stamps).sum()
    }

    /// Stamps per signature suite, over every stage.
    #[must_use]
    pub fn stamps_by_suite(&self) -> BTreeMap<&'static str, usize> {
        let mut by_suite = BTreeMap::new();
        for stage in &self.stages {
            for (suite, count) in &stage.stamps_by_suite {
                *by_suite.entry(*suite).or_insert(0) += count;
            }
        }
        by_suite
    }
}

/// Count, for every stage of the suite `config` describes, who signed it.
///
/// Read-only. Artifacts that fail verify-on-inspect are listed, not counted.
///
/// # Errors
///
/// [`crate::EinmoError::Config`] if the suite's `einmo.toml` cannot be read
/// (the reviewer prefix would be unknown); any storage I/O failure.
pub fn stamp_census(config: &TestConfig) -> Result<StampCensus> {
    config.ensure_readable()?;
    let suite = EinmoSuite::scan(EinmoDirectory::new(config.clone()), None)?;
    let classifier = SignerClassifier::new(config);
    let mut stages = Vec::with_capacity(Stage::ALL.len());
    for stage in Stage::ALL {
        let role = format!("stage:{}", stage.dir_name());
        let mut census = StageCensus {
            stage,
            artifacts: 0,
            unverifiable: Vec::new(),
            without_stage_stamp: Vec::new(),
            without_post_quantum_stage_stamp: Vec::new(),
            signers: Vec::new(),
            anonymous_only: 0,
            stamps: 0,
            stamps_by_suite: BTreeMap::new(),
        };
        let mut by_key: BTreeMap<String, usize> = BTreeMap::new();
        for case in suite.cases() {
            let file = match case.read(ArtifactLocation::Stage(stage)) {
                Ok(Some(file)) => file,
                Ok(None) => continue,
                Err(_) => {
                    census.unverifiable.push(case.id().clone());
                    continue;
                }
            };
            census.artifacts += 1;
            census.stamps += file.stamps().entries().len();
            for stamp in file.stamps().entries() {
                *census
                    .stamps_by_suite
                    .entry(stamp.suite().identifier())
                    .or_insert(0) += 1;
            }
            // One artifact counts once per distinct key, however many stamps
            // that key left on it.
            let mut keys: Vec<&str> = file
                .stamps()
                .entries()
                .iter()
                .filter(|stamp| stamp.key() == role)
                .map(crate::signature::Stamp::pubkey_hex)
                .collect();
            keys.sort_unstable();
            keys.dedup();
            if keys.is_empty() {
                census.without_stage_stamp.push(case.id().clone());
                continue;
            }
            if !file
                .stamps()
                .entries()
                .iter()
                .any(|stamp| stamp.key() == role && stamp.suite().is_post_quantum())
            {
                census
                    .without_post_quantum_stage_stamp
                    .push(case.id().clone());
            }
            if keys
                .iter()
                .all(|key| classifier.classify(key) == SignerClass::Anonymous)
            {
                census.anonymous_only += 1;
            }
            for key in keys {
                *by_key.entry(key.to_string()).or_default() += 1;
            }
        }
        census.signers = by_key
            .into_iter()
            .map(|(pubkey_hex, artifacts)| SignerCount {
                class: classifier.classify(&pubkey_hex),
                pubkey_hex,
                artifacts,
            })
            .collect();
        // Most artifacts first; ties by key, so the order is deterministic.
        census.signers.sort_by(|a, b| {
            b.artifacts
                .cmp(&a.artifacts)
                .then(a.pubkey_hex.cmp(&b.pubkey_hex))
        });
        stages.push(census);
    }
    Ok(StampCensus { stages })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::KeySource;
    use crate::einmo_suite::{EinmoTestRunner, Evaluator, ValidationLevel};

    const COMPUTER_KEY: &str = "5b846599cda83acb9a67774f4d6970a396e0efb72cb508e544ef3c94c90e4853";
    const COMPILED_KEY: &str = "a5e456f9286268d2c0ab99878bfff84c7a24e14ad14bf51e696d2f5ddf37a6fa";

    struct Echo;
    impl Evaluator for Echo {
        fn evaluate(&self, source: &str) -> std::result::Result<Vec<String>, String> {
            Ok(vec![source.trim().to_string()])
        }
    }

    fn config_in(dir: &std::path::Path) -> TestConfig {
        TestConfig::new(dir, ValidationLevel::Output)
    }

    fn promote(config: &TestConfig, from: Stage, to: Stage, passphrase: &str, only: Option<&str>) {
        let ids =
            only.map(|name| vec![EinmoId::from_input_rel(std::path::Path::new(name)).unwrap()]);
        EinmoSuite::scan(EinmoDirectory::new(config.clone()), None)
            .unwrap()
            .promote(
                from,
                to,
                &KeySource::from_passphrase(passphrase),
                None,
                ids.as_deref(),
            )
            .unwrap();
    }

    /// Three cases generated, accepted and checked by the computer key; then
    /// two verified by "alice" and one of those also by "bob".
    fn corpus() -> (tempfile::TempDir, TestConfig) {
        let tmp = tempfile::tempdir().unwrap();
        let config = config_in(tmp.path());
        config.ensure_stage_dirs().unwrap();
        std::fs::create_dir_all(config.input_path()).unwrap();
        for name in ["a.foo", "b.foo", "c.foo"] {
            std::fs::write(config.input_path().join(name), name).unwrap();
        }
        EinmoTestRunner::new(config.clone())
            .evaluate_all(&Echo)
            .unwrap();
        promote(&config, Stage::Generated, Stage::Output, "", None);
        promote(&config, Stage::Output, Stage::Checked, "", None);
        promote(
            &config,
            Stage::Checked,
            Stage::Verified,
            "alice-passphrase",
            Some("a.foo"),
        );
        promote(
            &config,
            Stage::Checked,
            Stage::Verified,
            "alice-passphrase",
            Some("b.foo"),
        );
        promote(
            &config,
            Stage::Checked,
            Stage::Verified,
            "bob-passphrase",
            Some("b.foo"),
        );
        (tmp, config)
    }

    fn stage(census: &StampCensus, stage: Stage) -> &StageCensus {
        census.stages.iter().find(|s| s.stage == stage).unwrap()
    }

    fn pubkey(passphrase: &str) -> String {
        crate::signature::StageKeypair::derive(passphrase).pubkey_hex()
    }

    /// Found by review. The leading 32 bytes of a composite key are the
    /// ML-DSA half's matrix seed, which whoever makes the key chooses: a
    /// key can be made to begin with anybody's key. So a composite key is
    /// named by the hash of all of it, and its own leading bytes name
    /// nobody.
    #[test]
    fn a_composite_key_is_not_named_by_its_leading_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let alice = pubkey("alice-passphrase");
        let alice_composite = crate::signature::composite_pubkey_hex("alice-passphrase");
        // Keys as a forger makes them: beginning with Alice's version-1
        // key, or with the start of her composite key.
        let forged_from = |start: &str| format!("{start}{}", &"5a".repeat(1984)[start.len()..]);
        for (configured, forged) in [
            (alice.as_str(), forged_from(&alice)),
            (&alice_composite[..64], forged_from(&alice_composite[..64])),
        ] {
            let config = config_in(tmp.path()).with_reviewer_key_prefix(configured);
            assert_eq!(forged.len(), alice_composite.len());
            assert!(forged.starts_with(configured));
            assert_ne!(classify_signer(&forged, &config), SignerClass::Reviewer);
            let checkers = config_in(tmp.path()).with_required_checker_keys([configured]);
            assert_ne!(classify_signer(&forged, &checkers), SignerClass::Checker);
        }
        // Her composite key is named by its hash, in full or by a prefix.
        let name = crate::signature::signer_identity(&alice_composite).into_owned();
        assert_eq!(name.len(), 64);
        assert!(!alice_composite.starts_with(&name));
        for configured in [&name[..], &name[..32]] {
            let config = config_in(tmp.path()).with_reviewer_key_prefix(configured);
            assert_eq!(
                classify_signer(&alice_composite, &config),
                SignerClass::Reviewer
            );
        }
        // A version-1 key is named by itself, as before.
        let config = config_in(tmp.path()).with_reviewer_key_prefix(&alice[..32]);
        assert_eq!(classify_signer(&alice, &config), SignerClass::Reviewer);
        assert_eq!(crate::signature::signer_identity("zz"), "(not a key)");
    }

    #[test]
    fn publicly_known_keys_are_anonymous() {
        let tmp = tempfile::tempdir().unwrap();
        let config = config_in(tmp.path());
        assert_eq!(
            classify_signer(COMPUTER_KEY, &config),
            SignerClass::Anonymous
        );
        assert_eq!(
            classify_signer(COMPILED_KEY, &config),
            SignerClass::Anonymous
        );
    }

    #[test]
    fn a_key_is_a_reviewer_only_when_configured() {
        let tmp = tempfile::tempdir().unwrap();
        let alice = pubkey("alice-passphrase");
        let unconfigured = config_in(tmp.path());
        assert_eq!(classify_signer(&alice, &unconfigured), SignerClass::Unknown);
        let configured = unconfigured.clone().with_reviewer_key_prefix(&alice[..12]);
        assert_eq!(classify_signer(&alice, &configured), SignerClass::Reviewer);
        assert_eq!(
            classify_signer(&pubkey("bob-passphrase"), &configured),
            SignerClass::Unknown
        );
    }

    /// A passphrase written in einmo.toml is as public as the file. The key
    /// it derives must not be reported as some unknown party's.
    #[test]
    fn a_key_whose_passphrase_is_stored_in_einmo_toml_is_anonymous() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\nchecked = \"written down for everyone\"\n",
        )
        .unwrap();
        let config = config_in(tmp.path());
        let stored = pubkey("written down for everyone");
        assert_eq!(classify_signer(&stored, &config), SignerClass::Anonymous);
        // ...even if someone names it as the reviewer.
        let named = config.with_reviewer_key_prefix(&stored[..16]);
        assert_eq!(classify_signer(&stored, &named), SignerClass::Anonymous);
        // The same key under a config that does not store it is just unknown.
        let elsewhere = tempfile::tempdir().unwrap();
        assert_eq!(
            classify_signer(&stored, &config_in(elsewhere.path())),
            SignerClass::Unknown
        );
    }

    /// Naming the computer key as "the reviewer" must not launder it.
    #[test]
    fn a_reviewer_prefix_cannot_make_a_public_key_a_reviewer() {
        let tmp = tempfile::tempdir().unwrap();
        let config = config_in(tmp.path()).with_reviewer_key_prefix(&COMPUTER_KEY[..8]);
        assert_eq!(
            classify_signer(COMPUTER_KEY, &config),
            SignerClass::Anonymous
        );
        // An empty prefix matches every key by `starts_with`; it names no one.
        let empty = config_in(tmp.path()).with_reviewer_key_prefix("");
        assert_eq!(
            classify_signer(&pubkey("alice-passphrase"), &empty),
            SignerClass::Unknown
        );
    }

    #[test]
    fn census_counts_who_signed_each_stage() {
        let (_tmp, config) = corpus();
        let alice = pubkey("alice-passphrase");
        let bob = pubkey("bob-passphrase");
        let census = stamp_census(&config.clone().with_reviewer_key_prefix(&alice[..16])).unwrap();

        for s in [Stage::Generated, Stage::Output, Stage::Checked] {
            let c = stage(&census, s);
            assert_eq!(c.artifacts, 3, "{s}");
            assert_eq!(c.anonymous_only, 3, "{s}: all signed by the computer key");
            assert_eq!(c.signers.len(), 1, "{s}");
            assert_eq!(c.signers[0].pubkey_hex, COMPUTER_KEY);
            assert_eq!(c.signers[0].class, SignerClass::Anonymous);
            assert_eq!(c.signers[0].artifacts, 3);
            assert!(c.without_stage_stamp.is_empty() && c.unverifiable.is_empty());
        }

        let verified = stage(&census, Stage::Verified);
        assert_eq!(verified.artifacts, 2, "c.foo was never verified");
        assert_eq!(verified.anonymous_only, 0);
        // Most artifacts first: alice signed two, bob one.
        assert_eq!(
            verified
                .signers
                .iter()
                .map(|s| (s.pubkey_hex.as_str(), s.class, s.artifacts))
                .collect::<Vec<_>>(),
            vec![
                (alice.as_str(), SignerClass::Reviewer, 2),
                (bob.as_str(), SignerClass::Unknown, 1),
            ]
        );
    }

    /// Without a configured reviewer, the census says so by what it cannot
    /// say: every non-public key is merely unknown.
    #[test]
    fn without_a_configured_reviewer_nobody_is_a_reviewer() {
        let (_tmp, config) = corpus();
        let census = stamp_census(&config).unwrap();
        assert!(
            stage(&census, Stage::Verified)
                .signers
                .iter()
                .all(|s| s.class == SignerClass::Unknown)
        );
    }

    #[test]
    fn every_stamp_is_in_the_one_legacy_suite() {
        let (_tmp, config) = corpus();
        let census = stamp_census(&config).unwrap();
        let by_suite = census.stamps_by_suite();
        assert_eq!(by_suite.len(), 1);
        assert_eq!(by_suite[LEGACY_SIGNATURE_SUITE], census.total_stamps());
        assert!(census.total_stamps() > 0);
    }

    /// A stamp on an artifact that does not verify is not counted as anyone's
    /// attestation.
    #[test]
    fn an_unverifiable_artifact_is_listed_not_counted() {
        let (_tmp, config) = corpus();
        let path = config.stage_dir(Stage::Verified).join("a.foo.einmo");
        let mut bytes = std::fs::read(&path).unwrap();
        let at = bytes.iter().position(|b| *b == b'a').unwrap();
        bytes[at] = b'z';
        std::fs::write(&path, bytes).unwrap();

        let census = stamp_census(&config).unwrap();
        let verified = stage(&census, Stage::Verified);
        assert_eq!(verified.artifacts, 1);
        assert_eq!(verified.unverifiable.len(), 1);
        assert_eq!(verified.unverifiable[0].as_str(), "a.foo");
        let alice = pubkey("alice-passphrase");
        let alice_count = verified
            .signers
            .iter()
            .find(|s| s.pubkey_hex == alice)
            .unwrap();
        assert_eq!(
            alice_count.artifacts, 1,
            "only b.foo still counts for alice"
        );
    }

    #[test]
    fn an_empty_suite_has_an_empty_census() {
        let tmp = tempfile::tempdir().unwrap();
        let config = config_in(tmp.path());
        config.ensure_stage_dirs().unwrap();
        std::fs::create_dir_all(config.input_path()).unwrap();
        let census = stamp_census(&config).unwrap();
        assert_eq!(census.total_stamps(), 0);
        assert!(census.stamps_by_suite().is_empty());
        assert!(census.stages.iter().all(|s| s.artifacts == 0));
    }

    #[test]
    fn census_refuses_an_unreadable_config() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("einmo.toml"), "[signing").unwrap();
        assert!(stamp_census(&config_in(tmp.path())).is_err());
    }
}
