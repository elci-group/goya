//! A bounded Apple M-series Neural Engine capability.
//!
//! The negotiated artifact is a checked delegate plan and a factory binding
//! to this crate's plan runtime. It does not compile models, claim Neural
//! Engine access, guarantee scheduling, or prove that inference ran. Hosts on
//! Apple M-series hardware report their real Neural Engine facilities through
//! [`RuntimeCapabilities`].

use std::fmt;

pub const CONTRACT: &str = "goya.hardware.neural_accel.apple_m.v1";
pub const RECIPE_VERSION: &str = "0.0.1";
pub const MAX_LAYERS: u32 = crate::apple_m_runtime::MAX_LAYERS;
pub const MAX_BATCH: u32 = crate::apple_m_runtime::MAX_BATCH;
pub const MAX_WEIGHT_BYTES: u64 = crate::apple_m_runtime::MAX_WEIGHT_BYTES;

/// Published accelerator facts for one Apple M-series generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoCFacts {
    /// Generation family: `M1`, `M2`, `M3`, `M4`, `M5` or `M6`.
    pub series: &'static str,
    /// Apple-published CPU configuration label.
    pub cpu: &'static str,
    /// Published GPU label (core counts where Apple published; binned
    /// variants noted).
    pub gpu: &'static str,
    /// Documented Neural Engine label.
    pub neural_engine: &'static str,
    /// Apple-published Neural Engine peak, in TOPS times ten (15.8 TOPS is
    /// stored as `158`). `None` means Apple did not publish a figure; none is
    /// guessed.
    pub ane_tops_tenths: Option<u16>,
    /// Documented FP16 neural acceleration via the Neural Engine.
    pub fp16_accel: bool,
    /// Launch year.
    pub year: u16,
}

