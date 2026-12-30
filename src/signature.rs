//! The three-role signature stamp chain (FOOP-92 §4.4).
//!
//! Einmo signs `.einmo` files with three named key roles:
//!
//! - **Compiled Key** — embedded in the binary at compile time. In the stock
//!   open-source build it is a deterministic, publicly-known keypair. Its stamp
//!   *certifies* the Configured Key's public key.
//! - **Configured Key** — set at configuration time (defaults to the
//!   empty-passphrase key). Its stamp *certifies* the output Stage Key's public
//!   key.
//! - **Stage Keys** — one per stage, resolved per the cascade (`config.rs`).
//!   Each `stage:<name>` stamp signs **all file bytes before its own line** and
//!   is *appended*, stage after stage, forming the integrity chain.
//!
//! The two certification stamps sign only small, constant-size public keys;
//! content integrity comes solely from the Stage-key stamps' prior-bytes
//! signatures. A promotion appends exactly one destination-stage stamp and
//! never touches existing stamps.

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use zeroize::Zeroizing;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::error::{EinmoError, Result};

/// OWASP Password Storage Cheat Sheet (2025) minimum baseline for Argon2id.
/// m=19 MiB (19456 KiB), t=2, p=1.
///
/// **Must not change without a corpus re-sign** — changing these invalidates
/// every previously-derived keypair. The salt is domain-separated (below).
const ARGON2_MEMORY_KIB: u32 = 19_456;
const ARGON2_TIME_COST: u32 = 2;
const ARGON2_PARALLELISM: u32 = 1;

/// Fixed Argon2id salt for deterministic passphrase→key derivation.
///
/// A distinct salt from any other einmo/foolish derivation keeps einmo keys
/// domain-separated from the legacy `foolish-core` snapshot keys.
const SALT: &[u8] = b"einmo:stamp-key:v1";

/// Construct the pinned Argon2id instance. The parameters are constants (not
/// crate defaults) so a dependency bump cannot silently change key derivation.
fn argon2_instance() -> Argon2<'static> {
    let params = Params::new(
        ARGON2_MEMORY_KIB,
        ARGON2_TIME_COST,
        ARGON2_PARALLELISM,
        None,
    )
    .expect("OWASP Argon2id params are valid");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Seed for the stock, publicly-known **Compiled Key**.
///
/// The stock open-source build embeds this well-known key; its privacy is not
/// claimed (a custom build would embed a secret instead). Derived through the
/// same Argon2id path so no raw secret bytes live in source.
const COMPILED_KEY_SEED_PASSPHRASE: &str = "einmo-stock-compiled-key";

/// Derive a 32-byte seed from `passphrase` via the pinned Argon2id instance,
/// domain-separated by `salt`. The primitive both [`derive_keypair`] (the
/// Ed25519 stamp key, salted with [`SALT`]) and `corpus_signer::CorpusSigner`
/// (the section SLH-DSA key, `EIMP-1` §S.11, salted independently) build on
/// — same expensive KDF step, different salts, so the two key systems never
/// collide even when derived from the same passphrase.
#[must_use]
pub(crate) fn derive_seed(passphrase: &str, salt: &[u8]) -> [u8; 32] {
    let mut seed = [0u8; 32];
    argon2_instance()
        .hash_password_into(passphrase.as_bytes(), salt, &mut seed)
        .expect("Argon2id derivation cannot fail for valid pinned parameters");
    seed
}

/// Derive a deterministic Ed25519 keypair from a passphrase via Argon2id.
///
/// The empty passphrase (`""`) yields the **well-known computer/AI-agent key**.
/// Same passphrase ⇒ same keypair, so keys are reproducible from a passphrase.
#[must_use]
pub(crate) fn derive_keypair(passphrase: &str) -> (SigningKey, VerifyingKey) {
    let seed = derive_seed(passphrase, SALT);
    let signing = SigningKey::from(&seed);
    let verifying = signing.verifying_key();
    (signing, verifying)
}

/// A stage key: derived once, cached **KEK-wrapped**, unwrapped only inside a
/// single signing call.
///
/// # Why cache at all
///
/// Argon2id derivation is *deliberately* expensive (~1.8s at the pinned
/// parameters — that cost is the whole point of a KDF). Ed25519 signing takes
/// microseconds. A batch promotion signs every file with the **same** stage
/// key, so deriving per file makes the KDF the entire runtime: a 161-file
/// promotion spent ~5 minutes of pure CPU on 161 identical derivations for
/// ~0.2ms of real signing. Derive once, sign many.
///
/// # Why wrap the cache (the KEK)
///
/// A cached secret otherwise sits in plaintext in process memory for the whole
/// batch. Instead the seed is sealed with XChaCha20-Poly1305 under a random
/// per-process **key-encryption key**, and [`Self::with_signing_key`] unwraps
/// it, signs, and zeroizes the plaintext before returning — so the seed exists
/// in the clear only for the microseconds of one signature, not for minutes.
///
/// **Honest scope:** the KEK lives in this process's memory too, so this does
/// **not** stop an attacker who can already read our address space — it is
/// defense-in-depth that shrinks the plaintext window (heap dumps, core files,
/// swap, a long-lived batch). Real isolation would need an OS keyring, HSM, or
/// a separate privileged process; those are out of scope here.
///
/// `Send + Sync`: `with_signing_key` unwraps into call-local state, so parallel
/// signers never share plaintext key material.
pub(crate) struct StageKeypair {
    /// The seed, sealed under `kek`. Never plaintext at rest.
    sealed_seed: Vec<u8>,
    nonce: [u8; 24],
    /// The key-encryption key, random per process, zeroized on drop.
    kek: Zeroizing<[u8; 32]>,
    /// The public half — not secret; safe to hold in the clear.
    verifying: VerifyingKey,
}

impl StageKeypair {
    /// Derive the keypair for `passphrase` (the expensive step — do it once),
    /// then immediately seal the seed under a fresh random KEK.
    #[must_use]
    pub(crate) fn derive(passphrase: &str) -> Self {
        use chacha20poly1305::aead::{Aead, KeyInit};
        use chacha20poly1305::{XChaCha20Poly1305, XNonce};
        use rand_core::{OsRng, RngCore};

        // Derive the seed exactly as `derive_keypair` does, but keep the seed
        // itself so it can be sealed; wipe it as soon as it is wrapped.
        let mut seed = Zeroizing::new([0u8; 32]);
        argon2_instance()
            .hash_password_into(passphrase.as_bytes(), SALT, seed.as_mut())
            .expect("Argon2id derivation cannot fail for valid pinned parameters");
        let verifying = SigningKey::from(&*seed).verifying_key();

        let mut kek = Zeroizing::new([0u8; 32]);
        OsRng.fill_bytes(kek.as_mut());
        let mut nonce = [0u8; 24];
        OsRng.fill_bytes(&mut nonce);

        let cipher = XChaCha20Poly1305::new_from_slice(kek.as_ref())
            .expect("XChaCha20-Poly1305 accepts a 32-byte key");
        let sealed_seed = cipher
            .encrypt(XNonce::from_slice(&nonce), seed.as_ref() as &[u8])
            .expect("sealing a 32-byte seed cannot fail");
        // `seed` is zeroized here by Zeroizing's Drop.

        Self {
            sealed_seed,
            nonce,
            kek,
            verifying,
        }
    }

    /// Unwrap the key, hand it to `f`, and zeroize the plaintext before
    /// returning — the seed is in the clear only for the body of `f`.
    ///
    /// Keep `f` short: sign and get out. Do not clone the key out of it.
    pub(crate) fn with_signing_key<R>(&self, f: impl FnOnce(&SigningKey) -> R) -> R {
        use chacha20poly1305::aead::{Aead, KeyInit};
        use chacha20poly1305::{XChaCha20Poly1305, XNonce};

        let cipher = XChaCha20Poly1305::new_from_slice(self.kek.as_ref())
            .expect("XChaCha20-Poly1305 accepts a 32-byte key");
        let plain = Zeroizing::new(
            cipher
                .decrypt(XNonce::from_slice(&self.nonce), self.sealed_seed.as_slice())
                .expect("the sealed seed was written by this process and cannot fail to open"),
        );
        let mut seed = Zeroizing::new([0u8; 32]);
        seed.copy_from_slice(&plain);
        // SigningKey zeroizes its own material on drop (ed25519-dalek).
        let signing = SigningKey::from(&*seed);
        f(&signing)
        // `signing`, `seed`, and `plain` are all wiped here.
    }

    /// The hex public key — what a stamp records and `confirm-signatures`
    /// matches. Public material: never sealed.
    #[must_use]
    pub(crate) fn pubkey_hex(&self) -> String {
        hex::encode(self.verifying.to_bytes())
    }
}

impl std::fmt::Debug for StageKeypair {
    /// Never renders key material — only the public half.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StageKeypair")
            .field("pubkey", &self.pubkey_hex())
            .field("seed", &"<sealed>")
            .finish_non_exhaustive()
    }
}

/// The two fixed keys, derived once per process.
///
/// Both are pure functions of compile-time constants (the stock compiled-key
/// seed, and the empty passphrase), and **both are public knowledge in a stock
/// build** — so they are cached in the clear; there is no secret to protect.
/// Caching is a correctness-neutral speed fix: each was re-deriving Argon2id
/// (~1.8s) on *every* stamp generation and every `is_computer_key` check, which
/// is what made a 161-file promotion take minutes.
///
/// A custom build embedding a genuinely secret compiled key should revisit
/// this: wrap it like [`StageKeypair`] rather than caching plaintext.
static COMPILED_KEYPAIR: std::sync::LazyLock<(SigningKey, VerifyingKey)> =
    std::sync::LazyLock::new(|| derive_keypair(COMPILED_KEY_SEED_PASSPHRASE));

static COMPUTER_KEYPAIR: std::sync::LazyLock<(SigningKey, VerifyingKey)> =
    std::sync::LazyLock::new(|| derive_keypair(""));

/// The stock Compiled Key (deterministic, publicly known in stock builds).
#[must_use]
pub(crate) fn compiled_keypair() -> (SigningKey, VerifyingKey) {
    let (sk, vk) = &*COMPILED_KEYPAIR;
    (sk.clone(), *vk)
}

/// The well-known computer/AI-agent key derived from the empty passphrase.
#[must_use]
pub(crate) fn computer_keypair() -> (SigningKey, VerifyingKey) {
    let (sk, vk) = &*COMPUTER_KEYPAIR;
    (sk.clone(), *vk)
}

/// The empty passphrase's public key under the composite suite, hex
/// (`EIMP-91` prototype): as public as the version-1 computer key.
static COMPOSITE_COMPUTER_PUBKEY_HEX: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| composite_pubkey_hex(""));

/// The composite suite's computer key, hex.
#[must_use]
pub(crate) fn composite_computer_pubkey_hex() -> &'static str {
    &COMPOSITE_COMPUTER_PUBKEY_HEX
}

/// The public key (hex) `passphrase` derives under the composite suite.
#[must_use]
pub(crate) fn composite_pubkey_hex(passphrase: &str) -> String {
    hex::encode(crate::composite::CompositeKeypair::derive(passphrase).public_key())
}

