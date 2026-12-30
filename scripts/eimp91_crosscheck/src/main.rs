//! EIMP-91 prototype: check the ML-DSA-65 library einmo uses (`fips204`)
//! against a second, independent implementation (RustCrypto `ml-dsa`),
//! on the working group's composite test vector.
//!
//! A crate of its own, outside the workspace, so the second library is not
//! a dependency of einmo:
//!
//! ```bash
//! cd scripts/eimp91_crosscheck
//! cargo run -- ../../tests/vectors/rfc10073_mldsa65_ed25519.json
//! ```

use base64::Engine as _;
use fips204::ml_dsa_65;
use fips204::traits::{KeyGen as _, SerDes as _, Signer as _, Verifier as _};
use ml_dsa::{EncodedSignature, MlDsa65, Seed, Signature, SigningKey};
use sha2::{Digest, Sha512};

const PREFIX: &[u8] = b"CompositeAlgorithmSignatures2025";
const LABEL: &[u8] = b"COMPSIG-MLDSA65-Ed25519-SHA512";

fn m_prime(ctx: &[u8], m: &[u8]) -> Vec<u8> {
    let mut r = Vec::new();
    r.extend_from_slice(PREFIX);
    r.extend_from_slice(LABEL);
    r.push(ctx.len() as u8);
    r.extend_from_slice(ctx);
    r.extend_from_slice(&Sha512::digest(m));
    r
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let f = |n: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(json[n].as_str().unwrap())
            .unwrap()
    };
    let (m, ctx, pk, sk, s, s_ctx) = (
        f("m"),
        f("ctx"),
        f("pk"),
        f("sk"),
        f("s"),
        f("sWithContext"),
    );
    let seed: [u8; 32] = sk[..32].try_into().unwrap();

    // Key generation: both libraries, and the published key.
    let (pk_a, sk_a) = ml_dsa_65::KG::keygen_from_seed(&seed);
    let rc_seed: Seed = seed.into();
    let sk_b = SigningKey::<MlDsa65>::from_seed(&rc_seed);
    let vk_b = sk_b.expanded_key().verifying_key();
    let pk_a_bytes = pk_a.clone().into_bytes();
    assert_eq!(
        &pk_a_bytes[..],
        &vk_b.encode()[..],
        "keygen: libraries disagree"
    );
    assert_eq!(
        &pk_a_bytes[..],
        &pk[..1952],
        "keygen: not the published key"
    );
    println!("keygen: fips204 == ml-dsa == published public key");

    for (name, ctx, sig) in [
        ("empty ctx", &b""[..], &s),
        ("71-byte ctx", &ctx[..], &s_ctx),
    ] {
        let mp = m_prime(ctx, &m);
        // The published ML-DSA half verifies under the second library.
        let enc = EncodedSignature::<MlDsa65>::try_from(&sig[..3309]).unwrap();
        let published = Signature::<MlDsa65>::decode(&enc).expect("decodes");
        assert!(
            vk_b.verify_with_context(&mp, LABEL, &published),
            "{name}: ml-dsa rejects published"
        );
        let arr: [u8; 3309] = sig[..3309].try_into().unwrap();
        assert!(
            pk_a.verify(&mp, &arr, LABEL),
            "{name}: fips204 rejects published"
        );
        // Deterministic signing: byte-identical across libraries.
        let sig_a = sk_a.try_sign_with_seed(&[0u8; 32], &mp, LABEL).unwrap();
        let sig_b = sk_b.expanded_key().sign_deterministic(&mp, LABEL).unwrap();
        assert_eq!(
            &sig_a[..],
            &sig_b.encode()[..],
            "{name}: deterministic signatures differ"
        );
        // And a wrong ML-DSA context is rejected by both.
        assert!(!vk_b.verify_with_context(&mp, b"other", &published));
        assert!(!pk_a.verify(&mp, &arr, b"other"));
        println!("{name}: published half verifies under both; deterministic signatures identical");
    }
}
