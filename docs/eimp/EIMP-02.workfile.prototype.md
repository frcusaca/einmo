# EIMP-02 workfile — the prototype branch

`EIMP-02` (`docs/eimp/EIMP-02.md`) is a `Draft`. On 2026-12-29 the
maintainer asked for it to be prototyped on a branch, with `jia` and the
`Draft` status left as they are, to review the code before anything merges.
This file lists what the branch holds and every choice made to get there, so
each can be accepted or changed. Nothing here is accepted.

- Branch: `eimp-02-human-presence-prototype`
- Based on: `jia` directly. It does not need the `EIMP-91` prototype, and
  **it changes nothing about a test artifact's format**: every new record is
  a separate file.
- Serves the first part of the goal in `AGENTS.md` §"The Goal": the human in
  the loop, enforced cryptographically.

## What it does, in one run

```sh
# Once: the reviewer enrolls their security key. Reviewed and committed.
ssh-keygen -t ed25519-sk -f ~/.ssh/einmo_sk          # the device makes the key
einmo enroll <suite> --name desk-key --label "my security key" \
    --device-key ~/.ssh/einmo_sk.pub --kind hardware --interactive

# Each review: attest as today, then one touch for the whole batch.
einmo promote checked to verified <suite> --interactive
einmo presence-attest <suite> --reviewer desk-key --key ~/.ssh/einmo_sk

# Anyone, anywhere, with no device:
einmo presence <suite>                 # each artifact's level
einmo verify <suite> --level verified  # the gate
```

`presence-attest` is three steps in one, which can also be run apart (on
another machine, say, where the device is):

```sh
einmo presence-challenge <suite> --reviewer desk-key --out challenge
ssh-keygen -Y sign -n einmo-presence-v1 -f ~/.ssh/einmo_sk challenge
einmo presence-record <suite> --reviewer desk-key --signature challenge.sig
```

`einmo.toml`, to make the gate ask:

```toml
[signing]
reviewer_key_prefix = "<the reviewer's key>"

[presence]
require = "hardware"     # none | software | hardware | hardware-verified
```

What the device is asked to sign is text a person can read:

```text
einmo presence v1
stage: verified
reviewer key: 5a0e9f6bd013830b44c302516f1b0e90001d127ec55ebc864b45e37ac891e169
artifacts: 2
challenge: 33011c16e71932721e410303f3346281e35a85375c7eef66b461caaccbdd789e…
```

## What is on the branch

| What | Where | Tests |
|---|---|---|
| Verifying OpenSSH signatures (`SSHSIG`), ordinary and security-key; reading the signed user-presence and user-verification flags; a software authenticator for tests | `src/sshsig.rs` | 6 unit tests, 2 of them against the installed `ssh-keygen` |
| Presence levels; enrollment and removal; the batch and its challenge; presence records; working out what a touch has yet to cover | `src/presence.rs` | 2 unit tests, and the end-to-end tests |
| `[presence] require`; a nearer `einmo.toml` can raise it, never lower it | `src/config.rs` | end-to-end |
| The gate rule: `Problem::InsufficientPresence`, `Problem::PresenceInvalid` | `src/einmo_suite.rs` (`presence_problems`) | end-to-end |
| Commands `enroll`, `unenroll`, `presence`, `presence-challenge`, `presence-record`, `presence-attest` | `src/cli.rs` | 4 end-to-end tests in `tests/cli.rs` |