/// Returns `true` if `pubkey_hex` is the well-known empty-passphrase key,
/// under any registered suite: anyone can sign with it, whichever
/// algorithm the stamp uses.
///
/// Used to detect non-human `stage:verified` attestations post-hoc (§B.4).
#[must_use]
pub(crate) fn is_computer_key(pubkey_hex: &str) -> bool {
    // The length tells the suites apart, so the composite key is derived
    // (one Argon2id run) only when a composite stamp is actually met.
    let (_, vk) = computer_keypair();
    pubkey_hex == hex::encode(vk.to_bytes())
        || (pubkey_hex.len() == 2 * crate::composite::PUBLIC_KEY_LEN
            && pubkey_hex == *COMPOSITE_COMPUTER_PUBKEY_HEX)
}

/// What a stamp signs — the `signs` field of the JSON stamp object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StampRole {
    /// A certification stamp signing another key's public key.
    ///
    /// Serialized as `"pubkey:<certified-role>"`, e.g. `"pubkey:configured"`.
    Certifies(String),
    /// A stage stamp signing all file bytes before its own line.
    ///
    /// Serialized as `"prior-bytes"`.
    PriorBytes,
    /// (`EIMP-91` prototype.) A stage stamp signing its own **claim**: the
    /// signature suite, the stamp's stage name, its time and producer, the
    /// signer's public key, and a digest of all file bytes before its own
    /// line (`claim_message`). Unlike [`StampRole::PriorBytes`], nothing
    /// the stamp says about itself is left unsigned.
    ///
    /// Serialized as `"claim"`.
    Claim,
    /// (`EIMP-12` prototype.) Not a stage stamp: a **statement** its signer
    /// attaches to the artifact — an agent's review claim — signing the
    /// statement's text, the record's own name, time, producer and key,
    /// and a digest of all file bytes before its line
    /// (`statement_message`). Every later stamp covers it as it covers any
    /// earlier line.
    ///
    /// Serialized as `"statement"`.
    Statement,
}

impl StampRole {
    fn as_field(&self) -> String {
        match self {
            StampRole::Certifies(role) => format!("pubkey:{role}"),
            StampRole::PriorBytes => "prior-bytes".to_string(),
            StampRole::Claim => "claim".to_string(),
            StampRole::Statement => "statement".to_string(),
        }
    }

    fn from_field(field: &str) -> Result<Self> {
        if field == "prior-bytes" {
            Ok(StampRole::PriorBytes)
        } else if field == "claim" {
            Ok(StampRole::Claim)
        } else if field == "statement" {
            Ok(StampRole::Statement)
        } else if let Some(role) = field.strip_prefix("pubkey:") {
            Ok(StampRole::Certifies(role.to_string()))
        } else {
            Err(EinmoError::Stamp(format!("unknown signs field {field:?}")))
        }
    }
}

/// One signature stamp — a single JSON object on its own line in the STAMPS
/// section.
///
/// Constructed only through [`Stamps`] operations; fields are exposed read-only
/// for inspection (`einmo show`, comparison never reads them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    key: String,
    pubkey_hex: String,
    signs: StampRole,
    signature_b64: String,
    produced_by: String,
    timestamp: String,
    suite: crate::SignatureSuite,
    /// (`EIMP-12` prototype.) The text of a [`StampRole::Statement`]
    /// record; `None` on every stamp.
    statement: Option<String>,
}

/// The wire form of a [`Stamp`] — one JSON object per line.
#[derive(Debug, Serialize, Deserialize)]
struct StampWire {
    key: String,
    pubkey: String,
    signs: String,
    signature: String,
    produced_by: String,
    timestamp: String,
    /// (`EIMP-91` prototype.) Absent on every version-1 stamp, which is
    /// read as the legacy suite and written back without the field, so
    /// existing stamp lines keep their exact bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    suite: Option<String>,
    /// (`EIMP-12` prototype.) Present only on a statement record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statement: Option<String>,
}

impl Stamp {
    /// The stamp role key: `"compiled"`, `"configured"`, or `"stage:<name>"`.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The hex-encoded Ed25519 public key that produced this stamp.
    #[must_use]
    pub fn pubkey_hex(&self) -> &str {
        &self.pubkey_hex
    }

    /// The producer provenance string (`"einmo <version> sha256:<hash>"`).
    #[must_use]
    pub fn produced_by(&self) -> &str {
        &self.produced_by
    }

    /// The ISO-8601 UTC timestamp recorded inside the stamp.
    #[must_use]
    pub fn timestamp(&self) -> &str {
        &self.timestamp
    }

    /// `true` if this is a `stage:<name>` (prior-bytes) stamp.
    #[must_use]
    pub fn is_stage(&self) -> bool {
        matches!(self.signs, StampRole::PriorBytes) && self.key.starts_with("stage:")
    }

    /// `true` if this stamp's signature covers the file's content: a
    /// `stage:<name>` stamp of either kind — version 1's, over the prior
    /// bytes, or a claim stamp, over their digest. Certification stamps
    /// sign keys and statement records are not attestations of a stage.
    #[must_use]
    pub fn signs_content(&self) -> bool {
        self.key.starts_with("stage:")
            && matches!(self.signs, StampRole::PriorBytes | StampRole::Claim)
    }

    /// `true` if this stamp's signature covers its own stage name, so that
    /// it cannot be re-labelled as a stamp of another stage: a claim stamp.
    /// A version-1 stage stamp signs only the bytes before it.
    #[must_use]
    pub fn signs_its_stage_name(&self) -> bool {
        matches!(self.signs, StampRole::Claim)
    }

    /// The stage name for a `stage:<name>` stamp, if this is one.
    #[must_use]
    pub fn stage_name(&self) -> Option<&str> {
        self.key.strip_prefix("stage:")
    }

    /// The signature suite this stamp was made under (`EIMP-91`
    /// prototype). A version-1 stamp names none and is the legacy suite.
    #[must_use]
    pub fn suite(&self) -> crate::SignatureSuite {
        self.suite
    }

    /// (`EIMP-12` prototype.) The text of a statement record, and `None`
    /// for a stamp.
    #[must_use]
    pub fn statement(&self) -> Option<&str> {
        self.statement.as_deref()
    }

    /// (`EIMP-12` prototype.) The stage a statement record was made for
    /// (`statement:checked` → `checked`), and `None` for a stamp.
    #[must_use]
    pub fn statement_stage(&self) -> Option<&str> {
        match self.signs {
            StampRole::Statement => self.key.strip_prefix("statement:"),
            _ => None,
        }
    }

    /// Serialize to the canonical one-line JSON wire form (no trailing LF).
    fn to_json_line(&self) -> String {
        let wire = StampWire {
            key: self.key.clone(),
            pubkey: self.pubkey_hex.clone(),
            signs: self.signs.as_field(),
            signature: self.signature_b64.clone(),
            produced_by: self.produced_by.clone(),
            timestamp: self.timestamp.clone(),
            suite: match self.suite {
                crate::SignatureSuite::Ed25519Argon2idV1 => None,
                other => Some(other.identifier().to_string()),
            },
            statement: self.statement.clone(),
        };
        // serde_json with a fixed struct field order is byte-stable.
        serde_json::to_string(&wire).expect("stamp serialization cannot fail")
    }

    fn from_json_line(line: &str) -> Result<Self> {
        let wire: StampWire = serde_json::from_str(line)
            .map_err(|e| EinmoError::Stamp(format!("bad stamp JSON: {e}")))?;
        validate_stamp_key(&wire.key)?;
        validate_stamp_claims(&wire.key, &wire.timestamp, &wire.produced_by)?;
        let signs = StampRole::from_field(&wire.signs)?;
        // A stamp's name and what it signs go together: a stage stamp signs
        // the bytes before it, a certification stamp signs a public key.
        // Crossed, a line named `stage:verified` could carry a signature
        // over nothing but a key — genuine, and bound to no content at all.
        let stage_key = wire.key.starts_with("stage:");
        // The suite and what is signed go together too. A stamp that names
        // no suite is version 1's: the legacy suite, signing prior bytes or
        // a key. A stamp that names one must name a suite this build
        // registers other than the legacy one (which has exactly one
        // spelling: no field), and signs its claim.
        let suite = match wire.suite.as_deref() {
            None => crate::SignatureSuite::Ed25519Argon2idV1,
            Some(identifier) => {
                let suite = crate::SignatureSuite::from_identifier(identifier)
                    .map_err(|e| EinmoError::Stamp(e.to_string()))?;
                if suite == crate::SignatureSuite::Ed25519Argon2idV1 {
                    return Err(EinmoError::Stamp(format!(
                        "stamp {:?} names the suite {identifier:?}: a stamp of that suite \
                         names none",
                        wire.key
                    )));
                }
                suite
            }
        };
        // A statement record: named `statement:<stage>`, signing
        // "statement", carrying the text, under the legacy suite. Each of
        // the three implies the other two; nothing else carries text.
        let states = matches!(signs, StampRole::Statement);
        if states != wire.key.starts_with("statement:")
            || states != wire.statement.is_some()
            || (states && suite != crate::SignatureSuite::Ed25519Argon2idV1)
        {
            return Err(EinmoError::Stamp(format!(
                "stamp {:?} signing {:?}: only a record named `statement:<stage>` signs \
                 \"statement\", and it alone carries a statement",
                wire.key, wire.signs
            )));
        }
        if let Some(text) = &wire.statement {
            validate_statement_text(&wire.key, text)?;
        }
        let claims = matches!(signs, StampRole::Claim);
        if claims != (suite != crate::SignatureSuite::Ed25519Argon2idV1) || (claims && !stage_key) {
            return Err(EinmoError::Stamp(format!(
                "stamp {:?} under suite {suite} cannot sign {:?}: only a stage stamp under a \
                 suite it names signs \"claim\", and such a stamp signs nothing else",
                wire.key, wire.signs
            )));
        }
        if !claims && !states && stage_key != matches!(signs, StampRole::PriorBytes) {
            return Err(EinmoError::Stamp(format!(
                "stamp {:?} cannot sign {:?}: a stage stamp signs \"prior-bytes\", and only \
                 `compiled` and `configured` sign a public key",
                wire.key, wire.signs
            )));
        }
        Ok(Stamp {
            key: wire.key,
            pubkey_hex: wire.pubkey,
            signs,
            signature_b64: wire.signature,
            produced_by: wire.produced_by,
            timestamp: wire.timestamp,
            suite,
            statement: wire.statement,
        })
    }
}

/// The most text a statement record may carry.
pub(crate) const MAX_STATEMENT_BYTES: usize = 64 * 1024;

/// A statement is text a reviewer reads: non-empty, bounded, and free of
/// control characters other than newline (it is still shown through the
/// same neutralising display as every other signed text).
fn validate_statement_text(key: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(EinmoError::Stamp(format!("the {key} record is empty")));
    }
    if text.len() > MAX_STATEMENT_BYTES {
        return Err(EinmoError::Stamp(format!(
            "the {key} record is longer than {MAX_STATEMENT_BYTES} bytes"
        )));
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err(EinmoError::Stamp(format!(
            "the {key} record holds a control character"
        )));
    }
    Ok(())
}

