# EIMP-41 Ownership and Decomposition Ledger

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


This workfile is the Phase 2 audit required by EIMP 41 §S.5. It distinguishes
the **current active owner** from a **proposed destination**: a lettered alias
does not own implementation until Gate B accepts it, `eimp_check.py gen_next`
assigns a real identifier, and the accepted tasks and tests are copied into
that numbered EIMP. Until then, EIMP 11 retains every candidate task not
already owned by an existing EIMP.

## Gate A decision

@human: On 2026-08-28 the maintainer answered `yes` to the Gate A review
packet, accepting the audited, narrowed integrity matrix as einmo's current
standard.

@agent: Stronger all-stamp human-attestation, exact immediate-predecessor, and
outcome-bearing final-suite claims remain implementation goals with the owners
below. They are not current behavior.

## Phase 2 verification

- `eimp_check.py check`: passed; EIMP-0 plus 13 consecutive numbered EIMPs.
- Local Markdown target check across the EIMP 41 and modified EIMP 11
  documents: passed.
- `eimp01_generate_promote_comprehensive`: passed before and after the
  environment rollover.
- Full gate: formatting and workspace clippy with warnings denied passed;
  unrestricted nextest passed 424/424. A restricted attempt failed only five
  UDS/TCP bind tests; those five passed 5/5 outside the socket sandbox before
  the complete unrestricted run.

## Candidate disposition

| Alias | Gate B proposal | Exact included responsibility | Explicit exclusions | Dependencies and remaining human decisions | Library / integration / development / migration effects | Required test families |
|---|---|---|---|---|---|---|
| EIMP-B — transaction semantics and storage API | **Create** as the first post-charter child | EIMP 11 §§S.4–S.7; Phase 2A operation inventory/model and Phase 2B; coherent snapshots, observations, change sets, conflicts, idempotence, receipts, capabilities, in-memory reference backend | no filesystem layout, crash protocol, history browser, signature authority, Git/CI/release policy, or stage-claim expansion | EIMP 11 critical fixes and Decisions A/B.1; Gate B must either accept seven-day bounded incomplete-generation retention as the child default or leave it as the child's explicit human gate | new backend-independent Rust API and typed conflicts; callers migrate from direct mutation to snapshot/commit; unsupported atomicity fails before mutation; filesystem format unchanged until EIMP-C | `transaction_disjoint_changes_merge`, `transaction_same_destination_diverges`, `transaction_delete_modify_conflicts`, `transaction_membership_drift_conflicts`, `snapshot_reads_one_revision`, `commit_validates_all_dependencies_before_write`, `unsupported_atomicity_fails_before_mutation`, `transaction_already_applied_is_idempotent`, existing promotion/review comprehensive tests |
| EIMP-C — recoverable filesystem persistence | **Create after EIMP-B reaches Final** | EIMP 11 §S.8 and Phases 2C–2E; honest current capabilities, filesystem prototypes, selected old-or-new protocol, locking, durability floor, recovery, migration, fault injection, garbage collection, multi-process tests | no domain transaction redefinition, browsable completed history, Git management, CI/status policy, or cryptographic signer meaning | accepted EIMP-B contract; its own evidence-backed architecture gate selects layout and platform floor before production implementation | `EinmoDirectory` gains only capabilities proven by fault tests; stored-layout migration and rollback must be explicit; integrations may refuse multi-artifact operations on weak backends | `filesystem_capabilities_report_current_guarantees`, `filesystem_transaction_old_or_new_never_mixed`, prepared/unprepared recovery tests, two-writer conflict, reader visibility, transactional flag/retract/review/generation tests, multi-process and fault-injection suite |
| EIMP-D — fail-closed operational reliability | **Create after EIMP 11 critical fixes** | EIMP 11 §§S.9–S.11 and S.14; Phases 3A–3C and 4B; strict configuration, unambiguous CLI/exit behavior, deterministic suite deadlines, typed poison/service failure | no persistence representation, envelope grammar, reviewer authorization, dependency/crate split, or policy for external CI | depends on EIMP-B capabilities only where an operation must reject unsupported atomicity; no unresolved semantic gate currently identified | formerly accepted malformed configuration becomes a diagnosed migration error; CLI/library/JSON/server failures align; timeout results expose not-started cases; panics/default-on-error become typed failures | configuration failure table, positional-option process tests, serial/parallel deadline barriers, poisoned-cache/book/lock/journal tests, JSON/prose exit parity |
| EIMP-E — envelope, attestation, and suite-evidence hardening | **Create after EIMP 11 Phase 1B** | EIMP 11 §§S.13, S.15, S.16 and Phases 4A/4C/4D; raw complete-stamp grammar, validated metadata, accurate score types/messages; additionally EIMP 41 discrepancies D3–D6 and D8–D15: explicit signed predecessor representation, reviewer authorization semantics, and an outcome-bearing final-suite record integrated into verification/reporting | urgent all-verified-stamp evaluation remains EIMP 11 Phase 1B; no transaction/durability design, source-repository provenance, password-entropy claim, or Merkle performance restructuring | EIMP 11 complete-stamp fix first; Gate B accepts expansion from the original EIMP-E sketch to own final-suite semantics; any wire change requires compatibility inventory and migration decision | likely wire/API/report additions; old artifacts require a versioned compatibility rule rather than silent reinterpretation; integrations gain explicit absent/invalid suite-evidence outcomes | strict parser invalid corpus, raw prior-stamp mutation, required/unique/order grammar, metadata constructors, property/fuzz tests, human→computer/computer→human permutations, missing/duplicate signer cases, expected-signer authorization, section order/add/remove/tamper, absent/invalid/outcome-bearing suite-evidence tests |
| EIMP-F — current-state documentation authority | **Defer**, create only when EIMP-B through EIMP-E plus EIMPs 4, 9, and 01 have stable outcomes | EIMP 11 §S.19 and Phases 5B–5C beyond EIMP 41's integrity-specific publication; `DEVELOPING.md`, architecture authority, consistency checks, full requirement-migration ledger, historical banners/status dispositions | no feature implementation ownership and no authority to invent stronger behavior | trigger is stable behavior from all documents it must describe; its old-document disposition remains a human gate | documentation-only migration: establish one current home, preserve stable historical rationale/links, and update examples and contributor workflow | stage/transition/CLI consistency tests, `documentation_links_resolve`, `eimp_index_matches_frontmatter`, `no_active_document_points_to_superseded_behavior`, developer-command existence and README example parsing |
| EIMP-G — repository-source provenance | **Defer**, with no number reserved | exact repository identity/commit, dirty-tree/submodule/dependency/evaluator rules, checkout-or-clone workflow, signed source relation, unavailable-remote behavior | not required for current stage claims; no Git-history retention, CI merge/release policy, badge/status publication, or transaction history | create only after a concrete threat model and desired verifier workflow are supplied; it must strengthen the existing signed `producer`/`producer-diff` observations rather than pretend none exist | would add signed provenance fields/workflow and compatibility rules; no current caller or artifact migrates while deferred | clean/dirty checkout, wrong repository/SHA, submodule/dependency drift, evaluator identity, offline/unavailable remote, forged self-report, and legacy-artifact behavior |

