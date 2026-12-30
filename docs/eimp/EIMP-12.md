---
eimp: D21
title: Identified agents and the signed agent-to-reviewer exchange
author: Claude Code (Fable 5.2) <noreply@anthropic.com>
status: Draft
type: Standards
created: 2026-12-28
supersedes: []
begun: [ ]
---

# EIMP-12: Identified agents and the signed agent-to-reviewer exchange

EIMP numbering is little-endian; the full rules live in `eimp.md` at the
repository root — **read it before creating or editing an EIMP.**

## Abstract

Every agent that uses einmo today signs with the same key, derived from the
empty passphrase and published in the README. An agent's stamp therefore
identifies no agent, and anyone can make one. This EIMP proposes two things.
First, **agent identity**: an agent signs with its own key, and that key is
accepted only if an accountable person has signed a *delegation* naming it,
what it may do, and until when. Second, **the exchange**: when an agent
promotes `output to checked` it attaches a signed *claim* — what it checked
and why it believes each result is correct — and the reviewer's verified
attestation or flag is bound to that claim, so the record shows what the
human was told and what they decided.

This is a **Draft for the maintainer's decision**, written against the
standing goal (2026-12-28) that "einmo facilitates interaction between a
responsible agent (cryptographically identified) and human reviewer of code".
It changes the signed format, so nothing is implemented before the shared
protocol gate (`EIMP-91` §S.9, `EIMP-81` §S.8).

## Motivation

What is true on `jia` (2026-12-28):

- `derive_keypair("")` is "the well-known computer/AI-agent key"
  (`src/signature.rs`); its public half is `5b846599…`, pinned by a golden
  vector. Every default `generated to output` and `output to checked`
  promotion in the committed `zweimomo` fixtures carries it.
- A stamp records `key`, `pubkey`, `signs`, `signature`, `produced_by`
  (the einmo build), and `timestamp`. Nothing says which agent, run by whom.
- `output to checked` claims "the results are correct against the
  specification, justified statement by statement" (`AGENTS.md`). The
  justification has no required form. An envelope may carry a `COMMENTS`
  section, and `einmo flag` takes a reason, but neither is tied to who made
  the claim or to what the reviewer then decided.
- The verified gate bans the one computer key. An agent that derives a key
  from any other passphrase is, to einmo, a human.

Three things follow. A `stage:checked` stamp is not evidence that *any*
review happened, since the key is public. When a checked result turns out
wrong, there is no one to ask and nothing recording what was claimed. And
the single-key ban is the only thing separating agent from reviewer at the
verified stage.

**After this EIMP**, a checked artifact names the agent that vouched for it
and the person answerable for that agent; carries the agent's reasons in a
form a reviewer reads before attesting; and the reviewer's decision is
recorded against those reasons.

## Impact Overview

### Einmo Library User Experience changes

- New public types: `AgentIdentity`, `Delegation`, `ReviewClaim`,
  `SignerClass` (`Anonymous`, `Agent`, `Reviewer`).
- `TestConfig` gains `with_identified_agents_required(bool)`.
- New `Problem` variants: anonymous agent where an identified one is
  required; delegation missing, expired, out of scope, or signed by an
  unauthorized principal; claim missing; attestation not bound to the claim
  present.
- Suites that do not opt in behave as today.

### Einmo Integration changes

- **File format:** delegation records in the repository; a claim section in
  checked artifacts; a claim digest inside verified stamps. All in the new
  envelope version shared with `EIMP-81`, `EIMP-91`, and `EIMP-02`.
- **CLI:** `einmo agent delegate`, `einmo agent list`, `einmo agent revoke`;
  `einmo promote output to checked --claim <file>`; `einmo show` prints the
  signer class, delegation, and claim. All accept `--json`.
- **Configuration:** `[agents] require_identified`, and where delegations
  live.
