# injerto — APK decomposition and static layout reconstruction

`injerto analyse` statically decomposes Android APKs into exact, hashed artifacts
and a deterministic JSON inventory. Phase 01 ingestion is implemented.
`injerto preview-layout` adds an initial Phase 02 subset: it reconstructs a
selected static XML layout into a strictly admitted proportional `.gscene`.
DEX lifting, application behavior, broader interface reconstruction and capability
translation remain subsequent work. Compatibility is always `not_assessed`.

```sh
cargo run --offline -p goya-injerto -- analyse application.apk --output /tmp/injerto-analysis
# Explicitly provide a base and any available splits:
cargo run --offline -p goya-injerto -- analyse base.apk config.en.apk --output /tmp/injerto-splits
# Reconstruct one exact layout from a base APK and any supplied splits:
cargo run --offline -p goya-injerto -- preview-layout base.apk --layout res/layout/main.xml --output /tmp/injerto-layout
```

The output parent must already exist and be trusted. The output directory must
be new. All inputs are analysed before output creation. Exit 0 means analysis
completed and `report.json` was written; it does not mean the app is convertible.
Exit 4 means usage, format, policy, budget or IO refusal. Output write failures
can leave an incomplete directory; discard it and retry with a new destination.

## Evidence and output

`report.json` uses `INJERTO-ANALYSIS/1`, with the `INJERTO-APK/1` input profile and
tool version. Input APKs are sorted by SHA-256; entries are sorted by original
path. Absolute input paths, timestamps and ZIP order do not enter the report.
The report records each APK's exact digest and length, so a repacked APK has a
different source identity even if its decompressed entries are identical.

Every regular ZIP member is preserved in a flat `apk-NNN-entry-NNNNN.bin` file.
The entry record connects that filename to its original APK path, kind, SHA-256
and byte length. Nothing is installed, executed, downloaded or decompiled.

* Compiled binary XML manifests: UTF-8/UTF-16 pools, element hierarchy and
  namespace-qualified typed attributes; package, version, split, permissions
  and declared split dependencies. Element records also retain their namespaces
  and binary start-chunk byte offsets. All manifest bytes are retained unchanged.
* DEX 035, 037–040: header and indexed table bounds, defined classes and referenced
  types, string/method/field counts. MUTF-8 type descriptors are decoded without
  treating DEX strings as ordinary UTF-8. This is not bytecode verification.
* Resources: `resources.arsc`, `res/`, assets and metadata are preserved and
  inventoried. Resource table values and styles remain unresolved. Layout
  reconstruction requires the separate, explicit `preview-layout` operation.
* Dependencies: native library paths expose ABI directories; external DEX type
  references are computed across all supplied DEX files and splits. References
  do not resolve SDK/library versions, transitive dependencies or licensing.
* Split sets: exactly one base, distinct split names, matching package and
  version fields. Missing declared splits are reported as unresolved. Signer
  agreement and actual split completeness are not established.

The library exposes `analyse(&[Vec<u8>], Limits)` and the CLI uses that same
implementation. Artifacts and reports contain application material; handle
them under the source application's authorisation and redistribution terms.

## Static layout preview: INJERTO-LAYOUT/1

`preview-layout` performs the same APK ingestion, then selects one exact
`res/layout[-qualifiers]/NAME.xml` path. A missing or ambiguous selection is
refused. It does not guess which resource configuration Android would choose.
Selection, reconstruction and strict admission all finish before output creation.

The initial profile admits only unnamespaced `LinearLayout` and `TextView`:

* The root fills both axes (`match_parent`). Nested horizontal/vertical
  containers retain their hierarchy. A sole unweighted child may fill its parent.
* Weighted siblings use literal positive float weights, `0dp` in the container's
  main axis, and `match_parent` in the cross axis. Weights become proportional
  geometry relative to their immediate parent, without a fixed reference viewport.
* Literal text, Unicode, backslashes, newlines and tabs are preserved. GY-LANG
  currently has no string escape syntax, so double quotes and other control
  characters are refused instead of being altered. Text is limited to 64 KiB.
* Android resource IDs become scene identities where present. Otherwise the
  element's traversal index supplies identity; it is not stable across arbitrary
  source edits. Duplicate resource IDs are refused.

Only the Android `id`, `layout_width`, `layout_height`, `layout_weight`,
`orientation` (containers) and `text` (text views) attributes are admitted.
Unknown attributes and widgets are refused with the element name and binary
XML byte offset. Buttons, inputs, resource-referenced text, `wrap_content`,
fixed dimensions, padding, margins, themes, Compose and custom views need
subsequent representation work. This profile is limited to 512 elements,
32 levels, weights up to 1,000,000 and weight shares of at least 0.000001.

In addition to decomposition artifacts, a successful preview writes:

| File | Meaning |
| --- | --- |
| `layout.gscene` | Exact scene bytes accepted by `goya_lang::handoff::admit_v3`. |
| `layout-preview.json` | `INJERTO-LAYOUT-PREVIEW/1`: APK/layout/scene digests, selected path, declared limitations and source origins. |

