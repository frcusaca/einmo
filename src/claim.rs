//! (`EIMP-12` prototype.) The review claim: what an agent states, case by
//! case, about the artifacts it promotes to `checked`.
//!
//! einmo enforces the claim's **form**, never its truth: every promoted
//! case has an entry, the verdict and basis come from fixed vocabularies,
//! the statement is not empty, a reference that names a file resolves, and
//! the agent says what it did *not* check. Whether the statement is true is
//! what the reviewer is for.
//!
//! Each artifact carries its own part of the claim — the batch's fields and
//! that case's entry — as a statement record in its stamp chain
//! ([`Stamps::append_statement`](crate::Stamps)), signed by the agent and
//! covered by every later stamp.

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{EinmoError, Result};

/// The verdicts a claim may give. An agent that cannot honestly write one
/// of these does not promote: it flags.
pub const VERDICTS: [&str; 2] = ["correct", "correct-with-note"];
/// What a verdict may rest on.
pub const BASES: [&str; 4] = ["spec", "prior-verified", "reasoning", "other"];

/// One case's entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseClaim {
    /// One of [`VERDICTS`].
    pub verdict: String,
    /// One of [`BASES`].
    pub basis: String,
    /// What the result was checked against, if anything.
    pub reference: Option<String>,
    /// The agent's statement about this case.
    pub statement: String,
}

/// A claim over a batch of cases, as read from a claim file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewClaim {
    specification: String,
    not_checked: String,
    unsure: Option<String>,
    cases: BTreeMap<String, CaseClaim>,
}

/// What one artifact carries: the batch's fields and its own entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactClaim {
    /// The specification the batch was checked against.
    pub specification: String,
    /// What the agent did not check. Never empty.
    pub not_checked: String,
    /// Anything the agent is unsure of.
    pub unsure: Option<String>,
    /// This case's entry.
    pub case: CaseClaim,
}

fn bad(why: String) -> EinmoError {
    EinmoError::Config(format!("claim: {why}"))
}

/// Text a reviewer will read: present, and free of control characters
/// other than newline.
fn readable(what: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(bad(format!("{what} is empty")));
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err(bad(format!("{what} holds a control character")));
    }
    Ok(())
}

fn text_of(table: &toml::Table, key: &str, what: &str) -> Result<Option<String>> {
    match table.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_str()
            .map(|text| Some(text.to_string()))
            .ok_or_else(|| bad(format!("{what} `{key}` is not text"))),
    }
}

fn known_keys(table: &toml::Table, known: &[&str], what: &str) -> Result<()> {
    match table.keys().find(|key| !known.contains(&key.as_str())) {
        Some(unknown) => Err(bad(format!(
            "{what} has `{unknown}`, which einmo does not know"
        ))),
        None => Ok(()),
    }
}

impl CaseClaim {
    fn from_table(table: &toml::Table, what: &str) -> Result<Self> {
        let required = |key: &str| -> Result<String> {
            text_of(table, key, what)?.ok_or_else(|| bad(format!("{what} has no `{key}`")))
        };
        let claim = CaseClaim {
            verdict: required("verdict")?,
            basis: required("basis")?,
            reference: text_of(table, "reference", what)?,
            statement: required("statement")?,
        };
        if !VERDICTS.contains(&claim.verdict.as_str()) {
            return Err(bad(format!(
                "{what} has verdict {:?}: a claim says {}. A case that is neither is flagged, \
                 not promoted",
                claim.verdict,
                VERDICTS.join(" or ")
            )));
        }
        if !BASES.contains(&claim.basis.as_str()) {
            return Err(bad(format!(
                "{what} has basis {:?}: it is one of {}",
                claim.basis,
                BASES.join(", ")
            )));
        }
        readable(&format!("{what}: its statement"), &claim.statement)?;
        if let Some(reference) = &claim.reference {
            readable(&format!("{what}: its reference"), reference)?;
            if reference.contains('\n') {
                return Err(bad(format!("{what}: its reference is more than one line")));
            }
        }
        Ok(claim)
    }
}

const BATCH_KEYS: [&str; 3] = ["specification", "not_checked", "unsure"];
const CASE_KEYS: [&str; 4] = ["verdict", "basis", "reference", "statement"];

