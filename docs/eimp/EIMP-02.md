---
eimp: D20
title: Evidence of human presence at the verified stage
author: Claude Code (Fable 5.2) <noreply@anthropic.com>
status: Draft
type: Standards
created: 2026-12-28
supersedes: []
begun: [ ]
---

# EIMP-02: Evidence of human presence at the verified stage

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.**

## Abstract

Einmo's `checked to verified` promotion is meant to be a human's act. Today
the only thing that makes it one is that the signer knew a passphrase — and a
passphrase can be typed by a person, read from an environment variable, or
stored in `einmo.toml`, with no trace of which. This EIMP proposes that a
`stage:verified` attestation can carry, and a repository can require,
**presence evidence**: a signature made by a hardware authenticator that
signs only when physically touched, over the digest of exactly what is being
attested, from a key enrolled for that reviewer. It also states precisely
what that evidence does and does not establish, and offers a weaker interim
step that needs no hardware.

This is a **Draft for the maintainer's decision**, written against the
standing goal (2026-12-28) that "einmo enforces human in the loop
cryptographically". It changes the signed format and adds a security
dependency, so nothing is implemented before the shared protocol gate
(`EIMP-91` §S.9, `EIMP-81` §S.8).

## Motivation

`AGENTS.md` says: "`checked to verified` is not an agent's to give — it needs
a human passphrase, and einmo detects a computer key used there." Reading
the code on `jia` (2026-12-28), what is actually enforced is narrower:

- The verified gate rejects the one well-known empty-passphrase key, in any
  position (`evaluate_verified_attestation`, `src/einmo_suite.rs`).
- If a reviewer key prefix is configured, some verified stamp must match it.
- The passphrase reaches einmo by a five-tier cascade (`src/config.rs`):
  `--passphrase`, `--stdin-passphrase`, `EINMO_PASSPHRASE`,
  `einmo.toml [signing.<stage>]`, then an interactive prompt.

