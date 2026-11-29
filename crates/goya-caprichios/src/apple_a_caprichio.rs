//! A bounded Apple A-series Neural Engine capability.
//!
//! The negotiated artifact is a checked delegate plan and a factory binding
//! to this crate's plan runtime. It does not compile models, claim Neural
//! Engine access, guarantee scheduling, or prove that inference ran. Hosts on
//! Apple A-series hardware report their real Neural Engine facilities through
//! [`RuntimeCapabilities`].

use std::fmt;

pub const CONTRACT: &str = "goya.hardware.neural_accel.apple_a.v1";
pub const RECIPE_VERSION: &str = "0.0.1";
pub const MAX_LAYERS: u32 = crate::apple_a_runtime::MAX_LAYERS;
pub const MAX_BATCH: u32 = crate::apple_a_runtime::MAX_BATCH;
pub const MAX_WEIGHT_BYTES: u64 = crate::apple_a_runtime::MAX_WEIGHT_BYTES;

/// Published accelerator facts for one Apple A-series SoC generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SoCFacts {
    /// Generation family tag: `A` for plain parts, `X` for X/Z variants,
    /// `Pro` for A17 Pro/A18 Pro/A19 Pro/A20 Pro.
    pub series: &'static str,
    /// Apple-published CPU configuration label.
    pub cpu: &'static str,
    /// Published GPU label (vendor plus core count where Apple published).
    pub gpu: &'static str,
    /// Documented Neural Engine label, or `none`.
    pub neural_engine: &'static str,
    /// Apple-published Neural Engine peak, in TOPS times ten (5 TOPS is
    /// stored as `Some(50)`). `None` means Apple did not publish a figure;
    /// none is guessed.
    pub ane_tops_tenths: Option<u16>,
    /// Documented FP16 neural acceleration via the Neural Engine.
    pub fp16_accel: bool,
    /// Launch year.
    pub year: u16,
}

