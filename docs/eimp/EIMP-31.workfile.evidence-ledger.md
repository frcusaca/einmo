# EIMP-31 Evidence Ledger

This workfile records the evidence required by EIMP 31 §S.2. Proposed wording
is not a current implementation claim until its row has source, fixture/test,
exact observed behavior, and a resolved disposition.

## Execution baseline

| Item | Observation | Disposition |
|---|---|---|
| Worktree | `/yolo/einmo_worktrees/EIMP-31-integrity-provenance`, branch `eimp-31-integrity` | conforms to the maintainer-directed worktree convention |
| Required task runner | `just 1.58.0` installed with `cargo install just` | available at `/home/agent/.cargo/bin/just` |
| Required test runner | `cargo-nextest 0.9.143` installed with `cargo install cargo-nextest --locked` | available as the Cargo `nextest` subcommand |
| Python linker | Python 3.14.4 is installed; `libpython3.14.so` is under `/usr/lib/python3.14/config-3.14-x86_64-linux-gnu`, outside the default linker search path | run build/test commands with `LIBRARY_PATH=/usr/lib/python3.14/config-3.14-x86_64-linux-gnu`, or fix the pod's Python development-library packaging/path |
| Phase 0 focused subset | `metadata_whitespace_tamper_detected`, `generated_promotes_only_into_output`, `eimp01_output_gate_goes_red_on_divergence_and_green_after_promotion`, and `promote_flags_non_human_for_the_computer_key_on_verified` exited 0 under nextest on 2026-08-28 | baseline accepted for the named subset |
| Full Phase 0 gate | `cargo fmt --all`, workspace clippy with `-D warnings`, and workspace nextest all exited 0 through `just` on 2026-08-28 | clean baseline; no Rust or fixture changes made |
| Workspace doctests | `cargo test --workspace --doc` exited 0; `einmo`, `einmo-tools`, and `zweimomo` each contained zero doctests | clean, with absence of doctest coverage recorded rather than inferred as behavioral evidence |

## Human decision record

@human: On 2026-08-28 the maintainer marked EIMP 31 §S.3 `lgtm`, §S.4 `ok`,
and §S.5 `ok`.

@agent: Treat those responses as acceptance of the intended claim vocabulary,
provenance boundary, and decomposition direction. They do not replace the
implementation audit. Gate A remains open until every claim row below has a
supported or narrowed disposition.

## Claim evidence

