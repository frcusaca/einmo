//! The `.einmo` containment envelope: parse and serialize (FOOP-92 §4).
//!
//! A `.einmo` file is a **header line**, then **sections** separated by a
//! configurable **separator string**, in the order declared by the metadata
//! section, ending with the JSON STAMPS section and an optional unsigned
//! advisory line.
//!
//! ```text
//! #einmo 1 encoding=utf-8 separator=①\n
//! <metadata>
//! ①
//! <INPUT body>
//! ①
//! <OUTPUT body>            (one per evaluator chunk: OUTPUT, OUTPUT[1], …)
//! ①
//! <perspective bodies…>    (zero or more, named in metadata)
//! ①
//! <COMMENTS body>
//! ①
//! <STAMPS — one JSON object per line>
//! # flagged: <reason> <ISO8601>   (optional, unsigned advisory)
//! ```
//!
//! Einmo is language-agnostic: bodies are opaque text. The **collision rule**
//! (§4.1) refuses to serialize any section whose content contains the
//! configured separator — parsing then stays trivially byte-exact.

use crate::error::{EinmoError, Result};
use crate::signature::{StageKeypair, StampCheck, Stamps};

/// The envelope format version emitted by this build, and the only one it
/// reads.
pub const FORMAT_VERSION: u32 = 1;

/// The format version an artifact's header **declares**, if its first line
/// is an `#einmo <number> …` header at all. Reads the header only: it says
/// nothing about whether the artifact is well-formed or its signatures
/// valid.
///
/// Used to tell an artifact written by a newer einmo — which this build
/// cannot read and must not call tampered — from a damaged one.
#[must_use]
pub fn declared_format_version(bytes: &[u8]) -> Option<u32> {
    let first_line = bytes.split(|&byte| byte == b'\n').next()?;
    let header = std::str::from_utf8(first_line).ok()?;
    let mut parts = header.split_whitespace();
    if parts.next()? != "#einmo" {
        return None;
    }
    parts.next()?.parse().ok()
}

/// The default section separator: `①` (U+2460) followed by LF.
pub(crate) const DEFAULT_SEPARATOR: &str = "①\n";

/// The Foolish-suite separator: `!!` (a Foolish line comment) followed by LF.
pub(crate) const FOOLISH_SEPARATOR: &str = "!!\n";

/// The metadata `status` field — whether the *harness* ran normally.
///
/// An *expected* error result (a division-by-zero alarm, "infinite loop
/// detected") is [`Status::Normal`]; `status` marks harness abnormality, not
/// the program-under-test's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The evaluator ran to completion (even if the program produced an error
    /// *value*). Promotable all the way to `verified/`.
    Normal,
    /// The evaluator could not parse/accept the input.
    InputError,
    /// Evaluation failed abnormally (panic, crash, harness fault).
    OutputError,
}

impl std::fmt::Display for Status {
    /// The wire spelling — the same token that appears in the `status:`
    /// metadata line, so callers never re-derive it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Normal => "normal",
            Status::InputError => "input-error",
            Status::OutputError => "output-error",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s {
            "normal" => Ok(Status::Normal),
            "input-error" => Ok(Status::InputError),
            "output-error" => Ok(Status::OutputError),
            other => Err(EinmoError::Parse(format!("unknown status {other:?}"))),
        }
    }
}

/// A named section body (INPUT, `OUTPUT[i]`, a perspective, COMMENTS, DIFF).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    name: String,
    body: String,
}

impl Section {
    /// Construct a section from its name and opaque body text.
    #[must_use]
    pub fn new(name: impl Into<String>, body: impl Into<String>) -> Self {
        Section {
            name: name.into(),
            body: body.into(),
        }
    }

    /// The section name as it appears in the metadata `sections:` list.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The opaque section body.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }
}

/// The metadata section — key/value lines in a fixed, byte-stable order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    /// Test name = mirror-relative input path.
    pub test: String,
    /// Suite identity.
    pub suite: String,
    /// Commit SHA of the producing tree.
    pub producer: String,
    /// SHA of `git diff` when the tree is dirty; empty when clean (omitted).
    pub producer_diff: String,
    /// ISO-8601 UTC generation time.
    pub generated: String,
    /// Harness status.
    pub status: Status,
    /// Free-text specifics when `status != normal` (may be multi-line — stored
    /// single-line-escaped in the envelope).
    pub status_detail: String,
    /// For dependent einmos (§4.7): the reference's mirror-relative name.
    /// Empty when this is not a dependent.
    pub reference: String,
    /// The ordered section names (INPUT, OUTPUT, …, COMMENTS, STAMPS).
    pub sections: Vec<String>,
}

