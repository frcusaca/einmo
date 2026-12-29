# AI Agent Development Guide — einmo

This document provides instructions for AI agents (Claude Code, GitHub
Copilot, Cursor, and other AI coding assistants) working on **einmo**:
directory-based, cryptographically signed snapshot testing with a staged
promotion pipeline.

## The Goal

einmo is to become the state of the art in human-certified verification of
software. That means four things:

- **Human in the loop, enforced cryptographically.** einmo enforces the
  human in the loop cryptographically. Where the work is:
  `docs/eimp/EIMP-02.md`.
- **Verification a person can actually do.** einmo makes it easier for a
  human to check, visually and by every sense available, that their
  understanding of the software is complete and correct. Where the work is:
  `docs/eimp/EIMP-1.md`.
- **A responsible agent and a human reviewer.** einmo supports the
  interaction between an agent that is cryptographically identified (and so
  answerable for what it signs) and the human who reviews the code. Where
  the work is: `docs/eimp/EIMP-12.md`.
- **Post-quantum secure, and upgradable.** einmo's cryptographic protocols
  are continuously upgraded to national standards, and there is an upgrade
  path for replacing a protocol when an enhancement is required. Where the
  work is: `docs/eimp/EIMP-91.md`.

When choosing what to do next, prefer work that advances one of the four,
and say which one a piece of work serves. The goal does not override the
rules elsewhere in this file: a `Draft` EIMP (EIMP documents live in
`docs/eimp/`), a protocol or file-format change, or a change of default
still needs the maintainer's acceptance — open decisions are listed in
`docs/eimp/INDEX.md` §"Decisions awaiting the maintainer" — and
`checked to verified` is never an agent's to give (see §Clarifications).

In the maintainer's words (2026-12-28):

> Continue working until einmo becomes the sota of human certified
> verification of software. Einmo enforces human in the loop
> cryptographically; Einmo facilitates human/visual/sensual verification of
> software (making it easier for human to comprehensively check their
> understanding of the software); Einmo facilitates interaction between a
> responsible agent(cryptographically identified) and human reviewer of
> code. einmo is to be made PQC secure by continuously upgrading it's crypto
> protocols to national standards, and it has an upgrade path for upgrading
> crypto protocols when an enhancement is required.

## Origin

einmo was extracted from the `foolish-rust` workspace (where it was
originally specified as `FOOP-92`) into this standalone repository so it
could be published to crates.io and reused outside the Foolish project. See
`docs/eimp/EIMP-0.md` for the full story and `README.md` for what einmo does
and how to use it.

## How To Write Rust Code

> ## ⛔ STOP — READ `rust_instructions.md` BEFORE TOUCHING ANY RUST ⛔
>
> **EVERY** coding agent — Claude Code, Copilot, Cursor, or any other —
> **MUST** read [`rust_instructions.md`](rust_instructions.md) at the
> repository root **before reading or writing a single line of Rust in this
> repository**, and **MUST** follow it. This is not optional and not
> negotiable.
>
> `rust_instructions.md` is the **single authoritative source** for how Rust
> is written here. It contains the full guidance — optimization priorities,
> ownership and borrowing, encapsulation, enum dispatch, error handling,
> einmo-specific rules (cryptographic/signing code, the `.einmo` envelope
> format, CLI dispatch), testing requirements, and the hard tooling gates
> (`cargo fmt`, `cargo clippy -D warnings`, tests). All of it lives there.

## Development process

Write tests first — unit tests for behavior, invariants, and edge cases, and
tests for the important/unclear corner cases specifically, so they document
what correct behavior looks like as well as check it. See
`rust_instructions.md` §7 "Testing" for what to cover.

## Development Rules

**NEVER** start substantive work while any test is broken. Fix it first
(`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt
--check` must all be clean).

## Design and Planning — EIMP (Einmo Improvement Process)

EIMP documents are einmo's equivalent of Python's PEP or Rust's RFC — the
Foolish project's own process (FOOP) adapted for a small, single-maintainer
crate. Each EIMP is two files sharing the same `EIMP-<NUMBER>` stem:
`EIMP-#.md` (the **specification** — the what and why) and
`EIMP-#.plan.md` (the **plan** — a checkboxed, sequentially-executed
roadmap for the how). EIMP numbering is **little-endian** — the filename
digits ARE the identifier (EIMP-1 → EIMP-9 → EIMP-01 → EIMP-11 → EIMP-21…)
— with `EIMP-0` pinned outside that sequence as the process meta-document.
EIMPs progress through statuses: `Draft` → `Brewing` → `Final` →
`Implementing` → complete.

