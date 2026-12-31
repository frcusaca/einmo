# EIMP-22 workfile — the statements prototype

**Branch `eimp-22-statements-prototype`. Not merged. `EIMP-22` is a
`Draft`.** Built on 2026-12-30: asked what to build next for
"understanding by every means", the maintainer answered "do all one after
another"; this is the first of the four. Everything here is theirs to
change or discard.

It implements part of `EIMP-22.md` §S.12: statements are written, checked
and shown. Nothing is signed, and no file format changes.

## What it does

`statements/division-errors.toml` in a suite:

```toml
about = "division/**/*.js"
says  = "every js result under division records an error"
holds = { section = "OUTPUT", every_line_starts_with = "error: " }
```

Observed on a scratch suite of three cases:

```text
$ einmo state .
division-errors: every js result under division records an error (about division/**/*.js)
  einmo checks: every line of OUTPUT starts with "error: "
  output    FAILS for 1 of the 2 case(s) it is about (3 there)
    division/top.js: OUTPUT line 1 does not start with "error: ": "Infinity"
rising: quantities rise down the page (about prices/*.csv)
  einmo checks: OUTPUT column 2 never decreases, as plain decimal numbers, after 1 row(s) of headings
  output    holds over 1 of the 3 case(s) there
```

| What | Where | Tests |
|---|---|---|
| Statements: reading, the pattern, the checks, the verdict | `src/statement.rs` (public module `einmo::statement`) | 8 unit tests |
| `einmo state [<stage>]` (`--json`) | `src/cli.rs` (`cmd_state`) | 2 end-to-end tests in `tests/cli.rs` |

## Choices made, each the maintainer's to change

1. **Nine checks**, each on one case: `equals`, `contains`, `lacks`,
   `every_line_starts_with`, `every_line_contains` (text of a named
   section); `column_sorted_numeric`, `column_sorted_text`,
   `column_unique` (a section that is a table), with `header_rows`;
   `status`. `EIMP-22.md` §S.12 also lists "every line matches" a
   pattern, a column that sums to another, and "a case exists for each of
   a listed set of inputs": **not built**. A pattern language would be a
   new dependency or a hand-written matcher; a sum re-spells numbers,
   which §S.5 forbids a rendering to do, and needs its own rule.
2. **`about` is a shell-style pattern, component by component.** `*`
   within a component; a component that is exactly `**` stands for any
   number of components, none included. `**` inside a component, an empty
   component, `.` and `..` are refused. There is no way to write a
   literal `*`.
3. **A statement about no case does not hold**, and `einmo state` exits 1
   for one that is about no case at any stage.
4. **"Every line" of a section with no lines fails**, and so does a line
   holding a carriage return of its own.
5. **How a column is ordered is the statement's to say.** Numeric: every
   cell must be a plain decimal number (optional `-`, digits, optional
   fraction), compared exactly, without floating point. Text: code-point
   order. `column_unique` compares as text (`1` and `1.0` are two
   values). Headings are data unless `header_rows` says how many there
   are.
6. **A table, for a check, is the statement's own rule**: a row a line,
   cells divided by a tab if the first line has one and otherwise by a
   comma, every row as wide as the first, no double quote anywhere. It is
   not the review page's table view, which has size limits and refuses
   one-row tables.
7. **The check is printed in einmo's words** under the author's
   sentence, and is in the JSON: what was evaluated, whatever `says`
   claims.
8. **Nothing is left out in silence.** A case that cannot be read, or
   whose file was signed as another case, is a counterexample. A stage
   that cannot be walked, and an entry in a stage that is not a case,
   are reported and make the command exit 1. Anything in `statements/`
   that is not `<name>.toml` holding exactly a statement stops the
   command, as does a check that could not fail (`contains = ""`).
9. **Flagged cases are not looked at, and the line says how many the
   statement is about.** They do not stop it holding: a flagged case is
   out of the stage's flow by a reviewer's act. The maintainer may want
   them to block.
