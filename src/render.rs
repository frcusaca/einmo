//! (`EIMP-22` §S.5, prototype.) Rendered views: a section that *is* a
//! table, shown as a table.
//!
//! A renderer is a pure function of a section's text. What it returns is
//! data — rows of cells — never markup: a front end draws it with its own
//! elements, so a section's text cannot become script or styling. The text
//! itself is always still shown; a rendering is an additional way to read
//! the bytes being signed, never a replacement for them.
//!
//! einmo ships two: `tsv` (tab-separated lines) and `csv`
//! (comma-separated lines), both without quoting. A section that is
//! neither has no rendering.
//!
//! A table is drawn only where every cell is exactly a piece of the text:
//! nothing is parsed into a value and written out again. (A JSON renderer
//! was removed for that reason after review: read as values, `1e2` showed
//! as `100.0`, a 22-digit integer as `1e+22`, `null` and `"null"` alike,
//! and of two equal keys only the last.)

use sha2::{Digest as _, Sha256};

/// The most rows, columns and cells a rendering holds. A larger section
/// is read as text: a page drawing hundreds of thousands of cells is a
/// page nobody can review on.
const MAX_ROWS: usize = 2000;
const MAX_COLUMNS: usize = 100;
const MAX_CELLS: usize = 5000;

/// A section rendered as a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendering {
    /// Which renderer produced it: `tsv` or `csv`.
    pub renderer: &'static str,
    /// The column names, where the renderer tells them from the rows.
    /// Neither renderer does: a first line is a row like any other.
    pub header: Option<Vec<String>>,
    /// The rows, each with as many cells as every other.
    pub rows: Vec<Vec<String>>,
}

impl Rendering {
    /// SHA-256 over the renderer's name and every cell, each
    /// length-prefixed: what was shown, for a record of it. The same
    /// section text always gives the same digest.
    #[must_use]
    pub fn digest(&self) -> String {
        let mut hash = Sha256::new();
        let mut put = |text: &str| {
            hash.update((text.len() as u64).to_be_bytes());
            hash.update(text.as_bytes());
        };
        put(self.renderer);
        // Whether there is a header, and how many rows: a header is not
        // a first row, and the digest must not read them alike.
        put(if self.header.is_some() {
            "header"
        } else {
            "no header"
        });
        put(&self.rows.len().to_string());
        for row in self.header.iter().chain(self.rows.iter()) {
            put(&row.len().to_string());
            for cell in row {
                put(cell);
            }
        }
        hex::encode(hash.finalize())
    }
}

fn within_limits(rows: usize, columns: usize) -> bool {
    (1..=MAX_ROWS).contains(&rows)
        && (1..=MAX_COLUMNS).contains(&columns)
        && rows * columns <= MAX_CELLS
}

/// Lines divided by `separator` into the same number (two or more) of
/// cells, on two or more lines.
fn separated(text: &str, separator: char, renderer: &'static str) -> Option<Rendering> {
    let rows: Vec<Vec<String>> = text
        .lines()
        .map(|line| line.split(separator).map(str::to_string).collect())
        .collect();
    let columns = rows.first()?.len();
    // A cell that begins or ends with a space is prose with a comma in
    // it far more often than a table, and a table would hide the space.
    let plain = rows
        .iter()
        .flatten()
        .all(|cell| cell.trim() == cell.as_str())
        && rows.iter().flatten().any(|cell| !cell.is_empty());
    let regular =
        plain && rows.len() >= 2 && columns >= 2 && rows.iter().all(|row| row.len() == columns);
    (regular && within_limits(rows.len(), columns)).then_some(Rendering {
        renderer,
        header: None,
        rows,
    })
}

/// The rendering of a section's text, if it is one of the shapes einmo
/// renders. Pure: the same text gives the same rendering.
#[must_use]
pub fn render(text: &str) -> Option<Rendering> {
    // Quoted fields can hold separators and line breaks; dividing them at
    // every separator would show a table the text does not say. A carriage
    // return would vanish from the cells. Text that opens like JSON is
    // JSON, whatever commas it holds.
    if text.contains('"') || text.contains('\r') || text.starts_with(['[', '{']) {
        return None;
    }
    separated(text, '\t', "tsv").or_else(|| separated(text, ',', "csv"))
}

/// The most data rows and series a chart draws. More rows than this are
/// bars too thin to read; the table is still there.
const MAX_CHART_ROWS: usize = 60;
const MAX_CHART_SERIES: usize = 4;

