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
//! What a statement holding establishes: that the check passed for every
//! case `about` names, as those cases stood. Nothing about inputs that are
//! not cases. And nothing here is signed: a statement is evaluated and
//! shown.

use crate::error::{EinmoError, Result};
use std::path::Path;

/// One check, applied to one case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// The section's text is exactly this.
    Equals(String),
    /// The section's text contains this.
    Contains(String),
    /// The section's text does not contain this.
    Lacks(String),
    /// Every line of the section starts with this. A section with no
    /// lines fails: "every line" of nothing is not what anyone means.
    EveryLineStartsWith(String),
    /// Every line of the section contains this. As above for no lines.
    EveryLineContains(String),
    /// The section is a table ([`crate::render::render`]) whose column
    /// (counted from 1) never decreases from one row to the next: as
    /// numbers if every cell is a plain decimal number, else as text.
    ColumnSorted(usize),
    /// The section is a table with no value twice in the column.
    ColumnUnique(usize),
    /// The result's recorded status is this (`normal`, `input-error`,
    /// `output-error`). Needs no section.
    Status(String),
}

/// A statement: which cases, what it says, and the check that decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    /// The file's name without `.toml`.
    pub name: String,
    /// Which cases: a pattern over case names. `*` stands for any run of
    /// characters within one path component, `**` for any run at all.
    pub about: String,
    /// The statement in words, for people. einmo does not read it.
    pub says: String,
    /// The section the check reads (empty for [`Check::Status`]).
    pub section: String,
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

/// Whether `pattern` matches the whole of `name`. `*` matches any run of
/// characters other than `/`; `**` matches any run; every other character
/// matches itself.
#[must_use]
pub fn matches(pattern: &str, name: &str) -> bool {
    fn go(pattern: &[char], name: &[char]) -> bool {
        match pattern {
            [] => name.is_empty(),
            ['*', '*', rest @ ..] => (0..=name.len()).any(|taken| go(rest, &name[taken..])),
            ['*', rest @ ..] => (0..=name.len())
                .take_while(|&taken| taken == 0 || name[taken - 1] != '/')
                .any(|taken| go(rest, &name[taken..])),
            [first, rest @ ..] => name.first() == Some(first) && go(rest, &name[1..]),
        }
    }
    let (pattern, name): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), name.chars().collect());
    go(&pattern, &name)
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

/// The cells of column `column` (from 1) of the table `text` is, or why
/// there are none.
fn column(text: &str, column: usize) -> std::result::Result<Vec<String>, String> {
    let table = crate::render::render(text).ok_or("the section is not a table")?;
    let width = table.rows.first().map_or(0, Vec::len);
    if column == 0 || column > width {
        return Err(format!(
            "the table has {width} column(s), and the statement names column {column}"
        ));
    }
    Ok(table
        .rows
        .into_iter()
        .map(|mut row| row.swap_remove(column - 1))
        .collect())
}