10. **Checked at every stage that holds anything**, or at the one named.
    `generated/` is refused. When a statement is about a different number
    of cases at each stage, a note says so.
11. **Nothing is signed and no gate consults statements.** A statement
    can be edited at any time by anyone who can write the directory, and
    its verdict means what the file says now.

## What a statement holding does not establish

- Anything about inputs that are not cases.
- Anything a reader would mean by the words beyond the characters:
  `lacks = "error"` holds over `Error`, over `ERROR`, and over a word
  written with a look-alike letter of another script or a soft hyphen in
  it.
- That the section is what the reader would call a table: a section with
  both tabs and commas is divided at the tabs.

## Independent review, 2026-12-30

A separate agent was given the code and the claims above and asked to make
a statement hold when its sentence is false. It reproduced each of these
with the built binary. Its scratch suites were in
`/yolo/tmp/reviewst-q7x3kz/` (cleared at the next slot start).

| # | Finding | Now |
|---|---|---|
| 1 | `division/**/*.js` was not about `division/top.js`, so the failing case was left out and the statement held | Fixed: `**` is a whole component standing for none or more. Unit and end-to-end tests |
| 2 | A stage that could not be walked vanished from the report, exit 0 | Fixed: `CANNOT BE READ`, exit 1. Tested (not as root) |
| 3 | A passing case's signed file copied over a failing case was accepted | Fixed: a counterexample. Tested |
| 4 | `column_sorted` fell back to text order because of one cell, so `10, 9, N/A` held, and a holding verdict did not say how it compared | Fixed: two checks, `_numeric` and `_text`; `column_sorted` is refused; `header_rows`; the check is printed in words. Tested |
| 5 | Flagged and dot-prefixed cases dropped out with a clean "holds" | Flagged: counted on the line, still holds (choice 9). Dot-prefixed and other non-cases: reported, exit 1. Tested |
| 6 | `contains = ""` held for everything | Fixed: refused. Tested |
| 7 | A lone carriage return hid text from "every line" | Fixed: a counterexample. Tested |
| 8 | A `says` with a line break forged report lines | Fixed: refused; and text einmo did not write is printed on one line. Tested for `says` |
| 9 | `err.TOML`, a name that is not text, and `.toml` were skipped or half-loaded | Fixed: each stops the command. Tested, except the name that is not text |
| 10 | A pattern of many `**` took exponential time | Fixed: matching is by table, not by trying every division. Tested |
| 11 | `column_unique` compares text while sorting compared numbers | Said in the check's words and here (choice 5) |
| 12 | "About no case" at one stage read as `holds: false` in JSON; differing counts between stages went unsaid | Fixed: a `state` of `holds`, `fails`, `no-case` or `unreadable`; a note on differing counts. Tested |
| 13 | A misspelt status word was accepted; table size limits leaked into checks; `equals` gave no hint about a final line break; `section = ""` accepted with `status` | Fixed and tested, each. Not changed: a stage directory that is a link is followed, as everywhere in einmo; tab before comma (said above); case and look-alike letters (said above) |

What the review found to hold: a tampered file is a counterexample;
duplicate keys, nested tables and wrong types stop the command; text and
JSON agree; nothing is written to the suite; 3000 cases took 6 seconds in
a debug build.

The reviewer's scripts were not re-run against the fixed build; the fixes
are held by the tests named above.

## Not built

- Statements in the coverage view and beside cases in the review page.
- Attesting a statement (a format change; `EIMP-22.md` §S.8).
- The worked example of a statement that needs real computation, as a
  case with its own evaluator — the route for theorems.
- A statement across two cases at once ("case A's result equals case
  B's").

## Not checked

- A real suite. The checks were chosen by guessing what one would want.

## Last Updated

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: After the independent review: thirteen findings and what
became of each; the choices rewritten for the pattern rule, the explicit
column checks, the check in einmo's words, and nothing left out in
silence; the example replaced with observed output.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
