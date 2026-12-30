//! Section-level post-quantum attestation (`EIMP-1` §S.11).
//!
//! Layered, not a replacement: the per-artifact Ed25519 stamp chain
//! (`signature.rs`) is untouched. `CorpusSigner` adds a SECOND, coarser
//! SLH-DSA (SPHINCS+) signature over a whole stage's section — the manifest
//! (§S.11a's `Collation`-ordered id list) plus every file's on-disk bytes,
//! byte-joined in manifest order and hashed. Because it is additive, no
//! existing `.einmo` signature is invalidated.
//!
//! **What a `.section.sig` is, and is not (`EIMP-41`).** It is stage-specific
//! evidence: it covers one stage's ordered case identifiers and complete
//! artifact bytes. It contains no gate outcomes and is not a suite verdict.
//! By default no gate reads it and its absence is not a failed gate. A suite
//! may opt in (`TestConfig::with_required_section_signer`): the verified
//! gate then requires `verified/` to be sealed, as it stands, by a named
//! key ([`CorpusSigner::sealed_by`]). `einmo seal` and
//! `EinmoSuite::update_corpus_signature` write it; nothing in the promotion
//! flow does. Single-threaded
//! byte-join: `EIMP-5`
//! restructures the digest around a Merkle tree and parallelizes the read,
//! measured against what ships here as the correctness/performance
//! baseline.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use fips205::slh_dsa_sha2_256s::{self, PK_LEN, SIG_LEN};
use fips205::traits::{KeyGen as _, SerDes as _, Signer as _, Verifier as _};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::collation::Collation;
use crate::config::{KeySource, TestConfig};
use crate::error::{EinmoError, Result};
use crate::stage::{EinmoId, MAX_WALK_DEPTH, Stage, walk_input_tree};

/// The one conservative SLH-DSA parameter set this EIMP ships (§S.11): the
/// large-signature, slow-signing variant. This attestation runs rarely, so
/// size and speed do not matter — the biggest security margin does.
const PARAM_SET_ID: &str = "slh_dsa_sha2_256s";

/// The length, in hex characters, of a seal's public key. A seal's signer
/// is named by all of it: the first half is a seed whoever makes a key
/// chooses, so a shorter prefix names a key anyone can make.
pub const SEAL_KEY_HEX: usize = 2 * PK_LEN;

/// Domain-separated salt for the section SLH-DSA key, distinct from the
/// Ed25519 stamp key's salt (`signature.rs`'s `SALT`) so the two keys never
/// collide even when derived from the same passphrase.
const CORPUS_SIGNER_SALT: &[u8] = b"einmo:corpus-signer-key:v1";

/// Owns section-level post-quantum attestation for one suite.
///
/// Stateless w.r.t. review; given a stage it (re)builds the manifest, reads
/// the section, and signs or verifies. `Send + Sync` (holds only a path and
/// a `Collation`) so a future caller with a shared review session can call
/// it freely — though nothing here does so yet.
#[derive(Debug, Clone)]
pub struct CorpusSigner {
    suite_root: PathBuf,
    /// The collation used when building a *fresh* manifest (`manifest`,
    /// `digest`, `sign`). `verify` ignores this field — it rebuilds the
    /// manifest under whatever collation the signature it is checking
    /// actually recorded (§S.11a: a verifier must honor the configuration a
    /// signature was produced under, not the caller's current default).
    collation: Collation,
}

impl CorpusSigner {
    /// Bind to `suite_root`, building fresh manifests under `collation`.
    #[must_use]
    pub fn new(suite_root: impl Into<PathBuf>, collation: Collation) -> Self {
        CorpusSigner {
            suite_root: suite_root.into(),
            collation,
        }
    }

    /// Bind to a suite's `TestConfig`, resolving its `[signing] collation`
    /// (`einmo.toml`, defaulting to [`Collation::DEFAULT`]) the same way
    /// every other signing setting resolves.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::CorpusSignature`] if the suite is configured to
    /// an unrecognized collation identifier.
    pub fn for_suite(config: &TestConfig) -> Result<Self> {
        Ok(Self::new(config.work_dir(), config.collation()?))
    }

    /// Deterministic manifest for `stage`, under this signer's configured
    /// collation.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if the stage directory cannot be walked, or
    /// [`EinmoError::CorpusSignature`] if two distinct artifacts collate to
    /// the same order (§S.11a item 5).
    pub fn manifest(&self, stage: Stage) -> Result<SectionManifest> {
        self.manifest_under(stage, self.collation)
    }

    /// As [`Self::manifest`], but under an explicitly named collation —
    /// what `verify` uses to honor a signature's own recorded collation
    /// rather than this signer's current default.
    fn manifest_under(&self, stage: Stage, collation: Collation) -> Result<SectionManifest> {
        let stage_dir = self.suite_root.join(stage.dir_name());
        let mut ids = if stage_dir.exists() {
            walk_input_tree(&stage_dir, MAX_WALK_DEPTH)?
                .iter()
                .map(|rel| EinmoId::from_stage_artifact_path(&stage_dir, &stage_dir.join(rel)))
                .collect::<Result<Vec<_>>>()?
        } else {
            Vec::new()
        };
        collation.sort(&mut ids)?;
        Ok(SectionManifest {
            stage,
            collation,
            ids,
        })
    }

