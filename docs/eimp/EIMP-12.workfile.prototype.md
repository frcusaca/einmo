# EIMP-12 workfile — the prototype branch

`EIMP-12` (`docs/eimp/EIMP-12.md`) is a `Draft`. On 2026-12-29 the
maintainer asked for it to be prototyped on a branch, with `jia` and the
`Draft` status left as they are, to review the code before anything merges.
This file lists what the branch holds and every choice made to get there, so
each can be accepted or changed. Nothing here is accepted.

- Branch: `eimp-12-agent-identity-prototype`
- Based on: `eimp-91-stamp-format-prototype` (the `EIMP-91` prototype, also
  unaccepted), because `EIMP-12` §S.1 names `EIMP-91` as a dependency. What
  this branch actually uses from it is listed under choice 12.
- Serves the third part of the goal in `AGENTS.md` §"The Goal": a
  cryptographically identified, answerable agent and a human reviewer.

## What it does, in one run

```sh
# The agent's harness prints the agent's public key (signs nothing).
echo "$AGENT_PASSPHRASE" | einmo agent-key

# The reviewer answers for that key: what it may do, and until when.
einmo delegate <suite> --name ci --agent-key <64 hex> \
    --label "coding agent, CI runner" --may 'output>checked' \
    --valid-from 2027-01-05 --valid-until 2027-04-05 --interactive
einmo delegations <suite>          # which count, which do not and why

# The agent promotes with its claim, one entry per case.
einmo promote output to checked <suite> --claim claim.toml

# The reviewer reads the claim beside the result, then attests or flags.
einmo show <suite>/checked/<case>.einmo
einmo promote checked to verified <suite> --interactive
einmo flag <suite> checked <case> --reason "which section covers this?"

# The reviewer stops answering for the key, from now.
einmo undelegate <suite> --name ci --interactive
```

`einmo.toml`, to make the gates ask:

```toml
[signing]
reviewer_key_prefix = "<the reviewer's key>"   # who may delegate

[agents]
require_identified = true
```

A claim file:

```toml
specification = "docs/spec.md"
not_checked = "nothing: every statement below was checked against the reference"
unsure = "whether §division means integer division"     # optional

[[case]]
id = "nested_expressions++divisionByZero.js"
verdict = "correct"                  # or "correct-with-note"
basis = "spec"                       # spec | prior-verified | reasoning | other
reference = "docs/spec.md#division"  # optional
statement = "Division by zero raises; the recorded error text matches §division."
```

## What is on the branch

| What | Where | Tests |
|---|---|---|
| Statement record: a line in the stamp chain, `statement:<stage>`, carrying text signed by its author together with the record's name, time, producer, key, and a digest of everything before it | `src/signature.rs` (`StampRole::Statement`, `statement_message`, `append_statement`) | 2 unit tests |
| Delegation: terms, signing, reading, windows, revocation, coverage | `src/delegation.rs` | 5 unit tests |
| Review claim: reading, rules of form, coverage of the promoted cases, file references | `src/claim.rs` | 5 unit tests |
| Promotion with a claim | `src/case.rs` (`promote_claiming`), `src/suite.rs` (`promote_claimed`, `PromotionTerms`) | through the end-to-end tests |
| `[agents] require_identified`; a nearer `einmo.toml` cannot switch it off | `src/config.rs` | through the end-to-end tests |
| Gate rules and their messages | `src/einmo_suite.rs` (`agent_problems`, `AgentFault`) | through the end-to-end tests |
| Signer class `agent` in `einmo census` | `src/census.rs` | through the end-to-end tests |
| Commands `delegate`, `undelegate`, `delegations`, `agent-key`; `promote --claim`; the claim in `einmo show` | `src/cli.rs` | 4 end-to-end tests in `tests/cli.rs` |