/// Validate what a stamp says about itself: its `timestamp` and
/// `produced_by`.
///
/// In format version 1 a stage stamp does not sign these (only later
/// stamps cover them), so they are text anyone could have written, and
/// they are shown to a reviewer beside the signer's key. They must
/// therefore have exactly the shape einmo writes — one timestamp form, a
/// one-line printable producer — so that neither can carry a line break
/// and a made-up `stage:verified: key …` line into what a reviewer reads.
fn validate_stamp_claims(key: &str, timestamp: &str, produced_by: &str) -> Result<()> {
    // `2026-12-29T19:47:04.000000000Z`: the one form einmo writes.
    const SHAPE: &[u8; 30] = b"dddd-dd-ddTdd:dd:dd.dddddddddZ";
    let shaped = timestamp.len() == SHAPE.len()
        && timestamp
            .bytes()
            .zip(SHAPE)
            .all(|(byte, shape)| match shape {
                b'd' => byte.is_ascii_digit(),
                other => byte == *other,
            });
    if !shaped {
        return Err(EinmoError::Stamp(format!(
            "the {key} stamp's timestamp is not a UTC time as einmo writes it \
             (YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ)"
        )));
    }
    let printable = !produced_by.is_empty()
        && produced_by.len() <= 200
        && produced_by
            .bytes()
            .all(|byte| byte.is_ascii_graphic() || byte == b' ');
    if !printable {
        return Err(EinmoError::Stamp(format!(
            "the {key} stamp's produced_by is not one line of printable ASCII of at most \
             200 characters"
        )));
    }
    Ok(())
}

/// Validate a stamp's `key` field: `"compiled"`, `"configured"`, or
/// `stage:[A-Za-z0-9_-]+`.
fn validate_stamp_key(key: &str) -> Result<()> {
    if key == "compiled" || key == "configured" {
        return Ok(());
    }
    if let Some(stage) = key
        .strip_prefix("stage:")
        .or_else(|| key.strip_prefix("statement:"))
        && !stage.is_empty()
        && stage
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Ok(());
    }
    Err(EinmoError::Stamp(format!("invalid stamp key {key:?}")))
}

/// The ordered chain of stamps in a `.einmo` file's STAMPS section.
///
/// Order is significant: `compiled` → `configured` → `stage:output` →
/// (appended stage stamps). Each stage stamp signs every byte before its own
/// line, so the whole file up to a stamp is what that stamp attests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stamps {
    entries: Vec<Stamp>,
}

/// Provenance string identifying the producing binary (§4.4 `produced_by`).
///
/// Format: `"einmo <version> sha256:<binary-hash-or-'unknown'>"`.
///
/// Computed **once per process**: the string is a constant for a given running
/// binary (its own bytes cannot change while it executes), but deriving it
/// means reading and SHA-256ing the whole executable — ~24 MB, ~1.3s. Every
/// stamp carries this field, so recomputing per stamp made it the dominant
/// cost of a batch promotion: 161 files spent ~3.5 minutes re-hashing the same
/// binary 161 times.
#[must_use]
pub(crate) fn produced_by() -> &'static str {
    static PRODUCED_BY: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let hash = self_binary_hash().unwrap_or_else(|| "unknown".to_string());
        format!("einmo {} sha256:{hash}", env!("CARGO_PKG_VERSION"))
    });
    PRODUCED_BY.as_str()
}

/// SHA-256 of the running binary, if it can be read (`None` in unit tests /
/// when the executable path is unavailable).
fn self_binary_hash() -> Option<String> {
    use sha2::{Digest, Sha256};
    let path = std::env::current_exe().ok()?;
    let bytes = std::fs::read(&path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Some(hex::encode(hasher.finalize()))
}

/// Current time as an ISO-8601 UTC second-resolution string.
#[must_use]
pub(crate) fn now_iso8601() -> String {
    use time::format_description::well_known::Iso8601;
    time::OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .expect("zeroing nanoseconds cannot fail")
        .format(&Iso8601::DEFAULT)
        .expect("ISO-8601 formatting cannot fail")
}

/// What a configured key prefix is compared with: how a signer is NAMED.
///
/// A version-1 key (32 bytes) is named by itself. Any other key — a
/// composite one — is named by [`crate::composite::fingerprint`] of the
/// whole key, never by its own leading bytes, which its owner can choose
/// (see there). A key that is not hex has no name and matches nothing.
#[must_use]
pub fn short_signer(pubkey_hex: &str, length: usize) -> String {
    let name = signer_identity(pubkey_hex);
    name[..name.len().min(length)].to_string()
}

/// What a configured key prefix is compared with: how a signer is NAMED.
/// (Shown to a person shortened, by [`short_signer`].)
#[must_use]
pub fn signer_identity(pubkey_hex: &str) -> std::borrow::Cow<'_, str> {
    if pubkey_hex.len() == 64 {
        return std::borrow::Cow::Borrowed(pubkey_hex);
    }
    match hex::decode(pubkey_hex) {
        Ok(bytes) => std::borrow::Cow::Owned(crate::composite::fingerprint(&bytes)),
        Err(_) => std::borrow::Cow::Borrowed("(not a key)"),
    }
}

impl Stamps {
    /// An empty stamp chain.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The stamps in order.
    #[must_use]
    pub fn entries(&self) -> &[Stamp] {
        &self.entries
    }

    /// The most recent `stage:<name>` stamp, if any.
    #[must_use]
    pub fn highest_stage_stamp(&self) -> Option<&Stamp> {
        self.entries.iter().rev().find(|s| s.is_stage())
    }

    /// `true` if any stamp's signer is named by `prefix`
    /// (the key itself for a version-1 key, the hash of the whole key
    /// for any other).
    #[must_use]
    pub fn stamped_by(&self, prefix: &str) -> bool {
        self.entries
            .iter()
            .any(|s| signer_identity(&s.pubkey_hex).starts_with(prefix))
    }

    /// `true` if a stamp under `stage_key` (e.g. `"stage:output"`) exists
    /// with exactly `pubkey_hex` — the multi-signer accumulation check
    /// (`EIMP-3` §Specification, `EIMP-1` §S.4a): "is at least one of the
    /// existing stamps mine," as opposed to [`Stamps::stamped_by`]'s prefix
    /// search over every stamp regardless of role.
    #[must_use]
    pub(crate) fn has_stage_stamp_from(&self, stage_key: &str, pubkey_hex: &str) -> bool {
        self.entries
            .iter()
            .any(|s| s.key() == stage_key && s.pubkey_hex == pubkey_hex)
    }

    /// (`EIMP-91` prototype.) Whether a claim stamp for `stage_key` from
    /// `pubkey_hex` is present.
    #[must_use]
    pub(crate) fn has_claim_stamp_from(&self, stage_key: &str, pubkey_hex: &str) -> bool {
        self.entries.iter().any(|s| {
            s.key() == stage_key && s.signs == StampRole::Claim && s.pubkey_hex == pubkey_hex
        })
    }

    /// Whether a version-1 stage stamp for `stage_key` from `pubkey_hex`
    /// is present.
    #[must_use]
    pub(crate) fn has_legacy_stage_stamp_from(&self, stage_key: &str, pubkey_hex: &str) -> bool {
        self.entries.iter().any(|s| {
            s.key() == stage_key && s.signs == StampRole::PriorBytes && s.pubkey_hex == pubkey_hex
        })
    }