### Why these are separate

EIMP-B defines backend-independent logical coherence; EIMP-C proves one
filesystem representation can satisfy it. EIMP-D groups failures whose common
contract is “explicitly fail closed,” without coupling them to a disk format.
EIMP-E owns cryptographic/wire evidence and authorization, including the
currently missing final-suite semantics. EIMP-F can describe those outcomes
only after they stabilize. EIMP-G has a different subject and threat model:
source identity rather than approval, transaction, or operational recovery.

## Exhaustive EIMP 11 plan ownership

Every unchecked EIMP 11 plan item falls in exactly one row. Line ranges name
the Phase 2 audit baseline; later edits must preserve the task identifiers and
tests, not rely on line numbers as permanent identifiers.

| EIMP 11 plan block | Current active owner | Proposed post-Gate-B destination | Notes |
|---|---|---|---|
| Extraction protocol, lines 173–189 | EIMP 41 for the accepted matrix/map; EIMP 11 for handoff bookkeeping | numbered children only after creation | Gate A is complete; Gate B and actual child creation remain separate stops |
| Phase 0, lines 197–207 | EIMP 11 | retain | umbrella baseline, finding traceability, and public before-state are integration prerequisites rather than a child feature |
| Phase 1A invalid destinations, lines 213–225 | EIMP 11 | retain as urgent critical fix | EIMP-B later preserves the typed invalid/absent distinction but does not delay this fix |
| Phase 1B complete verified set, lines 229–241 | EIMP 11 | retain as urgent critical fix; EIMP-E depends on it | owns D11's all-stamp and zero-stamp correction plus order-permutation tests |
| Phase 1C graph, lines 245–273 | EIMP 11 under EIMP 01's normative stage authority | retain as urgent correction | removes both non-adjacent edges and centralizes the executable graph; EIMP 01 remains the meaning authority |
| Phase 2A evidence and model, lines 279–300 and 320–328 | EIMP 11 until child creation | EIMP-B | includes promotion, flag/note, retract, batch/corpus update, generation, review-plan, conflict, durability-input, and retention decision material |
| Phase 2B persistence API, lines 332–341 | EIMP 11 until child creation | EIMP-B | complete API, reference model, and cross-backend contract transfer together |
| Phases 2C–2E and Gate C, lines 345–393 | EIMP 11 until child creation | EIMP-C | current limitation, prototypes, architecture choice, implementation, recovery, migration, and fault tests are one filesystem owner |
| Phases 3A–3C, lines 399–425 | EIMP 11 until child creation | EIMP-D | strict config, CLI integrity, and parallel duration semantics |
| Phase 3D, lines 429–436 | EIMP 9 | retain in EIMP 9; EIMP 11 consumes results | EIMP 9 owns tooling/bootstrap/JUnit/mutation/coverage/CI contract; EIMP 11 contributes new target cases only |
| Phase 4A, lines 442–450 | EIMP 11 until child creation | EIMP-E | strict envelope/stamp grammar and compatibility inventory |
| Phase 4B, lines 454–459 | EIMP 11 until child creation | EIMP-D | typed poisoning and service behavior are fail-closed operational semantics |
| Phase 4C, lines 463–485 | EIMP 11 until child creation | EIMP-E | current compression score retained but messaging cannot claim entropy, identity, or humanity |
| Phase 4D, lines 489–495 | EIMP 11 until child creation | EIMP-E | validated metadata and derived section declarations share the wire boundary |
| Phase 4E and Gate E, lines 499–518 | EIMP 4 | retain in EIMP 4; EIMP 11 supplies measurements/policy checks | EIMP 4 owns the core/server boundary and standardized `cargo einmo` distribution; no competing split |
| Phase 5A, lines 524–532 | EIMP 11 | retain as integration refactoring | no separate EIMP for file size; coordinate runner/review/HTTP/wire extraction with the behavior owner and EIMP 4 boundary |
| Phases 5B–5C and Gate F, lines 536–569 | EIMP 11 while deferred | EIMP-F after its trigger and creation | EIMP 41 Phase 3 publishes only the accepted integrity vocabulary; it does not pre-empt the full documentation reset |
| Phase 6, lines 573–591 | EIMP 11 | retain | umbrella comprehensive integration, owner verification, status, and closure |