State at the last commit: 781 tests pass (`cargo nextest run --workspace`);
`cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and rustdoc
with `-D warnings` are clean. Also run by hand with the built binary in a
scratch suite: the flow above, and a delegation whose end date was edited in
the file (the gate refuses it and names the file).

## What the gates do

Always, where the suite has a delegation that counts:

- a key named as an agent's cannot promote to verified (refused before
  signing), and a `stage:verified` stamp from one fails the verified gate;
- an agent's key cannot promote outside its delegation — a promotion it does
  not list, a time outside its window, or after revocation.

With `[agents] require_identified = true`:

- every `stage:checked` stamp is from an agent covered by its delegation and
  accompanied by its claim, or a listed checker (`[signing]
  checker_key_prefixes`), or the reviewer — and the promotion is refused
  before signing otherwise;
- every `stage:verified` stamp is the reviewer's;
- a key whose passphrase is written in `einmo.toml` is anyone's, delegated
  or not;
- a file in `einmo.agents/` that does not count is reported, not ignored.

Without the setting and without delegations, nothing changes: the committed
fixtures verify as before.

## Choices made, each the maintainer's to change

`EIMP-12` §S.8 lists what the maintainer decides. Each choice below says
which of those it answers.

1. **A delegation is an einmo envelope** (`EIMP-12` §S.4 recommended this):
   `einmo.agents/<name>.einmo` in the suite directory, one body section
   `DELEGATION` holding the terms as TOML, one stamp `stage:delegation`. No
   new signature format. The reader requires exactly one section and exactly
   one stamp, and that the signed `test:` line is `einmo.agents/<name>`, so
   a delegation copied under another name does not count.
2. **The principal is the suite's configured reviewer** (`[signing]
   reviewer_key_prefix`), signing with the same Ed25519 key they attest
   with. With no reviewer configured nobody may delegate. `EIMP-81` §S.5's
   authorization policy would replace this rule.
3. **The delegation names the agent's Ed25519 key only.** §S.4's sketch has
   `agent_key = { suite, public }`. An agent's post-quantum stamp is under a
   different key and is read as unknown, so under `require_identified` an
   agent cannot also use `--post-quantum`.
4. **`may` entries are written `output>checked`.** `checked>verified` is
   refused when the delegation is signed and when it is read.
5. **The window is half-open**, from `valid_from` up to but not including
   `valid_until`, compared as text in einmo's one timestamp form.
6. **Which time is compared.** For work already signed, the gate compares
   the time in the agent's *claim* record, which the agent signed. It does
   not use the stage stamp's time: a version-1 stage stamp does not sign it
   (ledger D31). As §S.4 says, this limits an honest agent; an agent that
   keeps its key can write an old date.
7. **Revocation** is a second envelope, `<name>.revoked.einmo`, signed by
   the same principal, holding the agent key and the time. Work dated before
   it stays covered. A revocation by anyone else is an error, not ignored.
   Deleting the delegation file also ends it, for earlier work too.
8. **A delegation is never replaced in place.** `einmo delegate` refuses a
   name that exists: revoke, then delegate under another name.
9. **The claim's vocabularies** are §S.5's: verdict `correct` or
   `correct-with-note`; basis `spec`, `prior-verified`, `reasoning`,
   `other`. An unknown field anywhere in the claim is an error.
10. **The claim covers exactly the cases promoted.** A missing entry is
    refused (§S.5); so is an entry for a case not in the promotion, on the
    reasoning that it was written for another batch.
11. **A file reference** is looked for under the repository root (the first
    directory at or above the suite holding `.git`), or the suite directory
    where there is no repository. `#fragment` is not checked; anything with
    `://` is not a file and is not fetched; a path with `..` is refused.
12. **Where the claim sits** (§S.8). §S.5 says "inside the signed body". The
    body is what the earlier stamps signed, so adding to it would break
    them. The prototype puts each artifact's part of the claim in a
    *statement record* in the stamp chain, written immediately before the
    agent's `stage:checked` stamp. The record is signed by the agent; the
    agent's stage stamp and every later stamp cover it. This is a new kind
    of line in `STAMPS` — a format change, and the main thing to decide.
    An einmo without the prototype refuses a file that has one.
13. **Each artifact carries only its own entry** plus the batch fields
    (`specification`, `not_checked`, `unsure`), not the whole claim.
14. **Binding the reviewer's response** (§S.6). No digest field was added to
    the verified stamp: the reviewer's stamp signs every byte before it, the
    statement record included, so changing the claim after attestation
    breaks the reviewer's signature (tested). An attestation made over a
    claim is told from one made over none by whether the record is there.