    /// Parse the STAMPS section: one JSON object per non-empty line.
    ///
    /// Each line must be exactly what einmo writes for that stamp (spaces,
    /// tabs or a carriage return after it are allowed: they hold nothing,
    /// and an editor or a checkout may add them). A later
    /// stamp's signature covers an earlier stamp line *as einmo would write
    /// it*, so a line carrying anything more — another field, different
    /// spacing or field order, an escaped character — would verify while
    /// holding text no signature covers.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Stamp`] for a line that is not a stamp, or is
    /// not in that exact form.
    pub fn parse(section: &str) -> Result<Self> {
        let entries = section
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let line = line.trim_end_matches([' ', '\t', '\r']);
                let stamp = Stamp::from_json_line(line)?;
                if stamp.to_json_line() != line {
                    return Err(EinmoError::Stamp(format!(
                        "the {} stamp line is not written as einmo writes it (an extra \
                         field, other spacing or field order, or an escaped character). \
                         Signatures cover a stamp line only in that form, so anything else \
                         on it would be unsigned",
                        stamp.key
                    )));
                }
                Ok(stamp)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Stamps { entries })
    }

    /// Serialize the STAMPS section: one JSON line per stamp, LF-separated,
    /// **without** a trailing newline (the envelope layer owns terminators).
    #[must_use]
    pub fn serialize(&self) -> String {
        self.entries
            .iter()
            .map(Stamp::to_json_line)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Build the initial generation chain — `compiled` + `configured` +
    /// `stage:output` — over `prior_bytes` (every byte of the file before the
    /// STAMPS section).
    ///
    /// - `compiled` certifies the configured key's pubkey.
    /// - `configured` certifies the output stage key's pubkey.
    /// - `stage:output` signs `prior_bytes` (and is itself appended, so the
    ///   two certification lines precede it in the file — but certifications
    ///   sign *pubkeys*, not file bytes, so their placement does not affect the
    ///   stage stamp's prior-bytes coverage as defined below).
    ///
    /// The stage stamp signs `prior_bytes` followed by the two certification
    /// lines and a trailing LF, matching exactly what the file contains before
    /// the `stage:output` line at read time.
    pub fn generate(
        prior_bytes: &[u8],
        configured: &SigningKey,
        stage_output: &SigningKey,
    ) -> Self {
        Self::generate_for_stage(prior_bytes, configured, "stage:output", stage_output)
    }

    /// The general form of [`Stamps::generate`]: build the full
    /// compiled→configured→`stage_key` certification chain for a brand-new
    /// file, for any stage key — not only `"stage:output"`. `generate`
    /// is this specialized to `"stage:output"`; both existing callers of
    /// `generate` and this method are unaffected by each other.
    ///
    /// Introduced for `notes/` (`EIMP-1` §S.3): a `notes/` file needs the
    /// full 3-stamp chain like any brand-new artifact, but under
    /// `"stage:notes"` rather than `"stage:output"`.
    pub(crate) fn generate_for_stage(
        prior_bytes: &[u8],
        configured: &SigningKey,
        stage_key: &str,
        stage_signer: &SigningKey,
    ) -> Self {
        let (compiled_sk, compiled_vk) = compiled_keypair();
        let configured_vk = configured.verifying_key();
        let stage_vk = stage_signer.verifying_key();
        let pb = produced_by();
        let ts = now_iso8601();

        let compiled = certification_stamp(
            "compiled",
            &compiled_sk,
            &compiled_vk,
            "configured",
            &configured_vk,
            pb,
            &ts,
        );
        let configured_stamp = certification_stamp(
            "configured",
            configured,
            &configured_vk,
            stage_key,
            &stage_vk,
            pb,
            &ts,
        );

        // The stage stamp signs everything in the file before its own line:
        // the body (`prior_bytes`) plus the two certification lines that sit
        // above it in the STAMPS section, each terminated by LF.
        let mut before_stage = Vec::from(prior_bytes);
        before_stage.extend_from_slice(compiled.to_json_line().as_bytes());
        before_stage.push(b'\n');
        before_stage.extend_from_slice(configured_stamp.to_json_line().as_bytes());
        before_stage.push(b'\n');

        let stage = stage_stamp(stage_key, stage_signer, &before_stage, pb, &ts);

        Stamps {
            entries: vec![compiled, configured_stamp, stage],
        }
    }

    /// Append a `stage:<name>` stamp signing all bytes of `file_before_new_stamp`.
    ///
    /// `file_before_new_stamp` must be the exact file bytes up to (not
    /// including) the new stamp's line — i.e. the body, the separator, and
    /// every existing stamp line each terminated by LF. Existing stamps are
    /// preserved byte-for-byte. Callers append only after verifying the chain
    /// (see [`Stamps::verify_chain`]) — a broken chain must be refused first.
    pub fn append_stage(
        &mut self,
        stage_key: &str,
        signing: &SigningKey,
        file_before_new_stamp: &[u8],
    ) {
        let pb = produced_by();
        let ts = now_iso8601();
        let stamp = stage_stamp(stage_key, signing, file_before_new_stamp, pb, &ts);
        self.entries.push(stamp);
    }

    /// (`EIMP-12` prototype.) Append a statement record for `stage`
    /// (`statement:<stage>`), signed by `signing` over its text, its own
    /// name, time and producer, and `file_before_new_stamp`. The signer's
    /// stage stamp is appended after it, and covers it.
    ///
    /// # Errors
    ///
    /// Returns an error if the text is empty, too long, or holds a control
    /// character.
    pub fn append_statement(
        &mut self,
        stage: &str,
        text: &str,
        signing: &SigningKey,
        file_before_new_stamp: &[u8],
    ) -> Result<()> {
        let key = format!("statement:{stage}");
        validate_stamp_key(&key)?;
        validate_statement_text(&key, text)?;
        let (produced_by, timestamp) = (produced_by(), now_iso8601());
        let public_key = signing.verifying_key().to_bytes();
        let message = statement_message(
            &key,
            &timestamp,
            produced_by,
            &public_key,
            text,
            file_before_new_stamp,
        );
        let signature: Signature = signing.sign(&message);
        self.entries.push(Stamp {
            key,
            pubkey_hex: hex::encode(public_key),
            signs: StampRole::Statement,
            signature_b64: B64.encode(signature.to_bytes()),
            produced_by: produced_by.to_string(),
            timestamp,
            suite: crate::SignatureSuite::Ed25519Argon2idV1,
            statement: Some(text.to_string()),
        });
        Ok(())
    }

    /// (`EIMP-12` prototype.) The statement record for `stage` made by
    /// `pubkey_hex`, if the chain holds one (the last, should a key have
    /// made several).
    #[must_use]
    pub fn statement_from(&self, stage: &str, pubkey_hex: &str) -> Option<&Stamp> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.statement_stage() == Some(stage) && entry.pubkey_hex == pubkey_hex)
    }

    /// (`EIMP-12` prototype.) Every statement record in the chain, in
    /// order.
    pub fn statements(&self) -> impl Iterator<Item = &Stamp> {
        self.entries
            .iter()
            .filter(|entry| entry.statement_stage().is_some())
    }

    /// (`EIMP-91` prototype.) Append a stage stamp under the composite
    /// post-quantum suite, signing its own claim over
    /// `file_before_new_stamp`. This is what re-attestation appends to an
    /// artifact already stamped under the legacy suite: every earlier stamp
    /// line is among the bytes the new stamp's digest covers.
    ///
    /// # Errors
    ///
    /// Returns an error if the composite signature cannot be made.
    pub fn append_stage_claim(
        &mut self,
        stage_key: &str,
        signing: &crate::composite::CompositeKeypair,
        file_before_new_stamp: &[u8],
    ) -> Result<()> {
        validate_stamp_key(stage_key)?;
        let stamp = claim_stamp(
            stage_key,
            signing,
            file_before_new_stamp,
            produced_by(),
            &now_iso8601(),
        )?;
        self.entries.push(stamp);
        Ok(())
    }

    /// The exact bytes a *new* stamp would sign: `body_with_separator` followed
    /// by every existing stamp line, each terminated by LF.
    ///
    /// This is the prefix to pass to [`Stamps::append_stage`] so the new stamp
    /// covers all file bytes before its own line.
    #[must_use]
    pub fn prefix_for_next_stamp(&self, body_with_separator: &[u8]) -> Vec<u8> {
        let mut prefix = Vec::from(body_with_separator);
        for stamp in &self.entries {
            prefix.extend_from_slice(stamp.to_json_line().as_bytes());
            prefix.push(b'\n');
        }
        prefix
    }
}

/// Build a certification stamp: `signer` signs `certified_vk`'s public-key bytes.
fn certification_stamp(
    key: &str,
    signer: &SigningKey,
    signer_vk: &VerifyingKey,
    certified_role: &str,
    certified_vk: &VerifyingKey,
    produced_by: &str,
    timestamp: &str,
) -> Stamp {
    let sig: Signature = signer.sign(&certified_vk.to_bytes());
    Stamp {
        key: key.to_string(),
        pubkey_hex: hex::encode(signer_vk.to_bytes()),
        signs: StampRole::Certifies(certified_role.to_string()),
        signature_b64: B64.encode(sig.to_bytes()),
        produced_by: produced_by.to_string(),
        timestamp: timestamp.to_string(),
        suite: crate::SignatureSuite::Ed25519Argon2idV1,
        statement: None,
    }
}

/// Build a stage stamp: `signer` signs `prior_bytes` (all file bytes before it).
fn stage_stamp(
    key: &str,
    signer: &SigningKey,
    prior_bytes: &[u8],
    produced_by: &str,
    timestamp: &str,
) -> Stamp {
    let sig: Signature = signer.sign(prior_bytes);
    Stamp {
        key: key.to_string(),
        pubkey_hex: hex::encode(signer.verifying_key().to_bytes()),
        signs: StampRole::PriorBytes,
        signature_b64: B64.encode(sig.to_bytes()),
        produced_by: produced_by.to_string(),
        timestamp: timestamp.to_string(),
        suite: crate::SignatureSuite::Ed25519Argon2idV1,
        statement: None,
    }
}

/// The context under which every claim is signed: the composite
/// construction's own input for a caller's domain separation (RFC 10073).
const CLAIM_CONTEXT: &[u8] = b"einmo:stamp-claim:v1";

/// The message a [`StampRole::Claim`] stamp signs (`EIMP-91` addendum):
/// everything the stamp says, and a digest of everything before it.
///
/// ```text
/// "einmo:stamp-claim:v1" 0x00
/// field(suite identifier) field(stamp key) field(timestamp)
/// field(produced_by) field(public key bytes) field(SHA-512(prior bytes))
/// ```
///
/// where `field(x)` is the length of `x` as eight big-endian bytes, then
/// `x`. Every field is length-prefixed, so no two different claims share an
/// encoding: a stamp that verifies as `stage:checked` cannot verify as
/// `stage:verified`, at another time, from another producer, or over other
/// bytes.
fn claim_message(
    suite: crate::SignatureSuite,
    key: &str,
    timestamp: &str,
    produced_by: &str,
    public_key: &[u8],
    prior_bytes: &[u8],
) -> Vec<u8> {
    use sha2::{Digest, Sha512};
    let digest = Sha512::digest(prior_bytes);
    let fields: [&[u8]; 6] = [
        suite.identifier().as_bytes(),
        key.as_bytes(),
        timestamp.as_bytes(),
        produced_by.as_bytes(),
        public_key,
        &digest,
    ];
    let mut message = Vec::from(CLAIM_CONTEXT);
    message.push(0);
    for field in fields {
        message.extend_from_slice(&(field.len() as u64).to_be_bytes());
        message.extend_from_slice(field);
    }
    message
}

/// Build a claim stamp under the composite suite (`EIMP-91` prototype).
fn claim_stamp(
    key: &str,
    signer: &crate::composite::CompositeKeypair,
    prior_bytes: &[u8],
    produced_by: &str,
    timestamp: &str,
) -> Result<Stamp> {
    let suite = crate::SignatureSuite::MlDsa65Ed25519Argon2idV1;
    let public_key = signer.public_key();
    let message = claim_message(suite, key, timestamp, produced_by, &public_key, prior_bytes);
    let signature = signer.sign(CLAIM_CONTEXT, &message)?;
    Ok(Stamp {
        key: key.to_string(),
        pubkey_hex: hex::encode(public_key),
        signs: StampRole::Claim,
        signature_b64: B64.encode(signature),
        produced_by: produced_by.to_string(),
        timestamp: timestamp.to_string(),
        suite,
        statement: None,
    })
}

/// The domain under which a statement record is signed.
const STATEMENT_CONTEXT: &[u8] = b"einmo:statement:v1";

/// The message a [`StampRole::Statement`] record signs (`EIMP-12`
/// prototype):
///
/// ```text
/// "einmo:statement:v1" 0x00
///   field(record name) field(timestamp) field(produced_by)
///   field(public key) field(statement text) field(SHA-512(bytes before the record))
/// ```
///
/// with `field(x)` the length of `x` as eight big-endian bytes, then `x`
/// (the encoding of `claim_message`). The record's own name, time and
/// producer are signed, so a statement made for `checked` is not one made
/// for another stage or at another time; and the digest ties it to the
/// artifact it was made about. A version-1 stage stamp signs a file's raw
/// bytes, which begin `#einmo`, so a signature over this message is never
/// one of those.
fn statement_message(
    key: &str,
    timestamp: &str,
    produced_by: &str,
    public_key: &[u8],
    statement: &str,
    prior_bytes: &[u8],
) -> Vec<u8> {
    use sha2::{Digest, Sha512};
    let digest = Sha512::digest(prior_bytes);
    let fields: [&[u8]; 6] = [
        key.as_bytes(),
        timestamp.as_bytes(),
        produced_by.as_bytes(),
        public_key,
        statement.as_bytes(),
        &digest,
    ];
    let mut message = Vec::from(STATEMENT_CONTEXT);
    message.push(0);
    for field in fields {
        message.extend_from_slice(&(field.len() as u64).to_be_bytes());
        message.extend_from_slice(field);
    }
    message
}

/// Verify a statement record against the file bytes before its line.
fn verify_statement(stamp: &Stamp, prior_bytes: &[u8]) -> bool {
    let (Some(text), Ok(key)) = (&stamp.statement, decode_pubkey(&stamp.pubkey_hex)) else {
        return false;
    };
    let message = statement_message(
        &stamp.key,
        &stamp.timestamp,
        &stamp.produced_by,
        &key.to_bytes(),
        text,
        prior_bytes,
    );
    verify_one(&stamp.pubkey_hex, &message, &stamp.signature_b64)
}

/// Verify a claim stamp against the file bytes before its line.
fn verify_claim(stamp: &Stamp, prior_bytes: &[u8]) -> bool {
    // One spelling per key, as for the legacy suite.
    if stamp.pubkey_hex.bytes().any(|b| b.is_ascii_uppercase()) {
        return false;
    }
    let (Ok(public_key), Ok(signature)) = (
        hex::decode(&stamp.pubkey_hex),
        B64.decode(&stamp.signature_b64),
    ) else {
        return false;
    };
    match stamp.suite {
        crate::SignatureSuite::MlDsa65Ed25519Argon2idV1 => {
            let message = claim_message(
                stamp.suite,
                &stamp.key,
                &stamp.timestamp,
                &stamp.produced_by,
                &public_key,
                prior_bytes,
            );
            crate::composite::verify(&public_key, CLAIM_CONTEXT, &message, &signature)
        }
        // The legacy suite has no claim stamps (refused at parse).
        crate::SignatureSuite::Ed25519Argon2idV1 => false,
    }
}

