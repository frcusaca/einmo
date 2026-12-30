//! The composite of ML-DSA-65 and Ed25519 that RFC 10073 defines as
//! `id-MLDSA65-Ed25519-SHA512` (`EIMP-91` §S.4).
//!
//! **Prototype.** `EIMP-91` is a Draft; nothing in einmo signs with this
//! yet. It is here, with the working group's test vector, so the
//! maintainer can review real code before deciding the format.
//!
//! Nothing in this file is einmo's own design. The construction is the
//! RFC's, as written:
//!
//! ```text
//! M'       = Prefix || Label || len(ctx) || ctx || SHA-512(M)
//! mldsaSig = ML-DSA-65.Sign(mldsaSK, M', ctx = Label)
//! tradSig  = Ed25519.Sign(tradSK, M')
//! signature  = mldsaSig || tradSig          (3309 + 64 bytes)
//! public key = mldsaPK  || tradPK           (1952 + 32 bytes)
//! ```
//!
//! and a signature verifies only if **both** component signatures do. The
//! one input einmo chooses is `ctx`, which the RFC provides for exactly
//! that: the caller's own domain separation.
//!
//! Public so that it can be tried from outside the crate while it is under
//! review; **not a stable interface**.
//!
//! What *is* einmo's, and is therefore a question for the maintainer
//! (`EIMP-91` §S.9 item 5): how the two component keys are derived from a
//! passphrase. See [`CompositeKeypair::derive`].

use ed25519_dalek::{Signer as _, SigningKey, VerifyingKey};
use fips204::ml_dsa_65;
use fips204::traits::{KeyGen as _, SerDes as _, Signer as _, Verifier as _};
use sha2::{Digest, Sha256, Sha512};
use zeroize::Zeroize as _;

use crate::error::{EinmoError, Result};

/// RFC 10073 §2.2: the prefix of every composite message representative.
const PREFIX: &[u8] = b"CompositeAlgorithmSignatures2025";

/// RFC 10073 §6: the label of `id-MLDSA65-Ed25519-SHA512`. It goes into the
/// message representative and is the ML-DSA component's own context.
const LABEL: &[u8] = b"COMPSIG-MLDSA65-Ed25519-SHA512";

/// Bytes of an Ed25519 public key and signature.
const ED25519_PK_LEN: usize = 32;
const ED25519_SIG_LEN: usize = 64;

/// Bytes of a composite public key: ML-DSA-65's, then Ed25519's.
pub const PUBLIC_KEY_LEN: usize = ml_dsa_65::PK_LEN + ED25519_PK_LEN;

/// Bytes of a composite signature: ML-DSA-65's, then Ed25519's.
pub const SIGNATURE_LEN: usize = ml_dsa_65::SIG_LEN + ED25519_SIG_LEN;

/// The longest context RFC 10073 allows: its length is one byte.
pub const MAX_CONTEXT_LEN: usize = 255;

/// Argon2id salt for this suite's keys. Distinct from the version-1 stamp
/// key's and the section signer's, so one passphrase gives unrelated keys
/// under each.
const SALT: &[u8] = b"einmo:stamp-key:mldsa65-ed25519:v1";

/// The message representative both components sign.
///
/// # Errors
///
/// Returns an error if `ctx` is longer than [`MAX_CONTEXT_LEN`].
fn message_representative(ctx: &[u8], message: &[u8]) -> Result<Vec<u8>> {
    let ctx_len = u8::try_from(ctx.len()).map_err(|_| {
        EinmoError::Verification(format!(
            "a composite signature's context is at most {MAX_CONTEXT_LEN} bytes; got {}",
            ctx.len()
        ))
    })?;
    let mut representative =
        Vec::with_capacity(PREFIX.len() + LABEL.len() + 1 + ctx.len() + Sha512::output_size());
    representative.extend_from_slice(PREFIX);
    representative.extend_from_slice(LABEL);
    representative.push(ctx_len);
    representative.extend_from_slice(ctx);
    representative.extend_from_slice(&Sha512::digest(message));
    Ok(representative)
}

