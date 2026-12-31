//! Test-suite configuration, stage-directory layout, perspectives, and the
//! stage-key resolution cascade (FOOP-92 §4.5, §B.5, §8).

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::collation::Collation;
use crate::error::{EinmoError, Result};
use crate::format::{DEFAULT_SEPARATOR, FOOLISH_SEPARATOR};
use crate::stage::{DEFAULT_FLAGGED_DIR_NAME, Stage, validate_stage_name};

/// The names of the four stage directories under a work directory, plus
/// the name each stage's nested flagged sink uses (`<stage>/flagged/`,
/// `EIMP-7` §S.2a — flagged content is no longer a stage of its own; its
/// directory NAME is still configurable, but its PARENT is now always
/// whichever stage it was flagged from).
///
/// Defaults mirror the [`Stage`] variants
/// (`generated`/`output`/`checked`/`verified`) plus `flagged`; a suite may override them (validated `[A-Za-z0-9_-]+`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageDirs {
    generated: String,
    output: String,
    checked: String,
    verified: String,
    flagged: String,
}

impl Default for StageDirs {
    fn default() -> Self {
        StageDirs {
            generated: "generated".into(),
            output: "output".into(),
            checked: "checked".into(),
            verified: "verified".into(),
            flagged: DEFAULT_FLAGGED_DIR_NAME.into(),
        }
    }
}

impl StageDirs {
    /// The directory name configured for `stage`.
    #[must_use]
    pub fn name(&self, stage: Stage) -> &str {
        match stage {
            Stage::Generated => &self.generated,
            Stage::Output => &self.output,
            Stage::Checked => &self.checked,
            Stage::Verified => &self.verified,
        }
    }

    /// The directory name configured for each stage's nested flagged sink
    /// (`<stage>/<flagged_name>/`). Not keyed by [`Stage`] — it is the
    /// same name under every stage, since it names the SINK, not a stage
    /// itself.
    #[must_use]
    pub fn flagged_name(&self) -> &str {
        &self.flagged
    }

    /// Validate every directory name — the three stages, plus the
    /// flagged-sink name.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::InvalidStageName`] for any name failing the
    /// `[A-Za-z0-9_-]+` rule.
    pub fn validate(&self) -> Result<()> {
        for stage in Stage::ALL {
            validate_stage_name(self.name(stage))?;
        }
        validate_stage_name(&self.flagged)?;
        Ok(())
    }
}

/// Which sections must be byte-identical for two `.einmo` files to match (§5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchSections {
    /// INPUT + every `OUTPUT[i]` (and DIFF on dependents). COMMENTS excluded.
    InputOutput,
    /// Also require COMMENTS to match.
    InputOutputComments,
}

/// Whether a perspective is derived from the INPUT or from an OUTPUT chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerspectiveOf {
    /// Derived from the INPUT body.
    Input,
    /// Derived from the `i`-th OUTPUT body.
    Output(usize),
}

/// A statically configured text→text view of the input or output (§4.5).
///
/// The transform is a pure `fn` supplied by the test crate; einmo stays
/// language-agnostic (it never parses body content).
#[derive(Clone)]
pub struct Perspective {
    /// The section name this perspective emits.
    pub name: &'static str,
    /// What the perspective is derived from.
    pub of: PerspectiveOf,
    /// The pure text→text transform.
    pub extract: fn(&str) -> String,
}

impl std::fmt::Debug for Perspective {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Perspective")
            .field("name", &self.name)
            .field("of", &self.of)
            .finish_non_exhaustive()
    }
}

/// The fewest hex characters of a public key that a configured key prefix
/// (`reviewer_key_prefix`, `section_signer_prefix`, `checker_key_prefixes`)
/// may give: 32, which is 128 bits.
///
/// A prefix is matched with `starts_with`, so anyone who can generate keys
/// until one happens to begin with the prefix has a key the gate accepts as
/// the named one. Each hex character multiplies that work by 16. Six
/// characters took seven seconds on one machine; 32 puts it out of reach.
/// The full 64-character key is better still, and costs nothing.
pub const MIN_KEY_PREFIX_HEX: usize = 32;

/// Why `prefix` is too weak to name a key, or `None` if it is acceptable:
/// at least [`MIN_KEY_PREFIX_HEX`] characters, all lowercase hex (the form
/// einmo prints keys in — anything else can never match).
#[must_use]
pub fn key_prefix_weakness(prefix: &str) -> Option<String> {
    if !prefix
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Some("is not lowercase hex, so it can match no key".to_string());
    }
    if prefix.len() < MIN_KEY_PREFIX_HEX {
        return Some(format!(
            "has {} hex character(s); fewer than {MIN_KEY_PREFIX_HEX} lets anyone generate \
             keys until one matches",
            prefix.len()
        ));
    }
    None
}

/// Below this many characters, [`passphrase_guessability`] warns.
pub const SHORT_PASSPHRASE_CHARS: usize = 16;

/// A warning for a passphrase short enough to be found by guessing, or
/// `None`. Advisory: einmo does not refuse a passphrase on this ground.
///
/// Why it matters: a key's public half is written into every artifact it
/// signs, and einmo derives keys with a fixed, published salt. Anyone
/// holding an artifact can therefore test passphrase guesses against that
/// key offline, with no further access — about twenty guesses a second per
/// processor core — and a guessed passphrase signs as its owner. A list of a
/// million common passwords is exhausted in a few core-hours.
///
/// Length is a crude measure. A long but predictable passphrase passes this
/// check and is still guessable; several unrelated words chosen at random
/// are what actually resist it.
#[must_use]
pub fn passphrase_guessability(passphrase: &str) -> Option<String> {
    let chars = passphrase.chars().count();
    (chars > 0 && chars < SHORT_PASSPHRASE_CHARS).then(|| {
        format!(
            "this passphrase has {chars} character(s). The key it derives is published in \
             every artifact it signs, and anyone holding one can test guesses against it \
             offline; a guessed passphrase signs as you. Prefer several unrelated random \
             words ({SHORT_PASSPHRASE_CHARS} characters or more)"
        )
    })
}

/// A test-suite configuration.
///
/// Constructed via [`TestConfig::new`] / [`TestConfig::default_for`] and refined
/// with builder-style methods (`with_separator`, `require_correspondence`, …).
#[derive(Debug, Clone)]
pub struct TestConfig {
    work_dir: PathBuf,
    input_dir: String,
    stages: StageDirs,
    require_correspondence: Vec<(Stage, Stage)>,
    match_sections: MatchSections,
    encoding: String,
    separator: String,
    perspectives: Vec<Perspective>,
    parallel: Option<usize>,
    dependent_separator: String,
    diff_limit: usize,
    suite_name: String,
    required_suite_name: Option<String>,
    stage_passphrases: StagePassphrases,
    configured_passphrase: String,
    /// The manifest collation identifier for section-level attestation
    /// (`EIMP-1` §S.11a), as configured (`[signing] collation` in
    /// `einmo.toml`). `None` resolves to [`Collation::DEFAULT`] at the
    /// [`TestConfig::collation`] accessor, matching every other unset-signing
    /// field's precedence pattern.
    collation: Option<String>,
    /// The one-link validation gate this suite runs (`EIMP-01` §S.4).
    /// Required at construction: the library has no default level.
    validation_level: crate::einmo_suite::ValidationLevel,
    /// Hex prefix of the human reviewer's key, for the Verified level (V6).
    reviewer_key_prefix: Option<String>,
    /// (`EIMP-91` prototype.) Further names of the same reviewer: their key
    /// under another signature suite.
    reviewer_key_also: Vec<String>,
    /// Accept the verified stage's passphrase only from the interactive
    /// prompt (`EIMP-02` §S.3). A guard rail, not evidence of presence.
    verified_interactive_only: bool,
    /// Every stage passphrase stored in any applicable `einmo.toml`. See
    /// [`TestConfig::stored_passphrases`].
    file_passphrases: Vec<String>,
    /// An `einmo.toml` that exists but could not be read or parsed, as
    /// `"<path>: <why>"`. See [`TestConfig::ensure_readable`].
    unreadable_config: Option<String>,
    /// Hex prefix of the SLH-DSA key that must have sealed `verified/`. See
    /// [`TestConfig::with_required_section_signer`].
    section_signer_prefix: Option<String>,
    /// The evidence of presence every verified artifact must carry. See
    /// [`TestConfig::with_required_presence`].
    require_presence: crate::presence::PresenceLevel,
    /// The oldest suite a stage's attestation may be under. See
    /// [`TestConfig::with_minimum_suite`].
    minimum_suite: Option<crate::SignatureSuite>,
    /// A second suite every promotion also stamps under. See
    /// [`TestConfig::with_also_stamp_suite`].
    also_stamp_suite: Option<crate::SignatureSuite>,
    /// Hex prefixes of the keys allowed to vouch at the checked stage. See
    /// [`TestConfig::with_required_checker_keys`].
    checker_key_prefixes: Vec<String>,
    /// Configurable recursion depth limit for the directory walk (Feature A).
    walk_depth_limit: usize,
    /// Per-test duration limit (`EINMO_DURATION_LIMIT`, Feature B).
    duration_limit: Option<Duration>,
    /// Per-suite duration limit (`EINMO_SUITE_DURATION_LIMIT`, Feature B).
    suite_duration_limit: Option<Duration>,
    /// Whether to overwrite and re-run tests that have a stale catastrophe
    /// crumb on disk (Feature G).
    rerun_catastrophes: bool,
    /// Mirror-relative (or input-relative) paths whose catastrophe crumbs are
    /// acknowledged as expected and skipped rather than failing the suite
    /// (Feature G).
    ignore_catastrophe_crumbs: Vec<PathBuf>,
}

/// Per-stage passphrase overrides from `einmo.toml` `[signing.<stage>]`.
///
/// `None` means the stage's passphrase is deliberately unset (→ prompt);
/// `Some("")` means the well-known empty-passphrase key.
#[derive(Debug, Clone, Default)]
struct StagePassphrases {
    generated: Option<String>,
    output: Option<String>,
    checked: Option<String>,
    verified: Option<String>,
}

impl StagePassphrases {
    fn get(&self, stage: Stage) -> Option<&str> {
        match stage {
            Stage::Generated => self.generated.as_deref(),
            Stage::Output => self.output.as_deref(),
            Stage::Checked => self.checked.as_deref(),
            Stage::Verified => self.verified.as_deref(),
        }
    }
}

impl TestConfig {
    /// A configuration for `work_dir`, validating at `level`.
    ///
    /// **`level` is required — the library has no default**
    /// ([`crate::einmo_suite::ValidationLevel`]). Only the suite's author knows whether an
    /// unpopulated `verified/` means "not signed yet" (fine at the `Checked`
    /// level) or "the merge gate is incomplete" (fatal at `Verified`). The CLI,
    /// built on this API, may default; the library may not.
    ///
    /// Other defaults: `input/` input dir, standard stage dirs, `①`+LF
    /// separator, `InputOutput` matching, `output/checked` deployment
    /// passphrases empty, `verified` unset (→ prompt), `++` dependent
    /// separator, 2000-char diff limit.
    #[must_use]
    pub fn new(work_dir: impl Into<PathBuf>, level: crate::einmo_suite::ValidationLevel) -> Self {
        let work_dir = work_dir.into();
        let (toml, unreadable_config) = load_einmo_toml(&work_dir);
        // Without `[suite] name`, the signed suite name is however the
        // directory was spelled on this run — nothing a gate can hold to.
        let suite_name = toml
            .suite
            .name
            .clone()
            .unwrap_or_else(|| work_dir.to_string_lossy().into_owned());
        TestConfig {
            required_suite_name: toml.suite.name.clone(),
            unreadable_config,
            file_passphrases: toml.signing.stored_passphrases.clone(),
            section_signer_prefix: toml.signing.section_signer_prefix.clone(),
            require_presence: toml
                .require_presence
                .unwrap_or(crate::presence::PresenceLevel::None),
            // Validated when the file was read; an unknown name never
            // reaches here.
            minimum_suite: toml
                .minimum_suite
                .as_deref()
                .and_then(|name| crate::SignatureSuite::from_identifier(name).ok()),
            also_stamp_suite: toml
                .signing
                .also_stamp_suite
                .as_deref()
                .and_then(|name| crate::SignatureSuite::from_identifier(name).ok()),
            checker_key_prefixes: toml
                .signing
                .checker_key_prefixes
                .clone()
                .unwrap_or_default(),
            work_dir,
            input_dir: "input".into(),
            stages: StageDirs::default(),
            require_correspondence: Vec::new(),
            match_sections: MatchSections::InputOutput,
            encoding: "utf-8".into(),
            separator: DEFAULT_SEPARATOR.into(),
            perspectives: Vec::new(),
            dependent_separator: "++".into(),
            diff_limit: 2000,
            suite_name,
            // Deployment convention: generated/output/checked empty, verified
            // unset. `[signing]` in einmo.toml overrides per stage.
            stage_passphrases: StagePassphrases {
                generated: Some(toml.signing.generated.clone().unwrap_or_default()),
                output: Some(toml.signing.output.clone().unwrap_or_default()),
                checked: Some(toml.signing.checked.clone().unwrap_or_default()),
                verified: toml.signing.verified.clone(),
            },
            configured_passphrase: String::new(),
            collation: toml.signing.collation.clone(),
            validation_level: level,
            reviewer_key_prefix: toml.signing.reviewer_key_prefix.clone(),
            reviewer_key_also: toml.signing.reviewer_key_also.clone(),
            verified_interactive_only: toml.signing.verified_interactive_only.unwrap_or(false),
            walk_depth_limit: toml
                .suite
                .walk_depth_limit
                .unwrap_or(crate::stage::MAX_WALK_DEPTH),
            duration_limit: toml.suite.duration_limit.map(Duration::from_secs),
            suite_duration_limit: toml.suite.suite_duration_limit.map(Duration::from_secs),
            rerun_catastrophes: toml.suite.rerun_catastrophes.unwrap_or(false),
            parallel: toml.suite.parallel,
            ignore_catastrophe_crumbs: toml
                .suite
                .ignore_catastrophe_crumbs
                .unwrap_or_default()
                .into_iter()
                .map(PathBuf::from)
                .collect(),
        }
    }