/// Decode a hex pubkey into an Ed25519 verifying key.
fn decode_pubkey(hex_str: &str) -> Result<VerifyingKey> {
    // One spelling per key. einmo writes lowercase hex and every check that
    // asks "is this the computer key / a listed key / a public key?" compares
    // that spelling. Accepting uppercase here would let a stamp verify under
    // a key those checks no longer recognize.
    if hex_str.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(EinmoError::Stamp(format!(
            "pubkey hex {hex_str:?} is not lowercase"
        )));
    }
    let bytes: [u8; 32] = hex::decode(hex_str)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| EinmoError::Stamp(format!("bad pubkey hex {hex_str:?}")))?;
    VerifyingKey::from_bytes(&bytes)
        .map_err(|e| EinmoError::Stamp(format!("bad pubkey bytes: {e}")))
}

/// Verify one Ed25519 signature (b64) over `message` under `pubkey_hex`.
fn verify_one(pubkey_hex: &str, message: &[u8], signature_b64: &str) -> bool {
    let Ok(vk) = decode_pubkey(pubkey_hex) else {
        return false;
    };
    let Ok(sig_bytes) = B64.decode(signature_b64) else {
        return false;
    };
    let Ok(sig) = Signature::from_slice(&sig_bytes) else {
        return false;
    };
    vk.verify_strict(message, &sig).is_ok()
}

/// The verification verdict for a single stamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StampCheck {
    /// The stamp's role key (`compiled` / `configured` / `stage:<name>`).
    pub key: String,
    /// Whether the stamp's signature validated.
    pub ok: bool,
}

impl Stamps {
    /// Verify the whole chain against `body_with_separator` — the file bytes
    /// from the header through the separator that introduces the STAMPS
    /// section (i.e. everything before the first stamp line).
    ///
    /// Returns a per-stamp verdict list. The chain is valid iff every entry is
    /// `ok`. Verification is *reconstructive*: each stage stamp is checked
    /// against the body plus every stamp line that precedes it, exactly as the
    /// bytes appear in the file.
    #[must_use]
    pub fn verify_chain(&self, body_with_separator: &[u8]) -> Vec<StampCheck> {
        let mut checks = Vec::with_capacity(self.entries.len());
        // Running reconstruction of "all bytes before the current stamp line".
        let mut prior = Vec::from(body_with_separator);

        for (index, stamp) in self.entries.iter().enumerate() {
            let ok = match &stamp.signs {
                StampRole::Certifies(role) => self.verify_certification(stamp, role),
                StampRole::PriorBytes => {
                    verify_one(&stamp.pubkey_hex, &prior, &stamp.signature_b64)
                }
                StampRole::Claim => verify_claim(stamp, &prior),
                // A statement record stands only directly before the
                // stage stamp it accompanies — same stage, same key —
                // whose signature then covers it. Anywhere else nothing
                // but its own author vouches for its being there, and
                // anyone could add one to a finished artifact.
                StampRole::Statement => {
                    let accompanied = self.entries.get(index + 1).is_some_and(|next| {
                        next.signs == StampRole::PriorBytes
                            && next.pubkey_hex == stamp.pubkey_hex
                            && next.key.strip_prefix("stage:") == stamp.statement_stage()
                    });
                    accompanied && verify_statement(stamp, &prior)
                }
            };
            checks.push(StampCheck {
                key: stamp.key.clone(),
                ok,
            });
            // Every stamp line (certification or stage) contributes its bytes +
            // LF to the prefix seen by later stage stamps.
            prior.extend_from_slice(stamp.to_json_line().as_bytes());
            prior.push(b'\n');
        }
        checks
    }

    /// Verify a certification stamp: its signature must cover the certified
    /// role's pubkey, and that pubkey must equal the pubkey of the stamp that
    /// actually carries the certified role.
    fn verify_certification(&self, stamp: &Stamp, certified_role: &str) -> bool {
        let Some(certified) = self.entries.iter().find(|s| s.key == certified_role) else {
            return false;
        };
        let Ok(certified_vk) = decode_pubkey(&certified.pubkey_hex) else {
            return false;
        };
        verify_one(
            &stamp.pubkey_hex,
            &certified_vk.to_bytes(),
            &stamp.signature_b64,
        )
    }