- **Review tools:** the server, TUI, and page show the agent's claim beside
  each case and record the reviewer's response. This is the visible part of
  the change.
- **Agent harnesses:** an agent needs its own key. How a harness provisions
  one is outside einmo; what einmo requires of it is in §S.3.
- **`AGENTS.md`:** the instruction to agents changes from "you may promote
  to checked after a real review" to "…and you must say what you reviewed".

### Einmo Development changes

- Signer classification becomes one function with one answer per stamp,
  replacing the scattered `is_computer_key` checks.
- The claim has a schema, and the schema is versioned and tested like the
  envelope.
- The tests need several distinct agents and principals; fixtures for them
  are built once.

### Migration

Opt-in, and additive:

1. A principal runs `einmo agent delegate` for each agent they run; the
   maintainer reviews and commits the delegation records.
2. Agents sign with their own keys and attach claims from then on.
3. Existing checked artifacts signed by the anonymous computer key stay
   valid and are reported as `Anonymous`. They are not rewritten; they are
   replaced as cases are next re-checked.
4. When `einmo audit-crypto` (`EIMP-91` §S.7) shows no `Anonymous` checked
   stamps remain, set `[agents] require_identified = true`.

## Specification

### S.1 — Scope, dependencies, and non-claims

Owns: signer classes; agent keys and delegations; the review claim; binding
a reviewer's decision to it; the gate rules.

Depends on: `EIMP-81` (grammar; predecessor evidence §S.4, which the claim
binding extends); `EIMP-91` (suites — an agent key is a key in a suite, and
a delegation names it); `EIMP-02` (the principal who signs a delegation is a
reviewer, and may be asked for presence when doing so).

**What an agent identity will not establish:**

- **Which model produced the work.** A key is held by the harness that runs
  the agent. The delegation records what the principal *says* the agent is.
  Einmo verifies the signature on that statement, not the statement.
- **That the agent's reasoning is sound, or that it did what it claims.** A
  claim is the agent's signed word. Its value is that it is attributable,
  specific, and read by a human before they attest.
- **That the key stayed with the agent.** A principal who lets a key leak is
  answerable for what it signs. That is the point of delegation: someone is.

### S.2 — Proposed steady state — delegate, claim, review, respond

> **Partly exists (2026-12-28).** `SignerClass` (`Anonymous`, `Reviewer`,
> `Unknown`) and `SignerClassifier` are on `jia`, used by the read-only
> `einmo census`. `Anonymous` there is slightly wider than below: it also
> covers a key whose passphrase is stored in the suite's `einmo.toml`, since
> that is as public as the file. A fourth class, `Checker`, marks a key
> listed in the opt-in `[signing] checker_key_prefixes`, which the checked
> gate can now require (`Problem::MissingIdentifiedChecker`) — identity by
> configuration, the unsigned precursor of what this EIMP proposes. There is
> no `Agent` class yet — that needs
> delegations — and the gates do not yet use the classifier; they still call
> `is_computer_key` directly.

Terms:

- **Principal** — a person or organization, identified by a reviewer key,
  who answers for an agent.
- **Agent key** — a key held by one agent deployment or session, in a
  registered suite. Never the empty-passphrase key.
- **Delegation** — a record signed by a principal: the agent's public key, a
  label, the transitions it may make, a validity window, and optional
  constraints (which suites of tests).
- **Signer class** — `Anonymous` (the well-known computer key), `Agent` (a
  key with a valid delegation), `Reviewer` (a key in the reviewer
  authorization policy, `EIMP-81` §S.5). A key that is none of these is
  `Unknown` and is reported as such, never promoted to a class by default.
- **Review claim** — the agent's structured statement about the cases it is
  promoting.

The lifecycle:

1. **Delegate.** A principal creates an agent key (or receives the public
   half from a harness) and signs a delegation. The maintainer reviews and
   commits it.
2. **Work.** The agent generates, compares, and inspects, as `AGENTS.md`
   already describes. Nothing a reviewer signed moves.
