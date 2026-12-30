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
- Scope: **§S.3 only**, the coverage view — the part of `EIMP-22` that
  changes no file format.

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

State at the last commit: 714 tests pass (`cargo nextest run --workspace`);
clippy, `cargo fmt --check` and rustdoc with `-D warnings` are clean.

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

## Not built

Everything else in `EIMP-22`: prediction prompts (§S.4), rendered
perspectives for pictures, tables and sound (§S.5), the signed review
record (§S.6, a format change), and the optional gate policy (§S.7).

## Last Updated

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created: the coverage-view prototype, its five choices, what
was and was not run, and that the maintainer was not asked before this
branch was made.