impl ReviewClaim {
    /// Read a claim file.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] naming the case and the rule, for
    /// anything that is not a well-formed claim.
    pub fn from_toml(text: &str) -> Result<Self> {
        let table: toml::Table = text.parse().map_err(|e| bad(format!("{e}")))?;
        let mut known: Vec<&str> = BATCH_KEYS.to_vec();
        known.push("case");
        known_keys(&table, &known, "the claim")?;
        let specification = text_of(&table, "specification", "the claim")?.ok_or_else(|| {
            bad("there is no `specification`: say what the cases were checked against".to_string())
        })?;
        readable("`specification`", &specification)?;
        // The most useful thing an agent can tell a reviewer is where to
        // look. "nothing — every statement was checked against the
        // reference" is an acceptable, signed, falsifiable answer; silence
        // is not.
        let not_checked = text_of(&table, "not_checked", "the claim")?.unwrap_or_default();
        if not_checked.trim().is_empty() {
            return Err(bad(
                "`not_checked` is empty: say what was not checked, or that nothing was left \
                 unchecked"
                    .to_string(),
            ));
        }
        readable("`not_checked`", &not_checked)?;
        let unsure = text_of(&table, "unsure", "the claim")?;
        if let Some(unsure) = &unsure {
            readable("`unsure`", unsure)?;
        }
        let entries = table
            .get("case")
            .and_then(toml::Value::as_array)
            .ok_or_else(|| bad("there is no `[[case]]` entry".to_string()))?;
        let mut cases = BTreeMap::new();
        for entry in entries {
            let entry = entry
                .as_table()
                .ok_or_else(|| bad("a `case` entry is not a table".to_string()))?;
            let id = text_of(entry, "id", "a case")?
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| bad("a `[[case]]` entry has no `id`".to_string()))?;
            let what = format!("case {id:?}");
            let mut known: Vec<&str> = CASE_KEYS.to_vec();
            known.push("id");
            known_keys(entry, &known, &what)?;
            let claim = CaseClaim::from_table(entry, &what)?;
            if cases.insert(id, claim).is_some() {
                return Err(bad(format!("{what} has two entries")));
            }
        }
        Ok(ReviewClaim {
            specification,
            not_checked,
            unsure,
            cases,
        })
    }

    /// Every case being promoted has an entry, and every entry is for a
    /// case being promoted (an entry for anything else is a claim written
    /// for another batch).
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] naming the cases.
    pub fn check_covers<'a>(&self, promoted: impl IntoIterator<Item = &'a str>) -> Result<()> {
        let promoted: Vec<&str> = promoted.into_iter().collect();
        let missing: Vec<&str> = promoted
            .iter()
            .copied()
            .filter(|id| !self.cases.contains_key(*id))
            .collect();
        if !missing.is_empty() {
            return Err(bad(format!(
                "no entry for {}: every promoted case is claimed, one by one",
                missing.join(", ")
            )));
        }
        let extra: Vec<&str> = self
            .cases
            .keys()
            .map(String::as_str)
            .filter(|id| !promoted.contains(id))
            .collect();
        if !extra.is_empty() {
            return Err(bad(format!(
                "an entry for {}, which this promotion does not include",
                extra.join(", ")
            )));
        }
        Ok(())
    }

    /// Every reference that names a file names one that exists under
    /// `root`. A reference with a scheme (`https://…`) is not a file and is
    /// not fetched; a `#fragment` is not checked.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] naming the case and the reference.
    pub fn check_references(&self, root: &Path) -> Result<()> {
        let named = std::iter::once(("`specification`".to_string(), &self.specification)).chain(
            self.cases.iter().filter_map(|(id, case)| {
                case.reference
                    .as_ref()
                    .map(|reference| (format!("case {id:?}"), reference))
            }),
        );
        for (what, reference) in named {
            let file = reference.split('#').next().unwrap_or_default();
            // An address is not looked up; a scheme is one only before `#`.
            if file.contains("://") {
                continue;
            }
            let path = Path::new(file);
            let inside = !file.is_empty()
                && path
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_)));
            if !inside || !root.join(path).is_file() {
                return Err(bad(format!(
                    "{what} refers to {reference:?}, and there is no file {file:?} under {}",
                    root.display()
                )));
            }
        }
        Ok(())
    }

    /// The text one artifact carries: the batch's fields and the entry for
    /// `id`. `None` if the claim has no entry for it.
    #[must_use]
    pub fn statement_for(&self, id: &str) -> Option<String> {
        let case = self.cases.get(id)?;
        // Written in the order a reviewer reads it: the verdict and the
        // statement first, then what they rest on, then what was left out.
        let lines = [
            ("verdict", Some(&case.verdict)),
            ("statement", Some(&case.statement)),
            ("basis", Some(&case.basis)),
            ("reference", case.reference.as_ref()),
            ("specification", Some(&self.specification)),
            ("not_checked", Some(&self.not_checked)),
            ("unsure", self.unsure.as_ref()),
        ];
        Some(
            lines
                .into_iter()
                .filter_map(|(key, text)| {
                    text.map(|text| format!("{key} = {}\n", toml::Value::String(text.clone())))
                })
                .collect(),
        )
    }
}

