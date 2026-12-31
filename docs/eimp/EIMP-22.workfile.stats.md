# EIMP-22 workfile — the summary statistics prototype

**Branch `eimp-22-stats-prototype`, built on top of
`eimp-22-statements-prototype` (it uses that branch's exact decimal
comparison). Not merged. `EIMP-22` is a `Draft`.** Built on 2026-12-30,
the second of the four the maintainer asked for "one after another".
Everything here is theirs to change or discard.

It implements `EIMP-22.md` §S.11 as a command. Nothing is signed, no
file format changes, and the suite is only read.

## What it does

Observed on a scratch suite of three cases (two of them tables), with one
case changed since it was checked:

```text
$ einmo stats . output --against checked --tables
output: 3 case(s)
  status          normal 3 of 3
  could not use   0 of 3
  OUTPUT          55 byte(s) and 8 line(s) in the 3 read; the largest is prices/fruit.csv (29 byte(s))
  tables          2 of 3 have an OUTPUT the review page draws as a table
    prices/fruit.csv: 3 row(s), 2 column(s)
      column 1: 3 distinct of 3, 0 empty; not all plain numbers
      column 2: 3 distinct of 3, 0 empty; least 1.50, greatest 10, middle 9
    prices/odd.tsv: 3 row(s), 2 column(s)
      column 1: 3 distinct of 3, 0 empty; not all plain numbers
      column 2: 3 distinct of 3, 1 empty; not all plain numbers
against checked: 2 the same, 1 differ, 0 only at output, 0 only at checked, 0 could not be compared
```

| What | Where | Tests |
|---|---|---|
| Column and table summaries | `src/stats.rs` (public module `einmo::stats`) | 3 unit tests |
| `einmo stats` (`--against`, `--tables`, `--json`) | `src/cli.rs` (`cmd_stats`) | 1 end-to-end test in `tests/cli.rs` |

## Choices made, each the maintainer's to change

1. **No mean, no sum, no standard deviation.** Each is a number the text
   does not contain, and writing one means choosing a rounding. The
   least, greatest and middle are cells of the column, shown as written
   (`1.50` stays `1.50`). For an even number of cells the two middle
   cells are both shown and not averaged.
2. **A column is numeric only if every cell is a plain decimal number.**
   One other cell — a header, an empty cell, `n/a`, `1e3` — and the
   column gets no numeric summary at all, and says so. A cell with a
   leading zero on a whole part (`000`, `07`) is such a cell: it is the
   tail of `1,000` divided at its comma far more often than a number.
   The renderer does not guess at header rows (`EIMP-22.md` §S.5), so
   neither does this: `--header-rows 1` says it, the report says that it
   was told, and with `--tables` prints the rows it left out.
3. **Only the OUTPUT section** is measured and looked at for a table.
   Whether a result is a table does not depend on `--header-rows`.
4. **Every number says what it is out of, and nothing in the stage goes
   unmentioned.** A case that cannot be read, and one whose file was
   signed as another case, are counted apart and named. Flagged cases are
   counted on their own line. Anything else — a dot-file, a file not
   ending `.einmo`, a link that leads nowhere, a pipe, an empty directory
   — is named as not a case. A stage that is there and cannot be walked,
   or is a link that leads nowhere, is an error; one that is not there is
   said not to be.
5. **`generated` is refused** as the stage or as `--against`, as is
   `--against` the stage itself.
6. **The comparison is this command's own**: INPUT and OUTPUT, case name
   by case name, over every name at either stage. A file that cannot be
   read or was signed as another case is "could not be compared", never
   "the same". A flagged case is counted as flagged, never as "only at"
   the other stage. The eight counts add up to the number of names.
7. **Exit 1 when anything was left out of the numbers** (an unusable
   file, an entry that is not a case, a case that could not be
   compared), as `einmo state` does; 0 otherwise. JSON says `left_out`.

## Independent review, 2026-12-31

A separate agent was given the code and the claims. It reproduced each of
these with the built binary; its scratch suites were in
`/yolo/tmp/reviewst-k7q3zx9/` (cleared at the next slot start).

| # | Finding | Now |
|---|---|---|
| 1 | `--against` counted a file signed as another case as "the same" | Fixed (choice 6). Tested |
| 2 | `1,000` in a comma table summarized as two numeric columns | Part: the `000` column is no longer numeric; the first still is. Each table line says `csv` or `tsv`, and a csv table carries a warning. `0,95` and `3,10` are still two numeric columns |
| 3 | A flagged case reported as "only at" the other stage; the line did not say what it was out of | Fixed. Tested |
| 4 | `--header-rows` changed the table count in silence and did not show what it left out | Fixed. Tested |
| 5 | A dangling link, a pipe and an empty directory went unmentioned | Fixed. Tested, but for the pipe |
| 6 | A stage that is a dangling link read as empty; a missing stage as "0 cases" | Fixed. Tested |
| 7 | `--against` the same stage accepted | Refused. Tested |
| 8 | A file not ending `.einmo` counted as a case, and made `--against` abort | Fixed. Tested. `sub/flagged/…` below the top of a stage is still an ordinary case: einmo's sink is at the top only. A `.section.sig` seal is still listed as not a case |
| 9 | Exit 0 whatever was left out | Changed (choice 7). Tested |
| 10 | Ties resolved by position without saying so; "distinct" is of text | Said in the report. Not changed: a numeric heading with `--header-rows 0` is data; a leading BOM makes a column not numeric without a reason given; a table over the renderer's size limit is not counted as a table and nothing says so; a non-UTF-8 name is lossy in JSON |

What the review found to hold: the ordering of decimals against Python's
`Decimal` over 40 random columns; the middle of an even count given as
two cells; columns never merged across cases; damaged files all counted
and named; names with control characters shown safely; nothing in the
suite changed.

## Not built

- Statistics in the review page (`EIMP-22.md` §S.11 "beside the case
  list").
- "Cases whose result is an outlier for its directory" — it needs a
  definition of outlier, which is the maintainer's to give.
- Signer counts per stage: `einmo census` already gives them.
- A histogram of sizes.

## Not checked

- A real suite, or one with thousands of cases.
- The fixes have not been reviewed a second time.

## Last Updated

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: After the independent review: ten findings and what became
of each; choices 2 to 7 rewritten.

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: After the statements review: flagged cases, entries that are
not cases, files signed as another case, and `--header-rows`.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
