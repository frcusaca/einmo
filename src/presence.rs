//! (`EIMP-02` prototype.) Evidence that someone was present when a
//! reviewer attested: a signature, by a device enrolled for that reviewer,
//! over a challenge derived from exactly the artifacts they attested.
//!
//! Three kinds of record, each an ordinary einmo envelope in the suite
//! directory, so nothing about a test artifact's own format changes:
//!
//! - **enrollment** — `einmo.reviewers/<name>.einmo`, signed by the
//!   reviewer's stamp key: "this device is mine", and whether the
//!   maintainer accepts it as hardware;
//! - **removal** — `einmo.reviewers/<name>.removed.einmo`, likewise signed:
//!   the device is no longer used, from a stated time;
//! - **presence** — `einmo.presence/<challenge>.einmo`: the artifacts one
//!   touch covered and the device's signature. Its envelope stamp is the
//!   computer key's and vouches for nothing; what makes the record true is
//!   the device's signature inside it, which covers every field.
//!
//! The device's signature is an OpenSSH signature ([`crate::sshsig`]), made
//! by `ssh-keygen -Y sign` — einmo adopts that format and invents none.
//!
//! # What it establishes, and what it does not
//!
//! At some moment, an action was performed on a device holding the
//! enrolled key, for a challenge derived from these exact bytes. It does
//! not establish that the person read or understood anything, that the
//! screen showed what was signed, or who touched the device. And einmo
//! cannot tell a security key from software imitating one: a device counts
//! as hardware because its enrollment — a committed, reviewable file —
//! says the maintainer accepted it as such.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256, Sha512};

use crate::config::{KeySource, TestConfig};
use crate::error::{EinmoError, Result};
use crate::format::{EinmoFile, Metadata, Section, Status};
use crate::signature::{StageKeypair, Stamps};
use crate::sshsig::{Assertion, AuthenticatorKey};
use crate::stage::Stage;

/// The directory, inside a suite, holding enrollments and removals.
pub const REVIEWERS_DIR: &str = "einmo.reviewers";
/// The directory, inside a suite, holding presence records.
pub const PRESENCE_DIR: &str = "einmo.presence";
/// The OpenSSH signature namespace a presence assertion is made in. A
/// signature the same key made for anything else — a login, a commit — is
/// in another namespace and is not a presence assertion.
pub const NAMESPACE: &str = "einmo-presence-v1";

const CHALLENGE_CONTEXT: &[u8] = b"einmo:presence:v1";
/// The signature suite of the stamps a challenge covers (`EIMP-91`'s
/// identifier for version 1's).
const STAMP_SUITE: &str = "ed25519-argon2id-v1";

/// How much evidence of presence an attestation carries. Ordered: a gate
/// that needs one level accepts any higher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PresenceLevel {
    /// A passphrase key and nothing else.
    None,
    /// A signature by a key enrolled as software: a file on a disk signed.
    /// Evidence of nobody's presence; it exists so the exchange can be
    /// exercised without a device.
    Software,
    /// A signature, with the user-presence flag, by a device the
    /// maintainer accepted as hardware: someone touched it.
    Hardware,
    /// The same with the user-verification flag: someone who could unlock
    /// it (PIN or biometric) touched it.
    HardwareVerified,
}

impl PresenceLevel {
    /// The word used in `einmo.toml`, reports and JSON.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            PresenceLevel::None => "none",
            PresenceLevel::Software => "software",
            PresenceLevel::Hardware => "hardware",
            PresenceLevel::HardwareVerified => "hardware-verified",
        }
    }

    /// Read [`word`](Self::word) back.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] naming the words einmo knows.
    pub fn parse(word: &str) -> Result<Self> {
        [
            PresenceLevel::None,
            PresenceLevel::Software,
            PresenceLevel::Hardware,
            PresenceLevel::HardwareVerified,
        ]
        .into_iter()
        .find(|level| level.word() == word)
        .ok_or_else(|| {
            EinmoError::Config(format!(
                "{word:?} is not a presence level: none, software, hardware, hardware-verified"
            ))
        })
    }
}

impl std::fmt::Display for PresenceLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.word())
    }
}

/// What the maintainer accepts an enrolled device as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    /// A key in software. Its signatures are [`PresenceLevel::Software`].
    Software,
    /// A hardware authenticator, on the maintainer's word.
    Hardware,
}

impl DeviceKind {
    fn word(self) -> &'static str {
        match self {
            DeviceKind::Software => "software",
            DeviceKind::Hardware => "hardware",
        }
    }

    /// Read `software` or `hardware`.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] for anything else.
    pub fn parse(word: &str) -> Result<Self> {
        match word {
            "software" => Ok(DeviceKind::Software),
            "hardware" => Ok(DeviceKind::Hardware),
            _ => Err(EinmoError::Config(format!(
                "{word:?} is not a kind of device: software, hardware"
            ))),
        }
    }
}

/// A reviewer's enrolled device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enrollment {
    name: String,
    label: String,
    stamp_key: String,
    device: AuthenticatorKey,
    kind: DeviceKind,
    removed_at: Option<String>,
    /// The presence records its removal lists: the ones made with it that
    /// still count.
    kept: Vec<String>,
}

impl Enrollment {
    /// The file name stem it was read from.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What the reviewer calls the device.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The reviewer's stamp key (hex) the device accompanies.
    #[must_use]
    pub fn stamp_key(&self) -> &str {
        &self.stamp_key
    }

