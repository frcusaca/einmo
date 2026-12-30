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
      (Answered 2026-12-30: "It's close", and wider — understanding by
      every means; see `EIMP-22.md` §Open Questions, first item. The box
      stays open until the specification is revised to that answer.)
- [ ] STOP — preconditions: `cargo fmt --check`, `cargo clippy --workspace
      --all-targets -- -D warnings`, `cargo nextest run --workspace` all
      clean.
- [ ] Begin work: check `begun: [x]` in `EIMP-22.md` frontmatter, commit
      `EIMP-22.md` + `EIMP-22.plan.md` stating that work has commenced

## Phase 1 — The session event log and the coverage view

Implements `EIMP-22.md` §S.3. Impact: new library queries, server API, CLI
(§Impact Overview); no migration.

- [ ] (read `EIMP-22.md` §Motivation, §S.2, §S.3)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `review::tests::flag_now_concatenates_with_an_existing_flagged_note`, `review::tests::items_reflects_suite_scan`, `review::tests::filter_restricts_items_by_substring`, `review::tests::a_case_that_changed_after_it_was_opened_is_unopened_again`, `review::tests::only_promotions_are_reported_as_unopened`, `review_server::tests::create_session_then_list_cases`, `review_server::tests::put_decision_then_plan_reflects_it`, `review_server::tests::execute_applies_the_plan_that_was_shown_or_nothing`; and, where the prototype branch is the starting point, its `review::tests::coverage_tells_unopened_and_unchanged_from_unopened_and_changed` and `review_server::tests::plan_names_promotions_whose_case_was_never_opened`. Add each new test here as it is written.
- [ ] Write the tests first: coverage for a hand-built session — changed and
      opened, changed and unopened, unchanged, flagged; the "never opened"
      breakdown separates changed from unchanged
- [ ] Tests for the two rules the prototype's review added (`EIMP-22.md`
      §S.3): a case matching a baseline that no named key signed is not
      "unchanged"; a pending promotion whose source cannot be read is
      counted, not dropped; a case name cannot pass for a line of the view
- [ ] The session records what it serves (case, perspective) as events
- [ ] "Changed since the last verified baseline" as a library query
- [ ] `EinmoReview::coverage()`; the server route; `einmo review coverage`
      (`--json`); the TUI panel
- [ ] The attest confirmation names anything attested unopened, separating
      changed from unchanged
- [ ] Phase 1 green: full gate clean; commit

> **Where the prototype stands (branch `eimp-22-review-coverage-prototype`,
> not merged; no box above is checked by it).** Built: `EinmoReview::coverage`,
> the `coverage` field of the plan the server returns, the view on the
> review page and in the TUI client, and the tests for the review's rules.
> Not built: the event log, "changed since the last verified baseline" as
> its own query, `einmo review coverage`, the "flagged this session" line.
> Its choices and its independent review:
> `EIMP-22.workfile.prototype.md`.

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
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the `zweimomo` test `perspectives::the_example_builds_a_config`, `einmo_suite::tests::perspective_section_emitted`; and, where the prototype branch is the starting point, its `render::tests::tab_and_comma_separated_lines_are_tables`, `render::tests::what_is_not_plainly_a_table_has_no_rendering`, `render::tests::a_rendering_is_deterministic_and_its_digest_names_what_was_shown`, `render::tests::the_digest_tells_a_header_from_a_first_row`, `render::tests::a_cell_holding_markup_is_still_only_a_cell`, `review_server::tests::a_table_section_is_rendered_beside_its_text`. Add each new test as it is written.
- [ ] Write the tests first: renderer determinism (same bytes, same digest);
      the text view is always offered; rendered HTML/SVG is served with
      script and network disabled; a rendering that is text shows only
      pieces of the section's text (`EIMP-22.md` §S.5, the rule the
      prototype's review added)
- [ ] `Renderer`, `MediaType`; registration on `TestConfig`
- [ ] The approved built-in renderers, each with its own difference view
- [ ] Display in the server and the page
- [ ] Phase 3 green: full gate clean; commit