/// Catalog order is release order; the A12Z Bionic deliberately sits between
/// the A13 and the A14 because it launched in 2020 as an A12-family part.
/// Facts come from Apple newsroom, Apple tech specs and corroborating public
/// sources as of November 2026; figures Apple never published are `None`,
/// never guessed. A18 and A18 Pro reuse the A17 Pro's Neural Engine, but
/// Apple's iPhone 16 launch releases and tech-specs pages publish no TOPS
/// figure for either chip, so their `ane_tops_tenths` stay `None` where
/// third-party write-ups repeat the A17 Pro figure.
#[rustfmt::skip]
pub const GENERATIONS: &[(&str, SoCFacts)] = &[
    ("A4",              SoCFacts { series: "A",   cpu: "single-core",                       gpu: "PowerVR SGX535",                     neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2010 }),
    ("A5",              SoCFacts { series: "A",   cpu: "dual-core",                         gpu: "PowerVR SGX543MP2",                  neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2011 }),
    ("A5X",             SoCFacts { series: "X",   cpu: "dual-core",                         gpu: "PowerVR SGX543MP4",                  neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2012 }),
    ("A6",              SoCFacts { series: "A",   cpu: "dual-core",                         gpu: "PowerVR SGX543MP3",                  neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2012 }),
    ("A6X",             SoCFacts { series: "X",   cpu: "dual-core",                         gpu: "PowerVR SGX543MP4",                  neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2012 }),
    ("A7",              SoCFacts { series: "A",   cpu: "dual-core (64-bit)",                gpu: "PowerVR G6430",                      neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2013 }),
    ("A8",              SoCFacts { series: "A",   cpu: "dual-core",                         gpu: "PowerVR GX6450",                     neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2014 }),
    ("A8X",             SoCFacts { series: "X",   cpu: "triple-core",                       gpu: "PowerVR GX6850",                     neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2014 }),
    ("A9",              SoCFacts { series: "A",   cpu: "dual-core",                         gpu: "PowerVR GT7600",                     neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2015 }),
    ("A9X",             SoCFacts { series: "X",   cpu: "dual-core",                         gpu: "PowerVR GX6800",                     neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2015 }),
    ("A10 Fusion",      SoCFacts { series: "A",   cpu: "quad-core (2+2)",                   gpu: "PowerVR GT7600 (6-core)",            neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2016 }),
    ("A10X Fusion",     SoCFacts { series: "X",   cpu: "six-core (3+3)",                    gpu: "PowerVR (12-core)",                  neural_engine: "none",                       ane_tops_tenths: None,      fp16_accel: false, year: 2017 }),
    ("A11 Bionic",      SoCFacts { series: "A",   cpu: "six-core (2+4)",                    gpu: "Apple GPU (3-core)",                 neural_engine: "Neural Engine",              ane_tops_tenths: Some(6),   fp16_accel: true,  year: 2017 }),
    ("A12 Bionic",      SoCFacts { series: "A",   cpu: "six-core (2+4)",                    gpu: "Apple GPU (4-core)",                 neural_engine: "Neural Engine (8-core)",     ane_tops_tenths: Some(50),  fp16_accel: true,  year: 2018 }),
    ("A12X Bionic",     SoCFacts { series: "X",   cpu: "eight-core (4+4)",                  gpu: "Apple GPU (7-core)",                 neural_engine: "Neural Engine (8-core)",     ane_tops_tenths: None,      fp16_accel: true,  year: 2018 }),
    ("A13 Bionic",      SoCFacts { series: "A",   cpu: "six-core (2+4)",                    gpu: "Apple GPU (4-core)",                 neural_engine: "Neural Engine (8-core)",     ane_tops_tenths: None,      fp16_accel: true,  year: 2019 }),
    ("A12Z Bionic",     SoCFacts { series: "X",   cpu: "eight-core (4+4)",                  gpu: "Apple GPU (8-core)",                 neural_engine: "Neural Engine (8-core)",     ane_tops_tenths: None,      fp16_accel: true,  year: 2020 }),
    ("A14 Bionic",      SoCFacts { series: "A",   cpu: "six-core (2+4)",                    gpu: "Apple GPU (4-core)",                 neural_engine: "Neural Engine (16-core)",    ane_tops_tenths: Some(110), fp16_accel: true,  year: 2020 }),
    ("A15 Bionic",      SoCFacts { series: "A",   cpu: "six-core (2+4)",                    gpu: "Apple GPU (5-core; 4-core in non-Pro)", neural_engine: "Neural Engine (16-core)", ane_tops_tenths: Some(158), fp16_accel: true,  year: 2021 }),
    ("A16 Bionic",      SoCFacts { series: "A",   cpu: "six-core (2+4)",                    gpu: "Apple GPU (5-core)",                 neural_engine: "Neural Engine (16-core)",    ane_tops_tenths: Some(170), fp16_accel: true,  year: 2022 }),
    ("A17 Pro",         SoCFacts { series: "Pro", cpu: "six-core (2+4)",                    gpu: "Apple GPU (6-core)",                 neural_engine: "Neural Engine (16-core)",    ane_tops_tenths: Some(350), fp16_accel: true,  year: 2023 }),
    ("A18",             SoCFacts { series: "A",   cpu: "six-core (2+4)",                    gpu: "Apple GPU (5-core)",                 neural_engine: "Neural Engine (16-core)",    ane_tops_tenths: None,      fp16_accel: true,  year: 2024 }),
    ("A18 Pro",         SoCFacts { series: "Pro", cpu: "six-core (2+4)",                    gpu: "Apple GPU (6-core)",                 neural_engine: "Neural Engine (16-core)",    ane_tops_tenths: None,      fp16_accel: true,  year: 2024 }),
    ("A19",             SoCFacts { series: "A",   cpu: "six-core (2+4)",                    gpu: "Apple GPU (5-core)",                 neural_engine: "Neural Engine (16-core)",    ane_tops_tenths: Some(350), fp16_accel: true,  year: 2025 }),
    ("A19 Pro",         SoCFacts { series: "Pro", cpu: "six-core (2+4)",                    gpu: "Apple GPU (6-core, Neural Accelerators)", neural_engine: "Neural Engine (16-core)", ane_tops_tenths: Some(350), fp16_accel: true, year: 2025 }),
    ("A20 Pro",         SoCFacts { series: "Pro", cpu: "six-core (2 super + 4 efficiency)", gpu: "Apple GPU (7-core, Neural Accelerators)", neural_engine: "Neural Engine (dual 16-core)", ane_tops_tenths: None, fp16_accel: true,  year: 2026 }),
];

