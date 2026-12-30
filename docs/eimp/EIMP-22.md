---
eimp: D22
title: Helping the reviewer check their understanding, and recording the review
author: Claude Code (Fable 5.2) <noreply@anthropic.com>
status: Draft
type: Standards
created: 2026-12-28
supersedes: []
begun: [ ]
---

# EIMP-22: Helping the reviewer check their understanding, and recording the review

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.**

## Abstract

Einmo's signatures say that a reviewer attested. They say nothing about what
the reviewer looked at, and the review tools do little to help a person
find out whether they actually understand the software in front of them.
This EIMP proposes four things for the review loop: a **coverage view**
shown before attesting (what changed, what was opened, what the agent said it
did not check); **prediction prompts**, where the reviewer says what a case
should produce before seeing what it did; **rendered perspectives**, so
results can be looked at as pictures, tables, or sound rather than only as
text; and a **review record** — a structured, signed account of what the
tool showed and what the reviewer did, bound to the attestation.

This is a **Draft written to give the maintainer something concrete to
correct.** The standing goal (2026-12-28) says einmo should facilitate
"human/visual/sensual verification of software (making it easier for human
to comprehensively check their understanding of the software)". What that
should mean in practice is the maintainer's to say; this is one reading of
it, with the parts that are opinion marked as such.

## Motivation

What a reviewer has today (`jia`, 2026-12-28): a worklist of cases, each with
its stages side by side and the sections that differ; three orderings (full,
random, new-or-broken); promote, retract, and flag-with-reason; text
perspectives over a section (`Perspective`, a `fn(&str) -> String`); a
server, a terminal client, and a web page that has been stale since the
fourth stage was added.

Four things are missing, and each is a way a careful person still ends up
attesting to something they did not understand.

1. **Nothing separates what was looked at from what was not.** A reviewer who
   opens twelve of two hundred cases and promotes all two hundred produces
   exactly the artifacts of one who read every one. The tool knows the
   difference and discards it.
2. **Reading a result is not the same as knowing whether it is right.** Shown
   an input and an output together, almost everyone finds the output
   plausible. The reviewer's own model of the software is never put to a
   test, so its errors are never found.
3. **Everything is text.** A layout, a waveform, a state machine, a table of
   numbers — shown as serialized text, each asks the reviewer to do the
   rendering in their head. Mistakes that would be obvious to the eye or ear
   are invisible.
4. **Nothing connects the review to the attestation.** The signature covers
   the bytes. What was displayed, in what form, and what the reviewer did
   are not recorded anywhere, so later nobody — including the reviewer — can
   say what the attestation rested on.

**After this EIMP**, before attesting a reviewer sees what they have and have
not examined; can be asked to commit to an expectation before seeing a
result; can look at results in the form suited to them; and the attestation
carries a record of all of that.

## Impact Overview

### Einmo Library User Experience changes

- `EinmoReview` gains coverage queries (`coverage()`), prediction sessions
  (`next_prediction()`, `answer_prediction()`), and a `ReviewRecord` produced
  at execution.
- `Perspective` gains a typed, rendered form alongside the existing text
  transform; existing perspectives are unchanged.
- `TestConfig` gains optional review requirements
  (`with_minimum_opened_fraction`, `with_predictions_required`), off by
  default.
- New `Problem` variants report a verified attestation whose record is
  missing or below a configured requirement.

### Einmo Integration changes

- **Review server, TUI, page:** a coverage panel; a prediction mode;
  rendered perspectives; a confirmation step that names anything being
  attested unopened. This is most of the visible work, and it includes
  bringing the page up to the four-stage model.
- **File format:** a review record stored with the suite, and its digest in
  the `stage:verified` stamp — in the envelope version shared with
  `EIMP-81`, `EIMP-91`, `EIMP-02`, and `EIMP-12`. §S.3–§S.5 need no format
  change and can ship first.
- **CLI:** `einmo review coverage`, `einmo review record show`; `einmo
  promote checked to verified` outside the review loop produces a record
  that says so.
- **Configuration:** `[review]` requirements; a registry of renderers.
- **Evaluator authors:** may supply renderers for their output types.

### Einmo Development changes

- The review session becomes the owner of an event log: what was served to
  the reviewer, in which rendering, and what came back. Today that knowledge
  is spread across the server's handlers and discarded.
- Renderers run code over results and produce what a human will trust, so
  they sit inside the trust boundary: what was displayed must be reproducible
  from recorded inputs, and its digest is recorded.