/// The most bytes of picture a section is shown as.
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;

/// One numeric column of a table, for drawing as bars.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Series {
    /// Which column, counted from 1.
    pub column: usize,
    /// The column's heading cell, where a row of headings was taken.
    pub name: Option<String>,
    /// The cells, as written: what a bar is labelled with.
    pub cells: Vec<String>,
    /// Where each cell's bar ends, in thousandths of the scale. The scale
    /// runs from the least value or zero, whichever is lower, to the
    /// greatest value or zero, whichever is higher.
    pub at: Vec<u16>,
    /// Where zero is on that scale, in thousandths: where bars start.
    pub zero: u16,
    /// The least and the greatest cell, as written.
    pub least: String,
    /// See `least`.
    pub greatest: String,
}

/// A table's numeric columns as bars, one small chart a column, each on
/// its own scale. Positions are computed; every label is a cell as written.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Chart {
    /// How many leading rows were taken as headings: 0, or 1 when no
    /// column is numeric with the first row counted and one is without it.
    /// The chart says so; the table above it shows every row.
    pub heading_rows: usize,
    /// What each row is called: the cells of the first column that is not
    /// drawn, if there is one.
    pub labels: Option<Vec<String>>,
    /// The numeric columns, at most four.
    pub series: Vec<Series>,
    /// How many further numeric columns were not drawn.
    pub not_drawn: usize,
}

/// A plain decimal number a bar can be drawn for: an optional `-`,
/// digits, and an optional `.` with digits — not `1e3`, `+1`, `.5`, `NaN`
/// — and, so that a bar never shows less than the text says:
///
/// - at most 15 significant digits, which a 64-bit float holds exactly
///   enough to order and place (two 23-digit numbers that differ in the
///   last digit would be drawn as equal bars);
/// - no leading zero on a whole part of more than one digit: `000` is
///   far more often the tail of `1,000` divided at its comma than a number.
fn plain_decimal(cell: &str) -> Option<f64> {
    let digits = cell.strip_prefix('-').unwrap_or(cell);
    let all_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let (whole, fraction) = match digits.split_once('.') {
        Some((whole, fraction)) if all_digits(fraction) => (whole, fraction),
        Some(_) => return None,
        None => (digits, ""),
    };
    if !all_digits(whole) {
        return None;
    }
    if whole.len() > 1 && whole.starts_with('0') {
        return None;
    }
    let significant = whole.trim_start_matches('0').len() + fraction.len();
    if significant > 15 {
        return None;
    }
    cell.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// The chart of a table with its first `heading_rows` rows left out, if
/// it then has a numeric column and few enough rows. Pure: the same
/// rendering and count give the same chart.
///
/// einmo does not decide which rows are headings: the caller says, and a
/// front end offers the reviewer the choice. A position is the nearest
/// thousandth of the scale to the cell's value.
#[must_use]
pub fn chart(table: &Rendering, heading_rows: usize) -> Option<Chart> {
    let width = table.rows.first()?.len();
    let rows = table.rows.get(heading_rows..)?;
    if !(2..=MAX_CHART_ROWS).contains(&rows.len()) {
        return None;
    }
    let mut series = Vec::new();
    let mut not_drawn = 0;
    let mut labels = None;
    for column in 0..width {
        let cells: Vec<String> = rows.iter().map(|row| row[column].clone()).collect();
        let values: Option<Vec<f64>> = cells.iter().map(|cell| plain_decimal(cell)).collect();
        let Some(values) = values else {
            labels.get_or_insert(cells);
            continue;
        };
        if series.len() == MAX_CHART_SERIES {
            not_drawn += 1;
            continue;
        }
        let low = values.iter().copied().fold(0.0_f64, f64::min);
        let high = values.iter().copied().fold(0.0_f64, f64::max);
        let span = high - low;
        let place = |value: f64| -> u16 {
            if span > 0.0 {
                // Within 0..=1000 by construction.
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let at = ((value - low) / span * 1000.0).round() as u16;
                at.min(1000)
            } else {
                0
            }
        };
        let extreme = |pick: fn(f64, f64) -> bool| {
            let mut best = 0;
            for (index, value) in values.iter().enumerate() {
                if pick(*value, values[best]) {
                    best = index;
                }
            }
            cells[best].clone()
        };
        series.push(Series {
            column: column + 1,
            name: (heading_rows > 0).then(|| table.rows[heading_rows - 1][column].clone()),
            at: values.iter().map(|value| place(*value)).collect(),
            zero: place(0.0),
            least: extreme(|a, b| a < b),
            greatest: extreme(|a, b| a > b),
            cells,
        });
    }
    if series.is_empty() {
        return None;
    }
    Some(Chart {
        heading_rows,
        labels,
        series,
        not_drawn,
    })
}

/// A section that is a picture.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Image {
    /// `image/svg+xml` or `image/png`.
    pub media: String,
    /// The picture's bytes, in base64, for a `data:` address.
    pub base64: String,
    /// How many bytes the picture is.
    pub bytes: usize,
    /// SHA-256 of those bytes, in hex: names what was shown.
    pub digest: String,
}

