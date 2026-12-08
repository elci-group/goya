# GSSH/7 roll-out — consumers of scoped logic sets

Status: **roadmap**, 8 December 2026. [GSSH/7](GSSH-7.md) is approved (D21, 2
December 2026), so its text does not change. New constructs go to the next
profile (D11). This document tracks how each consumer adopts the approved
profile. Evidence is kept in the compliance register
([GSSH-COMPLIANCE/1](GSSH-COMPLIANCE-1.md), `logic_sets`).

## Fail-closed baseline

A consumer that has not adopted GSSH/7 is already safe:

* every strict profile from GSSH/2 to GSSH/5-live refuses a `scoped c` block
  with `GY-E1026`, at the block;
* GSSH/1 refuses earlier, because it has no `@state` and no `@interaction`;
* the compatibility parser `parse()` also refuses the block.

The shared corpus checks each of these cases. A consumer does not need to do
anything to stay safe. It adopts GSSH/7 only when it wants to accept scenes
produced by Vatican.

## State on 8 December 2026

| Consumer | Platform | `logic_sets` | State |
| --- | --- | --- | --- |
| goya-lang | — | `provider` | Admission (`admit_v7`, `admit_v7_live`), `logic_set::select`, `verify_unit`, `GY-E1026` to `GY-E1029`. |
| goya-vatican | — | `producer` | VAT-B01 to VAT-B04. `pure: equivalent` is emitted only for D1-shaped bodies, and is checked differentially (including 64-bit overflow). |
| Emperor | `linux` | `compile` | Selects with `for_platform("linux", Pure)`. Verifies each selected unit, then links the units into a static bridge. |
| goya-scoped-runtime | `linux` | `dispatch` (bridge: emperor) | The only unsafe boundary. Checks slice lengths, booleans and read-only keys. |
| goya-scene-runtime | `linux`, `webos` hosts | `dispatch` (bridge: emperor) | Since R3, needs an installed executor **and** a platform in the table. |
| Aragon, Nevada, Sash, Neptune | scoped-C eligible | — | Not adopted; stay at GSSH/4 or earlier (`GY-E1026`). |
| Maja, Arachnid, Viuda | `browser`, `webos` | — | Not adopted; stay at GSSH/4 or earlier (`GY-E1026`). |

## Work items

### R1 — Land the profile (done locally)

* The Vatican work, including GSSH/7, is commit `acdfbadb` on
  `disparates/vatican`.
* It is not pushed. Pushing needs the owner's approval.

### R2 — Shared strict conformance corpus (done)

`crates/goya-lang/tests/gssh7_corpus.rs` has 9 tests. They cover:

* `GY-E1026` under every earlier strict profile and handoff, at the exact
  block range;
* every `GY-E1027` admission rule, at the block:
  * the shapes of the unit path, entry and digest, including the 63-byte entry
    limit;
  * `int` and `bool` keys only;
  * agreement between the `pure` marker and the set statements;
  * uniqueness of unit and entry across interactions;
* `GY-E1000` for the key set and order;
* the full selection table: 9 platforms × 2 preferences × 3 declarations;
* `GY-E1029` digest verification;
* `PureLogicAbsent` for pure-only consumers;
* the live split, and determinism under byte deletion.

Every rule of the approved text held. The corpus found no defect in
`goya-lang`.

### R3 — Hosts never widen the table (fixed)

**Finding.** `goya-scene-runtime` built its `TargetLogic` from "an executor
is installed". It never consulted `platform_admits_scoped_c`. A webOS host
that installed an executor would therefore have run scoped units. GSSH/7
forbids this: "Hosts never widen it."

**Fix.**

* `ScopedExecutor` now declares `platform()`.
* Scoped logic is selected only when an executor is installed **and** its
  platform admits scoped C.
* A new regression test checks that an executor on `browser`, `webos` or a
  name outside the table is ignored, and that the scene is refused with
  `GY-E1028`.

### R4 — Native targets adopt `compile`

Order: Aragon (`android`, NDK), Nevada (`android_tv`), Sash (`windows`),
Neptune (`ios`, `tvos`, `macos`, once the Apple gates are open). Each target:

1. admits through `admit_v7` or `admit_v7_live`;
2. selects with `TargetLogic::for_platform(<its platform>, Preference::Pure)`;
3. calls `verify_scoped_unit` before compiling a unit (`GY-E1029`);
4. compiles under GY-SCOPED-C/0, with the transaction rule: a scratch copy of
   state, committed only when the return value is 0;
5. runs a D1-versus-C differential over the Vatican corpus, including
   overflow, and attaches named-platform evidence before claiming a runtime
   result;
6. registers with `logic_sets = "compile"`. The validator fails a `compile`
   row whose source never verifies a unit.

Pure is the default preference. A target prefers scoped C only for a reason
of its own (GSSH/7, "Selecting a logic set").

### R5 — Web targets adopt `pure_only`

Maja (`browser`), Arachnid and Viuda (`webos`) cannot use scoped C. They
gain something from GSSH/7 only by running `pure: equivalent` scenes on the
D1 VM:

* `select` returns the pure set for those scenes;
* `pure: absent` is `GY-E1028` at load.

Maja is the smallest step. Admit `admit_v7` and `admit_v7_live` in the
manifest path, refuse `GY-E1028`, register `pure_only`, and add a browser
fixture from VAT-B01.

### R6 — Producer evidence

Vatican's `pure: equivalent` is an assertion that Vatican carries itself.
GSSH/7 does not prove it. Keep the differential tests next to every body
shape Vatican adds: circles, lines, text and conditional draws, all still
open in VATICAN-0. Each new shape needs its own differential test before
Vatican emits `equivalent` for it.

### R7 — Profile composition (owner decision)

GSSH/7 is GSSH/4 plus scoped C. It does not include GSSH/5 static phrasing.
A scene with both `@universal` phrasing and a `scoped c` block is admitted by
no profile. GSSH/6 composes freely, because it resolves D10 rules that GSSH/7
admission already produces. Combining GSSH/5 with GSSH/7 would need a new
profile, not an edit to either one.

### R8 — Candidates for a later profile (not GSSH/7)

From "Not in GSSH/7", none of them started:

* `@platform` rules that name a logic set;
* D2 effects in scoped units;
* WebAssembly units, so that `browser` and `webos` could join the table;
* types beyond `int` and `bool`, including `text` keys;
* languages other than C.

Each one needs an owner decision and its own profile number.

### R9 — Reconcile with `diablos/phase0`

The uncommitted `diablos/phase0` tree (`/home/sal/goya`) still uses the old
numbering. It has four pieces of work this line lacks:

* `goya-ggm` and `assets/window-controls/` (`GGM-E6005`);
* `Resolver::preflight_capabilities` and `HostReport`;
* the strict corpus extended to GSSH/3 through GSSH/4-live;
* recipe-version uniformity at `0.2.0`.

The target matrices were ported here with the register on 8 December 2026.

When it is merged, three things change:

* rename `gssh5_caprichio` to `gssh6_caprichio`, and codes `GY-E1020` to
  `GY-E1022` to `GY-E1023` to `GY-E1025`;
* the doc names change: its `GSSH-6.md` and `GSSH-6-roadmap.md` become the
  GSSH-COMPLIANCE/1 documents here, and its `GSSH-5.md` becomes this line's
  `GSSH-6.md`;
* Emperor and Sash replace `window_controls_gap` with `window_controls`
  evidence.