impl Metadata {
    /// Serialize to the fixed-order key/value block (no trailing separator).
    fn serialize(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("test: {}\n", self.test));
        out.push_str(&format!("suite: {}\n", self.suite));
        out.push_str(&format!("producer: {}\n", self.producer));
        if !self.producer_diff.is_empty() {
            out.push_str(&format!("producer-diff: {}\n", self.producer_diff));
        }
        out.push_str(&format!("generated: {}\n", self.generated));
        out.push_str(&format!("status: {}\n", self.status.as_str()));
        out.push_str(&format!(
            "status-detail: {}\n",
            escape_line(&self.status_detail)
        ));
        if !self.reference.is_empty() {
            out.push_str(&format!("reference: {}\n", self.reference));
        }
        out.push_str(&format!("sections: {}", self.sections.join(", ")));
        out
    }

    fn parse(block: &str) -> Result<Self> {
        let mut test = None;
        let mut suite = None;
        let mut producer = None;
        let mut producer_diff = String::new();
        let mut generated = None;
        let mut status = None;
        let mut status_detail = String::new();
        let mut reference = String::new();
        let mut sections = None;

        // One meaning per file. A repeated key would be read as its last
        // value here while a person reading the file sees the first; both
        // are signed, so the signature settles nothing between them.
        let mut seen: Vec<&str> = Vec::new();
        for line in block.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            if matches!(
                key,
                "test"
                    | "suite"
                    | "producer"
                    | "producer-diff"
                    | "generated"
                    | "status"
                    | "status-detail"
                    | "reference"
                    | "sections"
            ) {
                if seen.contains(&key) {
                    return Err(EinmoError::Parse(format!(
                        "metadata key `{key}` appears more than once"
                    )));
                }
                seen.push(key);
            }
            let value = value.trim_start_matches(' ');
            match key {
                "test" => test = Some(value.to_string()),
                "suite" => suite = Some(value.to_string()),
                "producer" => producer = Some(value.to_string()),
                "producer-diff" => producer_diff = value.to_string(),
                "generated" => generated = Some(value.to_string()),
                "status" => status = Some(Status::parse(value)?),
                "status-detail" => status_detail = unescape_line(value),
                "reference" => reference = value.to_string(),
                "sections" => {
                    let names = value
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>();
                    // A section is looked up by name, which finds the first.
                    // A second one of the same name would be signed, never
                    // compared, and easy to miss.
                    if let Some(repeated) = names
                        .iter()
                        .enumerate()
                        .find(|(i, name)| names[..*i].contains(name))
                        .map(|(_, name)| name)
                    {
                        return Err(EinmoError::Parse(format!(
                            "section `{repeated}` is declared more than once"
                        )));
                    }
                    // A name is printed to a reviewer and used to look the
                    // section up: it holds nothing a terminal acts on, and
                    // nothing that reads as another name.
                    if let Some(name) = names
                        .iter()
                        .find(|name| !name.bytes().all(|byte| byte.is_ascii_graphic()))
                    {
                        return Err(EinmoError::Parse(format!(
                            "section name {name:?} is not printable ASCII without spaces"
                        )));
                    }
                    // `stamps` beside `STAMPS` would be a signed section that
                    // looks like the stamp block and is treated as neither.
                    if let Some(name) = names
                        .iter()
                        .find(|name| name.eq_ignore_ascii_case("STAMPS") && *name != "STAMPS")
                    {
                        return Err(EinmoError::Parse(format!(
                            "section `{name}` differs from `STAMPS` only in case"
                        )));
                    }
                    sections = Some(names);
                }
                _ => {}
            }
        }

        Ok(Metadata {
            test: test.ok_or_else(|| EinmoError::Parse("missing metadata `test`".into()))?,
            suite: suite.ok_or_else(|| EinmoError::Parse("missing metadata `suite`".into()))?,
            producer: producer
                .ok_or_else(|| EinmoError::Parse("missing metadata `producer`".into()))?,
            producer_diff,
            generated: generated
                .ok_or_else(|| EinmoError::Parse("missing metadata `generated`".into()))?,
            status: status.ok_or_else(|| EinmoError::Parse("missing metadata `status`".into()))?,
            status_detail,
            reference,
            sections: sections
                .ok_or_else(|| EinmoError::Parse("missing metadata `sections`".into()))?,
        })
    }
}

/// Escape a possibly-multi-line value onto a single metadata line.
fn escape_line(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

/// Inverse of [`escape_line`].
fn unescape_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A parsed `.einmo` file: header, metadata, ordered bodies, stamps, and an
/// optional unsigned advisory line.
///
/// Construct via [`EinmoFile::new`] (in-memory) or parse via
/// [`EinmoFile::parse`]. Reading from disk with verify-on-inspect lives in the
/// `verify` module ([`EinmoFile::from_file`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EinmoFile {
    encoding: String,
    separator: String,
    metadata: Metadata,
    /// Body sections in file order: INPUT, OUTPUT…, perspectives, COMMENTS,
    /// (DIFF). Excludes the metadata and STAMPS sections.
    sections: Vec<Section>,
    stamps: Stamps,
    /// The unsigned `# flagged: …` advisory line, if present (without the LF).
    advisory: Option<String>,
}

impl EinmoFile {
    /// Assemble an in-memory envelope from its parts.
    ///
    /// `sections` are the body sections in file order (INPUT first). The
    /// metadata `sections:` list is not auto-derived here — the suite builder
    /// sets it — but [`EinmoFile::serialize`] validates that the declared list
    /// matches the actual bodies plus the trailing STAMPS.
    #[must_use]
    pub fn new(
        encoding: impl Into<String>,
        separator: impl Into<String>,
        metadata: Metadata,
        sections: Vec<Section>,
        stamps: Stamps,
    ) -> Self {
        EinmoFile {
            encoding: encoding.into(),
            separator: separator.into(),
            metadata,
            sections,
            stamps,
            advisory: None,
        }
    }

