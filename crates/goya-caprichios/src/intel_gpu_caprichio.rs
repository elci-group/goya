//! A bounded Intel GPU-compute capability.
//!
//! The negotiated artifact is a checked launch plan and a factory binding
//! to this crate's plan runtime. It does not compile kernels, claim driver
//! access, guarantee scheduling, or prove that a GPU executed work. Hosts
//! with Intel graphics hardware report their real Level Zero facilities
//! through [`RuntimeCapabilities`].

use std::fmt;

pub const CONTRACT: &str = "goya.hardware.gpu_compute.intel_gpu.v1";
pub const RECIPE_VERSION: &str = "0.0.1";
pub const MAX_WORKGROUP_SIZE: u32 = crate::intel_gpu_runtime::MAX_WORKGROUP_SIZE;
pub const MAX_WORKGROUPS: u32 = crate::intel_gpu_runtime::MAX_WORKGROUPS;
pub const MAX_SLM_BYTES: u64 = crate::intel_gpu_runtime::MAX_SLM_BYTES;

/// Published accelerator facts for one Intel GPU SKU.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GpuFacts {
    /// Product-series tag: `iGPU` for integrated parts, `dGPU` for
    /// discrete cards.
    pub series: &'static str,
    /// Chip/die label (for example `DG2`, `BMG-G21`, `Tiger Lake`).
    pub chip: &'static str,
    /// Architecture name Intel publishes (for example `Xe-LP`, `Xe2-HPG`).
    pub arch: &'static str,
    /// Published execution-unit count; `None` where Intel publishes Xe
    /// cores instead of execution units.
    pub execution_units: Option<u32>,
    /// Published Xe/Xe2 core count; `None` where Intel published none.
    pub xe_cores: Option<u32>,
    /// Published VRAM, in bytes; `None` for iGPUs, which share system
    /// memory.
    pub vram_bytes: Option<u64>,
    /// Documented XMX matrix engines.
    pub xmx: bool,
    /// Documented DP4a integer dot-product acceleration.
    pub dp4a: bool,
    /// First release year.
    pub year: u16,
}

