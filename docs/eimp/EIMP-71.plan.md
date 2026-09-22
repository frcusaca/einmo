# EIMP-71.plan — Fail-closed operational reliability

## Reconciliation on jia — 2026-09-21

@agent: Imported from original EIMP-61 on `eimp-61-fail-closed-reliability`
(`7730f2d`) as EIMP 71; existing EIMPs 21 and 31
are unchanged. References to the imported program use the new identifiers.
Historical branch names, test names, dates, and run records remain provenance,
not proof that branch-only changes are present on jia. Execute new work on
`jia`; do not resume or create a worktree from this document.

@agent: This import preserves the Draft design and open implementation tasks.
EIMP 11's urgent corrections are complete; stronger protocol, recovery, and
operational guarantees remain work to do. Original test targets not present
on jia must be written test-first, not counted as passing coverage.


Execute after EIMP 11's urgent stage/stamp/graph corrections. Coordinate with
EIMP 51 only for capability checks and with EIMP 9 only for shared tooling.

Test names below are target names. Run existing tests immediately; add missing
targets test-first and require an intended failure before implementation.
Every phase preserves the specification's Impact Overview, Migration, and
Proposed steady state; new incompatibilities must be recorded before code.

## Phase 0 — Baseline and boundary inventory

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `config_precedence`, `cli_parses_subcommands`, `parallel_and_serial_agree`, `execute_missing_verified_key_aborts_the_whole_batch_untouched`.
- [ ] Begin work: set EIMP 71 `begun: [x]` and `status: Implementing`.
- [ ] Record clean formatting, clippy, nextest, and doctest baseline.
- [ ] Inventory every config load, positional-tail command, exit-code/JSON mapper, suite work-claim site, and production mutex/RwLock.
- [ ] Assign one authority and one failure/recovery policy to each; amend the spec before code if any boundary is missing.
- [ ] Run full `just`; commit: `EIMP-71 Phase 0: fail-closed boundary inventory`.

## Phase 1 — Strict configuration

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `config_precedence`, `malformed_existing_config_is_error`, `unknown_config_field_is_error`, `duplicate_config_field_is_error`, `wrong_typed_signing_key_is_error`, `negative_limits_are_rejected`, `overflowing_limits_are_rejected`, `missing_config_uses_defaults`.
- [ ] Write the table-driven invalid/absent/precedence tests first with exact path and field variants.
- [ ] Replace default-on-error parsing with one serde DTO, unknown-field denial, validation, and central `Result` propagation.
- [ ] Migrate every library, CLI, server, signing, and verification entry point; remove bypasses.
- [ ] Add the ordered invalid-config migration diagnostic and caller migration examples.
- [ ] Run the subset frequently and full `just`; commit: `EIMP-71 Phase 1: strict configuration`.

## Phase 2 — CLI grammar and exit parity

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `compare_require_match_exits_failure_before_positionals`, `compare_require_match_exits_failure_after_positionals`, `option_like_filename_requires_double_dash`, `promote_options_parse_before_and_after_files`, `verify_options_parse_before_and_after_files`, `json_and_prose_exit_codes_match`, `readme_cli_examples_parse`.
- [ ] Write process-level parser and exit-code cases first for every subcommand with file positionals.
- [ ] Remove or narrow `trailing_var_arg` and preserve leading-dash filenames through explicit `--`.
- [ ] Route prose and JSON through one semantic exit decision; keep `cli_main` returning `ExitCode`.
- [ ] Update README/help examples and keep them parser-tested.
- [ ] Run the subset frequently and full `just`; commit: `EIMP-71 Phase 2: CLI and exit integrity`.

## Phase 3 — Deterministic suite deadlines

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `suite_duration_limit_stops_serial_scheduling`, `suite_duration_limit_stops_parallel_scheduling`, `parallel_and_serial_agree`, `already_running_evaluations_finish_after_suite_deadline`, `deadline_reports_every_not_started_case`.
- [ ] Write injected-clock and evaluator-barrier tests first; do not assert wall-clock sleeps.
- [ ] Introduce one shared absolute deadline and a work-claim method that belongs to the scheduler state.
- [ ] Prevent claims after deadline in serial and parallel paths; explicitly record not-started cases.
- [ ] Make library, JSON, prose, and aggregate counts agree; reject unsupported configurations before starting.
- [ ] Remove stale limitation comments only after tests and docs match.
- [ ] Run the subset frequently and full `just`; commit: `EIMP-71 Phase 3: deterministic suite deadlines`.

## Phase 4 — Typed poison and service behavior

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `poisoned_verified_cache_rebuilds`, `poisoned_decision_book_returns_service_error`, `poisoned_exec_lock_fails_session_without_panicking`, `poisoned_journal_emits_visible_failure`, `drop_never_panics_after_poison`.
- [ ] Write one poison test first for every inventory row.
- [ ] Implement rebuild only for caches with intact source authority; fail decision, execution, and audit-dependent boundaries with typed errors.
- [ ] Remove production lock `unwrap`/`expect` paths; keep destructors infallible.
- [ ] Map service failures once through `ApiError` and preserve equivalent CLI/review semantics.
- [ ] Verify journal failure cannot silently suppress later audit-dependent mutations.
- [ ] Run the subset frequently and full `just`; commit: `EIMP-71 Phase 4: typed poison behavior`.

## Phase 5 — Comprehensive closure

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `eimp71_fail_closed_comprehensive`, `eimp31_integrity_claims_comprehensive`, `eimp51_transaction_contract_comprehensive`.
- [ ] Write and pass `eimp71_fail_closed_comprehensive` combining malformed-config refusal, option/exit parity, deterministic parallel deadline, and poisoned-session failure.
- [ ] Update current API/README/CLI/JSON/HTTP/developer documentation and migration/rollback; update every modified Markdown Last Updated section.
- [ ] Run formatting, workspace clippy with warnings denied, workspace nextest, doctests, documentation/link checks, and scoped mutation coverage for parser/config/deadline/poison branches.
- [ ] Update EIMP 71 to `status: complete` and update `docs/eimp/INDEX.md`.
- [ ] Commit: `EIMP-71 complete: fail-closed operational reliability`.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the executable test-first plan for strict configuration,
CLI/exit integrity, deterministic deadline scheduling, poison/service policy,
migration, comprehensive coverage, and final gates.
