# EIMP 11 — Phase 2A operation inventory

## Scope and accepted decisions

@agent: This is evidence for the transaction handoff, audited against `jia`
at `8008457`. It does not implement transactions or select a filesystem
representation. The newly merged extra-repository assurance EIMP is separate.

@human: The earlier transaction Gate A approval selected option 3 and its
proposed bounds.

@agent: The accepted contract is preserved in commit `f74feb6` on
`eimp-41-transaction-semantics`: delete incomplete generations by default;
explicit retention permits at most one private, read-only diagnostic per suite
for seven days, excluded from snapshots and gates, with startup pruning and
backend refusal when unsupported. The old branch numbers are historical
identifiers here: `jia` now assigns EIMP 31 to extra-repository assurance.
The charter and children are now reconciled on jia as EIMPs 41/51/61/71/81.
[EIMP 51 Phase 0](EIMP-51.plan.md#phase-0--baseline-and-operation-inventory)
owns completing this inventory and resolving the integration issues below.
No repeated human approval of retention or ownership is needed.

## Mutation boundaries

| Entry point | Reads and dependencies | Writes/removes today | Partial failure today | Required boundary |
|---|---|---|---|---|
| `EinmoCase::promote` (`src/case.rs`) | Verified source; absent or verified destination; body equality; existing destination signers | Replaces destination with promoted or co-signed bytes | No version check between reads and write; a concurrent signer or changed source can be missed | Source and destination observations plus one destination write; semantic co-sign must append to the current verified chain |
| `EinmoCase::flag` | Source envelope and existing flagged destination/advisory | Writes flagged destination, then removes source | A failed removal leaves both locations; concurrent advisory accumulation can be lost | One write-and-remove commit with both locations observed |
| `EinmoCase::retract` | Presence at every stage in the cascade | Removes highest stage first, one location at a time | Later failure leaves a partial cascade; presence checks race with writers | Entire cascade, including observed absence, in one commit |
| `promote_flag_to_note` (`src/transitions.rs`) | Selected flagged membership, advisory source, existing note validity | Writes each signed note directly; retains flagged source | Earlier notes survive a later error; source/destination can change after inspection | Declare note publication scope explicitly; source remains a read dependency, not a removal |
| `EinmoSuite::promote` (`src/suite.rs`), CLI `cmd_promote` | Selected case membership, each source/destination; verified corpus bytes for score policy | Calls case promotion sequentially | Case N failure leaves earlier promotions applied | Selected batch in one commit; include corpus signature only when that operation promises one |
| `EinmoSuite::flag` / `retract`, CLI wrappers | Selected membership and each operation's dependencies | Sequential case mutations | Earlier cases survive a later error | Preserve each declared flag/cascade boundary; freeze batch scope in the operation descriptor |
| `EinmoReview::execute`, HTTP execute, review-server console | Live decision basis, selected actions, source presence, stage keys; verified corpus for score policy | Groups promotions, then runs retract/flag actions; clears executed and skipped decisions afterward | Action errors become skipped entries while earlier actions remain applied; local mutex is not cross-process isolation | Confirmed plan is suite-wide all-or-nothing, with decision identity and basis dependencies; clear decisions only after a commit receipt |
| `execute_one`, `flag_now`, `retract_now` | One decision or immediate action and its artifact dependencies | Delegates to review/case mutation paths and updates session bookkeeping | Immediate execution does not establish storage atomicity | Explicit smaller transaction using the same machinery |
| `evaluate_all` (`src/einmo_suite.rs`), generate/output-gate entry points | Input membership/bytes, dependency ordering, configuration, prior generated artifacts and crumbs | Prunes generated files, writes crumbs, then writes results individually | Failed/crashed run can leave pruned, old, and new artifacts together | Evaluate in a private run; publish successful generated view once; incomplete-run handling follows accepted option 3 |
| `evaluate` / `evaluate_inline` | Input or supplied text, configuration, existing generated result where applicable | Writes crumb followed by result | Crumb/result write is separate from successful run publication | Explicit single-case generation operation; do not accidentally claim suite publication |
| `update_corpus_signature` / `CorpusSigner::sign` / `sign_via_storage` | Stage membership and ordered artifact bytes; existing section signature | Writes `.section.sig` directly through filesystem | Membership/bytes may change during digesting; signature write has no shared artifact commit | Observe one snapshot; signature metadata needs a transactional address alongside case artifacts |

All rows currently lack durable transaction identity and commit receipts.
`AlreadySigned` is an artifact-level no-op, not proof that a whole earlier
transaction committed. Read-only compare, integrity, worklist, and manifest
construction must also move to declared snapshots.

## Storage implementation check

`EinmoDirectory::write` creates parent directories and calls `std::fs::write`;
`remove` calls `std::fs::remove_file`, treating absence as success. Neither
operation has a transaction revision, dependency validation, or recovery
record. `InMemoryStorage` is a test-only `RefCell<HashMap<...>>`, borrowing
its map separately for each read, write, remove, and enumeration. It is not
a synchronized concurrent backend. The reference transaction model must
therefore strengthen both backends' contracts, not only the disk implementation.

## Phase 0 source audit — 2026-09-21

@agent: Audited on jia at `71d4477`. Source symbols below supplement the
earlier table; they do not claim transaction behavior is implemented.

| Entry surface | Delegation / mutation authority | Additional observation |
|---|---|---|
| CLI `cmd_promote`, `cmd_flag`, `cmd_retract` (`src/cli.rs`) | `EinmoSuite::scan` then the corresponding suite operation | Scan unions input and ordinary stage membership; explicit IDs override the filter; missing IDs are skipped. Selection and execution currently use different reads. |
| HTTP `post_execute`, immediate flag/retract handlers (`src/review_server.rs`) | `EinmoReview::execute`, `flag_now`, `retract_now` | No separate HTTP storage transaction; server console execution in `src/bin/einmo_review_server.rs` also delegates to review. |
| `EinmoReview::execute` (`src/review.rs`) | Per-case promotion, flag and retract; decision cleanup; `Journal::log_at` | Keys are resolved before mutations, but drift/action errors become skipped entries. Verified-corpus score reads are additional dependencies; the execution mutex does not freeze all external storage writers. |
| `promote_flag_to_note` (`src/transitions.rs`, public library export) | Flagged enumeration, signed source read, destination validation, direct note write | Source is retained. A note is not another pipeline stage; repeated invocations construct newly signed bytes rather than using a transaction identity. |
| `cmd_generate` (`src/cli.rs`) | Enumerates/filter inputs, calls `EinmoTestRunner::evaluate` in a loop | Does not call `evaluate_all` or prune stale generated members. Even an unfiltered CLI generation currently differs from whole-suite generation. |
| `evaluate` / `evaluate_inline` (`src/einmo_suite.rs`) | Crumb check/write, evaluator, `write_generated` | A single-case operation; inline source is caller-owned input, not a disk observation. |
| `evaluate_all` | Input enumeration, `prune_generated`, serial or parallel evaluation, final writes | Removes stale ordinary generated artifacts but excludes nested flagged artifacts; input reads occur later than enumeration. |
| `evaluate_all_inline` | Supplied pairs, evaluator and direct `write_generated` loop | Does not call `evaluate_inline`, write pre-evaluation crumbs, or prune. Omitted names are currently preserved. |
| `update_corpus_signature`, `CorpusSigner::sign` / `sign_via_storage` | Manifest/digest, `sign_digest`, direct `.section.sig` write | Case-storage reads do not bind the external signer's output directory to that storage. A currently valid signature is a no-op regardless of the newly supplied key. |

### Contract consequences and implementation acceptance tests

1. **Addressing:** transactions need typed case-artifact, note, and stage
   section-signature targets. Do not manufacture a case ID for `.section.sig`
   or expose arbitrary filesystem paths. Snapshot observations and writes must
   use the same suite authority; reject a foreign signer/storage association
   before mutation. Tests must cover source/destination note drift, section
   membership drift, and wrong-suite metadata targets.
2. **Selection:** preserve explicit-ID-over-filter precedence, including
   observed absence. Promotion remains an atomic selected batch; standalone
   flag/retract/note loops must not acquire an undocumented whole-command
   guarantee. Each flag move, retract cascade, or note publication is its own
   boundary unless included in an accepted confirmed-review transaction.
   Tests must cover a late failure and distinguish prior committed case
   receipts from an all-or-nothing review failure.
3. **Review:** commit intent includes the confirmed decision identity and
   basis, required keys/policy observations, and every artifact dependency.
   Cleanup must compare decision identity, not merely remove by case ID:
   a newer decision must survive an old receipt. Recovery/retry must consult
   receipts before attempting mutations again. The current best-effort
   session journal is not a durable commit authority; EIMP 71 owns journal
   failure policy. Fault tests must cover lost responses and failure between
   commit, cleanup, and journal recording.
4. **Generation:** observe the source bytes used, selected membership and
   relevant configuration; explicitly distinguish disk inputs from immutable
   inline pairs. Complete evaluation means every selected case has a terminal
   result, not that every evaluator result is semantically correct. Never
   confuse a valid signed error result with an interrupted attempt. Crumbs
   belong to the private attempt, and flagged artifacts are not stale ordinary
   members. Tests must cover input changes, late evaluator interruption,
   stale-member removal, flagged preservation and opt-in diagnostic exclusion.
5. **Retry:** bind a transaction ID to exact frozen intent (including already
   constructed signed bytes and selection), never freshly sign on retry.
   No-op destinations still validate all other observations. Receipt retention
   cannot be shortened merely because incomplete diagnostics expire after
   seven days; these are distinct lifecycles.

### Invocation scope decision — accepted 2026-09-23

@human: The maintainer clarified that scope restricts the entire invocation,
not merely generation: checking a,b,c must not judge d,e,f. The accepted
model has exactly two modes, ALL and inclusion list.

@agent: [EIMP 51 §S.1a](EIMP-51.md#s1a--invocation-scope-all-or-inclusion-list)
is now authoritative. Empty lists never mean ALL; missing requested cases
remain explicit. Filters resolve once to inclusion lists. The same scope
governs reads, mutations, cleanup, checks, conflicts and reports. Unfiltered
CLI generation uses ALL; filtered/inline batches preserve excluded results.
No implicit dependency expansion or out-of-scope corpus scans are allowed.
The plan records test-first implementation and migration; the decision is
complete, but no production scope enforcement has landed.

## Commit outcomes and conflict table

This table translates the accepted operation boundaries into testable commit
rules. It describes required behavior, not capabilities of today's storage.
An absent artifact is an observation whose version must also be validated.
Invalid signed artifacts cause an error before mutation. A changed suite
revision alone does not conflict when the operation's actual dependencies
remain unchanged.

| Operation | One visibility event | Successful retry/no-op | Conflict or refusal |
|---|---|---|---|
| Promotion/co-sign | Publish the destination after validating source and destination observations | Receipt for the same intent returns the original result; an existing same-body signer is an artifact no-op after validating other dependencies | Source drift; divergent destination body; invalid destination; changed policy dependencies. Only valid same-body co-sign accumulation may rebase onto the current chain |
| Flag | Publish flagged destination and remove origin together | Retry through the same receipt; never append the advisory twice | Origin change, flagged destination change, invalid source/destination, or unsupported atomicity |
| Retract | Remove the complete selected case cascade together | Same-intent receipt; an initially absent member stays an observed absence | A member changes or appears after observation; delete/modify conflict; unsupported cascade atomicity |
| Confirmed review | Publish every action in the confirmed plan together | Receipt survives a lost response; decision cleanup and journal reconciliation follow that receipt | Any action failure, changed decision identity/basis, missing key, artifact conflict, or required membership drift aborts the whole plan |
| Batch promotion | Publish all selected destinations and any promised section signature together | Same-intent receipt, without re-running prior mutations | Selection membership drift; any constituent conflict; signature-manifest dependency change; unsupported multi-case atomicity |
| Generation publication | Publish all selected results together; ALL also removes stale ordinary members, inclusion lists preserve excluded results | Receipt binds scope and publication; retry must not rerun evaluation as part of commit | Scoped input membership/bytes or other declared dependencies changed; incomplete evaluation is not a successful view |
| Read-only suite operation | Return results from one snapshot | Re-reading the same snapshot is stable; no commit receipt is needed | Report `SnapshotChanged` rather than return a mixture when coherence cannot be maintained |

Transaction identity must bind intent: reuse of an ID for different changes
is rejected. Identical destination bytes alone do not justify ignoring stale
source, review-decision, or membership dependencies. This follows the accepted
transaction child contract at `f74feb6`, rather than treating byte equality as
a universal retry rule.

### Integration issues exposed by the inventory

1. Notes and `.section.sig` are written outside the case-addressed storage
   API. The new contract must address them explicitly or refuse operations
   promising atomic publication of them; a transaction around case files
   alone is insufficient.
2. `execute` checks the live decision book and later clears executed/skipped
   entries. A receipt must connect storage success with subsequent decision
   cleanup and journaling, including a crash between those steps.
3. Generation currently uses its visible working files for catastrophe crumbs.
   Isolating unsuccessful runs must preserve diagnostic/acknowledgement
   behavior while keeping incomplete results outside the successful view.
4. Multi-case flag/retract and note batches need explicit selection scope in
   their operation descriptors. The accepted single-case boundaries do not
   automatically establish an all-or-nothing whole-command guarantee.

## Resumption baseline — 2026-09-15

The tree remains at `8008457`; the earlier baseline process is no longer
available, so its completion cannot be asserted. A fresh `just` run passed
formatting and stopped during clippy dependency resolution because
`index.crates.io` could not resolve. An offline retry failed because `fips205`
is missing from the active registry index. A search of preserved caches under
`/persist`, `/yolo`, and `/tmp` found no replacement package/cache entry.

The exact nextest 0.9.88 executable remains available at
`/yolo/target/release/cargo-nextest`. No package was installed. No clippy or
test success is recorded for this resumption, and no implementation checkbox
is completed. Restore registry access or the locked dependency cache, rerun
`just`, and run workspace doctests separately before transaction changes.

## Remaining evidence before Phase 2A completion

### Verification resumption — 2026-09-22

The 2026-09-21 focused subset passed 4/4 (run
`c0504d40-1a84-4370-8fde-906222f0bb2c`); formatting and workspace
all-target clippy with warnings denied also passed. Full run
`91b68c40-b4d1-4af5-b115-05c8b240a0db` scheduled 445 tests. The test
agent reported these failures before interruption:

- `private_socket_path_can_be_served_over`
- `serve_tcp_end_to_end_enforces_the_bearer_token`
- `serve_uds_rebinds_a_stale_socket_file`
- `serve_uds_end_to_end_and_cleans_up_on_shutdown`
- `serve_uds_refuses_a_live_socket`
- `suite_lock::tests::acquire_refuses_a_second_lock_while_the_first_socket_is_live`
- `run_serve_refuses_when_suite_lock_is_held`

These match the previously observed restricted socket failures; TCP and lock
failures explicitly reported EPERM. The repaired decision-replacement test
passed. The process is unavailable after resumption, so final totals and exit
status are unknown, not a clean full gate. Workspace doctests separately
exited 0 on 2026-09-22, with zero doctests in each of three crates. No package
was installed and no Rust or signed artifact changed during this audit.

### Earlier baseline and remaining tasks

Update 2026-09-18: the maintainer's external build restored the dependencies.
The subsequent offline run completed all 445 tests: 438 passed and seven
socket-binding tests failed under sandbox restrictions. The unrelated
decision-replacement fixture regression was repaired and passes. See the
[Phase 1C verification record](EIMP-11.workfile.phase1c-transition-graph.md#regression-repair-verification--2026-09-16)
for the run ID and failures. Workspace doctest checks also succeeded; the
unrestricted full baseline was subsequently supplied by the maintainer on
2026-09-20: 445 passed, zero skipped, 25 slow, 384.776 seconds. The run ID was
not supplied. Phase 2A can proceed from that baseline.

- Confirm the complete mutation call graph, including storage implementations
  and every generation entry point, against this inventory.
- Resolve note and multi-case flag/retract selection scope in operation
  descriptors without broadening the accepted review/batch contract.
- Numbering reconciliation is complete at `71d4477`; EIMP 51 owns this
  inventory, and EIMP 61 owns physical platform/crash-floor evidence.
- EIMP 51 must test logical retention count/age/exclusion transitions; EIMP 61
  must validate filesystem cleanup, permissions, disk growth and crash recovery.
  The pending filesystem architecture decision does not block the in-memory
  reference model once Phase 0's logical contract and baseline are settled.
- Keep implementation and handoff completion separate from this evidence
  inventory; neither is completed merely by establishing the baseline.

## Last Updated

**Date**: 2026-09-23
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Replaced the pending generation question with the accepted
invocation-wide ALL/inclusion-list decision and linked its normative contract.

**Date**: 2026-09-22
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Preserved the interrupted run's observed failures and missing
completion evidence; recorded separate successful zero-doctest checks.

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Audited concrete entry paths, corrected the RefCell backend
description, identified CLI/inline generation differences, and recorded
addressing, selection, receipt, and generation acceptance requirements.

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Linked the reconciled EIMP 51 owner; preserved the existing
operation evidence and unresolved integration issues as its Phase 0 input.

**Date**: 2026-09-20
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Recorded the unrestricted baseline, expanded the operation table
with retry/conflict and visibility rules, and identified metadata addressing,
review receipt cleanup, generation diagnostics, and batch-scope requirements.

**Date**: 2026-09-18
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Recorded restored dependency availability and linked the actual
completed test run and outstanding sandbox verification limitation.

**Date**: 2026-09-15
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Audited storage mutation primitives and recorded the reproducible
dependency-cache/network blocker without claiming a completed baseline.

**Date**: 2026-09-07
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Began the Phase 2A operation inventory from the merged tree,
preserved the accepted retention decision by commit reference, and identified
remaining handoff and transaction-boundary evidence.