/// Catalog order is integrated graphics first, then discrete cards, within
/// each block in launch order. Facts come from Intel product documentation
/// and the public Arc record; dual-VRAM SKUs are recorded as separate
/// entries. XMX matrix engines are documented on Xe-HPG (Arc Alchemist)
/// and Xe2 (Battlemage, Lunar Lake) parts; Xe-LP and Xe-LPG iGPUs compute
/// Int8 dot products through DP4a and are recorded `xmx: false`.
#[rustfmt::skip]
pub const GPUS: &[(&str, GpuFacts)] = &[
    // Integrated graphics
    ("Iris Xe 96EU (Tiger Lake)",  GpuFacts { series: "iGPU", chip: "Tiger Lake",   arch: "Xe-LP",   execution_units: Some(96),  xe_cores: None,      vram_bytes: None,       xmx: false, dp4a: true, year: 2020 }),
    ("Iris Xe 80EU (Tiger Lake)",  GpuFacts { series: "iGPU", chip: "Tiger Lake",   arch: "Xe-LP",   execution_units: Some(80),  xe_cores: None,      vram_bytes: None,       xmx: false, dp4a: true, year: 2020 }),
    ("UHD Graphics 770 (Alder Lake)", GpuFacts { series: "iGPU", chip: "Alder Lake-S", arch: "Xe-LPG", execution_units: Some(32), xe_cores: None,   vram_bytes: None,   xmx: false, dp4a: true, year: 2021 }),
    ("UHD Graphics 730 (Alder Lake)", GpuFacts { series: "iGPU", chip: "Alder Lake-S", arch: "Xe-LPG", execution_units: Some(24), xe_cores: None,   vram_bytes: None,   xmx: false, dp4a: true, year: 2021 }),
    ("Arc 128EU (Meteor Lake)",    GpuFacts { series: "iGPU", chip: "Meteor Lake",  arch: "Xe-LPG",  execution_units: Some(128), xe_cores: Some(8),  vram_bytes: None,       xmx: false, dp4a: true, year: 2023 }),
    ("Arc 112EU (Meteor Lake)",    GpuFacts { series: "iGPU", chip: "Meteor Lake",  arch: "Xe-LPG",  execution_units: Some(112), xe_cores: Some(7),  vram_bytes: None,       xmx: false, dp4a: true, year: 2023 }),
    ("Arc 64EU (Arrow Lake)",      GpuFacts { series: "iGPU", chip: "Arrow Lake",   arch: "Xe-LPG",  execution_units: Some(64),  xe_cores: Some(4),  vram_bytes: None,       xmx: false, dp4a: true, year: 2024 }),
    ("Arc 140V (Lunar Lake)",      GpuFacts { series: "iGPU", chip: "Lunar Lake",   arch: "Xe2-LPG", execution_units: None,      xe_cores: Some(8),  vram_bytes: None,       xmx: true,  dp4a: true, year: 2024 }),
    ("Arc 130V (Lunar Lake)",      GpuFacts { series: "iGPU", chip: "Lunar Lake",   arch: "Xe2-LPG", execution_units: None,      xe_cores: Some(7),  vram_bytes: None,       xmx: true,  dp4a: true, year: 2024 }),
    // Discrete cards
    ("Iris Xe MAX",                GpuFacts { series: "dGPU", chip: "DG1",          arch: "Xe-LP",   execution_units: Some(96),  xe_cores: None,      vram_bytes: Some(4 << 30),  xmx: false, dp4a: true, year: 2020 }),
    ("Arc A310",                   GpuFacts { series: "dGPU", chip: "DG2",          arch: "Xe-HPG",  execution_units: None,      xe_cores: Some(6),   vram_bytes: Some(4 << 30),  xmx: true,  dp4a: true, year: 2022 }),
    ("Arc A380",                   GpuFacts { series: "dGPU", chip: "DG2",          arch: "Xe-HPG",  execution_units: None,      xe_cores: Some(8),   vram_bytes: Some(6 << 30),  xmx: true,  dp4a: true, year: 2022 }),
    ("Arc A580",                   GpuFacts { series: "dGPU", chip: "DG2",          arch: "Xe-HPG",  execution_units: None,      xe_cores: Some(24),  vram_bytes: Some(8 << 30),  xmx: true,  dp4a: true, year: 2023 }),
    ("Arc A750",                   GpuFacts { series: "dGPU", chip: "DG2",          arch: "Xe-HPG",  execution_units: None,      xe_cores: Some(28),  vram_bytes: Some(8 << 30),  xmx: true,  dp4a: true, year: 2022 }),
    ("Arc A770 16GB",              GpuFacts { series: "dGPU", chip: "DG2",          arch: "Xe-HPG",  execution_units: None,      xe_cores: Some(32),  vram_bytes: Some(16 << 30), xmx: true,  dp4a: true, year: 2022 }),
    ("Arc A770 8GB",               GpuFacts { series: "dGPU", chip: "DG2",          arch: "Xe-HPG",  execution_units: None,      xe_cores: Some(32),  vram_bytes: Some(8 << 30),  xmx: true,  dp4a: true, year: 2022 }),
    ("Arc B580",                   GpuFacts { series: "dGPU", chip: "BMG-G21",      arch: "Xe2-HPG", execution_units: None,      xe_cores: Some(20),  vram_bytes: Some(12 << 30), xmx: true,  dp4a: true, year: 2024 }),
    ("Arc B570",                   GpuFacts { series: "dGPU", chip: "BMG-G21",      arch: "Xe2-HPG", execution_units: None,      xe_cores: Some(18),  vram_bytes: Some(10 << 30), xmx: true,  dp4a: true, year: 2025 }),
];