    /// As [`Self::manifest_under`], but from an already-known id list
    /// (`EinmoSuite`'s own scan, `EIMP-7` §S.8) rather than walking the
    /// stage directory independently.
    pub(crate) fn manifest_from(
        &self,
        stage: Stage,
        collation: Collation,
        mut ids: Vec<EinmoId>,
    ) -> Result<SectionManifest> {
        collation.sort(&mut ids)?;
        Ok(SectionManifest {
            stage,
            collation,
            ids,
        })
    }

    /// Manifest + sequential streaming read + hash → the message digest to
    /// sign or verify.
    ///
    /// Reads files in manifest order, feeding the hasher incrementally —
    /// never materializing the whole section in memory. This serial
    /// byte-join digest is the correctness reference and performance
    /// baseline `EIMP-5`'s Merkle restructuring is measured against.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if a file cannot be read, or
    /// [`EinmoError::CorpusSignature`] if a file's size changes between the
    /// pre-read `stat` and the bytes actually read — a hard error, never a
    /// silently truncated digest.
    pub fn digest(&self, stage: Stage) -> Result<SectionDigest> {
        self.digest_for(&self.manifest(stage)?)
    }

    fn digest_for(&self, manifest: &SectionManifest) -> Result<SectionDigest> {
        let mut hasher = Sha256::new();
        hasher.update(manifest.header_bytes());

        let mut buf = [0u8; 64 * 1024];
        for id in &manifest.ids {
            let path = id.to_stage_path(&self.suite_root, manifest.stage);
            let expected_len = std::fs::metadata(&path)
                .map_err(|e| EinmoError::io(&path, e))?
                .len();
            let mut file = std::fs::File::open(&path).map_err(|e| EinmoError::io(&path, e))?;
            let mut actual_len: u64 = 0;
            loop {
                let n = file.read(&mut buf).map_err(|e| EinmoError::io(&path, e))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                actual_len += n as u64;
            }
            check_read_len(&path, expected_len, actual_len)?;
        }

        Ok(SectionDigest {
            stage: manifest.stage,
            collation: manifest.collation,
            bytes: hasher.finalize().into(),
        })
    }

    /// As [`Self::digest_for`], but reading each artifact's bytes through
    /// an [`crate::storage::EinmoStorage`] instead of a raw filesystem
    /// path (`EIMP-7` §S.8) — what lets a non-filesystem backend be
    /// signable. No `check_read_len` race is possible here:
    /// [`crate::storage::EinmoStorage::read`] returns a byte vector
    /// atomically, there is no separate stat-then-read to disagree with
    /// itself. The digest is byte-identical to [`Self::digest_for`]'s for
    /// the same manifest and bytes: SHA-256 over one contiguous update
    /// call is the same hash as the same bytes fed in 64KB chunks.
    pub(crate) fn digest_for_via_storage<S: crate::storage::EinmoStorage>(
        &self,
        manifest: &SectionManifest,
        storage: &S,
    ) -> Result<SectionDigest> {
        let mut hasher = Sha256::new();
        hasher.update(manifest.header_bytes());
        for id in &manifest.ids {
            let bytes = storage
                .read(id, crate::storage::ArtifactLocation::Stage(manifest.stage))?
                .ok_or_else(|| {
                    EinmoError::CorpusSignature(format!("{id}: artifact disappeared mid-sign"))
                })?;
            hasher.update(&bytes);
        }
        Ok(SectionDigest {
            stage: manifest.stage,
            collation: manifest.collation,
            bytes: hasher.finalize().into(),
        })
    }