/// A composite signing key: the two 32-byte seeds the RFC's private key is
/// made of (`mldsaSeed || tradSK`).
pub struct CompositeKeypair {
    mldsa_seed: [u8; 32],
    ed25519_seed: [u8; 32],
}

impl Drop for CompositeKeypair {
    fn drop(&mut self) {
        self.mldsa_seed.zeroize();
        self.ed25519_seed.zeroize();
    }
}

impl std::fmt::Debug for CompositeKeypair {
    /// The public key only; never the seeds.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "CompositeKeypair({}…)",
            &self.public_key_fingerprint()[..16]
        )
    }
}

impl CompositeKeypair {
    /// The keypair of `passphrase`: one Argon2id run under this suite's
    /// salt, expanded by SHA-256 into the two component seeds.
    ///
    /// This mirrors how einmo already derives its SLH-DSA section key
    /// (`corpus_signer::derive_slh_keypair`): same pinned Argon2id
    /// parameters, a salt of its own, one labelled SHA-256 per seed. It is
    /// **einmo's choice, not the RFC's**, and one of the things the
    /// maintainer is asked to decide.
    #[must_use]
    pub fn derive(passphrase: &str) -> Self {
        let mut master = crate::signature::derive_seed(passphrase, SALT);
        let keypair = Self {
            mldsa_seed: expand(&master, b"mldsa65-seed"),
            ed25519_seed: expand(&master, b"ed25519-seed"),
        };
        master.zeroize();
        keypair
    }

    /// A keypair from the RFC's private-key encoding, `mldsaSeed || tradSK`.
    #[cfg(test)]
    fn from_private_key_bytes(bytes: &[u8; 64]) -> Self {
        let mut mldsa_seed = [0u8; 32];
        let mut ed25519_seed = [0u8; 32];
        mldsa_seed.copy_from_slice(&bytes[..32]);
        ed25519_seed.copy_from_slice(&bytes[32..]);
        Self {
            mldsa_seed,
            ed25519_seed,
        }
    }

    /// The public key, `mldsaPK || tradPK`.
    #[must_use]
    pub fn public_key(&self) -> Vec<u8> {
        let (mldsa_pk, _) = ml_dsa_65::KG::keygen_from_seed(&self.mldsa_seed);
        let ed25519_pk = SigningKey::from_bytes(&self.ed25519_seed).verifying_key();
        let mut public_key = Vec::with_capacity(PUBLIC_KEY_LEN);
        public_key.extend_from_slice(&mldsa_pk.into_bytes());
        public_key.extend_from_slice(ed25519_pk.as_bytes());
        public_key
    }

    /// The SHA-256 of the public key, hex: 64 characters that name a
    /// 1984-byte key, for configuration and display.
    #[must_use]
    pub fn public_key_fingerprint(&self) -> String {
        fingerprint(&self.public_key())
    }

    /// Sign `message` under `ctx`.
    ///
    /// The ML-DSA component is signed deterministically (FIPS 204's
    /// deterministic variant: the per-signature randomness is all zeros),
    /// so the same key, context and message always give the same
    /// signature — as einmo's Ed25519 stamps do today. FIPS 204 also allows
    /// a hedged variant; which to use is a question for the maintainer.
    ///
    /// # Errors
    ///
    /// Returns an error if `ctx` is longer than [`MAX_CONTEXT_LEN`], or if
    /// the ML-DSA implementation reports a failure.
    pub fn sign(&self, ctx: &[u8], message: &[u8]) -> Result<Vec<u8>> {
        let representative = message_representative(ctx, message)?;
        let (_, mldsa_sk) = ml_dsa_65::KG::keygen_from_seed(&self.mldsa_seed);
        let mldsa_sig = mldsa_sk
            .try_sign_with_seed(&[0u8; 32], &representative, LABEL)
            .map_err(|why| EinmoError::Verification(format!("ML-DSA-65 signing failed: {why}")))?;
        let ed25519_sig = SigningKey::from_bytes(&self.ed25519_seed).sign(&representative);
        let mut signature = Vec::with_capacity(SIGNATURE_LEN);
        signature.extend_from_slice(&mldsa_sig);
        signature.extend_from_slice(&ed25519_sig.to_bytes());
        Ok(signature)
    }
}