3. **Claim and promote.** The agent runs `einmo promote output to checked
   --claim claim.toml`. Einmo validates the claim against its schema, checks
   every promoted case is covered, signs the artifact under the agent key,
   and stores the claim in the signed body.
4. **Review.** The reviewer opens the review tool. Beside each case: the
   result, the agent's claim for it, and who the agent is and answers to.
5. **Respond.** The reviewer attests (`checked to verified`) or flags with a
   reason. Either way the response is signed and carries the digest of the
   claim it responds to.
6. **Later.** Anyone reading the artifact sees the chain: this agent, under
   this delegation from this person, claimed this; this reviewer, having
   been shown that claim, attested.
7. **Revoke.** A principal revokes a delegation by committing a revocation.
   Stamps made inside the validity window before the revocation stay valid;
   the delegation's window and the stamp's timestamp are what is compared,
   with the limits on timestamps stated in §S.4.

### S.3 — Agent keys

An agent key is an ordinary key in a registered suite. Einmo's requirements:

- it is **not** derived from the empty passphrase, and not from any secret
  committed to the repository;
- it is supplied through the existing cascade (`src/config.rs`) for the
  `output` and `checked` stages;
- its public half appears in a valid delegation.

How long a key lives is the principal's choice and the delegation's
`validity`. A key per session with a short window bounds a leak's damage and
ties claims to one run; a long-lived key per deployment is simpler. Both are
valid; the trade is documented rather than decided.

**The verified stage.** Today's rule — the computer key may not stamp
`stage:verified` — generalizes: **no `Anonymous` or `Agent` key may**. With
`[agents] require_identified = true` an `Unknown` key may not either, which
closes the gap where an agent with an arbitrary passphrase is taken for a
person. `EIMP-02`'s presence evidence then applies to what remains.

### S.4 — The delegation

```toml
# einmo.agents/claude-ci.toml — illustrative; the format is a gate item
[delegation]
agent_key   = { suite = "…", public = "…" }
label       = "claude-code, CI runner, einmo repository"
principal   = "…"                       # a reviewer key, per suite
may         = ["generated>output", "output>checked"]
valid_from  = "2027-01-05T00:00:00Z"
valid_until = "2027-04-05T00:00:00Z"
```

signed by the principal, and stored so that the signature covers every
field. Rules:

- `may` never contains `checked>verified`; a delegation that does is
  malformed, not merely ignored.
- The principal must be authorized to delegate. In a single-maintainer
  repository that is the maintainer; the policy input is `EIMP-81` §S.5's.
- A stamp is covered when its key matches, its transition is in `may`, and
  its recorded timestamp is inside the window.

**On timestamps.** A stamp's timestamp is written by the signer. An agent
holding an expired key can write an old date. The window therefore limits an
*honest* agent and makes a dishonest one's forgery a signed false statement;
it is not a cryptographic bound. A real bound needs an independent timestamp
(`EIMP-91` §Open Questions) or session keys that are destroyed. This is
stated in the README, not left to be discovered.

**Format.** Whether a delegation is a new record type or simply an einmo
envelope whose body is the delegation and whose stamp is the principal's —
reusing the verified parsing and signing path rather than adding one — is a
gate item. The second is recommended: no new signature format.

### S.5 — The review claim

The claim is where "justified statement by statement" becomes checkable in
form. Per promoted case:

```toml
[[case]]
id        = "nested_expressions++divisionByZero.js"
verdict   = "correct"                 # or "correct-with-note"
basis     = "spec"                    # spec | prior-verified | reasoning | other
reference = "docs/spec.md#division"   # what it was checked against, if anything
statement = "Division by zero raises; the recorded error text matches §division."
```

and once per batch: what specification was used, what the agent did *not*
check, and anything it is unsure of.

