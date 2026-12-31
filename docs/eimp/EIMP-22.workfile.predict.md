# EIMP-22 workfile — the prediction prompt prototype

**Branch `eimp-22-predict-prototype`. Not merged. `EIMP-22` is a `Draft`.**
Built on 2026-12-31, after the four prototypes the maintainer asked for;
this one was not asked for by name. It is the remaining "no format
change" part of `EIMP-22.md` (§S.4). Everything here is the maintainer's
to change or discard.

With prediction on, the review page shows a case's input, withholds its
result, and asks the reviewer what they expect. The result is shown once
they have written something, or chosen to see it without. Beside the
result the page shows what they wrote, and they mark it "matched" or
"surprised". Off unless the reviewer turns it on (`e`).

| What | Where | Tests |
|---|---|---|
| The input without the result, not counted as served | `src/review.rs` (`input_only`), `src/review_server.rs` (`case_input`, `GET /einmo/{session}/cases/{id}/input/{stage}`) | 1 test |
| The prompt, the tally | `src/dhtml/review.html` (`drawPredict`, `reveal`, `withheld`) | `scripts/review_page_predict_check.js`, run by hand in a browser |

Run by hand on 2026-12-31 in headless Chromium against a scratch suite of
three cases: with prediction off the page is as before; turned on, the
next case opened shows its input and not its result, and no request for
the result leaves the page; `c` and `d` send nothing meanwhile; an empty
prediction reveals nothing; after a prediction the result is shown with
the prediction beside it as written (markup in it stays text); the tally
counts predicted, matched, surprised and shown-without-predicting; a
case predicted once is not asked about again. The screenshot was looked
at.

## Choices made, each the maintainer's to change

1. **Free text only.** The "choice among near-misses" form of §S.4
   needs an evaluator that makes near-misses, and is not built.
2. **Every case opened while prediction is on is asked about**, where
   §S.4 says a sample weighted toward changed and uncertain cases. The
   reviewer controls how many by turning it on and off and by "show it
   without predicting", which is counted. No sampling is built.
3. **Withheld means not fetched.** The page asks the server for the
   input alone; the result is not in the page until revealed. The
   session's coverage view does not count a withheld case as served.
4. **Nothing is promoted while withheld**: `c`, `v` and the diff are
   refused by the page. Flagging and undo are not. This is the page's
   rule only: the server would still take the decision from any client.
5. **The match is the reviewer's own judgement.** einmo does not compare
   the prediction with the result.
6. **Nothing is recorded.** What was predicted, and whether it matched,
   lives in the page until it is reloaded. A record is §S.6, a format
   change and the maintainer's decision.
7. **A case is asked about again if its files change** (the prediction
   is kept by case and content mark).
8. **The case on screen when prediction is turned on is counted as shown
   without predicting**: its result was already seen.

## What a prediction does not establish

- That the reviewer predicted honestly, or at all carefully: any text
  reveals the result.
- That they did not already know the result: the case list shows a
  "diff" badge, the terminal and another tab show everything.
- Anything to anyone else: it is not recorded or signed.

## Not built

- Near-miss choices; sampling; the terminal client; a record (§S.6);
  the specification reference from an agent's claim (`EIMP-12`).

## Not checked

- No independent review of this branch yet.
- Only Chromium.
- A list refresh while a prediction is being typed (the box is meant to
  keep its text unless the case's content changed; not exercised).

## Last Updated

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
