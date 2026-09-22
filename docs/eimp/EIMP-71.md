---
eimp: D17
title: Fail-closed operational reliability
author: OpenAI Codex (GPT-5) <noreply@openai.com>
status: Draft
type: Standards
created: 2026-08-30
supersedes: []
begun: [ ]
---

# EIMP-71: Fail-closed operational reliability

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.**

## Reconciliation on jia — 2026-09-21

@agent: Imported from original EIMP-61 on `eimp-61-fail-closed-reliability`
(`7730f2d`) as EIMP 71; existing EIMPs 21 and 31
are unchanged. References to the imported program use the new identifiers.
Historical branch names, test names, dates, and run records remain provenance,
not proof that branch-only changes are present on jia. Execute new work on
`jia`; do not resume or create a worktree from this document.

@agent: This import preserves the Draft design and open implementation tasks.
EIMP 11's urgent corrections are complete; stronger protocol, recovery, and
operational guarantees remain work to do. Original test targets not present
on jia must be written test-first, not counted as passing coverage.

## Abstract

EIMP 71 makes invalid configuration, ambiguous CLI input, suite deadlines, and
poisoned shared state fail closed with typed, consistent outcomes. It replaces
configuration default-on-error behavior, prevents option placement from
neutralizing gates, gives serial and parallel execution the same deterministic
deadline contract, and assigns every production lock a tested recovery or
service-failure policy. Library, CLI prose/JSON, review, and HTTP surfaces must
agree on the semantic result and exit/status behavior.

## Motivation

Cryptographic verification cannot rescue an operation whose configuration was
silently discarded, whose CLI option was parsed as a filename, whose parallel
workers continued claiming work after a suite deadline, or whose service
panicked because a lock was poisoned. These failures share one contract:
invalid or indeterminate operational state is explicit and cannot quietly
become success or defaults.

The fixes do not choose filesystem representation or strengthen signature
meaning. Where atomicity matters, they consume EIMP 51 capabilities rather
than inspecting paths. EIMP 9 retains ownership of repository-wide test
tooling and CI; this EIMP supplies behavior tests for its own failures.

## Impact Overview

### Einmo Library User Experience changes

Configuration loading becomes fallible and returns typed path/field/value
errors. Parallel results explicitly distinguish completed, failed, and
not-started-after-deadline cases. Poisoned review/session state returns a typed
service failure or is rebuilt only where reconstruction is proven safe.
Existing public constructors that cannot report configuration errors are
replaced or narrowed through an ordered migration.

### Einmo Integration changes

CLI option ordering no longer changes semantic meaning; leading-dash filenames
require `--`. JSON and prose modes share exit status. Previously ignored
malformed/unknown configuration becomes a diagnosed error. HTTP handlers return
mapped `ApiError` responses instead of panicking. Timeout output names cases
that never started. No stored `.einmo` wire migration occurs.

### Einmo Development changes

Configuration has one typed serde/validation path with unknown-field denial.
Every subcommand with positional file tails has process-level parser/exit
tests. Deadline tests use injected clocks and evaluator barriers, not sleeps.
Every mutex/RwLock has a recorded recover/rebuild/fail-session/shutdown policy;
destructors remain infallible. EIMP 9 continues to own the harness/CI contract.

### Migration

1. Inventory configurations accepted by the old lenient parser.
2. Run a diagnostic command or fallible load to report exact invalid
   path/field/value without mutation.
3. Back up and correct unknown, duplicate, wrong-typed, negative, or overflowing
   values.
4. Update library callers to propagate the new `Result` and match typed
   outcomes; update scripts to place options unambiguously and use `--` for
   leading-dash filenames.
5. Validate JSON/prose exit parity and deadline result handling.
6. Remove compatibility constructors only after structural search finds no
   callers. Rollback may restore the old binary/config only before relying on
   newly explicit result variants.

## Specification

### S.1 — Fail-closed invariant

At every boundary, einmo either has a validated, unambiguous state or returns a
typed failure before claiming success. It never converts malformed existing
configuration into defaults, interprets an option as a filename without the
documented `--` boundary, reports a deadline-complete suite while unstarted
cases remain implicit, or panics on externally triggerable lock poison.

This invariant does not imply transaction durability, signer authorization,
source provenance, CI/release approval, or a particular backend. EIMP 41's
non-claims remain authoritative.

### S.2 — Proposed steady state — parse, validate, execute, report

1. The entry surface gathers CLI/config/HTTP inputs without side effects.
2. Typed parsing rejects malformed syntax, unknown/duplicate fields, wrong
   types, invalid ranges, and ambiguous positional boundaries with exact
   diagnostics.
3. Domain validation resolves precedence once and produces a valid
   `TestConfig` or a typed error; missing configuration alone uses documented
   defaults.
4. Before work, the operation checks required EIMP 51 capabilities and builds
   deterministic deadline/lock policy inputs.
5. Serial or parallel workers claim work only while the shared injected
   deadline permits. Work already running follows the frozen cancellation
   policy; unclaimed cases become explicit `NotStarted` results.