15. **A flag from checked** keeps the artifact, claim included, and adds the
    reason as today's advisory line — which is unsigned. §S.6 wants the
    reviewer's reply signed and bound to the claim; that is not built.
16. **A claim needs a key of one's own.** `--claim` with the computer key,
    or a key whose passphrase is in `einmo.toml`, is refused. Any other key
    may state a claim, delegated or not (§Open Questions, first item: a
    person promoting by hand may make one too; nothing requires it).
17. **`--claim` is for `output to checked` only.** `generated to output`
    takes no claim and, without `require_identified`, needs no identified
    key (§Open Questions, fourth item). An agent's key is still held to its
    delegation's `may` there.
18. **`Unknown` keys by default** (§S.8): allowed, as today. Only
    `require_identified` refuses them.
19. **The setting only tightens**: `require_identified = true` in any
    `einmo.toml` from the repository root down cannot be undone by a nearer
    file, as with the other restrictions on `jia`.

What the branch takes from the `EIMP-91` prototype: `Stamp::signs_content`
treats a claim stamp as signing content (see "Found on the way"). Delegations
and statement records are signed with Ed25519 only. Moving the branch onto
`jia` alone would mean re-applying `src/signature.rs`'s changes without the
suite field; the rest does not depend on it.

## Independent review, 2026-12-29: what was fixed and what is open

A second agent, given the code and the specification but not the reasoning
behind them, attacked this branch and reproduced each finding with the
built binary. **Several statements in the choices above were wrong as first
written**; they are corrected here rather than silently edited.

Fixed on the branch, each with a test named after the fault:

| # | What was wrong | Fix | Where |
|---|---|---|---|
| R1 | A delegation copied into another suite the same reviewer owns counted there | A record counts only in the suite named in its signed metadata | `src/delegation.rs` `read_record` |
| R3 | A file placed at `verified/` beforehand, with another claim or none, was co-signed: the reviewer attested over a claim `checked/` never carried (**choice 14 was false for this**) | A destination is co-signed only if it carries exactly the source's statements; otherwise it is replaced from the source | `src/case.rs` `same_promoted_content` |
| R4 | Anyone could append a statement record to a finished artifact and it verified (**choices 12 and 14 were false for this**) | A statement record is valid only directly before the stage stamp of the same stage by the same key; elsewhere the chain is invalid. `show` marks a computer-key statement | `src/signature.rs` `verify_chain`, `src/cli.rs` |
| R6b | An unreadable revocation file switched the delegation off without a word, and the "agent does not attest" rule with it (**"reported, not ignored" was true only under the setting**) | Files that do not count are reported by both gates whatever the setting | `src/einmo_suite.rs` `agent_problems` |
| R7 | The gate held a hand-signed claim to weaker rules than the CLI; `missing.md#://` passed as an address | One rule of form for both; a scheme is looked for only before `#` | `src/claim.rs` |
| R8 | `--claim` was dropped silently where the key had already signed | Refused, saying to retract and promote again | `src/case.rs` `promote_claiming` |
| R10 | `2027-40-05` was accepted as a date | Dates must be real moments | `src/delegation.rs` `normalize_time` |

Also fixed, 2026-12-29, after the review of the `EIMP-91` branch this one
is built on: the delegation's signer was matched against
`reviewer_key_prefix` by the leading bytes of its key, and a post-quantum
key can be made to begin with any bytes. It is now matched by the signer's
name (`signature::signer_identity`). No test of its own: making such a key
needs an ML-DSA key generator with a chosen seed, which the reviewer wrote
and the test suite does not have.

**Open — these need a design decision, not a patch:**

- **R2 — decided by the maintainer 2026-12-30: a signed roster; built.**
  `einmo.agents/roster.einmo` is the reviewer's signed, numbered list of
  every delegation and the revocation that ended it, each by the SHA-256
  of its file. A delegation counts only as the latest roster lists it:
  a deleted revocation leaves "revoked, and its revocation is missing";
  a restored delegation is a file the roster does not list; no roster, or
  one not signed by the configured reviewer, and nothing counts.
  `delegate` and `undelegate` sign a new roster, one number higher
  (`undelegate` of a name whose file was deleted by hand takes it off).
  `delegations` prints the number. Code: `src/delegation.rs` (`Roster`,
  `read_roster`, `write_roster`, `Delegations::load`). Tests:
  `a_file_taken_away_brings_nothing_back`,
  `deleting_a_revocation_does_not_bring_the_delegation_back`.
  **What it does not do:** an older roster put back together with the
  files it listed is a consistent older state. The number exists so a
  record kept elsewhere can say which roster is current; einmo keeps no
  such record. And R5 below is untouched: someone who still holds a
  revoked key can date a claim before the revocation.
  What follows is the finding as first written.
