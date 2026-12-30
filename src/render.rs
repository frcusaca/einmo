//! (`EIMP-22` §S.5, prototype.) Rendered views: a section that *is* a
//! table, shown as a table.
//!
//! A renderer is a pure function of a section's text. What it returns is
//! data — rows of cells — never markup: a front end draws it with its own
//! elements, so a section's text cannot become script or styling. The text
//! itself is always still shown; a rendering is an additional way to read
//! the bytes being signed, never a replacement for them.
//!
//! einmo ships three: `json-table` (a JSON array of flat objects),
//! `tsv` (tab-separated lines) and `csv` (comma-separated lines with no
//! quoting). A section that is none of these has no rendering.

use sha2::{Digest as _, Sha256};

/// The most rows and columns a rendering holds. A larger section is read
/// as text.
const MAX_ROWS: usize = 2000;
const MAX_COLUMNS: usize = 100;

/// A section rendered as a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendering {
    /// Which renderer produced it: `json-table`, `tsv` or `csv`.
    pub renderer: &'static str,
    /// The column names, where the section has them (`json-table`).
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
    (1..=MAX_ROWS).contains(&rows) && (1..=MAX_COLUMNS).contains(&columns)
}

/// A JSON array of objects whose values are all scalars: one row per
/// object, one column per key (in sorted order), an absent key an empty
/// cell.
fn json_table(text: &str) -> Option<Rendering> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let objects: Vec<&serde_json::Map<String, serde_json::Value>> = value
        .as_array()?
        .iter()
        .map(serde_json::Value::as_object)
        .collect::<Option<_>>()?;
    let mut header: Vec<String> = objects
        .iter()
        .flat_map(|object| object.keys().cloned())
        .collect();
    header.sort();
    header.dedup();
    if !within_limits(objects.len(), header.len()) {
        return None;
    }
    let cell = |value: Option<&serde_json::Value>| -> Option<String> {
        Some(match value {
            None => String::new(),
            Some(serde_json::Value::String(text)) => text.clone(),
            Some(serde_json::Value::Array(_) | serde_json::Value::Object(_)) => return None,
            Some(scalar) => scalar.to_string(),
        })
    };
    let rows = objects
        .iter()
        .map(|object| header.iter().map(|key| cell(object.get(key))).collect())
        .collect::<Option<Vec<Vec<String>>>>()?;
    Some(Rendering {
        renderer: "json-table",
        header: Some(header),
        rows,
    })
}

/// Lines divided by `separator` into the same number (two or more) of
/// cells, on two or more lines.
fn separated(text: &str, separator: char, renderer: &'static str) -> Option<Rendering> {
    let rows: Vec<Vec<String>> = text
        .lines()
        .map(|line| line.split(separator).map(str::to_string).collect())
        .collect();
    let columns = rows.first()?.len();
    let regular = rows.len() >= 2 && columns >= 2 && rows.iter().all(|row| row.len() == columns);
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
    json_table(text)
        .or_else(|| separated(text, '\t', "tsv"))
        // Quoted fields can hold commas and line breaks; dividing them at
        // every comma would show a table the text does not say.
        .or_else(|| {
            (!text.contains('"'))
                .then(|| separated(text, ',', "csv"))
                .flatten()
        })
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
    fn a_json_array_of_flat_objects_is_a_table() {
        let text = r#"[{"name":"a","n":1,"ok":true},{"n":2.5,"name":"b","note":null}]"#;
        let rendering = render(text).unwrap();
        assert_eq!(rendering.renderer, "json-table");
        assert_eq!(
            rendering.header,
            Some(cells(&[&["n", "name", "note", "ok"]]).remove(0))
        );
        assert_eq!(
            rendering.rows,
            cells(&[&["1", "a", "", "true"], &["2.5", "b", "null", ""]])
        );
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
            r#"[{"a":{"nested":1}}]"#,
            r#"[{"a":[1]}]"#,
            r#"[{"a":1},2]"#,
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

    /// A cell is whatever the text holds — markup included — and stays
    /// data: nothing here produces HTML.
    #[test]
    fn a_cell_holding_markup_is_still_only_a_cell() {
        let rendering = render("a,b\n<script>alert(1)</script>,2\n").unwrap();
        assert_eq!(rendering.rows[1][0], "<script>alert(1)</script>");
    }
}
