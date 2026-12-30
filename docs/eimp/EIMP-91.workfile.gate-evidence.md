# EIMP 91 Workfile — Evidence for the Protocol Decision Gate

Supporting material for `EIMP-91.md` §S.9 items 2, 3, 4 and 7. It is
**evidence for a decision, not a decision**, and nothing here is einmo code:
the prototype below was built in a scratch directory outside the repository,
and einmo's `Cargo.toml` is unchanged.

## What was measured (2026-12-28)

A scratch program signs a 4 096-byte message with ML-DSA-65 using two
independent Rust implementations, then builds the Ed25519 + ML-DSA-65
composite as `EIMP-91.md` §S.4 describes it.

| Question | Result |
|---|---|
| Do `fips204` 0.5.2 and RustCrypto `ml-dsa` 0.1.3 derive the same ML-DSA-65 public key from the same 32-byte seed? | **Yes**, byte-identical |
| Do their deterministic signatures over the same message and context agree? | **Yes**, byte-identical |
| Does each verify the other's signature? | **Yes**, both directions |
| Does the composite verify, and fail if either half is corrupted? | Verifies; fails with one bit flipped in the ML-DSA half; fails with one bit flipped in the Ed25519 half |

Two independently written implementations agreeing bit for bit is the same
kind of assurance the golden vectors on `jia` have for Argon2id and Ed25519.
It means a golden vector for the new suite can be cross-checked the same
way, and that einmo would not be locked to one library.

**Sizes**, from `fips204`'s constants and the composite as built:

| | Public key | Signature | On the wire, per stamp |
|---|---|---|---|
| Ed25519 (today) | 32 B | 64 B | ~0.3 KB |
| ML-DSA-65 | 1 952 B | 3 309 B | — |
| ML-DSA-87 | 2 592 B | 4 627 B | — |
| Composite ML-DSA-65 + Ed25519 | 1 984 B | 3 373 B | ~7.3 KB (base64) |

A five-stamp envelope grows from about 1.5 KB of stamps to about 36 KB. The
committed `zweimomo` fixtures hold 160 stamps across 32 artifacts; if every
one were remade under the composite they would grow by about 1.1 MB. Under
`EIMP-91.md` §S.5 only re-attested stamps are added, so the real growth is
whatever is re-attested. This confirms the estimate in
`EIMP-91.md` §Impact Overview and the ML-DSA rows of its §S.4 table; the
SLH-DSA row there is still unverified.

**Time**, per operation, optimized build, on a shared 48-core machine under
unrelated load (load average about 18) — indicative only:

| Operation | Time |
|---|---|
| Ed25519 sign | 0.06 ms |
| ML-DSA-65 key generation from seed | 0.5 ms |
| ML-DSA-65 sign | 2.3 ms |
| ML-DSA-65 verify | 0.4 ms |
| Composite sign | 2.8 ms |
| Composite verify | 0.45 ms |

Against the ~1.8 s Argon2id derivation einmo performs once per promotion
batch, none of this is noticeable: a 200-artifact promotion adds about half a
second, and verifying 1 000 stamps adds about half a second.

## Candidate libraries

Read from crates.io and each crate's own README on 2026-12-28. Download
counts and dates are as reported then.

| Crate | Version | Last release | What its README says about itself |
|---|---|---|---|
| `fips204` (integritychain) | 0.5.2 | 2026-12-20 | Pure Rust, `no_std`, no `unsafe`; key generation and signing do not branch on secret data within an attempt, with the number of rejection-loop attempts varying; ships constant-time statistical measurements and a fuzzing harness. **No statement that it has been independently audited was found.** Dependencies: `sha3`, `zeroize`, `rand_core`. |
| `ml-dsa` (RustCrypto) | 0.1.3 | 2026-12-09 | Pure Rust. States plainly: "has never been independently audited! USE AT YOUR OWN RISK!" |
| `libcrux-ml-dsa` (Cryspen) | 0.0.13 | 2026-12-09 | Not examined. Listed because the libcrux project is known for formally verified code; whether that covers this crate at this version must be checked before relying on it. |
| `pqcrypto-mldsa` | 0.1.2 | 2025-08-05 | Not examined; wraps C code, which einmo has so far avoided. |

Observations for the gate, not recommendations made on its behalf:

- `fips204` is by the same author as `fips205`, which einmo already depends
  on for the stage section signature. Choosing it adds no new supplier.
- **Neither examined crate claims an independent audit.** That is a material
  fact for item 8 (independent cryptographic review), and it strengthens the
  case for the hybrid: the Ed25519 half is the hedge against exactly this.
