# EIMP-51.plan — Transaction semantics and storage API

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


Execute in dependency order after EIMP 11's urgent Phase 1 corrections. This
plan defines and implements logical transaction semantics only; do not select a
filesystem representation or claim crash durability here.

## Gate A — Freeze policy and public contract

- [x] **@human — DECISION REQUIRED:** review EIMP 51 §§S.1–S.7, all Library User Experience, Integration, Development, and Migration consequences, and choose incomplete-generation retention option 1, 2, or 3.
      (2026-08-31 14:08)
  @human: Approved Gate A with option 3 and the proposed bounds.
- [x] @agent: Record amendments and remove every resolved Open Question. Do not begin Rust while the API, all-or-nothing review boundary, capability meanings, or retention policy is unresolved.
      (2026-08-31 14:08)
  @agent: Recorded default deletion, explicit retention of at most one private
  read-only diagnostic per suite for seven days, snapshot/gate exclusion,
  startup pruning, backend refusal, and EIMP 61 filesystem ownership. No Open
  Question remains.
- [x] Stop until the maintainer accepts the specification as `Final`.
      (2026-08-31 14:08)
  Gate A is accepted and EIMP 51 is Final. That historical dependency is now satisfied;
  Phase 0's remaining inventory and baseline tasks are open.

Test names below are target names. Run existing tests immediately; add missing
targets test-first and require an intended failure before implementation.
Every phase preserves the specification's Impact Overview, Migration, and
Proposed steady state; new incompatibilities must be recorded before code.

## Phase 0 — Baseline and operation inventory

- [x] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `promote_cosigns_when_destination_content_matches`, `retract_output_cascades_through_checked_and_verified`, `eimp01_comprehensive_the_whole_chain`, `comprehensive_multi_reviewer_end_to_end`.
      (2026-09-21 17:59)
  All four passed in 21.887 seconds, run
  `c0504d40-1a84-4370-8fde-906222f0bb2c` (441 outside the subset).
- [ ] Begin work: set EIMP 51 `begun: [x]` and `status: Implementing` after Gate A accepts the design.
- [ ] Re-run the clean formatting, clippy, nextest, and doctest baseline before Rust changes.
  Focused tests, formatting and workspace all-target clippy passed on
  2026-09-21. Full run `91b68c40-b4d1-4af5-b115-05c8b240a0db`
  started all 445 tests and reported the seven known socket-related failures;
  interruption lost its final summary and exit status. Do not infer final
  pass/fail totals. On 2026-09-22, workspace doctests exited 0 with zero
  doctests in each of the three crates. The previous maintainer-provided
  unrestricted 445/445 baseline remains separate evidence. No Rust changed.
- [ ] Inventory every mutation path in `src/case.rs`, `src/suite.rs`, `src/review.rs`, `src/einmo_suite.rs`, `src/corpus_signer.rs`, CLI, and server execution.
- [ ] Record each path's reads, membership dependency, writes/removes, present partial-failure behavior, operation boundary, capability, and retry identity.
- [ ] Cross-check the inventory against EIMP 51 §S.5; resolve omissions in the specification before implementation.
  In particular, resolve the existing inventory's note/section-signature
  addressing, generation-input observations, batch scope, and review receipt /
  journal / decision-cleanup integration issues. Preserve accepted semantics;
  bring any materially different policy back to the maintainer.
  - [x] Audit CLI/HTTP/console delegates, note and section-signature writes,
    generation variants and review cleanup; record concrete source symbols and
    acceptance requirements in the existing operation inventory.
        (2026-09-21 17:59)
  - [x] Record the maintainer's generation-selection decision, including
    filtered/unfiltered CLI and inline batches; update §S.5 and name tests
    before implementing publication. Do not silently broaden selected scope.
        (2026-09-23 19:55)
    §S.1a records the stronger invocation-wide ALL/inclusion-list contract.
    Phase 1A below owns implementation; this check records the decision only.
- [ ] Run the full `just` gate; commit: `EIMP-51 Phase 0: transaction operation baseline`.