    /// The file's metadata.
    #[must_use]
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// The body sections in file order.
    #[must_use]
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// The stamp chain.
    #[must_use]
    pub fn stamps(&self) -> &Stamps {
        &self.stamps
    }

    /// The configured section separator.
    #[must_use]
    pub fn separator(&self) -> &str {
        &self.separator
    }

    /// The unsigned advisory line, if the file was flagged.
    #[must_use]
    pub fn advisory(&self) -> Option<&str> {
        self.advisory.as_deref()
    }

    /// Look up a body section by name.
    #[must_use]
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name() == name)
    }

    /// Whether this file has identical INPUT, OUTPUT, and stamp public keys
    /// as `other`. Ignores metadata (timestamps, producer, git sha) and
    /// signatures — only compares content and signing key identity.
    #[must_use]
    pub fn content_matches(&self, other: &EinmoFile) -> bool {
        let sections_same = self.sections().len() == other.sections().len()
            && self
                .sections()
                .iter()
                .zip(other.sections().iter())
                .all(|(s, o)| s.name() == o.name() && s.body() == o.body());
        let self_keys: Vec<_> = self
            .stamps()
            .entries()
            .iter()
            .map(|s| (s.key(), s.pubkey_hex()))
            .collect();
        let other_keys: Vec<_> = other
            .stamps()
            .entries()
            .iter()
            .map(|s| (s.key(), s.pubkey_hex()))
            .collect();
        sections_same && self_keys == other_keys
    }

    /// Replace the stamp chain (used by transitions after appending a stamp).
    pub(crate) fn set_stamps(&mut self, stamps: Stamps) {
        self.stamps = stamps;
    }

    /// Attach (or replace) the unsigned advisory line.
    pub(crate) fn set_advisory(&mut self, advisory: impl Into<String>) {
        self.advisory = Some(advisory.into());
    }

    /// Drop the unsigned advisory block. Nothing signed changes.
    pub(crate) fn clear_advisory(&mut self) {
        self.advisory = None;
    }

    /// The exact file bytes **before the first stamp line** — the message the
    /// generation chain and every stage stamp cover.
    ///
    /// This is: header line + LF, then each section (metadata, bodies) joined
    /// by the separator, then the separator that introduces the STAMPS section.
    #[must_use]
    pub fn signed_prefix(&self) -> Vec<u8> {
        let mut out = self.header_line();
        out.push('\n');
        out.push_str(&self.metadata.serialize());
        out.push_str(&self.separator);
        for section in &self.sections {
            out.push_str(&section.body);
            out.push_str(&self.separator);
        }
        // The final separator above introduces the STAMPS section.
        out.into_bytes()
    }

    fn header_line(&self) -> String {
        format!(
            "#einmo {FORMAT_VERSION} encoding={} separator={}",
            self.encoding,
            escape_separator(&self.separator)
        )
    }

    /// Verify every stamp against this file's own signed prefix.
    ///
    /// This checks the file as parsed, written back in einmo's form — not
    /// the bytes it was read from — and returns an empty list for a file
    /// with no stamps. To decide whether bytes from disk can be trusted,
    /// use [`verify_bytes`](crate::verify_bytes): it is what every einmo
    /// command and gate uses.
    #[must_use]
    pub fn verify_all(&self) -> Vec<StampCheck> {
        self.stamps.verify_chain(&self.signed_prefix())
    }

    /// Append a `stage_key` stamp signed by the key derived from `passphrase`.
    ///
    /// The caller must have already verified the chain (verify-on-inspect);
    /// this method assumes the existing stamps are valid and appends over all
    /// current file bytes. Returns the hex pubkey of the appended stamp so the
    /// caller can warn on a non-human (computer-key) verified attestation.
    /// Append this stage's stamp, signing with a keypair the caller derived.
    ///
    /// Argon2id derivation is deliberately expensive (~1.8s at the pinned
    /// parameters), and every file in a batch is signed with the *same* stage
    /// key — so the key is derived once by the caller and passed in. Deriving
    /// per file made a 161-file promotion cost ~5 minutes of pure CPU for
    /// ~0.2ms of actual Ed25519 signing.
    ///
    /// The plaintext key exists only inside [`StageKeypair::with_signing_key`].
    pub(crate) fn append_stage_stamp_with(
        &mut self,
        stage_key: &str,
        keypair: &StageKeypair,
    ) -> String {
        let prefix = self.stamps.prefix_for_next_stamp(&self.signed_prefix());
        // The plaintext key exists only inside this closure.
        keypair.with_signing_key(|signing| self.stamps.append_stage(stage_key, signing, &prefix));
        keypair.pubkey_hex()
    }

    /// (`EIMP-12` prototype.) Append a statement record for `stage`
    /// (`checked`, not `stage:checked`), signed by `keypair`. The caller
    /// appends that key's stage stamp next, which covers the record.
    pub(crate) fn append_statement_with(
        &mut self,
        stage: &str,
        text: &str,
        keypair: &StageKeypair,
    ) -> Result<()> {
        let prefix = self.stamps.prefix_for_next_stamp(&self.signed_prefix());
        keypair
            .with_signing_key(|signing| self.stamps.append_statement(stage, text, signing, &prefix))
    }

    /// (`EIMP-91` prototype.) Append a claim stamp for `stage_key` under
    /// the composite suite. It covers every byte now in the file, the
    /// existing stamps included.
    pub(crate) fn append_stage_claim_with(
        &mut self,
        stage_key: &str,
        keypair: &crate::composite::CompositeKeypair,
    ) -> Result<()> {
        let prefix = self.stamps.prefix_for_next_stamp(&self.signed_prefix());
        self.stamps.append_stage_claim(stage_key, keypair, &prefix)
    }

    /// `true` iff the whole stamp chain verifies **and a stage stamp is in
    /// it**. A file with no stamps, or with only `compiled` and
    /// `configured` (which sign keys, not content), has nothing vouching
    /// for what it holds; "every stamp verifies" would be true of it and
    /// mean nothing.
    ///
    /// Like [`verify_all`](Self::verify_all) this checks the parsed form.
    /// For bytes from disk use [`verify_bytes`](crate::verify_bytes).
    #[must_use]
    pub fn chain_valid(&self) -> bool {
        self.stamps
            .entries()
            .iter()
            .any(crate::signature::Stamp::signs_content)
            && self.stamps.chain_valid(&self.signed_prefix())
    }

    /// Serialize to the byte-exact `.einmo` file form.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::SeparatorCollision`] if any section body (or the
    /// metadata) contains the configured separator — the suite must configure a
    /// different separator (§4.1).
    pub fn serialize(&self) -> Result<Vec<u8>> {
        // The header carries the separator as one whitespace-delimited word
        // (with `\n` and `\\` escaped). A separator it cannot carry would
        // produce a file that signs and then cannot be read back.
        let in_header = escape_separator(&self.separator);
        if in_header.is_empty() || in_header.chars().any(char::is_whitespace) {
            return Err(EinmoError::Config(format!(
                "the section separator {:?} cannot be written in an artifact's header line: \
                 it must be non-empty and contain no space, tab or carriage return (a newline \
                 is fine)",
                self.separator
            )));
        }
        // Collision rule: no signed section may contain the separator sequence.
        let meta = self.metadata.serialize();
        if meta.contains(&self.separator) {
            return Err(EinmoError::SeparatorCollision {
                section: "metadata".into(),
            });
        }
        for section in &self.sections {
            if section.body.contains(&self.separator) {
                return Err(EinmoError::SeparatorCollision {
                    section: section.name.clone(),
                });
            }
        }

        // The advisory follows the STAMPS section, and the reader finds
        // that section by the LAST separator: one inside the advisory would
        // move it, and the file would not read back.
        if self
            .advisory
            .as_ref()
            .is_some_and(|advisory| advisory.contains(&self.separator))
        {
            return Err(EinmoError::SeparatorCollision {
                section: "advisory (a flag's reason must not contain the section separator)".into(),
            });
        }
        let mut out = self.signed_prefix();
        out.extend_from_slice(self.stamps.serialize().as_bytes());
        if let Some(advisory) = &self.advisory {
            out.push(b'\n');
            out.extend_from_slice(advisory.as_bytes());
        }
        Ok(out)
    }

    /// Parse a `.einmo` file from bytes.
    ///
    /// This does **not** verify signatures; use `EinmoFile::from_file` (the
    /// `verify` module) for verify-on-inspect.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Parse`] on a malformed header, missing section, or
    /// bad UTF-8.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let text =
            std::str::from_utf8(bytes).map_err(|e| EinmoError::Parse(format!("bad utf-8: {e}")))?;

        let (header, rest) = text
            .split_once('\n')
            .ok_or_else(|| EinmoError::Parse("missing header line".into()))?;
        let (encoding, separator) = parse_header(header)?;

        // Split off the optional advisory block, which sits after the STAMPS
        // section and is not part of the separated body.
        let (main, advisory) = split_advisory(rest, &separator);

        let parts: Vec<&str> = main.split(&separator).collect();
        if parts.len() < 3 {
            return Err(EinmoError::Parse(
                "too few sections (need metadata, ≥1 body, STAMPS)".into(),
            ));
        }

        let metadata = Metadata::parse(parts[0])?;
        // The last part is STAMPS; everything between is body sections.
        let stamps = Stamps::parse(parts[parts.len() - 1])?;

        // Body section names come from metadata.sections minus the trailing
        // STAMPS entry. There must be exactly one body part per declared name.
        let declared_bodies: Vec<&String> = metadata
            .sections
            .iter()
            .filter(|s| s.as_str() != "STAMPS")
            .collect();
        let body_parts = &parts[1..parts.len() - 1];
        if body_parts.len() != declared_bodies.len() {
            return Err(EinmoError::Parse(format!(
                "declared {} body sections but found {}",
                declared_bodies.len(),
                body_parts.len()
            )));
        }
        let sections = declared_bodies
            .iter()
            .zip(body_parts.iter())
            .map(|(name, body)| Section::new((*name).clone(), (*body).to_string()))
            .collect();

        Ok(EinmoFile {
            encoding,
            separator,
            metadata,
            sections,
            stamps,
            advisory: advisory.map(str::to_string),
        })
    }
}

