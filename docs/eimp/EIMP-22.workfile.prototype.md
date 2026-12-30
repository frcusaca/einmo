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
  new or changed against verified                         14    served to this session    14
  same as verified holds, signed there by a named key    186    served to this session     3
  never served to this session                           183   (all already signed there by a named key)
```

and when it is not so comfortable:

```text
  same as verified holds, which NO NAMED KEY signed        2    served to this session     0
  never served to this session                             9   (6 of them NEW, CHANGED, OR SIGNED THERE BY NO NAMED KEY)
    not served, and needs a look: "nested/division.js"
    …
```

| What | Where | Tests |
|---|---|---|
| `EinmoReview::coverage`, `Coverage`, `CoveredCase`, `Coverage::summary` | `src/review.rs` | 1 unit test |
| `coverage` in the plan the server returns | `src/review_server.rs` (`CoverageResponse`) | extended 1 server test |
| Shown on the review page before the confirmation, in yellow when a changed case was not opened | `src/dhtml/review.html` | `scripts/review_page_browser_check.js`, run in headless Chromium: passed |
| Shown by the terminal client with the plan | `scripts/einmo_review_client.sh` | not run |

State at the last commit: 721 tests pass (`cargo nextest run --workspace`);
clippy, `cargo fmt --check` and rustdoc with `-D warnings` are clean.

## Rendered views (§S.5, tables only)

A section that is plainly a table is drawn as a table on the review page,
**below** its text, which stays: the text is what is signed.

| What | Where | Tests |
|---|---|---|
| Two renderers — `tsv`, `csv` (no quoting) — each a pure function of the section's text whose cells are exactly pieces of that text, with a digest of what was shown. (A third, `json-table`, was removed after the review below.) | `src/render.rs` | 5 unit tests |
| `rendered` beside `sections` in the body the server returns | `src/review_server.rs` (`RenderedSection`) | 1 unit test |
| Drawn on the page with elements the page makes itself; each cell set as text | `src/dhtml/review.html` (`renderedTable`) | browser check in headless Chromium on a suite with a CSV input holding `<img onerror=…>` in a cell: 12 cells drawn, no element made from a cell, passed; looked at in a screenshot |

Choices:

6. **A rendering is data, never markup.** §S.5 lists HTML, SVG, PNG and
   audio as things a renderer may produce and asks for a sandbox. Rows of
   cells need no sandbox. Pictures and sound are not built.
7. **Renderers are chosen by the section's shape**, not registered per
   suite as §S.5's `Renderer` struct has it. Anything a renderer would have
   to guess at — ragged rows, any `"` or carriage return, text opening
   with `[` or `{`, a cell with a space at either end — is left as text.
   More than 2000 rows, 100 columns or 5000 cells is left as text.
8. **The digest of what was shown is computed and returned, and nothing
   records it yet**: the review record is §S.6.
