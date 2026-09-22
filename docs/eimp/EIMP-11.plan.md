# EIMP-11.plan — Reliability hardening and transactional persistence

Execute this plan sequentially on `jia`. Read
[`EIMP-11.md`](EIMP-11.md) before beginning. Every sub-section's test list is
live: add each new test name as it is written, run the subset frequently, and
run the full `just` gate when that sub-section completes.

Test names in an “Establish relevant tests” checkbox are stable target names.
Names already present in the tree are the old subset to run immediately. A name
not yet present is created by that sub-section's following test-first task,
added to the runnable subset as soon as it lands, and must fail for the intended
reason before implementation begins. Do not interpret a not-yet-present target
name as a passing test or silently substitute a different test.

Items marked **HUMAN DECISION REQUIRED** are hard stops. The implementing
agent prepares evidence and a recommendation, then asks the maintainer and
does not implement the affected semantic/design choice until the maintainer
answers. The request must follow `eimp.md`'s human-communication protocol and
state that it comes from EIMP 11 and that work is on `jia`.

## Current ownership — 2026-09-21

@agent: This section and the timestamped handoffs supersede the historical
review queue and tranche schedule below. Phase 1 is complete; the maintainer's
unrestricted run passed all 445 tests. Old approvals are preserved, not reopened.

| Alias | Active owner | State and next work |
|---|---|---|
| A | [EIMP 41](EIMP-41.plan.md) | Charter accepted; branch-only publication/tests still need audited integration |
| B | [EIMP 51](EIMP-51.plan.md) | Final; Gate A option 3 accepted; finish Phase 0 using the existing [inventory](EIMP-11.workfile.phase2a-operation-inventory.md) |
| C | [EIMP 61](EIMP-61.plan.md) | Draft; transaction contract tests first, then prototypes and architecture Gate A |
| D | [EIMP 71](EIMP-71.plan.md) | Draft; fail-closed configuration/CLI/deadlines/poisoning |
| E | [EIMP 81](EIMP-81.plan.md) | Draft; protocol evidence and Gate A before wire changes |
| F/G | No identifiers | Deferred; EIMP 11 retains full documentation reset; source provenance waits for a threat model |

EIMP 9 owns Phase 3D tooling implementation; its old block below is an umbrella
acceptance checklist, not authority to implement another tooling contract.
EIMP 4 owns the crate split; Phase 4E retains measurement/policy integration
only. EIMPs 01, 1, 5, and 8 retain their original semantics/product/performance/
finding ownership. EIMP 11 Phases 5–6 retain refactoring, documentation reset,
disposition decisions, and cross-child verification. Do not mark the umbrella
complete merely because child handoffs are checked.

## Human review queue

Review these items in order. Checking an item records approval of the linked
first-pass recommendation unless the checkbox is annotated with an amendment.
An amendment must also be copied into the corresponding EIMP 11 section before
implementation crosses that gate. For each item, review all standardized
descriptors in its workfile: **Einmo Library User Experience changes**,
**Einmo Integration changes**, **Einmo Development changes**, and
**Migration**. Approval
therefore covers both the policy and its stated API, CLI/test/CI, documentation,
contributor-workflow consequences, and ordered compatibility work.

- [x] **[HUMAN REVIEW 1 — RESOLVED] Transition graph:** review Decision A in
  [`EIMP-11.workfile.transitions-and-review.md`](EIMP-11.workfile.transitions-and-review.md).
  Decide whether to remove `verified → checked`, use `retract verified` to
  withdraw attestation, and reserve historical restoration for separate design.
      (2026-08-27 14:17)
  Accepted with ordering amendment: complete Phase 1B's complete-stamp and
  multi-signature semantics first, then remove the backward edge and test
  multiple checked signers followed by a human verified signer.
- [x] **[HUMAN REVIEW 2 — RESOLVED] Confirmed review boundary:** review
  Decision B.1 in the transitions/review workfile. Decide whether confirmed
  batch plans are suite-wide all-or-nothing in EIMP 11, with partial execution
  deferred and `execute_one` retained as the smaller explicit boundary.
      (2026-08-27 14:17)
  Accepted as proposed.
- [x] **[HUMAN REVIEW 3 — MERGED INTO EIMP-A] Transaction semantics:** review
  [`EIMP-11.workfile.transaction-semantics.md`](EIMP-11.workfile.transaction-semantics.md)
  in this order: operation descriptors and boundaries; dependency observations;
  conflict/idempotence rules; same-body co-sign merge; incomplete-generation
  retention; reference-model deliverables. Decide whether the newest incomplete
  generation is retained for seven days by default with configurable bounds.
  External Git owns completed history, signed envelopes carry their immediate
  source-stage/hash/signature link, and transaction revisions are recovery/
  concurrency metadata rather than a browsable archive. EIMP-A must place the
  still-open incomplete-generation-retention choice in the stage-by-stage claim
  and ownership context before asking it again.
      (2026-08-27 15:02)
