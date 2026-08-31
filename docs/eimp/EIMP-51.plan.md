# EIMP-51.plan — Recoverable filesystem persistence

Do not begin until EIMP 41 is `Final` and its contract tests are available.
Prototype work is evidence gathering; no prototype enters production before
Gate A freezes the representation and crash floor.

## Phase 0 — Baseline and honest capabilities

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `filesystem_capabilities_report_current_guarantees`, `unsupported_atomicity_fails_before_mutation`, `einmo_directory_write_creates_missing_parent_directories`, `eimp41_transaction_contract_comprehensive`.
- [ ] Begin work: set EIMP 51 `begun: [x]` and `status: Implementing` only after EIMP 41 is Final.
- [ ] Record clean formatting, clippy, nextest, doctest, filesystem type, kernel/platform, and mount-option baseline.
- [ ] Write current-capability tests first and make `EinmoDirectory` report every direct-path limitation honestly.
- [ ] Make operations requiring unavailable atomicity reject before mutation; retain only explicitly documented safe single-file behavior.
- [ ] Update API and temporary developer documentation with the current limitation and EIMP 31 non-claims.
- [ ] Run full `just`; commit: `EIMP-51 Phase 0: honest filesystem capabilities`.

## Phase 1 — Prototype candidates with one evidence harness

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `filesystem_transaction_old_or_new_never_mixed`, `filesystem_recovery_rolls_forward_prepared_commit`, `filesystem_recovery_discards_unprepared_commit`, `two_writers_from_one_revision_conflict`, `reader_never_observes_partial_retract`.
- [ ] Write a deterministic fault-injection harness for every prepare, validate, publish, finalize, and recovery boundary.
- [ ] Implement only the smallest throwaway versions of plausible candidates from EIMP 51 §S.4.
- [ ] Run identical EIMP 41 contract, old-or-new, two-writer, reader-visibility, interrupted-recovery, and garbage-collection cases against each.
- [ ] Benchmark 1/100/1000-case commits, read/open cost, disk amplification, and recovery time on every proposed platform/filesystem.
- [ ] Complete the migration/rollback and dependency/audit-complexity rows for every survivor.
- [ ] Remove candidates that miss the contract; do not soften the contract to preserve a prototype.
- [ ] Commit evidence only: `EIMP-51 Phase 1: filesystem protocol comparison`.

## Gate A — Select filesystem architecture

- [ ] **@human — DECISION REQUIRED:** review the uniform evidence, exact state machines, Library User Experience, Integration, Development, Migration, platform, durability, and rollback consequences; select representation, ordinary-stage-path authority, and crash floor.
- [ ] @agent: Record the selected grammar/state machine and rejected candidates in EIMP 51; remove resolved Open Questions before production work.
- [ ] Stop until the maintainer accepts the amended specification as `Final`.

## Phase 2 — Implement publication and recovery

### Phase 2A — Lock, prepare, publish

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `filesystem_transaction_old_or_new_never_mixed`, `two_writers_from_one_revision_conflict`, `reader_never_observes_partial_retract`, `filesystem_success_boundary_matches_durability_floor`.
- [ ] Write multi-process and crash-at-boundary tests first.
- [ ] Implement race-free lock acquisition/reclamation, staging, dependency validation, prepared records, atomic publication, and required flush ordering exactly as frozen.
- [ ] Return success only at the accepted durability boundary.
- [ ] Run focused tests frequently and full `just` at sub-section completion.

### Phase 2B — Recovery, receipts, garbage collection

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `filesystem_recovery_rolls_forward_prepared_commit`, `filesystem_recovery_discards_unprepared_commit`, `filesystem_recovery_is_idempotent_when_interrupted`, `filesystem_gc_preserves_all_reachable_transaction_state`.
- [ ] Write every recovery-state and interrupted-recovery test first.
- [ ] Run recovery before snapshots; implement discard/roll-forward, idempotent receipts, repair diagnostics, and reachability-based collection.
- [ ] Prove no prepared or mixed state is served and no current/in-flight/retained state is collected.
- [ ] Run focused tests frequently and full `just` at sub-section completion.
- [ ] Commit: `EIMP-51 Phase 2: recoverable filesystem protocol`.

## Phase 3 — Migrate operations and stored suites

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `transactional_flag_never_duplicates_or_loses_artifact`, `transactional_retract_is_all_or_nothing`, `transactional_review_plan_is_all_or_nothing`, `transactional_generation_publishes_complete_revision`, `filesystem_migration_round_trips_legacy_suite`.
- [ ] Upgrade capabilities only after the complete EIMP 41 and fault suite passes.
- [ ] Migrate promotion/co-sign, flag, retract, review, batch/section signature, and generation publication to filesystem commits.
- [ ] Implement the frozen backup, migration, validation, rollback, compatibility-reader, and compatibility-removal sequence.
- [ ] Test clean, tampered, interrupted, concurrent, rollback, and already-migrated fixtures.
- [ ] Update CLI/API/JSON/recovery diagnostics and all current documentation; preserve historical EIMPs.
- [ ] Run full `just`; commit: `EIMP-51 Phase 3: migrate filesystem suites`.

## Phase 4 — Comprehensive and platform evidence

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `eimp51_filesystem_recovery_comprehensive`, `eimp41_transaction_contract_comprehensive`, `eimp31_integrity_claims_comprehensive`.
- [ ] Write and pass `eimp51_filesystem_recovery_comprehensive` across old/new visibility, crash points, concurrent processes, idempotent retry, migration, rollback, and garbage collection.
- [ ] Run the declared platform/filesystem matrix or narrow the supported capability claims to the evidence actually obtained.
- [ ] Run formatting, workspace clippy with warnings denied, workspace nextest, doctests, link checks, multi-process tests, and scoped mutation coverage of validation/recovery.
- [ ] Update EIMP 51 to `status: complete`, update `docs/eimp/INDEX.md`, and update every modified Markdown Last Updated section.
- [ ] Commit: `EIMP-51 complete: recoverable filesystem persistence`.

## Last Updated

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the dependency-gated, test-first execution plan for honest
capabilities, uniform prototypes, human architecture selection, production
publication/recovery, migration, platform evidence, and comprehensive closure.