- Because the two agree bit for bit, einmo could use one in production and
  the other in a test that cross-checks it — a cheap, continuous check
  against a regression in either.
- einmo pins `fips205` at 0.4; 0.5.0 was released 2026-10-23. **Checked
  2026-12-28 in a second scratch program:** 0.5.0, given einmo's exact
  derivation (Argon2id with the pinned parameters and the corpus-signer salt,
  then the three SHA-256 expansions), produces the same SLH-DSA public key as
  the golden vector on `jia`. So existing `.section.sig` keys would survive
  the upgrade. The upgrade itself is not a version bump only: 0.5.0 renames
  `keygen_with_seeds` to `keygen_from_seed` and renames the feature
  `slh_dsa_sha2_256s` to `slh-dsa-sha2-256s`. It was not applied; signing and
  verification under 0.5.0 were not compared, only key generation.

## NIST test vectors (2026-12-28, later the same day)

NIST publishes sample vectors for its validation program (ACVP) in the
`usnistgov/ACVP-Server` repository, under
`gen-val/json-files/ML-DSA-{keyGen,sigGen,sigVer}-FIPS204/internalProjection.json`.
A scratch harness ran every ML-DSA-65 vector on the external, pure interface
— the one a composite signature uses — against both libraries:

| Vectors | Count | `fips204` 0.5.2 | `ml-dsa` 0.1.3 |
|---|---|---|---|
| keyGen: seed to keys | 25 | public and private key byte-exact, 25 of 25 | public key byte-exact, 25 of 25 |
| sigGen, deterministic | 15 | signature byte-exact, 15 of 15 | accepts NIST's signature, 15 of 15 |
| sigGen, hedged (given randomness) | 15 | signature byte-exact, 15 of 15 | accepts NIST's signature, 15 of 15 |
| sigVer (12 of the 15 must be rejected) | 15 | same verdict as NIST, 15 of 15 | same verdict as NIST, 15 of 15 |

For `ml-dsa`, signature generation was checked only indirectly: it accepts
NIST's signatures, and the earlier measurement showed its deterministic
signatures are byte-identical to `fips204`'s, which are byte-exact here.
Its private-key encoding was not compared.

The files were fetched from the repository's `master` branch; the first 16
hex digits of their SHA-256 were `d4f2771fcb883f8c` (keyGen),
`ba88872cab864233` (sigGen), `4854f7925098fab1` (sigVer). The harness was
scratch code and is not in this repository; an implementation under this
EIMP should carry these vectors as its own tests.

## Composite test vector (2026-12-28, later still)

The working group that wrote the composite ML-DSA specification keeps test
vectors at `lamps-wg/draft-composite-sigs`, `src/testvectors.json`. The
prototype's message representative — unchanged from the code below — was
checked against the `id-MLDSA65-Ed25519-SHA512` entry:

| Check | Result |
|---|---|
| Sizes: public key, private key, signature | 1984, 64, 3373 bytes — as the prototype measured |
| Private key is ML-DSA seed then Ed25519 seed, and derives the published public key | yes |
| Published signature with empty context: ML-DSA half under `fips204`, under `ml-dsa`, Ed25519 half | all three verify |
| Published signature with the 71-byte context | all three verify |
| Signature checked under the wrong context, or over an altered message | all three reject, in every case |

So the construction written from a summary — prefix, label, context length,
context, SHA-512 of the message; ML-DSA signing that with the label as its
own context; Ed25519 signing the same bytes — is the one the vector was made
with.

Provenance: the file was last changed in that repository on 2026-01-07
(commit `f0627ab34acf`), SHA-256 beginning `a60f697f9fd94c3c`. It was **not**
compared with the vectors printed in the published RFC. Signing cannot be
compared byte for byte, because the vector's ML-DSA signature used fresh
randomness.

## What this does not show

- **Full conformance to RFC 10073.** One vector for the one algorithm now
  verifies; see "Composite test vector" below. That is verification only,
  from the working group's repository rather than the RFC's own appendix,
  and it does not exercise einmo's eventual encoding of keys or stamps.
- **Full conformance to FIPS 204.** Both libraries now pass the NIST
  vectors listed under "NIST test vectors" below, for ML-DSA-65 on the
  external pure interface only. The pre-hash, internal, and external-mu
  groups were not run, and passing sample vectors is not a validation.
- **Side-channel behavior** of either library on any real machine.
- **Timing on other hardware**, or on a quiet machine.

## The prototype

Kept here because the scratch directory it ran in does not persist.

`Cargo.toml`:

