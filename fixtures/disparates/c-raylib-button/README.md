# c-raylib-button (VAT-B02)

The `draw_button` function from the Vatican proposal, unchanged in meaning.
It is the extraction side of the GVI witness in
[`docs/vatican/probe/`](../../../docs/vatican/probe/README.md): the
extractor must yield every input that witness's state model was written
from by hand.

Checked by `button_switch_and_draw_calls` in
`crates/goya-disparate-c/tests/extract.rs`:

* one switch, on `state`, cases `0`, `1`, `2`, **no default** (so a fourth
  class, "any other int", draws nothing);
* three `DrawRectangle` call sites, each tagged with its case label, with
  sizes 100×40, 110×44 and 95×38 and colours `BLUE`, `GREEN` and `RED`
  (argument text keeps the macro names; values are the expanded RGBA).

Extract with `-isystem ../../c-sysroot`, as for c-raylib-counter.

Reconstruction (VATICAN-0 §11). `draw_button` is a draw switch, so Vatican
emits `@graphic draw_button`, with dimension `state` and values `v0`, `v1`,
`v2` and `other`. The golden file is
`crates/goya-vatican/tests/golden/button.gscene`. The program has no
`InitWindow`, so the graphic is declared but not drawn.

`button_draw_switch_becomes_an_exact_graphic` repeats the probe-2 witness
with Vatican's state model instead of the hand-written one. Every state,
compiled to GVI and resolved, equals the direct GIR translation of its C
case, as placed geometry and as reference-renderer pixels. The scene has
no scoped logic, so GSSH/4-live admits it unchanged.
