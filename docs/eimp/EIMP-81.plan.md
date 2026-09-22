# EIMP-81.plan — Envelope, attestation, and suite-evidence hardening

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


Do not begin until EIMP 11 Phase 1B's urgent complete-verified-stamp correction
is implemented and green. This plan changes security-sensitive wire and
authorization behavior; the protocol gate precedes production code.

Test names below are target names. Run existing tests immediately; add missing
targets test-first and require an intended failure before implementation.
Every phase preserves the specification's Impact Overview, Migration, and
Proposed steady state; new incompatibilities must be recorded before code.

## Phase 0 — Legacy corpus and evidence baseline

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `roundtrip_byte_exact_default_separator`, `metadata_whitespace_tamper_detected`, `multi_stage_stamp_parse_preserves_order`, `sign_then_verify_round_trips`, `eimp31_integrity_claims_comprehensive`.
- [ ] Begin work: set EIMP 81 `begun: [x]` and `status: Implementing` only after EIMP 11 Phase 1B.
- [ ] Record clean formatting, clippy, nextest, doctest, and committed-corpus verification baseline.
- [ ] Inventory every committed envelope and `.section.sig` byte form, parser acceptance, stamp role/order/multiplicity, metadata form, and compatibility dependency.
- [ ] Produce golden legacy vectors and an exact signed-range/normalization ledger.
- [ ] Record current reviewer truth table and section-signature coverage/report absence without strengthening wording.
- [ ] Run full `just`; commit: `EIMP-81 Phase 0: legacy evidence baseline`.

## Phase 1 — Freeze protocol and migration design

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `parser_rejects_unknown_and_duplicate_fields`, `parser_rejects_empty_separator`, `parser_rejects_invalid_section_declaration`, `parser_rejects_structurally_invalid_stamp_chain`, `raw_prior_stamp_mutation_fails`.
- [ ] Write table-driven prospective grammar tests and versioned golden vectors first.
- [ ] Specify exact raw/canonical signed messages, domain separators, predecessor commitment, metadata constructors, stamp grammar, and legacy weaker-claim behavior.
- [ ] Specify the order-invariant reviewer authorization truth table and all matchable outcomes.
- [ ] Specify the final-suite schema, canonical ordering, affirmative outcomes, expected-signer source, absence/invalid behavior, and report integration.
- [ ] Complete dependency/security review and the ordered backup/migrate/validate/rollback/legacy-removal procedure.
- [ ] Commit proposal evidence only: `EIMP-81 Phase 1: protocol decision packet`.

## Gate A — Accept the evidence protocol

- [ ] **@human — DECISION REQUIRED:** review EIMP 81 §S.8's complete packet, including Library User Experience, Integration, Development, Migration, wire vectors, signed messages, authorization truth tables, final-suite coverage, compatibility, rollback, and cryptographic review.
- [ ] @agent: Record every decision in the specification, remove resolved Open Questions, and mark `Final` only when exact bytes and policies are frozen.
- [ ] Stop: do not implement a production format, migration, or final-suite record before acceptance.

## Phase 2 — Strict versioned envelope

### Phase 2A — Parser and validated domain

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `strict_envelope_invalid_corpus`, `metadata_constructors_reject_invalid_values`, `versioned_legacy_claim_is_explicitly_weaker`, `envelope_roundtrip_property`.
- [ ] Write invalid-corpus, compatibility, property, and fuzz seeds first.
- [ ] Introduce versioned wire DTOs and validated domain conversion with central typed errors.
- [ ] Enforce required/unique/order/trailing rules without altering signed legacy bytes.
- [ ] Keep raw-byte verification or the accepted explicit canonical message as the sole signing authority.
- [ ] Run focused tests frequently and full `just` at sub-section completion.