/// Whether `signature` is `public_key`'s composite signature of `message`
/// under `ctx`: **both** components must verify. Anything malformed — a
/// wrong length, a key that does not decode, a context too long — is simply
/// not a valid signature.
#[must_use]
pub fn verify(public_key: &[u8], ctx: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if public_key.len() != PUBLIC_KEY_LEN || signature.len() != SIGNATURE_LEN {
        return false;
    }
    let Ok(representative) = message_representative(ctx, message) else {
        return false;
    };
    let (mldsa_pk_bytes, ed25519_pk_bytes) = public_key.split_at(ml_dsa_65::PK_LEN);
    let (mldsa_sig_bytes, ed25519_sig_bytes) = signature.split_at(ml_dsa_65::SIG_LEN);

    let mldsa_ok = (|| {
        let pk_array: [u8; ml_dsa_65::PK_LEN] = mldsa_pk_bytes.try_into().ok()?;
        let sig_array: [u8; ml_dsa_65::SIG_LEN] = mldsa_sig_bytes.try_into().ok()?;
        let pk = ml_dsa_65::PublicKey::try_from_bytes(pk_array).ok()?;
        Some(pk.verify(&representative, &sig_array, LABEL))
    })()
    .unwrap_or(false);

    let ed25519_ok = (|| {
        let pk_array: [u8; ED25519_PK_LEN] = ed25519_pk_bytes.try_into().ok()?;
        let pk = VerifyingKey::from_bytes(&pk_array).ok()?;
        let sig = ed25519_dalek::Signature::from_slice(ed25519_sig_bytes).ok()?;
        // Strict, as einmo's version-1 stamps are verified: no small-order
        // keys, and one encoding per signature.
        Some(pk.verify_strict(&representative, &sig).is_ok())
    })()
    .unwrap_or(false);

    // Both are always evaluated: which half failed is not something the
    // time taken should tell.
    mldsa_ok & ed25519_ok
}

/// The name of a composite public key: the SHA-256, in hex, of the WHOLE
/// key — both halves.
///
/// A composite key is never named by its own leading bytes. Those are the
/// ML-DSA half's `rho`, a matrix seed its owner chooses freely: anyone can
/// make a working key that begins with any 32 bytes they like, another
/// person's key included.
#[must_use]
pub fn fingerprint(public_key: &[u8]) -> String {
    hex::encode(Sha256::digest(public_key))
}