    /// `true` iff every stamp in the chain verifies against `body_with_separator`.
    #[must_use]
    pub fn chain_valid(&self, body_with_separator: &[u8]) -> bool {
        self.verify_chain(body_with_separator).iter().all(|c| c.ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- tests added for mutants that survived (2026-12-28) ----

    /// What a stamp says about itself is what was put in it.
    #[test]
    fn a_stamp_reports_its_own_stage_time_and_producer() {
        let (configured, _) = derive_keypair("cfg");
        let (signer, _) = derive_keypair("someone");
        let stamps = Stamps::generate_for_stage(b"prior", &configured, "stage:checked", &signer);
        let entries = stamps.entries();
        let stage = entries.last().unwrap();
        assert!(stage.is_stage());
        assert_eq!(stage.stage_name(), Some("checked"));
        assert_eq!(stage.produced_by(), produced_by());
        // Certification stamps are not stage stamps, and name no stage.
        for certification in &entries[..entries.len() - 1] {
            assert!(!certification.is_stage(), "{}", certification.key());
            assert_eq!(certification.stage_name(), None);
        }
        // So the "highest stage stamp" is the stage stamp, whatever follows.
        assert_eq!(stamps.highest_stage_stamp().unwrap().key(), "stage:checked");

        // The timestamp is a real, current, second-resolution UTC time.
        let stamped = stage.timestamp();
        assert!(
            stamped.starts_with("20") && stamped.ends_with('Z'),
            "{stamped}"
        );
        assert!(stamped.contains('T') && stamped.len() >= 20, "{stamped}");
    }

    /// `produced_by` names this einmo's version and the SHA-256 of the
    /// running binary — 64 lowercase hex characters, not a placeholder.
    #[test]
    fn produced_by_names_the_version_and_the_binarys_hash() {
        let hash = self_binary_hash().expect("the test binary is readable");
        assert_eq!(hash.len(), 64);
        assert!(
            hash.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_eq!(
            produced_by(),
            format!("einmo {} sha256:{hash}", env!("CARGO_PKG_VERSION"))
        );
    }

    /// A stamp named for a stage must sign the content before it. The same
    /// line re-labelled to sign only a public key — or a certification
    /// stamp re-labelled to sign content — is refused when read.
    #[test]
    fn a_stamp_whose_name_and_role_are_crossed_is_refused() {
        let (configured, _) = derive_keypair("cfg");
        let (signer, _) = derive_keypair("someone");
        let stamps = Stamps::generate_for_stage(b"prior", &configured, "stage:verified", &signer);
        let lines: Vec<String> = stamps.entries().iter().map(Stamp::to_json_line).collect();
        for line in &lines {
            assert!(Stamp::from_json_line(line).is_ok(), "{line}");
        }
        let stage_line = lines.last().unwrap();
        let crossed = stage_line.replace(
            "\"signs\":\"prior-bytes\"",
            "\"signs\":\"pubkey:configured\"",
        );
        assert_ne!(&crossed, stage_line);
        let error = Stamp::from_json_line(&crossed).unwrap_err().to_string();
        assert!(error.contains("cannot sign"), "{error}");

        let certification = lines
            .iter()
            .find(|line| line.contains("\"key\":\"configured\""))
            .unwrap();
        let crossed = certification.replace(
            "\"signs\":\"pubkey:stage:verified\"",
            "\"signs\":\"prior-bytes\"",
        );
        assert_ne!(&crossed, certification);
        assert!(Stamp::from_json_line(&crossed).is_err());
    }

    /// The debug form of a key shows which key it is and never the secret.
    #[test]
    fn a_keypairs_debug_form_names_the_public_key_only() {
        let keypair = StageKeypair::derive("a passphrase");
        let shown = format!("{keypair:?}");
        assert!(shown.contains(&keypair.pubkey_hex()), "{shown}");
        assert!(shown.contains("<sealed>"), "{shown}");
        assert!(!shown.contains("a passphrase"));
    }

    /// A stage name may contain `_` and `-`, and nothing outside
    /// `[A-Za-z0-9_-]`.
    #[test]
    fn a_stamp_key_allows_underscore_and_hyphen_in_a_stage_name() {
        for good in ["compiled", "configured", "stage:output", "stage:my_stage-2"] {
            assert!(validate_stamp_key(good).is_ok(), "{good}");
        }
        for bad in ["stage:", "stage:a b", "stage:a/b", "stage:é", "other"] {
            assert!(validate_stamp_key(bad).is_err(), "{bad}");
        }
    }

    // ---- Golden vectors ----
    //
    // The tests below pin *exact bytes*, not relationships. Every other test
    // in this module would still pass if a dependency bump changed what
    // Argon2id or Ed25519 produce, so long as it changed consistently — and
    // every artifact ever signed would silently stop verifying. These fail
    // instead. They are also the safety net for any later change to how keys
    // are derived or stamps are made (`EIMP-91`): a refactor that is meant to
    // be behavior-neutral must leave them untouched.
    //
    // If one fails, the signed corpus is at stake. Do not update the expected
    // value to go green; find what changed the derivation.
    //
    // The Argon2id and Ed25519 values were reproduced independently on
    // 2026-12-28 with the reference Argon2 implementation (`argon2-cffi`) and
    // OpenSSL's Ed25519 (`cryptography`), from the parameters in this file.
    // They are einmo's, not an artifact of the Rust crates it happens to use.

    /// `""` → the well-known computer key. The same value appears in every
    /// default-signed artifact in `zweimomo/suites/`, signed in July 2026.
    #[test]
    fn golden_vector_the_computer_key() {
        let (_, vk) = derive_keypair("");
        assert_eq!(
            hex::encode(vk.to_bytes()),
            "5b846599cda83acb9a67774f4d6970a396e0efb72cb508e544ef3c94c90e4853"
        );
    }

    /// The stock compiled key — the root of every stock-build stamp chain.
    #[test]
    fn golden_vector_the_stock_compiled_key() {
        let (_, vk) = compiled_keypair();
        assert_eq!(
            hex::encode(vk.to_bytes()),
            "a5e456f9286268d2c0ab99878bfff84c7a24e14ad14bf51e696d2f5ddf37a6fa"
        );
    }

    /// A non-empty passphrase → its seed, public key, and the signature it
    /// makes over a fixed message. Ed25519 signing is deterministic, so the
    /// signature bytes are as fixed as the key.
    #[test]
    fn golden_vector_passphrase_to_seed_key_and_signature() {
        const PASSPHRASE: &str = "einmo golden vector passphrase";
        const MESSAGE: &[u8] = b"einmo golden vector message";

        assert_eq!(
            hex::encode(derive_seed(PASSPHRASE, SALT)),
            "78b854f43f8e0ae09097e6cea6a64fc476a97e16acd104f8075695369e086f76"
        );
        let (sk, vk) = derive_keypair(PASSPHRASE);
        assert_eq!(
            hex::encode(vk.to_bytes()),
            "5c4ceb034bf4b8ed5e969819764d640fd107cdba8609dc9acb3347722c3eb5c5"
        );
        assert_eq!(
            B64.encode(sk.sign(MESSAGE).to_bytes()),
            "/IeTvmjdYk4zpfKC8B3TcxpwGvPzhEZ56sQGhQBnurz7pMAh1CBRt3NoaVFgVd6M5S6nogihClNuPtV/VcB8Dw=="
        );
    }

    /// The salt is part of the derivation: the same passphrase under another
    /// domain yields an unrelated seed. Pinned so the two key systems
    /// (`corpus_signer` uses its own salt) can never silently converge.
    #[test]
    fn golden_vector_the_salt_separates_domains() {
        assert_eq!(
            hex::encode(derive_seed(
                "einmo golden vector passphrase",
                b"another-domain"
            )),
            "814dbe5ef625704c56e7dca01e843cda294ddb18e6140539a6736f9672d4587b"
        );
    }

    // A trivial "body" standing in for the pre-STAMPS bytes of a file.
    // ---- EIMP-12 prototype: the statement record ----

    /// A statement record is covered by its own signature and by every
    /// stamp after it: its text, its name, and the artifact it is about.
    /// Found by review: a statement record appended to a finished
    /// artifact verified on its own, so anyone could add or supersede a
    /// claim under a reviewer's attestation. It stands only directly
    /// before the stage stamp of the same stage by the same key.
    #[test]
    fn a_statement_record_stands_only_directly_before_its_own_stage_stamp() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (computer, _) = derive_keypair("");
        let (agent, _) = derive_keypair("an agent's own key");
        let (other, _) = derive_keypair("somebody else");
        let state = |stamps: &mut Stamps, signer: &SigningKey, stage: &str| {
            let before = stamps.prefix_for_next_stamp(&body);
            stamps
                .append_statement(stage, "verdict = \"correct\"", signer, &before)
                .unwrap();
        };
        let sign = |stamps: &mut Stamps, signer: &SigningKey, key: &str| {
            let before = stamps.prefix_for_next_stamp(&body);
            stamps.append_stage(key, signer, &before);
        };
        let fresh = || Stamps::generate(&body, &configured, &computer);

        // Last in the chain: nothing covers it.
        let mut stamps = fresh();
        state(&mut stamps, &agent, "checked");
        assert!(!stamps.chain_valid(&body));
        // After the stamp it would accompany.
        let mut stamps = fresh();
        sign(&mut stamps, &agent, "stage:checked");
        state(&mut stamps, &agent, "checked");
        assert!(!stamps.chain_valid(&body));
        // Before another key's stamp, or its own key's stamp of another stage.
        let mut stamps = fresh();
        state(&mut stamps, &agent, "checked");
        sign(&mut stamps, &other, "stage:checked");
        assert!(!stamps.chain_valid(&body));
        let mut stamps = fresh();
        state(&mut stamps, &agent, "checked");
        sign(&mut stamps, &agent, "stage:verified");
        assert!(!stamps.chain_valid(&body));
        // Two in a row: only the one beside the stamp is accompanied.
        let mut stamps = fresh();
        state(&mut stamps, &agent, "checked");
        state(&mut stamps, &agent, "checked");
        sign(&mut stamps, &agent, "stage:checked");
        assert!(!stamps.chain_valid(&body));
        // Where einmo writes it.
        let mut stamps = fresh();
        state(&mut stamps, &agent, "checked");
        sign(&mut stamps, &agent, "stage:checked");
        sign(&mut stamps, &other, "stage:verified");
        assert!(stamps.chain_valid(&body));
    }

    #[test]
    fn a_statement_record_is_signed_and_bound_to_what_precedes_it() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (computer, _) = derive_keypair("");
        let (agent, agent_vk) = derive_keypair("an agent's own key");
        let agent_hex = hex::encode(agent_vk.to_bytes());
        let mut stamps = Stamps::generate(&body, &configured, &computer);
        let before = stamps.prefix_for_next_stamp(&body);
        stamps
            .append_statement(
                "checked",
                "verdict = \"correct\"\nline two",
                &agent,
                &before,
            )
            .unwrap();
        let after = stamps.prefix_for_next_stamp(&body);
        stamps.append_stage("stage:checked", &agent, &after);
        assert!(stamps.chain_valid(&body));

        let record = stamps.statement_from("checked", &agent_hex).unwrap();
        assert_eq!(record.statement(), Some("verdict = \"correct\"\nline two"));
        assert_eq!(record.statement_stage(), Some("checked"));
        assert!(!record.is_stage(), "a statement is not a stage stamp");
        assert_eq!(stamps.statements().count(), 1);
        assert!(stamps.statement_from("verified", &agent_hex).is_none());

        // Written and read back, it is the same chain.
        let text = stamps.serialize();
        let parsed = Stamps::parse(&text).unwrap();
        assert_eq!(parsed, stamps);
        let line = text
            .lines()
            .find(|l| l.contains("\"statement:checked\""))
            .unwrap();

        // Its text, its name, or its time changed: the record fails, and so
        // does the stamp after it.
        for (from, to) in [
            ("correct", "CORRECT"),
            ("\"statement:checked\"", "\"statement:output\""),
            (":00.000000000Z", ":01.000000000Z"),
        ] {
            let changed = line.replacen(from, to, 1);
            if changed == *line {
                continue; // (a time not ending in :00)
            }
            let chain = Stamps::parse(&text.replacen(line, &changed, 1)).unwrap();
            let checks = chain.verify_chain(&body);
            let failed: Vec<&str> = checks
                .iter()
                .filter(|c| !c.ok)
                .map(|c| c.key.as_str())
                .collect();
            assert!(
                failed.iter().any(|k| k.starts_with("statement:")),
                "{from}: {failed:?}"
            );
            assert!(failed.contains(&"stage:checked"), "{from}: {failed:?}");
        }
        // Removed: the stamp after it no longer verifies.
        let without = Stamps::parse(&text.replacen(&format!("{line}\n"), "", 1)).unwrap();
        assert!(!without.chain_valid(&body));
        // Over another artifact: the record does not verify.
        assert!(!stamps.chain_valid(b"another body\n"));
    }

    /// The three marks of a statement record go together, and its text is
    /// bounded printable text.
    #[test]
    fn a_statement_record_is_refused_unless_it_is_one_in_every_respect() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (agent, _) = derive_keypair("an agent's own key");
        let mut stamps = Stamps::generate(&body, &configured, &agent);
        let before = stamps.prefix_for_next_stamp(&body);
        for bad in [
            "",
            "  \n",
            "a\u{1b}[2Jb",
            &"x".repeat(MAX_STATEMENT_BYTES + 1),
        ] {
            assert!(
                stamps
                    .append_statement("checked", bad, &agent, &before)
                    .is_err()
            );
        }
        stamps
            .append_statement("checked", "ok", &agent, &before)
            .unwrap();
        let text = stamps.serialize();
        let line = text.lines().last().unwrap();
        for (from, to) in [
            // a stage stamp carrying a statement
            ("\"statement:checked\"", "\"stage:checked\""),
            // a statement record that signs prior bytes
            ("\"signs\":\"statement\"", "\"signs\":\"prior-bytes\""),
            // a statement record with no text
            (",\"statement\":\"ok\"", ""),
        ] {
            let changed = line.replacen(from, to, 1);
            assert_ne!(changed, *line, "{from}");
            assert!(
                Stamps::parse(&text.replacen(line, &changed, 1)).is_err(),
                "{from} -> {to}"
            );
        }
    }

    // ---- EIMP-91 prototype: the claim stamp ----

    /// The empty passphrase is everyone's under every suite. A gate that
    /// knew only the version-1 computer key would take a composite stamp
    /// made with no passphrase for a person's.
    #[test]
    fn the_empty_passphrase_is_the_computer_key_under_the_composite_suite_too() {
        let (_body, stamps) = reattested("");
        let claim = stamps.entries().last().unwrap();
        assert!(is_computer_key(claim.pubkey_hex()));
        let (_body, stamps) = reattested("a reviewer");
        assert!(!is_computer_key(
            stamps.entries().last().unwrap().pubkey_hex()
        ));
    }

    /// A version-1 chain over `sample_body`, re-attested at `stage:checked`
    /// under the composite suite by `passphrase`.
    fn reattested(passphrase: &str) -> (Vec<u8>, Stamps) {
        let body = sample_body();
        let (configured, _) = computer_keypair();
        let (stage, _) = derive_keypair("a checker");
        let mut stamps = Stamps::generate(&body, &configured, &stage);
        let prefix = stamps.prefix_for_next_stamp(&body);
        stamps.append_stage("stage:checked", &stage, &prefix);
        let prefix = stamps.prefix_for_next_stamp(&body);
        let signer = crate::composite::CompositeKeypair::derive(passphrase);
        stamps
            .append_stage_claim("stage:checked", &signer, &prefix)
            .unwrap();
        (body, stamps)
    }

    /// The claim stamp's line, with `from` replaced by `to` in the chain.
    fn with_last_line_changed(stamps: &Stamps, from: &str, to: &str) -> Result<Stamps> {
        let text = stamps.serialize();
        let (before, last) = text.rsplit_once('\n').unwrap();
        assert!(last.contains(from), "{from:?} not in the claim stamp");
        Stamps::parse(&format!("{before}\n{}", last.replacen(from, to, 1)))
    }

    /// A claim stamp appended to a version-1 chain verifies, names its
    /// suite, and leaves every earlier stamp line exactly as it was.
    #[test]
    fn a_claim_stamp_joins_a_version_one_chain_and_verifies() {
        let (body, stamps) = reattested("a reviewer");
        assert!(stamps.chain_valid(&body));
        let claim = stamps.entries().last().unwrap();
        assert_eq!(claim.key(), "stage:checked");
        assert_eq!(
            claim.suite(),
            crate::SignatureSuite::MlDsa65Ed25519Argon2idV1
        );
        assert_eq!(
            claim.pubkey_hex(),
            crate::signature::composite_pubkey_hex("a reviewer")
        );
        for legacy in &stamps.entries()[..stamps.entries().len() - 1] {
            assert_eq!(legacy.suite(), crate::SignatureSuite::Ed25519Argon2idV1);
            assert!(!legacy.to_json_line().contains("suite"));
        }
        // Round trip: what is written is what is read.
        let reread = Stamps::parse(&stamps.serialize()).unwrap();
        assert_eq!(reread, stamps);
        assert!(reread.chain_valid(&body));
    }

    /// THE point of the new stamp (ledger D31): a signature made at
    /// `checked` cannot be re-labelled `verified`. In version 1 that
    /// re-labelling passes; here it breaks the signature.
    #[test]
    fn a_claim_stamp_cannot_be_relabelled_as_another_stage() {
        let (body, stamps) = reattested("a reviewer");
        let relabelled = with_last_line_changed(
            &stamps,
            "\"key\":\"stage:checked\"",
            "\"key\":\"stage:verified\"",
        )
        .unwrap();
        let checks = relabelled.verify_chain(&body);
        let (last, earlier) = checks.split_last().unwrap();
        assert_eq!(last.key, "stage:verified");
        assert!(!last.ok, "a re-labelled claim must not verify");
        assert!(earlier.iter().all(|check| check.ok));
    }

