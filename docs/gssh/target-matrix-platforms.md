# GSSH target matrix — platform compilers

Audited 30 November 2026 for the GSSH-COMPLIANCE/1 consumer register (drafted as "GSSH/6" on diablos/phase0; see D22). This matrix
distinguishes source admission and emitted behavior from runtime and platform
qualification. A GSSH profile name alone is not evidence that a target emits
every admitted construct.

| Target | Current admission | Supported slice and source | Explicit refusal gaps | Qualification evidence and blocked gates |
|---|---|---|---|---|
| **Aragon (Android)** | `goya-sdk::compile_android_scene` admits GSSH/4. | Nested proportional layout, text/wrap/scroll, D1 buttons, bound inputs, session state, and `@iden`; see [`android-scene.md`](../aragon/android-scene.md) and [`android_scene.rs`](../../crates/goya-sdk/src/android_scene.rs). | Durable state, D2, Android/Android TV platform exceptions, and `text-from` are refused. Unsupported admitted constructs return source-bound errors. | Emulator runs recorded 72/72 checks each on Android 15 and Android 6.0. Release readiness remains **BLOCKED** for physical-device, signed release, pixel rendering, and further accessibility/input evidence; see [`release-readiness.md`](../aragon/release-readiness.md). |
| **Nevada (Android TV)** | `goya-sdk::lower_nevada_scene` admits GSSH/4. | D-pad focus/navigation, D1 activation, and system-keyboard text entry in the supported Android TV subset; see [`nevada_scene.rs`](../../crates/goya-sdk/src/nevada_scene.rs). | D2, scroll, gestures, unsupported or unbound controls, and Android TV platform exceptions are refused. | Static gate `GY-NV-GATE-11` and unsigned APK/AAB build evidence exist. Runtime conformance remains **BLOCKED** pending TV-system/device execution, signing, and OEM qualification; see [`NEVADA-3.md`](../nevada/NEVADA-3.md). |
| **Sash (Windows)** | Legacy scenes use GSSH/1; proportional static viewport scenes use GSSH/3; GSSH/4 is selected for `@platform`, `@iden`, or `@persistence`; the interactive viewport counter uses GSSH/4-live. | Static text windows and the bounded interactive counter; see [`admit.rs`](../../crates/sash/src/admit.rs) and [`gap-ledger.md`](../sash/gap-ledger.md). | A matching Windows platform exception is refused at its rule range. Durable state and constructs outside each static/interactive slice remain refused. | Generated programs cross-link and recorded hashes reproduce, but no Sash image has been launched on Windows. Narrator and native runtime behavior remain unqualified; see the Sash ledger’s launch, accessibility, and API-floor rows. |
| **Emperor (Linux)** | Uses GSSH/1 by default; retains GSSH/4 when the source has platform exceptions, then delegates Linux resolution through Sash. | One interactive counter lowered to GY-EMP-NIR/1 and Sash’s clipboard profile; see [`lower.rs`](../../crates/emperor/src/lower.rs). | Static scenes and any input that does not produce the required client/edit/button/result counter shape are refused. The current path is not a general scene compiler. | One Linux x64 debug ELF opened a Wayland window and presented one frame; the smoke did not press the button. Other platform/runtime/release gates remain **BLOCKED**; see [`gap-ledger.md`](../emperor/gap-ledger.md). |
| **Neptune (iOS)** | Tries GSSH/3 first and uses GSSH/4 when GSSH/3 rejects a platform exception; rules are passed to the caprichios iOS resolver. | Bounded preview and frontend paths; there is no unified exhaustive iOS scene compiler yet. See [`lib.rs`](../../crates/neptune/src/lib.rs) and [`neptune-roadmap.md`](../neptune-roadmap.md). | D2, durable state, navigation, lists, `text-from`, and services remain outside the documented target slice; platform exceptions that cannot resolve are refused at their source ranges. | The release roadmap’s frontend, Swift semantics/build, simulator/device, native, packaging, and performance gates are **BLOCKED**. Do not infer iOS runtime support from host-side previews or admission. See [`neptune-roadmap.md`](../neptune-roadmap.md). |

## Register disposition

These targets remain `partial` in [`consumer-compliance.toml`](consumer-compliance.toml).
The matrix records current admission and known evidence; it does not close
their consumer conformance or platform qualification gates. The Neptune
roadmap and Nevada NEVADA-3 guide now describe the GSSH/4 source entry point;
the Nevada roadmap records that its initial implementation used GSSH/3.
Qualification and complete consumer-level conformance remain open.