/// One component seed from the Argon2id master, by labelled SHA-256.
fn expand(master: &[u8; 32], label: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(SALT);
    hasher.update(b":expand:");
    hasher.update(label);
    hasher.update(master);
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    /// The working group's vector for this algorithm (see the file's
    /// `_source` for where it came from and what it was not compared with).
    struct Vector {
        message: Vec<u8>,
        ctx: Vec<u8>,
        public_key: Vec<u8>,
        private_key: [u8; 64],
        signature: Vec<u8>,
        signature_with_context: Vec<u8>,
    }

    fn vector() -> Vector {
        let json: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/vectors/rfc10073_mldsa65_ed25519.json"
        ))
        .unwrap();
        assert_eq!(json["algorithm"], "id-MLDSA65-Ed25519-SHA512");
        let field = |name: &str| {
            base64::engine::general_purpose::STANDARD
                .decode(json[name].as_str().unwrap())
                .unwrap()
        };
        Vector {
            message: field("m"),
            ctx: field("ctx"),
            public_key: field("pk"),
            private_key: field("sk").try_into().unwrap(),
            signature: field("s"),
            signature_with_context: field("sWithContext"),
        }
    }

    #[test]
    fn sizes_are_the_rfcs() {
        assert_eq!(PUBLIC_KEY_LEN, 1984);
        assert_eq!(SIGNATURE_LEN, 3373);
        let v = vector();
        assert_eq!(v.public_key.len(), PUBLIC_KEY_LEN);
        assert_eq!(v.signature.len(), SIGNATURE_LEN);
        assert_eq!(v.signature_with_context.len(), SIGNATURE_LEN);
    }

    /// The published private key (`mldsaSeed || tradSK`) gives the
    /// published public key: einmo's key encoding is the RFC's.
    #[test]
    fn the_published_private_key_gives_the_published_public_key() {
        let v = vector();
        let keypair = CompositeKeypair::from_private_key_bytes(&v.private_key);
        assert_eq!(keypair.public_key(), v.public_key);
    }

    /// The published signatures verify — with the empty context and with
    /// the vector's 71-byte one — and under nothing else.
    #[test]
    fn the_published_signatures_verify_and_only_as_published() {
        let v = vector();
        assert!(verify(&v.public_key, b"", &v.message, &v.signature));
        assert!(verify(
            &v.public_key,
            &v.ctx,
            &v.message,
            &v.signature_with_context
        ));

        // The wrong context, either way round.
        assert!(!verify(&v.public_key, &v.ctx, &v.message, &v.signature));
        assert!(!verify(
            &v.public_key,
            b"",
            &v.message,
            &v.signature_with_context
        ));
        // An altered message.
        let mut altered = v.message.clone();
        altered[0] ^= 1;
        assert!(!verify(&v.public_key, b"", &altered, &v.signature));
    }

    /// What einmo signs, the published key verifies; and what the
    /// published key's holder signs through einmo's code is accepted by
    /// the same verification the published signatures pass.
    #[test]
    fn signing_with_the_published_key_verifies_under_the_published_public_key() {
        let v = vector();
        let keypair = CompositeKeypair::from_private_key_bytes(&v.private_key);
        for ctx in [b"".as_slice(), v.ctx.as_slice()] {
            let signature = keypair.sign(ctx, &v.message).unwrap();
            assert_eq!(signature.len(), SIGNATURE_LEN);
            assert!(verify(&v.public_key, ctx, &v.message, &signature));
            // Ed25519 is deterministic, so that half must equal the
            // published one byte for byte. (The published ML-DSA half was
            // made with fresh randomness and cannot be compared.)
            let published = if ctx.is_empty() {
                &v.signature
            } else {
                &v.signature_with_context
            };
            assert_eq!(
                signature[ml_dsa_65::SIG_LEN..],
                published[ml_dsa_65::SIG_LEN..]
            );
        }
    }

    /// Both halves must verify: damage to either one fails the whole.
    #[test]
    fn a_signature_with_either_half_damaged_does_not_verify() {
        let keypair = CompositeKeypair::derive("a reviewer's passphrase");
        let public_key = keypair.public_key();
        let signature = keypair.sign(b"einmo:test", b"the message").unwrap();
        assert!(verify(
            &public_key,
            b"einmo:test",
            b"the message",
            &signature
        ));

        for at in [0, 100, ml_dsa_65::SIG_LEN - 1] {
            let mut damaged = signature.clone();
            damaged[at] ^= 1;
            assert!(
                !verify(&public_key, b"einmo:test", b"the message", &damaged),
                "ML-DSA half, byte {at}"
            );
        }
        for at in [ml_dsa_65::SIG_LEN, SIGNATURE_LEN - 1] {
            let mut damaged = signature.clone();
            damaged[at] ^= 1;
            assert!(
                !verify(&public_key, b"einmo:test", b"the message", &damaged),
                "Ed25519 half, byte {at}"
            );
        }
    }

    /// A valid half from one key beside a valid half from another is not a
    /// signature by either: the halves cannot be mixed.
    #[test]
    fn halves_from_two_signers_do_not_combine() {
        let alice = CompositeKeypair::derive("alice's passphrase");
        let bob = CompositeKeypair::derive("bob's passphrase");
        let (ctx, message) = (b"einmo:test".as_slice(), b"the message".as_slice());
        let from_alice = alice.sign(ctx, message).unwrap();
        let from_bob = bob.sign(ctx, message).unwrap();
        let mut mixed = from_alice[..ml_dsa_65::SIG_LEN].to_vec();
        mixed.extend_from_slice(&from_bob[ml_dsa_65::SIG_LEN..]);
        assert!(!verify(&alice.public_key(), ctx, message, &mixed));
        assert!(!verify(&bob.public_key(), ctx, message, &mixed));

        // Nor does a public key assembled from one half of each.
        let mut mixed_key = alice.public_key()[..ml_dsa_65::PK_LEN].to_vec();
        mixed_key.extend_from_slice(&bob.public_key()[ml_dsa_65::PK_LEN..]);
        assert!(!verify(&mixed_key, ctx, message, &from_alice));
        assert!(!verify(&mixed_key, ctx, message, &from_bob));
    }

    #[test]
    fn the_context_separates_signatures() {
        let keypair = CompositeKeypair::derive("a reviewer's passphrase");
        let public_key = keypair.public_key();
        let signature = keypair.sign(b"stage:checked", b"the message").unwrap();
        assert!(verify(
            &public_key,
            b"stage:checked",
            b"the message",
            &signature
        ));
        assert!(!verify(
            &public_key,
            b"stage:verified",
            b"the message",
            &signature
        ));
        assert!(!verify(&public_key, b"", b"the message", &signature));
    }

    #[test]
    fn malformed_input_is_not_a_signature() {
        let keypair = CompositeKeypair::derive("a reviewer's passphrase");
        let public_key = keypair.public_key();
        let signature = keypair.sign(b"", b"m").unwrap();
        assert!(!verify(&public_key[1..], b"", b"m", &signature));
        assert!(!verify(&public_key, b"", b"m", &signature[1..]));
        assert!(!verify(&[], b"", b"m", &[]));
        let mut longer = signature.clone();
        longer.push(0);
        assert!(!verify(&public_key, b"", b"m", &longer));

        // A context of 255 bytes is the longest there is.
        let longest = vec![b'c'; MAX_CONTEXT_LEN];
        let at_limit = keypair.sign(&longest, b"m").unwrap();
        assert!(verify(&public_key, &longest, b"m", &at_limit));
        let too_long = vec![b'c'; MAX_CONTEXT_LEN + 1];
        assert!(keypair.sign(&too_long, b"m").is_err());
        assert!(!verify(&public_key, &too_long, b"m", &at_limit));
    }

    /// Same passphrase, same key and same signature; another passphrase,
    /// another key — and neither is the version-1 Ed25519 key of that
    /// passphrase.
    #[test]
    fn derivation_is_deterministic_and_separate_from_version_one() {
        let once = CompositeKeypair::derive("a reviewer's passphrase");
        let again = CompositeKeypair::derive("a reviewer's passphrase");
        assert_eq!(once.public_key(), again.public_key());
        assert_eq!(
            once.sign(b"ctx", b"m").unwrap(),
            again.sign(b"ctx", b"m").unwrap()
        );
        let other = CompositeKeypair::derive("another passphrase");
        assert_ne!(once.public_key(), other.public_key());

        let (_, legacy) = crate::signature::derive_keypair("a reviewer's passphrase");
        assert_ne!(
            once.public_key()[ml_dsa_65::PK_LEN..],
            legacy.as_bytes()[..],
            "the Ed25519 half is not the version-1 key"
        );
    }

    /// Golden vector for einmo's own derivation: the empty passphrase —
    /// the key everyone has — gives this public key. A change to the salt,
    /// the labels, the Argon2id parameters or either key generation shows
    /// up here.
    #[test]
    fn golden_public_key_of_the_empty_passphrase() {
        let computer = CompositeKeypair::derive("");
        assert_eq!(
            computer.public_key_fingerprint(),
            GOLDEN_EMPTY_PASSPHRASE_FINGERPRINT
        );
        assert_eq!(
            format!("{computer:?}"),
            format!(
                "CompositeKeypair({}…)",
                &GOLDEN_EMPTY_PASSPHRASE_FINGERPRINT[..16]
            )
        );
    }

    const GOLDEN_EMPTY_PASSPHRASE_FINGERPRINT: &str =
        "eb0f28f720309dd9da4d540ff951102593490c145df7ae1ce4896f8a00b67bce";
}
