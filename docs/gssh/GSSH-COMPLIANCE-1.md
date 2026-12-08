# GSSH-COMPLIANCE/1 — the GSSH compliance envelope

Contract identifier: `GSSH-COMPLIANCE/1`. Status: **Candidate**. Decision
[D22](decisions.md) records why it has this name and not a profile number.

This is not a language profile. It adds no GY-LANG syntax and changes no
admission rule of any GSSH profile. It defines the evidence a Goya project
must keep to make a complete, auditable claim about its GSSH consumers. It
reports over GSSH/1 through GSSH/7, and it will cover later profiles without
needing a new number.

> **History.** This text was drafted on 30 November 2026 on `diablos/phase0`
> as "GSSH/6, project-wide consumer compliance". That branch had not yet
> received the 29 November renumbering (GSSH/5 = static phrasing, D17;
> GSSH/6 = capability-backed exception resolution, D18 and D19). So the
> number 6 was used twice. The owner resolved this on 8 December 2026 (D22):
> the envelope takes no profile number, and the draft's references to
> "GSSH/5 capability resolution" now mean GSSH/6.

A source scene is still admitted by its selected language profile. A project
may claim GSSH-COMPLIANCE/1 only when:

* every active consumer is registered;
* its admitted subset is explicit; and
* every construct it admits is either implemented or refused with a
  source-bound diagnostic.

Registration alone is not implementation, and it is not platform
qualification.

## Required consumer record

The register has a row for each parser, compiler, runtime admission boundary,
preview and maintained conformance client. Each row records:

1. a stable consumer identifier, source root, owner, and the selected profile
   or an explicit range of profiles;
2. the admitted semantic subset and the unsupported constructs, with their
   exact refusal codes and source-range behaviour;
3. references to shared conformance results and to consumer-specific tests;
4. build, runtime and named-platform qualification evidence, each labelled
   separately, with unverified claims marked as unverified; and
5. a disposition: `implemented`, `partial`, `pinned`, `blocked` or `provider`.

Two kinds of row record more:

* Desktop compiler rows carry `desktop_target = true` and window-control
  evidence (below).
* Rows that admit GSSH/7, or select a logic set, carry `logic_sets` (below).

The dispositions mean:

* `pinned` is compliant only when all three hold:
  * the older profile is intentional;
  * its compatibility boundary is tested; and
  * it cannot silently accept semantics it does not implement.
* `partial` and `blocked` record inventory. They never count toward a
  project-wide compliance pass.
* `provider` marks shared admission or conformance infrastructure, not a
  target compiler.

## Project compliance gate

The shared gate fails when:

* a maintained consumer is missing from the register;
* an evidence path is stale;
* required profile or refusal information is absent; or
* a registered consumer has no passing conformance result.

It reports four independent dimensions:

* strict source admission;
* semantic preservation or exact refusal;
* runtime behaviour; and
* platform qualification.

Passing one dimension does not imply passing another.

`python3 scripts/gssh_compliance.py` checks four things:

* the register schema;
* evidence paths, which may not leave the repository;
* coverage: every Rust source root that calls a strict admission API, or a
  GSSH/7 selection API, needs a row; and
* the logic-set and window-control rules below.

`--require-complete` also rejects `partial` and `blocked` dispositions. The
validator does not run conformance suites or verify platform qualification,
so a successful exit alone never establishes compliance. CI runs the
validator and its regression suite.

Every admitted semantic must be carried through lowering and runtime, or
rejected before target output. No compiler may discard an unknown or
unsupported construct. No generated artifact may claim a platform result
without named-platform evidence. Older profile APIs and their fixtures stay
available. Migration is explicit, and it never relabels a prior profile.

## Logic-set evidence (GSSH/7)

[GSSH/7](GSSH-7.md) lets an interaction carry a scoped C unit beside its pure
set, or instead of it. A consumer that might receive such a scene must show
what it does with the unit. A row whose source admits GSSH/7 or selects a
logic set declares one of these `logic_sets` values:

| `logic_sets` | Meaning | The validator checks |
| --- | --- | --- |
| `provider` | Shared admission and selection (goya-lang). | The source admits GSSH/7 or selects a logic set. |
| `producer` | Emits GSSH/7 scenes and units (Vatican). | It verifies units by `sha256` (`GY-E1029`). |
| `compile` | Selects with `TargetLogic::for_platform`, then compiles and links the selected units. | It verifies each unit before compiling it (`GY-E1029`). |
| `dispatch` | Runs units through a bridge that a `compile` row built. | Its `bridge` names a `compile` row. |
| `pure_only` | Admits GSSH/7 but runs only pure sets. | It refuses `pure: absent` (`GY-E1028`, or `PureLogicAbsent`). |

A row without `logic_sets` admits only profiles before GSSH/7. It refuses a
scoped block at admission with `GY-E1026`, so it needs no logic-set evidence.
The validator also rejects stale claims:

* a row that declares `logic_sets` but has no GSSH/7 call in its source;
* a row whose profile range does not name GSSH/7;
* a row that uses GSSH/7 without declaring `logic_sets`.

The shared strict conformance corpus for this dimension is
`crates/goya-lang/tests/gssh7_corpus.rs`. The roll-out is in
[`GSSH-7-rollout.md`](GSSH-7-rollout.md).

## Desktop window-control evidence

Desktop compilers draw generated window chrome from compiled assets, not from
the host's frame. They are registered with `desktop_target = true`: Emperor
on the Wayland desktop, and Sash on the Windows desktop. Their gallery
assembly is therefore subject to the GY-GGM/1 desktop admission rule
(`GGM-E6005`).

Under that rule, a `.ggm` linked for a `desktop/<host>` target is refused
unless it defines a window-control `.gvi` with two properties:

* its accessible `control` state space covers `minimize`, `maximize` and
  `close`; and
* each of those states resolves against its declared parent binding.

A desktop row carries exactly one of these:

* `window_controls`: a path to the linked stock library or to a conforming
  replacement; or
* `window_controls_gap`: a named gap. A row with a gap stays `partial` or
  `blocked`.

Passing the parser oracles alone never satisfies this dimension.

`goya-ggm` and the stock library `assets/window-controls/` (twelve GY-GVI/0
sets, CC0) were written on `diablos/phase0`, and they are not yet merged into
this line. Until they are, Emperor and Sash name the gap.

## Relationship to the language profiles

| Profile | Status | Relationship to compliance |
| --- | --- | --- |
| GSSH/2 | Approved | Reported over directly. |
| GSSH/3, GSSH/3-live | Candidate | Reported over directly. |
| GSSH/4, GSSH/4-live | The base for new work (D15) | Reported over directly. |
| GSSH/5, GSSH/5-live | Candidate (D17, static phrasing) | Reported over directly. |
| GSSH/6 | Candidate (D18, D19) | A resolver delta over GSSH/4 admission, with no `admit_v6`. Report it as resolver evidence (`goya-caprichios`), not as a parser profile. |
| GSSH/7, GSSH/7-live | Approved (D21) | Adds the logic-set dimension above. |

A project report must state each profile's status. Reporting compliance over
a profile does not make a consumer a parser for that profile.

The machine-readable register is
[`consumer-compliance.toml`](consumer-compliance.toml). The roadmap is in
[`GSSH-COMPLIANCE-1-roadmap.md`](GSSH-COMPLIANCE-1-roadmap.md).