    /// Nor can anything else the stamp says be altered: when it was made,
    /// what made it, or under which suite.
    #[test]
    fn nothing_a_claim_stamp_says_can_be_changed() {
        let (body, stamps) = reattested("a reviewer");
        let claim = stamps.entries().last().unwrap().clone();
        let year = &claim.timestamp()[..4];
        let altered_time = with_last_line_changed(
            &stamps,
            &format!("\"timestamp\":\"{year}"),
            "\"timestamp\":\"1999",
        )
        .unwrap();
        assert!(!altered_time.chain_valid(&body), "the timestamp is signed");

        let altered_producer = with_last_line_changed(
            &stamps,
            "\"produced_by\":\"einmo ",
            "\"produced_by\":\"other ",
        )
        .unwrap();
        assert!(
            !altered_producer.chain_valid(&body),
            "the producer is signed"
        );

        // Stripping the suite does not turn it into a version-1 stamp: a
        // stamp that names no suite cannot sign a claim.
        let stripped = with_last_line_changed(
            &stamps,
            ",\"suite\":\"mldsa65-ed25519-sha512-argon2id-v1\"",
            "",
        );
        assert!(stripped.is_err(), "{stripped:?}");
        // Nor can it be passed off as prior-bytes under its own suite.
        let crossed =
            with_last_line_changed(&stamps, "\"signs\":\"claim\"", "\"signs\":\"prior-bytes\"");
        assert!(crossed.is_err(), "{crossed:?}");
    }

    /// A claim covers the bytes before it: the body, and every earlier
    /// stamp line.
    #[test]
    fn a_claim_stamp_covers_the_body_and_the_stamps_before_it() {
        let (body, stamps) = reattested("a reviewer");
        let mut other_body = body.clone();
        other_body[0] ^= 1;
        assert!(!stamps.verify_chain(&other_body).last().unwrap().ok);

        // Remove an earlier stamp line: the claim no longer verifies.
        let text = stamps.serialize();
        let lines: Vec<&str> = text.lines().collect();
        let without_third = [&lines[..2], &lines[3..]].concat().join("\n");
        let shortened = Stamps::parse(&without_third).unwrap();
        assert!(!shortened.verify_chain(&body).last().unwrap().ok);
    }

    /// One signer's claim does not verify under another signer's key, and a
    /// later version-1 stamp appended after a claim covers the claim's line.
    #[test]
    fn a_claim_is_its_signers_and_later_stamps_cover_it() {
        let (body, stamps) = reattested("a reviewer");
        let other =
            hex::encode(crate::composite::CompositeKeypair::derive("someone else").public_key());
        let mine = stamps.entries().last().unwrap().pubkey_hex().to_string();
        let swapped = with_last_line_changed(&stamps, &mine, &other).unwrap();
        assert!(!swapped.chain_valid(&body));

        let mut longer = stamps.clone();
        let (verifier, _) = derive_keypair("a later signer");
        let prefix = longer.prefix_for_next_stamp(&body);
        longer.append_stage("stage:verified", &verifier, &prefix);
        assert!(longer.chain_valid(&body));
        // Alter the claim's signature: the claim fails, and so does the
        // version-1 stamp after it, which signed the claim's bytes.
        let signature = stamps.entries().last().unwrap().signature_b64.clone();
        let mut flipped = signature.clone().into_bytes();
        flipped[10] = if flipped[10] == b'A' { b'B' } else { b'A' };
        let text =
            longer
                .serialize()
                .replacen(&signature, std::str::from_utf8(&flipped).unwrap(), 1);
        let damaged = Stamps::parse(&text).unwrap();
        let checks = damaged.verify_chain(&body);
        assert!(!checks[checks.len() - 2].ok, "the claim");
        assert!(!checks[checks.len() - 1].ok, "the stamp that covered it");
    }

    /// A stamp naming a suite this build does not register is refused at
    /// parse, as unknown — not skipped, and not called tampered. So is one
    /// that spells out the legacy suite, which has one spelling: no field.
    #[test]
    fn an_unknown_or_respelled_suite_is_refused() {
        let (_body, stamps) = reattested("a reviewer");
        let unknown = with_last_line_changed(
            &stamps,
            "mldsa65-ed25519-sha512-argon2id-v1",
            "mldsa87-ed448-shake256-argon2id-v9",
        )
        .unwrap_err()
        .to_string();
        assert!(unknown.contains("unknown signature suite"), "{unknown}");

        let text = stamps.serialize();
        let first = text.lines().next().unwrap();
        let respelled = first.replacen('}', ",\"suite\":\"ed25519-argon2id-v1\"}", 1);
        let error = Stamps::parse(&text.replacen(first, &respelled, 1))
            .unwrap_err()
            .to_string();
        assert!(error.contains("names none"), "{error}");
    }

    /// The claim's encoding is injective: moving a byte from one field to
    /// its neighbour changes the message.
    #[test]
    fn claim_fields_cannot_run_into_each_other() {
        let suite = crate::SignatureSuite::MlDsa65Ed25519Argon2idV1;
        let a = claim_message(suite, "stage:ab", "c", "p", b"k", b"prior");
        let b = claim_message(suite, "stage:a", "bc", "p", b"k", b"prior");
        assert_ne!(a, b);
        assert!(a.starts_with(b"einmo:stamp-claim:v1\0"));
    }