| Claim subject | Source location | Fixture/test | Exact observed behavior | Proposed wording | Non-claim | Owner | Discrepancy | Disposition |
|---|---|---|---|---|---|---|---|---|
| generated artifact | `src/einmo_suite.rs` `write_generated`; `src/verify.rs` `verify_bytes`; `src/signature.rs` `generate_for_stage` | `metadata_whitespace_tamper_detected`; `full_promotion_chain_verifies` | the generation operation builds metadata/body, creates compiled/configured/`stage:generated` stamps, writes, and re-verifies the artifact; raw metadata/body whitespace tampering fails | the generation operation ran an evaluator and wrote a chain-valid generated result | an artifact alone does not prove that operation ran; no baseline acceptance, review, human identity, independently verified source identity, or durability | EIMP 01 semantics; EIMP 31 wording | public deterministic compiled and empty-passphrase computer keys permit offline construction; producer fields are signed observations, not independently verified provenance | supported only as an operation result; narrow artifact-only wording |
| output artifact and gate | `src/case.rs` `promote`; `src/signature.rs` `append_stage`; gate trace pending Phase 1B | `generated_promotes_only_into_output`; `promote_refuses_tampered_source`; `output_level_accepts_a_baseline_with_no_generated_stamp`; EIMP 01 gate test | a fresh promotion verifies the source chain and appends `stage:output`; a compatible legacy output without `stage:generated` is accepted by the output gate | output promotion records acceptance of the promoted bytes; a successful output gate means the newly generated comparison matches output | no semantic/style correctness, human review, or necessary cryptographic proof of a generated predecessor in every accepted legacy baseline | EIMP 01 semantics; EIMP 31 wording | transition grammar and directory/stamp agreement are unenforced | narrowed; gate details remain Phase 1B |
| checked artifact and gate | `src/case.rs` `promote`; `src/signature.rs` `append_stage`; gate trace pending Phase 1B | `full_promotion_chain_verifies`; `multi_stage_stamp_parse_preserves_order`; checked gate tests pending Phase 1B | fresh promotion appends `stage:checked` over the source chain; parser/verification does not require a unique, ordered, adjacent stage sequence | checked promotion records a checked-stage signature over the carried chain; a successful checked gate means output compares equal to checked | no automatic semantic correctness, human identity, or enforced immediate-predecessor relation from the envelope alone | EIMP 01/EIMP 1 semantics; EIMP 31 wording | arbitrary/duplicate/missing stamp roles and non-adjacent transitions remain accepted | narrowed; gate details remain Phase 1B |
| verified artifact and gate | `src/case.rs` `promote`; `src/signature.rs` `append_stage`; reviewer/gate trace pending Phase 1B | `promote_flags_non_human_for_the_computer_key_on_verified`; `empty_passphrase_verified_stamp_is_detectably_computer`; `full_promotion_chain_verifies` | fresh promotion appends `stage:verified`; computer-key classification is available, but envelope verification alone neither establishes humanity nor requires an adjacent checked predecessor | verified promotion records a verified-stage signature; a successful verified gate additionally applies the audited reviewer policy to checked-versus-verified | no Git, CI, release, source-repository, semantic-correctness, or durability claim | EIMP 1/EIMP 11 policy; EIMP 31 wording | reviewer policy still pending Phase 1B; arbitrary keys and stage grammar remain possible | narrowed; human-attestation wording remains open |
| final suite signature | pending Phase 1B CorpusSigner trace | corpus-signing tests pending inventory | pending audit | named signer signed the documented ordered case set and affirmative outcomes | no facts outside coverage, repository identity, CI/release policy, or durability | EIMP 1/EIMP 5; EIMP 31 wording | exact coverage and absence behavior unknown | open |

## Phase 1A byte and stamp audit

| Evidence surface | Source | Exact observation | Claim boundary |
|---|---|---|---|
| Raw envelope prefix | `src/verify.rs` `verify_bytes` and `raw_signed_prefix` | verification passes the original bytes through the separator introducing `STAMPS` to the first stamp check; metadata and body byte changes therefore invalidate the initial stage signature | bytes after the stamp section, including advisory text, are not covered |
| Certification stamps | `src/signature.rs` `StampRole::Certifies` and `verify_certification` | a certification signature covers the certified role's public-key bytes; lookup uses the first matching role | a certification does not prove a real-world identity, and duplicate matching roles are ambiguous |
| Stage stamps | `src/signature.rs` `generate_for_stage`, `append_stage`, and `verify_chain` | the initial stage stamp covers the raw envelope prefix; appended stamps cover the body prefix plus prior stamps serialized as canonical JSON lines | verification does not preserve raw prior-stamp line whitespace or key order |
| Stamp grammar | `src/signature.rs` `Stamps::parse` and `verify_chain` | parsing accepts zero or more syntactically valid stamp records without enforcing required roles, uniqueness, certification adjacency, or lifecycle order; zero checks make chain verification succeed vacuously | chain-valid does not mean structurally complete or stage-valid |
| Generation | `src/einmo_suite.rs` `write_generated` | the normal generation path runs upstream evaluator handling, constructs metadata/body, creates compiled/configured/`stage:generated`, writes, and verifies the result; unchanged content signed by the same keys is a byte-identical no-op | a received artifact cannot prove the normal path ran |
| Source observation | `src/einmo_suite.rs` generation metadata; `src/transitions.rs` `git_diff_sha` | signed metadata records short `git rev-parse HEAD` output and a SHA-256 of `git diff`, when available | these are self-reported generator observations, not independently verifiable checkout, evaluator-binary, CI, or release provenance |
| Fresh promotion | `src/case.rs` `EinmoCase::promote` | the source chain is verified, carried forward, and a destination stage stamp is appended | no explicit source-stage/hash/signer tuple is encoded, and source directory is not checked against the highest stage stamp |
| Co-sign promotion | `src/case.rs` `EinmoCase::promote` | content sections are compared while metadata is ignored; on a match the new stamp is appended to the existing destination artifact | the co-signer signs existing destination bytes, not the current source chain; this does not evidence current-source provenance |
| Transition policy | `src/transitions.rs` transition table | adjacent transitions coexist with `output → verified` and `verified → checked` | the implementation does not currently enforce EIMP 01's no-skip lifecycle wording |
| Stage/location binding | `src/case.rs` `read` and `promote` | reading verifies cryptographic checks but does not require the highest stage stamp to equal the containing directory; promotion trusts the caller-selected directory as `from` | directory location is not cryptographically bound to stage role |

