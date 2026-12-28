# EIMP-12.plan — identified agents and the signed agent-to-reviewer exchange

Read `docs/eimp/EIMP-12.md` before acting on any task below. Tasks run top to
bottom, directly on `jia`.

**This plan does not begin until `EIMP-12` is `Final`.** Phase 1 changes no
signed byte; everything after the protocol gate does.

- [ ] STOP — `EIMP-12` is `Final` (`grep '^status:' docs/eimp/EIMP-12.md`).
- [ ] STOP — preconditions: `cargo fmt --check`, `cargo clippy --workspace
      --all-targets -- -D warnings`, `cargo nextest run --workspace` all
      clean.
- [ ] Begin work: check `begun: [x]` in `EIMP-12.md` frontmatter, commit
      `EIMP-12.md` + `EIMP-12.plan.md` stating that work has commenced

## Phase 1 — One signer classification (no format change)

Implements the `Anonymous` / `Unknown` half of `EIMP-12.md` §S.2. Impact:
Development, plus one new public type (§Impact Overview); no migration.

- [ ] (read `EIMP-12.md` §Motivation and §S.2)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `signature::tests::golden_vector_the_computer_key`, `einmo_suite::tests::eimp41_integrity_claims_comprehensive`, `einmo_suite::tests::verified_attestation_zero_verified_stamps_fails`, `einmo_suite::tests::verified_attestation_expected_reviewer_among_cosigners_passes`. Add each new test here as it is written.
- [ ] Write the tests first: a table test of the classification function for
      the computer key, a configured reviewer key, and an arbitrary key
- [ ] Introduce `SignerClass` and route every existing `is_computer_key`
      decision through one classification function; behavior unchanged
- [ ] `einmo show` prints each stamp's class (text and `--json`)
- [ ] Phase 1 green: full gate clean; legacy fixtures report `Anonymous`;
      commit

## Protocol decision gate

- [ ] STOP! ASK HUMAN. Present everything `EIMP-12.md` §S.8 lists — the
      delegation format and location; the claim schema and vocabularies;
      where the claim sits in the envelope; the claim digest in the verified
      stamp; the default for `Unknown` keys; and the README wording for what
      an agent identity does and does not establish. Present the Library,
      Integration, Development, and Migration impacts from `EIMP-12.md`
      §Impact Overview, together with the gate material of `EIMP-91` (§S.9),
      `EIMP-02` (§S.7), and `EIMP-81` (§S.8): one gate, one format change.
      Above message comes from EIMP-12 working to identify agents and record
      their exchange with reviewers; changes are on `jia`. PTAL
- [ ] Record the decision in `EIMP-12.md`, removing the resolved Open
      Questions; no format change begins before this box

## Phase 2 — Agent keys and delegations

Implements `EIMP-12.md` §S.3 and §S.4.

- [ ] (read `EIMP-12.md` §S.3, §S.4, and the recorded gate decision)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 1 tests, `signature::tests::full_promotion_chain_verifies`, plus each test named below as it is written.
- [ ] Write the tests first (`EIMP-12.md` §Test Plan): delegation valid;
      expired; not yet valid; transition outside `may`; signed by a
      non-principal; any field altered; `checked>verified` in `may` is
      malformed; a delegated key classifies as `Agent`
- [ ] `Delegation`, `AgentIdentity`; parsing and verification in the approved
      format
- [ ] `einmo agent delegate`, `einmo agent list`, `einmo agent revoke`
- [ ] The verified stage refuses `Agent` keys; with `require_identified`,
      `Unknown` keys too
- [ ] Phase 2 green: full gate clean; commit

## Phase 3 — The review claim and its binding

Implements `EIMP-12.md` §S.5, §S.6, §S.7.

- [ ] (read `EIMP-12.md` §S.5, §S.6, §S.7, and `EIMP-81.md` §S.4)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 2 tests, `review::tests::flag_now_concatenates_with_an_existing_flagged_note`, `einmo_suite::tests::eimp01_comprehensive_the_whole_chain`, plus each test named below as it is written.
- [ ] Write the tests first: a missing case entry, an unknown verdict, an
      empty statement, an empty "not checked", and an unresolvable reference
      are each rejected at promotion, naming the case; swapping the claim
      after attestation fails the verified gate; an attestation over an
      unclaimed artifact is distinguishable; a flag carries the claim digest
- [ ] `ReviewClaim`: schema, validation, storage in the signed body
- [ ] `einmo promote output to checked --claim <file>`
- [ ] The claim digest in `stage:verified` stamps and in flags from checked
- [ ] Gate rules and `Problem` variants (`EIMP-12.md` §S.7);
      `TestConfig::with_identified_agents_required`, `[agents]
      require_identified`
- [ ] Phase 3 green: full gate clean; commit

## Phase 4 — The review tools and documentation

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `documentation_tests::documentation_links_resolve`, `cli::tests::readme_cli_examples_parse`, the `review_server::tests` covering the case payload (name each when read), and the `zweimomo` `readme_examples` tests.
- [ ] Review server and TUI: the agent's claim, identity, and principal
      beside each case; the reviewer's response recorded against it
- [ ] README: delegating, claiming, what an agent identity does and does not
      establish (`EIMP-12.md` §S.1), the timestamp limit (§S.4) — claim
      wording pinned by test
- [ ] `AGENTS.md` §Clarifications: an agent promoting to checked must attach
      a claim, and must say what it did not check
- [ ] `zweimomo`: one suite promoted by a delegated agent with a claim, as
      the worked example
- [ ] Phase 4 green: full gate clean; commit

## Comprehensive test and completion

- [ ] Write and verify the EIMP-12 comprehensive test (`EIMP-12.md` §Test
      Plan): a principal delegates; the agent promotes with a claim; the
      review record shows it; the reviewer flags one case with a reason and
      attests the rest; a second agent run reads the flag; revoking the
      delegation leaves earlier stamps valid and refuses new ones. Confirm it
      can fail by mutating one expectation, then revert
- [ ] All tests pass: `cargo nextest run --workspace`, `cargo clippy
      --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Report ALL accumulated doubts to the human in ONE statement — or record
      "no doubts"
- [ ] STOP! ASK HUMAN to review before marking complete
- [ ] Update `EIMP-12.md` frontmatter `status: complete`
- [ ] Update `docs/eimp/INDEX.md`

## Last Updated

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial plan, derived from the Draft specification. Not begun.