- **R2. A revocation is undone by removing its file, and a removed
  delegation by restoring it** (**choice 7 overstated this**). Nothing the
  reviewer signed says a revocation exists. Git history shows the removal;
  the gate cannot. A fix needs state a writer cannot subtract from: a
  reviewer-signed, numbered list of live delegations, or revocations kept
  outside the working tree.
- **R5. An expired or revoked key passes by dating its claim in the past**
  (choice 6 says so). Together with R2: **revocation does not protect
  against someone who still holds the key.** A real bound needs a time the
  agent does not choose, such as a reviewer counter-signature.
- **R1, remainder.** The suite *name* is what binds a delegation. Two
  repositories with the same suite name and reviewer share delegations.
- **R6a.** A stale revocation of `ci` revokes a later delegation named `ci`
  to the same key: the revocation names the key and name, not the
  delegation it ends.
- **R9.** Under `require_identified`, the reviewer's own post-quantum stamp
  (`restamp`) fails the verified gate, as an agent's does (choice 3).
  **Answered by the reviewer's name list (2026-12-30).** With
  `reviewer_key_prefix` listing the reviewer's version-1 key and their
  post-quantum name, a suite with both `require_identified = true` and a
  post-quantum `minimum_suite` passes the verified gate. Run by hand with
  the built binary in a scratch suite. Where the post-quantum name is not
  listed it still fails, which is then correct: nothing says that key is
  the reviewer's. Test, for `require_identified` with and without the
  name listed:
  `the_reviewers_post_quantum_stamp_is_theirs_once_their_name_is_listed`.