```toml
[package]
name = "pqproto"
version = "0.0.0"
edition = "2021"
publish = false
[workspace]
[dependencies]
fips204 = "0.5.2"
ml-dsa = "0.1.3"
ed25519-dalek = "2"
sha2 = "0.10"
[profile.dev]
opt-level = 3
```

`src/main.rs`:

```rust
//! Scratch evidence for EIMP-91's protocol gate. NOT einmo code.
use ed25519_dalek::{Signer as _, SigningKey, Verifier as _};
use fips204::ml_dsa_65;
use fips204::traits::{KeyGen, SerDes, Signer, Verifier};
use ml_dsa::{ExpandedSigningKey, MlDsa65, Seed};
use sha2::{Digest, Sha512};
use std::time::Instant;

const PREFIX: &[u8] = b"CompositeAlgorithmSignatures2025";
const LABEL: &[u8] = b"COMPSIG-MLDSA65-Ed25519-SHA512";

/// RFC 10073 message representative, as summarized from the RFC's first part.
fn m_prime(ctx: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut m = Vec::new();
    m.extend_from_slice(PREFIX);
    m.extend_from_slice(LABEL);
    m.push(u8::try_from(ctx.len()).unwrap());
    m.extend_from_slice(ctx);
    m.extend_from_slice(&Sha512::digest(msg));
    m
}

fn time<T>(n: u32, mut f: impl FnMut() -> T) -> (T, f64) {
    let t = Instant::now();
    let mut last = f();
    for _ in 1..n { last = f(); }
    (last, t.elapsed().as_secs_f64() * 1e3 / f64::from(n))
}

fn main() {
    let seed = [7u8; 32];
    let msg = vec![0xabu8; 4096]; // a typical envelope body
    let ctx = b"einmo:stamp:v2";

    // --- cross-implementation agreement on ML-DSA-65 ---
    let ((pk, sk), t_kg) = time(20, || ml_dsa_65::KG::keygen_from_seed(&seed));
    let pk_bytes = pk.clone().into_bytes();
    let esk = ExpandedSigningKey::<MlDsa65>::from_seed(&Seed::from(seed));
    let vk2 = esk.verifying_key();
    println!("keygen agree (fips204 vs RustCrypto ml-dsa): {}", pk_bytes[..] == vk2.encode()[..]);

    let (sig, t_sign) = time(50, || sk.try_sign_with_seed(&[0u8; 32], &msg, ctx).unwrap());
    let sig2 = esk.sign_deterministic(&msg, ctx).unwrap();
    println!("deterministic signatures byte-identical across crates: {}", sig[..] == sig2.encode()[..]);
    println!("fips204 sig verifies under ml-dsa: {}",
        vk2.verify_with_context(&msg, ctx, &ml_dsa::Signature::<MlDsa65>::decode(&sig.into()).unwrap()));
    let mut s2 = [0u8; ml_dsa_65::SIG_LEN]; s2.copy_from_slice(&sig2.encode());
    println!("ml-dsa sig verifies under fips204: {}", pk.verify(&msg, &s2, ctx));
    let (_, t_ver) = time(200, || pk.verify(&msg, &sig, ctx));

    // --- the composite, shape and cost ---
    let ed = SigningKey::from_bytes(&[9u8; 32]);
    let (comp, t_comp) = time(50, || {
        let mp = m_prime(ctx, &msg);
        let a = sk.try_sign_with_seed(&[0u8; 32], &mp, LABEL).unwrap();
        let b = ed.sign(&mp).to_bytes();
        let mut out = a.to_vec(); out.extend_from_slice(&b); out
    });
    let (ok, t_cver) = time(200, || {
        let mp = m_prime(ctx, &msg);
        let (a, b) = comp.split_at(ml_dsa_65::SIG_LEN);
        pk.verify(&mp, a.try_into().unwrap(), LABEL)
            && ed.verifying_key().verify(&mp, &ed25519_dalek::Signature::from_slice(b).unwrap()).is_ok()
    });
    // AND semantics: corrupt each half.
    let bad = |i: usize| { let mut c = comp.clone(); c[i] ^= 1; let mp = m_prime(ctx, &msg);
        let (a, b) = c.split_at(ml_dsa_65::SIG_LEN);
        pk.verify(&mp, a.try_into().unwrap(), LABEL)
            && ed.verifying_key().verify(&mp, &ed25519_dalek::Signature::from_slice(b).unwrap()).is_ok() };
    println!("composite verifies: {ok}; with PQ half corrupted: {}; with classical half corrupted: {}", bad(10), bad(ml_dsa_65::SIG_LEN + 5));

    let b64 = |n: usize| n.div_ceil(3) * 4;
    let pk_len = ml_dsa_65::PK_LEN + 32; let sig_len = comp.len();
    println!("sizes: composite pk {pk_len} B (b64 {}), sig {sig_len} B (b64 {}); ed25519 pk 32 (hex 64), sig 64 (b64 88)", b64(pk_len), b64(sig_len));
    println!("per stamp on the wire ~{} B vs ~{} B today; five stamps ~{} KB vs ~{} KB",
        b64(pk_len) + b64(sig_len) + 150, 64 + 88 + 150, (b64(pk_len) + b64(sig_len) + 150) * 5 / 1024, (64 + 88 + 150) * 5 / 1024);
    println!("ms: mldsa65 keygen {t_kg:.3}, sign {t_sign:.3}, verify {t_ver:.3}; composite sign {t_comp:.3}, verify {t_cver:.3}");
    let (_, t_ed) = time(200, || ed.sign(&msg));
    println!("ms: ed25519 sign {t_ed:.4}");
}
```