impl ArtifactClaim {
    /// Read the claim an artifact carries from its statement record's text.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] if the text is not a claim in the
    /// form einmo writes.
    pub fn from_statement(text: &str) -> Result<Self> {
        let table: toml::Table = text.parse().map_err(|e| bad(format!("{e}")))?;
        let known: Vec<&str> = BATCH_KEYS.iter().chain(CASE_KEYS.iter()).copied().collect();
        known_keys(&table, &known, "the statement")?;
        let specification = text_of(&table, "specification", "the statement")?
            .ok_or_else(|| bad("the statement names no specification".to_string()))?;
        let not_checked = text_of(&table, "not_checked", "the statement")?
            .ok_or_else(|| bad("the statement does not say what was not checked".to_string()))?;
        let unsure = text_of(&table, "unsure", "the statement")?;
        // The same rules of form as the claim file a statement is made
        // from: a hand-signed statement is held to what einmo writes.
        readable("the statement's `specification`", &specification)?;
        readable("the statement's `not_checked`", &not_checked)?;
        if let Some(unsure) = &unsure {
            readable("the statement's `unsure`", unsure)?;
        }
        Ok(ArtifactClaim {
            specification,
            not_checked,
            unsure,
            case: CaseClaim::from_table(&table, "the statement")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
specification = "docs/spec.md"
not_checked = "nothing: every statement below was checked against the reference"
unsure = "whether §division means integer division"

[[case]]
id = "a.js"
verdict = "correct"
basis = "spec"
reference = "docs/spec.md#division"
statement = "Division by zero raises; the recorded error text matches §division."

[[case]]
id = "b.js"
verdict = "correct-with-note"
basis = "reasoning"
statement = "Two lines\nof statement."
"#;

    #[test]
    fn a_claim_is_read_and_each_artifact_carries_its_own_part() {
        let claim = ReviewClaim::from_toml(GOOD).unwrap();
        claim.check_covers(["a.js", "b.js"]).unwrap();
        let text = claim.statement_for("a.js").unwrap();
        let carried = ArtifactClaim::from_statement(&text).unwrap();
        assert_eq!(carried.specification, "docs/spec.md");
        assert!(carried.not_checked.starts_with("nothing:"));
        assert_eq!(
            carried.unsure.as_deref(),
            Some("whether §division means integer division")
        );
        assert_eq!(carried.case.verdict, "correct");
        assert_eq!(
            carried.case.reference.as_deref(),
            Some("docs/spec.md#division")
        );
        // The other case's entry is not in it.
        assert!(!text.contains("Two lines"));
        let other = ArtifactClaim::from_statement(&claim.statement_for("b.js").unwrap()).unwrap();
        assert_eq!(other.case.statement, "Two lines\nof statement.");
        assert_eq!(other.case.reference, None);
        assert!(claim.statement_for("c.js").is_none());
        // The text is one a statement record accepts: no control
        // characters but newline.
        assert!(
            !text.chars().any(|c| c.is_control() && c != '\n'),
            "{text:?}"
        );
    }

    /// Each rule of form, broken one at a time, is refused with a message
    /// naming the case or the field.
    #[test]
    fn a_claim_that_breaks_a_rule_of_form_is_refused_naming_what_broke() {
        let refused = |from: &str, to: &str, word: &str| {
            let changed = GOOD.replacen(from, to, 1);
            assert_ne!(changed, GOOD, "{from}");
            let error = ReviewClaim::from_toml(&changed).unwrap_err().to_string();
            assert!(error.contains(word), "{from} -> {to}: {error}");
        };
        refused(
            "verdict = \"correct\"\n",
            "verdict = \"plausible\"\n",
            "\"a.js\"",
        );
        refused(
            "verdict = \"correct\"\n",
            "verdict = \"plausible\"\n",
            "flagged",
        );
        refused("basis = \"spec\"", "basis = \"vibes\"", "basis");
        refused(
            "statement = \"Division",
            "statement = \"\"\nx = \"Division",
            "x",
        );
        refused(
            "statement = \"Division by zero raises; the recorded error text matches §division.\"",
            "statement = \"  \"",
            "statement is empty",
        );
        refused(
            "not_checked = \"nothing: every statement below was checked against the reference\"",
            "not_checked = \"\"",
            "not_checked",
        );
        refused(
            "not_checked = \"nothing: every statement below was checked against the reference\"\n",
            "",
            "not_checked",
        );
        refused("specification = \"docs/spec.md\"\n", "", "specification");
        refused("id = \"b.js\"", "id = \"a.js\"", "two entries");
        refused("id = \"b.js\"\n", "", "no `id`");
        refused(
            "statement = \"Two lines\\nof statement.\"",
            "",
            "no `statement`",
        );
        refused("Two lines", "Two\\u001b[2Jlines", "control character");
        assert!(ReviewClaim::from_toml("specification = \"s\"\nnot_checked = \"n\"\n").is_err());
    }

    #[test]
    fn a_claim_covers_exactly_the_cases_promoted() {
        let claim = ReviewClaim::from_toml(GOOD).unwrap();
        let missing = claim
            .check_covers(["a.js", "b.js", "c.js"])
            .unwrap_err()
            .to_string();
        assert!(missing.contains("no entry for c.js"), "{missing}");
        let extra = claim.check_covers(["a.js"]).unwrap_err().to_string();
        assert!(extra.contains("an entry for b.js"), "{extra}");
    }

    /// Found by review: a hand-signed statement passed the gate with an
    /// empty specification and control characters, and `#://` after a
    /// missing file's name passed it off as an address.
    #[test]
    fn a_statement_is_held_to_the_form_of_the_claim_it_is_made_from() {
        let good = "specification = \"docs/spec.md\"\nnot_checked = \"nothing\"\nverdict = \"correct\"\nbasis = \"spec\"\nstatement = \"ok\"\n";
        ArtifactClaim::from_statement(good).unwrap();
        for (from, to) in [
            ("\"docs/spec.md\"", "\"\""),
            ("\"nothing\"", "\"\\u001b[2J\""),
            ("not_checked", "unsure = \"\"\nnot_checked"),
        ] {
            let bad = good.replacen(from, to, 1);
            assert_ne!(bad, good);
            assert!(ArtifactClaim::from_statement(&bad).is_err(), "{bad}");
        }
        let root = tempfile::tempdir().unwrap();
        let disguised = GOOD.replacen("\"docs/spec.md\"", "\"no/such/spec.md#://\"", 1);
        assert_ne!(disguised, GOOD);
        let error = ReviewClaim::from_toml(&disguised)
            .unwrap()
            .check_references(root.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains("no/such/spec.md"), "{error}");
    }

    #[test]
    fn a_reference_that_names_a_file_must_name_one_that_exists() {
        let claim = ReviewClaim::from_toml(GOOD).unwrap();
        let root = tempfile::tempdir().unwrap();
        let error = claim.check_references(root.path()).unwrap_err().to_string();
        assert!(error.contains("docs/spec.md"), "{error}");
        std::fs::create_dir(root.path().join("docs")).unwrap();
        std::fs::write(root.path().join("docs/spec.md"), "# spec\n").unwrap();
        claim.check_references(root.path()).unwrap();
        // A link is not a file; a path that leaves the root is refused.
        let linked = GOOD.replacen("docs/spec.md#division", "https://example.org/spec", 1);
        ReviewClaim::from_toml(&linked)
            .unwrap()
            .check_references(root.path())
            .unwrap();
        let outside = GOOD.replacen("docs/spec.md#division", "docs/../docs/spec.md", 1);
        let error = ReviewClaim::from_toml(&outside)
            .unwrap()
            .check_references(root.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains("\"a.js\""), "{error}");
    }

    #[test]
    fn a_statement_that_is_not_a_claim_is_not_read_as_one() {
        for text in [
            "just some words",
            "specification = \"s\"\nnot_checked = \"n\"\n",
            "specification = \"s\"\nnot_checked = \"\"\nverdict = \"correct\"\nbasis = \"spec\"\nstatement = \"x\"\n",
            "specification = \"s\"\nnot_checked = \"n\"\nverdict = \"sure\"\nbasis = \"spec\"\nstatement = \"x\"\n",
            "specification = \"s\"\nnot_checked = \"n\"\nverdict = \"correct\"\nbasis = \"spec\"\nstatement = \"x\"\nextra = \"y\"\n",
        ] {
            assert!(ArtifactClaim::from_statement(text).is_err(), "{text}");
        }
    }
}