    /// The device's public key.
    #[must_use]
    pub fn device(&self) -> &AuthenticatorKey {
        &self.device
    }

    /// What the device is accepted as.
    #[must_use]
    pub fn kind(&self) -> DeviceKind {
        self.kind
    }

    /// When it was removed, if it has been.
    #[must_use]
    pub fn removed_at(&self) -> Option<&str> {
        self.removed_at.as_deref()
    }

    /// The level a verified signature by this device carries.
    fn level(&self, assertion: Assertion) -> PresenceLevel {
        match self.kind {
            DeviceKind::Software => PresenceLevel::Software,
            DeviceKind::Hardware if !assertion.user_present() => PresenceLevel::None,
            DeviceKind::Hardware if assertion.user_verified() => PresenceLevel::HardwareVerified,
            DeviceKind::Hardware => PresenceLevel::Hardware,
        }
    }
}

fn config_error<T>(why: String) -> Result<T> {
    Err(EinmoError::Config(why))
}

/// A record's name is one plain path component.
fn validate_name(name: &str) -> Result<()> {
    let plain = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if plain && name != ROSTER {
        Ok(())
    } else {
        config_error(format!(
            "a name is letters, digits, `-` and `_` (at most 64), and not `{ROSTER}`: {name:?}"
        ))
    }
}

fn text(value: &str) -> String {
    toml::Value::String(value.to_string()).to_string()
}

/// One signed record: a single body section under a single stage stamp.
fn signed_record(
    config: &TestConfig,
    test: String,
    section: &str,
    body: String,
    stamp_key: &str,
    signer: &StageKeypair,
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
    file.append_stage_stamp_with(stamp_key, signer);
    file.serialize()
}

/// What a signed record holds.
struct Record {
    body: toml::Table,
    signer: String,
}

/// Read a signed record: verified bytes, the expected name, exactly one
/// body section, and exactly one stamp, named `stamp_key`.
fn read_record(
    path: &Path,
    suite: &str,
    test: &str,
    section: &str,
    stamp_key: &str,
) -> Result<Record> {
    let bytes = std::fs::read(path).map_err(|e| EinmoError::io(path, e))?;
    let refuse = |why: String| EinmoError::Verification(format!("{}: {why}", path.display()));
    let file = crate::verify_bytes(&bytes).map_err(|e| refuse(e.to_string()))?;
    if file.metadata().test != test {
        return Err(refuse(format!(
            "signed as {:?}, not as {test:?}",
            file.metadata().test
        )));
    }
    // A record is for ONE suite: a copy placed in another suite the same
    // reviewer owns says nothing there.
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
    if stamp.key() != stamp_key {
        return Err(refuse(format!("is not signed by a `{stamp_key}` stamp")));
    }
    let body: toml::Table = only
        .body()
        .parse()
        .map_err(|e| refuse(format!("its {section} section is not readable: {e}")))?;
    Ok(Record {
        body,
        signer: stamp.pubkey_hex().to_string(),
    })
}

fn field<'a>(table: &'a toml::Table, key: &str) -> Result<&'a str> {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .ok_or_else(|| EinmoError::Verification(format!("`{key}` is missing or not text")))
}

fn enrollment_path(work_dir: &Path, name: &str) -> PathBuf {
    work_dir.join(REVIEWERS_DIR).join(format!("{name}.einmo"))
}

fn removal_path(work_dir: &Path, name: &str) -> PathBuf {
    work_dir
        .join(REVIEWERS_DIR)
        .join(format!("{name}.removed.einmo"))
}

/// Enroll a device for the reviewer whose passphrase is `reviewer`:
/// writes `einmo.reviewers/<name>.einmo`, signed with the reviewer's stamp
/// key. `device_line` is the device's OpenSSH public key line.
///
/// # Errors
///
/// Returns an error if the key is not one einmo reads, an ordinary
/// (non-security) key is offered as hardware, the reviewer's key is one
/// anyone can derive, or the name is taken.
pub fn enroll(
    config: &TestConfig,
    name: &str,
    label: &str,
    device_line: &str,
    kind: DeviceKind,
    reviewer: &KeySource,
) -> Result<PathBuf> {
    validate_name(name)?;
    if label.trim().is_empty() || label.len() > 200 || label.chars().any(char::is_control) {
        return config_error("the label must be one line of at most 200 characters".to_string());
    }
    let device = AuthenticatorKey::from_openssh_line(device_line)
        .map_err(|e| EinmoError::Config(e.to_string()))?;
    if kind == DeviceKind::Hardware && !device.is_security_key() {
        return config_error(
            "this is an ordinary SSH key, which lives in a file: it can be enrolled as \
             software only. A hardware device's key is an sk-ssh-ed25519@openssh.com key \
             (`ssh-keygen -t ed25519-sk`)"
                .to_string(),
        );
    }
    let signer = StageKeypair::derive(reviewer.passphrase());
    if crate::signature::is_computer_key(&signer.pubkey_hex()) {
        return config_error(
            "a device is enrolled by the reviewer it belongs to: the empty passphrase gives \
             the computer key, which is nobody's"
                .to_string(),
        );
    }
    let path = enrollment_path(config.work_dir(), name);
    if path.exists() {
        return config_error(format!(
            "{} exists: remove that device and enroll under another name",
            path.display()
        ));
    }
    let body = format!(
        "label = {}\nstamp_key = {}\ndevice_key = {}\nkind = {}\n",
        text(label),
        text(&signer.pubkey_hex()),
        text(&device.to_openssh_line()),
        text(kind.word()),
    );
    let bytes = signed_record(
        config,
        format!("{REVIEWERS_DIR}/{name}"),
        "ENROLLMENT",
        body,
        "stage:enrollment",
        &signer,
    )?;
    crate::stage::ensure_parent_dir(&path)?;
    std::fs::write(&path, bytes).map_err(|e| EinmoError::io(&path, e))?;
    write_roster(config, &signer)?;
    Ok(path)
}

