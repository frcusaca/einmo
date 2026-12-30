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
/// The roster's file name stem: `einmo.agents/roster.einmo`.
const ROSTER: &str = "roster";
const ROSTER_SECTION: &str = "ROSTER";
const ROSTER_STAMP_KEY: &str = "stage:roster";

/// The reviewer's signed, numbered list of every delegation of the suite
/// and, for each, the revocation that ended it if one did — each named by
/// the SHA-256 of its file.
///
/// A delegation counts only as the latest roster lists it. So a file taken
/// away cannot bring anything back: deleting a revocation leaves the
/// roster saying "revoked, by a file that is missing", and restoring a
/// deleted delegation restores a file the roster does not list. `delegate`
/// and `undelegate` sign a new roster, one number higher, each time.
///
/// What it does not do: an older roster put back together with the files
/// it listed is a consistent older state. The number is there so that a
/// record kept elsewhere (a commit message, a release note) can say which
/// roster is current; einmo keeps no such record.
#[derive(Debug, Clone, Default)]
struct Roster {
    number: u64,
    signer: String,
    /// `(name, delegation digest, revocation digest or "")`.
    live: Vec<(String, String, String)>,
}

fn roster_path(work_dir: &Path) -> PathBuf {
    work_dir.join(AGENTS_DIR).join(format!("{ROSTER}.einmo"))
}

/// The SHA-256 of a file's bytes, hex; empty if there is no such file.
fn file_digest(path: &Path) -> String {
    use sha2::{Digest as _, Sha256};
    std::fs::read(path)
        .map(|bytes| hex::encode(Sha256::digest(bytes)))
        .unwrap_or_default()
}

/// Every delegation name the directory holds a file for, sorted.
fn names_on_disk(work_dir: &Path) -> Result<Vec<String>> {
    let dir = work_dir.join(AGENTS_DIR);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map_err(|e| EinmoError::io(&dir, e))?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|file| file.strip_suffix(".einmo").map(str::to_string))
        .filter(|stem| !stem.ends_with(".revoked") && stem != ROSTER)
        .collect();
    names.sort();
    Ok(names)
}

