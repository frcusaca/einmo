# EIMP-91.plan — cryptographic agility and post-quantum stamp signatures

Read `docs/eimp/EIMP-91.md` before acting on any task below. Tasks run top to
bottom, directly on `jia`.

**This plan does not begin until `EIMP-91` is `Final`.** It is a Draft for
the maintainer's decision. Phases 0 and 1 change no signed byte and no
protocol; everything from the protocol gate onward changes both and is
irreversible for anyone who has signed artifacts under it.

- [ ] STOP — `EIMP-91` is `Final` (`grep '^status:' docs/eimp/EIMP-91.md`).
- [ ] STOP — preconditions: `cargo fmt --check`, `cargo clippy --workspace
      --all-targets -- -D warnings`, `cargo nextest run --workspace` all
      clean.
- [ ] Begin work: check `begun: [x]` in `EIMP-91.md` frontmatter, commit
      `EIMP-91.md` + `EIMP-91.plan.md` stating that work has commenced

## Phase 0 — Inventory and golden vectors (no behavior change)

Implements the evidence `EIMP-91.md` §S.9 item 7 requires, and the safety
net for Phase 1. Impact: Development only (§Impact Overview); no migration.

- [ ] (read `EIMP-91.md` §Motivation and §Test Plan)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `signature::tests::pubkey_hex_matches_the_signing_key_for_the_same_passphrase`, `signature::tests::full_promotion_chain_verifies`, `verify::tests::metadata_whitespace_tamper_detected`, `corpus_signer::tests::same_passphrase_derives_the_same_slh_dsa_keypair_every_time`. Add each golden-vector test here as it is written.
- [ ] Write the legacy golden vectors FIRST: for `ed25519-argon2id-v1`, a
      fixed passphrase → the exact public key hex; a fixed message → the
      exact signature bytes; a complete committed `#einmo 1` envelope that
      must verify. These are tests that pass today and must keep passing
      byte-for-byte through every later phase
- [ ] Record, in a workfile `EIMP-91.workfile.crypto-inventory.md`, every
      algorithm, parameter, salt, and domain-separation label in the tree,
      each with its source location — the table in `EIMP-91.md` §Motivation,
      verified line by line rather than copied
- [ ] Phase 0 green: full gate clean; commit

## Phase 1 — The registry and the internal trait (no wire change)

Implements `EIMP-91.md` §S.2 (vocabulary) and §S.3 (types) for the legacy
suite only. Impact: new public types (§Impact Overview, Library); no
integration change; no migration.

- [ ] (read `EIMP-91.md` §S.2 and §S.3)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 0 golden-vector tests, `einmo_suite::tests::eimp41_integrity_claims_comprehensive`, `einmo_suite::tests::eimp01_comprehensive_the_whole_chain`. Add each new registry test here as it is written.
- [ ] Write the tests first: `SignatureSuite::from_identifier` round-trips
      every registered suite and errors on an unknown one; exactly one suite
      is `Current`; a `#einmo 1` stamp reports the legacy suite
- [ ] Introduce `SignatureSuite` and `SuiteStatus` (`EIMP-91.md` §S.3)
- [ ] Move Ed25519 signing, verification, and key derivation behind one
      internal trait; no call site outside the implementation names an
      algorithm. The Phase 0 golden vectors must pass unchanged
- [ ] `Stamp::suite()`; `einmo show` prints it (text and `--json`)
- [ ] Phase 1 green: full gate clean; legacy `zweimomo` fixtures verify
      unchanged; commit

## Protocol decision gate

- [ ] STOP! ASK HUMAN. Present everything `EIMP-91.md` §S.9 lists — suite
      identifier syntax and signed message layout; ML-DSA-65 vs ML-DSA-87;
      the composition, with the IETF composite specification's status
      confirmed against the primary document; the candidate ML-DSA crate
      with its audit and maintenance record; the key-derivation choice; the
      deprecation and disallowance dates; golden vectors for both suites;
      and the independent cryptographic review. Present alongside it the
      Library, Integration, Development, and Migration impacts from
      `EIMP-91.md` §Impact Overview, and `EIMP-81`'s own gate material
      (`EIMP-81.md` §S.8), since the two change the format together.
      Above message comes from EIMP-91 working to add post-quantum
      signatures and algorithm agility; changes are on `jia`. PTAL
- [ ] Record the decision in `EIMP-91.md`, removing the resolved Open
      Questions; no production format change begins before this box

## Phase 2 — The suite field and the hybrid suite