/// The roster's file name stem: `einmo.reviewers/roster.einmo`.
const ROSTER: &str = "roster";

/// The reviewer's signed, numbered list of every enrolled device of the
/// suite and, for each, the removal that ended it if one did — each named
/// by the SHA-256 of its file.
///
/// An enrollment counts only as the latest roster lists it. So a file
/// taken away brings nothing back: deleting a removal leaves the roster
/// saying "removed, by a file that is missing", and restoring a deleted
/// enrollment restores a file the roster does not list. `enroll` and
/// `unenroll` sign a new roster, one number higher, each time.
///
/// What it does not do: an older roster put back together with the files
/// it listed is a consistent older state. The number is there so that a
/// record kept elsewhere can say which roster is current; einmo keeps no
/// such record.
#[derive(Debug, Clone, Default)]
struct Roster {
    number: u64,
    signer: String,
    /// `(name, enrollment digest, removal digest or "")`.
    live: Vec<(String, String, String)>,
}

fn roster_path(work_dir: &Path) -> PathBuf {
    work_dir.join(REVIEWERS_DIR).join(format!("{ROSTER}.einmo"))
}

/// The SHA-256 of a file's bytes, hex; empty if there is no such file.
fn file_digest(path: &Path) -> String {
    std::fs::read(path)
        .map(|bytes| hex::encode(Sha256::digest(bytes)))
        .unwrap_or_default()
}

/// Every enrollment name the directory holds a file for, sorted.
fn enrollment_names(work_dir: &Path) -> Result<Vec<String>> {
    Ok(record_names(&work_dir.join(REVIEWERS_DIR), ".removed")?
        .into_iter()
        .filter(|name| name != ROSTER)
        .collect())
}