/// Per-generation lookup. Unknown generations return None; the catalog never
/// guesses.
pub fn facts_for(chip: &str) -> Option<&'static SoCFacts> {
    GENERATIONS
        .iter()
        .find(|(name, _)| *name == chip)
        .map(|(_, facts)| facts)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// Apple A-series hardware (iPhone, iPad).
    AppleA,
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
pub struct AppleADeclaration {
    /// Exact generation name from the catalog; unknown names never normalize.
    pub chip: String,
    /// Layers in the planned graph, from one through `MAX_LAYERS`.
    pub layers: u32,
    /// Batch size, from one through `MAX_BATCH`.
    pub batch: u32,
    /// Bound on any single weight blob, from one through `MAX_WEIGHT_BYTES`.
    pub max_weight_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppleAIr {
    chip: String,
    layers: u32,
    batch: u32,
    max_weight_bytes: u64,
    facts: &'static SoCFacts,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppleADiagnostic {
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

impl fmt::Display for AppleADiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadChip => "chip is not in the Apple A-series catalog",
            Self::LayersZero => "layer count must be positive",
            Self::LayersTooLarge => "layer count exceeds the supported bound",
            Self::BatchZero => "batch size must be positive",
            Self::BatchTooLarge => "batch size exceeds the supported bound",
            Self::WeightBytesZero => "weight bound must be positive",
            Self::WeightBytesTooLarge => "weight bound exceeds the supported bound",
            Self::ExecutionsOverflow => "total executions do not fit the supported bound",
            Self::UnsupportedTarget => {
                "Apple A-series accelerator supports only Apple A-series targets"
            }
            Self::UnsupportedAccelerator => "chip has no documented Neural Engine",
            Self::MissingNeuralEngine => "target runtime must report a Neural Engine",
            Self::MissingNeuralDelegate => "target runtime must provide a neural delegate",
            Self::MissingFp16Model => "model graph must be FP16 quantized for delegation",
            Self::MissingUtf8Strings => "target runtime must report UTF-8 string support",
        })
    }
}

impl std::error::Error for AppleADiagnostic {}

/// Negotiated accelerator design and source text. The artifact is a plan and
/// a factory definition; successful construction is not proof that a Neural
/// Engine ran inference.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppleAArtifact {
    pub contract: &'static str,
    pub recipe_version: &'static str,
    pub canonical_ir: String,
    pub source: String,
}

impl AppleADeclaration {
    pub fn normalize(self) -> Result<AppleAIr, AppleADiagnostic> {
        let facts = facts_for(&self.chip).ok_or(AppleADiagnostic::BadChip)?;
        let plan = crate::apple_a_runtime::AneDelegatePlan::new(
            self.layers,
            self.batch,
            self.max_weight_bytes,
        )
        .map_err(|error| match error {
            crate::apple_a_runtime::AneError::ZeroLayers => AppleADiagnostic::LayersZero,
            crate::apple_a_runtime::AneError::LayersTooLarge => AppleADiagnostic::LayersTooLarge,
            crate::apple_a_runtime::AneError::ZeroBatch => AppleADiagnostic::BatchZero,
            crate::apple_a_runtime::AneError::BatchTooLarge => AppleADiagnostic::BatchTooLarge,
            crate::apple_a_runtime::AneError::ZeroWeightBytes => AppleADiagnostic::WeightBytesZero,
            crate::apple_a_runtime::AneError::WeightBytesTooLarge => {
                AppleADiagnostic::WeightBytesTooLarge
            }
            crate::apple_a_runtime::AneError::LayerBatchOverflow => {
                AppleADiagnostic::ExecutionsOverflow
            }
        })?;
        debug_assert_eq!(plan.layers(), self.layers);
        debug_assert_eq!(plan.batch(), self.batch);
        debug_assert_eq!(plan.max_weight_bytes(), self.max_weight_bytes);
        Ok(AppleAIr {
            chip: self.chip,
            layers: self.layers,
            batch: self.batch,
            max_weight_bytes: self.max_weight_bytes,
            facts,
        })
    }
}