/// What became of a section that looks like a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    /// It is one einmo shows.
    Shown(Image),
    /// It is a picture einmo does not show, and why: said to the
    /// reviewer, never passed over.
    NotShown(String),
}

/// The elements an SVG may hold to be shown: shapes, text and gradients.
/// Nothing that moves (`animate`, `set`), restyles by the window
/// (`style`), repeats (`use`), embeds (`image`, `foreignObject`) or runs.
const SVG_ELEMENTS: [&str; 18] = [
    "svg",
    "g",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "title",
    "desc",
    "defs",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
];

/// Why an SVG's text is not one einmo shows, if it is not. The text is
/// not parsed as XML: every `<` must open or close an allowed element,
/// which holds whatever a parser would make of the rest.
fn svg_fault(text: &str) -> Option<String> {
    let mut body = text.trim();
    if body.starts_with("<?xml") {
        let end = body.find("?>")?;
        body = body[end + 2..].trim_start();
    }
    let opens = |name: &str| {
        body.strip_prefix(name)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace() || c == '>'))
    };
    if !opens("<svg") {
        return Some("it does not open with an <svg> element".to_string());
    }
    if !body.ends_with("</svg>") {
        return Some("it does not close with </svg>".to_string());
    }
    for (at, _) in body.match_indices('<') {
        let rest = &body[at + 1..];
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        let name: String = rest
            .chars()
            .take_while(|c| !(c.is_whitespace() || *c == '>' || *c == '/'))
            .collect();
        if name.starts_with('!') || name.starts_with('?') {
            return Some(
                "it holds a comment, a declaration or a processing instruction".to_string(),
            );
        }
        if !SVG_ELEMENTS.contains(&name.as_str()) {
            let shown: String = name.chars().take(40).collect();
            return Some(format!(
                "it holds the element <{shown}>; einmo shows shapes, text and gradients only \
                 — nothing that moves, repeats, embeds or restyles"
            ));
        }
    }
    let lower = body.to_ascii_lowercase();
    for (forbidden, why) in [
        (
            "style",
            "a style, which can change the picture with the window",
        ),
        ("href", "a reference to something else"),
        ("@", "an at-sign, as a style rule or an address has"),
    ] {
        if lower.contains(forbidden) {
            return Some(format!("it holds {why}"));
        }
    }
    if lower
        .match_indices("url(")
        .any(|(at, _)| !lower[at + 4..].trim_start().starts_with('#'))
    {
        return Some("it refers to something outside itself".to_string());
    }
    for (at, _) in body.match_indices('&') {
        let entity: String = body[at + 1..]
            .chars()
            .take_while(|c| *c != ';')
            .take(12)
            .collect();
        let numeric = entity.strip_prefix('#').is_some_and(|code| {
            !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric())
        });
        if !(numeric || ["amp", "lt", "gt", "quot", "apos"].contains(&entity.as_str())) {
            return Some("it uses an entity of its own".to_string());
        }
    }
    None
}

/// Why a PNG's bytes are not one einmo shows, if they are not: it must
/// be chunks end to end, and not animated (`acTL`) — an animated picture
/// is one thing at first sight and another a second later.
fn png_fault(bytes: &[u8]) -> Option<String> {
    let mut rest = bytes.get(8..)?;
    while !rest.is_empty() {
        let (Some(length), Some(kind)) = (rest.get(..4), rest.get(4..8)) else {
            return Some("it is not whole".to_string());
        };
        if kind == b"acTL" {
            return Some("it is animated".to_string());
        }
        let length = u32::from_be_bytes([length[0], length[1], length[2], length[3]]) as usize;
        let Some(next) = length.checked_add(12).and_then(|whole| rest.get(whole..)) else {
            return Some("it is not whole".to_string());
        };
        if kind == b"IEND" {
            return None;
        }
        rest = next;
    }
    Some("it is not whole".to_string())
}