## The prototype branch (2026-12-29)

The maintainer asked for `EIMP-91` to be prototyped on a branch, with `jia`
and the EIMP's `Draft` status left as they are. Branch:
`eimp-91-stamp-format-prototype`. This section lists what is on it and
every choice made to get there, so each can be accepted or changed.

**Step 1 — the suite registry and the composite signature. No signed byte
changes; nothing in einmo signs with the composite yet.**

| What | Where | Checked how |
|---|---|---|
| `SignatureSuite`, `SuiteStatus`; identifiers; an unknown suite is an error | `src/signature_suite.rs` | 5 unit tests |
| RFC 10073 `id-MLDSA65-Ed25519-SHA512`: message representative, sign, verify (both halves must verify), key and signature encodings | `src/composite.rs` | the working group's vector: published private key gives the published public key; both published signatures verify and only under their own context; signing with the published key verifies, and the Ed25519 half equals the published one byte for byte |
| Key derivation from a passphrase | `CompositeKeypair::derive` | determinism, separation from the version-1 key, one golden fingerprint |

Choices made, each the maintainer's to change (`EIMP-91` §S.9):

1. **Identifier** `mldsa65-ed25519-sha512-argon2id-v1` — the RFC's algorithm
   name plus the key-derivation function, in the legacy identifier's style.
2. **Crate** `fips204` 0.5.2, feature `ml-dsa-65` only. Same author as the
   `fips205` einmo already uses; claims no independent audit.
3. **Key derivation** — einmo's own, not the RFC's: one Argon2id run (the
   pinned parameters) under the salt `einmo:stamp-key:mldsa65-ed25519:v1`,
   then one labelled SHA-256 per component seed (`mldsa65-seed`,
   `ed25519-seed`), as `corpus_signer` does for SLH-DSA. The fixed salt
   keeps ledger D29's weakness (a passphrase can be guessed offline); a
   per-reviewer salt is `EIMP-02`'s question.
4. **Deterministic ML-DSA signing** (FIPS 204's deterministic variant), so a
   stamp is reproducible as today's Ed25519 stamps are. FIPS 204's default
   is the hedged variant.
5. **A key is named as every einmo key is: by a prefix of its hex.** The
   first 32 bytes of an ML-DSA public key are a random seed, so a prefix
   is as distinguishing as a version-1 key's. (A SHA-256 fingerprint was
   tried and dropped: it gave one key two names.)
6. **Status on the branch:** the composite is `Accepted`, the legacy suite
   still `Current`. Making the composite `Current` is the format change.

**Step 2 — the claim stamp. Every existing stamp line keeps its exact
bytes; no command makes a claim stamp yet (library call only).**

A stage stamp with `"signs":"claim"` and a `"suite"` field. Its signature
covers, each length-prefixed, under the label `einmo:stamp-claim:v1`: the
suite identifier, the stamp's own `key` (`stage:checked`, …), its
timestamp, its `produced_by`, the signer's public key, and the SHA-512 of
every file byte before its line (`signature.rs`, `claim_message`). The
same label is the composite's context input.

| Property | Test (`src/signature.rs`) |
|---|---|
| Joins a version-1 chain; earlier lines unchanged; round-trips | `a_claim_stamp_joins_a_version_one_chain_and_verifies` |
| **Cannot be re-labelled to another stage** (ledger D31; passes in version 1) | `a_claim_stamp_cannot_be_relabelled_as_another_stage` |
| Time, producer, suite and `signs` cannot be altered or stripped | `nothing_a_claim_stamp_says_can_be_changed` |
| Covers the body and every earlier stamp line | `a_claim_stamp_covers_the_body_and_the_stamps_before_it` |
| Bound to its signer; a later version-1 stamp covers it | `a_claim_is_its_signers_and_later_stamps_cover_it` |
| Unknown suite refused as unknown; legacy suite has one spelling | `an_unknown_or_respelled_suite_is_refused` |
| Empty passphrase is the computer key under this suite too | `the_empty_passphrase_is_the_computer_key_under_the_composite_suite_too` |

