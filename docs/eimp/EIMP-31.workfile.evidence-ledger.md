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
| generated artifact | pending Phase 1A source trace | `metadata_whitespace_tamper_detected`; generation tests pending inventory | pending audit | evaluator ran and wrote a self-verifying generated result | no baseline acceptance, review, human attestation, Git identity, or durability | EIMP 01 semantics; EIMP 31 wording | evidence incomplete | open |
| output artifact and gate | pending Phase 1A/1B source trace | `generated_promotes_only_into_output`; `eimp01_output_gate_goes_red_on_divergence_and_green_after_promotion` | pending audit | fresh generated output matches the committed output baseline; promotion accepts a reasonable baseline | no semantic/style correctness or human review | EIMP 01 semantics; EIMP 31 wording | evidence incomplete | open |
| checked artifact and gate | pending Phase 1A/1B source trace | checked transition and reviewer tests pending inventory | pending audit | output matches checked and the configured checked-review claim is recorded | no automatic human identity | EIMP 01/EIMP 1 semantics; EIMP 31 wording | evidence incomplete | open |
| verified artifact and gate | pending Phase 1A/1B source trace | `promote_flags_non_human_for_the_computer_key_on_verified`; multi-signer tests pending inventory | pending audit | checked matches verified and reviewer policy establishes the required human attestation without a prohibited computer-key stamp | no Git, CI, release, source-repository, or durability claim | EIMP 1/EIMP 11 policy; EIMP 31 wording | evidence incomplete | open |
| final suite signature | pending Phase 1B CorpusSigner trace | corpus-signing tests pending inventory | pending audit | named signer signed the documented ordered case set and affirmative outcomes | no facts outside coverage, repository identity, CI/release policy, or durability | EIMP 1/EIMP 5; EIMP 31 wording | exact coverage and absence behavior unknown | open |

## Discrepancies

| ID | Finding | Consequence | Disposition |
|---|---|---|---|
| D1 | The draft Phase 0 subset named nonexistent tests `verified_attestation_human_then_computer_fails` and `documentation_links_resolve`. | The original command could exit successfully without proving those named behaviors. | Replace the first with the existing `promote_flags_non_human_for_the_computer_key_on_verified`; retain documentation-link coverage as a future test requirement. |
| D2 | `zweimomo` links `python3.14`, but the unversioned development library is not on the pod's default linker search path. | Workspace test builds fail before tests run unless the library directory is supplied. | For this audit, set `LIBRARY_PATH=/usr/lib/python3.14/config-3.14-x86_64-linux-gnu`; fix the pod script through the Python development package or equivalent linker configuration. |

## Last Updated

**Date**: 2026-08-28
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the Phase 0 evidence ledger and recorded the accepted
design direction, focused and full baselines, separate doctest result, tooling
prerequisites, initial claim rows, and two environment/planning discrepancies.