    /// Alias kept close to the spec's `TestConfig::default("…")` examples.
    #[must_use]
    pub fn default_for(
        work_dir: impl Into<PathBuf>,
        level: crate::einmo_suite::ValidationLevel,
    ) -> Self {
        Self::new(work_dir, level)
    }

    /// Use the Foolish-suite separator (`"!!"`+LF, a Foolish line comment).
    #[must_use]
    pub fn foolish_separator(mut self) -> Self {
        self.separator = FOOLISH_SEPARATOR.into();
        self
    }

    /// Set a custom section separator.
    #[must_use]
    pub fn with_separator(mut self, separator: impl Into<String>) -> Self {
        self.separator = separator.into();
        self
    }

    /// Add a required stage correspondence (e.g. `(Output, Checked)` for the
    /// commit gate).
    #[must_use]
    pub fn require_correspondence(mut self, a: Stage, b: Stage) -> Self {
        self.require_correspondence.push((a, b));
        self
    }

    /// Set which sections must match in [`crate::compare`].
    #[must_use]
    pub fn with_match_sections(mut self, m: MatchSections) -> Self {
        self.match_sections = m;
        self
    }

    /// Register the statically configured perspectives (§4.5).
    #[must_use]
    pub fn with_perspectives(mut self, perspectives: Vec<Perspective>) -> Self {
        self.perspectives = perspectives;
        self
    }

    /// Run with `n` threads (serial when `None`).
    #[must_use]
    pub fn with_parallel(mut self, threads: Option<usize>) -> Self {
        self.parallel = threads;
        self
    }

    /// Set the human-readable suite name (metadata `suite:`).
    #[must_use]
    pub fn with_suite_name(mut self, name: impl Into<String>) -> Self {
        self.suite_name = name.into();
        self
    }

    /// Name the suite, write that name into every artifact generated, and
    /// have every gate require it: an artifact signed for a suite of
    /// another name fails. The `einmo.toml` form is `[suite] name = "…"`.
    ///
    /// An artifact's signatures are genuine wherever the file is put. This
    /// is what stops a case reviewed in one suite from standing in for a
    /// same-named case in another.
    #[must_use]
    pub fn with_required_suite_name(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.suite_name.clone_from(&name);
        self.required_suite_name = Some(name);
        self
    }

    /// The suite name every artifact must be signed for, if one is set
    /// ([`Self::with_required_suite_name`]).
    #[must_use]
    pub fn required_suite_name(&self) -> Option<&str> {
        self.required_suite_name.as_deref()
    }

    /// Set the recursion depth limit for the input-tree walk (Feature A).
    #[must_use]
    pub fn with_walk_depth_limit(mut self, limit: usize) -> Self {
        self.walk_depth_limit = limit;
        self
    }

    /// Set the per-test duration limit (Feature B).
    #[must_use]
    pub fn with_duration_limit(mut self, limit: Duration) -> Self {
        self.duration_limit = Some(limit);
        self
    }

    /// Set the per-suite duration limit (Feature B).
    #[must_use]
    pub fn with_suite_duration_limit(mut self, limit: Duration) -> Self {
        self.suite_duration_limit = Some(limit);
        self
    }

    /// Set whether stale catastrophe crumbs are overwritten and re-run
    /// (Feature G).
    #[must_use]
    pub fn with_rerun_catastrophes(mut self, v: bool) -> Self {
        self.rerun_catastrophes = v;
        self
    }

    /// Set the list of paths whose catastrophe crumbs are acknowledged as
    /// expected (Feature G).
    #[must_use]
    pub fn with_ignore_catastrophe_crumbs(mut self, paths: Vec<PathBuf>) -> Self {
        self.ignore_catastrophe_crumbs = paths;
        self
    }

    // ---- accessors ----

    /// The work directory.
    #[must_use]
    pub fn work_dir(&self) -> &Path {
        &self.work_dir
    }

    /// The absolute path to the `input/` directory.
    #[must_use]
    pub fn input_path(&self) -> PathBuf {
        self.work_dir.join(&self.input_dir)
    }

    /// The input directory's name (relative to the work dir; default `input`).
    #[must_use]
    pub fn input_dir(&self) -> &str {
        &self.input_dir
    }

    /// The one-link validation gate this suite runs.
    #[must_use]
    pub fn validation_level(&self) -> crate::einmo_suite::ValidationLevel {
        self.validation_level
    }

    /// The reviewer's key prefix for the Verified level (V6), if configured.
    ///
    /// Unset ⇒ V6 cannot be judged; V7 (no computer-key attestation) still is.
    #[must_use]
    pub fn reviewer_key_prefix(&self) -> Option<&str> {
        self.reviewer_key_prefix.as_deref()
    }

    /// (`EIMP-91` prototype.) Every name the reviewer is configured under:
    /// `reviewer_key_prefix` may be a list, so that one `einmo.toml` names
    /// the reviewer's key under the version-1 suite and under a
    /// post-quantum suite, before, during and after migration. Which
    /// stamps count is `[crypto] minimum_suite`'s to say. Empty names are
    /// left out: an empty prefix names nobody.
    #[must_use]
    pub fn reviewer_key_names(&self) -> Vec<&str> {
        self.reviewer_key_prefix
            .iter()
            .chain(&self.reviewer_key_also)
            .map(String::as_str)
            .filter(|name| !name.is_empty())
            .collect()
    }

