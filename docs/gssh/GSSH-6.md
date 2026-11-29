# GSSH/6 — capability-backed exception resolution

Contract identifier: `GSSH/6`. Status: **Candidate** (authored 28 November
2026; implementation in `crates/goya-caprichios`, resolver module
`gssh6_caprichio`). Targets may not cite it as a frozen contract until the
project owner approves it. Authored on 28 November 2026 as GSSH/5 with decisions D16/D17
and codes `GY-E1020`–`GY-E1022`; renumbered on 29 November 2026 (owner
decision) because those were already taken by static phrasing (GSSH/5,
D17), the initial desktop state (D16) and chromatics/spatial errors. Decisions and rationale live in
[`decisions.md`](decisions.md) (D18, D19).

GSSH/6 extends GSSH/4 (D10) in one direction only: **evidence for
exception resolution**. D10 records that "a feature name or option string
alone is not evidence that a compiler implements it" — a GSSH/4 compiler
resolves `@platform` exceptions from its own knowledge. GSSH/6 lets an
option name a **capability contract** registered with the capability
registry (`crates/goya-caprichios`, `registry::supported_contracts()`),
and replaces compiler self-knowledge with a checked, deterministic,
fail-closed negotiation against the host profile. Admission is unchanged:
the syntax, option counts and `GY-E1000` rules of D10 apply verbatim, and
every GSSH/4 scene is a valid GSSH/6 scene.

## Profile

| Profile | Admits |
| --- | --- |
| `GSSH/6` | Everything GSSH/4 admits and checks. New: an `@platform` rule whose options name registered capability contracts resolves by registry negotiation (below). Options that are not registered contract IDs keep their GSSH/4 meaning and resolve as before. |

The capabilities registry is versioned like every other GSSH dependency:
the resolver negotiates only contracts listed by
`registry::supported_contracts()` of the linked crate revision, and the
resolution artifact records the recipe version it negotiated. No
capability evidence is ever inferred from a platform name, an option
string, or the build host (D10 rule restated).

## Resolution

A GSSH/6 compiler resolves every rule of its own platform, in source
order, through the resolver:

1. **`cede`** never resolves by contract (D10: a cede rule cannot excuse
   unsupported behavior); it keeps its GSSH/4 obligation.
2. A rule whose options name no registered contract keeps its GSSH/4
   resolution path; the compiler's own knowledge is the evidence.
3. A rule naming one or more registered contracts resolves by
   negotiation:
   * `only-use`, `must-use`, `invade`: the named contract must negotiate
     against the host profile; failure is a refusal.
   * `fallback`, `fallbacks`: the named contracts negotiate in authored
     order; the first success resolves, and the artifact names which
     fallback was taken. Failure of all named contracts is a refusal only
     when the native solution is also unavailable (the compiler reports
     its native refusal as in GSSH/4, with the negotiation failure
     attached).
   * `choice-use`: at least one named contract must negotiate; the
     artifact names the chosen one.
4. Negotiation is family-level: for a catalog-backed contract (GPU, SoC,
   CPU families), the resolver attempts a canonical minimal declaration
   for catalog entries in catalog order, and the family resolves when at
   least one entry passes the family's own `lower_checked` against the
   host's facilities. The artifact records the passing entry — a device
   fact, not a promise that the device ran work.
5. A host may report facilities for several platforms' contracts; the
   resolver additionally checks **platform eligibility** (D18 below) and
   refuses a contract whose family cannot serve the rule's platform even
   if its facilities report true.

Refusals are source-bound and use three new codes, reserved by this
profile:

| Code | Meaning |
| --- | --- |
| `GY-E1023` | Option names a contract that is not in the resolution registry (not registered, or registered but not resolution-eligible). |
| `GY-E1024` | A named contract failed negotiation against the host profile (diagnostic of the underlying family attached). |
| `GY-E1025` | The contract's family is not eligible for the rule's platform (see the eligibility table). |

## Platform eligibility (D18)

A capability family serves only the GSSH platforms its hardware implies.
The mapping is fixed by this profile; hosts never widen it:

