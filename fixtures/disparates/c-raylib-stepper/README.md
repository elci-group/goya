# VAT-B03: c-raylib-stepper

A raylib + raygui program whose handler has no D1 form. `step` uses a
local and an `if`/`else if`, so the extractor classifies it `body: scoped`.
Vatican emits one interaction per button, `step_down` and `step_up`. Each
has a scoped C unit and `pure: absent`. The constant arguments (`-1`, `1`)
become constants in each unit.

Oracle (`crates/goya-vatican/tests/reconstruct.rs`):

| Target | Logic set |
|---|---|
| `linux`, `windows`, `macos`, `android`, `android_tv`, `ios`, `tvos` | the scoped C unit |
| `browser`, `webos` | none: `GY-E1028` |
| a D1-only consumer (`compile_d1_interactions`) | refuses the scene (`PureLogicAbsent`) |

The compiled units are checked against a model of the C function over
`level` in −2⁶³..2⁶³−1. Inside C's 32-bit range they agree with the
original C. Outside it the widened unit refuses on overflow, where C's
behaviour is undefined.