Einmo enforces form, not truth: every promoted case has an entry; `verdict`
and `basis` are from the fixed vocabularies; `statement` is non-empty; a
`reference` that names a file resolves. An agent that cannot honestly write
`correct` does not promote — it flags, which already exists.

**"What I did not check" is mandatory.** The most useful thing an agent can
tell a reviewer is where to look. A claim with that field empty is rejected;
"nothing — every statement above was checked against the reference" is an
acceptable, signed, falsifiable answer.

The claim is stored inside the signed body, so the agent's stamp covers it.

### S.6 — Binding the reviewer's response to the claim

A `stage:verified` stamp, and a flag made from the checked stage, record the
digest of the claim the artifact carried. This extends `EIMP-81` §S.4's
immediate-predecessor evidence with one more field.

What that gives: the claim cannot be swapped after the reviewer attested;
and a reader can tell an attestation made over a claim from one made over an
anonymous, unclaimed artifact. What it does not give is proof the reviewer
read the claim — the review tools make it hard to miss, and that is all.

A flag's reason is the reviewer's reply to the agent. It is signed by the
reviewer and bound to the claim, so the next agent to pick the case up reads
what was claimed and why it was refused.

### S.7 — Gate rules

- **Checked gate**, with `require_identified`: every `stage:checked` stamp is
  `Agent` or `Reviewer`; each `Agent` stamp is covered by a valid delegation;
  each artifact an agent promoted carries a claim entry for itself.
- **Verified gate**: no `Anonymous` or `Agent` stamp in the verified role;
  when the checked artifact carries a claim, the verified stamp's claim
  digest matches it.
- Each failure is its own `Problem`, naming the artifact, the key, and the
  delegation or claim concerned.

### S.7a — What the prototype and its review added

Rules the prototype branch (`eimp-12-agent-identity-prototype`) had to
adopt after an independent review broke the first version; each is argued
in `EIMP-12.workfile.prototype.md` §"Independent review". A design that
goes to the gate of §S.8 should start from them:

- **A claim has one place.** A signed statement is valid only directly
  before the stage stamp of the same stage by the same key. Otherwise
  anyone can append a statement to a finished artifact and it verifies.
- **A reviewer signs over the claim the agent made, or not at all.** A
  file already at the destination is co-signed only if it carries exactly
  the source's statements.