fn read_roster(config: &TestConfig) -> Result<Option<Roster>> {
    let path = roster_path(config.work_dir());
    if !path.exists() {
        return Ok(None);
    }
    let record = read_record(
        &path,
        config.suite_name(),
        &format!("{REVIEWERS_DIR}/{ROSTER}"),
        "ROSTER",
        "stage:roster",
    )?;
    let refuse = |why: &str| EinmoError::Verification(format!("{}: {why}", path.display()));
    let number = record
        .body
        .get("number")
        .and_then(toml::Value::as_integer)
        .and_then(|n| u64::try_from(n).ok())
        .filter(|n| *n >= 1)
        .ok_or_else(|| refuse("has no number"))?;
    let live = record
        .body
        .get("live")
        .and_then(toml::Value::as_array)
        .ok_or_else(|| refuse("has no list"))?
        .iter()
        .map(|entry| {
            let fields: Option<Vec<&str>> = entry
                .as_array()
                .and_then(|fields| fields.iter().map(toml::Value::as_str).collect());
            match fields.as_deref() {
                Some([name, enrollment, removal]) => Ok((
                    (*name).to_string(),
                    (*enrollment).to_string(),
                    (*removal).to_string(),
                )),
                _ => Err(refuse("has an entry that is not name, hash, hash")),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(Roster {
        number,
        signer: record.signer,
        live,
    }))
}

/// Sign a new roster, one number above the last, listing every enrollment
/// file `signer` signed as it now stands, with its removal if any.
fn write_roster(config: &TestConfig, signer: &StageKeypair) -> Result<u64> {
    let work_dir = config.work_dir();
    let number = match read_roster(config) {
        Ok(Some(roster)) => roster.number + 1,
        Ok(None) => 1,
        Err(error) => {
            return config_error(format!(
                "{error}. The roster cannot be read, so its number cannot be continued: \
                 restore it, or delete it to begin again at 1"
            ));
        }
    };
    let mut entries = String::new();
    for name in enrollment_names(work_dir)? {
        let Ok(enrollment) = validate_name(&name).and_then(|()| read_enrollment(config, &name))
        else {
            continue; // not an enrollment that reads: nothing to list
        };
        if enrollment.stamp_key != signer.pubkey_hex() {
            continue; // another key's: not this reviewer's to list
        }
        entries.push_str(&format!(
            "  [{}, {}, {}],\n",
            text(&name),
            text(&file_digest(&enrollment_path(work_dir, &name))),
            text(&file_digest(&removal_path(work_dir, &name))),
        ));
    }
    let bytes = signed_record(
        config,
        format!("{REVIEWERS_DIR}/{ROSTER}"),
        "ROSTER",
        format!("number = {number}\nlive = [\n{entries}]\n"),
        "stage:roster",
        signer,
    )?;
    let path = roster_path(work_dir);
    crate::stage::ensure_parent_dir(&path)?;
    std::fs::write(&path, bytes).map_err(|e| EinmoError::io(&path, e))?;
    Ok(number)
}

/// Remove the device enrolled as `name`, from now. Presence it gave before
/// now stays; it can give no more.
///
/// # Errors
///
/// Returns an error if there is no such enrollment, `reviewer` is not the
/// key that made it, or it is already removed.
pub fn remove(config: &TestConfig, name: &str, reviewer: &KeySource) -> Result<PathBuf> {
    validate_name(name)?;
    let signer = StageKeypair::derive(reviewer.passphrase());
    // An enrollment whose file was deleted by hand is still on the roster,
    // which then names a missing file: signing a new roster takes it off.
    if !enrollment_path(config.work_dir(), name).exists()
        && read_roster(config)?.is_some_and(|roster| {
            roster.signer == signer.pubkey_hex()
                && roster.live.iter().any(|(listed, _, _)| listed == name)
        })
    {
        write_roster(config, &signer)?;
        return Ok(roster_path(config.work_dir()));
    }
    let enrollment = read_enrollment(config, name)?;
    if enrollment.stamp_key != signer.pubkey_hex() {
        return config_error(format!(
            "the device {name:?} was enrolled by another key: only that reviewer removes it"
        ));
    }
    let path = removal_path(config.work_dir(), name);
    if path.exists() {
        return config_error(format!("{name:?} is already removed"));
    }
    // The removal lists the records made with the device so far: those
    // stay, and no other record of this device counts, whatever date it
    // carries. (A record's date is its writer's word; this list is the
    // reviewer's.)
    let kept: Vec<String> = Presence::load(config)?
        .touches
        .iter()
        .filter(|touch| touch.enrollment == name)
        .map(|touch| text(&touch.name))
        .collect();
    let body = format!(
        "device_key = {}\nremoved_at = {}\nkept = [{}]\n",
        text(&enrollment.device.to_openssh_line()),
        text(&crate::signature::now_iso8601()),
        kept.join(", "),
    );
    let bytes = signed_record(
        config,
        format!("{REVIEWERS_DIR}/{name}.removed"),
        "REMOVAL",
        body,
        "stage:removal",
        &signer,
    )?;
    std::fs::write(&path, bytes).map_err(|e| EinmoError::io(&path, e))?;
    write_roster(config, &signer)?;
    Ok(path)
}

fn read_enrollment(config: &TestConfig, name: &str) -> Result<Enrollment> {
    let path = enrollment_path(config.work_dir(), name);
    let record = read_record(
        &path,
        config.suite_name(),
        &format!("{REVIEWERS_DIR}/{name}"),
        "ENROLLMENT",
        "stage:enrollment",
    )?;
    let refuse = |why: String| EinmoError::Verification(format!("{}: {why}", path.display()));
    let stamp_key = field(&record.body, "stamp_key").map_err(|e| refuse(e.to_string()))?;
    // "This device is mine" is said by the key it is said about.
    if stamp_key != record.signer {
        return Err(refuse(
            "names one reviewer key and is signed by another".to_string(),
        ));
    }
    let device = field(&record.body, "device_key")
        .and_then(AuthenticatorKey::from_openssh_line)
        .map_err(|e| refuse(e.to_string()))?;
    let kind = field(&record.body, "kind")
        .and_then(DeviceKind::parse)
        .map_err(|e| refuse(e.to_string()))?;
    if kind == DeviceKind::Hardware && !device.is_security_key() {
        return Err(refuse("calls an ordinary SSH key hardware".to_string()));
    }
    let label = field(&record.body, "label").map_err(|e| refuse(e.to_string()))?;
    let mut kept = Vec::new();
    let removal = removal_path(config.work_dir(), name);
    let removed_at = if removal.exists() {
        let removed = read_record(
            &removal,
            config.suite_name(),
            &format!("{REVIEWERS_DIR}/{name}.removed"),
            "REMOVAL",
            "stage:removal",
        )?;
        let same_device =
            field(&removed.body, "device_key").is_ok_and(|line| line == device.to_openssh_line());
        let listed: Option<Vec<String>> = removed
            .body
            .get("kept")
            .and_then(toml::Value::as_array)
            .and_then(|names| {
                names
                    .iter()
                    .map(|name| name.as_str().map(str::to_string))
                    .collect()
            });
        match (field(&removed.body, "removed_at"), listed) {
            (Ok(at), Some(listed)) if same_device && removed.signer == record.signer => {
                kept = listed;
                Some(at.to_string())
            }
            _ => {
                return Err(EinmoError::Verification(format!(
                    "{}: is not this device's reviewer removing this device",
                    removal.display()
                )));
            }
        }
    } else {
        None
    };
    Ok(Enrollment {
        name: name.to_string(),
        label: label.to_string(),
        stamp_key: stamp_key.to_string(),
        device,
        kind,
        removed_at,
        kept,
    })
}

/// The enrollments of one suite that count.
#[derive(Debug, Clone, Default)]
pub struct Enrollments {
    /// The number of the roster in force, if one reads.
    roster_number: Option<u64>,
    valid: Vec<Enrollment>,
    refused: Vec<String>,
}

impl Enrollments {
    /// Read `einmo.reviewers/` of the suite. An enrollment counts when it
    /// verifies and was made by the suite's configured reviewer
    /// (`[signing] reviewer_key_prefix`).
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if the directory cannot be listed.
    pub fn load(config: &TestConfig) -> Result<Self> {
        let work_dir = config.work_dir();
        let mut loaded = Enrollments::default();
        let names = enrollment_names(work_dir)?;
        // By the signer's name, never by a key's leading bytes: a
        // post-quantum key can be made to begin with any bytes.
        let is_reviewer = |key: &str| {
            let name = crate::signature::signer_identity(key);
            config
                .reviewer_key_names()
                .iter()
                .any(|prefix| !prefix.is_empty() && name.starts_with(prefix))
        };
        // The roster first: nothing counts but as it lists it.
        let roster = match read_roster(config) {
            Ok(Some(roster)) if is_reviewer(&roster.signer) => roster,
            Ok(Some(roster)) => {
                loaded.refused.push(format!(
                    "{ROSTER}: signed by {}…, which is not this suite's configured reviewer; \
                     no enrollment counts",
                    &roster.signer[..16]
                ));
                Roster::default()
            }
            Ok(None) if names.is_empty() => return Ok(loaded),
            Ok(None) => {
                loaded.refused.push(format!(
                    "{ROSTER}: there is none ({}); no enrollment counts without the \
                     reviewer's roster — `einmo enroll` and `einmo unenroll` sign one",
                    roster_path(work_dir).display()
                ));
                Roster::default()
            }
            Err(error) => {
                loaded
                    .refused
                    .push(format!("{ROSTER}: {error}; no enrollment counts"));
                Roster::default()
            }
        };
        loaded.roster_number = (roster.number > 0).then_some(roster.number);
        for (listed, _, _) in &roster.live {
            if !names.contains(listed) {
                loaded.refused.push(format!(
                    "{listed}: on the roster, and its file is missing (`einmo unenroll --name \
                     {listed}` signs a roster without it)"
                ));
            }
        }
        for name in names {
            let read = validate_name(&name)
                .and_then(|()| read_enrollment(config, &name))
                .map_err(|error| error.to_string())
                .and_then(|enrollment| {
                    let refuse = |why: &str| Err(why.to_string());
                    let Some((_, enrollment_digest, removal_digest)) =
                        roster.live.iter().find(|(listed, _, _)| *listed == name)
                    else {
                        return refuse(
                            "is not on the reviewer's roster: it was taken off it, or never \
                             put on",
                        );
                    };
                    if *enrollment_digest != file_digest(&enrollment_path(work_dir, &name)) {
                        return refuse("is not the file the reviewer's roster lists");
                    }
                    let removal = file_digest(&removal_path(work_dir, &name));
                    if *removal_digest != removal {
                        return refuse(if removal.is_empty() {
                            "was removed, the roster says, and its removal is missing"
                        } else {
                            "has a removal the reviewer's roster does not list"
                        });
                    }
                    Ok(enrollment)
                });
            match read {
                Ok(enrollment) if is_reviewer(&enrollment.stamp_key) => {
                    loaded.valid.push(enrollment);
                }
                Ok(enrollment) => loaded.refused.push(format!(
                    "{name}: enrolled by {}…, which is not this suite's configured reviewer",
                    &enrollment.stamp_key[..16]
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

    /// The enrollments that count.
    #[must_use]
    pub fn valid(&self) -> &[Enrollment] {
        &self.valid
    }

    /// Files in `einmo.reviewers/` that do not count, each with why.
    #[must_use]
    pub fn refused(&self) -> &[String] {
        &self.refused
    }

    fn named(&self, name: &str) -> Result<&Enrollment> {
        self.valid
            .iter()
            .find(|enrollment| enrollment.name == name)
            .ok_or_else(|| {
                EinmoError::Config(format!(
                    "no enrolled device named {name:?} counts in this suite (`einmo presence \
                     <suite>` lists them)"
                ))
            })
    }
}

/// The stems of the `.einmo` files in `dir`, sorted, leaving out those
/// ending in `skip`.
fn record_names(dir: &Path, skip: &str) -> Result<Vec<String>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| EinmoError::io(dir, e))?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|file| file.strip_suffix(".einmo").map(str::to_string))
        .filter(|stem| skip.is_empty() || !stem.ends_with(skip))
        .collect();
    names.sort();
    Ok(names)
}

/// The artifacts one touch covers: for each, its path under `verified/`
/// and the SHA-256 of its bytes up to and including the reviewer's own
/// `stage:verified` stamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    suite: String,
    stamp_key: String,
    artifacts: Vec<(String, [u8; 32])>,
}

fn put_field(out: &mut Sha512, value: &[u8]) {
    out.update((value.len() as u64).to_be_bytes());
    out.update(value);
}

impl Batch {
    /// How many artifacts the touch covers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.artifacts.len()
    }

    /// Whether there is nothing to cover.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.artifacts.is_empty()
    }

    /// The artifacts' paths, in order.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.artifacts.iter().map(|(path, _)| path.as_str())
    }

    /// The challenge (`EIMP-02` §S.4):
    ///
    /// ```text
    /// batch     = SHA-512( field(suite name) ‖ field(reviewer key) ‖ for each artifact, in order:
    ///                      field(path) ‖ field(SHA-256 of its bytes) )
    /// challenge = SHA-512( "einmo:presence:v1" 0x00 ‖ field(stamp suite) ‖
    ///                      field("verified") ‖ field(batch) )
    /// ```
    ///
    /// with `field(x)` the length of `x` as eight big-endian bytes, then
    /// `x`.
    #[must_use]
    pub fn challenge(&self) -> [u8; 64] {
        let mut batch = Sha512::new();
        put_field(&mut batch, self.suite.as_bytes());
        put_field(&mut batch, self.stamp_key.as_bytes());
        for (path, digest) in &self.artifacts {
            put_field(&mut batch, path.as_bytes());
            put_field(&mut batch, digest);
        }
        let mut challenge = Sha512::new();
        challenge.update(CHALLENGE_CONTEXT);
        challenge.update([0]);
        put_field(&mut challenge, STAMP_SUITE.as_bytes());
        put_field(&mut challenge, Stage::Verified.dir_name().as_bytes());
        put_field(&mut challenge, &batch.finalize());
        challenge.finalize().into()
    }

    /// The text the device signs: a few lines a person can read, ending in
    /// the challenge, which commits to all of it.
    #[must_use]
    pub fn message(&self) -> String {
        // Every artifact is named: what the device signs says what the
        // touch is for, not only how many.
        let paths: String = self
            .artifacts
            .iter()
            .map(|(path, _)| format!("  {path:?}\n"))
            .collect();
        format!(
            "einmo presence v1\nstage: verified\nsuite: {:?}\nreviewer key: {}\nartifacts: {}\n{paths}challenge: {}\n",
            self.suite,
            self.stamp_key,
            self.artifacts.len(),
            hex::encode(self.challenge())
        )
    }

    fn record_name(&self) -> String {
        hex::encode(&self.challenge()[..16])
    }
}

