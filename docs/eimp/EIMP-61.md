---
eimp: D16
title: Recoverable filesystem persistence
author: OpenAI Codex (GPT-5) <noreply@openai.com>
status: Draft
type: Standards
created: 2026-08-30
supersedes: []
begun: [ ]
---

# EIMP-61: Recoverable filesystem persistence

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.**

## Reconciliation on jia — 2026-09-21

@agent: Imported from original EIMP-51 on `eimp-51-filesystem-persistence`
(`0de3aee`) as EIMP 61; existing EIMPs 21 and 31
are unchanged. References to the imported program use the new identifiers.
Historical branch names, test names, dates, and run records remain provenance,
not proof that branch-only changes are present on jia. Execute new work on
`jia`; do not resume or create a worktree from this document.

@agent: This import preserves the Draft design and open implementation tasks.
EIMP 11's urgent corrections are complete; stronger protocol, recovery, and
operational guarantees remain work to do. Original test targets not present
on jia must be written test-first, not counted as passing coverage.

## Abstract

EIMP 61 selects and implements the smallest filesystem representation that can
honestly satisfy EIMP 51's transaction contract. It first makes
`EinmoDirectory` report its current limitations, then compares recoverable
old-or-new publication protocols with deterministic fault injection. A human
architecture gate chooses the crash floor, layout, and platform boundary before
production code. The chosen backend must recover before serving a snapshot,
never expose a mixed transaction, lock safely across processes, migrate existing
stage trees with rollback, and garbage-collect recovery metadata without
becoming a second history system.

## Motivation

EIMP 51 defines what a coherent commit means but deliberately does not decide
how files represent it. Current direct path writes cannot make a confirmed
review, retraction cascade, flag move, batch signature update, or complete
generated view old-or-new across a process crash. Advertising a capability
before proving it would turn a typed contract into an integrity overclaim.

The representation must preserve einmo's useful directory browsing while
handling failures at every prepare/publish/finalize step. It must also separate
process-crash recovery from stronger OS/power-loss durability claims: directory
`fsync` behavior and rename guarantees vary by platform, and the project must
state the exact floor it has measured.

## Impact Overview

### Einmo Library User Experience changes

`EinmoDirectory` implements EIMP 51 snapshots and commits only for capabilities
the selected protocol proves. Operations requiring stronger atomicity fail
before mutation on an unupgraded or unsupported filesystem. Recovery and
capability diagnostics are typed; transaction metadata remains opaque and
non-historical.

### Einmo Integration changes

The stored layout may gain a transaction/revision namespace, publication
pointer, WAL, or database selected at Gate A. Existing suites require an
ordered migration with backup, validation, rollback, and compatibility-bridge
removal. Startup and commands recover before reading. Multi-process writers
conflict rather than interleave. Ordinary stage paths remain authoritative only
if the selected protocol proves that constraint.

### Einmo Development changes

Filesystem correctness is demonstrated through the shared EIMP 51 contract,
multi-process integration tests, deterministic fault points, and platform
matrices. Contributors may not infer suite atomicity from same-file rename.
Recovery state machines, lock ownership, flush ordering, and garbage-collection
reachability become security-critical reviewed code.

### Migration

The exact commands and paths are finalized only after Gate A chooses a layout.
The required sequence is:

1. refuse mutation and acquire exclusive migration ownership;
2. verify every existing artifact and section signature;
3. create a backup or reversible compatibility snapshot;
4. construct the selected representation without changing the visible current
   state;
5. flush according to the accepted durability floor, atomically publish, and
   re-open through recovery;
6. compare every case/stage/signature byte-for-byte with the pre-migration
   inventory;
7. on failure, remove only unpublished new state and restore the prior
   authority; and
8. remove the compatibility reader only after all supported suites migrate and
   rollback is no longer promised.

## Specification

### S.1 — Scope and non-claims

This EIMP owns EIMP 11 §S.8 and plan Phases 2C–2E. EIMP 51 owns domain
transactions; this EIMP must implement, not redefine, them. It does not provide
browsable completed history, Git management, CI/release/status policy, signer
meaning, source provenance, or a new envelope format. EIMP 41's evidence
non-claims remain unchanged.

### S.2 — Proposed steady state — open, recover, transact, publish

1. Opening `EinmoDirectory` acquires or observes protocol state and runs
   idempotent recovery before exposing any snapshot.
2. Readers resolve exactly one committed EIMP 51 `SuiteRevision` and never
   combine artifacts from two revisions.
3. A writer acquires ownership without check-then-create races, verifies lock
   type/owner/mode, and rejects a live competing writer.
4. Commit stages all new bytes and removals outside the current view, verifies
   artifact/signature bytes, revalidates every dependency, and writes a
   prepared record.
5. One atomic publication action makes either the whole old revision or the
   whole new revision current. The operation returns success only after the
   flush/sync steps required by the accepted crash floor.