/// Per-GPU lookup. Unknown SKUs return None; the catalog never guesses.
pub fn facts_for(gpu: &str) -> Option<&'static GpuFacts> {
    GPUS.iter()
        .find(|(name, _)| *name == gpu)
        .map(|(_, facts)| facts)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// Intel Level Zero hardware (integrated graphics and Arc cards).
    IntelLevelZero,
    CrossPlatform,
    Browser,
    Node,
}

/// Explicitly reported host facilities required by this lowering. The default
/// is deliberately unsupported until capabilities are supplied.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RuntimeCapabilities {
    /// Host reports a Level Zero-capable GPU is present and addressable.
    pub level_zero_device: bool,
    /// Host provides the Level Zero runtime API surface.
    pub level_zero_runtime_api: bool,
    /// The planned kernel graph is Int8 quantized for XMX paths.
    pub int8_model: bool,
    pub utf8_strings: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntelGpuDeclaration {
    /// Exact GPU name from the catalog; unknown names never normalize.
    pub gpu: String,
    /// Threads per workgroup; a power of two, from one through
    /// `MAX_WORKGROUP_SIZE` (the Level Zero limit).
    pub workgroup_size: u32,
    /// Workgroups dispatched, from one through `MAX_WORKGROUPS`.
    pub workgroups: u32,
    /// Bound on per-workgroup shared local memory, from one through
    /// `MAX_SLM_BYTES`.
    pub max_slm_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntelGpuIr {
    gpu: String,
    workgroup_size: u32,
    workgroups: u32,
    max_slm_bytes: u64,
    facts: &'static GpuFacts,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntelGpuDiagnostic {
    BadGpu,
    WorkgroupSizeZero,
    WorkgroupSizeNotPowerOfTwo,
    WorkgroupSizeTooLarge,
    WorkgroupsZero,
    WorkgroupsTooLarge,
    SlmBytesZero,
    SlmBytesTooLarge,
    ThreadCountOverflow,
    UnsupportedTarget,
    UnsupportedAccelerator,
    MissingLevelZeroDevice,
    MissingLevelZeroRuntimeApi,
    MissingInt8Model,
    MissingUtf8Strings,
}

impl fmt::Display for IntelGpuDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadGpu => "GPU is not in the Intel GPU catalog",
            Self::WorkgroupSizeZero => "workgroup size must be positive",
            Self::WorkgroupSizeNotPowerOfTwo => "workgroup size must be a power of two",
            Self::WorkgroupSizeTooLarge => "workgroup size exceeds the Level Zero limit of 1024",
            Self::WorkgroupsZero => "workgroup count must be positive",
            Self::WorkgroupsTooLarge => "workgroup count exceeds the supported bound",
            Self::SlmBytesZero => "shared local memory bound must be positive",
            Self::SlmBytesTooLarge => "shared local memory bound exceeds the supported bound",
            Self::ThreadCountOverflow => "total thread count does not fit the supported bound",
            Self::UnsupportedTarget => "Intel GPU accelerator supports only Level Zero targets",
            Self::UnsupportedAccelerator => {
                "GPU has no documented XMX engines for Int8-delegated workloads"
            }
            Self::MissingLevelZeroDevice => "target runtime must report a Level Zero device",
            Self::MissingLevelZeroRuntimeApi => {
                "target runtime must provide the Level Zero runtime API"
            }
            Self::MissingInt8Model => "kernel graph must be Int8 quantized for delegation",
            Self::MissingUtf8Strings => "target runtime must report UTF-8 string support",
        })
    }
}

impl std::error::Error for IntelGpuDiagnostic {}

/// Negotiated accelerator design and source text. The artifact is a plan and
/// a factory definition; successful construction is not proof that a GPU ran
/// the launch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntelGpuArtifact {
    pub contract: &'static str,
    pub recipe_version: &'static str,
    pub canonical_ir: String,
    pub source: String,
}

