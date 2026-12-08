# c-raylib-counter (VAT-B01)

DEL-B01's counter, written as a C program with raylib + raygui. It is the
hand-paired fixture for Vatican Phase 1 ([VATICAN-0](../../../docs/vatican/VATICAN-0.md)),
following DEL-B01 and Cortados COR-D06. The paired scene is
`crates/sash/fixtures/interactive-live.gscene`.

Written in this repository under the workspace licence. raylib and raygui
are **not** vendored: `../c-sysroot/` holds declaration-only stand-ins with
their real signatures, and the program was never compiled or run against
the real libraries.

## Extract

```sh
cd fixtures/disparates/c-raylib-counter/app
goya-disparate-c extract . --root-label fixtures/disparates/c-raylib-counter/app -- -isystem ../../c-sysroot
```

The golden output is `crates/goya-disparate-c/tests/golden/c-raylib-counter.fair.json`.

## v0 extraction oracle

Checked by `counter_oracle` in `crates/goya-disparate-c/tests/extract.rs`.

| Fact | Expected |
|---|---|
| `count` | one `state_store`, `static int`, initialiser `0` |
| `add` | `logic_unit`; **reads** and **mutates** `count` |
| `main` | `logic_unit`; **invokes** `add`; **reads** `count` (the label); does not mutate it |
| Entry point | `main.c`, role `main`, evidence `main`'s element |
| Frameworks | `raygui` and `raylib`, each from its `#include` |
| `InitWindow(WINDOW_W, WINDOW_H, "Count")` | `window_lifecycle`; argument text keeps the macro names, values 320 and 160 |
| `GuiValueBox`, `GuiButton` | `component`, invoked by `main` |
| `if (GuiButton(...)) add(amount);` | `add` **handles** the `GuiButton` call: the scene's `trigger: button.add.activate` |
| `if (GuiValueBox(...)) editing = !editing;` | no `handles`: the branch is inline code, not a function |

Reconstruction (`goya-vatican`, VATICAN-0 §10): the golden scene is
`crates/goya-vatican/tests/golden/counter.gscene`. Its `add` interaction
equals the paired scene's, plus a scoped C unit with `pure: equivalent`.
| Widget geometry ÷ window | equals the scene's `position_p`/`extent_p` for `window.amount` and `window.add` exactly |

The last row is the pairing evidence. Dividing each widget rectangle by the
window extent from `InitWindow` gives the scene's parent-relative numbers
(20/320 = 0.0625, 60/160 = 0.375, and so on). That is a check on the
fixture pair, not a conversion: nothing is generated.

## Known differences from the paired scene

These belong to the fixture pair. A reconstruction would have to account
for each one.

* **Integer width.** C `int` overflows (undefined behaviour) where the
  scene's `int` does not. The amount box clamps input to ±1,000,000, but
  repeated adds can still overflow `count`.
* **Amount entry.** `GuiValueBox` edits in place and toggles an edit
  mode. The scene's `@input` has copy allowed and paste denied. raygui has
  neither gesture policy.
* **Total label.** `DrawText` draws a number with no widget identity. The
  scene's `window.total` is a cell with `text-from: state.count`.
* **Accessibility.** The scene's `@iden` labels have no C source to come
  from.