6. Recovery distinguishes unprepared, prepared-but-unpublished,
   published-but-unfinalized, and complete transactions and deterministically
   discards or rolls forward without exposing a mixture.
7. Receipts make committed retry idempotent. Garbage collection removes only
   state unreachable from current publication, in-flight recovery, retained
   receipts, and the accepted incomplete-generation policy.
8. Diagnostics report capabilities, recovered transaction ids, discarded
   incomplete state, and unsupported platform guarantees without claiming
   Git/history/signature authority.

### S.3 — Honest current capability phase

Before production protocol work, `EinmoDirectory::capabilities` must report the
current direct-path backend accurately. Suite-wide review, batch, cascade,
flag-move, and generation publication entry points reject
`UnsupportedAtomicity` before their first mutation. If retained temporarily,
single-file replacement uses a same-directory temporary file, verifies bytes,
performs the accepted flush steps, and renames, while documentation states that
this is not suite atomicity.

### S.4 — Uniform prototype evidence

Every plausible representation—revision directory plus current pointer,
write-ahead log plus materialized stage tree, embedded database, or a smaller
demonstrated alternative—is evaluated with the same table:

- exact prepare, dependency-validation, publication, finalize, and recovery
  state machine;
- whether ordinary stage paths remain authoritative;
- atomicity primitive and platform assumptions;
- process-crash and optional OS/power-loss floor;
- 1/100/1000-case latency, disk amplification, recovery time, and open/read
  overhead;
- failure after every state transition and I/O boundary;
- two-writer exclusion and reader visibility;
- migration, rollback, repair, and garbage collection; and
- audit complexity and new dependencies.

A prototype is throwaway until Gate A. No option wins by being implemented
first.

### S.5 — Crash and durability vocabulary

- **process-crash atomicity:** after abrupt process death and recovery, the
  visible state is wholly old or wholly new;
- **OS-crash durability:** success survives kernel/system restart under named
  filesystem and sync assumptions;
- **power-loss durability:** success survives sudden power loss under named
  hardware/filesystem assumptions.

Gate A must choose the minimum supported floor and platforms from evidence.
Unmeasured stronger levels are explicit non-claims. A backend may report a
weaker capability rather than pretending portability.

### S.6 — Locking and recovery invariants

Lock creation is atomic. Reclamation checks type, permissions, owner identity,
process liveness/boot identity where meaningful, and protocol phase; a path
that merely “looks old” is not enough. Recovery is idempotent and safe when
repeated or interrupted. It verifies all artifact/signature bytes before
publication. Readers never serve prepared-but-unpublished data. Garbage
collection never removes a current, prepared, published-unfinalized, retained
receipt, or permitted incomplete-generation object.

### S.7 — Architecture decision (@human)

@agent: Present only candidates that satisfy EIMP 51 and the uniform evidence
table. Recommend the smallest correct representation, explicitly showing
Library User Experience, Integration, Development, Migration, platform, and
rollback consequences.

@human: Select the representation, whether ordinary stage paths remain the
authority or a materialized view, and the required crash/durability floor.
Approval freezes the exact on-disk grammar and recovery state machine before
production implementation.

## Test Plan

- Shared EIMP 51 contract tests run against `EinmoDirectory`.
- Fault injection covers every prepare/publish/finalize/recovery boundary and
  proves old-or-new visibility.
- Multi-process tests cover two writers, live readers, lock reclamation, and
  recovery races.
- Migration fixtures cover clean legacy trees, tampered artifacts, interrupted
  migration, rollback, and compatibility removal.
- Operation tests cover promotion/co-sign, flag, retract, confirmed review,
  batch/section signature, and generation publication.
- Scoped mutation tests target conflict validation and recovery transitions.

## Rejected Alternatives

### A. Rename each destination file independently

Rejected. It may protect one file but exposes partial suite-wide operations.

### B. Choose a revision-directory layout before prototyping

Rejected. Prior design discussion favored it without uniform evidence and
risked creating an accidental history system.

### C. Use Git as the commit protocol

Rejected. Git may retain completed states but does not implement the library's
runtime snapshot/commit contract or portable recovery semantics.

### D. Promise power-loss safety everywhere

Rejected. The necessary filesystem, directory-sync, device-cache, and platform
assumptions are not portable and must be measured and named.

## Open Questions

- Which prototype and authority layout wins Gate A?
- Which process/OS/power-loss floor and platform set is supported?
- What is the exact migration command, compatibility window, and rollback
  cutoff for the selected representation?

## References

- EIMP 51 transaction contract.
- EIMP 11 §S.8 and plan Phases 2C–2E.
- EIMP 41 ownership and integrity non-claims.
- `EIMP-11.workfile.persistence-prototypes.md` and
  `EIMP-11.workfile.durability.md`.
- `src/storage.rs` and `src/suite_lock.rs`.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the Gate-B-approved recoverable-filesystem proposal with
an honest-capability phase, uniform prototype evidence, explicit crash floors,
architecture gate, recovery/locking invariants, and ordered migration/rollback.
