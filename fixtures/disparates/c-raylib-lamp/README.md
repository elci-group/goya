# VAT-B04: c-raylib-lamp

A raylib + raygui program with a drawing function and a state-changing
button.

* `draw_lamp(int m)` is a **draw switch**: its whole body is a `switch` on
  `m` whose cases only draw literal rectangles. Vatican makes it
  `@graphic draw_lamp`, with dimension `m` and the values:

  | Value | C case | Draws |
  |---|---|---|
  | `v0` | `case 0` | dark grey square |
  | `v1` | `case 1:` `case 2:` (stacked) | green square with a white inset |
  | `other` | `default` | red square |

* `draw_lamp(mode)` in the frame loop becomes `@cell draw_lamp_view`. Its
  `@draw` rules map `state.mode` 0, 1 and 2 to their values, and anything
  else to `other`.
* `cycle` branches, so its interaction is scoped C only (`pure: absent`).

Oracle (`crates/goya-vatican/tests/reconstruct.rs`):

* Each state of the compiled graphic, resolved through the GVI inventory,
  equals a direct GIR translation of that case's raylib calls. The two are
  also pixel-equal under the GIR reference renderer.
* The scoped unit matches the C model `mode >= 2 ? 0 : mode + 1`.
