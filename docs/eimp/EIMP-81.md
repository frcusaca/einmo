---
eimp: D18
title: Envelope, attestation, and suite-evidence hardening
author: OpenAI Codex (GPT-5) <noreply@openai.com>
status: Draft
type: Standards
created: 2026-08-30
supersedes: []
begun: [ ]
---

# EIMP-81: Envelope, attestation, and suite-evidence hardening

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.**

## Reconciliation on jia — 2026-09-21

@agent: Imported from original EIMP-71 on `eimp-71-evidence-hardening`
(`017c31c`) as EIMP 81; existing EIMPs 21 and 31
are unchanged. References to the imported program use the new identifiers.
Historical branch names, test names, dates, and run records remain provenance,
not proof that branch-only changes are present on jia. Execute new work on
`jia`; do not resume or create a worktree from this document.

@agent: This import preserves the Draft design and open implementation tasks.
EIMP 11's urgent corrections are complete; stronger protocol, recovery, and
operational guarantees remain work to do. Original test targets not present
on jia must be written test-first, not counted as passing coverage.

## Abstract

EIMP 81 hardens einmo's cryptographic evidence boundary after EIMP 11's urgent
complete-verified-stamp correction. It defines strict versioned envelope and
stamp grammar, explicit signed immediate-predecessor evidence, order-independent
reviewer authorization over the complete verified-stamp set, validated metadata
and honest passphrase-score types, and a new outcome-bearing final-suite record
integrated into verification and reports. The existing stage-specific
`.section.sig` remains distinct and is not silently reinterpreted.

## Motivation

Current signatures validly authenticate their defined bytes, but several
stronger readings are unsupported:

- prior stamp lines are verified through canonical reserialization rather than
  their exact raw bytes;
- stamp parsing permits empty, duplicate, arbitrary-role, and arbitrary-order
  chains;
- a promotion does not encode an explicit source-stage/source-digest/source
  signature tuple or bind the artifact to its stage location;
- the original audit found first-stamp-only policy and missing-role acceptance;
  EIMP 11 Phase 1B has corrected those defects on jia, while stronger
  authorization policy remains this EIMP's responsibility;
- public deterministic keys and passphrase compression scores do not establish
  identity, humanity, or entropy; and
- `.section.sig` covers one stage's ordered identifiers and full artifact
  bytes, but not gate outcomes or expected signer, and is not a gate/report
  input.

Documentation cannot turn these gaps into guarantees. A versioned protocol,
authorization policy, compatibility inventory, and test vectors must define
the stronger evidence before code or migration.

## Impact Overview

### Einmo Library User Experience changes

Parsing and verification reject structurally invalid or ambiguous envelopes
with typed errors. Promotion exposes explicit predecessor evidence. Reviewer
policy evaluates all verified-role stamps and distinguishes absent evidence,
invalid evidence, prohibited signer, unexpected signer, and satisfied policy.
A final-suite verification API reports valid/invalid/absent evidence and the
exact cases and affirmative outcomes covered.

### Einmo Integration changes

Wire-format changes require a versioned compatibility rule and possibly
re-promotion/re-signing; old signed bytes are never normalized in place.
CLI, JSON, review/server/TUI, and reports gain explicit predecessor, reviewer,
and final-suite outcomes. `.section.sig` remains a stage integrity artifact.
Fuzz/property corpora and compatibility fixtures become required gates.

### Einmo Development changes

Wire DTOs convert into validated domain types before trust. Signed byte
construction has one authority and explicit domain separation. Reviewer policy
is a pure order-independent operation over the complete stamp set. Final-suite
coverage includes ordered identity, artifact evidence, and affirmative gate
outcomes. Any future claim must name covered bytes, authorization, absence and
failure semantics, compatibility, and non-claims.

### Migration

1. Inventory every committed envelope and `.section.sig` form and classify
   which version/grammar produced it.
2. Back up signed artifacts; never hand-edit them.
3. Ship a read-only compatibility verifier for accepted legacy forms with
   explicit weaker-claim reporting.
4. Generate/promote/re-sign through the CLI to create new-version artifacts
   where stronger predecessor/reviewer evidence is required.
5. Create final-suite evidence only after all included artifacts and gate
   outcomes verify under the new policy.
6. Validate old and new corpora side-by-side; rollback restores backed-up bytes
   and disables new-only policy, never rewrites signatures.
7. Remove legacy verification only after a dated support decision and corpus
   audit find no supported old artifacts.