Implements `EIMP-91.md` §S.3 (wire) and §S.4. Impact: file format, artifact
size, one new dependency (§Impact Overview, Integration).

- [ ] (read `EIMP-91.md` §S.3, §S.4, and the recorded gate decision)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 0 and Phase 1 tests; and, where the prototype branch is the starting point, its `composite::tests::sizes_are_the_rfcs`, `composite::tests::the_published_private_key_gives_the_published_public_key`, `composite::tests::the_published_signatures_verify_and_only_as_published`, `composite::tests::signing_with_the_published_key_verifies_under_the_published_public_key`, `composite::tests::a_signature_with_either_half_damaged_does_not_verify`, `composite::tests::halves_from_two_signers_do_not_combine`, `composite::tests::the_context_separates_signatures`, `composite::tests::malformed_input_is_not_a_signature`, `composite::tests::derivation_is_deterministic_and_separate_from_version_one`, `composite::tests::golden_public_key_of_the_empty_passphrase`, `signature_suite::tests::every_identifier_round_trips_and_is_distinct`, `signature_suite::tests::an_unknown_suite_is_an_error_that_does_not_say_damaged`, `signature_suite::tests::exactly_one_suite_is_current`, `signature_suite::tests::the_legacy_suite_keeps_its_name_and_is_not_post_quantum`. Add each test named below as it is written.
- [ ] Write the tests first (`EIMP-91.md` §Test Plan): golden vectors for the
      hybrid suite; `suite_field_is_covered_by_the_signature`;
      `stripping_the_suite_field_fails`;
      `a_stamp_presented_under_another_suite_fails`;
      `unknown_suite_is_an_error_not_a_skip`;
      `hybrid_fails_when_only_the_classical_half_verifies`;
      `hybrid_fails_when_only_the_post_quantum_half_verifies`
- [ ] Add the approved ML-DSA dependency, pinned, with the rationale in
      `Cargo.toml` and the README §Dependencies
- [ ] Implement the hybrid suite behind the internal trait, using the
      approved composition exactly as specified — no local variation
- [ ] The new envelope version carries `suite` in every stamp, inside the
      signed message; coordinate the version with `EIMP-81`'s grammar
- [ ] New stamps are made under the `Current` suite
- [ ] Phase 2 green: full gate clean; legacy fixtures verify unchanged; commit

> **Where the prototype stands (branch `eimp-91-stamp-format-prototype`,
> not merged; no box above is checked by it, and the gate above is
> unanswered).** Built: the composite of RFC 10073 in `src/composite.rs` on
> the `fips204` crate, the suite registry in `src/signature_suite.rs`, the
> claim stamp in `src/signature.rs`. Differs from this plan: no new
> envelope version (the claim stamp is a new line inside `#einmo 1`); new
> stamps are still version-1 unless asked otherwise, so the post-quantum
> suite is not yet `Current` for promotion. Its nineteen choices and two
> independent reviews: `EIMP-91.workfile.gate-evidence.md`.

## Phase 3 — Policy, re-attestation, and the census

Implements `EIMP-91.md` §S.5–§S.8. Impact: new CLI verbs, configuration,
`Problem` variants (§Impact Overview); the Migration procedure.

- [ ] (read `EIMP-91.md` §S.5, §S.6, §S.7, §S.8, and §Migration)
- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: the Phase 2 tests, `einmo_suite::tests::verified_attestation_expected_reviewer_among_cosigners_passes`, `einmo_suite::tests::verified_attestation_zero_verified_stamps_fails`; and, where the prototype branch is the starting point, `census::tests::a_composite_key_is_not_named_by_its_leading_bytes`, `config::tests::the_reviewer_may_be_named_by_a_list_of_their_keys`, `config::tests::a_nearer_file_narrows_the_reviewers_names_and_cannot_add_one`, and in `tests/cli.rs` `restamp_adds_a_post_quantum_stamp_and_changes_nothing_else`, `restamp_leaves_alone_what_another_key_signed`, `a_restamped_stamp_cannot_be_relabelled_as_verified`, `a_restamped_artifact_promotes_and_the_reviewer_can_restamp_verified`, `restamping_with_the_empty_passphrase_is_still_the_computer_key`, `restamp_refuses_the_generation_stage`, `naming_the_reviewers_post_quantum_key_makes_the_gate_require_it`, `one_einmo_toml_names_the_reviewer_through_a_migration`, `minimum_suite_refuses_a_reviewer_attestation_under_an_older_suite`, `an_unknown_minimum_suite_is_a_configuration_error`, `minimum_suite_is_met_stage_by_stage_by_each_signer_restamping`, `promote_with_post_quantum_makes_both_stamps`, `also_stamp_suite_makes_every_promotion_add_the_post_quantum_stamp`, `a_post_quantum_minimum_makes_promotions_add_the_stamp`. Add each test named below as it is written.
- [ ] Write the tests first: `policy_is_separate_from_validity` (the same
      valid legacy stamp under `Accepted`, `Deprecated`, and `Disallowed`);
      `restamp_appends_exactly_one_stamp_per_role`; `restamp_is_idempotent`;
      `restamp_refuses_a_caller_with_no_existing_stamp_of_that_role`;
      `restamp_leaves_body_and_prior_stamps_byte_identical`;
      `audit_crypto_counts_a_mixed_corpus`; `audit_crypto_json_schema`