So any process that holds the reviewer's passphrase — a shell with the
variable exported, a CI job, an agent running in the reviewer's terminal —
produces a verified stamp that is byte-for-byte what the reviewer's own hand
would produce. Einmo says so honestly (`README.md` §"Current integrity claims
and boundaries"; `EIMP-81` §S.5: "'Human' remains a policy label"). The goal
asks for more than honesty about the gap.

The adversary that matters most here is not a thief. It is **a well-meaning
agent with the user's own privileges**, finishing a task, that finds the
passphrase within reach and completes the last promotion. Nothing malicious
happens and the human was never in the loop. A design that stops that case
reliably, and makes the deliberate cases visible, is worth having even though
it cannot stop a compromised machine.

**After this EIMP**, a verified attestation can show that a physical action
was performed on a specific enrolled device for these specific bytes; a
repository can require it; and an attestation without it is reported as
exactly that.

## Impact Overview

### Einmo Library User Experience changes

- New public types `PresenceEvidence` and `PresenceLevel`; `Stamp` (or the
  verified attestation view) exposes the level it carries.
- `TestConfig` gains `with_required_presence(PresenceLevel)`.
- New `Problem` variants: presence evidence missing, invalid, from an
  unenrolled device, or covering different bytes.
- No change for suites that do not ask for presence.

### Einmo Integration changes

- **File format:** a presence assertion attached to a `stage:verified` stamp,
  in the new envelope version shared with `EIMP-81` and `EIMP-91`.
- **Configuration:** `einmo.toml` gains `[review] require_presence` and a
  reviewer enrollment record (§S.5).
- **CLI:** `einmo reviewer enroll`, `einmo reviewer list`; `einmo promote
  checked to verified` asks for a touch when presence is required; `einmo
  show` and `einmo verify` report the presence level. All accept `--json`.
- **Interim (§S.3):** the verified promotion can be configured to refuse a
  passphrase from any non-interactive tier. This is a behavior change for
  anyone scripting verified promotions.
- **Hardware:** reviewers who must provide presence need a FIDO2 security
  key. Nothing else does.
- **Dependencies:** one for verifying authenticator signatures in-process;
  signing may delegate to an existing tool (§S.4). Chosen at the gate.
- **CI:** the verified *gate* verifies presence evidence offline with no
  device. Only *making* an attestation needs one.

### Einmo Development changes

- A new concept, **presence level**, separate from signature validity and
  from reviewer authorization. All three are reported independently.
- Tests cannot touch a real device. The design needs a software authenticator
  for tests whose assertions are structurally valid but whose enrollment
  marks them as software — which is also how the gate is proven to reject
  unenrolled devices.
- The claim wording in the README is part of the deliverable and is pinned by
  test, as `EIMP-41` did for today's claims.

### Migration

None is forced. A repository opts in:

1. Each reviewer runs `einmo reviewer enroll` with their security key; the
   maintainer reviews and commits the enrollment record.
2. New verified promotions carry presence evidence.
3. Existing verified artifacts are brought forward by the reviewer
   re-attesting (`einmo restamp`, `EIMP-91` §S.5), this time with a touch.
4. When `einmo audit-crypto` (`EIMP-91` §S.7) shows every verified artifact
   carries presence evidence, set `[review] require_presence = "hardware"`.
5. Rollback before step 4 is "do nothing"; evidence is only appended.

## Specification

### S.1 — Scope, dependencies, and non-claims

Owns: presence levels; the presence assertion and what it signs; device
enrollment; the gate rule; the interim source restriction; the claim wording.

Depends on: `EIMP-81` (versioned grammar, reviewer authorization — presence
is an additional input to that policy, not a replacement); `EIMP-91` (the
suite registry; re-attestation; the census).

**What presence evidence will not establish**, stated first because it is the
part most easily oversold:

- **That the person read or understood anything.** A touch is an action, not
  comprehension. Helping the reviewer understand is pillar 2's work.
- **That the screen showed the truth.** A compromised machine can display one
  thing and present another for signing. The authenticator signs a digest it
  cannot display.
- **Who touched it.** Touch proves *someone present*; a device with a PIN or
  biometric (user verification) narrows that to someone who could unlock it.
- **That the device is hardware,** unless its enrollment carried an
  attestation the maintainer accepted (§S.5).

What it does establish: at signing time, an action was performed on a device
holding a key that does not leave it, for a challenge derived from these
exact bytes. That is enough to make "an agent finished the job on its own"
impossible without someone's finger.

### S.2 — Proposed steady state — enroll, attest with a touch, verify offline

Terms:

- **Presence level** — `None` (a passphrase key; today), `Interactive` (the
  passphrase came from a terminal prompt — recorded, not provable; §S.3),
  `Hardware` (a valid assertion from an enrolled authenticator with the
  user-presence flag set), `HardwareVerified` (the same, with the
  user-verification flag: PIN or biometric).
- **Presence assertion** — the authenticator's signature and the data it
  signed, stored with the stamp.
- **Enrollment record** — a reviewer's authenticator public key, its
  attestation if any, and the reviewer's stamp key it accompanies, committed
  to the repository.

The lifecycle:

1. **Enroll.** A reviewer runs `einmo reviewer enroll`. The device creates a
   key; einmo writes an enrollment record. A maintainer reviews and commits
   it. This is the trust decision, and it is a human reviewing a diff.
2. **Review.** Unchanged — the review loop (`EIMP-1`) or the CLI.
3. **Attest.** `einmo promote checked to verified` derives the reviewer's
   stamp key as today, then asks the device to sign a challenge that is a
   domain-separated digest of everything the batch attests (§S.4). The
   device blinks; the reviewer touches it; the assertion is stored.
4. **Verify.** Anywhere, with no device: check the stamp, check the
   assertion's signature against the enrolled key, recompute the challenge
   from the artifact bytes, read the flags, report the level.
5. **Gate.** The verified gate compares the level against
   `require_presence` and reports a shortfall as its own problem — never as
   an invalid signature.
6. **Lose a device.** Remove its enrollment record; enroll a replacement.
   Attestations already made stay valid, as they should: they were true when
   made. A *stolen* device is the case for user verification and for prompt
   removal.

### S.3 — Interim, without hardware: restrict where the passphrase may come from

Independent of everything else here and needing no format change:

```toml
[signing]
verified_source = "interactive"   # refuse --passphrase, stdin, env, and toml for this stage
```

> **Implemented 2026-12-28 as an opt-in, off by default** — ahead of this
> EIMP's acceptance, because it changes no signed byte and no default, and
> can be removed without trace. `TestConfig::
> with_verified_passphrase_interactive_only`; the cascade
> (`resolve_stage_key`) and the review server's execute route both honor it.
> The spelling above is the implemented one: `[signing] verified` is already
> the stage's passphrase, so the setting could not live at
> `[signing.verified]`. Whether it becomes the **default** remains the open
> question below, and remains the maintainer's.

With this set, the verified promotion accepts a passphrase only from the
terminal prompt. It stops the accidental case — a passphrase left in the
environment — and makes a deliberate bypass something an agent has to go out
of its way to do. **It is not cryptographic evidence of anything:** a process
with a pseudo-terminal can answer a prompt, and the resulting stamp is
indistinguishable from any other. It is specified because it is cheap and
closes the commonest path, and it must be documented as a guard rail, not a
proof.

Recommended default once this EIMP is accepted: `interactive` for the
verified stage when no hardware requirement is set. That is a behavior change
and is the maintainer's call (§Open Questions).

### S.4 — The presence assertion: adopt, do not invent

`rust_instructions.md` forbids inventing cryptographic protocols, and this
problem has a deployed standard. FIDO2 authenticators produce an assertion
over a caller-supplied challenge; the signed data includes a flags byte with
**user presence** and **user verification** bits and a signature counter, and
the private key does not leave the device.

Two established carriers exist, and the gate chooses between them:

| Carrier | For | Against |
|---|---|---|
| **OpenSSH security-key signatures** (`sk-ssh-ed25519@openssh.com`, the `SSHSIG` format made by `ssh-keygen -Y sign`) | Reviewers already hold these keys; Git signs commits with them; signing needs only OpenSSH; a namespace field gives domain separation; verification is a documented, static format | Depends on an external tool to *sign*; device attestation at enrollment is a separate step |
| **WebAuthn / CTAP2 directly** | Full control of attestation and flags; the review server could ask for the touch from the browser page, at the moment of review | More code on a security boundary; a platform library for device access |

Recommendation for the gate: the SSH carrier first, because it adds the least
new code to the trust boundary, with the WebAuthn carrier left open as the
way the review page asks for a touch.

The challenge, whichever carrier:

```text
challenge = H( "einmo:presence:v1" ‖ suite-id ‖ stage ‖ batch-digest )
```

where `batch-digest` commits to the ordered identifiers and full bytes of
every artifact the reviewer is attesting in this action — the same inputs the
stage section signature already digests (`src/corpus_signer.rs`). **One touch
per batch, not per artifact:** a touch per file trains the reviewer to tap
without looking, which is the opposite of the goal. Each artifact's stamp
records the batch digest and its own position, so a single artifact can be
verified against the assertion without the rest being unchanged since.

The exact layout, hash, and carrier are §S.7 gate items.

### S.5 — Enrollment, and what makes a device "hardware"

An enrollment record names: the reviewer's label; their stamp public key per
suite (`EIMP-91` §S.8); the authenticator public key; whether the key
requires user verification; and the device's attestation, if it gave one.

Without an attestation, einmo cannot tell a security key from software that
imitates one. The design does not pretend otherwise: the level reported is
`Hardware` only for a device whose enrollment the maintainer accepted, and
the acceptance is a committed, reviewable change. In a small project that is
the maintainer looking at a colleague's key; in a larger one it is checking
an attestation certificate against the manufacturer's root. Both are
supported; neither is automated away.

### S.6 — The gate rule

For each verified artifact, in addition to `EIMP-81` §S.5's authorization:

- compute the highest presence level among its valid `stage:verified` stamps
  from authorized reviewers;
- if it is below `require_presence`, report
  `Problem::InsufficientPresence { have, need }` naming the artifact;
- an assertion that fails to verify, covers different bytes, or comes from an
  unenrolled device is an error in its own right, not a lower level.

An agent's stamp can never carry presence evidence at the verified stage,
because agents may not stamp that stage at all (`EIMP-12`).

### S.6a — What the prototype and its review added

Rules the prototype branch (`eimp-02-human-presence-prototype`) had to
adopt after an independent review broke the first version; each is argued
in `EIMP-02.workfile.prototype.md` §"Independent review". A design that
goes to the gate of §S.7 should start from them:

- **Removal cannot rest on a date.** A record's date is written by the
  machine and anyone can rewrite it. The reviewer-signed removal lists the
  records that stay good.
- **Removal cannot rest on a file being present.** Deleting the removal
  undid it. The reviewer signs a numbered roster of every enrollment and
  removal; nothing counts except as the latest roster lists it (the
  maintainer's decision of 2026-12-30). Rolling back to an older roster
  together with its files is not detected without an outside note of the
  number.
- **An enrollment is for one suite**, named in what the reviewer signs, and
  the suite is in the challenge.
- **Enrollments and presence records are never test cases.** Their
  directories are refused at the verified gate, since an enrollment is
  signed by the reviewer's key and could otherwise be relabelled as an
  attested result.
- **The signed text names every artifact**, not a count — though a security
  key displays none of it (§S.1).

### S.7 — Protocol decision gate (@human)

Shared with `EIMP-91` §S.9 and `EIMP-81` §S.8 — one gate, one format change.
For this EIMP the maintainer approves or amends: the carrier; the challenge
layout and hash; the batch digest's exact inputs; the enrollment record's
format and where it lives; the verification crate, with its audit and
maintenance record; whether `Interactive` becomes the default source for the
verified stage; and the README claim wording.

**A tension to decide knowingly.** Security keys in the field today sign with
classical elliptic-curve algorithms. A presence assertion is therefore
quantum-forgeable even when the stamp beside it is post-quantum. The proposal
is to treat the presence mechanism as its own registered, versioned
component — exactly as `EIMP-91` treats signature suites — so that a
post-quantum authenticator standard, when devices exist, is a registry entry.
Until then the verified claim is: post-quantum integrity and authorization
from the stamp; presence from a classical device. That should be said in the
README in those words.

## Test Plan

- **A software authenticator for tests** producing structurally valid
  assertions with chosen flags, enrolled as software.
- **Level computation** — passphrase only → `None`; assertion with
  user-presence → `Hardware`; with user-verification → `HardwareVerified`.
- **Binding** — an assertion made for one batch fails against another; a
  body byte changed after attestation fails; an artifact verifies against its
  batch assertion on its own.
- **Flags are read from signed data** — clearing the user-presence bit in the
  stored data invalidates the signature rather than lowering the level.
- **Enrollment** — an assertion from an unenrolled key is an error; removing
  an enrollment does not invalidate past attestations but blocks new ones.
- **Gate** — `require_presence` below, at, and above what the corpus has;
  the problem names the artifact and both levels; an unconfigured suite is
  unaffected.
- **Interim source restriction** — with `source = "interactive"`, each of the
  four non-interactive tiers is refused for the verified stage with a message
  naming the setting, and other stages are unaffected.
- **Claims** — README wording for what presence does and does not establish
  is pinned by test.
- **Comprehensive test** — enroll; attest a batch with the software
  authenticator; gate green at `Hardware`; tamper one artifact, strip one
  assertion, and swap in an unenrolled key, each producing its own named
  problem.

Not testable in CI: that a real device required a real touch. That is the
device's certified behavior, and a manual check with real hardware is a plan
item with its result recorded.

## Rejected Alternatives

### A. Restrict the passphrase source and call that the human in the loop

Cheap, and worth doing (§S.3) — but it is a guard rail. Offering it as the
answer to "cryptographically enforced" would be claiming more than it gives.

### B. A CAPTCHA, a typed confirmation, or a timed delay

All are things a process can do. They add friction for the human and none for
the agent.

### C. A touch per artifact

More evidence in principle, less in practice: it trains reflexive tapping
and makes a 200-case review physically tedious. One touch over a digest of
the whole batch binds every artifact just as firmly.

### D. Record the review session (screen, keystrokes) as evidence

It would speak to attention rather than mere presence, which is attractive.
Rejected here: it is unverifiable by a third party, invasive, and large.
What a reviewer looked at is better captured as structured data by the
review tools — pillar 2's work, not this EIMP's.

### E. Wait for post-quantum security keys

Rejected: the gap exists now, classical presence evidence is far better than
none, and making the mechanism a registered component (§S.7) means waiting
buys nothing.

## Open Questions

- **Should `source = "interactive"` become the default for the verified
  stage?** It breaks scripted verified promotions, which arguably should not
  exist.
- **Is user verification (PIN or biometric) required, or is touch enough?**
  Touch stops the agent; verification also stops a colleague at an unlocked
  desk.
- **Where do enrollment records live** — `einmo.toml`, a directory of signed
  records, or alongside the suite? They are trust roots and deserve the same
  review as code.
- **Should presence be requestable at `output to checked` too?** Today that
  promotion is explicitly open to agents; some teams may want a human there.
- **Remote review.** A reviewer using the review server from another machine
  needs the touch to happen where they are — the WebAuthn carrier. In scope
  for a first version, or follow-on?

## References

- `EIMP-81` §S.5 — reviewer authorization; "'Human' remains a policy label".
- `EIMP-91` — suite registry, re-attestation, census, and the shared gate.
- `EIMP-12` — agent identity; agents never stamp the verified stage.
- `EIMP-41` — the claim matrix; ledger D12 (no configured reviewer).
- `EIMP-31.design.human_responsibility.md` — "Proposal Is Not Approval";
  "What Einmo Cannot Guarantee".
- Code: `src/config.rs` (the passphrase cascade), `src/einmo_suite.rs`
  (`evaluate_verified_attestation`), `src/corpus_signer.rs` (the stage
  digest).
- External, **to be verified against the primary documents at the gate**
  (written from the author's knowledge, not re-checked on 2026-12-28): W3C
  Web Authentication; FIDO Alliance CTAP 2; OpenSSH `PROTOCOL.u2f` and
  `PROTOCOL.sshsig`.

## Last Updated

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added §S.6a: the rules the prototype had to adopt after its
independent review (removal by signed list and signed roster, suite
binding, reserved directories, artifacts named in the signed text).

**Date**: 2026-12-28 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Note only — measured a weakness this EIMP's hardware-held key
would remove: because key derivation uses a fixed, published salt and the
public key is in every artifact, a reviewer's passphrase can be guessed
offline at about 47 ms per guess per core (a million common passwords in
about 7 core-hours). `jia` now documents this and warns on short passphrases;
see evidence ledger D29. A per-reviewer salt would be a smaller, separate
remedy and is a protocol change for the maintainer to decide. No status
change.

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §S.3 — recorded that the interim source restriction is
implemented as an opt-in (off by default), corrected its `einmo.toml`
spelling to the implemented `[signing] verified_source`, and noted that the
default is still undecided. This EIMP's status and plan are untouched.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial draft, written against the maintainer's 2026-12-28 goal
that einmo enforce the human in the loop cryptographically. Nothing is
implemented.