Further choices made in step 2:

7. **No new header version.** The claim stamp is a new kind of line inside
   `#einmo 1`'s STAMPS section, told apart by its `suite` field. An older
   einmo refuses a file containing one (unknown `signs` value) rather than
   skipping it. `EIMP-91` §S.1 proposes `#einmo 2`; this is smaller and
   lets one file carry both kinds, which re-attestation needs. The
   maintainer may prefer the header bump.
8. **The claim signs a SHA-512 digest of the prior bytes**, not the bytes,
   as the addendum says.
9. **Certification stamps (`compiled`, `configured`) are unchanged** and
   remain Ed25519. They certify keys, not content.
10. **A composite stamp's `pubkey` is the whole 1984-byte key in hex** (3968
    characters) and its signature 4500 base64 characters: about 9 kB per
    stamp line against 300 bytes today. `reviewer_key_prefix` matches a
    prefix of that hex; matching the SHA-256 fingerprint instead is open.

Gates updated so the new stamp cannot slip past them: the computer key and
passphrases stored in `einmo.toml` are recognised under both suites, and
the guard against a reviewer signing below `verified` checks both.

**Step 3 — `einmo restamp` (`EIMP-91` §S.5). The first command that
writes the new stamp.**

`einmo restamp <suite> <stage>` appends, to each artifact at the stage
that carries a version-1 stamp of that stage from the passphrase's key, a
claim stamp of the same stage from the same passphrase's composite key.
`show` prints `suite=…`; the census counts stamps per suite. Run by hand
in a scratch suite and covered by seven tests in `tests/cli.rs`
(`restamp_*`, `a_restamped_*`, `restamping_*`), one of which performs the
re-labelling attack against both kinds of stamp: the version-1 forgery
verifies, the claim-stamp forgery is refused.

Further choices made in step 3:

11. **`restamp` does not apply the "reviewer's key may only sign at
    verified" guard.** It adds no new attestation, only repeats one the
    key already made at that stage.
12. **`restamp` at `verified` shows no preview of what will be signed**,
    unlike `promote checked to verified`: which artifacts are the caller's
    is not known until the passphrase is. It prints the list afterwards.
13. **The verified gate's code is unchanged.** It passes on a
    `stage:verified` stamp from the key `reviewer_key_prefix` names,
    under either suite.
14. **Requiring the post-quantum attestation needs no new setting**: name
    the reviewer by a prefix of their composite key, and an artifact with
    only the version-1 attestation fails (`missing-expected-reviewer`)
    until restamped (`tests/cli.rs`,
    `naming_the_reviewers_post_quantum_key_makes_the_gate_require_it`).
    The gate matches the prefix against the key's hex and does not check
    which suite the matching stamp is under; a version-1 key ground to
    share the prefix would match, exactly as a ground key matches a
    version-1 prefix today (the minimum prefix length is the defence in
    both cases). Choice 16 closes that.
16. **`[crypto] minimum_suite`** (`EIMP-91` §S.6; opt-in;
    `TestConfig::with_minimum_suite`). It replaced a reviewer-only
    setting (`reviewer_suite`) tried first. When set: each gate reports
    `below-minimum-suite` for an artifact whose stamps of its own stage
    are all under an older suite; a stamp under an older suite does not
    count as the reviewer's or a listed checker's. `generated/` is exempt.
    An unknown name is a configuration error; of two `einmo.toml` files
    the newer minimum wins. "Older" is the registry's order
    (`SignatureSuite::ALL`). One reviewer key is still configured, not a
    key per suite (§S.8). Tests (`tests/cli.rs`):
    `minimum_suite_refuses_a_reviewer_attestation_under_an_older_suite`,
    `minimum_suite_is_met_stage_by_stage_by_each_signer_restamping` (the
    whole §"Migration" sequence), `an_unknown_minimum_suite_is_a_configuration_error`.
    The census lists, per stage, artifacts with no post-quantum stamp of
    that stage (JSON `without_post_quantum_stage_stamp`).
15. **The review server reports `suite` and `post_quantum` per stamp**;
    the page and vim client append ", post-quantum" to such a stamp.

