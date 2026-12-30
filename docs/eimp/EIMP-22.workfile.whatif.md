# EIMP-22 workfile — the what-if prototype

**Branch `eimp-22-whatif-prototype`. Not merged. `EIMP-22` is a `Draft`.**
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
what-if: not part of the suite, and nothing here is attested. The suite was only read.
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
0 same, 2 moved, 0 new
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

## Not built

- The what-if pane in the review page and its server route (§S.13).
- Rendered views of a what-if result (§S.5), and statistics of what moved
  beyond the three counts (§S.11).
- `--json`.
- Cleaning up: the run's directory is left for the reviewer to read and
  to delete.

## Not checked

- A suite with dependent cases, perspectives, or a nested input tree.
- No independent review of this branch.

## Last Updated

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
