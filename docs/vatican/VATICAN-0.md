# VATICAN-0 — Phase 0 audit of the Vatican proposal

Date: 2026-12-02. Branch: `disparates/vatican`. It was taken from
`origin/main` at `014a65eb`, then fast-forwarded to `origin/consolidate`
`c6673780` (§10). Status: **audit, Phase 1 extraction (§7–9), and
reconstruction (§10).** Reconstruction was authorised by the owner on
2 December 2026 (D20, D21). §3.1 and the "nothing is emitted" lines in
§6–7 describe the state before those decisions.

Input: the Vatican proposal pasted on 2026-12-02. It describes a C → `.gscene`
+ GVI converter inside Disparates, with crate `goya-vatican`, levels V0–V5,
workstreams VAT-01..10 and a Tike/libobs demonstrator.

This audit checks the proposal against the repository, runs two probes
([probe/](probe/README.md)) and lists the decisions only the owner can make.
It follows the pattern of [DELECTABLE-0](../delectable/DELECTABLE-0.md) and
the [Cortados Phase 0 register](../cortados/README.md).

## 1. Summary

* **The central idea holds on real code.** A hand-written GVI holds every
  visual state of the proposal's `draw_button` example exactly: four states,
  drawings identical, pixel-identical under the GIR reference renderer,
  byte-deterministic ([probe 2](probe/README.md#2-gvi-witness)). Clang 18.1.3
  on this machine gives a usable JSON AST without any library bindings
  ([probe 1](probe/README.md#1-clang-ast-probe)).
* **The proposal's map of existing crates is half wrong.** Four of the
  thirteen crates do something other than what it assumes. Four more are
  partly right (§2).
* **Most of the proposal is reconstruction, and reconstruction is
  withheld.** GY-ENT-001 Phase 4 is blocked, and FAIR/2 restates the block.
  V2–V5, `vatican convert`, `.gscene` lowering and GVI emission all need
  that authorisation. Under the current authority only extraction (V0) can
  be built (§3.1).
* **Three standing owner rules collide with it:** `.gscene`-only apps,
  no separate IR, and parent-relative lengths (§3).
* **The performance target is aimed at the wrong fixtures.** GVI removes
  state evaluation, not drawing. For a `switch` like `draw_button`, the
  evaluation is a jump table, so there is nothing to save (§4.3).

## 2. The proposal's crate map, checked

| Crate | Proposal says | Code says | Consequence |
|---|---|---|---|
| `goya-disparates` | Migration orchestration | GY-DISP-003 pipeline driver: extraction → assessment → report. It adds no policy. | ✅ Correct. Vatican plugs in as an extractor. |
| `goya-ir` | Intermediate representation | Goya's own IR. The roadmap forbids "contamination of `goya-ir` with foreign framework semantics". | ⚠️ C semantics must not go here. |
| `goya-graphics-ir` | Extracted graphics representation | GIR (GY-GIR/0): an internal compiler contract, plus the CPU reference renderer that is the conformance oracle. | ✅ Mostly right. The renderer is also the parity oracle (probe 2). |
| `goya-gvi` | "Graphics Variation Infrastructure" | **Graphical Vector Inventory** (GY-GVI/0, draft): a GIR drawing plus a `StateModel` → certified KFBM inventory. It never emits a partial inventory. Deriving the `StateModel` from `.gscene` is GFX Phase 5 and does not exist yet. | ⚠️ The name is wrong; the role is right. Vatican would have to build the `StateModel` itself. |
| `goya-gva` | Dynamic graphical variation | **Graphical Vector Array**: a deterministic structure-of-arrays encoding of a GIR drawing. | ❌ Not dynamic variation. GRU/GVA are what GVI recommends when a model fails KFBM. |
| `goya-gru` | Runtime graphics resolution | Graphical Rendering Unit: reusable geometry with typed slots and bounded bindings, evaluated at runtime. | ⚠️ This is the right fallback for continuous animation. |
| `goya-scene-runtime` | Scene execution | GSSH/4-live renderer and runtime (Emperor, Nebula, Viuda). | ✅ |
| `goya-bridge` | Native interoperability | GY-BRIDGE/1: authoritative versus presentation **state** bridging. | ❌ No FFI anywhere in it. |
| `goya-vee` | Execution boundary | A std-only network adapter to the ViCo Execution Environment's REST API (port 9987). | ❌ Not a sandbox for native C. |
| `goya-provenance` | Source traceability | GY-PROVENANCE/1: text provenance and diagnostic lineage for Deep Copy. | ❌ For C sources, traceability is FAIR's provenance spans. |
| `goya-escene` | Conversion diagnostics | `.escene`: a per-target record of how Goya realised intent, annotated compile/interpret/substitute. | ⚠️ A possible home for a "native retained" (S) record. Not a conversion report. |
| `goya-disparate-coverage` | Conversion coverage | GY-COVERAGE/1: FAIR elements against a versioned capability map. | ✅ Vatican needs C rules in the map. |
| `goya-disparate-replay` | Behavioural verification | GY-REPLAY/1 (draft): scenario grammar, trace schema and comparator skeleton. "Executes nothing and collects nothing." | ⚠️ `vatican verify --reference` needs a harness that does not exist. |

Also note that `goya-disparates`, `-coverage` and `-replay`, plus Casa,
Cortados and Manuscrito, are on `origin/main` and `consolidate`. They are
**not** on `diablos/phase0`, the main checkout. That is why this audit
works from `origin/main`.

## 3. Conflicts with standing decisions

### 3.1 Reconstruction is withheld

The [roadmap](../disparates/roadmap.md) marks Phase 4 (native
reconstruction) "Blocked (authorisation withheld)". FAIR/2's status line restates it.
The proposal's levels line up with that block like this:

| Proposal level | What it does | Under current authority |
|---|---|---|
| V0 Inspectable | Parse and classify | ✅ Extraction (FAIR) |
| V1 Bridgeable | Native C callable through controlled interfaces | ❌ No interop contract exists. It also collides with §3.2. |
| V2 Structurally converted | Emit `.gscene` | ❌ Reconstruction |
| V3 Graphically converted | Emit GIR/GRU | ❌ Reconstruction |
| V4 Variation optimised | Emit GVI | ❌ Reconstruction. A hand-paired witness, like probe 2, is allowed as destination evidence, following COR-D06. |
| V5 Fully converted | No C left | ❌ Reconstruction |

Cortados got through Phase 0 under the same block. It kept emission out of
scope and proved destination feasibility with a hand-paired fixture
(COR-D06). Vatican can do the same.

### 3.2 Apps are `.gscene` only

Owner rule, 2026-11-20: a Goya app is written only in `.gscene`, and
missing capabilities are added to Goya in Rust. Compiler-emitted runtime
code is acceptable. The proposal's `dist/native/` and its "retained native
C" route ship C inside the app.

The nearest existing mechanism is a **Caprichio**: a Rust substitution that
Goya owns, recorded in `.escene` as an S annotation. Wrapping libobs or a C
kernel as a Caprichio keeps the rule. Shipping per-app C next to the scene
does not. This is an owner decision (D3).

### 3.3 No separate IR

Delectable decision 1 (2026-11-26) folded Delectable's DIR and DEG into
FAIR/2, with no new IR. Cortados COR-D01 allows a sibling artefact (CSIR)
only if it is versioned on its own, bound to the source manifest, and
leaves FAIR unchanged. Vatican's AST, control-flow and data-flow products
must follow one of those two patterns. A Vatican-private IR is ruled out.

### 3.4 Lengths are relative to the parent

raylib draws in absolute window pixels. GY-GVI/0 §1 says size dimensions
must be relative to the parent's extent, and the owner's rule applies
throughout the pipeline. Probe 2 solves this by setting the drawing extent
to the union of every state's bounds (110 × 44), so the parent scales one
box.

That only works when a declared reference extent exists, such as raylib's
`InitWindow(w, h)`, and every normalisation is recorded. Note also that the
example's states grow from the top-left corner, not the centre. A converter
must keep that anchor rather than "fix" it.

### 3.5 Naming and levels

* **Crate name.** The roadmap reserves `goya-disparate-*`, and Delectable
  became `goya-disparate-electron`. Casa, Cortados and Manuscrito kept brand
  names. The proposal's `goya-vatican` follows the second pattern.
  Owner decision (D4).
* **Levels.** Cortados already defines C0–C5: cumulative evidence admission
  bound to digests, separate from FAIR progression. A third ladder (V0–V5)
  with different meanings would split certification across converters. I
  recommend reusing the C0–C5 shape (D5). The proposal's V4 ("GVI
  optimised") is an optimisation, not a level of completeness. It fits
  better as a separate, measured attribute.

### 3.6 Static extraction runs nothing

Parsing with clang executes nothing. But `compile_commands.json` normally
comes from running the build (CMake, Bear), and that does execute project
code. Vatican must accept a compile database as **input** and never produce
one itself.

Header resolution reads the host's system headers. Determinism therefore
needs the clang version, target triple, sysroot and every `-I`/`-D`
recorded in FAIR provenance.

## 4. Findings from the probes

### 4.1 Clang as a dependency

* The `clang` binary and `libclang.so.1` are in `~/.local/opt/llvm-18`
  (18.1.3). There are no `clang-c` headers and no system `libclang.so`.
* **Route A:** run `clang -Xclang -ast-dump=json` as a subprocess. It needs
  no bindings and adds no Cargo dependency, and it gives the full semantic
  AST. The JSON format is **not stable between LLVM versions**, so the
  version must be pinned and recorded.
* **Route B:** `clang-sys` loading `libclang` at runtime. The C API is
  stable but sees less: no full semantic AST, and weaker data on macro
  expansions.
* **Route C:** a Goya-owned C preprocessor and parser. The owner chose own
  parsers for HTML and CSS, and replacing Oxc is high priority. C with a
  conforming preprocessor is a large job, but bounded.

Recommendation: Route A for Phase 1, with LLVM pinned and the version in
provenance. Decide Route C later on evidence, as with Oxc (D2).

### 4.2 What the AST gives and does not give

* `switch` labels, call targets and literal arguments come out cleanly.
* Macros are already expanded. `BLUE` arrives as `(Color){0,121,241,255}`.
  The names survive only in expansion locations. FAIR provenance should
  carry both spelling and expansion spans.
* `state` is an `int`, and the switch has no `default`. The sound finite
  domain is therefore **{0, 1, 2, other}**, where *other* draws nothing. It
  is not three states. Narrowing to three needs proof from the callers,
  which is interprocedural analysis. This is the proposal's own warning
  ("sampling a function is not proof") applied to its own example.
* The labels Default, Hovered and Pressed are not in the source. FAIR
  forbids guessing, so the states stay named by their C values until a
  call site such as `CheckCollisionPointRec` / `IsMouseButtonDown` shows
  where they come from.

### 4.3 The performance target

GY-GVI/0 says it plainly: "GVI removes the state *evaluation*, not the
drawing." `draw_button` evaluates a jump table and draws one rectangle, so
a GVI lookup has nothing to remove.

Any CPU saving on fixtures like this would come from moving raylib's
immediate-mode redraw to a retained scene. That is a runtime effect, which
the proposal's own §10 says must be counted separately. The "≥ 20% CPU"
gate belongs on fixtures where evaluation is costly, such as morphs, many
composed transforms or large state products (see
`crates/goya-gvi/examples/gvi_morph.rs`). It should be measured with and
without GVI on the same runtime.

### 4.4 Other points

* **libobs is GPL-2.0-or-later. The workspace is MIT OR Apache-2.0.**
  Linking libobs into a Goya crate or app package changes the distribution
  terms of the combined work. Generating bindings is not the problem;
  linking and shipping are. Owner decision before VAT-09 (D6).
* **Tike** appears nowhere in the repository. VAT-10 has no destination yet.
* **The D1 VM has five instructions:** Constant, ReadState, ReadInput,
  AddInt and WriteState. "Conditional branches → state-dependent
  behaviour" and "switch → state transitions" have no D1 target beyond
  what GSSH declares. Translating imperative C is close to empty today.
  The deficit report should say this, not hide it.
* raylib, SDL2 and Cairo are not installed, so no raylib-against-GVI pixel
  parity is possible yet.

## 5. Recommended Phase 1 scope (inside current authority)

1. **VAT-01 as a FAIR/2 extractor.** Clang Route A → FAIR/2, with kinds and
   reason codes for C added to the closed register (for example
   `PREPROCESSOR_CONDITIONAL_UNEVALUATED`, `POINTER_ARITHMETIC_OPAQUE`,
   `INDIRECT_CALL_UNRESOLVED`, `INLINE_ASM_OPAQUE`). It is static, offline
   and deterministic, with golden tests.
2. **VAT-02 limited to classification.** Use the capability map to mark
   elements representable or undetermined. Emit nothing.
3. **VAT-04 as a raylib table, not a lowering.** Classify `Draw*` calls as
   graphics elements with literal or derived arguments.
4. **One hand-paired fixture.** A raylib counter or button, paired with an
   existing GSSH/4-live scene, following DEL-B01 and COR-D06. Probe 2 is
   the GVI half of it.
5. **Deferred until authorised:** VAT-03 (interop), VAT-05/06 (emission),
   VAT-07 (replay execution), VAT-08..10.

## 6. Decisions for the owner

| # | Question | Recommendation |
|---|---|---|
| D1 | Adopt Vatican as the Disparates extractor for C, under GY-ENT-001, with reconstruction still withheld? | Yes, extraction only. |
| D2 | Clang route: subprocess JSON (A), libclang (B) or own parser (C)? | A now, with LLVM 18.1.3 pinned. Revisit C on evidence. |
| D3 | Can C stay native inside a Goya app? If so, only as a Caprichio owned by Goya? | Only as a Caprichio, recorded in `.escene`. No per-app `native/` folder. |
| D4 | Crate name: `goya-vatican` or `goya-disparate-c`? | `goya-disparate-c` (roadmap reservation). Keep "Vatican" as the directive name, as Delectable did. |
| D5 | Certification ladder: V0–V5 or reuse Cortados C0–C5? | Reuse C0–C5. Report GVI optimisation as a separate, measured attribute. |
| D6 | Licence policy for GPL libraries (libobs, FFmpeg's GPL parts) | Decide before VAT-09. Keep them out of workspace crates until then. |
| D7 | Is a hand-paired GVI witness (probe 2) allowed as destination evidence under the Phase 4 block? | Yes, as with COR-D06. |

## 7. Phase 1 progress (2026-12-02)

The owner said "Continue" without answering §6. Work went ahead on the
recommended answers, and every one is reversible:

* **D1:** adopted, extraction only.
* **D2:** Route A, the clang subprocess.
* **D4:** `goya-disparate-c`.
* **D7:** the witness counts as evidence.

D3, D5 and D6 were not needed: nothing is emitted, no level is assigned,
and no GPL library is touched. Reconstruction is still withheld.

### What exists

* **`crates/goya-disparate-c` v0.1.0** is a workspace member and adds no
  new external packages. It is a static, offline, deterministic C → GY-FAIR/2
  extractor with CLI `goya-disparate-c extract <dir> [-- <clang flags>]`.
  * Clang runs with `-fsyntax-only` and a JSON AST dump. Its environment
    is cleared and its working directory is the root. There is a timeout
    and an output cap.
  * Only `-I`, `-isystem`, `-D`, `-U` and `-std=` are passed to it. Any
    flag that could load code or write files is refused.
  * A lexical pass records every preprocessor directive, because the AST
    no longer has them.
  * Facts from headers are merged across translation units by position.
* **Elements, all FAIR/2 kinds that already exist:**

  | FAIR/2 kind | What it holds |
  |---|---|
  | `logic_unit` | Function definitions, with calls, switches (labels and default), opaque constructs (indirect calls, pointer arithmetic, `goto`, inline asm, `setjmp`, direct recursion), allocation, escaping globals |
  | `state_store` | File-scope and function-`static` objects |
  | `module_import` | `#include`, resolved when quoted |
  | `component` | raygui widgets |
  | `window_lifecycle` | raylib window and frame calls |
  | `filesystem_operation`, `child_process`, `os_api_call` | libc and raylib calls |
  | `unknown` + `NO_FAIR_KIND` | macros, other directives, struct, union, enum, typedef, read-only objects, raylib draw, input and other calls |

  Call sites keep each argument's source text (macro names survive) and
  its literal value. They also record the enclosing `switch` case.
* **Relationships:** `invokes` (function → function, function → call
  site); `reads` and `mutates` (function → state). Writes are separated
  from reads through `=`, compound assignment, `++`/`--`, members and
  subscripts. Taking an address counts as an escape, never as a write.
* **Fixtures:**
  * `fixtures/disparates/c-raylib-counter` (VAT-B01, paired with
    `interactive-live.gscene`; oracle in its README)
  * `fixtures/disparates/c-raylib-button` (VAT-B02, the extraction side of
    probe 2)
  * `fixtures/disparates/c-sysroot`: declaration-only raylib and raygui
    headers
* **Tests:** 14 unit and 8 integration tests, all passing.
  * Covered: golden output, determinism, the counter oracle (including the
    exact match between widget geometry ÷ window and the scene's
    `position_p`/`extent_p`), the button's switch and draw calls,
    parse/UTF-8/symlink failures as registered undetermined elements, and
    state flow through pointers and statics.
  * The integration tests need clang 18. Without it they skip and say so.

* **Checks.** `cargo check --workspace --all-targets` is clean. The
  goya-fair, -disparate-electron, -disparates, -disparate-coverage and
  -disparate-c suites pass. Clippy is clean for the new crate.
* **uni:** 73/100 on the crate, below the policy's 80. This matches the
  Delectable extractor's 73, and the drivers are the same.
  * ferret flags `unwrap` in the integration tests (1 major).
  * traci finds no telemetry. That is repository-wide: no Disparates crate
    has any.
  * edwardian flags the POSIX paths and `symlink` used by the hostile-input
    tests.

  None of these is in the extractor's production path. Whether to raise
  the crate past 80 anyway is the owner's call.

### Found while building

* **`#line` cannot misattribute.** Clang's JSON gives real (spelling) files
  and lines, not the presumed ones. A test pins this. The walker still
  checks every resolved line against the file text and stops on a mismatch.
* **Clang prints `file` and `line` only when they change**, carrying state
  across macro spelling/expansion pairs and between nodes. The walker
  therefore visits every node, including system-header nodes, in print
  order.
* **Case labels:** `ConstantExpr` carries `value` only when clang folded an
  expression. For plain literals, the literal underneath is read instead.

### Evidence for a FAIR revision (not proposed yet)

`unknown` elements on the two fixtures: counter 5 of 18 (2 `c_macro`,
2 `raylib_draw_call`, 1 `raylib_call`); button 3 of 5 (3
`raylib_draw_call`). Kinds FAIR/2 lacks for C:

* a drawing operation;
* a type declaration;
* a macro or preprocessor directive.

FAIR/2 also has no field for the extraction environment (compiler version,
target, flags). For now, v0.1.0 puts them in the extractor version's build
metadata, for example
`0.1.0+clang.18.1.3.x86-64-pc-linux-gnu.flags.<hash>`. Proposing FAIR/3
should wait for a real third-party C program in the corpus. Two small
fixtures are not enough evidence.

### Limits of v0.1.0

* Fall-through between cases is not modelled. A call belongs to the label
  it sits under.
* Only direct recursion is flagged.
* Calls in global initialisers are not walked for state flow.
* (Resolved in §9: `compile_commands.json` is read.)
* Calls are attributed to a framework by their declaring header. Only
  raylib/raygui and a small libc set have call tables. SDL, Cairo, GTK,
  LVGL, libobs, OpenGL, FFmpeg and Win32 are detected from includes only.
* (Resolved in §8: `disparate run-c` and the C capability map.)

### Next, still inside extraction authority

1. Capability-map rules for the C kinds, so `disparate` can assess C (VAT-02).
2. Reading `compile_commands.json` as input, with the same flag allowlist.
3. A pinned, permissively licensed third-party raylib program as the first
   real corpus entry (roadmap criteria 1–4).

## 8. VAT-02: assessing C (2026-12-02)

* **Pipeline.** `goya-disparates` gains `Pipeline::c_map()`,
  `Pipeline::run_c` and the CLI `disparate run-c`. The stages and output
  names are those of `run`, which is unchanged. The GY-DISP-003 text in
  `docs/contracts.md` is updated.
* **Map.** `crates/goya-disparate-c/capability-map-c-v1.json` uses only
  registered codes:
  * raygui widgets → scene declarations;
  * raylib window and frame calls → native window host;
  * file I/O → persistence unresolved;
  * spawning → no child-process capability.

  Functions, state, includes and `os_api_call` fall through to
  `NO_COVERAGE_RULE` rather than being misdescribed. The Electron map is
  not used for C: it would call a C `static int` "electron-store"
  persistence.
* **VAT-B01 result:** 8 representable, 5 `NO_COVERAGE_RULE`,
  5 `NO_FAIR_KIND`.
* **Owner decision needed:** the register additions in
  [coverage-c-proposal.md](coverage-c-proposal.md):
  * P1 `MAPPED_TO_SCENE_STATE` / `SCALAR_RANGE_UNPROVEN` (C `int` is 32-bit
    with undefined overflow; D1 is `i64` with checked addition);
  * P2 `NO_GOYA_CAPABILITY_PROCESS_ENVIRONMENT`.

  None is used until approved.
* **Tests.** goya-disparates passes 9 of 9, three of them new:
  * the C map validates against the register;
  * the counter runs end to end, with statuses pinned;
  * the run is deterministic.

  The clang-dependent ones skip without clang 18.

## 9. Extractor additions (2026-12-02)

* **Compile databases.** `Options::compile_db` and `--compile-db`, on both
  `goya-disparate-c extract` and `disparate run-c`. The database is read,
  never produced.
  * Admitted flags are kept, with paths rebased from each entry's
    `directory` to the root.
  * Everything else is dropped, and each translation unit gets a
    `c_compile_command` element. It records the arguments used, the
    dropped flag names, the database's SHA-256 and whether the file had an
    entry. Dropped flags are visible because `-target` or `-fms-extensions`
    can change the parse.
  * The first entry wins when a file appears twice; the count is recorded.
  * Files without an entry parse with the command-line flags.
  * The allowlist grows by `-iquote`, `-idirafter`, `-include` and
    `-imacros`. They only read files, like `-I`.
* **`handles`.** When an `if` condition is directly a call, a project
  function called in its then-branch **handles** that call's element. The
  else-branch and negated conditions do not count.
  * On VAT-B01, `add` handles the "Add" `GuiButton`. That matches the
    scene's `trigger: button.add.activate`.
  * The value box's branch is inline code, so it has no handler.
  * The relation is existing FAIR/2 vocabulary with basis `extracted`.
* **Golden file.** It changed by exactly that one relationship. Later
  relationship IDs renumber, because the rule numbers relationships in
  sorted order.
* **Tests.** goya-disparate-c passes 18 unit and 10 integration tests, and
  goya-disparates passes 9. Clippy is clean, and
  `cargo check --workspace --all-targets` is clean.
* **uni** is still 73/100. Every flagged `unwrap` or panic line is in test
  code.

## 10. Owner decisions D20 and D21, and reconstruction (2026-12-02)

The owner decided two things the same day:

* **D20.** "As overflow isn't a desirable outcome in most instances we can
  allow vatican to convert 32-bit int to i64."
* **D21.** "Allow Vatican to produce both pure c-less logic, and scoped c -
  with downstream compilers using the appropriate logic set for the
  target."

D21 lifts the Phase 4 block for C through Vatican, and it answers D3: C
stays in an app as generated, scoped units the scene pins, not as a
hand-written Caprichio. Both decisions are recorded in
`docs/gssh/decisions.md`.

What was built:

* **Base.** The worktree was fast-forwarded from `014a65eb` to
  `origin/consolidate` `c6673780`, which holds GSSH/6 and D16–D19, so the
  next free numbers were known. The only conflict was the
  `.lwoodz/audit.jsonl` log. It was resolved by keeping every line from
  both sides.
* **GSSH/7** ([spec](../gssh/GSSH-7.md), Candidate), in `goya-lang`:
  * A `scoped c { unit; entry; sha256; pure: equivalent | absent; }`
    block in `@interaction`.
  * Earlier profiles and `parse()` refuse it (`GY-E1026`). Invalid blocks
    are `GY-E1027`.
  * `select_logic_set` applies the fixed table, with pure where there is no
    C toolchain, and refuses with `GY-E1028`. `verify_scoped_unit` checks
    the SHA-256 (`GY-E1029`).
  * `compile_d1_interactions` refuses a `pure: absent` interaction
    (`PureLogicAbsent`), so pure-only runtimes fail closed.
  * The scoped-unit calling convention is GY-SCOPED-C/0.
* **Body shape** (P3), in `goya-disparate-c` (`src/body.rs`):
  * Every function gets `body: d1 | scoped | open`. An open function also
    gets `body_limit`, naming the first construct outside the subset.
  * `d1` requires that no state is read after it is written, because D1
    reads a snapshot and C reads sequentially.
  * `extract_with_logic` also returns the typed bodies and the guarded
    calls with their arguments.
* **Register and map.** The register gains `MAPPED_TO_SCENE_STATE` (D20)
  and `MAPPED_TO_SCOPED_C_LOGIC` (D21). Map v1-c revision 2 adds:
  * `state_store` with type `int`, `bool` or `_Bool` → `MAPPED_TO_SCENE_STATE`;
  * `logic_unit` with `body: d1` → `MAPPED_TO_ACTION_DECLARATION`;
  * `logic_unit` with `body: scoped` → `MAPPED_TO_SCOPED_C_LOGIC`.

  VAT-B01 now assesses at 10 representable. The other 8 stay undetermined:
  3 `NO_COVERAGE_RULE` (`main` and the 2 includes) and 5 `NO_FAIR_KIND`.
* **`goya-vatican`** (new crate, `goya-vatican reconstruct`): turns an
  extraction into a GSSH/7-live scene and its units. The scene's pieces
  come from:

  | Scene piece | Source |
  |---|---|
  | Window extent (every length a fraction of it) | `InitWindow` |
  | `@button` | `GuiButton` |
  | `@input` with `@iden` | `GuiValueBox` |
  | `text`, or `text-from: state.x` for `TextFormat("%d", x)` | `DrawText` |
  | `@state … session` | static `int`/`bool` |
  | One `@interaction` per guarded call | `if (GuiButton(...)) handler(args)` |

  Handler arguments must be literals, which become constants, or a local
  that a value box edits, which becomes an input bound `from` it.
  * Every interaction gets a scoped C unit. A D1-shaped handler also gets
    `set` statements (`pure: equivalent`); otherwise the block is
    `pure: absent`.
  * Whatever is not carried is listed as a note against its element:
    immediate-mode draw calls (GVI is not done yet), the frame loop, and
    the value box's initial value and bounds.

Oracles (`crates/goya-vatican/tests/reconstruct.rs`, 5 tests, all run with
clang 18 and `cc`):

* **VAT-B01 (counter).**
  * The scene and unit match golden files. The interaction equals the
    hand-paired `crates/sash/fixtures/interactive-live.gscene`: same state,
    trigger, input binding and `set`.
  * The pure set (D1 VM) and the compiled unit agree on 8 vectors. These
    include `2147483647 + 1` (2147483648: widened, not undefined) and
    64-bit overflow, which both sets refuse.
* **VAT-B03 (stepper)**, new fixture `fixtures/disparates/c-raylib-stepper`:
  * `step` branches, so both interactions are `pure: absent`.
  * Linux selects the unit, the browser refuses with `GY-E1028`, and
    `compile_d1_interactions` refuses the scene.
  * Both units match a model of the C function over 25 levels, including
    the `i64` extremes.
* **Both fixtures.**
  * The scenes admit under GSSH/7-live, and GSSH/4-live refuses them
    (`GY-E1026`).
  * Every unit's SHA-256 verifies.
  * The units compile with `cc -std=c99 -Wall -Wextra -Werror -pedantic`.
  * Re-extracting the units finds:
    * only calls to the checked helpers;
    * no state, no opaque constructs, and no include but `<stdint.h>`.

Known differences from the hand-paired VAT-B01 scene:
* The input starts empty: C's `int amount = 1` is a local of `main`, which
  is `body: open`.
* No `hint`, and the `@iden` label is the widget label ("Add", not "Add
  amount").
* The text cell is named `count_text`, not `total`. It runs to the right
  edge, because raylib text width is a runtime measurement.

Still open:
* D5 (C0–C5 or V0–V5), and D6 (GPL policy for libobs).
* Owner approval of GSSH/7 as a profile.
* Register code P2 (`NO_GOYA_CAPABILITY_PROCESS_ENVIRONMENT`).
* GVI reconstruction of draw calls.
* A pinned, permissively licensed third-party raylib corpus entry.

## 11. Value boxes, background and graphics (2026-12-02)

Three gaps from §10 are closed. Each uses extraction facts read straight
from the clang AST, and none needed a new code or contract.

* **Value box starting value.** `goya-disparate-c` records, per function,
  the locals whose initialiser is a literal and which are never assigned
  in that function (`Extraction::constant_locals`). Taking the address
  (`&amount`) does not count as an assignment: the widget owns the
  variable. VAT-B01's input now starts at `text: "1"`, as in the
  hand-paired scene. The bounds are still noted, not carried.
* **Background.** One opaque `ClearBackground(c)` becomes the root's
  `fill`. A translucent, repeated or computed clear is noted.
* **Graphics.** A **draw switch** is a `void` function whose whole body is
  `switch` on one of its `int` parameters. Each case may hold only
  `DrawRectangle` calls with literal arguments, and must end in `break`
  (the last case may fall off the end). Stacked labels share a group.
  * Fallthrough after a draw, a computed argument, any other statement, a
    branch inside a case, or a switch on a global is refused
    (`draw_switches_are_read_exactly`).
  * Such a function's picture depends on that parameter alone. It gets the
    FAIR facet `picture: draw_switch`, which map revision 2 assesses as
    `MAPPED_TO_SCENE_DECLARATION`.
  * Vatican emits it as `@graphic`. Each draw call is one shape, and there
    is one value per case group plus `other`: the `default` case, or
    nothing. Each value hides every shape outside its case: the hide-union
    pattern that `apps/pairs.gscene` uses. No state needs scaling or
    morphing, so every state is exact.
  * Each unguarded call becomes a cell placed at the canvas's window
    rectangle. Its `@draw` rules map a scene-state argument
    (`when state.mode is N`), or a constant argument, to the case's value,
    with `other` last.
  * Calls under a condition are noted and not drawn, because presence is
    not reconstructed. Cells are drawn after the widgets, which matters
    only if they overlap.
* **No window.** A program without `InitWindow` (VAT-B02) is now
  reconstructed with nothing placed: its graphics are declared, and its
  widgets and draws are noted. An `InitWindow` with non-literal arguments
  is still refused.

Oracles (`crates/goya-vatican/tests/reconstruct.rs`, now 7 tests):

* **VAT-B02.**
  * The probe-2 witness is repeated with Vatican's state model.
  * Each of `v0`, `v1`, `v2` and `other` is compiled through
    `goya-scene-graphics`, which Arachnid and Aragon use, then opened and
    resolved from the GVI inventory. It equals the direct GIR translation
    of its C case, compared as exactly placed geometry, and is
    pixel-equal under the reference renderer.
  * The comparison uses placed geometry because GVI may store a shape at
    the origin plus a translation.
  * The scene has no scoped logic, so GSSH/4-live admits it.
* **VAT-B04 `c-raylib-lamp`** (new fixture).
  * It has stacked labels (`case 1: case 2:`), a `default`, and two shapes
    in one case. Its three states pass the same check.
  * The `@draw` rules follow `state.mode`.
  * `cycle` is scoped C only, and matches its C model.

Assessment: VAT-B01 is unchanged at 10 representable. VAT-B02 has
`draw_button` representable, and its 3 draw calls stay `NO_FAIR_KIND`.
FAIR/2 has no draw kind, so that waits for FAIR/3.

Next:
* draw switches with other raylib shapes (circles, lines, text);
* placing conditional draws once presence is reconstructed;
* text colour, which needs a scene property;
* the owner items in §10 (D5, D6, GSSH/7 approval, P2, a third-party
  corpus entry).


## 12. Approved continuation: mixed shapes and environment deficits (2026-12-02)

The owner's final reply to §11 was **"Approve and continue"**. The prior
session stopped at its usage limit before applying it. This continuation
records the concrete approvals and extends the supported drawing subset.

### Approval record

* **GSSH/7 and GSSH/7-live are Approved**, including the fixed platform
  table. Native targets may select scoped C; browser and webOS require
  pure logic. The profile's syntax and calling convention are unchanged.
* **P2 is registered and applied**: `NO_GOYA_CAPABILITY_PROCESS_ENVIRONMENT`.
  C map v1-c revision 3 maps libc `os_api_call` elements (environment
  access and runtime code loading) to unrepresentable, reported as a
  Goya capability deficit. Extraction still never executes these calls.
* **D5 adopts the C0–C5 evidence ladder**, following Cortados' shape:

  | Level | Required evidence within a declared scope |
  |---|---|
  | C0 | Pinned C source revision ingested and assessed under a declared profile. |
  | C1 | Emitted source admitted under its GSSH profile; completeness and residuals disclosed. |
  | C2 | Behavioral acceptance suite passed against the original under controlled conditions. |
  | C3 | C2 plus dependency/runtime evidence that original C execution is no longer required. |
  | C4 | C3 plus named target/configuration conformance evidence. |
  | C5 | C4 plus reproducible raw performance measurements, objectives and material regressions. |

  Certificates must bind source/dependency/resource digests, transformer
  versions, configuration, source and GSSH profiles, target and test
  evidence. Scoped C remains useful without C3. GVI optimization is a
  separate measured attribute; no fixture or application is certified by
  this continuation, and vector parity alone does not establish C2.
* **D6 remains unspecified**: the reply did not choose GPL distribution
  terms. No GPL library was linked or added. A third-party corpus project
  was not named, so VAT-B05 below is repository-authored.

### Circle and line draw switches

The extractor now admits literal `DrawCircle` and `DrawLine` beside
`DrawRectangle`. Each mixed case preserves its call order and the existing
hide-union state selection. Negative labels, stacked labels and default
cases keep their prior meaning.

* `DrawCircle(x, y, radius, colour)` becomes a filled `ellipse`. A finite
  radius of at least 0.001 points is required; fractional float literals
  are supported. The radius is narrowed to raylib's `float` parameter
  before scene lowering, including when supplied as a double literal.
  Goya lowers it to four cubic arcs. This is an
  approximation of the mathematical circle and is not a raylib
  tessellation or pixel-parity claim.
* `DrawLine(x1, y1, x2, y2, colour)` becomes an open two-point path with
  Goya's one-point round stroke. Its canvas includes the half-point
  stroke extent, rounded up to whole points. Raylib rasterization may
  differ. Both rendering choices appear in reconstruction notes.
* Coordinates are bounded before extent arithmetic, preventing integer
  overflow even with extreme extracted literals. A graphic exceeding
  4096 points, an empty or translucent shape, a shape extending before the
  canvas origin, or any unsupported draw rejects the entire graphic with
  a note. No partially converted graphic is emitted.
* Explicit C casts in drawing arguments are refused at extraction:
  `literal` retains pre-cast values, which cannot safely describe geometry
  such as `(int)12.5`. Computed arguments remain unsupported.

**VAT-B05** (`fixtures/disparates/c-raylib-shapes`) mixes a fractional-radius
circle and diagonal line, a rectangle/circle stack, and a reversed line in
the default case. All three states compile through the targets' shared GVI
path and match independently specified GIR geometry and reference-rendered
pixels. The oracle now compares cubic control points and segment types as
well as straight segments. The existing rectangle witnesses remain valid.

Two new Vatican tests cover mixed-state parity/determinism and whole-graphic
refusal; a pipeline test extracts `getenv` and `dlopen` without executing
them and checks their registered deficit and blocking-side classification.
The Vatican suite now has nine passing tests with clang 18 present.

Validation: affected suites and clippy are checked through `deliver`;
`cargo check --workspace` passes with existing warnings in unrelated crates.
The required `uni --fail-under 80` snapshot remains **73/100**, below the
policy threshold; the aggregate is provisional and analyzer integrity is
degraded. Poka reports an unsupported `lwoodz` tool during prerequisite
configuration. This is not a passing quality gate. Audit entries and
ignored `.uni` artifacts are retained. Nothing is committed or pushed.

Next work: conditional draw placement, text colour, value-box bounds,
original-raylib differential rendering, and a pinned third-party corpus.

## 13. Statically linked scoped-C executor (2026-12-02)

The scoped-C selection milestone is now delivered end to end on Linux:
a branching handler admitted under GSSH/7 compiles into the built App's
static archive and executes through the scene runtime's existing
stage-and-commit path. No new execution model was created; the native
units are one more `ScopedExecutor` beside the canonical pure compiler.

### What was added

* **`goya-scoped-runtime`** is the sole unsafe boundary. Its
  `NativeExecutor` is generated against an immutable bindings manifest
  (`bindings.rs`, produced from the same admitted scene by Emperor) and
  the static archive `libgoya_scoped_units.a`. A normal workspace build
  links no units and `NativeExecutor::linked()` returns `None`.
* **Emperor's scoped build** (`emperor build`, general scene path)
  selects scoped interactions per the Linux target, hash-verifies each
  unit (`GY-E1029` on mismatch), refuses units escaping the scene
  directory, compiles the *verified bytes* with `cc -std=c99 -Wall
  -Wextra -Werror -pedantic -O2`, and ar-chives them behind a generated
  dispatcher that checks index and exact slice lengths, canonicalises
  booleans, and returns 1 (overflow), 2 (division by zero), 3 (refused
  transition) or 4 (unknown index). The archive is rebuilt from the
  current selection alone so stale members cannot survive a rebuild.
* **The generated app** receives the archive and manifest through
  `GOYA_SCOPED_ARCHIVE`/`GOYA_SCOPED_MANIFEST` at build time only; the
  emitted `embed.rs` exposes `embedded_scoped()`, which the scene app
  passes to `Scene::new_with_scoped`. Runtime admission (GY-E1028)
  still refuses a scoped-only scene when no executor is present.
* **Bridge checks before commit**: the dispatcher's declared schema must
  match the admitted interaction (names, scalar types, read/write split,
  input names and types) and the recorded sha256/entry/unit must equal
  the declaration, or the transition is refused before any C runs.
  Returned writes are checked for canonical booleans and read-only
  stability; only declared writable keys are staged, and the scene
  runtime commits them through its existing save path.
* The `--input ID=TEXT` flag was added to `emperor-scene-app` so a
  built App can be exercised headlessly, with bad typed values refusing
  their transition atomically.
* The empty `scoped_validate.rs` sketch was removed; validation lives in
  the scoped build (digests, paths, bounds) and the bridge (schema,
  hashes, write discipline).

### Evidence

* `emperor` CLI test `scoped_c_app_builds_links_and_commits_branching_writes_headlessly`
  builds a scene whose handler adds a bound input to state only when an
  `enabled` flag is true, then drives the built App headlessly: the
  committed state reaches 2 after one activation, and a second
  activation at `i64::MAX` is refused with `arithmetic overflow` while
  the committed value stays at `i64::MAX`.
* In-crate tests cover dispatcher length/type checks and overflow via a
  linked C harness, digest-mismatch and path-escape refusal before
  compilation, binding-schema preservation (permissions and scalar
  types), and ordered scalar encoding with mistyped-key refusal.
* Suites: `goya-lang` 150, `emperor` lib 25 + CLI 20, `goya-scene-runtime`
  10 (incl. the Vatican target regressions), `goya-scoped-runtime` 2,
  `goya-vatican` 9 — all passing; `cargo check --workspace` passes.
  Clippy reports no findings in the new scoped code; pre-existing
  warnings in unrelated crates are unchanged.

### Limits

* Linux only; the target gate still blocks other platforms. The bridge
  trusts build-time hash verification: it re-checks identity and schema
  at call time but cannot detect a swapped archive after linking.
* Scoped C still executes only declared scalar state/input writes; no
  environment, filesystem, threading or allocator access exists in the
  admitted subset, and the C0–C5 ladder is unchanged — this milestone is
  C1-grade source admission, not C2 behavioural parity against an
  original binary.
* The `uni --fail-under 80` snapshot remains **73/100** (provisional,
  degraded analyzer integrity; Poka reports an unsupported `lwoodz`
  tool). This is still not a passing quality gate. Nothing is committed
  or pushed.

Next work beyond §12's list: verify the pure fallback selection is
exercised when a unit carries both pure and scoped alternatives, and a
benchmark comparing the linked dispatcher against the pure compiler on
an identical interaction.

### §13 follow-up: fallback verified and first measurement (2026-12-02)

* **The pure fallback is verified end to end.** A new emperor CLI test
  builds a scene mixing a `pure: absent` unit with a `pure: equivalent`
  interaction. The build links only the absent unit (the archive
  manifest names `step` and not `mirror`), reports the selection per
  interaction, and the built App runs both headlessly: the native step
  commits `value = 2`, the equivalent mirror commits `count = 1` through
  the D1 VM with no errors — proving an equivalent interaction is never
  routed to the native dispatcher, which has no binding for it.
* **First measurement** (`scripts/scoped-benchmark.sh`, opt-in): the
  linked dispatcher against the canonical pure compiler on one identical
  transition (`value += delta`, checked add), results asserted equal
  before timing. Release build, median of 5 runs of 200 000 iterations:
  pure 1562.5 ns/op, scoped 148.7 ns/op, ratio 0.10 on this host.
  Observational only — no performance objective is certified (C5 is a
  separate ladder level). Without a linked archive the benchmark test
  reports not-exercised and passes.
* Grammar note recorded while writing the tests: GSSH/7 interaction
  bodies are order-sensitive (`state`, `input`, `scoped c`, then `set`
  lines) and an interaction without inputs still needs an explicit empty
  `input { }` block before its `set` lines. The C0–C5 ladder, target
  gates and `uni` status are unchanged; nothing is committed or pushed.
