# EIMP-22.plan — helping the reviewer check their understanding, and recording the review

Read `docs/eimp/EIMP-22.md` before acting on any task below. Tasks run top to
bottom, directly on `jia`.

**This plan does not begin until `EIMP-22` is `Final`, and `EIMP-1` is
`complete`** — it builds on the review loop `EIMP-1` delivers. Phases 1–3
change no signed byte.

- [ ] STOP — `EIMP-22` is `Final` (`grep '^status:' docs/eimp/EIMP-22.md`)
      and `EIMP-1` is `complete`.
- [ ] STOP! ASK HUMAN: is `EIMP-22.md`'s reading of the goal the intended one
      (§Open Questions, first item)? If the maintainer meant explanation
      rather than testing the reviewer's model, the specification is revised
      before any task below. Above message comes from EIMP-22 working on the
      reviewer's experience; changes are on `jia`. PTAL
- [ ] STOP — preconditions: `cargo fmt --check`, `cargo clippy --workspace
      --all-targets -- -D warnings`, `cargo nextest run --workspace` all
      clean.
- [ ] Begin work: check `begun: [x]` in `EIMP-22.md` frontmatter, commit
      `EIMP-22.md` + `EIMP-22.plan.md` stating that work has commenced

## Phase 1 — The session event log and the coverage view

Implements `EIMP-22.md` §S.3. Impact: new library queries, server API, CLI
(§Impact Overview); no migration.

- [ ] (read `EIMP-22.md` §Motivation, §S.2, §S.3)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `review::tests::flag_now_concatenates_with_an_existing_flagged_note`, the `review::tests` covering `ReviewMode` and `items()` (name each when read), the `review_server::tests` covering `list_cases` and `case_detail` (name each when read). Add each new test here as it is written.
- [ ] Write the tests first: coverage for a hand-built session — changed and
      opened, changed and unopened, unchanged, flagged; the "never opened"
      breakdown separates changed from unchanged
- [ ] The session records what it serves (case, perspective) as events
- [ ] "Changed since the last verified baseline" as a library query
- [ ] `EinmoReview::coverage()`; the server route; `einmo review coverage`
      (`--json`); the TUI panel
- [ ] The attest confirmation names anything attested unopened, separating
      changed from unchanged
- [ ] Phase 1 green: full gate clean; commit

## Phase 2 — Prediction prompts

Implements `EIMP-22.md` §S.4. Off by default.

- [ ] (read `EIMP-22.md` §S.4)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 1 tests, plus each test named below as it is written.
- [ ] Write the tests first: the server does not serve OUTPUT for a case in
      prediction mode before an answer is committed; an answer cannot be
      revised after the reveal; the default sample is weighted toward changed
      cases and is never the whole batch
- [ ] Prediction sessions in `EinmoReview`; server routes; TUI flow
- [ ] Phase 2 green: full gate clean; commit

## Phase 3 — Rendered perspectives

Implements `EIMP-22.md` §S.5.

- [ ] (read `EIMP-22.md` §S.5 and README §Perspectives)
- [ ] STOP! ASK HUMAN: which renderers ship with einmo, and should the review
      page be revived here or first on its own (`EIMP-22.md` §Open
      Questions)? Above message comes from EIMP-22; changes are on `jia`. PTAL
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the `zweimomo` test `perspectives::the_example_builds_a_config`, the existing perspective tests in `einmo_suite::tests` (name each when read), plus each new test as it is written.
- [ ] Write the tests first: renderer determinism (same bytes, same digest);
      the text view is always offered; rendered HTML/SVG is served with
      script and network disabled
- [ ] `Renderer`, `MediaType`; registration on `TestConfig`
- [ ] The approved built-in renderers, each with its own difference view
- [ ] Display in the server and the page
- [ ] Phase 3 green: full gate clean; commit

## Use it before going further

- [ ] STOP! ASK HUMAN to run a real review with Phases 1–3 — coverage,
      prediction on, at least one renderer — and say what helped, what was
      noise, and what was missing. Record the answer here. `EIMP-22.md` §Test
      Plan: whether this makes review better cannot be tested, only tried.
      Revise the specification from the answer before Phase 4. Above message
      comes from EIMP-22; changes are on `jia`. PTAL

## Protocol decision gate

- [ ] STOP! ASK HUMAN. Present everything `EIMP-22.md` §S.8 lists — the
      record schema; what is and is not recorded; where it lives; its
      digest's place in the stamp; the claim wording — with the Library,
      Integration, Development, and Migration impacts from §Impact Overview,
      and together with the gate material of `EIMP-81` (§S.8), `EIMP-91`
      (§S.9), `EIMP-02` (§S.7), and `EIMP-12` (§S.8): one gate, one format
      change. Above message comes from EIMP-22; changes are on `jia`. PTAL
- [ ] Record the decision in `EIMP-22.md`, removing the resolved Open
      Questions; no format change begins before this box

## Phase 4 — The review record, its binding, and policy

Implements `EIMP-22.md` §S.6 and §S.7.

- [ ] (read `EIMP-22.md` §S.6, §S.7, and the recorded gate decision)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 1–3 tests, `einmo_suite::tests::eimp41_integrity_claims_comprehensive`, `einmo_suite::tests::verified_attestation_zero_verified_stamps_fails`, plus each test named below as it is written.
- [ ] Write the tests first: the record matches the session's events; its
      digest is in each stamp of the batch; altering the record fails
      verification; a promotion outside the loop yields a record that says
      so; each policy requirement is off by default and fails as its own
      problem
- [ ] `ReviewRecord`: schema, production at execution, storage
- [ ] The record digest in `stage:verified` stamps
- [ ] `einmo review record show` (`--json`)
- [ ] `TestConfig::with_predictions_required` and the other `[review]`
      requirements; the `Problem` variants
- [ ] README: what a record does and does not establish (`EIMP-22.md` §S.1),
      worded as "the tool showed" throughout, pinned by test
- [ ] Phase 4 green: full gate clean; commit

## Comprehensive test and completion

- [ ] Write and verify the EIMP-22 comprehensive test (`EIMP-22.md` §Test
      Plan): a session over a suite with changed and unchanged cases — open
      some, predict one and be surprised, flag it, view coverage, attest; the
      record shows all of it; the verified gate passes without policy and
      fails with "changed cases must be opened", naming the unopened one.
      Confirm it can fail by mutating one expectation, then revert
- [ ] All tests pass: `cargo nextest run --workspace`, `cargo clippy
      --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Report ALL accumulated doubts to the human in ONE statement — or record
      "no doubts"
- [ ] STOP! ASK HUMAN to review before marking complete
- [ ] Update `EIMP-22.md` frontmatter `status: complete`
- [ ] Update `docs/eimp/INDEX.md`

## Last Updated

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial plan, derived from the Draft specification. Not begun.