/// What a section's text is as a picture, if it looks like one:
///
/// - **SVG**: text that opens with `<svg` (after an optional `<?xml`
///   declaration). Shown only if it holds nothing but shapes, text and
///   gradients (the list is in this file), no style and no reference outside
///   itself: such a picture is the same at every moment and every width.
/// - **PNG in base64**: text that is base64 (lines allowed), optionally
///   after `data:image/png;base64,`, and decodes to a PNG that is not
///   animated.
///
/// einmo does not draw the picture: a front end must show it as an image
/// and nothing more (an `<img>`), where a browser runs no script in it and
/// loads nothing for it. `None` for text that is not a picture at all.
#[must_use]
pub fn picture(text: &str) -> Option<Picture> {
    use base64::Engine as _;
    let engine = base64::engine::general_purpose::STANDARD;
    let trimmed = text.trim().trim_start_matches('\u{feff}');
    let looks_svg = trimmed.starts_with("<svg")
        || trimmed.starts_with("<SVG")
        || trimmed.starts_with("<!DOCTYPE svg")
        || (trimmed.starts_with("<?xml") && trimmed.contains("<svg"));
    let (media, bytes): (&str, Vec<u8>) = if looks_svg {
        if text.len() > MAX_IMAGE_BYTES {
            return Some(Picture::NotShown(too_large(text.len())));
        }
        if let Some(fault) = svg_fault(text) {
            return Some(Picture::NotShown(fault));
        }
        ("image/svg+xml", text.as_bytes().to_vec())
    } else {
        let encoded = trimmed
            .strip_prefix("data:image/png;base64,")
            .unwrap_or(trimmed);
        if !encoded.starts_with("iVBORw0KGgo") {
            return None;
        }
        let joined: String = encoded.split(['\n', '\r']).collect();
        let bytes = engine.decode(joined).ok()?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return None;
        }
        if bytes.len() > MAX_IMAGE_BYTES {
            return Some(Picture::NotShown(too_large(bytes.len())));
        }
        if let Some(fault) = png_fault(&bytes) {
            return Some(Picture::NotShown(fault));
        }
        ("image/png", bytes)
    };
    Some(Picture::Shown(Image {
        media: media.to_string(),
        digest: hex::encode(Sha256::digest(&bytes)),
        bytes: bytes.len(),
        base64: engine.encode(&bytes),
    }))
}

