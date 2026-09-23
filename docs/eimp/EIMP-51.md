---
eimp: D15
title: Transaction semantics and storage API
author: OpenAI Codex (GPT-5) <noreply@openai.com>
status: Final
type: Standards
created: 2026-08-30
supersedes: []
begun: [ ]
---

# EIMP-51: Transaction semantics and storage API

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.**

## Reconciliation on jia — 2026-09-21

@agent: Imported from original EIMP-41 on `eimp-41-transaction-semantics`
(`f74feb6`) as EIMP 51; existing EIMPs 21 and 31
are unchanged. References to the imported program use the new identifiers.
Historical branch names, test names, dates, and run records remain provenance,
not proof that branch-only changes are present on jia. Execute new work on
`jia`; do not resume or create a worktree from this document.

@agent: Gate A remains accepted with option 3 and its original bounds.
EIMP 11 Phase 1's prerequisite is satisfied by the maintainer's unrestricted
445/445 passing run recorded on 2026-09-20. Phase 0 remains unfinished: reuse
and finish the [operation inventory](EIMP-11.workfile.phase2a-operation-inventory.md),
including its integration gaps, rather than recreating it. No transaction
implementation or filesystem guarantee is claimed by this import.

## Abstract

EIMP 51 defines backend-independent transaction semantics for suite reads and
mutations. It replaces unrelated `list_ids`/`read`/`write`/`remove` calls with
immutable snapshots, explicit observations and change sets, typed conflicts,
capability checks, stable transaction identifiers, and idempotent commit
receipts. The in-memory backend becomes the executable reference model. This
EIMP defines logical coherence only; EIMP-C's numbered successor will choose
and prove a recoverable filesystem representation.

## Motivation

Promotion, flagging, retraction, confirmed review, corpus-signature update, and
generation publication currently perform multiple independently visible
filesystem mutations. A failure or concurrent writer can leave a mixture that
no caller intended. Per-file atomic replacement cannot make a suite-wide review
plan or generated view coherent.

Transaction state is not history. Opaque revisions and receipts exist only for
consistent reads, optimistic conflict detection, retry, recovery, and garbage
collection. Completed historical states remain the responsibility of the
external repository. Likewise, transaction receipts do not strengthen EIMP
41's signature, reviewer, source-provenance, Git, CI, release, or durability
claims.

## Impact Overview

### Einmo Library User Experience changes

`EinmoStorage` consumers open an immutable snapshot, plan an explicit
`ChangeSet`, and commit once. Commit returns `Committed` or
`AlreadyApplied`, or a matchable error such as dependency drift,
membership drift, invalid current artifact, or unsupported atomicity. Opaque
revision/version tokens are comparable but are not paths, timestamps, or a
historical browsing API.

### Einmo Integration changes

Concurrent writers may receive typed conflicts and must refresh and re-plan;
blind overwrite retry is invalid. Confirmed review and batch promotion are
suite-wide all-or-nothing. Generation publishes one complete current view or
leaves the prior view current. Read-only suite commands see one revision or
report `SnapshotChanged`. No on-disk layout changes in this EIMP.

### Einmo Development changes

Every mutation declares its base revision, artifact and membership
observations, writes/removals, atomicity requirement, and stable transaction
identifier. Call-site loops cannot claim batch atomicity. The reference state
machine and contract tests, not incidental `InMemoryStorage` internals, define
semantics. New backends must advertise capabilities and pass the same suite.

### Migration

1. Introduce transaction types alongside legacy storage methods.
2. Adapt read-only consumers to snapshots.
3. Adapt one-case promotion/co-sign, flag, and retract planning.
4. Adapt suite-wide review, batch/corpus update, and generation publication.
5. Reject an operation before mutation when the backend lacks its required
   atomicity.
6. Remove legacy mutation methods only after structural call-site search and
   contract tests find no consumer. During rollout, rollback may use the
   legacy path only before revision-only transaction state has been committed.

## Specification

### S.1 — Terms and non-claims

- A **suite revision** is an opaque token naming one logical current state.
- An **artifact observation** records location, presence or valid byte-version,
  and distinguishes invalid bytes from absence.
- A **membership observation** records the exact enumerated set and its
  version.
- A **change set** contains every intended write and removal plus all decision
  dependencies.