/// The SHA-256 of `file`'s bytes as of each `stage:verified` stamp by
/// `stamp_key` in it.
fn attested_digests(file: &EinmoFile, stamp_key: &str) -> Vec<[u8; 32]> {
    let prefix = file.signed_prefix();
    file.stamps()
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, stamp)| {
            stamp.key() == Stage::Verified.stamp_key() && stamp.pubkey_hex() == stamp_key
        })
        .map(|(index, _)| Sha256::digest(file.stamps().bytes_through(&prefix, index + 1)).into())
        .collect()
}

/// Every verified artifact that reads, with its path under `verified/`.
fn verified_artifacts(config: &TestConfig) -> Result<Vec<(String, EinmoFile)>> {
    let dir = config.stage_dir(Stage::Verified);
    let (present, _) = crate::stage::walk_input_tree_reporting(&dir, config.walk_depth_limit())?;
    let mut artifacts: Vec<(String, EinmoFile)> = present
        .into_iter()
        // What sits in the flagged sink was pulled out of the stage.
        .filter(|rel| !rel.starts_with("flagged"))
        .filter_map(|rel| {
            let file = EinmoFile::from_file(&dir.join(&rel)).ok()?;
            Some((rel.to_string_lossy().into_owned(), file))
        })
        .collect();
    artifacts.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(artifacts)
}

