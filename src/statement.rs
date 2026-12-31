//! Statements over many cases (`EIMP-22` §S.12, prototype).
//!
//! A test case says one thing about one input. A **statement** says one
//! thing about many cases at once — "every result under `division/`
//! records an error" — and einmo says whether it holds, naming the cases
//! for which it does not.
//!
//! A statement is data, not code: `statements/<name>.toml` in the suite,
//!
//! ```toml
//! about = "division/**"
//! says  = "every result records an error"
//! holds = { section = "OUTPUT", every_line_starts_with = "error: " }
//! ```
//!
//! with `holds` one of a small closed set of checks ([`Check`]). There is
//! no scripting language. A statement that needs real computation is a
//! case with its own evaluator, which einmo already knows how to run,
//! certify and attest.
//!
//! What a statement holding establishes: that the check — which einmo
//! prints in its own words beside the author's sentence — passed for every
//! case `about` names, as those cases stood. Nothing about inputs that are
//! not cases. Text is compared character for character: `lacks = "error"`
//! holds over `Error`, and over a look-alike letter of another script.
//! And nothing here is signed: a statement is evaluated and shown.

use crate::error::{EinmoError, Result};
use crate::format::Status;
use std::path::Path;

/// One check, applied to one case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// The section's text is exactly this.
    Equals(String),
    /// The section's text contains this (not empty).
    Contains(String),
    /// The section's text does not contain this (not empty).
    Lacks(String),
    /// Every line of the section starts with this (not empty). A section
    /// with no lines fails: "every line" of nothing is not what anyone
    /// means. So does a line holding a carriage return of its own, which
    /// a terminal shows as a further line.
    EveryLineStartsWith(String),
    /// Every line of the section contains this. As above.
    EveryLineContains(String),
    /// The section is a table whose column (counted from 1) never
    /// decreases from one row to the next, **as plain decimal numbers**. A
    /// cell that is not one is a counterexample.
    ColumnSortedNumeric(usize),
    /// As above, **as text**, in code-point order (`10` before `9`).
    ColumnSortedText(usize),
    /// The section is a table with no value twice in the column, compared
    /// as text (`1` and `1.0` are two values).
    ColumnUnique(usize),
    /// The result's recorded status is this. Reads no section.
    Status(Status),
}

/// A statement: which cases, what it says, and the check that decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    /// The file's name without `.toml`.
    pub name: String,
    /// Which cases: a pattern over case names ([`matches()`]).
    pub about: String,
    /// The statement in words, for people. einmo does not read it.
    pub says: String,
    /// The section the check reads (empty for [`Check::Status`]).
    pub section: String,
    /// For the column checks: how many leading rows are headings and not
    /// data.
    pub header_rows: usize,
    /// The check.
    pub check: Check,
}

/// One case a statement does not hold for, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counterexample {
    /// The case.
    pub case: String,
    /// Why the check failed for it.
    pub why: String,
}

/// What became of a statement over a set of cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// How many of the cases the statement is about.
    pub about: usize,
    /// How many cases there were, about or not.
    pub of: usize,
    /// The cases it does not hold for, in the order given.
    pub fails: Vec<Counterexample>,
}

impl Verdict {
    /// Whether the statement holds: it is about at least one case and
    /// fails for none. A statement about no cases does not hold — it says
    /// nothing, and is far more often a mistyped pattern than a truth.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.about > 0 && self.fails.is_empty()
    }
}

/// Why `pattern` is not one einmo reads, if it is not.
fn pattern_fault(pattern: &str) -> Option<&'static str> {
    if pattern.chars().any(char::is_control) {
        return Some("holds a control character");
    }
    for part in pattern.split('/') {
        if part.is_empty() {
            return Some("has an empty path component (a leading, trailing or doubled `/`)");
        }
        if part == "." || part == ".." {
            return Some("has a `.` or `..` component, which no case name has");
        }
        if part.contains("**") && part != "**" {
            return Some("uses `**` as part of a path component; `**` stands for whole components");
        }
    }
    None
}

