---
eimp: D19
title: Cryptographic agility and post-quantum stamp signatures
author: Claude Code (Fable 5.2) <noreply@anthropic.com>
status: Draft
type: Standards
created: 2026-12-28
supersedes: []
begun: [ ]
---

# EIMP-91: Cryptographic agility and post-quantum stamp signatures

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.**

## Abstract

Every per-artifact claim einmo makes — that a baseline was accepted, that it
was reviewed, that a reviewer attested — rests today on one Ed25519 signature
per stamp, and a stamp does not say which algorithm made it. This EIMP
proposes two things, in order. First, **agility**: each stamp names a
registered *signature suite* inside its signed bytes, verification applies an
explicit acceptance policy to that name, and a corpus can be re-attested under
a newer suite without discarding its history. Second, **a post-quantum
suite**: a hybrid of Ed25519 and ML-DSA (FIPS 204) becomes the suite new
stamps are made under, with a published schedule for when Ed25519-only stamps
stop being accepted. The agility mechanism is the durable part; the first
post-quantum suite is its first use, not its last.

This is a **Draft for the maintainer's decision**. It changes the signed wire
format and the cryptographic protocol, so nothing in it is implemented until
the protocol gate in §S.9 is passed. It is written against the maintainer's
standing goal (2026-12-28) that einmo be "PQC secure by continuously upgrading
its crypto protocols to national standards" with "an upgrade path for
upgrading crypto protocols when an enhancement is required".

## Motivation

**What einmo signs with today** (read from the code on `jia`, 2026-12-28):