- [ ] Acceptance policy: `TestConfig::with_minimum_suite`, `[crypto]
      minimum_suite` in `einmo.toml`, new `Problem` variants with remedies
- [ ] Reviewer configuration keyed by suite (`EIMP-91.md` §S.8), in step with
      `EIMP-81` §S.5
- [ ] `einmo restamp` (`--json`; `--interactive` for `verified`)
- [ ] `einmo audit-crypto` (`--json`)
- [ ] The status schedule (`EIMP-91.md` §S.6) with the dates the gate
      approved, and a changelog entry
- [ ] Tests for the rules of `EIMP-91.md` §S.8: a key made to begin with
      the reviewer's key is not the reviewer; the reviewer named by a list
      passes before, during and after `minimum_suite` is set
- [ ] Phase 3 green: full gate clean; commit

> **Where the prototype stands.** Built: `[crypto] minimum_suite`, `einmo
> restamp`, `promote --post-quantum`, `[signing] also_stamp_suite`, the
> reviewer's name list, per-suite counts in `einmo census` (this plan's
> `einmo audit-crypto`). Not built: the status schedule with dates — the
> legacy suite is accepted indefinitely on the branch.

## Phase 4 — Documentation and claims

- [ ] Establish relevant tests for this phase. Use [these instructions](../../README.md#running-specific-tests) to run: `documentation_tests::documentation_links_resolve`, `cli::tests::readme_cli_examples_parse`, `einmo_suite::tests::eimp41_integrity_claims_comprehensive`, and the `zweimomo` `readme_examples` tests.
- [ ] README §"Current integrity claims and boundaries": add the suite
      dimension — what a legacy stamp, a hybrid stamp, and a re-attestation
      each establish, and the two limits in `EIMP-91.md` §S.5
- [ ] README: the migration procedure; `einmo restamp` and
      `einmo audit-crypto` in the CLI table (extend `readme_cli_examples_parse`)
- [ ] Update the `EIMP-41` claim matrix and ledger with the suite dimension
- [ ] `rust_instructions.md` §"Cryptographic and security-sensitive code":
      how to add a suite (trait, vectors, registry, status)
- [ ] Phase 4 green: full gate clean; commit

> **Where the prototype stands.** The README on the branch documents
> `restamp`, `--post-quantum`, `also_stamp_suite`, `minimum_suite`, the
> reviewer's name list and the migration order. Not done: the `EIMP-41`
> claim matrix, `rust_instructions.md` on adding a suite.

## Comprehensive test and completion

- [ ] Write and verify the EIMP-91 comprehensive test (`EIMP-91.md` §Test
      Plan): a legacy corpus with all three committed stages; census shows
      legacy only; restamp checked and verified; census shows both; raise
      `minimum_suite`; gates green; strip one re-attestation and the verified
      gate names that artifact and the suite. Confirm it can fail by mutating
      one expectation, then revert
- [ ] All tests pass: `cargo nextest run --workspace`, `cargo clippy
      --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Report ALL accumulated doubts to the human in ONE statement — or record
      "no doubts"
- [ ] STOP! ASK HUMAN to review before marking complete
- [ ] Update `EIMP-91.md` frontmatter `status: complete`
- [ ] Update `docs/eimp/INDEX.md`

## Last Updated

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Phases 2–4: test lists name the prototype branch's real tests;
added a test task for the rules of `EIMP-91.md` §S.8; added a note under
each phase saying what the prototype branch has built and where it differs
from this plan. No box checked; the plan has not begun.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial plan, derived from the Draft specification. Not begun.