/// Whether `pattern` matches the whole of one path component. `*` matches
/// any run of characters; every other character matches itself.
fn component_matches(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), text.chars().collect());
    let (mut p, mut t) = (0, 0);
    // The last `*` passed and how much of the text it has taken.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if let Some((at, taken)) = star {
            p = at + 1;
            t = taken + 1;
            star = Some((at, taken + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// Whether `pattern` matches the whole case name `name`, component by
/// component, as a shell or `.gitignore` reader expects: `*` matches any
/// run of characters within one component, and a component that is
/// exactly `**` matches any number of components, **including none** —
/// `division/**/*.js` is about `division/a.js` as well as
/// `division/x/a.js`. Every other character matches itself; there is no
/// way to write a literal `*`.
#[must_use]
pub fn matches(pattern: &str, name: &str) -> bool {
    let name: Vec<&str> = name.split('/').collect();
    // reach[n]: whether the pattern so far can match the first n components.
    let mut reach = vec![false; name.len() + 1];
    reach[0] = true;
    for part in pattern.split('/') {
        let mut next = vec![false; name.len() + 1];
        if part == "**" {
            let mut any = false;
            for (n, reached) in reach.iter().enumerate() {
                any |= *reached;
                next[n] = any;
            }
        } else {
            for n in 0..name.len() {
                next[n + 1] = reach[n] && component_matches(part, name[n]);
            }
        }
        reach = next;
    }
    reach[name.len()]
}

/// A plain decimal number, as written: an optional `-`, digits, and an
/// optional `.` with digits. Kept as text so that comparing never
/// re-spells or rounds it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Decimal<'a> {
    negative: bool,
    whole: &'a str,
    fraction: &'a str,
}

impl<'a> Decimal<'a> {
    pub(crate) fn parse(text: &'a str) -> Option<Self> {
        let (negative, rest) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
        let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty() || !digits(whole) || !digits(fraction) {
            return None;
        }
        if rest.contains('.') && fraction.is_empty() {
            return None;
        }
        Some(Decimal {
            negative,
            whole: whole.trim_start_matches('0'),
            fraction: fraction.trim_end_matches('0'),
        })
    }

    fn is_zero(&self) -> bool {
        self.whole.is_empty() && self.fraction.is_empty()
    }

    fn magnitude_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.whole
            .len()
            .cmp(&other.whole.len())
            .then_with(|| self.whole.cmp(other.whole))
            .then_with(|| self.fraction.cmp(other.fraction))
    }
}

impl Ord for Decimal<'_> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let sign = |d: &Self| d.negative && !d.is_zero();
        match (sign(self), sign(other)) {
            (false, false) => self.magnitude_cmp(other),
            (true, true) => other.magnitude_cmp(self),
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
        }
    }
}

impl PartialOrd for Decimal<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The lines of `text`, each without its line ending.
///
/// # Errors
///
/// The reason, if there are no lines or one holds a carriage return of
/// its own: a terminal shows what follows it as a further line, so "every
/// line" would not be about what the reader sees.
fn lines_of<'a>(text: &'a str, section: &str) -> std::result::Result<Vec<&'a str>, String> {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if lines.is_empty() {
        return Err(format!("{section} has no lines"));
    }
    match lines.iter().position(|line| line.contains('\r')) {
        Some(index) => Err(format!(
            "{section} line {} holds a carriage return of its own, which is shown as a \
             further line: {:?}",
            index + 1,
            lines[index]
        )),
        None => Ok(lines),
    }
}

/// The data cells of column `column` (from 1) of the table `text` is,
/// after `header_rows` rows of headings.
///
/// A table, for a check: one row a line, cells divided by a tab if the
/// first line has one and otherwise by a comma, every row with as many
/// cells as the first. Quoted fields are not read (a `"` is refused). This
/// is the statement's own rule, without the size limits of the review
/// page's table view.
///
/// # Errors
///
/// Why the text is not such a table or has no such column.
fn column<'a>(
    text: &'a str,
    column: usize,
    header_rows: usize,
    section: &str,
) -> std::result::Result<Vec<&'a str>, String> {
    if text.contains('"') {
        return Err(format!(
            "{section} holds a double quote: quoted fields are not read as a table"
        ));
    }
    let lines = lines_of(text, section)?;
    let separator = if lines[0].contains('\t') { '\t' } else { ',' };
    let width = lines[0].split(separator).count();
    if column > width {
        return Err(format!(
            "{section} has {width} column(s), and the statement names column {column}"
        ));
    }
    let mut cells = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let row: Vec<&str> = line.split(separator).collect();
        if row.len() != width {
            return Err(format!(
                "{section} is not a table: row {} has {} cell(s) and row 1 has {width}",
                index + 1,
                row.len()
            ));
        }
        if index >= header_rows {
            cells.push(row[column - 1]);
        }
    }
    if cells.is_empty() {
        return Err(format!(
            "{section} has no rows after its {header_rows} row(s) of headings"
        ));
    }
    Ok(cells)
}

