# EIMP-22 workfile — the what-if prototype

**Merged into `jia` on 2026-12-30 on the maintainer's word ("Yes, merge it"), from the branch `eimp-22-whatif-prototype`. `EIMP-22` is a `Draft`.**
Built on 2026-12-30 after the maintainer said what the goal's
"human/visual/sensual verification" means — understanding by every means,
"what-if changes" among them (`EIMP-22.md` §S.9). The maintainer was not
asked before this branch was made; it follows the pattern approved for the
other drafts ("Prototype on a branch"). Everything here is theirs to
change or discard.

It implements `EIMP-22.md` §S.10, the command only. It changes no signed
byte and no file format.

## What it does

```sh
# What does this case do on another input?
einmo what-if <suite> --command <evaluator> --case division.js --input my-variant.js

# What does my change to the code do to every result?
einmo what-if <suite> --command <another build of the evaluator> --diff
```

```text
what-if: not part of the suite, and nothing here is attested. einmo only read the suite; the evaluator was started in the copy.
  command tr a-z A-Z
  results in /tmp/einmo-what-if-…/results
~ a.txt: moved against checked (OUTPUT)
    --- checked OUTPUT
    +++ what-if OUTPUT
    @@ -1 +1 @@
    -one
    +ONE
~ b.txt: moved against checked (OUTPUT)
    --- checked OUTPUT
    +++ what-if OUTPUT
    @@ -1 +1 @@
    -two
    +TWO
0 same, 2 moved, 0 new, 0 gone
```

(As printed for a two-case suite whose evaluator is `cat`, run with
`--command 'tr a-z A-Z' --diff`. A case that does not move prints
`= b.txt: same as checked`.)

| What | Where | Tests |
|---|---|---|
| `einmo what-if` | `src/cli.rs` (`cmd_what_if`, `WhatIfArgs`) | 3 end-to-end tests in `tests/cli.rs` |

Tests: `a_what_if_run_shows_what_would_change_and_changes_nothing_in_the_suite`
(every file of the suite is compared byte for byte before and after),
`a_what_if_result_cannot_be_promoted_and_names_what_it_ran_on`,
`a_what_if_run_is_refused_inside_the_suite_or_half_named`. Also run by
hand with the built binary on a scratch suite.

## Choices made, each the maintainer's to change

1. **A copy of the inputs, outside the suite.** The run happens in a new
   directory (`--out`, or one made under the system's temporary directory)
   that holds a copy of `input/`. A directory inside the suite is refused.
   Large input trees are copied whole each time.
2. **The whole suite is always run**, even for one case, because a case
   whose result depends on another's needs that other from the same run
   (as `einmo generate` notes). With `--case`, only that case is reported.
3. **Compared with the furthest stage that holds the case** — verified,
   else checked, else output — unless `--against` names one. A case the
   suite holds nowhere is "new". `generated/` is never compared with: it
   is somebody's work in progress.
4. **Every section is compared**, not only INPUT and OUTPUT. With
   `--case` the INPUT section always differs, and is shown.
5. **What is left is not a suite.** The run's directories are renamed
   `inputs-used/` and `results/` and the empty stage directories removed,
   so `einmo promote` refuses the directory. The files in `results/` are
   ordinary generated artifacts carrying the computer key's generation
   stamp, as any generated file does: "unsigned", in §S.10's wording, is
   not accurate and the command says "nothing here is attested" instead.
   Someone can copy such a file into a suite's `generated/` by hand; that
   is no more than running `einmo generate` on an altered input would
   give them.
6. **The suite's own `einmo.toml` is not applied to the run**, except its
   time limit and walk depth. A suite whose results depend on other
   settings (perspectives, a separator) would see differences that come
   from that.
7. **It reports; it is not a gate.** It exits 0 when the run completed,
   whatever moved.
8. **`--case` takes one of the suite's existing inputs.** Asking about an
   input the suite does not have is refused; add it as a case.

## Independent review, 2026-12-30: what was fixed and what is open

A separate agent was given the branch and the claims above, not the
reasoning, and asked to break them. It reproduced eleven findings with the
built binary. **Several statements above were false as first written** —
"the suite was only read", "a directory inside the suite is refused",
"what is left is not a suite" — and are corrected here.

| # | What was wrong | Now |
|---|---|---|
| 1 | With `verified/` or `input/` a link (which einmo allows), `--out` pointed at the link's target wrote the run **into the verified stage** or into the inputs | **Fixed.** `--out` is compared with where the suite's root, `input/`, every stage directory and `notes/` really are |
| 2 | A refused `--out` inside the suite had already made its parent directories, and removed an existing empty directory (`notes/`, an empty stage) | **Fixed.** Everything is decided before anything is made; nothing is ever removed on a refusal |
| 3 | A run that was killed, or failed, left `input/` and `generated/`: a real suite, promotable | **Part fixed.** On every way out that unwinds, the directories are renamed. Artifacts of a run carry the suite name `what-if (not a suite)`, which a suite requiring its own name refuses. **Open:** a run killed by a signal still leaves a suite-shaped directory; and renaming `results/` and `inputs-used/` back by hand makes one again. "Cannot be promoted" is true of what a finished run leaves as it leaves it, and no more |
| 4 | The evaluator ran in the directory einmo was started in — an evaluator writing by a relative path wrote into the suite while the report said "only read" | **Fixed.** The evaluator is started in the copy's `input/`. The report now says "einmo only read the suite; the evaluator was started in the copy". An evaluator that writes by an absolute path writes where it likes, as under `einmo generate` |
| 5 | A held file that failed verification was passed over in silence for the stage below it, or called "new" | **Fixed.** Reported on its own line, not compared, and the command exits 1 |
| 6 | An evaluator that failed or was stopped by the time limit showed as an ordinary "moved", exit 0; "same" ignored the result's status | **Fixed.** Status is compared; a what-if result recording an error the suite's result does not is counted and the command exits 1 |
| 7 | A case the suite holds, for which the run produced nothing, was not mentioned | **Fixed.** Reported as "gone" and counted |
| 8 | `--against generated` was accepted and called everything "new" | **Fixed.** Refused; with `--against`, a case not at that stage says so |
| 9 | Case names and the command were printed raw | **Fixed.** Shown through the same escaping as the rest of the CLI |
| 10 | An input whose own name ends in `.einmo` was misnamed and could not be asked about | **Fixed**, not tested |
| 11 | A flagged case is compared with no mention of the flag; a 300 MB `--input` is read whole and diffed | **Open** |

Tests for 1, 2, 4:
`a_what_if_run_cannot_be_pointed_into_the_suite_by_a_link_or_a_refusal`;
for 5–8: `a_what_if_report_says_what_it_could_not_compare_and_what_failed`.
Not re-run: the reviewer's own scripts against the fixed build.

Choice 7 above is therefore changed: the command exits 1 when it could
not compare something or the evaluator failed, and 0 otherwise, whatever
moved.

## Not built

- The what-if pane in the review page and its server route (§S.13).
- Rendered views of a what-if result (§S.5), and statistics of what moved
  beyond the three counts (§S.11).
- `--json`.
- Cleaning up: the run's directory is left for the reviewer to read and
  to delete.

## Not checked

- A suite with dependent cases or perspectives. (A nested input tree was
  tried by the reviewer and works.)

## Last Updated

**Date**: 2026-12-30 (merged)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Merged into `jia` on the maintainer's word.

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "Independent review": eleven findings, what was fixed
and what is open; the example and "Not checked" corrected.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
