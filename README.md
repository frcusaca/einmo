# Einmo

> Gold-standard snapshot testing with discrete, cryptographically signed promotion.

## What is Einmo?

Einmo is a standalone Rust crate for snapshot-style testing where every
generated output is a **signed artifact** and promotion between review stages
is a **deliberate, attributable act** -- never an automated accept.

The genre goes by several names (see below). Whatever you call it, the
universal lifecycle is the same: a machine generates output, someone reviews
the diff, and the accepted output becomes the baseline that future runs are
checked against. Einmo's contribution is to make each step of that lifecycle
**cryptographically signed** and **separately inspectable**, so that an
auditor can tell which key accepted a baseline, which key reviewed it, and
whether the final attestation was made by the well-known computer key. A valid
signature identifies a public key and the bytes it covers — what that
establishes about people, and what it does not, is stated exactly in
[Current integrity claims and boundaries](#current-integrity-claims-and-boundaries).

### What einmo adds

- **Four-stage promotion pipeline**: generated, output, checked, and
  verified. Each stage is a directory; each promotion appends a signed stamp. Each stage also carries its own nested `flagged/` sink for
  artifacts set aside pending reviewer action.
- **Ed25519 + Argon2id signing**: every `.einmo` file carries a tamper-evident
  stamp chain. No surveyed framework signs its snapshots.
- **Verify-on-inspect**: every read verifies all signatures first. A tampered
  file is refused, never operated on.
- **Directory-based hierarchical storage**: stage directories mirror the
  `input/` tree at any depth, decoupling test organisation from test code.
- **No automated accept**: there is no `--accept`, no `--update`, no
  `INSTA_UPDATE` equivalent. Promotion is always a CLI command.
- **Catastrophe crumb defense**: a signed "test in progress" file is written
  before evaluation. If the process crashes, the crumb survives as forensic
  evidence.
- **Duration and depth limits**: per-test timeouts, per-suite timeouts, and
  configurable recursion depth -- all env-var accessible for CI.

Einmo does not aim to replace any existing tool. It targets projects that need
stronger attestation than an unsigned `.snap` file provides -- VM reference
implementations, security-sensitive approval suites, and any codebase where
distinguishing "a machine generated this" from "a human signed off on this"
matters.

## The testing style

The genre has four names, one mechanism:

| Name | Origin | Core idea |
|---|---|---|
| **Characterization test** | Michael Feathers, *Working Effectively with Legacy Code* (2004) | Document actual behaviour, not desired behaviour. |
| **Approval test** | Llewellyn Falco, ApprovalTests (2008) | A machine generates output; a human approves or rejects it. |
| **Golden master** | Record industry metaphor | Capture the known-good output of a system you may not fully understand. |
| **Snapshot test** | Jest / web community | The most common name today; the "snapshot" is the approved baseline file. |

The philosophical core: a machine can only verify "the received output equals
the approved file." It can never verify "this output is the behaviour we
want." The genre trades the oracle problem for a review problem.

## Other implementations

Einmo is not the first tool in this space. The following table (adapted from
the FOOP-92 research appendices) surveys the landscape:

| Ecosystem | Tool | Storage | Review model |
|---|---|---|---|
| JS/TS | [Jest](https://jestjs.io/docs/snapshot-testing) `toMatchSnapshot` | `__snapshots__/*.snap` | `-u` overwrites; 1 state, no review gate |
| JS/TS | [Vitest](https://vitest.dev/guide/snapshot.html) | `__snapshots__/*.snap` | `-u`; refuses to write in CI |
| Python | [Syrupy](https://github.com/tophat/syrupy) | `__snapshots__/*.ambr` | `--snapshot-update` |
| Rust | [insta](https://crates.io/crates/insta) | `.snap` / `.snap.new` | `cargo insta review` TUI; 2 states, review == promotion |
| Rust | [expect-test](https://crates.io/crates/expect-test) | inline `expect!["..."]` | `UPDATE_EXPECT=1` |
| Rust | [trycmd](https://crates.io/crates/trycmd) | `.stdout` / `.stderr` | `TRYCMD=overwrite`; elision for volatile values |
| Ruby | [ApprovalTests.Ruby](https://github.com/approvals/ApprovalTests.Ruby) | `.received` / `.approved` | `approvals verify --ask` |
| Go | [cupaloy](https://github.com/bradleyjkemp/cupaloy) | `testdata/*.golden` | `-update`; updating *fails* the test to block CI auto-update |
| JVM | [ApprovalTests.Java](https://github.com/approvals/ApprovalTests.Java) | `.received` / `.approved` | Pluggable reporters; scrubbers |
| Swift | [SnapshotTesting](https://github.com/pointfreeco/swift-snapshot-testing) | `.snap` / images | `record` mode |

**None of these cryptographically signs snapshot files.** That is the gap
einmo fills. insta comes closest with its two-state `.snap` / `.snap.new`
model and `cargo insta review` TUI, and has even added [non-interactive review
for LLMs/CI](https://github.com/mitsuhiko/insta/pull/815) -- but there is no
signing, no human-vs-computer key distinction, and no separation between "I
reviewed this" and "I promoted this."

For projects where a signed, auditable promotion chain is not needed, insta
and expect-test remain excellent choices. Einmo is for when attestation
matters.

## The Four Stages

<!-- eimp41:stage-order generated,output,checked,verified -->

| Stage | Directory | Committed | What it holds | Who writes it |
|---|---|---|---|---|
| **The generation stage** | `generated/` | **no** — gitignored | Fresh results, signed by the runner. The work file. | `einmo generate` |
| **The output stage** | `output/` | yes | The accepted baseline: it ran, and the output looks reasonable | `einmo promote generated to output` |
| **The checked stage** | `checked/` | yes | Reviewed outputs (AI or human promoted) | `einmo promote output to checked` |
| **The verified stage** | `verified/` | yes | Attested: signed under a reviewer's own passphrase, never the computer key | `einmo promote checked to verified` |

`generated/` is a stage in every respect the others are — signed artifacts,
verify-on-inspect, its own nested `flagged/` sink, promotion into the next
stage. It differs in exactly two ways: **its directory is not committed**, and
it exists to be compared against `output/`. That is what lets you run the
evaluator any time you like, look at what came out, and decide — without
touching anything a reviewer has signed. See
[What Passing Means](#what-passing-means).

Each stage directory mirrors the `input/` tree at any depth. An input file
like `stage1/section3/specific.foo` produces
`output/stage1/section3/specific.foo.einmo`, and the same relative path is
used in every other stage directory.

**`flagged/` is not a stage of its own.** Each of the four stages above carries
its own nested `flagged/` sink (`generated/flagged/`, `output/flagged/`,
`checked/flagged/`, `verified/flagged/`) for artifacts set aside from that stage's ordinary flow
pending reviewer action (`einmo flag <stage>`). This keeps a flagged
artifact's origin stage always known, and preserves the intentional
input/output/checked/verified directory split -- a hand-authored suite stays
easy to browse and edit in place: type into `input/`, look at `generated/`,
commit `output/`.

## What Passing Means

**Your suite passes when all three gates pass.** That's the whole claim, and
it is worth understanding what it is built out of, because a red gate tells
you not just *that* something is wrong but *where* — and because a green gate
establishes exactly what is listed below and nothing beyond it.

Results move through four stages, one step at a time:

```
generated  ──▶  output  ──▶  checked  ──▶  verified
  it ran       reasonable      reviewed      attested
```

Each arrow is a promotion, and each promotion adds a signature. Each gate
checks exactly one arrow:

| Gate | Checks | What a green gate tells you |
|---|---|---|
| `--level output` | `generated` ↔ `output` | the code still produces the baseline you committed |
| `--level checked` | `output` ↔ `checked` | that baseline is what somebody reviewed |
| `--level verified` | `checked` ↔ `verified` | what they reviewed is what was attested, by a key that is not the computer key (and is your reviewer's, if you configured one) |

Three gates instead of one, for two reasons. A red gate **names the link that
broke** — "the code changed" and "the review is stale" are different problems
with different fixes. And only the first gate needs to run your code at all;
the other two are file comparisons, so you can verify a signed release against
its reviewed baseline with nothing but the files and the keys.

### Current integrity claims and boundaries

This is the authoritative statement of what einmo's evidence establishes
today (`EIMP-41`). Each line is backed by a test; the last column is as much a
part of the claim as the first.

| Evidence | What it establishes | What it does not establish |
|---|---|---|
| A `.einmo` file that verifies | The recorded public keys signed the byte ranges the format defines. Any change to the metadata or body breaks the chain. | Who holds those keys. The compiled key and the empty-passphrase key are public, so a valid file can be built offline. |
| A `generated/` artifact | `einmo generate` ran the evaluator on this input and wrote a self-verifying result. | That the result is committed, reasonable, or reviewed. The `producer` fields are the generator's own report of the checkout the suite is in (not the directory einmo was run from), not independent proof of it. |
| Green `--level output` | Running the code *now* reproduces the committed baseline: `generated` ↔ `output` agree in the compared sections, and both verify. | Semantic or stylistic correctness. Promotion to `output` accepts a *reasonable* baseline; it is not a review. |
| Green `--level checked` | The baseline is what was reviewed: `output` ↔ `checked` agree, and both verify. | Who reviewed. A `stage:checked` stamp from any key — including the computer key — satisfies this gate. |
| Green `--level verified` | `checked` ↔ `verified` agree and verify; **every** verified artifact carries at least one `stage:verified` stamp; **none** of those stamps, in any position, is the well-known empty-passphrase key; **a reviewer key is configured** (`reviewer_key_prefix`); and at least one of those stamps matches it. | See below. |

A green verified gate names a key. `reviewer_key_prefix` says whose
signature the suite expects, and a valid signature from anyone else fails.

A mistyped passphrase derives a different key and signs without complaint.
Where a reviewer is named, `einmo promote checked to verified` and the review
page both warn when the key that just signed is not a named one, so a typo
is seen at the time and not at the next gate run. It is a warning: the
attestation is still made.

**A suite that holds verified artifacts and names no reviewer fails the
verified gate** (`no-reviewer-key-configured`). Without a named key the gate
could only say that a signature is not the computer key's — any other key,
made by anyone or anything, would pass as a person's attestation. To name
the reviewer, run `einmo census <suite> --json`, which prints every key that
has signed in full, ask the reviewer which is theirs, and set it:

```toml
[signing]
reviewer_key_prefix = "<their 64-character public key>"
```

Even so, a green verified gate has not established that a particular person,
or any person, signed — only that the named key did. The passphrase check on
promotion (a compression score against the existing verified corpus, which
must be positive) rejects passphrases that add nothing new; it is not an
entropy estimate or an identity test.

Two further boundaries:

- A stage's optional `.section.sig` — its **seal** — is an SLH-DSA signature
  over that stage's ordered case identifiers and complete artifact bytes. It
  contains no affirmative gate outcomes. **By default no gate reads it**: its
  absence means "not sealed", not a failed gate. A suite may opt in to
  requiring it for `verified/` — see
  [Sealing the verified stage](#sealing-the-verified-stage-post-quantum).
- Stage signatures and section signatures do not by themselves establish Git
  retention, a source repository or commit, a clean working tree, dependency
  or evaluator identity, CI or release approval, or crash durability. A system
  that consumes einmo's evidence states and enforces its own policy for those.

### `einmo generate` writes what the output gate compares

`einmo generate <suite> --command …` evaluates the whole suite in one run,
the same way `einmo verify --level output` regenerates it, so a dependent
case (`name++variant`) gets its `DIFF` section against its reference's
output from that run. `--filter` evaluates the matching inputs one at a
time instead and cannot produce a `DIFF`: use it to look at a case, not to
produce artifacts you will promote.

### Einmo does not write outside the suite

A suite is a directory someone else may have prepared. Git can carry a
symbolic link, so a branch could place one where an artifact belongs —
`verified/case.einmo` pointing at a file in your home directory. Einmo
refuses to write an artifact, or a stage's seal, through a symbolic link
anywhere below a stage directory, and stops with an error naming the link.
It writes each artifact to a temporary file and renames it into place, so a
reader never sees a half-written one.

A stage directory may itself be a link (pointing `generated/` at a scratch
disk, say): that is your arrangement, not the suite's. Einmo still *reads*
through links; what it reads must verify like anything else.

### An artifact filed under another case's name

Every artifact carries the name of its case in its signed metadata (`test:`).
A gate fails with `filed-under-another-name` when an artifact sits at one
case's path but was signed as another. Without this, copying a reviewed
case's artifact over an unreviewed one in every stage would pass: each pair
of stages still matches, and every signature is genuine — for the other
case.

### `[suite] name` — naming the suite its artifacts are signed for

```toml
[suite]
name = "acme/parser"
```

Every artifact carries a suite name in its signed metadata (`suite:`).
Unless you set one, that name is however the suite directory was spelled on
the command line that generated it — `.` on one run, `tests/suite` on
another — so no gate can hold an artifact to it, and a case reviewed in one
suite passes the gates of any other suite that has a case of the same name.

With `name` set, `einmo generate` signs that name, and every gate fails with
`signed-for-another-suite` on an artifact signed for a different one. To
name a suite that already has reviewed artifacts, use the name they already
carry (`einmo show <file>` prints it), or regenerate and re-review.

The name is a setting in a file in the repository. It stops artifacts being
brought in from elsewhere; it does not stop someone who can edit
`einmo.toml` from renaming the suite to match them.

### Unsigned text after the signatures

A flagged artifact ends with an advisory block (`# flagged: …`) that no
signature covers — it is a note, written into a `flagged/` sink. Because it
is unsigned, the same text can be appended to any artifact without breaking
a signature. So:

- a gate fails with `unsigned-text-in-stage` when an artifact in a stage's
  ordinary flow (not its `flagged/` sink) carries one;
- `einmo show` labels the block `UNSIGNED`;
- promotion never carries the block into the destination.

### An artifact must be signed at the stage it sits in

Promotion is the only way an artifact reaches a stage, and it leaves that
stage's stamp. Three things follow, and einmo enforces each:

- **A file no stamp signs is not a signed file.** With every stamp line cut
  off — or with only the `compiled` and `configured` stamps, which sign keys
  and no content — `einmo show`, `body`, `verify` and every gate refuse it:
  `no stamp signs this file's content: it is unsigned`.
- **A gate fails an artifact that carries no stamp of its own stage**
  (`missing-stage-stamp`). Copying `output/a.einmo` into `checked/` gives two
  stages that match, every signature genuine, and nobody having signed at
  `checked`.
- **Listings say so.** `einmo list` and the review worklist show
  `NOT-SIGNED-HERE` for that stage, not `ok`.
- **Promotion refuses such a source** and signs nothing: a reviewer's
  `verified` signature is never the first signature after `output`.

Cutting a file short elsewhere either breaks verification or yields exactly
the file as it stood before a later signature — an earlier, honestly signed
state, which the second rule then catches if it sits in a later stage.

What the signatures do **not** cover is one thing, tested byte by byte: the
last stamp's own stage name, time and producer. That is the gap `EIMP-91`
closes; until then, configure `reviewer_key_prefix` so a reviewer's key is
only accepted where it belongs.

### The directory name `flagged` is reserved

Every stage keeps its flagged artifacts in `<stage>/flagged/`. An input
directory `input/flagged/` would put its cases' artifacts in that same
place, where they read as flags nobody raised. `generate`, `promote` and
the gates refuse a suite that has one and say to rename it. (The name
follows the configured flagged-directory name.)

### What a case may be named

A case is named by its input file's path below `input/`. Spaces, Unicode,
a leading dash and punctuation are all fine. A name may not contain a
control character — a newline, tab or carriage return — because the name is
written on one line of the artifact's signed metadata; einmo stops and
names the file. Nor may it be absolute or contain a `..` component.

On Linux and macOS a name may not contain a backslash either. It is a
legal file-name character there, but einmo writes a case's name with `/`
so that it means the same case on Windows; the file would be generated
under one name and looked for under another.

An input may itself be called `y.einmo`. On the command line a name ending
in `.einmo` is read first as an artifact's file name (`a.txt.einmo` is the
case `a.txt`); if there is no such case, the name as given is the case.
When both exist the artifact reading is taken and einmo says so, and the
other case is named with the suffix doubled (`a.txt.einmo.einmo`).

### A setting einmo does not know is an error

`einmo.toml` has two sections, `[signing]` and `[suite]`. A section or key
einmo does not know — `reviewer_key_prefx`, `[sigining]`, or
`reviewer_key_prefix` written above any section — stops every gate and every
signing command, naming it and the setting it was probably meant to be.
Ignored, a misspelt restriction would simply not apply, and the gate would
pass without it.

### Signing for `verified` says first what it will sign

Before any passphrase is asked for, `einmo promote checked to verified`
prints what the signature will cover:

```text
einmo: about to sign 2 case(s) for verified in . — 1 new, 1 replacing a different verified result, 0 already verified with the same content:
  a.txt  (REPLACES a different verified result)
  b.txt  (new)
```

The first 20 cases are listed. A case whose result records an evaluator
error (`input-error`, `output-error`) is named again in a second list: such
a result can be exactly what is meant to be verified, but nobody should
sign one unknowingly. The same information is available to a program as
`EinmoSuite::promotion_preview`, which signs nothing.

In a review session the plan carries the same list as `evaluator_errors`
(`EinmoReview::error_promotions`), and the review page shows it.

What is signed is what was listed. If any listed file changes while the
passphrase is being typed — or a case appears or goes — nothing is signed
and the cases are named.

`promote`, `flag` and `retract` also print a note when a review session is
live on the suite they are about to change.

### What a reviewer is shown cannot drive the terminal

A result is reviewed by reading it. `einmo compare --diff`, `einmo show`
and `einmo body` (when writing to a terminal) show any character a terminal
would act on instead of sending it: an escape sequence appears as `␛[2K`, a
carriage return as `␍`, a right-to-left override or zero-width character as
`\u{202e}`, a no-break space as `\u{a0}`. Case names in `einmo list` are
shown the same way. This cannot catch everything: a combining mark, a
look-alike letter from another script, or an accented letter composed two
different ways still looks the same on screen — `einmo compare` is what
tells such results apart. Otherwise a result could erase and rewrite its own line on
screen, and the reviewer would approve text that was never signed.
`einmo body` piped to a program or a file writes the bytes exactly as
signed.

The browser review page does the same for the bodies and diffs it shows.

**Opening the page in a browser.** Start the server with a TCP listener
and a token; it prints the address to open:

```text
$ einmo-review-server serve --tcp 127.0.0.1:38471 --token <token> <suite>
einmo-review-server: open http://127.0.0.1:38471/review/<session>#token=<token>
```

The token rides in the address's fragment, which a browser does not send to
the server; the page takes it from there, removes it from the address bar,
keeps it for that tab only, and sends it with every request. The page
itself is the one thing served without the token — it is fixed text and
holds nothing of the suite — and without a token it says what is missing.
Keys: `c` checked, `v` verified, `f` flag, `u` undo, `d` diff, `p` plan,
arrows or `j` to move, `Esc` to close the plan. None of them executes
anything; kick, which removes an artifact at once, is a button only.

The diff view (`d`) answers what a promotion asks: the checked pane shows
what promoting `output` would change there, the verified pane what
promoting `checked` would change — `-` is what stands at the stage now, `+`
what would replace it — and a stage that already reads the same says so.

Above each stage's body the page says what a person about to sign needs
to know: whether the evaluator failed (`!! EVALUATOR ERROR`), which
checkout produced the result and whether it had uncommitted changes, and
who signed the case into each stage — a key's first eight digits, or **the
computer key (anyone can sign with it)**. The vim client prints the same
lines, `einmo show` marks the computer key in its stamp list, and the
server's body answer carries it all as `provenance`.

The plan, shown before anything is executed, says for each promotion what
it does to its destination: `(new)`, `(same content is already there: adds
a signature)`, or **REPLACES what is at checked now** — the same rule, and
the same words, as the command line's preview before a `verified`
signature. The server's plan carries it as `effects`.

A case with a flag standing on it is marked `flagged` in the page's list,
and what the flag says is shown above the case. `einmo list` and the vim
client show the same:

```text
a.txt.einmo	incomplete	generated:ok output:ok checked:— verified:—
	FLAGGED from checked (unsigned note): the total is wrong 2026-12-28T22:19:06.000000000Z
```

The note is whatever was last written into the flagged file. It is
unsigned — a message to act on, not evidence of who wrote it — and is shown
with every invisible or terminal-driving character made visible.
`list --json` carries it as `"flags":[{"stage":…,"notes":[…]}]`; the
library has it as `raised_flags`.

The same review can be re-run in a real headless browser with
`scripts/review_page_browser_check.js` (needs `playwright-core`, which is
not a dependency of this repository).

The page's own script can be run against a live server without a browser:
`node scripts/review_page_check.js src/dhtml/review.html <socket> <session>`
opens every case, decides, shows the plan and executes it, and fails if the
page reports an error or cannot show a case. It checks the page's logic and
requests, not its layout or keyboard handling.

### The path must be a suite

Every command that takes a suite directory refuses a path that does not
exist, is a file, or has neither `input/` nor a stage directory. Given a
directory inside a suite — `output/`, say — it names the suite to give
instead.
The review server refuses the same paths, and a program can ask with
`TestConfig::ensure_is_suite`.

### Naming a case that is not at the stage

`promote`, `flag`, `retract` and `compare` accept case names. A name with
no artifact at the stage the command acts on is an error — einmo names the
case and the stage, says if it is in that stage's `flagged/`, and does
nothing to the other cases named beside it. Without names, a batch that
finds nothing still succeeds with `0 file(s)`.

### A stamp's name and what it signs

A stage stamp (`stage:output`, `stage:checked`, `stage:verified`, …) signs
the bytes before it; only `compiled` and `configured` sign a public key. A
stamp line that crosses the two is refused when the artifact is read, so a
line named `stage:verified` cannot carry a signature that covers no content.

A stamp line must also be exactly what einmo writes for that stamp. A later
signature covers an earlier stamp line in that form only, so a line with an
extra field (say `"note":"signed by Alice"`), other spacing or field order,
or an escaped character is refused when the artifact is read: otherwise it
would hold text that looks signed and is not.

The same holds for the whole file. An artifact is accepted only if it is,
byte for byte, what einmo writes for what it read from it; the one
tolerance is a single newline after the last stamp line. A metadata line
einmo does not know, a blank line between stamps, or space after a stamp
line is refused (`not written as einmo writes it`, with the line number):
such bytes would sit in a signed file and be shown by no command.

A stamp's `timestamp` and `produced_by` say when and by what it was made.
In this format the stamp does not sign them (only a later stamp covers
them), so they are a statement, not evidence, and they are shown beside the
signer's key. They must have the shape einmo writes: the timestamp exactly
`YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ`, and `produced_by` one line of printable
ASCII of at most 200 characters. Anything else is refused when the artifact
is read, so neither can carry a line break, an escape sequence, or a
made-up signer line onto a reviewer's screen.

### What promotion refuses to sign

`einmo promote` reads every artifact it is about to sign **before signing
any**, and stops — having signed nothing — if one of them does not verify,
was signed as a different case, or (with `[suite] name` set) was signed for
a different suite. The error names the case. A batch that fails leaves the
destination stage as it was.

### An artifact written by a newer einmo

The first line of every artifact declares its format version (`#einmo 1 …`).
When einmo meets a version higher than it reads, it refuses the artifact —
it cannot vouch for what it cannot read, so the gate fails — but it says
*newer*, never *tampered*:

```text
[checked] checked/case.einmo: written in format version 2, newer than this
einmo reads (version 1) — it cannot be checked by this build
    → upgrade einmo, then run this gate again. Do NOT regenerate or re-promote
```

The same holds for a seal: a `.section.sig` made under a signature
algorithm this einmo does not know is reported as such, with the advice not
to re-seal over it.

`einmo list` shows the stage as `NEWER-FORMAT`. This matters for any future
change of signature algorithm: a team upgrades its einmo binaries one machine
at a time, and an older binary must never advise replacing an artifact that a
newer one signed. Only the header's number is read to decide this; a damaged
artifact, or one claiming an older or unparseable version, is reported as
before.

### A post-quantum stamp (`einmo restamp`)

> **The maintainer accepted this stamp format, as built, on 2026-12-30**;
> it implements part of `EIMP-91`, whose other parts are still a draft.
> An einmo from before it (0.0.6 and earlier; this is 0.0.7) refuses a file that carries
> the new stamp, so everyone who reads a suite must have this version
> before anyone restamps it. Nothing makes such a stamp unless asked.

A version-1 stamp is an Ed25519 signature over the bytes before it. It is
not post-quantum, and it does not sign its own name: a `stage:checked`
stamp re-labelled `stage:verified` still verifies.

`einmo restamp <suite> <stage>` adds, beside each stamp your passphrase
already made at that stage, a second stamp of the same stage from the same
passphrase:

```bash
einmo restamp my_suite checked --interactive
einmo restamp my_suite verified --interactive   # the reviewer, as always
```

The new stamp is made under the suite
`mldsa65-ed25519-sha512-argon2id-v1`: ML-DSA-65 (FIPS 204) together with
Ed25519, combined as RFC 10073 specifies (`id-MLDSA65-Ed25519-SHA512`).
It verifies only if both signatures do. What it signs is its own claim —
the suite, the stage name, the time, the producing einmo, the signer's
public key and a digest of every byte before it — so changing any of
those, the stage name included, breaks it.

`einmo promote … --post-quantum` does both at once: it promotes, then adds
the post-quantum stamp from the same passphrase entry. To have every
promotion in a suite do so — from the command line and from a review
session (the browser page or the vim client) — set it once:

```toml
[signing]
also_stamp_suite = "mldsa65-ed25519-sha512-argon2id-v1"
```

- Nothing is removed or rewritten: the file as it was is a prefix of the
  file as it is.
- You may re-attest only what you attested. Artifacts with no stamp of
  that stage from your passphrase's key are left alone and listed.
- Running it again adds nothing.
- The empty passphrase is the computer key under this suite too.
- `einmo show` prints `suite=…` on such a stamp, and `einmo census` counts
  stamps per suite and says which suites are post-quantum.
- Each such stamp adds about 9 kB to the artifact.

**Requiring it.** The reviewer's post-quantum key is a different key, and
it has a different kind of name. A version-1 key is named by its own 64
hex characters. A post-quantum key is named by the **SHA-256 of the whole
key** — never by its leading characters, which whoever makes such a key
can choose. `einmo restamp … --json` and `einmo census --json` print the
name as `signer`, and `einmo show --full-keys` as `signer=`.

`reviewer_key_prefix` may hold one name or a list of the same person's
names:

```toml
[signing]
reviewer_key_prefix = [
  "a1b2c3f606f19132f950c9aab64407f7fc1ebc706ecf5ec4cfd8c04ec357a7d2",  # their version-1 key
  "5d0c3e9a4b7f21886c1d0e2f3a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d",  # their post-quantum name
]
```

A stamp from either counts as the reviewer's, so the same `einmo.toml`
serves before, during and after the move; which stamps count at all is
`minimum_suite`'s to say, below. Name only the post-quantum key and the
verified gate passes only on artifacts that carry that attestation: one
with only the version-1 stamp fails as `missing-expected-reviewer` until
it is restamped. Nothing in a file links the two names; the link is the
reviewer's passphrase, and the list in `einmo.toml` is someone's statement
that they are one person.

**Requiring it everywhere: `[crypto] minimum_suite`.**

```toml
[crypto]
minimum_suite = "mldsa65-ed25519-sha512-argon2id-v1"
```

With it set, each gate fails on an artifact whose only stamps of its own
stage are under an older suite, names the file, and says who must act
(`einmo restamp`). A stamp under an older suite also stops counting as the
reviewer's or a listed checker's, whatever key it is from. `generated/` is
exempt: it is the work file. A suite name einmo does not know is a
configuration error, and a suite's own `einmo.toml` can ask for a newer
minimum than the file above it, never an older one.

Moving a repository over, from the bottom up:

1. `einmo census <suite>` — once any post-quantum stamp exists it lists,
   per stage, the artifacts "with no post-quantum stamp of this stage".
2. Whoever signed each stage runs `einmo restamp <suite> <stage>` with
   their own passphrase: `output` (usually the computer key), then
   `checked`, then the reviewer at `verified`. Nobody can do it for them.
3. Add the reviewer's post-quantum name to `reviewer_key_prefix`, then set
   `minimum_suite`.

A gate reports problems in both stages of the link it checks, so
`--level checked` stays red until `output` has been brought forward too.

What it does **not** do: until `minimum_suite` is set, a post-quantum
stamp protects nothing — remove it and a valid version-1 file is left,
and no gate notices. No gate requires a post-quantum stamp unless
`minimum_suite` is set or the reviewer is named only that way; new
promotions still make version-1 stamps as well; and those are as
forgeable as before by anyone who can break Ed25519. `restamp` repeats
whatever stamp of that stage your key made, and a version-1 stamp does
not sign its stage name, so at `verified` it lists what it will sign
first: read that list. The choices
made in the prototype are listed for review in
`docs/eimp/EIMP-91.workfile.gate-evidence.md`.

### Sealing the verified stage (post-quantum)

Every per-artifact stamp is an Ed25519 signature, which a sufficiently
capable quantum computer could forge. Einmo also has a hash-based,
post-quantum signature — SLH-DSA-SHA2-256s, standardized as FIPS 205 — and a
suite can require it over the whole verified stage:

```bash
einmo seal my_suite verified --interactive     # after every reviewer has signed
```

```toml
[signing]
# the full key, as printed by `einmo seal`
section_signer_prefix = "70bb628409c78ff6c21a7ccdcc855b541ded35854c76b386553d9940194283a70eb24b77f60acfc89770ac11660894b0cc57edf759b35e762bcfe5272fca3a6d"
```

It must be the **whole** key, all 128 characters. The first half of an
SLH-DSA public key is a seed that whoever makes a key chooses, so anyone
can make a working seal key that begins with someone else's first half; a
shorter value fails the gate as a weak key prefix.

With `section_signer_prefix` set (or `TestConfig::with_required_section_signer`),
`einmo verify --level verified` also fails unless `verified/` carries a seal
that verifies against the stage **exactly as it stands**, made by a key with
that prefix, where that key is not one anyone can derive (the empty
passphrase, or a passphrase stored in `einmo.toml`).

- **What it adds.** The seal covers every byte of every verified artifact,
  stamps included, and which artifacts are present. Altering, adding,
  removing, or forging a verified artifact then means forging SLH-DSA, not
  Ed25519.
- **Seal last.** Any later change to `verified/` breaks the seal — including
  an honest co-signature. The gate says so, and the sealer seals again.
- **What it does not establish.** It identifies a key, not a person. It is
  one signature by whoever sealed the stage, not each reviewer's individual
  attestation: a reviewer's own stamp is still Ed25519. It covers `verified/`
  only, and no gate outcome.
- **Cost.** One file of about 40 KB per sealed stage, and a few seconds to
  sign.

Unset, nothing changes: seals are ignored by every gate, as before. Per-stamp
post-quantum signatures are a separate, larger proposal (`docs/eimp/EIMP-91.md`).

### Generate passes when your code ran

```bash
einmo generate my_suite --command ./my-evaluator
```

Generation runs your evaluator over every input and writes the results to
`generated/`. It passes when:

- every input's evaluator returned **without an error**, and
- every file einmo wrote is a valid `.einmo` that **verifies against its own
  signatures**.

That is all. **Generation compares against nothing.** If what it produced
differs from your committed `output/`, that is *not* a generation failure — it
is the normal result of changing your code, and deciding what to do about it
belongs to the next gate.

`generated/` is gitignored. Generating never touches your committed baseline,
which is what makes it safe to run any time you want to look at fresh results.

### Output passes when the code still produces your baseline

```bash
einmo verify my_suite --level output --command ./my-evaluator
```

This is the only gate that runs your code — so it needs to be told how. It
generates first, then compares, and **refuses to run without `--command`**:
grading whatever happens to be sitting in `generated/` would let a leftover
from an earlier run pass the gate while asserting nothing about your code.
The other two levels neither need it nor accept it.
It passes when **all** of the following hold:

1. **Generation passed** — everything above is true.

2. **The two stages line up.** Every case in `generated/` has a counterpart in
   `output/`, and every case in `output/` has one in `generated/`. Neither side
   holds a case the other lacks.

3. **Every signature on both sides verifies.** Each artifact carries a chain of
   signatures, and all of them are checked:

   | Signature | What it attests |
   |---|---|
   | `compiled` | a record of the einmo build that produced this artifact. Its key is built into einmo and is public, so it identifies nothing; a gate does not require this stamp |
   | `configured` | a record of the key the first stage stamp was made with. Not required by a gate either |
   | `stage:generated` | this content came out of a generation run |
   | `stage:output` | someone accepted it as the baseline |

   The stage stamps are the evidence: who accepted, checked or attested
   the content. `einmo show <file>` lists them with the first 8 characters
   of each key; to confirm *who* signed, compare the whole key with
   `einmo show <file> --full-keys`.

   A file whose signature does not check out is **refused, not compared**.
   Einmo will never tell you "these match" about bytes it could not verify.

   The two sides carry different stage stamps, and that is expected: the
   `generated/` artifact has `stage:generated`, and its `output/` counterpart
   has `stage:output` appended on promotion. A baseline promoted before
   `generated/` existed carries only `stage:output` — no `stage:generated` —
   and passes exactly the same. **Einmo does not require a stamp to prove
   where a baseline came from; the gate passing is the proof.**

4. **Every compared section is byte-identical.** The sections compared are:

   - `INPUT` — the source that was evaluated
   - `OUTPUT`, or `OUTPUT[0]`, `OUTPUT[1]`, … when a case produces several
   - `DIFF` — on cases that reference another case
   - `COMMENTS` — only if your suite is configured to require it

   A section of one of these names that either stage holds and the other
   lacks is a difference: a second output or a `DIFF` that the code no
   longer produces fails the gate, whichever side still has it.

   At `--level output` the gate also fails, whatever the comparison says,
   if its own run of the code fell short — the suite's time limit stopped
   it before every case, or a case was not generated (a crash marker from
   an earlier run stood in the way). `generated/` then still holds an
   earlier run's results for those cases; they may match the baseline
   exactly and say nothing about the code as it is now. The gate prints
   `output gate: FAILED: the code was not run for every case`, and
   `--json` lists the reasons under `not_regenerated`.

5. **Nothing is orphaned.** No file sits in `output/` whose `input/` file you
   deleted.

#### What is deliberately not compared

Two artifacts can match while differing in bytes, and this is intentional:

- **The `STAMPS` section itself.** The `output/` side legitimately carries a
  `stage:output` signature its `generated/` twin does not — that is what
  promotion *is*. Comparing signature blocks would make every promotion look
  like a change.
- **The metadata header** — the suite path, the producing commit, the einmo
  binary's hash, and the timestamp of the run.

So **two runs an hour apart produce different timestamps and still match.**
Einmo compares what your code produced, not when it produced it. This is the
single most common surprise, and it is the point: a baseline that churned on
every run would be worthless as a baseline.

### Checked passes when your baseline is what was reviewed

```bash
einmo verify my_suite --level checked
```

The same conjunction, one link along: `output/` ↔ `checked/`. The two stages
must line up, every signature on both sides must verify (now including
`stage:checked`), every compared section must be byte-identical, and nothing in
`checked/` may be orphaned. The same exclusions apply — stamps and metadata are
not compared.

**This gate runs nothing.** No evaluator, no build of the system under test, no
runner command at all. It reads two directories.

It also **does not re-check** the generated↔output link. That is the output
gate's job, and duplicating it here would only tell you twice about the same
failure.

### Verified passes when a reviewer attested

```bash
einmo verify my_suite --level verified
```

Again the same conjunction, for `checked/` ↔ `verified/`, with signatures now
including `stage:verified`. It runs nothing and writes nothing.

It adds three checks about **who** signed, not just whether the signature is
valid. They apply to every `stage:verified` stamp on every artifact, in any
order — co-signatures accumulate, and one bad stamp is not hidden by a good
one:

- There must **be** a `stage:verified` stamp. A file placed in `verified/`
  without one fails.
- **None** of them may be the well-known empty-passphrase key.
- **None** of them may be any other key einmo can show to be public: one
  whose passphrase is written in an `einmo.toml` that applies to the suite
  (under any stage), or the stock build key. A reviewer co-signing beside
  such a stamp does not cancel it.
- If you configured a reviewer key (`with_reviewer_key_prefix`), **at least
  one** must match it. A perfectly valid signature from the wrong key fails.

The second check exists because an automated agent that pipes an empty
passphrase produces a predictable, well-known key. Einmo derives that key
itself and looks for it, so an agent cannot quietly stand in for the reviewer
whose attestation the verified stage exists to record. The third is the same
reasoning one step on: a passphrase committed in a config file is available
to everyone who can read the repository, so the key it derives says nothing
about who signed. Einmo can only detect the passphrases it can see — one
shared by other means (a chat message, a wiki page) derives a key einmo
cannot tell from a private one. What the gate does and
does not establish about that reviewer is stated in
[Current integrity claims and boundaries](#current-integrity-claims-and-boundaries).

### When a gate goes red

| Red gate | What it means | What to do |
|---|---|---|
| generate | your evaluator errored, or produced an unsound artifact | fix the runner — nothing downstream can be trusted yet |
| `--level output` | your code no longer produces the committed baseline | either fix the code, or accept the new results: `einmo promote generated to output my_suite` |
| `--level checked` | the baseline moved past what was reviewed | review the difference, then `einmo promote output to checked my_suite` |
| `--level verified` | the reviewed content moved past what was attested, or the wrong key signed | `einmo promote checked to verified my_suite --interactive` |

The two promotions are **not** the same kind of act, and the difference
matters:

- `promote generated to output` is a **weak** claim: the run completed and the
  output looks reasonable. A sanity check — explicitly *not* a semantic or
  stylistic review.
- `promote output to checked` is the **real review**: the results are correct
  against the specification, justified statement by statement.

Retraction runs the chain backwards. You cannot retract from `generated/` — it
is rebuilt every run. Retracting from `output/`, `checked/`, or `verified/`
removes that artifact and cascades forward, so withdrawing a baseline you no
longer trust also withdraws everything promoted from it.

### Looking at results without committing anything

Because `generated/` holds ordinary signed `.einmo` files, every tool works on
it:

```bash
einmo generate my_suite --command ./my-evaluator   # produce fresh results
einmo compare generated output my_suite --root-cause   # what changed, and why
einmo show   generated/my_case.foo.einmo           # summary + signature chain
einmo body   generated/my_case.foo.einmo           # the signed sections
```

None of that touches your committed baseline. Generate, read, decide, and only
then promote.

## Using einmo in a Rust project

This is the main way einmo is used: as a `cargo test` that snapshots your
crate's behavior over a corpus of inputs.

### Lay out the suite

```
tests/my_suite/
├── input/          # your corpus — one file per case, any extension
├── generated/      # einmo writes here.  GITIGNORE THIS.
├── output/         # the accepted baseline        ] committed
├── checked/        # the reviewed baseline        ] committed
└── verified/       # the attested baseline        ] committed
```

```gitignore
# .gitignore
generated/
```

`input/` is the corpus. The three committed stages are the record of what your
code did to it and who vouched for that. `generated/` is scratch — einmo
rewrites it on every run, which is exactly why it must not be committed.

### Write the test

<!-- compile-checked: quickstart -->
```rust
use einmo::{
    EinmoTestRunner, Evaluator, FailurePolicy, TestConfig, ValidationLevel,
    check_suite_integrity,
};

struct MyEvaluator;

impl Evaluator for MyEvaluator {
    fn evaluate(&self, source: &str) -> Result<Vec<String>, String> {
        // Whatever your crate does to an input. Return one string per
        // OUTPUT section; `Err` means "could not accept this input".
        Ok(vec![my_crate::render(source)])
    }
}

#[test]
fn snapshots_match_the_reviewed_baseline() {
    let config = TestConfig::new("tests/my_suite", ValidationLevel::Output);

    // 1. Generate. Runs your code over every file in input/ and writes
    //    generated/. It never touches a committed stage.
    let results = EinmoTestRunner::new(config.clone())
        .evaluate_all(&MyEvaluator)
        .unwrap();
    assert!(
        results
            .files
            .iter()
            .all(|f| f.written_and_verified || f.ignored),
        "an input failed to evaluate: {:?}",
        results.files
    );

    // 2. Gate. The levels do NOT escalate — each checks exactly one link —
    //    so assert the ones you want. These two say: the code still produces
    //    the accepted baseline, and that baseline is still what was reviewed.
    for level in [ValidationLevel::Output, ValidationLevel::Checked] {
        let integrity = check_suite_integrity(
            &config.clone().with_validation_level(level),
            FailurePolicy::FailAtEnd,
        )
        .unwrap();
        assert!(integrity.is_clean(), "{level} gate:\n{}", integrity.report());
    }
}
```

Add `ValidationLevel::Verified` to that list once your suite has attested
artifacts. Until then, leave it out — an empty `verified/` means "not signed
yet", and asserting it would fail an honest suite for a thing nobody has
claimed.

### Running it yourself

```bash
cargo test snapshots_match_the_reviewed_baseline
```

Green means: everything ran, your code produces the committed baseline, and
that baseline is what was reviewed.

### When it goes red

A red output gate names the case and the section that moved. Your code
changed what it produces — the question is whether that was intended.

```bash
# See exactly what changed. Nothing is modified by looking.
einmo compare generated output tests/my_suite --root-cause

# Read one case in full.
einmo show tests/my_suite/generated/some_case.txt.einmo
einmo body tests/my_suite/generated/some_case.txt.einmo
```

`generated/` already holds the new results — `cargo test` put them there — so
there is nothing to re-run and nothing committed has moved. Then decide:

- **The change is a bug** → fix your code and re-run the test.
- **The change is correct** → accept it as the new baseline:

  ```bash
  einmo promote generated to output tests/my_suite
  ```

  This is a **weak** claim on purpose: *it ran, and the output looks
  reasonable.* It is not a review.

- **Then review it properly**, case by case, and record that:

  ```bash
  einmo promote output to checked tests/my_suite
  ```

  This is the real review: *the results are correct against the
  specification.* Commit `output/` and `checked/` together with the code
  change that caused them.

### In CI

CI runs the same `cargo test` — no einmo-specific step, no special
configuration:

```yaml
- run: cargo test
```

Two things worth knowing:

**CI must never promote.** Promotion is a judgment; a machine that promotes
automatically converts a red gate into a rubber stamp and the whole chain
stops meaning anything. If CI is red, a human or agent looks, decides, and
promotes locally.

**Two of the three gates need no build at all.** `checked` and `verified`
compare committed directories and run nothing, so a release job can verify
that a signed artifact matches its reviewed baseline with only the files and
the public keys:

```bash
einmo verify tests/my_suite --level checked
einmo verify tests/my_suite --level verified
```

That is why the levels stopped escalating: each gate is separately runnable
and separately reportable, and a red one names the link that broke rather
than saying "something in the chain."

## Testing any program from the command line

Einmo does not need to be embedded in a Rust crate. `--command` is the entire
interface to the system under test: einmo runs it once per input file, feeds
the file's contents on **stdin**, and records **stdout** as the OUTPUT
section. A non-zero exit is recorded in that case's artifact as an
`input-error`, with stderr as the detail; `einmo generate` marks such a case
`!` instead of `✓` and counts it in its last line. The artifact is still
written — an error can be the behaviour you mean to baseline.

When a per-case time limit is set (`[suite] duration_limit`, or
`EINMO_DURATION_LIMIT`), a `--command` evaluator that reaches it is stopped,
together with anything it started, and the case is recorded as having
exceeded the limit. An evaluator written in Rust against the `Evaluator`
trait runs inside einmo and cannot be interrupted: there the limit only
labels a case after it returns.

Such an evaluator runs in a process group of its own, which Ctrl-C at the
terminal does not reach. einmo answers for it: interrupted, or asked to
terminate, it stops every evaluator it has running and exits with the
status a shell reports for that signal (130, 143).

einmo records text. Output that is not valid UTF-8 is recorded as an error
for that case, naming the offset of the first bad byte; einmo never replaces
bytes to make output readable, because it would then sign something the
program did not write.

```bash
mkdir -p demo/input
echo '2 + 3 * 4' > demo/input/arith.txt

einmo generate demo --command 'python3 -c "import sys; print(eval(sys.stdin.read()))"'
```

```
  ✓ arith.txt.einmo
generated 1 file(s), 0 failure(s)
```

`demo/generated/arith.txt.einmo` now records `2 + 3 * 4` as INPUT and `14` as
OUTPUT, signed. The rest of the loop is identical to the Rust one:

```bash
einmo compare generated output demo --root-cause      # what changed
einmo promote generated to output demo                # accept the baseline
einmo promote output to checked  demo                 # record the review

einmo verify demo --level output --command 'python3 -c "..."'   # gate: runs the code
einmo verify demo --level checked                                # gate: pure comparison
```

`--level output` requires `--command`, because it is the one gate that asserts
something about your *code* rather than about two committed directories — so
it has to run the code. Without it, einmo would grade whatever happened to be
left in `generated/` from an earlier run, which compares clean against the
baseline it was promoted to. The gate would go green while asserting nothing,
so einmo refuses instead.

The evaluator can be anything `sh -c` will run: an interpreter, a compiled
binary, a linter, a formatter, a shell pipeline.

## The `.einmo` File Format

A `.einmo` file is a header line, followed by sections separated by a
configurable separator, ending with the JSON STAMPS section and an optional
unsigned advisory line:

```
#einmo 1 encoding=utf-8 separator=①\n
test: <test-name>
suite: <suite-name>
producer: <git-sha>
producer-diff: <sha256-of-git-diff-or-omitted>
generated: <ISO8601>
status: normal
status-detail: 
sections: INPUT, OUTPUT, COMMENTS, STAMPS
①
<input content>
①
<output content>
①
<comments content>
①
<stamps JSON lines>
# flagged: <reason> <timestamp>   (optional, unsigned advisory)
```

**Header line**: declares the format version (`1`), the encoding (`utf-8`),
and the escaped separator string.

**Metadata section**: fixed key/value lines in a byte-stable order (`test`,
`suite`, `producer`, optional `producer-diff`, `generated`, `status`,
`status-detail`, optional `reference`, `sections`). The order never changes,
so signatures cover a stable byte sequence.

**Body sections**: separated by the configurable separator. Default is `①\n`
(U+2460 followed by LF). Foolish suites use `!!\n` (a Foolish line comment
followed by LF). The `sections:` metadata field declares the ordered list of
section names, and the number of declared body sections must match what
appears on disk.

**STAMPS section**: JSON-lines, one stamp object per line. Each stamp records
its role key, hex pubkey, what it signs, the base64 signature, producer
provenance, and a timestamp.

**Advisory line**: an optional `# flagged: <reason> <timestamp>` line may
appear after STAMPS. It is stripped before verification and is not part of
the signed bytes, so flagging a file does not invalidate its stamp chain.

**Separator collision rule**: serialization refuses if any section body or
the metadata contains the configured separator. This keeps parsing byte-exact
and unambiguous. When it happens, configure a different separator via
`TestConfig::with_separator`.

## The Three-Role Key Model

Every `.einmo` file carries a chain of Ed25519 stamps built from three key
roles:

- **Compiled Key**: embedded in the binary at compile time. In the stock
  open-source build it is a deterministic, publicly-known keypair derived from
  a fixed seed passphrase. Its stamp *certifies* the Configured Key's public
  key.
- **Configured Key**: set at configuration time (defaults to the
  empty-passphrase key). Its stamp *certifies* the Stage Key's public key.
- **Stage Keys**: one per stage, resolved through the passphrase cascade.
  Each `stage:<name>` stamp signs **all file bytes before its own line**,
  forming an append-only integrity chain.

The two certification stamps sign only small, constant-size public keys.
Content integrity comes solely from the stage-key stamps, which cover every
prior byte. A promotion appends exactly one destination-stage stamp and never
touches existing stamps.

**Reviewer attestation**: the `verified` stage is deliberately
unconfigured by default (its passphrase is `None`), so the cascade falls
through to an interactive prompt. An AI that pipes `--passphrase ""` instead
gets the well-known computer key. Einmo detects this post-hoc: the promotion
report flags `non_human: true` whenever a `stage:verified` stamp is produced
by the empty-passphrase key, and the CLI prints a warning. The promotion is
not refused — the `--level verified` gate is what rejects it.

When a non-empty passphrase signs a promotion to `verified`, einmo also scores
it against the existing verified corpus: the passphrase must make the
compressed corpus larger, or the promotion is refused. This rejects a
passphrase that is already present in the reviewed material. It is not an
entropy estimate, an identity proof, or a test that the signer is human.

Keys are derived deterministically from a passphrase via Argon2id. The
Argon2id parameters are pinned constants (m=19456 KiB, t=2, p=1, matching the
OWASP Password Storage Cheat Sheet minimum baseline), not crate defaults. A
dependency bump cannot silently change key derivation. The salt is
domain-separated (`einmo:stamp-key:v1`) from any other derivation. Changing
these parameters invalidates every previously-derived keypair, so they must
not change without a corpus re-sign.

## Verify-on-Inspect

Every operation that reads a `.einmo` file verifies ALL stamps first. A
tampered file is refused, never operated on. The single filesystem-touching
entry point is `EinmoFile::from_file`, which reads bytes and passes them
through `verify_bytes`.

The verification path checks the **actual raw file bytes**, not a recomputed
canonical form. This matters because `parse()` normalizes metadata (it trims
whitespace after `key:`). If someone adds an extra space to a metadata value
on disk, the parsed form looks identical, but the raw bytes differ. The stage
stamps cover the raw bytes, so `verify_bytes` reconstructs the exact byte
range from the file and checks against that. Metadata whitespace tampering is
caught.

The pure verification functions (`verify_bytes`, `verify_all`) touch no
filesystem, no tty, and no Argon2. They only re-check Ed25519 signatures
already present in a parsed file. This makes them WASM-targetable.

Use `verify_bytes` to decide whether a file can be trusted: it checks the
bytes as they are on disk and refuses a file no stage stamp vouches for.
`verify_all` and `EinmoFile::chain_valid` check a file already parsed, in
the form einmo would write it; `verify_all` returns an empty list for a
file with no stamps, and `chain_valid` is `false` for one.

## Flagging

Flagging moves a file out of its stage's ordinary flow and into that SAME
stage's own nested `flagged/` sink -- from the output stage into
`output/flagged/`, from the checked stage into `checked/flagged/`, from the
verified stage into `verified/flagged/`. A flagged artifact's origin stage is
therefore always known just from which sink it's in; there is no single
top-level `flagged/` shared across stages. The move appends an unsigned
advisory line `# flagged: <reason> <timestamp>` after the STAMPS section. No
stamp is added -- flagging is not a promotion. The original file is removed
from its source stage (move semantics, not copy).

The advisory line is outside the signed bytes, so flagging does not
invalidate the existing stamp chain. A flagged file still verifies normally.

**Flagging the same path twice:** if `<stage>/flagged/<rel>` already exists
when a new flag operation targets the same relative path in that same stage,
the new file gets a timestamp suffix: `<stage>/flagged/<base>.<timestamp>.einmo`.
The previously flagged file is not overwritten -- both coexist, each with its
own advisory line recording when and why it was flagged. This preserves the
history of set-aside files.

**File names and options.** Options may come before or after the file
names (`einmo flag <suite> checked case.einmo --reason "why"`). A case may
be named by its input (`case.foo`, `input/case.foo`), by an artifact
(`case.foo.einmo`, `checked/case.foo.einmo`, `./checked/…`), or by an
absolute path to either. A name that is not a case of the suite — no input
and no artifact of that name — stops `flag`, `retract`, `promote`,
`compare` and `verify` with an error and nothing done.

**Resolving a flag.** A flagged artifact fails every gate until it is
removed — that is its whole job — and nothing removes it automatically:
re-promoting the case puts a fresh artifact back in the stage and leaves the
flagged copy where it is. `einmo show <stage>/flagged/<file>` prints the
reason. When it has been dealt with, delete the flagged file (for instance
`git rm`); it is a set-aside copy, and no stage's signatures depend on it.
There is no einmo command for this yet. `einmo verify --flag-is-not-failure`
keeps the warning but lets the gate pass.

## Development

For setup instructions, `just` recipes, the toolchain pin rationale, and
troubleshooting, see the **Developer Guide** section in
[`rust_instructions.md`](rust_instructions.md).

## Running specific tests

**The central reference for running ONE test or a SUBSET of tests** — the
fast-iteration loop while developing a feature. EIMP plan checkboxes link here
and name their tests; the command forms live ONLY in this section, so when the
tooling changes, this one section is what gets updated.

A subset run is a development-loop ANALYSIS tool — it never replaces the full
suite. At every sub-section and phase boundary, the canonical judgment is:

```bash
just                                     # fmt + lint + full suite (~1 min)
just test                                # all tests only
```

### Select by name filter

`just test <filter>` (and underlying `cargo nextest run`) selects tests by
name substring. nextest runs each test in its own process — no mutex-poison
cascade across tests (see `rust_instructions.md` §"Things that will bite you").

```bash
# One test (every test whose name contains "verify"):
just test verify

# Several filters in ONE invocation — a test matching ANY filter runs:
just test verify stamp roundtrip

# Exact test name (no substring matching):
just test -- --exact signature::stamp_chain::append_only_integrity

# Discover test names to filter on:
just test -- --list promotion
```

### Scoping by crate or module

einmo is a workspace with two crates (`einmo` and `zweimomo`). Scope to one
crate when you don't need the full workspace:

```bash
just test -p einmo verify                  # only einmo crate tests matching "verify"
just test -p zweimomo evaluator            # only zweimomo tests matching "evaluator"
```

### The end-to-end tests of the binary

`tests/cli.rs` runs the real `einmo` binary against scratch suites and checks
what each command prints and the code it exits with. Run only those with:

```bash
cargo nextest run -p einmo --test cli
```

A change to a command's output belongs there as well as in the unit tests:
before this file existed, a command replaced by "do nothing, exit 0" failed
no test.

### Combining filters with crate scope

```bash
# Batch — crate-scoped, several name filters (OR semantics):
just test -p einmo promote flag retract
```

Note: subset runs never replace the full suite. At sub-section and phase
boundaries, run `just` (the full gate) — not just the subset.

If a subset run reveals a failure, that is broken code — fix it; do not ignore
it because "the full suite might pass."

---

## The `Evaluator` Trait

```rust
pub trait Evaluator: Sync {
    fn evaluate(&self, source: &str) -> Result<Vec<String>, String>;
}
```

The trait is language-agnostic. Source text goes in, formatted output chunks
come out. Returning `Err(String)` signals the input could not be parsed or
accepted (recorded as `status: input-error`). A panic during `evaluate` is
caught by the suite and recorded as `status: output-error`. An expected error
*value* (a division-by-zero alarm, "infinite loop detected") is a normal `Ok`
output, marked `status: normal`.

The `Sync` bound lets `evaluate_all` share one evaluator across threads.
Adapters that wrap a `!Send` interpreter construct it *inside* `evaluate`,
per call. The reference implementations in zweimomo do exactly this:

- `UbcaEvaluatorAdapter` wraps the Foolish UBCa evaluator and formats each FIR
  via the humanizing sequencer.
- `RustPythonEvaluator` spins up a fresh sandboxed `rustpython-vm` interpreter
  (no stdlib) per call.
- `BoaEvaluator` spins up a fresh `boa_engine` context (no fs/network/Node
  APIs) per call.

Einmo never parses body content. It treats every section as opaque text, so
any language that can format its results as strings works as an evaluator.

## CLI

Einmo ships a single CLI app with two binary targets sharing the same parser:
`einmo` (canonical) and `cargo-einmo` (so `cargo einmo ...` also works).

| Subcommand | What it does |
|---|---|
| `einmo generate <work_dir> --command <evaluator>` | Run the evaluator over every input and write signed artifacts to `generated/`. Never writes `output/`. (Alias: `einmo evaluate`.) |
| `einmo promote <from> to <to> <work_dir>` | Append the destination stage's stamp to every matching file. (Flagging is `einmo flag`, not a promotion.) Legal promotions are exactly `generated to output`, `output to checked`, and `checked to verified`; stages cannot be skipped. |
| `einmo retract <work_dir> <stage>` | Withdraw artifacts from `output`, `checked`, or `verified`, cascading forward through everything promoted from them. `generated` is refused — it is rebuilt every run. |
| `einmo flag <work_dir> <stage>` | Move matching files into that stage's own nested `flagged/` sink with an unsigned advisory line. No stamp. |
| `einmo compare <a> <b> <work_dir>` | Per-section comparison of two stages over the mirrored tree. `--diff` shows what differs: a line diff of each differing section, stage A (`-`) against stage B (`+`), so `einmo compare output generated <suite> --diff` reads old-to-new. A difference only in trailing whitespace or line endings is announced, since the lines alone cannot show it. |
| `einmo what-if <work_dir> --command <evaluator> [--case <case> --input <file>]` | PROTOTYPE (`EIMP-22` §S.10; that EIMP is a draft). What would the results become? Runs one case on another input, or every case under another evaluator, in a directory outside the suite, and reports each case as same, moved or new against the furthest stage that holds it (`--against <stage>` to choose; `--diff` for the lines). A case the suite holds that the run produced nothing for is "gone". einmo only reads the suite — not its inputs, not `generated/`, not anything signed changes — and the evaluator is started in the copy, so what it writes by a relative path stays there. `--out` must be outside the suite wherever its directories really are. Exits 1 if a held file could not be read or the evaluator failed. What a finished run leaves (`results/`, `inputs-used/`) is not laid out as a suite; a run killed part-way may be. |
| `einmo seal <work_dir> <stage>` | Sign the whole stage, as it stands, with a post-quantum SLH-DSA (FIPS 205) key, writing `<stage>/.section.sig`. Any later change to the stage breaks the seal. The key comes through the same passphrase cascade as a promotion. See [Sealing the verified stage](#sealing-the-verified-stage-post-quantum). |
| `einmo census <work_dir>` | Read-only count of who signed each stage and under which signature suite: per stage, each signing key with a class — `anonymous` (a publicly known key, or one whose passphrase is stored in `einmo.toml`), `reviewer` (matches `reviewer_key_prefix`), or `unknown` (any other key; not evidence of a person). It reports and judges nothing; `--json` for tools. Use it before configuring a reviewer or tightening a gate. |
| `einmo list <work_dir>` | One line per case: `same` (present in every stage, identical), `incomplete` (the stages holding it agree, but some stage does not hold it yet — the normal state of a suite awaiting its next promotion), or `differ` (two stages hold different results). `--differing` shows everything that is not `same`; `--json` carries both `differing` and `state`. |
| `einmo verify <work_dir>` | Verify signature integrity across one stage (`--stage`) or all stages (`--all`), and judge the suite at `--level output\|checked\|verified`. `--level output` requires `--command`: it generates first, then compares. |
| `einmo confirm-signatures <path> <prefix>` | Report which files carry a stamp whose pubkey starts with the prefix. |
| `einmo show <file>` | Print an envelope's metadata and stamp chain summary. |
| `einmo self-check` | Compute the SHA-256 of the running binary (self-attestation). |

<!-- eimp41:legal-transitions generated>output,output>checked,checked>verified -->

The legal promotions are checked against the executable transition graph by a
test, so this list cannot drift from what `promote` enforces.

Most subcommands accept `--json` for machine-readable output (`body`,
`self-check` and `what-if` do not). `generate`, `list`, `promote`, `flag`
and `retract` accept `--filter <pattern>` to restrict the operation to
matching cases: a pattern with a `*` is a glob over the whole case name
(`sorting/*`, `*.tsv`); one without selects every case whose name contains
it. `compare` accepts `--root-cause`
to descend the differing subtree and report only the deepest differing
descendants, and `--require-match` to exit non-zero when anything differs, is
one-sided, or is tampered.

### Targeting specific files

Most of the time you want to act on the whole suite or a glob-filtered
subset. But sometimes you need to target one or two files precisely.
`promote`, `flag`, `compare`, and `verify` all accept **positional file
arguments** after `work_dir`:

```bash
# Promote just one file:
einmo promote output to checked suite_dir alarm_division_by_zero.foo.einmo

# Promote two files:
einmo promote output to checked suite_dir a.foo.einmo b.foo.einmo

# Use -- to separate flags from file names (when a file name starts with -):
einmo promote output to checked suite_dir -- -weird-name.einmo

# Flag a single file with a reason:
einmo flag suite_dir output broken_test.einmo --reason "produces wrong output"

# Compare just one file between two stages:
einmo compare output checked suite_dir important.einmo

# Verify just one file:
einmo verify --all suite_dir critical.einmo
```

**Reading file paths from stdin** with `-`:

```bash
# Pipe a list of files to promote:
printf 'a.foo.einmo\nb.foo.einmo\n' | einmo promote output to checked suite_dir -

# Promote everything that changed (find + einmo):
find suite_dir/output -name '*.einmo' -newer suite_dir/checked | \
  einmo promote output to checked suite_dir -

# Read from a file list:
cat changed-files.txt | einmo promote output to checked suite_dir -
```

**Path normalization:** the CLI accepts file paths in any of these forms and
normalizes them internally to mirror-relative paths:

| Input form | Example | Normalizes to |
|---|---|---|
| Mirror-relative | `test.einmo` | `test.einmo` |
| Nested mirror-relative | `subdir/test.einmo` | `subdir/test.einmo` |
| Stage-relative | `output/test.einmo` | `test.einmo` |
| Stage-relative (nested) | `checked/sub/test.einmo` | `sub/test.einmo` |
| Absolute path | `/home/user/suite/output/test.einmo` | `test.einmo` |
| Input name (no `.einmo`) | `test.foo` | `test.foo.einmo` |

When file arguments are provided, `--filter` is ignored. When no file
arguments are given, `--filter` (or all files if no filter) is used.

Promotion key resolution follows a cascade: `--passphrase` >
`--stdin-passphrase` > `EINMO_PASSPHRASE` env var > `einmo.toml
[signing]` > interactive prompt. The `--interactive` flag forces the
prompt, skipping all other tiers. An explicit empty string is "set to empty"
(the computer key), never "unset".

## Reading a gate's result

`einmo verify` ends with one line that states the outcome, and that line
always agrees with the exit code:

```text
signatures: 24 of 24 file(s) readable and correctly signed
einmo: the output gate found 2 problem(s):
  [output] data_structures.js.einmo: section OUTPUT differs between generated/ and output/
      → review the diff: repair the code, or promote after review
output gate: FAILED: 2 problem(s)
```

The first line and the last answer different questions. Every signature can
be valid while the gate fails — as here, where the code's behavior changed.
A passing run ends `output gate: passed`. A run limited to particular files
or to one `--stage` checks signatures only and says so: `not evaluated`,
never `passed`. With `--json` the same outcome is the `gate` field
(`passed`, `failed`, or `not-evaluated`).

## Review Server

Einmo's review system has two layers:

- **`einmo-review-server`** — a background process that holds a live
  `EinmoReview` session (worklist, decisions, verified-body cache,
  execution). It exposes a JSON API over unix-domain sockets (default) or
  TCP (with bearer-token auth). The server supports three review modes as
  backend capabilities: **Full** (every case), **NewOrBroken** (only
  mismatches), and **Random** (shuffled order for sampling).
- **`einmo_review_client.sh`** — a vim-based TUI that launches its own
  private server, drives the review loop, and tears everything down on
  exit. This is the user-facing tool — it passes the mode to the server
  and presents the results.

### Promotions for cases that were never opened

A review session remembers which artifacts it has served — a body or a diff
— and with what content. When the plan is shown, it names every pending
promotion whose source artifact was **never opened in this session**, or has
changed since it was opened: the TUI client and the review page print a
warning above the confirmation, `GET …/plan` returns them as `unopened`, and
the library exposes `EinmoReview::unopened_promotions()` and `was_opened()`.

This is advisory; nothing is refused. It shows what einmo *served*, not what
a person read, and it is kept in memory for the life of the server process
only. Its use is catching the bulk approval — signing for forty cases after
looking at three.

### What a batch rests on: the coverage view

*(`EIMP-22` §S.3; the rest of that EIMP is a draft.)*

Above that warning the plan says, in words, what the pending promotions
rest on — one block for each stage promoted to:

```text
attesting 200 case(s) to verified
  new or changed against verified                         14    served to this session    14
  same as verified holds, signed there by a named key    186    served to this session     3
  never served to this session                           183   (all already signed there by a named key)
```

and, when a case that needs a look was not served:

```text
  same as verified holds, which NO NAMED KEY signed        2    served to this session     0
  never served to this session                             9   (6 of them NEW, CHANGED, OR SIGNED THERE BY NO NAMED KEY)
    not served, and needs a look: "nested/division.js"
```

- **New or changed** means: the destination stage holds nothing for the
  case, or holds other content, or the source cannot be read.
- **Same … signed there by a named key** means the promotion would add a
  signature to content that already carries that stage's stamp from a key
  `einmo.toml` names: the reviewer (`reviewer_key_prefix`), or at checked
  one of `checker_key_prefixes`. Content that merely *is* there counts for
  nothing — anything that can write the directory can put it there — and
  is listed on its own line. A suite that names no keys therefore has no
  case it calls safe to sign unseen.
- **Served** means einmo sent the source, as it now stands, to a client in
  this session. It is not evidence that anyone read it, or that it reached
  a screen: any program with access to the session can fetch a body. The
  review page does not fetch a case that is passed over on the way to
  another, or the open case while the plan lies over it.
- It is a count in words and a list of names (quoted and escaped, the
  first twenty), never a percentage, and it is advisory: nothing is refused.
- `GET …/plan` returns it as `coverage` (one entry per destination stage,
  with `total`, `changed`, `unvouched`, `never_opened`,
  `changed_never_opened` and the `summary` text); the library has
  `EinmoReview::coverage()`. The review page and the TUI client show it.
  `einmo-review-server plan`, which runs as a separate process each time,
  does not: what was served is not kept between processes.

### A result that is a table, shown as a table

*(`EIMP-22` §S.5, tables only.)*

When a section's text is plainly a table, the review page draws it as one,
**below the text**. The text stays: it is what is signed, and the table is
only another way to read it.

| Shape of the text | Renderer |
|---|---|
| Two or more lines, each divided by tabs into the same number (two or more) of cells | `tsv` |
| The same with commas | `csv` |

Every cell is exactly a piece of the text; nothing is read as a value and
written out again. Anything a renderer would have to guess at is left as
text only: ragged rows, any `"` or carriage return in the text, text that
opens with `[` or `{`, a cell that begins or ends with a space, more than
2000 rows, 100 columns or 5000 cells. JSON is not drawn as a table.
The body a client fetches carries `rendered` beside `sections`: for each
rendered section its `renderer`, `header`, `rows` and a `digest` of what
was shown. Cells are data; the page makes the table elements itself and
sets each cell as text, so nothing in a result can arrive as markup. The
diff view still compares text, and the TUI client does not draw tables.

### Reviewing with the TUI client

```bash
# Full review — every case in the suite (default):
./scripts/einmo_review_client.sh -p /path/to/suite

# New or broken — only cases with no baseline or a content mismatch:
./scripts/einmo_review_client.sh -p /path/to/suite -n

# Filter to cases matching a substring:
./scripts/einmo_review_client.sh -p /path/to/suite "alarm"
```

The `-p` flag launches a private server for the given suite directory.
The server binds an unpredictable socket in a mode-700 scratch dir and is
torn down on exit. To attach to an already-running standalone server
instead, use `-s /path/to/socket`.

Each case opens in vim, read-only, to be read. Inside vim:

| Key | Action |
|---|---|
| `\d` | Fetch server-side diff hunks (output vs checked) |
| `\D` | Toggle vim's built-in diff mode across all panes |
| `:qa` | Leave vim for the decision prompt |

At the prompt that follows, one key decides:

| Key | Action |
|---|---|
| `c` | Promote to checked |
| `v` | Promote to verified |
| `f` | Flag with a reason |
| `k` | Kick (retract from highest stage) |
| `u` | Undo decision |
| `Enter` | Next case |
| `q` | Quit and show the execution plan |

At the end of the pass, the script shows the plan and asks you to type
`PROMOTE` to execute all pending promotions. If any promotion targets
`verified`, you'll be prompted for a passphrase.

### Session persistence and crash recovery

Every session writes an append-only JSONL journal. If the process crashes
mid-review, resume with `--session <id>` — the journal replays every
decision that was not yet carried out, and the session picks up where it
left off. `einmo-review-server serve` prints its journal's name when it
starts (`journal <id>`); start it again with `serve --session <id>` to
continue. Resuming reads the journal and adds nothing to it.

A resumed decision is still a decision about the bytes it was made on: the
journal records their SHA-256 with each decision. If a result changes
between `decide` and `execute` — every one-shot command resumes the session
— the plan says so ("has changed since it was decided"), and `execute`
skips it. A journal written by an earlier version holds no hash; its
decisions are tied to what is on disk when the session is resumed.

### Standalone server (for scripting or multi-client setups)

A long-lived server can be started separately and attached to by multiple
clients:

```bash
# Start a standalone server:
einmo-review-server serve /path/to/suite

# Attach the TUI client:
./scripts/einmo_review_client.sh -s .einmo-review.sock
```

### What a review session signs

A reviewer's key signs what the reviewer decided on, and only that:

- **The content.** A decision is tied to the SHA-256 of the artifact as it
  stood when the decision was made, and the session's journal records that
  hash, so a resumed session holds the decision to the same bytes. At
  execution an artifact whose bytes differ is skipped, and so is a decision
  that records no hash, or that has been withdrawn or changed since the
  plan was made. A promotion that writes or replaces the destination signs
  only bytes with that hash: there is no moment between the check and the
  signature in which the file can be exchanged. A file swapped for another
  of the same length with its modified time restored is caught the same
  way. (One case signs other bytes: when the destination already holds the
  same result — the same input, output and status — the reviewer's stamp is
  added to the file that is there, whose earlier stamps can differ from
  the source's.)
- **What was on screen.** The review page sends, with each decision, the
  `content` mark of the case as it drew it (`"seen"` in the request). If
  the case's artifacts have changed since, the decision is refused and the
  page reads the case again. A client that sends no `seen` decides about
  whatever is on disk when the request arrives.
- **The plan.** `GET …/plan` returns a `digest` naming the plan's actions,
  the content each was decided on, and what each promotion would replace.
  An execute request sends it back as `plan`; if the plan has changed since
  (a decision was added, withdrawn or made again; an artifact changed;
  something appeared at a destination) nothing is done and the plan must be
  looked at again. The comparison is made at the moment of execution, on
  the same reading of the decisions that is then carried out. A request
  that promotes to `verified` must name the plan. The review page and the
  TUI client do this themselves.
- **The same from the command line.** `einmo promote … to verified` lists
  what it will sign before the passphrase is entered, and signs only files
  whose bytes still hash to what was listed. `einmo-review-server plan`
  prints a `plan digest`; `einmo-review-server execute` that promotes to
  `verified` must be given it as `--plan <digest>`. The pending decisions
  of a session are rebuilt from its journal, a file that anything running
  as you can append to, so the passphrase has to name the plan it is for.
  A digest cannot be read, so `plan` also prints, under each action, what
  it would do to the destination (new, REPLACES, or the same content) and
  the SHA-256 of the artifact the decision was made on — compare it with
  `sha256sum` of the file you looked at.
- **The socket.** The server's unix socket is created readable and writable
  by its owner only. The TUI client sends the passphrase to the server on
  standard input of the programs it runs, never as a command-line argument
  (which every process on the machine could read).

What this does not cover: a program running as the reviewer themselves can
still stand between the client and the server, or read the passphrase as it
is typed. A session protects a reviewer from other accounts and from stale
or swapped files, not from their own compromised account.

## Catastrophe Crumb Defense

Before each evaluator call, einmo writes a **signed** `.einmo` "catastrophe
crumb" to the **`generated/`** path with `status: output-error` and
`status_detail:
"TEST IN PROGRESS -- if you see this file, the test harness crashed during
evaluation. Escalate to human or other agents for support."`.

If the process crashes during evaluation (stack overflow, OOM, abort, kill
signal), this signed file remains as forensic evidence. `catch_unwind` catches
ordinary panics and records them as `status: output-error` with the panic
message, but it cannot catch `abort()` or SIGSEGV. The catastrophe crumb
covers those cases.

Crumbs land in `generated/`, which is gitignored, so **a crash never dirties a
committed stage.** On success the real output overwrites the crumb.

The crumb itself is a valid signed `.einmo` file: it can be verified,
compared, and even promoted like any other artifact — there is no special
casing for it in the promotion machinery. The test suite proves this by
spawning a child process that calls `std::process::abort()`, then checking
that the crumb exists, verifies, and promotes the whole way to `checked`.

### Detecting stale crumbs

If a previous run crashed and left a catastrophe crumb on disk, the next run
will **not** silently overwrite it. Einmo detects stale crumbs and gates on
three flags (see Configuration Precedence below):

1. If the crumb's path is in `ignore_catastrophe_crumbs`, the test is skipped
   and marked `ignored`. The suite passes if all other tests pass. The crumb
   stays on disk and can be promoted as the accepted output.
2. If `rerun_catastrophes` is enabled, the crumb is overwritten and the test
   re-runs normally.
3. If neither applies, the suite **fails** with a message naming the crumb
   path and suggesting both flags. The output gate (`einmo verify --level
   output`) fails on it too, without comparing: the case was not run.

## Configuration Precedence

Einmo resolves each configurable parameter from the first available source,
in decreasing priority:

1. **CLI flag** (e.g. `--walk-depth-limit 32`)
2. **Environment variable** (e.g. `EINMO_WALK_DEPTH_LIMIT=32`)
3. **Code configuration** (`TestConfig::with_walk_depth_limit(32)`)
4. **Per-suite `einmo.toml`** (in `work_dir/einmo.toml`)
5. **`einmo.toml` files above the suite**, nearest first, up to the repository root
6. **Default**

Environment variables override code configuration. This is intentional: a CI
environment or operator can enforce a limit that test code cannot accidentally
disable.

**Which files apply (item 5).** Every `einmo.toml` from the repository root
— the first directory above the suite that holds `.git` — down to the
directory holding the suite, then the suite's own. Nothing above the
repository root is read, and outside a repository nothing above the suite
is read at all: a file in a shared parent such as `/tmp/einmo.toml` is not
this suite's policy.

**How they combine.** A nearer file's value stands for a key the files above
leave unset, and for ordinary settings it overrides them. It cannot lift a
restriction:

- `verified_source = "interactive"` set anywhere in the chain holds;
- `reviewer_key_prefix` and `section_signer_prefix` name who must sign: a
  nearer file may make the prefix longer (the same key, named more
  exactly) and may not name a different key. Where `reviewer_key_prefix`
  is a list, a nearer file may lengthen a name or leave one out, and may
  not add one;
- `checker_key_prefixes`: a nearer file may narrow the list and may not add
  a key to it; an empty list does not switch the requirement off.

A file that tries is a configuration error naming the file, and no gate or
promotion proceeds until it is fixed. So a file added beside a suite, or in
a directory above it, cannot put its author's key in the reviewer's place
or re-open the verified stage to a typed-in passphrase.

### Parameters

| Parameter | Env var | Type | Default |
|---|---|---|---|
| Walk depth limit | `EINMO_WALK_DEPTH_LIMIT` | integer | 64 |
| Per-test duration limit | `EINMO_DURATION_LIMIT` | seconds | none |
| Per-suite duration limit | `EINMO_SUITE_DURATION_LIMIT` | seconds | none |
| Rerun catastrophes | `EINMO_RERUN_CATASTROPHES` | `1` / `true` / `yes` | false |
| Ignore catastrophe crumbs | `EINMO_IGNORE_CATASTROPHE_CRUMBS` | colon-separated paths | empty |

### `einmo.toml` `[signing]` section

```toml
[signing]
generated = ""        # the generation stage's key (default: empty = computer key)
output    = ""        # the baseline stage's key
checked   = "..."     # the review stage's key
# verified is DELIBERATELY NOT SET -- it falls through to an interactive prompt
reviewer_key_prefix = "a1b2c3f606f19132f950c9aab64407f7fc1ebc706ecf5ec4cfd8c04ec357a7d2"
verified_source = "interactive"   # optional: see below
```

One key per stage, resolved through the passphrase cascade. `generated`,
`output`, and `checked` conventionally default to the empty passphrase (the
well-known computer key), because an agent may legitimately produce, accept,
and review. **Leave `verified` unset**: that is what makes human attestation
emergent rather than enforced — see "The Three-Role Key Model" above.

Stage *directory names* are not configurable from `einmo.toml`; only the keys
are.

#### The reviewer's key signs only at the verified stage

A stage stamp's signature covers the bytes of the artifact before it. It
does **not** cover the stamp's own fields: its stage name, its timestamp, or
the einmo version that made it. Two things follow in this format version.

- **A signature can be re-labelled.** If the reviewer's key signs an artifact
  at `checked`, that stamp can be edited to read `stage:verified`. When it is
  the artifact's last stamp, the result is byte-for-byte what a real verified
  attestation of the same content would be, and no gate can tell them apart.
  The content is what the reviewer signed; the *claim* is not.
- **A stamp's timestamp and version are not evidence.** On the last stamp
  they can be edited freely.

So keep the reviewer's key for `promote checked to verified` alone. With
`reviewer_key_prefix` set, einmo enforces this where it can: a promotion to
any earlier stage with that key is refused, and the checked gate fails with
`reviewer-key-below-verified` if such a stamp is found in `checked/`. It
cannot detect a stamp that was re-labelled and then removed from `checked/`.
The cure is a format whose signatures cover the stage name, proposed in
`docs/eimp/EIMP-91.md`.

#### Choosing the reviewer's passphrase

A reviewer's key is derived from their passphrase alone, with a salt that is
the same for every einmo user and is published in the source. The public half
of that key is written into every artifact the reviewer signs. So anyone who
holds one signed artifact can test passphrase guesses against it offline —
no access to the reviewer or the repository's host is needed — and **a
guessed passphrase signs as the reviewer**.

Measured on one core, a guess costs about 47 ms, roughly twenty a second:

| Passphrase | Average work to find it |
|---|---|
| One of the million most common passwords | about 7 core-hours |
| 6 random lowercase letters | about 3 core-months |
| 8 random lowercase letters | about 160 core-years |
| 4 unrelated words chosen at random from a 7,776-word list | about 3 million core-years |
| 6 such words | out of reach |

Use several unrelated words chosen at random, not a phrase you would think
of. `einmo promote checked to verified` and `einmo seal <suite> verified`
print a warning for a passphrase under 16 characters; it is advisory, and
length alone does not make a predictable passphrase safe. A per-reviewer salt
or a hardware-held key would remove the offline guessing altogether; both
change the signed format and are proposed in `docs/eimp/EIMP-02.md`.

#### How long a key prefix must be

`reviewer_key_prefix`, `section_signer_prefix` and `checker_key_prefixes` are
matched against the start of a signer's public key. Give the **full
64-character key**; einmo accepts no fewer than 32 characters, in lowercase
hex.

The reason is that a short prefix does not name a key. Anyone can generate
key pairs until one happens to begin with it, and then holds a key the gate
accepts as the named one. The six-character example this README used to show
was matched in seven seconds on one machine; every extra character multiplies
the work by 16, and 32 characters (128 bits) puts it out of reach.

A shorter or non-hex prefix makes the gate that uses it fail with
`weak-key-prefix`, whether or not any signer matches, and `einmo census`
prints a warning. `einmo census <suite> --json` lists every signing key in
full.

#### `checker_key_prefixes` — naming who may vouch at the checked stage

```toml
[signing]
checker_key_prefixes = [
  "5e5851e32e9b07614c2fa80d93b7e615f20a4c8d7b3e1906a5d4f2c8b7e30a19",
  "a1b2c3f606f19132f950c9aab64407f7fc1ebc706ecf5ec4cfd8c04ec357a7d2",
]
```

By default the checked gate does not judge who signed: the `output to
checked` promotion is normally made with the well-known computer key, so a
checked stamp names no one and anyone could have made it. With this list set,
`einmo verify --level checked` also fails for any artifact in `checked/`
without a `stage:checked` stamp from a listed key. Each agent or person who
checks then promotes with their own passphrase, and `einmo census` shows
which listed key vouched for what.

A listed key that anyone can derive — the empty passphrase, or a passphrase
stored in `einmo.toml` — does not count. An unreadable list fails closed.

This identifies a **key**. Which agent or model holds it, and who answers for
it, is whatever the people maintaining the list say: the list is
configuration, reviewed like any other change to the repository, not a signed
delegation (proposed in `docs/eimp/EIMP-12.md`). The Rust equivalent is
`TestConfig::with_required_checker_keys`.

#### An agent that someone answers for: delegations and claims

*(`EIMP-12` — on the `eimp-12-agent-identity-prototype` branch only; the
EIMP is a draft, and the maintainer has not accepted its statement record.
The commands below are marked PROTOTYPE in `einmo --help`.)*

A key in `checker_key_prefixes` is a line of configuration. A
**delegation** is the reviewer's signature on a statement: this key is an
agent's, it may make these promotions, between these dates, and I answer
for it. A **claim** is what the agent signs with its promotion to
`checked`: for each case, what it found and on what basis, and — required
— what it did not check.

```sh
# The agent's harness prints the agent's public key (signs nothing).
echo "$AGENT_PASSPHRASE" | einmo agent-key

# The reviewer answers for that key. The files written are committed.
einmo delegate <suite> --name ci --agent-key <64 hex> \
    --label "coding agent, CI runner" --may 'output>checked' \
    --valid-from 2027-01-05 --valid-until 2027-04-05 --interactive
einmo delegations <suite>          # which count, which do not and why

# The agent promotes with its claim, one entry per case.
einmo promote output to checked <suite> --claim claim.toml

# The reviewer reads the claim beside the result, then attests or flags.
einmo show <suite>/checked/<case>.einmo
einmo promote checked to verified <suite> --interactive

# The reviewer stops answering for the key, from now.
einmo undelegate <suite> --name ci --interactive
```

```toml
# claim.toml
specification = "docs/spec.md"
not_checked = "nothing: every statement below was checked against the reference"

[[case]]
id = "nested_expressions++divisionByZero.js"
verdict = "correct"                  # or "correct-with-note"
basis = "spec"                       # spec | prior-verified | reasoning | other
reference = "docs/spec.md#division"  # optional; a file named must exist
statement = "Division by zero raises; the recorded error text matches §division."
```

```toml
# einmo.toml, to make the gates ask
[signing]
reviewer_key_prefix = "<the reviewer's key>"   # who may delegate

[agents]
require_identified = true
```

What the gates do:

- **Wherever a delegation counts**: the key it names cannot promote to
  `verified`, and a `stage:verified` stamp from it fails the verified gate;
  it cannot promote outside what the delegation lists, outside its dates,
  or after revocation. A delegation never allows a promotion to verified.
- **With `require_identified = true`**: every `stage:checked` stamp is from
  an agent covered by its delegation and accompanied by its claim, or from
  a listed checker, or from the reviewer; every `stage:verified` stamp is
  the reviewer's. A nearer `einmo.toml` cannot switch the setting off.
- **Without the setting and without delegations**: nothing changes.

The claim travels inside the artifact, signed by the agent, directly
before its `stage:checked` stamp, and the reviewer's `stage:verified` stamp
is made over all of it: the reviewer signs for the result *and* for having
been shown that claim. `einmo show` prints it.

Delegations live in `<suite>/einmo.agents/`, with a **roster**
(`roster.einmo`): the reviewer's signed, numbered list of every delegation
and the revocation that ended it. A delegation counts only as the latest
roster lists it, so deleting a revocation, or restoring a deleted
delegation, brings nothing back. `einmo delegations` prints the number.

**What this does and does not establish.** A delegation says a named
person answers for a key. It does not say which model or program holds the
key, that the claim is true, or that the key stayed where it was put. The
dates in a claim are the agent's own word, so **someone who still holds a
revoked or expired key can date a claim in the past**: revocation protects
against mistakes, not against the key's holder. Putting an older roster
back together with its files is not detected without a note, kept
elsewhere, of the latest number. The full list, with the independent
review's findings, is `docs/eimp/EIMP-12.workfile.prototype.md`.

#### `verified_source = "interactive"` — a guard rail for the human's stage

By default the `verified` passphrase may arrive by any tier of the cascade,
which means a passphrase exported in a shell, stored in a file, or passed by
a script produces a verified attestation without anyone deciding to make one.
With this setting, for the `verified` stage only:

- `--passphrase`, `--stdin-passphrase`, `EINMO_PASSPHRASE`, and `[signing]
  verified` are each **refused**, with a message naming where the passphrase
  came from (never the passphrase);
- the review server refuses a passphrase sent in an execute request;
- the interactive prompt, and `--interactive`, work as before;
- other stages are unaffected, so agents still promote to `output` and
  `checked` non-interactively.

Only the exact value `"any"` (or leaving it unset) lifts the restriction; any
other value restricts, so a typing mistake cannot switch the guard off. A
suite's own `einmo.toml` cannot relax a restriction set in one above it.

**This is a guard rail, not evidence that a person was present.** A process
with a terminal can answer a prompt; the stamp it produces is byte-for-byte
the same as any other; a program using the library can construct a key
without the cascade; and nothing in a signed artifact records that the
setting was on. It closes the accidental paths. Evidence of presence is a
different mechanism, proposed in `docs/eimp/EIMP-02.md`. The Rust equivalent
is `TestConfig::with_verified_passphrase_interactive_only(true)`.

#### A config file that cannot be read is an error

If an `einmo.toml` that applies to a suite exists but cannot be read or
parsed, every gate and every promotion stops with an error naming the file.
Einmo does not carry on with defaults: the unreadable file may be the one
that names the reviewer, and the defaults are the unrestricted ones.

The same holds for a `[signing]` value of the wrong type
(`reviewer_key_prefix = ["…"]` is an error, not "no reviewer"), and for a
suite that has both `einmo.toml` and `.config/einmo.toml`: only one would be
in effect, so einmo asks you to keep one. The repository-wide `einmo.toml`
above a suite is found wherever the command is run from. A passphrase written
in any of these files makes its key public for this suite, including one in
the repository-wide file that the suite's own file overrides.

### `einmo.toml` `[suite]` section

```toml
[suite]
walk_depth_limit = 32
duration_limit = 30
suite_duration_limit = 300
rerun_catastrophes = false
ignore_catastrophe_crumbs = ["crash.foo.einmo", "overflow.foo.einmo"]
```

A per-suite `einmo.toml` in the work directory is merged over the
`einmo.toml` files above it, up to the repository root (see §Configuration
Precedence for which files apply and what a nearer file may not change).
Unset keys fall through to the files above, then to defaults.

## Duration Limits

Two parameters control timeouts:

- `EINMO_DURATION_LIMIT` (seconds): per-test timeout. Tests exceeding this
  are marked `OutputError` with a detail line reporting the limit and actual
  elapsed time.
- `EINMO_SUITE_DURATION_LIMIT` (seconds): per-suite timeout. Aborts early,
  skipping remaining tests, and records a correspondence failure explaining
  how many were skipped.

You can also set these programmatically via `TestConfig::with_duration_limit`
and `TestConfig::with_suite_duration_limit`. The per-test limit is checked
after evaluation completes (it does not interrupt a running evaluator), while
the per-suite limit is checked before starting each new test.

## Configurable Depth Limit

`TestConfig::with_walk_depth_limit(n)` controls the maximum recursion depth
for directory walks (default 64). This prevents stack overflow on
pathologically deep trees and catches symlink cycles. When the walk exceeds
the limit, einmo returns an I/O error explaining the situation. Symlinks are
followed: a broken symlink (target missing) is skipped silently, but an
ELOOP from a symlink cycle propagates as an error.

## The `TestConfig` API

`TestConfig` is constructed via `new(work_dir, level)` and refined with
builder-style methods. The level is required: only the suite's author knows
which gate an unpopulated stage should fail.

| Method | Effect |
|---|---|
| `new(work_dir, level)` | Create a config for the work directory, validating at the given `ValidationLevel`. |
| `with_validation_level(level)` | Select a different gate for an existing config. |
| `with_reviewer_key_prefix(hex)` | Name the reviewer key the verified gate requires. |
| `with_required_checker_keys([hex, …])` | Name the keys allowed to vouch at the checked stage. Empty by default. |
| `with_required_section_signer(hex)` | Require `verified/` to be sealed (SLH-DSA) by this key. Unset by default. |
| `with_verified_passphrase_interactive_only(bool)` | Accept the verified passphrase only from the prompt. A guard rail; off by default. |
| `require_correspondence(a, b)` | Add a required stage pair checked after `evaluate_all`. |
| `with_separator(sep)` | Set a custom section separator. It must be non-empty and contain no space, tab or carriage return (a newline is fine): the header line carries it as one word, and einmo refuses to write an artifact with one it could not read back. |
| `foolish_separator()` | Use `!!\n` (a Foolish line comment) as the separator. |
| `with_perspectives(vec)` | Register statically configured perspectives. |
| `with_parallel(threads)` | Run with `n` threads (`None` for serial). |
| `with_walk_depth_limit(n)` | Set the recursion depth limit for input-tree walks. |
| `with_duration_limit(duration)` | Set the per-test timeout. |
| `with_suite_duration_limit(duration)` | Set the per-suite timeout. |
| `with_rerun_catastrophes(bool)` | Allow overwriting stale catastrophe crumbs. |
| `with_ignore_catastrophe_crumbs(vec)` | Accept specific crumbs as expected (skip + pass). |
| `with_diff_limit(chars)` | Set the DIFF size limit for dependents (default 2000). |
| `with_dependent_separator(sep)` | Set the dependent-name separator (default `++`). |
| `with_match_sections(policy)` | Set which sections must match in `compare`. |
| `with_suite_name(name)` | Set the human-readable suite name for metadata. |

Accessors (`work_dir()`, `input_path()`, `stage_dir(stage)`, `separator()`,
`encoding()`, `suite_name()`, etc.) are all `#[must_use]`.

Defaults: `input/` input dir, standard stage dirs
(`generated`/`output`/`checked`/`verified`, each with a nested `flagged/`), `①\n` separator, `InputOutput`
matching, empty-passphrase for `output` and `checked` stages, `verified`
unset (prompts interactively), `++` dependent separator, 2000-char diff
limit, 64-deep walk limit.

## Perspectives

A `Perspective` is a pure `fn(&str) -> String` transform applied to the INPUT
or a specific OUTPUT chunk, producing a derived section stored alongside the
body. Einmo stays language-agnostic: it never parses body content, it just
applies the function and stores the result.

<!-- compile-checked: perspectives -->
```rust
use einmo::{Perspective, PerspectiveOf, TestConfig, ValidationLevel};

fn config_with_a_perspective() -> TestConfig {
    let shout = Perspective {
        name: "shout",
        of: PerspectiveOf::Input,
        extract: |s| s.to_uppercase(),
    };
    TestConfig::new("tests/my_suite", ValidationLevel::Output).with_perspectives(vec![shout])
}
```

`PerspectiveOf::Input` derives from the INPUT body. `PerspectiveOf::Output(i)`
derives from the `i`-th OUTPUT chunk. Perspectives are registered via
`TestConfig::with_perspectives(vec![...])` and emitted automatically during
`evaluate` and `evaluate_all`.

The Foolish project's original `zweimomo` carries a reference perspective,
**Charmer**, which reports four metrics from the primary output chunk
(encoding, lines, characters, alphanumerics). It was not ported with this
repository's `zweimomo`, which registers no perspectives.

## Error Handling

Einmo uses a single `EinmoError` enum, marked `#[non_exhaustive]` and deriving
`thiserror::Error`. All fallible functions return `Result<T, EinmoError>`.
The variants:

- `Io { path, source }` carries the offending path.
- `Parse(String)` for malformed envelopes.
- `SeparatorCollision { section }` when a body contains the separator.
- `Verification(String)` when a stamp fails verify-on-inspect.
- `Stamp(String)` for invalid stamp JSON.
- `InvalidStageName(String)` for names failing `[A-Za-z0-9_-]+`.
- `IllegalTransition { from, to }` for disallowed stage pairs.
- `Config(String)` for invalid configuration values.
- `NoKey(String)` when no key material could be resolved.

## Standalone Scope

Einmo has **zero dependency on any Foolish crate**. It reimplements the
signing and format machinery from scratch: Ed25519 via `ed25519-dalek`,
Argon2id via `argon2`, SHA-256 via `sha2`. The crate is structured to be
promoted to its own repository as-is. The `Cargo.toml` explicitly documents
this: "Standalone crate: NO dependency on any workspace crate."

## Dependencies

| Crate | Version | Purpose |
|---|---|---|
| `ed25519-dalek` | 2 | Ed25519 signing and verification |
| `argon2` | 0.5 | Argon2id passphrase-to-key derivation |
| `base64` | 0.22 | Base64 encoding of signatures |
| `hex` | 0.4 | Hex encoding of pubkeys and hashes |
| `clap` | 4 | CLI argument parsing (with `derive` and `env` features) |
| `serde` | 1 | Serialization (with `derive` feature) |
| `serde_json` | 1 | JSON stamp serialization |
| `toml` | 0.8 | Configuration file parsing |
| `time` | 0.3 | ISO-8601 timestamps (with `macros`, `formatting`, `parsing` features) |
| `thiserror` | 2 | Error enum derivation |
| `similar` | 2 | Unified diff generation for dependent DIFF sections |
| `sha2` | 0.10 | SHA-256 for git diff hashing and self-check |
| `rpassword` | 7 | Interactive passphrase prompt on the tty |

Dev dependency: `tempfile` 3 (for tests).

## License

`MIT`

---

## Appendix: Migrating an insta test to einmo

This appendix demonstrates, step by step, how to refactor an existing insta
snapshot test into an einmo suite. The example is based on a real test in the
Foolish project (`foolish-ubca/src/ubca_snapshot_tester.rs`).

### Before: the insta test

The original test uses insta's `Settings` API to bind a snapshot path, then
calls `assert_snapshot!` for each evaluated input:

```rust
// foolish-ubca/src/ubca_snapshot_tester.rs (BEFORE)

use std::path::PathBuf;
use crate::evaluator::UbcaEvaluator;

fn suite() -> foolish_core::SnapshotSuite {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    foolish_core::SnapshotSuite::new(
        base.join("snapshot_tests").join("input"),
        base.join("snapshot_tests").join("approved"),
    )
}

#[cfg(test)]
mod approval_tests {
    use super::*;

    #[test]
    fn approval_all() {
        let eval = UbcaEvaluator;
        let suite = suite();
        let evaluations = suite.evaluate_all(num_cpus::get(), &eval);
        let approved = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("snapshot_tests")
            .join("approved");
        let mut settings = insta::Settings::clone_current();
        settings.set_snapshot_path(&approved);
        settings.set_prepend_module_to_snapshot(false);
        settings.set_omit_expression(true);
        settings.bind(|| {
            for (name, result) in evaluations {
                eprintln!("Evaluating: {}", name);
                match result {
                    Ok(output) => {
                        insta::assert_snapshot!(format!("{}.foo", name), output);
                    }
                    Err(msg) => {
                        eprintln!("  ERROR: {}", msg);
                    }
                }
            }
        });
    }
}
```

What this does:
- Evaluates every `.foo` file under `snapshot_tests/input/`.
- For each result, calls `insta::assert_snapshot!` which compares against
  `.snap` files in `snapshot_tests/approved/`.
- If the output differs, insta writes a `.snap.new` file. A human runs
  `cargo insta review` to accept or reject.
- There is no signing. The `.snap` files are unsigned text. Anyone can edit
  them, and there is no audit trail of who approved what.

The `.snap` file format is YAML frontmatter + content:

```
---
source: foolish-ubca/src/ubca_snapshot_tester.rs
assertion_line: 34
---
INPUT:
```foolish
{a = 10 / 2; b = 10 / 0; c = 20 / 4;}
```
[0] RESULT:
```hfssnap
{NK
...
```
```

### After: the einmo test

The refactored test drives an einmo `EinmoTestRunner` over the same input
directory, uses an `Evaluator` adapter around `UbcaEvaluator`, and asserts the
two gates a development suite cares about:

<!-- compile-checked: migration_after -->
```rust
// foolish-ubca/src/ubca_snapshot_tester.rs (AFTER)

use std::path::PathBuf;

use einmo::{
    EinmoTestRunner, Evaluator, FailurePolicy, TestConfig, ValidationLevel,
    check_suite_integrity,
};

fn suite_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("snapshot_tests")
}

struct UbcaEinmoAdapter;

impl Evaluator for UbcaEinmoAdapter {
    fn evaluate(&self, source: &str) -> Result<Vec<String>, String> {
        let inner = crate::evaluator::UbcaEvaluator;
        let firs = inner.evaluate(source)?;
        Ok(firs
            .iter()
            .map(|fir| {
                let fir = foolish_core::clone_steppable(fir);
                foolish_core::FirSequencer::format(&fir)
            })
            .collect())
    }
}

#[test]
fn approval_all() {
    let config = TestConfig::new(suite_dir(), ValidationLevel::Output);

    // Generate. Every input is evaluated into generated/ (gitignored); no
    // committed stage is touched.
    let results = EinmoTestRunner::new(config.clone())
        .evaluate_all(&UbcaEinmoAdapter)
        .expect("evaluate_all should not fail at the fs level");
    assert!(!results.files.is_empty());
    for file in &results.files {
        assert!(
            file.written_and_verified,
            "{} was not written+verified: {:?}",
            file.rel_path.display(),
            file.detail
        );
    }

    // Gate. The code still produces the accepted baseline (output), and that
    // baseline is still what was reviewed (checked).
    for level in [ValidationLevel::Output, ValidationLevel::Checked] {
        let integrity = check_suite_integrity(
            &config.clone().with_validation_level(level),
            FailurePolicy::FailAtEnd,
        )
        .unwrap();
        assert!(integrity.is_clean(), "{level} gate:\n{}", integrity.report());
    }
}
```

### What changed

| Aspect | insta (before) | einmo (after) |
|---|---|---|
| **Storage** | `approved/*.snap` (flat, module-coupled) | `output/*.einmo` + `checked/*.einmo` (hierarchical, mirrors `input/`), with an uncommitted `generated/` work stage |
| **Format** | YAML frontmatter + content | Header + metadata + sections + signed JSON stamps |
| **Signing** | None | Ed25519 append chain (compiled + configured + stage stamps) |
| **Review** | `cargo insta review` (TUI, review == promotion) | `einmo promote generated to output` accepts a baseline; `einmo promote output to checked` records the review (separate acts, separate signatures) |
| **CI gate** | `INSTA_UPDATE=no` (env var, easy to miss) | `einmo verify --level output --command …` and `einmo verify --level checked` (explicit, signed, one link each) |
| **Reviewer attestation** | None | `einmo promote checked to verified --interactive` (the reviewer's own passphrase); `einmo verify --level verified` rejects the computer key and matches a configured reviewer key |
| **Crash safety** | None (crash leaves no trace) | Catastrophe crumb (signed "TEST IN PROGRESS" file survives) |
| **Error capture** | `eprintln!` (swallowed) | `status: input-error` / `status: output-error` in the signed `.einmo` |

### Step-by-step migration guide

**Step 1: Create the einmo suite directory structure.**

If your insta snapshots live in `snapshot_tests/input/` and
`snapshot_tests/approved/`, create the einmo stage directories alongside
`input/`:

```
snapshot_tests/
├── input/          # existing .foo inputs (unchanged)
├── generated/      # einmo generates here (new); GITIGNORED -- never commit it
├── output/         # the accepted baseline (new); output/flagged/ holds set-aside files
├── checked/        # promoted baselines (new, replaces approved/); checked/flagged/ holds set-aside files
└── verified/       # reviewer-attested (new); verified/flagged/ holds set-aside files
```

Add `generated/` to your `.gitignore`. It is the work file: einmo rewrites it
on every run, and committing it would put churn in every diff.

(`flagged/` is not a top-level directory or a stage of its own -- each of the
four stages above carries its own nested `flagged/` sink, so a flagged
artifact's origin stage is always known. See "The Four Stages" above.)

**Step 2: Write the `Evaluator` adapter.**

Wrap your existing evaluator in an `impl Evaluator for ...` that returns
`Vec<String>` (one string per top-level result). The adapter formats the
internal type to a human-readable string. For Foolish, this is
`FirSequencer::format`.

**Step 3: Replace the test function.**

Replace the `insta::Settings` + `assert_snapshot!` loop with
`EinmoTestRunner::evaluate_all` and the two gates. The runner handles
discovery, evaluation, signing, writing, and re-verification.

**Step 4: Run the test to generate, then accept the first baseline.**

```bash
cargo test -p foolish-ubca -- approval_all
```

Every input produces `generated/<name>.einmo` -- a signed file with the
input, the evaluator's output, and the stamp chain. On this first run the
output gate is red, because there is no baseline yet. Look at what was
generated, and accept it:

```bash
einmo compare generated output snapshot_tests/        # everything is new
einmo body snapshot_tests/generated/alarm_division_by_zero_in_brane.foo.einmo
einmo promote generated to output snapshot_tests/     # accept as the baseline
```

That promotion is the weak claim -- it ran, and the output looks reasonable.
Commit `output/`.

**Step 5: Review and promote to `checked/`.**

```bash
einmo compare output checked snapshot_tests/          # see what's unreviewed
einmo promote output to checked snapshot_tests/          # promote all

# Or promote just one file (no --filter needed):
einmo promote output to checked snapshot_tests/ alarm_division_by_zero_in_brane.foo.einmo

# Promote a few specific files:
einmo promote output to checked snapshot_tests/ a.foo.einmo b.foo.einmo c.foo.einmo

# Promote everything that changed (pipe from find):
find snapshot_tests/output -name '*.einmo' -newer snapshot_tests/checked | \
  einmo promote output to checked snapshot_tests/ -
```

The promoted files in `checked/` carry an additional `stage:checked` stamp.
Both gates now pass on the next test run.

**Step 6: (Optional) Attest for release.**

```bash
einmo promote checked to verified snapshot_tests/ --interactive
# Enter your own passphrase (not empty) to produce a stage:verified stamp.
# An agent piping --passphrase "" gets the computer key, which the verified
# gate rejects.
einmo verify snapshot_tests/ --level verified
einmo confirm-signatures snapshot_tests/verified <release-key> --require-all --stage verified
# --stage verified: the key must be on the stage:verified stamp itself.
# Without it, a key that signed any earlier stage of a file would match.

# Verify just one critical file before signing off:
einmo verify --all snapshot_tests/ critical_path_test.einmo

# Show the stamp chain on one file to confirm the officer's key:
einmo show snapshot_tests/verified/critical_path_test.einmo

# Compare one specific file between checked and verified:
einmo compare checked verified snapshot_tests/ critical_path_test.einmo --require-match

# If a file needs to be pulled from the release:
einmo flag snapshot_tests/ verified broken_release_test.einmo --reason "regression found post-verify"
```

**Step 7: Delete the old `.snap` files.**

Once the einmo suite is green and the `checked/` baselines are committed,
remove the old `approved/*.snap` files and the `insta` dev-dependency. The
migration is complete.

### Notes for the migrating agent

- The `Evaluator` adapter must be `Sync`. If your interpreter is `!Send`
  (RustPython, Boa), construct it *inside* `evaluate` per call -- do not
  store it in the adapter struct.
- If your output contains the separator character (`①` by default), use
  `TestConfig::with_separator("!!\n")` or another string that does not appear
  in your output.
- The `checked/` directory replaces `approved/`. The `.snap` format and the
  `.einmo` format are not compatible -- migration is a one-way conversion
  (generate fresh `.einmo` from the evaluator, then promote).
- Catastrophe crumbs from crashed runs will block re-runs. Use
  `EINMO_RERUN_CATASTROPHES=1` to overwrite them, or
  `EINMO_IGNORE_CATASTROPHE_CRUMBS=crash.foo.einmo` to accept a known crash
  as expected.

---

## Appendix: Draconian Release Gate

This example shows a deployment test that enforces the strictest attestation
chain einmo's gates provide. It is appropriate for a release gate where every
test output must be attested under a specific release officer's key before
the release may ship.

The test is named `iron_grid_release_attestation` to convey its severity.

### What it enforces

1. Every input evaluates to a written, self-verifying `.einmo` in
   `generated/`.
2. **Output gate** -- what the code produces now is the committed baseline.
3. **Checked gate** -- that baseline is what was reviewed.
4. **Verified gate** -- what was reviewed is what was attested, and on every
   artifact: a `stage:verified` stamp exists, none of them is the well-known
   computer (empty-passphrase) key, and at least one carries the release
   officer's key embedded in the test code.

If any of these fail, the test fails and the release is blocked.

### The code

<!-- compile-checked: release_gate -->
```rust
use einmo::{
    EinmoTestRunner, Evaluator, FailurePolicy, TestConfig, ValidationLevel,
    check_suite_integrity,
};

/// The release officer's Ed25519 public key (hex).
///
/// It is derived from the officer's private passphrase, which is never
/// stored. Only someone who knows that passphrase can produce a
/// `stage:verified` stamp carrying this key.
const RELEASE_OFFICER_PUBKEY: &str =
    "dc5f586c3a1b2e4f8a0c7d9e1f3a5b7c9d1e3f5a7b9c1d3e5f7a9b1c3d5e7f9a";

#[test]
fn iron_grid_release_attestation() {
    let config = TestConfig::new("release_suite", ValidationLevel::Output)
        .with_reviewer_key_prefix(RELEASE_OFFICER_PUBKEY);

    // --- Generate ---
    //
    // Every input is evaluated into generated/. If any file fails to write
    // or self-verify, nothing downstream can be trusted.
    let results = EinmoTestRunner::new(config.clone())
        .evaluate_all(&ProductionEvaluator)
        .expect("evaluation must not fail at the filesystem level");
    assert!(
        !results.files.is_empty(),
        "release suite must contain at least one test"
    );
    for file in &results.files {
        assert!(
            file.written_and_verified,
            "RELEASE BLOCKED: {} was not written and verified: {:?}",
            file.rel_path.display(),
            file.detail
        );
    }

    // --- All three gates ---
    //
    // The levels do not escalate, so each is asserted. Together they say:
    // the code produces the baseline, the baseline is what was reviewed, and
    // what was reviewed is what the release officer attested.
    for level in [
        ValidationLevel::Output,
        ValidationLevel::Checked,
        ValidationLevel::Verified,
    ] {
        let integrity = check_suite_integrity(
            &config.clone().with_validation_level(level),
            FailurePolicy::FailAtEnd,
        )
        .expect("the suite must be readable");
        assert!(
            integrity.is_clean(),
            "RELEASE BLOCKED at the {level} gate:\n{}",
            integrity.report()
        );
    }
}

// --- The evaluator (application-specific) ---

struct ProductionEvaluator;

impl Evaluator for ProductionEvaluator {
    fn evaluate(&self, source: &str) -> Result<Vec<String>, String> {
        // ... your production evaluator logic ...
        Ok(vec![source.to_uppercase()])
    }
}
```

### How to set up the release officer's key

The `RELEASE_OFFICER_PUBKEY` constant is the hex-encoded Ed25519 public key
derived from the officer's passphrase. To obtain it, the officer attests one
case and reads the key back from the stamp:

```bash
# The officer promotes interactively, typing their passphrase at the prompt:
einmo promote checked to verified release_suite/ first_case.einmo --interactive

# The stage:verified stamp now carries their public key:
einmo show release_suite/verified/first_case.einmo --json
```

Copy the `pubkey` of the `stage:verified` entry into the test. The passphrase
itself is never stored in the repository; only the public key is. Someone who
obtains the repository cannot produce a `stage:verified` stamp under that key
without the passphrase.

This establishes that the holder of the officer's passphrase attested. It is
einmo's strongest current claim about a person, and it is exactly as strong
as that passphrase is private -- see
[Current integrity claims and boundaries](#current-integrity-claims-and-boundaries).

### Why this is draconian

| Gate | What it catches |
|---|---|
| Generate | Evaluator crash, signing failure, filesystem error |
| Output | The code no longer produces the committed baseline |
| Checked | The baseline moved after it was reviewed, or a case was never reviewed |
| Verified | A case was never attested; attested content differs from what was reviewed; a file sits in `verified/` with no `stage:verified` stamp; any stamp is the computer key; the officer's key is absent |

If all of it passes, every test output is reproduced by the current code,
matches its reviewed baseline, and carries the release officer's attestation
with no machine-key attestation beside it. The release may ship.

---

## Appendix: Development Compliance Test

This is the everyday test a coding agent runs during development. It is
lightweight: it generates into `generated/`, then checks that the code still
produces the committed `output/` baseline and that the baseline still matches
the reviewed `checked/` one. No reviewer passphrase, no verified stage, no
release officer key -- just "does my code still produce the same output as
the last reviewed baseline?"

The default signing key (empty passphrase, the well-known computer key) needs
no configuration. This is intentional for development: the runner signs with
the computer key, and the `checked/` baseline may be promoted with the same
key. A review still happens before promoting, but the signature is the
computer key -- not an attestation by a person. That is fine for development;
the draconian gate (above) is what requires a reviewer's key for releases.

### The code

<!-- compile-checked: dev_compliance -->
```rust
use einmo::{
    EinmoTestRunner, Evaluator, FailurePolicy, TestConfig, ValidationLevel,
    check_suite_integrity,
};

struct DevEvaluator;

impl Evaluator for DevEvaluator {
    fn evaluate(&self, source: &str) -> Result<Vec<String>, String> {
        // ... your evaluator ...
        Ok(vec![format!("processed: {source}")])
    }
}

#[test]
fn dev_compliance_output_matches_checked() {
    let config = TestConfig::new("dev_suite", ValidationLevel::Output);

    // Every test must have been written and self-verified.
    let results = EinmoTestRunner::new(config.clone())
        .evaluate_all(&DevEvaluator)
        .expect("evaluate_all should not fail at the filesystem level");
    for file in &results.files {
        assert!(
            file.written_and_verified,
            "{} failed to write/verify: {:?}",
            file.rel_path.display(),
            file.detail
        );
    }

    // The code must still produce the baseline, and the baseline must still
    // be what was reviewed. On a first run, with nothing committed yet, the
    // output gate reports every case -- which is the signal to look at
    // generated/ and promote.
    for level in [ValidationLevel::Output, ValidationLevel::Checked] {
        let integrity = check_suite_integrity(
            &config.clone().with_validation_level(level),
            FailurePolicy::FailAtEnd,
        )
        .unwrap();
        assert!(integrity.is_clean(), "{level} gate:\n{}", integrity.report());
    }
}
```

### What the coding agent does during development

The agent writes code, runs the test, and inspects the diff. If what the code
generates diverged from `output/`, the agent decides: fix the code (so it
reproduces the baseline), or accept and review the new results (if the change
is intentional).

```bash
# 1. Run the test (generates generated/, then checks both gates)
cargo test -- dev_compliance_output_matches_checked

# 2. If the test failed, see what changed. Nothing is modified by looking:
einmo compare generated output dev_suite/ --root-cause

# Or check just the files that failed:
einmo compare generated output dev_suite/ failing_test.einmo

# 3a. If the change is a bug -- fix the code, re-run step 1.

# 3b. If the change is intentional -- accept the new baseline (it ran, and
#     looks reasonable), then REVIEW it, then record the review:
einmo promote generated to output dev_suite/
einmo compare output checked dev_suite/
einmo promote output to checked dev_suite/                         # promote all
einmo promote output to checked dev_suite/ fixed_test.einmo        # or just one
echo "a.einmo\nb.einmo" | einmo promote output to checked dev_suite/ -  # or from stdin

# 4. Verify signature integrity of the promoted files:
einmo verify dev_suite/ --stage checked                           # all files
einmo verify --all dev_suite/ important_test.einmo                # just one

# 5. Confirm the computer key signed everything (no personal key leaked in).
#    This is the well-known empty-passphrase public key. --require-all
#    needs at least 32 characters of a key (a shorter prefix is one anyone
#    could make a key to match), a path that exists, and artifacts in it:
einmo confirm-signatures dev_suite/checked \
  5b846599cda83acb9a67774f4d6970a396e0efb72cb508e544ef3c94c90e4853 --require-all

# 6. Show a specific file's stamp chain to inspect provenance:
einmo show dev_suite/checked/important_test.einmo

# 7. If a test is wrong and needs to be set aside:
einmo flag dev_suite checked --filter broken_test.einmo --reason "needs rework"
# Or target the file directly:
einmo flag dev_suite checked broken_test.einmo --reason "needs rework"

# 8. Re-run the test to confirm the suite is clean:
cargo test -- dev_compliance_output_matches_checked
```

### Setting up a new suite from scratch

When starting a new einmo suite with no baseline, every input is missing
from `output/` on the first run. The agent looks at what was generated,
accepts it, reviews it, and records the review:

```bash
# First run -- generates generated/; output/ and checked/ are empty:
cargo test -- dev_compliance_output_matches_checked
# Expected: the output gate reports every file.

# Look at the generated results:
einmo body dev_suite/generated/first_test.einmo
einmo body dev_suite/generated/second_test.einmo

# Accept them as the baseline, then record the review (the computer key is
# used by default for both):
einmo promote generated to output dev_suite/
einmo promote output to checked dev_suite/

# Commit both baselines. generated/ stays gitignored:
git add dev_suite/output/ dev_suite/checked/
git commit -m "Add einmo baselines for dev_suite"

# Now the test passes:
cargo test -- dev_compliance_output_matches_checked
```

### The default key in configuration

`TestConfig::new(work_dir)` sets the `generated`, `output`, and `checked`
stage passphrases to `""` (the empty string). This means the test runner signs
with the well-known computer key. An `einmo.toml` in the work directory can
override this:

```toml
# dev_suite/einmo.toml
[signing]
generated = ""
output    = ""
checked   = ""
```

Or, to use a shared team key for development (so team members can promote
without prompting):

```toml
[signing]
checked = "team-dev-shared-passphrase"
```

> **Corrected 2026-08-13.** Earlier revisions of this section documented a
> `[signing.<stage>]` table with a `passphrase = "..."` key. **That form does
> not work and never did** — einmo reads `[signing]` with one string value per
> stage name, and silently ignores a nested table. The failure is quiet and
> the wrong way round: a suite configured the documented way signs with the
> well-known **computer key** while its author believes a team key is in use.
> If you have an `einmo.toml` written against the old text, convert it and
> re-check the stamps with `einmo show`.

The passphrase is resolved through the cascade: CLI `--passphrase` > env
`EINMO_PASSPHRASE` > `einmo.toml [signing]` > interactive prompt. For
development, the empty passphrase is the default and requires no
configuration.

---

## Last Updated

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"What a review session signs" rewritten after an independent
review of it: the plan digest is compared at execution and covers the
destination; decisions with no recorded hash, or withdrawn or changed, are
skipped; the page's decisions name what was on screen; the terminal plan
prints effect and hash; and the one case that signs other bytes (adding a
stamp to an existing same-content destination) is stated.

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Session persistence and crash recovery": a resumed decision
is held to the bytes it was made on (the journal records their hash), and
the plan names a decision whose artifact has changed since.

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §gates: promoting to verified with a key the suite does not
name as a reviewer's now warns, in the CLI and the review page.

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: After an end-to-end test of `jia` found ten bugs: `--filter`
described as it now works (glob with `*`, else substring); `serve
--session` and the journal name; the TUI keys table split into vim keys
and prompt keys; `promote … to flagged` and "every subcommand accepts
`--json`" corrected; the stdin example uses `printf`.

**Date**: 2026-12-30 (merged, 2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: `einmo what-if` merged into `jia` on the maintainer's word;
einmo is 0.0.7.

**Date**: 2026-12-30 (prototype branch)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: CLI table: `einmo what-if` — on the `eimp-22-whatif-prototype`
branch only.

**Date**: 2026-12-30 (merged)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The review-coverage and post-quantum prototypes were merged
into `jia` on the maintainer's word of 2026-12-30. Their sections no
longer say "on the branch"; the post-quantum section says the stamp format
is accepted as built and that older versions of einmo refuse such a file.

**Date**: 2026-12-30 (prototype branch, after its independent review)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The coverage view and table sections rewritten for what the
review changed: "same as the destination" counts only where a named key
signed it there; "served" in place of "opened"; unreadable sources counted;
names quoted; the JSON table renderer removed and the table rules tightened.

**Date**: 2026-12-30 (prototype branch)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "What a batch rests on: the coverage view" and "A result
that is a table, shown as a table" — on the
`eimp-22-review-coverage-prototype` branch only; `EIMP-22` remains a draft.

**Date**: 2026-12-30 (prototype branch)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "An agent that someone answers for: delegations and
claims" — on the `eimp-12-agent-identity-prototype` branch only; `EIMP-12`
remains a draft.

**Date**: 2026-12-30 (prototype branch)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: On the `eimp-91-stamp-format-prototype` branch: "Requiring it"
rewritten — a post-quantum key is named by the SHA-256 of the whole key,
and `reviewer_key_prefix` may be a list; the migration step and the
`einmo.toml` chain rule say so; "what it does not do" now states that a
post-quantum stamp protects nothing until `minimum_suite` is set.

**Date**: 2026-12-29 (prototype branch)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "Prototype: a post-quantum stamp (`einmo restamp`)" —
on the `eimp-91-stamp-format-prototype` branch only; `EIMP-91` remains a
draft.


**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: `section_signer_prefix` must be the whole 128-character seal
key (D108); the example showed half of one.

**Date**: 2026-12-29 (10)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Configuration Precedence" rewritten for the maintainer's
decision of 2026-12-29: every `einmo.toml` from the repository root down
applies, and a nearer file cannot lift a restriction set above it.

**Date**: 2026-12-29 (9)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"A stamp's name and what it signs": an artifact must be
byte-for-byte what einmo writes (maintainer decision of 2026-12-29).

**Date**: 2026-12-29 (8)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Which library verification function to use, beside the
mention of `verify_bytes` and `verify_all`.

**Date**: 2026-12-29 (7)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Configuration Precedence": only the nearest `einmo.toml`
above a suite is read, and the note einmo prints when it stands in for one
farther up. §"What a review session signs": the same guarantees from the
command line (`promote … to verified`, `execute --plan`).

**Date**: 2026-12-29 (6)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: `confirm-signatures --stage <name>` in the release example.

**Date**: 2026-12-29 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The signature table no longer overstates the `compiled` and
`configured` stamps; `einmo show --full-keys` documented there.

**Date**: 2026-12-29 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The gate's comparison counts a section only one stage holds;
the output gate fails when its own run fell short (`not_regenerated`);
`confirm-signatures --require-all` needs a 32-character key prefix, an
existing path and at least one artifact (example updated).

**Date**: 2026-12-29 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"What a review session signs" (decisions tied to a
content hash, execute tied to the plan shown, owner-only socket, passphrase
kept off command lines, and what is not covered); §"A stamp's name and what
it signs" gains the required shape of `timestamp` and `produced_by`.

**Date**: 2026-12-29 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: A stamp line must be exactly as einmo writes it (§"A stamp's
name and what it signs").

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The verified gate fails when verified artifacts exist and no
`reviewer_key_prefix` is configured (maintainer decision, 2026-12-29).

**Date**: 2026-12-28 (56)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Naming a case whose input is itself called `*.einmo`.

**Date**: 2026-12-28 (55)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Interrupting einmo under a time limit stops its evaluators.

**Date**: 2026-12-28 (54)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The review plan says what each promotion replaces.

**Date**: 2026-12-28 (53)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Status, producer and signers shown beside a body under review.

**Date**: 2026-12-28 (52)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The review page's diff view.

**Date**: 2026-12-28 (51)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Flags and what they say are shown by `einmo list`, the review
page and the vim client.

**Date**: 2026-12-28 (50)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: How to open the review page in a browser; its keys;
`scripts/review_page_browser_check.js`.

**Date**: 2026-12-28 (49)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: `scripts/review_page_check.js`.

**Date**: 2026-12-28 (48)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Signing for `verified` says first what it will sign" — a
suite that changes during the prompt.

**Date**: 2026-12-28 (47)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"What a reviewer is shown cannot drive the terminal" — the
wider character set and what it cannot cover.

**Date**: 2026-12-28 (46)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"What a case may be named" — backslashes.

**Date**: 2026-12-28 (45)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Testing any program from the command line" — the time limit
stops a `--command` evaluator.

**Date**: 2026-12-28 (44)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Testing any program from the command line" — output that is
not UTF-8.

**Date**: 2026-12-28 (43)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The review plan's `evaluator_errors`.

**Date**: 2026-12-28 (42)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Signing for `verified` says first what it will sign" — the
evaluator-error list and the live-review-session note.

**Date**: 2026-12-28 (41)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: `producer` describes the suite's checkout, not the directory
einmo was run from.

**Date**: 2026-12-28 (40)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"The path must be a suite" — the review server and
`TestConfig::ensure_is_suite`.

**Date**: 2026-12-28 (39)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"Signing for `verified` says first what it will sign".

**Date**: 2026-12-28 (38)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"What a reviewer is shown cannot drive the terminal" — the
browser review page.

**Date**: 2026-12-28 (37)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"What a reviewer is shown cannot drive the terminal".

**Date**: 2026-12-28 (36)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"The path must be a suite".

**Date**: 2026-12-28 (35)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"Naming a case that is not at the stage".

**Date**: 2026-12-28 (34)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"An artifact must be signed at the stage it sits in" — the
`NOT-SIGNED-HERE` status in listings.

**Date**: 2026-12-28 (33)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"A setting einmo does not know is an error".

**Date**: 2026-12-28 (32)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"What a case may be named".

**Date**: 2026-12-28 (31)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"The directory name `flagged` is reserved".

**Date**: 2026-12-28 (30)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"An artifact must be signed at the stage it sits in":
unsigned envelopes refused, `missing-stage-stamp`, promotion's refusal, and
exactly which bytes the signatures do not cover.

**Date**: 2026-12-28 (29)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Running specific tests" — the end-to-end tests of the binary
(`tests/cli.rs`) and how to run them.

**Date**: 2026-12-28 (28)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: `with_separator` row — what a separator may contain.

**Date**: 2026-12-28 (27)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"A stamp's name and what it signs".

**Date**: 2026-12-28 (26)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Testing any program from the command line" — what a failing
evaluator looks like in `einmo generate`'s output (`!`, counted).

**Date**: 2026-12-28 (25)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Flagging" — the accepted spellings of a case name; `compare`
and `verify` also refuse an unknown name.

**Date**: 2026-12-28 (24)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Flagging" — options after file names; unknown file names are
errors.

**Date**: 2026-12-28 (23)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Flagging" gains "Resolving a flag": how a flag is removed, and
that no command does it yet.

**Date**: 2026-12-28 (22)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"`einmo generate` writes what the output gate compares".

**Date**: 2026-12-28 (21)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"Unsigned text after the signatures"
(`unsigned-text-in-stage`).

**Date**: 2026-12-28 (20)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"What promotion refuses to sign".

**Date**: 2026-12-28 (19)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"`[suite] name`" (opt-in; `signed-for-another-suite`).

**Date**: 2026-12-28 (18)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"An artifact filed under another case's name"
(`filed-under-another-name`).

**Date**: 2026-12-28 (17)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: No section text changed; behaviour now matches what §"einmo.toml"
already says — stage passphrases set in a crate-wise file fall through when a
per-suite file leaves them unset. The review server's execute response carries
the short-passphrase warning, and a newer-format artifact's error no longer
begins "malformed".

**Date**: 2026-12-28 (16)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"Einmo does not write outside the suite": artifact and seal
writes refuse symbolic links below a stage directory and are atomic.

**Date**: 2026-12-28 (15)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"The reviewer's key signs only at the verified stage": a
stamp's signature does not cover its stage name, timestamp or version, what
follows from that, and the guard einmo now applies.

**Date**: 2026-12-28 (14)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Config section — wrong-typed `[signing]` values and two config
files for one suite are errors; the repository-wide file is found from any
working directory; a stored passphrase is public wherever it is written.

**Date**: 2026-12-28 (13)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"Choosing the reviewer's passphrase": a reviewer's
passphrase can be guessed offline from any signed artifact, with measured
costs, and the new advisory warning for short passphrases.

**Date**: 2026-12-28 (12)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"How long a key prefix must be": configured key prefixes
must be at least 32 lowercase hex characters, and why. Replaced the short
prefixes in the `[signing]` examples with full keys.

**Date**: 2026-12-28 (11)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: `einmo verify` now says "N of M file(s) readable and correctly
signed" (a newer-format file is unreadable, not wrongly signed). Noted that a
seal under an unknown algorithm is reported as unknown, not broken.

**Date**: 2026-12-28 (10)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"An artifact written by a newer einmo": such an artifact
now fails the gate as *newer* with the remedy "upgrade einmo", instead of as
tampered with the remedy "regenerate".

**Date**: 2026-12-28 (9)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"Promotions for cases that were never opened" under Review
Server: the plan now names promotions whose source artifact the session never
served, and what that does and does not show.

**Date**: 2026-12-28 (8)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Documented `einmo compare --diff`, which shows the differing
sections line by line and announces whitespace-only differences.

**Date**: 2026-12-28 (7)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Documented the opt-in `[signing] checker_key_prefixes`
(`TestConfig::with_required_checker_keys`): the checked gate can require a
stamp from a named, non-public key.

**Date**: 2026-12-28 (6)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New §"Sealing the verified stage (post-quantum)": the opt-in
`section_signer_prefix` requirement and the `einmo seal` command, with what a
seal adds and does not establish. Corrected the claims section, which said no
gate consumes `.section.sig`: that is now the default, not the only case.

**Date**: 2026-12-28 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Verified gate — documented the new check that rejects a
`stage:verified` stamp from any key einmo can show to be public (passphrase
stored in `einmo.toml`, or the stock build key), and its limit.

**Date**: 2026-12-28 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added `einmo census` to the CLI table.

**Date**: 2026-12-28 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Documented two changes to configuration handling. New optional
`[signing] verified_source = "interactive"` (the guard rail from `EIMP-02`
§S.3), with its limits stated. An `einmo.toml` that exists but cannot be
parsed is now an error at every gate and promotion; it was previously ignored
whole, silently dropping `reviewer_key_prefix` with it. Corrected the
`[signing]` example, whose bare `verified` line was itself invalid TOML.

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Documented three CLI output changes made for the person reading
them. `einmo verify` now ends with a verdict line that agrees with the exit
code (new §"Reading a gate's result"); it previously printed "verified N
file(s), 0 failure(s)" above the problems that failed the gate. `einmo list`
distinguishes `incomplete` from `differ` (CLI table). `compare --root-cause`
explains its line.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: EIMP-41 integration — the README now states today's integrity
claims, checked by tests. Added §"Current integrity claims and boundaries"
(what each gate and signature establishes, and what it does not, including
the difference between a verified gate with and without a configured reviewer
key). Corrected the intro (four stages; signatures identify keys, not people),
the verified-gate section (a stamp is required, every stamp is evaluated), the
key-model paragraph (what the passphrase score is and is not), and the
`TestConfig` API table (`new(work_dir, level)`). Added machine-checked
`eimp41:stage-order` and `eimp41:legal-transitions` markers. **Rewrote the
three appendix examples**, which called an API that no longer exists
(`TestConfig::new` with one argument, `EinmoSuite::new(config).evaluate_all`),
described a three-stage flow, cited a `derive-pubkey` subcommand that does not
exist, and gave a wrong computer-key prefix (`a4c2e6b0`; it is `5b846599`).
Every Rust example is now compiled by `zweimomo/tests/readme_examples.rs`.
Removed the claim that this repository's `zweimomo` ships a Charmer
perspective.

**Date**: 2026-12-16
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Running specific tests" — the full `just` gate now takes ~1 min
(dependencies are compiled optimized in dev/test builds), down from ~6 min.

**Date**: 2026-09-04
**Updated By**: OpenAI Codex (GPT-5)
**Changes**: EIMP-11 Phase 1C forward-graph correction: documented the three
adjacent promotions and removed the obsolete `output to verified` shortcut.

**Date**: 2026-08-13 (3)
**Updated By**: Claude Code (Opus 5)
**Changes**: Restructured so the **primary** use case leads. Added
§"Using einmo in a Rust project" — suite layout with the `generated/` gitignore
line, the `Evaluator` impl and `#[test]`, `cargo test`, what to do when the
gate goes red (compare → inspect → promote → review), and a CI section stating
plainly that **CI must never promote** (a machine that promotes automatically
turns a red gate into a rubber stamp) and that two of the three gates need no
build at all. Then §"Testing any program from the command line" for the
generic `--command` path, explaining that `--command` *is* the interface to
the system under test: one run per input, source on stdin, stdout becomes
OUTPUT.
The old §Quick Start is removed — the Rust section supersedes it and said less.
Both new sections were verified rather than written from memory: the Rust
example was **compiled against the real API** as a temporary test target, and
every command in the CLI walkthrough was **executed**, including the recorded
artifact (`2 + 3 * 4` → `14`) shown in the text.

**Date**: 2026-08-13 (2)
**Updated By**: Claude Code (Opus 5)
**Changes**: EIMP-01 landed, so the "What Passing Means" section's status
marker is **removed** — it now describes einmo as it ships. Every claim in it
was re-verified against the implementation first: the named signatures against
`stage.rs`/`signature.rs`, the compared sections against `compare.rs`, and
**every command executed** on a scratch suite (the two that should exit
non-zero did, and went green after their promotion).
Four commands were wrong as written and are fixed: `einmo verify --level
output` now needs `--command`, and `compare`/`promote` examples were missing
their `<work_dir>`.
"The Three Stages" becomes **The Four Stages**, with `generated/` and a
committed column; the `flagged/` note, the insta-migration directory tree, the
CLI table (`generate`, `retract`, the legal promotion pairs, `verify --level`),
Quick Start, and Catastrophe Crumb Defense all updated for the new model.
Quick Start also now explains that `all_output_written_and_verified()` folds in
the level's gate, so a suite with no baseline reports `false` correctly.
Added an `einmo.toml` `[signing]` section.
**Corrected a pre-existing defect** found while writing it: the README
documented `[signing.<stage>] passphrase = "..."`, which einmo does not parse.
Verified by experiment — a suite configured the documented way signs with the
well-known computer key (`5b846599`) while its author believes a team key is
in use, and the correct form (`[signing] generated = "..."`) yields a
different key. The old text is called out explicitly rather than quietly
replaced, since anyone who followed it has a suite signed by the wrong key.

**Date**: 2026-08-13
**Updated By**: Sisyphus (mimo-v2.5-pro)
**Changes**: Added **§"Running specific tests"** — the CENTRAL reference for
running one test or a subset of tests (what EIMP plan checkboxes link to):
test selection by name filter (`just test <filter>`, single filter, multi-filter
batch with OR semantics, `--exact`, `--list`), crate scoping (`-p einmo`), and
combined crate+filter batch examples. Command forms live ONLY in this section;
EIMP plans name tests, not commands — so tooling evolution touches one place.

**Date**: 2026-08-11
**Updated By**: Claude Code (Opus 5)
**Changes**: Added the end-user "What Passing Means" section — a cascading
explanation of what a passing suite asserts, from "all three gates pass" down
to the named signatures (`compiled`, `configured`, `stage:*`) and named
sections (`INPUT`, `OUTPUT[i]`, `DIFF`, `COMMENTS`) each gate compares, plus
what is deliberately excluded (the `STAMPS` block and the metadata header, so
two runs an hour apart still match). Also covers the remedy per red gate, the
weak-versus-real distinction between the two promotions, retraction's cascade,
and inspecting `generated/` without touching the baseline. **The section
carries a status marker: it describes the model specified in
`docs/eimp/EIMP-01.md`, which is not yet implemented.** The marker is removed,
and "The Three Stages" updated to four, as part of that EIMP's Phase 7.

**Date**: 2026-08-01
**Updated By**: Sisyphus (mimo-v2.5-pro)
**Changes**: Added "Development" section with cross-reference to the
Developer Guide in `rust_instructions.md`.

**Date**: 2026-07-31 (2)
**Updated By**: Claude Code (Sonnet 5)
**Changes**: `EIMP-7`'s documentation follow-up (§S.9): "The Four Stages"
→ "The Three Stages" — `flagged/` is not a fourth stage, it's a sink
nested inside each of the three real stages (`output/flagged/`,
`checked/flagged/`, `verified/flagged/`). Updated the stage table, the
Flagging section's prose, the same-path-twice rule, the CLI subcommand
table, and the insta-migration directory tree to match.

**Date**: 2026-07-31
**Updated By**: Sisyphus (mimo-v2.5-pro)
**Changes**: Added "Review Server" section documenting the review
architecture (server as backend, TUI as user-facing tool), the three
review modes as server capabilities, TUI client workflow, vim keybindings,
and crash recovery.
