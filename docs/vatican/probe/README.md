# VATICAN-0 probes

Two probes for [VATICAN-0](../VATICAN-0.md). Neither is a workspace member,
and neither is an extractor.

## 1. Clang AST probe

`button.c` is the `draw_button` example from the Vatican proposal.
`raylib_stub.h` declares only what it uses. The colour values are raylib's
`BLUE`, `GREEN` and `RED`. raylib is not installed on this machine.

```sh
clang -fsyntax-only -Xclang -ast-dump=json \
      -Xclang -ast-dump-filter=draw_button button.c > ast.json
```

Run on 2026-12-02 with Ubuntu clang 18.1.3 (`~/.local/opt/llvm-18`). It
exited 0 and wrote 120,568 bytes for this one function. The tree holds
`FunctionDecl draw_button`, then `SwitchStmt` on `DeclRefExpr state`, then
three `CaseStmt` (literals 0, 1, 2). Each case is a `CallExpr`
`DrawRectangle` with integer-literal arguments. The colour argument is a
`CompoundLiteralExpr`, because the macro has already been expanded. The
macro names survive only as expansion locations.

## 2. GVI witness

`gvi-witness/` is a standalone Cargo package. It depends by path on
`goya-graphics-ir`, `goya-gva` and `goya-gvi`. The `StateModel` in it is
hand-written from the AST above.

```sh
cd gvi-witness && CARGO_TARGET_DIR=<scratch dir> cargo run --release
```

Result on 2026-12-02:

```text
assess: known, finite, bounded, manageable; domain 4, reachable 4
inventory: 1664 bytes, sha256 6ab912ce…6da635, deterministic: true
states: 4, projections: 4
state 0, 1, 2, other: drawing equal true, pixels equal true (110x44)
RESULT: PASS
```

What this shows, and what it does not:

* The GVI that exists today can hold the function's visual states exactly.
  All four states (0, 1, 2 and "any other int", which draws nothing) give
  GIR drawings identical to a direct translation. They are also
  pixel-identical under the GIR reference renderer.
* The oracle is the **GIR reference renderer**, applied to a hand
  translation of what raylib would draw. raylib itself was not run, so this
  is not raylib pixel parity.
* Size changes use `Morph` at `t = 65536`, not a scale transform. A 1.1×
  scale has no exact Q16 form, so it would be off by rounding.
* When this probe was written, nothing was extracted automatically. Since
  then, `goya-disparate-c` extracts every input the state model uses from
  `fixtures/disparates/c-raylib-button`: the switch, its labels, the
  missing `default`, and each case's draw call with its literal geometry
  and colour. Since owner decision D21, Vatican builds the state model
  itself, as a scene `@graphic` (VATICAN-0 §11). The test
  `button_draw_switch_becomes_an_exact_graphic` repeats this witness with
  that model, and passes.
* The state labels are the C values, not the proposal's
  "Default/Hovered/Pressed". The source does not say what the states mean.