> **Where the prototype stands (same branch; no box above is checked by
> it).** Built: `einmo::render` with two renderers chosen by the text's
> shape (`tsv`, `csv`), `rendered` in the body the server returns, tables
> drawn on the review page below the text. Not built: `Renderer` and
> `MediaType` as registered types, pictures and sound, difference views, a
> sandbox (rows of cells need none). The STOP above is unanswered.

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

## Phase 5 — What-if runs

Implements `EIMP-22.md` §S.10. Changes no signed byte. Does not depend on
Phases 2 or 4.

- [ ] (read `EIMP-22.md` §S.9 and §S.10, and `AGENTS.md` §Clarifications on
      `generated/`)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: in `tests/cli.rs` `generate_promote_list_and_the_gates_from_an_empty_suite`, `a_path_that_is_not_a_suite_is_refused`, `a_run_cut_short_by_the_suite_time_limit_is_a_failure`; `cli::tests::readme_cli_examples_parse`. Add each new test here as it is written.
- [ ] Write the tests first (`EIMP-22.md` §Test Plan, "What-if"): the suite
      tree is byte-identical after a run; a what-if result cannot be
      promoted; the same input and command print the same digest
- [ ] `einmo what-if` for one case with a substituted input
- [ ] `einmo what-if` for a whole suite with another evaluator
- [ ] README: what a what-if is and is not
- [ ] Phase 5 green: full gate clean; commit

## Phase 6 — Summary statistics

Implements `EIMP-22.md` §S.11. Changes no signed byte.

- [ ] (read `EIMP-22.md` §S.11 and §S.5)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `render::tests::tab_and_comma_separated_lines_are_tables`, `render::tests::what_is_not_plainly_a_table_has_no_rendering`, in `tests/cli.rs` `seal_and_census_report_the_seal_and_who_signed`, plus the Phase 5 tests. Add each new test here as it is written.
- [ ] Write the tests first (§Test Plan, "Statistics")
- [ ] Suite statistics; table-column statistics; `einmo stats` (`--json`)
- [ ] Statistics of a what-if run
- [ ] Phase 6 green: full gate clean; commit

## Phase 7 — Statements over many cases

Implements `EIMP-22.md` §S.12, the part that signs nothing, and §S.13.

- [ ] (read `EIMP-22.md` §S.12 and §S.13)
- [ ] STOP! ASK HUMAN: which checks ship first (`EIMP-22.md` §Open
      Questions), and does a suite name its evaluator in `einmo.toml`?
      Above message comes from EIMP-22; changes are on `jia`. PTAL
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 5 and Phase 6 tests, `review::tests::coverage_tells_unopened_and_unchanged_from_unopened_and_changed`, `review_server::tests::plan_names_promotions_whose_case_was_never_opened`. Add each new test here as it is written.
- [ ] Write the tests first (§Test Plan, "Statements" and "The server")
- [ ] The statement file, the approved checks, `einmo state`
- [ ] Statements in the coverage view and beside cases in the page
- [ ] The what-if pane and its server route, bounded as §S.13 lists
- [ ] Worked example: a statement that needs real computation, as a case
      with its own evaluator (`zweimomo`)
- [ ] Phase 7 green: full gate clean; commit

Attesting a statement is a format change: it waits for the protocol
decision gate above and is not in this phase.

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

**Date**: 2026-12-30 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added Phases 5–7 (what-if runs, summary statistics, statements
over many cases) for the sections added to the specification after the
maintainer's wider reading of the goal. Not begun.

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Noted the maintainer's answer under the first STOP gate; the
box stays open until the specification is revised. The prototype branch
was merged into `jia` on the maintainer's word.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Phases 1 and 3: the "Establish relevant tests" boxes now name
real tests; added test tasks for the rules the prototype's independent
review produced; added a note under each saying what the prototype branch
has built and has not. No box checked; the plan has not begun.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial plan, derived from the Draft specification. Not begun.