/// One presence record, read and checked.
#[derive(Debug, Clone)]
struct Touch {
    /// The record's file name stem.
    name: String,
    /// The enrollment whose device made it.
    enrollment: String,
    stamp_key: String,
    level: PresenceLevel,
    artifacts: Vec<(String, [u8; 32])>,
}

/// The presence evidence of one suite.
#[derive(Debug, Clone, Default)]
pub struct Presence {
    suite: String,
    enrollments: Enrollments,
    touches: Vec<Touch>,
    /// Records that are present and wrong, each with its path and why.
    invalid: Vec<(PathBuf, String)>,
}

impl Presence {
    /// Read the suite's enrollments and presence records, verifying every
    /// record's device signature against its enrollment.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if a directory cannot be listed.
    pub fn load(config: &TestConfig) -> Result<Self> {
        let enrollments = Enrollments::load(config)?;
        let dir = config.work_dir().join(PRESENCE_DIR);
        let mut presence = Presence {
            suite: config.suite_name().to_string(),
            enrollments,
            ..Presence::default()
        };
        for name in record_names(&dir, "")? {
            let path = dir.join(format!("{name}.einmo"));
            match presence.read_touch(&path, &name) {
                Ok(touch) => presence.touches.push(touch),
                Err(error) => presence.invalid.push((
                    PathBuf::from(PRESENCE_DIR).join(format!("{name}.einmo")),
                    error.to_string(),
                )),
            }
        }
        Ok(presence)
    }