    /// Set every name of the reviewer ([`Self::reviewer_key_names`]).
    #[must_use]
    pub fn with_reviewer_key_names<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut names = names.into_iter().map(Into::into);
        self.reviewer_key_prefix = names.next();
        self.reviewer_key_also = names.collect();
        self
    }

    /// Select which link this suite validates.
    ///
    /// The *initial* level is required at construction — this only changes an
    /// already-stated choice, e.g. to run each of the three gates in turn over
    /// one suite config.
    #[must_use]
    pub fn with_validation_level(mut self, level: crate::einmo_suite::ValidationLevel) -> Self {
        self.validation_level = level;
        self
    }

    /// Set the reviewer's public-key hex prefix (V6).
    #[must_use]
    pub fn with_reviewer_key_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.reviewer_key_prefix = Some(prefix.into());
        self.reviewer_key_also.clear();
        self
    }

    /// Name the keys allowed to vouch at the **checked** stage
    /// (`[signing] checker_key_prefixes = ["…", "…"]` in `einmo.toml`). Empty
    /// by default, and then the checked gate does not judge who signed, as
    /// it never has.
    ///
    /// When non-empty, `--level checked` additionally fails for any artifact
    /// in `checked/` that has no `stage:checked` stamp from a listed key. A
    /// listed key that anyone can derive — the empty passphrase, or a
    /// passphrase stored in `einmo.toml` — does not count: the point is that
    /// the stamp names someone.
    ///
    /// # What this gives, and does not
    ///
    /// The `output to checked` promotion is normally an agent's, made with
    /// the well-known computer key, so a checked stamp identifies no one and
    /// anyone could have made it. With this set, each agent (or person) who
    /// checks holds their own key, and a checked artifact shows *which* of
    /// the listed keys vouched for it.
    ///
    /// It identifies a **key**. Which agent or model holds that key, and who
    /// answers for it, is whatever the people maintaining this list say it
    /// is — the list is configuration, not a signed delegation
    /// (`docs/eimp/EIMP-12.md` proposes that).
    #[must_use]
    pub fn with_required_checker_keys<I, S>(mut self, prefixes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.checker_key_prefixes = prefixes.into_iter().map(Into::into).collect();
        self
    }

    /// The key prefixes allowed to vouch at the checked stage; empty when the
    /// gate does not judge who checked. See
    /// [`with_required_checker_keys`](Self::with_required_checker_keys).
    #[must_use]
    pub fn required_checker_keys(&self) -> &[String] {
        &self.checker_key_prefixes
    }

    /// Require the `verified` stage to be **sealed**: covered, exactly as it
    /// stands, by a valid SLH-DSA (FIPS 205) section signature whose public
    /// key starts with `prefix` (`[signing] section_signer_prefix` in
    /// `einmo.toml`). Unset by default, and then the gate ignores section
    /// signatures entirely, as it always has.
    ///
    /// When set, `--level verified` additionally fails if `verified/` has no
    /// `.section.sig`, if that signature does not verify against the stage's
    /// current ordered contents, if its key does not match `prefix`, or if
    /// its key is one anyone can derive.
    ///
    /// # What this adds
    ///
    /// The per-artifact stamps are Ed25519, which a quantum adversary can
    /// forge. The seal is a hash-based post-quantum signature over every
    /// byte of every verified artifact — stamps included — and over which
    /// artifacts are present. With it required, forging or altering a
    /// verified artifact means forging SLH-DSA, not Ed25519.
    ///
    /// # What it does not
    ///
    /// It identifies a key, not a person. It attests the stage as a whole,
    /// by whoever sealed it — not each reviewer's individual judgement. And
    /// it covers `verified/` only: it says nothing about `checked/` or
    /// `output/`, or about any gate's outcome.
    #[must_use]
    pub fn with_required_section_signer(mut self, prefix: impl Into<String>) -> Self {
        self.section_signer_prefix = Some(prefix.into());
        self
    }

    /// (`EIMP-02` prototype.) Require every verified artifact to carry
    /// evidence of presence of at least `level`, through the reviewer's
    /// attestation (`[presence] require = "hardware"` in `einmo.toml`).
    /// [`PresenceLevel::None`](crate::presence::PresenceLevel::None), the
    /// default, asks for none.
    #[must_use]
    pub fn with_required_presence(mut self, level: crate::presence::PresenceLevel) -> Self {
        self.require_presence = level;
        self
    }

    /// The evidence of presence required. See
    /// [`with_required_presence`](Self::with_required_presence).
    #[must_use]
    pub fn required_presence(&self) -> crate::presence::PresenceLevel {
        self.require_presence
    }

    /// (`EIMP-91` §S.6, prototype.) Require every stage's attestation to
    /// be under `suite` or a newer one (`[crypto] minimum_suite` in
    /// `einmo.toml`). With it set, each gate fails on an artifact whose
    /// only stamps of that stage are under an older suite, and a stamp
    /// under an older suite does not count as the reviewer's or a listed
    /// checker's, whatever key it is from. This is how a repository stops
    /// relying on an algorithm it no longer trusts.
    #[must_use]
    pub fn with_minimum_suite(mut self, suite: crate::SignatureSuite) -> Self {
        self.minimum_suite = Some(suite);
        self
    }

    /// (`EIMP-91` prototype.) Make every promotion in this suite — from
    /// the command line or a review session — also add the signer's stamp
    /// under `suite`, beside the version-1 stamp
    /// (`[signing] also_stamp_suite` in `einmo.toml`).
    #[must_use]
    pub fn with_also_stamp_suite(mut self, suite: crate::SignatureSuite) -> Self {
        self.also_stamp_suite = Some(suite);
        self
    }

    /// The second suite promotions also stamp under, if any: the one
    /// named by [`with_also_stamp_suite`](Self::with_also_stamp_suite), or
    /// else a required minimum
    /// ([`with_minimum_suite`](Self::with_minimum_suite)) newer than the
    /// suite promotions stamp under by themselves — without which every
    /// promotion would be refused by the gate until restamped.
    #[must_use]
    pub fn also_stamp_suite(&self) -> Option<crate::SignatureSuite> {
        self.also_stamp_suite.or(self
            .minimum_suite
            .filter(|minimum| *minimum > crate::SignatureSuite::current()))
    }

    /// The oldest suite a stage's attestation may be under, if one is
    /// required. See [`with_minimum_suite`](Self::with_minimum_suite).
    #[must_use]
    pub fn minimum_suite(&self) -> Option<crate::SignatureSuite> {
        self.minimum_suite
    }

    /// Whether a stamp under `suite` is acceptable evidence in this suite:
    /// always, unless a minimum is set and `suite` is older than it.
    #[must_use]
    pub fn accepts_suite(&self, suite: crate::SignatureSuite) -> bool {
        self.minimum_suite.is_none_or(|minimum| suite >= minimum)
    }

    /// The required sealer's SLH-DSA key prefix, if one is configured. See
    /// [`with_required_section_signer`](Self::with_required_section_signer).
    #[must_use]
    pub fn required_section_signer(&self) -> Option<&str> {
        self.section_signer_prefix.as_deref()
    }

    /// Refuse to proceed if an `einmo.toml` that applies to this suite exists
    /// but could not be read or parsed.
    ///
    /// Such a file's settings are simply absent from this configuration, and
    /// some of them are restrictions: the reviewer whose key the verified
    /// gate requires, where the verified passphrase may come from. Carrying
    /// on would apply the *unrestricted* defaults in their place — a typing
    /// mistake in a config file would silently remove the reviewer
    /// requirement and the gate would still go green. Every gate and every
    /// signing entry point calls this first.
    ///
    /// # Errors
    ///
    /// [`EinmoError::Config`] naming the file and the reason.
    pub fn ensure_readable(&self) -> Result<()> {
        self.ensure_readable_settings()
    }

    /// Refuse a work directory that is not a suite: one that does not
    /// exist, is a file, or has neither an input directory nor any stage
    /// directory. Over such a path every command would report an empty
    /// success, and a review session would show an empty worklist.
    ///
    /// # Errors
    ///
    /// [`EinmoError::Config`] naming the path, and the enclosing suite when
    /// the path is a directory inside one.
    pub fn ensure_is_suite(&self) -> Result<()> {
        let work_dir = self.work_dir();
        let shown = work_dir.display();
        if !work_dir.exists() {
            return Err(EinmoError::Config(format!(
                "`{shown}` does not exist: give the suite's directory. Nothing was done"
            )));
        }
        if !work_dir.is_dir() {
            return Err(EinmoError::Config(format!(
                "`{shown}` is a file: give the suite's directory first, then any file \
                 names. Nothing was done"
            )));
        }
        let is_suite = |dir: &TestConfig| {
            dir.input_path().is_dir()
                || Stage::ALL
                    .iter()
                    .any(|&stage| dir.stage_dir(stage).is_dir())
        };
        if !is_suite(self) {
            let above = work_dir
                .canonicalize()
                .ok()
                .and_then(|dir| dir.parent().map(Path::to_path_buf))
                .filter(|parent| {
                    is_suite(&TestConfig::new(
                        parent,
                        crate::einmo_suite::ValidationLevel::Output,
                    ))
                })
                .map(|parent| {
                    format!(
                        " It is a directory inside the suite at `{}`: give that one.",
                        parent.display()
                    )
                })
                .unwrap_or_default();
            return Err(EinmoError::Config(format!(
                "`{shown}` is not an einmo suite: it has no `input/` and no stage \
                 directory.{above} Nothing was done"
            )));
        }
        Ok(())
    }

    fn ensure_readable_settings(&self) -> Result<()> {
        // Each stage keeps flagged artifacts in `<stage>/<flagged>/`. A
        // case under `input/<flagged>/` would have its artifacts written to
        // that same place, where they read as flags nobody raised (and a
        // real flag on a same-named top-level case would overwrite them).
        let reserved = self.input_path().join(self.flagged_dir_name());
        if reserved.is_dir() {
            return Err(EinmoError::Config(format!(
                "{} is a directory, but the name `{}` is reserved: every stage keeps its \
                 flagged artifacts in a directory of that name, and this one's cases would \
                 land there. Rename the input directory",
                reserved.display(),
                self.flagged_dir_name()
            )));
        }
        match &self.unreadable_config {
            None => Ok(()),
            Some(detail) => Err(EinmoError::Config(format!(
                "{detail}\neinmo will not proceed with settings it could not read: this \
                 file may hold the reviewer requirement or other restrictions, and \
                 ignoring it would apply unrestricted defaults in their place. Fix or \
                 remove the file"
            ))),
        }
    }

    /// Accept the `verified` stage's passphrase **only from the interactive
    /// prompt** (`[signing] verified_source = "interactive"` in `einmo.toml`).
    /// Off by default.
    ///
    /// When on, [`resolve_stage_key`] refuses a verified-stage passphrase
    /// supplied by `--passphrase`, `--stdin-passphrase`, `EINMO_PASSPHRASE`,
    /// or `einmo.toml`, and the review server refuses one sent in an execute
    /// request. Other stages are unaffected.
    ///
    /// # What this is, and is not
    ///
    /// It is a **guard rail**. It closes the paths by which a verified
    /// attestation gets made without anyone deciding to make it: a passphrase
    /// left in the environment, stored in a config file, or passed along by a
    /// script or an agent finishing a task.
    ///
    /// It is **not evidence that a person was present.** A process with a
    /// terminal can answer a prompt, the resulting stamp is byte-for-byte the
    /// same as any other, and a caller of this library can construct a
    /// [`KeySource`] directly without going through the cascade at all.
    /// Nothing in a signed artifact records that this setting was on.
    #[must_use]
    pub fn with_verified_passphrase_interactive_only(mut self, on: bool) -> Self {
        self.verified_interactive_only = on;
        self
    }

    /// Whether the `verified` stage's passphrase is accepted only from the
    /// interactive prompt. See
    /// [`with_verified_passphrase_interactive_only`](Self::with_verified_passphrase_interactive_only).
    #[must_use]
    pub fn verified_passphrase_interactive_only(&self) -> bool {
        self.verified_interactive_only
    }

    /// The absolute path to a stage's own directory.
    #[must_use]
    pub fn stage_dir(&self, stage: Stage) -> PathBuf {
        self.work_dir.join(self.stages.name(stage))
    }

    /// The absolute path to `stage`'s nested flagged sink
    /// (`<stage>/flagged/`, `EIMP-7` §S.2a) — where an artifact lands when
    /// flagged FROM `stage`. Not a [`Stage`] itself; the sink's directory
    /// name is still configurable ([`StageDirs::flagged_name`]), only its
    /// parent changed.
    #[must_use]
    pub fn flagged_dir(&self, stage: Stage) -> PathBuf {
        self.stage_dir(stage).join(self.stages.flagged_name())
    }

    /// The configured name of a stage's nested flagged sink (default
    /// `"flagged"`) — the same name under every stage.
    #[must_use]
    pub fn flagged_dir_name(&self) -> &str {
        self.stages.flagged_name()
    }

    /// The `notes/` directory (`EIMP-1` §S.3). Not a [`Stage`]: `notes/` is
    /// a single top-level directory, not a peer of `output`/`checked`/
    /// `verified` in the promote/retract/compare machinery and not nested
    /// per-stage the way flagged sinks are (`EIMP-7` §S.2a) — a note is
    /// promoted from whichever stage's flagged advisory prompted it, but
    /// lives in one shared place. No `StageDirs` entry, no configurable
    /// name.
    #[must_use]
    pub fn stage_dir_for_notes(&self) -> PathBuf {
        self.work_dir.join("notes")
    }

    /// The configured section separator.
    #[must_use]
    pub fn separator(&self) -> &str {
        &self.separator
    }

    /// The configured encoding.
    #[must_use]
    pub fn encoding(&self) -> &str {
        &self.encoding
    }

    /// The suite name for envelope metadata.
    #[must_use]
    pub fn suite_name(&self) -> &str {
        &self.suite_name
    }

    /// The configured match-sections policy.
    #[must_use]
    pub fn match_sections(&self) -> MatchSections {
        self.match_sections
    }

    /// The required stage correspondences.
    #[must_use]
    pub fn required_correspondences(&self) -> &[(Stage, Stage)] {
        &self.require_correspondence
    }

    /// The configured perspectives.
    #[must_use]
    pub fn perspectives(&self) -> &[Perspective] {
        &self.perspectives
    }

    /// The thread count for `evaluate_all`; `None` means run serially.
    ///
    /// Precedence: `EINMO_PARALLEL` env > builder (`with_parallel`) > `einmo.toml`
    /// `[suite] parallel` > **default: the machine's available parallelism**.
    ///
    /// Evaluation is embarrassingly parallel (one independent test per input),
    /// so using every core is the sane default — a suite of 161 inputs should
    /// not idle 15 of 16 cores. Set `EINMO_PARALLEL=0` (or `1`) to force serial;
    /// CI can pin a lower cap that test code cannot override, matching how
    /// every other einmo limit resolves.
    ///
    /// `available_parallelism` respects cgroup/affinity limits, so a container
    /// gets its quota rather than the host's core count. If it cannot be
    /// determined, fall back to serial rather than guessing.
    #[must_use]
    pub fn parallel(&self) -> Option<usize> {
        let threads = std::env::var("EINMO_PARALLEL")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .or(self.parallel)
            .unwrap_or_else(|| {
                std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
            });
        // 0 and 1 both mean "no worker threads": run in the calling thread.
        (threads > 1).then_some(threads)
    }

    /// The dependent-name separator (default `++`).
    #[must_use]
    pub fn dependent_separator(&self) -> &str {
        &self.dependent_separator
    }

    /// The DIFF size limit for dependents (default 2000 = 25×80).
    #[must_use]
    pub fn diff_limit(&self) -> usize {
        self.diff_limit
    }

    /// The Configured Key's passphrase (default empty).
    #[must_use]
    pub(crate) fn configured_passphrase(&self) -> &str {
        &self.configured_passphrase
    }

    /// Refuse to sign below the verified stage with the reviewer's key.
    ///
    /// A stage stamp's signature covers the bytes before it — not its own
    /// stage label. So a signature the reviewer makes at `checked` can be
    /// re-labelled `stage:verified` and, when it is the last stamp, the
    /// result is byte-for-byte what a real verified attestation over the
    /// same content would be: no gate can tell them apart. The only defence
    /// in this format is never to make that signature. (A format in which
    /// the label is signed is proposed in `docs/eimp/EIMP-91.md`.)
    ///
    /// No-op when `stage` is `Verified`, or no reviewer key is configured.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Config`] if `passphrase` derives a key matching
    /// the configured `reviewer_key_prefix`.
    pub fn refuse_reviewer_key_below_verified(&self, stage: Stage, passphrase: &str) -> Result<()> {
        if stage == Stage::Verified {
            return Ok(());
        }
        if self.is_a_named_reviewer(passphrase) == Some(true) {
            return Err(EinmoError::Config(format!(
                "this is the reviewer's key, and it may only sign at the verified stage. A \
                 signature it makes at {stage} does not cover the stage name, so it could be \
                 re-labelled as a verified attestation. Use a different passphrase for {stage}"
            )));
        }
        Ok(())
    }

    /// Whether `passphrase` derives one of the keys the suite names as a
    /// reviewer's; `None` when it names none.
    fn is_a_named_reviewer(&self, passphrase: &str) -> Option<bool> {
        let names = self.reviewer_key_names();
        if names.is_empty() {
            return None;
        }
        let pubkey = crate::signature::StageKeypair::derive(passphrase).pubkey_hex();
        // (`EIMP-91` prototype.) A reviewer may be named by a composite key
        // as well, and a prefix does not say which kind it is of.
        let composite =
            crate::signature::signer_identity(&crate::signature::composite_pubkey_hex(passphrase))
                .into_owned();
        Some(
            names
                .iter()
                .any(|name| pubkey.starts_with(name) || composite.starts_with(name)),
        )
    }

    /// What to tell someone who signs at verified with a key the suite does
    /// not name as a reviewer's — a mistyped passphrase is such a key, and
    /// signs without complaint. `None` when `stage` is not verified, the
    /// suite names no reviewer, or the key is a named one.
    ///
    /// A warning and not a refusal: the attestation is made, and the
    /// verified gate is what does not accept it. Never contains the
    /// passphrase.
    #[must_use]
    pub fn unnamed_reviewer_warning(&self, stage: Stage, passphrase: &str) -> Option<String> {
        if stage != Stage::Verified || self.is_a_named_reviewer(passphrase) != Some(false) {
            return None;
        }
        let pubkey = crate::signature::StageKeypair::derive(passphrase).pubkey_hex();
        Some(format!(
            "this passphrase's key ({}…) is not one the suite names as a reviewer's ({}), so \
             the verified gate will not accept what it signs. If the passphrase was mistyped, \
             retract from verified and promote again",
            &pubkey[..16.min(pubkey.len())],
            self.reviewer_key_names().join(" or "),
        ))
    }

    /// Every passphrase that is written down rather than held by a person:
    /// each stage's configured passphrase, and every stage passphrase in any
    /// `einmo.toml` that applies to the suite — including a crate-wide one
    /// that the suite's own file overrides. Sorted, without duplicates.
    ///
    /// The keys these derive are public: whoever can read the files can
    /// sign with them.
    #[must_use]
    pub(crate) fn stored_passphrases(&self) -> Vec<&str> {
        let mut all: Vec<&str> = Stage::ALL
            .iter()
            .filter_map(|&stage| self.stage_passphrase(stage))
            .chain(self.file_passphrases.iter().map(String::as_str))
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The per-stage passphrase configured for `stage`, if any.
    #[must_use]
    pub(crate) fn stage_passphrase(&self, stage: Stage) -> Option<&str> {
        self.stage_passphrases.get(stage)
    }

    /// The manifest collation for section-level attestation (`EIMP-1`
    /// §S.11a): `[signing] collation` in `einmo.toml`, defaulting to
    /// [`Collation::DEFAULT`] (`PathBytes`) when unset.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::CorpusSignature`] if configured to an
    /// unrecognized identifier.
    pub(crate) fn collation(&self) -> Result<Collation> {
        match &self.collation {
            Some(id) => Collation::parse(id),
            None => Ok(Collation::DEFAULT),
        }
    }

    /// The recursion depth limit for the input-tree walk (Feature A).
    ///
    /// Precedence: `EINMO_WALK_DEPTH_LIMIT` env > builder/toml > default.
    #[must_use]
    pub fn walk_depth_limit(&self) -> usize {
        std::env::var("EINMO_WALK_DEPTH_LIMIT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(self.walk_depth_limit)
    }

    /// The per-test duration limit, if set (Feature B).
    ///
    /// Precedence: `EINMO_DURATION_LIMIT` env > builder/toml > default.
    #[must_use]
    pub fn duration_limit(&self) -> Option<Duration> {
        std::env::var("EINMO_DURATION_LIMIT")
            .ok()
            .and_then(|s| s.parse().ok())
            .map(Duration::from_secs)
            .or(self.duration_limit)
    }

    /// The per-suite duration limit, if set (Feature B).
    ///
    /// Precedence: `EINMO_SUITE_DURATION_LIMIT` env > builder/toml > default.
    #[must_use]
    pub fn suite_duration_limit(&self) -> Option<Duration> {
        std::env::var("EINMO_SUITE_DURATION_LIMIT")
            .ok()
            .and_then(|s| s.parse().ok())
            .map(Duration::from_secs)
            .or(self.suite_duration_limit)
    }

    /// Whether stale catastrophe crumbs are overwritten and re-run (Feature G).
    ///
    /// Precedence: `EINMO_RERUN_CATASTROPHES` env > builder/toml > default.
    #[must_use]
    pub fn rerun_catastrophes(&self) -> bool {
        std::env::var("EINMO_RERUN_CATASTROPHES")
            .ok()
            .map(|s| matches!(s.as_str(), "1" | "true" | "yes"))
            .or(Some(self.rerun_catastrophes))
            .unwrap_or(false)
    }

    /// Paths whose catastrophe crumbs are acknowledged as expected (Feature G).
    ///
    /// Precedence: `EINMO_IGNORE_CATASTROPHE_CRUMBS` env (colon-separated) >
    /// builder/toml > default.
    #[must_use]
    pub fn ignore_catastrophe_crumbs(&self) -> Vec<PathBuf> {
        std::env::var("EINMO_IGNORE_CATASTROPHE_CRUMBS")
            .ok()
            .map(|s| s.split(':').map(PathBuf::from).collect())
            .unwrap_or_else(|| self.ignore_catastrophe_crumbs.clone())
    }

    /// Ensure the stage directories exist. Each stage's nested
    /// flagged sink (`EIMP-7` §S.2a) is created lazily, on first flag
    /// (via `ensure_parent_dir` at write time) — same as any other
    /// mirrored subdirectory, not eagerly here.
    ///
    /// # Errors
    ///
    /// Returns [`EinmoError::Io`] if creation fails.
    pub fn ensure_stage_dirs(&self) -> Result<()> {
        self.stages.validate()?;
        for stage in Stage::ALL {
            let dir = self.stage_dir(stage);
            std::fs::create_dir_all(&dir).map_err(|e| EinmoError::io(&dir, e))?;
        }
        Ok(())
    }
}

/// A resolved passphrase ready to derive a signing key.
///
/// This is a thin newtype so key material is never confused with arbitrary
/// strings and the cascade's decision is explicit at call sites.
#[derive(Clone, PartialEq, Eq)]
pub struct KeySource {
    passphrase: String,
}

impl std::fmt::Debug for KeySource {
    /// Never renders the raw passphrase — same discipline as
    /// `signature::StageKeypair`'s hand-written `Debug`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeySource")
            .field("passphrase", &"<redacted>")
            .finish()
    }
}