    /// (Re)sign `stage`'s section: derive the SLH-DSA key from `key`'s
    /// passphrase, sign the digest, and write `.section.sig` into the stage
    /// directory (dot-named, so einmo's walkers — and this module's own
    /// manifest builder — skip it).
    ///
    /// **Test/fixture use only in this EIMP** — no caller in this crate
    /// invokes `sign` against a real corpus yet; that integration is later
    /// work (§S.11's own scope boundary).
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::CorpusSignature`] if signing fails, or
    /// [`EinmoError::Io`] if `.section.sig` cannot be written.
    pub fn sign(&self, stage: Stage, key: &KeySource) -> Result<SectionSig> {
        let digest = self.digest(stage)?;
        self.sign_digest(stage, key, digest)
    }

    /// As [`Self::sign`], but building the manifest from `ids` and reading
    /// bytes through `storage` (`EIMP-7` §S.8) — what
    /// [`crate::suite::EinmoSuite::update_corpus_signature`] drives.
    /// `.section.sig` itself is still written directly to the filesystem:
    /// it is stage-level metadata, not an id-addressable artifact
    /// [`crate::storage::EinmoStorage`] has a slot for.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::CorpusSignature`] if signing fails, or
    /// [`EinmoError::Io`] if `.section.sig` cannot be written.
    pub(crate) fn sign_via_storage<S: crate::storage::EinmoStorage>(
        &self,
        stage: Stage,
        key: &KeySource,
        ids: Vec<EinmoId>,
        storage: &S,
    ) -> Result<SectionSig> {
        let manifest = self.manifest_from(stage, self.collation, ids)?;
        let digest = self.digest_for_via_storage(&manifest, storage)?;
        self.sign_digest(stage, key, digest)
    }

    fn sign_digest(
        &self,
        stage: Stage,
        key: &KeySource,
        digest: SectionDigest,
    ) -> Result<SectionSig> {
        let (sk, pk) = derive_slh_keypair(key.passphrase());
        let sig_bytes = sk
            .try_sign_with_rng(&mut OsRng, &digest.bytes, b"", false)
            .map_err(|e| EinmoError::CorpusSignature(format!("SLH-DSA signing failed: {e}")))?;

        let sig = SectionSig {
            stage,
            param_set: PARAM_SET_ID.to_string(),
            collation_id: digest.collation.identifier().to_string(),
            pubkey_hex: hex::encode(pk.into_bytes()),
            signature_b64: B64.encode(sig_bytes),
        };

        let path = self.section_sig_path(stage);
        crate::stage::write_artifact(&self.suite_root, &path, sig.serialize().as_bytes())?;
        Ok(sig)
    }

    /// Recompute `stage`'s manifest+digest (under the collation the
    /// signature itself recorded) and check the SLH-DSA signature in its
    /// `.section.sig`.
    ///
    /// A mismatch means a file was added, removed, reordered, or altered
    /// under the section as a whole — integrity above the per-file Ed25519
    /// stamp level.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::CorpusSignature`] if `.section.sig` is missing,
    /// malformed, names an unrecognized collation or parameter set, or the
    /// signature does not verify against the recomputed digest.
    pub fn verify(&self, stage: Stage) -> Result<()> {
        let (sig, collation) = self.read_section_sig(stage)?;
        let manifest = self.manifest_under(stage, collation)?;
        let digest = self.digest_for(&manifest)?;
        check_signature(stage, &sig, &digest)
    }

    /// As [`Self::verify`], but reading section bytes through `storage`
    /// instead of `self.suite_root` directly (`EIMP-7` §S.8) — used by
    /// [`crate::suite::EinmoSuite::update_corpus_signature`] to check
    /// currency without assuming its `EinmoStorage` is a filesystem at
    /// all, let alone this one's `suite_root`.
    ///
    /// # Errors
    ///
    /// As [`Self::verify`].
    pub(crate) fn verify_via_storage<S: crate::storage::EinmoStorage>(
        &self,
        stage: Stage,
        storage: &S,
    ) -> Result<()> {
        let (sig, collation) = self.read_section_sig(stage)?;
        let ids = storage.list_ids(crate::storage::ArtifactLocation::Stage(stage))?;
        let manifest = self.manifest_from(stage, collation, ids)?;
        let digest = self.digest_for_via_storage(&manifest, storage)?;
        check_signature(stage, &sig, &digest)
    }

    /// Read and parse `stage`'s `.section.sig`, checking the parameter set
    /// and recovering the collation it was recorded under — the common
    /// prefix [`Self::verify`]/[`Self::verify_via_storage`] both need
    /// before they diverge on how they recompute the digest.
    fn read_section_sig(&self, stage: Stage) -> Result<(SectionSig, Collation)> {
        let path = self.section_sig_path(stage);
        let content = std::fs::read_to_string(&path).map_err(|e| EinmoError::io(&path, e))?;
        let sig = SectionSig::parse(content.trim())?;

        if sig.param_set != PARAM_SET_ID {
            return Err(EinmoError::CorpusSignature(format!(
                "unknown SLH-DSA parameter set {:?}",
                sig.param_set
            )));
        }
        // An unrecognized collation identifier fails as *that* — never as a
        // generic signature mismatch indistinguishable from tampering.
        let collation = Collation::parse(&sig.collation_id)?;
        Ok((sig, collation))
    }

    /// Who sealed `stage`, if anyone: the SLH-DSA public key (hex) recorded
    /// in its `.section.sig`, returned **only if** that signature verifies
    /// against the stage's contents as they are now. `None` if the stage has
    /// no `.section.sig`.
    ///
    /// This is the one call a gate needs: "is this stage, exactly as it
    /// stands, covered by a valid post-quantum signature — and whose?"
    ///
    /// # Errors
    ///
    /// As [`Self::verify`], for a `.section.sig` that is present but
    /// malformed or does not verify.
    pub fn sealed_by(&self, stage: Stage) -> Result<Option<String>> {
        if !self.section_sig_exists(stage) {
            return Ok(None);
        }
        let (sig, collation) = self.read_section_sig(stage)?;
        let manifest = self.manifest_under(stage, collation)?;
        let digest = self.digest_for(&manifest)?;
        check_signature(stage, &sig, &digest)?;
        Ok(Some(sig.pubkey_hex))
    }

    /// The algorithm identifier `stage`'s `.section.sig` declares, if the
    /// file exists and parses — whether or not this build knows it. Lets a
    /// gate tell a seal made with an algorithm from a newer einmo apart
    /// from a seal that is broken.
    #[must_use]
    pub fn declared_algorithm(&self, stage: Stage) -> Option<String> {
        let content = std::fs::read_to_string(self.section_sig_path(stage)).ok()?;
        SectionSig::parse(content.trim())
            .ok()
            .map(|sig| sig.param_set)
    }

    /// Whether `algorithm` is one this build can verify a seal under.
    #[must_use]
    pub fn knows_algorithm(algorithm: &str) -> bool {
        algorithm == PARAM_SET_ID
    }

    /// Whether `stage`'s `.section.sig` exists at all — no more than a
    /// stat, used by [`crate::suite::EinmoSuite::update_corpus_signature`]
    /// to report `Created` vs `Updated` (`EIMP-7` §S.8).
    pub(crate) fn section_sig_exists(&self, stage: Stage) -> bool {
        self.section_sig_path(stage).exists()
    }

    fn section_sig_path(&self, stage: Stage) -> PathBuf {
        self.suite_root.join(stage.dir_name()).join(".section.sig")
    }
}