Origins map scene IDs to original resource IDs, element indices and binary XML
start-chunk offsets. The preview uses Goya's default appearance and text metrics;
Android fonts, styles, wrapping, accessibility and visual equivalence are not
established. It is a static preview, not a reconstructed executable application,
and does not close all of Phase 02. Viuda/Aragon execution and unmodified-scene
target parity remain unverified.

The library exposes `layout::preview(&Analysis, path)` for an APK-bound preview
and `layout::reconstruct(bytes)` for compiled XML bytes alone. The latter reports
absent APK/path provenance as `null`. Neither API executes Android code.

## Bounded APK profile

Default limits cover the whole input set: 32 APKs, 128 MiB compressed input,
20,000 ZIP entries, 64 MiB per entry and 256 MiB decompressed bytes. Binary XML
is additionally limited to 100,000 pool strings, 20,000 elements, 128 levels,
4,096 attributes per element and 16 MiB of decoded strings/attribute text.
DEX tables allow at most 1,000,000 records each, with a 16 MiB type inventory.
The library permits callers to select budgets; CLI defaults are fixed.

Only ordinary single-disk ZIP with stored/deflated files is admitted; ZIP64,
encryption, symbolic/special members, non-ASCII paths, traversal, absolute paths,
backslashes, ambiguous path segments and case-colliding names are refused.
The entry count is checked before ZIP indexing, and decompression reads are
capped independently of advertised lengths. Flat output filenames avoid
interpreting archive paths as destination paths. On Unix, final input symlinks
and non-regular inputs are refused. Output parent directories are trusted;
the tool does not promise resistance to a hostile process replacing that parent.
These are parser budgets, not an OS memory/CPU isolation boundary.

Plain-text development manifests, AAB/APKS wrapper archives, CompactDex and DEX
041 containers are explicitly outside this profile. APK signature/DEX checksum
verification, native ELF decoding, resource table resolution, reflection and
runtime dependency discovery remain unresolved. No application compatibility
class I–V, FAIR promotion or Inquisition certification is inferred from analysis.

## Validation

```sh
cargo test --offline -p goya-injerto
cargo clippy --offline -p goya-injerto --all-targets -- -D warnings
deliver --spec crates/goya-injerto/deliver.toml --base crates/goya-injerto --strict --allow-commands --format json
```

Tests construct binary wire-format fixtures independently, exercise raw artifact
fidelity, dependencies, splits, ordering, budgets, truncations, corrupt offsets,
hostile paths and CLI non-overwrite/refusal behavior. Synthetic fixtures are
authored here; they do not establish compatibility with real Android apps.

Layout tests additionally verify deterministic GSSH/3 admission, 70:30 geometry
at several viewports, nested axes, lossless strings, provenance and explicit
refusals. An opt-in integration test uses AAPT2 to compile the authored
[layout fixture](tests/fixtures/layout-demo/README.md) into an APK, then checks
the CLI, hashes, geometry, ambiguous selection, artifact integrity and
non-overwrite behavior. It passed locally with build-tools 34.0.0 and platform 35:

```sh
INJERTO_AAPT2="$ANDROID_HOME/build-tools/34.0.0/aapt2" \
INJERTO_ANDROID_JAR="$ANDROID_HOME/platforms/android-35/android.jar" \
cargo test --offline -p goya-injerto --test layout aapt2_cli_round_trip -- --ignored
```

The normal suite ignores this test explicitly when an SDK is not requested;
the independent binary-fixture layout tests require no SDK. The AAPT2 fixture
has no application code and proves static layout reconstruction, not original
Android execution, behavior or pixel parity.

A local smoke run also decomposed the SDK's
`emulator/resources/skins/android-36/user/pixel_10/EmulationPixel10Overlay.apk`:
16,797 bytes, SHA-256
`e064dfe79d70973446a05818f46706863b6514143f00bf66ea7dfce691a0f5ea`,
package `com.android.internal.emulation.pixel_10`, six preserved entries.
This checks a real binary manifest/resource archive, not executable DEX behavior.
The SDK APK is not redistributed here.

The required Uni snapshots for ingestion and the initial layout slice both
scored a provisional 73/100, below the configured 80
threshold. It reported dependency/structure, logging and compliance findings;
some checks also classified test assertions as production panics. Its Poka
prerequisite failed because the installed Poka does not recognise `lwoodz`.
This is an outstanding analysis result, not a passing quality/security gate.
Production scalar readers no longer use `unwrap`; bounded-read failures remain
explicit errors. No analyzer-driven dependency replacements were applied.

Binary formats follow the [AOSP DEX format](https://source.android.com/docs/core/runtime/dex-format)
and [AOSP Android resource structures](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/libs/androidfw/include/androidfw/ResourceTypes.h).
Reuse Cortados/FAIR and GSSH downstream only after a shared DEX semantic contract
and actual representability evidence exist; this crate does not change them.
