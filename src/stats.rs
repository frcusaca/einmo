//! Summary statistics over results (`EIMP-22` §S.11, prototype).
//!
//! Numbers to choose where to look by — never evidence. Each is a pure
//! function of the bytes at a stage, so two people get the same numbers,
//! and each says what it is out of.
//!
//! A column's least, greatest and middle values are **cells of the text**,
//! shown as written: nothing is converted to floating point and written
//! out again. No mean is given, because a mean is a number the text does
//! not contain.

use crate::statement::Decimal;

/// What a column of a table holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnSummary {
    /// How many cells: the table's rows.
    pub values: usize,
    /// How many different cells, as text.
    pub distinct: usize,
    /// How many cells are empty.
    pub empty: usize,
    /// Present when every cell is a plain decimal number.
    pub numeric: Option<NumericSummary>,
}

/// The order statistics of a numeric column, each a cell as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumericSummary {
    /// The least cell.
    pub least: String,
    /// The greatest cell.
    pub greatest: String,
    /// The middle cell of the sorted column — or, for an even number of
    /// cells, the two middle cells. Their average is not computed.
    pub middle: (String, Option<String>),
}

/// Whether a number's whole part is more than one digit and starts with
/// `0`, as `000` and `07` do. Such a cell is far more often the tail of
/// `1,000` divided at its comma than a number, so a column holding one
/// gets no least or greatest.
fn zero_led(cell: &str) -> bool {
    let digits = cell.strip_prefix('-').unwrap_or(cell);
    let whole = digits.split_once('.').map_or(digits, |(whole, _)| whole);
    whole.len() > 1 && whole.starts_with('0')
}

/// Summarize one column's cells.
#[must_use]
pub fn column_summary(cells: &[String]) -> ColumnSummary {
    let distinct: std::collections::BTreeSet<&String> = cells.iter().collect();
    let numbers: Option<Vec<(Decimal, &String)>> = cells
        .iter()
        .map(|cell| {
            Decimal::parse(cell)
                .filter(|_| !zero_led(cell))
                .map(|number| (number, cell))
        })
        .collect();
    let numeric = numbers
        .filter(|numbers| !numbers.is_empty())
        .map(|mut numbers| {
            // Stable: of cells equal as numbers, the first written stays first.
            numbers.sort_by(|a, b| a.0.cmp(&b.0));
            let cell = |index: usize| numbers[index].1.clone();
            let last = numbers.len() - 1;
            NumericSummary {
                least: cell(0),
                greatest: cell(last),
                middle: if numbers.len() % 2 == 1 {
                    (cell(last / 2), None)
                } else {
                    (cell(last / 2), Some(cell(last / 2 + 1)))
                },
            }
        });
    ColumnSummary {
        values: cells.len(),
        distinct: distinct.len(),
        empty: cells.iter().filter(|cell| cell.is_empty()).count(),
        numeric,
    }
}

/// The summary of every column of the table `text` is, if the review
/// page would draw it as one ([`crate::render::render`]), leaving out the
/// first `header_rows` rows as headings. None if no rows are left.
#[must_use]
pub fn table_summary(text: &str, header_rows: usize) -> Option<Vec<ColumnSummary>> {
    let table = crate::render::render(text)?;
    let rows = table
        .rows
        .get(header_rows..)
        .filter(|rows| !rows.is_empty())?;
    let width = rows[0].len();
    Some(
        (0..width)
            .map(|column| {
                let cells: Vec<String> = rows.iter().map(|row| row[column].clone()).collect();
                column_summary(&cells)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|cell| (*cell).to_string()).collect()
    }

    /// The least, greatest and middle are cells as written, ordered as
    /// numbers: `10` is greater than `9`, and a long number is not rounded.
    #[test]
    fn a_numeric_column_is_summarized_by_its_own_cells() {
        let summary = column_summary(&cells(&["10", "9", "1.50", "9", "-3"]));
        assert_eq!((summary.values, summary.distinct, summary.empty), (5, 4, 0));
        let numeric = summary.numeric.unwrap();
        assert_eq!(numeric.least, "-3");
        assert_eq!(numeric.greatest, "10");
        assert_eq!(numeric.middle, ("9".to_string(), None));

        // An even count: the two middle cells, no average.
        let numeric = column_summary(&cells(&["4", "1", "3", "2"]))
            .numeric
            .unwrap();
        assert_eq!(numeric.middle, ("2".to_string(), Some("3".to_string())));

        // As written: not re-spelled, not rounded.
        let long = "123456789012345678901234567890.10";
        let numeric = column_summary(&cells(&["1", long])).numeric.unwrap();
        assert_eq!(numeric.greatest, long);
        // Equal as numbers: the first written is the least, the last the
        // greatest.
        let numeric = column_summary(&cells(&["1.50", "1.5"])).numeric.unwrap();
        assert_eq!(
            (numeric.least.as_str(), numeric.greatest.as_str()),
            ("1.50", "1.5")
        );
        // `1,000` divided at its comma is `1` and `000`: not a column of
        // numbers.
        for tail in [&["000", "500", "250"][..], &["07", "8"], &["-01.5", "2"]] {
            assert_eq!(column_summary(&cells(tail)).numeric, None, "{tail:?}");
        }
        assert!(
            column_summary(&cells(&["0", "0.5", "-0.25"]))
                .numeric
                .is_some()
        );
    }

    /// One cell that is not a plain number, and the column has no numeric
    /// summary at all: a least and greatest of "the cells that parsed"
    /// would be a statement about a column the text does not have.
    #[test]
    fn a_column_with_one_cell_that_is_not_a_number_has_no_numeric_summary() {
        for column in [
            &["1", "2", "n/a"][..],
            &["1", "", "3"],
            &["1e3", "2"],
            &["1,000", "2"],
            &[],
        ] {
            assert_eq!(column_summary(&cells(column)).numeric, None, "{column:?}");
        }
        let summary = column_summary(&cells(&["a", "", "a", ""]));
        assert_eq!((summary.values, summary.distinct, summary.empty), (4, 2, 2));
    }

    #[test]
    fn a_table_is_summarized_column_by_column_and_text_that_is_not_one_is_not() {
        let table = "name,qty\napples,2\npears,3\n";
        let columns = table_summary(table, 0).unwrap();
        assert_eq!(columns.len(), 2);
        // The first line is a row like any other (einmo does not guess at
        // headings), so `qty` keeps the column from being numeric —
        assert_eq!(columns[1].numeric, None);
        assert_eq!(columns[1].values, 3);
        // — until the caller says how many rows are headings.
        let columns = table_summary(table, 1).unwrap();
        assert_eq!(columns[1].values, 2);
        assert_eq!(columns[1].numeric.as_ref().unwrap().greatest, "3");
        assert_eq!(table_summary(table, 3), None);
        assert_eq!(table_summary("just a line of prose\n", 0), None);
    }
}