- A **transaction id** identifies one logical attempt across safe retry.
- A **receipt** records the commit outcome needed for idempotence and recovery;
  it is not a user-visible history entry.
- A **capability** is a backend guarantee checked before mutation, not an
  optimistic caller assumption.

No transaction type asserts who signed an artifact, whether a reviewer is
human, which repository commit produced it, whether CI should merge, or whether
a specific filesystem crash floor is met.

### S.2 — Proposed steady state — observe, plan, commit, recover

1. A caller requests a snapshot at the backend's current opaque revision.
2. Every read and enumeration used to decide an operation occurs through that
   snapshot and yields artifact or membership observations.
3. The domain object constructs a change set without mutating storage. Invalid
   source/destination bytes fail here as invalid evidence, never as mergeable
   content.
4. Before any write, commit verifies the required capability and every
   observation against current state.
5. If dependencies still hold, the backend makes the whole declared boundary
   visible as one commit and returns `Committed { revision, receipt }`.
6. If the transaction id is already committed with the same intent, retry
   returns `AlreadyApplied { revision, receipt }`. Reusing an id for different
   intent is a conflict.
7. If a dependency moved, commit writes nothing and returns a typed conflict
   naming the case, location, and observation class.
8. Backend recovery may use revision/receipt metadata, but completed historical
   browsing and filesystem representation remain outside this EIMP.

### S.3 — Proposed Rust contract

The implementation may refine field representation without weakening these
type boundaries:

```rust
pub struct SuiteRevision(/* opaque */);
pub struct ArtifactVersion(/* opaque */);
pub struct MembershipVersion(/* opaque */);
pub struct TransactionId(/* opaque */);

pub enum ObservedArtifact {
    Absent,
    Present { version: ArtifactVersion, bytes: Vec<u8> },
    Invalid { version: ArtifactVersion, error: String },
}

pub struct ArtifactObservation {
    pub id: EinmoId,
    pub location: ArtifactLocation,
    pub observed: ObservedArtifact,
}

pub struct MembershipObservation {
    pub location: ArtifactLocation,
    pub version: MembershipVersion,
    pub ids: Vec<EinmoId>,
}

pub enum Change {
    Write { id: EinmoId, location: ArtifactLocation, bytes: Vec<u8> },
    Remove { id: EinmoId, location: ArtifactLocation },
}

pub struct ChangeSet {
    pub transaction_id: TransactionId,
    pub base: SuiteRevision,
    pub artifact_dependencies: Vec<ArtifactObservation>,
    pub membership_dependencies: Vec<MembershipObservation>,
    pub changes: Vec<Change>,
    pub required_atomicity: Atomicity,
}

pub enum CommitOutcome {
    Committed { revision: SuiteRevision, receipt: CommitReceipt },
    AlreadyApplied { revision: SuiteRevision, receipt: CommitReceipt },
}
```

Fields exposed above are illustrative; production fields remain private with
validated constructors and behavior-based accessors. The central
`EinmoError` gains typed transaction variants rather than a second error
hierarchy.

### S.4 — Conflict and idempotence rules

- Same-location divergent writes conflict.
- Delete/modify at the same location conflicts.
- Source, basis, or live review-decision drift conflicts the whole operation.
- Membership drift conflicts only operations that depended on that
  enumeration.
- Disjoint changes may commit when dependency sets do not intersect.
- Equal destination bytes do not excuse stale unrelated decision dependencies.
- Invalid current bytes are `InvalidArtifact`, distinct from `Absent` and from
  an optimistic conflict.
- A committed transaction id returns `AlreadyApplied` even after later
  unrelated commits; an id reused for different intent is rejected.

### S.5 — Operation boundaries

| Operation | Atomic dependency and visibility boundary |
|---|---|
| promote/co-sign | one case's source, destination, and one destination update |
| flag | origin plus its nested flagged destination; create and remove together |
| retract | one case and every downstream removal in the cascade |
| confirmed review | every action in the confirmed plan, suite-wide |
| batch promotion | selected cases plus the promised section-signature update |
| generation publication | discovered input membership plus one complete generated-current view |
| read-only suite operation | one declared snapshot or `SnapshotChanged` |

