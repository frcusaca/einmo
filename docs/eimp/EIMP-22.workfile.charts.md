# EIMP-22 workfile — the charts and pictures prototype

**Branch `eimp-22-charts-prototype`. Not merged. `EIMP-22` is a `Draft`.**
Built on 2026-12-30 and 31, the fourth of the four the maintainer asked
for "one after another". Everything here is theirs to change or discard.

It adds two renderers under `EIMP-22.md` §S.5: a table's numeric columns
as bars, and a section that is a picture shown as one. No file format
changes and nothing is signed. **It changes the review page's security
policy** (adds `img-src data:`), which is the maintainer's to accept.

| What | Where | Tests |
|---|---|---|
| The chart of a table; what a section is as a picture | `src/render.rs` (`chart`, `picture`) | 6 unit tests |
| Sent with a case's body; the policy | `src/review_server.rs` (`RenderedSection.chart`, `.chart_without_first_row`, `BodyResponse.images`, `.pictures_not_shown`, `review_page_headers`) | 1 test |
| Drawn | `src/dhtml/review.html` (`renderedCharts`, `renderedBars`, `renderedPicture`) | `scripts/review_page_charts_check.js`, run by hand in a browser |

Run by hand on 2026-12-31 in headless Chromium, after the review below,
against a scratch suite of six cases: no bars for a headed table until
"row 1 is headings" is ticked, then two charts and seven bars; bar
lengths in the order of the values at 1700 and at 900 pixels wide, with
every bar, name and value inside its pane; a tick for 1 and for -1 beside
1000000, each on its side of zero, and none for 0; a plain SVG drawn
inside the striped frame; an SVG with `<script>` and one with `<set>` not
shown, each with the reason; plain text given neither view; no console
error under the policy. The screenshots were looked at.

## Choices made, each the maintainer's to change

1. **Bars, one small chart a column, each on its own scale.** Not lines:
   a line says the rows are in an order with something between them.
   Not one chart for all columns: two columns of different size on one
   axis make the smaller unreadable, and two axes mislead.
2. **The scale always includes zero**, so a bar's length is the value and
   not the value less some floor. A value that is not zero and is too
   small to see at the scale has a tick two pixels wide on its own side.
3. **Lengths are computed; labels are not.** Every label is a cell as
   written, in full, wrapped where it is long.
4. **einmo does not guess which row is headings.** The reviewer ticks
   "row 1 is headings"; until then every row is data, and a column under
   a heading has no bars. The choice is the page's, kept until it is
   reloaded, and recorded nowhere.
5. **Only numbers a bar cannot misstate**: plain decimals (not `1e3`,
   `+1`), of at most 15 significant digits (what a 64-bit float orders
   exactly), with no leading zero on a whole part (`000` is the tail of
   `1,000` divided at its comma). One other cell and the column is not
   drawn.
6. **2 to 60 data rows, at most four columns.** Further numeric columns
   are counted below the charts.
7. **Words from the result are boxed** wherever they stand beside
   einmo's own (a heading cell, the least and greatest).
8. **One colour for every bar.** `#338ced`, checked against the page's
   background for contrast.
9. **Pictures: SVG and PNG-in-base64 only**, up to 2 MiB, shown in an
   `<img>`. The digest shown is of the bytes the browser was given.
10. **Only a picture that is the same at every moment and every width.**
    An SVG may hold shapes, text, gradients and clip paths, and nothing
    else: no animation, style, `<use>`, `<image>`, `<foreignObject>`,
    script, link, comment, entity of its own, or `url()` outside itself.
    A PNG may not be animated. This is a list of what is allowed, so a
    great many honest SVGs (anything a plotting library writes with a
    `<style>` or a `<use>`) are refused; the page says why and the text
    is there to read.
11. **A picture is framed as the result's**: striped the whole way round,
    with a line above and below saying who drew it.

## Independent review, 2026-12-31

A separate agent was given the code and the claims. It reproduced each of
these in headless Chromium; its scratch material was in
`/yolo/tmp/reviewch-k7q2zx/` (cleared at the next slot start).

| # | Finding | Now |
|---|---|---|
| 1 | A picture changed after it was first seen (SVG `<set>`, an animated PNG), and with the window's width (`@media` in a `<style>`) | Fixed: such a picture is not shown. Unit test; `<set>` in the browser check. The animated PNG and the media query not re-run in a browser |
| 2 | A picture drew einmo's own panes, captions and a "verified" button; `<foreignObject>` drew real buttons | Part: `<foreignObject>` refused; every picture in a striped frame with a label. A picture can still draw anything inside the frame |
| 3 | Bars ran past the pane's edge at 1280 pixels, so 900 and 1000 looked equal | Fixed: laid out at the pane's width. Browser check at 900 pixels |
| 4 | A 1.5 KB SVG of nested `<use>` froze the page | Fixed: `<use>` refused. Unit test; the reviewer's file not re-run |
| 5 | For 23-digit numbers the caption's "greatest" was not, and the bars were equal | Fixed: more than 15 significant digits is not drawn. Unit test |
| 6 | A heading cell's text was spliced into the caption and read as einmo's words | Fixed: boxed, apart, cut at 60 characters |
| 7 | The heading guess dropped a data row (`alpha,N/A`) and named the series after it; said "its cells are not numbers" of `100` | Fixed: no guess. Unit test, browser check |
| 8 | `rent,1,000` drawn as a bar for 1 and a bar for `000` | Part: `000` is not a number here, so the second column is not drawn; the first still is, as 1, 2, 10. The caption of a comma table now says the text was divided at every comma. `0,95` and `3,10` are still two columns of numbers |
| 9 | 1 and -1 beside 1000000 had no bar; two numbers near the float's limit gave no bars at all | Fixed: ticks; and such numbers are over 15 digits. Browser check |
| 10 | Labels cut so that two rows read the same; a value cut to look like another | Fixed: nothing is cut below 200 characters |
| 11 | A refused picture was refused in silence | Fixed: the page says it is not shown and why |
| 12 | Malformed SVGs were sent and failed in the browser | Fixed where the list of elements catches it; otherwise the caption still says the browser could not draw it |

What the review found to hold: no script ran and no request left the
browser for any SVG tried (script, `@import`, fonts, external images and
`<use>`, frames and forms in `<foreignObject>`, an external DTD); a
100000-pixel SVG was confined to its pane; the digest is of the bytes
given; nothing new is set as markup.

## What a picture or chart does not establish

- A picture can say anything, as text can. Inside its frame an SVG can
  still draw words and boxes that look like einmo's.
- What is drawn is the browser's reading of the bytes. Two browsers may
  draw one SVG differently; the digest names the bytes, not the pixels.
- A comma table whose numbers are written with commas is divided wrongly
  before any chart is made, and the bars follow the division.
- A bar chart of four rows is no easier to misread than the table; one
  of sixty hides small differences the cells show.

## Not built

- Comparing two pictures (side by side is what the stage panes already
  are; overlay and blink are not built).
- Pictures and charts in the diff view and in the what-if pane.
- JPEG, GIF, WebP; audio (`EIMP-22.md` §S.14).
- A record of which views were shown, or of the headings choice
  (`EIMP-22.md` §S.6, a format change).

## Not checked

- The fixes have not been reviewed a second time.
- Only Chromium. Only a dark page.
- A real suite.

## Last Updated

**Date**: 2026-12-31 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: After the independent review: twelve findings and what
became of each; choices 2 to 5, 7, 10 and 11 rewritten or added.

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