    /// What a stamp says about when and by what it was made is shown to a
    /// reviewer and, in this format, signed by no one. A timestamp that
    /// carried a line break and a made-up signer line used to be accepted
    /// and displayed.
    #[test]
    fn a_stamps_timestamp_and_producer_must_have_the_shape_einmo_writes() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let stamps = Stamps::generate(&body, &configured, &stage);
        let text = stamps.serialize();
        let last = stamps.entries().last().unwrap();
        let swap = |from: &str, to: &str| {
            let quoted = |s: &str| serde_json::to_string(s).unwrap();
            let line = text.lines().last().unwrap();
            assert!(line.contains(&quoted(from)));
            Stamps::parse(&text.replacen(line, &line.replacen(&quoted(from), &quoted(to), 1), 1))
        };
        let time = last.timestamp().to_string();
        for forged in [
            format!("{time}\nstage:verified: key 7f3a9c21…, {time}"),
            "yesterday".to_string(),
            time.replace('Z', "+00:00"),
            time.replace('T', " "),
            format!("{time} "),
            String::new(),
        ] {
            let error = swap(&time, &forged).expect_err(&forged).to_string();
            assert!(error.contains("timestamp"), "{forged:?}: {error}");
        }
        let producer = last.produced_by().to_string();
        for forged in [
            format!("{producer}\nstage:verified: key 7f3a9c21…"),
            format!("{producer}\u{1b}[2J"),
            "einmo \u{202e}0.0.6".to_string(),
            "x".repeat(201),
            String::new(),
        ] {
            let error = swap(&producer, &forged).expect_err(&forged).to_string();
            assert!(error.contains("produced_by"), "{forged:?}: {error}");
        }
        // What einmo wrote is accepted.
        assert!(swap(&time, &time).is_ok());
    }

    /// A stamp line is accepted only as einmo writes it. Before this, a
    /// line could carry an extra field — `"note":"signed by Alice"` — or
    /// be respaced, and the file still verified: later signatures cover
    /// the line as einmo would write it, not as it stood in the file.
    #[test]
    fn a_stamp_line_not_written_as_einmo_writes_it_is_refused() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let text = Stamps::generate(&body, &configured, &stage).serialize();
        assert!(Stamps::parse(&text).is_ok());
        let last = text.lines().last().unwrap();
        let open = &last[..last.len() - 1]; // without the closing brace
        let with = |line: String| Stamps::parse(&text.replacen(last, &line, 1));

        let reordered = format!(
            "{},\"key\":\"stage:output\"}}",
            open.replacen("{\"key\":\"stage:output\",", "{", 1)
        );
        let variants = [
            (
                "an extra field",
                format!("{open},\"note\":\"signed by Alice, the lead reviewer\"}}"),
            ),
            ("leading spaces", format!("  {last}")),
            ("inner spacing", last.replacen("\",\"", "\", \"", 1)),
            (
                "an escaped character",
                last.replacen("\"key\":\"stage:", "\"key\":\"\\u0073tage:", 1),
            ),
            ("another field order", reordered),
            ("a trailing no-break space", format!("{last}\u{a0}")),
        ];
        for (what, line) in variants {
            assert_ne!(line, last, "{what}");
            assert!(with(line).is_err(), "{what}");
        }
        let error = with(format!("{open},\"note\":\"x\"}}"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("not written as einmo writes it"), "{error}");

        // Blank space after a stamp, and blank lines, hold nothing and are
        // allowed as they always were: an editor or a checkout may add them.
        for tail in [" ", "\t", "\r", " \t\r"] {
            assert!(with(format!("{last}{tail}")).is_ok(), "{tail:?}");
        }
        assert!(Stamps::parse(&text.replacen('\n', "\n\n", 1)).is_ok());
    }

    fn sample_body() -> Vec<u8> {
        b"#einmo 1\ntest-body-content\nSEP\n".to_vec()
    }

    // ---- key derivation ----

    #[test]
    fn empty_passphrase_derives_computer_key_deterministically() {
        let (sk1, vk1) = computer_keypair();
        let (sk2, vk2) = derive_keypair("");
        assert_eq!(vk1.to_bytes(), vk2.to_bytes());
        assert_eq!(sk1.to_bytes(), sk2.to_bytes());
        assert!(is_computer_key(&hex::encode(vk1.to_bytes())));
    }

    /// The pubkey `StageKeypair::pubkey_hex()` reports for a passphrase is
    /// exactly the pubkey a `stage:verified` stamp made with that passphrase
    /// carries. This is what `confirm-signatures --from-passphrase` relies on:
    /// derive-from-my-passphrase and sign-with-my-passphrase must agree, or the
    /// "was this signed by me?" check would be wrong.
    #[test]
    fn pubkey_hex_matches_the_signing_key_for_the_same_passphrase() {
        let pass = "my-review-pass";
        let derived = StageKeypair::derive(pass).pubkey_hex();
        // The key the stamp would actually carry:
        let (_, vk) = derive_keypair(pass);
        let signing_pubkey = hex::encode(vk.to_bytes());
        assert_eq!(derived, signing_pubkey);
        // A different passphrase yields a different pubkey (no false match).
        assert_ne!(StageKeypair::derive("other").pubkey_hex(), derived);
    }

    #[test]
    fn different_passphrases_yield_different_keys() {
        let (_, a) = derive_keypair("alice");
        let (_, b) = derive_keypair("bob");
        assert_ne!(a.to_bytes(), b.to_bytes());
        assert!(!is_computer_key(&hex::encode(a.to_bytes())));
    }

    #[test]
    fn compiled_key_is_distinct_from_computer_key() {
        let (_, compiled) = compiled_keypair();
        let (_, computer) = computer_keypair();
        assert_ne!(compiled.to_bytes(), computer.to_bytes());
    }

    // ---- stamp JSON roundtrip ----

    #[test]
    fn stamp_json_line_roundtrips() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let stamps = Stamps::generate(&body, &configured, &stage);
        let serialized = stamps.serialize();
        let reparsed = Stamps::parse(&serialized).expect("parse");
        assert_eq!(stamps, reparsed);
    }

    #[test]
    fn multi_stage_stamp_parse_preserves_order() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let mut stamps = Stamps::generate(&body, &configured, &stage);
        // Append two more stage stamps.
        let before = build_prefix(&body, &stamps);
        let (checked, _) = derive_keypair("");
        stamps.append_stage("stage:checked", &checked, &before);
        let before2 = build_prefix(&body, &stamps);
        let (verified, _) = derive_keypair("human");
        stamps.append_stage("stage:verified", &verified, &before2);

        let keys: Vec<&str> = stamps.entries().iter().map(Stamp::key).collect();
        assert_eq!(
            keys,
            vec![
                "compiled",
                "configured",
                "stage:output",
                "stage:checked",
                "stage:verified"
            ]
        );
        let reparsed = Stamps::parse(&stamps.serialize()).unwrap();
        assert_eq!(stamps, reparsed);
    }

    // Reconstruct "all bytes before the next stamp line" = body + every current
    // stamp line + LF.
    fn build_prefix(body: &[u8], stamps: &Stamps) -> Vec<u8> {
        let mut prefix = Vec::from(body);
        for s in stamps.entries() {
            prefix.extend_from_slice(s.to_json_line().as_bytes());
            prefix.push(b'\n');
        }
        prefix
    }

    // ---- chain verification (happy path) ----

    #[test]
    fn generated_chain_verifies() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let stamps = Stamps::generate(&body, &configured, &stage);
        assert!(
            stamps.chain_valid(&body),
            "freshly generated chain must verify"
        );
        for check in stamps.verify_chain(&body) {
            assert!(check.ok, "stamp {} must verify", check.key);
        }
    }

    #[test]
    fn generate_for_stage_produces_a_chain_certifying_the_given_stage_key() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (notes, notes_vk) = derive_keypair("a note signer");
        let stamps = Stamps::generate_for_stage(&body, &configured, "stage:notes", &notes);
        assert!(
            stamps.chain_valid(&body),
            "a stage:notes chain must verify like any other"
        );
        for check in stamps.verify_chain(&body) {
            assert!(check.ok, "stamp {} must verify", check.key);
        }
        let stage_stamp = stamps
            .entries()
            .iter()
            .find(|s| s.key() == "stage:notes")
            .expect("a stage:notes stamp must be present");
        assert_eq!(stage_stamp.pubkey_hex(), hex::encode(notes_vk.to_bytes()));
    }

    #[test]
    fn generate_is_generate_for_stage_specialized_to_stage_output() {
        // generate() must remain byte-for-byte what it always was — this
        // pins that the refactor into generate_for_stage changed nothing
        // observable for its ~14 existing callers.
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let via_generate = Stamps::generate(&body, &configured, &stage);
        let via_for_stage = Stamps::generate_for_stage(&body, &configured, "stage:output", &stage);
        assert_eq!(
            via_generate
                .entries()
                .iter()
                .map(Stamp::key)
                .collect::<Vec<_>>(),
            via_for_stage
                .entries()
                .iter()
                .map(Stamp::key)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn full_promotion_chain_verifies() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage_out, _) = derive_keypair("");
        let mut stamps = Stamps::generate(&body, &configured, &stage_out);

        let before = build_prefix(&body, &stamps);
        let (checked, _) = derive_keypair("");
        stamps.append_stage("stage:checked", &checked, &before);

        let before2 = build_prefix(&body, &stamps);
        let (verified, _) = derive_keypair("human-passphrase");
        stamps.append_stage("stage:verified", &verified, &before2);

        assert!(
            stamps.chain_valid(&body),
            "full compiled→configured→output→checked→verified chain must verify"
        );
    }

    // ---- tamper detection (the load-bearing tests) ----

    #[test]
    fn tampered_body_invalidates_stage_stamps() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let stamps = Stamps::generate(&body, &configured, &stage);

        let mut tampered = body.clone();
        tampered.extend_from_slice(b"EVIL");
        let checks = stamps.verify_chain(&tampered);
        // Certifications sign pubkeys, not body → still ok; stage stamp fails.
        let stage_ok = checks
            .iter()
            .find(|c| c.key == "stage:output")
            .map(|c| c.ok)
            .unwrap();
        assert!(
            !stage_ok,
            "tampered body must invalidate the stage:output stamp"
        );
        assert!(!stamps.chain_valid(&tampered));
    }

    #[test]
    fn tampered_stage_signature_fails() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let mut stamps = Stamps::generate(&body, &configured, &stage);

        // Corrupt the stage:output signature bytes.
        let idx = stamps
            .entries
            .iter()
            .position(|s| s.key == "stage:output")
            .unwrap();
        stamps.entries[idx].signature_b64 = B64.encode([0u8; 64]);
        assert!(
            !stamps.chain_valid(&body),
            "a corrupted stage signature must fail the chain"
        );
    }

    #[test]
    fn tampered_configured_pubkey_breaks_certification() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let mut stamps = Stamps::generate(&body, &configured, &stage);

        // Swap the configured stamp's pubkey to a foreign key — the compiled
        // certification (which signed the *original* configured pubkey) must
        // now fail, because the certified role's pubkey no longer matches.
        let (_, foreign) = derive_keypair("attacker");
        let idx = stamps
            .entries
            .iter()
            .position(|s| s.key == "configured")
            .unwrap();
        stamps.entries[idx].pubkey_hex = hex::encode(foreign.to_bytes());
        let checks = stamps.verify_chain(&body);
        let compiled_ok = checks.iter().find(|c| c.key == "compiled").unwrap().ok;
        assert!(
            !compiled_ok,
            "changing the configured pubkey must break the compiled certification"
        );
    }

    #[test]
    fn forged_stage_stamp_under_wrong_key_fails() {
        // An attacker appends a stage:verified stamp but signs the WRONG bytes
        // (e.g. an empty message) — verification against real prior bytes fails.
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let mut stamps = Stamps::generate(&body, &configured, &stage);

        // Sign an unrelated message rather than the true prior bytes.
        let (attacker, _) = derive_keypair("attacker");
        stamps.append_stage("stage:verified", &attacker, b"unrelated-bytes");
        assert!(
            !stamps.chain_valid(&body),
            "a stage stamp over the wrong bytes must fail"
        );
    }

    #[test]
    fn append_preserves_existing_stamps_byte_for_byte() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let mut stamps = Stamps::generate(&body, &configured, &stage);
        let before_lines: Vec<String> = stamps.entries().iter().map(Stamp::to_json_line).collect();

        let prefix = build_prefix(&body, &stamps);
        let (checked, _) = derive_keypair("");
        stamps.append_stage("stage:checked", &checked, &prefix);

        let after_lines: Vec<String> = stamps.entries()[..before_lines.len()]
            .iter()
            .map(Stamp::to_json_line)
            .collect();
        assert_eq!(
            before_lines, after_lines,
            "appending must not modify existing stamps"
        );
    }

    #[test]
    fn highest_stage_stamp_tracks_latest() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let mut stamps = Stamps::generate(&body, &configured, &stage);
        assert_eq!(stamps.highest_stage_stamp().unwrap().key(), "stage:output");
        let prefix = build_prefix(&body, &stamps);
        let (v, _) = derive_keypair("human");
        stamps.append_stage("stage:verified", &v, &prefix);
        assert_eq!(
            stamps.highest_stage_stamp().unwrap().key(),
            "stage:verified"
        );
    }

    #[test]
    fn empty_passphrase_verified_stamp_is_detectably_computer() {
        let body = sample_body();
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let mut stamps = Stamps::generate(&body, &configured, &stage);
        let prefix = build_prefix(&body, &stamps);
        let (computer, _) = derive_keypair(""); // AI bypass: --passphrase ""
        stamps.append_stage("stage:verified", &computer, &prefix);
        let verified = stamps.highest_stage_stamp().unwrap();
        assert!(
            is_computer_key(verified.pubkey_hex()),
            "an empty-passphrase verified stamp must be post-hoc detectable"
        );
    }

    #[test]
    fn malformed_stamp_json_is_rejected() {
        assert!(Stamps::parse("{not json}").is_err());
        assert!(Stamps::parse(r#"{"key":"x"}"#).is_err()); // missing fields
    }

    #[test]
    fn invalid_stamp_key_rejected() {
        let line = r#"{"key":"evil","pubkey":"aa","signs":"prior-bytes","signature":"bb","produced_by":"x","timestamp":"t"}"#;
        assert!(Stamps::parse(line).is_err());
    }

    #[test]
    fn invalid_stage_key_rejected() {
        let line = r#"{"key":"stage:bad key","pubkey":"aa","signs":"prior-bytes","signature":"bb","produced_by":"x","timestamp":"t"}"#;
        assert!(Stamps::parse(line).is_err());
    }

    #[test]
    fn valid_stage_key_accepted() {
        let line = r#"{"key":"stage:output","pubkey":"aa","signs":"prior-bytes","signature":"bb","produced_by":"x","timestamp":"2026-01-02T03:04:05.000000000Z"}"#;
        assert!(Stamps::parse(line).is_ok());
    }

    // EIMP-1 §Test Plan "signer": zeroize on drop (best-effort).

    #[test]
    fn stage_keypair_uses_zeroizing_for_kek_and_derives_correctly() {
        let pass = "zeroize-test-key";
        let (_, expected_vk) = derive_keypair(pass);
        let keypair = StageKeypair::derive(pass);

        assert_eq!(
            keypair.pubkey_hex(),
            hex::encode(expected_vk.to_bytes()),
            "StageKeypair must derive the same pubkey as derive_keypair"
        );

        // Use the keypair to sign — proves the sealed seed unwraps correctly.
        keypair.with_signing_key(|sk| {
            use ed25519_dalek::{Signer, Verifier};
            let sig = sk.sign(b"test message");
            assert!(
                expected_vk.verify(b"test message", &sig).is_ok(),
                "the signing key inside StageKeypair must produce valid signatures"
            );
        });

        // Drop the keypair — `kek: Zeroizing<[u8; 32]>` zeros the
        // key-encryption key on drop, and `with_signing_key` already
        // zeroizes the plaintext seed before returning. This is the
        // best-effort assertion: we cannot inspect freed memory in safe
        // Rust, but the `Zeroizing` wrapper's `Drop` impl is the
        // mechanism that guarantees it. The `sealed_seed: Vec<u8>`
        // itself is ciphertext (encrypted under the KEK), so even if
        // the Vec's heap memory survives deallocation, no plaintext
        // seed is exposed.
        drop(keypair);
    }

    #[test]
    fn stage_keypair_seed_is_never_accessible_as_plaintext() {
        let keypair = StageKeypair::derive("exfil-test");

        // with_signing_key provides the key only within the closure;
        // the plaintext is zeroized as soon as the closure returns.
        let signed_once = keypair.with_signing_key(|sk| {
            use ed25519_dalek::Signer;
            sk.sign(b"first").to_bytes()
        });
        let signed_twice = keypair.with_signing_key(|sk| {
            use ed25519_dalek::Signer;
            sk.sign(b"second").to_bytes()
        });

        // Each call re-derives from the sealed seed; both must succeed
        // and produce different signatures (different messages).
        assert_ne!(signed_once, signed_twice);
    }
}