fn too_large(bytes: usize) -> String {
    format!("it is {bytes} bytes, and einmo shows a picture of up to {MAX_IMAGE_BYTES}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> Rendering {
        render(text).unwrap()
    }

    /// Bars end where the values are on a scale that includes zero, and
    /// every label is a cell as written.
    #[test]
    fn a_numeric_column_becomes_bars_labelled_with_its_own_cells() {
        let chart = chart(&table("apples,10\npears,2.50\nplums,5\n"), 0).unwrap();
        assert_eq!(chart.heading_rows, 0);
        let labels: Vec<String> = ["apples", "pears", "plums"].map(String::from).to_vec();
        assert_eq!(chart.labels, Some(labels));
        let [series] = &chart.series[..] else {
            panic!("{chart:?}");
        };
        assert_eq!(series.column, 2);
        assert_eq!(series.name, None);
        assert_eq!(series.cells, ["10", "2.50", "5"]);
        assert_eq!(series.at, [1000, 250, 500]);
        assert_eq!(series.zero, 0);
        assert_eq!(
            (series.least.as_str(), series.greatest.as_str()),
            ("2.50", "10")
        );

        // Below zero: the scale runs from the least value, and bars start
        // at zero, not at the bottom.
        let chart = super::chart(&table("a,-5\nb,15\n"), 0).unwrap();
        assert_eq!(chart.series[0].at, [0, 1000]);
        assert_eq!(chart.series[0].zero, 250);
        // All negative: zero is the top of the scale.
        let chart = super::chart(&table("a,-5\nb,-10\n"), 0).unwrap();
        assert_eq!(
            (chart.series[0].at.clone(), chart.series[0].zero),
            (vec![500, 0], 1000)
        );
        // All zero: no span to divide by.
        let chart = super::chart(&table("a,0\nb,0\n"), 0).unwrap();
        assert_eq!(
            (chart.series[0].at.clone(), chart.series[0].zero),
            (vec![0, 0], 0)
        );
    }

    /// einmo does not guess which rows are headings. A guess once dropped
    /// a data row (`alpha,N/A`) from the chart and named the series after
    /// it. With no rows left out a column under a heading is not numeric
    /// and is not drawn; the caller says how many rows to leave out.
    #[test]
    fn headings_are_left_out_only_when_the_caller_says() {
        let headed = table("fruit,qty,price\napples,2,0.5\npears,10,1.25\n");
        assert_eq!(chart(&headed, 0), None);
        let chart = chart(&headed, 1).unwrap();
        assert_eq!(chart.heading_rows, 1);
        assert_eq!(
            chart.labels.as_deref(),
            Some(&["apples".to_string(), "pears".to_string()][..])
        );
        let names: Vec<_> = chart.series.iter().map(|s| s.name.as_deref()).collect();
        assert_eq!(names, [Some("qty"), Some("price")]);

        // A first data row that is not a number keeps the column from
        // being drawn; it is never taken for a heading.
        let accident = table("alpha,N/A\nbeta,2\ngamma,3\n");
        assert_eq!(super::chart(&accident, 0), None);
        // Numbers throughout: drawn as they stand.
        let plain = super::chart(&table("1,2\n3,4\n5,6\n"), 0).unwrap();
        assert_eq!(
            (plain.heading_rows, plain.labels.clone(), plain.series.len()),
            (0, None, 2)
        );
        // More rows left out than there are.
        assert_eq!(super::chart(&headed, 5), None);
    }

    #[test]
    fn what_cannot_be_drawn_honestly_has_no_chart() {
        // No numeric column.
        assert_eq!(chart(&table("a,b\nc,d\ne,f\n"), 0), None);
        // One data row after the headings.
        assert_eq!(chart(&table("name,qty\napples,2\n"), 1), None);
        // Numbers einmo does not read as plain decimals.
        for cell in ["1e3", "+1", "1,5", ".5", "1.", "NaN", "inf", "0x10", ""] {
            assert_eq!(plain_decimal(cell), None, "{cell:?}");
        }
        assert_eq!(chart(&table("a,1e3\nb,2e3\nc,3e3\n"), 0), None);
        // Too many rows for bars anyone can read.
        let many: String = (0..=MAX_CHART_ROWS)
            .map(|n| format!("r{n},{n}\n"))
            .collect();
        assert_eq!(chart(&table(&many), 0), None);
        // More numeric columns than are drawn: counted, not dropped unsaid.
        let wide = chart(&table("1,2,3,4,5,6\n7,8,9,10,11,12\n"), 0).unwrap();
        assert_eq!((wide.series.len(), wide.not_drawn), (4, 2));
    }

    /// A bar must not show less than the text says. Numbers a float
    /// cannot tell apart would be equal bars under different labels, with
    /// a "greatest" that is not; `1,000` divided at its comma would be a
    /// bar for 1 and a bar for 000.
    #[test]
    fn numbers_a_bar_would_misstate_are_not_drawn() {
        let long = "a,10000000000000000000001\nb,10000000000000000000002\n";
        assert_eq!(chart(&table(long), 0), None);
        assert!(plain_decimal("123456789012345").is_some());
        assert_eq!(plain_decimal("1234567890123456"), None);
        assert_eq!(plain_decimal(&"9".repeat(400)), None);
        assert!(plain_decimal("0.000000000000001").is_some());

        for cell in ["000", "007", "01", "-01.5"] {
            assert_eq!(plain_decimal(cell), None, "{cell:?}");
        }
        assert!(plain_decimal("0").is_some() && plain_decimal("0.5").is_some());
        // `rent,1,000` and its like: the last column is not numbers, and
        // the whole table is drawn or none of it — here one column still
        // is, and the caption of a comma table says where it was divided.
        let thousands = chart(&table("rent,1,000\nfood,2,500\ncar,10,250\n"), 0).unwrap();
        assert_eq!(thousands.series.len(), 1);
    }

    /// A picture is the text's own bytes (SVG) or what its base64 says
    /// (PNG).
    #[test]
    fn a_section_that_is_a_picture_is_recognised() {
        use base64::Engine as _;
        let shown = |text: &str| match picture(text) {
            Some(Picture::Shown(image)) => image,
            other => panic!("{text:?}: {other:?}"),
        };
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect width=\"1\" height=\"1\" \
                   fill=\"url(#g)\"/><text>a &amp; b &#169;</text></svg>\n";
        let image = shown(svg);
        assert_eq!(image.media, "image/svg+xml");
        assert_eq!(image.bytes, svg.len());
        let engine = base64::engine::general_purpose::STANDARD;
        assert_eq!(engine.decode(&image.base64).unwrap(), svg.as_bytes());
        assert_eq!(image.digest, hex::encode(Sha256::digest(svg.as_bytes())));
        shown(&format!("<?xml version=\"1.0\"?>\n{svg}"));

        let png = png_of(&[(b"IHDR", 13), (b"IDAT", 4), (b"IEND", 0)]);
        let encoded = engine.encode(&png);
        let image = shown(&format!("{encoded}\n"));
        assert_eq!(
            (image.media.as_str(), image.bytes),
            ("image/png", png.len())
        );
        assert_eq!(image.digest, hex::encode(Sha256::digest(&png)));
        let (first, second) = encoded.split_at(20);
        shown(&format!("data:image/png;base64,{first}\n{second}\n"));

        for not_a_picture in [
            "<html><svg></svg></html>",
            "hello <svg></svg>",
            "iVBORw0KGgo not base64 at all",
            "aGVsbG8=",
            "",
        ] {
            assert_eq!(picture(not_a_picture), None, "{not_a_picture:?}");
        }
        // Base64 that opens like a PNG and is not one.
        assert_eq!(picture(&engine.encode(b"\x89PNG\r\n\x1a\x00 nearly")), None);
    }

    fn png_of(chunks: &[(&[u8; 4], u32)]) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, length) in chunks {
            png.extend(length.to_be_bytes());
            png.extend(*kind);
            png.extend(std::iter::repeat_n(0u8, *length as usize + 4));
        }
        png
    }

    /// A reviewer believes what they see, so a picture that is not the
    /// same at every moment and every width is not shown — nor one that
    /// can stall the page, reach outside itself, or draw the page's own
    /// controls with real ones — and the reviewer is told why.
    #[test]
    fn a_picture_that_could_mislead_is_not_shown_and_says_why() {
        use base64::Engine as _;
        let refused = |text: &str| match picture(text) {
            Some(Picture::NotShown(why)) => why,
            other => panic!("{text:?}: {other:?}"),
        };
        let svg =
            |inside: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{inside}</svg>");
        for (inside, why) in [
            // Shows one thing, then another.
            (
                "<text>FAILED<set attributeName=\"visibility\" to=\"hidden\" begin=\"1s\"/></text>",
                "<set>",
            ),
            ("<rect><animate attributeName=\"x\"/></rect>", "<animate>"),
            ("<rect><animateTransform/></rect>", "<animateTransform>"),
            // Shows one thing in a wide window and another in a narrow one.
            (
                "<style>@media (min-width:300px){.n{display:none}}</style>",
                "<style>",
            ),
            ("<rect style=\"fill:red\"/>", "a style"),
            // Draws real buttons.
            (
                "<foreignObject><button>v: verified</button></foreignObject>",
                "<foreignObject>",
            ),
            // A kilobyte that draws for minutes.
            ("<g id=\"a\"><rect/></g><use href=\"#a\"/>", "<use>"),
            // Reaches outside.
            ("<image href=\"http://example.com/x.png\"/>", "<image>"),
            (
                "<rect fill=\"url(http://example.com/)\"/>",
                "outside itself",
            ),
            ("<a href=\"x\"><rect/></a>", "<a>"),
            ("<script>1</script>", "<script>"),
            ("<svg:rect/>", "<svg:rect>"),
            ("<!-- note --><rect/>", "a comment"),
            (
                "<?xml-stylesheet href=\"x\"?><rect/>",
                "processing instruction",
            ),
            ("<text>&bomb;</text>", "an entity of its own"),
        ] {
            let reason = refused(&svg(inside));
            assert!(reason.contains(why), "{inside}: {reason}");
        }
        assert!(refused("<!DOCTYPE svg [<!ENTITY a \"aaaa\">]><svg>&a;</svg>").contains("open"));
        assert!(refused("<svg><rect/>").contains("does not close"));
        assert!(refused("<SVG></SVG>").contains("does not open"));
        assert!(refused(&svg(&"<rect/>".repeat(400_000))).contains("bytes"));

        let engine = base64::engine::general_purpose::STANDARD;
        let animated = png_of(&[(b"IHDR", 13), (b"acTL", 8), (b"IDAT", 4), (b"IEND", 0)]);
        assert!(refused(&engine.encode(&animated)).contains("animated"));
        let cut = png_of(&[(b"IHDR", 13), (b"IDAT", 4)]);
        assert!(refused(&engine.encode(&cut)).contains("not whole"));
    }

    fn cells(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter()
            .map(|row| row.iter().map(|cell| (*cell).to_string()).collect())
            .collect()
    }

    #[test]
    fn tab_and_comma_separated_lines_are_tables() {
        let tsv = render("x\ty\n1\t2\n3\t4\n").unwrap();
        assert_eq!((tsv.renderer, tsv.header.clone()), ("tsv", None));
        assert_eq!(tsv.rows, cells(&[&["x", "y"], &["1", "2"], &["3", "4"]]));
        let csv = render("x,y,z\n1,,3").unwrap();
        assert_eq!(csv.renderer, "csv");
        assert_eq!(csv.rows, cells(&[&["x", "y", "z"], &["1", "", "3"]]));
    }

    /// Anything a renderer would have to guess at is left as text.
    #[test]
    fn what_is_not_plainly_a_table_has_no_rendering() {
        for text in [
            "",
            "just a line",
            "one,line",
            "a,b\n1,2,3\n",
            "a,b\n\"1,5\",2\n",
            "prose, with a comma\nand a second line\n",
            "[]",
            "[1,2,3]",
            r#"{"a":1}"#,
            // Found by review, each once drawn as a table:
            r#"[{"amount":1000000,"amount":1}]"#,
            "[1,2]\n[3,4]\n",
            "[{},{}\n,{}]",
            "name\tnote\tn\n\"a\tb\"\t1\n",
            "Dear reviewer, all tests pass\nRegards, the agent\n",
            ",\n,",
            "a,b\r\n1,2\r\n",
            "a, b\n1, 2\n",
        ] {
            assert_eq!(render(text), None, "{text:?}");
        }
        let wide = format!(
            "{}\n{}\n",
            "a,".repeat(MAX_COLUMNS),
            "1,".repeat(MAX_COLUMNS)
        );
        assert_eq!(render(&wide), None);
        let long = "a,b\n".repeat(MAX_ROWS + 1);
        assert_eq!(render(&long), None);
        // Within rows and columns, and too many cells to review on.
        let many = "a,b,c\n".repeat(MAX_CELLS / 3 + 1);
        assert_eq!(render(&many), None);
        assert!(render(&"a,b,c\n".repeat(MAX_CELLS / 3)).is_some());
    }

    /// The same text, the same rendering and digest; another cell, or the
    /// same characters divided differently, another digest.
    #[test]
    fn a_rendering_is_deterministic_and_its_digest_names_what_was_shown() {
        let text = "x,y\n1,2\n";
        assert_eq!(render(text), render(text));
        let digest = render(text).unwrap().digest();
        assert_eq!(digest, render(text).unwrap().digest());
        assert_eq!(digest.len(), 64);
        for other in [
            "x,y\n1,3\n",
            "x,y\n12,\n",
            "x\ty\n1\t2\n",
            "x,y\n1,2\n1,2\n",
        ] {
            assert_ne!(render(other).unwrap().digest(), digest, "{other:?}");
        }
    }

    /// Found by review: a header and a first row hashed alike.
    #[test]
    fn the_digest_tells_a_header_from_a_first_row() {
        let cells = |rows: &[&[&str]]| cells(rows);
        let with_header = Rendering {
            renderer: "csv",
            header: Some(cells(&[&["a", "b"]]).remove(0)),
            rows: cells(&[&["1", "2"]]),
        };
        let without = Rendering {
            renderer: "csv",
            header: None,
            rows: cells(&[&["a", "b"], &["1", "2"]]),
        };
        assert_ne!(with_header.digest(), without.digest());
    }

    /// A cell is whatever the text holds — markup included — and stays
    /// data: nothing here produces HTML.
    #[test]
    fn a_cell_holding_markup_is_still_only_a_cell() {
        let rendering = render("a,b\n<script>alert(1)</script>,2\n").unwrap();
        assert_eq!(rendering.rows[1][0], "<script>alert(1)</script>");
    }
}
