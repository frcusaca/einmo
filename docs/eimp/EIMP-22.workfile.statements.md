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
about = "division/**"
says  = "every result under division records an error"
holds = { section = "OUTPUT", every_line_starts_with = "error: " }
```

```text
$ einmo state <suite>
division-errors: every result under division records an error (about division/**)
  output    holds over 12 case(s)
  checked   FAILS for 1 of 12 case(s)
    division/by-zero.js: OUTPUT line 2 does not start with "error: ": "Infinity"
```

(The shape of the output; the names in this example are made up. The
end-to-end test holds the real wording.)

| What | Where | Tests |
|---|---|---|
| Statements: reading, the pattern, the checks, the verdict | `src/statement.rs` (public module `einmo::statement`) | 5 unit tests |
| `einmo state` (`--json`) | `src/cli.rs` (`cmd_state`) | 1 end-to-end test in `tests/cli.rs` |

## Choices made, each the maintainer's to change

1. **Eight checks**, each on one case: `equals`, `contains`, `lacks`,
   `every_line_starts_with`, `every_line_contains` (text of a named
   section); `column_sorted`, `column_unique` (a section that is a table,
   as the review page draws one); `status`. `EIMP-22.md` §S.12 also lists
   "every line matches" a pattern, a column that sums to another, and "a
   case exists for each of a listed set of inputs": **not built**. A
   pattern language would be a new dependency or a hand-written matcher;
   a sum re-spells numbers, which §S.5 forbids a rendering to do, and
   needs its own rule.
2. **No regular expressions.** `about` is a pattern of two wildcards,
   matched by fifteen lines in `statement::matches`.
3. **A statement about no case does not hold**, and `einmo state` exits 1
   for one that is about no case at any stage: it is far more often a
   mistyped pattern than a truth.
4. **"Every line" of a section with no lines fails.**
5. **Numbers are compared as written.** A column whose every cell is a
   plain decimal number (optional `-`, digits, optional fraction) is
   ordered as numbers, exactly, without converting to floating point; any
   other column is ordered as text, and a failure says which it was.
6. **A case that cannot be read is a counterexample**, not skipped.
7. **A file in `statements/` that is not exactly a statement stops the
   command.** An unknown key or check is an error, never ignored.
8. **Checked at every stage that holds a case** — output, checked,
   verified — not at one named stage. `generated/` and the flagged sinks
   are not looked at.
9. **Nothing is signed and no gate consults statements.** A statement can
   be edited at any time by anyone who can write the directory, and its
   verdict means what the file says now.

## Not built

- Statements in the coverage view and beside cases in the review page.
- Attesting a statement (a format change; `EIMP-22.md` §S.8).
- The worked example of a statement that needs real computation, as a
  case with its own evaluator — the route for theorems.
- A statement about one named section of dependent cases, or across two
  cases at once ("case A's result equals case B's").

## Not checked

- A real suite. The checks were chosen by guessing what one would want.
- No independent review of this branch yet.

## Last Updated

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
