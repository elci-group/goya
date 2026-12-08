# GSSH/2 — Goya shared semantic handoff

Contract identifier: `GSSH/2`. Status: **Approved** by the project owner,
21 November 2026 (Candidate from 17 November). Targets may cite it as a
frozen contract (`docs/contracts.md`); changes need a new profile or a
recorded decision. GSSH/3 below is still a Candidate. GSSH/5, recorded in
decision D17 on 25 November 2026, is a Candidate for static phrasing.
Decisions and their rationale are in
[`decisions.md`](decisions.md). Implementation: `crates/goya-lang`
(`parse_strict_gssh2`, `handoff::admit_v2`); conformance corpus:
`crates/goya-lang/tests/strict_corpus.rs` and `tests/corpus/`.

GSSH is how a target compiler (Aragon, Sash, Emperor, Neptune, Maja) receives
a `.gscene`. It is an in-process Rust value, not a file format. It is not a
second language: the source of meaning is GY-LANG/1 plus the declarations
below, and the handoff carries the parsed scene, its source entries and its
declarations from one parse of one source revision.

## Profiles

| Profile | Entry point | Admits |
| --- | --- | --- |
| `GSSH/1` | `handoff::admit`, `parse_strict` | The GY-LANG/1 strict profile. Any GSSH/2 declaration is rejected with `GY-E1006`. |
| `GSSH/2` | `handoff::admit_v2`, `parse_strict_gssh2` | Everything GSSH/1 admits and checks, plus `@state` declarations and `from` input bindings, with the coverage rules below. |
| `GSSH/3` | `handoff::admit_v3`, `parse_strict_gssh3` | GSSH/2 with proportional lengths only: absolute `position`, `extent`, `text-size` and `stroke-width` are rejected (`GY-E1009`); `text-size-p` and `stroke-width-p` are admitted. See [GSSH/3](#gssh3--proportional-lengths) and decision D7. |
| `GSSH/4` | `handoff::admit_v4`, `parse_strict_gssh4` | GSSH/3 plus explicit platform exceptions (D10), optional persistence targets and migration (D11, D13), accessible identity `@iden`, required on every `@input` (D14), and an enforced initial desktop state (D16). Earlier profiles reject these declarations (`GY-E1015`); live bindings remain gated separately. D15 named this the profile new work targets. Static phrasing targets GSSH/5 under D17, and this profile stays as D15 and D16 decided it. |
| `GSSH/4-live` | `handoff::admit_v4_live`, `parse_strict_gssh4_live` | GSSH/4 plus the live bindings of GSSH/3-live (`text-from`, same rules and codes), committed by the live / staged / source model (D12). GSSH/3-live is unchanged and still rejects GSSH/4 declarations. |
| `GSSH/5` | `handoff::admit_v5`, `parse_strict_gssh5` | GSSH/4 plus enforced static phrasing (D17). `text`, `placeholder`, and `@iden` `label` and `hint` name the classes they are written for. Earlier profiles reject those specifiers (`GY-E1019`). Live bindings remain gated separately. Candidate. |
| `GSSH/5-live` | `handoff::admit_v5_live`, `parse_strict_gssh5_live` | GSSH/5 plus the live bindings of GSSH/4-live. `text-from` is live data and is not a phrasing site. |
| `GSSH/7` | `handoff::admit_v7`, `parse_strict_gssh7` | GSSH/4 plus scoped C logic sets in `@interaction` (D20, D21). Earlier profiles and `parse()` refuse a `scoped c` block (`GY-E1026`); an invalid block is `GY-E1027`. See [GSSH/7](GSSH-7.md). Candidate. |
| `GSSH/7-live` | `handoff::admit_v7_live`, `parse_strict_gssh7_live` | GSSH/4-live plus scoped C logic sets. Vatican writes this profile. |
| `GSSH/6` | Candidate profile: GSSH/4 plus capability-backed exception resolution — options may name registered capability contracts and resolve by registry negotiation ([GSSH/6](GSSH-6.md), D18/D19). |

## GSSH/4 — platform ambiguity and explicit exceptions

Every ontology implicitly targets `any`. The source does not choose a native
implementation for that default; each compiler owns the mapping for its
platform and must refuse semantics it cannot preserve. An exception names one
platform and one feature. It cannot change another platform's meaning:

```text
@platform android_tv {
  "media.playback": choice-use("native.player", "webview.player");
  "remote.input": cede;
}
@platform webos {
  "media.playback": only-use("html.video");
}
```

Place `@platform` blocks directly in the ontology body. Platform names are
`android`, `android_tv`, `ios`, `tvos`, `macos`, `windows`, `linux`, `browser`,
and `webos`. A feature is a nonempty identifier or quoted string. A
platform/feature pair may occur only once. Options are nonempty, distinct
quoted strings. Unknown keywords, duplicate rules, empty blocks, and wrong
option counts are syntax errors (`GY-E1000`).

| Directive | Required options | Compiler obligation |
| --- | ---: | --- |
| `only-use` | 1 | Use exactly the named implementation and no other implementation for this feature. |
| `choice-use` | 2 or more | Choose one listed implementation; refuse if none can preserve the feature. |
| `fallback` | 1 | Use the named backup only when the native solution is unavailable. |
| `fallbacks` | 2 or more | Try named backups in authored order when the native solution is unavailable. |
| `must-use` | 1 | Include the named implementation; supporting implementations may coexist. |
| `invade` | 1 | Replace the native solution with the named implementation. |
| `cede` | 0 | Give the native platform full responsibility for the feature. |

The declaration carries intent, not proof of availability or equivalence.
A compiler adopting GSSH/4 must resolve each exception for its target and
report a source-bound refusal if it cannot meet it. Compilers on older
profiles refuse any `@platform` exception with `GY-E1015` rather than
silently discarding it. A `cede` rule cannot excuse unsupported behavior:
the native platform must actually provide the requested feature.
The `parse()` compatibility API returns only a scene and therefore refuses
platform exceptions; `parse_with_source_map()` retains them for inspection.

### Persistence targets

GSSH/4 also lets an ontology choose where each platform keeps its `durable`
state (decision D11). The declaration is optional and sits directly in the
ontology body, at most once:

```text
@persistence { cache_targets: { browser: "browser.indexeddb.v1"; }; }
@persistence { cache_targets: null; }
```

* **Omitted:** every platform keeps durable state in its default local
  store (for the browser, `localStorage`).
* **A target map:** each entry names the adapter one platform must use.
  Platforms not listed keep their default local store. Platform keys are
  `android`, `ios`, `macos`, `windows`, `linux`, `browser` and `webos`; an unknown
  key, a repeated key, an empty adapter string or an empty map is a syntax
  error (`GY-E1000`).
* **`null`:** persistence is disabled. Declaring `durable` state as well is
  a contradiction and is rejected (`GY-E1014`).

A compiler resolves only its own platform's entry. It must use the named
adapter or refuse the scene at the declaration's source range; it never
substitutes another store. Targets are never inferred from the build host.
The adapters defined so far (`goya_caprichios::state_persistence`):

Each platform has its own default and its own database; one platform's
adapter is never accepted for another:

| Platform | Default local store | Database |
| --- | --- | --- |
| `browser` | `browser.local-storage.v1` (`localStorage`) | `browser.indexeddb.v1` (IndexedDB) |
| `android` | `android.preferences.v1` (SharedPreferences) | `android.sqlite.v1` (the platform SQLite) |
| `ios` | `ios.preferences.v1` (UserDefaults) | `ios.sqlite.v1` (the system SQLite) |
| `macos` | `macos.preferences.v1` (UserDefaults) | `macos.sqlite.v1` (the system SQLite) |
| `windows` | `windows.local-settings.v1` (ApplicationData local settings) | `windows.sqlite.v1` (the SQLite Windows ships) |
| `linux` | `linux.xdg-state.v1` (a file under `$XDG_STATE_HOME`) | `linux.sqlite.v1` (SQLite under `$XDG_STATE_HOME`) |
| `webos` | `webos.local-storage.v1` (the app's `localStorage`) | `webos.indexeddb.v1` (IndexedDB in the platform Chromium) |

A compiler **warns** when durable state uses its platform's default because
the scene named no adapter for it (no `@persistence`, or a map that does not
list the platform). The scene still builds. A scene without durable state
gets no warning.

Every adapter stores the D8 record (`goya.state.v1`) unchanged.

#### Migration between stores

When a scene's store has no record, a record that another store of the
same platform holds for the same ontology is migrated (decision D13). The
default is `copy`; an explicit ruling follows `cache_targets`:

```text
@persistence {
  cache_targets: { browser: "browser.indexeddb.v1"; };
  migration: move;                          // every platform
}
@persistence {
  cache_targets: { browser: "browser.indexeddb.v1"; };
  migration: { browser: none; android: move; };   // per platform; others copy
}
```

| Rule | Effect |
| --- | --- |
| `copy` (default) | Decode the old record with the restore rules, write it unchanged into the scene's store (only if that store is still empty), keep the old one. |
| `move` | As `copy`, then remove the old record once the copy is written. |
| `none` | Ignore other stores; start from the authored values. |

The schema is closed: `migration` comes after `cache_targets`, takes one
of the three words or a non-empty map of known platforms to them, each
platform at most once. Anything else is a syntax error (`GY-E1000`);
`migration` with `cache_targets: null` is `GY-E1014`. An old record that
fails to decode is reported as a failed restore and left where it is. A
record already in the scene's store always wins; nothing is merged.

### Initial desktop state

Every GSSH/4 ontology has one initial desktop (decision D16). The author
may omit it. Omission and an empty `@desktop {}` both resolve to
fullscreen. The empty block is still authored, so a compiler that cannot
place a desktop must refuse it. Omission is not a declaration to drop:
the resolved state is fullscreen, and a compiler that cannot apply that
state leaves its existing window unchanged and records the gap. Sash's
`--viewport-dip` window stays that size; it does not become an operating
system fullscreen window.

The block sits directly in the ontology body, at most once. Semicolons
are required. The keys are optional except for the combinations below.

```text
@desktop {
  state: windowed;
  position: center;
  extent_dip: (960, 640);
  controls: library "goya.chrome.ink";
}
@desktop {
  controls: { bar: #1c1915; glyph: #f4f1ea; close: #8c2f39; close_glyph: #fffaf0; desk: #2a2622; };
}
```

| Key | Meaning |
| --- | --- |
| `state` | `fullscreen` (default), `maximized`, or `windowed`. |
| `position` | `center`, or a DIP pair `(x, y)`. Only with `windowed`. Omission is `center`. |
| `extent_dip` | Window size in DIP, required when `windowed`, forbidden otherwise. Each edge is an integer from 1 to 8192. |
| `controls` | `library "goya.chrome.plain"`, `goya.chrome.ink`, or `goya.chrome.night`, or a colour block. One `controls` key. Omission is plain. |

A DIP integer has no `+`, `.`, `_`, leading zero, or `-0`. A position may
be negative. Anything else in the block is a syntax error (`GY-E1000`).
`windowed` without `extent_dip`, `position` or `extent_dip` on another
state, an unknown library name, and a colour block missing any of `bar`,
`glyph`, `close`, `close_glyph` (`close-glyph`) and `desk` are `GY-E1018`.
Older profiles reject the block with `GY-E1015`. `parse()` returns only a
scene, so it refuses an authored `@desktop` rather than dropping it.

Placement is `goya_lang::desktop::place`. The work area is in DIP, origin
at the top-left, y growing down. Each edge must be at least 1 or `place`
returns an error. A browser that measures a hidden document as 0
substitutes 1 before calling it.

| State | Rectangle | Frame |
| --- | --- | --- |
| `fullscreen` | The work area, from `(0, 0)`. | No. Controls overlay the scene and do not shrink it. |
| `maximized` | The work area, from `(0, 0)`. | Yes. The 32 DIP title bar is inside the rect. |
| `windowed` | `extent_dip`, clamped down to the work area. `center` is toward-zero division of the leftover space. A DIP origin is clamped into `[0, work - size]`. | Yes. The title bar is inside the rect. |

Leaving fullscreen or maximised with no windowed rect yet uses a centered
960 by 640 window, clamped the same way. Maximising remembers the last
windowed rect. Minimising remembers the previous state and returns to it.
The minimised chip is 240 by 32 DIP, 8 DIP from the left and bottom,
clamped inside the work area, and is not draggable. Closing removes the
window from the desktop. It does not quit the host process.

Chrome is the title bar and the minimise, maximise or restore, and close
controls. A scene that authors `controls` is the only source of that
style. A compile-time library selection may fill an omission. It must not
override an authored `controls` key, even when the name matches.

Maja applies this inside the page (`maja.web.local.v2` and `v3`). Its
`--chrome NAME` flag is that compile-time selection. Sash, Aragon,
Nevada, Neptune and Emperor refuse an authored `@desktop` until they
place it (`desktop placement is not implemented`, or `desktop window`).

### Accessible identity: `@iden`

Every element may declare its accessible identity, and every `@input` must
(decision D14):

```text
@input amount {
  id: "window.amount";
  @iden { label: "Amount"; hint: "A whole number to add to the count"; }
}
```

* `label` (required): the accessible name. `hint` (optional): the
  accessible description, what the element is for or how to use it.
* Each is non-blank text without control characters, at most 512 (label)
  and 2048 (hint) bytes of UTF-8. Each key at most once, one `@iden` per
  element, and not directly in the ontology body.
* Keys reserved for later profiles: `role`, `lang`, `live`, `shortcut`,
  `value_text`, `state_text`, `native`. They parse (with a text value) so
  that a scene written for a later profile is refused precisely, at that
  key (`GY-E1017`), never silently ignored. Any other key is `GY-E1000`.
* A missing `@iden` on `@input`, and every rule above except unknown or
  repeated keys, is `GY-E1017` at the narrowest range.

Each target maps `@iden` to its **native** accessibility features and must
refuse it where it cannot (it is never dropped):

| Target | `label` | `hint` |
| --- | --- | --- |
| Browser (Maja) | `aria-label` (a `cell` also gets `role="group"`) | `aria-describedby` → visually hidden text |
| Android (Aragon) | Editable field: `AccessibilityNodeInfo.hintText` (API 26+; folded into the node text before). Others: node content description | Node tooltip text (API 28+; appended to the name before) |
| Android TV (Nevada) | Carried on the focusable control's plan entry | Same |
| Windows (Sash) | GSSH/4 static windows and the GSSH/4-live counter (`--viewport-dip`): MSAA name through dynamic annotation (`IAccPropServices::SetHwndPropStr`, `PROPID_ACC_NAME`), exposed by UI Automation as Name. Refused on a text-less cell (no control); GSSH/1 scenes cannot carry it | `PROPID_ACC_DESCRIPTION` and `PROPID_ACC_HELP` (UI Automation FullDescription and HelpText) |
| iOS (Neptune) | SwiftUI `.accessibilityLabel(Text(verbatim:))`; a labelled container first becomes `.accessibilityElement(children: .contain)`. Neptune admits no `@input`, so this covers text and buttons | `.accessibilityHint(Text(verbatim:))` |

### Live, staged and source state (GSSH/4-live)

A GSSH/4-live application has three versions of its state (decision D12):

* **Live**: what the user sees and what the next interaction reads.
* **Staged**: one proposed change, built from live by an interaction.
* **Source**: the saved record in the platform store, which the next launch
  restores. It is never the `.gscene` file.

Every change is applied to staged, then validated (every D1 check, the
size limits, and the D8 check that source was not changed elsewhere). A
change that writes `durable` state is then saved to source, and only after
the save succeeds does it become live: it is shown, and announced as D9
requires. A change that writes only `session` state has no save step. If
validation or the save fails, staged is discarded, live and source are
unchanged, and the failure is reported. At most one change is staged at a
time; an interaction while one is pending is refused. So live never shows a
value that is not saved, and source is never behind live.

GSSH/1 exists so that consumers written before GSSH/2 never receive state or
bindings that they would silently ignore. A consumer moves to GSSH/2 by
calling `admit_v2` and implementing, or explicitly rejecting, every GSSH/2
declaration. Calling `admit_v2` and ignoring a declaration is a contract
violation.

Both profiles retain everything strict GY-LANG/1 already guarantees: unknown
properties (`GY-E1001`), templates (`GY-E1002`), duplicate canonical
properties (`GY-E1003`), invalid interactions (`GY-E1004`) and missing or
duplicate authored IDs (`GY-E1005`) are rejected.

## Grammar additions (GSSH/2)

```text
@state {
  <key>: int  = <canonical decimal> session|durable;
  <key>: text = "<string>"          session|durable;
  <key>: bool = true|false           session|durable;
}
```

* At most one `@state` block, directly in the ontology body. Nested or
  repeated blocks are syntax errors (`GY-E1000`). Keys are unique.
* The initial value is mandatory and must match the type. Integers use the
  canonical decimal form (`0`, `-12`; not `+1`, `01`, `-0`, `1_000`).
* The lifetime is mandatory. There is no default.

Where durable state is kept is chosen per target; a scene can only name the
store from GSSH/4 on (see [Persistence targets](#persistence-targets)).

```text
input { <key>: int|text from "<@input element id>"; }
```

* `from` binds an interaction input to the current text of one authored
  `@input` element.

The compatibility parser (`parse`, `parse_with_source_map`) accepts the same
syntax and records it in `ParsedScene::declarations`; it does not validate
coverage.

## Admission rules (GSSH/2)

Checked after the GSSH/1 rules, in this order:

1. **Bindings** (`GY-E1007`, range: the binding): the target ID names an
   element; that element is an `@input`; the input type is not `bool`; a
   field is bound at most once per interaction.
2. **Input coverage** (`GY-E1007`, range: the input key): every input of every
   interaction has exactly one binding. Host-supplied inputs are not part of
   GSSH/2.
3. **State coverage** (`GY-E1008`): when any interaction reads or writes
   state, `@state` declares every such key (range: the `read`/`write` key) with
   the same type (range: the declaration); every declared key is used by an
   interaction (range: the declaration); an empty `@state` block is rejected.
   A scene with no interactions needs no `@state`.

## Diagnostics

Every rejection is a `StrictParseError { code, name, range }`. `range` is a
half-open UTF-8 byte range in the exact source:

* `GY-E1000` (syntax) spans from the start of the construct being parsed (a
  property, declaration, state entry, input key or gesture key) through the
  offending token. A lexical error spans the offending character, or an
  unterminated string through end of input. End-of-input errors end at the
  source length. Line-only ranges are no longer produced.
* `GY-E1001`–`GY-E1003` span the property or declaration entry.
* `GY-E1006`–`GY-E1008` span the construct named above.
* `GY-E1019` spans the phrasing value, or the whole bare property when
  GSSH/5 requires a phrase. See [GSSH/5](#gssh5--static-phrasing).
* `GY-E1026` and `GY-E1027` span the `scoped c { ... }` block. See
  [GSSH/7](GSSH-7.md).

`ParseError` from the compatibility parser carries the same `range`.

## Handoff value

`SemanticHandoffV2` (from `admit_v2`) exposes:

| Accessor | Meaning |
| --- | --- |
| `contract()` | `"GSSH/2"` |
| `parsed()` | `ParsedScene`: scene, sorted source entries, SHA-256 of the source, declarations |
| `state()` | `StateDecl { key, value_type, initial, lifetime, range }` in source order |
| `initial_state()` | Authored initial snapshot, key → value |
| `durable_keys()` | Keys a storage adapter must persist |
| `bindings()`, `bindings_for(name)` | `InputBinding { interaction, input, value_type, field_id, range }` |
| `origin(&Origin)`, `origins()` | Source range of a construct named by identity |

## Identity and provenance

Identity is authored, never positional. Child-index `scene_path`s and source
ranges change with edits and are lookup aids only.

| Origin | Key | Unique because |
| --- | --- | --- |
| `Element(id)` | authored `id` | `GY-E1005` |
| `Property { element, property }` | element ID + canonical name (`-` spelled `_`); `property_id()` renders `element#property` | `GY-E1003` |
| `Interaction(id)` | authored interaction `id` | `GY-E1005` |
| `State(key)` | `@state` key | duplicate keys are syntax errors |
| `Binding { interaction, input }` | interaction ID + input key | input keys are unique per interaction |

Lowered GY-IR nodes already carry `semantic_id` and `action_id`
(`NodeRecord`); composing them with `origin()` gives node → source range. The
corpus test `origins_survive_edits_that_shift_positions_and_paths` checks
that inserting an element moves ranges and shifts child paths while every
leaf origin still names the same source text.

## Execution semantics a target must implement

These are normative for any target that admits GSSH/2. The reference
evaluators are the canonical D1 compiler/executor and
`handoff::convert_field`.

1. **Initial state.** At first start, state is exactly `initial_state()`.
   Nothing is defaulted, inferred or read from element text.
2. **Activation.** Activating a button that triggers a D1 interaction takes
   one snapshot of the current text of every field bound by that interaction,
   converts each with `convert_field`, and only if all succeed dispatches the
   D1 transition with those inputs. A conversion failure or any D1 failure
   leaves state and revision unchanged and is reported to the user with the
   field (for conversion) or the D1 error code. Activations are serialized;
   an activation that arrives while one is being applied is not interleaved.
3. **Conversion** (`convert_field`): `int` accepts exactly the text that
   parses as `i64` and prints back identically (the rule Sash's interactive
   edit already uses); `text` is verbatim UTF-8 up to 64 KiB with no
   normalization or trimming; `bool` is never bound.
4. **Lifetimes.** `session` values are never written to storage. `durable`
   values are restored before the first frame. Restore is all-or-nothing: a
   missing record restores the authored initial value; a present record that
   fails to decode or has a different type fails restore with a reported
   error, and the stored record is not overwritten until the user acts.
   Storage namespace is (ontology name, state key). Commit ordering between
   the visible revision and the durable write is a target lifecycle obligation
   (Aragon gate ARG-G07); GSSH/2 does not define migrations (see decision D4).
   The record format and the concurrent-writer rule are fixed by
   [decision D8](decisions.md#d8--durable-record-format-and-concurrent-writers).
5. **Field content.** An `@input`'s `text:` is the field's initial content
   at every start, never a placeholder (decision D3). It is not state: it is
   not restored, and edits are lost when the application restarts. A target
   that cannot show it exactly (for example, line breaks in a single-line
   field) refuses the scene.

## GSSH/3 — proportional lengths

Candidate, 18 November 2026 ([decision D7](decisions.md#d7--proportional-lengths-gssh3)).
Everything in this document applies, plus:

```text
text-size-p: <number>;     // em size, fraction of the element's height, >= 0
stroke-width-p: <number>;  // fraction of the element's shorter side, [0, 0.5]
```

* After the GSSH/2 rules, the first absolute length in source order
  (`position`, `extent`, `text-size`, `stroke-width`, in any spelling) is
  rejected with `GY-E1009`, with the range of that property.
* GSSH/1 and GSSH/2 reject `text-size-p` and `stroke-width-p` with
  `GY-E1006`.
* `position_p` and `extent_p` fractions are clamped to [0, 1] of the parent,
  except directly inside a `scroll` element, where only negative values are
  clamped (to 0). This rule is part of `goya_lang::layout` for every profile.
* `goya_lang::layout` resolves `DrawNode::text_size_mp` and
  `DrawNode::stroke_width_mp`.
* `SemanticHandoffV2::contract()` returns `"GSSH/3"` for a handoff admitted
  by `admit_v3`.

## GSSH/3-live — display bindings

Candidate, 21 November 2026; its construct is approved
([decision D9](decisions.md#d9--display-bindings-text-from-gssh3-live)).
Entry points `parse_strict_gssh3_live` and `handoff::admit_v3_live`;
`contract()` returns `"GSSH/3-live"`. Everything in GSSH/3 applies, plus:

```text
text-from: state.<key>;   // show a declared key's value after the element's text
```

Every earlier profile refuses `text-from` with `GY-E1012`; an undeclared key
is `GY-E1013`. Values are shown as canonical decimal (`int`), verbatim
(`text`) or `true`/`false` (`bool`), always the committed state.

The rest of the Arachnid live proposal is also admitted by the live
profiles (GSSH/3-live and GSSH/4-live), as proposed constructs
(ARACHNID-2, on branch `arachnid/v0.3`):
* `host` state, `@link`, `present-when` (`is`, `at-least`), `image-from`,
  `remote-digit`, and the bounded motion properties `fill-to`, `drift-p`
  and `appear-s`;
* `@graphic` / `@draw`, which declare a precomputed vector graphic and its
  finite state model (`goya_lang::graphic`);
* `remote-colour: red|green|yellow|blue;` on a `@button`, and
  `@apps NAME { app APP: "platform.id"; … }`, whose D2 `network` request
  `NAME launch APP` opens another application
  ([launcher](../arachnid/launcher.md), Slice 1);
* `colour-group: red|green|yellow|blue [when state.KEY is LITERAL];` on a
  `@button` (`goya_lang::ColourGroup`).
  * The colour key moves focus to the next present member of its group
    whose condition holds, in draw order, wrapping. It activates nothing.
  * The condition is typed like `present-when`, but it is evaluated when
    the key is pressed and is not a presence condition, so it adds no
    presence configurations.
  * A button cannot both claim a key with `remote-colour` and join a group.
* `sky: local;` on a plain `@cell` (`goya_lang::Sky`). The cell's
  background is the sky over the device's time-zone location at its local
  time. It is decoration: it reads the clock and writes no state.

Every earlier profile refuses them with `GY-E1012`; invalid uses are
`GY-E1013`. A target that does not implement one must refuse it at its
range: `goya_lang::extended_live_construct` names the first one.

Normative for every target that admits GSSH/3-live:

* The element's authored text and value wrap with `white-space: pre-wrap`
  semantics (spaces and line breaks kept, lines broken at the element's
  edge, overflow clipped).
* Each committed transition that changes shown values is announced once,
  politely, to assistive technology, describing what changed and how (not
  how it looks), exactly as `goya_lang::display_binding::announcement`
  words it. Start, restore and failed transitions are not announced.

## GSSH/5 — static phrasing

Candidate, 25 November 2026 ([decision D17](decisions.md#d17--static-phrasing-gssh5)).
Entry points `parse_strict_gssh5` and `handoff::admit_v5`; `contract()`
returns `"GSSH/5"`. Everything in GSSH/4 applies, including proportional
lengths and the GSSH/4 declarations. Live bindings stay on GSSH/5-live
(`parse_strict_gssh5_live`, `handoff::admit_v5_live`, contract
`"GSSH/5-live"`), with the same rules and codes as GSSH/4-live. A live
binding on plain GSSH/5 is `GY-E1012`.

A static phrase names the classes it is written for. The specifiers are
classes, separate from `@platform` names. `@web` is a browser page,
including an in-page desktop. `@desktop` is a native window. `@mobile` is
a touch phone or tablet. `@tv` is a remote. webOS is `@tv`. `@web` and
`@desktop` stay distinct.

```text
text: @universal "Find the eight pairs.";
text: {
  @universal "Find the eight pairs.";
  @tv "Find the eight pairs. Arrow keys move between cards; OK turns one over.";
};
@iden {
  label: @universal "Card 1, face down";
  hint: { @universal "Turn it over"; @tv "Press OK to turn it over"; };
}
placeholder: @universal "Amount";
```

Phrasing sites are `text`, `placeholder`, and `@iden` `label` and `hint`.
`text-from`, a state initial value, and an interaction string literal are
data. D9 announcement wording is unchanged. A hint may be omitted; a hint
that is present is phrased. `label` is phrased whenever `@iden` is present.

A phrasing value is either `@universal "..."` or a brace group whose
entries are `@universal`, `@desktop`, `@mobile`, `@tv` and `@web`, each
with one string and a semicolon. `@universal` may sit beside overrides.
It covers every class that has no sentence of its own. A class with
neither its own sentence nor `@universal` is `GY-E1019`. A duplicate
specifier, an unknown specifier, a class specifier outside a group, and
an empty group are syntax (`GY-E1000`). A bare string on a phrasing site
is `GY-E1019`. Earlier profiles, including GSSH/4 and GSSH/4-live, reject
any phrasing value with `GY-E1019` (`phrasing requires GSSH/5`).
`placeholder` remains `GY-E1001` on those profiles. `parse()` refuses a
phrasing value so the compatibility scene cannot drop it.
`parse_with_source_map` retains it.

Each phrase is non-blank after trimming, free of control characters, and
at most 16 KiB of UTF-8 for `text` and `placeholder`, 512 bytes for a
label and 2048 bytes for a hint. A breach is `GY-E1019` at the phrasing
value.

`Phrasing::phrase(class)` is the class's own sentence, or `@universal`
when that class has none. The sentence is complete when every class
resolves. Layout reads `text` and `placeholder` only. It does not choose
a class, so a GSSH/5 phrase leaves the draw-node text empty until the
adopting compiler wraps the sentence it selected. The compiler shows that
sentence. It does not invent or rewrite wording.

| Class | Adopting compiler |
| --- | --- |
| `@web` | Maja, a browser page, including the in-page desktop of D16 |
| `@tv` | Arachnid (webOS) and Aragon television |
| `@desktop` | Sash, a native window |
| `@mobile` | Aragon handheld and Neptune on iOS |

Emperor, and Neptune on macOS, record a class when they adopt. No
compiler switches to GSSH/5 as part of this profile: each keeps admitting
GSSH/4 until it adopts GSSH/5 explicitly.

Maja's removal of television remote instructions from a GSSH/4 scene is an
accommodation for sources that have not adopted GSSH/5. It is not a
phrasing selector and does not satisfy this profile.

## Not in GSSH/2

Explicitly outside this contract; scenes cannot express them, and targets
must not invent them: adaptive layout beyond GY-LANG/1 absolute and
proportional geometry; display bindings from state to element text;
host-supplied inputs; `bool` field bindings; D2 effects at targets that lack
capability adapters; sensitive or secure storage; durable-state migrations;
`placeholder:` and `max-length:` (compatibility parser only through GSSH/4;
GSSH/5 admits `placeholder` as a phrasing site, and `max-length` stays
compatibility-only).