## Existing EIMP overlap ledger

| Existing EIMP | Active implementation responsibility | Explicit non-ownership / coordination |
|---|---|---|
| EIMP 01 | finish its two pending commits, maintainer close review, status/index; retain normative four-stage, adjacent one-link gate, generation, promotion/retraction meanings | EIMP 11 implements the urgent graph correction; EIMP-B/C own only coherent publication/persistence; EIMP 41 owns current claim wording |
| EIMP 1 | close the completed review product; retain deferred Vim diff, Random-mode CLI follow-up, and current review/CorpusSigner product surface | EIMP 8 owns its accepted defect fixes; EIMP-B supplies confirmed transaction API; EIMP-E owns stronger suite-evidence semantics; test-runner performance investigation should coordinate with EIMP 9 |
| EIMP 4 | core/review-server crate boundary, dependency direction, package/publish gates, standardized `cargo einmo` distribution, and external consumer migration | does not define transaction, signature, gate, or documentation truth; consumes stable APIs and EIMP 9 release gates |
| EIMP 5 | Merkle/performance evolution of corpus signing | does not define which outcomes a final suite record means or signer authorization; EIMP-E supplies those semantics first |
| EIMP 8 | every P0–P41 triage disposition and implementation in its plan, including rejected-item closure; no P-item is silently moved by EIMP 41 | coordinates with EIMP 1 product semantics, EIMP 4 later crate movement, EIMP 9 tooling, EIMP-C future locking, and EIMP 01 gates, but remains the sole P-item implementation owner |
| EIMP 9 | all remaining T1–T12/tool bootstrap, nextest/JUnit, mutation, coverage, poisoning-cascade test harness, plan-skeleton, and CI-contract work; also EIMP 11 Phase 3D's engineering-gate outcomes | does not own library behavior or individual feature tests; other EIMPs contribute their named cases |
| EIMP 11 | urgent Phase 1 defects, integration baseline/refactors/closure, and every B–F candidate task until a numbered accepted child receives a timestamped handoff | does not duplicate EIMP 8 P-items, EIMP 9 tooling, EIMP 4 crate split, or EIMP 01 lifecycle authority |
| EIMP 41 | audited integrity vocabulary, this ownership charter, current integrity-document publication, and child creation/handoff mechanics after Gate B | no Rust behavior change and no implementation ownership for B–G feature work |

### EIMP 8 P-item completeness

