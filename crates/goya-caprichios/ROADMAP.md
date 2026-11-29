# Caprichios roadmap — SOTA enhancement

This document defines the current maturity of the `goya-caprichios` library,
the measurable end state ("SOTA") for a capability-catalog library of this
kind, and the waves that close the gap. It follows the repo's evidence
culture: a design claim, a passing local test, and a platform
qualification are three different things, and this roadmap keeps them
separate.

## Current maturity grade (2026-11-28)

| Dimension | Grade | Evidence |
|---|---|---|
| Contract semantics & fail-closed design | A | Lowering negotiates explicit, caller-reported host facilities; artifacts are construction plans/factories, not execution evidence. Unknown IDs and unreported facilities fail closed. `CapabilityMaturity` now provides vocabulary for describing evidence levels; it does not probe or qualify a host. |
| Catalog fact fidelity | C+ | A reusable fact-level provenance schema validates URLs, dates and evidence levels. The AMD GPU family now exposes 11 `SourceVerified` records for reviewed matrix fields and the RX 9070 CU count across five products; the rest of that catalog and other families remain incomplete (W2). |
| Test depth | B | Existing focused unit, generated-factory and controlled-host tests remain. Fixed-seed property-style catalog checks, a sparse-request fail-closed check, and AMD provenance-to-catalog checks now supplement them. These are deterministic checks, not fuzzing or platform qualification. |
| Architecture health | B | Refreshed Fract index: 121 modules, 81.5% health, 0 critical and 56 warnings. Registry negotiation now consults the registry's public contract list instead of maintaining a second allowlist. Remaining debt includes repeated catalog/runtime scaffolding and large modules (W1). |
| Documentation | B+ | README documents every family with explicit qualification limits and costs; this roadmap + BENCHMARKS.md; per-contract gap ledger not yet split out (W5). |
| Downstream consumption | B | Registry-complete (sorted `supported_contracts()`, oracle-tested). No compiler or target adapter negotiates caprichio IDs end-to-end yet (W5). |
| Platform qualification | D | No `evidence/` records and no live-hardware probes exist for caprichio contracts. This is by design a construction boundary today, not an implementation claim (W5). |

**Overall: B− — implemented and oracle-tested construction boundary with
partially verified vendor-fact catalogs; catalog-wide provenance integration,
generated scaffolding, fuzzing, platform qualification and a downstream
consumer are the distance to SOTA.**

## Implemented review actions (2026-11-28)

- Added `CapabilityMaturity` vocabulary (`Draft`, `PlanOnly`, `ProcessLocal`,
  `ControlledIntegration`, `PlatformQualified`) with explicit documentation
  that labels are descriptive and do not perform probing. All 80 proposal
  definitions now report `Draft`; registered recipes still need explicit
  per-contract levels.
- Removed the second supported-contract allowlist; registry admission and
  declaration dispatch now share one registered-contract source, with a
  regression test for dispatch coverage.
- Added a reusable fact-provenance schema and validator. It is not yet wired
  into every catalog row. AMD's 11 source-verified fields are connected to
  their source pages; uncited fields have not been filled by guess.
- `amd_gpu_caprichio::provenance()` validates those 11 reviewed fields against
  exact source URLs and catalog values; it intentionally does not claim a
  complete GPU catalog ledger.
- Confirmed sparse registry request construction through `Request::default()`
  and added a regression check that a selected contract without its typed
  declaration fails closed.
- Added fixed-seed property-style checks for catalog record permutation and
  rejection of seeded contract/version mutations. Fuzzing remains open.
- Added a crate quickstart and corrected the crate-level documentation.

## AMD Radeon source audit (2026-11-28)

The AMD GPU catalog was checked against these official product pages. They
document matrix throughput on RDNA 3 and RDNA 4 cards and the corrected RX
9070 compute-unit count. The Rust `AUDIT_SOURCES` table links the sample pages
for the matrix and CU corrections; this is a reproducible audit slice, not
complete SKU-by-SKU provenance.

