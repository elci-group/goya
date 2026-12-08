# C capability map: applied rules and proposed register additions

Date: 2026-12-02. Context: [VATICAN-0](VATICAN-0.md) §8 (VAT-02).
Status: **map v1-c revision 3 applied.** Owner decisions D20 and D21
(2026-12-02) settled P1 and P3; their codes are registered. P2 was approved by the owner on the same day ("Approve and continue"
after the §11 report) and is registered in revision 3.

## 1. Applied: `capability-map-c-v1.json`

File: `crates/goya-disparate-c/capability-map-c-v1.json`. It is the default
map for `Pipeline::c_map()` and `disparate run-c`. GY-COVERAGE/1 map format,
version `1`. It uses **only codes already in the FAIR/2 register**.

| Kind | Facet | Outcome | Code |
|---|---|---|---|
| `component` | `framework: raygui` | representable | `MAPPED_TO_SCENE_DECLARATION` |
| `window_lifecycle` | `framework: raylib` | representable | `MAPPED_TO_NATIVE_WINDOW_HOST` |
| `filesystem_operation` | (any) | undetermined | `PERSISTENCE_CAPABILITY_UNRESOLVED` |
| `child_process` | (any) | unrepresentable | `NO_GOYA_CAPABILITY_CHILD_PROCESS` |

Revision 2 (D20, D21) puts these rules first:

| Kind | Facet | Outcome | Code |
|---|---|---|---|
| `state_store` | `type: int`, `bool` or `_Bool` | representable | `MAPPED_TO_SCENE_STATE` |
| `logic_unit` | `picture: draw_switch` | representable | `MAPPED_TO_SCENE_DECLARATION` (a `@graphic`; VATICAN-0 §11) |
| `logic_unit` | `body: d1` | representable | `MAPPED_TO_ACTION_DECLARATION` |
| `logic_unit` | `body: scoped` | representable | `MAPPED_TO_SCOPED_C_LOGIC` |

Everything else falls through to `NO_COVERAGE_RULE`, which GY-COVERAGE/1
counts as programme debt: `logic_unit` with `body: open`, `state_store` of
other types, `module_import`. Revision 3 maps `os_api_call` with `framework: libc`
to `NO_GOYA_CAPABILITY_PROCESS_ENVIRONMENT` (unrepresentable).

The default (Electron) map is deliberately **not** used for C. It would
describe a C `static int` as "electron-store style key-value persistence",
and `getenv` as desktop OS integration. Both are false.

Result on VAT-B01 (`disparate run-c`), revision 2:

* **representable 10:** 2 raygui widgets, 6 window/frame calls, `count`, `add`
* **undetermined 8:**
  * 3 `NO_COVERAGE_RULE`: `main` (`body: open`), 2 includes
  * 5 `NO_FAIR_KIND`: 2 macros, 3 raylib draw/text calls, kept from extraction

## 2. Proposed register additions (owner decision)

Reason codes join the FAIR/2 register only by contract revision. The
precedent is the owner's decision to admit the GY-COVERAGE/1 codes. The historical proposals below record their subsequent disposition.

### P1. `MAPPED_TO_SCENE_STATE` and `SCALAR_RANGE_UNPROVEN`

**Settled by D20 (2026-12-02):** a C `int` widens to the 64-bit scene
integer without a range proof. `MAPPED_TO_SCENE_STATE` is registered, and
`SCALAR_RANGE_UNPROVEN` is withdrawn. The original proposal follows.

*Meaning:* a static-storage scalar maps to declared scene state (GSSH/4-live
`@state … session`).

The evidence differs at the boundary, so representability needs a range
proof:

* C `int` is 32-bit, and signed overflow is undefined behaviour.
* D1 holds `i64` and adds with `checked_add`. It fails with
  `ArithmeticOverflow` at the `i64` limit (`crates/goya-executable/src/d1_vm.rs`).

The proposed rules follow Cortados COR-D02 ("addition whose range is proved
not to overflow the source width"):

| Kind | Facet | Outcome | Code |
|---|---|---|---|
| `state_store` | `type: int`, `range: proven` | representable | `MAPPED_TO_SCENE_STATE` |
| `state_store` | `type: int` | remediation_required | `SCALAR_RANGE_UNPROVEN` |

The `range` facet does not exist yet. Range analysis would be extractor work
(v0.2), recorded as a fact with its evidence. VAT-B01 would land in
`remediation_required`: `count += amount` with amount in ±1,000,000 has no
bound over repeated presses.

### P2. `NO_GOYA_CAPABILITY_PROCESS_ENVIRONMENT`

**Approved and applied (2026-12-02):** the code is registered; C map
revision 3 uses it. Reports classify it as a Goya capability deficit.

*Meaning:* Goya has no capability for reading or changing the process
environment, or for loading code at run time (`getenv`, `setenv`, `dlopen`).

*Category:* Goya capability deficit.

Rule: `os_api_call` with `framework: libc` → unrepresentable.

### P3. Logic units

**Settled by D21 (2026-12-02):** both facts are extracted (`body` and
`handles`). `body: d1` maps to `MAPPED_TO_ACTION_DECLARATION`, and
`body: scoped` to the new `MAPPED_TO_SCOPED_C_LOGIC`. The original text
follows.

Most C functions will not fit D1's five instructions (Constant, ReadState,
ReadInput, AddInt, WriteState). No code is proposed yet: a blanket
"unrepresentable" would be wrong.

VAT-B01's `add` is exactly the scene's
`set count = state.count + input.amount`. Two facts would make that
assessable:

* the shape of the function body;
* the widget whose activation guards the call (`if (GuiButton(...)) add(amount);`).

These are extraction facts. The second is now extracted, with the
existing FAIR/2 relation (`add` **handles** the `GuiButton` call; VATICAN-0
§9). The first is not extracted yet. Assessing either is a later map
revision.