**Cross-check against a second implementation (2026-12-29).**
`scripts/eimp91_crosscheck` (a crate outside the workspace) runs `fips204`
0.5.2 beside RustCrypto's `ml-dsa` 0.1.3 on the vector. Result: both
derive the published ML-DSA-65 public key from the published seed; the
published ML-DSA half verifies under both, with the empty and the 71-byte
context, and is rejected by both under another ML-DSA context; and the two
libraries' deterministic signatures of the same message representative are
byte-identical. Neither library claims an independent audit; agreement
between them is evidence of conformance, not of side-channel safety.

17. **`einmo promote … --post-quantum`**: promote, then restamp the same
    selection at the destination with the same key — both stamps from one
    passphrase entry. The version-1 stamp is still made; a promotion that
    makes only the composite stamp is not built.
18. **`[signing] also_stamp_suite`** (opt-in;
    `TestConfig::with_also_stamp_suite`): every promotion in the suite,
    from the command line or a review session, also adds the signer's
    stamp under the named suite. In a review session the promotion stands
    even if the second stamp cannot be made, and the result line says
    which happened. Naming the suite promotions already use, or an unknown
    one, is a configuration error. Tests:
    `also_stamp_suite_makes_every_promotion_add_the_post_quantum_stamp`
    (`tests/cli.rs`),
    `a_session_promotion_adds_the_post_quantum_stamp_when_configured`
    (`src/review_server.rs`). Library callers of `EinmoSuite::promote`
    are not covered: the suite type has no configuration, so they call
    `EinmoSuite::restamp` themselves.

**Checked in a browser (2026-12-29).** Headless Chromium against
`einmo-review-server --tcp` on a scratch suite whose baseline was promoted
with `--post-quantum`: the signer lines read `stage:output: key 3adabcc9…`
and `stage:output: key 1065adf9…, post-quantum`, with no console or page
errors, and `scripts/review_page_browser_check.js` (a full review by
keyboard and mouse) passed. No other browser was tried.

**Independent review (2026-12-29).** A second agent, given the diff and
told to forge a stamp, pass a gate without the right signer, misuse
`restamp`, and find departures from RFC 10073, reported no forgery and no
gate bypass. It read `fips204`'s source and confirmed the calls do what
this code assumes (deterministic signing with `rnd = 0`, full public-key
validation on decode). Its findings, and what was done:

| Finding | Done |
|---|---|
| The census's list of publicly known keys lacked the composite computer key, so such a stamp was classed "unknown" rather than "anonymous" (the verified gate was not affected: it asks `is_computer_key`) | Fixed; `restamping_with_the_empty_passphrase_is_still_the_computer_key` now checks the census |
| The Ed25519 half was verified non-strictly, unlike version-1 stamps | Fixed: `verify_strict` |
| `restamp`'s doc comment could be read as all-or-nothing | Reworded: a storage failure part-way leaves earlier artifacts stamped; rerunning finishes |
| A stamp line need not be in canonical form: extra JSON fields or spacing are accepted and unsigned. Not new in this prototype | Confirmed by hand; to be fixed on `jia` (ledger D89) |

19. **A post-quantum `minimum_suite` implies the second stamp on
    promotion**, as if `also_stamp_suite` were set to it: otherwise every
    promotion would fail the gate until restamped
    (`a_post_quantum_minimum_makes_promotions_add_the_stamp`).

Not done yet on the branch: promotion that makes only claim stamps; a
a reviewer key per suite; suite statuses with dates built into the
registry (`EIMP-91` §S.6) — `minimum_suite` is the repository's own
switch, not the dated schedule. The vector
was not compared with the RFC's own appendix.

## A defect found after merging `jia` (2026-12-29)

`jia` gained the rule that a file no stage stamp vouches for is unsigned
(ledger D105, `docs/eimp/EIMP-41.workfile.evidence-ledger.md`). Merged here,
that rule counted only version-1 stage stamps, so a file whose only stage
stamp was a post-quantum claim stamp was refused as unsigned. No test built
such a file; the `EIMP-12` prototype's first delegation did. Fixed:
`Stamp::signs_content` (`src/signature.rs`) counts either kind, and
`verify_bytes` (`src/verify.rs`) and `EinmoFile::chain_valid`
(`src/format.rs`) use it. Test:
`an_envelope_signed_only_by_a_claim_stamp_verifies`.

## A second independent review, 2026-12-29: a forgery, fixed; what is open

A second agent, given the code and the specification but not the reasoning
behind them, attacked this branch and reproduced each finding with the
built binary. **It contradicts the earlier statement in this file that an
independent review found "no forgery and no gate bypass", and choices 5,
11, 13, 14 and 16 of §"The prototype branch" were wrong as written.**