impl Statement {
    /// Read a statement from the text of `statements/<name>.toml`.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] for anything that is not exactly a
    /// statement: a key or a check einmo does not know, a value of the
    /// wrong type, no check or more than one. A statement einmo cannot
    /// read is never taken to hold.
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
        let holds = table
            .get("holds")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| bad("`holds` must be a table: `holds = { … }`".to_string()))?;
        let mut section = String::new();
        let mut check = None;
        for (key, value) in holds {
            let string = || {
                value
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| bad(format!("`{key}` must be a string")))
            };
            let number = || {
                value
                    .as_integer()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n >= 1)
                    .ok_or_else(|| bad(format!("`{key}` must be a column number, from 1")))
            };
            let found = match key.as_str() {
                "section" => {
                    section = string()?;
                    continue;
                }
                "equals" => Check::Equals(string()?),
                "contains" => Check::Contains(string()?),
                "lacks" => Check::Lacks(string()?),
                "every_line_starts_with" => Check::EveryLineStartsWith(string()?),
                "every_line_contains" => Check::EveryLineContains(string()?),
                "column_sorted" => Check::ColumnSorted(number()?),
                "column_unique" => Check::ColumnUnique(number()?),
                "status" => Check::Status(string()?),
                other => {
                    return Err(bad(format!(
                        "unknown check `{other}`. The checks are: equals, contains, lacks, \
                         every_line_starts_with, every_line_contains, column_sorted, \
                         column_unique, status"
                    )));
                }
            };
            if check.replace(found).is_some() {
                return Err(bad("`holds` has more than one check".to_string()));
            }
        }
        let check = check.ok_or_else(|| bad("`holds` has no check".to_string()))?;
        match (&check, section.is_empty()) {
            (Check::Status(_), false) => {
                return Err(bad("a `status` check reads no section".to_string()));
            }
            (Check::Status(_), true) | (_, false) => {}
            (_, true) => return Err(bad("`holds` names no `section`".to_string())),
        }
        Ok(Statement {
            name: name.to_string(),
            about,
            says,
            section,
            check,
        })
    }

    /// Whether this statement is about the case named `case`.
    #[must_use]
    pub fn is_about(&self, case: &str) -> bool {
        matches(&self.about, case)
    }

    /// Check one case. `Ok` if the statement holds for it, else why not.
    ///
    /// # Errors
    ///
    /// The reason the check failed for this case, in words.
    pub fn check_case(&self, file: &crate::EinmoFile) -> std::result::Result<(), String> {
        if let Check::Status(expected) = &self.check {
            let status = file.metadata().status.to_string();
            return if &status == expected {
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
            if text.lines().next().is_none() {
                return Err(format!("{section} has no lines"));
            }
            match text.lines().enumerate().find(|(_, line)| !ok(line)) {
                None => Ok(()),
                Some((index, line)) => {
                    Err(format!("{section} line {} {what}: {line:?}", index + 1))
                }
            }
        };
        match &self.check {
            Check::Equals(expected) => (text == expected)
                .then_some(())
                .ok_or_else(|| format!("{section} is not that text")),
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
            Check::ColumnSorted(n) => {
                let cells = column(text, *n).map_err(|why| format!("{section}: {why}"))?;
                let numbers: Option<Vec<Decimal>> =
                    cells.iter().map(|cell| Decimal::parse(cell)).collect();
                let out_of_order = match &numbers {
                    Some(numbers) => numbers.windows(2).position(|pair| pair[0] > pair[1]),
                    None => cells.windows(2).position(|pair| pair[0] > pair[1]),
                };
                match out_of_order {
                    None => Ok(()),
                    Some(row) => Err(format!(
                        "{section} column {n}: row {} ({:?}) comes before row {} ({:?}){}",
                        row + 1,
                        cells[row],
                        row + 2,
                        cells[row + 1],
                        if numbers.is_some() {
                            ""
                        } else {
                            " — compared as text, since not every cell is a plain number"
                        }
                    )),
                }
            }
            Check::ColumnUnique(n) => {
                let cells = column(text, *n).map_err(|why| format!("{section}: {why}"))?;
                let mut seen = std::collections::BTreeMap::new();
                for (row, cell) in cells.iter().enumerate() {
                    if let Some(first) = seen.insert(cell, row) {
                        return Err(format!(
                            "{section} column {n}: {cell:?} is in row {} and row {}",
                            first + 1,
                            row + 1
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
            fails: Vec::new(),
        };
        for (case, file) in cases {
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

/// Every statement of the suite at `work_dir`, by name: the `*.toml`
/// files of its `statements/` directory. None if there is no such
/// directory.
///
/// # Errors
///
/// Returns [`EinmoError::Io`] if the directory or a file cannot be read,
/// and [`EinmoError::Config`] if a file is not a statement: one unreadable
/// statement stops them all, so that none is silently left out.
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
        let Some(name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".toml"))
        else {
            continue;
        };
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
            status: crate::format::Status::Normal,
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

    #[test]
    fn a_pattern_matches_within_a_component_or_across_them() {
        assert!(matches("**", "a/b/c.js"));
        assert!(matches("division/**", "division/x/y.js"));
        assert!(matches("division/*", "division/y.js"));
        assert!(!matches("division/*", "division/x/y.js"));
        assert!(matches("*.js", "a.js"));
        assert!(!matches("*.js", "d/a.js"));
        assert!(matches("**/*.js", "d/e/a.js"));
        assert!(!matches("division/**", "divisions/a.js"));
        assert!(matches("a.txt", "a.txt"));
        assert!(!matches("a.txt", "a.txt.bak"));
        assert!(!matches("", "a"));
    }

    #[test]
    fn each_check_holds_and_fails_and_says_why() {
        let holds = |check: &str, output: &str| statement(check).check_case(&case(output));
        let o = "{ section = \"OUTPUT\", ";
        assert_eq!(holds(&format!("{o}equals = \"x\\n\" }}"), "x\n"), Ok(()));
        assert!(holds(&format!("{o}equals = \"x\\n\" }}"), "y\n").is_err());
        assert_eq!(
            holds(&format!("{o}contains = \"rr\" }}"), "error\n"),
            Ok(())
        );
        assert!(holds(&format!("{o}contains = \"zz\" }}"), "error\n").is_err());
        assert_eq!(holds(&format!("{o}lacks = \"zz\" }}"), "error\n"), Ok(()));
        assert!(holds(&format!("{o}lacks = \"rr\" }}"), "error\n").is_err());

        let starts = format!("{o}every_line_starts_with = \"error: \" }}");
        assert_eq!(holds(&starts, "error: a\nerror: b\n"), Ok(()));
        let why = holds(&starts, "error: a\nfine\n").unwrap_err();
        assert!(why.contains("line 2") && why.contains("fine"), "{why}");
        // "Every line" of nothing is a failure, not a truth.
        assert!(holds(&starts, "").unwrap_err().contains("no lines"));

        let sorted = format!("{o}column_sorted = 2 }}");
        assert_eq!(holds(&sorted, "a,1\nb,2\nc,10\n"), Ok(()));
        let why = holds(&sorted, "a,1\nb,10\nc,9\n").unwrap_err();
        assert!(why.contains("row 2") && why.contains("row 3"), "{why}");
        assert!(
            holds(&sorted, "not a table\n")
                .unwrap_err()
                .contains("not a table")
        );
        assert!(
            holds(&format!("{o}column_sorted = 3 }}"), "a,1\nb,2\n")
                .unwrap_err()
                .contains("2 column(s)")
        );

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

    /// Numbers are compared as written, exactly: no rounding, however
    /// long, and `10` after `9`. A column with one cell that is not a
    /// plain number is compared as text, and the failure says so.
    #[test]
    fn a_numeric_column_is_ordered_as_numbers_without_rounding() {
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
        let sorted = statement("{ section = \"OUTPUT\", column_sorted = 1 }");
        // As text "10" comes before "9"; with a non-number in the column
        // that is how it is compared, and said.
        let why = sorted.check_case(&case("9,a\n10,b\nx,c\n")).unwrap_err();
        assert!(why.contains("compared as text"), "{why}");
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
                ok.replace("contains = \"x\"", "column_sorted = 0"),
                "column number",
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
        ] {
            let error = parse(&text).unwrap_err();
            assert!(error.contains(says), "{text}\n{error}");
        }
    }

    /// A statement about no cases does not hold; a case that cannot be
    /// read is a counterexample; cases the statement is not about are not
    /// counted.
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
        assert_eq!(verdict.about, 3);
        assert!(!verdict.holds());
        let failing: Vec<&str> = verdict.fails.iter().map(|f| f.case.as_str()).collect();
        assert_eq!(failing, ["d/b", "d/c"]);
        assert!(verdict.fails[1].why.contains("cannot be read"));

        assert!(s.verdict([("d/a", Ok(&good))]).holds());
        let none = s.verdict([("e/a", Ok(&good))]);
        assert_eq!(none.about, 0);
        assert!(!none.holds(), "a statement about nothing does not hold");
    }
}
