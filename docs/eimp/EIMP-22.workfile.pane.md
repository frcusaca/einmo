# EIMP-22 workfile — the what-if pane prototype

**Branch `eimp-22-pane-prototype`. Not merged. `EIMP-22` is a `Draft`.**
Built on 2026-12-30, the third of the four the maintainer asked for "one
after another". Everything here is theirs to change or discard.

It implements the first item of `EIMP-22.md` §S.13: a what-if pane beside
a case. **This is the first time the review server runs an evaluator**,
which is why it is on its own branch, apart from the statements and
statistics prototypes.

## What it does

```sh
einmo-review-server serve --what-if-command '<evaluator>' <suite>
```

In the page, `w` opens a pane on the chosen case's input. **run** sends
the text; the server runs that one case on it in a copy outside the suite
and answers with the result, how it differs from what the suite holds, and
the result as a table where it is one.

| What | Where | Tests |
|---|---|---|
| One case run on an edited input | `src/what_if.rs` (`run_one`) | through the server tests |
| The two routes, the one-at-a-time lock | `src/review_server.rs` (`what_if_available`, `what_if_case`) | 2 tests there |
| The flag | `src/bin/einmo_review_server.rs` (`--what-if-command`) | none of its own |
| The pane | `src/dhtml/review.html` | `scripts/review_page_whatif_check.js`, run by hand in a browser |
| Shared with `einmo what-if` | `src/cli.rs` (`outside_the_suite`, extracted unchanged) | the existing what-if tests |

Run by hand on 2026-12-30 against a scratch suite of two cases, in
headless Chromium: the pane opened on the input; an unedited run was "the
same as output"; an edited run said which sections differ and showed the
added lines; letters typed in the pane recorded no decision; Escape closed
it; every file of the suite had the same SHA-256 before and after; no
directory was left under `/tmp`. The existing browser check and the
node-only page check both passed against a server started without the
flag.

## Choices made, each the maintainer's to change

1. **The command comes from whoever starts the server, not from the
   suite.** `EIMP-22.md` §S.13 says "only the command the suite configures
   (`[suite] command`)". This prototype takes it from a flag instead: a
   command in `einmo.toml` arrives with the branch under review, so a
   reviewer who opened someone else's branch and clicked **run** would
   execute what that branch's author wrote. A flag is typed by the person
   whose machine it is. It also adds no key to `einmo.toml`. The spec's
   form stays an open question there.
2. **A request cannot name a command**, and the server started without
   the flag answers 403 to a run. Tested.
3. **One case, not the suite.** Every input is copied (the evaluator may
   read its neighbours) and one is evaluated. A large suite is copied
   whole on every run.
4. **The copy is removed after the run.** `einmo what-if` keeps its
   directory for the reviewer; the pane has the result in hand.
5. **One run at a time for the whole server**, where §S.13 says per
   session: stricter, and simpler. A second gets 409. Tested.
6. **A time limit always applies**: the suite's per-case limit, else 60
   seconds. Not tested here; the limit itself is the evaluator's, tested
   where `einmo generate` is.
7. **A run is not journalled and counts for nothing.** It does not mark
   the case as opened, records no decision, sends no event.
8. **The pane starts from the input as the suite holds it at output**, so
   a case with no result yet cannot be what-iffed from the page.
9. **Yellow and dashed.** The pane is drawn apart from the review, says
   on its face that nothing in it is signed, and its run button is not
   the green of a promotion.

## Known gaps

- **Any suite directory.** A client that can reach the server can open a
  session on any directory the server's user can read (`POST
  /einmo/sessions`, as before this branch) and so have the command run on
  a copy of that directory's `input/`. The command is fixed; where it runs
  is not.
- **The evaluator is not confined.** It is started in the copy, and can
  still read or write anything the server's user can, by an absolute path.
  That is true of `einmo generate` too.
- The terminal client has no what-if.
- "From a result back to the code" (§S.13, third item) is not built.
- No independent review of this branch yet.

## Last Updated

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