impl Statement {
    /// Read a statement from the text of `statements/<name>.toml`.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] for anything that is not exactly a
    /// statement: a key or a check einmo does not know, a value of the
    /// wrong type, no check or more than one, a check that could not fail
    /// (an empty string to contain), a pattern einmo does not read. A
    /// statement einmo cannot read is never taken to hold.
    pub fn parse(name: &str, text: &str) -> Result<Self> {
        let bad = |why: String| EinmoError::Config(format!("statement `{name}`: {why}"));
        let value: toml::Value = text.parse().map_err(|e| bad(format!("{e}")))?;
        let table = value
            .as_table()
            .ok_or_else(|| bad("is not a table".to_string()))?;
        for key in table.keys() {
            if !["about", "says", "holds"].contains(&key.as_str()) {
                return Err(bad(format!(
                    "unknown key `{key}` (a statement has `about`, `says` and `holds`)"
                )));
            }
        }
        let text_of = |key: &str| {
            table
                .get(key)
                .and_then(toml::Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
                .ok_or_else(|| bad(format!("`{key}` must be a string that is not empty")))
        };
        let (about, says) = (text_of("about")?, text_of("says")?);
        if let Some(fault) = pattern_fault(&about) {
            return Err(bad(format!("`about` {fault}")));
        }
        // One line: the report prints it beside lines of einmo's own.
        if says.chars().any(char::is_control) {
            return Err(bad(
                "`says` holds a line break or another control character; it is one line"
                    .to_string(),
            ));
        }
        let holds = table
            .get("holds")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| bad("`holds` must be a table: `holds = { … }`".to_string()))?;
        let mut section = None;
        let mut header_rows = None;
        let mut check = None;
        for (key, value) in holds {
            let string = || {
                value
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| bad(format!("`{key}` must be a string")))
            };
            // A check on an empty string holds for everything or nothing.
            let some = || {
                let text = string()?;
                if text.is_empty() {
                    return Err(bad(format!(
                        "`{key}` is an empty string, which every text contains: the check \
                         could not tell one result from another"
                    )));
                }
                Ok(text)
            };
            let number = |least: usize| {
                value
                    .as_integer()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n >= least)
                    .ok_or_else(|| bad(format!("`{key}` must be a whole number, {least} or more")))
            };
            let found = match key.as_str() {
                "section" => {
                    section = Some(string()?).filter(|name| !name.is_empty());
                    if section.is_none() {
                        return Err(bad("`section` is empty".to_string()));
                    }
                    continue;
                }
                "header_rows" => {
                    header_rows = Some(number(0)?);
                    continue;
                }
                "equals" => Check::Equals(string()?),
                "contains" => Check::Contains(some()?),
                "lacks" => Check::Lacks(some()?),
                "every_line_starts_with" => Check::EveryLineStartsWith(some()?),
                "every_line_contains" => Check::EveryLineContains(some()?),
                "column_sorted_numeric" => Check::ColumnSortedNumeric(number(1)?),
                "column_sorted_text" => Check::ColumnSortedText(number(1)?),
                "column_unique" => Check::ColumnUnique(number(1)?),
                "status" => {
                    let word = string()?;
                    let status = [Status::Normal, Status::InputError, Status::OutputError]
                        .into_iter()
                        .find(|status| status.to_string() == word)
                        .ok_or_else(|| {
                            bad(format!(
                                "`{word}` is not a status: normal, input-error or output-error"
                            ))
                        })?;
                    Check::Status(status)
                }
                "column_sorted" => {
                    return Err(bad("`column_sorted` does not say how to compare: write \
                         `column_sorted_numeric` or `column_sorted_text`"
                        .to_string()));
                }
                other => {
                    return Err(bad(format!(
                        "unknown check `{other}`. The checks are: equals, contains, lacks, \
                         every_line_starts_with, every_line_contains, column_sorted_numeric, \
                         column_sorted_text, column_unique, status"
                    )));
                }
            };
            if check.replace(found).is_some() {
                return Err(bad("`holds` has more than one check".to_string()));
            }
        }
        let check = check.ok_or_else(|| bad("`holds` has no check".to_string()))?;
        let of_a_column = matches!(
            check,
            Check::ColumnSortedNumeric(_) | Check::ColumnSortedText(_) | Check::ColumnUnique(_)
        );
        if header_rows.is_some() && !of_a_column {
            return Err(bad(
                "`header_rows` goes with a column check only".to_string()
            ));
        }
        let section = match (&check, section) {
            (Check::Status(_), Some(_)) => {
                return Err(bad("a `status` check reads no section".to_string()));
            }
            (Check::Status(_), None) => String::new(),
            (_, Some(section)) => section,
            (_, None) => return Err(bad("`holds` names no `section`".to_string())),
        };
        Ok(Statement {
            name: name.to_string(),
            about,
            says,
            section,
            header_rows: header_rows.unwrap_or(0),
            check,
        })
    }

    /// Whether this statement is about the case named `case`.
    #[must_use]
    pub fn is_about(&self, case: &str) -> bool {
        matches(&self.about, case)
    }

    /// The check in einmo's words: what was evaluated, whatever `says`
    /// claims.
    #[must_use]
    pub fn check_in_words(&self) -> String {
        let section = &self.section;
        let headings = match self.header_rows {
            0 => String::new(),
            rows => format!(", after {rows} row(s) of headings"),
        };
        match &self.check {
            Check::Equals(text) => format!("{section} is exactly {text:?}"),
            Check::Contains(part) => {
                format!("{section} contains {part:?} (these exact characters)")
            }
            Check::Lacks(part) => {
                format!("{section} does not contain {part:?} (these exact characters)")
            }
            Check::EveryLineStartsWith(prefix) => {
                format!("every line of {section} starts with {prefix:?}")
            }
            Check::EveryLineContains(part) => {
                format!("every line of {section} contains {part:?}")
            }
            Check::ColumnSortedNumeric(n) => {
                format!("{section} column {n} never decreases, as plain decimal numbers{headings}")
            }
            Check::ColumnSortedText(n) => format!(
                "{section} column {n} never decreases, as text in code-point order{headings}"
            ),
            Check::ColumnUnique(n) => {
                format!("{section} column {n} holds no value twice, compared as text{headings}")
            }
            Check::Status(status) => format!("the recorded status is {status}"),
        }
    }

    /// Check one case. `Ok` if the statement holds for it, else why not.
    ///
    /// # Errors
    ///
    /// The reason the check failed for this case, in words.
    pub fn check_case(&self, file: &crate::EinmoFile) -> std::result::Result<(), String> {
        if let Check::Status(expected) = &self.check {
            let status = file.metadata().status;
            return if status == *expected {
                Ok(())
            } else {
                Err(format!("its status is {status}, not {expected}"))
            };
        }
        let section = &self.section;
        let text = file
            .section(section)
            .map(crate::format::Section::body)
            .ok_or_else(|| format!("it has no {section} section"))?;
        let every_line = |ok: &dyn Fn(&str) -> bool, what: &str| {
            let lines = lines_of(text, section)?;
            match lines.iter().position(|line| !ok(line)) {
                None => Ok(()),
                Some(index) => Err(format!(
                    "{section} line {} {what}: {:?}",
                    index + 1,
                    lines[index]
                )),
            }
        };
        let cells = |n: usize| column(text, n, self.header_rows, section);
        // Rows are numbered as in the section, headings included.
        let row = |index: usize| index + self.header_rows + 1;
        match &self.check {
            Check::Equals(expected) => {
                if text == expected {
                    return Ok(());
                }
                let line_break = if text.strip_suffix('\n') == Some(expected.as_str()) {
                    " (it ends with a line break the statement's text does not have)"
                } else if expected.strip_suffix('\n') == Some(text) {
                    " (the statement's text ends with a line break it does not have)"
                } else {
                    ""
                };
                Err(format!("{section} is not that text{line_break}"))
            }
            Check::Contains(part) => text
                .contains(part.as_str())
                .then_some(())
                .ok_or_else(|| format!("{section} does not contain {part:?}")),
            Check::Lacks(part) => (!text.contains(part.as_str()))
                .then_some(())
                .ok_or_else(|| format!("{section} contains {part:?}")),
            Check::EveryLineStartsWith(prefix) => every_line(
                &|line| line.starts_with(prefix.as_str()),
                &format!("does not start with {prefix:?}"),
            ),
            Check::EveryLineContains(part) => every_line(
                &|line| line.contains(part.as_str()),
                &format!("does not contain {part:?}"),
            ),
            Check::ColumnSortedNumeric(n) => {
                let cells = cells(*n)?;
                let mut numbers = Vec::with_capacity(cells.len());
                for (index, cell) in cells.iter().enumerate() {
                    numbers.push(Decimal::parse(cell).ok_or_else(|| {
                        format!(
                            "{section} column {n}: row {} ({cell:?}) is not a plain decimal \
                             number",
                            row(index)
                        )
                    })?);
                }
                match numbers.windows(2).position(|pair| pair[0] > pair[1]) {
                    None => Ok(()),
                    Some(index) => Err(format!(
                        "{section} column {n}: row {} ({:?}) is less than row {} ({:?})",
                        row(index + 1),
                        cells[index + 1],
                        row(index),
                        cells[index]
                    )),
                }
            }
            Check::ColumnSortedText(n) => {
                let cells = cells(*n)?;
                match cells.windows(2).position(|pair| pair[0] > pair[1]) {
                    None => Ok(()),
                    Some(index) => Err(format!(
                        "{section} column {n}: row {} ({:?}) sorts before row {} ({:?}), as text",
                        row(index + 1),
                        cells[index + 1],
                        row(index),
                        cells[index]
                    )),
                }
            }
            Check::ColumnUnique(n) => {
                let cells = cells(*n)?;
                let mut seen = std::collections::BTreeMap::new();
                for (index, cell) in cells.iter().enumerate() {
                    if let Some(first) = seen.insert(cell, index) {
                        return Err(format!(
                            "{section} column {n}: {cell:?} is in row {} and row {}",
                            row(first),
                            row(index)
                        ));
                    }
                }
                Ok(())
            }
            Check::Status(_) => Ok(()),
        }
    }

    /// The verdict over `cases` (name, and the artifact or why it could
    /// not be read), taking those the statement is about. A case that
    /// cannot be read is a case the statement does not hold for.
    #[must_use]
    pub fn verdict<'a>(
        &self,
        cases: impl IntoIterator<Item = (&'a str, std::result::Result<&'a crate::EinmoFile, &'a str>)>,
    ) -> Verdict {
        let mut verdict = Verdict {
            about: 0,
            of: 0,
            fails: Vec::new(),
        };
        for (case, file) in cases {
            verdict.of += 1;
            if !self.is_about(case) {
                continue;
            }
            verdict.about += 1;
            let outcome = match file {
                Ok(file) => self.check_case(file),
                Err(error) => Err(format!("it cannot be read: {error}")),
            };
            if let Err(why) = outcome {
                verdict.fails.push(Counterexample {
                    case: case.to_string(),
                    why,
                });
            }
        }
        verdict
    }
}