/// Render a separator for the header line, escaping the trailing LF.
fn escape_separator(sep: &str) -> String {
    sep.replace('\\', "\\\\").replace('\n', "\\n")
}

/// Inverse of [`escape_separator`].
fn unescape_separator(s: &str) -> String {
    unescape_line(s)
}

/// Parse the `#einmo <version> encoding=<enc> separator=<escaped>` header.
fn parse_header(header: &str) -> Result<(String, String)> {
    let mut parts = header.split_whitespace();
    let magic = parts
        .next()
        .ok_or_else(|| EinmoError::Parse("empty header".into()))?;
    if magic != "#einmo" {
        return Err(EinmoError::Parse(format!("bad header magic {magic:?}")));
    }
    let version = parts
        .next()
        .ok_or_else(|| EinmoError::Parse("header missing version".into()))?;
    if version != FORMAT_VERSION.to_string() {
        // A higher number is not damage: a newer einmo wrote this. Say so,
        // so nobody "repairs" it by regenerating.
        if let Ok(found) = version.parse::<u32>()
            && found > FORMAT_VERSION
        {
            return Err(EinmoError::NewerFormat {
                found,
                supported: FORMAT_VERSION,
            });
        }
        return Err(EinmoError::Parse(format!(
            "unsupported format version {version:?}"
        )));
    }
    let mut encoding = None;
    let mut separator = None;
    for kv in parts {
        if let Some(v) = kv.strip_prefix("encoding=") {
            encoding = Some(v.to_string());
        } else if let Some(v) = kv.strip_prefix("separator=") {
            separator = Some(unescape_separator(v));
        }
    }
    Ok((
        encoding.ok_or_else(|| EinmoError::Parse("header missing encoding=".into()))?,
        separator.ok_or_else(|| EinmoError::Parse("header missing separator=".into()))?,
    ))
}

