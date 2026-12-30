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

#[cfg(test)]
mod tests {
    use super::*;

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