impl KeySource {
    /// A key source from an explicit passphrase (empty = the computer key).
    #[must_use]
    pub fn from_passphrase(passphrase: impl Into<String>) -> Self {
        KeySource {
            passphrase: passphrase.into(),
        }
    }

    /// The resolved passphrase.
    #[must_use]
    pub(crate) fn passphrase(&self) -> &str {
        &self.passphrase
    }
}

/// The inputs to the stage-key resolution cascade (§B.5).
///
/// Each field mirrors one tier; the cascade consults them in precedence order.
#[derive(Debug, Default)]
pub struct KeyCascadeInputs<'a> {
    /// Tier 1: `--passphrase <value>`.
    pub cli_passphrase: Option<&'a str>,
    /// Tier 2: one line read from stdin via `--stdin-passphrase`.
    pub stdin_passphrase: Option<&'a str>,
    /// `--interactive`: forces the prompt, skipping tiers 1–4.
    pub interactive: bool,
    /// Tier 3: the `EINMO_PASSPHRASE` environment variable.
    pub env_passphrase: Option<&'a str>,
}

/// Resolve the stage key for a signing operation via the §B.5 cascade.
///
/// Precedence: `--passphrase` > `--stdin-passphrase` > `EINMO_PASSPHRASE` >
/// `einmo.toml [signing.<stage>]` > interactive `/dev/tty` prompt.
/// `--interactive` forces the prompt. An explicit empty string is "set to
/// empty" (the computer key), never "unset".
///
/// The interactive tier is delegated to `prompt`, a closure that reads a line
/// from a tty; injecting it keeps this function testable without a terminal.
///
/// # Errors
///
/// Returns [`EinmoError::NoKey`] if no tier yields a value and the prompt fails.
pub fn resolve_stage_key(
    stage: Stage,
    inputs: &KeyCascadeInputs<'_>,
    config: &TestConfig,
    prompt: impl FnOnce() -> Result<String>,
) -> Result<KeySource> {
    config.ensure_readable()?;
    if inputs.interactive {
        return Ok(KeySource::from_passphrase(prompt()?));
    }
    if stage == Stage::Verified && config.verified_passphrase_interactive_only() {
        // Refuse rather than fall through to the prompt: a caller who passed
        // a passphrase and got a prompt instead would not learn why, and a
        // script would hang. The message never includes the passphrase.
        let supplied_by = if inputs.cli_passphrase.is_some() {
            Some("--passphrase")
        } else if inputs.stdin_passphrase.is_some() {
            Some("--stdin-passphrase")
        } else if inputs.env_passphrase.is_some() {
            Some("the EINMO_PASSPHRASE environment variable")
        } else if config.stage_passphrase(stage).is_some() {
            Some("[signing] verified in einmo.toml")
        } else {
            None
        };
        if let Some(source) = supplied_by {
            return Err(EinmoError::Config(refused_verified_source(source)));
        }
        return Ok(KeySource::from_passphrase(prompt()?));
    }
    if let Some(p) = inputs.cli_passphrase {
        return Ok(KeySource::from_passphrase(p));
    }
    if let Some(p) = inputs.stdin_passphrase {
        return Ok(KeySource::from_passphrase(p));
    }
    if let Some(p) = inputs.env_passphrase {
        return Ok(KeySource::from_passphrase(p));
    }
    if let Some(p) = config.stage_passphrase(stage) {
        return Ok(KeySource::from_passphrase(p));
    }
    // No tier yielded a value → interactive prompt.
    Ok(KeySource::from_passphrase(prompt()?))
}

/// The refusal shown when a verified-stage passphrase arrives from anywhere
/// but the interactive prompt while `verified_source = "interactive"` is set.
/// `source` names where it came from; the passphrase itself is never included.
pub(crate) fn refused_verified_source(source: &str) -> String {
    format!(
        "this suite sets `[signing] verified_source = \"interactive\"`: the verified \
         stage accepts a passphrase only from the interactive prompt, and one was \
         supplied by {source}. A reviewer runs the promotion with --interactive \
         and types it; an agent does not make this promotion"
    )
}

#[derive(Debug, Clone, Default)]
pub struct EinmoTomlConfig {
    pub signing: SigningConfig,
    pub suite: SuiteConfig,
    /// `[presence] require` (`EIMP-02` prototype).
    pub require_presence: Option<crate::presence::PresenceLevel>,
    /// `[crypto] minimum_suite`: identifier of the oldest suite a stage's
    /// attestation may be under (`EIMP-91` prototype).
    pub minimum_suite: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SigningConfig {
    /// Every stage passphrase written in ANY `einmo.toml` that applies to
    /// the suite — including ones a nearer file overrides. A passphrase in
    /// a committed file is public wherever it is, so the keys these derive
    /// are never a reviewer's or a sealer's.
    pub stored_passphrases: Vec<String>,
    pub generated: Option<String>,
    pub output: Option<String>,
    pub checked: Option<String>,
    pub verified: Option<String>,
    /// Hex prefix of the human reviewer's key (Verified level, V6).
    pub reviewer_key_prefix: Option<String>,
    /// (`EIMP-91` prototype.) The rest of the list, where
    /// `reviewer_key_prefix` is written as one: the same reviewer's key
    /// under another signature suite.
    pub reviewer_key_also: Vec<String>,
    /// Hex prefix of the SLH-DSA key that must have sealed `verified/`.
    pub section_signer_prefix: Option<String>,
    /// Identifier of a second suite every promotion also stamps under.
    pub also_stamp_suite: Option<String>,
    /// Hex prefixes of the keys allowed to vouch at the checked stage.
    pub checker_key_prefixes: Option<Vec<String>>,
    /// `[signing] verified_source`: `Some(true)` for `"interactive"` (and for
    /// any unrecognized value — it fails closed), `Some(false)` for `"any"`,
    /// `None` when unset. See
    /// [`TestConfig::with_verified_passphrase_interactive_only`].
    pub verified_interactive_only: Option<bool>,
    /// The manifest collation for section-level attestation (`EIMP-1`
    /// §S.11a), by its stable identifier (e.g. `"path-bytes"`). Unset
    /// resolves to [`Collation::DEFAULT`].
    pub collation: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SuiteConfig {
    /// `[suite] name`: the name artifacts are signed for and gates require.
    pub name: Option<String>,
    pub walk_depth_limit: Option<usize>,
    pub duration_limit: Option<u64>,
    pub suite_duration_limit: Option<u64>,
    pub rerun_catastrophes: Option<bool>,
    pub ignore_catastrophe_crumbs: Option<Vec<String>>,
    /// Thread count for `evaluate_all`. `0` means serial.
    pub parallel: Option<usize>,
}

/// The settings in effect for `work_dir`: the nearest `einmo.toml` above it,
/// overlaid by the suite's own (`einmo.toml`, else `.config/einmo.toml`).
///
/// Also returns the first file that existed but could not be read or parsed,
/// as `"<path>: <why>"`. Such a file contributes no settings, and that is not
/// safe to act on — it may be the file that names the reviewer — so
/// [`TestConfig`] records the failure and every gate and signing entry point
/// refuses to proceed ([`TestConfig::ensure_readable`]).
fn load_einmo_toml(work_dir: &Path) -> (EinmoTomlConfig, Option<String>) {
    let mut unreadable = None;
    let mut read = |path: &Path| -> Option<EinmoTomlConfig> {
        let parsed = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|content| {
                parse_toml_content(&content).map_err(|e| match e {
                    EinmoError::Config(why) => why,
                    other => other.to_string(),
                })
            });
        match parsed {
            Ok(config) => Some(config),
            Err(why) => {
                unreadable.get_or_insert(format!(
                    "cannot read {}: {}",
                    path.display(),
                    why.trim_end()
                ));
                None
            }
        }
    };

    // Every einmo.toml from the repository root down to the directory
    // holding the suite, farthest first, each merged over the ones above
    // it. A nearer file may add settings and tighten them; where it would
    // replace who must sign, that is a conflict and nothing proceeds.
    let mut conflicts: Vec<String> = Vec::new();
    let mut crate_wide = EinmoTomlConfig::default();
    for path in toml_chain(work_dir) {
        if let Some(config) = read(&path) {
            crate_wide = merge_toml_checked(crate_wide, config, &path, &mut conflicts);
        }
    }

    // The suite's own file: the first candidate that exists is the one in
    // effect. If it cannot be read, a later candidate is NOT used in its
    // place — that would act on a different file than the author wrote.
    let candidates = [
        work_dir.join("einmo.toml"),
        work_dir.join(".config").join("einmo.toml"),
    ];
    let merged = match candidates.iter().find(|path| path.exists()) {
        Some(path) => match read(path) {
            Some(per_suite) => merge_toml_checked(crate_wide, per_suite, path, &mut conflicts),
            None => crate_wide,
        },
        None => crate_wide,
    };
    if candidates.iter().all(|path| path.exists()) {
        // Only the first is in effect, and whatever the second sets — a
        // reviewer, a guard — would silently not apply.
        unreadable.get_or_insert(format!(
            "both {} and {} exist: keep one, so every setting written for this suite applies",
            candidates[0].display(),
            candidates[1].display()
        ));
    }
    if let Some(conflict) = conflicts.into_iter().next() {
        unreadable.get_or_insert(conflict);
    }
    (merged, unreadable)
}

/// The `einmo.toml` files above a suite that apply to it, farthest first:
/// one per directory from the repository root (the first directory, going
/// up, that holds `.git`) down to the directory holding the suite.
///
/// Nothing above the repository root is read, and outside a repository
/// nothing above the suite is read at all: a file in a shared parent
/// (`/tmp/einmo.toml`) is not this suite's policy (INDEX decision 17,
/// decided 2026-12-29).
fn toml_chain(work_dir: &Path) -> Vec<PathBuf> {
    // Resolve first. `Path::parent` of a relative path stops at the current
    // directory, so `einmo verify .` run from inside the suite would never
    // look above it — and a restriction set in the repository's own
    // `einmo.toml` would apply or not depending on where the command ran.
    let cwd = std::env::current_dir().unwrap_or_default();
    toml_chain_from(work_dir, &cwd)
}

/// [`toml_chain`] with the current directory given explicitly.
fn toml_chain_from(work_dir: &Path, cwd: &Path) -> Vec<PathBuf> {
    let anchored = cwd.join(work_dir); // `join` keeps an absolute work_dir as is
    let work_dir = anchored.canonicalize().unwrap_or(anchored);
    if work_dir.join(".git").exists() {
        return Vec::new(); // the suite is the repository root: only its own file
    }
    let mut found = Vec::new();
    let mut dir = work_dir.parent();
    while let Some(here) = dir {
        let candidate = here.join("einmo.toml");
        if candidate.exists() {
            found.push(candidate);
        }
        if here.join(".git").exists() {
            found.reverse();
            return found;
        }
        dir = here.parent();
    }
    Vec::new() // no repository above: nothing above the suite applies
}
/// The reviewer's names — one, or a list of the same person's key under
/// each signature suite — from the file above and the nearer file. The
/// rule of [`stricter_prefix`], name by name: a nearer file may lengthen a
/// name set above, or leave one out; it may not name a key the file above
/// does not. Where it tries, the names above stand and the conflict is
/// recorded.
fn stricter_names(
    key: &str,
    above: Vec<String>,
    near: Vec<String>,
    near_path: &Path,
    conflicts: &mut Vec<String>,
) -> Vec<String> {
    if above.is_empty() || near.is_empty() {
        return if near.is_empty() { above } else { near };
    }
    let related = |near: &String| {
        above
            .iter()
            .any(|a| near.starts_with(a) || a.starts_with(near))
    };
    if !near.iter().all(related) {
        conflicts.push(format!(
            "{}: `{key}` names a different key than the einmo.toml above it does. A \
             nearer file can lengthen that prefix, not replace it; change it where it \
             was set",
            near_path.display()
        ));
        return above;
    }
    let mut out: Vec<String> = Vec::new();
    for name in &above {
        let longer: Vec<&String> = near.iter().filter(|n| n.starts_with(name)).collect();
        if !longer.is_empty() {
            out.extend(longer.into_iter().cloned());
        } else if near.iter().any(|n| name.starts_with(n)) {
            out.push(name.clone());
        }
    }
    out.dedup();
    out
}

/// The stricter of two key prefixes, or a conflict.
///
/// A prefix names who must sign. A nearer file may make it longer (naming
/// the same key more exactly); it may not name a different key — that is
/// how a file added beside a suite would put its author's key in the
/// reviewer's place.
fn stricter_prefix(
    key: &str,
    above: Option<String>,
    near: Option<String>,
    near_path: &Path,
    conflicts: &mut Vec<String>,
) -> Option<String> {
    match (above, near) {
        (Some(above), Some(near)) if near.starts_with(&above) => Some(near),
        (Some(above), Some(near)) if above.starts_with(&near) => Some(above),
        (Some(above), Some(_)) => {
            conflicts.push(format!(
                "{}: `{key}` names a different key than the einmo.toml above it does. A \
                 nearer file can lengthen that prefix, not replace it; change it where it \
                 was set",
                near_path.display()
            ));
            Some(above)
        }
        (above, near) => near.or(above),
    }
}

#[cfg(test)]
fn merge_toml(crate_wide: EinmoTomlConfig, per_suite: EinmoTomlConfig) -> EinmoTomlConfig {
    merge_toml_checked(
        crate_wide,
        per_suite,
        Path::new("einmo.toml"),
        &mut Vec::new(),
    )
}

/// `per_suite` (the nearer file, at `near_path`) merged over `crate_wide`
/// (everything above it). Unset keys fall through; where both set a key,
/// the nearer one stands unless that would lift a restriction — then the
/// stricter stands, and where neither is stricter it is a conflict.
fn merge_toml_checked(
    crate_wide: EinmoTomlConfig,
    per_suite: EinmoTomlConfig,
    near_path: &Path,
    conflicts: &mut Vec<String>,
) -> EinmoTomlConfig {
    // Restriction wins: a suite's own file may ask for a newer minimum
    // than the file above it, never an older one. (Both names were
    // validated when their files were read.)
    let suite_of = |name: &Option<String>| {
        name.as_deref()
            .and_then(|name| crate::SignatureSuite::from_identifier(name).ok())
    };
    let minimum_suite = suite_of(&crate_wide.minimum_suite)
        .max(suite_of(&per_suite.minimum_suite))
        .map(|suite| suite.identifier().to_string());
    let names_of = |signing: &SigningConfig| -> Vec<String> {
        signing
            .reviewer_key_prefix
            .iter()
            .chain(&signing.reviewer_key_also)
            .cloned()
            .collect()
    };
    let reviewer_names = stricter_names(
        "reviewer_key_prefix",
        names_of(&crate_wide.signing),
        names_of(&per_suite.signing),
        near_path,
        conflicts,
    );
    EinmoTomlConfig {
        // A requirement: a nearer file may raise it, never lower it.
        require_presence: crate_wide.require_presence.max(per_suite.require_presence),
        minimum_suite,
        signing: SigningConfig {
            reviewer_key_prefix: reviewer_names.first().cloned(),
            reviewer_key_also: reviewer_names.iter().skip(1).cloned().collect(),
            collation: per_suite
                .signing
                .collation
                .clone()
                .or(crate_wide.signing.collation),
            section_signer_prefix: stricter_prefix(
                "section_signer_prefix",
                crate_wide.signing.section_signer_prefix,
                per_suite.signing.section_signer_prefix.clone(),
                near_path,
                conflicts,
            ),
            also_stamp_suite: per_suite
                .signing
                .also_stamp_suite
                .clone()
                .or(crate_wide.signing.also_stamp_suite),
            // A suite may name its own checkers, but an empty list does not
            // switch off a requirement set above it.
            checker_key_prefixes: match (
                &per_suite.signing.checker_key_prefixes,
                crate_wide.signing.checker_key_prefixes,
            ) {
                (Some(near), Some(above)) if near.is_empty() => Some(above),
                // Checkers named above are the only ones a nearer file may
                // name (each one the same or a longer prefix).
                (Some(near), Some(above))
                    if !above.is_empty()
                        && !near
                            .iter()
                            .all(|n| above.iter().any(|a| n.starts_with(a.as_str()))) =>
                {
                    conflicts.push(format!(
                        "{}: `checker_key_prefixes` names a key the einmo.toml above it does \
                         not allow. A nearer file can narrow that list, not add to it",
                        near_path.display()
                    ));
                    Some(above)
                }
                (Some(near), _) => Some(near.clone()),
                (None, above) => above,
            },
            stored_passphrases: crate_wide
                .signing
                .stored_passphrases
                .iter()
                .chain(&per_suite.signing.stored_passphrases)
                .cloned()
                .collect(),
            // Restriction wins: a suite's own file cannot relax a guard set
            // above it. Otherwise the nearer file's explicit choice stands.
            verified_interactive_only: match (
                crate_wide.signing.verified_interactive_only,
                per_suite.signing.verified_interactive_only,
            ) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (above, near) => near.or(above),
            },
            // Unset keys fall through to the file above, one key at a time.
            generated: per_suite
                .signing
                .generated
                .clone()
                .or(crate_wide.signing.generated),
            output: per_suite
                .signing
                .output
                .clone()
                .or(crate_wide.signing.output),
            checked: per_suite
                .signing
                .checked
                .clone()
                .or(crate_wide.signing.checked),
            verified: per_suite
                .signing
                .verified
                .clone()
                .or(crate_wide.signing.verified),
        },
        suite: SuiteConfig {
            name: per_suite.suite.name.clone().or(crate_wide.suite.name),
            walk_depth_limit: per_suite
                .suite
                .walk_depth_limit
                .or(crate_wide.suite.walk_depth_limit),
            duration_limit: per_suite
                .suite
                .duration_limit
                .or(crate_wide.suite.duration_limit),
            suite_duration_limit: per_suite
                .suite
                .suite_duration_limit
                .or(crate_wide.suite.suite_duration_limit),
            rerun_catastrophes: per_suite
                .suite
                .rerun_catastrophes
                .or(crate_wide.suite.rerun_catastrophes),
            parallel: per_suite.suite.parallel.or(crate_wide.suite.parallel),
            ignore_catastrophe_crumbs: per_suite
                .suite
                .ignore_catastrophe_crumbs
                .or(crate_wide.suite.ignore_catastrophe_crumbs),
        },
    }
}