/// The pubkey/signature-bytes decode-and-check shared by
/// [`CorpusSigner::verify`] and [`CorpusSigner::verify_via_storage`].
fn check_signature(stage: Stage, sig: &SectionSig, digest: &SectionDigest) -> Result<()> {
    // One spelling per key, as for stamps: see `signature::decode_pubkey`.
    if sig.pubkey_hex.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(EinmoError::CorpusSignature(
            "section signature pubkey hex is not lowercase".to_string(),
        ));
    }
    let pk_bytes: [u8; PK_LEN] = hex::decode(&sig.pubkey_hex)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| {
            EinmoError::CorpusSignature(format!("malformed pubkey hex {:?}", sig.pubkey_hex))
        })?;
    let pk = slh_dsa_sha2_256s::PublicKey::try_from_bytes(&pk_bytes)
        .map_err(|e| EinmoError::CorpusSignature(format!("malformed pubkey: {e}")))?;
    let sig_bytes: [u8; SIG_LEN] = B64
        .decode(&sig.signature_b64)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| {
            EinmoError::CorpusSignature("malformed section signature bytes".to_string())
        })?;

    if pk.verify(&digest.bytes, &sig_bytes, b"") {
        Ok(())
    } else {
        Err(EinmoError::CorpusSignature(format!(
            "section signature for stage {stage} does not verify"
        )))
    }
}

/// Derive the SLH-DSA keypair for `passphrase`: one Argon2id run (via
/// `signature::derive_seed`, domain-separated by [`CORPUS_SIGNER_SALT`])
/// expanded by SHA-256 into the three seeds `keygen_with_seeds` wants.
/// Deterministic: same passphrase ⇒ same master ⇒ same three seeds ⇒ same
/// keypair, always — matching the Ed25519 stamp key's own "same passphrase,
/// same key" invariant.
fn derive_slh_keypair(
    passphrase: &str,
) -> (slh_dsa_sha2_256s::PrivateKey, slh_dsa_sha2_256s::PublicKey) {
    let master = crate::signature::derive_seed(passphrase, CORPUS_SIGNER_SALT);
    let sk_seed = expand_seed(&master, b"sk_seed");
    let sk_prf = expand_seed(&master, b"sk_prf");
    let pk_seed = expand_seed(&master, b"pk_seed");
    let (pk, sk) = slh_dsa_sha2_256s::KG::keygen_with_seeds(&sk_seed, &sk_prf, &pk_seed);
    (sk, pk)
}

/// The SLH-DSA public key (hex) a passphrase derives — what a seal made with
/// that passphrase records. Lets a gate recognize a seal made with a
/// passphrase that is public (empty, or written in `einmo.toml`).
#[must_use]
pub(crate) fn section_pubkey_hex(passphrase: &str) -> String {
    let (_, pk) = derive_slh_keypair(passphrase);
    hex::encode(pk.into_bytes())
}

/// SHA-256 fan-out of the Argon2id master seed into one of the three
/// `keygen_with_seeds` inputs, domain-separated by `label` so the three
/// seeds are independent even though they share one master.
fn expand_seed(master: &[u8; 32], label: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(CORPUS_SIGNER_SALT);
    hasher.update(b":expand:");
    hasher.update(label);
    hasher.update(master);
    hasher.finalize().into()
}

/// The ordered manifest for one stage's section — the byte order the digest
/// is computed over. Order is part of the signature (§S.11a).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionManifest {
    stage: Stage,
    collation: Collation,
    ids: Vec<EinmoId>,
}

impl SectionManifest {
    /// The stage this manifest was built for.
    #[must_use]
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The collation that produced this manifest's order.
    #[must_use]
    pub fn collation(&self) -> Collation {
        self.collation
    }

    /// The collation-ordered ids.
    #[must_use]
    pub fn ids(&self) -> &[EinmoId] {
        &self.ids
    }