9. **No cell-by-cell difference view** (§S.5's "two tables cell by cell").
   The diff view is unchanged and compares text. The terminal client does
   not draw tables.

## Choices made, each the maintainer's to change

1. **"Changed" means changed against what the destination stage holds
   now**: nothing there yet, or other content. §S.3 says "changed since the
   last verified baseline". These are the same thing only where what the
   destination holds was signed there by a key the suite names, so
   "same" is split in two (see the review below, finding 1): signed there
   by the reviewer — or at checked a listed checker — and not. A source
   that cannot be read counts as changed.
2. **"Served" is the session's existing notion**
   (`EinmoReview::was_opened`): the source was served, as it now stands, in
   this session, and the view now says "served". It is not evidence anyone
   read it or that it reached a screen, and it does not survive the
   session. For that reason `einmo-review-server plan`, which runs as a
   separate process each time, does not print the view.
3. **Words, not a percentage** (§S.3), and the cases that need a look and
   were not served are listed by name — quoted and escaped, the first
   twenty in the text, all of them in the API.
4. **Advisory.** Nothing is refused; `execute` does not consult it (§S.2:
   "the default is to show, not to forbid").
5. **Not shown**: the "flagged this session" and "agent marked not
   checked" lines of §S.3's sketch. The first needs the session to remember
   flags it has already carried out; the second needs `EIMP-12`'s claim.

## Independent review, 2026-12-30

A separate agent was given the branch and the specification, not the
reasoning above, and asked to break it. It worked on copies. Nine findings,
all reproduced by it; what was done with each:

| # | Finding | Now |
|---|---|---|
| 1 | "Same as verified holds now" trusted whatever was in the destination: an agent promotes to verified with a made-up passphrase, and the view tells the reviewer nothing is new | **Fixed.** "Same" counts as safe only where the destination carries that stage's stamp from a key the suite names; otherwise it is its own line, is listed by name, and turns the view yellow. Test: `coverage_tells_unopened_and_unchanged_from_unopened_and_changed` |
| 2 | "Opened" was reached with nothing displayed: holding `j` through 40 cases marked all 40; an event re-fetched the open case under the plan; another local process can fetch a body over the socket | **Part fixed.** The page waits a quarter second before fetching a selected case and does not fetch under the plan; run in Chromium: 41 presses without pause left 41 of 42 never served, and a case changed under the plan stayed listed. The word is now "served". **Open:** any client of the session can still fetch a body, and einmo cannot know what reached a screen — the page reporting "displayed" itself would be a claim by the page, which is the review record of §S.6 |
| 3 | A pending promotion whose source cannot be read vanished from the view | **Fixed.** The view is built from the plan's actions; such a case counts as changed and not served. Same test |
| 4 | JSON tables showed values the text does not say (`1e2` as `100.0`, a 22-digit integer as `1e+22`, `null` and `"null"` alike, the last of two equal keys) | **Fixed by removal.** `json-table` is gone; a cell is now always a piece of the text. Test: `render::tests` |
| 5 | Tables guessed for text that is not one: quoted TSV, prose with a comma, JSON fragments, CRLF | **Fixed.** Test: `render::tests`; prose checked in Chromium |
| 6 | The digest did not tell a header from a first row | **Fixed.** Test: `the_digest_tells_a_header_from_a_first_row`. **Open:** the digest covers the cells the server sent, not the section's name or the escaping the page applies |
| 7 | A 2000×100 table took the page 8 s to draw, again after every keypress | **Fixed in part.** At most 5000 cells; the open case is not redrawn unless its row in the list changed. Not re-measured |
| 8 | A case name could pass for a line of the view; the terminal client printed control characters raw | **Fixed.** Names are quoted and escaped by the server; the client passes the text through `cat -v`. The client itself was not run |
| 9 | A runtime file (`.einmo-review.sock.session`) was committed | **Fixed.** Removed from the branch and ignored |

Left open by the fixes themselves:

- **A stale pane — fixed later the same day, on `jia`.** Each row of the
  case list now carries a mark of the bytes of the case's artifacts
  (`EinmoReview::content_mark`, `content` in the row), so the page redraws
  the open case at the next session event after its file changes. Test:
  `a_case_row_says_when_the_content_under_it_changed`. A change on disk
  raises no event by itself; the redraw waits for the next one. As first
  written:
- **A stale pane.** The page no longer re-fetches the open case on every
  event, and a row in the case list does not say what a case's content is.
  A result that changes on disk under an open case, keeping its status, is
  therefore not redrawn until the case is selected again. The view still
  lists it as not served, and `execute` skips a source that changed after
  it was decided.
- **A suite that names no keys** has no "safe to sign unseen" line at all:
  every unserved case is listed. That is the intended reading of finding 1,
  and it is louder than before for such a suite.

## If this branch were merged: what changes, and for whom

**Merged into `jia` on 2026-12-30, on the maintainer's word** ("Yes, merge
it" for review coverage; "Accept post-quantum, merge it" for the stamp
format). The list below is what that merge changed.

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
- **A suite whose `einmo.toml` names no reviewer or checker key** is told
  every unserved case needs a look, since nothing in its destination stages
  is signed by a key it names.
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

**Date**: 2026-12-30 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The stale-pane limit left by the review fixes is fixed on
`jia`: a content mark in each case row.

**Date**: 2026-12-30 (merged)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Noted that the branch was merged into `jia` on the
maintainer's word of 2026-12-30.

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "Independent review, 2026-12-30": nine findings and what
was done with each; the description, choices 1–3 and 7, and the merge list
brought into line with the fixes.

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
