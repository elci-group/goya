# VAT-B05: c-raylib-shapes

A repository-authored finite drawing fixture with mixed rectangles,
circles and lines (including double-to-float radius narrowing), a negative label, stacked labels and a default case.
It uses the declaration-only `c-sysroot`; no raylib code runs.

`draw_shapes` becomes one graphic with values `vm1`, `v2` and `other`.
The constant call in `main` draws `vm1`. The canvas is 55 × 55 points,
including the half-point extension of the line's stroke caps.

The reconstruction test compiles every state into GVI and compares placed
geometry and reference-rendered pixels against independently specified GIR
paths and styles. Circles use four cubic arcs; lines use a one-point round
stroke. Both choices are disclosed in the reconstruction notes. This is
evidence for GVI preserving the vector translation, not raylib pixel parity.

Unsupported geometry is reported and omitted as a whole graphic: negative
origins, empty shapes, translucent colours, non-finite radii, extents over
4096 points, and strokes extending before the canvas origin. Computed
arguments and conditional calls retain the draw-switch restrictions.
