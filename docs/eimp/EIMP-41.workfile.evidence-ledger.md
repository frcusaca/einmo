# EIMP-41 Evidence Ledger

## Historical audit — reconciliation notice

@agent: Imported from `eimp-31-integrity` at `4c62c09`. The audit below
records that branch in August 2026, not the current jia implementation.
EIMP 11 Phase 1 has since corrected D7's graph and D11's missing/all-stamp
checks. EIMP 51 Gate A also resolved retention as explicit opt-in, one private
read-only diagnostic per suite for seven days. Earlier pending-decision and
first-stamp statements below are historical, not reopened decisions or current
bugs. [EIMP 41's integration checklist](EIMP-41.plan.md#jia-integration--remaining-work)
owns refreshing the claim evidence before publication. Current implementation
ownership is recorded in [EIMP 11's handoff](EIMP-11.plan.md#current-ownership--2026-09-21);
old line numbers identify the old audit only.


This workfile records the evidence required by EIMP 41 §S.2. Proposed wording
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
| Phase 1A full gate | formatting, workspace clippy with `-D warnings`, and all 424 nextest tests passed on 2026-08-28 | stage-evidence audit completed without Rust or fixture changes |
| Phase 1B focused subset | seven gate, reviewer/report, multi-reviewer, section-signature, tamper, and stale-update tests passed on 2026-08-28 | accepted as evidence only for their exact assertions; missing stamp-order tests remain discrepancies |
| Phase 1B full gate | formatting, workspace clippy with `-D warnings`, and all 424 nextest tests passed on 2026-08-28 | gate/reviewer/section-signature audit completed without Rust or fixture changes |

## Human decision record

@human: On 2026-08-28 the maintainer marked EIMP 41 §S.3 `lgtm`, §S.4 `ok`,
and §S.5 `ok`.

@agent: Treat those responses as acceptance of the intended claim vocabulary,
provenance boundary, and decomposition direction. They do not replace the
implementation audit. Gate A remains open until every claim row below has a
supported or narrowed disposition.

## Claim evidence

| Claim subject | Source location | Fixture/test | Exact observed behavior | Proposed wording | Non-claim | Owner | Discrepancy | Disposition |
|---|---|---|---|---|---|---|---|---|
| generated artifact | `src/einmo_suite.rs` `write_generated`; `src/verify.rs` `verify_bytes`; `src/signature.rs` `generate_for_stage` | `metadata_whitespace_tamper_detected`; `full_promotion_chain_verifies` | the generation operation builds metadata/body, creates compiled/configured/`stage:generated` stamps, writes, and re-verifies the artifact; raw metadata/body whitespace tampering fails | the generation operation ran an evaluator and wrote a chain-valid generated result | an artifact alone does not prove that operation ran; no baseline acceptance, review, human identity, independently verified source identity, or durability | EIMP 01 semantics; EIMP 41 wording | public deterministic compiled and empty-passphrase computer keys permit offline construction; producer fields are signed observations, not independently verified provenance | supported only as an operation result; narrow artifact-only wording |
| output artifact and gate | `src/case.rs` `promote`; `src/signature.rs` `append_stage`; `src/einmo_suite.rs` `check_integrity`/`stage_pair_problems` | promotion tests; `eimp01_output_gate_goes_red_on_divergence_and_green_after_promotion`; `output_level_accepts_a_baseline_with_no_generated_stamp` | fresh promotion verifies and carries the source chain and appends `stage:output`; the output gate runs generation, verifies both artifacts, and compares configured body sections only | output promotion records acceptance of destination bytes; a successful output gate means generated and output have corresponding cases and equal configured body sections | no metadata/stamp equality, semantic/style correctness, human review, or necessary `stage:generated` predecessor in every accepted legacy baseline | EIMP 01 semantics; EIMP 41 wording | transition grammar and directory/stamp agreement are unenforced | supported with narrowed comparison and legacy wording |
| checked artifact and gate | `src/case.rs` `promote`; `src/signature.rs` `append_stage`; `src/einmo_suite.rs` `check_integrity`/`stage_pair_problems` | `full_promotion_chain_verifies`; `levels_compare_against_their_immediate_predecessor_only`; checked-level tests | fresh promotion appends `stage:checked`; the checked gate does not evaluate or inspect generated/verified, verifies both selected artifacts, and compares output/checked configured body sections only | checked promotion records a checked-stage signature over its carried chain; a successful checked gate means output and checked have corresponding cases and equal configured body sections | no metadata/stamp equality, automatic semantic correctness, human identity, or enforced immediate-predecessor relation from the envelope alone | EIMP 01/EIMP 1 semantics; EIMP 41 wording | arbitrary/duplicate/missing stamp roles and non-adjacent transitions remain accepted | supported with narrowed comparison and approval wording |
| verified artifact and gate | `src/case.rs` `promote`; `src/signature.rs` `append_stage`; `src/einmo_suite.rs` `check_integrity`/`attestation_problems` | verified one-link test; promotion/report computer-key tests; `comprehensive_multi_reviewer_end_to_end` | verified compares checked/verified configured body sections and then inspects only the first verified-role stamp; it rejects that stamp if it is the computer key or misses an optional reviewer-prefix, but absence of a verified-role stamp is not itself rejected | verified promotion records a verified-stage signature when the normal path is used; a green verified gate proves checked/verified body equality plus only the currently implemented first-stamp policy | no general human attestation, all-cosigner policy, required verified-role stamp, Git/CI/release/source identity, semantic correctness, or durability | EIMP 1/EIMP 11 policy; EIMP 41 wording | desired all-stamp human policy is not implemented; missing named tests exposed the gap | current human-attestation proposal unsupported; assign implementation before publishing it |
| stage section signature (proposed final suite signature) | `src/corpus_signer.rs`; `src/suite.rs` `update_corpus_signature` | corpus digest/order/sign/verify/tamper tests; update create/no-op/stale tests | `.section.sig` signs an SLH-DSA signature over SHA-256 of a stage/parameter/collation/ordered-id header plus every selected artifact's complete on-disk bytes; empty sections can be signed; validation gates and reports do not consume it | a valid section signature proves that the public key in the record signed exactly that stage's ordered artifact-byte set under the recorded collation | no affirmative gate outcomes, human/authorized signer, final-suite status, other stages, repository identity, CI/release policy, or durability | EIMP 1/EIMP 5; EIMP 41 wording | supplied update key is not checked when an existing signature is valid; invalid/absent evidence is outside gate/report surfaces | rename and narrow current claim; assign final suite/outcome integration to later work |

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

## Phase 1B gate, reviewer, and section-signature audit

| Evidence surface | Source | Exact observation | Claim boundary |
|---|---|---|---|
| Gate selection | `src/einmo_suite.rs` `ValidationLevel`, `check_integrity` | output selects generated↔output and runs generation; checked selects output↔checked; verified selects checked↔verified; each gate checks shape, right-stage orphans, its one pair, and verified alone adds attestation | source documentation still contains stale “levels escalate” wording even though implementation/tests say they are independent |
| Pair comparison | `src/einmo_suite.rs` `stage_pair_problems`; `src/compare.rs` | both artifacts are verify-on-inspect checked, then configured body sections are compared; metadata and `STAMPS` are deliberately excluded | green means corresponding artifacts plus selected-section equality, not byte-for-byte artifact or chain equality |
| Reviewer selection | `src/einmo_suite.rs` `attestation_problems` | the first stamp whose key is `stage:verified` is inspected; empty-passphrase computer key is rejected; an optional configured public-key prefix is matched | later verified co-signers are ignored; a prefix is not an authorization set or full-key equality |
| Missing reviewer evidence | `src/einmo_suite.rs` `attestation_problems` | a parseable verified artifact with no `stage:verified` stamp produces no attestation problem; with no configured reviewer prefix, any first non-computer verified key passes | a green verified gate does not currently establish the proposed required human attestation |
| Multi-reviewer test | `src/review.rs` `comprehensive_multi_reviewer_end_to_end` | separate sessions use the same passphrase on different cases and assert that each file contains some verified stamp | the test does not exercise multiple co-signers on one artifact, expected-reviewer-among-cosigners, or computer-then-human ordering |
| Section manifest/digest | `src/corpus_signer.rs` `SectionManifest`, `digest_for`, `digest_for_via_storage` | the signed digest commits to stage, parameter set, collation, ordered identifiers, and full artifact bytes in that order; `.section.sig` is excluded from its own manifest | no gate result, affirmative outcome, reviewer policy result, or other stage is encoded |
| Section signer | `src/corpus_signer.rs` `sign_digest`, `check_signature` | any supplied passphrase deterministically selects the public key; the public key is stored in the record and validity is checked against it | there is no expected-signer/human authorization policy |
| Section update | `src/suite.rs` `update_corpus_signature` | missing creates; stale or malformed re-signs and reports updated; any currently valid signature returns `AlreadyCurrent` without checking it uses the newly supplied key | update outcome is maintenance state, not signer authorization or a gate verdict |
| Consumption/reporting | call-site inventory for `CorpusSigner` and `update_corpus_signature` | live validation does not call section verification; only the library update API and tests call the storage-backed integration | absence or invalidity cannot make a current output/checked/verified gate red and is not surfaced as a suite claim |

## Discrepancies

| ID | Finding | Consequence | Disposition |
|---|---|---|---|
| D1 | The draft Phase 0 subset named nonexistent tests `verified_attestation_human_then_computer_fails` and `documentation_links_resolve`. | The original command could exit successfully without proving those named behaviors. | Replace the first with the existing `promote_flags_non_human_for_the_computer_key_on_verified`; retain documentation-link coverage as a future test requirement. |
| D2 | `zweimomo` links `python3.14`, but the unversioned development library is not on the pod's default linker search path. | Workspace test builds fail before tests run unless the library directory is supplied. | For this audit, set `LIBRARY_PATH=/usr/lib/python3.14/config-3.14-x86_64-linux-gnu`; fix the pod script through the Python development package or equivalent linker configuration. |
| D3 | Later stamps verify canonical reserialization of earlier stamps rather than their raw on-disk lines. | Whitespace or JSON key-order changes in an earlier stamp line are not necessarily detected by a later stamp, although each parsed signature value is still checked. | Assign raw complete-stamp integrity to EIMP 11's envelope/stamp hardening; narrow EIMP 41's byte claim. |
| D4 | Empty, missing, duplicate, and arbitrarily ordered stamp roles are not rejected as a chain grammar. | A parseable envelope with no stamps is vacuously chain-valid, and duplicate-role lookup can be ambiguous. | Treat “chain-valid” separately from “complete/lifecycle-valid”; assign structural enforcement to EIMP 11. |
| D5 | Read/promotion does not bind directory stage to the highest stamp, and no explicit predecessor stage/hash/signer tuple exists. | Current evidence cannot establish the proposed exact immediate-predecessor relation. | Do not promise that relation; assign explicit adjacent provenance and stage binding to the appropriate EIMP 11 follow-up. |
| D6 | Co-sign promotion compares body sections while ignoring metadata, then appends to the existing destination chain. | A co-signature proves assent to the destination bytes, not provenance from the current source artifact. | Document co-signing as destination assent and keep source-provenance claims out. |
| D7 | The transition table permits `output → verified` and `verified → checked`. | The executable lifecycle contradicts the proposed and EIMP 01 adjacent-only wording. | Keep the discrepancy visible and leave transition removal/ordering with EIMP 11. |
| D8 | The compiled key and empty-passphrase computer key are deterministic/public. | A valid signature establishes integrity under the named public key, not that the normal operation ran or that a person signed. | Require workflow evidence and reviewer classification for stronger wording; never infer identity from signature validity alone. |
| D9 | `producer` and `producer-diff` are signed generation metadata but are observations reported by the generator. | They partially cover source state without independently proving checkout, evaluator, CI, or release identity. | Later source-provenance work must strengthen and verify these existing fields rather than claim to introduce source metadata from nothing. |
| D10 | Phase 1A originally named nonexistent test `verified_attestation_expected_reviewer_among_cosigners_passes`. | The planned subset did not exercise that named policy. | Use existing chain and computer-classification coverage now; inventory or add exact reviewer-among-cosigners coverage in Phase 1B. |
| D11 | Verified attestation inspects only the first verified-role stamp and silently accepts an artifact with none. | A green verified gate cannot establish the proposed all-cosigner policy or even require a verified-stage signer. | EIMP 11 must implement required-role and all-stamp policy before EIMP 41 publishes “human-attested”; add order-permutation and missing-stamp tests first. |
| D12 | Reviewer configuration is an optional public-key prefix; absent configuration accepts any first non-computer verified key. | “Configured reviewer policy found the required human” overstates both authorization and humanity. | Specify exact authorization semantics in follow-up work; current wording may state only the prefix/computer checks actually performed. |
| D13 | `ValidationLevel` documentation says levels escalate while code and tests enforce independent one-link gates. | Library documentation internally contradicts the implemented and EIMP 01 model. | Correct the current-state documentation during EIMP 41 publication after Gate A accepts the matrix. |
| D14 | `CorpusSigner` covers one stage's ordered raw artifacts, not affirmative outcomes, and validation/reporting does not consume it. | The proposed “final suite signature” claim does not exist today. | Call the present record a stage section signature; assign outcome-bearing final-suite construction and gate/report integration to later EIMP ownership. |
| D15 | A valid existing `.section.sig` is `AlreadyCurrent` regardless of the key supplied to `update_corpus_signature`; empty sections are signable. | Update does not enforce signer authorization or non-empty meaningful coverage. | Add explicit signer/coverage policy before treating update success as a suite attestation. |
| D16 | Phase 1B originally named nonexistent human-then-computer and computer-then-human attestation tests. | The most important stamp-order policy was untested and the planned command could not prove it. | Replace the baseline with existing one-link/report/multi-session tests and record exact missing tests as required implementation coverage. |

## jia re-audit — 2026-12-28

Performed for [EIMP 41's integration checklist](EIMP-41.plan.md#jia-integration--remaining-work)
against `jia` at `53b77db` plus the integration changes. Each row re-reads the
source named and cites the test that pins the behavior today. Rows not listed
(D1, D2, D10, D16) were about the old audit's own test names and environment.

| ID | Old finding | Observed on jia today | Source and test | Disposition for publication |
|---|---|---|---|---|
| D3 | later stamps verify canonical reserialization of earlier stamps | not re-audited | — | no README claim depends on it; remains with EIMP 81 |
| D4 | no stamp-chain grammar (empty/duplicate/misordered roles) | not re-audited as a whole; the verified gate now requires a `stage:verified` stamp | `src/einmo_suite.rs` `attestation_problems`; `verified_attestation_zero_verified_stamps_fails` | README claims the verified-stage requirement only; general grammar remains with EIMP 81 |
| D5 | directory stage not bound to highest stamp; no predecessor tuple | not re-audited | — | README makes no immediate-predecessor claim; remains with EIMP 81 |
| D6 | co-sign compares body sections and appends to the destination chain | unchanged in kind | `src/case.rs` `promote`; `execute_promote_appends_a_second_signers_stamp_when_content_matches` | README and `zweimomo/README.md` describe co-signatures as accumulated signing evidence only |
| D7 | transition table permitted `output → verified` and `verified → checked` | **fixed.** `LEGAL_TRANSITIONS` is exactly `generated→output`, `output→checked`, `checked→verified` | `src/transitions.rs`; `documentation_transition_list_matches_authoritative_graph` | README marker `eimp41:legal-transitions` is checked against the graph; the old discrepancy note is not published |
| D8 | compiled and empty-passphrase keys are public | unchanged, by design | `src/signature.rs` `is_computer_key` | stated in the claims table ("a valid file can be built offline") |
| D9 | `producer` fields are generator observations | unchanged | `src/einmo_suite.rs` generation metadata | stated in the claims table |
| D11 | verified attestation inspected only the first stamp and accepted none | **fixed.** every `stage:verified` stamp is evaluated order-independently; zero stamps is `MissingVerifiedAttestation`; each computer-key stamp is reported | `src/einmo_suite.rs` `evaluate_verified_attestation`; `verified_attestation_human_then_computer_fails`, `…_computer_then_human_fails`, `…_zero_verified_stamps_fails`, `…_reports_every_duplicate_computer_stamp` | README states the complete-set behavior; the first-stamp limitation text from the old branch is not published |
| D12 | reviewer configuration is an optional public-key prefix; absent, any non-computer key passes | **unchanged.** `expected_reviewer_match` is `None` without a prefix and the verdict then needs only a non-computer signer; with a prefix, at least one signer must match it by `starts_with` | `evaluate_verified_attestation`; `verified_attestation_expected_reviewer_among_cosigners_passes`, `…_missing_expected_reviewer_fails`; `eimp41_integrity_claims_comprehensive` | published as the central boundary: without a configured reviewer the gate "has not established that a particular person, or any person, signed" |
| D13 | `ValidationLevel` docs said levels escalate | **fixed in this integration.** rustdoc now states three independent one-link gates | `src/einmo_suite.rs`, `src/config.rs`; `levels_compare_against_their_immediate_predecessor_only` | published |
| D14 | `.section.sig` covers one stage's ordered artifacts, carries no outcomes, is not consumed by validation | **unchanged.** the only non-test caller is `EinmoSuite::update_corpus_signature` | `src/corpus_signer.rs`, `src/suite.rs`; `eimp41_integrity_claims_comprehensive` (absent and present evidence leave the gate unchanged) | published as "stage section signature", explicitly not a suite verdict |
| D15 | a valid existing `.section.sig` is `AlreadyCurrent` regardless of the supplied key | not re-audited | `update_corpus_signature_is_a_no_op_when_already_current` | README claims no signer policy for section signatures; remains with EIMP 81 |

Additional findings of this re-audit, none of which were in the August ledger:

| ID | Finding | Disposition |
|---|---|---|
| D17 | Three README appendix examples called an API that no longer exists (`TestConfig::new` with one argument; `EinmoSuite::new(config).evaluate_all`) and narrated a three-stage flow. | Rewritten; every README Rust example is now type-checked by `zweimomo/tests/readme_examples.rs`. |
| D18 | The README cited a `derive-pubkey` subcommand marked "hypothetical", and gave `a4c2e6b0` as the computer-key prefix. The key is `5b846599…` (`einmo show --json` on any default-signed artifact). | Corrected; the release-officer key is now obtained from `einmo show --json`. |
| D19 | The passphrase check on promotion to `verified` (`einmo-tools`) refuses a passphrase whose compression score against the verified corpus is not positive. The README called this "ensuring a minimum level of uniqueness". | Reworded to what it does: it rejects a passphrase already present in the reviewed material; it is not an entropy estimate or identity test. |
| D20 | Seventeen rustdoc intra-doc links were broken (links to private items, `transitions::*` paths that no longer exist, unescaped `[i]`). | Fixed; `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` is clean for all three crates. |
| D21 | A red gate prints `verified N file(s), 0 failure(s)` before listing integrity violations; `einmo list` marks every case `differ` while any stage is absent; CLI-generated envelopes record `producer: unknown` and `suite: .`. | Observed while walking the chain by hand. **Two fixed 2026-12-28** as plain defects in what a person reads: `verify` now ends with a verdict line that agrees with the exit code and no longer uses stage names as verbs; `list` reports `incomplete` separately from `differ` (the `differing` flag keeps its meaning). `compare --root-cause` now explains its line. **Unchanged, still the maintainer's call:** `producer: unknown` and `suite: .` in CLI-generated envelopes. |
| D22 | An `einmo.toml` that failed to parse was discarded whole and silently: a syntax error removed `reviewer_key_prefix`, and the verified gate fell back to accepting any non-computer key. Reproduced 2026-12-28 with a duplicated `[signing]` header; the README's own `[signing]` example contained a line that is not valid TOML. | **Fixed 2026-12-28.** `TestConfig` records the unreadable file; `check_suite_integrity`, `verify`, `compare`, `evaluate_all`, and `resolve_stage_key` refuse to proceed (`TestConfig::ensure_readable`). README example corrected. Library callers that build a `KeySource` and call `promote` directly do not pass through these checks. |
| D23 | The verified gate rejected exactly one public key, the empty-passphrase one. A `stage:verified` stamp made with a passphrase written in the suite's own `einmo.toml` (under any stage) derives a key that is just as public, and was accepted — including as the configured reviewer. Found 2026-12-28 by `einmo census` on the JavaScript demo suite, whose `checked` passphrase is committed. | **Fixed 2026-12-28.** New `Problem::PubliclyKnownKeyAttested`: the verified gate rejects any such key (and the stock build key) in any position, beside any co-signer, with or without a configured reviewer. Limit: einmo detects only passphrases it can read; one shared by other means is indistinguishable from a private one. |
| D24 | (Follow-up to D14.) The one post-quantum signature einmo has was written by no command and read by no gate. | **Changed 2026-12-28, opt-in.** `einmo seal <suite> <stage>` writes it. With `[signing] section_signer_prefix` set, the verified gate requires `verified/` to be sealed, as it stands, by that key, and rejects a missing, stale, wrong-key, or publicly-derivable seal. Unset — the default — D14 stands exactly: no gate reads it. It still carries no outcomes and is one key's signature over the stage, not each reviewer's. |
| D25 | The checked gate does not judge who signed; a `stage:checked` stamp from the well-known computer key satisfies it, so "checked" names no one. | **Changed 2026-12-28, opt-in.** With `[signing] checker_key_prefixes` set, the checked gate requires a `stage:checked` stamp from a listed key that is not publicly derivable (`Problem::MissingIdentifiedChecker`). Unset — the default — the claim is exactly as before. The list is configuration, not a signed delegation; it identifies a key, not which agent holds it. |
| D26 | Dependencies had never been checked against an advisory database. `cargo audit` on 2026-12-28 reported 8 advisories and 17 warnings in the locked versions: `serde_json` (3), `zstd`/`zstd-safe`/`zstd-sys` (4, plus 10 unsoundness warnings), `curve25519-dalek` 4.1.3 (AVX-512 scalar multiplication, RUSTSEC-2026-0620), and unsoundness or yanked warnings for `tokio`, `rustix`, `serde`, `pin-project-lite`. | **Changed 2026-12-28.** `Cargo.lock` updated within compatible versions; all tests, including the signature golden vectors and committed fixtures, pass unchanged. Two findings remain. (1) `curve25519-dalek` 4.1.4 is still listed: its changelog says it fixes the issue, the database names only 5.1.0 as patched, and the advisory says 4.x is affected only when built with a nightly compiler — einmo builds on stable. (2) `paste` is unmaintained; it comes only through the JavaScript engine used by the unpublished demo crate. `just audit` added. No CI runs it. |
| D27 | An artifact whose header declares a format version higher than this build reads was reported as `signature invalid` with the remedy "the artifact is tampered or corrupt: regenerate and re-promote", and as `TAMPERED` by `einmo list`. During any format upgrade, every not-yet-upgraded binary would have advised destroying valid newer artifacts. | **Changed 2026-12-28.** The gate still fails, but as `Problem::WrittenByNewerEinmo` with the remedy "upgrade einmo … Do NOT regenerate"; `list` and the review worklist show `NEWER-FORMAT`; the parse error says "newer than this einmo reads". Only the header number is consulted. The `signatures:` line and the verdict now say "readable and correctly signed" / "unreadable or incorrectly signed". A seal declaring an unknown algorithm is likewise `Problem::SectionSealAlgorithmUnknown`, not a broken seal. Still imprecise: the low-level error keeps the prefix "malformed .einmo envelope". |
| D28 | `reviewer_key_prefix` was matched by `starts_with` with no minimum length, and the README showed a six-character example. A key beginning with that example was generated in 7.3 seconds (2.6 million tries, 16 threads, scratch program). The verified gate's claim that it "names a key" was therefore false for any short prefix: whoever could generate such a key and sign with it passed as the reviewer. | **Changed 2026-12-28.** A configured prefix (`reviewer_key_prefix`, `section_signer_prefix`, `checker_key_prefixes`) must be at least 32 lowercase hex characters (128 bits); otherwise the gate that uses it fails with `Problem::WeakKeyPrefix` regardless of who signed, and `einmo census` warns. `einmo seal` now prints the full key. A suite with an existing shorter prefix fails its verified gate until the prefix is lengthened. |
| D29 | Keys are derived from the passphrase alone with a fixed, published salt (`einmo:stamp-key:v1`), and the public key is in every signed artifact. A reviewer's passphrase can therefore be guessed offline from any artifact, and the same precomputed table serves every einmo user. Measured with `argon2-cffi` at einmo's parameters: about 47 ms per guess on one core — a million common passwords in about 7 core-hours. Nothing in einmo warned about, or documented, this. | **Partly addressed 2026-12-28.** README §"Choosing the reviewer's passphrase" states it with the measured costs. `einmo promote … to verified` and `einmo seal <suite> verified` warn on stderr for a passphrase under 16 characters (`passphrase_guessability`); advisory, not a refusal, and length is a crude measure. **Not fixed:** the fixed salt itself. A per-reviewer salt or hardware-held key changes the signed format and belongs to `EIMP-02`/`EIMP-91`. The review server's execute path does not print the warning. |
| D30 | An independent review of the 2026-12-28 gate changes found seven defects; the first four were reproduced by running. (1) Stamp verification accepted uppercase hex public keys while every "is this the computer key / a public key / a listed key" check compared lowercase, so a computer-key `stage:verified` stamp re-spelled in uppercase **passed the verified gate**. (2) The repository-wide `einmo.toml` was not found when the suite was given as a relative path whose parent is the current directory, so its restrictions applied or not depending on where the command ran. (3) `reviewer_key_prefix` / `section_signer_prefix` of the wrong TOML type were silently ignored. (4) Merging dropped a crate-wide stored passphrase from the public-key list when the suite had its own file, let an empty per-suite checker list lift one set above, and ignored `.config/einmo.toml` when `einmo.toml` existed. (5) The review session's execute path did not refuse an unreadable `einmo.toml`. (6) A diff that failed on its second side still marked the first as opened. (7) The whitespace-only note in `compare --diff` fired only when every difference was invisible. | **All fixed 2026-12-28**, each with a regression test. (1) A stamp or seal whose public key is not lowercase hex does not verify. (2) The work directory is resolved before the search. (3) A wrong-typed `[signing]` value is a config error. (4) Stored passphrases are collected from every applicable file; an empty checker list does not override; both suite files present is a config error. (5) `execute` and `execute_one` call `ensure_readable`. (6) A diff marks both sides only once both are read. (7) The note counts invisible pairs among visible changes. The review found no way to make a tampered file pass by declaring a newer format version, and no panics. |
| D31 | A stage stamp signs the bytes before it and none of its own fields. Its stage name (`key`), `timestamp` and `produced_by` are unsigned until a later stamp covers the line. **Demonstrated through the CLI on a scratch suite:** the reviewer co-signed at `checked`; the stamp was re-labelled `stage:verified`, copied into `verified/`, and removed from `checked/`; with that reviewer named in `reviewer_key_prefix`, both the checked and the verified gates passed, and `einmo census` reported the key as the reviewer at verified. The content is what the reviewer signed; the claim is not. A re-labelled last stamp is byte-identical to a real one, so no gate can distinguish them in format version 1. | **Mitigated, not fixed, 2026-12-28.** With `reviewer_key_prefix` set, promoting to any stage below `verified` with the reviewer's key is refused (CLI and review session), and the checked gate fails with `Problem::ReviewerKeyBelowVerified` when such a stamp is present in `checked/`. Not detected: a stamp re-labelled and then removed from `checked/`; a suite with no reviewer configured; the unsigned timestamp. The weakness is pinned by a test that must be revisited if the format changes. The cure — signatures that bind role, timestamp, producer and suite — is recorded as a requirement in `EIMP-91` (Draft). |
| D32 | Every artifact write was a plain `std::fs::write`, which follows symbolic links. **Demonstrated through the CLI on a scratch suite:** a dangling link at `verified/<case>.einmo` made `einmo promote checked to verified` create a file outside the suite; a link at `generated/<case>.einmo` to an existing outside file made `einmo generate` overwrite it. Git can carry such links, and the written content includes the case's INPUT section, which the suite's author chooses. | **Fixed 2026-12-28.** All artifact writes and the `.section.sig` write go through `stage::write_artifact`: it refuses any symlinked component below the stage directory (the stage directory itself may be a link) and writes via a temporary file and rename. Both attacks now stop with an error and leave the outside file untouched. `flag` writes through the same function; removal (`flag`, `retract`) refuses a symlinked directory above the artifact. Not changed: reads still follow links. |
| D33 | The envelope parser accepted a `sections:` list naming a section twice, and a metadata key given twice (the last value won). Both copies are signed, but sections are looked up by name, which finds the first, so a second same-named section would be signed yet never compared; and a repeated key reads differently to the parser than to a person. Found by reading; not exploited. | **Changed 2026-12-28.** Both are parse errors. No artifact einmo writes has either. Still accepted and signed but not interpreted: metadata lines with unknown keys or no colon, unknown fields in the last stamp's JSON, and text after `# flagged:`. |
| D34 | Three loose ends recorded earlier that day. (a) Merging a per-suite `einmo.toml` over a crate-wise one took the four stage passphrases wholesale from the per-suite file, so a suite file setting any one key erased the others set above it — contrary to the README's "unset keys fall through". (b) The review server accepted a short verified passphrase without the warning `einmo promote` prints. (c) A newer-format artifact's error read "malformed .einmo envelope: written in format version 2 …". | **Fixed 2026-12-28.** (a) each stage passphrase falls through on its own; (b) `ExecuteResponse.warnings` carries the same text, shown by the page and the terminal client (clients syntax-checked only, not run by hand); (c) new `EinmoError::NewerFormat`, whose message does not say "malformed". |
| D35 | No gate compared an artifact's signed `test:` name with the path it sits at. **Demonstrated through the CLI on a scratch suite:** after a genuine `checked to verified` promotion, copying `integer_arithmetic.py.einmo` over `name_binding.py.einmo` in `output/`, `checked/` and `verified/` left `--level checked` and `--level verified` both passing with "32 of 32 file(s) readable and correctly signed". A reviewer's attestation of one case could stand in for a case nobody reviewed. (`--level output` with `--command` would differ, since it regenerates.) | **Fixed 2026-12-28.** Each gate checks both stages of its link and reports `filed-under-another-name`. The same attack now fails both gates; the untouched demo suites still pass. Not checked by the checked and verified gates: that an artifact's signed INPUT equals the file in `input/` — only the output gate's regeneration covers that. |
| D36 | The signed `suite:` name defaults to the work-directory string as typed on the command line, and no gate reads it. **Demonstrated through the CLI:** the `input/`, `output/`, `checked/` and `verified/` directories of a reviewed suite, copied into a different directory, pass that suite's verified gate — a reviewer's attestation is not tied to the suite it was given for. | **Opt-in guard added 2026-12-28.** `[suite] name = "…"` (`TestConfig::with_required_suite_name`): `generate` signs that name and every gate reports `signed-for-another-suite` otherwise. With it set, the same copy fails (16 problems across the link); the original suite, named as its artifacts already say, passes. Default unchanged — an unnamed suite behaves as before. Limits: the name lives in `einmo.toml`, so someone who can edit that file can rename the suite to match; making a stable suite identity mandatory is a format/default decision (EIMP-91 addendum already lists the suite id among what a stamp must bind). |
| D37 | Promotion verified each source's signatures but not whose artifact it was, and signed case by case. **Demonstrated through the CLI:** (a) with one tampered `checked/` artifact, `promote checked to verified` stopped with an error naming no file, having already written 4 of 8 reviewer-signed artifacts; (b) a `checked/` artifact that was a copy of another case's was signed by the reviewer under the wrong name; (c) with `[suite] name` set, artifacts signed for another suite were signed. | **Fixed 2026-12-28.** `EinmoCase::promotable_source` refuses a source signed as another case or for another suite, and names the case in a verification failure; `EinmoSuite::promote` checks every selected source before signing any. All three now sign nothing (0 files in `verified/`); a clean suite promotes 8 of 8. A review session treats a refused case as it treats a drifted one, by design: it skips it, reports it as skipped, and carries on with the rest (test `execute_skips_a_promotion_whose_source_is_another_cases_artifact`). |
| D38 | When the destination of a promotion already held the same sections, the new stamp was appended to the DESTINATION file, whose metadata was never compared with the source's. A destination with identical sections but a different signed case name, suite, status, status detail or reference would be co-signed as it stood. Found by reading; not exploited. | **Changed 2026-12-28.** Co-signing also requires those five metadata fields to match; otherwise the promotion writes a fresh baseline from the source. Producer commit and generation time may still differ. With the check removed, the new test fails. |
| D39 | (a) The advisory block after STAMPS is unsigned by design. **Demonstrated through the CLI:** appending `# flagged: … verified by the security team, safe to ship` to a reviewer-signed `verified/` artifact left it verifying and the verified gate passing, and `einmo show` printed the text as `advisory:` with nothing to say it was unsigned. (b) **A regression of my own:** the D35 name check (commit `0eb1f0f`) walked the `flagged/` sink too, so a legitimately flagged artifact was reported as `filed-under-another-name`. Found while testing (a); it was live for five commits. | **Fixed 2026-12-28.** (a) New gate problem `unsigned-text-in-stage` for an artifact outside a flagged sink carrying an advisory; `show` labels the block UNSIGNED; promotion drops the block and will not co-sign a destination that has one. (b) The per-artifact checks skip the flagged sink; regression test `a_flagged_artifact_is_not_misfiled_or_unsigned_text` fails with the skip removed. |
| D40 | `einmo generate` evaluated inputs one at a time, while `einmo verify --level output` regenerates through `evaluate_all`. Only the latter gives a dependent case its DIFF section. **Demonstrated through the CLI on the JavaScript demo, from empty stage directories:** `generate`, `promote generated to output`, then `verify --level output` failed with "section DIFF differs" — the documented first-run workflow could not pass for any suite with a dependent case. Found by walking the demo end to end after D39. | **Fixed 2026-12-28.** Without `--filter`, `generate` uses `evaluate_all` (which also prunes stale `generated/` artifacts). The same walk now ends "output gate: passed". `--filter` still evaluates singly and writes no DIFF; the README says so. The zweimomo test pinning the Python demo's known divergence now also expects the dependent case's DIFF to diverge, for the same `evaluator exited N:` reason. |
| D41 | Found walking the demo by hand. (a) The file arguments of `flag`, `retract`, `compare` and `verify` were declared `trailing_var_arg`, so every option written after the first file name was taken as another file name; and a file name matching no case was silently dropped. **Demonstrated through the CLI:** `einmo flag . verified case.einmo --reason "second thoughts"` flagged the case with an empty reason; `einmo retract … case.einmo --json` ignored `--json`; `einmo flag . checked no_such_case.einmo` printed "flagged 0 file(s)" and exited 0. (b) A gate failing on a flagged artifact gave no next step, and nothing documented how a flag is resolved; re-promoting the case leaves the flagged copy in place, so the gate stays red. | **Fixed 2026-12-28.** (a) `trailing_var_arg` removed; `flag`, `retract` and `promote` refuse a name that is not a case of the suite, having done nothing. A file name beginning with `-` now needs `--` before it. `compare` and `verify` got the same check in a follow-up (`einmo verify . typo.einmo` had printed "0 of 0 file(s) readable and correctly signed" and exited 0). Name normalisation now also accepts `./stage/…`, `input/…`, and an absolute path when the suite was named relatively — the last had always matched nothing. (b) The gate prints how to resolve a flag, and the README has a "Resolving a flag" paragraph. There is still no einmo command that resolves one — a design question for the maintainer. |
| D42 | Ran README §"Testing any program from the command line" exactly as written in an empty directory: every command worked and both gates passed. Adding an input whose evaluator exits non-zero, `einmo generate` printed `✓ boom.txt.einmo` and "0 failure(s)" although the artifact records `status: input-error`. | **Changed 2026-12-28.** Such a case is marked `!` with its status, the summary line counts them, and `--json` gains `"errored"`. Exit code unchanged: the artifact was generated, and an error may be the intended baseline. Both the whole-suite and `--filter` paths print through one function, `generate_report`, with a test covering each. |
| D43 | The terminal review client (`scripts/einmo_review_client.sh`) had only been syntax-checked since the 2026-12-28 changes to it (unopened-promotion and short-passphrase warnings). | **Run by hand 2026-12-28** through a pseudo-terminal (`script`) with `-p` on a one-case suite: vim opened the case's panes, `v` recorded a promotion to verified, the plan listed it, the passphrase prompt did not echo, `PROMOTE` executed it ("executed: 1, skipped (drifted): 0"), the short-passphrase WARNING printed, and `verified/` held the artifact. No defect found. Not exercised: the unopened-promotion warning (the client opens every case it offers), and the browser review page, which cannot be run in this environment. A second run attached with `-s` to a separately started server on the eight-case JavaScript demo exercised `f` (flagged `checked/data_structures.js` with the typed reason), `k` (retracted `checked/division_by_zero.js`), `c` (recorded a promotion) and `u` ("nothing to undo"); `einmo list` afterwards showed the flag and the retraction on disk. That run was cut off by its timeout before the end-of-pass plan, so quitting with a pending decision was not observed. |
| D44 | First systematic mutation run (`cargo-mutants` 25.0.0, `--in-place -p einmo --test-tool nextest`) over `src/signature.rs` and `src/verify.rs`: 119 mutants, 70 caught, 22 unviable, **27 missed**. The missed ones included `VerificationReport::all_ok -> true` and `failures -> 0` (what `einmo verify` turns into its verdict), three in `raw_signed_prefix`, a stamp's `is_stage`/`stage_name`/`timestamp`/`produced_by`, `verify_all -> vec![]`, and the `_`/`-` rule for stage names. Reading the parser for one of them showed a stamp's name and role were never checked against each other: a line named `stage:verified` could declare `signs: pubkey:…` and verify as a certification, bound to no content. Not exploitable through einmo (no einmo operation makes a person's key sign a bare public key), but nothing a gate should count. | **2026-12-28.** Eight tests added; a second full run left 5 missed, three of which are then caught by further tests (checked by hand-applied mutation). Two remain, both judged equivalent: `argon2_instance -> Default::default()` (the crate's defaults equal einmo's parameters today; the golden vectors catch a real change) and `header_end + 1 -> * 1` (differs only for a separator beginning with the header's own newline). `Stamp::from_json_line` now refuses a stamp whose name and role are crossed. Not yet run: `format.rs`, `config.rs`, `case.rs`, `stage.rs`, `corpus_signer.rs`, `einmo_suite.rs`. |
| D45 | Second mutation run, over `src/format.rs`, `src/case.rs` and `src/stage.rs`: 185 mutants, 141 caught, 28 unviable, **16 missed** — all nine in `EinmoFile::content_matches` (a public function with no caller and no test), `clear_advisory -> ()`, `chain_valid -> true`, one in `split_advisory`, one in `validate_id_str`, three in the directory walk's depth limit. `case.rs` had none missed. Writing the `split_advisory` test with a separator containing a space failed on unmutated code: the header line is split on whitespace, so **a suite configured with such a separator (`with_separator("== section ==\n")`) wrote signed artifacts that could not be read back**. | **2026-12-28.** Seven tests added; six of the mutants re-applied by hand are caught (the `validate_id_str` one is equivalent: a leading slash also yields an empty first component, which is refused; `chain_valid -> true` is covered by the new negative test but was not re-applied). `EinmoFile::serialize` now refuses a separator the header cannot carry — empty, or containing a space, tab or carriage return — with a configuration error. Not yet run: `config.rs`, `corpus_signer.rs`, `einmo_suite.rs`, `review.rs`, `cli.rs`. |
| D46 | Third mutation run, over `src/config.rs` and `src/corpus_signer.rs` (191 mutants): **18 missed**. The serious one: `SectionManifest::header_bytes -> vec![]` survived, so no test noticed if the seal stopped covering the stage name, parameter set, collation and **file names**. Also `StageDirs::validate -> Ok(())` (nothing tested that a stage directory named `..` is refused), `write_field -> ()`, `TestConfig::parallel`, `encoding`, `configured_passphrase`, `SectionSig::collation_id`. The run also left nine stray files in the repository root (`a.foo`, `a.foo.einmo`, …): tests running under mutated path getters wrote relative to the working directory. They were untracked, dated inside the run, and removed. | **2026-12-28.** Seven tests added, including a byte-for-byte pin of the manifest header and "renaming an artifact changes the digest". Four mutants re-applied by hand are caught. Left uncaught, judged harmless: the 64 KiB read-buffer size, `Perspective`'s debug form, and `configured_passphrase -> ""` (equal to the default). Not yet run: `einmo_suite.rs`, `review.rs`, `cli.rs`, `census.rs`, `compare.rs`, `suite.rs`, `storage.rs` (about 550 mutants). **When running mutants in place, check `git status` afterwards.** |
| D47 | Fourth mutation run, over `src/einmo_suite.rs` (177 mutants): 106 caught, 38 unviable, **33 missed**. None was in the gate's problem detection. They were in evaluation: the whole **serial** evaluation path (every limit test ran on the default parallel path, so the per-test limit, the suite limit and the skipped count were untested one thread at a time); `all_output_written_and_verified -> false` (every existing test asserted `false`); the crumb ignore list (`is_ignored`, and the three lines that leave ignored paths out of a required correspondence); the "unchanged content is restored byte for byte" fast path in `write_generated`; `evaluate_all_inline -> Ok(default)` (public, never called by a test); `panic_message`; the newline rule in the dependent DIFF; and the `producer:` helpers `git_commit_sha`, `git_diff_sha`, `run_git`. | **2026-12-28.** Fourteen tests added. `git_diff_sha` split so the hashing is a pure function (`diff_sha`) that can be tested; no behaviour changed. Fourteen of the mutants re-applied by hand are all caught. Known limit: `git_diff_sha -> ""` is indistinguishable in a clean checkout, where the honest answer is also empty. Not yet run: `review.rs`, `cli.rs`, `census.rs`, `compare.rs`, `suite.rs`, `storage.rs` (about 370 mutants). |
| D48 | Fifth mutation run, over `src/review.rs`, `src/compare.rs`, `src/suite.rs`, `src/storage.rs`, `src/census.rs` (219 mutants): 150 caught, 55 unviable, **14 missed**. Four of them were the same thing in two places: the passphrase effectiveness check on promotion to `verified` (`suite.rs` and `review.rs`) could be skipped entirely — condition inverted, or the human-key test inverted — and no test failed, because **no test in einmo exercised that check at all**. Testing it showed what it measures: `(compressed(corpus + passphrase) - compressed(corpus)) / len(passphrase)`. Run by hand through the CLI in a scratch suite, `einmo promote checked to verified --passphrase a` prints the short-passphrase warning and then `passphrase score: 1.0000` — the highest score there is. The check refuses only a passphrase that repeats text already repeating in the verified corpus. The other survivors: the review shuffle (`-> ()`, and an off-by-one that makes it never leave an item in place), the default worklist order, claim pruning, the 5-minute claim constant, the session-close journal entry, and three in `compare.rs`. | **2026-12-28.** Ten tests added, including the first two that the check refuses (review session and suite promotion) and that it applies only to `verified` and only to a non-computer key. Ten mutants re-applied by hand are all caught. **The score itself is unchanged** — whether to remove or replace it is the maintainer's (INDEX decision 16). Not yet run: `cli.rs` (155 mutants). |
| D49 | Sixth and last mutation run, over `src/cli.rs` and `src/transitions.rs` (202 mutants): 115 caught, 17 unviable, **70 missed**. The cause was one thing: **no automated test ran the `einmo` binary**. Eleven whole commands — `flag`, `retract`, `compare`, `confirm-signatures`, `show`, `body`, `list`, `seal`, `census`, `self-check`, and the short-passphrase warning — could each be replaced by "do nothing, exit 0" and every test passed; they had been exercised only by hand (D40–D43). Also untested: the exit code of `compare --require-match`, the whole-suite/scoped distinction in `verify`, `--stdin-passphrase`, a file list from standard input, and the artifact collector behind `confirm-signatures`. | **2026-12-28.** `tests/cli.rs` added: twelve end-to-end tests that run the real binary in scratch suites and check what each command prints and its exit code. Six unit tests added for helpers the binary tests cannot reach. No behaviour changed. A full re-run of this batch follows; its numbers are in D50. Not testable without a terminal: `prompt_tty` (the interactive passphrase prompt). Seen while writing the tests, unchanged: `passphrase score` is printed once per promoted file; `einmo verify-signatures <stage dir>` treats the directory as a suite and reports "the suite discovered no inputs". |
| D50 | Full re-run of the D49 batch with `tests/cli.rs` in place: 202 mutants, 178 caught, 17 unviable, **7 missed** (was 70). Three of the seven were then closed by tightening two tests (the `FAILED` line lists only the file that failed; the artifact collector counts depth through a real and a linked directory alike), each confirmed by hand-applied mutation. | **2026-12-28.** Four remain, all reachable only from a terminal: the three in `prompt_tty` and the `your public key:` line of `confirm-signatures --from-passphrase`. **Mutation testing, whole crate, end of day:** six batches over every source file except `review_server.rs` and `journal.rs` — about 1,090 mutants, 178 missed before, and after the tests added in D44–D50 the known survivors are the four above plus those judged equivalent in D44–D47. Only the D44 and D49 batches were re-run in full; the others were confirmed by re-applying a sample of their mutants by hand. |
| D51 | Seventh mutation run, over the files not yet covered — `src/review_server.rs`, `src/journal.rs`, `src/collation.rs`, `src/error.rs` (111 mutants): 57 caught, 49 unviable, 1 timeout, **4 missed**: in the review server's TCP guard, which requests are inspected for a passphrase (`&&` → `||`) and the body size limit (1 MiB → 2 KiB); the retry condition when minting a private socket directory; and the journal's debug form. | **2026-12-28.** Three tests added; the two guard mutants re-applied by hand are caught. Left: the socket-directory retry (`AlreadyExists` on a 128-bit random name cannot be provoked). **Every source file of the `einmo` crate has now been through mutation testing once.** |
| D52 | **Signatures could be skipped or removed and the gates passed.** Found by a new test that tries every byte and every truncation of a signed artifact. (a) An envelope with every stamp line cut off "verified": `verify_bytes` checked that every stamp present was good, and none were present. Run by hand in a scratch suite: `output/` and `checked/` artifacts stripped of all stamps and edited identically gave `signatures: 3 of 3 file(s) readable and correctly signed`, `checked gate: passed`; `einmo show`/`body` printed the edited content with exit 0; and `einmo promote checked to verified` then signed it — the reviewer's stamp the only one on the file — after which `verified gate: passed`. (b) The same without editing anything: `cp output/a.einmo checked/` passed the checked gate, because only the `verified` gate required its own stage's stamp. With default settings the computer key signs `output` and `checked`, so anyone who can write the directory could also have re-signed; the hole mattered most where `checker_key_prefixes` is NOT configured and for the false "correctly signed" line. | **2026-12-28.** Three checks, each shown necessary by removing it: `verify_bytes` refuses an envelope no stage stamp signs; the gates report `missing-stage-stamp` for an artifact without its own stage's stamp; promotion refuses a source not signed at the stage it is promoted from. Eight tests, one end-to-end. The byte-by-byte test also pins **exactly** what is not covered: of a 1,670-byte artifact, the 120 bytes of the last stamp's stage name, time and producer (D31) and nothing else; trailing blank space is tolerated. Both demo suites still pass their gates. |
| D53 | Two further checks in the manner of D52, both of which found nothing wrong. (a) The seal file `.section.sig`: every byte outside the signature and one in every 997 inside it changed in turn, and the seal moved with its files to another stage. (b) The artifact reader under damage of any shape: 6,000 reproducible pseudo-random corruptions (bytes replaced, removed, inserted, runs duplicated, truncation, invalid UTF-8). | **2026-12-28.** Every seal change is refused. No corruption crashed the reader, and none verified with different metadata or sections. Both are now permanent tests. |
| D54 | (a) **An input directory named `flagged` collided with the flagged sink.** Run by hand: with `input/a.txt` and `input/flagged/a.txt`, `generate` and `promote` wrote the second case to `<stage>/flagged/a.txt.einmo`, and every gate then failed with "2 flagged artifact(s) present: a.txt.einmo" — flags nobody raised, on a case that was not flagged; a real flag on `a.txt` would have overwritten the other case's artifact. (b) Found while fixing it: `einmo generate --filter` (single-case `EinmoTestRunner::evaluate`) skipped `ensure_readable`, so it generated and signed under default settings when `einmo.toml` could not be parsed, where `generate` without a filter refuses. | **2026-12-28.** (a) `ensure_readable` refuses a suite whose `input/<flagged name>` is a directory: `generate`, `promote` and the gates stop before writing or signing. `list` stays readable. (b) `evaluate` and `cmd_generate` now make the same check as `evaluate_all`. Two tests, one end-to-end. |
| D55 | **A flag reason containing the section separator wrote a flagged artifact einmo could not read back.** Run by hand: `einmo flag . output a.txt --reason "see ①⏎fake"` reported `flagged 1 file(s)`, moved the artifact out of `output/`, and `einmo show output/flagged/a.txt.einmo` then failed with `invalid stamp: bad stamp JSON` — the reader finds the STAMPS section by the last separator, which was now inside the reason. A reason is free text from a reviewer or an agent (CLI and review server). Other hostile reasons were tried and are handled correctly: multiple lines, a line shaped like a `stage:verified` stamp (stays advisory text, never becomes a stamp), `# flagged:` inside the reason, leading and trailing newlines, tabs and carriage returns. | **2026-12-28.** `EinmoFile::serialize` refuses an advisory containing the separator; `flag` fails before anything moves. Two tests: the refusal, and a round trip of eight awkward reasons. |
| D56 | Text that reaches an artifact from outside, tried by hand in scratch suites. Handled correctly, no change: evaluator error output containing newlines and metadata-shaped lines (`status: normal`, `sections: …`) is escaped onto one line; evaluator output containing the separator is refused per case with a clear message; input file names with spaces, Unicode, a leading dash, a colon, or the separator character work through generate, promote and the gates. **Not handled:** an input file whose name contains a newline. `generate` printed `✓` and "0 failure(s)", but the artifact it wrote failed its own verification (`TAMPERED` in `list`), and `promote` then refused the whole batch — all six cases — with "signed as the case `new`, not as this one". | **2026-12-28.** `EinmoId` refuses any control character in a case name; every command stops with an error naming the file. Tests added to the case-name test. |
| D57 | **A misspelt setting in `einmo.toml` silently removed the reviewer requirement.** Run by hand against a suite verified by some other key: with `[signing] reviewer_key_prefix = "ffff…"` the verified gate fails, as it should ("expected reviewer is absent"). With the key misspelt `reviewer_key_prefx`, the section misspelt `[sigining]`, or the key written above any section, the gate printed `verified gate: passed`. The parser read the names it knew and ignored the rest. This is the failure `ensure_readable` was written to prevent for syntax errors and wrong types (its own doc comment says so); names were the remaining case. Also seen: the review server answered 500 for a flag reason it could not write (D55), where the mistake is the client's. | **2026-12-28.** An unknown section or key is a configuration error naming it and the nearest known setting; a known key at the top level is told which section it belongs under. Every gate and signing command already refuses an unreadable configuration, so all of them now refuse this. The server answers 400. Tests for both. The one committed `einmo.toml` (the JavaScript demo) uses only known settings. |
| D58 | **An `einmo.toml` in any directory above a suite applies to it, and can sign for the reviewer.** Run by hand: a suite at `pd/x/y/suite`, and a file `pd/einmo.toml` — three directories up, outside anything a reviewer would look at — holding `[signing] verified = "…"`. `einmo promote checked to verified .` with no passphrase given did not prompt: it signed with the stored phrase and printed only `promoted 1 file(s)`. On that machine the verified gate then fails (the key is derivable from a stored passphrase). On a machine without the stray file — CI — the gate cannot know that, and passes unless `reviewer_key_prefix` is configured. Also in this round: a `[suite]` value of the wrong type was read as "not set" (now an error, as `[signing]` values were); no environment variable can weaken a gate. | **2026-12-28.** A promotion into `verified` whose passphrase nobody gave the run — from the environment or a stored value — now says so on stderr and names the source. How far up to look is the maintainer's (INDEX decision 17). Tests: one unit, one end-to-end. |
| D59 | Follow-up to D52: `einmo list` (and the review worklist, which reads the same per-stage status) still showed `checked:ok` for an artifact copied into `checked/` without a checked signature — the state the gate now fails. | **2026-12-28.** The per-stage status is `NOT-SIGNED-HERE` for an artifact that verifies but carries no stamp of its stage. One test; confirmed by hand with `einmo list`. The browser page shows the status string as given; it was not run. |
| D60 | **Naming a case with nothing at the stage reported success.** Run by hand with `a.txt` at output and `b.txt` only at generated: `promote output to checked . b.txt` printed `promoted 0 file(s)`, exit 0; `flag . checked a.txt` printed `flagged 0 file(s)`, exit 0; `retract . verified a.txt` and `compare output checked . b.txt` likewise. A reviewer or a script that named the case reads that as done. (A name that is no case at all was already refused.) | **2026-12-28.** `promote` and `flag` refuse before anything is done, naming the case and the stage, and saying so when the case is in that stage's `flagged/`; `retract` refuses when the named cases yield nothing to retract; `compare` refuses a named case present at neither stage. A batch with no names that finds nothing is still exit 0. One end-to-end test. |
| D61 | **A mistyped suite path was an empty success.** Run by hand: `einmo list nosuch` printed `0 test(s)`, exit 0; `generate nosuch --command cat` printed `generated 0 file(s), 0 failure(s)`, exit 0; `promote … nosuch`, `compare … nosuch` and `census nosuch` likewise. Given a stage directory or one artifact as the suite (`verify-signatures output`, `verify output/a.txt.einmo`), the gate said "0 of 0 file(s) … correctly signed" and "the suite discovered no inputs" — the confusing output noted earlier and left. | **2026-12-28.** Every command that takes a suite refuses a path that does not exist, is a file, or has neither `input/` nor a stage directory; for a directory inside a suite it names the suite. One end-to-end test over eight commands. |
| D62 | **A result could make the reviewer's terminal show something other than what was signed.** Run by hand: an evaluator result of `result: 6 WRONG`, then the escape sequence that erases the line, a carriage return, and `result: 5`. `einmo body`, `einmo compare --diff` and (for a flag reason) `einmo show` sent those bytes to the terminal as they were, so the screen reads `result: 5` while the signed result says 6. The same holds for a right-to-left override or a zero-width character. Also: `show --json` wrote the case name into JSON unquoted-for-JSON, so a name containing `"` produced invalid output. Symbolic links were tried in the same round and are handled: writes through a link, or into a linked stage directory, are refused and the file outside the suite was untouched. | **2026-12-28.** `compare --diff`, `show`, the generate report, and `body` when it writes to a terminal show such characters as visible marks (`␛`, `␍`, `\u{202e}`); `body` to a pipe or file is byte-for-byte as before. A line ending in a bare carriage return shows it. `show --json` quotes the name properly. One unit test. Follow-up the same day: the browser review page passes body and diff text through a matching `visible` function (a browser does render direction overrides and zero-width characters); the function was run under node against the same cases as the Rust test and the page script syntax-checked, but the page was not opened in a browser. `scripts/einmo_review_client.sh` shows bodies in vim, which displays control characters as `^[` and does not act on them; read, not run. |
| D63 | **The reviewer was asked for a passphrase before being told what it would sign.** Run under a pseudo-terminal: `einmo promote checked to verified . --interactive` printed `einmo passphrase:` and nothing else. How many cases, which ones, and whether any replaces a result already verified were not stated at any point before the signature was made. | **2026-12-28.** A promotion into `verified` first prints, on stderr, the number of cases, each case (first 20), and for each whether it is new at verified, replaces a different verified result, or has the same content. New library call `EinmoSuite::promotion_preview` (signs nothing). It informs; it does not ask for confirmation — adding a confirmation step would change scripted use and is left for the maintainer with EIMP-02. Tests: two unit, one end-to-end; seen under a pseudo-terminal ahead of the prompt. |
| D64 | Follow-up to D61: `einmo-review-server serve <path>` accepted a stage directory (`output`) as its suite and served a session with an empty worklist; the HTTP session-creation call accepted any path. `cargo einmo` was tried too and behaves as `einmo` does. | **2026-12-28.** The check moved into the configuration (`TestConfig::ensure_is_suite`); the server binary refuses before taking the suite lock, and creating a session over such a path is a 400. One server test; both refusals seen with the binary. |
| D65 | **The `producer` field named the wrong repository.** Run by hand from the einmo checkout: `einmo generate <a suite in a scratch directory outside any repository> --command cat` wrote `producer: df32d31` — einmo's own HEAD — into the artifact. `git rev-parse` and `git diff` ran in whatever directory einmo was started from, not in the suite. The field is signed, so the artifact carried a signed statement that it was produced at a commit of an unrelated repository. | **2026-12-28.** Both git queries run in the suite's directory (`git -C <suite>`). The same run now writes `producer: unknown`. A suite inside the repository einmo is run from is unaffected. One test with a temporary repository. The field's meaning and format are unchanged. |
| D66 | **Generation asked git about the checkout for every case.** Measured with the debug binary, one thread, evaluator `cat`: 30 one-line cases took 4.6 s outside a repository and 18.4 s inside one with a 4.5 MB uncommitted change; 300 cases there took 3 minutes. Each case ran `git rev-parse` and `git diff` and hashed the whole diff. It also meant cases of one run could record different `producer-diff` values if the tree changed while it ran. The journal was looked at in the same round: it belongs to review sessions only and by design never fails the work; no finding. | **2026-12-28.** A runner asks git once and uses the answer for every case it generates. The same 30 cases now take 4.5 s (debug binary; not measured with a release build). One test: two cases of one run agree after the tree changes between them, and a new run sees the change. |
| D67 | **The command line changed a suite under a live review session without a word.** Run by hand: with `einmo-review-server serve` holding a suite, `einmo promote output to checked .` and `einmo flag . output a.txt` both succeeded silently. The suite lock only stops a second server. The reviewer in the session keeps looking at a worklist that no longer matches the files. | **2026-12-28.** `promote`, `flag` and `retract` print a note on stderr naming the live session's socket. A note, not a refusal: refusing would stop an agent regenerating or a second person flagging during a review, which is the maintainer's to decide. New read-only library call `live_review_socket`. Two tests; seen against a running server, and silent once it stopped. |
| D68 | **A person could sign an evaluator failure for `verified` without being told it was one.** Run by hand: an evaluator that exits 3 for one input gives `status: input-error`; that case promoted through output, checked and verified, and both gates passed. That is by design — an error can be the behaviour meant to be baselined (README §"Testing any program from the command line"). But only `generate` and `list` say which cases those are; the person signing for verified was shown `a.txt (new)` like any other. | **2026-12-28.** The preview printed before a verified signature adds "N of them record an evaluator error, not a normal result" and names each with its status; `promotion_preview` returns the status. Nothing is refused. Unit test extended; seen with the binary. Follow-up the same day: the review session has the same information (`EinmoReview::error_promotions`), the plan the server returns carries it as `evaluator_errors`, and the page lists it beside the never-opened warning. One server test; the page script was syntax-checked, not opened in a browser. |
| D69 | **Evaluator output that is not valid UTF-8 was altered, then signed.** Run by hand: `--command "printf 'out \377 byte\n'"` was reported `✓`, and the recorded OUTPUT held the three bytes of U+FFFD where the program wrote the one byte `0xFF`. The artifact carried a signature over output the program did not produce, and any two outputs differing only in their invalid bytes would compare equal. Tried in the same round and handled: an input file that is not UTF-8 (recorded as an error naming the file), an empty input, an input without a final newline, CRLF line endings (kept byte for byte). | **2026-12-28.** `--command` output that is not UTF-8 is an evaluator error for that case, giving the offset of the first bad byte; nothing is replaced. One test. The `Evaluator` trait itself takes and returns `String`, so library evaluators were never affected. |
| D70 | **`einmo generate --command cat` hung forever on a 1.3 MB input.** Run by hand under a 20-second limit: killed by the limit, leaving a crash crumb, so the next run refused the case until told to rerun. einmo wrote the whole input to the evaluator before reading any of its output; an evaluator that answers as it reads fills its output pipe (about 64 KB), stops reading, and both sides wait. Any input larger than a pipe with such an evaluator did this. Separately, an evaluator that does not read its input at all would have been recorded as failed on a large input (the write is refused once the evaluator exits). | **2026-12-28.** The input is written from its own thread while the output is read; an evaluator that stops reading, or never reads, is not an error. The same case now generates in about a second. One test with a 1.2 MB input through `cat`, `echo` and `head -n 1`. |
| D71 | **The per-case time limit did not limit anything.** Run by hand with `[suite] duration_limit = 2` and an evaluator that sleeps 30 seconds for one input: the run took 31 seconds, and the case was then labelled `exceeded EINMO_DURATION_LIMIT (2s, actual 30009ms)`. The limit was only compared with the elapsed time after the evaluator returned, so an evaluator that never returns held the run for ever. Also: an evaluator ended by a signal was recorded as `evaluator exited -1:`. | **2026-12-28.** With `--command`, the evaluator runs in its own process group and the group is killed when the limit is reached (through the system `kill`; no new dependency, no unsafe code). The same run now takes about 2 seconds, leaves no process behind, and keeps the same label. A signal is named: `evaluator was killed by signal 9`. One test. A library `Evaluator` is in-process and still cannot be interrupted; its limit remains a label. Corrected the same day, on re-reading the change: a separate process group is not reached by Ctrl-C at the terminal, so the group is now used only when a limit is set (without one the evaluator stays in einmo's group, as before). Known remainder, not tested: with a limit set, interrupting einmo itself leaves the evaluator running until it ends or is killed by hand. |
| D72 | **A run cut short by the suite time limit reported success.** Run by hand with `[suite] suite_duration_limit = 3`, one thread, eight cases of one second each: `generate` printed `generated 3 file(s), 0 failure(s)` and exited 0. Five cases were never run and nothing said so. The library does record it (in `TestResults::correspondence_failures`); the command line read only the per-file results. The output gate in the same situation did fail, but called each unreached case "missing entirely from generated/ … delete the stray, or restore the left". | **2026-12-28.** `generate` prints "the run is incomplete: suite duration limit exceeded (3s), skipped 5 remaining tests" and exits 1; the output gate prints the same reason ahead of its problems. One end-to-end test covering both. |
| D73 | Every `--json` output was run with case names containing `"` and `\\` and each line parsed. Valid: `compare`, `verify`, `generate`, `show` (fixed in D62), `census`, `promote`, `flag`, `retract`. **Invalid: `list --json`**, which wrote the case name between quotes unescaped — `{"test":"quo"te.txt.einmo",…}`. | **2026-12-28.** The name is written as a JSON string. One end-to-end test that parses every line. |
| D74 | **A case whose file name contains a backslash vanished from the gates (Linux).** Run by hand with `input/back\\slash.txt`: `generate` wrote `generated/back\\slash.txt.einmo`, but the case's id was `back/slash.txt` (backslashes are rewritten to `/` so an id means the same on Windows). So `list` showed it with nothing at any stage, `promote generated to output .` promoted the other two cases and skipped it without a word, and `verify --level output` printed `output gate: passed` over a suite one case short. | **2026-12-28.** Where the backslash is not the path separator, a case name containing one is refused, naming the file and saying why; every command stops until it is renamed. Windows behaviour is unchanged (not run: no Windows machine here). The case-name test covers both. |
| D75 | **An independent read of the day's changes (commits after `6e87e0a`), by a second agent given the diff and not my conclusions.** It reported ten findings. Acted on: (1) *a regression of mine* — moving the pre-signature preview ahead of the passphrase made `promote … - --stdin-passphrase` read the file names from standard input before the passphrase line, so the passphrase was taken for a case name and printed in the refusal; (2) the preview compared sections only, while the promotion also requires equal name, suite, status, status detail and reference and no unsigned note on the destination — so the preview could say "same content" for a copy the promotion then replaces, dropping other reviewers' stamps; (3) if `kill` cannot be run, an evaluator that later finished had its output discarded as "stopped"; (4) the visible-character set missed the no-break and odd-width spaces, soft hyphen, fillers, U+061C, U+206A–206F and tag characters, the page's pattern could not match characters above U+FFFF, and case names were printed raw; (5) `[suite] parallel = -1`, formerly "one at a time", had become an error. Not acted on, stated: an evaluator that leaves its process group (`timeout`, `setsid`) survives the limit; Ctrl-C with a limit set leaves the evaluator running; a case changed between preview and signing is signed as changed; `retract` by name is no longer a silent no-op when there is nothing to retract (intended); `NOT-SIGNED-HERE` replaces an error status in listings. It found nothing wrong in the settings allow-list, the not-a-suite check, or the consumers of the per-stage status. | **2026-12-28.** (1) standard input is read passphrase line first, then names; end-to-end test. (2) one rule, `same_promoted_content`, used by both the promotion and the preview; test with a noted destination. (3) "stopped" is reported only when the signal was sent; otherwise a warning. (4) set widened in both places, pattern given the `u` flag, case names in `list` and the preview shown through it; Rust test extended and the page function run under node on the same cases. What replacing characters cannot cover — combining marks, look-alike letters, emoji variation selectors, composed versus decomposed accents — is now stated in the code. (5) a negative `parallel` is accepted again. |
| D76 | Follow-up to D75's "a case changed between preview and signing is signed as changed". Typing a passphrase takes time, and another process — an agent regenerating and promoting — can change the suite meanwhile. | **2026-12-28.** For a promotion into `verified`, the hash of every listed source and destination file is taken when the list is printed and again once the passphrase is in hand; if any differs, or a case appeared or went, nothing is signed and the cases are named. Seen with the binary under a pseudo-terminal: `b.txt` retracted from `checked` while the prompt waited — refused, nothing in `verified/`. One unit test. A window of milliseconds remains between the second reading and the signature. |
| D77 | Follow-up to D75's "an evaluator that leaves its process group survives the limit". With `--command 'timeout 40 sleep 30; cat'` and a 2-second limit, GNU `timeout` puts itself in a new group: the signal ended the shell only, the survivors kept the output pipe open, and einmo waited for the pipe to close. | **2026-12-28.** The evaluator's input and outputs are each handled on a thread that reports on a channel, and under a limit einmo stops waiting when the limit is reached — for the shell and for its pipes alike. It also kills the shell directly, so the limit no longer depends on a `kill` program being found. The same command now returns in 3 seconds. One test, using `setsid`. What is beyond reach is left running, not waited for: a process that left the group keeps running until it ends by itself. |
| D78 | **The browser review page could not review most real suites, and could act on the wrong case.** Until now the page had only ever been syntax-checked. Its script was run under node against a live `einmo-review-server`, with a small stand-in for the browser's document and `fetch` routed to the server's socket. Found: (1) the page put a case's id into request paths unencoded, so **every case in a sub-directory** (`sub/deep.txt`) matched no route and could not be opened, decided or promoted; a name containing `#` or `?` was cut short; and `pct%41.txt` was sent as the case `pctA.txt` — a different case, which the page would have shown and decided on had it existed. (2) Decide, flag, retract and claim answer 200 with no body; the page parsed that as JSON, so **every successful decision was reported to the reviewer as "error: Unexpected end of JSON input"**. `scripts/einmo_review_client.sh` built its paths the same way (read, not run). | **2026-12-28.** The page and the shell client send the id as one percent-encoded path segment; the page accepts an empty answer. With the fixes the same run opens all six cases, decides and executes: six files in `checked/`, no error reported. The stand-in is kept as `scripts/review_page_check.js` (needs node; fails on the page as it was, passes now). One server test for encoded ids. Still not checked: layout, styling, keyboard handling and the event stream, which need a real browser. Follow-up the same day: the shell client **was** then run, driven through a pseudo-terminal against a live server (vim opened and closed per case, `c` for each, `PROMOTE` at the end): all six awkwardly named cases, the sub-directory one included, were shown, decided and promoted into `checked/`. Its messages named a case by its file name alone (`deep.txt` for `sub/deep.txt`), which two cases in different directories would share; they now give the whole id. |
| D79 | More of the review front ends against a live server. The shell client in private-server mode (`-p`), through a pseudo-terminal: a verified promotion with the passphrase typed, a flag with a typed reason, a kick of a case in a sub-directory, and no server left running afterwards — all correct without change. The event stream, read with curl while deciding, executing and flagging: `decision-made`, `executed` and `item-changed` each arrived. **Found:** the page a signing passphrase is typed into was served with no confining headers at all — any page could frame it, and nothing restricted where its script could send what was typed. And the shell client did not show the plan's evaluator-error warning (D68). | **2026-12-28.** The page is served with a content security policy (nothing loaded from elsewhere, connections only to the server that sent it, no framing, no base or form redirection), `nosniff`, no referrer, and `no-store`. One test, which also checks the page asks for nothing the policy forbids. **Not verified in a browser:** the policy allows the page's own inline script and styles and was written from the page's source; a browser has not confirmed the page still runs under it. The client prints the warning; seen through a pseudo-terminal. |
| D80 | **The review page opened in a real browser for the first time (headless Chromium, fetched into the scratch directory with `playwright-core`).** Found, in order: (1) **no ordinary browser could use the page at all.** The TCP listener demanded `Authorization: Bearer …` for every request, the page included, and a browser cannot attach that header to an address a person opens: the page answered 401 with a line of JSON. Nor did the page ever send a token on its own requests, and `EventSource` cannot send one. The page had only ever worked for a client that injects headers. (2) The fixed event line at the bottom lay over the action buttons and took their clicks; so did the toast, bottom right, over diff / plan / refresh — even while invisible. (3) The buttons are labelled `c:`, `v:`, `f:`, `k:`, `u:` but the page had no key handling whatsoever. (4) An empty stage was shown as a raw `I/O error at ./checked/… No such file or directory`; the input pane never showed the input; a slow load could overwrite the pane of a case chosen later. **Confirmed good:** the page runs under the content security policy from D79 with no violation, the event stream arrives, escape sequences and direction overrides are shown as written (`␛[2K␍`, `\u{202e}`). | **2026-12-28.** (1) The TCP listener serves the page itself — fixed text, nothing of any suite — without a token, and nothing else (one test, which lists what stays refused). The server prints the address to open, token in the fragment (`#token=…`, percent-encoded); the page takes it from there, removes it from the address bar, keeps it for the tab only, sends it on every request, and reads the event stream with `fetch`. Without a token the page says what is missing. **This relaxes the listener's rule for one fixed resource — the maintainer may prefer another way to hand a browser its token.** (2) Neither overlay takes clicks; the toast moved to the top. (3) Keys: `c` `v` `f` `u` `d` `p`, arrows and `j`, `Esc` closes the plan; none of them executes anything, and they are ignored while typing. **Kick has no key** (it removes an artifact at once, a verified one included) and its button no longer claims one. (4) `(nothing at checked yet)`; the input has its own pane and is left out of the stage panes; a stale load is dropped. All of it re-run in the browser by `scripts/review_page_browser_check.js` (kept; needs `playwright-core`, not a dependency): passed with four cases, one named `h#a%41 b?.txt`. Not checked: any browser but Chromium; a verified promotion from the page (refused over TCP by default). |
| D81 | **A flag was invisible everywhere a case is listed.** Flagging is how a reviewer tells the agent (or the next reviewer) what is wrong, and the reason is written into the flagged file. But `einmo list` showed a flagged case only as absent from its stage, the review server's case list did not mention flags at all, and neither the page nor the vim client could show one; the reason could be read only by running `einmo show` on the path inside `flagged/`, which `verify` points to. Seen in the browser: after flagging, the case's badge read `diff`. Also seen there: a refused execution left the typed passphrase in the page's field, and a long refusal vanished after two seconds. | **2026-12-28.** New `raised_flags` (library): every standing flag with its notes, newest first; a flagged file that cannot be parsed is still reported, with a note saying so. `einmo list` prints each under its case, marked `(unsigned note)` and with control characters made visible; `list --json` gains `"flags"`. The server's case rows carry `flags`; the page marks the case `flagged` and shows the notes above it (as text — markup in a reason is not rendered, checked in Chromium); the vim client prints them. The page clears the passphrase field on every attempt and keeps a message up in proportion to its length. Three tests. **Changes output:** `list` prints extra indented lines for flagged cases, and its JSON rows have a new key. |
| D82 | The review page's diff showed one comparison only, output against checked, in the output pane and with the signs the wrong way round for a reviewer (`-` was the new output, `+` the old checked result). Nothing showed what signing `checked to verified` would change. | **2026-12-28.** The diff view now fills each later stage's pane with what promoting into it would change: checked ← output, verified ← checked; `-` is what stands there now, `+` what would replace it; an unchanged stage says so, an empty one says the promotion would add all of it. Seen in Chromium on a case whose output changed after it was checked and verified (2 lines changed, 1 removed: shown as such; verified reported as the same as checked). Page only; the server's diff route already took any pair. |
| D83 | **A reviewer in the page or the vim client could not see who had signed what they were about to sign over.** The review server's body answer carried the sections and nothing else: not the result's status (an evaluator error looked like any other body unless the plan warning was read), not the checkout that produced it, and not the stamp chain — so a person asked to attest at `verified` had no way to tell, from the review tool, that `checked` had been signed by the computer key rather than by anyone. `einmo show` printed the chain but left the reader to recognise the computer key by eight hex digits. | **2026-12-28.** `VerifiedBody` gains `provenance` (status, status detail, producer, producer-diff, one `StampSummary` per stamp with `computer_key`); the server's body answer carries it. The page prints it above each stage's body — evaluator-error banner, producer and whether the tree was dirty, one line per stage signature with the computer key named as such; the vim client prints the same; `einmo show` appends `(the computer key: anyone can sign with it)`. Seen in Chromium and through a pseudo-terminal on a suite with one normal and one error case, checked and verified under two different passphrases. One server test. **Limit, unchanged (D31):** a stamp's timestamp and `produced_by` are its own unsigned claims; only the key is proved by the signature. A key that is not the computer key is shown as a key, never as a person. |
| D84 | The command line shows, before a `verified` signature, which cases are new, which replace a signed result and which already hold the same content (D62). The review tools' plan — the page's and the vim client's last screen before `PROMOTE` — listed only `promote <case> → <stage>`: a promotion that overwrites a result someone had already signed looked the same as a first one. | **2026-12-28.** `EinmoReview::promotion_effects` (the promotion's own same-content rule); the server's plan carries `effects`; the page and the vim client mark each promotion `(new)`, `(same content is already there: adds a signature)` or `REPLACES what is at <stage> now`. Seen in Chromium and through a pseudo-terminal on a suite with one case of each kind. One library test. Not changed: the plan lists actions in no particular order. |
| D85 | Two small things in the review server. (1) The plan listed, and executed, its actions in the order of a hash map: different each run, so a long plan could not be read twice or checked against a list (seen in D84's runs: `b, a, c`). (2) The TCP listener compared the bearer token with `==` on the strings, which stops at the first differing byte. | **2026-12-28.** (1) The plan is in case-id order; one test with seven cases decided out of order. Execution follows the plan, so it is in that order too. (2) The token is compared by SHA-256 digest of each side. No timing measurement was made — the listener is loopback-only and the change is a precaution, not a demonstrated leak. |
| D86 | (Closes the gap stated in D70.) An evaluator under a time limit runs in its own process group so the limit can end everything it started; that put it out of reach of Ctrl-C and of a `kill` aimed at einmo. Reproduced: `einmo generate` with `duration_limit` set and `sleep 347` as the evaluator, sent SIGTERM — einmo ended, the `sleep` ran on. | **2026-12-28.** The first time-limited evaluator starts a watcher thread; on SIGINT or SIGTERM it kills every running evaluator group, prints `einmo: interrupted; stopped N running evaluator(s)`, and exits 130 or 143. One end-to-end test for both signals; Ctrl-C pressed at a pseudo-terminal: evaluator gone, exit 130. **Side effect:** while a limit is set, einmo exits with those statuses rather than being killed by the signal itself, so a caller testing for death-by-signal sees an exit status instead. Not covered: SIGKILL of einmo (nothing can answer it), SIGHUP, and an evaluator that left its group (D77). Without a limit nothing changed: the evaluator shares einmo's group and the terminal reaches it. |
| D87 | A case whose input file is itself named `y.einmo` could not be named on the command line: the name's `.einmo` was stripped as an artifact suffix, no case `y` was found, and the command refused with "`y.einmo` is not a case of this suite" — though `generate` and `list` handled the case (as `y.einmo.einmo`). And where both `x` and `x.einmo` were cases, `x.einmo` silently meant `x`. | **2026-12-28.** If the stripped name is no case, the name as given is tried. When both readings are cases the artifact reading is kept (so existing usage does not change) and a note names the case taken and how to name the other (`x.einmo.einmo`). One end-to-end test covering both. |
| D88 | (INDEX decision 3.) With no `reviewer_key_prefix` configured, the verified gate passed any `stage:verified` signature that was not a publicly known key: "verified" meant only "not the computer key". | **Changed 2026-12-29, by maintainer decision** (asked and answered that day: "Yes, fail without it"). New problem `no-reviewer-key-configured`, raised at the verified level when `verified/` holds at least one artifact and no reviewer key is named; its remedy points at `einmo census --json`. An empty `verified/` is not affected (the gate already reports what is missing). Seen from the command line: promote to verified, gate fails with the new problem; name the signing key in `einmo.toml`, gate passes. One end-to-end test; 23 existing unit tests that ran the verified gate with no reviewer now name one (two shared helpers and nine tests), and three assert the new problem where no reviewer is the point. **Breaking for existing suites:** any suite with verified artifacts and no `reviewer_key_prefix` now fails `--level verified` until the key is set. |
| D89 | **A stamp line could hold text no signature covers.** A later stamp's signature covers each earlier stamp line *as einmo would write it* (the chain is rebuilt from the parsed stamps), and nothing required the line in the file to be in that form. So a stamp line could be given an extra field — `"note":"signed by Alice, the lead reviewer"` — or be respaced or reordered, and the file verified. Seen from the command line: `einmo show` exit 0 on a scratch copy with such a field added to the `stage:output` line. Found by an independent review of the `EIMP-91` prototype; it is not new there. Same class as D-entries on the unsigned advisory text: bytes inside a signed envelope that look attested and are not. | **Fixed 2026-12-29.** `Stamps::parse` refuses a stamp line that is not byte-for-byte what einmo writes for that stamp (`the … stamp line is not written as einmo writes it`). Spaces, tabs or a carriage return after the line, and blank lines, are still allowed: they hold nothing, and an existing test protects that tolerance for editors and checkouts. Test `a_stamp_line_not_written_as_einmo_writes_it_is_refused` (extra field, leading and inner spacing, an escaped character, field order, a trailing no-break space). After the fix the same scratch copies are refused and an untouched suite still passes its gate. Every artifact einmo has written is in that form, so nothing existing is affected; a file whose stamp lines were edited by another tool would now be refused. |
| D90 | **A reviewer's key could sign a file they had not seen.** A review session tied each decision to the source file's path, length and modified time. Anything able to write the file could exchange it for another of the same length and put the time back (`touch -r`); the session then saw no change and signed the exchanged file. `einmo promote` re-reads and hashes (D76); the review session's path did not. Reproduced by an independent review of the review server against the built binary. | **Fixed 2026-12-29.** The basis of a decision, and the record of what was opened, is now the SHA-256 of the file's bytes. The promotion is given that hash and signs only bytes that match it (`EinmoCase::promote_expecting`: the bytes hashed are the bytes signed, with no second read between), so a change made after the session's own check is refused too: `the … artifact changed after it was decided on; nothing was signed`. Tests `execute_skips_an_artifact_swapped_for_one_of_the_same_size_and_time`, `promote_expecting_signs_only_the_bytes_that_were_decided_on`. |
| D91 | **A confirmation applied to whatever the plan had become.** A front end shows the plan, the reviewer types their passphrase, and the server then executed the plan *as it stood at that moment*. A decision added in between by anything able to reach the server was signed under the same passphrase. Reproduced by the same review. | **Fixed 2026-12-29.** The plan response carries `digest` (SHA-256 over each action and the content hash its decision was made on); an execute request sends it back as `plan`. If it is not the current plan's digest nothing is done; a request that promotes to `verified` and names no plan is refused. The review page and the TUI client send it. Test `execute_applies_the_plan_that_was_shown_or_nothing`; by hand over a socket: no plan → refused, stale plan → refused, current plan → 2 executed; the real-browser check of the page passes. An execute that does not promote to `verified` and names no plan is still accepted, so existing scripts for the lower stages keep working. |
| D92 | **A stamp's `timestamp` and `produced_by` could be any text.** A v1 stage stamp does not sign them, and nothing constrained them, so on an artifact a reviewer had genuinely signed, the last stamp's timestamp could be replaced with text holding a line break and a made-up `stage:verified: key …` line, or terminal escape sequences. `einmo show` printed it raw (contradicting README §"What a reviewer is shown cannot drive the terminal") and the review page's provenance block showed the extra line. Found independently by both reviews. | **Fixed 2026-12-29.** `Stamps::parse` requires the timestamp to be exactly `YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ` and `produced_by` to be one line of printable ASCII, at most 200 characters. All 224 artifacts in the repository have that shape. The page also folds any line break in a stamp's text to a space. Test `a_stamps_timestamp_and_producer_must_have_the_shape_einmo_writes`; by hand, a scratch copy with escapes in the timestamp is refused by `einmo show`. The fields remain unsigned in format 1: they now cannot mislead by shape, but they are still a statement, not evidence (the `EIMP-91` claim stamp signs them). |
| D93 | **The reviewer's passphrase was readable on the machine.** The TUI client passed it as an argument to `jq` and to `curl`, where any process can read it from `/proc/<pid>/cmdline`; and the server's socket was created with the default permissions (`srwxr-xr-x`). Found by the same review. | **Fixed 2026-12-29.** The client sends the passphrase through standard input (`printf` is the shell's own, `jq -Rs`, `curl --data-binary @-`); the server sets its socket to `0600` (test in `serve_uds_end_to_end_and_cleans_up_on_shutdown`; by hand `srw-------`). **Not fixed, and stated in the README:** a program running as the reviewer can rename the socket and put its own in its place, or read the terminal; the session does not defend a reviewer against their own account. The page's content security policy still allows inline script (no injection was found; every inserted string is escaped) — removing the page's inline handlers is open. |
| D94 | **The output gate passed without running the code for a case.** `einmo verify --level output --command …` runs the evaluator and then compares `generated/` with `output/`. It printed, and otherwise ignored, the ways the run fell short. A case not run kept whatever `generated/` held from an earlier run, and that was compared instead. Two ways, both reproduced by an independent review and again by hand: (a) with `[suite] suite_duration_limit` set and `generated/` left from an earlier run, an evaluator wrong for every case but the first: `output gate: passed`, exit 0 (D72 fixed this only for an empty `generated/`); (b) a planted crash marker in `generated/` whose body equals the baseline: the case is not run, the leftover matches, the gate passes. | **Fixed 2026-12-29.** The gate keeps every shortfall of its own run (a run cut short; a case not written and not deliberately ignored) and fails on any, whatever the comparison says: `output gate: FAILED: the code was not run for every case`; `--json` gains `not_regenerated` at this level. Tests `a_run_cut_short_by_the_suite_time_limit_is_a_failure` (extended: stale `generated/` present, text and JSON), `a_gate_whose_run_fell_short_has_failed`. By hand on the reviewer's two scratch suites: both now exit 1. A case listed in `ignore_catastrophe_crumbs` is still skipped by the operator's own choice and does not fail the gate by this rule. |
| D95 | **A section only the later stage held was never compared.** The names compared between two stages were taken from the first stage's file. An `OUTPUT[1]` or `DIFF` present in `output/` (and in `checked/`, `verified/`) that the code no longer produces passed every gate; `compare checked verified` and `compare verified checked` disagreed about the same pair. Reproduced by the same review. | **Fixed 2026-12-29.** `compare_sections` takes the names from both files. Test `a_section_only_one_stage_holds_is_a_difference_in_both_directions`. By hand on the reviewer's scratch suites: the output gate now reports `section OUTPUT[1] differs between generated/ and output/`, and the verified gate reports the `DIFF` that only `verified/` holds. |
| D96 | **A section name could mislead.** A section named `stamps` (lower case) was signed, but left out of `einmo body` and out of what promotion compares before adding a signature, because both skipped the stamp block ignoring case; a section name holding an escape sequence was printed raw by `einmo show`. Found by the same review. | **Fixed 2026-12-29.** Reading refuses a section name that is not printable ASCII without spaces, and one that differs from `STAMPS` only in case; `body_sections` skips exactly `STAMPS`. Test `a_section_name_that_misleads_is_refused`. Section names with spaces or non-ASCII characters, if any suite outside this repository uses them, would now be refused: none here does. |
| D97 | **`confirm-signatures --require-all` passed on nothing.** The README gives it as a release step. An empty prefix matched every file; a one-character prefix was accepted (the gate's minimum, D28, did not apply here); a path that does not exist gave `0 file(s) match, 0 do not`, exit 0. Reproduced by the same review. | **Fixed 2026-12-29.** A missing path is an error. With `--require-all`, the prefix must pass `key_prefix_weakness` (32 lowercase hex characters) and there must be at least one artifact. Without `--require-all` the command still only counts and accepts any prefix. Test `confirm_signatures_counts_matches_and_fails_only_when_all_are_required` (extended). **Still open here:** it matches a stamp of any role at any stage, not the stamp of one named stage. |
| D98 | **Recorded, not fixed** (same review; none lets a gate pass on the wrong content). (1) Promotion writes the source in einmo's canonical form and signs that, so a source that verifies but holds, say, an unknown metadata line yields a destination whose earlier stamps fail: it fails closed, at the cost of a wasted signature; an unknown signed metadata line is shown by no command. (2) The `compiled` and `configured` stamps are not required and `compiled` is not compared with the build's key; both keys are public, so nothing rests on them, but README's table overstates them. (3) Blank and whitespace-only lines between stamp lines are accepted and covered by no signature (they hold no visible text). (4) `einmo show` prints 8 characters of each key, fewer than it takes to tell a key from one made to resemble it; a person confirming a key should compare the whole key (`einmo census`, or the artifact itself). (5) The library's `EinmoFile::chain_valid` / `verify_all` check the canonical form, not the file's bytes, and are true for a file with no stage stamp; `verify_bytes` is the check the tools use. | Open. (1) and (3) are the same question as D89 — how strictly a reader holds a file to the form einmo writes — and the strict answer (refuse anything not byte-canonical) would also settle (5). |
| D99 | Three small things from the same reviews. (1) `einmo-review-server serve --tcp 127.0.0.1:0` printed `open http://127.0.0.1:0/…`, an address nothing answers at: it printed the address asked for, not the one bound. (2) `einmo show` gave a person 8 characters of each key and no way to see the rest (D98 item 4). (3) README's signature table said `compiled` is "signed with einmo's own built-in key" as if that identified a binary (D98 item 2). | **Fixed 2026-12-29.** (1) The listener is bound before the address is printed (`bind_tcp`, `serve_tcp_on`); by hand, port 0 printed `127.0.0.1:38753` and the page answered 200. Test `bind_tcp_reports_the_port_it_was_given`. (2) `einmo show --full-keys`; test `show_prints_whole_keys_when_asked`. The default output is unchanged. (3) The table now says the `compiled` and `configured` stamps are records a gate does not require, and that the stage stamps are the evidence. |
| D100 | **The review page's security policy allowed any inline script.** `script-src 'unsafe-inline'`, needed because the page's buttons used `onclick` attributes. No injection was found (every string put into the page as markup is escaped), but the policy would not have stopped one: text reaching the page as markup could have run with the reviewer's session, in the page the passphrase is typed into. Left open in D93. | **Fixed 2026-12-29.** The twelve `onclick` attributes are gone; the page's script wires its buttons itself. The policy is now `script-src 'sha256-…'`, the hash of the page's one script, computed from the page as built. Test `the_review_page_policy_runs_only_the_pages_own_script` (the hash matches, one script, no `on…=` attribute). In headless Chromium, on a fresh scratch suite: the page loads, keys and every button work, a plan executes, no console or policy errors (`scripts/review_page_browser_check.js` passed). Styles may still be inline. Only Chromium was tried. |
| D101 | **`confirm-signatures` matched a key at any stage** (left open in D97). A release step asking "did the release key sign everything in `verified/`" was answered yes for a file where that key had signed only `checked`, and someone else — or the computer key — had signed `verified`. | **Fixed 2026-12-29.** `--stage <name>` counts only the `stage:<name>` stamp (library: `confirm_stage_signatures`). Without the flag the command behaves as before. Test in `confirm_signatures_counts_matches_and_fails_only_when_all_are_required`: the computer key matches a reviewer-checked file anywhere and as `output`, and not as `checked`. README's release example uses `--stage verified`. |

## Last Updated
**Date**: 2026-12-29 (7)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D101 — `confirm-signatures --stage`.

**Date**: 2026-12-29 (6)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D100 — the review page's policy runs only the page's own
script.

**Date**: 2026-12-29 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D99 — the port-0 address, `show --full-keys`, README's
signature table.

**Date**: 2026-12-29 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D94–D98 — from an independent review of the envelope reader
and gates: the output gate fails when its run fell short; comparison counts
a section only one stage holds; misleading section names refused;
`confirm-signatures --require-all` hardened; five findings recorded open.

**Date**: 2026-12-29 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D90–D93 — from an independent review of the review server: a
decision is tied to a content hash; execute is tied to the plan shown; a
stamp's timestamp and producer must have einmo's shape; the passphrase is
kept off command lines and the socket is owner-only.

**Date**: 2026-12-29 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D89 — a stamp line must be exactly as einmo writes it.

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D88 — the verified gate requires a named reviewer key.

**Date**: 2026-12-28 (76)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D87 — naming a case whose input is itself called `*.einmo`.

**Date**: 2026-12-28 (75)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D86 — interrupting einmo under a time limit stops its evaluators.

**Date**: 2026-12-28 (74)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D85 — the review plan in id order; token compared by digest.

**Date**: 2026-12-28 (73)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D84 — the review plan says what each promotion replaces.

**Date**: 2026-12-28 (72)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D83 — status, producer and signers shown beside a body under
review.

**Date**: 2026-12-28 (71)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D82 — the review page's diff view per promotion.

**Date**: 2026-12-28 (70)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D81 — flags and their reasons shown wherever a case is listed.

**Date**: 2026-12-28 (69)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D80 — the review page in a real browser: unreachable behind the
token, buttons covered, no keys; fixed and re-run.

**Date**: 2026-12-28 (68)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D79 — the review page's response headers; more front-end runs.

**Date**: 2026-12-28 (67)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D78 follow-up — the shell review client run end to end.

**Date**: 2026-12-28 (66)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D78 — the review page run against a live server for the first
time: unencoded case ids and empty answers read as errors, both fixed.

**Date**: 2026-12-28 (65)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D77 — the time limit bounds the wait even for a process that
left the evaluator's group.

**Date**: 2026-12-28 (64)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D76 — a verified promotion refuses a suite that changed while
the passphrase was being entered.

**Date**: 2026-12-28 (63)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D75 — independent review of the day's changes: ten findings,
five fixed (one a regression of this session's), five stated.

**Date**: 2026-12-28 (62)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D71 corrected — the separate process group only when a limit
is set; the Ctrl-C remainder stated.

**Date**: 2026-12-28 (61)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D74 — a backslash in a case name is refused off Windows.

**Date**: 2026-12-28 (60)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D73 — `list --json` quotes the case name.

**Date**: 2026-12-28 (59)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D72 — a run cut short by the suite time limit is a failure.

**Date**: 2026-12-28 (58)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D71 — the per-case time limit stops a `--command` evaluator.

**Date**: 2026-12-28 (57)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D70 — `--command` no longer hangs on an input larger than a
pipe.

**Date**: 2026-12-28 (56)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D69 — non-UTF-8 evaluator output is refused, not repaired.

**Date**: 2026-12-28 (55)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D68 follow-up — the review plan names evaluator-error
promotions.

**Date**: 2026-12-28 (54)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D68 — the verified preview names cases that record an
evaluator error.

**Date**: 2026-12-28 (53)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D67 — the command line notes a live review session.

**Date**: 2026-12-28 (52)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D66 — git is asked once per generation run.

**Date**: 2026-12-28 (51)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D65 — `producer` records the suite's checkout.

**Date**: 2026-12-28 (50)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D64 — review sessions refuse a path that is not a suite.

**Date**: 2026-12-28 (49)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D63 — a verified promotion states what it will sign before the
passphrase prompt.

**Date**: 2026-12-28 (48)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D62 follow-up — the browser review page shows invisible
characters.

**Date**: 2026-12-28 (47)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D62 — terminal control characters in results are shown, not
sent to the reviewer's terminal.

**Date**: 2026-12-28 (46)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D61 — a path that is not a suite is refused by every command.

**Date**: 2026-12-28 (45)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D60 — commands naming a case with nothing at the stage are
refused.

**Date**: 2026-12-28 (44)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D59 — listings mark an artifact not signed at its stage.

**Date**: 2026-12-28 (43)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D58 — an einmo.toml in any parent directory can supply the
verified passphrase; the promotion now announces it.

**Date**: 2026-12-28 (42)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D57 — a misspelt einmo.toml setting silently removed the
reviewer requirement; unknown settings are now refused.

**Date**: 2026-12-28 (41)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D56 — outside text reaching artifacts; a newline in an input
file name is now refused.

**Date**: 2026-12-28 (40)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D55 — a flag reason containing the separator wrote an unreadable
flagged artifact; now refused.

**Date**: 2026-12-28 (39)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D54 — reserved `flagged` input directory; filtered generate
skipped the settings check.

**Date**: 2026-12-28 (38)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D53 — seal file and damaged-artifact checks; nothing found.

**Date**: 2026-12-28 (37)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D52 — stripped or missing stage signatures passed the gates;
three checks added; exact map of unsigned bytes pinned.

**Date**: 2026-12-28 (36)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D51 — seventh mutation run (review server, journal); every
source file now covered once.

**Date**: 2026-12-28 (35)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D50 — re-run of the command-line batch: 70 missed down to 7,
then 4; whole-crate mutation summary.

**Date**: 2026-12-28 (34)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D49 — sixth mutation run (command line); no automated test ran
the binary; `tests/cli.rs` added.

**Date**: 2026-12-28 (33)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D48 — fifth mutation run; the passphrase effectiveness check was
untested, and rates a one-letter passphrase highest.

**Date**: 2026-12-28 (32)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D47 — fourth mutation run (evaluation and gate code); the
serial evaluation path was untested.

**Date**: 2026-12-28 (31)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D46 — third mutation run (config, seal); the seal's header was
untested; stray files from the run removed.

**Date**: 2026-12-28 (30)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D45 — second mutation run (parser, promotion, paths); a
separator containing whitespace wrote unreadable artifacts, now refused.

**Date**: 2026-12-28 (29)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D44 — first systematic mutation run over the signature and
verification code; tests added; crossed stamp name/role refused.

**Date**: 2026-12-28 (28)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D43 — second hand run: attach mode, flag, kick, checked, undo.

**Date**: 2026-12-28 (27)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D43 — terminal review client run by hand; no defect.

**Date**: 2026-12-28 (26)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D42 — the `--filter` path marks evaluator errors too; tested.

**Date**: 2026-12-28 (25)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D42 — README quick start run as written; generate marks
evaluator errors.

**Date**: 2026-12-28 (24)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D41 — follow-up: `compare`/`verify` name check; more accepted
spellings.

**Date**: 2026-12-28 (23)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D41 — options after file names were swallowed; unknown file
names ignored; no guidance for resolving a flag.

**Date**: 2026-12-28 (22)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D40 — `einmo generate` and the output gate disagreed on
dependent cases; fixed.

**Date**: 2026-12-28 (21)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D39 — unsigned text appended to signed artifacts; and a
false positive of the D35 check on flagged artifacts, fixed.

**Date**: 2026-12-28 (20)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D38 — co-signing requires the destination's signed claims to
match the source's.

**Date**: 2026-12-28 (19)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D37 — corrected the note on the review session: a refused case
is skipped and reported, by design.

**Date**: 2026-12-28 (18)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D37 — promotion signed misfiled sources and left a failed batch
half signed; fixed.

**Date**: 2026-12-28 (17)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D36 — reviewed artifacts replayed in another suite; opt-in
`[suite] name` guard.

**Date**: 2026-12-28 (16)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D35 — a signed artifact copied over another case at every stage
passed the gates; fixed.

**Date**: 2026-12-28 (15)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D34 — config merge of stage passphrases, review-server passphrase
warning, newer-format error wording.

**Date**: 2026-12-28 (14)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D33 — duplicate section names and metadata keys are refused.

**Date**: 2026-12-28 (13)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D32 — artifact writes followed symbolic links out of the suite;
fixed.

**Date**: 2026-12-28 (12)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D31 — a stamp's stage name is not signed; a checked-stage
signature can be re-labelled as a verified attestation. Mitigated, not fixed.

**Date**: 2026-12-28 (11)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D30 — seven defects found by an independent review of the day's
gate changes, including a verified-gate bypass, and their fixes.

**Date**: 2026-12-28 (10)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D29 — reviewer passphrases can be guessed offline because the
salt is fixed; documented, warned about, not fixed.

**Date**: 2026-12-28 (9)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D28 — short key prefixes could be matched by brute force; a
minimum of 32 hex characters is now enforced.

**Date**: 2026-12-28 (8)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D27 — a newer-format artifact is no longer reported as tampered.

**Date**: 2026-12-28 (7)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D26 — first dependency advisory audit, what was updated, and the
two findings that remain.

**Date**: 2026-12-28 (6)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D25 — the checked gate can now, opt-in, require a named
non-public checker key.

**Date**: 2026-12-28 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D24 — the stage section signature can now be written (`einmo
seal`) and, opt-in, required by the verified gate.

**Date**: 2026-12-28 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D23 — the verified gate accepted keys whose passphrase is stored
in `einmo.toml`; now rejected.

**Date**: 2026-12-28 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D22 — a malformed `einmo.toml` silently dropped the reviewer
requirement; now an error at every gate and promotion.

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D21 — recorded that the `verify` verdict line and the `list`
state were fixed, and what remains open.


**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added the jia re-audit required by the integration checklist:
D7 and D11 confirmed fixed with their tests, D12 confirmed unchanged and
published as the central boundary, D13 fixed in this integration, D14
unchanged; recorded new findings D17–D21.

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-28
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Added the Phase 1B one-link gate, reviewer-policy, and CorpusSigner
audit and recorded its focused and full clean test results. Reconciled the
stage/gate/section-signature claim rows, narrowed green gate semantics to
configured-section equality, and recorded that all-cosigner human attestation
and an outcome-bearing final suite signature are not current implementation
claims.