- A record is a claim by the tool about a session. Every statement in the
  docs and UI about it must be worded as "the tool showed", never "the
  reviewer saw" — pinned by test, as `EIMP-41` did for today's claims.

### Migration

None for §S.3–§S.5. For the record (§S.6): additive and opt-in. Existing
verified artifacts have no record and are reported as "no review record";
they gain one only by being re-attested (`EIMP-91` §S.5).

## Specification

### S.1 — Scope, dependencies, and non-claims

Owns: the coverage view; prediction prompts; rendered perspectives; the
review record and its binding.

Depends on: `EIMP-1` (the review loop, awaiting sign-off) and its page;
`EIMP-12` (the agent's claim, including "what I did not check", is the most
useful input to the coverage view); `EIMP-02` (the touch is requested on the
confirmation step this EIMP designs); `EIMP-81`/`EIMP-91` (format, gate).

**What a review record will not establish:**

- **That the reviewer read, understood, or thought.** It records that the
  tool displayed something and received an input. A person can open every
  case with their eyes shut.
- **That the display was faithful**, on a machine the reviewer does not
  control.
- **Anything about a review done outside the tool.** A reviewer who reads the
  files in an editor and then signs is doing real review that leaves no
  record. The record must say "no review record", not "not reviewed".

What it does establish is narrower and still worth having: a floor. An
attestation over two hundred cases with twelve opened is *visibly* that, to
the reviewer before they sign and to everyone after.

### S.2 — Proposed steady state — look, predict, see coverage, attest with a record

Terms:

- **Opened** — the tool served a case's result to the reviewer's session.
- **Coverage** — for the batch about to be attested: which cases are
  changed since the last verified baseline, opened, predicted, flagged, and
  named by the agent as unchecked.
- **Prediction** — the reviewer's stated expectation for a case, given before
  its result is shown.
- **Renderer** — a perspective that turns a section into a displayable form
  of a declared media type.
- **Review record** — the session's structured account, signed with the
  attestation.

The lifecycle:

1. **Open the review.** The worklist leads with what changed since the last
   verified baseline, deepest differing cases first, with the agent's claim
   beside each (`EIMP-12`).
2. **Look.** Each case is shown through the perspectives registered for its
   type — text diff, and any renderers. The session logs what was served.
3. **Predict (optional, or required by policy).** For some cases the tool
   shows the input and asks what the result should be before showing it.
4. **See coverage.** Before attesting, a panel: changed and opened; changed
   and *not* opened; unchanged; predictions matched and missed; the agent's
   "not checked" items and whether each was opened.
5. **Attest.** The confirmation names what is being attested unopened, if
   anything, and asks for the reviewer's key (and touch, `EIMP-02`). The
   record is written and its digest goes into the stamp.
6. **Later.** `einmo review record show` answers "what did this attestation
   rest on?" for anyone, including the reviewer a year on.

Nothing here blocks an attestation by default. Every requirement is opt-in
policy (§S.7); the default is to *show*, not to forbid.

### S.3 — The coverage view (no format change)

Computed from the session and the suite; shown in the server's API, the TUI,
the page, and `einmo review coverage`:

```text
attesting 200 case(s) to verified
  changed since last verified   14    opened 14
  unchanged                    186    opened  3
  agent marked "not checked"     2    opened  2
  flagged this session           1
  never opened                 183   (all unchanged)
```

The important line is the last one's parenthesis. "183 never opened, all
unchanged since you last verified them" is a reasonable thing to attest.
"9 never opened, 4 of them changed" is not, and the tool should say so in
those words rather than as a percentage.

Two rules the prototype's review added
(`EIMP-22.workfile.prototype.md` §"Independent review", findings 1 and 2):

- **"Unchanged" needs a signer.** A case is unchanged only where the
  baseline it matches was signed by a key the suite names. Content that is
  merely present in the destination proves nothing: anything able to write
  the directory can put it there.
- **"Opened" is no more than "served"** until the review record of §S.6
  exists. The tool knows what it sent, not what reached a screen, and the
  view should use the weaker word.

### S.4 — Prediction prompts (no format change)

