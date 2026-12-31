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

/// A plain decimal number: an optional `-`, digits, and an optional `.`
/// with digits. Not `1e3`, `+1`, `1,000`, `.5`, `NaN`.
fn plain_decimal(cell: &str) -> Option<f64> {
    let digits = cell.strip_prefix('-').unwrap_or(cell);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let all_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(whole) || !all_digits(fraction) {
        return None;
    }
    cell.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// The chart of a table, if it has a numeric column and few enough rows.
/// Pure: the same rendering gives the same chart.
///
/// A position is the nearest thousandth of the scale to the cell's value
/// read as a 64-bit float; a number longer than a float holds is placed
/// to the float's precision and labelled exactly.
#[must_use]
pub fn chart(table: &Rendering) -> Option<Chart> {
    let width = table.rows.first()?.len();
    let numeric = |column: usize, skip: usize| -> Option<Vec<f64>> {
        table.rows[skip..]
            .iter()
            .map(|row| plain_decimal(&row[column]))
            .collect()
    };
    let heading_rows = (0..=1).find(|&skip| {
        table.rows.len() > skip && (0..width).any(|column| numeric(column, skip).is_some())
    })?;
    let rows = &table.rows[heading_rows..];
    if !(2..=MAX_CHART_ROWS).contains(&rows.len()) {
        return None;
    }
    let mut series = Vec::new();
    let mut not_drawn = 0;
    let mut labels = None;
    for column in 0..width {
        let cells: Vec<String> = rows.iter().map(|row| row[column].clone()).collect();
        let Some(values) = numeric(column, heading_rows) else {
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
            name: (heading_rows == 1).then(|| table.rows[0][column].clone()),
            at: values.iter().map(|value| place(*value)).collect(),
            zero: place(0.0),
            least: extreme(|a, b| a < b),
            greatest: extreme(|a, b| a > b),
            cells,
        });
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

/// The picture a section's text is, if it is one einmo shows:
///
/// - **SVG**: text that opens with `<svg` (or an `<?xml` declaration and
///   then `<svg`) and closes with `</svg>`, and declares no entities;
/// - **PNG in base64**: text that is base64 (lines allowed), optionally
///   after `data:image/png;base64,`, and decodes to a PNG.
///
/// einmo does not draw the picture and does not read it: a front end must
/// show it as an image and nothing more (an `<img>`), where a browser runs
/// no script in it and loads nothing for it. Pure: the bytes are the
/// text's own, or what its base64 says.
#[must_use]
pub fn image(text: &str) -> Option<Image> {
    use base64::Engine as _;
    let engine = base64::engine::general_purpose::STANDARD;
    let trimmed = text.trim();
    let (media, bytes): (&str, Vec<u8>) = if trimmed.starts_with("<svg")
        || (trimmed.starts_with("<?xml") && trimmed.contains("<svg"))
    {
        // An entity can expand to gigabytes, or name a file.
        if !trimmed.ends_with("</svg>") || trimmed.contains("<!ENTITY") {
            return None;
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
        ("image/png", bytes)
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    Some(Image {
        media: media.to_string(),
        digest: hex::encode(Sha256::digest(&bytes)),
        bytes: bytes.len(),
        base64: engine.encode(&bytes),
    })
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
        let chart = chart(&table("apples,10\npears,2.50\nplums,5\n")).unwrap();
        assert_eq!(chart.heading_rows, 0);
        assert_eq!(
            chart.labels,
            Some(cells(&[&["apples", "pears", "plums"]]).remove(0))
        );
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
        let chart = super::chart(&table("a,-5\nb,15\n")).unwrap();
        assert_eq!(chart.series[0].at, [0, 1000]);
        assert_eq!(chart.series[0].zero, 250);
        // All negative: zero is the top of the scale.
        let chart = super::chart(&table("a,-5\nb,-10\n")).unwrap();
        assert_eq!(
            (chart.series[0].at.clone(), chart.series[0].zero),
            (vec![500, 0], 1000)
        );
        // All zero: no span to divide by.
        let chart = super::chart(&table("a,0\nb,0\n")).unwrap();
        assert_eq!(
            (chart.series[0].at.clone(), chart.series[0].zero),
            (vec![0, 0], 0)
        );
    }

    /// A first row whose cells are not numbers is taken as headings only
    /// when no column is numeric with it counted, and the chart says so.
    #[test]
    fn a_row_of_headings_is_taken_as_one_and_said() {
        let chart = chart(&table("fruit,qty,price\napples,2,0.5\npears,10,1.25\n")).unwrap();
        assert_eq!(chart.heading_rows, 1);
        assert_eq!(
            chart.labels.as_deref(),
            Some(&["apples".to_string(), "pears".to_string()][..])
        );
        let names: Vec<_> = chart.series.iter().map(|s| s.name.as_deref()).collect();
        assert_eq!(names, [Some("qty"), Some("price")]);
        // A numeric first row is data, never headings.
        let chart = super::chart(&table("1,2\n3,4\n5,6\n")).unwrap();
        assert_eq!(
            (chart.heading_rows, chart.labels.clone(), chart.series.len()),
            (0, None, 2)
        );
    }

    #[test]
    fn what_cannot_be_drawn_honestly_has_no_chart() {
        // No numeric column, with or without the first row.
        assert_eq!(chart(&table("a,b\nc,d\ne,f\n")), None);
        // One data row after the headings.
        assert_eq!(chart(&table("name,qty\napples,2\n")), None);
        // Numbers einmo does not read as plain decimals.
        for cell in ["1e3", "+1", "1,5", ".5", "1.", "NaN", "inf", "0x10", ""] {
            assert_eq!(plain_decimal(cell), None, "{cell:?}");
        }
        assert_eq!(chart(&table("a,1e3\nb,2e3\nc,3e3\n")), None);
        // Too many rows for bars anyone can read.
        let many: String = (0..=MAX_CHART_ROWS)
            .map(|n| format!("r{n},{n}\n"))
            .collect();
        assert_eq!(chart(&table(&many)), None);
        // More numeric columns than are drawn: counted, not dropped unsaid.
        let wide = chart(&table("1,2,3,4,5,6\n7,8,9,10,11,12\n")).unwrap();
        assert_eq!((wide.series.len(), wide.not_drawn), (4, 2));
    }

    /// A picture is the text's own bytes (SVG) or what its base64 says
    /// (PNG); anything else, and anything that could expand or reach out,
    /// is not shown as a picture.
    #[test]
    fn a_section_that_is_a_picture_is_recognised_and_nothing_else_is() {
        use base64::Engine as _;
        let svg =
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect width=\"1\" height=\"1\"/></svg>\n";
        let shown = image(svg).unwrap();
        assert_eq!(shown.media, "image/svg+xml");
        assert_eq!(shown.bytes, svg.len());
        let engine = base64::engine::general_purpose::STANDARD;
        assert_eq!(engine.decode(&shown.base64).unwrap(), svg.as_bytes());
        assert_eq!(shown.digest, hex::encode(Sha256::digest(svg.as_bytes())));
        assert!(image(&format!("<?xml version=\"1.0\"?>\n{svg}")).is_some());

        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR and so on";
        let encoded = engine.encode(png);
        let shown = image(&format!("{encoded}\n")).unwrap();
        assert_eq!(
            (shown.media.as_str(), shown.bytes),
            ("image/png", png.len())
        );
        assert_eq!(shown.digest, hex::encode(Sha256::digest(png)));
        let (first, second) = encoded.split_at(20);
        assert!(image(&format!("data:image/png;base64,{first}\n{second}\n")).is_some());

        for not_a_picture in [
            "<svg><rect/>",
            "<!DOCTYPE svg [<!ENTITY a \"aaaa\">]><svg>&a;</svg>",
            "<svg><!ENTITY x SYSTEM \"file:///etc/passwd\"></svg>",
            "<html><svg></svg></html>",
            "hello <svg></svg>",
            "iVBORw0KGgo not base64 at all",
            "aGVsbG8=",
            "",
        ] {
            assert_eq!(image(not_a_picture), None, "{not_a_picture:?}");
        }
        // Base64 that opens like a PNG and is not one.
        assert_eq!(image(&engine.encode(b"\x89PNG\r\n\x1a\x00 nearly")), None);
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