| Use | Algorithm | Where | Named on the wire? |
|---|---|---|---|
| Every stamp (`compiled`, `configured`, `stage:*`) | Ed25519 (`ed25519-dalek` 2) | `src/signature.rs` | **No.** `StampWire` is `key, pubkey, signs, signature, produced_by, timestamp`. |
| Stamp key derivation | Argon2id, m=19 456 KiB, t=2, p=1, salt `einmo:stamp-key:v1` | `src/signature.rs` | No (the salt's `v1` is not recorded in the artifact). |
| Stage section signature (`.section.sig`) | SLH-DSA-SHA2-256s (FIPS 205, `fips205` 0.4) | `src/corpus_signer.rs` | **Yes** — `slh_dsa_sha2_256s` is recorded and checked. |
| Digests, `producer-diff`, self-check | SHA-256 | several | No. |
| In-memory key wrapping | XChaCha20-Poly1305 | `src/signature.rs` | Not on the wire. |

Three consequences follow.

1. **The claim that matters most is the one a quantum adversary can forge.**
   `stage:verified` is einmo's reviewer attestation. It is an Ed25519
   signature and nothing else. An adversary able to recover an Ed25519 private
   key from its public key — which every stamp publishes — can produce a
   stamp indistinguishable from the reviewer's. The one post-quantum signature
   einmo has, the stage section signature, is optional, carries no signer
   policy, and is not consumed by any gate (`EIMP-41`, ledger D14).
2. **There is no way to tell an old claim from a new one by its strength.**
   Because a stamp does not name its algorithm, a verifier cannot say "accept
   only stamps at least this strong", and a corpus cannot be upgraded
   gradually: any change to the algorithm is a flag day for every artifact.
3. **The evidence is long-lived.** Signed baselines are committed and kept.
   An attestation made today is meant to be relied on for years, which is
   exactly the horizon the national transition schedules address. NIST IR 8547
   (final, October 2026) states that NIST "will instead deprecate all
   quantum-vulnerable digital signature algorithms after 2030 and disallow
   their use under NIST standards and guidelines after 2035", and its Table 2
   lists EdDSA by name with exactly that transition.

**After this EIMP**, a stamp says what made it; a verifier states what it
accepts; new stamps are post-quantum; an old corpus is brought forward by
re-attestation rather than by rewriting history; and the next algorithm
change — whichever standard or break prompts it — is a registry entry and a
schedule, not a redesign.

## Impact Overview

### Einmo Library User Experience changes

- New public type `SignatureSuite` (an enum of registered suites) and
  `SuiteStatus`; `Stamp` gains `suite()`. Existing accessors keep working.
- `TestConfig` gains an acceptance policy
  (`with_minimum_suite(SignatureSuite)`); the default follows the registry.
- New `Problem` variants report a stamp whose suite is below policy,
  deprecated, or unknown — distinct from an invalid signature.
- Verification of existing `#einmo 1` artifacts is unchanged until the
  schedule in §S.6 says otherwise.

### Einmo Integration changes

- **File format:** a new envelope version whose stamps carry a `suite` field.
  This is the format change `EIMP-81` §S.3 already anticipates; the two must
  land as one version (§S.1).
- **Artifact size:** a hybrid stamp is roughly 7 KB of base64 (§S.4) where an
  Ed25519 stamp is about 0.4 KB. A five-stamp envelope grows by ~35 KB.
- **CLI:** `einmo show` prints each stamp's suite; `einmo verify` reports
  suite-policy problems; two new verbs, `einmo restamp` and
  `einmo audit-crypto` (§S.5, §S.7). All accept `--json`.
- **Configuration:** `einmo.toml` gains `[crypto] minimum_suite`.
- **Dependencies:** one new cryptographic crate for ML-DSA. This is a
  security-critical dependency and is chosen at the protocol gate, not here.
- **Docs:** README §"Current integrity claims and boundaries" gains the
  suite dimension; the claim matrix (`EIMP-41` §S.3) is updated with it.

### Einmo Development changes

- All algorithm-specific code moves behind one internal trait, so adding a
  suite is: implement the trait, register the suite, add golden vectors, set
  its status. No call site names an algorithm.
- Every suite ships **golden test vectors** (fixed key, fixed message, fixed
  signature bytes) committed as fixtures. A dependency bump that changes any
  output fails a test, the same discipline the pinned Argon2id constants
  already follow (`rust_instructions.md` §"Cryptographic and
  security-sensitive code").
- New vocabulary — *suite*, *suite status*, *acceptance policy*,
  *re-attestation* — is defined once, in §S.2.
- A suite's status changes are release events with changelog entries.

### Migration

For a repository holding `#einmo 1` artifacts, once this EIMP ships:

1. Upgrade einmo. Existing artifacts keep verifying; nothing is rewritten.
2. Run `einmo audit-crypto <suite>` to see the suite census per stage.
3. New promotions are made under the current suite automatically.
4. To bring existing attestations forward, each role holder runs
   `einmo restamp <suite> <stage>` under their own key (§S.5). The reviewer's
   re-attestation is the one that cannot be delegated.
5. When the census shows every artifact carries an acceptable stamp for each
   stage, set `[crypto] minimum_suite` to the current suite so the gates
   enforce it.
6. Rollback before step 5 is "do nothing": restamping only appends.

No step requires regenerating results or discarding the legacy stamps.

## Specification

### S.1 — Scope, dependencies, and non-claims

This EIMP owns: the suite identifier and its place in the signed bytes; the
suite registry and status lifecycle; the acceptance policy; the first
post-quantum suite; re-attestation; and the corpus census.

It **depends on `EIMP-81`**, which owns the strict versioned envelope and
stamp grammar (§S.3 there) and the protocol decision gate (§S.8 there). A
signed-format change is expensive for every user, so the suite field must be
part of the *same* new envelope version as `EIMP-81`'s grammar, decided at
one gate. If `EIMP-81` is not ready, Phases 0–1 of this plan (inventory,
vectors, internal registry — no wire change) can still proceed.

It does **not** own: reviewer authorization policy (`EIMP-81` §S.5);
evidence that a signer is a present human, or the identity of a signing
agent (see §Open Questions — proposed as separate EIMPs); Merkle
restructuring (`EIMP-5`); or transport encryption, which einmo does not do.

Non-claims that survive this EIMP: a post-quantum signature still identifies
a key, not a person; and re-attestation made *after* an algorithm is broken
cannot restore trust in claims made under it (§S.5).

### S.2 — Proposed steady state — name, sign, accept, upgrade

Terms, used throughout:

- **Suite** — one registered, immutable bundle: signature algorithm and
  parameter set, hash, key-derivation function and parameters, and the
  domain-separation labels. It has a short ASCII identifier, e.g.
  `ed25519-argon2id-v1`.
- **Suite status** — `Current` (new stamps are made under it), `Accepted`
  (verifies without comment), `Deprecated` (verifies, and is reported), or
  `Disallowed` (fails the gate). At most one suite is `Current`.
- **Acceptance policy** — the weakest status, or the specific minimum suite,
  a verifier will accept for a given stamp role.
- **Re-attestation** — a role holder appending a new stamp, under the
  current suite, to an artifact they already stamped under an older one.

The lifecycle:

1. **A signer promotes.** Einmo derives the key for the `Current` suite from
   the signer's passphrase and appends a stamp whose signed message includes
   the suite identifier. The signer does nothing new.
2. **A verifier reads.** Each stamp is parsed, its suite looked up in the
   registry, and its signature verified by that suite's implementation. An
   unknown suite is an error, never a skip.
3. **The verifier applies policy.** Signature validity and suite
   acceptability are separate results. A valid stamp in a `Deprecated` suite
   is reported; a valid stamp in a `Disallowed` suite fails the gate with a
   problem that names the suite and the remedy (re-attest).
4. **A standard changes, or an algorithm weakens.** A new suite is
   registered and made `Current` in an einmo release. The previous one
   becomes `Accepted`, with a published date on which it becomes
   `Deprecated` and a later one on which it becomes `Disallowed`.
5. **A repository upgrades.** `einmo audit-crypto` shows which artifacts
   carry which suites; role holders re-attest; the repository raises its own
   `minimum_suite` when the census is clean (§Migration).
6. **A contributor adds a suite.** Implement the internal trait, add golden
   vectors, register it as `Accepted`, and propose its promotion to
   `Current` in an EIMP amendment that names the standard it follows.

Failure and recovery: an artifact with an unknown or disallowed suite is
refused exactly like a tampered one, with a different message; the recovery
is re-attestation by the role holder, never an automated re-sign by einmo.

### S.3 — The suite identifier in the signed bytes

Each stamp in the new envelope version carries `"suite": "<identifier>"`.
The identifier is part of the message that stamp's signature covers, so it
cannot be altered or stripped without invalidating the signature — the
standard defence against algorithm-confusion and downgrade.

`#einmo 1` stamps have no such field. They are read as the implicit legacy
suite `ed25519-argon2id-v1`, and that reading is the *only* place an absent
field is tolerated: a stamp in the new envelope version without a `suite`
field is malformed.

```rust
/// A registered signature suite. The identifier is the wire form.
#[non_exhaustive]
pub enum SignatureSuite {
    /// Legacy: Ed25519, Argon2id-derived. Implicit in `#einmo 1`.
    Ed25519Argon2idV1,
    // The first post-quantum suite; exact name and parameters fixed at §S.9.
    // MlDsa65Ed25519HybridV1,
}

pub enum SuiteStatus { Current, Accepted, Deprecated, Disallowed }

impl SignatureSuite {
    pub fn identifier(self) -> &'static str;
    pub fn status(self) -> SuiteStatus;
    pub fn from_identifier(s: &str) -> Result<Self, EinmoError>; // unknown is an error
}
```

### S.4 — The first post-quantum suite: a hybrid

New stamps are made under a **hybrid** suite: an Ed25519 signature *and* an
ML-DSA signature over the same domain-separated message, and a stamp
verifies only if **both** do.

Why hybrid rather than ML-DSA alone: ML-DSA is new, and its implementations
are newer. A hybrid is no weaker than Ed25519 is today if ML-DSA or its
implementation fails, and no weaker than ML-DSA if Ed25519 falls to a
quantum adversary. NIST IR 8547 §3.2.2 addresses this directly: verification
of a dual signature "requires all of the component signatures to be
successfully verified", and "Existing NIST standards and guidelines
accommodate their use provided that at least one component digital signature
algorithm is NIST-approved." It also cautions that hybrids "add complexity"
and "are typically expected to be temporary measures" — which is the case
for making the classical half removable by registry entry (Rejected
Alternative B).

Why ML-DSA for stamps rather than the SLH-DSA einmo already uses:

| Algorithm (standard) | Public key | Signature | Note |
|---|---|---|---|
| Ed25519 | 32 B | 64 B | today |
| ML-DSA-65 (FIPS 204) | 1 952 B | 3 309 B | candidate |
| ML-DSA-87 (FIPS 204) | 2 592 B | 4 627 B | candidate; the CNSA 2.0 parameter set |
| SLH-DSA-SHA2-256s (FIPS 205) | 64 B | 29 792 B | used for `.section.sig`; signing is slow |

An envelope carries a stamp per stage per signer. SLH-DSA's conservative
hash-based security is the right trade for one signature per stage (where
einmo uses it) and the wrong one for five or more per artifact.

**The composition is not to be invented here.** `rust_instructions.md`
forbids inventing cryptographic protocols. RFC 10073 (Standards Track,
November 2026), "Composite Module-Lattice-Based Digital Signature Algorithm
(ML-DSA) for Use in X.509 Public Key Infrastructure", defines exactly this
pairing as `id-MLDSA65-Ed25519-SHA512`: both components sign one message
representative built from a fixed prefix, the composite's label, a context,
and the SHA-512 of the message; the ML-DSA component takes the label as its
context for domain separation; the composite signature is the two
signatures concatenated. The proposal is to adopt that construction as
written — its combiner, its label, its pre-hash — and use only its
`context` input for einmo's own domain separation. Einmo does not need the
RFC's X.509 encoding, only its signature algorithm.

**This constrains the parameter choice.** RFC 10073 pairs ML-DSA-65 with
Ed25519. It defines **no** ML-DSA-87 + Ed25519 composite; ML-DSA-87 is paired
with Ed448, ECDSA P-384/P-521, and RSA. Choosing ML-DSA-87 therefore means
either a second classical algorithm (Ed448, and a migration of the classical
half as well) or a composition no standard defines. ML-DSA-65 with Ed25519 is
the only option that both keeps einmo's existing classical algorithm and
follows a published standard. NIST IR 8547 Table 3 rates ML-DSA-65 at
security category 3 and ML-DSA-87 at category 5.

Key derivation stays deterministic from the passphrase: each component key
is derived from an Argon2id output under a new, suite-specific,
domain-separated salt, as `corpus_signer.rs` already does for SLH-DSA. The
same passphrase therefore yields a different, unrelated key per suite — a
reviewer's identity under the new suite is a new public key, which is why
re-attestation (§S.5) and reviewer configuration (§S.8) must be designed
together.

### S.5 — Re-attestation: the upgrade path for existing evidence

Einmo already supports several stamps of one role on one artifact
(co-signing; `PromoteOutcome::CoSigned`), and each appended stamp signs all
bytes before it. Re-attestation is that mechanism, used deliberately:

```bash
einmo restamp my_suite checked            # re-attest the checked stage
einmo restamp my_suite verified --interactive
```

`restamp` verifies each artifact, confirms the caller's key under the
*legacy* suite matches an existing stamp of that role (you may only
re-attest what you attested), and appends a stamp of the same role under the
`Current` suite, derived from the same passphrase. It never changes body
bytes, never removes a stamp, and is idempotent.

The appended stamp covers the legacy stamps before it, so it also carries a
second claim: *as of this moment, the holder of this post-quantum key
affirms the artifact and its prior chain.* That is what makes it an upgrade.

Two limits, stated so nobody relies on more:

- Re-attestation must happen **before** the legacy algorithm is broken. A
  stamp appended afterwards by whoever holds the legacy key proves nothing,
  because by then anyone might.
- `stage:verified` cannot be re-attested by an agent. It needs the
  reviewer's passphrase, exactly as the original did.

A role holder who is no longer available cannot re-attest. That artifact
keeps its legacy stamp, and when the legacy suite is disallowed it must be
re-reviewed by someone who is. This is a real cost and is the reason the
schedule (§S.6) is long and published in advance.

### S.6 — Status schedule

The registry carries dates, and the dates ship in the code:

| Suite | At release | Proposed change |
|---|---|---|
| `ed25519-argon2id-v1` | `Accepted` | `Deprecated` on a date fixed at §S.9; `Disallowed` no later than the national disallowance date for EdDSA |
| first hybrid suite | `Current` | — |

NIST's vocabulary has a fourth status einmo deliberately does not give the
gate: **legacy use**, under which a disallowed algorithm "may only be used to
process already protected information (e.g., … to verify a digital
signature)". Verifying an old Ed25519 stamp is legacy use in that sense, and
`einmo audit-crypto` is einmo's legacy-use reader. But a *gate* that goes
green on such a stamp is making a present-tense claim on the strength of a
signature that may by then be forgeable, so the gate treats `Disallowed` as a
failure. That is stricter than the national guidance requires, on purpose.

A repository may be stricter than the registry at any time
(`minimum_suite`); it may not be laxer. There is deliberately no
"accept disallowed suites" switch: an audit that needs to read old evidence
uses `einmo audit-crypto`, which reports without gating.

### S.7 — The corpus census

> **Partly exists (2026-12-28).** `einmo census <work_dir> [--json]` and the
> library's `stamp_census` report, per stage, each signing key with a signer
> class, and the stamp count per suite — today always the one legacy suite,
> named `ed25519-argon2id-v1` by the constant `LEGACY_SIGNATURE_SUITE`. It
> was built ahead of this EIMP because it only reads. What this section adds
> to it is the per-suite, per-status breakdown, once more than one suite
> exists. The command is named `census`; `audit-crypto` below is the earlier
> working name and should be read as the same command.

```bash
einmo audit-crypto my_suite [--json]
```

For each stage: how many artifacts, and for each stamp role the count per
suite and status, plus the artifacts lacking any acceptable stamp for a
role. It answers "can I raise `minimum_suite` yet, and if not, which files
and which role holder?" It reads and reports; it changes nothing.

### S.8 — What this means for reviewer configuration

`with_reviewer_key_prefix` names an Ed25519 public key. Under a new suite the
same reviewer has a different key. Reviewer configuration therefore becomes
per-suite, and the verified gate's rule becomes: at least one
`stage:verified` stamp that is (a) in an acceptable suite and (b) from the
configured reviewer key *for that suite*. `EIMP-81` §S.5 owns reviewer
authorization; this EIMP contributes the requirement that its policy input
be keyed by suite, so the two do not have to be reconciled afterwards.

Two rules the prototype's second review added
(`EIMP-91.workfile.gate-evidence.md` §"A second independent review"):

- **A key is never named by its leading bytes.** An ML-DSA public key
  begins with a seed (`rho`) and an SLH-DSA key with `PK.seed`; whoever
  makes the key chooses them, so a prefix of such a key can be made to
  match anyone's. A key outside the version-1 suite is named by a hash of
  the whole key. The reviewer forged a passing verified gate against a
  suite that named only a version-1 key before this rule.
- **The reviewer is named by a list** (the maintainer's decision of
  2026-12-30): the same person's name under each suite, in one setting, so
  one `einmo.toml` serves through a migration. The acceptable-suite rule,
  not the list, decides which stamps count.

### S.9 — Protocol decision gate (@human)

Shared with `EIMP-81` §S.8. Before any wire change, the maintainer is
presented with, and approves or amends:

1. the suite identifier syntax and the exact signed message layout;
2. the hybrid's parameter set — ML-DSA-65 or ML-DSA-87;
3. the composition — the IETF composite construction as published, with its
   status confirmed against the RFC, or an alternative;
4. the ML-DSA implementation crate, with its audit status, maintenance, and
   `no_std`/constant-time posture;
5. the key-derivation choice for the new suite (§Open Questions);
6. the deprecation and disallowance dates;
7. golden vectors for the legacy suite and the proposed one; and
8. an independent cryptographic review of items 1–5.

No production format change begins before this decision.

**Decision, 2026-12-30.** Asked "The post-quantum branch (eimp-91) and the
agent-identity branch (eimp-12, built on it) each add a new kind of stamp
line that older einmo versions do not know … How do you want to proceed?",
the maintainer answered: **"Accept post-quantum, merge it"** — the claim
stamp as the prototype built it. The branch
`eimp-91-stamp-format-prototype` was merged into `jia` the same day. What
that settles, and what it does not:

| Item | State |
|---|---|
| 1. Identifier and signed message | As built: `mldsa65-ed25519-sha512-argon2id-v1`; the claim stamp, a new line inside `#einmo 1` (`EIMP-91.workfile.gate-evidence.md`, choices 1, 7, 8) |
| 2. Parameter set | ML-DSA-65 |
| 3. Composition | RFC 10073's `id-MLDSA65-Ed25519-SHA512`, checked against its published vector |
| 4. Crate | `fips204` 0.5.2; it claims no independent audit |
| 5. Key derivation | As built: einmo's own, one Argon2id run (choice 3) |
| 6. Deprecation and disallowance dates | **Not decided.** The legacy suite is accepted indefinitely |
| 7. Golden vectors | In the test suite, both suites |
| 8. Independent cryptographic review | **Not done in the sense meant here.** Two reviews by agents attacked the branch; no cryptographer has read it |

The agent-identity branch's statement record was not accepted by this
answer and stays on its branch. This EIMP's `status` line is unchanged:
the rest of it (the status schedule, a new envelope version, new stamps
made under the new suite by default) is still a draft.

## Test Plan

- **Golden vectors per suite** (the legacy suite's already exist — see Last
  Updated) — fixed passphrase → fixed public key; fixed
  message → signature that verifies; committed as fixtures. For the legacy
  suite these are written in Phase 0, before any code moves, so the refactor
  behind the internal trait is proven behavior-neutral.
- **Downgrade and confusion** — altering or removing a stamp's `suite` field
  fails verification; a stamp valid under one suite presented as another
  fails; an unknown suite is an error, not a skip.
- **Hybrid is an AND** — a stamp with a valid Ed25519 half and an invalid
  ML-DSA half fails, and vice versa.
- **Policy is separate from validity** — a valid legacy stamp is clean under
  an `Accepted` policy, reported under `Deprecated`, and a gate failure under
  `Disallowed`, with distinct `Problem` variants.
- **Re-attestation** — appends exactly one stamp per artifact per role; is
  idempotent; refuses a caller who holds no existing stamp of that role;
  leaves body bytes and prior stamps byte-identical; the result verifies
  under both suites.
- **Census** — counts match a hand-built mixed corpus; `--json` schema is
  pinned.
- **Legacy corpus** — the committed `zweimomo` fixtures, signed under
  `#einmo 1`, verify unchanged throughout.
- **Comprehensive test** — one walk: a legacy corpus with all three
  committed stages; audit shows legacy only; restamp checked and verified;
  audit shows both; raise `minimum_suite`; gates green; then strip a
  re-attestation from one artifact and the verified gate names that artifact
  and the suite.

Not cleanly testable: that the chosen algorithms are secure. That rests on
the standards and on the independent review at §S.9.

## Rejected Alternatives

### A. Switch every stamp to SLH-DSA, which einmo already has

It needs no new dependency and is the most conservative security assumption.
Rejected for stamps: at ~30 KB per signature an artifact with five stamps
carries ~150 KB of signatures, and signing is slow enough to dominate a
promotion. It remains the right choice where einmo already uses it.

### B. ML-DSA alone, without the Ed25519 half

Smaller and simpler. Rejected for the first suite: it would make einmo's
security depend entirely on an algorithm and implementations with a short
deployment history. A later suite may drop the classical half once that
history exists; agility is what makes that a small change.

### C. Add the algorithm without a suite identifier, by bumping the format version

"`#einmo 2` means ML-DSA." Rejected: it repeats today's problem one version
later. The next change would again be a flag day, mixed corpora could not be
described, and policy could only be expressed as a format version.

### D. Re-sign old artifacts automatically during upgrade

Have einmo replace legacy stamps with new ones. Rejected outright: einmo
cannot sign as the reviewer, and a tool that rewrote attestations would
destroy the property the stamps exist to provide. Only a role holder can
re-attest.

### E. Do nothing until a quantum computer is closer

Rejected: the evidence is long-lived, re-attestation only works before the
break, and reviewers leave. The cheap moment to add agility is before a
published format has users.

## Addendum (2026-12-28): the new stamp must sign its own claim

Found while auditing format version 1, and a requirement on whatever
signature suite this EIMP adopts — independent of the algorithm:

- A version-1 stage stamp signs the bytes before it and nothing of itself.
  Its `key` (the stage name), `timestamp` and `produced_by` are unsigned
  until a later stamp covers the line. Demonstrated on `jia`: a reviewer's
  `stage:checked` stamp re-labelled `stage:verified` passes the verified
  gate with that reviewer named (test
  `a_checked_stage_signature_can_be_relabelled_as_verified_in_this_format`;
  evidence ledger D31).
- A version-1 certification stamp (`compiled`, `configured`) signs only a
  public key, so it can be copied between artifacts.

**Requirement.** In the new suite, every stamp's signed message MUST bind,
with unambiguous encoding and a domain-separation label: the signature
suite identifier, the stamp's role (stage name), its timestamp and producer
string, the signer's public key, and the digest of all prior bytes. RFC 10073's
context string is the natural carrier for the domain label. A stamp that
verifies under one role must not verify under any other.

Version 1 cannot be repaired in place: changing what is signed invalidates
every existing signature. Until re-attestation, `jia` refuses to sign below
`verified` with the configured reviewer's key and reports such stamps at the
checked gate.

## Open Questions

- **Passphrase-derived keys under "national standards".** Argon2id is
  specified by RFC 9106, not by a NIST publication; a strict reading of
  "national standards" would require a NIST-approved KDF or keys that are not
  password-derived at all. Is the goal alignment of the *signature*
  algorithms, or of the whole suite?
- **ML-DSA-65 or ML-DSA-87?** 65 is smaller and is the only parameter set
  RFC 10073 pairs with Ed25519 (§S.4). 87 is, to the author's knowledge, the
  CNSA 2.0 parameter set (not re-verified), and would also move einmo's
  classical half to Ed448. Recommendation: ML-DSA-65 + Ed25519 unless einmo
  must meet CNSA 2.0 specifically.
- **(Partly answered 2026-12-28 — as an opt-in, not mandatory.)** `einmo
  seal` and `[signing] section_signer_prefix` now let a suite require a
  valid SLH-DSA seal over `verified/` by a named key; see README §"Sealing
  the verified stage". It was built ahead of this EIMP because it adds no
  format and changes no default. Whether it should become mandatory, extend
  to other stages, or carry outcomes is still open:
  **Should the stage section signature become mandatory evidence?** Einmo
  already has an SLH-DSA signature over a whole stage's bytes. With a signer
  policy and gate consumption (`EIMP-81` §S.7) it would give post-quantum
  integrity to an entire legacy corpus with one signature per stage — a much
  cheaper first step than restamping every artifact, though it attests the
  section signer, not each reviewer.
- **Trusted timestamps.** Re-attestation after a break is worthless; an
  independent timestamp proving a legacy stamp *existed before* the break
  would preserve it. Is that in scope for einmo, or left to Git and external
  services?
- **Human presence and agent identity.** The maintainer's goal also asks
  that einmo enforce a human in the loop cryptographically and identify the
  responsible agent. Neither is solved by a stronger signature: a
  passphrase can be handed to an agent, and every agent today signs with one
  well-known key. These are `EIMP-02` (presence) and `EIMP-12` (agent
  identity), drafted alongside this one and sharing its gate; the suite
  design here must not foreclose hardware-held or per-agent keys.

## References

- `EIMP-81` — strict versioned envelope and stamp grammar (§S.3), reviewer
  authorization (§S.5), outcome-bearing suite evidence (§S.7), protocol
  decision gate (§S.8). This EIMP extends its format version.
- `EIMP-41` — the claim matrix this EIMP adds a dimension to; ledger D8
  (public keys), D14 (section signature not consumed).
- `EIMP-5` — Merkle corpus signing; the section signature's future shape.
- `EIMP-1` §S.11 — the existing SLH-DSA section signature.
- `EIMP-91.workfile.gate-evidence.md` — measured sizes and timings, two
  ML-DSA implementations agreeing bit for bit, and a survey of candidate
  crates, gathered for the §S.9 gate.
- Code: `src/signature.rs` (`Stamp`, `StampWire`, `StageKeypair`, the pinned
  Argon2id constants), `src/corpus_signer.rs` (`PARAM_SET_ID`,
  `derive_slh_keypair`), `src/case.rs` (`PromoteOutcome::CoSigned`).
- External. **Read from the primary documents on 2026-12-28:**
  - NIST IR 8547, "Transition to Post-Quantum Cryptography Standards", final,
    October 2026 (`nvlpubs.nist.gov/nistpubs/ir/2026/NIST.IR.8547.pdf`) —
    §3.2.2 (hybrid signatures), §4.1 and Table 2 (EdDSA deprecated after 2030,
    disallowed after 2035), Table 3 (ML-DSA and SLH-DSA categories), and the
    definitions of deprecated, disallowed, and legacy use.
  - RFC 10073, Standards Track, November 2026 — the composite list and
    construction, from the first part of the document only; the security
    considerations and test vectors were not read.
  - FIPS 204, final 2024-08-13 (`csrc.nist.gov/pubs/fips/204/final`); the
    page carries a 2026-07-31 note that an errata spreadsheet lists minor
    issues to be corrected in a future revision.
- External. **Not verified against a primary document** — from secondary
  coverage or the author's knowledge; re-check at §S.9:
  - the SLH-DSA sizes in §S.4's table (the ML-DSA sizes are confirmed
    against an implementation's constants in
    `EIMP-91.workfile.gate-evidence.md`, not against FIPS 204 itself);
  - FIPS 205 (SLH-DSA) final August 2024; FIPS 206 (FN-DSA) still a draft and
    not proposed here;
  - CNSA 2.0's parameter requirements; RFC 9106 (Argon2);
  - federal deadlines earlier than 2035 for prioritized systems, which IR
    8547 attributes to an OMB memorandum and an executive order.