/// Split the trailing unsigned advisory block off the main (separated)
/// content.
///
/// The advisory, if present, sits after STAMPS and may itself be several
/// concatenated `# flagged: …` lines (re-flagging concatenates rather than
/// replacing, `EIMP-1` §S.3) — so this is not "the last line", it is
/// "everything from the first `# flagged:`-prefixed line onward, within the
/// STAMPS-and-after tail". Searching is deliberately scoped to that tail
/// (everything after the last `separator`) rather than the whole file: a
/// body section's own content could coincidentally contain a line starting
/// with `# flagged:`, and STAMPS itself never does (it is JSON lines), so
/// scanning only the tail — and taking the *first* match within it, not the
/// last — is what makes a multi-block advisory round-trip correctly.
fn split_advisory<'a>(main: &'a str, separator: &str) -> (&'a str, Option<&'a str>) {
    let tail_start = main.rfind(separator).map_or(0, |i| i + separator.len());
    let tail = &main[tail_start..];
    if let Some(idx) = tail.find("\n# flagged:") {
        let (body, adv) = main.split_at(tail_start + idx);
        // adv starts with "\n# flagged:…"; strip the leading LF.
        (body, Some(adv.trim_start_matches('\n')))
    } else if tail.starts_with("# flagged:") {
        // Degenerate: advisory with no preceding STAMPS content.
        (&main[..tail_start], Some(tail))
    } else {
        (main, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signature::derive_keypair;

    fn sample_metadata(sections: Vec<&str>) -> Metadata {
        Metadata {
            test: "arith/simple.foo".into(),
            suite: "zweimomo/suites/foolish".into(),
            producer: "abc1234".into(),
            producer_diff: String::new(),
            generated: "2026-07-11T07:00:00Z".into(),
            status: Status::Normal,
            status_detail: String::new(),
            reference: String::new(),
            sections: sections.into_iter().map(String::from).collect(),
        }
    }

    fn signed_file(separator: &str, bodies: Vec<Section>) -> EinmoFile {
        // Build declared sections = body names + STAMPS.
        let mut section_names: Vec<String> = bodies.iter().map(|s| s.name().to_string()).collect();
        section_names.push("STAMPS".into());
        let mut meta = sample_metadata(vec![]);
        meta.sections = section_names;

        let mut file = EinmoFile::new("utf-8", separator, meta, bodies, Stamps::new());
        // Stamp it so it round-trips through a real chain.
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        let stamps = Stamps::generate(&file.signed_prefix(), &configured, &stage);
        file.set_stamps(stamps);
        file
    }

    // ---- tests added for mutants that survived (2026-12-28) ----

    /// `content_matches` compares section names, section bodies, and who
    /// signed — and nothing else.
    #[test]
    fn content_matches_compares_sections_and_signing_keys_only() {
        let bodies = |output: &str| {
            vec![
                Section::new("INPUT", "{5;}"),
                Section::new("OUTPUT", output),
            ]
        };
        let base = signed_file(DEFAULT_SEPARATOR, bodies("5"));
        assert!(base.content_matches(&signed_file(DEFAULT_SEPARATOR, bodies("5"))));
        // A different body.
        assert!(!base.content_matches(&signed_file(DEFAULT_SEPARATOR, bodies("6"))));
        // A different section name, same body.
        let renamed = signed_file(
            DEFAULT_SEPARATOR,
            vec![Section::new("INPUT", "{5;}"), Section::new("RESULT", "5")],
        );
        assert!(!base.content_matches(&renamed));
        // One section fewer.
        let shorter = signed_file(DEFAULT_SEPARATOR, vec![Section::new("INPUT", "{5;}")]);
        assert!(!base.content_matches(&shorter));
        assert!(!shorter.content_matches(&base));
        // Same sections, one more signer.
        let mut cosigned = signed_file(DEFAULT_SEPARATOR, bodies("5"));
        cosigned.append_stage_stamp_with("stage:checked", &StageKeypair::derive("x"));
        assert!(!base.content_matches(&cosigned));
        // Metadata is ignored.
        let mut later = signed_file(DEFAULT_SEPARATOR, bodies("5"));
        later.metadata.generated = "2030-01-01T00:00:00Z".into();
        assert!(base.content_matches(&later));
    }

    /// `chain_valid` is false for a file whose signed bytes were changed.
    /// "Every stamp verifies" is true of a file with no stamps. Nothing
    /// vouches for such a file, so its chain is not valid.
    #[test]
    fn chain_valid_is_false_for_a_file_nothing_has_signed() {
        let mut file = signed_file("X", vec![Section::new("INPUT", "in")]);
        assert!(file.chain_valid());
        file.set_stamps(Stamps::new());
        assert!(file.verify_all().is_empty());
        assert!(!file.chain_valid(), "no stage stamp, nothing vouched for");
    }

    #[test]
    fn chain_valid_is_false_once_a_signed_section_is_changed() {
        let mut file = signed_file(DEFAULT_SEPARATOR, vec![Section::new("OUTPUT", "5")]);
        assert!(file.chain_valid());
        file.sections[0] = Section::new("OUTPUT", "6");
        assert!(!file.chain_valid());
    }

    /// Clearing the advisory removes it from the serialized file and
    /// changes nothing signed.
    #[test]
    fn clear_advisory_removes_the_block_and_keeps_the_chain() {
        let mut file = signed_file(DEFAULT_SEPARATOR, vec![Section::new("OUTPUT", "5")]);
        let plain = file.serialize().unwrap();
        file.set_advisory("# flagged: why 2026-07-11T07:00:00Z");
        assert_ne!(file.serialize().unwrap(), plain);
        file.clear_advisory();
        assert_eq!(file.advisory(), None);
        assert_eq!(file.serialize().unwrap(), plain);
    }

    /// A separator the header line cannot carry is refused when writing,
    /// instead of producing a signed file that cannot be read back.
    #[test]
    fn a_separator_the_header_cannot_carry_is_refused_on_write() {
        for bad in ["== section ==\n", "", "a\tb", "x\r\n", "\u{a0}"] {
            let file = signed_file(bad, vec![Section::new("OUTPUT", "5")]);
            let error = file.serialize().unwrap_err().to_string();
            assert!(error.contains("cannot be written"), "{bad:?}: {error}");
        }
        for good in [DEFAULT_SEPARATOR, "@", "==section==\n", "a\\b\n"] {
            let file = signed_file(good, vec![Section::new("OUTPUT", "5")]);
            let parsed = EinmoFile::parse(&file.serialize().unwrap()).unwrap();
            assert_eq!(parsed.separator(), good);
            assert!(parsed.chain_valid());
        }
    }

    /// Only text after the STAMPS section is an advisory. A body section
    /// that happens to end with a `# flagged:` line is content — with any
    /// separator, however long.
    #[test]
    fn a_flagged_line_inside_a_body_section_is_content_not_advisory() {
        let separator = "<<<<<<<<<<<<-SECTION->>>>>>>>>>>>\n";
        let file = signed_file(
            separator,
            vec![
                Section::new("OUTPUT", "5"),
                Section::new("COMMENTS", "see below\n# flagged: not an advisory"),
            ],
        );
        let parsed = EinmoFile::parse(&file.serialize().unwrap()).unwrap();
        assert_eq!(parsed.advisory(), None);
        assert_eq!(
            parsed.section("COMMENTS").unwrap().body(),
            "see below\n# flagged: not an advisory"
        );
        assert!(parsed.chain_valid());
    }

    #[test]
    fn roundtrip_byte_exact_default_separator() {
        let file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "{2 + 3;}"),
                Section::new("OUTPUT", "5"),
                Section::new("COMMENTS", ""),
            ],
        );
        let bytes = file.serialize().expect("serialize");
        let parsed = EinmoFile::parse(&bytes).expect("parse");
        assert_eq!(file, parsed);
        assert_eq!(bytes, parsed.serialize().unwrap(), "byte-exact roundtrip");
    }

    #[test]
    fn roundtrip_foolish_separator() {
        let file = signed_file(
            FOOLISH_SEPARATOR,
            vec![
                Section::new("INPUT", "{x = 42; y = x + 8; y;}"),
                Section::new("OUTPUT", "y = Int(50)"),
                Section::new("COMMENTS", "reviewed"),
            ],
        );
        let bytes = file.serialize().expect("serialize");
        let parsed = EinmoFile::parse(&bytes).expect("parse");
        assert_eq!(file, parsed);
    }

    #[test]
    fn generated_chain_verifies_after_roundtrip() {
        let file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "{5;}"),
                Section::new("OUTPUT", "5"),
                Section::new("COMMENTS", ""),
            ],
        );
        assert!(file.chain_valid());
        let bytes = file.serialize().unwrap();
        let parsed = EinmoFile::parse(&bytes).unwrap();
        assert!(parsed.chain_valid(), "chain must verify after parse");
    }

    #[test]
    fn separator_collision_refused() {
        // Body contains the default separator sequence.
        let file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "contains ①\n a separator"),
                Section::new("OUTPUT", "x"),
                Section::new("COMMENTS", ""),
            ],
        );
        let err = file.serialize().unwrap_err();
        assert!(matches!(err, EinmoError::SeparatorCollision { .. }));
    }

    #[test]
    fn multiple_output_sections() {
        let file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "{1;} {2;}"),
                Section::new("OUTPUT", "1"),
                Section::new("OUTPUT[1]", "2"),
                Section::new("COMMENTS", ""),
            ],
        );
        let bytes = file.serialize().unwrap();
        let parsed = EinmoFile::parse(&bytes).unwrap();
        assert_eq!(parsed.section("OUTPUT[1]").unwrap().body(), "2");
    }

    #[test]
    fn perspective_section_roundtrips() {
        let file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "{a=1,b=2}"),
                Section::new("OUTPUT", "..."),
                Section::new("names-perspective", "{a=???,b=???}"),
                Section::new("COMMENTS", ""),
            ],
        );
        let bytes = file.serialize().unwrap();
        let parsed = EinmoFile::parse(&bytes).unwrap();
        assert_eq!(
            parsed.section("names-perspective").unwrap().body(),
            "{a=???,b=???}"
        );
    }

    #[test]
    fn status_and_detail_roundtrip_multiline() {
        let mut file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "bad input"),
                Section::new("OUTPUT", ""),
                Section::new("COMMENTS", ""),
            ],
        );
        // Reassemble with an error status and multi-line detail.
        let mut meta = file.metadata().clone();
        meta.status = Status::InputError;
        meta.status_detail = "line 1 of detail\nline 2 of detail".into();
        let mut rebuilt = EinmoFile::new(
            file.encoding.clone(),
            file.separator.clone(),
            meta,
            file.sections().to_vec(),
            Stamps::new(),
        );
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        rebuilt.set_stamps(Stamps::generate(
            &rebuilt.signed_prefix(),
            &configured,
            &stage,
        ));
        let bytes = rebuilt.serialize().unwrap();
        let parsed = EinmoFile::parse(&bytes).unwrap();
        assert_eq!(parsed.metadata().status, Status::InputError);
        assert_eq!(
            parsed.metadata().status_detail,
            "line 1 of detail\nline 2 of detail"
        );
        assert!(parsed.chain_valid());
        file.set_advisory("unused"); // exercise setter
    }

    #[test]
    fn advisory_line_excluded_from_signed_bytes() {
        let mut file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "{5;}"),
                Section::new("OUTPUT", "5"),
                Section::new("COMMENTS", ""),
            ],
        );
        // Chain valid before flagging.
        assert!(file.chain_valid());
        file.set_advisory("# flagged: regenerate 2026-07-11T07:00:00Z");
        let bytes = file.serialize().unwrap();
        let parsed = EinmoFile::parse(&bytes).unwrap();
        // Advisory parsed off; signed content unchanged so chain still valid.
        assert_eq!(
            parsed.advisory(),
            Some("# flagged: regenerate 2026-07-11T07:00:00Z")
        );
        assert!(
            parsed.chain_valid(),
            "advisory must not be part of signed bytes"
        );
    }

    /// `EIMP-1` §S.3: re-flagging concatenates a new dated block on top of
    /// an existing advisory rather than replacing it — the advisory can
    /// therefore be multiple `# flagged: …` lines, not just one. This pins
    /// `split_advisory`'s round-trip: it must recover the WHOLE
    /// concatenated block, not just its first line.
    #[test]
    fn concatenated_advisory_round_trips_and_keeps_the_chain_valid() {
        let mut file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "{5;}"),
                Section::new("OUTPUT", "5"),
                Section::new("COMMENTS", ""),
            ],
        );
        let concatenated = "# flagged: second 2026-07-30T00:00:00Z\n\
                             # flagged: first 2026-07-11T07:00:00Z";
        file.set_advisory(concatenated);
        let bytes = file.serialize().unwrap();
        let parsed = EinmoFile::parse(&bytes).unwrap();
        assert_eq!(
            parsed.advisory(),
            Some(concatenated),
            "the whole concatenated block must survive round-tripping, not just its first line"
        );
        assert!(
            parsed.chain_valid(),
            "a multi-block advisory must not be mistaken for signed content"
        );
    }

    #[test]
    fn malformed_header_errors() {
        assert!(EinmoFile::parse(b"no newline at all").is_err());
        assert!(EinmoFile::parse(b"#wrong 1 encoding=utf-8 separator=X\nbody").is_err());
        assert!(EinmoFile::parse(b"#einmo 9 encoding=utf-8 separator=X\nbody").is_err());
    }

    /// Two sections of one name: lookups find the first, so the second
    /// would ride along signed but never compared.
    #[test]
    fn a_section_declared_twice_is_refused() {
        let file = "#einmo 1 encoding=utf-8 separator=X\ntest: t\nsuite: s\nproducer: p\n\
                    generated: g\nstatus: normal\n\
                    sections: INPUT, OUTPUT, OUTPUT, STAMPSXinXshownXhiddenX";
        let error = EinmoFile::parse(file.as_bytes()).unwrap_err().to_string();
        assert!(
            error.contains("`OUTPUT` is declared more than once"),
            "{error}"
        );
    }

    /// A section's name is shown to a reviewer and is how the section is
    /// found. One that would drive a terminal, or that reads as the stamp
    /// block without being it, is refused.
    #[test]
    fn a_section_name_that_misleads_is_refused() {
        let with = |names: &str| {
            let file = format!(
                "#einmo 1 encoding=utf-8 separator=X\ntest: t\nsuite: s\nproducer: p\n\
                 generated: g\nstatus: normal\nsections: {names}XinXhiddenX"
            );
            EinmoFile::parse(file.as_bytes()).unwrap_err().to_string()
        };
        for name in ["stamps", "Stamps"] {
            let error = with(&format!("INPUT, {name}, STAMPS"));
            assert!(error.contains("only in case"), "{name}: {error}");
        }
        for name in [
            "OUT\u{1b}[2KPUT",
            "OUT PUT",
            "OUT\u{202e}PUT",
            "SORTIE\u{301}",
        ] {
            let error = with(&format!("INPUT, {name}, STAMPS"));
            assert!(error.contains("not printable ASCII"), "{name:?}: {error}");
        }
        // The names einmo and its users write are accepted this far.
        let error = with("INPUT, OUTPUT[12], names-perspective, STAMPS");
        assert!(error.contains("declared 3 body sections"), "{error}");
    }

    /// A repeated metadata key reads as its last value; a person sees the
    /// first.
    #[test]
    fn a_metadata_key_given_twice_is_refused() {
        let file = "#einmo 1 encoding=utf-8 separator=X\ntest: shown\ntest: used\nsuite: s\n\
                    producer: p\ngenerated: g\nstatus: normal\nsections: INPUT, STAMPSXinX";
        let error = EinmoFile::parse(file.as_bytes()).unwrap_err().to_string();
        assert!(error.contains("`test` appears more than once"), "{error}");
    }

    /// An artifact from a newer einmo is refused, but as *newer* — never in
    /// words that would also describe damage.
    #[test]
    fn a_newer_format_version_is_named_as_newer() {
        let error = EinmoFile::parse(b"#einmo 2 encoding=utf-8 separator=X\nbody")
            .unwrap_err()
            .to_string();
        assert!(error.contains("newer than this einmo reads"), "{error}");
        assert!(error.contains("upgrade einmo"), "{error}");
        assert!(!error.contains("malformed"), "newer is not damage: {error}");
        // An older or nonsensical version is not "newer".
        for header in [
            "#einmo 0 encoding=utf-8 separator=X\nb",
            "#einmo x encoding=utf-8 separator=X\nb",
        ] {
            let error = EinmoFile::parse(header.as_bytes()).unwrap_err().to_string();
            assert!(!error.contains("newer"), "{error}");
        }
    }

    #[test]
    fn declared_format_version_reads_only_the_header() {
        assert_eq!(
            declared_format_version(b"#einmo 1 encoding=utf-8\nrest"),
            Some(1)
        );
        assert_eq!(
            declared_format_version(b"#einmo 37 anything at all"),
            Some(37)
        );
        assert_eq!(declared_format_version(b"#einmo two\n"), None);
        assert_eq!(declared_format_version(b"#other 2\n"), None);
        assert_eq!(declared_format_version(b""), None);
        assert_eq!(declared_format_version(&[0xff, 0xfe, b'\n']), None);
    }

    #[test]
    fn missing_sections_errors() {
        // Header + only one part after → too few sections.
        let bad = b"#einmo 1 encoding=utf-8 separator=X\njust-metadata";
        assert!(EinmoFile::parse(bad).is_err());
    }

    #[test]
    fn cr_in_status_detail_roundtrips() {
        let file = signed_file(
            DEFAULT_SEPARATOR,
            vec![
                Section::new("INPUT", "bad input"),
                Section::new("OUTPUT", ""),
                Section::new("COMMENTS", ""),
            ],
        );
        let mut meta = file.metadata().clone();
        meta.status = Status::OutputError;
        meta.status_detail = "line 1\r\nline 2".into();
        let mut rebuilt = EinmoFile::new(
            file.encoding.clone(),
            file.separator.clone(),
            meta,
            file.sections().to_vec(),
            Stamps::new(),
        );
        let (configured, _) = derive_keypair("cfg");
        let (stage, _) = derive_keypair("");
        rebuilt.set_stamps(Stamps::generate(
            &rebuilt.signed_prefix(),
            &configured,
            &stage,
        ));
        let bytes = rebuilt.serialize().unwrap();
        let parsed = EinmoFile::parse(&bytes).unwrap();
        assert_eq!(parsed.metadata().status_detail, "line 1\r\nline 2");
        assert!(parsed.chain_valid());
    }
}