## Specification

### S.1 — Scope, dependency, and non-claims

EIMP 11 Phase 1B first fixes the urgent current gate to evaluate the complete
verified-role set and require the intended evidence under existing format
semantics. EIMP 81 then owns EIMP 11 §§S.13, S.15, S.16 and plan Phases
4A/4C/4D plus EIMP 41 discrepancies D3–D6 and D8–D15.

This EIMP does not own transactions, durability, source-repository provenance,
Git/CI/release policy, password entropy, identity proof, or Merkle performance.
EIMP 5 retains performance restructuring. A cryptographic signature identifies
a key and covered message; authorization is a separate explicit policy.

### S.2 — Proposed steady state — parse, verify, authorize, aggregate

1. A caller reads bytes into a version-specific wire parser that rejects
   malformed, ambiguous, duplicate, missing-required, out-of-order, unknown, or
   trailing data according to that version.
2. The parser preserves every signed byte range exactly or invokes one
   documented canonicalization algorithm before signing and verification; it
   never mixes raw envelope bytes with silently normalized prior stamp records.
3. Validated domain construction enforces metadata, section declarations,
   stamp roles, uniqueness, order, and predecessor representation before any
   signature is trusted.
4. Signature verification authenticates the exact versioned messages and
   returns verified evidence types inaccessible through untrusted constructors.
5. Promotion signs an explicit immediate-predecessor record naming source
   stage, digest/bytes commitment, predecessor signature material, destination
   stage, and protocol domain. Location/stage mismatch is rejected.
6. Reviewer authorization evaluates the complete verified-role set
   independently of line order, requires configured evidence, rejects every
   prohibited computer-key stamp, and reports all unexpected/missing signer
   facts.
7. Final-suite construction consumes a frozen ordered case set, verified
   artifact evidence, each required adjacent gate's affirmative outcome,
   reviewer-policy result, and coverage/policy version. It signs one
   domain-separated record with an authorized suite signer.
8. Verification/reporting distinguishes absent final-suite evidence from
   malformed/invalid evidence and from a valid record with failing or stale
   covered outcomes. No result implies Git, source, CI, release, or durability
   policy.
9. Contributors extend wire/evidence versions with compatibility fixtures,
   property/fuzz tests, claim-matrix updates, and migration instructions.

### S.3 — Strict versioned envelope and stamp grammar

Before selecting exact new bytes, the implementation inventories existing
forms and publishes golden vectors. The accepted grammar must specify:

- version discriminator and unknown-version failure;
- byte-exact header, metadata, separator, section, STAMPS, and trailing-data
  rules;
- required and unique metadata fields with validated domain constructors;
- declared section count/order and separator collision rules;
- required stamp roles, allowed multiplicity, ordering, and key syntax;
- whether each stamp signs a raw prefix or one normative canonical message;
- whether co-signatures share a role and how their set is ordered without
  changing authorization; and
- legacy acceptance, weaker claim, and removal policy.

No signed legacy envelope is “fixed” by parsing and reserializing it. Format
conversion produces new bytes and new signatures.

### S.4 — Immediate-predecessor evidence

The versioned destination-stage signed message includes:

```text
protocol-domain
source-stage
source-artifact-digest
source-chain-or-terminal-stamp commitment
destination-stage
destination-body commitment
case identity
```

The exact digest and encoding are frozen only after test vectors and
cryptographic review. The relation proves the immediate source represented by
those fields; it does not prove repository commit, evaluator binary,
dependency resolution, or that the source ever occupied an external Git
history. Transaction receipts may reference the same evidence but do not
become cryptographic authority.

Co-signing equal content signs current destination assent under the current
valid chain. It must not be described as re-proving a stale source unless the
new signed predecessor representation actually does so.

### S.5 — Reviewer authorization

Policy input is the complete verified-role stamp set plus configured required
and prohibited signer rules. Verdict is invariant under stamp order. At
minimum:

- zero verified-role stamps is `MissingRequiredAttestation`;
- any invalid verified-role stamp invalidates evidence;
- any known computer-key verified stamp is prohibited, regardless of position;
- configured reviewer/signer requirements must be satisfied explicitly;
- duplicate identical signer evidence has defined idempotent handling;
- unexpected-but-valid signers are reported according to the chosen allowlist
  policy; and
- multi-reviewer requirements use key identifiers/prefix rules with collision
  and ambiguity handling.