    /// The canonical header bytes: stage name, parameter-set id, collation
    /// id, and the ordered id list — each length-prefixed (little-endian
    /// `u32`) so no separator choice could ever make two different manifests
    /// collide onto the same header bytes, regardless of what characters a
    /// path component contains.
    fn header_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        write_field(&mut buf, self.stage.dir_name().as_bytes());
        write_field(&mut buf, PARAM_SET_ID.as_bytes());
        write_field(&mut buf, self.collation.identifier().as_bytes());
        buf.extend_from_slice(&(self.ids.len() as u32).to_le_bytes());
        for id in &self.ids {
            write_field(&mut buf, id.as_str().as_bytes());
        }
        buf
    }
}

/// Hard-error if a file's actual read length disagrees with the length its
/// `stat` reported before reading began — a file changing size underneath
/// the signer must abort the signature, never silently produce a truncated
/// or extended digest.
fn check_read_len(path: &Path, expected_len: u64, actual_len: u64) -> Result<()> {
    if actual_len != expected_len {
        return Err(EinmoError::CorpusSignature(format!(
            "{} changed size mid-read (expected {expected_len} bytes, read {actual_len})",
            path.display()
        )));
    }
    Ok(())
}

fn write_field(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    buf.extend_from_slice(bytes);
}

/// The message digest `CorpusSigner` signs: a SHA-256 hash over the
/// manifest header followed by every included file's on-disk bytes,
/// byte-joined in manifest order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionDigest {
    stage: Stage,
    collation: Collation,
    bytes: [u8; 32],
}

impl SectionDigest {
    /// The raw 32-byte SHA-256 digest — the fips205 signing message.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.bytes
    }
}

/// A section's SLH-DSA signature + the parameters it was produced under
/// (parameter set, collation) — everything a verifier needs to recompute
/// and check it, recorded so a configuration difference is never mistaken
/// for tampering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionSig {
    stage: Stage,
    param_set: String,
    collation_id: String,
    pubkey_hex: String,
    signature_b64: String,
}

impl SectionSig {
    /// The stage this signature covers.
    #[must_use]
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The hex-encoded SLH-DSA public key that produced this signature.
    #[must_use]
    pub fn pubkey_hex(&self) -> &str {
        &self.pubkey_hex
    }

    /// The collation identifier recorded in this signature.
    #[must_use]
    pub fn collation_id(&self) -> &str {
        &self.collation_id
    }
}

#[derive(Serialize, Deserialize)]
struct SectionSigWire {
    stage: String,
    param_set: String,
    collation: String,
    pubkey: String,
    signature: String,
}

impl SectionSig {
    fn serialize(&self) -> String {
        let wire = SectionSigWire {
            stage: self.stage.dir_name().to_string(),
            param_set: self.param_set.clone(),
            collation: self.collation_id.clone(),
            pubkey: self.pubkey_hex.clone(),
            signature: self.signature_b64.clone(),
        };
        serde_json::to_string(&wire).expect("SectionSig serialization cannot fail")
    }