## Last Updated

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §S.9: recorded the maintainer's decision of 2026-12-30 to
accept the post-quantum stamp format as built and merge it, item by item,
with what it leaves undecided.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §S.8: two rules from the prototype's second independent review
— a key outside the version-1 suite is named by a hash of the whole key,
never its leading bytes; the reviewer is named by a list of their names.

**Date**: 2026-12-28 (9)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added an addendum: version-1 stamps do not sign their own stage
name, timestamp or producer, demonstrated by re-labelling; the new suite must
bind them. Draft content only; no status change.

**Date**: 2026-12-28 (8)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Note only — a prerequisite of any upgrade path is now on `jia`:
a version-1 einmo that meets a higher format version reports
`written-by-newer-einmo` ("upgrade einmo; do NOT regenerate") rather than a
bad signature. Before this, the first version-2 artifact would have been
reported as tampered by every binary not yet upgraded. No format or status
change.

**Date**: 2026-12-28 (7)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §Open Questions — recorded that an opt-in required seal over
`verified/` now exists, and what remains undecided.

**Date**: 2026-12-28 (6)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §S.7 — noted that a read-only census (`einmo census`) now exists
and what this EIMP still adds to it.

**Date**: 2026-12-28 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Linked the new gate-evidence workfile (prototype measurements
and candidate-crate survey).