State at the last commit: 729 tests pass (`cargo nextest run --workspace`);
`cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and rustdoc
with `-D warnings` are clean.

**Checked against OpenSSH itself** (OpenSSH 10.2 on the build machine):
`ssh-keygen -Y verify` accepts a security-key signature made by the
prototype's software authenticator, and rejects it over another message;
einmo accepts a signature `ssh-keygen -Y sign` made with an ordinary key,
and rejects it over another message or namespace. Run by hand with a real
`ssh-keygen` key enrolled as software: challenge, sign, record, gate green;
a record edited afterwards is reported as its own error.

**Not checked: a real security key.** No device was available. The
security-key path is exercised only by the software authenticator, whose
output OpenSSH verifies. `EIMP-02` §Test Plan already names a manual check
with real hardware as a plan item; it is still owed.

## Choices made, each the maintainer's to change

`EIMP-02` §S.7 lists what the maintainer decides. Each choice below says
which of those it answers.

1. **Carrier: OpenSSH security-key signatures** (§S.4's recommendation).
   einmo only verifies; `ssh-keygen` signs. WebAuthn from the review page is
   not built.
2. **Verification is hand-written, about 250 lines, on `ed25519-dalek`,
   which einmo already uses.** No new dependency. The formats are OpenSSH's
   `PROTOCOL.sshsig` and `PROTOCOL.u2f`, quoted at the top of
   `src/sshsig.rs`. The alternative is a crate such as `ssh-key`; §S.7 asks
   for the crate's audit record, and none was assessed.
3. **One key type**: Ed25519 security keys (`sk-ssh-ed25519@openssh.com`).
   ECDSA security keys (`sk-ecdsa-sha2-nistp256@openssh.com`), which older
   devices need, are refused. Hash: `sha512` only. The reserved field must
   be empty.
4. **Namespace `einmo-presence-v1`.** A signature the same key made for a
   login or a Git commit is in another namespace and is refused (tested).
5. **Where the evidence lives** (§S.2 says "stored with the stamp"). It is
   stored beside the artifacts instead, in `einmo.presence/<challenge>.einmo`,
   so that no artifact's bytes or format change. The cost: the record is a
   separate file that can be deleted, which lowers the level to `none` and
   fails a gate that requires more — it cannot raise anything.
6. **What a touch covers.** For each artifact, the SHA-256 of its bytes up
   to and including the reviewer's own `stage:verified` stamp line. Stamps
   only append, so a later co-signature does not disturb it; any change to
   what the reviewer signed does.
7. **The challenge** (§S.4), with `field(x)` the length of `x` as eight
   big-endian bytes, then `x`:

   ```text
   batch     = SHA-512( field(reviewer key) ‖ for each artifact, in path order:
                        field(path) ‖ field(SHA-256 as in choice 6) )
   challenge = SHA-512( "einmo:presence:v1" 0x00 ‖ field("ed25519-argon2id-v1") ‖
                        field("verified") ‖ field(batch) )
   ```

   The reviewer's key is in the batch, which §S.4's sketch does not have.
   The device signs the readable message above, which ends in the challenge.
8. **One touch per batch** (§S.4). A batch is everything the reviewer has
   attested that their device has yet to cover. Each record lists every
   artifact and hash it covers, so one artifact stands on the record without
   the others (tested).
9. **The touch comes after the stamps are written**, as a separate step,
   not inside `promote`. If the touch does not happen the artifacts are
   attested without presence, and the gate says so. §S.2 step 3 has it
   inside the promotion; that needs the promotion to build every file in
   memory first.
10. **Enrollment** (§S.5) is an envelope, `einmo.reviewers/<name>.einmo`,
    signed by the reviewer's own stamp key, and counts only when that key
    is the suite's `[signing] reviewer_key_prefix`. It holds a label, the
    stamp key, the device's public key, and `kind`.
11. **`kind = "hardware"` is the reviewer's word**, reviewed as a diff.
    Device attestation certificates are not read. An ordinary SSH key is
    refused as hardware; a security-key *public key* is accepted, though
    einmo cannot tell what holds its private half.
12. **Levels**: `none`, `software`, `hardware`, `hardware-verified`.
    `software` is added to §S.2's list: a signature by a key enrolled as
    software, worth nothing as evidence of presence, there so the exchange
    can be run without a device. `Interactive` is not a level here: it is
    not provable and nothing records it.
13. **Flags are read from signed data.** A hardware device's signature
    without the user-presence flag is not recorded at all. Setting the flag
    in the stored signature breaks the signature (tested).
14. **Removal** is a second envelope signed by the same reviewer, with a
    time. Records dated before it still count; the device can cover nothing
    new. The record's date is its writer's word: someone holding a removed
    device can write an old date. They can only add presence to stamps the
    reviewer already made, since they cannot make the reviewer's stamps.
    Deleting the enrollment file instead makes its old records errors.
15. **The presence record's own envelope stamp is the computer key's** and
    vouches for nothing; the device's signature inside covers every field
    that matters. This avoids asking for the reviewer's passphrase a second
    time.
16. **The signature counter** is read and not compared with anything.
17. **Errors of their own** (§S.6): a record that does not verify, was made
    by a device not enrolled, was made after the device's removal, is filed
    under another batch's name, or names an artifact with other bytes than
    the reviewer attested there. With a requirement set, an enrollment that
    does not count is reported too.
18. **`require` only tightens** up the chain of `einmo.toml` files, as the
    other restrictions on `jia` do. Default: `none`.
19. **`presence-attest` runs `ssh-keygen` from `PATH`** with fixed
    arguments; nothing in the suite's files chooses what runs. The
    challenge and signature pass through a new directory only the user can
    enter.

## Independent review, 2026-12-29: what was fixed and what is open

A second agent, given the code and the specification but not the reasoning
behind them, attacked this branch and reproduced each finding with the
built binary. The SSHSIG verifier held against everything it tried
(malformed input, key-type confusion, weak keys, replay across namespace
or message). **Several statements in the choices above were wrong as first
written**; they are corrected here rather than silently edited.

Fixed on the branch, each with a test:

| # | What was wrong | Fix | Where |
|---|---|---|---|
| F1 | A removed device gave presence to attestations made after its removal: the record's date, which removal relied on, is under the computer key and anyone can rewrite it (**choices 14 and 15 were false for this**) | The reviewer-signed removal lists the records that stay; no other record of that device counts, and a record's date is no longer consulted | `src/presence.rs` `remove`, `read_touch` |
| F2 | An enrollment is signed by the reviewer's key, and relabelled `stage:verified` under `verified/einmo.reviewers/` it stood as a reviewer-attested case — a weakening of what `jia` enforces | The verified gate refuses any artifact under `einmo.reviewers/` or `einmo.presence/` | `src/einmo_suite.rs` `presence_problems` |
| F3 | An enrollment copied into another suite of the same reviewer counted there; the challenge left out the suite (**choice 7 did not say so**) | A record counts only in the suite named in its signed metadata; the suite name is in the challenge and in the signed text | `src/presence.rs` `read_record`, `Batch` |
| F4, part | The text the device signs said only how many artifacts | It names every artifact | `Batch::message` |
| F5 | Re-attesting a changed case left the gate red until the older record was deleted, which discarded other cases' presence | An older record is reported only while nothing covers the current bytes | `presence_problems` |
| F6 | A device that had given `hardware` could not be asked again for `hardware-verified` | What is pending is measured against the level the suite requires | `Presence::pending` |
| F7 | `presence-attest` left its scratch directory when `ssh-keygen` failed | Removed on every path | `src/cli.rs` |
| F8 | One device key enrolled under two names: the first by name won | The record's own enrollment name is used | `read_touch` |
| F10 | Cases in `verified/flagged/` were graded for presence under another path | The flagged sink is skipped | `presence_problems`, `verified_artifacts` |

**Open — these need a design decision, not a patch:**

- **F1, remainder — decided by the maintainer 2026-12-30: a signed
  roster; built.** `einmo.reviewers/roster.einmo` is the reviewer's
  signed, numbered list of every enrolled device and the removal that
  ended it, each by the SHA-256 of its file. An enrollment counts only as
  the latest roster lists it: a deleted removal leaves "removed, the
  roster says, and its removal is missing", and that device's records
  then count for nothing; a restored enrollment is a file the roster does
  not list; no roster, or one not signed by the configured reviewer, and
  no enrollment counts. `enroll` and `unenroll` sign a new roster, one
  number higher; `presence` prints the number. Code: `src/presence.rs`
  (`Roster`, `read_roster`, `write_roster`, `Enrollments::load`). Test:
  `a_removed_device_gives_nothing_to_what_was_attested_after_its_removal`,
  rewritten. **What it does not do, and the test shows it:** an older
  roster put back together with the files it listed is a consistent older
  state, and under it the removed device covers a later attestation —
  until the reviewer's own files are restored, when the removal's list of
  kept records refuses it. The number exists so a record kept elsewhere
  can say which roster is current; einmo keeps no such record.
  What follows is the finding as first written.
- **F1, remainder. Deleting the removal file undoes the removal**, as
  deleting a revocation does on the agent-identity branch. Git history
  shows it; the gate cannot. A fix needs state a writer cannot subtract
  from.
- **F4, remainder. A touch covers everything pending for that reviewer**,
  including cases an agent holding the passphrase attested earlier. The
  signed text now names them, but a security key shows no text. This is
  the route for an agent with the passphrase and no device, and it is the
  main limit of the prototype.
- **F2, remainder.** The fix is a reserved name checked by this version of
  einmo. A version without the check accepts the relabelled record. A
  cleaner fix signs enrollments over a message no artifact can begin with,
  which is a format decision.
- **F3, remainder.** The suite *name* is what binds. Two repositories with
  the same suite name and reviewer share enrollments.
- **F9 (also on `jia`).** An empty `.git` file inside the suite directory
  cuts the `einmo.toml` chain, so a requirement set higher up is not seen.
  Git will not commit such a file, so this is a local evasion only.
- Not reproduced, reasoned from the code: a wrapper named `ssh-keygen`
  earlier in `PATH` can hand the device another challenge than the one
  listed; record writes take no lock; `einmo.reviewers/` and
  `einmo.presence/` are outside any seal of `verified/`.
- Confirmed by the reviewer, and stated in "What presence evidence does
  not establish": an agent holding the passphrase can enroll a key of its
  own and reach `hardware-verified` with a green gate.

## If this branch were merged: what changes, and for whom

**The maintainer's answer, 2026-12-30: "Wait for a real key."** This
branch stays unmerged until the maintainer has run enroll, attest and
verify with a physical security key. It is level with `jia`, which that
day took in review coverage and the post-quantum stamp. Bringing it level
needed one change of substance: who the reviewer is, for an enrollment or
a roster, is now decided by the signer's name and the reviewer's list of
names, as everywhere else — it was decided by the leading characters of
the key, which a post-quantum key's maker can choose. No test of its own:
making such a key needs a generator the test suite does not have.

Asked for by the maintainer on 2026-12-30 ("prepare a merge … do them all
progressively"). Merging, and moving `EIMP-02` out of `Draft`, are the
maintainer's.

- **A suite without `[presence]` in its `einmo.toml`**: nothing changes at
  any gate but one thing — an artifact filed under `verified/einmo.reviewers/`
  or `verified/einmo.presence/` is now refused at the verified gate. No
  suite in this repository has one.
- **A suite that sets `[presence] require`**: the verified gate fails until
  the reviewer has enrolled a device and attested with it
  (`Problem::InsufficientPresence`, `Problem::PresenceInvalid`). This is
  opt-in.
- **New files in a suite's directory**: `einmo.reviewers/` and
  `einmo.presence/`, committed. These two names become reserved.
- **The CLI** gains `enroll`, `unenroll`, `presence`, `presence-challenge`,
  `presence-record`, `presence-attest`, each marked PROTOTYPE in its help.
  `presence-attest` runs the `ssh-keygen` found on `PATH`.
- **The library** gains the public modules `presence` and `sshsig`, two
  `Problem` variants (a `match` over `Problem` without a wildcard arm stops
  compiling), and a presence requirement on `TestConfig`.
- **Stamps and artifacts already signed**: untouched. No stamp format
  changes; presence is carried beside the artifacts, not in them
  (choice 5). No migration.
- **Dependencies**: none added; the OpenSSH signature check is about 250
  lines on `ed25519-dalek`, which einmo already uses (choice 2). That is
  hand-written verification code, and the review found no fault in it; it
  has had one reviewer.
- **The plan** (`docs/eimp/EIMP-02.plan.md`) names things differently from
  the branch in three places — `einmo reviewer enroll` for `einmo enroll`,
  `[review] require_presence` for `[presence] require`, the touch inside
  `promote` for a separate step. Its protocol gate is unanswered and no
  box is checked.
- **Owed before anyone relies on it**: the check with a real security key.

## Not built

- The touch inside `einmo promote` and inside the review page (choice 9;
  §S.4's WebAuthn carrier).
- ECDSA security keys; device attestation at enrollment (choices 3, 11).
- Per-suite stamp keys in an enrollment (`EIMP-91` §S.8): the enrollment
  names one Ed25519 stamp key.
- Making `interactive` the default source for the verified stage (§S.3,
  §Open Questions) — unchanged.
- (Done 2026-12-30: the README on this branch now has the section, with
  what presence does and does not establish. It is not pinned by a test.)

## What presence evidence does not establish

As `EIMP-02` §S.1: not that the person read or understood anything; not
that the screen showed what was signed; not who touched the device; and not
that the device is hardware, beyond the reviewer's word in the enrollment.
A security key signs with Ed25519, which a quantum computer could forge
(§S.7's stated tension). And an agent that holds the reviewer's passphrase
can enroll a software key — as `software`, or as `hardware` if it makes a
security-key-shaped public key — and the only thing that stops that counting
is a person reading the enrollment file before it is committed.

## Last Updated

**Date**: 2026-12-30 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: The maintainer's answer (wait for a real key); the branch
brought level with `jia` after two merges there, and the one change of
substance that needed.

**Date**: 2026-12-30 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "If this branch were merged: what changes, and for whom";
noted that the README section now exists.

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: F1 — the signed roster of enrollments (the maintainer's
decision): what was built, its test, and what it does not do.

**Date**: 2026-12-29 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added "Independent review": nine faults found by a second
agent and fixed (F1 to F8 in part or whole, F10), what is left open and
why, and which earlier statements in this file were wrong.

**Date**: 2026-12-29
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Created: what the `EIMP-02` prototype branch holds, how to run
it, what was checked against OpenSSH and what was not (no real security
key), the nineteen choices made, and what is not built.