Unlike FOOP, EIMP has **no worktree/per-feature-branch stage** — einmo is
small enough that plans execute directly on `jia` with regular commits.

When the maintainer explicitly directs an EIMP to use a worktree, create it
relative to the main repository directory at:

```text
$MAIN_REPO/../einmo_worktrees/EIMP-xxx-some-descriptors
```

Here `$MAIN_REPO` is the main einmo repository directory (for example,
`/yolo/einmo`), `xxx` is the assigned EIMP filename number, and the descriptor
is a concise lowercase hyphenated description. Do not place EIMP worktrees in
`/tmp`.

> **Primary branch is `jia`, not `main`.** The `main` branch has no meaning
> in this repository. All work, commits, and EIMP execution happen on `jia`.

- **Creating or planning an EIMP** → load the `eimp-write-plan` skill.
- **Finding, executing, backburnering, cancelling, or maintaining an
  EIMP** → load the `eimp-use-maintain` skill.
- `eimp.md` at the repository root is the authoritative reference; if a
  skill and `eimp.md` appear to disagree, `eimp.md` wins.

Plans install, at the start of every sub-section (and every undivided phase), an **"Establish
relevant tests" checkbox** naming that sub-section's small test subset — the old unit tests
its work must not break, plus new tests as they are written — with a link to
`README.md` §"Running specific tests", the CENTRAL reference for running one test or a subset.
The subset runs frequently during development; all tests run when the sub-section completes
(see `eimp.md` §"Sub-Section Test Subsets").

## Skills

| Skill | Scope | Load when… |
|-------|-------|------------|
| `eimp-write-plan` | Creating and planning EIMPs. Little-endian numbering, `eimp_check.py`, the spec template, plan construction rules, checkbox format, sub-tasks. | Creating a new EIMP, writing a specification, or constructing a plan (`EIMP-#.plan.md`). |
| `eimp-use-maintain` | Using and maintaining existing EIMPs. Listing/finding EIMPs, the status lifecycle, plan execution flow, checkbox lifecycle (complete with timestamp, backburnering, cancel/deprecate), comprehensive test verification, human communication protocol. | Finding, executing, resuming, backburnering, cancelling, or maintaining an existing EIMP. |
| `ast_grep` | Structural code search and refactoring with `ast_grep_engine`. Finding call sites, signatures, and code shapes by AST pattern rather than text. Metavariables, search/rewrite/scan actions, relational YAML rules. | Finding all calls to a function, refactoring across a crate, matching code patterns, structural code search. |
| `repo-context` | Loading one cargo crate's full source as a single payload via `bundle_repo_ctx`. Listing workspace crates, scoping structural queries. | Understanding a whole crate, exploring the repo structure, loading context for broad code exploration. |
| `rust-debugging` | Debugging Rust programs with GDB — stepping through code, inspecting values, setting breakpoints, diagnosing panics, wrong values, state machine bugs. | Debugging Rust code, setting breakpoints, stepping through code, inspecting values, diagnosing runtime issues. |

## Build Commands

For the full developer guide — setup, `just` recipes, machine-readable output,
toolchain pin rationale, and troubleshooting — see the **Developer Guide**
section in [`rust_instructions.md`](rust_instructions.md).

```bash
cargo check                                      # Quick check (fastest validation)
cargo build                                      # Build everything
cargo build --release                            # Release build (LTO, stripped)
cargo test                                        # All tests
cargo clippy --all-targets -- -D warnings         # Lint gate
cargo fmt --check                                 # Format gate
just test verify                                 # Tests matching "verify" (fast inner loop)
just test promote flag retract                    # Batch: tests matching ANY filter run
```

See `README.md` §"Running specific tests" — the central reference for running ONE test or a
SUBSET (name filters, `--exact`, `--list`, crate scoping with `-p`).

Binaries after release: `target/release/einmo` and `target/release/cargo-einmo`.

## Clarifications