### Phase 2B — Predecessor representation and co-signing

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `predecessor_source_stage_tamper_fails`, `predecessor_source_digest_tamper_fails`, `predecessor_signature_commitment_tamper_fails`, `stage_location_mismatch_fails`, `cosign_signs_current_destination_assent`.
- [ ] Write accepted-vector and one-field-at-a-time mutation tests first.
- [ ] Implement one domain-separated predecessor-message constructor shared by sign and verify.
- [ ] Bind source/destination/case fields exactly as frozen; reject stage/location mismatch.
- [ ] Make co-sign wording and bytes represent current destination assent unless the frozen protocol explicitly proves more.
- [ ] Run focused tests frequently and full `just`; commit: `EIMP-81 Phase 2: strict envelope and predecessor evidence`.

## Phase 3 — Reviewer authorization and honest types

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `verified_attestation_human_then_computer_fails`, `verified_attestation_computer_then_human_fails`, `verified_attestation_requires_stamp`, `verified_attestation_requires_expected_signer`, `verified_attestation_order_is_irrelevant`, `compression_score_is_not_entropy_or_identity`.
- [ ] Write the full truth-table permutations first, including missing,
  duplicate, invalid, prohibited, unexpected, and required multi-signer cases.
- [ ] Implement reviewer policy as a pure method over the complete verified
  evidence set; no first-match or order-dependent logic.
- [ ] Thread typed authorization outcomes through library, CLI, JSON, review,
  TUI, and HTTP.
- [ ] Replace score/status/role/metadata strings with validated types and honest
  language; preserve compatibility DTOs where required.
- [ ] Run focused tests frequently and full `just`; commit: `EIMP-81 Phase 3: reviewer authorization and honest evidence types`.

## Phase 4 — Outcome-bearing final-suite evidence

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `final_suite_evidence_round_trips`, `final_suite_case_order_add_remove_tamper_fails`, `final_suite_outcome_tamper_fails`, `final_suite_expected_signer_required`, `final_suite_absent_is_not_present`, `final_suite_invalid_is_failure`, `final_suite_empty_corpus_refused`.
- [ ] Write canonical vectors and all absent/invalid/stale/unauthorized tests first.
- [ ] Implement the frozen record as a distinct type/file from `.section.sig` with one canonical message constructor.
- [ ] Build only from verified artifact/gate/reviewer outcomes and an immutable ordered case set.
- [ ] Integrate explicit verification and report fields; do not silently make external CI/release policy require it.
- [ ] Preserve current `.section.sig` semantics and EIMP 5 performance boundary.
- [ ] Run focused tests frequently and full `just`; commit: `EIMP-81 Phase 4: final-suite evidence`.

## Phase 5 — Migration and comprehensive closure

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `eimp81_evidence_protocol_comprehensive`, `eimp31_integrity_claims_comprehensive`, `comprehensive_multi_reviewer_end_to_end`, `eimp01_comprehensive_the_whole_chain`.
- [ ] Write and pass `eimp81_evidence_protocol_comprehensive` across legacy/new parsing, predecessor mutations, reviewer permutations, valid/absent/invalid final-suite evidence, and non-claims.
- [ ] Implement backup, CLI-only regenerate/promote/re-sign migration, side-by-side validation, rollback, support-window diagnostics, and legacy-removal gate.
- [ ] Update README/API/CLI/JSON/review/TUI/server/report documentation and EIMP 41 consistency tests; update every modified Markdown Last Updated section.
- [ ] Run formatting, workspace clippy with warnings denied, workspace nextest, doctests, compatibility corpus, property/fuzz smoke, link checks, and scoped mutation coverage of parser/signature/authorization predicates.
- [ ] Update EIMP 81 to `status: complete` and update `docs/eimp/INDEX.md`.
- [ ] Commit: `EIMP-81 complete: envelope attestation and suite evidence`.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the dependency-gated, test-first execution plan for wire
inventory, exact protocol review, strict parsing, predecessor evidence,
complete-set authorization, final-suite evidence, compatibility migration,
fuzz/property coverage, and comprehensive closure.
