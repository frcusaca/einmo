//! (`EIMP-12` prototype.) Delegations: a principal's signed statement that
//! an agent key may make certain promotions for a limited time.
//!
//! A delegation is an einmo envelope, `einmo.agents/<name>.einmo` in the
//! suite directory, whose one body section `DELEGATION` holds the terms and
//! whose one stamp, `stage:delegation`, is the principal's. No new
//! signature format is involved. The stamp is the only one in the file, so
//! what it signs is exactly the envelope's header, its metadata (which
//! names the file `einmo.agents/<name>` and lists the one section) and the
//! terms: a signature made over anything else is not a signature over
//! those bytes, and cannot be passed off as a delegation.
//!
//! The principal signs with the key the suite already names as its
//! reviewer (`[signing] reviewer_key_prefix`).
//!
//! What a delegation establishes is that the principal answers for the
//! key. It does not establish which program holds the key, nor that the
//! key stayed where it was put.

use std::path::{Path, PathBuf};

use crate::config::{KeySource, TestConfig};
use crate::error::{EinmoError, Result};
use crate::format::{EinmoFile, Metadata, Section, Status};
use crate::signature::{StageKeypair, Stamps};
use crate::stage::Stage;

/// The directory, inside a suite, that holds its delegations.
pub const AGENTS_DIR: &str = "einmo.agents";
/// The body section holding a delegation's terms.
const SECTION: &str = "DELEGATION";
/// The stamp a principal signs a delegation with.
const STAMP_KEY: &str = "stage:delegation";
/// The body section, and stamp, of a revocation.
const REVOCATION_SECTION: &str = "REVOCATION";
const REVOCATION_STAMP_KEY: &str = "stage:revocation";

/// The terms a principal signs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegationTerms {
    /// The agent's public key (64 lowercase hex characters).
    pub agent_key: String,
    /// What the principal says the agent is. einmo verifies the signature
    /// on this statement, not the statement.
    pub label: String,
    /// The promotions the agent may make. Never one into `verified`.
    pub may: Vec<(Stage, Stage)>,
    /// The first moment a stamp is covered (einmo's timestamp form).
    pub valid_from: String,
    /// The moment from which a stamp is no longer covered.
    pub valid_until: String,
}

/// A delegation read from a suite and found to be signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegation {
    name: String,
    terms: DelegationTerms,
    principal_key: String,
    revoked_at: Option<String>,
}

/// Whether a delegation covers a stamp, and if not, why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Coverage {
    /// A delegation of this name covers the stamp.
    Covered(String),
    /// No delegation names the key.
    NotDelegated,
    /// A delegation names the key, and does not allow this promotion.
    TransitionNotAllowed(String),
    /// The stamp's time is outside the delegation's window.
    OutsideWindow(String),
    /// The stamp was made at or after the delegation was revoked.
    Revoked(String),
}

impl DelegationTerms {
    /// The terms as einmo writes them in the `DELEGATION` section.
    fn to_body(&self) -> String {
        let may: Vec<String> = self
            .may
            .iter()
            .map(|(from, to)| format!("{:?}", format!("{from}>{to}")))
            .collect();
        format!(
            "agent_key = {:?}\nlabel = {}\nmay = [{}]\nvalid_from = {:?}\nvalid_until = {:?}\n",
            self.agent_key,
            toml::Value::String(self.label.clone()),
            may.join(", "),
            self.valid_from,
            self.valid_until,
        )
    }

    fn from_body(body: &str) -> Result<Self> {
        let bad = |why: String| EinmoError::Config(format!("delegation: {why}"));
        let table: toml::Table = body.parse().map_err(|e| bad(format!("{e}")))?;
        const KEYS: [&str; 5] = ["agent_key", "label", "may", "valid_from", "valid_until"];
        if let Some(unknown) = table.keys().find(|key| !KEYS.contains(&key.as_str())) {
            return Err(bad(format!("`{unknown}` is not a term einmo knows")));
        }
        let text = |key: &str| -> Result<String> {
            table
                .get(key)
                .and_then(toml::Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| bad(format!("`{key}` is missing or not text")))
        };
        let may = table
            .get("may")
            .and_then(toml::Value::as_array)
            .ok_or_else(|| bad("`may` is missing or not a list".to_string()))?
            .iter()
            .map(|entry| {
                let entry = entry
                    .as_str()
                    .ok_or_else(|| bad("`may` holds something that is not text".to_string()))?;
                let (from, to) = entry
                    .split_once('>')
                    .ok_or_else(|| bad(format!("`may` entry {entry:?} is not `<from>><to>`")))?;
                Ok((Stage::parse(from)?, Stage::parse(to)?))
            })
            .collect::<Result<Vec<_>>>()?;
        let terms = DelegationTerms {
            agent_key: text("agent_key")?,
            label: text("label")?,
            may,
            valid_from: text("valid_from")?,
            valid_until: text("valid_until")?,
        };
        terms.validate()?;
        Ok(terms)
    }