* A test case moves through four **stages** as it's validated and
  reviewed: **the generation stage**, **the output stage**, **the checked
  stage**, and **the verified stage** (backed by the `generated/`,
  `output/`, `checked/`, and `verified/` directories respectively). Each
  stage also carries its own nested `flagged/` sink for artifacts pulled
  out of that stage's ordinary flow pending reviewer action
  (`generated/flagged/`, `output/flagged/`, … — not a top-level
  `flagged/`, and not a stage of its own). Never directly edit any
  `.einmo` artifact in any of these directories by hand — they are signed
  envelopes; go through the `einmo` CLI (`einmo promote`, `einmo flag`)
  so the stamp chain stays valid.

* **`generated/` is the work file and is gitignored.** `einmo generate`
  writes it; nothing else does. It is the one stage that is not committed,
  and it exists to be compared against `output/`.

  **This is how you inspect results without disturbing anything.** Finished
  a change and want to see what it produced? Run `einmo generate <suite>
  --command <evaluator>`, then read the results with `einmo compare
  generated output <suite>`, `einmo show`, or `einmo body`. Nothing a
  reviewer has signed moves. Only then decide whether to accept them.

* **The three promotions make deliberately different claims.** Do not
  blur them:

  | Promotion | The claim you are making |
  |---|---|
  | `generated to output` | it ran, and the output looks **reasonable** — a sanity check, explicitly NOT a semantic or stylistic review |
  | `output to checked` | the results are **correct** against the specification, justified statement by statement |
  | `checked to verified` | a human **attests** to them under their own key |

  `generated to output` is the weakest by design: it is the moment a
  behavior change is consciously accepted as the new baseline, and nothing
  more. An agent may perform it, and may perform `output to checked` after
  a real review. **`checked to verified` is not an agent's to give** — it
  needs a human passphrase, and einmo detects a computer key used there.

* **Each gate checks one link only.** `--level output` compares
  `generated ↔ output` (and requires `--command`, since it generates
  first); `--level checked` compares `output ↔ checked`; `--level
  verified` compares `checked ↔ verified`. No gate re-checks another
  gate's link, so a red gate names what actually broke.

## Resolve Every Reference You Give

Whenever a response uses a compact label — question numbers (`Q1–Q10`),
section ids (`A22`/`FQ5`/`Za12`), decision numbers, ledger entries (`D31`),
EIMP section numbers — the **same response** must say what each label
points to.

- **Point to where it is documented.** Normally that is the filesystem path
  of the file, plus the heading or section when that helps find it.
- **The pointer need not be inline.** It does not have to sit in the
  sentence or paragraph that uses the label; a small table before or after
  the prose is fine.
- **Table before the prose** when the response is mainly discussion,
  comments, or requests to the user. It scrolls off screen, the user lands
  on the overall description, and can scroll back up for the specifics.
- **Table after the prose** when the table is itself part of what is being
  presented — for example when the conversation's main product is a
  document.
- **Keep it terse.** Label → path, one line each; no long explanations.

Example:

| Label | Where it is documented |
|---|---|
| `Q1–Q10` | `docs/eimp/INDEX.md` §"Decisions awaiting the maintainer" |
| `D31` | `docs/eimp/EIMP-41.workfile.evidence-ledger.md` |

## Documentation

- **`README.md`** — what einmo is, the `.einmo` file format, the CLI, the
  library API, and the testing-genre background.
- **`eimp.md`** — the EIMP process itself (numbering, file layout, plan
  construction, checkbox lifecycle).
- **`docs/eimp/`** — EIMP specs and plans (`EIMP-0.md` is the process
  meta-document; `EIMP-1.md`/`.plan.md` is `EinmoReview`, ported from the
  original `FOOP-25`).
- **`rust_instructions.md`** — how to write Rust in this repository
  (**required reading** before touching any Rust; see above).

## Markdown File Update Protocol