## Discrepancies

| ID | Finding | Consequence | Disposition |
|---|---|---|---|
| D1 | The draft Phase 0 subset named nonexistent tests `verified_attestation_human_then_computer_fails` and `documentation_links_resolve`. | The original command could exit successfully without proving those named behaviors. | Replace the first with the existing `promote_flags_non_human_for_the_computer_key_on_verified`; retain documentation-link coverage as a future test requirement. |
| D2 | `zweimomo` links `python3.14`, but the unversioned development library is not on the pod's default linker search path. | Workspace test builds fail before tests run unless the library directory is supplied. | For this audit, set `LIBRARY_PATH=/usr/lib/python3.14/config-3.14-x86_64-linux-gnu`; fix the pod script through the Python development package or equivalent linker configuration. |
| D3 | Later stamps verify canonical reserialization of earlier stamps rather than their raw on-disk lines. | Whitespace or JSON key-order changes in an earlier stamp line are not necessarily detected by a later stamp, although each parsed signature value is still checked. | Assign raw complete-stamp integrity to EIMP 11's envelope/stamp hardening; narrow EIMP 31's byte claim. |
| D4 | Empty, missing, duplicate, and arbitrarily ordered stamp roles are not rejected as a chain grammar. | A parseable envelope with no stamps is vacuously chain-valid, and duplicate-role lookup can be ambiguous. | Treat “chain-valid” separately from “complete/lifecycle-valid”; assign structural enforcement to EIMP 11. |
| D5 | Read/promotion does not bind directory stage to the highest stamp, and no explicit predecessor stage/hash/signer tuple exists. | Current evidence cannot establish the proposed exact immediate-predecessor relation. | Do not promise that relation; assign explicit adjacent provenance and stage binding to the appropriate EIMP 11 follow-up. |
| D6 | Co-sign promotion compares body sections while ignoring metadata, then appends to the existing destination chain. | A co-signature proves assent to the destination bytes, not provenance from the current source artifact. | Document co-signing as destination assent and keep source-provenance claims out. |
| D7 | The transition table permits `output → verified` and `verified → checked`. | The executable lifecycle contradicts the proposed and EIMP 01 adjacent-only wording. | Keep the discrepancy visible and leave transition removal/ordering with EIMP 11. |
| D8 | The compiled key and empty-passphrase computer key are deterministic/public. | A valid signature establishes integrity under the named public key, not that the normal operation ran or that a person signed. | Require workflow evidence and reviewer classification for stronger wording; never infer identity from signature validity alone. |
| D9 | `producer` and `producer-diff` are signed generation metadata but are observations reported by the generator. | They partially cover source state without independently proving checkout, evaluator, CI, or release identity. | Later source-provenance work must strengthen and verify these existing fields rather than claim to introduce source metadata from nothing. |
| D10 | Phase 1A originally named nonexistent test `verified_attestation_expected_reviewer_among_cosigners_passes`. | The planned subset did not exercise that named policy. | Use existing chain and computer-classification coverage now; inventory or add exact reviewer-among-cosigners coverage in Phase 1B. |

## Last Updated

**Date**: 2026-08-28
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Added the Phase 1A raw-byte, stamp-chain, generation, promotion,
co-signing, transition, and location-binding audit. Narrowed every stage claim
to observed evidence and recorded canonicalization, chain-grammar, provenance,
identity, and test-inventory discrepancies without presenting desired behavior
as implemented behavior.