/// The number of single-character edits between two short names — enough to
/// offer the setting a misspelt one was probably meant to be.
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let substitute = previous + usize::from(x != y);
            previous = row[j + 1];
            row[j + 1] = substitute.min(row[j] + 1).min(row[j + 1] + 1);
        }
    }
    row[b.len()]
}

fn parse_toml_content(content: &str) -> Result<EinmoTomlConfig> {
    let value: toml::Value = content
        .parse()
        .map_err(|e| EinmoError::Config(format!("TOML parse: {e}")))?;
    let mut config = EinmoTomlConfig::default();

    // A name einmo does not know is an error, never "not set": a misspelt
    // `reviewer_key_prefix`, or one written outside `[signing]`, would
    // otherwise remove the reviewer requirement and leave the gate green.
    const SECTIONS: [(&str, &[&str]); 4] = [
        ("presence", &["require"]),
        ("crypto", &["minimum_suite"]),
        (
            "signing",
            &[
                "reviewer_key_prefix",
                "generated",
                "output",
                "checked",
                "verified",
                "collation",
                "section_signer_prefix",
                "also_stamp_suite",
                "checker_key_prefixes",
                "verified_source",
            ],
        ),
        (
            "suite",
            &[
                "name",
                "parallel",
                "walk_depth_limit",
                "duration_limit",
                "suite_duration_limit",
                "rerun_catastrophes",
                "ignore_catastrophe_crumbs",
            ],
        ),
    ];
    let unknown = |what: &str, found: &str, known: &[&str]| {
        let nearest = known
            .iter()
            .min_by_key(|name| edit_distance(name, found))
            .filter(|name| edit_distance(name, found) <= 3)
            .map(|name| format!(" (did you mean `{name}`?)"))
            .unwrap_or_default();
        EinmoError::Config(format!(
            "{what} `{found}` is not a setting einmo knows{nearest}. An unknown setting is \
             refused rather than ignored: ignored, a misspelt restriction would simply \
             not apply"
        ))
    };
    if let Some(top) = value.as_table() {
        let section_names: Vec<&str> = SECTIONS.iter().map(|(name, _)| *name).collect();
        let every_key: Vec<&str> = SECTIONS
            .iter()
            .flat_map(|(_, keys)| keys.iter().copied())
            .collect();
        for (name, entry) in top {
            let Some((_, keys)) = SECTIONS.iter().find(|(section, _)| section == name) else {
                // A known key written at the top level belongs in a section.
                if let Some((section, _)) = SECTIONS
                    .iter()
                    .find(|(_, keys)| keys.contains(&name.as_str()))
                {
                    return Err(EinmoError::Config(format!(
                        "`{name}` at the top of the file is not a setting einmo knows: it \
                         belongs under `[{section}]`"
                    )));
                }
                let known: Vec<&str> = section_names
                    .iter()
                    .chain(every_key.iter())
                    .copied()
                    .collect();
                return Err(unknown("section", name, &known));
            };
            if let Some(table) = entry.as_table() {
                for key in table.keys() {
                    if !keys.contains(&key.as_str()) {
                        return Err(unknown(&format!("[{name}]"), key, keys));
                    }
                }
            }
        }
    }

    // A `[signing]` value of the wrong type is an error, never "not set":
    // `reviewer_key_prefix = ["…"]` silently ignored would leave the gate
    // requiring no reviewer at all.
    let signing_table = match value.get("signing") {
        None => None,
        Some(v) => Some(v.as_table().ok_or_else(|| {
            EinmoError::Config("`signing` must be a table: write `[signing]`".to_string())
        })?),
    };
    if let Some(signing) = signing_table {
        let text = |key: &str| -> Result<Option<String>> {
            match signing.get(key) {
                None => Ok(None),
                Some(v) => v.as_str().map(|s| Some(s.to_string())).ok_or_else(|| {
                    EinmoError::Config(format!(
                        "[signing] {key} must be a string in double quotes, found {}",
                        v.type_str()
                    ))
                }),
            }
        };
        // One name, or a list of names of the same reviewer (their key
        // under each signature suite). Anything else is an error.
        match signing.get("reviewer_key_prefix") {
            Some(toml::Value::Array(names)) => {
                let names: Option<Vec<String>> = names
                    .iter()
                    .map(|name| name.as_str().map(str::to_string))
                    .collect();
                let mut names = names
                    .filter(|names| !names.is_empty())
                    .ok_or_else(|| {
                        EinmoError::Config(
                            "[signing] reviewer_key_prefix, as a list, must hold one or more \
                             strings in double quotes"
                                .to_string(),
                        )
                    })?
                    .into_iter();
                config.signing.reviewer_key_prefix = names.next();
                config.signing.reviewer_key_also = names.collect();
            }
            _ => config.signing.reviewer_key_prefix = text("reviewer_key_prefix")?,
        }
        config.signing.generated = text("generated")?;
        config.signing.output = text("output")?;
        config.signing.checked = text("checked")?;
        config.signing.verified = text("verified")?;
        config.signing.collation = text("collation")?;
        config.signing.section_signer_prefix = text("section_signer_prefix")?;
        config.signing.also_stamp_suite = text("also_stamp_suite")?;
        if let Some(name) = &config.signing.also_stamp_suite {
            let suite = crate::SignatureSuite::from_identifier(name)
                .map_err(|e| EinmoError::Config(format!("[signing] also_stamp_suite: {e}")))?;
            if suite == crate::SignatureSuite::current() {
                return Err(EinmoError::Config(format!(
                    "[signing] also_stamp_suite = {name:?}: every promotion already stamps \
                     under that suite. Name a second one, or remove the setting"
                )));
            }
        }
        config.signing.stored_passphrases = [
            &config.signing.generated,
            &config.signing.output,
            &config.signing.checked,
            &config.signing.verified,
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
        if let Some(v) = signing.get("checker_key_prefixes") {
            // Present but not a list of strings: an entry that cannot be
            // read becomes an empty prefix, which matches no key — the gate
            // then fails closed rather than silently not being required.
            let prefixes = match v.as_array() {
                Some(items) => items
                    .iter()
                    .map(|item| item.as_str().unwrap_or_default().to_string())
                    .collect(),
                None => vec![String::new()],
            };
            config.signing.checker_key_prefixes = Some(prefixes);
        }
        if let Some(v) = signing.get("verified_source") {
            // Only the exact word "any" lifts the restriction. Anything else
            // — a typo, a wrong type — restricts: a guard that a spelling
            // mistake switches off is worse than no guard.
            config.signing.verified_interactive_only = Some(v.as_str() != Some("any"));
        }
    }

    if let Some(presence) = value.get("presence") {
        let table = presence.as_table().ok_or_else(|| {
            EinmoError::Config("`presence` must be a table: write `[presence]`".to_string())
        })?;
        if let Some(v) = table.get("require") {
            // A level einmo does not know, or a value of the wrong type,
            // is an error, never "not set": ignored, it would leave the
            // gate asking for no presence at all.
            let word = v.as_str().ok_or_else(|| {
                EinmoError::Config(format!(
                    "[presence] require must be a string in double quotes, found {}",
                    v.type_str()
                ))
            })?;
            config.require_presence = Some(
                crate::presence::PresenceLevel::parse(word)
                    .map_err(|e| EinmoError::Config(format!("[presence] require: {e}")))?,
            );
        }
    }

    match value.get("crypto") {
        None => {}
        Some(crypto) => {
            let table = crypto.as_table().ok_or_else(|| {
                EinmoError::Config("`crypto` must be a table: write `[crypto]`".to_string())
            })?;
            if let Some(v) = table.get("minimum_suite") {
                // A suite einmo does not know, or a value of the wrong
                // type, is an error, never "not set": ignored, it would
                // leave the gates accepting every suite.
                let name = v.as_str().ok_or_else(|| {
                    EinmoError::Config(format!(
                        "[crypto] minimum_suite must be a string in double quotes, found {}",
                        v.type_str()
                    ))
                })?;
                crate::SignatureSuite::from_identifier(name)
                    .map_err(|e| EinmoError::Config(format!("[crypto] minimum_suite: {e}")))?;
                config.minimum_suite = Some(name.to_string());
            }
        }
    }

    if value.get("suite").is_some_and(|v| !v.is_table()) {
        return Err(EinmoError::Config(
            "`suite` must be a table: write `[suite]`".to_string(),
        ));
    }
    if let Some(suite) = value.get("suite").and_then(|v| v.as_table()) {
        // A name of the wrong type, ignored, would leave the gate holding
        // artifacts to no suite at all.
        if let Some(v) = suite.get("name") {
            match v.as_str() {
                Some(name) if !name.trim().is_empty() && !name.contains('\n') => {
                    config.suite.name = Some(name.to_string());
                }
                _ => {
                    return Err(EinmoError::Config(
                        "[suite] name must be a non-empty one-line string in double quotes"
                            .to_string(),
                    ));
                }
            }
        }
        // A value of the wrong type is an error, as in `[signing]`: read as
        // "not set", a limit or an ignore list would simply not apply.
        for (key, kind) in [
            ("parallel", "a whole number"),
            ("walk_depth_limit", "a whole number"),
            ("duration_limit", "a whole number (seconds)"),
            ("suite_duration_limit", "a whole number (seconds)"),
            ("rerun_catastrophes", "true or false"),
            ("ignore_catastrophe_crumbs", "a list of strings"),
        ] {
            let Some(v) = suite.get(key) else { continue };
            let fits = match key {
                "rerun_catastrophes" => v.is_bool(),
                "ignore_catastrophe_crumbs" => v
                    .as_array()
                    .is_some_and(|items| items.iter().all(toml::Value::is_str)),
                // A negative `parallel` has always meant "one at a time".
                "parallel" => v.is_integer(),
                _ => v.as_integer().is_some_and(|n| n >= 0),
            };
            if !fits {
                return Err(EinmoError::Config(format!(
                    "[suite] {key} must be {kind}, found {v}"
                )));
            }
        }
        if let Some(v) = suite.get("parallel").and_then(|v| v.as_integer()) {
            config.suite.parallel = Some(v.max(0) as usize);
        }
        if let Some(v) = suite.get("walk_depth_limit").and_then(|v| v.as_integer()) {
            config.suite.walk_depth_limit = Some(v as usize);
        }
        if let Some(v) = suite.get("duration_limit").and_then(|v| v.as_integer()) {
            config.suite.duration_limit = Some(v as u64);
        }
        if let Some(v) = suite
            .get("suite_duration_limit")
            .and_then(|v| v.as_integer())
        {
            config.suite.suite_duration_limit = Some(v as u64);
        }
        if let Some(v) = suite.get("rerun_catastrophes").and_then(|v| v.as_bool()) {
            config.suite.rerun_catastrophes = Some(v);
        }
        if let Some(arr) = suite
            .get("ignore_catastrophe_crumbs")
            .and_then(|v| v.as_array())
        {
            config.suite.ignore_catastrophe_crumbs = Some(
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect(),
            );
        }
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> TestConfig {
        TestConfig::new("/tmp/suite", crate::einmo_suite::ValidationLevel::Output)
    }

    #[test]
    fn stage_dirs_default_and_paths() {
        let c = cfg();
        assert_eq!(
            c.stage_dir(Stage::Output),
            PathBuf::from("/tmp/suite/output")
        );
        assert_eq!(
            c.stage_dir(Stage::Verified),
            PathBuf::from("/tmp/suite/verified")
        );
        assert_eq!(c.input_path(), PathBuf::from("/tmp/suite/input"));
    }

    #[test]
    fn builder_sets_fields() {
        let c = cfg()
            .foolish_separator()
            .require_correspondence(Stage::Output, Stage::Checked)
            .with_match_sections(MatchSections::InputOutputComments);
        assert_eq!(c.separator(), FOOLISH_SEPARATOR);
        assert_eq!(
            c.required_correspondences(),
            &[(Stage::Output, Stage::Checked)]
        );
        assert_eq!(c.match_sections(), MatchSections::InputOutputComments);
    }

    #[test]
    fn cascade_cli_overrides_env() {
        let c = cfg();
        let inputs = KeyCascadeInputs {
            cli_passphrase: Some("cli"),
            env_passphrase: Some("env"),
            ..Default::default()
        };
        let key = resolve_stage_key(Stage::Verified, &inputs, &c, || panic!("no prompt")).unwrap();
        assert_eq!(key.passphrase(), "cli");
    }

    #[test]
    fn cascade_env_overrides_stage_config() {
        let c = cfg(); // checked stage default is Some("")
        let inputs = KeyCascadeInputs {
            env_passphrase: Some("env"),
            ..Default::default()
        };
        let key = resolve_stage_key(Stage::Checked, &inputs, &c, || panic!("no prompt")).unwrap();
        assert_eq!(key.passphrase(), "env");
    }

    #[test]
    fn cascade_stage_config_used_when_present() {
        let c = cfg();
        let inputs = KeyCascadeInputs::default();
        // Checked default passphrase is "" → computer key, no prompt.
        let key = resolve_stage_key(Stage::Checked, &inputs, &c, || panic!("no prompt")).unwrap();
        assert_eq!(key.passphrase(), "");
    }

    #[test]
    fn cascade_verified_unset_falls_through_to_prompt() {
        let c = cfg(); // verified passphrase is None
        let inputs = KeyCascadeInputs::default();
        let key = resolve_stage_key(Stage::Verified, &inputs, &c, || Ok("typed".into())).unwrap();
        assert_eq!(key.passphrase(), "typed");
    }

    // ---- EIMP-02 §S.3: the verified passphrase from the prompt only ----
    //
    // A GUARD RAIL, not evidence of presence: a process with a terminal can
    // answer a prompt. What these pin is that the easy, accidental paths —
    // a flag, a pipe, an exported variable, a line in einmo.toml — are
    // refused loudly for the verified stage when the suite asks for that.

    fn interactive_only() -> TestConfig {
        cfg().with_verified_passphrase_interactive_only(true)
    }

    #[test]
    fn interactive_only_is_off_by_default() {
        assert!(!cfg().verified_passphrase_interactive_only());
    }

    #[test]
    fn interactive_only_refuses_every_non_interactive_tier_for_verified() {
        let c = interactive_only();
        let tiers: [(&str, KeyCascadeInputs<'_>); 3] = [
            (
                "--passphrase",
                KeyCascadeInputs {
                    cli_passphrase: Some("secret"),
                    ..Default::default()
                },
            ),
            (
                "--stdin-passphrase",
                KeyCascadeInputs {
                    stdin_passphrase: Some("secret"),
                    ..Default::default()
                },
            ),
            (
                "EINMO_PASSPHRASE",
                KeyCascadeInputs {
                    env_passphrase: Some("secret"),
                    ..Default::default()
                },
            ),
        ];
        for (tier, inputs) in tiers {
            let err = resolve_stage_key(Stage::Verified, &inputs, &c, || {
                panic!("{tier}: must be refused before any prompt")
            })
            .expect_err(tier);
            let msg = err.to_string();
            assert!(msg.contains(tier), "names the refused source: {msg}");
            assert!(
                msg.contains("verified_source"),
                "names the setting that refused it: {msg}"
            );
            assert!(msg.contains("--interactive"), "says what to do: {msg}");
            assert!(
                !msg.contains("secret"),
                "never echoes the passphrase: {msg}"
            );
        }
    }

    #[test]
    fn interactive_only_refuses_a_passphrase_stored_in_einmo_toml() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\nverified = \"stored\"\nverified_source = \"interactive\"\n",
        )
        .unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Verified);
        assert!(
            c.verified_passphrase_interactive_only(),
            "read from einmo.toml"
        );
        let err = resolve_stage_key(Stage::Verified, &KeyCascadeInputs::default(), &c, || {
            panic!("a stored passphrase must be refused, not silently replaced by a prompt")
        })
        .expect_err("stored passphrase");
        let msg = err.to_string();
        assert!(msg.contains("einmo.toml"), "{msg}");
        assert!(
            !msg.contains("stored"),
            "never echoes the passphrase: {msg}"
        );
    }

    #[test]
    fn interactive_only_accepts_the_prompt() {
        let c = interactive_only();
        // No tier supplied anything: falls through to the prompt.
        let key = resolve_stage_key(Stage::Verified, &KeyCascadeInputs::default(), &c, || {
            Ok("typed".into())
        })
        .unwrap();
        assert_eq!(key.passphrase(), "typed");
        // --interactive forces the prompt even with other tiers present.
        let inputs = KeyCascadeInputs {
            env_passphrase: Some("exported"),
            interactive: true,
            ..Default::default()
        };
        let key = resolve_stage_key(Stage::Verified, &inputs, &c, || Ok("typed".into())).unwrap();
        assert_eq!(key.passphrase(), "typed");
    }

    /// The restriction is about the human's stage. Agents promote to output
    /// and checked non-interactively, and that must keep working.
    #[test]
    fn interactive_only_leaves_other_stages_alone() {
        let c = interactive_only();
        for stage in [Stage::Generated, Stage::Output, Stage::Checked] {
            let inputs = KeyCascadeInputs {
                cli_passphrase: Some("agent-key"),
                ..Default::default()
            };
            let key = resolve_stage_key(stage, &inputs, &c, || panic!("no prompt")).unwrap();
            assert_eq!(key.passphrase(), "agent-key");
        }
    }

    /// Advisory, and silent about the empty passphrase: that is the computer
    /// key, which the verified gate rejects on its own terms.
    #[test]
    fn a_short_passphrase_draws_a_warning_and_a_long_one_does_not() {
        let warning = passphrase_guessability("hunter2").unwrap();
        assert!(warning.contains("7 character(s)"), "{warning}");
        assert!(warning.contains("offline"), "{warning}");
        assert!(!warning.contains("hunter2"), "never echo the passphrase");
        assert!(passphrase_guessability("fifteen chars..").is_some());
        assert!(passphrase_guessability("sixteen chars...").is_none());
        assert!(passphrase_guessability("correct horse battery staple").is_none());
        assert!(passphrase_guessability("").is_none());
        // Counted in characters, not bytes.
        assert!(passphrase_guessability("ééééééééééééééé").is_some());
        assert!(passphrase_guessability("éééééééééééééééé").is_none());
    }

    #[test]
    fn the_reviewers_key_may_sign_only_at_verified() {
        let tmp = tempfile::tempdir().unwrap();
        let reviewer = crate::signature::StageKeypair::derive("the reviewer").pubkey_hex();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Verified)
            .with_reviewer_key_prefix(&reviewer);
        for below in [Stage::Generated, Stage::Output, Stage::Checked] {
            let error = c
                .refuse_reviewer_key_below_verified(below, "the reviewer")
                .unwrap_err()
                .to_string();
            assert!(error.contains("re-labelled"), "{error}");
            assert!(
                !error.contains("the reviewer\""),
                "never echo the passphrase"
            );
        }
        assert!(
            c.refuse_reviewer_key_below_verified(Stage::Verified, "the reviewer")
                .is_ok()
        );
        assert!(
            c.refuse_reviewer_key_below_verified(Stage::Checked, "someone else")
                .is_ok()
        );
        // No reviewer configured: nothing to protect, nothing refused.
        let open = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Verified);
        assert!(
            open.refuse_reviewer_key_below_verified(Stage::Checked, "the reviewer")
                .is_ok()
        );
    }

    /// A mistyped passphrase derives a key like any other. Where the suite
    /// names its reviewers, signing at verified with another key is said.
    #[test]
    fn signing_verified_with_a_key_that_is_not_a_named_reviewers_is_said() {
        let tmp = tempfile::tempdir().unwrap();
        let reviewer = crate::signature::StageKeypair::derive("the reviewer").pubkey_hex();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Verified)
            .with_reviewer_key_prefix(&reviewer[..16]);
        let said = c
            .unnamed_reviewer_warning(Stage::Verified, "the reviewr")
            .expect("a typo is another key");
        assert!(said.contains(&reviewer[..16]), "{said}");
        assert!(said.contains("mistyped"), "{said}");
        assert!(!said.contains("the reviewr"), "never echo the passphrase");
        assert_eq!(
            c.unnamed_reviewer_warning(Stage::Verified, "the reviewer"),
            None
        );
        // Below verified any key but the reviewer's is the right one.
        assert_eq!(c.unnamed_reviewer_warning(Stage::Checked, "anyone"), None);
        // No reviewer named: nothing to compare with.
        let open = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Verified);
        assert_eq!(open.unnamed_reviewer_warning(Stage::Verified, "x"), None);
    }

    // ---- found by review: settings that were dropped or ignored ----

    /// `reviewer_key_prefix = ["…"]` used to be ignored, leaving the gate
    /// with no reviewer requirement and no error.
    #[test]
    fn a_signing_setting_of_the_wrong_type_is_an_error_not_unset() {
        for toml in [
            "[signing]\nreviewer_key_prefix = [\"abab\", 7]\n",
            "[signing]\nreviewer_key_prefix = []\n",
            "[signing]\nsection_signer_prefix = 7\n",
            "[signing]\nverified = true\n",
            "signing = \"reviewer_key_prefix\"\n",
        ] {
            let (_tmp, c) = suite_with_toml(toml);
            let error = c.ensure_readable().unwrap_err().to_string();
            assert!(error.contains("einmo.toml"), "{toml}: {error}");
        }
    }

    /// A misspelled setting is an error, never "not set". Every one of
    /// these, read as nothing, left the verified gate requiring no reviewer
    /// at all — and passing.
    #[test]
    fn a_setting_einmo_does_not_know_is_an_error_not_ignored() {
        for (toml, names) in [
            (
                "[signing]\nreviewer_key_prefx = \"abababababababab\"\n",
                "reviewer_key_prefx",
            ),
            (
                "[sigining]\nreviewer_key_prefix = \"abababababababab\"\n",
                "sigining",
            ),
            (
                "reviewer_key_prefix = \"abababababababab\"\n",
                "reviewer_key_prefix",
            ),
            ("[suite]\nnmae = \"mine\"\n", "nmae"),
            (
                "[signing]\nchecker_key_prefix = [\"abab\"]\n",
                "checker_key_prefix",
            ),
        ] {
            let (_tmp, c) = suite_with_toml(toml);
            let error = c.ensure_readable().unwrap_err().to_string();
            assert!(error.contains(names), "{toml}: {error}");
            assert!(
                error.contains("not a setting einmo knows"),
                "{toml}: {error}"
            );
        }
        // A `[suite]` value of the wrong type is an error too.
        for toml in [
            "[suite]\nparallel = \"4\"\n",
            "[suite]\nparallel = 1.5\n",
            "[suite]\nduration_limit = \"5\"\n",
            "[suite]\nsuite_duration_limit = -1\n",
            "[suite]\nwalk_depth_limit = 2.5\n",
            "[suite]\nrerun_catastrophes = \"yes\"\n",
            "[suite]\nignore_catastrophe_crumbs = \"a.foo.einmo\"\n",
            "[suite]\nignore_catastrophe_crumbs = [1]\n",
            "suite = 3\n",
        ] {
            let (_tmp, c) = suite_with_toml(toml);
            let error = c.ensure_readable().unwrap_err().to_string();
            assert!(error.contains("must be"), "{toml}: {error}");
        }
        // The nearest real name is offered.
        let (_tmp, c) = suite_with_toml("[signing]\nreviewer_key_prefx = \"abab\"\n");
        let error = c.ensure_readable().unwrap_err().to_string();
        assert!(error.contains("reviewer_key_prefix"), "{error}");

        // Every setting einmo does know is accepted.
        let (_tmp, c) = suite_with_toml(
            "[signing]\nreviewer_key_prefix = \"abababababababababababababababab\"\n\
             generated = \"\"\noutput = \"\"\nchecked = \"c\"\nverified = \"v\"\n\
             collation = \"path-bytes\"\n\
             section_signer_prefix = \"abababababababababababababababab\"\n\
             checker_key_prefixes = [\"abababababababababababababababab\"]\n\
             verified_source = \"any\"\n\
             [suite]\nname = \"mine\"\nparallel = 2\nwalk_depth_limit = 9\n\
             duration_limit = 5\nsuite_duration_limit = 50\nrerun_catastrophes = true\n\
             ignore_catastrophe_crumbs = [\"a.foo.einmo\"]\n",
        );
        c.ensure_readable().unwrap();
    }

    /// A restriction in the repository's einmo.toml must apply wherever the
    /// command is run from — including a relative path whose parent is the
    /// current directory.
    #[test]
    fn a_crate_wide_file_is_found_from_a_relative_work_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir(root.join(".git")).unwrap();
        std::fs::write(
            root.join("einmo.toml"),
            "[signing]\nreviewer_key_prefix = \"abcd\"\n",
        )
        .unwrap();
        let suite = root.join("tests").join("suite");
        std::fs::create_dir_all(&suite).unwrap();
        // The defect: `einmo verify suite` run from `tests/`, and `einmo
        // verify .` run from the suite itself. `Path::parent` of "suite" is
        // "" and of "." is None, so the search never left the current
        // directory.
        let found = vec![root.join("einmo.toml")];
        assert_eq!(
            toml_chain_from(Path::new("suite"), &root.join("tests")),
            found
        );
        assert_eq!(toml_chain_from(Path::new("."), &suite), found);
        assert_eq!(toml_chain_from(Path::new("tests/suite"), &root), found);
        assert_eq!(toml_chain_from(&suite, Path::new("/")), found);
        let c = TestConfig::new(&suite, crate::einmo_suite::ValidationLevel::Verified);
        assert_eq!(c.reviewer_key_prefix(), Some("abcd"));
    }

    /// Every einmo.toml from the repository root down applies, and none
    /// above the root or outside a repository (INDEX decision 17).
    #[test]
    fn the_files_that_apply_run_from_the_repository_root_down() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().canonicalize().unwrap();
        let root = outside.join("repo");
        let suite = root.join("mid").join("suite");
        std::fs::create_dir_all(&suite).unwrap();
        for dir in [&outside, &root, &root.join("mid")] {
            std::fs::write(dir.join("einmo.toml"), "[suite]\n").unwrap();
        }
        // No repository: nothing above the suite applies.
        assert!(toml_chain_from(&suite, &outside).is_empty());
        // In a repository: root first, then nearer; never above the root.
        std::fs::create_dir(root.join(".git")).unwrap();
        assert_eq!(
            toml_chain_from(&suite, &outside),
            [root.join("einmo.toml"), root.join("mid").join("einmo.toml")]
        );
        // A suite that is itself the repository root has only its own file.
        assert!(toml_chain_from(&root, &outside).is_empty());
    }

    /// A file placed between a suite and the repository's einmo.toml — or
    /// in the suite itself — cannot lift what the repository's file sets:
    /// not the interactive-only rule, and not who must sign.
    /// (`EIMP-91` prototype; the maintainer's decision of 2026-12-30.)
    /// `reviewer_key_prefix` may be a list: the same reviewer's key under
    /// each signature suite.
    #[test]
    fn the_reviewer_may_be_named_by_a_list_of_their_keys() {
        let (old, new) = ("a".repeat(40), "b".repeat(40));
        let (_tmp, c) = suite_with_toml(&format!(
            "[signing]\nreviewer_key_prefix = [\"{old}\", \"{new}\"]\n"
        ));
        assert!(c.ensure_readable().is_ok());
        assert_eq!(c.reviewer_key_names(), [old.as_str(), new.as_str()]);
        assert_eq!(c.reviewer_key_prefix(), Some(old.as_str()));
        // One name, written as before, is a list of one.
        let (_tmp, c) = suite_with_toml(&format!("[signing]\nreviewer_key_prefix = \"{old}\"\n"));
        assert_eq!(c.reviewer_key_names(), [old.as_str()]);
        // An empty name names nobody.
        let (_tmp, c) = suite_with_toml("[signing]\nreviewer_key_prefix = \"\"\n");
        assert!(c.reviewer_key_names().is_empty());
    }

    /// The list under the chain's rule: a nearer file may lengthen a name
    /// or leave one out; it may not add a key the file above does not name.
    #[test]
    fn a_nearer_file_narrows_the_reviewers_names_and_cannot_add_one() {
        let names =
            |text: &[&str]| -> Vec<String> { text.iter().map(|t| (*t).to_string()).collect() };
        let path = Path::new("near/einmo.toml");
        let merged = |above: &[&str], near: &[&str]| {
            let mut conflicts = Vec::new();
            let out = stricter_names(
                "reviewer_key_prefix",
                names(above),
                names(near),
                path,
                &mut conflicts,
            );
            (out, conflicts.len())
        };
        assert_eq!(merged(&["aa", "bb"], &[]), (names(&["aa", "bb"]), 0));
        assert_eq!(merged(&[], &["aa", "bb"]), (names(&["aa", "bb"]), 0));
        assert_eq!(
            merged(&["aa", "bb"], &["bb"]),
            (names(&["bb"]), 0),
            "leaves one out"
        );
        assert_eq!(
            merged(&["aa", "bb"], &["aa11", "bb"]),
            (names(&["aa11", "bb"]), 0)
        );
        assert_eq!(
            merged(&["aa11"], &["aa"]),
            (names(&["aa11"]), 0),
            "the longer stands"
        );
        assert_eq!(
            merged(&["aa", "bb"], &["aa", "cc"]),
            (names(&["aa", "bb"]), 1)
        );
        assert_eq!(merged(&["aa"], &["cc"]), (names(&["aa"]), 1));
    }

    #[test]
    fn a_nearer_file_cannot_lift_a_restriction_set_above_it() {
        let reviewer = "a".repeat(40);
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir(root.join(".git")).unwrap();
        std::fs::write(
            root.join("einmo.toml"),
            format!(
                "[signing]\nverified_source = \"interactive\"\n\
                 reviewer_key_prefix = \"{reviewer}\"\n"
            ),
        )
        .unwrap();
        let suite = root.join("mid").join("suite");
        std::fs::create_dir_all(&suite).unwrap();
        let level = crate::einmo_suite::ValidationLevel::Verified;
        let planted = root.join("mid").join("einmo.toml");

        // An unrelated file in between: the root's settings still hold.
        std::fs::write(&planted, "[signing]\ngenerated = \"\"\n").unwrap();
        let c = TestConfig::new(&suite, level);
        assert!(c.ensure_readable().is_ok());
        assert_eq!(c.reviewer_key_prefix(), Some(reviewer.as_str()));
        assert!(c.verified_passphrase_interactive_only());

        // It tries to relax the rule: the rule stands.
        std::fs::write(&planted, "[signing]\nverified_source = \"any\"\n").unwrap();
        let c = TestConfig::new(&suite, level);
        assert!(c.verified_passphrase_interactive_only());

        // It names another reviewer — in between, or in the suite's own
        // file: refused, naming the file.
        for file in [&planted, &suite.join("einmo.toml")] {
            std::fs::write(&planted, "[suite]\n").unwrap();
            std::fs::write(
                file,
                format!("[signing]\nreviewer_key_prefix = \"{}\"\n", "b".repeat(40)),
            )
            .unwrap();
            let error = TestConfig::new(&suite, level)
                .ensure_readable()
                .unwrap_err()
                .to_string();
            assert!(error.contains("reviewer_key_prefix"), "{error}");
            assert!(error.contains(&file.display().to_string()), "{error}");
            std::fs::remove_file(file).unwrap();
        }

        // The same key named more exactly is a tightening, and stands.
        let longer = "a".repeat(64);
        std::fs::write(
            suite.join("einmo.toml"),
            format!("[signing]\nreviewer_key_prefix = \"{longer}\"\n"),
        )
        .unwrap();
        let c = TestConfig::new(&suite, level);
        assert!(c.ensure_readable().is_ok());
        assert_eq!(c.reviewer_key_prefix(), Some(longer.as_str()));
    }

    /// A passphrase written in the crate-wide file is public even when the
    /// suite's own file overrides it.
    #[test]
    fn a_passphrase_in_an_overridden_file_is_still_a_stored_passphrase() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join(".git")).unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\nverified = \"written-above\"\n",
        )
        .unwrap();
        let suite = tmp.path().join("suite");
        std::fs::create_dir_all(&suite).unwrap();
        std::fs::write(suite.join("einmo.toml"), "[signing]\nchecked = \"near\"\n").unwrap();
        let c = TestConfig::new(&suite, crate::einmo_suite::ValidationLevel::Verified);
        let stored = c.stored_passphrases();
        assert!(stored.contains(&"written-above"), "{stored:?}");
        assert!(stored.contains(&"near"), "{stored:?}");
    }

    /// An empty list in the suite's file does not switch off checkers
    /// required above it; a non-empty one names the suite's own.
    #[test]
    fn an_empty_checker_list_does_not_lift_one_set_above() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join(".git")).unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\nchecker_key_prefixes = [\"aaaa\"]\n",
        )
        .unwrap();
        let suite = tmp.path().join("suite");
        std::fs::create_dir_all(&suite).unwrap();
        let load = || TestConfig::new(&suite, crate::einmo_suite::ValidationLevel::Checked);
        std::fs::write(
            suite.join("einmo.toml"),
            "[signing]\nchecker_key_prefixes = []\n",
        )
        .unwrap();
        assert_eq!(load().required_checker_keys(), ["aaaa"]);
        // A suite may narrow the list (the same key, named more exactly)…
        std::fs::write(
            suite.join("einmo.toml"),
            "[signing]\nchecker_key_prefixes = [\"aaaa11\"]\n",
        )
        .unwrap();
        assert!(load().ensure_readable().is_ok());
        assert_eq!(load().required_checker_keys(), ["aaaa11"]);
        // …and may not put another key in it.
        std::fs::write(
            suite.join("einmo.toml"),
            "[signing]\nchecker_key_prefixes = [\"bbbb\"]\n",
        )
        .unwrap();
        let error = load().ensure_readable().unwrap_err().to_string();
        assert!(error.contains("checker_key_prefixes"), "{error}");
        assert_eq!(load().required_checker_keys(), ["aaaa"]);
    }

    /// With both of a suite's candidate files present only one would apply;
    /// that is an error, not a silent choice.
    #[test]
    fn two_config_files_for_one_suite_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("einmo.toml"), "[suite]\nparallel = 1\n").unwrap();
        std::fs::create_dir_all(tmp.path().join(".config")).unwrap();
        std::fs::write(
            tmp.path().join(".config").join("einmo.toml"),
            "[signing]\nreviewer_key_prefix = \"abcd\"\n",
        )
        .unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Verified);
        let error = c.ensure_readable().unwrap_err().to_string();
        assert!(error.contains("both"), "{error}");
        assert!(error.contains("keep one"), "{error}");
    }

    #[test]
    fn a_key_prefix_must_be_long_enough_that_it_cannot_be_ground() {
        let full = "a1b2c3f606f19132f950c9aab64407f7fc1ebc706ecf5ec4cfd8c04ec357a7d2";
        assert!(key_prefix_weakness(full).is_none());
        assert!(key_prefix_weakness(&full[..MIN_KEY_PREFIX_HEX]).is_none());
        let short = key_prefix_weakness(&full[..MIN_KEY_PREFIX_HEX - 1]).unwrap();
        assert!(short.contains("31 hex character(s)"), "{short}");
        assert!(key_prefix_weakness("a1b2c3").is_some());
        assert!(key_prefix_weakness("").is_some());
        // Uppercase or non-hex can never match a printed key.
        for bad in [&full.to_uppercase()[..], "zz", &format!("{}g", &full[..40])] {
            assert!(
                key_prefix_weakness(bad)
                    .unwrap()
                    .contains("not lowercase hex"),
                "{bad}"
            );
        }
    }

    #[test]
    fn verified_source_parses_from_einmo_toml() {
        let on = parse_toml_content("[signing]\nverified_source = \"interactive\"\n").unwrap();
        assert_eq!(on.signing.verified_interactive_only, Some(true));
        let off = parse_toml_content("[signing]\nverified_source = \"any\"\n").unwrap();
        assert_eq!(off.signing.verified_interactive_only, Some(false));
        let unset = parse_toml_content("[signing]\n").unwrap();
        assert_eq!(unset.signing.verified_interactive_only, None);
    }

    /// A misspelt value must not quietly mean "no restriction": that would
    /// leave a suite believing it is guarded when it is not. An unrecognized
    /// value fails closed: it restricts, and the refusal that follows names
    /// the setting, which is where the author will see their typo.
    #[test]
    fn verified_source_fails_closed_on_an_unknown_value() {
        let typo = parse_toml_content("[signing]\nverified_source = \"interactiv\"\n").unwrap();
        assert_eq!(typo.signing.verified_interactive_only, Some(true));
        let wrong_type = parse_toml_content("[signing]\nverified_source = true\n").unwrap();
        assert_eq!(wrong_type.signing.verified_interactive_only, Some(true));
    }

    // ---- an einmo.toml that cannot be read must not be ignored ----

    fn suite_with_toml(content: &str) -> (tempfile::TempDir, TestConfig) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("einmo.toml"), content).unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Verified);
        (tmp, c)
    }

    /// The defect: a syntax error anywhere in einmo.toml discarded the whole
    /// file, so `reviewer_key_prefix` vanished and the verified gate fell
    /// back to accepting any non-computer key — silently.
    #[test]
    fn a_malformed_einmo_toml_is_reported_not_ignored() {
        // A duplicated table header: an easy mistake when appending a setting.
        let (tmp, c) = suite_with_toml(
            "[signing]\nreviewer_key_prefix = \"abcd\"\n\n[signing]\nverified_source = \"interactive\"\n",
        );
        let err = c.ensure_readable().expect_err("malformed toml");
        let msg = err.to_string();
        assert!(
            msg.contains(&tmp.path().join("einmo.toml").display().to_string()),
            "names the file: {msg}"
        );
        assert!(msg.contains("will not proceed"), "{msg}");
    }

    #[test]
    fn a_readable_or_absent_einmo_toml_is_fine() {
        let (_tmp, c) = suite_with_toml("[signing]\nreviewer_key_prefix = \"abcd\"\n");
        c.ensure_readable().unwrap();
        let empty = tempfile::tempdir().unwrap();
        TestConfig::new(empty.path(), crate::einmo_suite::ValidationLevel::Output)
            .ensure_readable()
            .unwrap();
    }

    /// No key is resolved — for any stage — under a config that could not be
    /// read: the file may have said where that key is allowed to come from.
    #[test]
    fn no_key_is_resolved_under_an_unreadable_config() {
        let (_tmp, c) = suite_with_toml("[signing\nverified_source = \"interactive\"\n");
        for stage in [Stage::Checked, Stage::Verified] {
            let inputs = KeyCascadeInputs {
                cli_passphrase: Some("secret"),
                ..Default::default()
            };
            let err = resolve_stage_key(stage, &inputs, &c, || panic!("no prompt"))
                .expect_err("unreadable config");
            assert!(err.to_string().contains("will not proceed"));
        }
    }

    /// A broken suite file is not papered over by `.config/einmo.toml`.
    #[test]
    fn a_broken_suite_file_does_not_fall_back_to_another_candidate() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("einmo.toml"), "not = [valid").unwrap();
        std::fs::create_dir(tmp.path().join(".config")).unwrap();
        std::fs::write(
            tmp.path().join(".config/einmo.toml"),
            "[signing]\nreviewer_key_prefix = \"abcd\"\n",
        )
        .unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Verified);
        assert!(c.ensure_readable().is_err());
    }

    /// "Unset keys fall through to the crate-wise file" holds for stage
    /// passphrases too: a suite file that sets one key does not erase the
    /// others set above it.
    #[test]
    fn a_stage_passphrase_set_above_survives_an_unrelated_suite_file() {
        let above = parse_toml_content("[signing]\noutput = \"up\"\nchecked = \"up-c\"\n");
        let near = parse_toml_content("[signing]\nchecked = \"near-c\"\n");
        let merged = merge_toml(above.unwrap(), near.unwrap()).signing;
        assert_eq!(merged.output.as_deref(), Some("up"));
        assert_eq!(merged.checked.as_deref(), Some("near-c"));
        assert_eq!(merged.verified, None);
    }

    /// `[suite] name` is read, names what `generate` signs, and is what the
    /// gates require; a value of the wrong type is an error, not "no name".
    #[test]
    fn a_suite_name_in_einmo_toml_is_required_and_signed() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[suite]\nname = \"acme/parser\"\n",
        )
        .unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Output);
        assert_eq!(c.required_suite_name(), Some("acme/parser"));
        assert_eq!(c.suite_name(), "acme/parser");

        for bad in ["[suite]\nname = 7\n", "[suite]\nname = \"\"\n"] {
            assert!(parse_toml_content(bad).is_err(), "{bad}");
        }
        let plain = TestConfig::new(tempfile::tempdir().unwrap().path(), c.validation_level());
        assert_eq!(plain.required_suite_name(), None);
    }

    /// A suite's own einmo.toml cannot relax a restriction set above it.
    #[test]
    fn verified_source_restriction_wins_when_merging() {
        let on = || parse_toml_content("[signing]\nverified_source = \"interactive\"\n").unwrap();
        let off = || parse_toml_content("[signing]\nverified_source = \"any\"\n").unwrap();
        let unset = EinmoTomlConfig::default;
        assert_eq!(
            merge_toml(on(), off()).signing.verified_interactive_only,
            Some(true)
        );
        assert_eq!(
            merge_toml(off(), on()).signing.verified_interactive_only,
            Some(true)
        );
        assert_eq!(
            merge_toml(unset(), on()).signing.verified_interactive_only,
            Some(true)
        );
        assert_eq!(
            merge_toml(off(), unset()).signing.verified_interactive_only,
            Some(false)
        );
        assert_eq!(
            merge_toml(unset(), unset())
                .signing
                .verified_interactive_only,
            None
        );
    }

    #[test]
    fn interactive_flag_forces_prompt() {
        let c = cfg();
        let inputs = KeyCascadeInputs {
            cli_passphrase: Some("cli"), // ignored because interactive
            interactive: true,
            ..Default::default()
        };
        let key = resolve_stage_key(Stage::Checked, &inputs, &c, || Ok("prompted".into())).unwrap();
        assert_eq!(key.passphrase(), "prompted");
    }

    #[test]
    fn empty_string_is_set_not_unset() {
        let c = cfg();
        let inputs = KeyCascadeInputs {
            cli_passphrase: Some(""),
            ..Default::default()
        };
        let key = resolve_stage_key(Stage::Verified, &inputs, &c, || panic!("no prompt")).unwrap();
        assert_eq!(
            key.passphrase(),
            "",
            "explicit empty string is the computer key"
        );
    }

    // ---- collation (EIMP-1 §S.11a) ----

    #[test]
    fn collation_defaults_to_path_bytes_when_unset() {
        let c = cfg();
        assert_eq!(c.collation().unwrap(), Collation::PathBytes);
    }

    // ── EIMP-01 §S.1: the generation stage is uniform with the other three ──

    /// The default name, and — by iterating `Stage::ALL` rather than naming
    /// three stages — proof that `StageDirs` answers for every stage there is.
    /// A stage added without a `StageDirs` field fails here.
    #[test]
    fn stage_dirs_answer_for_every_stage_including_generated() {
        let dirs = StageDirs::default();
        assert_eq!(dirs.name(Stage::Generated), "generated");
        for stage in Stage::ALL {
            assert_eq!(
                dirs.name(stage),
                stage.dir_name(),
                "StageDirs default must agree with Stage::dir_name for {stage:?}"
            );
        }
        assert!(dirs.validate().is_ok());
    }

    // ---- tests added for mutants that survived (2026-12-28) ----

    /// A stage or flagged-sink directory name that is not a plain name is
    /// refused before any directory is created — `..` would otherwise put a
    /// stage outside the suite.
    #[test]
    fn a_stage_directory_name_that_is_not_a_plain_name_is_refused() {
        for bad in ["..", "a/b", "", "with space"] {
            let dirs = StageDirs {
                verified: bad.into(),
                ..StageDirs::default()
            };
            assert!(dirs.validate().is_err(), "verified = {bad:?}");
            let dirs = StageDirs {
                flagged: bad.into(),
                ..StageDirs::default()
            };
            assert!(dirs.validate().is_err(), "flagged = {bad:?}");
        }
        let tmp = tempfile::tempdir().unwrap();
        let mut config = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Output);
        config.stages.output = "..".into();
        assert!(config.ensure_stage_dirs().is_err());
        assert!(!tmp.path().join("generated").exists(), "nothing created");
    }

    /// The defaults a generated artifact is made under: UTF-8, and the
    /// configured role held by the well-known computer key (empty
    /// passphrase).
    #[test]
    fn the_default_encoding_and_configured_key_are_pinned() {
        let config = TestConfig::new(
            tempfile::tempdir().unwrap().path(),
            crate::einmo_suite::ValidationLevel::Output,
        );
        assert_eq!(config.encoding(), "utf-8");
        assert_eq!(config.configured_passphrase(), "");
    }

    /// Zero and one both mean "run in the calling thread"; more means that
    /// many workers.
    #[test]
    fn parallel_is_none_for_zero_or_one_thread() {
        if std::env::var_os("EINMO_PARALLEL").is_some() {
            return; // the environment overrides the setting under test
        }
        let config = || {
            TestConfig::new(
                tempfile::tempdir().unwrap().path(),
                crate::einmo_suite::ValidationLevel::Output,
            )
        };
        assert_eq!(config().with_parallel(Some(0)).parallel(), None);
        assert_eq!(config().with_parallel(Some(1)).parallel(), None);
        assert_eq!(config().with_parallel(Some(2)).parallel(), Some(2));
        assert_eq!(config().with_parallel(Some(7)).parallel(), Some(7));
    }

    /// `ensure_stage_dirs` creates all four, not the three it used to.
    ///
    /// Deliberately asserts only the stage directories. A first draft of this
    /// test also required each stage's nested flagged sink to exist, and it
    /// failed — correctly. Flagged sinks are created lazily, when something is
    /// first flagged into them (`ensure_parent_dir` on write), and that was
    /// true of all three pre-existing stages too. The assertion encoded an
    /// assumption about `ensure_stage_dirs`, not a requirement of it, so it
    /// was removed rather than the behavior changed. Recorded here because
    /// "the new test failed, so weaken the test" is a move that deserves its
    /// reasoning written down.
    #[test]
    fn ensure_stage_dirs_creates_the_generation_stage_too() {
        let tmp = tempfile::tempdir().unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Output);
        c.ensure_stage_dirs().unwrap();
        for stage in Stage::ALL {
            assert!(
                c.stage_dir(stage).is_dir(),
                "{stage:?} directory not created"
            );
        }
    }

    /// Stage *passphrases* really are per-stage configurable (unlike stage
    /// directory *names* — see EIMP-01.md §S.1), so `[signing] generated`
    /// must work exactly as `[signing] output` does.
    #[test]
    fn generated_stage_passphrase_reads_from_einmo_toml() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\ngenerated = \"gen-pass\"\noutput = \"out-pass\"\n",
        )
        .unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Output);
        assert_eq!(c.stage_passphrase(Stage::Generated), Some("gen-pass"));
        assert_eq!(c.stage_passphrase(Stage::Output), Some("out-pass"));
    }

    /// Unset `[signing] generated` follows the same deployment convention as
    /// `output`/`checked`: present, empty — i.e. the computer key — rather
    /// than absent like `verified`.
    #[test]
    fn generated_stage_passphrase_defaults_to_the_computer_key() {
        let tmp = tempfile::tempdir().unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Output);
        assert_eq!(c.stage_passphrase(Stage::Generated), Some(""));
    }

    #[test]
    fn collation_reads_from_einmo_toml_signing_section() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\ncollation = \"path-bytes\"\n",
        )
        .unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Output);
        assert_eq!(c.collation().unwrap(), Collation::PathBytes);
    }

    #[test]
    fn collation_unknown_identifier_in_toml_is_a_corpus_signature_error() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("einmo.toml"),
            "[signing]\ncollation = \"bogus\"\n",
        )
        .unwrap();
        let c = TestConfig::new(tmp.path(), crate::einmo_suite::ValidationLevel::Output);
        let err = c.collation().unwrap_err();
        assert!(matches!(err, EinmoError::CorpusSignature(_)));
    }

    // EIMP-1 §Test Plan "signer": passphrase unreachable after construction.

    #[test]
    fn key_source_consumes_the_passphrase_string() {
        let secret = String::from("my-secret-passphrase");
        let key = KeySource::from_passphrase(secret);
        // `secret` is moved into `KeySource` — the original binding is consumed.
        // (This test compiles only because `from_passphrase` takes `impl Into<String>`,
        // which moves the `String`.)
        assert_eq!(key.passphrase(), "my-secret-passphrase");
    }

    #[test]
    fn key_source_debug_never_renders_the_raw_passphrase() {
        let key = KeySource::from_passphrase("very-secret-value");
        let rendered = format!("{key:?}");
        assert!(
            !rendered.contains("very-secret-value"),
            "Debug output must never contain the raw passphrase: {rendered}"
        );
        assert!(rendered.contains("<redacted>"));
    }

    #[test]
    fn key_source_from_str_literal_works() {
        let key = KeySource::from_passphrase("literal");
        assert_eq!(key.passphrase(), "literal");
    }

    #[test]
    fn key_source_from_empty_string_is_the_computer_key() {
        let key = KeySource::from_passphrase("");
        assert_eq!(key.passphrase(), "");
    }
}