- **Seen during that run, on the `EIMP-91` branch's code.** The rule "the
  reviewer's key signed below verified" also reports the reviewer's
  post-quantum stamp at `checked`, in words that are untrue of it ("a
  signature does not cover its stage name"): a post-quantum stamp does
  sign its stage name and cannot be relabelled. The version-1 stamp beside
  it is the real problem and is reported too, so the gate's verdict is
  right and one of its two messages is not. **Fixed on the `EIMP-91`
  branch the same day** and merged here: such a stamp is no longer
  reported.
- **Same-second times.** Times are whole seconds and a claim dated in the
  second of a revocation counts as after it.
- **Relabelled records, remainder.** A delegation is signed by the
  reviewer's key, and relabelled `stage:verified` under
  `verified/einmo.agents/` it stood as a reviewer-attested case (found on
  the human-presence branch; true here). Fixed here the same way: both
  gates refuse any artifact under `einmo.agents/`
  (`src/einmo_suite.rs` `agent_problems`, with a test). What stays open is
  that this is a reserved name checked by this version of einmo; a cleaner
  fix signs delegations over a message no artifact can begin with, which
  is a format decision.

## If this branch were merged: what changes, and for whom

Asked for by the maintainer on 2026-12-30 ("prepare a merge … do them all
progressively"). Merging, and moving `EIMP-12` out of `Draft`, are the
maintainer's.

- **It now stands on `jia` alone.** The post-quantum branch it was built
  on was merged into `jia` on 2026-12-30, and so was review coverage; this
  branch is level with both. The maintainer's answer that day accepted the
  post-quantum stamp and not this branch's statement record: it stays
  here.
- **A suite with no delegation and no `[agents]` section**: every gate
  gives the result it gave, with three exceptions, each a tightening.
  (1) A `statement:` line anywhere but directly before its own stage stamp
  makes the chain invalid; no artifact made before this branch has such a
  line. (2) An artifact filed under `einmo.agents/` in a stage directory
  is refused. (3) `promote` co-signs a file already at the destination
  only if it carries exactly the source's statements; otherwise it
  replaces it from the source.
- **A file-format addition**: the statement record, a new kind of line in
  the stamp chain of a `#einmo 1` file (choice 12). A version of einmo
  from before the merge does not know it. This is a protocol decision
  (`EIMP-12.md` §S.8).
- **Opt-in**: `[agents] require_identified`; with it, a suite whose
  `checked` stamps are the computer key's fails the checked gate until an
  agent is delegated or a checker listed.
- **New files in a suite's directory**: `einmo.agents/`, committed. The
  name becomes reserved.
- **The CLI** gains `delegate`, `undelegate`, `delegations`, `agent-key`,
  and `promote --claim`, marked PROTOTYPE. `einmo show` prints a claim
  where there is one; `einmo census` has a signer class `agent`.
- **The library** gains the public modules `delegation` and `claim`,
  `Problem` variants for the agent rules (a `match` over `Problem` without
  a wildcard arm stops compiling), and `require_identified` on
  `TestConfig`.
- **Dependencies**: none beyond the post-quantum branch's.
- **Open, and not fixable by a patch** (§"Independent review"): a claim
  dated in the past by the holder of a revoked key (R5); the suite's name
  is what binds a delegation (R1 remainder); a stale revocation ends a
  later delegation of the same name and key (R6a).
- **The two branches' settings together** (`require_identified` and
  `[crypto] minimum_suite`): work, provided `reviewer_key_prefix` lists the
  reviewer's post-quantum name as well (R9, below).
- **The plan** (`docs/eimp/EIMP-12.plan.md`) names things differently:
  `einmo agent delegate` / `list` / `revoke` for `delegate` /
  `delegations` / `undelegate`; the claim in the signed body for a
  statement record in the stamp chain; a claim digest in the verified
  stamp for the verified stamp simply covering the statement. Its protocol
  gate is unanswered and no box is checked.

## Not built

- The review page and `einmo-review-server` do not show the claim or the
  agent's label. `einmo show` prints the claim; `einmo delegations` says
  whose key it is.
- The reviewer's signed reply to a claim (choice 15).
- Limiting a delegation to particular suites or paths (§Open Questions).
- Delegating to a post-quantum key (choice 3).
- A record type for an agent's doubt about the specification itself; the
  optional `unsure` field is the only place for it.
- (Done 2026-12-30: the README on this branch now has the section, with
  what an agent identity does and does not establish. It is not pinned by
  a test.)

## What an agent identity does not establish

As `EIMP-12` §S.1: not which model produced the work, not that the claim is
true, not that the key stayed with the agent. A delegation says a named
person answers for a key. The window is the agent's own word about time.
Anyone who can write to the repository can delete a delegation or add a
file to `einmo.agents/`; only the reviewer can make one that counts.

## Found on the way

- On the `EIMP-91` prototype, after merging `jia`'s "a file no stage stamp
  vouches for is unsigned" rule: a file whose only stage stamp is a
  post-quantum claim stamp was read as unsigned, because the rule counted
  only version-1 stage stamps. No test there builds such a file. Fixed here
  (`Stamp::signs_content`, used in `src/verify.rs`); that branch has it
  too.

## Last Updated

**Date**: 2026-12-30 (4)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The post-quantum branch was merged into `jia`; this branch is
level with it and now differs from `jia` by agent identity only.

**Date**: 2026-12-30 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: R9 now has a test; the stray "relabellable" message is fixed
on the `EIMP-91` branch and merged here.

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "If this branch were merged: what changes, and for whom";
noted that the README section now exists and that the `EIMP-91` branch has
the `signs_content` fix.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: R2 — the signed roster (the maintainer's decision): what was
built, its tests, and what it does not do.

**Date**: 2026-12-29 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: A delegation's signer is matched by name, not key prefix
(from the `EIMP-91` branch's review); test count.

**Date**: 2026-12-29 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "Independent review": seven faults found by a second
agent and fixed (R1, R3, R4, R6b, R7, R8, R10), seven left open with why,
and which earlier statements in this file were wrong.

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created: what the `EIMP-12` prototype branch holds, how to run
it, the nineteen choices made, what is not built, and a defect found in the
`EIMP-91` prototype.
