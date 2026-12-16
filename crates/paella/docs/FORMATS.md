# Formats Paella reads and writes

## POLLO-SCENE/1 (the scene bundle inside the package)

The package stores it at `/app0/assets/misc/pollo-scene.pscn`. create-gp4
declares a fixed directory tree, so package content must live in one of its
directories. S08 refuses anything else by name.

All integers are little-endian u32 unless noted.

The header is 64 bytes:

| Offset | Field |
|---|---|
| 0 | magic `PSCN` |
| 4 | version u16 = 1, header size u16 = 64 |
| 8 / 12 | width / height (≤ 8192) |
| 16 | total size, equal to the file size |
| 20 / 24 | op count / offset |
| 28 / 32 | sprite count / offset |
| 36 / 40 | button count / offset |
| 44 / 48 | string table offset / length |
| 52 / 56 | pixel section offset / length |
| 60 | initial focus (button index, or `0xFFFFFFFF` for none) |

The records:

- **Op, 24 bytes:** kind (1 = rect: x0 y0 x1 y1 as f32, then RGBA8; 2 = sprite: index, alpha as f32).
- **Sprite, 20 bytes:** x, y (i32), w, h, pixel offset. Pixels are premultiplied RGBA8.
- **Button, 56 bytes:**
  - name offset and length; iden offset and length, or `NONE`;
  - rect as 4 × i32;
  - focus sprite, focus insert (how many base ops are drawn before the focus ring);
  - navigation up, down, left, right (button index or `NONE`).

Limits: 2^20 ops, 2^16 sprites, 4096 buttons, a 1 MiB string table and a
256 MiB pixel section. Strings must be valid UTF-8 (strict, as Rust's
`str::from_utf8`).

The Rust decoder (`src/bundle.rs`) and the C++ parser
(`pollo/core/bundle.cpp`) both refuse anything out of bounds. They are tested
to agree on every accept/refuse decision over about 3,100 truncated and
mutated inputs, with the C++ side under ASan/UBSan.

Composition (`compose`) is source-over on premultiplied RGBA8:
- `div255(x) = (x + 128 + ((x + 128) >> 8)) >> 8`;
- rectangle edges use fractional area coverage, rounded once.

Rust and C++ produce bit-identical frames (`tests/pollo_host.rs`).

**Binding:** the executable embeds the bundle's SHA-256 and size. Pollo
refuses a bundle that does not match and shows a red error screen. A reload
that fails to parse keeps the previous scene, focus and generation.

## What S10 verification checks

**Paella's own reader** (`src/formats.rs`, no code shared with LibOrbisPkg)
checks:
- magic, `pkg_size` against the file size, and the entry table bounds;
- the header digest at `0xFE0` (SHA-256 of bytes `0..0xFE0`);
- the body digest at `0x160`;
- the PFS image digest at `0x440` and the PFS signed digest at `0x460`;
- the digest-table hash at `0x140`;
- every entry against the DIGESTS table;
- PARAM_SFO field by field against the manifest, and ICON0_PNG byte for byte against the staged icon.

**PkgTool `pkg_validate --verbose`:** every line must read `[OK]`.

**PkgTool `pkg_extract`** with the fake passcode: the extracted `uroot`
inventory (path, size, SHA-256) must equal the staged tree. The exceptions
are `param.sfo` and `icon0.png`, which live in PKG entries and are checked
above, and the generated `sce_sys/keystone`.

**Shared failure modes,** recorded in every `evidence/verification.json`:
- The file tree inside the encrypted PFS is read back only through LibOrbisPkg, the library that wrote it. A defect common to its writer and reader would not be caught.
- Neither reader checks console-key signatures. A fake package is valid only for homebrew environments that accept fake packages.

`paella verify FILE.pkg` runs Paella's own reader only. It does not decrypt
the PFS, and its report says so.

## Reports

`schemas/build-report-1.schema.json` (`schema_version` 1) covers build,
doctor and verify reports. `schemas/manifest-1.schema.json` covers
`paella.toml`. `tests/schemas.rs` validates real reports and the fixtures
against them. Cross-field rules are enforced by `Report::check_invariants`:
- exit 0 only on success;
- `PACKAGE_READY` only with validation `PASSED` and S00–S11 `PASSED`;
- one root cause per failure;
- stages after a failure `NOT_RUN`.