/// Catalog order is family-major (M1, M2, M3, M4, M5, M6); family blocks
/// appear in order and never interleave, and within a family the base, Pro,
/// Max and Ultra tiers follow one another. M4 Ultra and M6 Pro/M6 Max are
/// excluded because Apple never shipped them; the catalog never guesses.
/// Facts come from Apple newsroom, Apple tech specs and corroborating public
/// sources as of November 2026. M1 Ultra's published TOPS figure is 22
/// (2x-derived community figures say 32) and only the published 22 is
/// recorded.
#[rustfmt::skip]
pub const GENERATIONS: &[(&str, SoCFacts)] = &[
    // M1 family
    ("M1",       SoCFacts { series: "M1", cpu: "octa-core (4 performance + 4 efficiency)", gpu: "Apple GPU (8-core; 7-core binned)",    neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(110),   fp16_accel: true, year: 2020 }),
    ("M1 Pro",   SoCFacts { series: "M1", cpu: "ten-core (8+2) or eight-core (6+2)",       gpu: "Apple GPU (16-core; 14-core binned)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: None,        fp16_accel: true, year: 2021 }),
    ("M1 Max",   SoCFacts { series: "M1", cpu: "ten-core (8+2)",                           gpu: "Apple GPU (32-core; 24-core binned)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: None,        fp16_accel: true, year: 2021 }),
    ("M1 Ultra", SoCFacts { series: "M1", cpu: "20-core (16+4)",                           gpu: "Apple GPU (64-core; 48-core binned)",  neural_engine: "Neural Engine (32-core)",     ane_tops_tenths: Some(220),   fp16_accel: true, year: 2022 }),
    // M2 family
    ("M2",       SoCFacts { series: "M2", cpu: "octa-core (4+4)",                          gpu: "Apple GPU (10-core; 8-core binned)",   neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(158),   fp16_accel: true, year: 2022 }),
    ("M2 Pro",   SoCFacts { series: "M2", cpu: "10 or 12-core (performance + efficiency)",  gpu: "Apple GPU (19-core; 16-core binned)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(158),   fp16_accel: true, year: 2023 }),
    ("M2 Max",   SoCFacts { series: "M2", cpu: "twelve-core (8+4)",                        gpu: "Apple GPU (38-core; 30-core binned)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(158),   fp16_accel: true, year: 2023 }),
    ("M2 Ultra", SoCFacts { series: "M2", cpu: "24-core (16+8)",                           gpu: "Apple GPU (76-core; 60-core binned)",  neural_engine: "Neural Engine (32-core)",     ane_tops_tenths: Some(316),   fp16_accel: true, year: 2023 }),
    // M3 family
    ("M3",       SoCFacts { series: "M3", cpu: "octa-core (4+4)",                          gpu: "Apple GPU (10-core; 8-core binned)",   neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(180),   fp16_accel: true, year: 2023 }),
    ("M3 Pro",   SoCFacts { series: "M3", cpu: "11 or 12-core (performance + efficiency)", gpu: "Apple GPU (18-core; 14-core binned)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: None,        fp16_accel: true, year: 2023 }),
    ("M3 Max",   SoCFacts { series: "M3", cpu: "14 or 16-core (performance + efficiency)", gpu: "Apple GPU (40-core; 30-core binned)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: None,        fp16_accel: true, year: 2023 }),
    ("M3 Ultra", SoCFacts { series: "M3", cpu: "28 or 32-core (performance + efficiency)", gpu: "Apple GPU (80-core; 60-core binned)",  neural_engine: "Neural Engine (32-core)",     ane_tops_tenths: None,        fp16_accel: true, year: 2025 }),
    // M4 family
    ("M4",       SoCFacts { series: "M4", cpu: "ten-core (4 performance + 6 efficiency)",  gpu: "Apple GPU (10-core; 8-core binned)",   neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(380),   fp16_accel: true, year: 2024 }),
    ("M4 Pro",   SoCFacts { series: "M4", cpu: "12 or 14-core (performance + efficiency)", gpu: "Apple GPU (20-core; 16-core binned)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(380),   fp16_accel: true, year: 2024 }),
    ("M4 Max",   SoCFacts { series: "M4", cpu: "16-core (12+4)",                           gpu: "Apple GPU (40-core; 32-core binned)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(380),   fp16_accel: true, year: 2024 }),
    // M5 family
    ("M5",       SoCFacts { series: "M5", cpu: "ten-core (4 super + 6 efficiency); nine-core binned",     gpu: "Apple GPU (10-core; 8-core binned, Neural Accelerators)",  neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: Some(420),   fp16_accel: true, year: 2025 }),
    ("M5 Pro",   SoCFacts { series: "M5", cpu: "15-core (5 super + 10 performance) or 18-core (6+12)",    gpu: "Apple GPU (20-core; 16-core binned, Neural Accelerators)", neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: None,        fp16_accel: true, year: 2026 }),
    ("M5 Max",   SoCFacts { series: "M5", cpu: "18-core (6 super + 12 performance)",                      gpu: "Apple GPU (40-core; 32-core binned, Neural Accelerators)", neural_engine: "Neural Engine (16-core)",     ane_tops_tenths: None,        fp16_accel: true, year: 2026 }),
    ("M5 Ultra", SoCFacts { series: "M5", cpu: "30-core (10 super + 20 performance) or 36-core (12+24)",  gpu: "Apple GPU (80-core; 64-core binned, Neural Accelerators)", neural_engine: "Neural Engine (32-core)",     ane_tops_tenths: Some(840),   fp16_accel: true, year: 2026 }),
    // M6 family
    ("M6",       SoCFacts { series: "M6", cpu: "twelve-core (2 super + 4 performance + 6 efficiency); ten-core binned",   gpu: "Apple GPU (12-core; 10-core binned, Neural Accelerators)", neural_engine: "Neural Engine (dual 16-core)", ane_tops_tenths: None,       fp16_accel: true, year: 2026 }),
];

/// Per-chip lookup. Unknown chips return None; the catalog never guesses.
pub fn facts_for(chip: &str) -> Option<&'static SoCFacts> {
    GENERATIONS
        .iter()
        .find(|(name, _)| *name == chip)
        .map(|(_, facts)| facts)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// Apple M-series hardware (Mac, iPad Pro, Apple Vision Pro).
    AppleM,
    CrossPlatform,
    Browser,
    Node,
}

/// Explicitly reported host facilities required by this lowering. The default
/// is deliberately unsupported until capabilities are supplied.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RuntimeCapabilities {
    /// Host reports a Neural Engine is present and addressable.
    pub neural_engine: bool,
    /// Host provides a neural delegate (Core ML/espresso style).
    pub neural_delegate: bool,
    /// The model graph is FP16 quantized.
    pub fp16_model: bool,
    pub utf8_strings: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppleMDeclaration {
    /// Exact chip name from the catalog; unknown names never normalize.
    pub chip: String,
    /// Layers in the planned graph, from one through `MAX_LAYERS`.
    pub layers: u32,
    /// Batch size, from one through `MAX_BATCH`.
    pub batch: u32,
    /// Bound on any single weight blob, from one through `MAX_WEIGHT_BYTES`.
    pub max_weight_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppleMIr {
    chip: String,
    layers: u32,
    batch: u32,
    max_weight_bytes: u64,
    facts: &'static SoCFacts,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppleMDiagnostic {
    BadChip,
    LayersZero,
    LayersTooLarge,
    BatchZero,
    BatchTooLarge,
    WeightBytesZero,
    WeightBytesTooLarge,
    ExecutionsOverflow,
    UnsupportedTarget,
    UnsupportedAccelerator,
    MissingNeuralEngine,
    MissingNeuralDelegate,
    MissingFp16Model,
    MissingUtf8Strings,
}

impl fmt::Display for AppleMDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadChip => "chip is not in the Apple M-series catalog",
            Self::LayersZero => "layer count must be positive",
            Self::LayersTooLarge => "layer count exceeds the supported bound",
            Self::BatchZero => "batch size must be positive",
            Self::BatchTooLarge => "batch size exceeds the supported bound",
            Self::WeightBytesZero => "weight bound must be positive",
            Self::WeightBytesTooLarge => "weight bound exceeds the supported bound",
            Self::ExecutionsOverflow => "total executions do not fit the supported bound",
            Self::UnsupportedTarget => {
                "Apple M-series accelerator supports only Apple M-series targets"
            }
            Self::UnsupportedAccelerator => "chip has no documented Neural Engine",
            Self::MissingNeuralEngine => "target runtime must report a Neural Engine",
            Self::MissingNeuralDelegate => "target runtime must provide a neural delegate",
            Self::MissingFp16Model => "model graph must be FP16 quantized for delegation",
            Self::MissingUtf8Strings => "target runtime must report UTF-8 string support",
        })
    }
}

impl std::error::Error for AppleMDiagnostic {}

/// Negotiated accelerator design and source text. The artifact is a plan and
/// a factory definition; successful construction is not proof that a Neural
/// Engine ran inference.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppleMArtifact {
    pub contract: &'static str,
    pub recipe_version: &'static str,
    pub canonical_ir: String,
    pub source: String,
}

impl AppleMDeclaration {
    pub fn normalize(self) -> Result<AppleMIr, AppleMDiagnostic> {
        let facts = facts_for(&self.chip).ok_or(AppleMDiagnostic::BadChip)?;
        let plan = crate::apple_m_runtime::AneDelegatePlan::new(
            self.layers,
            self.batch,
            self.max_weight_bytes,
        )
        .map_err(|error| match error {
            crate::apple_m_runtime::AneError::ZeroLayers => AppleMDiagnostic::LayersZero,
            crate::apple_m_runtime::AneError::LayersTooLarge => AppleMDiagnostic::LayersTooLarge,
            crate::apple_m_runtime::AneError::ZeroBatch => AppleMDiagnostic::BatchZero,
            crate::apple_m_runtime::AneError::BatchTooLarge => AppleMDiagnostic::BatchTooLarge,
            crate::apple_m_runtime::AneError::ZeroWeightBytes => AppleMDiagnostic::WeightBytesZero,
            crate::apple_m_runtime::AneError::WeightBytesTooLarge => {
                AppleMDiagnostic::WeightBytesTooLarge
            }
            crate::apple_m_runtime::AneError::LayerBatchOverflow => {
                AppleMDiagnostic::ExecutionsOverflow
            }
        })?;
        debug_assert_eq!(plan.layers(), self.layers);
        debug_assert_eq!(plan.batch(), self.batch);
        debug_assert_eq!(plan.max_weight_bytes(), self.max_weight_bytes);
        Ok(AppleMIr {
            chip: self.chip,
            layers: self.layers,
            batch: self.batch,
            max_weight_bytes: self.max_weight_bytes,
            facts,
        })
    }
}

impl AppleMIr {
    pub fn chip(&self) -> &str {
        &self.chip
    }

    pub fn layers(&self) -> u32 {
        self.layers
    }

    pub fn batch(&self) -> u32 {
        self.batch
    }

    pub fn max_weight_bytes(&self) -> u64 {
        self.max_weight_bytes
    }

    pub fn total_executions(&self) -> u64 {
        u64::from(self.layers) * u64::from(self.batch)
    }

    pub fn facts(&self) -> &'static SoCFacts {
        self.facts
    }

    fn canonical(&self) -> String {
        let tops = self
            .facts
            .ane_tops_tenths
            .map(|tenths| format!("{}.{}", tenths / 10, tenths % 10))
            .unwrap_or_else(|| "unpublished".to_string());
        format!(
            "contract={CONTRACT}\nrecipe_version={RECIPE_VERSION}\ntarget=apple_m\nchip={}\ncpu={}\ngpu={}\nneural_engine={}\nane_tops={tops}\nfp16_accel={}\nyear={}\nlayers={}\nbatch={}\ntotal_executions={}\nmax_weight_bytes={}\nexecution=none_attempted\n",
            self.chip,
            self.facts.cpu,
            self.facts.gpu,
            self.facts.neural_engine,
            self.facts.fp16_accel,
            self.facts.year,
            self.layers,
            self.batch,
            self.total_executions(),
            self.max_weight_bytes,
        )
    }

    pub fn lower_checked(
        &self,
        target: Target,
        capabilities: RuntimeCapabilities,
    ) -> Result<AppleMArtifact, AppleMDiagnostic> {
        if target != Target::AppleM {
            return Err(AppleMDiagnostic::UnsupportedTarget);
        }
        if !capabilities.neural_engine {
            return Err(AppleMDiagnostic::MissingNeuralEngine);
        }
        if !capabilities.neural_delegate {
            return Err(AppleMDiagnostic::MissingNeuralDelegate);
        }
        if !capabilities.utf8_strings {
            return Err(AppleMDiagnostic::MissingUtf8Strings);
        }
        if capabilities.fp16_model && self.facts.neural_engine == "none" {
            return Err(AppleMDiagnostic::UnsupportedAccelerator);
        }
        if !capabilities.fp16_model {
            return Err(AppleMDiagnostic::MissingFp16Model);
        }
        Ok(AppleMArtifact {
            contract: CONTRACT,
            recipe_version: RECIPE_VERSION,
            canonical_ir: self.canonical(),
            source: format!(
                "// {CONTRACT}; recipe={RECIPE_VERSION}; Apple M-series accelerator, no inference is attempted.\npub fn make_delegate_plan() -> Result<crate::apple_m_runtime::AneDelegatePlan, crate::apple_m_runtime::AneError> {{\n    crate::apple_m_runtime::AneDelegatePlan::new({}u32, {}u32, {}u64)\n}}\n",
                self.layers, self.batch, self.max_weight_bytes,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPABILITIES: RuntimeCapabilities = RuntimeCapabilities {
        neural_engine: true,
        neural_delegate: true,
        fp16_model: true,
        utf8_strings: true,
    };

    fn declaration(chip: &str, layers: u32, batch: u32) -> AppleMDeclaration {
        AppleMDeclaration {
            chip: chip.to_string(),
            layers,
            batch,
            max_weight_bytes: 4096,
        }
    }

    fn first_generation() -> &'static str {
        // Tests lower plans, so start from the head of the catalog; every
        // catalog chip documents a Neural Engine.
        GENERATIONS[0].0
    }

    #[test]
    fn catalog_entries_have_consistent_facts() {
        assert!(!GENERATIONS.is_empty(), "catalog must not be empty");
        let mut seen = std::collections::BTreeSet::new();
        for (name, facts) in GENERATIONS {
            assert!(seen.insert(*name), "duplicate chip {name}");
            assert!(matches!(
                facts.series,
                "M1" | "M2" | "M3" | "M4" | "M5" | "M6"
            ));
            assert!(
                facts.neural_engine.starts_with("Neural Engine"),
                "unexpected Neural Engine label {}",
                facts.neural_engine
            );
            assert!(
                facts.fp16_accel,
                "every catalog chip documents FP16 acceleration"
            );
            assert!((2020..=2030).contains(&facts.year));
        }
        // Series blocks appear in M1, M2, M3, M4, M5, M6 order and never
        // interleave.
        let series_order: Vec<&str> = GENERATIONS.iter().map(|(_, f)| f.series).collect();
        let mut compact: Vec<&str> = series_order.clone();
        compact.dedup();
        assert_eq!(compact, vec!["M1", "M2", "M3", "M4", "M5", "M6"]);
        // Published TOPS figures, when present, are positive tenths.
        for (_, facts) in GENERATIONS {
            if let Some(tenths) = facts.ane_tops_tenths {
                assert!(tenths > 0, "published TOPS must be positive");
            }
        }
    }

    #[test]
    fn declaration_normalizes_and_lowers_deterministically() {
        let chip = first_generation();
        let ir = declaration(chip, 32, 8).normalize().unwrap();
        assert_eq!(ir.layers(), 32);
        assert_eq!(ir.batch(), 8);
        assert_eq!(ir.total_executions(), 256);
        let first = ir.lower_checked(Target::AppleM, CAPABILITIES).unwrap();
        let second = ir.lower_checked(Target::AppleM, CAPABILITIES).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.contract, CONTRACT);
        assert!(first.canonical_ir.contains("target=apple_m\n"));
        assert!(first.canonical_ir.contains("layers=32\n"));
        assert!(first.canonical_ir.contains("total_executions=256\n"));
        assert!(first.canonical_ir.contains("execution=none_attempted\n"));
        assert!(first
            .source
            .contains("AneDelegatePlan::new(32u32, 8u32, 4096u64)"));
    }

    #[test]
    fn rejects_unknown_generations_and_bad_bounds() {
        assert_eq!(
            declaration("M7", 32, 8).normalize(),
            Err(AppleMDiagnostic::BadChip)
        );
        let chip = first_generation();
        assert_eq!(
            declaration(chip, 0, 8).normalize(),
            Err(AppleMDiagnostic::LayersZero)
        );
        assert_eq!(
            declaration(chip, MAX_LAYERS + 1, 8).normalize(),
            Err(AppleMDiagnostic::LayersTooLarge)
        );
        assert_eq!(
            declaration(chip, 32, 0).normalize(),
            Err(AppleMDiagnostic::BatchZero)
        );
        assert_eq!(
            declaration(chip, 32, MAX_BATCH + 1).normalize(),
            Err(AppleMDiagnostic::BatchTooLarge)
        );
        let mut zero_weight = declaration(chip, 32, 8);
        zero_weight.max_weight_bytes = 0;
        assert_eq!(
            zero_weight.normalize(),
            Err(AppleMDiagnostic::WeightBytesZero)
        );
        let mut huge_weight = declaration(chip, 32, 8);
        huge_weight.max_weight_bytes = MAX_WEIGHT_BYTES + 1;
        assert_eq!(
            huge_weight.normalize(),
            Err(AppleMDiagnostic::WeightBytesTooLarge)
        );
        assert!(declaration(chip, MAX_LAYERS, MAX_BATCH).normalize().is_ok());
    }

    #[test]
    fn negotiation_rejects_other_targets_and_missing_facilities() {
        let chip = first_generation();
        let ir = declaration(chip, 32, 8).normalize().unwrap();
        for target in [Target::CrossPlatform, Target::Browser, Target::Node] {
            assert_eq!(
                ir.lower_checked(target, CAPABILITIES),
                Err(AppleMDiagnostic::UnsupportedTarget)
            );
        }
        // UnsupportedAccelerator is defensive only: every catalog chip
        // documents a Neural Engine, so the fp16_model-true-but-no-NE case is
        // not exercised by this catalog.
        for (missing, expected) in [
            (
                RuntimeCapabilities {
                    neural_engine: false,
                    ..CAPABILITIES
                },
                AppleMDiagnostic::MissingNeuralEngine,
            ),
            (
                RuntimeCapabilities {
                    neural_delegate: false,
                    ..CAPABILITIES
                },
                AppleMDiagnostic::MissingNeuralDelegate,
            ),
            (
                RuntimeCapabilities {
                    fp16_model: false,
                    ..CAPABILITIES
                },
                AppleMDiagnostic::MissingFp16Model,
            ),
            (
                RuntimeCapabilities {
                    utf8_strings: false,
                    ..CAPABILITIES
                },
                AppleMDiagnostic::MissingUtf8Strings,
            ),
        ] {
            assert_eq!(ir.lower_checked(Target::AppleM, missing), Err(expected));
        }
    }

    #[test]
    fn every_generation_lowers() {
        let mut lowered = 0;
        for (name, _) in GENERATIONS {
            let ir = declaration(name, 4, 2).normalize().unwrap();
            ir.lower_checked(Target::AppleM, CAPABILITIES).unwrap();
            lowered += 1;
        }
        assert_eq!(lowered, GENERATIONS.len());
    }

    #[test]
    fn generated_factory_compiles_and_runs_against_apple_m_runtime() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        use std::time::{SystemTime, UNIX_EPOCH};

        let chip = first_generation();
        let artifact = declaration(chip, 128, 3)
            .normalize()
            .unwrap()
            .lower_checked(Target::AppleM, CAPABILITIES)
            .unwrap();
        let runtime_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/apple_m_runtime.rs");
        assert!(runtime_path.is_file());
        let harness = format!(
            "#[path = {runtime_path:?}]\nmod apple_m_runtime;\n{}\nfn main() {{\n    let plan = make_delegate_plan().expect(\"factory should construct plan\");\n    assert_eq!(plan.layers(), 128);\n    assert_eq!(plan.batch(), 3);\n    assert_eq!(plan.total_executions(), 384);\n    assert_eq!(plan.max_weight_bytes(), 4096);\n}}\n",
            artifact.source
        );
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let output_path = std::env::temp_dir().join(format!(
            "goya-generated-apple-m-factory-{}-{nonce}",
            std::process::id()
        ));
        let mut rustc = Command::new("rustc")
            .args(["--edition=2021", "-o"])
            .arg(&output_path)
            .arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("rustc must be available to compile generated source");
        rustc
            .stdin
            .take()
            .expect("rustc stdin")
            .write_all(harness.as_bytes())
            .expect("write generated factory harness");
        let compile = rustc.wait_with_output().expect("wait for rustc");
        assert!(
            compile.status.success(),
            "generated factory failed to compile:\n{}",
            String::from_utf8_lossy(&compile.stderr)
        );
        let execution = Command::new(&output_path)
            .output()
            .expect("run generated delegate factory");
        let _ = std::fs::remove_file(&output_path);
        assert!(
            execution.status.success(),
            "generated factory failed at runtime:\n{}",
            String::from_utf8_lossy(&compile.stderr)
        );
    }
}

/// Dated provenance for the resolution-relevant facts of this catalog
/// (D19 bar 5). `SourceVerified` rows were checked against the cited
/// source in this repository's November 2026 review; `SourceRecorded`
/// rows cite the source they came from without an individual re-review.
pub fn provenance() -> crate::catalog::provenance::CatalogProvenance {
    use crate::catalog::provenance::{CatalogProvenance, ProvenanceRecord, QualificationStatus};

    const FAMILY: &str = "apple_m";
    const RETRIEVED_ON: &str = "2026-11-28";
    // Apple's M-series tech-specs pages are the primary reference for the
    // SourceRecorded rows.
    const FAMILY_URL: &str = "https://support.apple.com/en-us/121553";
    // (row, fact, source) triples re-checked against their source in the
    // November 2026 review. The M6 None row documents Apple's published
    // absence of a TOPS figure for the dual-16-core Neural Engine.
    const VERIFIED: &[(&str, &str, &str)] = &[
        (
            "M1 Ultra",
            "ane_tops",
            "https://en.wikipedia.org/wiki/Apple_M1",
        ),
        ("M5", "ane_tops", "https://en.wikipedia.org/wiki/Apple_M5"),
        (
            "M5 Ultra",
            "ane_tops",
            "https://en.wikipedia.org/wiki/Apple_M5",
        ),
        ("M6", "ane_tops", "https://en.wikipedia.org/wiki/Apple_M6"),
        (
            "M6",
            "neural_engine",
            "https://en.wikipedia.org/wiki/Apple_M6",
        ),
    ];
    const FACTS_PER_ROW: usize = 4;

    let rec = |subject_id: String, fact: &str, url: &str, status: QualificationStatus| {
        let verified_on = if status == QualificationStatus::SourceVerified {
            Some(RETRIEVED_ON.to_string())
        } else {
            None
        };
        ProvenanceRecord {
            subject_id,
            fact: fact.to_string(),
            source_url: url.to_string(),
            retrieved_on: RETRIEVED_ON.to_string(),
            verified_on,
            qualification: status,
        }
    };

    let mut records = Vec::with_capacity(GENERATIONS.len() * FACTS_PER_ROW);
    for (name, _) in GENERATIONS {
        let subject = format!("{FAMILY}/{name}");
        for fact in ["neural_engine", "ane_tops", "cpu", "gpu"] {
            let verified = VERIFIED
                .iter()
                .find(|(row, fact_name, _)| *row == *name && *fact_name == fact);
            match verified {
                Some((_, _, url)) => records.push(rec(
                    subject.clone(),
                    fact,
                    url,
                    QualificationStatus::SourceVerified,
                )),
                None => records.push(rec(
                    subject.clone(),
                    fact,
                    FAMILY_URL,
                    QualificationStatus::SourceRecorded,
                )),
            }
        }
    }
    CatalogProvenance { records }
}

#[cfg(test)]
mod provenance_tests {
    use super::*;

    #[test]
    fn provenance_covers_every_row_and_validates() {
        let catalog = provenance();
        catalog
            .validate()
            .expect("provenance catalog must validate");
        let facts_per_row = 4;
        assert_eq!(
            catalog.records.len(),
            GENERATIONS.len() * facts_per_row,
            "exactly one record per fact per catalog generation"
        );
        for (name, _) in GENERATIONS {
            let subject = format!("apple_m/{name}");
            let count = catalog
                .records
                .iter()
                .filter(|record| record.subject_id == subject)
                .count();
            assert_eq!(count, facts_per_row, "provenance facts for {name}");
        }
        // M1 Ultra records the Apple-published 22 TOPS figure; the November
        // 2026 review re-checked it against the M1 reference.
        let m1_ultra_tops = catalog
            .records
            .iter()
            .find(|record| record.subject_id == "apple_m/M1 Ultra" && record.fact == "ane_tops")
            .expect("M1 Ultra TOPS provenance must exist");
        assert_eq!(
            m1_ultra_tops.qualification,
            crate::catalog::provenance::QualificationStatus::SourceVerified
        );
        assert_eq!(m1_ultra_tops.verified_on.as_deref(), Some("2026-11-28"));
        assert_eq!(
            m1_ultra_tops.source_url,
            "https://en.wikipedia.org/wiki/Apple_M1"
        );
    }
}
