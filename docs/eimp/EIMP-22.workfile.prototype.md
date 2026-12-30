# EIMP-22 workfile — the prototype branch

`EIMP-22` (`docs/eimp/EIMP-22.md`) is a `Draft`, and says of itself that it
is one reading of the goal's second part, for the maintainer to confirm or
correct. The maintainer was **not asked** about this branch: for the three
other drafts (`EIMP-91`, `EIMP-12`, `EIMP-02`) the answer on 2026-12-29 was
"prototype on a branch", and this follows that pattern on the agent's own
judgment. Nothing here is accepted; `jia` and the `Draft` status are
untouched.

- Branch: `eimp-22-review-coverage-prototype`, based on `jia`.
- Serves the second part of the goal in `AGENTS.md` §"The Goal": making it
  easier for a person to check, comprehensively, what they are about to
  vouch for.
- Scope: **§S.3**, the coverage view, and **part of §S.5**, rendered views
  (tables only) — parts of `EIMP-22` that change no file format.

## What it does

Before a reviewer confirms a batch, the plan says what the batch rests on,
in words:

```text
attesting 200 case(s) to verified
  new or changed against verified       14    opened    14
  same as verified holds now           186    opened     3
  never opened in this session         183   (all the same as what is there now)
```

and when it is not so comfortable:

```text
  never opened in this session           9   (4 of them NEW OR CHANGED)
    not opened, and changed: nested/division.js
    …
```

| What | Where | Tests |
|---|---|---|
| `EinmoReview::coverage`, `Coverage`, `CoveredCase`, `Coverage::summary` | `src/review.rs` | 1 unit test |
| `coverage` in the plan the server returns | `src/review_server.rs` (`CoverageResponse`) | extended 1 server test |
| Shown on the review page before the confirmation, in yellow when a changed case was not opened | `src/dhtml/review.html` | `scripts/review_page_browser_check.js`, run in headless Chromium: passed |
| Shown by the terminal client with the plan | `scripts/einmo_review_client.sh` | not run |

State at the last commit: 720 tests pass (`cargo nextest run --workspace`);
clippy, `cargo fmt --check` and rustdoc with `-D warnings` are clean.

## Rendered views (§S.5, tables only)

A section that is plainly a table is drawn as a table on the review page,
**below** its text, which stays: the text is what is signed.

| What | Where | Tests |
|---|---|---|
| Three renderers — `json-table` (a JSON array of flat objects), `tsv`, `csv` (no quoting) — each a pure function of the section's text, with a digest of what was shown | `src/render.rs` | 5 unit tests |
| `rendered` beside `sections` in the body the server returns | `src/review_server.rs` (`RenderedSection`) | 1 unit test |
| Drawn on the page with elements the page makes itself; each cell set as text | `src/dhtml/review.html` (`renderedTable`) | browser check in headless Chromium on a suite with a CSV input holding `<img onerror=…>` in a cell: 12 cells drawn, no element made from a cell, passed; looked at in a screenshot |

Choices:

6. **A rendering is data, never markup.** §S.5 lists HTML, SVG, PNG and
   audio as things a renderer may produce and asks for a sandbox. Rows of
   cells need no sandbox. Pictures and sound are not built.
7. **Renderers are chosen by the section's shape**, not registered per
   suite as §S.5's `Renderer` struct has it. Anything a renderer would have
   to guess at — ragged rows, quoted CSV, nested JSON — is left as text.
   More than 2000 rows or 100 columns is left as text.
8. **The digest of what was shown is computed and returned, and nothing
   records it yet**: the review record is §S.6.
9. **No cell-by-cell difference view** (§S.5's "two tables cell by cell").
   The diff view is unchanged and compares text. The terminal client does
   not draw tables.

## Choices made, each the maintainer's to change

1. **"Changed" means changed against what the destination stage holds
   now**: nothing there yet, or other content. §S.3 says "changed since the
   last verified baseline"; for a promotion to verified these are the same
   thing, and the same rule then also serves promotions to checked.
2. **"Opened" is the session's existing notion**
   (`EinmoReview::was_opened`): the source was served, as it now stands, in
   this session. It is not evidence anyone read it, and it does not survive
   the session. For that reason `einmo-review-server plan`, which runs as a
   separate process each time, does not print the view.
3. **Words, not a percentage** (§S.3), and the changed-and-unopened cases
   are listed by name.
4. **Advisory.** Nothing is refused; `execute` does not consult it (§S.2:
   "the default is to show, not to forbid").
5. **Not shown**: the "flagged this session" and "agent marked not
   checked" lines of §S.3's sketch. The first needs the session to remember
   flags it has already carried out; the second needs `EIMP-12`'s claim.

## If this branch were merged: what changes, and for whom

Asked for by the maintainer on 2026-12-30 ("prepare a merge … do them all
progressively"). Merging, and moving `EIMP-22` out of `Draft`, are the
maintainer's.

- **A reviewer** sees two new things on the review page and one in the TUI
  client: the coverage block in the plan, and tables under table-shaped
  sections (page only). Nothing they could do before is refused or moved.
- **A client of the HTTP API** gets two new fields: `coverage` in the plan
  response and `rendered` in a case's body response. Both are additions
  with defaults; a client that ignores them is unaffected, and a response
  from an older server still reads.
- **A user of the library** gets `EinmoReview::coverage`, `Coverage`,
  `CoveredCase`, and the public module `einmo::render` (`render`,
  `Rendering`). Nothing existing changes signature.
- **Artifacts, `einmo.toml`, the CLI's commands and the gates**: no change.
  No migration.
- **The plan** (`docs/eimp/EIMP-22.plan.md`): the branch covers part of
  Phase 1 (the coverage view; not the event log, the "flagged this
  session" line, or `einmo review coverage`) and part of Phase 3 (tables;
  not pictures, sound, or renderers a suite supplies). Its STOP gates are
  unanswered and none of its boxes is checked: the first gate asks whether
  this reading of the goal is the intended one.
- **Documentation**: `README.md` on the branch has both sections.

## Not built

Everything else in `EIMP-22`: prediction prompts (§S.4), rendered views of
pictures and sound and renderers an evaluator's author supplies (§S.5),
the signed review record (§S.6, a format change), and the optional gate
policy (§S.7).

## Last Updated

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "If this branch were merged: what changes, and for whom".

**Date**: 2026-12-29 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "Rendered views (§S.5, tables only)" and choices 6 to 9;
scope, test count and "Not built" updated.

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created: the coverage-view prototype, its five choices, what
was and was not run, and that the maintainer was not asked before this
branch was made.