| Product | AMD source |
|---|---|
| Radeon RX 7600 | [Product specifications](https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7600.html) |
| Radeon RX 7900 XTX | [Product specifications](https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7900xtx.html) |
| Radeon RX 9060 XT | [Product specifications](https://www.amd.com/en/products/graphics/desktops/radeon/9000-series/amd-radeon-rx-9060xt.html) |
| Radeon RX 9070 | [AMD product support specifications](https://www.amd.com/en/support/downloads/drivers.html/graphics/radeon-rx/radeon-rx-9000-series/amd-radeon-rx-9070.html) |
| Radeon RX 9070 XT | [Product specifications](https://www.amd.com/en/products/graphics/desktops/radeon/9000-series/amd-radeon-rx-9070xt.html) |

## Definition of SOTA for this library

The library is at SOTA when all of the following hold and stay holding:

1. **Provenance as data.** Every fact in every catalog carries a
   machine-readable, dated source reference; canonical IR records the
   as-of date of the fact snapshot. Zero hand-copied numbers without a
   citation.
2. **Generated scaffolding.** A family costs one catalog table plus one
   configuration — declaration/IR/diagnostic/lowering/test scaffolding is
   stamped by macros (house precedent: `accelerator_models!`), and the
   plan runtimes collapse to generic plan types. fract health ≥ 95% with
   zero warning-or-worse modules.
3. **Conformance oracle everywhere.** One cross-caprichio conformance
   suite covers every family in CI; normalize/lower bounds paths are
   fuzzed with clean 24-hour runs; a hand-rolled deterministic property
   generator (no proptest/quickcheck — dependency policy) pins the
   arithmetic contracts.
4. **Fresh catalogs.** Catalog tables live in checked-in data files with a
   schema-checked codegen step; a freshness job diffs vendor-published
   specs against the tables and reports stale facts. Adding a chip is a
   data edit plus one build.
5. **Qualification evidence.** Every contract has an `evidence/` JSON
   record per repo evidence rules, and ignored live-host probe tests
   exist for CUDA, HIP, Level Zero, Metal and Neural Engine hosts; where
   this host has hardware, the probes have run and are recorded.
6. **End-to-end consumption.** At least one Goya compiler/target adapter
   negotiates caprichio contracts in a real application build.

## Gap ledger

Swarm critique of 28 November 2026 (three read-only critics over
core/runtime, hardware, and Apple/platform families) recorded the
following findings; W6 closes the marked ones, the rest roll forward:

| Gap | Wave | Today |
|---|---|---|
| No per-fact source citations; as-of date only in comments | **W6** | `catalog::provenance` schema exists, zero families populated (amd_gpu's partial `AUDIT_SOURCES` slice migrates) |
| `accelerator_model` declaration silently dropped (fail-open) | **W6** | registry_negotiation.rs unexpected-declaration scan skips the field |
| Catalog scaffolding copy-stamped across 18 modules; 14 runtimes duplicate 3 plan shapes | W1 | fract 82% health, 0 critical after `checked_arm!` |
| Conformance oracle covers 18 hardware catalogs only; no fuzzing | **W6** (oracle), W3 (fuzz) | `tests/hardware_catalogs.rs` (3 tests → all families) |
| No benchmarks for 10+ families; Apple/platform families unmeasured | **W6** | `tests/gssh5_benchmark.rs` + BENCHMARKS.md section |
| Unregistered families: `colour_cue` (undeclared), `bluetooth_facade`, `state_persistence` | **W6** (documented-ineligible), W1 (wiring) | explicit ineligible list in the oracle |
| Facility-vocabulary drift (`hexagon_dsp`/`npu_dsp`/`apu_dsp`; kirin typo; garbled NPU messages); recipe stamping divergence in Bluetooth artifacts; canonical-IR key drift (`vram_gib` vs `vram=8gib`); NVIDIA LDS-bound comment vs Pascal's 48 KiB; nvidia Int8-mandate makes GTX rows unlowerable; memory canonical IR omits pointer width | **W6** (memory pointer-width; small typo/label fixes), W1 (schema unification) | per-family vocabularies; spec now fixes resolver behavior over current vocabularies |
| Per-model `accelerator.*` contracts unreachable via registry; Target enums don't map to GSSH platform names; watchOS/visionOS unnamed | **W6** (spec: family-level resolution; mapping table) | per-model IDs stay catalog identities; GSSH/5 eligibility table fixes family→platform |
| Catalog tables are hand-written `rustfmt::skip` Rust arrays | W4 | In-source tables, manually edited |
| No evidence records, no live probes, no downstream consumer | W5 | Unit + factory-compile tests only |

## Waves

### W1 — Fractorisation II: generated scaffolding (GY-CAP-001)

- Introduce a `chip_catalog!` stamping macro (following the existing
  `accelerator_models!` engine) that generates declaration, IR, accessors,
  diagnostics, `normalize`, `lower_checked`, canonical IR and the six
  house tests from a facts table plus a small config (contract ID, target
  enum, host facilities, plan kind).
- Collapse the runtime modules into generic plan types
  (`DelegatePlan`, `LaunchPlan`, `WorkerPlan`) re-exported per family to
  keep generated-factory paths stable.
- Migrate in order: the 5 mobile-SoC neural-accel families, the 2 Apple
  families, the 3 GPU-compute families, the 4 AMD + 3 Intel CPU families.
- **Gates:** fract health ≥ 90% with zero warning-or-worse modules; all
  existing tests pass unchanged (generated code is behavior-identical);
  generated-factory rustc tests still compile against the re-exported
  runtime paths.

### W2 — Provenance as data (GY-CAP-002)

- Add per-family provenance tables (`SOURCES: &[(&str, SourceRef)]`) with
  dated source labels and URLs; canonical IR gains a `facts_as_of=` line.
- The catalog doc comments are generated from, or cross-checked against,
  the provenance tables by a unit test.
- **Gates:** every catalog row resolves to at least one dated source;
  a provenance test fails if any row is uncited; canonical IR of every
  family carries the as-of stamp.

### W3 — Conformance oracle & fuzzing (GY-CAP-003)

- Extend `tests/hardware_catalogs.rs` to every caprichio family
  (process-local runtimes, biometry, payments, Bluetooth, network,
  storage): unique contracts, uniform recipe versions, negotiation
  fail-closed smoke for each.
- Add a hand-rolled deterministic property generator (fixed `u64` seed,
  documented characterization) covering plan arithmetic bounds and
  declaration-to-IR round trips.
- Add cargo-fuzz targets for `normalize` and `lower_checked` entry
  points; run ≥ 24 hours clean on the bounds paths before each release.
- **Gates:** oracle runs in CI; fuzz targets exist and completed a clean
  24-hour run; property tests seeded and documented.

### W4 — Data-driven catalogs & freshness (GY-CAP-004)

- Move facts tables into checked-in data files (house JSON module, no new
  dependencies), schema-checked at build time, with the W1 macro as the
  codegen step.
- Add a freshness job that fetches vendor spec pages for the newest
  generation per family and diffs them against the tables, reporting
  stale facts for human review.
- **Gates:** adding a chip is a data-file edit plus one build; freshness
  job output is recorded; schema rejects uncited or undated facts.

### W5 — Qualification, evidence & consumption (GY-CAP-005)

- Add ignored live-host probe tests (the `browser_contract` pattern) for
  CUDA, HIP, Level Zero, Metal and Neural Engine hosts; each probe
  negotiates a real contract and constructs the real plan type on
  available hardware, asserting nothing about executed work.
- Write `evidence/` JSON records per contract per repo evidence rules,
  starting with the families developed most recently (Apple A/M, AMD GPU,
  Intel GPU).
- Wire one downstream consumer: a compiler/target adapter that negotiates
  caprichio contracts end-to-end in an application build.
- **Gates:** evidence file per contract; probe results recorded for every
  hardware family available on this host; one end-to-end consumer demo.

### W6 — GSSH/5 compliance (GY-CAP-006)

- Author and implement the GSSH/5 candidate profile
  ([docs/gssh/GSSH-5.md](../../docs/gssh/GSSH-5.md), decisions D16/D17):
  capability-backed exception resolution — `@platform` options may name
  registered capability contracts and resolve by registry negotiation,
  closing the D10 evidence gap.
- Deliver the resolver (`gssh5_caprichio`): directive semantics
  (`only-use`/`must-use`/`invade` require negotiation; `fallback(s)`
  authored order; `choice-use` any-of; `cede` never), platform
  eligibility table, refusal codes `GY-E1020`–`GY-E1022`, deterministic
  byte-stable artifacts.
- Drive every family to the D17 compliance bar (registered, fail-closed,
  deterministic, uniformly versioned, provenance, benchmarked), verified
  by the conformance oracle extended to all families and by a recorded
  negotiation benchmark.
- **Gates:** resolver unit + oracle tests green; every family passes the
  D17 bar or is explicitly resolution-ineligible with the reason in code;
  benchmark numbers recorded in BENCHMARKS.md; spec awaits owner approval
  (Candidate status).

## Non-goals

The library remains a typed construction boundary. No wave makes a
caprichio execute GPU work, spawn workers, run inference, drive radios,
or claim scheduling guarantees; constructed plans never become evidence
that silicon ran anything. Platform qualification claims live in
`evidence/`, never in catalog code.