fn read_roster(config: &TestConfig) -> Result<Option<Roster>> {
    let path = roster_path(config.work_dir());
    if !path.exists() {
        return Ok(None);
    }
    let (body, signer) = read_record(
        &path,
        config.suite_name(),
        &format!("{AGENTS_DIR}/{ROSTER}"),
        ROSTER_SECTION,
        ROSTER_STAMP_KEY,
    )?;
    let refuse = |why: &str| EinmoError::Verification(format!("{}: {why}", path.display()));
    let table: toml::Table = body.parse().map_err(|_| refuse("is not readable"))?;
    let number = table
        .get("number")
        .and_then(toml::Value::as_integer)
        .and_then(|n| u64::try_from(n).ok())
        .filter(|n| *n >= 1)
        .ok_or_else(|| refuse("has no number"))?;
    let live = table
        .get("live")
        .and_then(toml::Value::as_array)
        .ok_or_else(|| refuse("has no list"))?
        .iter()
        .map(|entry| {
            let fields: Option<Vec<&str>> = entry
                .as_array()
                .and_then(|fields| fields.iter().map(toml::Value::as_str).collect());
            match fields.as_deref() {
                Some([name, delegation, revocation]) => Ok((
                    (*name).to_string(),
                    (*delegation).to_string(),
                    (*revocation).to_string(),
                )),
                _ => Err(refuse("has an entry that is not name, hash, hash")),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(Roster {
        number,
        signer,
        live,
    }))
}

/// Sign a new roster, one number above the last, listing every delegation
/// file `principal` signed as it now stands, with its revocation if any.
fn write_roster(config: &TestConfig, principal: &StageKeypair) -> Result<u64> {
    let work_dir = config.work_dir();
    let number = match read_roster(config) {
        Ok(Some(roster)) => roster.number + 1,
        Ok(None) => 1,
        Err(error) => {
            return Err(EinmoError::Config(format!(
                "{error}. The roster cannot be read, so its number cannot be continued: \
                 restore it, or delete it to begin again at 1"
            )));
        }
    };
    let mut entries = String::new();
    for name in names_on_disk(work_dir)? {
        let Ok(delegation) = validate_name(&name).and_then(|()| read_one(config, &name)) else {
            continue; // not a delegation that reads: nothing to list
        };
        if delegation.principal_key != principal.pubkey_hex() {
            continue; // another key's: not this principal's to list
        }
        entries.push_str(&format!(
            "  [{:?}, {:?}, {:?}],\n",
            name,
            file_digest(&delegation_path(work_dir, &name)),
            file_digest(&revocation_path(work_dir, &name)),
        ));
    }
    let bytes = signed_record(
        config,
        format!("{AGENTS_DIR}/{ROSTER}"),
        ROSTER_SECTION,
        format!("number = {number}\nlive = [\n{entries}]\n"),
        ROSTER_STAMP_KEY,
        principal,
    )?;
    let path = roster_path(work_dir);
    crate::stage::ensure_parent_dir(&path)?;
    std::fs::write(&path, bytes).map_err(|e| EinmoError::io(&path, e))?;
    Ok(number)
}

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
    if plain && name != ROSTER {
        Ok(())
    } else {
        Err(EinmoError::Config(format!(
            "a delegation's name is letters, digits, `-` and `_` (at most 64), and not \
             `{ROSTER}`: {name:?}"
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
    write_roster(config, principal)?;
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
    // A delegation whose file was deleted by hand is still on the roster,
    // which then names a missing file: signing a new roster takes it off.
    if !delegation_path(config.work_dir(), name).exists()
        && read_roster(config)?.is_some_and(|roster| {
            roster.signer == principal.pubkey_hex()
                && roster.live.iter().any(|(listed, _, _)| listed == name)
        })
    {
        write_roster(config, principal)?;
        return Ok(roster_path(config.work_dir()));
    }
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
    write_roster(config, principal)?;
    Ok(path)
}

/// Whether `pubkey_hex` is the suite's configured reviewer's, by the
/// signer's NAME: a key of another suite can be made to begin with any
/// bytes.
fn is_reviewer(config: &TestConfig, pubkey_hex: &str) -> bool {
    let name = crate::signature::signer_identity(pubkey_hex);
    config
        .reviewer_key_names()
        .iter()
        .any(|reviewer| name.starts_with(reviewer))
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
    /// The number of the roster in force, if one reads.
    roster_number: Option<u64>,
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
        let work_dir = config.work_dir();
        let mut loaded = Delegations::default();
        let names = names_on_disk(work_dir)?;
        // The roster first: nothing counts but as it lists it.
        let roster = match read_roster(config) {
            Ok(Some(roster)) if is_reviewer(config, &roster.signer) => roster,
            Ok(Some(roster)) => {
                loaded.refused.push(format!(
                    "{ROSTER}: signed by {}…, which is not this suite's configured reviewer; \
                     no delegation counts",
                    &roster.signer[..16]
                ));
                Roster::default()
            }
            Ok(None) if names.is_empty() => return Ok(loaded),
            Ok(None) => {
                loaded.refused.push(format!(
                    "{ROSTER}: there is none ({}); no delegation counts without the \
                     reviewer's roster — `einmo delegate` and `einmo undelegate` sign one",
                    roster_path(work_dir).display()
                ));
                Roster::default()
            }
            Err(error) => {
                loaded
                    .refused
                    .push(format!("{ROSTER}: {error}; no delegation counts"));
                Roster::default()
            }
        };
        loaded.roster_number = (roster.number > 0).then_some(roster.number);
        for (listed, _, _) in &roster.live {
            if !names.contains(listed) {
                loaded.refused.push(format!(
                    "{listed}: on the roster, and its file is missing (`einmo undelegate \
                     --name {listed}` signs a roster without it)"
                ));
            }
        }
        for name in names {
            let read = validate_name(&name)
                .and_then(|()| read_one(config, &name))
                .map_err(|error| error.to_string())
                .and_then(|delegation| {
                    let refuse = |why: &str| Err(why.to_string());
                    let Some((_, delegation_digest, revocation_digest)) =
                        roster.live.iter().find(|(listed, _, _)| *listed == name)
                    else {
                        return refuse(
                            "is not on the reviewer's roster: it was taken off it, or never \
                             put on",
                        );
                    };
                    if *delegation_digest != file_digest(&delegation_path(work_dir, &name)) {
                        return refuse("is not the file the reviewer's roster lists");
                    }
                    let revocation = file_digest(&revocation_path(work_dir, &name));
                    if *revocation_digest != revocation {
                        return refuse(if revocation.is_empty() {
                            "was revoked, the roster says, and its revocation is missing"
                        } else {
                            "has a revocation the reviewer's roster does not list"
                        });
                    }
                    Ok(delegation)
                });
            match read {
                Ok(delegation) if is_reviewer(config, &delegation.principal_key) => {
                    loaded.valid.push(delegation);
                }
                Ok(delegation) => loaded.refused.push(format!(
                    "{name}: signed by {}…, which is not this suite's configured reviewer",
                    &delegation.principal_key[..16]
                )),
                Err(error) => loaded.refused.push(format!("{name}: {error}")),
            }
        }
        Ok(loaded)
    }

    /// The number of the reviewer's roster in force, if one reads.
    #[must_use]
    pub fn roster_number(&self) -> Option<u64> {
        self.roster_number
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
        // With its roster, which is for the other suite too.
        std::fs::copy(
            roster_path(low.work_dir()),
            roster_path(payments.work_dir()),
        )
        .unwrap();
        let loaded = Delegations::load(&payments).unwrap();
        assert!(loaded.valid().is_empty());
        assert!(!loaded.names_agent(&agent));
        assert_eq!(loaded.refused().len(), 2, "{:?}", loaded.refused());
        for refused in loaded.refused() {
            assert!(
                refused.contains("signed for the suite \"lowstakes\""),
                "{refused}"
            );
        }
    }

    /// (The maintainer's decision of 2026-12-30, after the independent
    /// review: a revocation was undone by deleting its file.) A delegation
    /// counts only as the reviewer's latest roster lists it, so a file
    /// taken away brings nothing back.
    #[test]
    fn a_file_taken_away_brings_nothing_back() {
        let principal = KeySource::from_passphrase("the maintainer's passphrase");
        let (_tmp, config) = suite_for(&principal);
        let work = config.work_dir().to_path_buf();
        let load = || Delegations::load(&config).unwrap();
        let refused_says = |what: &str| {
            let loaded = load();
            assert!(
                loaded
                    .refused()
                    .iter()
                    .any(|refused| refused.contains(what)),
                "{what:?} not in {:?}",
                loaded.refused()
            );
            loaded
        };

        delegate(&config, "ci", &terms(&agent_key()), &principal).unwrap();
        assert_eq!(load().roster_number(), Some(1));
        revoke(&config, "ci", &principal).unwrap();
        let loaded = load();
        assert_eq!(loaded.roster_number(), Some(2));
        assert!(loaded.refused().is_empty(), "{:?}", loaded.refused());
        assert!(loaded.valid()[0].revoked_at().is_some());

        // The revocation is deleted: the delegation does not come back.
        let revocation = revocation_path(&work, "ci");
        let kept = std::fs::read(&revocation).unwrap();
        std::fs::remove_file(&revocation).unwrap();
        let loaded = refused_says("was revoked, the roster says, and its revocation is missing");
        assert!(loaded.valid().is_empty());
        assert!(!loaded.names_agent(&agent_key()));
        std::fs::write(&revocation, &kept).unwrap();
        assert!(load().refused().is_empty());

        // A delegation is deleted by hand, taken off the roster, and then
        // put back: it is a file the roster does not list.
        let other = StageKeypair::derive("another agent's key").pubkey_hex();
        let path = delegate(&config, "night", &terms(&other), &principal).unwrap();
        assert_eq!(load().valid().len(), 2);
        let kept = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        refused_says("night: on the roster, and its file is missing");
        revoke(&config, "night", &principal).unwrap();
        let loaded = load();
        assert_eq!(loaded.roster_number(), Some(4));
        assert!(loaded.refused().is_empty(), "{:?}", loaded.refused());
        std::fs::write(&path, &kept).unwrap();
        let loaded = refused_says("night: is not on the reviewer's roster");
        assert!(!loaded.names_agent(&other));
        std::fs::remove_file(&path).unwrap();

        // An altered roster, somebody else's roster, and none at all: no
        // delegation counts.
        let roster = roster_path(&work);
        let genuine = std::fs::read_to_string(&roster).unwrap();
        std::fs::write(&roster, genuine.replace("number = 4", "number = 9")).unwrap();
        assert!(refused_says("roster: ").valid().is_empty());
        std::fs::remove_file(&roster).unwrap();
        assert!(refused_says("roster: there is none").valid().is_empty());
        write_roster(&config, &StageKeypair::derive("somebody else entirely")).unwrap();
        assert!(
            refused_says("which is not this suite's configured reviewer; no delegation counts")
                .valid()
                .is_empty()
        );
        // "roster" is not a delegation's name.
        assert!(delegate(&config, ROSTER, &terms(&other), &principal).is_err());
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