impl IntelGpuDeclaration {
    pub fn normalize(self) -> Result<IntelGpuIr, IntelGpuDiagnostic> {
        let facts = facts_for(&self.gpu).ok_or(IntelGpuDiagnostic::BadGpu)?;
        let plan = crate::intel_gpu_runtime::LevelZeroLaunchPlan::new(
            self.workgroup_size,
            self.workgroups,
            self.max_slm_bytes,
        )
        .map_err(|error| match error {
            crate::intel_gpu_runtime::LevelZeroError::ZeroWorkgroupSize => {
                IntelGpuDiagnostic::WorkgroupSizeZero
            }
            crate::intel_gpu_runtime::LevelZeroError::WorkgroupSizeNotPowerOfTwo => {
                IntelGpuDiagnostic::WorkgroupSizeNotPowerOfTwo
            }
            crate::intel_gpu_runtime::LevelZeroError::WorkgroupSizeTooLarge => {
                IntelGpuDiagnostic::WorkgroupSizeTooLarge
            }
            crate::intel_gpu_runtime::LevelZeroError::ZeroWorkgroups => {
                IntelGpuDiagnostic::WorkgroupsZero
            }
            crate::intel_gpu_runtime::LevelZeroError::WorkgroupsTooLarge => {
                IntelGpuDiagnostic::WorkgroupsTooLarge
            }
            crate::intel_gpu_runtime::LevelZeroError::ZeroSlmBytes => {
                IntelGpuDiagnostic::SlmBytesZero
            }
            crate::intel_gpu_runtime::LevelZeroError::SlmBytesTooLarge => {
                IntelGpuDiagnostic::SlmBytesTooLarge
            }
            crate::intel_gpu_runtime::LevelZeroError::ThreadCountOverflow => {
                IntelGpuDiagnostic::ThreadCountOverflow
            }
        })?;
        debug_assert_eq!(plan.workgroup_size(), self.workgroup_size);
        debug_assert_eq!(plan.workgroups(), self.workgroups);
        debug_assert_eq!(plan.max_slm_bytes(), self.max_slm_bytes);
        Ok(IntelGpuIr {
            gpu: self.gpu,
            workgroup_size: self.workgroup_size,
            workgroups: self.workgroups,
            max_slm_bytes: self.max_slm_bytes,
            facts,
        })
    }
}

impl IntelGpuIr {
    pub fn gpu(&self) -> &str {
        &self.gpu
    }

    pub fn workgroup_size(&self) -> u32 {
        self.workgroup_size
    }

    pub fn workgroups(&self) -> u32 {
        self.workgroups
    }

    pub fn max_slm_bytes(&self) -> u64 {
        self.max_slm_bytes
    }

    pub fn total_threads(&self) -> u64 {
        u64::from(self.workgroups) * u64::from(self.workgroup_size)
    }