- [x] **[HUMAN REVIEW 3A — FIRST CHILD SELECTED] EIMP decomposition:** review
  [`EIMP-11.md` §S.20](EIMP-11.md#s20--suggested-extraction-eimps).
  The maintainer selected EIMP-A as the first child: a plain-language,
  stage-by-stage integrity and provenance standard explaining exactly what
  signatures guarantee and what they do not. EIMP-A also proposes the complete
  disposition of EIMP-B through EIMP-G and overlapping existing EIMPs before
  deeper work is split out. Current documentation adopts the accepted standard
  after that EIMP completes.
      (2026-08-27 15:02)
- [x] **[HUMAN REVIEWS 4–5 — MERGED INTO EIMP-A] Durability and persistence:**
  The durability and persistence workfiles are inputs to EIMP-A's integrated
  claim/ownership analysis. They are not independent human gates. EIMP-A must
  explain operational coherence versus signed integrity, show exactly which
  questions belong to later EIMP-B/EIMP-C, and present them in context before
  requesting another decision.
      (2026-08-27 15:02)
- [x] **[HUMAN REVIEW 6 — RESOLVED/DEFERRED] Attestation score:** review
  [`EIMP-11.workfile.attestation-score.md`](EIMP-11.workfile.attestation-score.md).
  The maintainer chose to retain the compression score. It must not be described
  as entropy, identity, or proof of human participation. A second password
  quality score/interface may be proposed in EIMP-E, but is not urgent EIMP 11
  work; do not remove the current API or dependencies under Gate D.
      (2026-08-27 14:38)
- [x] **[HUMAN REVIEW 7 — DIRECTION ACCEPTED; MEASUREMENTS CONFIRM] Crate
  boundary:** review Decision E in
  [`EIMP-11.workfile.crate-and-document-boundaries.md`](EIMP-11.workfile.crate-and-document-boundaries.md).
  Decide whether to ratify EIMP 4's core/server split and where corpus signing
  belongs; amend the split only if measurements contradict its assumptions.
  Review the dependency→ownership→testing→release steady-state model.
  Accepted with the requirement that the standardized distribution support
  managing and reviewing cases through `cargo einmo`.
      (2026-08-27 14:38)
- [x] **[HUMAN REVIEW 8 — DIRECTION ACCEPTED; FINAL DISPOSITIONS WAIT FOR LEDGER]
  Document disposition:** review Decision F in the crate/document workfile.
  Decide whether the proposed direction is correct: complete EIMP 01 normally,
  retain EIMP 9 until its tooling contract lands, and narrow EIMP 8 finding by
  finding. Final status/banner/removal approval waits for the populated
  requirement-migration ledger. Review the fact→authority→migration→historical
  record lifecycle as the continuing documentation standard.
  Accepted as the direction; individual status/banner/removal actions remain
  blocked on the completed ledger at Gate F.
      (2026-08-27 14:38)

## Execution tranches and stop points

The plan remains sequential, but its work is partitioned into contiguous
tranches. An agent may execute one tranche straight through without asking a
question. It stops at the following human gate and does not enter the next
tranche until every decision listed at that gate is recorded in EIMP 11.

| Tranche | Status now | Contiguous work | Stops before |
|---|---|---|---|
| **A — critical fixes** | **Executable immediately; Reviews 1–2 resolved** | Phase 0; Phase 1A; Phase 1B; Phase 1C's forward-graph correction and evidence | Recorded Gate A disposition |
| **B — atomicity evidence** | Waiting on accepted EIMP-A ownership map after Phase 1C | Finish Phase 1C; then execute or hand off Phase 2A exactly as EIMP-A assigns it | EIMP-A contextualizes generation retention, durability, and persistence before another decision |
| **C — persistence API and prototypes** | Waiting on EIMP-A and its approved EIMP-B/EIMP-C disposition | Execute or hand off Phase 2B–2D under one recorded owner per task | Architecture selection in the owner assigned by EIMP-A |
| **D — backend and general hardening** | Waiting on Gate C; Review 6 resolved | Finish Phase 2D; Phase 2E; all of Phase 3; Phase 4A; Phase 4B; Phase 4C documentation correction | Recorded Gate D disposition |
| **E — type and dependency evidence** | Executable after Tranche D; Gate D resolved | Finish Phase 4C; Phase 4D; Phase 4E measurements | Gate E: ratify or amend EIMP 4; place corpus signing |
| **F — maintainability and documentation preparation** | Waiting on Gate E | Finish Phase 4E; Phase 5A; Phase 5B; Phase 5C inventory, migration ledger, and proposed dispositions | Gate F: approve old-document dispositions |
| **G — deprecation and closure** | Waiting on Gate F | Finish Phase 5C and Phase 6 | No further known human gate |

“Waiting” here means only that the tranche may not be implemented yet. The
preceding tranche deliberately includes all research, prototypes,
measurements, and recommendations needed for the human to answer the next
gate without sending the implementer back for more routine discovery.

### Task markers and dependency discipline

- **`[SEQ]`** — run after the preceding numbered task in that sub-section;
  it changes the same contract or depends on the preceding artifact.
- **`[PAR lane-name]`** — may run concurrently with other `PAR` lanes after
  the sub-section's test-establishment and test-first tasks are complete.
- **`[JOIN]`** — do not start until every named parallel lane immediately
  above it has completed and its artifacts have been reviewed together.
- **`[HUMAN]`** — hard stop described by `HUMAN DECISION REQUIRED`.

Parallel lanes may inspect and test independently, but they must not edit the
same source or Markdown file concurrently. When two lanes touch one file,
execute them sequentially or assign one lane ownership of the shared edit.
No Cargo commands run concurrently because this repository shares target
state in some environments. A phase-level commit follows each join so a
partially integrated set of lanes never becomes the new baseline.

### Design workfile dependency map

The workfiles are EIMP 11 design evidence, not separately executable EIMPs.
They expose boundaries that may become sub-EIMPs only after dependencies and
accepted semantics are stable.

| Workfile | May proceed after | Must join before | Possible later extraction signal |
|---|---|---|---|
| transitions and review | current-code audit | resolved Decisions A and B.1 before API freeze | separately designed historical restore or partial-review UX |
| transaction semantics | mutation inventory and §S.4 vocabulary | Gate B and API freeze | backend-independent transaction types become independently releasable work |
| durability | mutation inventory and §S.4 vocabulary | Gates B.2 and C | platform enablement needs a distinct verification lifecycle |
| persistence prototypes | Gate B plus stable contract tests | Gate C | selected backend/migration can execute independently |
| attestation score | complete-stamp integrity correction | Gates D and E | a replacement password-advice facility gains a distinct security policy |
| crate and document boundaries | dependency/document inventory | Gates E and F | crate split or EIMP 8 migration gains its own acceptance boundary |

Transaction semantics and durability may run in parallel. Persistence
prototypes depend on both and compare against one shared contract. Crate and
document evidence is independent until current architecture documentation must
describe selected persistence and package boundaries. Do not create a sub-EIMP
merely for file size; extract only work with its own normative decision,
testable completion condition, and execution sequence that leaves EIMP 11
unambiguous.

### Extraction execution protocol (§S.20)

- [x] Reconcile accepted EIMP-A charter as EIMP 41 with both historical ledgers and an explicit unfinished jia-publication checklist.
      (2026-09-21 17:45)
- [x] Preserve charter Gates A/B and transaction Gate A; create approved B–E as EIMPs 51/61/71/81 using consecutive helper assignments.
      (2026-09-21 17:45)
- [x] Replace transferred implementation blocks with exact timestamped handoffs and preserve the existing operation inventory as EIMP 51 Phase 0 input.
      (2026-09-21 17:45)
- [x] Retain EIMPs 01/1/4/5/8/9 ownership, leave EIMPs 21/31 untouched, and defer F/G without identifiers. EIMP 11 retains integration and closure; handoff is not feature completion.
      (2026-09-21 17:45)
- [x] Verify numbering, index, local links, and each handoff before committing the reconciliation.
      (2026-09-21 17:50)
  Numbering is consecutive through EIMP 81; all 130 local link targets in
  the 16 changed Markdown files resolve. Diff whitespace checks pass.
  Documentation only: no new Rust-test result is claimed; the prior
  maintainer-supplied unrestricted baseline remains 445/445 passing.

## Tranche A — Critical fixes (executable immediately)

## Phase 0 — Begin and re-baseline

- [x] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `metadata_whitespace_tamper_detected`, `promote_refuses_tampered_source`, `verified_level_rejects_empty_passphrase_key`, `generated_promotes_only_into_output`, `eimp01_output_gate_goes_red_on_divergence_and_green_after_promotion`.
      (2026-09-01 13:31)
  The four existing targets passed. `verified_level_rejects_empty_passphrase_key`
  is intentionally absent and remains Phase 1B's test-first target; it was not
  treated as passing or replaced by another test.
- [x] **[SEQ 0.1]** Re-run the complete repository gates before substantive work; resolve any pre-existing failure first and record environment-only blockers without substituting `cargo test` for the required nextest contract.
      (2026-09-01 13:31)
  - [x] Record toolchain, clippy, nextest, Python-development-library, and target-directory state.
        (2026-09-01 13:31)
    Rust/Cargo/Clippy 1.98.0, just 1.58.0, and cargo-nextest 0.9.88.
    Runs override ambient `CARGO_TARGET_DIR=/yolo/target` and
    `RUSTC_WRAPPER=sccache` with `CARGO_TARGET_DIR=/yolo/einmo/target` and an
    empty wrapper. Python linking uses
    `LIBRARY_PATH=/usr/lib/python3.14/config-3.14-x86_64-linux-gnu`.
  - [x] Confirm fmt, workspace clippy, workspace nextest, and doctest outcomes separately.
        (2026-09-01 13:31)
    `just` passed formatting, workspace clippy with warnings denied, and all
    424 nextest tests (run `769d69f4-9c95-4073-8965-80a7089f458f`). Workspace
    doctests passed separately for einmo, einmo-tools, and zweimomo, each with
    zero doctests. The slowest existing corpus re-sign test took 119.525s
    against the unchanged 120s nextest limit.
  - [x] Preserve machine-readable failure output before repairing a real baseline failure.
        (2026-09-01 13:31)
    No baseline failure occurred, so there was no failure output to preserve or
    repair.
- [x] **[SEQ 0.2]** Begin work: commit `EIMP-11.md`, `EIMP-11.plan.md`, and the index update; set `begun: [x]` and `status: Implementing` only when implementation actually starts.
      (2026-09-01 13:31)
- [x] **[PAR finding-audit]** Re-audit EIMP 11's P0/P1/P2 findings against current `jia`; record changed locations, already-fixed findings, and new regression-test names without weakening invariants.
      (2026-09-01 13:34)
  Recorded in
  [`EIMP-11.workfile.phase0-baseline-and-traceability.md`](EIMP-11.workfile.phase0-baseline-and-traceability.md#critical-finding-audit).
- [x] **[PAR prior-eimp-audit]** Map EIMP 11 sections to EIMP 8 accepted unresolved findings and EIMP 9 tasks; include owner, status, overlap, and migration constraint.
      (2026-09-01 13:34)
  Recorded in the workfile's
  [prior-EIMP ownership ledger](EIMP-11.workfile.phase0-baseline-and-traceability.md#prior-eimp-ownership-ledger).
- [x] **[PAR public-surface-audit]** Capture current public API, CLI help/exit codes, stage graph, config behavior, and filesystem capability as a before-state artifact.
      (2026-09-01 13:34)
  Recorded in the workfile's
  [public before-state](EIMP-11.workfile.phase0-baseline-and-traceability.md#public-before-state).
- [x] **[JOIN 0.3]** Reconcile the three audits; ensure every planned change has one owner and no accepted EIMP 8/EIMP 9 task disappears.
      (2026-09-01 13:34)
  The workfile's [reconciliation](EIMP-11.workfile.phase0-baseline-and-traceability.md#reconciliation)
  retains EIMP 8 and EIMP 9 requirements and assigns each Phase 1 boundary
  exactly once.
- [x] **[SEQ 0.4]** Commit: `EIMP-11 Phase 0: baseline and finding traceability`.
      (2026-09-01 13:34)

## Phase 1 — Critical integrity defects

### Phase 1A — Refuse invalid destinations (§S.1)

- [x] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `promote_refuses_tampered_source`, `agreement_tampered_is_never_folded_into_differ`, `promote_refuses_tampered_destination`, `flag_refuses_tampered_flagged_destination`, `promote_flag_to_note_refuses_tampered_destination`.
      (2026-09-01 14:22)
  The subset includes malformed and signature-invalid variants for promotion,
  nested flagged destinations, and notes destinations. All eight old/new
  targets pass in nextest run `01700ad2-5f73-4f89-bff0-bffeea9caf53`.
- [x] **[SEQ 1A.1]** Write failing destination-preservation tests first.
      (2026-09-01 14:22)
  - [x] Malformed destination at each ordinary stage.
        (2026-09-01 14:22)
  - [x] Signature-invalid destination at each ordinary stage.
        (2026-09-01 14:22)
  - [x] Invalid existing nested flagged artifact during re-flag.
        (2026-09-01 14:22)
  - [x] Invalid existing note destination during flag-to-note promotion.
        (2026-09-01 14:22)
  - [x] Assert error class/path and byte-identical destination preservation.
        (2026-09-01 14:22)
- [x] **[SEQ 1A.2]** Introduce one internal read-state type distinguishing absent, verified, malformed, and signature-invalid observations; keep path/context with invalid states.
      (2026-09-01 14:22)
- [x] **[PAR promote-path]** Replace promotion/co-sign destination `.ok()` collapse; test absent, matching, co-signable, differing, malformed, and tampered branches.
      (2026-09-01 14:22)
- [x] **[PAR flag-note-path]** Replace flagged/note destination `.ok()` collapse; test advisory accumulation and invalid-destination refusal.
      (2026-09-01 14:22)
- [x] **[PAR fail-open-audit]** Inventory every `verify_bytes(...).ok()`, `EinmoFile::from_file(...).ok()`, and default-on-error use; classify as fail-safe optional cache, explicit diagnostic probe, or prohibited state collapse.
      (2026-09-01 14:22)
  Recorded in
  [`EIMP-11.workfile.phase1a-fail-open-audit.md`](EIMP-11.workfile.phase1a-fail-open-audit.md).
- [x] **[JOIN 1A.3]** Route prohibited paths through the shared read-state/error mapping; ensure CLI, review, and server preserve the typed failure.
      (2026-09-01 14:22)
  CLI, review, and server delegate mutation to `EinmoSuite`/`EinmoCase`, so
  the shared typed error crosses those surfaces without a second collapse.
- [x] **[SEQ 1A.4]** Run focused tests, full `just`, scoped mutants for invalid/absent branch swaps, then commit: `EIMP-11 Phase 1A: refuse invalid destinations`.
      (2026-09-01 14:54)
  Focused tests, strict clippy, formatting, and doctests passed. The initial
  full gates exposed EIMP 9 T5 twice at its old 120s ceiling; after applying
  EIMP 9's already-specified 240s repair, all 430 tests passed in nextest run
  `20a4c609-9be3-4e68-b4e0-716d2bd7091a`. Scoped mutation evidence is in the
  Phase 1A workfile.

### Phase 1B — Evaluate every verified stamp (§S.2)

- [x] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `verified_level_rejects_empty_passphrase_key`, `verified_attestation_human_then_computer_fails`, `verified_attestation_computer_then_human_fails`, `verified_attestation_expected_reviewer_among_cosigners_passes`, `verified_attestation_missing_expected_reviewer_fails`.
      (2026-09-01 16:50)
  Expanded to ten tests covering all required permutations, duplicates, the
  empty set, and stable diagnostics; focused run
  `7a47fb65-576a-40d3-a030-86503c1dbe36` passed.
- [x] **[SEQ 1B.1]** Write order/permutation tests first.
      (2026-09-01 16:50)
  - [x] Human only; expected human among multiple humans; expected human absent.
        (2026-09-01 16:50)
  - [x] Human→computer and computer→human.
        (2026-09-01 16:50)
  - [x] Duplicate identical verified stamps.
        (2026-09-01 16:50)
  - [x] Zero verified stamps in a verified artifact.
        (2026-09-01 16:50)
  - [x] Unexpected human co-signer is reported but does not independently fail.
        (2026-09-01 16:50)
- [x] **[SEQ 1B.2]** Introduce an internal attestation-policy result containing all verified signer observations, computer-key offenders, expected-reviewer match, and final verdict.
      (2026-09-01 16:50)
- [x] **[PAR gate-policy]** Replace first-match gate logic with order-independent all-stamps evaluation.
      (2026-09-01 16:50)
- [x] **[PAR reporting]** Add stable prose and JSON diagnostics for missing expected reviewer and every computer-key offender; redact secret inputs.
      (2026-09-01 16:50)
  `Problem::kind` supplies stable identifiers, and CLI JSON is constructed
  with `serde_json` rather than interpolated strings.
- [x] **[PAR review-surface]** Make review/server summaries consume the same policy result instead of re-deriving signer meaning.
      (2026-09-01 16:50)
  The audit found no independent stored-attestation verdict in review/server;
  their `non_human` field describes only the just-executed promotion. Gate
  consumers already share `check_suite_integrity`.
- [x] **[JOIN 1B.3]** Confirm all surfaces agree on every permutation and duplicated stamp case.
      (2026-09-01 16:50)
  Evidence and the surface audit are recorded in
  [`EIMP-11.workfile.phase1b-attestation-policy.md`](EIMP-11.workfile.phase1b-attestation-policy.md).
- [x] **[SEQ 1B.4]** Mutation-test `any`/`all`, first/last, empty-set, and computer-key branches; run full `just`; commit: `EIMP-11 Phase 1B: verify the complete attestation set`.
      (2026-09-01 16:50)
  All five viable scoped policy mutations were caught. Full nextest run
  `19aa472b-dd5b-4323-9558-321cb23d0c1f` passed all 440 tests; formatting,
  strict workspace clippy, and workspace doctests passed.

### Phase 1C — Enforce one transition graph (§S.3)

- [x] Establish relevant tests for the autonomous forward-graph sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `generated_promotes_only_into_output`, `legal_transition_matrix_is_exact`, `output_to_verified_is_refused_by_library_cli_and_review`, `retract_output_cascades_through_checked_and_verified`.
      (2026-09-04 10:20)
- [x] **[SEQ 1C.1]** Write forward-only transition tests first: the three adjacent forward edges are legal and every forward skip is illegal; cover the accepted `verified → checked` removal separately in 1C.4 after the resolved-decision marker.
      (2026-09-04 10:20)
- [x] **[PAR core-graph]** Remove `output → verified` from the authoritative library graph without changing the backward edge.
      (2026-09-04 10:20)
- [x] **[PAR surface-graph]** Add tests proving CLI parser/help, review planning, and server requests reject `output → verified`.
      (2026-09-04 10:20)
- [x] **[PAR fixture-audit]** Locate tests/docs/fixtures relying on the shortcut; classify each required migration without editing signed artifacts yet.
      (2026-09-04 10:20)
  Recorded in [`EIMP-11.workfile.phase1c-transition-graph.md`](EIMP-11.workfile.phase1c-transition-graph.md#forward-correction-audit).
- [x] **[JOIN 1C.2]** Make all forward surfaces consume or test against the authoritative representation.
      (2026-09-04 10:20)
- [x] **[SEQ 1C.3]** Run full `just` and commit the forward-graph correction before applying the recorded backward-edge decision.
      (2026-09-04 10:23)
  Correction (2026-09-16): the earlier full-gate claim was not supported by
  a captured completion result. The maintainer's later run exposed the
  server decision-replacement fixture missed by this audit; see Phase 1C's
  workfile. Do not use this entry as green verification evidence.

## Resolved Gate A — Backward transition semantics

- [x] **HUMAN DECISION RECORDED:**
  [`EIMP-11.workfile.transitions-and-review.md`](EIMP-11.workfile.transitions-and-review.md)
  Decision A removes `verified → checked` because it is not a demotion, can
  invert stamp lifecycle order, is absent from review planning, and duplicates
  `retract verified`. The maintainer accepted it with the requirement that
  complete-stamp/multi-signature work and tests land first.
      (2026-08-27 14:17)

## Tranche B — Atomicity evidence (after Gate A)

### Phase 1C completion — Apply the backward-edge decision

- [x] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `legal_transition_matrix_is_exact`, `verified_to_checked_is_refused_and_retract_withdraws_attestation`, `retract_output_cascades_through_checked_and_verified`.
      (2026-09-05 10:35)
- [x] **[SEQ 1C.4]** After Phase 1B is complete, expand the forward-only matrix into exhaustive `Stage × Stage` expectations incorporating resolved Gate A, including multiple checked signers followed by a human verified signer.
      (2026-09-05 10:35)
  Phase 1B's `verified_attestation_accepts_expected_human_reviewer_among_multiple_cosigners` remains the complete-stamp/multi-signer evidence; the matrix now covers every stage pair.
- [x] **[PAR core-backward]** Implement Gate A in the authoritative graph and retraction/transition APIs.
      (2026-09-05 10:35)
- [x] **[PAR surface-backward]** Implement Gate A in CLI help/parser, review planning, and server DTO behavior.
      (2026-09-05 10:35)
  The CLI rejects the removed edge before configuration/key lookup. Review planning and the server already derive promotion eligibility exclusively from `forward_source_for`, so the authoritative table removal also removes their eligibility.
- [x] **[PAR fixture-migration]** Update affected EIMP 01 tests; regenerate/promote signed fixtures only through CLI in scratch after review.
      (2026-09-05 10:35)
  No signed fixture or EIMP 01 test used either removed edge. The one affected in-memory unit setup was migrated during the forward correction; no artifact was regenerated.
- [x] **[JOIN 1C.5]** Run the exhaustive matrix at every surface and confirm no independent legal-pair list remains.
      (2026-09-05 10:35)
- [x] **[SEQ 1C.6]** Run full `just`; commit: `EIMP-11 Phase 1C: make the stage graph authoritative`.
      (2026-09-20 10:10)
  Reopened 2026-09-16: commit `b89f0a3` exists, but its claimed full-gate
  result was premature. Maintainer run `5ce9f573-1c0d-43ba-8c8f-1b9ff4ef1936`
  failed `put_decision_replaces_not_stacks` (302 passed, 142 not run).
  Correct the fixture and record a completed full run before closing.
  After the fixture correction, run `cf60c2de-a828-4c66-95f7-af6ee88f490a`
  completed all 445 tests with fail-fast disabled: 438 passed and seven
  socket-binding tests failed in the restricted execution environment.
  Formatting and strict workspace clippy passed. On 2026-09-20 the maintainer
  supplied the unrestricted rerun summary: 445 tests passed, zero skipped,
  25 slow, 384.776 seconds. Together with the recorded workspace doctest
  check, this closes verification of `b89f0a3` and fixture repair `6c6d2ec`.
  The unrestricted result is maintainer-supplied; its run ID was not supplied.

## Phase 2 — Specify and prototype atomic persistence

### Phase 2A — Freeze operation boundaries and conflicts (§S.4–S.6)

- [x] **Handed off, not implemented:** [EIMP 51 plan](EIMP-51.plan.md), Phase 0 and Phase 1.
      (2026-09-21 17:45)
  §§S.4–S.6: mutation-path inventory, operation/dependency/conflict tables, confirmed-review and generation policy, deterministic reference model; all named conflict/idempotence and existing promotion/review tests transfer. Filesystem floor/prototype evidence transfers to EIMP 61 Phase 1.
  The child owns implementation, its focused subset, full gates, and completion evidence.

## Gate B — Transaction policy routing through EIMP-A

- [x] **[HUMAN B.1] HUMAN DECISION RECORDED:** confirmed review execution is
  suite-wide all-or-nothing; partial execution is deferred and `execute_one`
  remains the explicit smaller boundary.
      (2026-08-27 14:17)
- [x] **[HUMAN B.2–B.3] ROUTING DECISION RECORDED:** EIMP-A presents crash
  durability and incomplete-generation retention in the context of the exact
  stage/signature claims, operational non-goals, and proposed EIMP-B/EIMP-C
  ownership. No direct isolated question is asked from these workfiles.
      (2026-08-27 15:02)
- [x] **Routing completed:** EIMP 41 preserves the accepted charter; EIMP 51
  Gate A records option 3 and all bounds. EIMP 61 Gate A owns the still-open
  filesystem architecture/crash-floor decision. Phase 2 tasks are handed off below.
      (2026-09-21 17:45)

## Tranche C — Persistence API and prototypes (after Gate B)

### Phase 2A completion — Encode transaction-policy decisions

- [x] **Handed off, not implemented:** [EIMP 51 plan](EIMP-51.plan.md), Phase 1.
      (2026-09-21 17:45)
  §§S.4–S.6: typed conflicts, co-sign merge, generation/retention and review state models, capability meaning, reference-model and retry tests. Durability mechanics and measured success/sync boundaries belong to EIMP 61.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 2B — Replace the persistence API (§S.7)

- [x] **Handed off, not implemented:** [EIMP 51 plan](EIMP-51.plan.md), Phases 2–4.
      (2026-09-21 17:45)
  §S.7: storage API, in-memory reference, snapshots, domain migration, legacy bridge removal, and shared backend/capability/snapshot contract tests.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 2C — Document the current filesystem limitation (§S.8)

- [x] **Handed off, not implemented:** [EIMP 61 plan](EIMP-61.plan.md), Phase 0.
      (2026-09-21 17:45)
  §S.8: honest filesystem capabilities, pre-mutation refusal, safe single-file limitations, API/developer notices, and capability/refusal tests.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 2D — Prototype the filesystem transaction protocol (§S.8)

- [x] **Handed off, not implemented:** [EIMP 61 plan](EIMP-61.plan.md), Phase 1.
      (2026-09-21 17:45)
  §S.8: uniform filesystem prototypes, platform/crash-floor evidence, latency/space/recovery measurements, and deterministic old-or-new/concurrency tests.
  The child owns implementation, its focused subset, full gates, and completion evidence.

## Gate C — Filesystem transaction architecture

- [x] **Handed off, not implemented:** [EIMP 61 plan](EIMP-61.plan.md), Gate A.
      (2026-09-21 17:45)
  architecture selection, stage-path authority, exact on-disk grammar, platform/crash floor, rejected alternatives, and no production protocol before approval.
  The child owns implementation, its focused subset, full gates, and completion evidence.

## Tranche D — Backend and general hardening (after Gate C)

- [x] **Handed off, not implemented:** [EIMP 61 plan](EIMP-61.plan.md), Gate A and Phase 1.
      (2026-09-21 17:45)
  post-prototype decision recording, specification freeze, full verification, and evidence commit. Other child plans follow their own dependencies, not this former umbrella tranche.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 2E — Implement filesystem transactions (§S.8)

- [x] **Handed off, not implemented:** [EIMP 61 plan](EIMP-61.plan.md), Phases 2–4.
      (2026-09-21 17:45)
  §S.8: locking, staging/publication/recovery/GC, capability upgrades, operation migration, multi-process/fault/mutation tests, and migration/rollback.
  The child owns implementation, its focused subset, full gates, and completion evidence.

## Phase 3 — Fail-closed inputs and reliable gates

### Phase 3A — Strict configuration (§S.9)

- [x] **Handed off, not implemented:** [EIMP 71 plan](EIMP-71.plan.md), Phase 1.
      (2026-09-21 17:45)
  §S.9: strict fallible configuration, every loader, migration diagnostics, exact invalid/absent/precedence tests.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 3B — CLI argument and exit-code integrity (§S.10)

- [x] **Handed off, not implemented:** [EIMP 71 plan](EIMP-71.plan.md), Phase 2.
      (2026-09-21 17:45)
  §S.10: positional-option grammar, JSON/prose exit parity, README examples, process-level parser/exit regressions.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 3C — Parallel duration semantics (§S.11)

- [x] **Handed off, not implemented:** [EIMP 71 plan](EIMP-71.plan.md), Phase 3.
      (2026-09-21 17:45)
  §S.11: injected deadlines/barriers, serial/parallel scheduling, explicit not-started results, and deadline/result parity tests.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 3D — Automated repository gates (§S.12)

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `javascript_tiers_generate_and_verify`, `python_suite_generates_and_verifies`, `eimp01_generate_promote_comprehensive`, `eimp01_output_gate_goes_red_on_divergence_and_green_after_promotion`.
- [ ] Reconcile with EIMP 9 task by task; migrate or complete its live requirements and record ownership in both plans before marking anything superseded.
- [ ] Verify EIMP 9 supplies workspace JUnit completeness, fail-fast reporting, `jia` mutation scoping, doctests, and required developer-tool checks; route gaps to its plan.
- [ ] Verify EIMP 9's CI covers fmt, workspace clippy/nextest, doctests, MSRV/platform and dependency policy; do not implement a competing workflow here.
- [ ] Supply child behavior-test targets to EIMP 9's scoped mutation jobs for case, attestation, transactions, parser, config, and CLI predicates.
- [ ] Verify EIMP 9's CI rejects missing expected workspace tests/suites; never accept truncated JUnit as green evidence.
- [ ] Run the full local equivalent of CI and archive machine-readable results.
- [ ] Commit: `EIMP-11 Phase 3D: verify EIMP-9 engineering-gate integration`.

## Phase 4 — Security and type hardening

### Phase 4A — Strict envelope/stamp grammar (§S.13)

- [x] **Handed off, not implemented:** [EIMP 81 plan](EIMP-81.plan.md), Phases 0–2.
      (2026-09-21 17:45)
  §S.13: legacy corpus, strict versioned grammar, raw/canonical signed-byte decision, invalid/property/fuzz/mutation tests; protocol Gate A precedes production changes.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 4B — Lock poison and service behavior (§S.14)

- [x] **Handed off, not implemented:** [EIMP 71 plan](EIMP-71.plan.md), Phase 4.
      (2026-09-21 17:45)
  §S.14: lock inventory, poison/rebuild/fail-session policies, typed HTTP/CLI errors, journal visibility, infallible destructors, and poison tests.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 4C — Attestation messaging and typed passphrase errors (§S.15)

- [x] **Handed off, not implemented:** [EIMP 81 plan](EIMP-81.plan.md), Phase 3.
      (2026-09-21 17:45)
  §S.15: score/error/report consumer inventory, honest messaging/types and authorization tests; preserve resolved Gate D and current compression behavior until explicitly changed.
  The child owns implementation, its focused subset, full gates, and completion evidence.

## Resolved Gate D — Compression-score UX

- [x] **HUMAN DECISION RECORDED:**
  [`EIMP-11.workfile.attestation-score.md`](EIMP-11.workfile.attestation-score.md).
  Retain the compression score, `Promoted::passphrase_score`, `einmo-tools`, and
  `zstd`; describe the metric only as a compression heuristic. A second
  password-quality measure is optional EIMP-E work and is not urgent.
      (2026-08-27 14:38)

## Tranche E — Type hardening and dependency evidence (Gate D resolved)

- [x] **Handed off, not implemented:** [EIMP 81 plan](EIMP-81.plan.md), Phase 3.
      (2026-09-21 17:45)
  remaining Phase 4C publication, key/score distinctions, tests and verification; Gate D remains accepted below/above, not a new decision.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 4D — Validated metadata (§S.16)

- [x] **Handed off, not implemented:** [EIMP 81 plan](EIMP-81.plan.md), Phases 2–3.
      (2026-09-21 17:45)
  §S.16: private validated metadata, derived section declarations, timestamp/provenance/reference types, consumer migration and invalid-construction tests.
  The child owns implementation, its focused subset, full gates, and completion evidence.

### Phase 4E — Dependency and published surface (§S.17)

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `core_feature_builds_without_review_server`, `cli_feature_builds`, `review_server_feature_builds`, `post_quantum_corpus_feature_builds`, `javascript_tiers_generate_and_verify`, `python_suite_generates_and_verifies`.
- [ ] Measure dependency tree, clean build time, binary size, and audit surface for core-only, CLI, review-server, and corpus-signing use cases.

## Gate E — Published crate boundary

- [ ] **HUMAN DECISION REQUIRED:** present Decision E and the completed
  measurement table in
  [`EIMP-11.workfile.crate-and-document-boundaries.md`](EIMP-11.workfile.crate-and-document-boundaries.md).
  First pass proposes ratifying EIMP 4's core/server split rather than reopening
  feature-versus-split; ask whether measurements justify amending EIMP 4 and
  where corpus signing belongs before changing manifests or public layout.
- [ ] Stop: do not enter Tranche F until Gate E is answered.

## Tranche F — Maintainability and documentation preparation (after Gate E)

- [ ] Coordinate the chosen result with EIMP 4; update that specification/plan rather than creating a competing crate split.
- [ ] Add feature/build matrix tests for the accepted boundary and ensure published metadata accurately declares optional capabilities.
- [ ] Add automated advisory, license, duplicate-version, and source policy checks.
- [ ] Run the full `just` gate when Phase 4E completes.
- [ ] Commit: `EIMP-11 Phase 4E: reduce and police dependency surface`.

## Phase 5 — Maintainability and documentation reset

### Phase 5A — Decompose by responsibility (§S.18)

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `parallel_and_serial_agree`, `crash_crumb_survives_stack_overflow`, `comprehensive_multi_reviewer_end_to_end`, `serve_uds_end_to_end`, `eimp01_generate_promote_comprehensive`.
- [ ] Freeze the public API with compile/doc tests before moving code.
- [ ] Extract runner evaluation/parallel/crash/integrity responsibilities in small commits; keep behavior tests green after each extraction.
- [ ] Extract review decision/plan/execution/cache responsibilities in small commits.
- [ ] Extract HTTP DTO/handler/auth/serve responsibilities in small commits.
- [ ] Consider wire submodules only if Phase 4A's validated-domain boundary benefits; do not split merely to reduce line counts.
- [ ] Remove obsolete duplicated helpers surfaced by extraction; do not introduce `utils`.
- [ ] Run the full `just` gate after each completed extraction sub-section.
- [ ] Commit at each stable module boundary with EIMP 11 attribution.

### Phase 5B — Replace current documentation (§S.19)

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `documentation_stage_list_matches_stage_all`, `documentation_transition_list_matches_authoritative_graph`, `readme_cli_examples_parse`, `developer_gate_commands_exist`, `documentation_links_resolve`.
- [ ] Inventory `README.md`, `AGENTS.md`, `rust_instructions.md`, `zweimomo/README.md`, every EIMP/index entry, and public crate/module docs as current reference, active proposal, or historical record.
- [ ] Create `DEVELOPING.md` containing only current setup, architecture reading map, focused/full test workflow, persistence guarantees/limitations, and release gates plus concise “why” rationale.
- [ ] Create `docs/architecture.md` containing only the current stage/gate/signature/transaction/conflict/trust model and backend capability table plus concise “why” rationale.
- [ ] Reduce `README.md` to the current user model and workflows; remove conflicting developer/process/history material after it has a current home.
- [ ] Correct `src/lib.rs`, `src/stage.rs`, CLI help, and `zweimomo/README.md` to the four-stage/nested-flag model, authoritative transitions, nextest workflow, working-directory assumptions, and Python development-library requirement.
- [ ] Add generated/consistency documentation tests so stage lists, transitions, and command names cannot drift independently again.
- [ ] Apply the Markdown Last Updated protocol to every changed Markdown file.
- [ ] Run the full `just` gate when Phase 5B completes.
- [ ] Commit: `EIMP-11 Phase 5B: current-state documentation replacement`.

### Phase 5C — Deprecate or narrow old documents (§S.19)

- [ ] Establish relevant tests for this sub-section. Use [these instructions](../../README.md#running-specific-tests) to run: `documentation_links_resolve`, `eimp_index_matches_frontmatter`, `no_active_document_points_to_superseded_behavior`.
- [ ] Build a requirement-migration ledger for EIMP 8, EIMP 9, EIMP 01, and any other document that claims current behavior superseded by EIMP 11.
- [ ] Prepare a proposed disposition for each old document: remain active with narrowed scope; mark superseded with a forward link; retain as historical with a non-current banner; or remove only if it has no unique rationale or stable citations.

## Gate F — Old-document disposition

- [ ] **HUMAN DECISION REQUIRED:** present Decision F and the completed ledger
  in the crate/document boundary workfile. First pass proposes completing EIMP
  01 normally, retaining EIMP 9 until its tooling contract lands, and narrowing
  EIMP 8 P-item by P-item before possible supersession. Ask for approval before
  changing any old status, banner, or file.
- [ ] Stop: do not enter Tranche G until Gate F is answered.

## Tranche G — Deprecation and closure (after Gate F)

- [ ] Do not mark EIMP 8 superseded until all accepted unresolved P-items, including findings outside EIMP 11's original review scope, have explicit destinations or rejection rationales.
- [ ] Do not mark EIMP 9 superseded until the automated test-tooling contract is fully enforced and its remaining tasks have explicit destinations.
- [ ] Update frontmatter, plan cancellation/supersession markers, and `docs/eimp/INDEX.md` consistently with timestamped checkbox rules.
- [ ] Verify that active/current docs contain no normative link to a deprecated behavior description except an explicitly labeled historical reference.
- [ ] Run the full `just` gate when Phase 5C completes.
- [ ] Commit: `EIMP-11 Phase 5C: deprecate superseded documentation safely`.

## Phase 6 — EIMP 11 comprehensive verification and close

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `eimp11_transactional_hardening_comprehensive`, `eimp01_generate_promote_comprehensive`, `eimp01_output_gate_goes_red_on_divergence_and_green_after_promotion`, `comprehensive_multi_reviewer_end_to_end`, `crash_crumb_survives_stack_overflow`.
- [ ] Write and verify `eimp11_transactional_hardening_comprehensive` first against a scratch copy of a real `zweimomo` suite:
  - [ ] take one coherent suite snapshot and plan a multi-case review promotion;
  - [ ] concurrently add a valid co-signer to one unchanged destination and modify another destination's body;
  - [ ] assert semantic co-sign merge is possible but the divergent body conflicts and therefore the whole confirmed plan leaves the suite unchanged;
  - [ ] retry from a refreshed snapshot and inject a crash at the prepared transaction boundary;
  - [ ] recover and assert readers see exactly the old or new revision, never a mixed retract/promotion/generation state;
  - [ ] place a tampered destination in the refreshed suite and assert the transaction refuses it without changing its bytes;
  - [ ] produce human→computer and computer→human verified stamp orders and assert both fail identically;
  - [ ] run output, checked, and verified gates after recovery and assert each reports only its adjacent link;
  - [ ] invoke `compare --require-match` with the option before and after file positionals and assert identical nonzero status on divergence;
  - [ ] load malformed configuration and assert every CLI/library/server entry point fails closed.
- [ ] Run all property/fuzz seed corpora and every filesystem fault-injection point.
- [ ] Run formatting, workspace clippy with warnings denied, workspace nextest, doctests, MSRV/platform CI, dependency policy, coverage, and scoped mutation testing; record machine-readable results.
- [ ] Confirm every EIMP 11 Open Question is resolved or moved into a named follow-up EIMP with no implementation ambiguity left here.
- [ ] Confirm every EIMP 8/EIMP 9 requirement has an explicit active owner before changing their status.
- [ ] Update `EIMP-11.md` frontmatter to `status: complete` only after all required work is done.
- [ ] Update `docs/eimp/INDEX.md` status/current-scope text and all affected Markdown Last Updated sections.
- [ ] Commit: `EIMP-11 complete: transactional hardening and documentation reset`.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-09-20
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Closed Phase 1C verification using the maintainer's unrestricted
445-test pass and established the Phase 2A test subset with actual test names.

**Date**: 2026-09-18
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Updated the current prerequisite to the unrestricted socket-test
rerun; the earlier dependency-cache blocker is resolved.

**Date**: 2026-09-16
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Corrected unsupported Phase 1C verification claims and reopened
the completion gate after reproducing the missed server fixture failure.

**Date**: 2026-09-15
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Linked the Phase 2A operation inventory and recorded the current
dependency-resolution blocker; no implementation completion was inferred.

**Date**: 2026-09-04
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded EIMP-11 Phase 1C's completed test-first forward graph,
surface enforcement, and shortcut audit; the required full-gate/commit remains
the next sequential step.

**Date**: 2026-09-05
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Applied resolved Gate A: the exhaustive graph now permits only
adjacent forward promotions, while `retract verified` remains attestation
withdrawal; recorded surface and fixture audit results and full-gate evidence.

**Date**: 2026-09-01
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Completed Phase 1B's order-independent all-stamp attestation
policy, missing-attestation/reviewer diagnostics, stable JSON kinds,
review/server surface audit, mutation testing, and full repository gate.

**Date**: 2026-09-01
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Completed Phase 1A's test-first invalid-destination behavior,
shared read-state routing, fail-open inventory, scoped mutation run, and full
repository gate; recorded the EIMP 9 T5 prerequisite repair it exposed.

**Date**: 2026-09-01
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Completed Phase 0's critical-finding, prior-EIMP, and public
surface audits and linked the reconciled traceability workfile.

**Date**: 2026-09-01
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Established and recorded the clean Phase 0 focused/full baseline,
tool environment, absent future test target, and commencement of EIMP 11 on
`jia`.

**Date**: 2026-08-27
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded EIMP-A as the selected first child, merged Reviews 3–5
into its contextual integrity/ownership work, blocked later child creation and
Phase 2 allocation on its accepted map, and renumbered candidate references.

**Date**: 2026-08-27
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Added HUMAN REVIEW 3A and an executable extraction protocol for
lettered candidate EIMPs A–G; incorporated Reviews 4–8 by narrowing persistence
to operational coherence, retaining the compression score, adding the `cargo
einmo` distribution requirement, and recording conditional document approval.

**Date**: 2026-08-27
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded Reviews 1 and 2 with timestamps and executable ordering,
removed their obsolete hard stops, and narrowed Review 3/Gate B to the still-open
durability and incomplete-generation-retention choices while keeping transaction
history recovery-only.

**Date**: 2026-08-27
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Expanded HUMAN REVIEW 4 onward to require review of each proposed
subsystem's complete steady-state lifecycle and vocabulary, not only its local
policy choice and impact descriptors.