6. A poisoned shared object is rebuilt only if its source of truth is intact
   and reconstruction is specified. Otherwise the session/service returns one
   typed failure, journals it where safe, and stops that boundary without
   panicking.
7. Library result, CLI exit code/prose/JSON, review report, and HTTP response
   map the same semantic outcome. Observability includes context but never
   passphrases, keys, or untrusted raw payloads.

### S.3 — Strict configuration

One serde wire DTO uses unknown-field denial and converts into validated domain
types. Existing-file read errors, malformed TOML, duplicates, wrong types,
negative or overflowing limits, invalid enum values, and invalid key-prefix
syntax are errors. A genuinely absent optional file uses defaults. Every
library, CLI, server, signing, and verification entry path must use the same
fallible loader; no alternate “best effort” parser remains.

Errors carry the offending path and structured field/value classification.
Messages give a migration correction but program logic matches variants, never
strings.

### S.4 — CLI grammar and exit integrity

Every subcommand with `[FILES]...` accepts options in the documented positions
without allowing a positional tail to swallow them. Literal filenames starting
with `-` require `--`. The preferred promote grammar remains
`<from> to <to> <work_dir> [files...]`. Parsing success does not determine
command success: the dispatch function returns `ExitCode` from the semantic
result, identically for prose and `--json`.

Canonical README commands are parser-tested, and the previously failing
before/after-positional cases are process-tested against actual exit codes.

### S.5 — Deterministic suite deadlines

The clock and work-claim boundary are injected. One absolute suite deadline is
computed at start. Before each serial evaluation or parallel work claim, einmo
checks it. Once reached, no new case starts. Cases already running complete
under the accepted policy; their completion does not authorize another claim.
Results list each unstarted case with a distinct status, and JSON/prose counts
agree. Serial and parallel execution over the same controlled schedule produce
the same completed/not-started partition.

If the evaluator abstraction cannot uphold this boundary, the unsupported
parallel-plus-deadline combination is rejected before evaluation rather than
documented as approximate.

### S.6 — Poison policy table

Every production synchronization point is classified:

| State | Required policy |
|---|---|
| verified-body cache | rebuild from verified source bytes when safe; otherwise typed failure |
| decision book/worklist | fail the session; never invent or discard decisions |
| execution lock | fail the affected execution/session without partial continuation |
| journal state | recover only from durable source; otherwise emit one visible failure and stop audit-dependent mutation |
| shutdown/drop path | never panic; best-effort cleanup plus prior observable error |

Implementation records every lock site and its selected policy. No production
`unwrap`/`expect` remains on a poisonable lock. HTTP maps failures once through
`ApiError`; CLI/review surfaces use the same central error source.

### S.7 — Dependencies and sequencing

EIMP 11's urgent stage/stamp/graph fixes precede this EIMP. EIMP 51 is required
only where an operation needs atomic capability refusal; strict config, CLI
grammar, deadline, and local poison work can otherwise proceed independently.
EIMP 9 owns nextest/JUnit/mutation/coverage/CI mechanics and consumes the named
tests here without transferring behavior ownership.

## Test Plan

- Table-driven configuration tests cover absent, unreadable, malformed,
  unknown, duplicate, wrong-typed, negative, overflow, and precedence cases.
- Process-level CLI tests cover every positional-tail subcommand, options
  before/after files, `--` filenames, and JSON/prose exit parity.
- Injected-clock/barrier tests prove serial/parallel claim boundaries and
  explicit not-started results.
- Poison tests exercise each policy without panicking, including drop and HTTP.
- A comprehensive test combines invalid config refusal, CLI parity, a
  deterministic deadline, and poisoned-session failure.

## Rejected Alternatives

### A. Warn and continue with default configuration

Rejected. It can sign or verify under a key/policy different from what the user
believes is configured.

### B. Document one safe CLI option order

Rejected. The parser must make supported forms unambiguous and reject the rest;
silent gate neutralization is not a documentation problem.

### C. Treat parallel deadlines as best effort

Rejected. A suite limit with scheduler-dependent meaning cannot support
reproducible results.

### D. Recover every poisoned lock

Rejected. Rebuilding a cache can be safe; recovering decision or audit state
without an intact authority can silently invent success.

## Open Questions

- None. Any newly discovered inability to meet a stated deadline or poison
  policy reopens the affected section before implementation.

## References

- EIMP 11 §§S.9–S.11 and S.14; plan Phases 3A–3C and 4B.
- EIMP 41 claim boundaries and ownership ledger.
- EIMP 51 capability contract.
- EIMP 9 test-tooling contract.
- `src/config.rs`, `src/cli.rs`, `src/einmo_suite.rs`, `src/review.rs`,
  `src/review_server.rs`, and `src/journal.rs`.

## Last Updated

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.

**Date**: 2026-08-30
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Created the Gate-B-approved fail-closed operations proposal,
uniting strict configuration, unambiguous CLI/exit behavior, deterministic
parallel deadlines, and typed poison/service policies with migration and
cross-surface result parity.