    fn read_touch(&self, path: &Path, name: &str) -> Result<Touch> {
        let record = read_record(
            path,
            &self.suite,
            &format!("{PRESENCE_DIR}/{name}"),
            "PRESENCE",
            "stage:presence",
        )?;
        let refuse = |why: String| EinmoError::Verification(why);
        let device = AuthenticatorKey::from_openssh_line(field(&record.body, "device_key")?)?;
        let stamp_key = field(&record.body, "stamp_key")?;
        // One device key may be enrolled under two names (removed, then
        // enrolled again): the record says which it was made under.
        let named = field(&record.body, "reviewer").ok();
        let of_this_device = || {
            self.enrollments.valid.iter().filter(|enrollment| {
                enrollment.device == device && enrollment.stamp_key == stamp_key
            })
        };
        let Some(enrollment) = of_this_device()
            .find(|enrollment| Some(enrollment.name.as_str()) == named)
            .or_else(|| of_this_device().next())
        else {
            return Err(refuse(
                "signed by a device that is not enrolled for this reviewer".to_string(),
            ));
        };
        // After a removal, the records its reviewer listed in it count
        // and no other does. The record's own date is not consulted: it
        // is its writer's word.
        if enrollment.removed_at.is_some() && !enrollment.kept.iter().any(|kept| kept == name) {
            return Err(refuse(format!(
                "made with the device {:?} and not among the records its removal keeps: it \
                 was made after the device was removed",
                enrollment.name
            )));
        }
        let artifacts = record
            .body
            .get("artifacts")
            .and_then(toml::Value::as_array)
            .ok_or_else(|| refuse("`artifacts` is missing or not a list".to_string()))?
            .iter()
            .map(|entry| {
                let pair = entry.as_array().map(Vec::as_slice);
                let Some([path, digest]) = pair else {
                    return Err(refuse("an `artifacts` entry is not a pair".to_string()));
                };
                let digest = digest
                    .as_str()
                    .and_then(|hex| hex::decode(hex).ok())
                    .and_then(|raw| <[u8; 32]>::try_from(raw).ok());
                match (path.as_str(), digest) {
                    (Some(path), Some(digest)) => Ok((path.to_string(), digest)),
                    _ => Err(refuse(
                        "an `artifacts` entry is not a path and a hash".to_string(),
                    )),
                }
            })
            .collect::<Result<Vec<_>>>()?;
        let batch = Batch {
            suite: self.suite.clone(),
            stamp_key: stamp_key.to_string(),
            artifacts,
        };
        if batch.record_name() != name {
            return Err(refuse("filed under another batch's name".to_string()));
        }
        let assertion = crate::sshsig::verify(
            field(&record.body, "assertion")?,
            &enrollment.device,
            NAMESPACE,
            batch.message().as_bytes(),
        )?;
        Ok(Touch {
            name: name.to_string(),
            enrollment: enrollment.name.clone(),
            stamp_key: batch.stamp_key,
            level: enrollment.level(assertion),
            artifacts: batch.artifacts,
        })
    }

    /// Whether the suite holds no presence record at all, good or bad.
    #[must_use]
    pub fn has_no_records(&self) -> bool {
        self.touches.is_empty() && self.invalid.is_empty()
    }

    /// The suite's enrollments.
    #[must_use]
    pub fn enrollments(&self) -> &Enrollments {
        &self.enrollments
    }

    /// Presence records that are present and wrong: path and why. Each is
    /// an error in its own right, never a lower level.
    #[must_use]
    pub fn invalid(&self) -> &[(PathBuf, String)] {
        &self.invalid
    }

    /// The highest level any record gives the artifact at `path` (under
    /// `verified/`), through a `stage:verified` stamp of a reviewer with an
    /// enrolled device.
    #[must_use]
    pub fn level_of(&self, path: &str, file: &EinmoFile) -> PresenceLevel {
        let mut digests: BTreeMap<&str, Vec<[u8; 32]>> = BTreeMap::new();
        self.touches
            .iter()
            .filter(|touch| {
                let attested = digests
                    .entry(touch.stamp_key.as_str())
                    .or_insert_with(|| attested_digests(file, &touch.stamp_key));
                touch
                    .artifacts
                    .iter()
                    .any(|(covered, digest)| covered == path && attested.contains(digest))
            })
            .map(|touch| touch.level)
            .max()
            .unwrap_or(PresenceLevel::None)
    }

    /// Records naming the artifact at `path` whose hash matches none of
    /// what the reviewer attested there: the touch covered other bytes.
    #[must_use]
    pub fn covers_other_bytes(&self, path: &str, file: &EinmoFile) -> bool {
        self.touches.iter().any(|touch| {
            let attested = attested_digests(file, &touch.stamp_key);
            touch
                .artifacts
                .iter()
                .any(|(covered, digest)| covered == path && !attested.contains(digest))
        })
    }

    /// What the device enrolled as `name` has yet to cover: every verified
    /// artifact its reviewer attested that no record of this device's
    /// level or higher covers.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] if no such enrollment counts, or
    /// the device was removed.
    pub fn pending(&self, config: &TestConfig, name: &str) -> Result<Batch> {
        let enrollment = self.enrollments.named(name)?;
        if enrollment.removed_at.is_some() {
            return config_error(format!(
                "the device {name:?} was removed: it gives no new presence"
            ));
        }
        let mut artifacts = Vec::new();
        for (path, file) in verified_artifacts(config)? {
            let Some(digest) = attested_digests(&file, &enrollment.stamp_key).pop() else {
                continue; // this reviewer did not attest it
            };
            // Covered already, as well as this device could cover it — or
            // as well as the suite asks, where the device can give more.
            let target = match enrollment.kind {
                DeviceKind::Software => PresenceLevel::Software,
                DeviceKind::Hardware => config
                    .required_presence()
                    .clamp(PresenceLevel::Hardware, PresenceLevel::HardwareVerified),
            };
            let covered = self.touches.iter().any(|touch| {
                touch.stamp_key == enrollment.stamp_key
                    && touch.level >= target
                    && touch.artifacts.contains(&(path.clone(), digest))
            });
            if !covered {
                artifacts.push((path, digest));
            }
        }
        Ok(Batch {
            suite: self.suite.clone(),
            stamp_key: enrollment.stamp_key.clone(),
            artifacts,
        })
    }
}