**1. Anyone could make a key the gates read as the reviewer's (high;
fixed).** A signer was named by a prefix of the public key. The first 32
bytes of a composite key are the ML-DSA half's matrix seed (`rho`), which
whoever makes the key chooses. The reviewer made a working ML-DSA-65 key
beginning with another person's key and a `stage:verified` stamp under it;
the verified gate passed, `census` said `reviewer`, and
`confirm-signatures` matched. It worked against a suite configured only
with a version-1 reviewer key, so merging the branch as it stood would
have weakened existing suites.

Fix: a key that is not a version-1 key is **named by the SHA-256 of the
whole key** (`composite::fingerprint`), and a configured prefix is compared
with that name (`signature::signer_identity`), at every place a signer is
matched: the verified gate, the reviewer-below-verified rule, checkers,
`census`, `confirm-signatures`, and the promotion-time refusal. `show
--full-keys`, `census --json` and `restamp --json` print the name
(`signer`). The reviewer's three forged suites now fail the gate; a unit
test (`a_composite_key_is_not_named_by_its_leading_bytes`) holds it.

Consequences, each the maintainer's to weigh:

- `reviewer_key_prefix` held one name, so a suite that set
  `minimum_suite` had to swap the name in `einmo.toml` at the same moment.
  **Decided by the maintainer, 2026-12-30: allow a list.**
  `reviewer_key_prefix = ["<version-1 key>", "<post-quantum name>"]` names
  the same reviewer under each suite; either matches, and `minimum_suite`
  still decides which stamps count. One name written as a string is as
  before. Up the `einmo.toml` chain a nearer file may lengthen a name or
  leave one out, and may not add a key the file above does not name
  (`config::stricter_names`). `census` prints the names with "or" between
  them and its JSON has `reviewer_key_names`. Tests:
  `the_reviewer_may_be_named_by_a_list_of_their_keys`,
  `a_nearer_file_narrows_the_reviewers_names_and_cannot_add_one`,
  `one_einmo_toml_names_the_reviewer_through_a_migration` (end to end:
  before the minimum, minimum set too early, after). Not done: the library
  type still has `reviewer_key_prefix()` returning the first name. (README
  on this branch describes the list since 2026-12-30.)
- Nothing in a file links a reviewer's version-1 key to their composite
  key. The link is the passphrase, at `restamp`.

**2. `restamp` repeats a relabelled stamp (medium; open).** A version-1
stamp does not sign its stage name (`D31`). Where a reviewer's key signed
at `checked`, that stamp relabelled `stage:verified` is taken by `restamp`
as an attestation to repeat, and the result is a post-quantum attestation
that can no longer be told from a real one. `jia` already refuses the
reviewer's key below verified when `reviewer_key_prefix` is set, which
bounds this to suites that signed before naming a reviewer. A fix would
have `restamp` at verified list what it is about to sign and ask, as
`promote` does (choice 12 left that out). **Partly done, later the same
day:** `restamp … verified` now lists every artifact at verified, with the
warning, before the passphrase is asked for. It is a notice, not a check:
with `--passphrase` on the command line nothing waits for an answer, and
einmo itself still cannot tell a relabelled stamp from a real one.

**3. `minimum_suite` at output and checked is met by anyone's post-quantum
stamp (low; open, by design of those stages).**

**4. Without `minimum_suite`, removing the post-quantum stamp leaves a
valid version-1 file and nothing notices (low; inherent).** So
`--post-quantum` and `also_stamp_suite` protect nothing until
`minimum_suite` is set. This file did not say so before.

**Found on the way, on `jia`:** the seal's signer (`section_signer_prefix`)
is also named by a key prefix, and an SLH-DSA public key likewise begins
with a seed its maker chooses. See the evidence ledger.

**5. A stamp that cannot be relabelled was reported as if it could (low;
fixed 2026-12-30).** The rule "the reviewer's key signed below verified"
exists because a version-1 stamp does not sign its stage name. It also
reported the reviewer's post-quantum stamp at `checked`, which does sign
its stage name, in words untrue of it. Seen while running both prototype
branches' settings together. The rule now passes over a stamp that signs
its own stage name (`Stamp::signs_its_stage_name`); the version-1 stamp
beside it is still reported. Test:
`only_a_stamp_that_can_be_relabelled_is_reported_below_verified`, which
fails without the change.

What held: the composite construction against RFC 10073 as far as the
reviewer read it (not the appendix vectors); both halves must verify;
malformed keys and signatures; suite switching and unknown suites; key
derivation; `restamp` by another passphrase; the `einmo.toml` chain not
lowering `minimum_suite`.

## If this branch were merged: what changes, and for whom

**Merged into `jia` on 2026-12-30, on the maintainer's word** ("Yes, merge
it" for review coverage; "Accept post-quantum, merge it" for the stamp
format). The list below is what that merge changed.

