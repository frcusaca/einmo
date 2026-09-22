---
eimp: D14
title: Integrity and provenance claims, stage semantics, and program decomposition
author: OpenAI Codex (GPT-5) <noreply@openai.com>
status: Implementing
type: Standards
created: 2026-08-27
supersedes: []
begun: [x]
---

# EIMP-41: Integrity and provenance claims, stage semantics, and program decomposition

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.** This is the
numbered realization of EIMP 11's design-local EIMP-A.

## Reconciliation on jia — 2026-09-21

@agent: Imported from original EIMP-31 on `eimp-31-integrity`
(`4c62c09`) as EIMP 41; existing EIMPs 21 and 31
are unchanged. References to the imported program use the new identifiers.
Historical branch names, test names, dates, and run records remain provenance,
not proof that branch-only changes are present on jia. Execute new work on
`jia`; do not resume or create a worktree from this document.

@agent: Gates A and B remain accepted. The historical audit and completed
checkboxes below describe the old branch, not today's jia. EIMP 11 Phase 1
has since fixed invalid destinations, complete-set verified checks, and both
illegal transitions; the old first-stamp/graph findings are not current bugs.
The charter's README/Rust documentation and five consistency tests have not
been integrated. Status is Implementing until the integration checklist in
[EIMP 41's plan](EIMP-41.plan.md#jia-integration--remaining-work) is complete.
Retention is now resolved by [EIMP 51 §S.7](EIMP-51.md#s7--incomplete-generation-policy-human):
option 3, explicit opt-in only, one private diagnostic per suite, seven days.

## Abstract

EIMP 41 defines einmo's integrity vocabulary before further transactional or
format work expands it. It produces a short, evidence-backed statement of what
each stage and its signatures mean to someone encountering an einmo repository:
what ran, what was accepted as a baseline, what was reviewed, what a human
attested, what the final suite signature covers, and what none of those claims
guarantees. It then uses that statement to assign or exclude the remaining
EIMP 11 work and related existing EIMPs, so later EIMPs have one owner and no
transaction, durability, Git, CI, or documentation concern silently becomes a
cryptographic claim.

## Motivation

Einmo already has a useful staged model, signed envelopes, adjacent gates, and
an intended suite-level signature. Its design documents describe these parts
from several angles, but a reader arriving at a repository should not have to
infer the security claim from a promotion command, a gate, and a historical
EIMP. They should be able to answer, in plain language: “What does this signed
artifact show, who made that statement, and what remains outside the claim?”

The distinction is consequential. A signature may establish that a named key
signed exact bytes; a verified stage may show that a configured human reviewer
attested reviewed results; and a suite signature may bind a defined set of
cases and affirmative results. None of those facts alone establishes that Git
retains history, that CI should merge, that a GitHub badge is accurate, that a
filesystem commit survives power loss, or that a result came from a particular
repository commit. Those are possible consumers or future provenance features,
not implications to smuggle into an einmo stamp.

EIMP 11 has accumulated candidates for transactional semantics, persistence,
operational reliability, envelope hardening, documentation, and optional
repository-SHA provenance. They are related to integrity, but they are not the
same claim. This EIMP establishes the vocabulary and ownership map that lets
each later proposal be smaller and enforceable.

## Historical @human review packet — accepted

This was the review packet for the first charter decision. No Rust or fixture
change is requested at this point. Please review these three proposed decisions
in order:

1. **Stage and suite claims:** in [§S.3](#s3--stage-and-gate-claim-matrix),
   are the proposed meanings of `generated`, `output`, `checked`, `verified`,
   and a final suite signature correct? In particular, confirm that `output`
   is only a reasonable-baseline acceptance, `checked` is not automatically a
   human claim, and `verified` is a human attestation only under the stated
   reviewer/computer-key policy.
2. **Provenance boundary:** in [§S.4](#s4--human-review-and-provenance-language),
   confirm that immediate predecessor evidence, repository-SHA provenance,
   durability/recovery, Git history, CI policy, releases, and status displays
   remain separate claims with the stated boundaries.
3. **Program split:** in [§S.5](#s5--eimp-ownership-and-decomposition-charter),
   approve, amend, merge, defer, or reject the proposed EIMP-B through EIMP-G
   ownership/order and the retained ownership of EIMPs 01, 1, 4, 8, 9, and 11.

@human: Reply against those numbered items, in prose or with inline edits. An
approval establishes the intended standard; it does not assert that every
sentence has already been proved against the current implementation. The
evidence audit in §S.2 must either substantiate, narrow, or hand off each
accepted statement before it becomes current-state documentation.

@agent: Treat the response as Gate A input. Record each accepted/amended claim
in the evidence ledger, do not create EIMP-B through EIMP-G, and do not change
authoritative user-facing claims until the audit makes the wording true.

@agent: Maintainer review recorded 2026-08-28: §S.3 `lgtm`, §S.4 `ok`, and
§S.5 `ok`. This accepts the intended standard and decomposition direction.
After the §S.2 audit narrowed the current claims and exposed the unsupported
human-attestation and final-suite wording, the maintainer accepted the audited
matrix at Gate A on 2026-08-28. The stronger desired claims remain future
implementation work; they are not current behavior.

## Impact Overview

### Einmo Library User Experience changes

No Rust API, envelope format, or signature algorithm changes in this EIMP. The
accepted standard will specify the meaning that existing library results may
claim and identify any later API or format work needed when current evidence is
insufficient. Embedders gain stable terminology for distinguishing verified
bytes, reviewer attestation, suite coverage, operational recovery, and external
policy.

### Einmo Integration changes

Current README, CLI help, review/TUI/server wording, `zweimomo` documentation,
and future JSON/report fields must use the accepted claim vocabulary. The EIMP
adds documentation-consistency tests and an evidence ledger; it does not make a
CI decision, publish a status badge, alter Git history, or require a new
repository layout. If a current surface overclaims, the correction is a
documentation change now or a clearly assigned later EIMP.

### Einmo Development changes

Developers must treat the claim matrix as the authority for user-facing
integrity language. A new stamp, promotion, gate, corpus signature, report, or
integration must name the exact bytes it covers, signer/authorization rule,
success meaning, failure behavior, and non-claims before it is documented.
EIMP 41 records one owner for every EIMP 11 concern and relevant EIMP 1, 4, 8,
9, and 01 overlap; no later plan may duplicate it without an explicit transfer.

### Migration

No stored artifact migration is required. Before changing current
documentation, inventory every integrity/provenance statement, preserve stable
historical links, update the authoritative current document first, and validate
all examples and documentation-consistency tests. Rollback is restoring the
prior wording only if the evidence audit finds the new wording inaccurate; no
signature or `.einmo` artifact is rewritten.

## Specification

### S.0 — Terms and authority

This EIMP distinguishes five concepts:

- **byte verification:** a signature verifies the exact bytes its format says it
  covers and identifies the public key that signed them;
- **approval claim:** the lifecycle meaning assigned to a stage promotion and
  its stage signature;
- **attestation:** an approval claim authorized by the configured reviewer
  policy, including the human-versus-computer-key rule at `verified`;
- **suite claim:** a signature over an explicitly defined ordered set of cases,
  artifacts, and affirmative outcomes;
- **operational property:** generation, storage atomicity, crash recovery, Git
  retention, CI policy, and status publication behavior that may support use of
  signed results but does not follow merely from a stage signature.

The final wording is authoritative only after the evidence audit in §S.2. EIMP
01 owns the four-stage lifecycle and adjacent gates; EIMP 11 owns its urgent
integrity corrections until an accepted ownership handoff says otherwise. This
EIMP clarifies their claims and does not silently supersede either.

### S.1 — Proposed steady state — encounter, verify, decide, maintain

1. An operator or library consumer finds a suite and chooses a case artifact or
   suite-signature record to inspect.
2. Einmo verifies the envelope and every relevant stamp against the exact bytes
   required by the wire format. A failed verification is reported as invalid;
   it is never treated as absence or a weaker valid stage.
3. The user reads the stage claim matrix: each stage says what the signer
   asserted, which predecessor relationship is checked, which gate proves that
   relationship, and what the stage does not assert.
4. If the verified gate succeeds under configured reviewer policy, the user may
   state that the reviewed case results were human-attested. If a valid final
   suite signature is present, the user may additionally state exactly the set
   and affirmative outcomes it covers. Absent either evidence, the stronger
   claim is unavailable.
5. A downstream system may commit those signed files to Git, use a gate result
   in CI, or display a status. It must state and enforce its own policy; einmo
   supplies evidence, not a merge/release/status decision.
6. A future repository-SHA workflow may add signed source provenance only after
   it specifies checkout identity, dirty-tree, submodule, dependency, evaluator
   binary, and unavailable-remote behavior. It is not presumed by current
   stage signatures.
7. Documentation and machine-readable reports are generated from or checked
   against the accepted matrix. A contributor proposing a new claim updates the
   matrix, evidence, tests, and owning EIMP together.

### S.2 — Evidence audit before final wording

Before the matrix becomes current documentation, audit and record these facts
against the current `jia` implementation and signed fixtures:

1. every signed byte range and stamp-chain rule in `format.rs` and
   `signature.rs`;
2. each `stage:<name>` stamp's creation path, signer selection, and immediate
   predecessor bytes/signatures covered by promotion;
3. the stage graph, retraction behavior, and gate comparisons in EIMP 01,
   `transitions.rs`, `case.rs`, and verification code;
4. human-reviewer and known-computer-key enforcement, including all verified
   stamps rather than the first stamp alone;
5. the exact CorpusSigner/suite-signature construction: included case order,
   artifact bytes or digests, result/gate fields, signer authorization, and
   behavior when no valid suite signature is present;
6. every current user-facing claim in README, CLI help, JSON, review/TUI/server,
   `zweimomo`, and historical EIMPs that might be read as current;
7. every case where the proposed plain-language statement would overclaim or
   underclaim the measured behavior.

The audit produces a checked-in evidence ledger with source location, fixture
or test, exact observed behavior, proposed wording, owner, and discrepancy
disposition. A discrepancy is resolved by correcting code/tests, narrowing the
wording, or assigning a later EIMP; it is never solved by documenting a desired
future property as present behavior.

### S.3 — Stage and gate claim matrix (@agent, lgtm)
The following is the required shape of the final matrix. Text in the “final
wording” column is a proposal subject to §S.2, not a claim that bypasses the
audit.

| Evidence encountered | Proposed final wording after audit | Does not establish by itself |
|---|---|---|
| valid `generated/<case>.einmo` with generation stamp | Einmo ran the configured evaluator for this input and wrote a self-verifying generated result. | that the result is committed, reasonable, reviewed, human-attested, or from a particular Git commit |
| green output gate; valid `output/<case>.einmo` | Fresh generated output matches the committed output baseline; promoting generated to output accepted it as a reasonable baseline. | semantic/style correctness or human review |
| green checked gate; valid `checked/<case>.einmo` | The committed output baseline matches the checked result; the checked promotion records the configured review claim. | that the checker is human unless a separate signer policy says so |
| green verified gate; valid `verified/<case>.einmo` under reviewer policy | The checked result matches the verified result, and configured reviewer policy found the required human attestation and no prohibited computer-key verified stamp. | Git history, CI approval, release approval, or source-repository identity |
| valid final suite signature with documented coverage | The named suite signer signed exactly the documented ordered case set and affirmative outcomes. | facts not included in that coverage, a repository commit, CI/release policy, or filesystem durability |

The final matrix must also state the evidence required for a transitive end-to-
end claim: valid adjacent artifacts and stamps, the green output/checked/verified
links, configured reviewer policy, and a valid suite signature when claiming
suite-level coverage. `generated/` remains the gitignored work file; it is a
safe inspection result, not a committed approval level.

### S.4 — Human-review and provenance language (@agent, ok)

The standard uses “human reviewed” only when the verified-stage policy accepts
a configured reviewer key and rejects known computer-key attestation. A checked
signature alone may be meaningful review evidence but does not automatically
identify a human. Multiple valid checked or verified co-signatures accumulate
evidence according to the verified-stamp policy; their order must not change
the verdict.

Immediate-source provenance is only the relationship that the audited promotion
format actually signs. It must name the source stage, source bytes or digest,
and predecessor signature material precisely. A later repository-source claim
is deliberately separate: it requires a verifiable relation between the input,
repository identity, exact commit, working-tree state, dependency resolution,
and evaluator binary. EIMP 41 does not add that relation.

### S.5 — EIMP ownership and decomposition charter (@agent, ok)

The EIMP 41 ledger assigns each concern to exactly one outcome:

| Candidate or source | Proposed disposition | Included responsibility | Explicit exclusion/dependency |
|---|---|---|---|
| EIMP-B — transaction semantics/API | Create after EIMP 41 acceptance | EIMP 11 §§S.4–S.7, operation boundaries, snapshots, conflicts, receipts, reference contract | no filesystem representation; must use this EIMP's non-claim vocabulary |
| EIMP-C — filesystem persistence | Create after EIMP-B contract acceptance | EIMP 11 §S.8, selected crash floor, old-or-new recovery, locking, migration, fault evidence | no history browser, Git management, CI policy, or status publication |
| EIMP-D — fail-closed operations | Propose after EIMP 11 critical fixes | EIMP 11 §§S.9–S.11 and S.14 | no persistence-architecture decision; use backend capabilities rather than path assumptions |
| EIMP-E — envelope/attestation and suite-evidence hardening | Create after EIMP 11 §S.2 | EIMP 11 §§S.13, S.15, S.16, score-interface follow-up, signed predecessor representation, reviewer authorization, and outcome-bearing final-suite evidence | EIMP 11 retains urgent complete-stamp correction; compression score remains; no transaction, durability, source-repository, or Merkle-performance ownership |
| EIMP-F — documentation authority | Defer until current behavior stabilizes | EIMP 11 §S.19 documentation, consistency tests, ledger, dispositions | no implementation ownership merely because it documents a feature |
| EIMP-G — repository-source provenance | Defer; create only with a threat model | checkout/clone-at-SHA workflow and signed source provenance | not required for current stage claims; no Git/CI/release ownership |
| EIMP 01 | Retain | four stages, adjacent gates, generation behavior | EIMP-B/C may address atomic publication mechanics only |
| EIMP 1 | Retain | review product, journal, TUI/server surface | EIMP-B may define transaction boundary consumed by review |
| EIMP 4 | Retain | core/server split and `cargo einmo` distribution | later EIMPs supply measured requirements, not a competing split |
| EIMP 8 | Narrow by ledger | every accepted review finding gets one active owner | no blanket supersession |
| EIMP 9 | Retain | test-tooling contract and mutation/CI evidence | later EIMPs name required tests but do not duplicate tooling ownership |
| EIMP 11 | Retain as umbrella until handoffs | critical fixes and cross-EIMP finding ledger | move later implementation tasks only through timestamped handoff |

EIMP 41 must validate this table against every unchecked EIMP 11 plan item,
all EIMP 8 P-items, and EIMP 9/EIMP 01 overlaps. Any row found too broad,
duplicated, or unsupported is amended before child EIMPs are created.

The Phase 2 audit is recorded in
[`EIMP-41.workfile.ownership-ledger.md`](EIMP-41.workfile.ownership-ledger.md).
It maps every unchecked EIMP 11 plan block, EIMP 8 P0–P41, existing-EIMP
overlap, evidence discrepancy, dependency, human choice, impact axis,
migration boundary, and test family to one current owner and one proposed
disposition. Gate B must accept or amend that ledger before a child receives a
number or an EIMP 11 implementation checkbox is transferred.

### S.6 — Documentation and enforcement

After human acceptance of the audited matrix, update the current README,
developer/architecture documentation, CLI help, review/server/TUI output, and
JSON/report schema documentation to use it. Add consistency tests that fail if
a stage list, legal transition, human-attestation statement, or suite-signature
coverage statement drifts from its declared authority.

No implementation work for EIMP-B through EIMP-G begins from an informal
interpretation of this document. The implementation plan for each later EIMP
links to the accepted matrix row and lists the exact claim it preserves or
extends.

## Test Plan

- Documentation tests prove the four-stage list, adjacent graph, gate-to-link
  mapping, and approved human-attestation wording agree with authoritative
  sources.
- Signature fixtures and unit tests prove every audit statement against valid,
  malformed, tampered, human, computer-key, missing-reviewer, and multi-signer
  cases.
- Corpus/suite-signature tests prove the documented coverage order and every
  absent/invalid-signature refusal.
- A ledger test or review checklist proves each EIMP 11 task and EIMP 8/EIMP
  9/EIMP 01 overlap has exactly one owner before any numbered child starts.
- Link and example tests prove all current documentation uses the accepted
  wording and no historical document is silently treated as current authority.

## Rejected Alternatives

### A. Treat transaction durability as the integrity guarantee

Rejected. Atomicity and recovery determine whether a logical mutation is
coherently applied; they do not establish who signed an artifact or what was
reviewed. Combining them makes both claims less auditable.

### B. Let Git, CI, and status systems define einmo provenance

Rejected. Those systems may consume einmo signatures, but their policies,
retention, and publication differ by deployment. Einmo must describe its own
evidence boundary first.

### C. Create every EIMP-B through EIMP-G now

Rejected. Their scopes overlap until the claim matrix and ownership ledger
settle terminology and exclusions. Creating them first would preserve the
fragmentation EIMP 41 is meant to remove.

### D. Document desired guarantees as current behavior

Rejected. A desired repository-SHA provenance workflow or suite-signature
coverage rule is not a present guarantee until code, fixtures, and verification
tests demonstrate it.

## Resolved Questions

- Current stage stamps cover the raw initial envelope prefix and canonicalized
  prior stamp records as detailed in the evidence ledger; they do not encode
  an exact predecessor tuple or bind directory stage.
- Current `.section.sig` covers one stage's ordered complete artifact bytes,
  not affirmative outcomes; it has no expected-signer policy and is not a gate
  or report input. The expanded EIMP-E candidate owns the stronger design.
- Current verified policy checks only the first verified-role stamp, optionally
  by prefix, and therefore cannot yet be called required human attestation.
- EIMP-G remains deferred without a reserved number until a concrete
  repository-source threat model exists.
- Gate B approved creating B–E, deferring F–G without reserved identifiers,
  and retaining the exact existing-EIMP boundaries in the Phase 2 ledger.
  Incomplete-generation retention remains an explicit EIMP-B human decision
  because the approval did not select a duration.
- Sequential `gen_next` assignments created EIMP 51 for B, EIMP 61 for C,
  EIMP 71 for D, and EIMP 81 for E. EIMP 51 §S.7 carries the unresolved
  retention decision. The numbered child specs/plans now own implementation;
  F–G remain deferred aliases only.

## References

- EIMP 11 §S.20 and `EIMP-11.plan.md` Reviews 3–5: source of this EIMP-A
  extraction and its ownership requirements.
- EIMP 01 §S.0: four stages, adjacent gates, generation and retraction model.
- EIMP 1: review-session, signer, journal, and corpus-signing context.
- EIMP 4: core/server distribution boundary.
- EIMP 8: outstanding review-finding ledger.
- EIMP 9: test-tooling and mutation/CI contract.
- `README.md`, `src/format.rs`, `src/signature.rs`, `src/stage.rs`,
  `src/transitions.rs`, `src/verify.rs`, `src/case.rs`, and `src/suite.rs`:
  implementation evidence to audit before final wording.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-30 (3)
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Completed EIMP 41 after publishing the accepted integrity
standard, handing B–E to EIMPs 41/51/61/71, and passing the full source,
documentation, process, and machine-readable verification gates.

**Date**: 2026-08-30 (2)
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded sequential child assignment and active handoff to EIMPs
41, 51, 61, and 71; retained F–G without identifiers and routed the retention
decision to EIMP 51 §S.7.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded Gate B approval of the B–E child program, F–G deferral,
and the unresolved incomplete-generation retention policy that must remain a
human decision in EIMP-B.

**Date**: 2026-08-29
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Added the exhaustive Phase 2 ownership-ledger authority, expanded
EIMP-E to own the missing predecessor/reviewer/final-suite evidence semantics,
and resolved every former Open Question into an audited answer or explicit
Gate B disposition.

**Date**: 2026-08-28
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded Gate A acceptance of the audited, narrowed integrity
matrix and moved EIMP 41 to Implementing. Unsupported all-stamp human
attestation and outcome-bearing final-suite claims remain future work rather
than current documentation claims.

**Date**: 2026-08-28
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Added the top-level `@human` review packet for Gate A: the exact
stage/suite claim, provenance-boundary, and program-decomposition decisions,
with an `@agent` response protocol.

**Date**: 2026-08-27
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created EIMP 41 as the numbered realization of EIMP 11's EIMP-A:
plain-language stage/signature integrity and provenance claims, an evidence
audit, an ownership/decomposition charter, and explicit non-claims.