    pub fn facts(&self) -> &'static GpuFacts {
        self.facts
    }

    fn canonical(&self) -> String {
        let eu = self
            .facts
            .execution_units
            .map(|eu| eu.to_string())
            .unwrap_or_else(|| "unpublished".to_string());
        let xe = self
            .facts
            .xe_cores
            .map(|xe| xe.to_string())
            .unwrap_or_else(|| "unpublished".to_string());
        let vram = match (self.facts.series, self.facts.vram_bytes) {
            ("iGPU", _) => "shared".to_string(),
            (_, Some(bytes)) => format!("{}gib", bytes >> 30),
            (_, None) => "unpublished".to_string(),
        };
        format!(
            "contract={CONTRACT}\nrecipe_version={RECIPE_VERSION}\ntarget=intel_level_zero\ngpu={}\nchip={}\narch={}\nexecution_units={eu}\nxe_cores={xe}\nvram={vram}\nxmx={}\ndp4a={}\nyear={}\nworkgroup_size={}\nworkgroups={}\ntotal_threads={}\nmax_slm_bytes={}\nexecution=none_attempted\n",
            self.gpu,
            self.facts.chip,
            self.facts.arch,
            self.facts.xmx,
            self.facts.dp4a,
            self.facts.year,
            self.workgroup_size,
            self.workgroups,
            self.total_threads(),
            self.max_slm_bytes,
        )
    }

    pub fn lower_checked(
        &self,
        target: Target,
        capabilities: RuntimeCapabilities,
    ) -> Result<IntelGpuArtifact, IntelGpuDiagnostic> {
        if target != Target::IntelLevelZero {
            return Err(IntelGpuDiagnostic::UnsupportedTarget);
        }
        if !capabilities.level_zero_device {
            return Err(IntelGpuDiagnostic::MissingLevelZeroDevice);
        }
        if !capabilities.level_zero_runtime_api {
            return Err(IntelGpuDiagnostic::MissingLevelZeroRuntimeApi);
        }
        if !capabilities.utf8_strings {
            return Err(IntelGpuDiagnostic::MissingUtf8Strings);
        }
        if capabilities.int8_model && !self.facts.xmx {
            return Err(IntelGpuDiagnostic::UnsupportedAccelerator);
        }
        if !capabilities.int8_model {
            return Err(IntelGpuDiagnostic::MissingInt8Model);
        }
        Ok(IntelGpuArtifact {
            contract: CONTRACT,
            recipe_version: RECIPE_VERSION,
            canonical_ir: self.canonical(),
            source: format!(
                "// {CONTRACT}; recipe={RECIPE_VERSION}; Intel Level Zero accelerator, no kernel launch is attempted.\npub fn make_launch_plan() -> Result<crate::intel_gpu_runtime::LevelZeroLaunchPlan, crate::intel_gpu_runtime::LevelZeroError> {{\n    crate::intel_gpu_runtime::LevelZeroLaunchPlan::new({}u32, {}u32, {}u64)\n}}\n",
                self.workgroup_size, self.workgroups, self.max_slm_bytes,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPABILITIES: RuntimeCapabilities = RuntimeCapabilities {
        level_zero_device: true,
        level_zero_runtime_api: true,
        int8_model: true,
        utf8_strings: true,
    };

    fn declaration(gpu: &str, workgroup_size: u32, workgroups: u32) -> IntelGpuDeclaration {
        IntelGpuDeclaration {
            gpu: gpu.to_string(),
            workgroup_size,
            workgroups,
            max_slm_bytes: 4096,
        }
    }

    fn first_xmx_gpu() -> &'static str {
        // Tests lower launch plans for Int8-delegated work, so start from the
        // first catalog entry with XMX matrix engines.
        GPUS.iter()
            .find(|(_, facts)| facts.xmx)
            .map(|(name, _)| *name)
            .expect("catalog must contain an XMX GPU")
    }

    #[test]
    fn catalog_entries_have_consistent_facts() {
        assert!(!GPUS.is_empty(), "catalog must not be empty");
        let mut seen = std::collections::BTreeSet::new();
        for (name, facts) in GPUS {
            assert!(seen.insert(*name), "duplicate GPU {name}");
            assert!(matches!(facts.series, "iGPU" | "dGPU"));
            assert!((2019..=2030).contains(&facts.year));
            assert!(!facts.chip.is_empty());
            assert!(facts.dp4a, "every catalog GPU documents DP4a");
            // Integrated graphics share system memory; discrete cards
            // always have published VRAM.
            if facts.series == "iGPU" {
                assert!(facts.vram_bytes.is_none(), "VRAM record for {name}");
            } else {
                assert!(facts.vram_bytes.is_some(), "VRAM record for {name}");
            }
            // XMX engines exist only on Xe-HPG and Xe2 parts; Xe-LP and
            // Xe-LPG compute Int8 through DP4a instead.
            let xmx_arch = facts.arch == "Xe-HPG" || facts.arch.starts_with("Xe2");
            assert_eq!(facts.xmx, xmx_arch, "XMX record for {name}");
            if let Some(eu) = facts.execution_units {
                assert!(eu > 0, "execution units for {name}");
            }
            if let Some(xe) = facts.xe_cores {
                assert!(xe > 0, "Xe cores for {name}");
            }
            assert!(
                facts.execution_units.is_some() || facts.xe_cores.is_some(),
                "at least one published core count for {name}"
            );
        }
        // Series blocks appear in order and never interleave.
        let series_order: Vec<&str> = GPUS.iter().map(|(_, f)| f.series).collect();
        let mut compact: Vec<&str> = series_order.clone();
        compact.dedup();
        assert_eq!(
            compact,
            ["iGPU", "dGPU"]
                .iter()
                .copied()
                .filter(|s| GPUS.iter().any(|(_, f)| f.series == *s))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn declaration_normalizes_and_lowers_deterministically() {
        let gpu = first_xmx_gpu();
        let ir = declaration(gpu, 256, 8).normalize().unwrap();
        assert_eq!(ir.workgroup_size(), 256);
        assert_eq!(ir.workgroups(), 8);
        assert_eq!(ir.total_threads(), 2048);
        let first = ir
            .lower_checked(Target::IntelLevelZero, CAPABILITIES)
            .unwrap();
        let second = ir
            .lower_checked(Target::IntelLevelZero, CAPABILITIES)
            .unwrap();
        assert_eq!(first, second);
        assert_eq!(first.contract, CONTRACT);
        assert!(first.canonical_ir.contains("target=intel_level_zero\n"));
        assert!(first.canonical_ir.contains("workgroup_size=256\n"));
        assert!(first.canonical_ir.contains("total_threads=2048\n"));
        assert!(first.canonical_ir.contains("execution=none_attempted\n"));
        assert!(first
            .source
            .contains("LevelZeroLaunchPlan::new(256u32, 8u32, 4096u64)"));
    }

    #[test]
    fn rejects_unknown_gpus_and_bad_bounds() {
        assert_eq!(
            declaration("Intel FFT", 256, 8).normalize(),
            Err(IntelGpuDiagnostic::BadGpu)
        );
        let gpu = first_xmx_gpu();
        assert_eq!(
            declaration(gpu, 0, 8).normalize(),
            Err(IntelGpuDiagnostic::WorkgroupSizeZero)
        );
        assert_eq!(
            declaration(gpu, 63, 8).normalize(),
            Err(IntelGpuDiagnostic::WorkgroupSizeNotPowerOfTwo)
        );
        assert_eq!(
            declaration(gpu, MAX_WORKGROUP_SIZE * 2, 8).normalize(),
            Err(IntelGpuDiagnostic::WorkgroupSizeTooLarge)
        );
        assert_eq!(
            declaration(gpu, 256, 0).normalize(),
            Err(IntelGpuDiagnostic::WorkgroupsZero)
        );
        assert_eq!(
            declaration(gpu, 256, MAX_WORKGROUPS + 1).normalize(),
            Err(IntelGpuDiagnostic::WorkgroupsTooLarge)
        );
        let mut zero_slm = declaration(gpu, 256, 8);
        zero_slm.max_slm_bytes = 0;
        assert_eq!(zero_slm.normalize(), Err(IntelGpuDiagnostic::SlmBytesZero));
        let mut huge_slm = declaration(gpu, 256, 8);
        huge_slm.max_slm_bytes = MAX_SLM_BYTES + 1;
        assert_eq!(
            huge_slm.normalize(),
            Err(IntelGpuDiagnostic::SlmBytesTooLarge)
        );
        assert!(declaration(gpu, MAX_WORKGROUP_SIZE, MAX_WORKGROUPS)
            .normalize()
            .is_ok());
    }

    #[test]
    fn negotiation_rejects_other_targets_and_missing_facilities() {
        let gpu = first_xmx_gpu();
        let ir = declaration(gpu, 256, 8).normalize().unwrap();
        for target in [Target::CrossPlatform, Target::Browser, Target::Node] {
            assert_eq!(
                ir.lower_checked(target, CAPABILITIES),
                Err(IntelGpuDiagnostic::UnsupportedTarget)
            );
        }
        for (missing, expected) in [
            (
                RuntimeCapabilities {
                    level_zero_device: false,
                    ..CAPABILITIES
                },
                IntelGpuDiagnostic::MissingLevelZeroDevice,
            ),
            (
                RuntimeCapabilities {
                    level_zero_runtime_api: false,
                    ..CAPABILITIES
                },
                IntelGpuDiagnostic::MissingLevelZeroRuntimeApi,
            ),
            (
                RuntimeCapabilities {
                    int8_model: false,
                    ..CAPABILITIES
                },
                IntelGpuDiagnostic::MissingInt8Model,
            ),
            (
                RuntimeCapabilities {
                    utf8_strings: false,
                    ..CAPABILITIES
                },
                IntelGpuDiagnostic::MissingUtf8Strings,
            ),
        ] {
            assert_eq!(
                ir.lower_checked(Target::IntelLevelZero, missing),
                Err(expected)
            );
        }
    }

    #[test]
    fn every_gpu_with_xmx_lowers_and_dp4a_only_silicon_fails_closed() {
        let mut lowered = 0;
        for (name, facts) in GPUS {
            let ir = declaration(name, 64, 2).normalize().unwrap();
            if !facts.xmx {
                assert_eq!(
                    ir.lower_checked(Target::IntelLevelZero, CAPABILITIES),
                    Err(IntelGpuDiagnostic::UnsupportedAccelerator)
                );
                continue;
            }
            ir.lower_checked(Target::IntelLevelZero, CAPABILITIES)
                .unwrap();
            lowered += 1;
        }
        assert!(lowered > 0, "catalog must lower at least one GPU");
    }

    #[test]
    fn generated_factory_compiles_and_runs_against_intel_gpu_runtime() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        use std::time::{SystemTime, UNIX_EPOCH};

        let gpu = first_xmx_gpu();
        let artifact = declaration(gpu, 128, 3)
            .normalize()
            .unwrap()
            .lower_checked(Target::IntelLevelZero, CAPABILITIES)
            .unwrap();
        let runtime_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/intel_gpu_runtime.rs");
        assert!(runtime_path.is_file());
        let harness = format!(
            "#[path = {runtime_path:?}]\nmod intel_gpu_runtime;\n{}\nfn main() {{\n    let plan = make_launch_plan().expect(\"factory should construct plan\");\n    assert_eq!(plan.workgroup_size(), 128);\n    assert_eq!(plan.workgroups(), 3);\n    assert_eq!(plan.total_threads(), 384);\n    assert_eq!(plan.max_slm_bytes(), 4096);\n}}\n",
            artifact.source
        );
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let output_path = std::env::temp_dir().join(format!(
            "goya-generated-intel-gpu-factory-{}-{nonce}",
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
            .expect("run generated launch factory");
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

    const FAMILY: &str = "intel_gpu";
    const RETRIEVED_ON: &str = "2026-11-28";
    // Intel's Arc discrete-GPU product page is the primary reference for
    // every catalog row, integrated and discrete alike.
    const FAMILY_URL: &str =
        "https://www.intel.com/content/www/us/en/products/details/discrete-gpus/arc.html";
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

    let mut records = Vec::with_capacity(GPUS.len() * FACTS_PER_ROW);
    for (name, _) in GPUS {
        let subject = format!("{FAMILY}/{name}");
        // Rows where Intel published execution units but no Xe cores (or
        // vice versa) record the published absence of the other count.
        for fact in ["execution_units", "xe_cores", "vram", "xmx"] {
            records.push(rec(
                subject.clone(),
                fact,
                FAMILY_URL,
                QualificationStatus::SourceRecorded,
            ));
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
            GPUS.len() * facts_per_row,
            "exactly one record per fact per catalog row"
        );
        for (name, _) in GPUS {
            let subject = format!("intel_gpu/{name}");
            let count = catalog
                .records
                .iter()
                .filter(|record| record.subject_id == subject)
                .count();
            assert_eq!(count, facts_per_row, "provenance facts for {name}");
        }
    }
}