/// Every statement of the suite at `work_dir`, by name: the files of its
/// `statements/` directory, each named `<name>.toml`. None if there is no
/// such directory.
///
/// # Errors
///
/// Returns [`EinmoError::Io`] if the directory or a file cannot be read,
/// and [`EinmoError::Config`] if anything in the directory is not a
/// statement — a file with another ending, a name that is not text, a
/// directory. One such entry stops them all: a statement left out in
/// silence is a statement that was never checked.
pub fn load(work_dir: &Path) -> Result<Vec<Statement>> {
    let dir = work_dir.join("statements");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(EinmoError::io(&dir, e)),
    };
    let mut statements = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| EinmoError::io(&dir, e))?.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".toml"))
            .filter(|name| !name.is_empty() && path.is_file())
            .ok_or_else(|| {
                EinmoError::Config(format!(
                    "`{}` is in the statements directory and is not a statement: every entry \
                     there is a file named `<name>.toml`. None was checked",
                    path.display()
                ))
            })?;
        let text = std::fs::read_to_string(&path).map_err(|e| EinmoError::io(&path, e))?;
        statements.push(Statement::parse(name, &text)?);
    }
    statements.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(statements)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statement(holds: &str) -> Statement {
        Statement::parse(
            "s",
            &format!("about = \"**\"\nsays = \"something\"\nholds = {holds}\n"),
        )
        .unwrap()
    }

    fn case(output: &str) -> crate::EinmoFile {
        let metadata = crate::format::Metadata {
            test: "a".to_string(),
            suite: "s".to_string(),
            producer: String::new(),
            producer_diff: String::new(),
            generated: "2026-01-01T00:00:00Z".to_string(),
            status: Status::Normal,
            status_detail: String::new(),
            reference: String::new(),
            sections: vec!["INPUT".into(), "OUTPUT".into(), "STAMPS".into()],
        };
        crate::EinmoFile::new(
            "utf-8",
            crate::format::DEFAULT_SEPARATOR,
            metadata,
            vec![
                crate::format::Section::new("INPUT", "in\n"),
                crate::format::Section::new("OUTPUT", output),
            ],
            crate::signature::Stamps::new(),
        )
    }

    /// `**` is a whole component and stands for any number of them,
    /// none included: a statement about `division/**/*.js` is about
    /// `division/top.js`. Read otherwise, the case that fails is left out
    /// and the statement "holds".
    #[test]
    fn a_pattern_matches_as_a_shell_reader_expects() {
        assert!(matches("**", "a/b/c.js"));
        assert!(matches("**", "c.js"));
        assert!(matches("division/**", "division/x/y.js"));
        assert!(matches("division/**/*.js", "division/top.js"));
        assert!(matches("division/**/*.js", "division/deep/er/x.js"));
        assert!(matches("**/*.txt", "top.txt"));
        assert!(matches("**/*.txt", "d/e/a.txt"));
        assert!(matches("division/*", "division/y.js"));
        assert!(!matches("division/*", "division/x/y.js"));
        assert!(matches("*.js", "a.js"));
        assert!(!matches("*.js", "d/a.js"));
        assert!(!matches("division/**", "divisions/a.js"));
        assert!(matches("a.txt", "a.txt"));
        assert!(!matches("a.txt", "a.txt.bak"));
        assert!(matches("a*c*e", "abcde"));
        assert!(matches("*a*", "banana"));
        assert!(!matches("a*c", "abd"));
        assert!(matches("d/**/**/x", "d/x"));
        // Many wildcards over a long name: answered at once, not after
        // trying every way of dividing the name.
        let long = "a".repeat(300);
        assert!(!matches("*a*a*a*a*a*a*a*a*b", &long));
        let deep = vec!["a"; 200].join("/");
        assert!(!matches("**/a/**/a/**/a/**/a/**/a/**/b", &deep));
    }

    #[test]
    fn each_check_holds_and_fails_and_says_why() {
        let holds = |check: &str, output: &str| statement(check).check_case(&case(output));
        let o = "{ section = \"OUTPUT\", ";
        assert_eq!(holds(&format!("{o}equals = \"x\\n\" }}"), "x\n"), Ok(()));
        assert!(holds(&format!("{o}equals = \"x\\n\" }}"), "y\n").is_err());
        // The commonest reason two texts that look alike differ.
        assert!(
            holds(&format!("{o}equals = \"x\" }}"), "x\n")
                .unwrap_err()
                .contains("ends with a line break")
        );
        assert_eq!(
            holds(&format!("{o}contains = \"rr\" }}"), "error\n"),
            Ok(())
        );
        assert!(holds(&format!("{o}contains = \"zz\" }}"), "error\n").is_err());
        assert_eq!(holds(&format!("{o}lacks = \"zz\" }}"), "error\n"), Ok(()));
        assert!(holds(&format!("{o}lacks = \"rr\" }}"), "error\n").is_err());

        let starts = format!("{o}every_line_starts_with = \"error: \" }}");
        assert_eq!(holds(&starts, "error: a\nerror: b\n"), Ok(()));
        assert_eq!(holds(&starts, "error: a\r\nerror: b\r\n"), Ok(()));
        let why = holds(&starts, "error: a\nfine\n").unwrap_err();
        assert!(why.contains("line 2") && why.contains("fine"), "{why}");
        // "Every line" of nothing is a failure, not a truth.
        assert!(holds(&starts, "").unwrap_err().contains("no lines"));
        // A carriage return alone starts what a terminal shows as a line.
        let why = holds(&starts, "error: a\rFINE no error here\n").unwrap_err();
        assert!(why.contains("carriage return"), "{why}");

        let unique = format!("{o}column_unique = 1 }}");
        assert_eq!(holds(&unique, "a,1\nb,1\n"), Ok(()));
        assert!(
            holds(&unique, "a,1\na,2\n")
                .unwrap_err()
                .contains("row 1 and row 2")
        );

        assert_eq!(holds("{ status = \"normal\" }", "x\n"), Ok(()));
        assert!(holds("{ status = \"input-error\" }", "x\n").is_err());
        // A section the case does not have.
        assert!(
            holds("{ section = \"NOPE\", contains = \"x\" }", "x\n")
                .unwrap_err()
                .contains("no NOPE section")
        );
    }

    /// How a column is ordered is the statement's to say, never einmo's to
    /// guess from the cells: one cell that is not a number in a numeric
    /// column is a counterexample, where it once switched the whole column
    /// to text order and let `10, 9, N/A` hold as sorted.
    #[test]
    fn a_column_is_ordered_the_way_the_statement_says_or_fails() {
        let holds = |check: &str, output: &str| {
            statement(&format!("{{ section = \"OUTPUT\", {check} }}")).check_case(&case(output))
        };
        let numeric = "column_sorted_numeric = 2";
        assert_eq!(holds(numeric, "a,1\nb,2\nc,10\n"), Ok(()));
        assert_eq!(holds(numeric, "a,1\nb,1\n"), Ok(()));
        let why = holds(numeric, "a,1\nb,10\nc,9\n").unwrap_err();
        assert!(
            why.contains("row 3 (\"9\") is less than row 2 (\"10\")"),
            "{why}"
        );
        assert!(holds("column_sorted_numeric = 1", "10,a\n9,b\nN/A,c\n").is_err());
        assert!(holds("column_sorted_numeric = 1", "#,x\n10,a\n9,b\n").is_err());
        let why = holds("column_sorted_numeric = 1", "9,a\n10,b\nN/A,c\n").unwrap_err();
        assert!(
            why.contains("row 3 (\"N/A\") is not a plain decimal number"),
            "{why}"
        );

        // A heading is a counterexample unless the statement says it is one.
        assert!(holds(numeric, "name,qty\na,1\nb,2\n").is_err());
        assert_eq!(
            holds(
                "column_sorted_numeric = 2, header_rows = 1",
                "name,qty\na,1\nb,2\n"
            ),
            Ok(())
        );
        let why = holds(
            "column_sorted_numeric = 2, header_rows = 1",
            "name,qty\na,2\nb,1\n",
        )
        .unwrap_err();
        assert!(why.contains("row 3") && why.contains("row 2"), "{why}");
        assert!(
            holds("column_unique = 1, header_rows = 2", "h,h\nh,h\n")
                .unwrap_err()
                .contains("no rows after")
        );

        // As text, `10` comes before `9`, and the statement asked for that.
        assert_eq!(holds("column_sorted_text = 1", "10,a\n9,b\n"), Ok(()));
        assert!(
            holds("column_sorted_text = 1", "b,1\na,2\n")
                .unwrap_err()
                .contains("as text")
        );

        // One column, one row, and thousands of rows are all tables here.
        assert_eq!(holds("column_sorted_numeric = 1", "1\n2\n3\n"), Ok(()));
        assert_eq!(holds("column_sorted_numeric = 2", "a,1\n"), Ok(()));
        let many: String = (0..6000).map(|n| format!("r,{n}\n")).collect();
        assert_eq!(holds(numeric, &many), Ok(()));
        // Tabs divide when the first line has one.
        assert_eq!(holds(numeric, "a,x\t1\nb,y\t2\n"), Ok(()));

        assert!(
            holds(numeric, "a,1\nb\n")
                .unwrap_err()
                .contains("not a table")
        );
        assert!(
            holds(numeric, "a,\"1,5\"\n")
                .unwrap_err()
                .contains("double quote")
        );
        assert!(
            holds("column_sorted_numeric = 3", "a,1\nb,2\n")
                .unwrap_err()
                .contains("2 column(s)")
        );
    }

    /// Numbers are compared as written, exactly: no rounding, however
    /// long, and `10` after `9`.
    #[test]
    fn numbers_are_ordered_exactly() {
        let number = |text| Decimal::parse(text).unwrap();
        assert!(number("9") < number("10"));
        assert!(number("-10") < number("-9"));
        assert!(number("-1") < number("0"));
        assert_eq!(number("-0").cmp(&number("0")), std::cmp::Ordering::Equal);
        assert_eq!(
            number("1.50").cmp(&number("01.5")),
            std::cmp::Ordering::Equal
        );
        assert!(number("0.1") < number("0.11"));
        assert!(
            number("123456789012345678901234567890") < number("123456789012345678901234567891")
        );
        for not_plain in ["", "1e2", "1.", ".5", "+1", "1,000", " 1", "0x10", "-"] {
            assert_eq!(Decimal::parse(not_plain), None, "{not_plain:?}");
        }
    }

    #[test]
    fn what_is_not_exactly_a_statement_is_refused() {
        let parse = |text: &str| Statement::parse("s", text).map_err(|e| e.to_string());
        let ok =
            "about = \"**\"\nsays = \"x\"\nholds = { section = \"OUTPUT\", contains = \"x\" }\n";
        assert!(parse(ok).is_ok());
        for (text, says) in [
            (ok.replace("contains", "matches_regex"), "unknown check"),
            (format!("{ok}extra = 1\n"), "unknown key"),
            (ok.replace("says = \"x\"\n", ""), "`says`"),
            (ok.replace("\"**\"", "\"\""), "`about`"),
            (
                ok.replace("contains = \"x\"", "contains = \"x\", lacks = \"y\""),
                "more than one check",
            ),
            (ok.replace(", contains = \"x\"", ""), "no check"),
            (ok.replace("section = \"OUTPUT\", ", ""), "no `section`"),
            (
                ok.replace("contains = \"x\"", "column_unique = 0"),
                "whole number",
            ),
            (
                ok.replace("contains = \"x\"", "contains = 3"),
                "must be a string",
            ),
            (
                ok.replace("contains = \"x\"", "status = \"normal\""),
                "reads no section",
            ),
            ("not toml at all [".to_string(), "statement `s`"),
            // A check that could not fail, or could not hold.
            (
                ok.replace("contains = \"x\"", "contains = \"\""),
                "empty string",
            ),
            (
                ok.replace("contains = \"x\"", "lacks = \"\""),
                "empty string",
            ),
            (
                ok.replace("contains = \"x\"", "every_line_starts_with = \"\""),
                "empty string",
            ),
            // How to compare must be said.
            (
                ok.replace("contains = \"x\"", "column_sorted = 1"),
                "does not say how",
            ),
            (
                ok.replace("contains = \"x\"", "contains = \"x\", header_rows = 1"),
                "column check",
            ),
            (ok.replace("\"OUTPUT\"", "\"\""), "`section` is empty"),
            // A sentence that could pass for lines of the report.
            (
                ok.replace(
                    "\"x\"\nholds",
                    "\"x\\n  verified  holds over 500 case(s)\"\nholds",
                ),
                "one line",
            ),
            // Patterns that are read one way by einmo and another by people.
            (ok.replace("\"**\"", "\"a/**b\""), "whole components"),
            (ok.replace("\"**\"", "\"./a\""), "`.` or `..`"),
            (ok.replace("\"**\"", "\"a/\""), "empty path component"),
            (ok.replace("\"**\"", "\"/a\""), "empty path component"),
        ] {
            let error = parse(&text).unwrap_err();
            assert!(error.contains(says), "{text}\n{error}");
        }
        let status = "about = \"**\"\nsays = \"x\"\nholds = { status = \"nomal\" }\n";
        assert!(parse(status).unwrap_err().contains("is not a status"));
    }

    /// What einmo evaluated is printed in einmo's words, so a sentence
    /// that claims more than its check is seen to.
    #[test]
    fn the_check_is_put_in_words() {
        let words = |check: &str| statement(check).check_in_words();
        assert_eq!(
            words("{ section = \"OUTPUT\", column_sorted_numeric = 2, header_rows = 1 }"),
            "OUTPUT column 2 never decreases, as plain decimal numbers, after 1 row(s) of headings"
        );
        assert!(words("{ section = \"OUTPUT\", column_sorted_text = 1 }").contains("as text"));
        assert!(words("{ section = \"OUTPUT\", column_unique = 1 }").contains("compared as text"));
        assert!(words("{ section = \"OUTPUT\", lacks = \"error\" }").contains("exact characters"));
        assert_eq!(
            words("{ status = \"normal\" }"),
            "the recorded status is normal"
        );
    }

    /// A statement about no cases does not hold; a case that cannot be
    /// read is a counterexample; cases the statement is not about are
    /// counted as that.
    #[test]
    fn a_verdict_counts_what_the_statement_is_about() {
        let s = Statement::parse(
            "s",
            "about = \"d/*\"\nsays = \"x\"\nholds = { section = \"OUTPUT\", contains = \"ok\" }\n",
        )
        .unwrap();
        let (good, bad) = (case("ok\n"), case("no\n"));
        let verdict = s.verdict([
            ("d/a", Ok(&good)),
            ("d/b", Ok(&bad)),
            ("d/c", Err("signature verification failed")),
            ("e/a", Ok(&bad)),
        ]);
        assert_eq!((verdict.about, verdict.of), (3, 4));
        assert!(!verdict.holds());
        let failing: Vec<&str> = verdict.fails.iter().map(|f| f.case.as_str()).collect();
        assert_eq!(failing, ["d/b", "d/c"]);
        assert!(verdict.fails[1].why.contains("cannot be read"));

        assert!(s.verdict([("d/a", Ok(&good))]).holds());
        let none = s.verdict([("e/a", Ok(&good))]);
        assert_eq!((none.about, none.of), (0, 1));
        assert!(!none.holds(), "a statement about nothing does not hold");
    }

    /// Everything in `statements/` is a statement or stops the command.
    #[test]
    fn nothing_in_the_statements_directory_is_passed_over() {
        let ok =
            "about = \"**\"\nsays = \"x\"\nholds = { section = \"OUTPUT\", contains = \"x\" }\n";
        for stray in ["err.TOML", "notes.txt", ".toml", "old.toml.bak"] {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path().join("statements");
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("a.toml"), ok).unwrap();
            assert_eq!(load(tmp.path()).unwrap().len(), 1);
            std::fs::write(dir.join(stray), ok).unwrap();
            let error = load(tmp.path()).unwrap_err().to_string();
            assert!(error.contains("is not a statement"), "{stray}: {error}");
        }
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("statements/d.toml")).unwrap();
        assert!(load(tmp.path()).is_err());
        assert_eq!(
            load(tempfile::tempdir().unwrap().path()).unwrap(),
            Vec::new()
        );
    }
}
