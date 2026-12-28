# EIMP-02.plan — evidence of human presence at the verified stage

Read `docs/eimp/EIMP-02.md` before acting on any task below. Tasks run top to
bottom, directly on `jia`.

**This plan does not begin until `EIMP-02` is `Final`.** Phase 1 changes
behavior but no signed byte; everything after the protocol gate changes the
signed format.

- [ ] STOP — `EIMP-02` is `Final` (`grep '^status:' docs/eimp/EIMP-02.md`).
- [ ] STOP — preconditions: `cargo fmt --check`, `cargo clippy --workspace
      --all-targets -- -D warnings`, `cargo nextest run --workspace` all
      clean.
- [ ] Begin work: check `begun: [x]` in `EIMP-02.md` frontmatter, commit
      `EIMP-02.md` + `EIMP-02.plan.md` stating that work has commenced

## Phase 1 — Interim: restrict the verified passphrase source (no format change)

> **Note (2026-12-28):** the opt-in form of this phase already exists on
> `jia`, built ahead of this plan — see `EIMP-02.md` §S.3. No box below is
> checked on that account: when this plan begins, verify each against the
> code rather than assuming. The default (the STOP below) is undecided.

Implements `EIMP-02.md` §S.3. Impact: configuration and CLI behavior
(§Impact Overview, Integration); no migration unless the default changes.

- [ ] (read `EIMP-02.md` §Motivation and §S.3)
- [ ] STOP! ASK HUMAN: should `source = "interactive"` be the default for the
      verified stage (`EIMP-02.md` §Open Questions)? It refuses scripted
      verified promotions. Above message comes from EIMP-02 working to add
      evidence of human presence; changes are on `jia`. PTAL
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `config::tests::interactive_flag_forces_prompt`, the other `config::tests` covering the passphrase cascade (name each when read), `cli::tests::readme_cli_examples_parse`. Add each new test here as it is written.
- [ ] Write the tests first: with `[signing.verified] source = "interactive"`,
      each of `--passphrase`, `--stdin-passphrase`, `EINMO_PASSPHRASE`, and
      `einmo.toml` is refused for the verified stage with a message naming
      the setting; the prompt is accepted; other stages are unaffected
- [ ] Implement the source restriction in the cascade (`src/config.rs`)
- [ ] README: document it as a guard rail, in the words of `EIMP-02.md` §S.3
      — not as evidence of presence
- [ ] Phase 1 green: full gate clean; commit

## Protocol decision gate

- [ ] STOP! ASK HUMAN. Present everything `EIMP-02.md` §S.7 lists — the
      carrier (OpenSSH security-key signatures or WebAuthn directly); the
      challenge layout and hash; the batch digest's inputs; the enrollment
      record's format and location; the verification crate with its audit
      and maintenance record; user verification required or not; the README
      claim wording; and the classical-device tension stated there. Present
      the Library, Integration, Development, and Migration impacts from
      `EIMP-02.md` §Impact Overview, together with the gate material of
      `EIMP-91` (§S.9) and `EIMP-81` (§S.8): one gate, one format change.
      Above message comes from EIMP-02 working to add evidence of human
      presence; changes are on `jia`. PTAL
- [ ] Record the decision in `EIMP-02.md`, removing the resolved Open
      Questions; no format change begins before this box

## Phase 2 — Presence assertions and enrollment

Implements `EIMP-02.md` §S.2, §S.4, §S.5. Impact: file format, new CLI verbs,
one dependency.

- [ ] (read `EIMP-02.md` §S.2, §S.4, §S.5, and the recorded gate decision)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `signature::tests::golden_vector_passphrase_to_seed_key_and_signature`, `signature::tests::full_promotion_chain_verifies`, `einmo_suite::tests::eimp41_integrity_claims_comprehensive`, plus each test named below as it is written.
- [ ] Write the tests first (`EIMP-02.md` §Test Plan): a software
      authenticator test helper; `presence_level_from_flags`;
      `assertion_for_one_batch_fails_against_another`;
      `body_change_after_attestation_fails`;
      `one_artifact_verifies_against_its_batch_assertion_alone`;
      `clearing_the_presence_flag_invalidates_the_signature`;
      `assertion_from_an_unenrolled_key_is_an_error`;
      `removing_an_enrollment_keeps_past_attestations_valid`
- [ ] `PresenceLevel`, `PresenceEvidence`, and in-process verification of the
      approved carrier
- [ ] The batch digest and challenge, exactly as approved
- [ ] Enrollment records; `einmo reviewer enroll` and `einmo reviewer list`
- [ ] `einmo promote checked to verified` requests and stores the assertion
- [ ] `einmo show` / `einmo verify` report the level (text and `--json`)
- [ ] Phase 2 green: full gate clean; legacy fixtures verify unchanged; commit

## Phase 3 — The gate rule

Implements `EIMP-02.md` §S.6.

- [ ] (read `EIMP-02.md` §S.6 and `EIMP-81.md` §S.5)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 2 tests, `einmo_suite::tests::verified_attestation_expected_reviewer_among_cosigners_passes`, `einmo_suite::tests::verified_attestation_zero_verified_stamps_fails`, plus each new test as it is written.
- [ ] Write the tests first: `require_presence` below, at, and above what the
      corpus has; the problem names the artifact and both levels; an
      unconfigured suite is unaffected; an agent stamp never contributes
- [ ] `TestConfig::with_required_presence`, `[review] require_presence`,
      `Problem::InsufficientPresence`
- [ ] Phase 3 green: full gate clean; commit

## Phase 4 — Documentation, claims, and a real device

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `documentation_tests::documentation_links_resolve`, `cli::tests::readme_cli_examples_parse`, `einmo_suite::tests::eimp41_integrity_claims_comprehensive`.
- [ ] README §"Current integrity claims and boundaries": what presence does
      and does not establish (`EIMP-02.md` §S.1), pinned by test
- [ ] README: enrollment, attesting with a touch, the migration procedure
- [ ] `AGENTS.md` §Clarifications: replace "it needs a human passphrase" with
      what is now enforced
- [ ] STOP! ASK HUMAN to run the manual check with a real security key —
      enroll, attest, verify, and confirm that no attestation is produced
      without a touch — and record the device and result here. An agent
      cannot do this step. Above message comes from EIMP-02; changes are on
      `jia`. PTAL
- [ ] Phase 4 green: full gate clean; commit

## Comprehensive test and completion

- [ ] Write and verify the EIMP-02 comprehensive test (`EIMP-02.md` §Test
      Plan): enroll; attest a batch with the software authenticator; gate
      green at `Hardware`; tamper one artifact, strip one assertion, and swap
      in an unenrolled key, each producing its own named problem. Confirm it
      can fail by mutating one expectation, then revert
- [ ] All tests pass: `cargo nextest run --workspace`, `cargo clippy
      --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Report ALL accumulated doubts to the human in ONE statement — or record
      "no doubts"
- [ ] STOP! ASK HUMAN to review before marking complete
- [ ] Update `EIMP-02.md` frontmatter `status: complete`
- [ ] Update `docs/eimp/INDEX.md`

## Last Updated

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Noted under Phase 1 that the opt-in setting already exists on
`jia`; no checkbox changed.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial plan, derived from the Draft specification. Not begun.
