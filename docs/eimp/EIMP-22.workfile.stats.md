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
   One other cell — a header, an empty cell, `n/a`, `1e3`, `1,000` — and
   the column gets no numeric summary at all, and says so. In the example
   above that is why `prices/odd.tsv` column 2 has none: its first line
   is `qty`. The renderer does not guess at header rows (`EIMP-22.md`
   §S.5), so neither does this: `--header-rows 1` says it, and the
   report then says that it was told.
3. **Only the OUTPUT section** is measured and looked at for a table.
4. **Every number says what it is out of, and nothing in the stage goes
   unmentioned.** A case that cannot be read, or whose file was signed as
   another case, is counted as "could not use" and named. Flagged cases
   are counted on their own line. An entry that is not a case is named.
   A stage that is there and cannot be walked is an error.
5. **`generated` is refused** as the stage or as `--against`, as `einmo
   what-if --against` refuses it.
6. **The comparison is the one `einmo compare` makes** (input and output
   sections), counted.
7. **The command always exits 0 when it could count.** Numbers are not a
   verdict.

## Not built

- Statistics in the review page (`EIMP-22.md` §S.11 "beside the case
  list").
- "Cases whose result is an outlier for its directory" — it needs a
  definition of outlier, which is the maintainer's to give.
- Signer counts per stage: `einmo census` already gives them.
- A histogram of sizes.

## Not checked

- A real suite, or one with thousands of cases.
- No independent review of this branch of its own. The review of the
  statements prototype (`EIMP-22.workfile.statements.md` §"Independent
  review") found four ways of leaving a case out in silence; the same
  four were then closed here and are in the end-to-end test.

## Last Updated

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: After the statements review: flagged cases, entries that are
not cases, files signed as another case, and `--header-rows`.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