**Date**: 2026-12-28 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Checked the standards claims against primary documents and
replaced reported status with quotations: NIST IR 8547 (final) on the
2030/2035 schedule for EdDSA, on hybrid signatures, and on legacy use; RFC
10073 on the composite construction. New finding recorded in §S.4 and §Open
Questions: RFC 10073 pairs Ed25519 only with ML-DSA-65, so choosing ML-DSA-87
would also change einmo's classical algorithm. §S.6 now says why einmo's gate
is stricter than NIST's "legacy use". §References separates what was read
from what was not.

**Date**: 2026-12-28 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §Open Questions now names `EIMP-02` and `EIMP-12` as the owners
of human presence and agent identity.

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Recorded that the legacy golden vectors §Test Plan calls for now
exist on `jia`, written ahead of this EIMP as ordinary regression tests (no
behavior change, no plan box checked): `signature::tests::golden_vector_*`
(computer key, stock compiled key, passphrase → seed/public key/signature,
salt domain separation — reproduced independently with `argon2-cffi` and
OpenSSL Ed25519), `corpus_signer::tests::golden_vector_passphrase_to_slh_dsa_public_key`
(not independently reproduced), and the `zweimomo` test
`every_committed_fixture_still_verifies_under_the_keys_that_signed_it`.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial draft, written against the maintainer's 2026-12-28 goal
for post-quantum security with an upgrade path. Nothing is implemented.