The audit covers all identifiers P0 through P41. P0 is already completed.
EIMP 8 remains the sole active owner for accepted P2–P15, P17–P21, P23,
P25–P41 and for recording the verified rejection/self-closure of P1, P16,
P22, and P24. Cross-references to EIMPs 1, 4, 9, 01, 11, or a future child
are dependencies or authority references, not duplicate implementation
ownership.

## EIMP 41 discrepancy destinations

| Evidence-ledger discrepancies | Owner/disposition |
|---|---|
| D1, D10, D16 nonexistent planned tests | EIMP 41 records the audit correction; EIMP 11 Phase 1B and EIMP-E own the missing behavioral coverage |
| D2 Python linker path | EIMP 9 developer bootstrap/toolchain contract; document the temporary `LIBRARY_PATH` until packaging is corrected |
| D3–D4 canonical prior-stamp bytes and structural chain grammar | EIMP-E, after EIMP 11's urgent complete-stamp fix |
| D5 explicit predecessor and stage/location binding | EIMP-E owns signed representation/validation; EIMP-B owns transaction receipts without claiming cryptographic authority |
| D6 co-sign destination assent versus source provenance | EIMP 41 current wording; EIMP-B owns semantic concurrent co-sign merge; EIMP-E owns any stronger signed provenance format |
| D7 non-adjacent transition edges | EIMP 11 Phase 1C under EIMP 01 authority |
| D8 public deterministic keys and identity non-claim | EIMP 41 documentation now; EIMP 11 Phase 1B/4C and EIMP-E enforcement/messages |
| D9 self-reported producer metadata | deferred EIMP-G only after a threat model |
| D11–D12 missing/all-stamp and reviewer authorization | EIMP 11 Phase 1B urgently fixes complete-set evaluation; EIMP-E defines stronger authorization semantics |
| D13 stale escalating-level documentation | EIMP 41 Phase 3 current wording; EIMP-F later consistency authority |
| D14–D15 stage section signature versus final-suite outcomes/authorization | EIMP-E; EIMP 1 retains the current stage-section implementation and EIMP 5 retains performance work |

## Gate B recommendation

Approve creation of EIMP-B, EIMP-C, EIMP-D, and the expanded EIMP-E in that
order when their dependencies permit. Defer EIMP-F until its documented
stability trigger and EIMP-G until a source-provenance threat model exists.
Do not reserve identifiers for either deferred candidate. Keep EIMPs 01, 1,
4, 5, 8, 9, and 11 active with the exact boundaries above.

## Gate B decision

@human: On 2026-08-30 the maintainer replied `approve, continue please`,
accepting creation of EIMP-B, EIMP-C, EIMP-D, and the expanded EIMP-E with the
scopes, exclusions, dependencies, impacts, migration boundaries, and retained
existing-EIMP ownership recorded above. EIMP-F and EIMP-G remain deferred and
receive no identifiers.

@agent: The approval did not choose the optional seven-day bounded
incomplete-generation retention rule. Carry that unresolved policy into
EIMP-B as an explicit human gate. Do not infer retention semantics from the
general ownership approval.

## Number assignment and active handoff

| Gate B alias | Numbered EIMP | Active scope |
|---|---|---|
| EIMP-B | [EIMP 51](EIMP-51.md) | transaction semantics and backend-independent storage API |
| EIMP-C | [EIMP 61](EIMP-61.md) | recoverable filesystem representation, migration, and fault evidence |
| EIMP-D | [EIMP 71](EIMP-71.md) | strict config/CLI/deadlines and typed poison/service behavior |
| EIMP-E | [EIMP 81](EIMP-81.md) | versioned envelope, predecessor, reviewer authorization, and final-suite evidence |

EIMP-F and EIMP-G remain aliases for deferred triggers only and have no
reserved identifiers. The incomplete-generation retention choice is recorded
as EIMP 51 §S.7's human gate.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-30 (2)
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Assigned accepted aliases B–E to EIMPs 41, 51, 61, and 71 and
recorded their active scope links. Confirmed F–G remain unnumbered and the
retention choice moved to EIMP 51's human gate.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Recorded Gate B approval of the B–E ownership map, deferral of
F–G without reserved numbers, and retention of the incomplete-generation
retention choice as an EIMP-B human gate.

**Date**: 2026-08-29
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the exhaustive Phase 2 ownership/decomposition ledger.
Mapped every unchecked EIMP 11 plan block, all EIMP 8 P0–P41 items, relevant
existing EIMPs, EIMP 41 discrepancies, candidate impacts, dependencies, human
questions, migration boundaries, and exact test families to one current owner
and one proposed disposition. Added the clean numbering, link, focused, and
full-gate verification record, including the isolated sandbox-only socket
failures.