- **Revocation cannot rest on a file being present.** The reviewer signs a
  numbered roster of delegations and revocations; nothing counts except as
  the latest roster lists it (the maintainer's decision of 2026-12-30).
  Rolling back to an older roster with its files is not detected without
  an outside note of the number.
- **A delegation is for one suite**, named in what the reviewer signs.
- **Delegations are never test cases**: their directory is refused at the
  gates, since a delegation is signed by the reviewer's key.
- **Files that do not count are reported whatever the settings**: a
  damaged revocation must not switch a delegation off in silence.
- **Not solved, and stated in §S.4 as a limit**: the time in a claim is
  the agent's own, so revocation does not bind someone who still holds
  the key. A bound needs a time the agent does not choose.

### S.8 — Protocol decision gate (@human)

Shared with `EIMP-91`, `EIMP-02`, and `EIMP-81`. For this EIMP the
maintainer approves or amends: the delegation format and location; the claim
schema and its vocabularies; where the claim sits in the envelope; the claim
digest's place in the verified stamp; what `Unknown` keys may do by default;
and the README wording for what an agent identity does and does not
establish.

## Test Plan

- **Classification** — one function, table-tested: the computer key →
  `Anonymous`; a delegated key → `Agent`; a configured reviewer →
  `Reviewer`; anything else → `Unknown`.
- **Delegation** — valid; expired; not yet valid; transition outside `may`;
  signed by a non-principal; any field altered; `checked>verified` in `may`
  is malformed.
- **Claim form** — a missing case entry, an unknown verdict, an empty
  statement, an empty "not checked", and an unresolvable reference are each
  rejected at promotion with a message naming the case.
- **Binding** — swapping the claim after attestation fails the verified
  gate; an attestation over an unclaimed artifact is distinguishable.
- **Verified stage** — an `Agent` key is refused there, as the computer key
  is today; with `require_identified`, an `Unknown` key is too.
- **Legacy** — the committed `zweimomo` fixtures verify unchanged and report
  `Anonymous`.
- **Comprehensive test** — a principal delegates; the agent promotes with a
  claim; the review record shows it; the reviewer flags one case with a
  reason and attests the rest; a second agent run reads the flag; revoking
  the delegation leaves earlier stamps valid and refuses new ones.

Not testable: that a claim is true. That is what the reviewer is for.

## Rejected Alternatives

### A. Keep one computer key and record the agent's name in metadata

Simple, and worthless as evidence: anyone can write any name beside a
signature anyone can make.

### B. A registry of agent keys with no delegation

Lists who may sign but not who answers for them, for what, or until when.
Accountability is the requirement, and it needs the signed statement.

### C. Verify the model itself — provider-signed attestations of what ran

It would answer "which model", which this EIMP cannot. Rejected for now: it
depends on infrastructure outside einmo and would make einmo unusable
without it. The delegation's label is where such an attestation would be
referenced if it becomes available.

### D. Free-text justification only

That is today, in a `COMMENTS` section. It cannot be checked for coverage,
and a reviewer cannot rely on finding the same things in the same place.

### E. Require claims but leave them unsigned beside the artifact

Then the claim can change after the reviewer read it. The value is in the
binding.

## Open Questions

- **May a reviewer key also act as an agent's key?** A person who promotes
  to checked by hand is a `Reviewer` at that stage; should they owe a claim?
  Probably yes for uniformity — the form is as useful from a human.
- **Per-session or per-deployment keys as the documented default?**
- **Should a delegation be able to limit an agent to particular suites or
  paths?** Useful in a monorepo; more policy to get wrong.
- **Does `generated to output` need an identified agent?** Its claim is
  deliberately weak; requiring identity there may be friction without value.
- **Where does the agent's uncertainty go when it is about the
  specification, not the result?** That is the start of a conversation with
  the reviewer, and may deserve its own record type.

## References

- `EIMP-81` §S.4 (predecessor evidence), §S.5 (reviewer authorization).
- `EIMP-91` — suites, the census, the shared gate.
- `EIMP-02` — presence; what remains at the verified stage once agents are
  excluded by class.
- `EIMP-31.design.human_responsibility.md` — "Proposal Is Not Approval",
  "Review Rationale".
- `EIMP-1` — the review loop the claim is displayed in.
- Code: `src/signature.rs` (`computer_keypair`, `is_computer_key`),
  `src/einmo_suite.rs` (`evaluate_verified_attestation`), `src/config.rs`
  (`KeySource`, the cascade), `src/review.rs` (`Decision::Flag`, the
  `COMMENTS` section).

## Last Updated

**Date**: 2026-12-30
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Added §S.7a: the rules the prototype had to adopt after its
independent review (a statement's one place, co-signing only the source's
claim, the signed roster, suite binding, reserved directory, reporting
files that do not count) and the limit that remains.

**Date**: 2026-12-28 (3)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §S.2 — noted the opt-in `checker_key_prefixes` gate requirement
now on `jia`, and that it is configuration, not the signed delegation
proposed here.

**Date**: 2026-12-28 (2)
**Updated By**: Claude Code (Fable 5.2)
**Changes**: §S.2 — noted which signer classes already exist on `jia` (for
the read-only census) and what is still proposed.

**Date**: 2026-12-28
**Updated By**: Claude Code (Fable 5.2)
**Changes**: Initial draft, written against the maintainer's 2026-12-28 goal
that einmo mediate between a responsible, cryptographically identified agent
and a human reviewer. Nothing is implemented.