For a case in prediction mode the tool shows the INPUT section (and the
specification reference from the agent's claim, if any), withholds OUTPUT,
and asks the reviewer to commit:

- **free text** — the reviewer writes what they expect, then compares by eye
  against the revealed result and marks *matched* or *surprised*; or
- **choice** — where the evaluator's author supplies a way to produce
  near-miss alternatives, the reviewer picks among the real result and
  plausible wrong ones.

A *surprised* is the valuable outcome. Either the software is wrong, and the
reviewer flags it; or the reviewer's model was wrong, and they have just
learned something about the software before vouching for it. Both are what
review is for, and neither happens when input and output arrive together.

Which cases: by default a sample weighted toward changed cases and toward
whatever the agent marked uncertain. Never all of them — predicting two
hundred cases is not review, it is punishment.

**Opinion, flagged as such:** this is the part of the proposal most directly
aimed at "check their understanding", and the part most likely to be found
annoying. It should ship off by default and earn its place.

### S.5 — Rendered perspectives (no format change)

A renderer declares what it accepts and what it produces:

```rust
pub struct Renderer {
    pub name: &'static str,
    pub of: PerspectiveOf,            // Input | Output | a named section
    pub produces: MediaType,          // text, html fragment, svg, png, audio, table
    pub render: RenderFn,             // pure: section bytes -> rendered bytes
}
```

Rules, because a renderer decides what the human believes:

- **Pure and deterministic.** Same section bytes, same rendered bytes. The
  record stores the digest of what was shown.
- **The text is always available.** A rendering is an additional view, never
  a replacement; the reviewer can always see the bytes being attested.
- **A rendering shows only what the text says.** A renderer that reads the
  text into values and writes them out again shows its own spelling of
  them: the prototype's JSON table drew `1e2` as `100.0` and `null` like
  `"null"`, and was removed (same review, finding 4). Where a rendering is
  text, each piece shown is a piece of the section.
- **Sandboxed display.** Rendered HTML and SVG are shown without script
  execution or network access.
- **Difference views are renderer-specific.** Two images are compared as
  images (side by side, overlaid, blinked); two tables cell by cell.

This is what "visual" and "sensual" can concretely mean: a result that *is*
a picture is looked at as a picture, one that *is* a sound is heard, and one
that is a table is read as a table. Which renderers einmo itself ships
(likely: table, JSON tree, image, side-by-side text) and which belong to
evaluator authors is an open question.

### S.6 — The review record and its binding (format change)

One record per attestation batch:

```toml
[session]
tool      = "einmo review-server 0.x"      # what produced this record
started   = "…"
attested  = "…"
mode      = "new-or-broken"

[coverage]            # the numbers from §S.3, as shown to the reviewer
[[case]]
id         = "…"
changed    = true
opened     = true
shown      = [ { perspective = "text-diff", digest = "…" },
               { perspective = "table",     digest = "…" } ]
prediction = "matched"            # matched | surprised | none
```

The record's digest is placed in each `stage:verified` stamp made in the
batch, alongside the claim digest (`EIMP-12` §S.6) and under the same
presence assertion (`EIMP-02` §S.4), so one touch covers artifacts, claim,
and record together. A promotion made outside the review loop writes a
record whose `tool` says so and whose coverage is empty.

Deliberately **not** recorded: wall-clock time per case, scroll position,
keystrokes, or anything else that measures the person rather than the
review. Time-on-case would be easy to add and would turn a review aid into
a monitoring tool; it also measures nothing reliable.

### S.7 — Optional policy

Off by default. A repository may require, at the verified gate:

- a review record is present;
- every case *changed* since the last verified baseline was opened;
- at least N predictions were made in the batch.

Each is reported as its own `Problem`, naming the artifact and the shortfall.
There is deliberately no "minimum fraction of all cases opened": it invites
opening cases to satisfy a number.

### S.8 — Protocol decision gate (@human)

§S.6 only; shared with `EIMP-81`, `EIMP-91`, `EIMP-02`, `EIMP-12`. The
maintainer approves or amends: the record schema; what is and is not
recorded (§S.6's exclusions); where the record lives; its digest's place in
the stamp; and the wording of what a record does and does not establish.

## Test Plan

- **Coverage** — computed correctly for a hand-built session: changed and
  opened, changed and unopened, unchanged, flagged; the "never opened"
  breakdown distinguishes changed from unchanged.
- **Prediction** — OUTPUT is not served before an answer is committed
  (tested at the server API, not just the UI); the sample is weighted as
  specified and is never the whole batch by default; an answer cannot be
  revised after the reveal.
- **Renderers** — determinism (same bytes in, same digest out); the text view
  is always offered; rendered HTML/SVG is served with script and network
  disabled.
- **Record** — matches the session's events; its digest is in each stamp of
  the batch; altering the record fails verification; a promotion outside the
  loop yields a record that says so.
- **Policy** — each requirement off by default; each failure its own
  problem.
- **Claims** — the README never says "the reviewer saw"; pinned by test.
- **Comprehensive test** — a session over a suite with changed and unchanged
  cases: open some, predict one and be surprised, flag it, view coverage,
  attest; the record shows all of it; the verified gate passes without
  policy and fails with "changed cases must be opened" naming the unopened
  one.

Not testable: whether any of this makes reviews better. That needs the
maintainer to use it on real work and say. A plan item asks for exactly
that before anything here is called done.

## Rejected Alternatives

### A. Require every case to be opened before attesting

Simple and enforceable. Rejected as a default: it is satisfied by clicking,
it punishes the reasonable case of two hundred unchanged results, and it
teaches the reviewer that the tool's requirements are obstacles.

### B. Record time spent per case

See §S.6. Unreliable as a signal and corrosive as a practice.

### C. Seed known-wrong results to test the reviewer's vigilance

Used in other inspection work, and it does measure something. Rejected here
without the maintainer asking for it: it makes the tool an adversary of its
user, and a seeded fault that slips through becomes a wrong baseline.
Prediction prompts aim at the same thing cooperatively.

### D. Leave review experience to external tools

Einmo could say that how you look at results is your business. Rejected
because the record is the point: only the tool that showed the results can
say what was shown.

### E. Replace text with renderings where one exists

Rejected: the reviewer attests bytes, and must always be able to see them.

## Open Questions

- **Is this the right reading of the goal?** *Answered by the maintainer,
  2026-12-30 — "It's close", and wider than this draft:*

  > human/visualsensual verificaiton means we want maximally enable human
  > to understand the software in all the ways we can. If we play a song
  > and it helps them understand, then we play a song. But more likely
  > visualization, interactive coding, interacting with code, what-if
  > changes, etc. plus visualization, summary statistics and more complex
  > summary statements, theorems about the program, all that.

  So the aim is understanding by every means, of which testing the
  reviewer's own model (this draft) is one. **This specification has not
  yet been revised to that scope.** What the answer adds, none of it
  specified here yet:

  - visualization of results and of the program's behavior;
  - interacting with the code under review, and what-if changes — alter
    an input or the code, and see what the results become, without
    disturbing anything signed;
  - summary statistics over a suite's results;
  - larger summary statements, up to theorems about the program — claims
    covering many cases at once, which someone must be able to check;
  - sound, where it helps.
- **Which renderers ship with einmo?**
- **Is a non-text renderer's output ever part of what is attested**, or
  always only a view of it?
- **Should the page be revived as part of this EIMP**, or first, on its own?
  It is backburnered and stale since the fourth stage.
- **Do prediction results belong in a signed record at all?** A reviewer may
  not want "surprised 4 times" attached to their signature. An alternative is
  to record only that predictions were made.
- **Sound.** Is audio a real need for the software einmo will first be used
  on, or is "sensual" better served by starting with images and tables?

## References

- `EIMP-1` — `EinmoReview`, the server, the review loop.
- `EIMP-2` — the review page.
- `EIMP-12` — the agent's claim and its "not checked" field.
- `EIMP-02` — the presence assertion that covers the record.
- `EIMP-31.design.human_responsibility.md` — "What the Human Needs to See",
  "Review Rationale", "Safe Defaults and Human Behavior".
- Code: `src/review.rs` (`ReviewMode`, `ReviewItem`, `Decision`),
  `src/review_server.rs` (the session routes), `src/compare.rs`
  (`root_causes`), README §Perspectives.

## Last Updated

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §Open Questions, first item: the maintainer's answer of
2026-12-30, verbatim, and what it adds to this draft's scope. The
specification is not yet revised to it. The coverage view and table views
were merged into `jia` the same day.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §S.3 and §S.5: three rules learned from the independent review
of the prototype — "unchanged" needs a named signer, "opened" is no more
than "served", and a rendering shows only what the text says.

**Date**: 2026-12-28 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Note only — a first, in-memory piece of the coverage idea now
exists on `jia`: a review session records which artifacts it served and the
plan names promotions for cases never opened (`EinmoReview::
unopened_promotions`). It is advisory, unsigned, and not persisted; the
coverage view and review record proposed here are still unbuilt, and no
status changes.

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Note only — `einmo compare --diff` now exists on `jia`: the
command line shows what changed in each differing section and announces
differences a line diff cannot show (trailing whitespace, line endings). It is
plain CLI output, not one of the views proposed here, and changes no status.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial draft, written to give the maintainer a concrete reading
of the goal's review-experience pillar to correct. Nothing is implemented.