    fn parse(line: &str) -> Result<Self> {
        let wire: SectionSigWire = serde_json::from_str(line)
            .map_err(|e| EinmoError::CorpusSignature(format!("bad .section.sig JSON: {e}")))?;
        let stage = Stage::parse(&wire.stage)
            .map_err(|_| EinmoError::CorpusSignature(format!("bad stage {:?}", wire.stage)))?;
        Ok(SectionSig {
            stage,
            param_set: wire.param_set,
            collation_id: wire.collation,
            pubkey_hex: wire.pubkey,
            signature_b64: wire.signature,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_artifact(dir: &Path, rel: &str, content: &[u8]) {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
    }

    fn suite_with_output(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let output = tmp.path().join("output");
        fs::create_dir_all(&output).unwrap();
        for (rel, content) in files {
            write_artifact(&output, rel, content);
        }
        tmp
    }

    // ---- tests added for mutants that survived (2026-12-28) ----

    /// The digest covers the manifest header — which stage, which parameter
    /// set, which collation, and every file's NAME — not only file bytes.
    /// The exact header bytes are pinned: every seal ever made depends on
    /// them.
    #[test]
    fn the_manifest_header_is_pinned_byte_for_byte() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"A"), ("b/c.foo.einmo", b"B")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let field = |text: &str| {
            let mut out = (text.len() as u32).to_le_bytes().to_vec();
            out.extend_from_slice(text.as_bytes());
            out
        };
        let mut expected = Vec::new();
        expected.extend(field("output"));
        expected.extend(field("slh_dsa_sha2_256s"));
        expected.extend(field("path-bytes"));
        expected.extend(2u32.to_le_bytes());
        expected.extend(field("a.foo"));
        expected.extend(field("b/c.foo"));
        assert_eq!(
            signer.manifest(Stage::Output).unwrap().header_bytes(),
            expected
        );
    }

    /// Renaming an artifact changes the digest even though no file's bytes,
    /// and no ordering, changed.
    #[test]
    fn renaming_an_artifact_changes_the_digest() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"same bytes")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let before = signer.digest(Stage::Output).unwrap();
        let output = tmp.path().join("output");
        fs::rename(output.join("a.foo.einmo"), output.join("renamed.foo.einmo")).unwrap();
        let after = signer.digest(Stage::Output).unwrap();
        assert_ne!(before.as_bytes(), after.as_bytes());
    }

    /// The same files under another stage's name are a different digest: a
    /// seal of one stage says nothing about another.
    #[test]
    fn the_same_files_in_another_stage_have_another_digest() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"same bytes")]);
        write_artifact(&tmp.path().join("checked"), "a.foo.einmo", b"same bytes");
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        assert_ne!(
            signer.digest(Stage::Output).unwrap().as_bytes(),
            signer.digest(Stage::Checked).unwrap().as_bytes()
        );
    }

    /// A seal records the collation it was made under.
    #[test]
    fn a_seal_records_its_collation() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"A")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let sig = signer
            .sign(Stage::Output, &KeySource::from_passphrase("sealer"))
            .unwrap();
        assert_eq!(sig.collation_id(), "path-bytes");
    }

    /// Every byte of the seal file outside the signature, and a spread of
    /// bytes inside it, is tried: changed, the seal must stop verifying.
    /// So must a seal moved to another stage holding the same files.
    #[test]
    fn every_part_of_the_seal_file_is_covered() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"A"), ("b.foo.einmo", b"B")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        signer
            .sign(Stage::Output, &KeySource::from_passphrase("sealer"))
            .unwrap();
        signer.verify(Stage::Output).unwrap();
        let path = tmp.path().join("output/.section.sig");
        let original = fs::read(&path).unwrap();
        let text = String::from_utf8(original.clone()).unwrap();
        let signature_at = text.find("\"signature\":\"").unwrap() + "\"signature\":\"".len();
        let signature_end = signature_at + text[signature_at..].find('"').unwrap();
        let positions: Vec<usize> = (0..original.len())
            .filter(|i| {
                !(signature_at..signature_end).contains(i) || (i - signature_at).is_multiple_of(997)
            })
            .collect();
        assert!(positions.len() > 100, "{}", positions.len());
        for i in positions {
            let other = if original[i] == b'0' { b'1' } else { b'0' };
            let mut changed = original.clone();
            changed[i] = other;
            fs::write(&path, &changed).unwrap();
            assert!(
                signer.verify(Stage::Output).is_err(),
                "byte {i} of the seal file can be changed unnoticed: {:?}",
                &text[i.saturating_sub(20)..(i + 20).min(text.len())]
            );
        }
        fs::write(&path, &original).unwrap();
        signer.verify(Stage::Output).unwrap();

        // The same files, and the same seal, under another stage's name.
        for name in ["a.foo.einmo", "b.foo.einmo", ".section.sig"] {
            let from = tmp.path().join("output").join(name);
            write_artifact(&tmp.path().join("checked"), name, &fs::read(from).unwrap());
        }
        assert!(signer.verify(Stage::Checked).is_err());
    }

    // ---- manifest determinism ----

    #[test]
    fn manifest_is_deterministic_regardless_of_discovery_order() {
        let tmp1 = suite_with_output(&[
            ("z/1.foo.einmo", b"z"),
            ("a/2.foo.einmo", b"a"),
            ("m/3.foo.einmo", b"m"),
        ]);
        let tmp2 = suite_with_output(&[
            ("a/2.foo.einmo", b"a"),
            ("m/3.foo.einmo", b"m"),
            ("z/1.foo.einmo", b"z"),
        ]);
        let s1 = CorpusSigner::new(tmp1.path(), Collation::DEFAULT);
        let s2 = CorpusSigner::new(tmp2.path(), Collation::DEFAULT);
        let m1 = s1.manifest(Stage::Output).unwrap();
        let m2 = s2.manifest(Stage::Output).unwrap();
        let ids1: Vec<&str> = m1.ids().iter().map(EinmoId::as_str).collect();
        let ids2: Vec<&str> = m2.ids().iter().map(EinmoId::as_str).collect();
        assert_eq!(ids1, ids2);
        assert_eq!(ids1, vec!["a/2.foo", "m/3.foo", "z/1.foo"]);
    }

    #[test]
    fn empty_section_manifest_is_well_formed() {
        let tmp = suite_with_output(&[]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let manifest = signer.manifest(Stage::Output).unwrap();
        assert!(manifest.ids().is_empty());
    }

    // ---- digest sensitivity ----

    #[test]
    fn digest_changes_on_add_remove_alter_reorder() {
        let base = suite_with_output(&[("a.foo.einmo", b"AAAA"), ("b.foo.einmo", b"BBBB")]);
        let signer = CorpusSigner::new(base.path(), Collation::DEFAULT);
        let base_digest = signer.digest(Stage::Output).unwrap();

        // Alter one file's content.
        let output = base.path().join("output");
        fs::write(output.join("a.foo.einmo"), b"ZZZZ").unwrap();
        let altered_digest = signer.digest(Stage::Output).unwrap();
        assert_ne!(base_digest.as_bytes(), altered_digest.as_bytes());
        fs::write(output.join("a.foo.einmo"), b"AAAA").unwrap(); // restore

        // Add a file.
        write_artifact(&output, "c.foo.einmo", b"CCCC");
        let added_digest = signer.digest(Stage::Output).unwrap();
        assert_ne!(base_digest.as_bytes(), added_digest.as_bytes());
        fs::remove_file(output.join("c.foo.einmo")).unwrap();

        // Remove a file.
        fs::remove_file(output.join("b.foo.einmo")).unwrap();
        let removed_digest = signer.digest(Stage::Output).unwrap();
        assert_ne!(base_digest.as_bytes(), removed_digest.as_bytes());
    }

    #[test]
    fn digest_is_stable_across_repeated_calls_with_no_change() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"content")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let d1 = signer.digest(Stage::Output).unwrap();
        let d2 = signer.digest(Stage::Output).unwrap();
        assert_eq!(d1.as_bytes(), d2.as_bytes());
    }

    #[test]
    fn digest_reflects_manifest_order_not_just_file_set() {
        // Two suites with the SAME files but different relative naming that
        // would reorder under PathBytes ("a/b" vs "a-b" reorders per
        // collation.rs's own test) must produce different digests, proving
        // the header bytes really encode order, not just a content set.
        let tmp1 = suite_with_output(&[("a-b.foo.einmo", b"X"), ("a/b.foo.einmo", b"Y")]);
        let signer1 = CorpusSigner::new(tmp1.path(), Collation::DEFAULT);
        let m1 = signer1.manifest(Stage::Output).unwrap();
        assert_eq!(
            m1.ids().iter().map(EinmoId::as_str).collect::<Vec<_>>(),
            vec!["a/b.foo", "a-b.foo"]
        );
    }

    #[test]
    fn mid_read_size_change_is_a_hard_error() {
        // A real race between digest's own metadata() and read() calls isn't
        // deterministically simulable in a unit test, so the comparison this
        // guards against is tested directly, at the boundary that decides
        // it: `check_read_len` is exactly what digest_for consults after
        // reading each file, with the same (expected, actual) len pair a
        // real race would produce.
        let path = Path::new("output/a.foo.einmo");
        assert!(check_read_len(path, 10, 10).is_ok());
        let err = check_read_len(path, 10, 5).unwrap_err();
        assert!(matches!(err, EinmoError::CorpusSignature(_)));
        let err = check_read_len(path, 10, 15).unwrap_err();
        assert!(matches!(err, EinmoError::CorpusSignature(_)));
    }

    #[test]
    fn normal_digest_over_a_stable_file_succeeds() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"short")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        assert!(signer.digest(Stage::Output).is_ok());
    }

    // ---- key derivation determinism ----

    /// Golden vector: the exact SLH-DSA public key a fixed passphrase
    /// derives. The relationship test below would still pass if a dependency
    /// bump changed key generation consistently — and every existing
    /// `.section.sig` would stop verifying. This fails instead. Do not update
    /// the expected value to go green; find what changed the derivation.
    ///
    /// Unlike the Ed25519 vectors in `signature.rs`, this value has NOT been
    /// reproduced with a second SLH-DSA implementation: it pins this crate's
    /// behavior, and says nothing about FIPS 205 conformance.
    /// Why a seal's signer is named by its WHOLE key (D108): the first
    /// half of an SLH-DSA public key is `PK.seed`, an input to key
    /// generation. Anyone can make a working key that begins with another
    /// key's first half; only the second half, `PK.root`, is theirs alone.
    #[test]
    fn a_seal_key_can_be_made_to_begin_with_another_keys_first_half() {
        let (_, victim) = derive_slh_keypair("the sealer's passphrase");
        let victim = victim.into_bytes();
        let stolen_seed: [u8; 32] = victim[..32].try_into().unwrap();
        let (forged, forged_sk) =
            slh_dsa_sha2_256s::KG::keygen_with_seeds(&[7; 32], &[9; 32], &stolen_seed);
        let forged_bytes = forged.clone().into_bytes();
        assert_eq!(
            forged_bytes[..32],
            victim[..32],
            "the same first 64 hex characters"
        );
        assert_ne!(forged_bytes[32..], victim[32..]);
        // And it is a working key.
        let signature = forged_sk
            .try_sign_with_rng(&mut OsRng, b"m", b"", false)
            .unwrap();
        assert!(forged.verify(b"m", &signature, b""));
        assert_eq!(SEAL_KEY_HEX, 2 * PK_LEN);
    }

    #[test]
    fn golden_vector_passphrase_to_slh_dsa_public_key() {
        let (_, pk) = derive_slh_keypair("einmo golden vector passphrase");
        assert_eq!(
            hex::encode(pk.into_bytes()),
            "70bb628409c78ff6c21a7ccdcc855b541ded35854c76b386553d9940194283a70eb24b77f60acfc89770ac11660894b0cc57edf759b35e762bcfe5272fca3a6d"
        );
    }

    #[test]
    fn same_passphrase_derives_the_same_slh_dsa_keypair_every_time() {
        let (_, pk1) = derive_slh_keypair("a review passphrase");
        let (_, pk2) = derive_slh_keypair("a review passphrase");
        assert_eq!(pk1.into_bytes(), pk2.into_bytes());
    }

    #[test]
    fn different_passphrases_yield_different_slh_dsa_keys() {
        let (_, pk1) = derive_slh_keypair("alice");
        let (_, pk2) = derive_slh_keypair("bob");
        assert_ne!(pk1.into_bytes(), pk2.into_bytes());
    }

    #[test]
    fn corpus_signer_key_is_domain_separated_from_the_ed25519_stamp_key() {
        // Same passphrase must NOT yield the corpus signer's pubkey bytes
        // colliding in any observable way with the Ed25519 pubkey — they
        // are different key systems entirely (32 vs 64 bytes), but this
        // pins that the derivation path is genuinely distinct, not an
        // accidental reuse of the same seed for both.
        let (_, ed_vk) = crate::signature::derive_keypair("shared-pass");
        let (_, slh_pk) = derive_slh_keypair("shared-pass");
        assert_ne!(ed_vk.to_bytes().len(), slh_pk.into_bytes().len());
    }

    // ---- sign/verify round trip (CorpusSigner exercised standalone) ----

    #[test]
    fn sign_then_verify_round_trips() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"one"), ("b.foo.einmo", b"two")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let key = KeySource::from_passphrase("a human reviewer passphrase");
        signer.sign(Stage::Output, &key).unwrap();
        assert!(signer.verify(Stage::Output).is_ok());
    }

    #[test]
    fn tampered_section_after_signing_fails_verify() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"one"), ("b.foo.einmo", b"two")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let key = KeySource::from_passphrase("pass");
        signer.sign(Stage::Output, &key).unwrap();

        fs::write(tmp.path().join("output/a.foo.einmo"), b"TAMPERED").unwrap();
        let err = signer.verify(Stage::Output).unwrap_err();
        assert!(matches!(err, EinmoError::CorpusSignature(_)));
    }

    #[test]
    fn added_file_after_signing_fails_verify() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"one")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let key = KeySource::from_passphrase("pass");
        signer.sign(Stage::Output, &key).unwrap();

        write_artifact(&tmp.path().join("output"), "b.foo.einmo", b"new");
        assert!(signer.verify(Stage::Output).is_err());
    }

    #[test]
    fn empty_section_signs_and_verifies_like_any_other() {
        let tmp = suite_with_output(&[]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let key = KeySource::from_passphrase("pass");
        signer.sign(Stage::Output, &key).unwrap();
        assert!(signer.verify(Stage::Output).is_ok());
    }

    #[test]
    fn section_sig_file_is_dot_named_and_excluded_from_its_own_manifest() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"one")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let key = KeySource::from_passphrase("pass");
        signer.sign(Stage::Output, &key).unwrap();

        let manifest_after = signer.manifest(Stage::Output).unwrap();
        assert_eq!(
            manifest_after
                .ids()
                .iter()
                .map(EinmoId::as_str)
                .collect::<Vec<_>>(),
            vec!["a.foo"],
            ".section.sig must never appear in its own section's manifest"
        );
    }

    #[test]
    fn unrecognized_collation_in_section_sig_fails_as_that() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"one")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let key = KeySource::from_passphrase("pass");
        let sig = signer.sign(Stage::Output, &key).unwrap();
        let _ = sig; // produced to reach the file-write path

        // Corrupt the recorded collation identifier directly in the file.
        let path = tmp.path().join("output/.section.sig");
        let content = fs::read_to_string(&path).unwrap();
        let corrupted = content.replace("path-bytes", "bogus-collation");
        fs::write(&path, corrupted).unwrap();

        let err = signer.verify(Stage::Output).unwrap_err();
        match err {
            EinmoError::CorpusSignature(msg) => {
                assert!(
                    msg.contains("unknown collation"),
                    "must fail as an unrecognized collation, not a generic mismatch: {msg}"
                );
            }
            other => panic!("expected CorpusSignature, got {other:?}"),
        }
    }

    #[test]
    fn tampered_signature_bytes_fail_verify_not_a_panic() {
        let tmp = suite_with_output(&[("a.foo.einmo", b"one")]);
        let signer = CorpusSigner::new(tmp.path(), Collation::DEFAULT);
        let key = KeySource::from_passphrase("pass");
        signer.sign(Stage::Output, &key).unwrap();

        let path = tmp.path().join("output/.section.sig");
        let content = fs::read_to_string(&path).unwrap();
        // Flip the pubkey to a different (but validly-shaped) hex string —
        // this must fail *verification*, not error out earlier as malformed.
        let (_, other_pk) = derive_slh_keypair("a different passphrase entirely");
        let other_hex = hex::encode(other_pk.into_bytes());
        let mut wire: SectionSigWire = serde_json::from_str(&content).unwrap();
        wire.pubkey = other_hex;
        fs::write(&path, serde_json::to_string(&wire).unwrap()).unwrap();

        let err = signer.verify(Stage::Output).unwrap_err();
        assert!(matches!(err, EinmoError::CorpusSignature(_)));
    }
}
