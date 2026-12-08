# GSSH/7 — scoped logic sets

Contract identifier: `GSSH/7` (and `GSSH/7-live`). Status: **Approved**,
2 December 2026. Authored from owner decisions D20 (a C `int` may widen to
the scene's 64-bit integer) and D21 (Vatican may produce pure logic and
scoped C, and each downstream compiler uses the set that fits its target).
The owner approved this profile and continuation after the §11 report
("Approve and continue"). The platform selection table below is included.
Implementation: `crates/goya-lang` (`parse_strict_gssh7`,
`parse_strict_gssh7_live`, `handoff::admit_v7`, `handoff::admit_v7_live`,
module `logic_set`). First producer: `crates/goya-vatican`.

GSSH/7 extends GSSH/4 in one direction only: an `@interaction` may carry a
**scoped C logic set** beside, or instead of, its pure `set` statements.
Every GSSH/4 scene is a valid GSSH/7 scene. The number 6 is taken by
capability-backed exception resolution ([GSSH/6](GSSH-6.md)), which is
independent of this profile.

## Profile

| Profile | Admits |
| --- | --- |
| `GSSH/7` | GSSH/4, plus `scoped c { ... }` in an `@interaction`. |
| `GSSH/7-live` | GSSH/4-live, plus `scoped c { ... }`. |

Every earlier strict profile refuses a scoped block with `GY-E1026`. The
compatibility parser `parse()` refuses one too. A consumer that only runs
pure logic must never see an interaction whose logic lives in a unit it
does not load.

## Syntax

The block follows `input { ... }` and precedes the `set` statements. Its
four keys are required, in this order:

```text
@interaction add {
  id: "action.add";
  trigger: button.add.activate;
  class: D1;
  state { read count: int; write count: int; }
  input { amount: int from "window.amount"; }
  scoped c {
    unit: "scoped/goya_action_add.c";
    entry: "goya_action_add";
    sha256: "53b85986…b043";
    pure: equivalent;
  }
  set count = state.count + input.amount;
}
```

* `unit`: the path of the C file, relative to the scene. It uses only
  `[A-Za-z0-9/._-]`, has no empty, `.` or `..` segment, is not absolute and
  ends in `.c`.
* `entry`: the unit's entry function. It is a C identifier of at most 63
  bytes.
* `sha256`: 64 lowercase hex digits, the SHA-256 of the unit's exact bytes.
* `pure`: `equivalent` when the `set` statements are a pure logic set with
  the same outcome as the unit for every state and input. `absent` when
  there is no pure set: the interaction then has no `set` statement.

Any other key, a different order or a missing key is `GY-E1000`.

## Admission (`GY-E1027`)

A scoped block is refused with `GY-E1027`, spanning the block, when:

1. its `unit`, `entry` or `sha256` breaks the rules above;
2. the interaction is not `class: D1`;
3. any state or input key is not `int` or `bool`, or is not a C identifier;
4. it says `pure: absent` but has `set` statements, or `pure: equivalent`
   but has none;
5. another interaction in the scene names the same `unit` or `entry`.

These checks run before the D1 compiler's, so a malformed block reports
`GY-E1027` and not `GY-E1004`. An interaction with `pure: absent` is not
compiled for D1 at admission. `compile_d1_interactions` refuses the scene
with `TransitionError::PureLogicAbsent`, so a pure-only runtime fails
closed and never runs a no-op.

## Selecting a logic set

A target compiler calls `logic_set::select` (re-exported as
`goya_lang::select_logic_set`) once per interaction:

| Declaration | Target can use scoped C and prefers it | Target can use scoped C, prefers pure | Target cannot use scoped C |
| --- | --- | --- | --- |
| no scoped block | pure | pure | pure |
| `pure: equivalent` | scoped C | pure | pure |
| `pure: absent` | scoped C | scoped C | refuse: `GY-E1028` |

Whether a target can use scoped C is fixed per GSSH platform
(`platform_admits_scoped_c`). Hosts never widen it:

| Platform | Scoped C |
| --- | --- |
| `android`, `android_tv` (NDK), `ios`, `tvos`, `macos` (Xcode), `windows`, `linux` | yes |
| `browser`, `webos` | no: Goya runs there as web content. Compiling units to WebAssembly would be a separate decision. |

The default preference is pure. A pure set runs on the D1 VM, whose
outcomes are hashed and replayable, so a target should prefer scoped C only
for a reason of its own, such as linking native code it already ships.

Before compiling a unit it selected, a target must check the unit's bytes
against `sha256` (`logic_set::verify_unit`). A mismatch is `GY-E1029`.

## Diagnostics

| Code | Meaning |
| --- | --- |
| `GY-E1026` | Scoped logic in a profile before GSSH/7, at the block. |
| `GY-E1027` | Invalid scoped logic, at the block (rules above). |
| `GY-E1028` | No logic set for this target: the interaction is `pure: absent` and the target cannot use scoped C. |
| `GY-E1029` | The unit's bytes do not match the declared `sha256`. |

`GY-E1026` and `GY-E1027` are admission errors (`StrictParseError`).
`GY-E1028` and `GY-E1029` are target-compiler refusals
(`logic_set::LogicSetRefusal`).

## GY-SCOPED-C/0 — the unit's calling convention

A unit is self-contained C99. It includes only `<stdint.h>` and defines one
external function:

```c
int <entry>(<entry>_state *state, const <entry>_input *input);
```

* **Structs.** `<entry>_state` has one member per state key the
  interaction reads or writes. `<entry>_input` has one member per input
  key. Members are named by the keys and appear in sorted order. `int` is
  `int64_t`; `bool` is `uint8_t`, 0 or 1. When a struct would be empty,
  `void` takes its place.
* **Return value.** 0 on success, 1 on 64-bit overflow, 2 on division by
  zero. Any nonzero value refuses the transition.
* **Transactions.** The caller passes a scratch copy of the state, and
  commits it only when the entry returns 0. A transition commits whole or
  not at all, as on the D1 VM.
* **Scope.** A unit may not call any function except its own `static`
  helpers. It has no object with static storage, no pointer use beyond
  `state` and `input`, no loop, no `goto` and no `asm`. Vatican checks this
  by extracting each unit it emits with goya-disparate-c
  (`crates/goya-vatican/tests/reconstruct.rs`).
* **Widening (D20).** C `int` becomes `int64_t`. Every `+ - *` and unary
  minus is checked, and so are `/` and `%` (zero divisor; `INT64_MIN / -1`).
  Overflow that is undefined at 32 bits in the source becomes a refused
  transition at 64 bits, exactly where D1's `checked_add` refuses.

## Not in GSSH/7

* No languages other than C, and no `text` keys in scoped units.
* No D2 effects in scoped units.
* No per-platform override of the selection table. An `@platform` rule
  naming a logic set would be a later revision.
* No proof of `pure: equivalent`. The producer asserts it and carries the
  evidence: Vatican emits `equivalent` only for D1-shaped bodies, and
  tests the two sets differentially over vectors that include 64-bit
  overflow.