Asked for by the maintainer on 2026-12-30 ("prepare a merge … do them all
progressively"); the maintainer's standing word on this branch is "Keep on
branch, I'll review". Merging, and moving `EIMP-91` out of `Draft`, are
the maintainer's.

- **A suite that sets nothing new**: every gate gives the result it gave
  before. Existing artifacts verify unchanged and are not rewritten; new
  promotions make the same version-1 stamps. The test suite's legacy
  fixtures pass untouched.
- **What an existing suite can newly be handed**: an artifact carrying a
  stamp line of a new kind (the claim stamp, choice 7), in a file that
  still begins `#einmo 1`. A version of einmo from before the merge does
  not know that line. That is a file-format addition, and the reason this
  is a protocol decision (`EIMP-91.md` §S.9).
- **Opt-in, each off unless set**: `einmo restamp`; `promote
  --post-quantum`; `[signing] also_stamp_suite`; `[crypto] minimum_suite`
  (with it, gates fail on artifacts whose stage stamps are all under an
  older suite); `reviewer_key_prefix` as a list.
- **Output that changes for everyone**: `einmo show` prints `suite=` on
  claim stamps; `einmo census` counts stamps per suite, in text and JSON;
  the review server's stamp entries gain `suite` and `post_quantum`.
  Additions only.
- **Size**: each post-quantum stamp adds about 9 kB to its artifact.
- **Dependencies**: one, `fips204` 0.5.2 (ML-DSA-65), by the author of the
  `fips205` crate `jia` already uses for seals. It claims no independent
  audit. The composite construction on top of it is einmo's code
  (`src/composite.rs`, about 500 lines), checked against the RFC's
  published vector and a second implementation
  (`scripts/eimp91_crosscheck`).
- **The library**: a new public module `composite`; `SignatureSuite`,
  `SuiteStatus` and `RestampReport` exported; `TestConfig` gains the
  minimum suite and the reviewer's name list; one new `Problem` variant,
  `BelowMinimumSuite` (a `match` over `Problem` without a wildcard arm
  stops compiling).
- **Open, from the second review, and not fixable by a patch**: `restamp`
  cannot tell a relabelled version-1 stamp from a real one (finding 2 — it
  now lists what it will sign at verified); `minimum_suite` at `output`
  and `checked` is met by anyone's post-quantum stamp (finding 3); without
  `minimum_suite` a post-quantum stamp can be removed unnoticed (finding
  4).
- **The plan** (`docs/eimp/EIMP-91.plan.md`): its protocol gate is
  unanswered and no box is checked. The branch names one thing
  differently: the plan's `einmo audit-crypto` is `einmo census` here.
  The plan's status schedule (dates for deprecating the legacy suite) is
  not built: on the branch the legacy suite is accepted indefinitely.
- **The agent-identity branch** (`eimp-12-agent-identity-prototype`) is
  built on this one and cannot merge before it.

## Last Updated

**Date**: 2026-12-30 (merged)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Noted that the branch was merged into `jia` on the
maintainer's word of 2026-12-30.

**Date**: 2026-12-30 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Second review section, item 5: the reviewer's post-quantum
stamp below verified is no longer reported as relabellable.

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "If this branch were merged: what changes, and for
whom"; noted that the README on the branch now describes the reviewer's
name list.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: `reviewer_key_prefix` may be a list (the maintainer's
decision): what was built, the tests, and what was not done.

**Date**: 2026-12-29 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Finding 2 of the second review: `restamp` at verified lists
what is there before signing; what that does and does not do.

**Date**: 2026-12-29 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "A second independent review": the forged-reviewer-key
finding and its fix (a composite key is named by the hash of the whole
key), three open findings, and which earlier statements here were wrong.

**Date**: 2026-12-29 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "A defect found after merging `jia`": a file signed only
by a claim stamp was read as unsigned; fixed and tested.

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "The prototype branch": what steps 1 to 3 contain and
the nineteen choices made in them (16 revised), and an independent review.

**Date**: 2026-12-28 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added §"Composite test vector": the prototype's construction
verifies the working group's ML-DSA-65 + Ed25519 vector under both libraries
and rejects the wrong context and an altered message. Narrowed the matching
limit and stated the vector's provenance.

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added §"NIST test vectors": both candidate libraries pass every
ML-DSA-65 external-pure ACVP sample vector (70 in all). Narrowed the
corresponding limit to what is still unchecked.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial evidence: cross-implementation agreement on ML-DSA-65,
measured composite sizes and timings, and a survey of candidate crates with
what each says about audits.
