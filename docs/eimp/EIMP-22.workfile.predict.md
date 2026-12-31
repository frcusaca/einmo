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
2. **Every case not yet shown in this page is asked about while
   prediction is on**, where §S.4 says a sample weighted toward changed
   and uncertain cases. The reviewer controls how many by turning it on
   and off and by "show it without predicting", which is counted. No
   sampling is built.
3. **Withheld means not fetched.** The page asks the server for the
   input alone; the result is not in the page until revealed. The
   session's coverage view does not count a withheld case as served.
4. **With prediction on, the page promotes nothing it has not shown.**
   `c`, `v`, the diff and kick are refused on a withheld case, and the
   plan is not executed while it promotes a case this page has not
   shown (decided earlier, or by another client). Flagging and undo are
   allowed. Turning prediction off over a withheld case fetches and
   shows its result. This is the page's rule only: the server would
   still take a decision from any client.
5. **The match is the reviewer's own judgement.** einmo does not compare
   the prediction with the result. A mark can be changed, and the page
   says how many times it was.
6. **Nothing is recorded.** What was predicted, and whether it matched,
   lives in the page until it is reloaded. A record is §S.6, a format
   change and the maintainer's decision.
7. **One entry a case, made when its result is first let onto the
   page**: a prediction, or "shown without predicting" however it came
   to be shown. A case is asked about once. If its files change
   afterwards — by the reviewer's own promotion or otherwise — it is not
   asked about again; the prediction stays, with a note that the files
   have changed since.
8. **The reviewer's words are shown back as typed**, as text and never
   as markup. They are not passed through the page's filter for
   invisible characters: they are the reviewer's own.

## Independent review, 2026-12-31

A separate agent was given the code and the claims. It reproduced each of
these in headless Chromium; its scripts were in
`/yolo/tmp/reviewpr-k7q2x9/` (cleared at the next slot start).

| # | Finding | Now |
|---|---|---|
| 1 | Prediction turned off over a withheld case left the result hidden and promotable; turned on again, the case was counted "shown without predicting" though never shown | Fixed: turning it off or on draws the case again, and the count is made only when a result is painted. Browser check |
| 2 | A promotion changed the case's content mark, so it was asked about again and counted twice — the second time after the result was seen | Fixed (choice 7). Not re-run through a promotion in a browser |
| 3 | The plan promoted a withheld case decided by another client; kick acted on a withheld case | Fixed (choice 4). Not re-run in a browser |
| 4 | A slow response painted a result beside an open "what do you expect" box | Fixed: a drawing superseded by a later one paints nothing. Not re-run with a delayed response |
| 5 | `scripts/review_page_check.js` failed: its stand-in page has no `classList.toggle` | Fixed: not used. The check passes |
| 6 | A mark could be changed without a trace | Said on the page (choice 5) |

What the review found to hold: in the plain flow only the input was
requested and the result's text was nowhere in the page, through rapid
movement, the plan, flagging and events; text being typed survived
events; the input route needs the token, gives the body route's errors
for a missing or damaged file, returns the input unchanged, and leaves
the case listed as never opened.

Found on the way and not this branch's: the page's **claim** button gets
a 400 from the server (the same on `jia`).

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

- The fixes have not been reviewed a second time; three of them were
  not re-run in a browser (table above).
- Only Chromium.
- A case with a result at checked and none at output; a case with no
  result.

## Last Updated

**Date**: 2026-12-31 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: After the independent review: six findings and what became
of each; choices 2, 4, 5, 7 rewritten, 8 replaced.

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