“Human” remains a policy label for configured authorization plus computer-key
exclusion, not a fact derivable from passphrase non-emptiness.

### S.6 — Honest score and metadata types

Compression-derived passphrase comparison remains an advisory corpus-relative
score. API types, field names, CLI text, JSON schema, and tests must not call it
entropy, strength, uniqueness guarantee, identity, or proof of humanity.
Finite status/role/encoding/stage words become enums; validated constructors
reject malformed timestamps, hashes, section declarations, key prefixes, and
metadata values before signing.

### S.7 — Outcome-bearing final-suite evidence

The new record is distinct from `.section.sig` and contains, in a frozen
canonical order:

- suite identity and evidence-format/policy version;
- ordered case identifiers;
- each case's covered stage artifact digest or full-byte commitment;
- affirmative results for every required adjacent gate;
- required reviewer-policy outcome;
- any explicitly included flagged/advisory policy outcome;
- creation time kind and signer key identifier; and
- a domain-separated signature by an expected suite signer.

Adding/removing/reordering a case, changing an artifact, changing a required
outcome, changing policy version, or signing with an unauthorized key fails.
An empty corpus is refused. Absence is a first-class `NotPresent` result and
cannot be silently treated as green. The record is consumed by an explicit
verification/report path; whether external CI/release policy requires it
remains external.

### S.8 — Protocol decision gate (@human)

@agent: Before asking for acceptance, present the legacy corpus inventory,
wire/test vectors, exact signed messages and domains, reviewer truth table,
final-suite schema/coverage, compatibility and rollback, all four impact
aspects, and independent cryptographic review findings.

@human: Approve or amend the protocol version, raw-versus-canonical signed-byte
choice, predecessor commitment, reviewer allow/prohibit policy, final-suite
coverage, signer authorization, and legacy support window. No production
format change begins before this decision.

## Test Plan

- Table-driven invalid envelope corpus covers unknown/duplicate/missing fields,
  separators, section declarations, stamp roles/order/multiplicity, trailing
  bytes, and version compatibility.
- Golden vectors and raw-byte mutations prove every signed range, including
  prior stamps and predecessor records.
- Property tests prove serialize/parse/verify round trips; fuzz targets cover
  arbitrary envelope bytes, JSON stamp lines, separators, metadata, and suite
  evidence.
- Reviewer truth tables cover human→computer, computer→human, duplicate,
  missing, invalid, unexpected, required multi-signer, and order permutations.
- Final-suite tests cover case order/add/remove/tamper, outcomes, absent/invalid
  records, expected signer, empty corpus, and report integration.
- Compatibility tests retain exact legacy bytes and assert their explicitly
  weaker claims.

## Rejected Alternatives

### A. Reinterpret current `.section.sig` as final-suite approval

Rejected. It has no gate outcomes or expected-signer policy and is not a
verification/report input.

### B. Treat any non-computer key as human

Rejected. Key inequality from one public deterministic key is not identity or
authorization.

### C. Canonicalize legacy signed bytes during verification

Rejected. It would authenticate a representation different from the bytes the
user encountered unless that legacy version already normatively defined the
canonical message.

### D. Put source-repository SHA into this protocol without a threat model

Rejected. Repository identity, dirty tree, dependencies, submodules, evaluator
identity, and unavailable remotes require the deferred source-provenance EIMP.

## Open Questions

- What exact version discriminator and compatibility window should be accepted?
- Are prior stamp records covered as raw bytes or a new explicitly canonical
  message?
- What digest/commitment and domain-separated encoding represent an immediate
  predecessor?
- Is reviewer authorization an exact allowlist, threshold, named required set,
  or another tested policy?
- What file name/schema and expected-signer source own final-suite evidence?

## References

- EIMP 11 §§S.13, S.15, S.16 and Phase 1B.
- EIMP 41 evidence/ownership ledgers and current claim matrix.
- EIMP 1 current `CorpusSigner`; EIMP 5 performance ownership.
- `src/format.rs`, `src/signature.rs`, `src/einmo_suite.rs`,
  `src/corpus_signer.rs`, and `src/config.rs`.
- RFC 8785 as a canonicalization reference, not an automatically selected
  envelope encoding.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the expanded Gate-B-approved evidence-hardening proposal:
strict versioned envelopes, explicit predecessor evidence, complete-set
reviewer authorization, honest score/metadata types, distinct outcome-bearing
final-suite evidence, compatibility migration, and a pre-implementation
protocol review gate.