Co-signing is the only semantic merge: re-read the current valid destination,
prove equal reviewed body, append only the new signer to the current chain, and
conflict if the body or another declared dependency moved. If that signer
already signed the same body, return idempotent success.

### S.6 — Capabilities

Capabilities distinguish snapshot reads, single-case atomic commit, suite-wide
atomic commit, recovery, and a separately named durability floor. An operation
must reject `UnsupportedAtomicity` before mutation. EIMP 51 defines capability
meaning and reference behavior; the filesystem successor earns capabilities
only through its architecture and fault evidence.

### S.7 — Incomplete-generation policy (@human)

@human: The maintainer approved option 3 on 2026-08-31, with the proposed
count, age, privacy, exclusion, inspection, and pruning bounds.

@agent: Incomplete generations are deleted by default during recovery. A
caller may explicitly request diagnostic retention for a generation attempt;
that request may retain at most one incomplete generation per suite for no
more than seven days. A newer explicitly retained failure replaces the older
one.

@human: The alternatives considered at Gate A were:

1. retain the newest incomplete generation for seven days by default, bounded
   by count and age and excluded from normal snapshots;
2. delete incomplete runs immediately after recovery; or
3. retain one only when explicitly requested.

@agent: Retained diagnostics use private owner-only access wherever the backend
can represent permissions, are read-only through the diagnostic inspection
surface, and are excluded from ordinary snapshots, gates, comparisons,
promotion, and suite listings. Startup recovery prunes expired diagnostics and
all unrequested incomplete runs. Retention is bounded to one attempted
generated view per suite as well as seven days; it never advances the
generated-current revision. A backend unable to enforce the declared privacy,
count, age, or exclusion rules must refuse diagnostic retention before the
generation attempt. EIMP 61 owns the filesystem representation, recovery
mechanics, and migration from current catastrophe crumbs.

## Test Plan

- A deterministic reference-state-machine table covers every
  base/current/proposed conflict and idempotence row.
- Cross-backend contract tests cover immutable snapshots, invalid-versus-absent
  observations, membership drift, capability refusal, and transaction-id retry.
- Domain tests cover promotion/co-sign, flag, retract, confirmed review, batch
  plus section signature, and complete generation publication.
- Existing EIMP 01 and EIMP 1 comprehensive tests remain green.

## Rejected Alternatives

### A. Treat Git history as transaction state

Rejected. Git retains completed history; it cannot provide an in-process
compare-and-commit boundary or safe idempotent retry.

### B. Make filesystem layout part of the storage contract

Rejected. Logical semantics must be testable against the in-memory reference
before a persistence representation is selected.

### C. Conflict on every suite revision change

Rejected. It prevents safe disjoint work and turns unrelated activity into
spurious review conflicts.

### D. Accept equal destination bytes as universal idempotence

Rejected. A stale review may depend on source, membership, or decision state
that changed even when one destination happens to be equal.

## Open Questions

Gate A selected §S.7 option 3 with the recorded bounds; retention is resolved.

The Phase 0 source audit exposed one additional selection question before
generation implementation: does filtered generation atomically overlay the
selected cases while preserving unmatched results, refuse filtering, or replace
the entire current generated view? Also state the corresponding unfiltered CLI
and inline-batch rules. The recommendation and compatibility consequences are
in the [operation inventory](EIMP-11.workfile.phase2a-operation-inventory.md#human--generation-selection-decision-pending).
This does not reopen retention or confirmed-review atomicity.

## References

- EIMP 11 §§S.4–S.7 and plan Phases 2A–2B.
- EIMP 41 current claim matrix and ownership ledger.
- `EIMP-11.workfile.transaction-semantics.md`.
- `src/storage.rs`, `src/case.rs`, `src/suite.rs`, `src/review.rs`, and
  `src/einmo_suite.rs`.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Recorded the source-audit generation-selection question without
choosing new semantics; corrected a line-wrapped charter reference.

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-09-01
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded Gate A approval and made option 3 normative: incomplete
generations are deleted by default, while an explicit request may retain one
private, read-only diagnostic per suite for at most seven days. Marked the
specification Final and removed its resolved Open Question.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the Gate-B-approved transaction-semantics and storage-API
proposal. Defined backend-independent snapshots, observations, change sets,
conflicts, idempotence, capabilities, operation boundaries, migration, and the
still-human incomplete-generation retention decision.
