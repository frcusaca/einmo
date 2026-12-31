# EIMP Index

Canonical list of all Einmo Improvement Process documents.

EIMP numbers are little-endian: EIMP-`abcd` sorts by numerical value `dcba`.
`EIMP-0` is a pinned meta-document (the process itself) and sorts first by
convention, outside the 1-indexed sequence. Sort the numbered directory
entries with:

```bash
ls docs/eimp | rev | sort -V | rev
```

---

| EIMP | Title | Status | Created | Author |
|------|-------|--------|---------|--------|
| [EIMP-0](EIMP-0.md) | EIMP Purpose, Process, and Format | Final | 2026-07-29 | Claude Code (Sonnet 5) |
| [EIMP-1](EIMP-1.md) | EinmoReview — a thread-safe review-session object; thin bash, server, and dhtml frontends | Implementing | 2026-07-19 | Atlas (ported by Claude Code (Sonnet 5)) |
| [EIMP-2](EIMP-2.md) | einmo-review-server — a minimal HTTP prototype of the review/sign/promote/flag loop | complete | 2026-07-29 | Claude Code (Sonnet 5) |
| [EIMP-3](EIMP-3.md) | Output-stage drift fails the run; explicit regenerate; multi-signer output stamps | superseded by EIMP-01 | 2026-07-30 | Claude Code (Sonnet 5) |
| [EIMP-4](EIMP-4.md) | Split einmo into core + einmo-review-server, publish both to crates.io at 0.0.6 | Draft | 2026-07-30 | Claude Code (Opus 5) |
| [EIMP-5](EIMP-5.md) | Merkle-tree corpus signing — faster to compute, cheaper to update | Draft | 2026-07-30 | Claude Code (Opus 5) |
| [EIMP-6](EIMP-6.md) | Add structured JSONL logging to the test-run path | Brewing | 2026-07-30 | Claude Code (Opus 5) |
| [EIMP-7](EIMP-7.md) | EinmoCase / EinmoSuite / EinmoDirectory — unify case access behind an EinmoStorage trait | complete | 2026-07-31 | Claude Code (Sonnet 5) |
| [EIMP-8](EIMP-8.md) | Code-review findings — einmo library, review server, and zweimomo | Draft | 2026-07-31 | opencode (z-ai/glm-5.2); Claude Code (Opus 5) |
| [EIMP-9](EIMP-9.md) | The test-tooling contract — one reliable way to run einmo's tests and read the results | Implementing (paused) | 2026-08-01 | Claude Code (Opus 5) |
| [EIMP-01](EIMP-01.md) | A separate generation phase writing an uncommitted `generated/` stage, and validation levels that compare only against their predecessor | Implementing | 2026-08-11 | Claude Code (Opus 5) |
| [EIMP-11](EIMP-11.md) | Reliability hardening, transactional persistence, and documentation reset | Implementing | 2026-08-26 | OpenAI Codex (GPT-5) |
| [EIMP-21](EIMP-21.md) | Paired Python and JavaScript Project Euler answer suites | Draft | 2026-08-27 | OpenAI Codex (GPT-5) |
| [EIMP-31](EIMP-31.md) | Extra-repository verification and assurance | Draft | 2026-09-04 | OpenAI Codex (GPT-5) |
| [EIMP-41](EIMP-41.md) | Integrity and provenance claims, stage semantics, and program decomposition | Implementing | 2026-08-27 | OpenAI Codex (GPT-5); reconciled by GPT-6 |
| [EIMP-51](EIMP-51.md) | Transaction semantics and storage API | Final | 2026-08-30 | OpenAI Codex (GPT-5); reconciled by GPT-6 |
| [EIMP-61](EIMP-61.md) | Recoverable filesystem persistence | Draft | 2026-08-30 | OpenAI Codex (GPT-5); reconciled by GPT-6 |
| [EIMP-71](EIMP-71.md) | Fail-closed operational reliability | Draft | 2026-08-30 | OpenAI Codex (GPT-5); reconciled by GPT-6 |
| [EIMP-81](EIMP-81.md) | Envelope, attestation, and suite-evidence hardening | Draft | 2026-08-30 | OpenAI Codex (GPT-5); reconciled by GPT-6 |
| [EIMP-91](EIMP-91.md) | Cryptographic agility and post-quantum stamp signatures | Draft | 2026-12-28 | Claude Code (Fable 5.2) |
| [EIMP-02](EIMP-02.md) | Evidence of human presence at the verified stage | Draft | 2026-12-28 | Claude Code (Fable 5.2) |
| [EIMP-12](EIMP-12.md) | Identified agents and the signed agent-to-reviewer exchange | Draft | 2026-12-28 | Claude Code (Fable 5.2) |
| [EIMP-22](EIMP-22.md) | Helping the reviewer check their understanding, and recording the review | Draft | 2026-12-28 | Claude Code (Fable 5.2) |

---

## North star

Set by the maintainer on 2026-12-28: **einmo is to become the state of the
art in human-certified verification of software.** Four pillars, in the
maintainer's words, each with where it stands. "Stands today" is read from
the code and from `README.md` §"Current integrity claims and boundaries",
not from intent.