| Family (contract namespace) | Eligible platforms |
| --- | --- |
| `gpu_compute.nvidia_cuda` | `linux`, `windows` |
| `gpu_compute.amd_gpu`, `gpu_compute.amd_apu` | `linux`, `windows` |
| `gpu_compute.intel_gpu` | `linux`, `windows` |
| `gpu_compute.apple_silicon_metal` | `macos`, `tvos` |
| `neural_accel.*` (SoC families) | `android` |
| `cpu_compute.amd_*`, `cpu_compute.intel_*` | `linux`, `windows` |
| `neural_accel.apple_a`, `neural_accel.apple_m` | `ios`, `macos`, `tvos` |
| `state.persistence` adapters | the platform each adapter names |
| payments, biometry, Bluetooth, keychain families | `ios`, `macos`, `tvos` (Apple families), `android` (Google/Samsung pay) |
| `network.*`, `storage.*`, `compute.*`, `data.*`, `memory.*`, `filesystem.*`, process-local families | every platform |

A rule for platform `P` naming a contract whose family is not eligible
for `P` refuses with `GY-E1025` at the rule's source range. Eligibility
is a property of the family, not of the host: a `macos` host that
reports CUDA facilities still cannot serve a `linux`-only rule.

## The resolution artifact

The resolver returns, per resolved rule: the platform, feature, directive,
resolved contract ID, recipe, recipe version, canonical IR of the passing
declaration (or `choice-use`/`fallback` selection), and a fixed
`resolution=registry_negotiated` marker. The artifact is byte-identical
for identical (rules, host profile) at the same crate revision —
resolution is deterministic — and it never claims that any silicon
executed work. It is evidence of *negotiability*, the exact evidence D10
lacks.

## Resolver obligations (D19)

Every caprichio family that participates in resolution must satisfy the
library compliance bar, verified continuously by the crate's conformance
oracle (`tests/hardware_catalogs.rs` and successors):

1. **Registered**: exact contract ID listed by
   `supported_contracts()`, unique crate-wide.
2. **Fail-closed**: every unreported required facility produces a typed
   diagnostic; the default host state negotiates nothing.
3. **Deterministic**: identical request and host profile produce
   identical artifact bytes.
4. **Uniformly versioned**: `RECIPE_VERSION` values move together;
   the oracle pins the uniform value.
5. **Provenance**: catalog-backed families carry dated per-fact source
   tables (`SOURCES`) checked by test.
6. **Benchmarked**: negotiation throughput is measured and recorded in
   the crate's BENCHMARKS.md.

Admission of the `GSSH/6` profile in `goya-lang` (no `admit_v6` exists
yet) is compiler-side work and is not required to use the resolver: the
resolver operates on D10 rules, which GSSH/4 admission already produces.

## Resolution semantics notes

These notes bind the resolver's behavior for the current library and are
part of this profile:

* **Facility schema is per contract.** Host facilities are named per
  family (Snapdragon reports `hexagon_dsp`, Exynos `npu_dsp`); a resolver
  never shares facility bits across contracts. Each contract's
  `RuntimeCapabilities` type is its schema, and resolution consults only
  that schema.
* **Workload class.** Families gate plans on a workload: matrix families
  require an Int8-quantized graph (NVIDIA Tensor Cores, AMD Matrix
  Cores, Intel XMX, ANE families an FP16 graph); general-compute families
  (AMD Radeon/APU-GPU) lower without one. A resolution request names its
  workload class, and the resolver negotiates families that can serve
  that class — a host that cannot serve `Int8Delegated` may still resolve
  `GeneralCompute` families. Catalog facts a family records but cannot
  lower against (Intel `dp4a` without XMX, `fp16_accel` without a
  lowerable FP16 path) are recorded for evidence and are never gates for
  resolution.
* **Recipe versioning.** A family's `RECIPE_VERSION` bumps when its
  gating, bounds, or catalog facts change incompatibly; within one crate
  revision all families share one version, which the oracle pins.
  Bumps are atomic crate-wide events.
* **Deterministic artifact content.** Canonical IR embeds only the
  contract, recipe version, catalog facts, and declaration bounds — no
  wall-clock, host paths, or iteration-order-dependent content.
* **Catalog-less families.** A family without a catalog (Metal dispatch)
  qualifies on its reported facilities alone; the artifact records the
  facility set instead of a device row, and the profile counts this as
  weaker evidence than a catalog-matched row.
* **Per-model contracts.** `accelerator_models!`-stamped per-device
  contracts are catalog identities, not resolution targets: GSSH/6
  resolution negotiates the family contract, and the artifact names the
  matched catalog row. Registering per-model contracts is future work
  and out of scope for this profile.