    /// The rules every delegation obeys, at signing and at reading.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] naming the term that breaks a rule.
    pub fn validate(&self) -> Result<()> {
        let bad = |why: String| Err(EinmoError::Config(format!("delegation: {why}")));
        let hex64 = |key: &str| {
            key.len() == 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if !hex64(&self.agent_key) {
            return bad("`agent_key` is not 64 lowercase hex characters".to_string());
        }
        if crate::signature::is_computer_key(&self.agent_key) {
            return bad(
                "`agent_key` is the computer key, which anyone can sign with: it identifies \
                 no agent"
                    .to_string(),
            );
        }
        if self.label.trim().is_empty()
            || self.label.len() > 200
            || self.label.chars().any(char::is_control)
        {
            return bad("`label` must be one line of at most 200 characters".to_string());
        }
        if self.may.is_empty() {
            return bad("`may` allows nothing".to_string());
        }
        for (from, to) in &self.may {
            // Malformed, not merely ignored: attesting is never delegated.
            if *to == Stage::Verified {
                return bad(format!(
                    "`may` includes `{from}>{to}`: a promotion to verified is a person's \
                     attestation and cannot be delegated"
                ));
            }
            if !crate::transitions::is_legal_transition(*from, *to) {
                return bad(format!(
                    "`may` includes `{from}>{to}`, which is not a promotion"
                ));
            }
        }
        for (name, value) in [
            ("valid_from", &self.valid_from),
            ("valid_until", &self.valid_until),
        ] {
            if !is_timestamp(value) {
                return bad(format!(
                    "`{name}` is not a UTC time as einmo writes it \
                     (YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ)"
                ));
            }
        }
        if self.valid_from >= self.valid_until {
            return bad("`valid_until` is not after `valid_from`".to_string());
        }
        Ok(())
    }
}

/// `2026-12-29T19:47:04.000000000Z`: the one form einmo writes, in which
/// text order is time order.
fn is_timestamp(text: &str) -> bool {
    const SHAPE: &[u8; 30] = b"dddd-dd-ddTdd:dd:dd.dddddddddZ";
    text.len() == SHAPE.len()
        && text.bytes().zip(SHAPE).all(|(byte, shape)| match shape {
            b'd' => byte.is_ascii_digit(),
            other => byte == *other,
        })
}

/// A time as a person writes it — `2027-01-05`, `2027-01-05T12:00:00Z`,
/// or einmo's own full form — in einmo's full form.
///
/// # Errors
///
/// Returns [`EinmoError::Config`] for anything else.
pub fn normalize_time(text: &str) -> Result<String> {
    let full = match text.len() {
        10 => format!("{text}T00:00:00.000000000Z"),
        20 => format!("{}.000000000Z", text.trim_end_matches('Z')),
        _ => text.to_string(),
    };
    // The shape, and a real moment: `2027-40-05` has the shape.
    let real =
        time::OffsetDateTime::parse(&full, &time::format_description::well_known::Rfc3339).is_ok();
    if is_timestamp(&full) && real {
        Ok(full)
    } else {
        Err(EinmoError::Config(format!(
            "{text:?} is not a UTC time: write YYYY-MM-DD or YYYY-MM-DDTHH:MM:SSZ"
        )))
    }
}

impl Delegation {
    /// The file name stem the delegation was read from.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The signed terms.
    #[must_use]
    pub fn terms(&self) -> &DelegationTerms {
        &self.terms
    }

    /// The public key (hex) of the principal who signed.
    #[must_use]
    pub fn principal_key(&self) -> &str {
        &self.principal_key
    }

