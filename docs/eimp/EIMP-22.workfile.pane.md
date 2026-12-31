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
directory was left in the temporary directory. The existing browser check and the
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
   whole on every run. A case that depends on another (`a++b`) has the
   whole copy run, since only that makes its comparison with the other.
4. **The copy is removed after the run.** `einmo what-if` keeps its
   directory for the reviewer; the pane has the result in hand.
5. **One run at a time for the whole server**, where §S.13 says per
   session: stricter, and simpler. A second gets 409. The place is held
   by the run, not by the request, so a client that goes away does not
   free it. Tested, and the abandoned-request case by hand.
6. **A time limit always applies**: 60 seconds, or the suite's per-case
   limit where that is shorter. A suite cannot lengthen it. Tested.
7. **A run is not journalled and counts for nothing.** It does not mark
   the case as opened, records no decision, sends no event.
8. **The pane starts from the suite's input as it is on disk now**
   (`GET …/cases/{id}/what-if`), with its size and SHA-256. "Unedited" is
   decided by the server, byte for byte: a text box that is not touched
   sends no input at all and the server runs the suite's own bytes. An
   input that is not text can be run and not edited.
10. **The copy is private**: mode 700, under a directory named for the
    server's process, made exclusively. A server that starts removes what
    servers that no longer exist left behind.
9. **Yellow and dashed.** The pane is drawn apart from the review, says
   on its face that nothing in it is signed, and its run button is not
   the green of a promotion.

## Independent review, 2026-12-30 and 31

A separate agent was given the code and the claims above. It reproduced
each of these with the built binaries; its scratch material was in
`/yolo/tmp/reviewpn-4d689fc2/` (cleared at the next slot start).

| # | Finding | Now |
|---|---|---|
| 1 | A client that disconnected freed the one-at-a-time place while its evaluator ran on: six abandoned requests, six runs at once | Fixed: the run holds the place. By hand: six abandoned requests, one start, five 409 |
| 2 | An untouched CRLF or lone-CR input was reported "edited" and "differs": a text box keeps no carriage returns | Fixed: an untouched box sends no input and the server runs the suite's bytes; the pane says when an input has carriage returns. Server test; browser check |
| 3 | After the list changed under an open pane, **run** ran a different case than the pane's title | Fixed: the pane is bound to the case's id when opened, and the list is not redrawn under it. Not re-run by hand |
| 4 | An unedited dependent case always "differed" (no DIFF section) | Fixed: the whole copy is run for a dependent. Tested |
| 5 | "The suite's input" was the INPUT section of the output artifact, not the file on disk | Fixed: the server gives the file's bytes and decides "unedited". Tested |
| 6 | A result arriving after close-and-reopen was shown beside text it was not run on; the button stayed disabled | Fixed: a result belongs to the pane that asked. Browser check for the reopened pane's state; the late arrival itself not re-run |
| 7 | A server stopped mid-run left a suite-shaped directory with a signed artifact | Part: the directory is now private (700) and swept when a server next starts with what-if on. It still exists until then, and `einmo verify` would still pass on it |
| 8 | The copy was world-readable, predictably named, and an existing directory was accepted | Fixed: 700, exclusive. By hand |
| 9 | Inside the copy the result carries the machine key's stamp ("nothing is signed" was not true there), and einmo follows a link the evaluator plants at `generated/` | Words corrected. The link is not fixed: it needs a hostile evaluator, which is not confined at all (below) |
| 10 | A copy that could not be removed was left in silence | Fixed: the answer says where it is and the pane shows it. Not tested |
| 11 | A suite could set any time limit, and a client chooses the suite | Fixed: 60 seconds is a cap. Tested |
| 12 | A `setsid` child outlives the limit; an input holding the section separator gets a message a page user cannot act on; the server prints the CLI's interrupt line | Not changed |

What the review found to hold: no request can change or add a command (a
case named with quotes and `$(…)` ran clean); the suite was identical
after every run, through linked stages and a `TMPDIR` inside the suite;
both routes need the token over TCP; markup in a result or case name made
no element and ran no script; keys in the pane recorded no decision.

## Known gaps

- **Any suite directory.** A client that can reach the server can open a
  session on any directory the server's user can read (`POST
  /einmo/sessions`, as before this branch) and so have the command run on
  a copy of that directory's `input/`. The command is fixed; where it runs
  is not.
- **The evaluator is not confined.** It is started in the copy, and can
  still read or write anything the server's user can, by an absolute path
  or by planting a link in the copy. That is true of `einmo generate` too.
- **A server killed mid-run** leaves its copy until a server next starts.
- The page keeps its place in the list by position, not by case: when the
  list changes, the chosen case can change with it. The pane no longer
  follows; the review's own panes still do (as on `jia`).
- The terminal client has no what-if.
- "From a result back to the code" (§S.13, third item) is not built.

## Last Updated

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: After the independent review: twelve findings and what
became of each; choices 3, 5, 6, 8 rewritten and 10 added; known gaps.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