Whenever any AI agent modifies a `*.md` file in this repository, update the
"## Last Updated" section at the end of that file (or add one, if it
doesn't have one) with: current date (`YYYY-MM-DD`), agent identifier
(model name/version), and a brief summary of what changed. This mirrors the
convention `foolish-rust` (einmo's origin project) uses.

## Crash Stash

The crash stash is a mechansim we use currently to deal with hardware that
frequently reboot due to memory errors or California powergrid instabilities.
When the user calls for a crash-stash. It means to write a new file at the root of
the repo named "CRASH-STASH-UID.md", where UID is generated unique id. Update
top of the current EIMP AND AGENT.md to ask it to read this section and then the 
crash stash file. The text in AGENT.md and FOOP should be unignorable in the front
titled "# A Real Crash Stash, This is NOT a Test" In this section, agent will
write down the full extent of its knowledge regarding the project. what's been done.
What it's thinking about. What was tried what wasn't tried. What's next, etc. The
description can be simple as "finish the rest of EIMP-such-and-such" But in most
cases what's in the memory is important so write down items such as "make sure
to read rust instructions, user pointed out some issues that were clearly
documented in the instructions." Or "the code currently runs infinite loop,
heres what we've done to isolate it to this region of the code." Or "I've been
confused about two conflicting features, thoguht about issues A,B,C, but
probably best to think through D before asking user to clarify." Give clear
instructions to your self. Dump code snippets in code fences if code or pseudo code
is more clear.

## Last Updated

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added §"The Goal" at the top of the file: einmo is to become
the state of the art in human-certified verification of software, the four
things that means (each with the EIMP file where the work is), how an agent
uses the goal without overriding the file's other rules, and the
maintainer's statement of 2026-12-28 verbatim.

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added §"Resolve Every Reference You Give": any response that
uses a compact label (`Q1–Q10`, `A22`, `D31`, EIMP section numbers) must say
in the same response what it points to — normally a file path — in a terse
table placed before the prose for discussion, after it when presenting a
document.

**Date**: 2026-08-27
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: Defined the mandatory location for maintainer-directed EIMP
worktrees: `$MAIN_REPO/../einmo_worktrees/EIMP-xxx-some-descriptors`; EIMP
worktrees must not be created in `/tmp`.

**Date**: 2026-08-13
**Updated By**: Claude Code (Opus 5)
**Changes**: EIMP-01 — §Clarifications rewritten for the **four**-stage model.
`generated/` documented as the gitignored work file and, more importantly, as
**how an agent inspects results without disturbing anything a reviewer has
signed**: generate, read with `compare`/`show`/`body`, then decide. Added a
table stating the three promotions' claims against each other so they cannot
be blurred — `generated to output` is weak by design, `output to checked` is
the real review, and `checked to verified` is explicitly **not an agent's to
give** (it needs a human passphrase, and einmo detects a computer key used
there). Added the one-link-per-gate rule, including that `--level output`
requires `--command`.

**Date**: 2026-08-13
**Updated By**: Sisyphus (mimo-v2.5-pro)
**Changes**: Pointed the §Build Commands test sections at the new CENTRAL reference —
`README.md` §"Running specific tests" (running one test or a subset: name filters,
batch filters, `--exact`, `--list`, crate scoping). Added the batch-filter example
to §Build Commands. Noted in §EIMP the per-sub-section "Establish relevant tests"
checkbox discipline (`eimp.md` §"Sub-Section Test Subsets").

**Date**: 2026-08-09
**Updated By**: Sisyphus (mimo-v2.5-pro)
**Changes**: Imported skills and tools from foolish workspace: added `ast_grep`,
`repo-context`, and `rust-debugging` skills to Skills table. Copied
`ast_grep_engine.js` and `bundle_repo_ctx.ts` tools to `.opencode/tools/`.

**Date**: 2026-08-01
**Updated By**: Sisyphus (mimo-v2.5-pro)
**Changes**: Added cross-reference to the Developer Guide section in
`rust_instructions.md` from the Build Commands section.

**Date**: 2026-07-31 (2)
**Updated By**: Claude Code (Sonnet 5)
**Changes**: `EIMP-7`'s documentation follow-up (§S.9): expanded the
Clarifications bullet into the three-stage vocabulary (the output stage,
the checked stage, the verified stage), each with its own nested
`flagged/` sink — not a top-level `flagged/`, not a fourth stage.

**Date**: 2026-07-31
**Updated By**: Sisyphus (mimo-v2.5-pro)
**Changes**: Updated primary branch from `main` to `jia` throughout (branch
name correction per maintainer). Added journal isolation to test modules to
prevent unbounded log accumulation.