| Pillar | Stands today | Owning EIMPs | Gap with no owner yet |
|---|---|---|---|
| **1. Enforce the human in the loop cryptographically** | The verified gate requires a `stage:verified` stamp on every artifact, rejects the well-known computer key in any position, and matches a configured reviewer key. A passphrase-derived key is the whole of the evidence: without a configured reviewer, any non-empty passphrase passes, and nothing shows a person was present. | **`EIMP-02`** (Draft — a hardware authenticator's touch-gated signature over the attested batch, device enrollment, and an interim rule restricting where the verified passphrase may come from); `EIMP-81` §S.5 (reviewer authorization as an explicit allowlist policy); `EIMP-41` (stating the boundary honestly — integration done, awaiting sign-off) | None beyond `EIMP-02`'s open questions. Its stated limit stands: a touch proves presence, not comprehension. |
| **2. Make human verification easier — visual, sensual, comprehensive** | Review server, TUI client, and a four-pane page (`EIMP-1`, `EIMP-2`); perspectives; `compare --root-cause`. The dhtml frontend is backburnered and knowingly stale since the fourth stage. | **`EIMP-22`** (Draft — a coverage view before attesting, prediction prompts, rendered perspectives for pictures/tables/sound, and a signed review record); `EIMP-1` (review loop — awaiting sign-off); `EIMP-31` (assurance stories and human-responsibility design, Draft). Done 2026-12-28 outside any EIMP: `verify` ends with a verdict matching its exit code, and `list` separates `incomplete` from `differ`. | None without an owner, but `EIMP-22` is one *reading* of this pillar and asks the maintainer to confirm or correct it before anything is built. Reviving the page for four stages is an open question there. |
| **3. Mediate between a responsible, cryptographically identified agent and the human reviewer** | Every agent signs with one well-known public key, so an agent's stamp identifies no agent and anyone can produce it. The justification an agent owes for `output to checked` ("statement by statement") has no signed home. | **`EIMP-12`** (Draft — per-agent keys accepted only under a principal's signed delegation, a structured review claim including what was *not* checked, and the reviewer's attestation or flag bound to it); `EIMP-81` §S.4 (immediate-predecessor evidence) | None beyond `EIMP-12`'s open questions. Its stated limit stands: a key identifies a credential someone answers for, not which model ran. |
| **4. Post-quantum secure, tracking national standards, with an upgrade path** | Stamps are Ed25519 and do not name their algorithm. The optional stage section signature is SLH-DSA (FIPS 205) but no gate consumes it. | **`EIMP-91`** (Draft — suite identifiers, a hybrid Ed25519 + ML-DSA suite, re-attestation, deprecation schedule); `EIMP-81` §S.3 (versioned grammar it extends); `EIMP-5` (Merkle section signing) | None beyond `EIMP-91`'s open questions (KDF standard alignment, trusted timestamps). |

**State at the end of 2026-12-28.** The "Stands today" column above was
written that morning. Since then, without any Draft changing status, these
landed on `jia` — each opt-in or a correction, none changing the signed
format (details in `README.md` and
`EIMP-41.workfile.evidence-ledger.md` D21–D33):

| Pillar | Landed | Known weakness still open |
|---|---|---|
| 1 | Verified gate rejects every publicly derivable key, including a passphrase stored in any `einmo.toml`; key prefixes must be at least 32 hex characters; `verified_source = "interactive"`; the reviewer's key is refused below `verified`; an unreadable or wrongly typed config is an error; non-lowercase key spellings no longer verify | **A stamp does not sign its own stage name, timestamp or producer** (D31): a reviewer's `checked` signature can be re-labelled `verified`. **A reviewer's passphrase can be guessed offline** because the key-derivation salt is fixed (D29). With no reviewer configured, any private key passes. All three need a format or default change. |
| 2 | `verify` verdict line; `list` states; `compare --diff` with invisible-difference notes; the review plan names promotions for cases never opened | Coverage view, prediction prompts, rendered perspectives and the signed review record are unbuilt (`EIMP-22`). |
| 3 | `checker_key_prefixes` (named, non-public checker keys at the checked gate); `einmo census` | Identity by configuration only; no signed delegation and no signed review claim (`EIMP-12`). |
| 4 | `einmo seal` and `section_signer_prefix` (required SLH-DSA seal over `verified/`); a newer format version or unknown seal algorithm is reported as *newer*, not tampered; both candidate ML-DSA libraries pass NIST's sample vectors and the composite vector | Per-stamp signatures are still Ed25519 with no algorithm field; no suite registry (`EIMP-91`). |

Also that day: the first dependency advisory audit (D26) and a fix for
artifact writes following symbolic links out of the suite (D32).

Every pillar has an owning Draft. None of the Drafts is implemented, and all four are
the maintainer's to accept, amend, or reject. `EIMP-22` differs from the
others in kind: the cryptographic drafts propose mechanisms for goals that
are clear, while `EIMP-22` proposes a *meaning* for "comprehensively check
their understanding" and may simply be the wrong one.

`EIMP-91`, `EIMP-02`, and `EIMP-12` are designed together, because all three
change what a key *is* in einmo: a suite-specific key, a key that proves
presence, and a key that names an accountable agent. With `EIMP-81`, and
`EIMP-22`'s review record, they share **one protocol decision gate**, so the signed format changes once. Each
also has a first phase that changes no signed byte and can proceed as soon
as its EIMP is `Final`:

| EIMP | Phase needing no format change |
|---|---|
| `EIMP-91` | Golden vectors (done 2026-12-28) and the internal suite registry |
| `EIMP-02` | Restricting the verified stage's passphrase to the interactive prompt |
| `EIMP-12` | One signer classification replacing scattered computer-key checks |
| `EIMP-22` | Coverage view, prediction prompts, and rendered perspectives (needs `EIMP-1` complete) |

Sequencing against the sprint below is unchanged: the review loop and the
four-stage model sign off first, then publication (`EIMP-4`). What changes is
the argument for *when* the format work lands — a published crate with users
makes every signed-format change a migration, so the protocol gate is cheaper
before `EIMP-4` uploads than after.

### How well the tests guard the code (2026-12-28)

Every source file of the `einmo` crate has been through mutation testing
once (`cargo-mutants`; evidence D44–D51): about 1,200 small deliberate
breakages, each run against the whole test suite. 182 went unnoticed. What
they showed, and what was added:

| Found | Fixed by |
|---|---|
| No automated test ran the `einmo` binary: eleven commands could be replaced by "do nothing, exit 0" | `tests/cli.rs`, twelve end-to-end tests |
| The passphrase check on promotion to `verified` had no test | Tests that it refuses, and only where it should; **the score itself is decision 16** |
| The seal's header (stage, algorithm, file names) was untested | A byte-for-byte pin |
| The single-threaded evaluation path was untested | Serial-path tests of every limit |
| A stamp's name and role were never checked against each other | Refused when read (D44) |
| A separator containing a space wrote unreadable artifacts | Refused when written (D45) |

Known survivors: four reachable only from a terminal (the passphrase
prompt), and a handful judged equivalent, each named in the ledger. Only two
of the seven batches were re-run in full after their tests were added; the
others were confirmed by re-applying a sample by hand.

### What trying to break it by hand found (2026-12-28)

After the mutation campaign, einmo's binary was fed awkward and hostile
input by hand in scratch suites, and the day's changes were then read by a
second agent that was given the diff and not the conclusions. Each finding
below was seen with the real binary before it was fixed; the evidence
ledger entries are D56–D84 in `EIMP-41.workfile.evidence-ledger.md`.

| What went wrong | Now | Ledger |
|---|---|---|
| A gate passed with a case missing: a file name containing a backslash (Linux) or a newline was generated under one name and looked for under another | Such a name is refused, naming the file | D56, D74 |
| A misspelt `einmo.toml` setting silently removed the reviewer requirement and the verified gate passed | An unknown section or key, or a value of the wrong type, stops every gate | D57 |
| An `einmo.toml` in any directory above a suite could supply the verified passphrase unnoticed | Announced at signing; how far up to look is decision 17 | D58 |
| A result could make the reviewer's screen show something other than what was signed (escape sequences, direction overrides, invisible characters) | Shown as visible marks in the terminal and on the review page | D62, D75 |
| The reviewer was asked for a passphrase before being told what it would sign | The cases are listed first, with what each does at `verified` and which record an evaluator error; a suite that changes during the prompt is not signed | D63, D68, D76 |
| Evaluator output that was not valid UTF-8 was altered, then signed | Refused for that case | D69 |
| `generate --command` hung for ever on an input larger than a pipe; the time limits labelled or silently dropped cases instead of limiting | Fixed; a limit stops the evaluator; a run cut short fails and says so | D70–D72, D77 |
| Commands reported success over nothing: a mistyped suite path, a named case not at the stage, a stage directory given as the suite | Refused | D60, D61, D64 |
| The signed `producer` field named a commit of whichever repository einmo was run from | The suite's own checkout | D65, D66 |
| The review page could not open any case in a sub-directory, sent `%41` in a name as a different case, and reported every successful decision as an error | Fixed; the page's script now has a check that runs it against a live server | D78 |
| No ordinary browser could open the review page (it demanded a header a browser cannot send); its status line and toast covered the buttons; the keys its buttons name did not exist | Fixed, and re-run in headless Chromium. **The page itself is now served without the token** — see D80; the maintainer may prefer another way | D79, D80 |
| A flag, and the reason written with it, was shown nowhere a case is listed | `einmo list`, the review page and the vim client now show both, marked as unsigned | D81 |
| The review tools showed a body without its status, its producer or who had signed it — a reviewer could not tell that an earlier stage was signed by the computer key; the page's diff showed one comparison, signs reversed | Both shown now: provenance above each body, and a diff per promotion; the plan also says which promotions replace a signed result | D82, D83, D84 |

One of the second agent's findings was a regression made the same day: a
change of order that could print a passphrase read from standard input. It
was fixed before any release. That is the argument for having every batch
of changes read by someone who did not write it.

What this does not show: none of it was run on Windows or macOS, the review
page has been opened in one browser only (headless Chromium, D80), and
nobody outside this session has tried to break einmo.

### Decisions awaiting the maintainer

Collected 2026-12-28 so they survive the session that raised them. Each is a
change to the signed format, to a default, or to an EIMP's status — none is
an agent's to make. "Recommendation" is the drafting agent's, with its
reason; evidence is in `EIMP-41.workfile.evidence-ledger.md` under the D
number given.

| # | Decision | Recommendation | Unblocks |
|---|---|---|---|
| 1 | **A new stamp format** (`EIMP-91`): a stamp that signs its own stage name, timestamp, producer and suite identity, names its algorithm, and is a composite of ML-DSA-65 and Ed25519 | Accept. It is the only cure for D31 (a `checked` signature re-labelled `verified`) and D36 (a review replayed in another suite), and it is pillar 4. ML-DSA-65 rather than -87 because RFC 10073 pairs only -65 with Ed25519; both candidate libraries pass NIST's sample vectors | Pillars 1, 3, 4; the shared protocol gate with `EIMP-81`, `-02`, `-12`, `-22` |
| 1a | **Maintainer, 2026-12-29: prototype `EIMP-91` on a branch.** The format is to be built on a separate branch with tests and test vectors; `jia` and the EIMP's `Draft` status stay as they are until the maintainer has reviewed the code. This is not acceptance of decision 1 | — | A reviewable implementation |
| 1b | **Maintainer, 2026-12-29 (second set of answers).** (i) `EIMP-91`: keep the prototype on its branch; the maintainer will review it. (ii) `EIMP-02` and `EIMP-12`: prototype both on branches, as with `EIMP-91` — tests, `jia` and the `Draft` statuses untouched, nothing merges before the maintainer has reviewed the code. Not acceptance of either. (iii) A reader refuses any artifact not byte-for-byte in einmo's canonical form: decided yes, implemented the same day (D106). (iv) Decision 17: read every `einmo.toml` from the suite up to the repository root, the stricter setting winning | — | Reviewable implementations; closes D98 |
| 1c | **Built 2026-12-29, awaiting the maintainer's review — three prototype branches, none merged, all three EIMPs still `Draft`.** Each branch carries a workfile listing what it holds, how to run it, every choice made, and what is not built: `eimp-91-stamp-format-prototype` → `docs/eimp/EIMP-91.workfile.gate-evidence.md` §"The prototype branch"; `eimp-12-agent-identity-prototype` (built on the `EIMP-91` branch) → `docs/eimp/EIMP-12.workfile.prototype.md`; `eimp-02-human-presence-prototype` (built on `jia`; changes no artifact's format) → `docs/eimp/EIMP-02.workfile.prototype.md`. **Decided by the maintainer 2026-12-30 and built on the branches:** `reviewer_key_prefix` may be a list naming the reviewer's key under each signature suite (`EIMP-91` branch); a reviewer-signed, numbered roster of delegations (`EIMP-12` branch) and of enrolled devices (`EIMP-02` branch), so that deleting a revocation or removal brings nothing back (an older roster restored with its files is still not detected). D108 on `jia` is kept. **The `EIMP-91` branch was attacked the same way and a forgery was found and fixed** (anyone could make a post-quantum key the gates read as the reviewer's; a composite key is now named by the hash of the whole key, which means migration changes `reviewer_key_prefix`): `docs/eimp/EIMP-91.workfile.gate-evidence.md` §"A second independent review". The same shape on `jia` (the seal's signer) is ledger entry D108, `docs/eimp/EIMP-41.workfile.evidence-ledger.md`. **Both `EIMP-12` and `EIMP-02` branches were attacked by an independent reviewer on 2026-12-29**: each workfile has a section "Independent review" listing what was reproduced and fixed, and what is open because it needs a design decision (chiefly: a revocation or removal is undone by deleting its file; a claim can be backdated; one touch covers everything pending). A fourth, **made without asking** on the pattern of the other three: `eimp-22-review-coverage-prototype` (built on `jia`; `EIMP-22` §S.3 only, a coverage view before confirming; no format change) → `docs/eimp/EIMP-22.workfile.prototype.md`. The `EIMP-02` prototype was checked against `ssh-keygen` and **not with a real security key** **Prepared for merge, 2026-12-30 (the maintainer: "prepare a merge … do them all progressively"; merging, and each EIMP's status, remain the maintainer's).** Each branch is level with `jia`, passes fmt, clippy, rustdoc and all tests (`eimp-22-review-coverage-prototype` 721, `eimp-02-human-presence-prototype` 729, `eimp-91-stamp-format-prototype` 757, `eimp-12-agent-identity-prototype` 783), has its README section, and its workfile has a section "If this branch were merged: what changes, and for whom". Each EIMP's specification gained the rules its independent review produced (`EIMP-22.md` §S.3 and §S.5, `EIMP-02.md` §S.6a, `EIMP-91.md` §S.8, `EIMP-12.md` §S.7a), and each plan names the branch's real tests and says under each phase what the branch has built; no plan box is checked and no STOP gate is answered. The `EIMP-22` branch had its own independent review on 2026-12-30: nine findings, two of them serious (the coverage view called a case unchanged whoever had put it at the destination; "opened" was reached with nothing displayed), fixed or listed in `EIMP-22.workfile.prototype.md` §"Independent review". Order matters: each branch merges into `jia` cleanly alone, but any two conflict with each other (README.md always; the `EIMP-02` branch with the `EIMP-91` and `EIMP-12` branches also in `src/config.rs`, `src/einmo_suite.rs`, `src/lib.rs`, `tests/cli.rs`), so after one is merged the others must be brought level again; and the `EIMP-12` branch contains the `EIMP-91` branch. **Decided by the maintainer, 2026-12-30 (later): two merged, two not.** (1) "Yes, merge it": `eimp-22-review-coverage-prototype` merged into `jia`. (2) "Accept post-quantum, merge it": the claim-stamp format is accepted as built and `eimp-91-stamp-format-prototype` merged into `jia`; what that settles item by item, and that the deprecation dates and a cryptographer's review are still owed, is in `EIMP-91.md` §S.9. (3) "Wait for a real key": `eimp-02-human-presence-prototype` stays on its branch until the maintainer has tried it with a physical security key. (4) `eimp-12-agent-identity-prototype` stays on its branch; its statement record is not accepted. (5) The reading of the goal in `EIMP-22`: "It's close", and wider — understanding by every means (visualization, interacting with code, what-if changes, summary statistics, theorems about the program, sound where it helps); recorded verbatim in `EIMP-22.md` §Open Questions, and that specification is yet to be revised to it. `jia` after both merges: 764 tests, fmt, clippy and rustdoc clean. Neither EIMP's `status` line was changed. **After that answer, 2026-12-30:** `EIMP-22.md` was revised to the wider reading (§S.9–§S.14: what-if runs, summary statistics, statements over many cases and theorems, working with the code from inside the review, sound; unreviewed), and its plan gained Phases 5–7. A first prototype of §S.10, `einmo what-if`, is on the branch `eimp-22-whatif-prototype` (not merged; the maintainer was not asked first; 770 tests; choices in `EIMP-22.workfile.whatif.md` on that branch). It had an independent review the same day: eleven findings, the worst being three ways a run could write into the suite it said it had only read; ten fixed, and what is open (a run killed by a signal leaves a suite-shaped directory) is listed in that workfile. **Decided by the maintainer, 2026-12-30 (third set):** "Yes, merge it" — `einmo what-if` merged into `jia`; "Bump to 0.0.7" — done, not published; agent identity: "Leave it, I'll read it"; what to build next for `EIMP-22` §S.11–§S.13: "do all one after another" — statements over cases, summary statistics, what-if in the review page, pictures and graphs, each as a prototype on a branch. **Built 2026-12-30/31, each on its own branch, none merged:** `eimp-22-statements-prototype` (`einmo state`; independently reviewed, 13 findings, see `EIMP-22.workfile.statements.md` on that branch); `eimp-22-stats-prototype` (`einmo stats`, on top of statements; independently reviewed 2026-12-31, 10 findings, see `EIMP-22.workfile.stats.md` there); `eimp-22-pane-prototype` (what-if in the review page — the server runs an evaluator for the first time, with the command from a `--what-if-command` flag and not from `einmo.toml` as §S.13 has it; independently reviewed, 12 findings, see `EIMP-22.workfile.pane.md` there); `eimp-22-charts-prototype` (bars and pictures in the page; adds `img-src data:` to the page's policy; independently reviewed 2026-12-31, 12 findings, see `EIMP-22.workfile.charts.md` there — it no longer guesses a heading row and shows only pictures that cannot move or change with the window). A fifth, not asked for by name: `eimp-22-predict-prototype` (the prediction prompt of §S.4 — input shown, result withheld until the reviewer says what they expect; off by default, nothing recorded; see `EIMP-22.workfile.predict.md` there; independently reviewed 2026-12-31, 6 findings). Each is the maintainer's to merge or discard. | — | The maintainer's review of each branch's numbered choices |
| 2 | **Evidence a person was present** (`EIMP-02`): a hardware authenticator's touch-gated signature; meanwhile a per-reviewer key-derivation salt | Accept the hardware path; decide the salt with decision 1, since it changes derived keys. Today a reviewer's passphrase can be guessed offline (D29) | Pillar 1 |
| 3 | ~~Should the verified gate fail when no `reviewer_key_prefix` is configured?~~ **Decided 2026-12-29: yes.** Implemented the same day (D88): a suite holding verified artifacts with no reviewer named fails with `no-reviewer-key-configured` | — | Done |
| 4 | `EIMP-12` (agent identity, delegation, the signed review claim) | Accept in principle; it shares decision 1's format change | Pillar 3 |
| 5 | `EIMP-22` (coverage view, prediction prompts, rendered perspectives, review record) | First confirm or correct its reading of "comprehensively check their understanding" | Pillar 2 |
| 6 | **Should a suite name be mandatory?** `[suite] name` is opt-in (D36) | Decide with decision 1, which binds suite identity into the stamp | Pillar 1 |
| 7 | **Should the checked and verified gates compare each artifact's signed INPUT with `input/`?** Only the output gate does, by regenerating | Yes — it is cheap and closes "input edited after review" without an evaluator; but it bends "each gate checks one link" | Pillar 1 |
| 8 | **A command that resolves a flag.** Today the flagged copy is deleted by hand (D41) | Add one; deleting files inside a stage directory by hand sits badly with "never hand-edit" | Pillar 3 |
| 9 | **Evaluator error wording**: drop the `evaluator exited N:` prefix the `--command` path adds | Yes; it is why the Python demo's output gate fails when run from the CLI | Demo suites agree across both paths |
| 10 | Should `verified_source = "interactive"`, a required seal, or named checkers become defaults? Should a short passphrase or an unopened promotion be refused rather than warned about? | Interactive-only: yes. The others: keep opt-in until decision 1 lands | Pillars 1, 2 |
| 11 | Upgrade `ed25519-dalek` to the 3.x line now, or with decision 1 (D26) | With decision 1: one cryptographic change, reviewed once | Clean advisory audit |
| 12 | README §"Current integrity claims and boundaries" wording | Maintainer's to word; it gates `EIMP-41` | `EIMP-41` complete |
| 13 | Sign-off on `EIMP-1` and `EIMP-01` | — | `EIMP-4` (publication), `EIMP-22` |
| 14 | `einmo-tools`: a third published crate, or folded into `einmo`; and `0.0.6` or `0.0.7` as the first published version | Fold in unless something else will depend on it; publish as `0.0.7` after decision 3 | `EIMP-4` |
| 15 | Add CI (none exists): fmt, clippy, tests, `cargo audit` | Yes | Regressions like D39(b) caught before push |
| 16 | **The "passphrase score" printed on promotion to `verified`** (D48). It measures how many bytes the passphrase adds to the compressed verified corpus, per character — so the one-letter passphrase `a` scores `1.0000`, the highest possible, on the line after the warning that it is too short; the check refuses only a passphrase that repeats text already repeating in the corpus | Remove the score, or replace it with a real strength estimate; as printed it tells a reviewer their weakest passphrase is their best | Pillar 1 (a signal reviewers can trust) |
| 17 | ~~How far up should einmo look for an `einmo.toml`?~~ **Decided 2026-12-29: every file from the repository root down, the stricter setting winning; nothing above the root, and nothing above the suite outside a repository.** Implemented the same day (D107). Was:  Today it takes the first one in ANY directory above the suite, to the filesystem root (D58). On a shared machine a file in a common parent — `/tmp/einmo.toml` — can store a `verified` passphrase; a reviewer who runs the promotion without `--passphrase` then signs with a key someone else can derive. The gate catches it only on machines where that file is still present. **Also (D104):** only the nearest file above a suite is read, so a file planted between a suite and the repository's `einmo.toml` replaces it whole, lifting e.g. `verified_source = "interactive"`; einmo now prints a note when that happens, and does not refuse | Stop at the repository root (the first directory holding `.git`); with no repository, read only the suite's own file. And read every `einmo.toml` from the suite up to that root, the stricter setting winning, so a nearer file cannot lift a restriction. Until decided, the promotion now announces a passphrase nobody typed | Pillar 1 |
| 18 | **Review-session signing, found by independent review 2026-12-31** (what was fixed is in README §"What a review session signs"). Left for the maintainer, each a change of behaviour or of a written file: (a) **the journal is unauthenticated** — anything running as the reviewer can append a `decide` line with a new hash; the terminal `plan` now prints the hash to compare by eye, but nothing verifies the journal. (b) **execute does not consult "never served"** — a verified promotion of bytes the session never served is warned about, not refused; the one-shot commands track no serving at all. (c) **adding a stamp to an existing same-content destination** signs the destination's bytes, whose earlier stamps can differ from the source's (`src/case.rs`, the co-sign path). (d) **a plan of only retractions or flags** executes with no `--confirm` and no `--plan`, and a retraction from `checked` also removes the `verified` attestation without the plan listing it. (e) **the default journal directory** is `$TMPDIR/einmo-journal`; if another account creates it first, decisions go unrecorded and that account's files are read on resume. | (a) authenticate entries with a per-session secret kept outside the journal, with decision 1; (b) refuse for `verified` in the page, keep the warning elsewhere; (c) co-sign only when the destination's stamps up to the source's last are byte-identical, else replace — a signing-rule change, review with decision 1; (d) require the plan digest for any plan that removes a verified artifact and list what a retraction cascades to; (e) a per-user state directory, and refuse one not owned by the user | Pillar 1 |

## The jia-sprint (current)

**Goal**: a functioning einmo library and review system, ready for foolish to
depend on it as a normal crates.io dependency instead of the stale vendored
copy at `/yolo/src/einmo`. **The sprint is still running** — what follows is a
rescope, not a wind-down.

### Rescoped 2026-08-11 — traded breadth for a fourth stage

`EIMP-01` adds a stage to a model that had three. That is foundational work:
it touches `Stage`, `ValidationLevel`, `TestConfig`, the promotion and
retraction rules, every surface that enumerates stages, and the integration
suite that exercises all of it. Absorbing it inside the sprint means giving
something up rather than letting the sprint grow, so **breadth was traded for
depth**:

- **Out**: the dhtml frontend. Backburnered, not cancelled — the shipped page
  keeps working and is knowingly left stale when the stage model changes.
- **Out for now**: `EIMP-9`, paused mid-flight; `EIMP-5` and `EIMP-8` stay
  where they were.
- **In**: `EIMP-01` end to end — library, tests, CLI promotion, the server,
  the TUI, and the `zweimomo` upgrade that proves it against real evaluators.

The trade is deliberate. A stage model that is right is worth more than a
frontend, and getting it right *before* `EIMP-4` publishes is the whole
reason it is worth doing now rather than after.

The sprint's EIMPs, in execution order:

**Nothing has been published yet.** The sprint targets `0.0.7` directly, and
API breakage before that point costs nothing — there is no consumer of a
published einmo to keep compatible. Sequencing is therefore driven by what
makes the *work* cheaper, not by release compatibility.

### Now

**Sprint scope: library, its tests, CLI promotion, the server, and the TUI
client. No GUI.** The dhtml frontend is **backburnered** as of 2026-08-11
(`EIMP-1.md` §S.9, `EIMP-1.plan.md` §Phase E) — the page that shipped
2026-07-31 keeps working, but no further dhtml work happens this sprint, and
it is knowingly left stale when the stage model changes.

1. **`EIMP-1`** (Implementing) — **the current focus, and effectively done**:
   77 of 84 plan checkboxes complete. Backburnering Phase E cleared its last
   substantive open item, so what remains is the maintainer-deferred
   `\d`/server-diff vim issue, the `status: complete` flip, and three
   post-EIMP follow-ups. Delivered: the `EinmoReview` surface, `ReviewMode`,
   multi-signer promote, flag semantics, the journal, the TUI-owned private
   server, and `CorpusSigner` on the **existing** byte-join construction
   (§S.11) with the new configurable collation (§S.11a).

### Urgently after `EIMP-1`

2. **`EIMP-8`** (Draft) — code-review findings across the einmo library, the
   review server, and `zweimomo`. 41 tracked findings.
3. **`EIMP-9`** (Implementing, **paused**) — the test-tooling contract.
   **Paused as of 2026-08-11, not deprioritized.** Its purpose is
   load-bearing and easy to mistake for hygiene: einmo's mutation gate has
   **never run to completion** (T1, T2), and mutation testing is the only
   mechanism einmo has for catching a test that *cannot fail*
   (`assert test_results() || True`). That failure mode has occurred in this
   repository, was detected once, and detection was then lost. See
   `EIMP-9.md` §Motivation, first subsection. Ten of forty-two plan
   checkboxes are done.

### Then

4. **`EIMP-01`** (Implementing) — a separate `einmo generate` phase writing the
   uncommitted `generated/` stage, `output/` as a committed baseline reached
   by an explicitly weak promotion, and gates that each compare only against
   their immediate predecessor. Supersedes `EIMP-3`. Changes `Stage`,
   `ValidationLevel`, and `TestConfig` — three of the five symbols `EIMP-4`
   publishes — so it lands before the split. Its Phase 6 updates the server
   and TUI for the fourth stage (**not** the dhtml page, which stays
   backburnered); its Phase 7 upgrades **`zweimomo`**, the integration
   testbed where einmo runs end-to-end against real Boa and pyo3 evaluators.
5. **`EIMP-4`** (Draft) — split into `einmo` + `einmo-review-server`,
   publish both at `0.0.7`, repoint `foolish-ubca` and `/yolo/src/zweimomo`
   at the published crate, delete the vendored copy.

### Completed sprint milestones

- **maintainer performance-verifies the review loop** — an explicit STOP
  in `EIMP-1.plan.md`, and `EIMP-4`'s first gate. **Done 2026-07-31**;
  it found thirteen defects (P0–P12), twelve of them fixed and merged to
  `jia`. The thirteenth, **P1**, was architectural and became `EIMP-7`.
- **`EIMP-7`** (complete) — the layered core: `EinmoCase`/`EinmoSuite`/
  `EinmoDirectory` behind an `EinmoStorage` trait, so `einmo test` and
  `einmo review` stopped maintaining parallel scanning, comparison, and
  promotion implementations. Carried `EIMP-1`'s P1 fix plus a second
  inconsistency found while drafting it (`einmo test` and `einmo review`
  answering differently about the same case).

Explicitly **outside** the sprint, each with its own specification so
nothing is dropped — both land after `EIMP-1`:

- **`EIMP-5`** — Merkle-tree corpus signing: faster to compute, cheaper to
  update. `EIMP-1` ships the byte-join construction, which is correct and
  sufficient at current corpus sizes; this EIMP's plan benchmarks *before*
  implementing, with "not worth merging" a legitimate outcome. Also carries
  the collation conformance harness (§S.1a) — stable-sort an alphabet,
  stable-sort its reverse, assert they agree — normative for every present
  and future `Collation`.
- **`EIMP-6`** (Brewing) — add structured JSONL logging to the test-run path.
  **Rescoped 2026-08-11**: the crash crumb is no longer retired and is now an
  explicit non-goal. `EIMP-01` moves crumb creation into the uncommitted
  `generated/` stage, dissolving the output-tree-pollution argument for
  removal; and a journal is weaker crash evidence unless it also flushes
  before every evaluation, at which point deleting a working crumb buys
  nothing. The prior §S.3 crumb-work freeze is lifted.

---

## Last Updated

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Decisions awaiting the maintainer": added row 18 — the five
review-session signing questions an independent review left open after its
other findings were fixed on `jia`.

**Date**: 2026-12-31 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the prediction prototype has had its independent
review.

**Date**: 2026-12-31 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: a fifth `EIMP-22` prototype branch, the prediction
prompt (§S.4).

**Date**: 2026-12-31 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the stats prototype has had its independent review.

**Date**: 2026-12-31 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the charts prototype has had its independent review.

**Date**: 2026-12-31
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the four `EIMP-22` prototype branches built after the
maintainer's "do all one after another", and where each one's notes are.

**Date**: 2026-12-30 (7)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the maintainer's third set of decisions of 2026-12-30.

**Date**: 2026-12-30 (6)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the independent review of the what-if prototype.

**Date**: 2026-12-30 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: `EIMP-22` revised to the maintainer's wider reading of
the goal, and the `einmo what-if` prototype branch.

**Date**: 2026-12-30 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the maintainer's later decisions of 2026-12-30 — the
`EIMP-22` and `EIMP-91` prototype branches merged into `jia`; `EIMP-02`
waits for a real security key; `EIMP-12` stays on its branch; the wider
reading of the goal for `EIMP-22`.

**Date**: 2026-12-30 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: test counts of the `EIMP-91` and `EIMP-12` branches
after one fix and two tests added the same day.

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the four prototype branches prepared for merge — each
level with `jia` and gated, with its README section, its list of what
merging would change, the rules its review produced added to its
specification, and its plan naming real tests; the independent review of
the `EIMP-22` branch; and that the branches conflict with each other, so
the order of merging matters.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the maintainer's four decisions of 2026-12-30 and
where each was built.

**Date**: 2026-12-29 (8)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the independent review of the `EIMP-91` branch, the
forgery it found, and D108 on `jia`.

**Date**: 2026-12-29 (7)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: the `EIMP-12` and `EIMP-02` prototype branches were
attacked by an independent reviewer; where the fixed and open findings are.

**Date**: 2026-12-29 (6)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1c: added the `EIMP-22` coverage-view prototype branch,
made without asking the maintainer, and where its workfile is.

**Date**: 2026-12-29 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"Decisions awaiting the maintainer": added row 1c — the three
prototype branches (`EIMP-91`, `EIMP-12`, `EIMP-02`) are built and pushed,
none merged, each with a workfile of its choices; where each workfile is.

**Date**: 2026-12-29 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Decision 17 marked decided and implemented (D107).

**Date**: 2026-12-29 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Row 1b: four maintainer answers of 2026-12-29 — `EIMP-91`
stays on its branch for review; `EIMP-02` and `EIMP-12` to be prototyped on
branches; non-canonical artifacts refused (done, D106); decision 17
answered (merge the chain, stricter wins).

**Date**: 2026-12-29 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Decision 17 extended with D104: a nearer `einmo.toml` replaces
the one above it whole (now announced, not refused); the recommendation
gains "merge the chain, stricter wins".

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Recorded two maintainer answers of 2026-12-29: decision 3
decided (yes) and implemented; `EIMP-91` to be prototyped on a branch, its
status unchanged.

**Date**: 2026-12-28 (15)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D84 added to the hand-testing summary. No status changed.

**Date**: 2026-12-28 (14)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D82 and D83 added to the hand-testing summary. No status changed.

**Date**: 2026-12-28 (13)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D81 added to the hand-testing summary. No status changed.

**Date**: 2026-12-28 (12)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D79 and D80 added to the hand-testing summary. No status changed.

**Date**: 2026-12-28 (11)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: D78 added to the hand-testing summary. No status changed.

**Date**: 2026-12-28 (10)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: New subsection "What trying to break it by hand found" —
a summary table of ledger entries D56–D77. No status changed.

**Date**: 2026-12-28 (9)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Decision 17 added: how far above a suite einmo looks for an
`einmo.toml` (D58). No status changed.

**Date**: 2026-12-28 (8)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"North star" — added "How well the tests guard the code": the
whole-crate mutation testing result and what it led to. No status changed.

**Date**: 2026-12-28 (7)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Decision 16 added: the passphrase score printed on promotion to
`verified` rates a one-letter passphrase highest (D48). No status changed.

**Date**: 2026-12-28 (6)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"North star" gains "Decisions awaiting the maintainer": the
fifteen open decisions, each with a recommendation, its evidence, and what it
unblocks. No status changed.

**Date**: 2026-12-28 (5)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §"North star" — added the state at the end of 2026-12-28: what
landed per pillar without any Draft changing status, and the weaknesses still
open (unsigned stage name D31, offline passphrase guessing D29).

**Date**: 2026-12-28 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added `EIMP-22` (reviewer understanding and the review record,
Draft). §"North star": every pillar now has an owning Draft; noted that
`EIMP-22` proposes a reading of its pillar for the maintainer to correct.

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added `EIMP-02` (human presence) and `EIMP-12` (agent identity
and the agent-to-reviewer exchange), both Draft. §"North star" updated: every
pillar now has an owning Draft except reviewer-attention support under pillar
2; recorded the shared protocol gate and each EIMP's format-neutral first
phase.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added `EIMP-91` (Draft). Added §"North star": the maintainer's
2026-12-28 goal, its four pillars mapped to where einmo stands today, the
EIMPs that own each, and the two gaps no EIMP owns yet (evidence of human
presence; agent identity and the agent-to-reviewer exchange).

**Date**: 2026-09-21
**Updated By**: OpenAI Codex (GPT-6)
**Changes**: Reconciled accepted worktree proposals with current jia numbering;
preserved approvals and distinguished historical evidence from pending integration.