## Phase 1 — Reference state machine and typed outcomes

### Phase 1A — Explicit scope contract (§S.1a)

- [ ] Establish relevant tests using [these instructions](../../README.md#running-specific-tests): existing `eimp01_comprehensive_the_whole_chain`, `comprehensive_multi_reviewer_end_to_end`; new targets `scope_empty_inclusion_is_not_all`, `scope_missing_requested_case_is_reported`, `scope_filter_resolves_once`, `scope_deduplicates_ids`, `scope_rejects_outside_access`, `scope_unrelated_case_changes_do_not_conflict`, `scope_changed_intent_rejects_retry`.
- [ ] Write scope table and spy-storage tests first; distinguish resolved membership from requested mode and preserve explicit absence. Missing target tests are not passing coverage.
- [ ] Introduce the shared ALL/inclusion-list domain model with validated construction; no optional-list or empty-means-all shortcut. Bind resolved scope to snapshots, observations, change sets and receipts as those types land in Phase 1B/2.
- [ ] Define explicit scope/missing-case/dependency/refusal outcomes in the central error/result model; keep selection discovery separate from reading selected artifacts.
- [ ] Trace every CLI/library/HTTP/review entry point to one scope adapter and record the §S.1a migration mapping before moving callers. Inline pairs are an inclusion list; unrestricted CLI generation is ALL.
- [ ] Run the focused subset and full gate; commit the scope model and tests without claiming adapters already migrated.

### Phase 1B — Transaction reference model (§§S.2–S.7)

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `transaction_disjoint_changes_merge`, `transaction_same_destination_diverges`, `transaction_delete_modify_conflicts`, `transaction_membership_drift_conflicts`, `transaction_invalid_artifact_is_not_absence`, `transaction_already_applied_is_idempotent`.
- [ ] Write the deterministic base/current/proposed table tests first for every EIMP 51 §S.4 rule.
- [ ] Introduce private-field `SuiteRevision`, versions, observations, `TransactionId`, `ChangeSet`, capabilities, receipts, commit outcomes, and central typed errors.
- [ ] Implement the reference state machine independently of filesystem paths.
- [ ] Enforce the Phase 1A scope on observations and changes; test selected membership conflicts versus unrelated changes, ALL membership drift, and changed-scope receipt reuse.
- [ ] Implement semantic co-sign merge against the current verified body/chain; never merge envelope text or rebuild from stale planned bytes.
- [ ] Implement the accepted incomplete-generation state transition without persistence layout.
- [ ] Run the focused subset after each outcome and the full `just` gate at phase completion.
- [ ] Commit: `EIMP-51 Phase 1: executable transaction semantics`.

## Phase 2 — Transactional storage contract

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `einmo_directory_and_in_memory_storage_agree_on_the_contract`, `snapshot_reads_one_revision`, `commit_validates_all_dependencies_before_write`, `unsupported_atomicity_fails_before_mutation`, `transaction_already_applied_is_idempotent`.
- [ ] Write the cross-backend contract suite first against the in-memory reference.
- [ ] Add immutable snapshot and single-commit behavior to `EinmoStorage` without exposing backend representation.
- [ ] Enforce scoped read/list/write/remove access centrally, including note and section-signature targets; spy-storage tests must fail on attempted out-of-scope access even when final results look correct.
- [ ] Make invalid artifact observations distinct from absence at every API boundary.
- [ ] Implement capability checks that reject before the first mutation.
- [ ] Preserve legacy methods only as a migration bridge with explicit deprecation and no new callers.
- [ ] Run the focused subset frequently and full `just` at phase completion.
- [ ] Commit: `EIMP-51 Phase 2: transactional storage contract`.

## Phase 3 — Migrate domain operations

### Phase 3A — One-case mutations

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `transactional_promote_is_all_or_nothing`, `transactional_cosign_rebases_on_current_chain`, `transactional_flag_never_duplicates_or_loses_artifact`, `transactional_retract_is_all_or_nothing`.
- [ ] Write failure-at-each-step and concurrent-writer tests first.
- [ ] Refactor `EinmoCase` promotion/co-sign, flag, and retract to plan from one snapshot and commit once.
- [ ] Return typed conflict/idempotence outcomes through library, CLI, review, and JSON surfaces.
- [ ] Run the focused subset frequently and full `just` at sub-section completion.

### Phase 3B — Suite and review boundaries

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `transactional_review_plan_is_all_or_nothing`, `transactional_batch_promotion_includes_section_signature`, `transactional_generation_publishes_complete_revision`, `read_only_suite_snapshot_reports_revision_change`.
- [ ] Add test-first targets to this subset as written: `scope_unselected_corruption_does_not_affect_verdict`, `scope_generation_preserves_unselected_results`, `scope_all_generation_prunes_stale_results`, `scope_review_preserves_unselected_decisions`, `scope_dependency_outside_selection_is_reported`, `scope_corpus_operation_refuses_widening`, `scope_json_and_prose_report_selected_counts`.
- [ ] Write suite-wide all-or-nothing tests first, including one late invalid action that leaves every earlier action untouched.
- [ ] Refactor confirmed review, batch promotion/corpus signature, generation publication, compare, integrity, worklist, and manifest construction to one snapshot/change set.
- [ ] Carry the same scope through CLI/HTTP/library adapters and every operation above. Test empty and missing selections end-to-end, filtered and inline overlays, ALL cleanup, flagged preservation, and out-of-scope read/mutation refusal. Report selected verdicts without claiming whole-suite success.
- [ ] Reject incompatible corpus-wide scoring/signature requests before mutation; neither scan outside scope nor bypass existing required policy. Do not invent a partial section-signature format or remove the compression score.
- [ ] Implement accepted incomplete-run inspect/prune behavior at the domain API boundary; persistence mechanics remain for the filesystem successor.
- [ ] Run the focused subset frequently and full `just` at sub-section completion.
- [ ] Commit: `EIMP-51 Phase 3: migrate transaction boundaries`.

## Phase 4 — Close migration and prove the contract

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `eimp51_transaction_contract_comprehensive`, `eimp01_comprehensive_the_whole_chain`, `comprehensive_multi_reviewer_end_to_end`, `eimp31_integrity_claims_comprehensive`.
- [ ] Write and pass `eimp51_transaction_contract_comprehensive` across disjoint commits, conflicting review intent, safe retry, invalid evidence, capability refusal, and complete generation publication.
- [ ] Include ALL and inclusion-list comprehensive scenarios with corrupt excluded cases, zero selection, explicit missing cases, unrelated concurrent changes, dependency refusal, scoped reports and selected-only cleanup.
- [ ] Structurally search for legacy direct mutation callers; remove the bridge only when none remain.
- [ ] Update README/API/CLI/JSON documentation and migration/rollback instructions; update every modified Markdown Last Updated section.
- [ ] Run formatting, workspace clippy with warnings denied, workspace nextest, doctests, documentation/link checks, and scoped mutation coverage of conflict/idempotence logic.
- [ ] Update EIMP 51 to `status: complete` and update `docs/eimp/INDEX.md`.
- [ ] Commit: `EIMP-51 complete: transactional storage contract`.

## Last Updated

**Date**: 2026-09-23
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Recorded the accepted scope decision; added ordered test-first
scope-model, storage enforcement, adapter migration and end-to-end isolation
tasks. Implementation and the incomplete full baseline remain unchecked.

**Date**: 2026-09-22
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Recorded recovered verification evidence and successful separate
doctest checks without claiming the interrupted full run completed.

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Recorded the passing four-test baseline and source audit;
kept Phase 0 open for the generation-selection decision and full verification.

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-09-01
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Completed Gate A with the maintainer's option 3 decision and
recorded that implementation remains ordered after EIMP 11's urgent Phase 1
corrections. Moved Gate A before its dependent Phase 0 to restore sequential
execution order.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the executable, test-first plan for reference semantics,
transactional storage, domain migration, the retention human gate, migration,
comprehensive tests, and final verification.