    /// When the principal revoked it, if they have.
    #[must_use]
    pub fn revoked_at(&self) -> Option<&str> {
        self.revoked_at.as_deref()
    }
}

/// Where the delegation named `name` lives in `work_dir`.
fn delegation_path(work_dir: &Path, name: &str) -> PathBuf {
    work_dir.join(AGENTS_DIR).join(format!("{name}.einmo"))
}

fn revocation_path(work_dir: &Path, name: &str) -> PathBuf {
    work_dir
        .join(AGENTS_DIR)
        .join(format!("{name}.revoked.einmo"))
}

/// A name is one plain path component.
fn validate_name(name: &str) -> Result<()> {
    let plain = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if plain {
        Ok(())
    } else {
        Err(EinmoError::Config(format!(
            "a delegation's name is letters, digits, `-` and `_` (at most 64): {name:?}"
        )))
    }
}

/// One signed record: a single body section under a single claim stamp.
fn signed_record(
    config: &TestConfig,
    test: String,
    section: &str,
    body: String,
    stamp_key: &str,
    principal: &StageKeypair,
) -> Result<Vec<u8>> {
    let metadata = Metadata {
        test,
        suite: config.suite_name().to_string(),
        producer: String::from("einmo"),
        producer_diff: String::new(),
        generated: crate::signature::now_iso8601(),
        status: Status::Normal,
        status_detail: String::new(),
        reference: String::new(),
        sections: vec![section.to_string(), "STAMPS".to_string()],
    };
    let mut file = EinmoFile::new(
        config.encoding(),
        config.separator(),
        metadata,
        vec![Section::new(section, body)],
        Stamps::new(),
    );
    file.append_stage_stamp_with(stamp_key, principal);
    file.serialize()
}

/// Sign `terms` as `principal` and write the delegation `name` into the
/// suite. Refuses to replace one that exists: a delegation is changed by
/// revoking it and making another.
///
/// # Errors
///
/// Returns an error if the terms break a rule, the principal's key is one
/// anyone can derive, or the file exists or cannot be written.
pub fn delegate(
    config: &TestConfig,
    name: &str,
    terms: &DelegationTerms,
    principal: &KeySource,
) -> Result<PathBuf> {
    let principal = &StageKeypair::derive(principal.passphrase());
    validate_name(name)?;
    terms.validate()?;
    refuse_public_principal(principal)?;
    let path = delegation_path(config.work_dir(), name);
    if path.exists() {
        return Err(EinmoError::Config(format!(
            "{} exists: revoke it and delegate under another name",
            path.display()
        )));
    }
    let bytes = signed_record(
        config,
        format!("{AGENTS_DIR}/{name}"),
        SECTION,
        terms.to_body(),
        STAMP_KEY,
        principal,
    )?;
    crate::stage::ensure_parent_dir(&path)?;
    std::fs::write(&path, bytes).map_err(|e| EinmoError::io(&path, e))?;
    Ok(path)
}

/// Revoke the delegation `name`, as the principal who signed it, from now.
/// Stamps made before now stay covered.
///
/// # Errors
///
/// Returns an error if there is no such delegation, `principal` is not the
/// key that signed it, or it is already revoked.
pub fn revoke(config: &TestConfig, name: &str, principal: &KeySource) -> Result<PathBuf> {
    let principal = &StageKeypair::derive(principal.passphrase());
    validate_name(name)?;
    let delegation = read_one(config, name)?;
    if delegation.principal_key != principal.pubkey_hex() {
        return Err(EinmoError::Config(format!(
            "the delegation {name:?} was signed by another key: only its principal revokes it"
        )));
    }
    let path = revocation_path(config.work_dir(), name);
    if path.exists() {
        return Err(EinmoError::Config(format!("{name:?} is already revoked")));
    }
    let body = format!(
        "agent_key = {:?}\nrevoked_at = {:?}\n",
        delegation.terms.agent_key,
        crate::signature::now_iso8601()
    );
    let bytes = signed_record(
        config,
        format!("{AGENTS_DIR}/{name}.revoked"),
        REVOCATION_SECTION,
        body,
        REVOCATION_STAMP_KEY,
        principal,
    )?;
    std::fs::write(&path, bytes).map_err(|e| EinmoError::io(&path, e))?;
    Ok(path)
}

fn refuse_public_principal(principal: &StageKeypair) -> Result<()> {
    if crate::signature::is_computer_key(&principal.pubkey_hex()) {
        return Err(EinmoError::Config(
            "a delegation is signed by a person's key: the empty passphrase gives the \
             computer key, which answers for nobody"
                .to_string(),
        ));
    }
    Ok(())
}

/// Read a signed record: verified bytes, the expected name, exactly one
/// body section, and exactly one stamp, named `stamp_key`. Returns the
/// body and the signer's key.
fn read_record(
    path: &Path,
    suite: &str,
    test: &str,
    section: &str,
    stamp_key: &str,
) -> Result<(String, String)> {
    let bytes = std::fs::read(path).map_err(|e| EinmoError::io(path, e))?;
    let refuse = |why: String| EinmoError::Verification(format!("{}: {why}", path.display()));
    let file = crate::verify_bytes(&bytes).map_err(|e| refuse(e.to_string()))?;
    if file.metadata().test != test {
        return Err(refuse(format!(
            "signed as {:?}, not as {test:?}",
            file.metadata().test
        )));
    }
    // A record is the reviewer's decision for ONE suite: a copy placed in
    // another suite the same reviewer owns decides nothing there.
    if file.metadata().suite != suite {
        return Err(refuse(format!(
            "signed for the suite {:?}, not for {suite:?}",
            file.metadata().suite
        )));
    }
    let [only] = file.sections() else {
        return Err(refuse(format!("holds more than a {section} section")));
    };
    if only.name() != section {
        return Err(refuse(format!("holds no {section} section")));
    }
    let [stamp] = file.stamps().entries() else {
        return Err(refuse("carries more than one stamp".to_string()));
    };
    // The one stamp signs everything before it: the name checked above
    // and the section just read.
    if stamp.key() != stamp_key || !stamp.signs_content() {
        return Err(refuse(format!("is not signed by a `{stamp_key}` stamp")));
    }
    Ok((only.body().to_string(), stamp.pubkey_hex().to_string()))
}

fn read_one(config: &TestConfig, name: &str) -> Result<Delegation> {
    let path = delegation_path(config.work_dir(), name);
    let (body, principal_key) = read_record(
        &path,
        config.suite_name(),
        &format!("{AGENTS_DIR}/{name}"),
        SECTION,
        STAMP_KEY,
    )?;
    let terms = DelegationTerms::from_body(&body)
        .map_err(|e| EinmoError::Verification(format!("{}: {e}", path.display())))?;
    let revocation = revocation_path(config.work_dir(), name);
    let revoked_at = if revocation.exists() {
        let (body, revoker) = read_record(
            &revocation,
            config.suite_name(),
            &format!("{AGENTS_DIR}/{name}.revoked"),
            REVOCATION_SECTION,
            REVOCATION_STAMP_KEY,
        )?;
        let refuse =
            |why: &str| EinmoError::Verification(format!("{}: {why}", revocation.display()));
        let table: toml::Table = body.parse().map_err(|_| refuse("is not readable"))?;
        let field = |key: &str| table.get(key).and_then(toml::Value::as_str);
        let at = field("revoked_at").filter(|at| is_timestamp(at));
        match (field("agent_key"), at) {
            (Some(key), Some(at)) if key == terms.agent_key && revoker == principal_key => {
                Some(at.to_string())
            }
            // A revocation that is not the principal's, or for another
            // key, revokes nothing — but it is not silently ignored.
            _ => {
                return Err(refuse(
                    "is not this delegation's principal revoking this key",
                ));
            }
        }
    } else {
        None
    };
    Ok(Delegation {
        name: name.to_string(),
        terms,
        principal_key,
        revoked_at,
    })
}

/// The delegations of one suite whose principal the suite's configuration
/// authorizes.
#[derive(Debug, Clone, Default)]
pub struct Delegations {
    valid: Vec<Delegation>,
    /// Files that are present and do not count, each with why.
    refused: Vec<String>,
}

impl Delegations {
    /// Read `einmo.agents/` of the suite. A delegation counts when it
    /// verifies and its principal is the suite's configured reviewer
    /// (`[signing] reviewer_key_prefix`); with no reviewer configured,
    /// nobody is authorized to delegate and none counts.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if the directory cannot be listed.
    pub fn load(config: &TestConfig) -> Result<Self> {
        let dir = config.work_dir().join(AGENTS_DIR);
        let mut loaded = Delegations::default();
        if !dir.is_dir() {
            return Ok(loaded);
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .map_err(|e| EinmoError::io(&dir, e))?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter_map(|file| file.strip_suffix(".einmo").map(str::to_string))
            .filter(|stem| !stem.ends_with(".revoked"))
            .collect();
        names.sort();
        for name in names {
            let read = validate_name(&name).and_then(|()| read_one(config, &name));
            match read {
                Ok(delegation) => match config.reviewer_key_prefix() {
                    Some(prefix)
                        if !prefix.is_empty()
                            // By the signer's NAME: a key of another suite
                            // can be made to begin with any bytes.
                            && crate::signature::signer_identity(&delegation.principal_key)
                                .starts_with(prefix) =>
                    {
                        loaded.valid.push(delegation);
                    }
                    _ => loaded.refused.push(format!(
                        "{name}: signed by {}…, which is not this suite's configured reviewer",
                        &delegation.principal_key[..16]
                    )),
                },
                Err(error) => loaded.refused.push(format!("{name}: {error}")),
            }
        }
        Ok(loaded)
    }

    /// The delegations that count.
    #[must_use]
    pub fn valid(&self) -> &[Delegation] {
        &self.valid
    }

    /// Files in `einmo.agents/` that do not count, each with why.
    #[must_use]
    pub fn refused(&self) -> &[String] {
        &self.refused
    }

    /// Whether any delegation names `pubkey_hex` as an agent — in or out
    /// of its window. An agent's key is never a person's.
    #[must_use]
    pub fn names_agent(&self, pubkey_hex: &str) -> bool {
        self.valid
            .iter()
            .any(|delegation| delegation.terms.agent_key == pubkey_hex)
    }

    /// Whether a stamp by `pubkey_hex`, recording `timestamp`, promoting
    /// `from` to `to`, is covered.
    ///
    /// The timestamp is the signer's own word: the window limits an honest
    /// agent and makes a dishonest one's back-dating a signed false
    /// statement. It is not a cryptographic bound.
    #[must_use]
    pub fn coverage(&self, pubkey_hex: &str, from: Stage, to: Stage, timestamp: &str) -> Coverage {
        let mut verdict = Coverage::NotDelegated;
        for delegation in &self.valid {
            let terms = &delegation.terms;
            if terms.agent_key != pubkey_hex {
                continue;
            }
            let name = delegation.name.clone();
            let this = if !terms.may.contains(&(from, to)) {
                Coverage::TransitionNotAllowed(name)
            } else if timestamp < terms.valid_from.as_str()
                || timestamp >= terms.valid_until.as_str()
            {
                Coverage::OutsideWindow(name)
            } else if delegation
                .revoked_at
                .as_deref()
                .is_some_and(|at| timestamp >= at)
            {
                Coverage::Revoked(name)
            } else {
                return Coverage::Covered(name);
            };
            verdict = this;
        }
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::einmo_suite::ValidationLevel;

    fn terms(agent_key: &str) -> DelegationTerms {
        DelegationTerms {
            agent_key: agent_key.to_string(),
            label: "an agent \"in quotes\", CI runner".to_string(),
            may: vec![
                (Stage::Generated, Stage::Output),
                (Stage::Output, Stage::Checked),
            ],
            valid_from: "2026-01-01T00:00:00.000000000Z".to_string(),
            valid_until: "2027-01-01T00:00:00.000000000Z".to_string(),
        }
    }

    fn agent_key() -> String {
        StageKeypair::derive("an agent's own key").pubkey_hex()
    }

    /// A suite directory whose configured reviewer is `principal`.
    fn suite_for(principal: &KeySource) -> (tempfile::TempDir, TestConfig) {
        let tmp = tempfile::tempdir().unwrap();
        let prefix = &StageKeypair::derive(principal.passphrase()).pubkey_hex()[..40];
        std::fs::write(
            tmp.path().join("einmo.toml"),
            format!("[signing]\nreviewer_key_prefix = \"{prefix}\"\n"),
        )
        .unwrap();
        let config = TestConfig::new(tmp.path(), ValidationLevel::Checked);
        (tmp, config)
    }

    const INSIDE: &str = "2026-06-01T00:00:00.000000000Z";

    #[test]
    fn a_time_is_accepted_as_a_person_writes_it() {
        assert_eq!(normalize_time("2026-06-01").unwrap(), INSIDE);
        assert_eq!(normalize_time("2026-06-01T00:00:00Z").unwrap(), INSIDE);
        assert_eq!(normalize_time(INSIDE).unwrap(), INSIDE);
        for bad in [
            "",
            "tomorrow",
            "2026-6-1",
            "2026-06-01T00:00:00",
            "2026-06-01 00:00:00Z",
        ] {
            assert!(normalize_time(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_delegation_covers_what_its_terms_say_and_nothing_else() {
        let principal = KeySource::from_passphrase("the maintainer's passphrase");
        let (_tmp, config) = suite_for(&principal);
        let agent = agent_key();
        delegate(&config, "ci", &terms(&agent), &principal).unwrap();
        let loaded = Delegations::load(&config).unwrap();
        assert!(loaded.refused().is_empty(), "{:?}", loaded.refused());
        assert_eq!(loaded.valid().len(), 1);
        assert_eq!(
            loaded.valid()[0].terms(),
            &terms(&agent),
            "read back as written"
        );
        assert!(loaded.names_agent(&agent));

        let cover = |key: &str, from, to, at: &str| loaded.coverage(key, from, to, at);
        let covered = Coverage::Covered("ci".to_string());
        assert_eq!(
            cover(&agent, Stage::Output, Stage::Checked, INSIDE),
            covered
        );
        assert_eq!(
            cover(&agent, Stage::Generated, Stage::Output, INSIDE),
            covered
        );
        assert_eq!(
            cover(
                &agent,
                Stage::Output,
                Stage::Checked,
                "2025-12-31T23:59:59.000000000Z"
            ),
            Coverage::OutsideWindow("ci".to_string()),
            "not yet valid"
        );
        assert_eq!(
            cover(
                &agent,
                Stage::Output,
                Stage::Checked,
                "2027-01-01T00:00:00.000000000Z"
            ),
            Coverage::OutsideWindow("ci".to_string()),
            "expired"
        );
        assert_eq!(
            cover(&"0".repeat(64), Stage::Output, Stage::Checked, INSIDE),
            Coverage::NotDelegated
        );
        // A second delegation of the same name is refused, not replaced.
        assert!(delegate(&config, "ci", &terms(&agent), &principal).is_err());
    }

    #[test]
    fn terms_that_break_a_rule_are_refused_at_signing() {
        let principal = KeySource::from_passphrase("the maintainer's passphrase");
        let (_tmp, config) = suite_for(&principal);
        let good = terms(&agent_key());
        let refused = |change: &dyn Fn(&mut DelegationTerms), word: &str| {
            let mut bad = good.clone();
            change(&mut bad);
            let error = delegate(&config, "x", &bad, &principal)
                .unwrap_err()
                .to_string();
            assert!(error.contains(word), "{word}: {error}");
        };
        // Attesting is never delegated: malformed, not ignored.
        refused(
            &|t| t.may.push((Stage::Checked, Stage::Verified)),
            "cannot be delegated",
        );
        refused(&|t| t.may.clear(), "allows nothing");
        refused(
            &|t| t.may = vec![(Stage::Checked, Stage::Output)],
            "not a promotion",
        );
        refused(
            &|t| t.agent_key = StageKeypair::derive("").pubkey_hex(),
            "computer key",
        );
        refused(&|t| t.agent_key = "ABCD".to_string(), "agent_key");
        refused(&|t| t.label = "two\nlines".to_string(), "label");
        refused(&|t| t.valid_until = "next year".to_string(), "valid_until");
        refused(&|t| t.valid_until = t.valid_from.clone(), "not after");
        // Nor is one signed by the key anyone can derive, or oddly named.
        let nobody = KeySource::from_passphrase("");
        assert!(delegate(&config, "x", &good, &nobody).is_err());
        assert!(delegate(&config, "../x", &good, &principal).is_err());
        assert!(!config.work_dir().join(AGENTS_DIR).join("x.einmo").exists());
    }

    /// Found by review: a delegation copied into another suite the same
    /// reviewer owns counted there.
    #[test]
    fn a_delegation_counts_only_in_the_suite_it_was_signed_for() {
        let principal = KeySource::from_passphrase("the maintainer's passphrase");
        let (_low, low) = suite_for(&principal);
        let low = low.with_suite_name("lowstakes");
        let (_pay, payments) = suite_for(&principal);
        let payments = payments.with_suite_name("payments");
        let agent = agent_key();
        let signed = delegate(&low, "ci", &terms(&agent), &principal).unwrap();
        assert_eq!(Delegations::load(&low).unwrap().valid().len(), 1);

        let copied = delegation_path(payments.work_dir(), "ci");
        std::fs::create_dir_all(copied.parent().unwrap()).unwrap();
        std::fs::copy(&signed, &copied).unwrap();
        let loaded = Delegations::load(&payments).unwrap();
        assert!(loaded.valid().is_empty());
        assert!(!loaded.names_agent(&agent));
        assert!(
            loaded.refused()[0].contains("signed for the suite \"lowstakes\""),
            "{:?}",
            loaded.refused()
        );
    }

    #[test]
    fn a_time_must_be_a_real_moment_not_only_have_the_shape() {
        for text in ["2027-40-05", "2027-02-30", "2027-01-05T25:00:00Z"] {
            assert!(normalize_time(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_delegation_counts_only_if_the_configured_reviewer_signed_it_unaltered() {
        let principal = KeySource::from_passphrase("the maintainer's passphrase");
        let (_tmp, config) = suite_for(&principal);
        let agent = agent_key();
        // Signed by somebody else.
        let stranger = KeySource::from_passphrase("somebody else entirely");
        delegate(&config, "stranger", &terms(&agent), &stranger).unwrap();
        let loaded = Delegations::load(&config).unwrap();
        assert!(loaded.valid().is_empty());
        assert!(loaded.refused()[0].contains("not this suite's configured reviewer"));
        assert!(!loaded.names_agent(&agent));
        std::fs::remove_file(delegation_path(config.work_dir(), "stranger")).unwrap();

        // The principal's, with any term altered afterwards.
        let path = delegate(&config, "ci", &terms(&agent), &principal).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for (from, to) in [
            ("2027-01-01", "2099-01-01"),
            (
                "\"output>checked\"",
                "\"output>checked\", \"checked>verified\"",
            ),
            (agent.as_str(), &"1".repeat(64)),
            ("CI runner", "the maintainer"),
        ] {
            let altered = text.replacen(from, to, 1);
            assert_ne!(altered, text, "{from}");
            std::fs::write(&path, altered).unwrap();
            let loaded = Delegations::load(&config).unwrap();
            assert!(loaded.valid().is_empty(), "{from} -> {to}");
            assert_eq!(loaded.refused().len(), 1);
        }
        // Copied under another name: it was signed as `ci`.
        std::fs::write(&path, &text).unwrap();
        std::fs::copy(&path, delegation_path(config.work_dir(), "other")).unwrap();
        let loaded = Delegations::load(&config).unwrap();
        assert_eq!(loaded.valid().len(), 1);
        assert!(
            loaded.refused()[0].contains("signed as"),
            "{:?}",
            loaded.refused()
        );

        // With no reviewer configured nobody may delegate.
        std::fs::remove_file(config.work_dir().join("einmo.toml")).unwrap();
        let unconfigured = TestConfig::new(config.work_dir(), ValidationLevel::Checked);
        assert!(Delegations::load(&unconfigured).unwrap().valid().is_empty());
    }

    #[test]
    fn revoking_leaves_earlier_stamps_covered_and_refuses_later_ones() {
        let principal = KeySource::from_passphrase("the maintainer's passphrase");
        let (_tmp, config) = suite_for(&principal);
        let agent = agent_key();
        let mut long = terms(&agent);
        long.valid_until = "2999-01-01T00:00:00.000000000Z".to_string();
        delegate(&config, "ci", &long, &principal).unwrap();
        // Only the principal revokes.
        let stranger = KeySource::from_passphrase("somebody else entirely");
        assert!(revoke(&config, "ci", &stranger).is_err());
        assert!(revoke(&config, "none", &principal).is_err());
        revoke(&config, "ci", &principal).unwrap();
        assert!(
            revoke(&config, "ci", &principal).is_err(),
            "already revoked"
        );

        let loaded = Delegations::load(&config).unwrap();
        assert!(loaded.refused().is_empty(), "{:?}", loaded.refused());
        let at = loaded.valid()[0].revoked_at().unwrap().to_string();
        let cover = |time: &str| loaded.coverage(&agent, Stage::Output, Stage::Checked, time);
        assert_eq!(cover(INSIDE), Coverage::Covered("ci".to_string()));
        assert_eq!(cover(&at), Coverage::Revoked("ci".to_string()));
        assert_eq!(
            cover("2998-01-01T00:00:00.000000000Z"),
            Coverage::Revoked("ci".to_string())
        );
        assert!(
            loaded.names_agent(&agent),
            "still an agent's key, never a person's"
        );
    }
}
