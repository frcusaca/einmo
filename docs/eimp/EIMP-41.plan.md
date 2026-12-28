# EIMP-41.plan — Integrity, provenance, and decomposition charter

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


## jia integration — remaining work

- [x] Establish relevant tests using [these instructions](../../README.md#running-specific-tests): existing `eimp01_comprehensive_the_whole_chain`; restore and adapt `documentation_stage_list_matches_stage_all`, `documentation_transition_list_matches_authoritative_graph`, `documentation_links_resolve`, `readme_cli_examples_parse`, and historical `eimp31_integrity_claims_comprehensive` before counting them as runnable coverage.
      (2026-12-28 01:20)
      All five restored on jia, written before the documentation they check
      and seen to fail first (three failed on the missing README markers and
      boundary wording; the behavioral walk passed). Adaptations: markers are
      `eimp41:stage-order` / `eimp41:legal-transitions`; the link test covers
      `README.md`, `zweimomo/README.md`, and both EIMP-41 documents; the CLI
      test covers six canonical commands; the comprehensive test is
      `eimp41_integrity_claims_comprehensive`, rewritten for today's gate —
      it asserts the computer key at `checked` is accepted, the computer key
      at `verified` is refused by the gate, an unconfigured reviewer passes
      any other key, and a configured one rejects a valid stamp from the
      wrong key. Subset:
      `just test documentation_ readme_cli eimp41_ eimp01_comprehensive`.
      Added beyond the named five: `zweimomo/tests/readme_examples.rs`, which
      type-checks every README Rust example (see the next item but one).
- [x] Re-audit the evidence ledger against jia, especially D7 and D11–D12 after EIMP 11 Phase 1; retain exact-byte, authorization, and final-suite non-claims.
      (2026-12-28 01:20)
      Recorded in [the ledger's jia re-audit](EIMP-41.workfile.evidence-ledger.md#jia-re-audit--2026-12-28).
      D7 and D11 are fixed and pinned by tests; **D12 is unchanged** (the
      reviewer is an optional key prefix, and without one any non-computer
      key passes) and is published as the central boundary; D14 unchanged.
      D3, D4 (general grammar), D5, and D15 were not re-audited and no
      published claim depends on them. New findings D17–D21.
- [x] Review the original branch publication diff; write/adapt consistency tests first, then update current README and Rust-facing claims to today's behavior. Do not copy obsolete first-stamp or non-adjacent graph limitations.
      (2026-12-28 01:20)
      Read `git diff b482444 origin/eimp-31-integrity -- README.md src
      zweimomo/README.md`. Adopted its structure (a "Current integrity claims
      and boundaries" section, the two markers, narrowed intro and verified
      wording) and **not** its first-stamp/optional-stamp limitation or its
      `output>verified,verified>checked` transitions, both obsolete on jia.
      Rust-facing: crate docs, `Stage`, `ValidationLevel`, `TestConfig`,
      `StageDirs`, `corpus_signer` module docs, and the `promote` help text.
      Beyond the branch's scope, found by checking rather than by the diff:
      three README appendix examples no longer compiled and were rewritten
      (D17, D18), now enforced by `zweimomo/build.rs` +
      `zweimomo/tests/readme_examples.rs`; seventeen broken rustdoc links
      fixed (D20).
- [x] Run the focused tests, full formatting/clippy/nextest and separate doctest gates, link checks, and document the applicability of scoped mutation coverage.
      (2026-12-28 01:20)
      `cargo fmt --check` exit 0; `cargo clippy --workspace --all-targets --
      -D warnings` exit 0; `cargo nextest run --workspace --no-fail-fast`:
      **463 run, 463 passed** (455 before this integration). `cargo test
      --workspace --doc`: three crates, zero doctests each — the README
      examples are covered by the include-based harness instead, which was
      confirmed able to fail by reintroducing a one-argument
      `TestConfig::new` (error E0061) and reverting. `RUSTDOCFLAGS="-D
      warnings" cargo doc --no-deps` clean for all three crates. Links:
      `documentation_links_resolve`. **Mutation coverage: not applicable** —
      this integration changes documentation, doc comments, and tests only;
      no production logic was added or altered, so there is no mutant for the
      new tests to kill beyond the claims they already assert directly.
- [ ] Mark EIMP 41 complete only after publication is integrated and verified; update the index and commit.
      **Held for the maintainer (2026-12-28).** Publication is integrated and
      the gates are green, but the new README wording states einmo's public
      integrity claims — in particular that a verified gate without a
      configured reviewer "has not established that a particular person, or
      any person, signed". Gates A and B accepted the vocabulary in August;
      this exact text has not been read by the maintainer. PTAL at README
      §"Current integrity claims and boundaries" before this box is checked.

## Historical execution record — original branch only

The checked tasks below preserve work and approvals performed on the original
branch. They do not close the jia integration tasks above. Old worktree paths,
test names, commit messages, and test totals are historical records only.

## Phase 0 — Establish evidence and a clean proposal baseline

@agent: Do not make a Rust, fixture, or authoritative-claim change until the
recorded baseline and evidence ledger make the affected claim testable.

- [x] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `metadata_whitespace_tamper_detected`, `generated_promotes_only_into_output`, `eimp01_output_gate_goes_red_on_divergence_and_green_after_promotion`, `promote_flags_non_human_for_the_computer_key_on_verified`.
      (2026-08-28 12:52)
  The original draft named nonexistent tests
  `verified_attestation_human_then_computer_fails` and
  `documentation_links_resolve`; the former was replaced by the current
  verified-stage policy test and the latter remains future documentation
  coverage rather than a baseline test.
- [x] Record the `just`/nextest baseline and toolchain state; run and record
  fmt, workspace clippy, workspace nextest, and doctest results separately
  before a Rust/fixture change.
      (2026-08-28 13:11)
  Installed `just 1.58.0` and `cargo-nextest 0.9.143`. The full `just` gate
  passed after supplying Python 3.14's development-library directory through
  `LIBRARY_PATH`; workspace doctests passed separately with zero doctests in
  each of the three crates.
- [x] Read EIMP 01 §S.0, EIMP 11 §S.20, the EIMP 11 transition, transaction,
  durability, persistence, attestation, and crate/document workfiles, and the
  current README integrity/gate material.
      (2026-08-28 13:11)
- [x] Create the EIMP 41 evidence ledger with columns: claim subject, source
  location, fixture/test, exact observed behavior, proposed wording, non-claim,
  owner, discrepancy, and disposition.
      (2026-08-28 13:11)
  Created
  [`EIMP-41.workfile.evidence-ledger.md`](EIMP-41.workfile.evidence-ledger.md).
- [x] Commit: `EIMP-41 Phase 0: integrity evidence baseline`.
      (2026-08-28 13:21)

## Phase 1 — Audit byte, stage, and suite evidence

### Phase 1A — Verify envelope and stage-promotion evidence (§S.2–S.4)

- [x] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `metadata_whitespace_tamper_detected`, `promote_refuses_tampered_source`, `promote_cosigns_when_destination_content_matches`, `full_promotion_chain_verifies`, `output_level_accepts_a_baseline_with_no_generated_stamp`, `multi_stage_stamp_parse_preserves_order`, `empty_passphrase_verified_stamp_is_detectably_computer`.
      (2026-08-28 13:27)
  The original reviewer-among-cosigners test name does not exist; its missing
  policy coverage is recorded for Phase 1B rather than inferred from another
  test.
- [x] Trace raw-byte verification, stamp-chain verification, and every
  `stage:<name>` creation path from parser to promotion; record exactly what is
  signed and no inferred property.
      (2026-08-28 13:27)
- [x] Audit generated, output, checked, and verified artifacts against signed
  fixtures, including invalid, missing, duplicate, human, and computer-key
  stamp cases.
      (2026-08-28 13:27)
- [x] Record the exact immediate-predecessor relation actually evidenced by a
  promotion; if source stage/hash/signer material is absent or ambiguous, mark
  it as a discrepancy rather than promised provenance.
      (2026-08-28 13:27)
- [x] Draft the stage rows of §S.3 using only the ledger evidence and list the
  non-claims beside each row.
      (2026-08-28 13:27)
- [x] Run the focused subset whenever a new audit fixture/test is added; run the
  full `just` gate when the sub-section completes once the environment blocker
  is removed.
      (2026-08-28 13:34)
  No fixtures or Rust tests changed. The full gate passed formatting, workspace
  clippy with warnings denied, and all 424 nextest tests.
- [x] Commit: `EIMP-41 Phase 1A: stage evidence and claim draft`.
      (2026-08-28 13:34)

### Phase 1B — Verify gate, reviewer, and suite-signature evidence (§S.3–S.4)

- [x] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `eimp01_output_gate_goes_red_on_divergence_and_green_after_promotion`, `verified_level_does_not_report_output_checked_problems`, `execute_reports_non_human_for_a_computer_key_verified_promotion_but_not_a_real_one`, `comprehensive_multi_reviewer_end_to_end`, `sign_then_verify_round_trips`, `tampered_section_after_signing_fails_verify`, `update_corpus_signature_re_signs_when_stale`.
      (2026-08-28 13:37)
  The originally named human/computer ordering tests do not exist. Their exact
  missing coverage is recorded as a discrepancy, not represented by the
  replacement baseline. All seven existing focused tests passed.
- [x] Audit output, checked, and verified gate inputs, comparisons, success
  meanings, and failure paths; prove that each gate owns only its adjacent link.
      (2026-08-28 13:37)
- [x] Audit reviewer-key and computer-key classification across all verified
  stamps, then draft the exact supported “human attested” wording.
      (2026-08-28 13:37)
  The implementation checks only the first verified-role stamp and does not
  require one; the desired human-attested wording is therefore unsupported.
- [x] Audit CorpusSigner/final-suite signature construction, ordering, covered
  cases/results/outcomes, signer rule, invalid/absent behavior, and report
  surface. Do not write a suite-level claim until that coverage is recorded.
      (2026-08-28 13:37)
- [x] Add or name test-first coverage for every newly documented suite-signature
  field, ordering rule, absent-signature outcome, and human-attestation policy.
      (2026-08-28 13:37)
  Existing digest, order, tamper, create/no-op/stale, and computer-report tests
  are named in the ledger. Missing verified-stamp order permutations,
  required-role enforcement, signer authorization, absent-signature gate
  outcome, and outcome-bearing suite coverage require later test-first work.
- [x] Reconcile the stage, gate, and suite rows into one claim matrix; every row
  names evidence, success meaning, and non-claim.
      (2026-08-28 13:37)
- [x] Run the focused subset frequently and the full `just` gate after the
  sub-section completes once available.
      (2026-08-28 13:45)
  The focused subset passed 7/7. The full gate passed formatting, workspace
  clippy with warnings denied, and all 424 nextest tests.
- [x] Commit: `EIMP-41 Phase 1B: gates and suite evidence`.
      (2026-08-28 13:45)

## Gate A — Accept the integrity and provenance statement

- [x] **@human — INTENDED STANDARD ACCEPTED:** the maintainer marked §S.3
  `lgtm` and §§S.4–S.5 `ok`. Treat those sections as the design target while
  the audit determines which wording current evidence supports.
      (2026-08-28 12:52)
- [x] **@human — DECISION REQUIRED:** present the evidence ledger and the concise
  stage/gate/suite claim matrix from EIMP 41 §§S.2–S.4. The request must state
  all Library User Experience, Integration, Development, and Migration effects,
  identify every discrepancy or unsupported desired claim, and ask whether this
  wording is the current einmo integrity/attestation standard.
      (2026-08-28 14:16)
  The maintainer answered `yes`, accepting the audited narrowed matrix and its
  recorded unsupported stronger claims as future implementation work.
- [x] Stop: do not change current authoritative documentation or create EIMP-B
  through EIMP-G until Gate A accepts or amends the statement.
      (2026-08-28 14:16)
  Gate A accepted the matrix; Phase 2 may assign ownership. No child EIMP has
  been created.

## Phase 2 — Assign ownership and produce the program charter

- [x] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `eimp01_generate_promote_comprehensive`; run `eimp_check.py check` and the local Markdown-target check recorded in the ownership ledger.
      (2026-08-29 09:57)
  The proposed `documentation_links_resolve`,
  `eimp_index_matches_frontmatter`, and
  `no_active_document_points_to_superseded_behavior` Rust tests do not exist;
  they remain explicit EIMP-F/Phase 3 test-first requirements rather than
  silently passing names. The existing focused test passed before and after
  the environment rollover.
- [x] Inventory every unchecked EIMP 11 plan item, EIMP 8 P-item, and overlapping
  EIMP 1, EIMP 4, EIMP 9, and EIMP 01 requirement against the accepted matrix.
      (2026-08-29 09:57)
  The ledger also includes EIMP 5 because its Merkle/performance scope touches
  but does not own final-suite semantics.
- [x] Complete §S.5's ledger for EIMP-B through EIMP-G: included work,
  exclusions, dependencies, human decisions, proposed owner, and exact tests.
      (2026-08-29 09:57)
  Created
  [`EIMP-41.workfile.ownership-ledger.md`](EIMP-41.workfile.ownership-ledger.md).
- [x] For every candidate, decide whether to create a numbered EIMP, merge it
  into an existing EIMP, defer it with a triggering condition, or reject it;
  explain the consequence for API, integration, development, and migration.
      (2026-08-29 09:57)
  Recommend creating B–E in dependency order and deferring F–G without
  reserving identifiers. Existing EIMPs retain the audited boundaries.
- [x] Update EIMP 11 with timestamped ownership handoffs only after the ledger
  gives each moved task and test one active owner.
      (2026-08-29 09:57)
  Recorded completion of EIMP-A's matrix/map deliverable in EIMP 11 and linked
  the ledger. Gate B remains open, so candidate implementation tasks correctly
  remain with EIMP 11 until accepted numbered children receive handoffs.
- [x] Re-run `eimp_check.py check`, link checks, and the focused subset; run
  full `just` when available.
      (2026-08-29 10:07)
  Numbering and all local Markdown link targets passed. The focused test
  passed. The first sandboxed full run exposed five socket-bind restrictions;
  all five passed outside the socket sandbox, followed by a clean unrestricted
  full gate: formatting, workspace clippy with warnings denied, and 424/424
  nextest tests.
- [x] Commit: `EIMP-41 Phase 2: ownership and decomposition charter`.
      (2026-08-29 10:07)

## Gate B — Accept the ownership map

- [x] **@human — DECISION REQUIRED:** present the complete EIMP-B through EIMP-G
  disposition and existing-EIMP overlap ledger. For each proposed child, show
  its exact claim, exclusions, dependencies, compatibility/migration effects,
  and why it deserves a separate EIMP. Ask for approval of the map, not an
  abstract endorsement of future work.
      (2026-08-30 15:08)
  @human: The maintainer replied `approve, continue please`, accepting creation
  of EIMP-B through EIMP-E with the ledger's scopes and deferring EIMP-F and
  EIMP-G without reserved identifiers.

  @agent: The reply did not select the optional seven-day bounded
  incomplete-generation retention rule. Keep that policy as an explicit human
  decision in EIMP-B rather than treating it as accepted.
- [x] Stop: do not create any later child EIMP until Gate B is recorded.
      (2026-08-30 15:08)
  Gate B is recorded above; Phase 3 may create the approved children.

## Phase 3 — Publish the accepted standard and close the charter

@agent: Preserve historical rationale. Change a current-state claim only after
the accepted matrix gives it evidence, an owner, and a stated non-claim.

- [x] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `documentation_stage_list_matches_stage_all`, `documentation_transition_list_matches_authoritative_graph`, `documentation_links_resolve`, `readme_cli_examples_parse`, `eimp31_integrity_claims_comprehensive`.
      (2026-08-30 15:31)
  Tests were written before publication. The initial focused run passed link
  and CLI parsing and failed the stage/transition checks only because the new
  README authority markers were absent; all five pass after publication.
- [x] Update the current README, developer/architecture documentation, CLI help,
  review/TUI/server wording, and JSON/report documentation to the accepted
  matrix; preserve historical documents as historical rather than silently
  rewriting their rationale.
      (2026-08-30 15:31)
  README and Rust-facing docs now state current evidence and non-claims.
  Zweimomo's review documentation distinguishes accumulated signatures from
  human authorization. The current executable graph's two EIMP 01
  discrepancies are published rather than represented as already fixed.
- [x] Add consistency tests linking stage names, adjacent transitions,
  reviewer-policy wording, and suite-signature coverage to their authorities.
      (2026-08-30 15:31)
- [x] Mark or create each approved child EIMP using `eimp_check.py gen_next` in
  its own worktree; do not reserve numbers for deferred candidates.
      (2026-08-30 17:26)
  Created EIMPs 41, 51, 61, and 71 in sibling worktrees using sequential
  `gen_next` results; each has a specification, executable plan, index entry,
  dependency gates, impacts, migration, tests, and completion conditions.
  F–G remain unnumbered.
- [x] Write and verify `eimp31_integrity_claims_comprehensive`, which exercises
  a generated-to-verified chain, valid and invalid reviewer evidence, valid and
  absent suite-signature evidence, and documentation/report wording without
  asserting unsupported Git/CI/durability claims.
      (2026-08-30 15:31)
  The test passes and treats current `.section.sig` as optional stage-section
  evidence, not outcome-bearing final-suite evidence.
- [x] Run formatting, workspace clippy with warnings denied, workspace nextest,
  doctests, documentation/link checks, and scoped mutation coverage after
  relevant Rust tests exist; record machine-readable results.
      (2026-08-30 18:06)
  `just` passed formatting, workspace clippy with warnings denied, and all 429
  nextest tests (run `b21f69e3-5495-4765-9f39-95d698063967`). The CI profile
  passed all 415 applicable tests (run
  `ea458c20-047b-43cf-8289-eff29bd5955a`) and wrote
  `target/nextest/ci/junit.xml`. Workspace doctests passed for all three
  crates; `eimp_check.py check` reported 17 consecutive numbered EIMPs;
  documentation-link and focused consistency tests passed; and
  `git diff --check` was clean. Scoped mutation execution is not applicable:
  this standards EIMP changed documentation, Rust documentation, and test
  code, with no production expression in its diff for cargo-mutants to alter.
- [x] Update EIMP 41 frontmatter to `status: complete`, update the index and all
  Markdown Last Updated sections, then commit: `EIMP-41 complete: integrity and
  provenance charter`.
      (2026-08-30 18:06)

## Last Updated

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Executed the jia integration checklist: four of five boxes
checked with evidence (tests restored and adapted, ledger re-audited, README
and Rust-facing claims updated to today's behavior, full gates run). The
completion box is held for the maintainer's read of the published wording.

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-30 (4)
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded clean default and CI/JUnit test gates, doctests, EIMP and
diff checks, the no-production-mutants disposition, and completion of EIMP 41.

**Date**: 2026-08-30 (3)
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Completed numbered child creation and EIMP 11 handoff: EIMPs 41,
51, 61, and 71 now own B–E; deferred F–G remain unnumbered.

**Date**: 2026-08-30 (2)
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Completed the Phase 3 test-first documentation publication and
comprehensive integrity-claims test. Added current-behavior caveats for
reviewer policy, section signatures, and the executable transition graph.
Child creation and final gates remain.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded Gate B approval: create EIMP-B through EIMP-E, defer
EIMP-F and EIMP-G without identifiers, and leave incomplete-generation
retention as an explicit EIMP-B human decision. Opened Phase 3.

**Date**: 2026-08-29
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Completed and committed Phase 2: Gate A record, exhaustive
ownership proposal, EIMP 11 handoff record, corrected nonexistent test names,
numbering/link/focused checks, and the clean 424-test full gate. Execution now
stops at Gate B.

**Date**: 2026-08-28
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded the maintainer's Gate A acceptance of the audited,
narrowed integrity matrix and opened Phase 2 ownership/decomposition work. No
child EIMP was created.

**Date**: 2026-08-27
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the executable plan for EIMP 41: evidence audit, accepted
claim matrix, ownership charter, documentation enforcement, and handoff to
later numbered EIMPs. Recorded the missing `just` baseline as an environment
blocker rather than substituting another test contract.