/// Record the device's signature over what `name` has yet to cover.
/// `armored` is the text of the `.sig` file `ssh-keygen -Y sign` wrote for
/// the batch's [`message`](Batch::message).
///
/// The batch is worked out again here, from the artifacts as they now
/// are: a signature made for an earlier state of the suite does not verify
/// and nothing is written.
///
/// # Errors
///
/// Returns an error if there is nothing to cover, the signature does not
/// verify as the enrolled device's over this batch, or a hardware device
/// signed without a touch.
pub fn record(config: &TestConfig, name: &str, armored: &str) -> Result<(PathBuf, PresenceLevel)> {
    let presence = Presence::load(config)?;
    let enrollment = presence.enrollments.named(name)?;
    let batch = presence.pending(config, name)?;
    if batch.is_empty() {
        return config_error(format!(
            "nothing to record: every artifact {name:?}'s reviewer attested is covered"
        ));
    }
    let assertion = crate::sshsig::verify(
        armored,
        &enrollment.device,
        NAMESPACE,
        batch.message().as_bytes(),
    )
    .map_err(|e| {
        EinmoError::Verification(format!(
            "{e}. The signature must be this device's, over the current challenge: write the \
             challenge again and sign that"
        ))
    })?;
    let level = enrollment.level(assertion);
    if level == PresenceLevel::None {
        return Err(EinmoError::Verification(
            "the device signed without a touch (no user-presence flag): that is evidence of \
             nobody's presence, and is not recorded"
                .to_string(),
        ));
    }
    let entries: Vec<String> = batch
        .artifacts
        .iter()
        .map(|(path, digest)| format!("  [{}, {}],\n", text(path), text(&hex::encode(digest))))
        .collect();
    let body = format!(
        "reviewer = {}\nstamp_key = {}\ndevice_key = {}\nstage = \"verified\"\nartifacts = [\n{}]\nassertion = {}\n",
        text(name),
        text(&batch.stamp_key),
        text(&enrollment.device.to_openssh_line()),
        entries.concat(),
        text(armored),
    );
    let record_name = batch.record_name();
    // The computer key: this stamp makes the record an envelope and
    // vouches for nothing. The device's signature inside is the evidence.
    let bytes = signed_record(
        config,
        format!("{PRESENCE_DIR}/{record_name}"),
        "PRESENCE",
        body,
        "stage:presence",
        &StageKeypair::derive(""),
    )?;
    let path = config
        .work_dir()
        .join(PRESENCE_DIR)
        .join(format!("{record_name}.einmo"));
    crate::stage::ensure_parent_dir(&path)?;
    std::fs::write(&path, bytes).map_err(|e| EinmoError::io(&path, e))?;
    Ok((path, level))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_ordered_and_read_back_from_their_words() {
        let levels = [
            PresenceLevel::None,
            PresenceLevel::Software,
            PresenceLevel::Hardware,
            PresenceLevel::HardwareVerified,
        ];
        assert!(levels.windows(2).all(|pair| pair[0] < pair[1]));
        for level in levels {
            assert_eq!(PresenceLevel::parse(level.word()).unwrap(), level);
        }
        for word in ["", "Hardware", "hardware ", "touch"] {
            assert!(PresenceLevel::parse(word).is_err(), "{word:?}");
        }
        assert!(DeviceKind::parse("hardware").is_ok());
        assert!(DeviceKind::parse("firmware").is_err());
    }

    /// The challenge is for these artifacts, in this order, with these
    /// bytes, attested by this reviewer: change any and it is another
    /// challenge. And no two different batches share an encoding.
    #[test]
    fn a_challenge_is_for_one_batch_and_no_other() {
        let batch = |key: &str, artifacts: &[(&str, u8)]| Batch {
            suite: "s".to_string(),
            stamp_key: key.to_string(),
            artifacts: artifacts
                .iter()
                .map(|(path, byte)| (path.to_string(), [*byte; 32]))
                .collect(),
        };
        let base = batch("k1", &[("a", 1), ("b", 2)]);
        assert_eq!(
            base.challenge(),
            batch("k1", &[("a", 1), ("b", 2)]).challenge()
        );
        for other in [
            batch("k2", &[("a", 1), ("b", 2)]),
            batch("k1", &[("b", 2), ("a", 1)]),
            batch("k1", &[("a", 1), ("b", 3)]),
            batch("k1", &[("a", 1)]),
            batch("k1", &[("a", 1), ("c", 2)]),
            // The same characters, divided differently between the fields.
            batch("k1a", &[("", 1), ("b", 2)]),
        ] {
            assert_ne!(base.challenge(), other.challenge(), "{other:?}");
            assert_ne!(base.message(), other.message());
        }
        // Found by review: the same batch in another suite.
        let elsewhere = Batch {
            suite: "t".to_string(),
            ..base.clone()
        };
        assert_ne!(base.challenge(), elsewhere.challenge());
        let message = base.message();
        assert!(message.ends_with(&format!("challenge: {}\n", hex::encode(base.challenge()))));
        assert!(
            message.contains(
                "suite: \"s\"\nreviewer key: k1\nartifacts: 2\n  \"a\"\n  \"b\"\nchallenge: "
            ),
            "{message}"
        );
    }
}
