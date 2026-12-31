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
| The chart of a table; the picture a section is | `src/render.rs` (`chart`, `image`) | 4 unit tests |
| Sent with a case's body; the policy | `src/review_server.rs` (`RenderedSection.chart`, `BodyResponse.images`, `review_page_headers`) | 1 test |
| Drawn | `src/dhtml/review.html` (`renderedBars`, `renderedPicture`) | `scripts/review_page_charts_check.js`, run by hand in a browser |

Run by hand on 2026-12-31 in headless Chromium against a scratch suite of
three cases: two charts and seven bars for a table with two numeric
columns (one with negative values); bar lengths in the order of the
values; labels the cells as written (`2.50`, `-2.5`); no label over
another; an SVG drawn at its size while the `<script>` inside it did not
run; plain text given neither view; no console error under the policy.

## Choices made, each the maintainer's to change

1. **Bars, one small chart a column, each on its own scale.** Not lines:
   a line says the rows are in an order with something between them.
   Not one chart for all columns: two columns of different size on one
   axis make the smaller unreadable, and two axes mislead.
2. **The scale always includes zero**, so a bar's length is the value and
   not the value less some floor.
3. **Lengths are computed; labels are not.** A position is the nearest
   thousandth of the scale to the cell read as a 64-bit float. Every
   label, and the least and greatest in the caption, is a cell as
   written. A number longer than a float holds is placed to the float's
   precision and labelled exactly.
4. **A row of headings is taken as one only when nothing is numeric
   otherwise**, and the caption says so. This is a guess, which
   `einmo stats` and the statements prototype refuse to make; here it
   decides only which cells are drawn as bars, it is said on the chart,
   and the table above shows every row. The maintainer may prefer no
   chart to a guess.
5. **Plain decimal numbers only**, as elsewhere: not `1e3`, `1,000`,
   `+1`. One other cell and the column is not drawn.
6. **2 to 60 data rows, at most four columns.** Further numeric columns
   are counted in the caption.
7. **Values are written at the bars only up to 24 rows**; beyond that the
   hover title and the table carry them.
8. **One colour for every bar.** A column is named by its caption.
   `#338ced` was checked against the page's background for contrast.
9. **Pictures: SVG and PNG-in-base64 only**, up to 2 MiB. einmo neither
   draws nor reads the picture: it hands the bytes to the browser, in an
   `<img>`. The digest shown is of those bytes.
10. **An SVG with `<!ENTITY` is not drawn.**

## What a picture or chart does not establish

- A picture can say anything, as text can. An SVG can hold words that
  look like part of the page.
- What is drawn is the browser's reading of the bytes. Two browsers may
  draw one SVG differently; the digest names the bytes, not the pixels.
- A bar chart of four rows is no easier to misread than the table; one
  of sixty hides small differences the cells show.

## Not built

- Comparing two pictures (side by side is what the stage panes already
  are; overlay and blink are not built).
- Pictures and charts in the diff view and in the what-if pane.
- JPEG, GIF, WebP; audio (`EIMP-22.md` §S.14).
- A record of which views were shown (`EIMP-22.md` §S.6, a format
  change).

## Not checked

- No independent review of this branch yet.
- Only Chromium. Only a dark page.
- A real suite.

## Last Updated

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created with the prototype.