impl AppleAIr {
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
            "contract={CONTRACT}\nrecipe_version={RECIPE_VERSION}\ntarget=apple_a\nchip={}\ncpu={}\ngpu={}\nneural_engine={}\nane_tops={tops}\nfp16_accel={}\nyear={}\nlayers={}\nbatch={}\ntotal_executions={}\nmax_weight_bytes={}\nexecution=none_attempted\n",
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
    ) -> Result<AppleAArtifact, AppleADiagnostic> {
        if target != Target::AppleA {
            return Err(AppleADiagnostic::UnsupportedTarget);
        }
        if !capabilities.neural_engine {
            return Err(AppleADiagnostic::MissingNeuralEngine);
        }
        if !capabilities.neural_delegate {
            return Err(AppleADiagnostic::MissingNeuralDelegate);
        }
        if !capabilities.utf8_strings {
            return Err(AppleADiagnostic::MissingUtf8Strings);
        }
        if capabilities.fp16_model && self.facts.neural_engine == "none" {
            return Err(AppleADiagnostic::UnsupportedAccelerator);
        }
        if !capabilities.fp16_model {
            return Err(AppleADiagnostic::MissingFp16Model);
        }
        Ok(AppleAArtifact {
            contract: CONTRACT,
            recipe_version: RECIPE_VERSION,
            canonical_ir: self.canonical(),
            source: format!(
                "// {CONTRACT}; recipe={RECIPE_VERSION}; Apple A-series accelerator, no inference is attempted.\npub fn make_delegate_plan() -> Result<crate::apple_a_runtime::AneDelegatePlan, crate::apple_a_runtime::AneError> {{\n    crate::apple_a_runtime::AneDelegatePlan::new({}u32, {}u32, {}u64)\n}}\n",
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

    fn declaration(chip: &str, layers: u32, batch: u32) -> AppleADeclaration {
        AppleADeclaration {
            chip: chip.to_string(),
            layers,
            batch,
            max_weight_bytes: 4096,
        }
    }

    fn first_generation() -> &'static str {
        // Tests lower plans, so start from the first generation with a
        // Neural Engine and documented FP16 acceleration.
        GENERATIONS
            .iter()
            .find(|(_, facts)| facts.neural_engine != "none" && facts.fp16_accel)
            .map(|(name, _)| *name)
            .expect("catalog must contain a Neural Engine generation")
    }

    #[test]
    fn catalog_entries_have_consistent_facts() {
        assert!(!GENERATIONS.is_empty(), "catalog must not be empty");
        let mut seen = std::collections::BTreeSet::new();
        for (name, facts) in GENERATIONS {
            assert!(seen.insert(*name), "duplicate generation {name}");
            assert!(matches!(facts.series, "A" | "X" | "Pro"));
            assert!(
                facts.neural_engine == "none" || facts.neural_engine.starts_with("Neural Engine"),
                "unexpected Neural Engine label {}",
                facts.neural_engine
            );
            if facts.neural_engine == "none" {
                assert!(!facts.fp16_accel);
            }
            assert!((2010..=2030).contains(&facts.year));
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
        let first = ir.lower_checked(Target::AppleA, CAPABILITIES).unwrap();
        let second = ir.lower_checked(Target::AppleA, CAPABILITIES).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.contract, CONTRACT);
        assert!(first.canonical_ir.contains("target=apple_a\n"));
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
            declaration("Apple S1", 32, 8).normalize(),
            Err(AppleADiagnostic::BadChip)
        );
        let chip = first_generation();
        assert_eq!(
            declaration(chip, 0, 8).normalize(),
            Err(AppleADiagnostic::LayersZero)
        );
        assert_eq!(
            declaration(chip, MAX_LAYERS + 1, 8).normalize(),
            Err(AppleADiagnostic::LayersTooLarge)
        );
        assert_eq!(
            declaration(chip, 32, 0).normalize(),
            Err(AppleADiagnostic::BatchZero)
        );
        assert_eq!(
            declaration(chip, 32, MAX_BATCH + 1).normalize(),
            Err(AppleADiagnostic::BatchTooLarge)
        );
        let mut zero_weight = declaration(chip, 32, 8);
        zero_weight.max_weight_bytes = 0;
        assert_eq!(
            zero_weight.normalize(),
            Err(AppleADiagnostic::WeightBytesZero)
        );
        let mut huge_weight = declaration(chip, 32, 8);
        huge_weight.max_weight_bytes = MAX_WEIGHT_BYTES + 1;
        assert_eq!(
            huge_weight.normalize(),
            Err(AppleADiagnostic::WeightBytesTooLarge)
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
                Err(AppleADiagnostic::UnsupportedTarget)
            );
        }
        for (missing, expected) in [
            (
                RuntimeCapabilities {
                    neural_engine: false,
                    ..CAPABILITIES
                },
                AppleADiagnostic::MissingNeuralEngine,
            ),
            (
                RuntimeCapabilities {
                    neural_delegate: false,
                    ..CAPABILITIES
                },
                AppleADiagnostic::MissingNeuralDelegate,
            ),
            (
                RuntimeCapabilities {
                    fp16_model: false,
                    ..CAPABILITIES
                },
                AppleADiagnostic::MissingFp16Model,
            ),
            (
                RuntimeCapabilities {
                    utf8_strings: false,
                    ..CAPABILITIES
                },
                AppleADiagnostic::MissingUtf8Strings,
            ),
        ] {
            assert_eq!(ir.lower_checked(Target::AppleA, missing), Err(expected));
        }
    }

    #[test]
    fn every_generation_with_a_neural_engine_lowers_and_older_silicon_fails_closed() {
        let mut lowered = 0;
        for (name, facts) in GENERATIONS {
            let ir = declaration(name, 4, 2).normalize().unwrap();
            if facts.neural_engine == "none" || !facts.fp16_accel {
                assert_eq!(
                    ir.lower_checked(Target::AppleA, CAPABILITIES),
                    Err(AppleADiagnostic::UnsupportedAccelerator)
                );
                continue;
            }
            ir.lower_checked(Target::AppleA, CAPABILITIES).unwrap();
            lowered += 1;
        }
        assert!(lowered > 0, "catalog must lower at least one generation");
    }

    #[test]
    fn generated_factory_compiles_and_runs_against_apple_a_runtime() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        use std::time::{SystemTime, UNIX_EPOCH};

        let chip = first_generation();
        let artifact = declaration(chip, 128, 3)
            .normalize()
            .unwrap()
            .lower_checked(Target::AppleA, CAPABILITIES)
            .unwrap();
        let runtime_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/apple_a_runtime.rs");
        assert!(runtime_path.is_file());
        let harness = format!(
            "#[path = {runtime_path:?}]\nmod apple_a_runtime;\n{}\nfn main() {{\n    let plan = make_delegate_plan().expect(\"factory should construct plan\");\n    assert_eq!(plan.layers(), 128);\n    assert_eq!(plan.batch(), 3);\n    assert_eq!(plan.total_executions(), 384);\n    assert_eq!(plan.max_weight_bytes(), 4096);\n}}\n",
            artifact.source
        );
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let output_path = std::env::temp_dir().join(format!(
            "goya-generated-apple-a-factory-{}-{nonce}",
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
/// (D17 bar 5). `SourceVerified` rows were checked against the cited
/// source in this repository's November 2026 review; `SourceRecorded`
/// rows cite the source they came from without an individual re-review.
pub fn provenance() -> crate::catalog::provenance::CatalogProvenance {
    use crate::catalog::provenance::{CatalogProvenance, ProvenanceRecord, QualificationStatus};

    const FAMILY: &str = "apple_a";
    const RETRIEVED_ON: &str = "2026-11-28";
    // Apple's iPhone tech-specs page is the primary reference for the
    // SourceRecorded rows.
    const FAMILY_URL: &str = "https://support.apple.com/en-us/111858";
    // (row, fact, source) triples re-checked against their source in the
    // November 2026 review. The A18/A18 Pro None rows document Apple's
    // published absence of a Neural Engine TOPS figure, checked against
    // Apple's own compare page.
    const VERIFIED: &[(&str, &str, &str)] = &[
        (
            "A17 Pro",
            "ane_tops",
            "https://en.wikipedia.org/wiki/A19_Pro",
        ),
        ("A19", "ane_tops", "https://en.wikipedia.org/wiki/A19_Pro"),
        ("A18", "ane_tops", "https://www.apple.com/iphone/compare/"),
        (
            "A18 Pro",
            "ane_tops",
            "https://www.apple.com/iphone/compare/",
        ),
        (
            "A20 Pro",
            "ane_tops",
            "https://en.wikipedia.org/wiki/Apple_A20",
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
            let subject = format!("apple_a/{name}");
            let count = catalog
                .records
                .iter()
                .filter(|record| record.subject_id == subject)
                .count();
            assert_eq!(count, facts_per_row, "provenance facts for {name}");
        }
        // A18 records the reviewed finding that Apple publishes no Neural
        // Engine TOPS figure for the chip.
        let a18_tops = catalog
            .records
            .iter()
            .find(|record| record.subject_id == "apple_a/A18" && record.fact == "ane_tops")
            .expect("A18 TOPS provenance must exist");
        assert_eq!(
            a18_tops.qualification,
            crate::catalog::provenance::QualificationStatus::SourceVerified
        );
        assert_eq!(a18_tops.source_url, "https://www.apple.com/iphone/compare/");
    }
}
