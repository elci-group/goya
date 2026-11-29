//! A bounded AMD APU integrated-GPU compute capability.
//!
//! The negotiated artifact is a checked launch plan and a factory binding
//! to this crate's plan runtime. It does not compile kernels, claim driver
//! access, guarantee scheduling, drive the iGPU, or prove that any silicon
//! executed work. Hosts on AMD APUs report their real HIP facilities
//! through [`RuntimeCapabilities`].

use std::fmt;

pub const CONTRACT: &str = "goya.hardware.gpu_compute.amd_apu.v1";
pub const RECIPE_VERSION: &str = "0.0.1";
pub const MAX_WORKGROUP_SIZE: u32 = crate::amd_apu_gpu_runtime::MAX_WORKGROUP_SIZE;
pub const MAX_WORKGROUPS: u32 = crate::amd_apu_gpu_runtime::MAX_WORKGROUPS;
pub const MAX_LDS_BYTES: u64 = crate::amd_apu_gpu_runtime::MAX_LDS_BYTES;

/// Published integrated-graphics facts for one AMD APU family.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IgpuFacts {
    /// Integrated Radeon graphics architecture label AMD publishes.
    pub arch: &'static str,
    /// Documented iGPU compute-unit range for the family; `None` where AMD
    /// published no family-level figure (never guessed).
    pub cu_min: Option<u32>,
    /// Upper half of the documented iGPU compute-unit range, or `None`.
    pub cu_max: Option<u32>,
    /// Documented AI Accelerators (RDNA 3 and later iGPU architectures).
    pub ai_accel: bool,
    /// First release year of the family.
    pub year: u16,
}

/// Catalog scope matches the CPU-compute APU catalog: post-2008 APU
/// families, one entry per family in chronological launch order, with the
/// same family scope rules (pure-CPU families and Instinct accelerators
/// are excluded). Figures AMD did not publish are `None`, never guessed;
/// Terascale-era families predate AMD's family-level compute-unit counts.
#[rustfmt::skip]
pub const GENERATIONS: &[(&str, IgpuFacts)] = &[
    // Terascale-era APUs predate AMD's family-level compute-unit counts
    ("Llano",         IgpuFacts { arch: "Terascale 2",       cu_min: None,    cu_max: None,    ai_accel: false, year: 2011 }),
    ("Brazos",        IgpuFacts { arch: "Terascale 2",       cu_min: None,    cu_max: None,    ai_accel: false, year: 2011 }),
    ("Trinity",       IgpuFacts { arch: "Terascale 3",       cu_min: None,    cu_max: None,    ai_accel: false, year: 2012 }),
    ("Richland",      IgpuFacts { arch: "Terascale 3",       cu_min: None,    cu_max: None,    ai_accel: false, year: 2013 }),
    // Steamroller GCN 2nd gen APUs, three to eight GPU CUs
    ("Kaveri",        IgpuFacts { arch: "GCN 2nd gen",       cu_min: Some(3), cu_max: Some(8), ai_accel: false, year: 2014 }),
    ("Godavari",      IgpuFacts { arch: "GCN 2nd gen",       cu_min: Some(3), cu_max: Some(8), ai_accel: false, year: 2015 }),
    // Excavator GCN 3rd gen APUs, four to eight GPU CUs
    ("Carrizo",       IgpuFacts { arch: "GCN 3rd gen",       cu_min: Some(4), cu_max: Some(8), ai_accel: false, year: 2015 }),
    ("Bristol Ridge", IgpuFacts { arch: "GCN 3rd gen",       cu_min: Some(4), cu_max: Some(8), ai_accel: false, year: 2016 }),
    // Zen Vega APUs (GCN 5th gen)
    ("Raven Ridge",   IgpuFacts { arch: "GCN 5th gen (Vega)", cu_min: Some(3), cu_max: Some(11), ai_accel: false, year: 2017 }),
    ("Picasso",       IgpuFacts { arch: "GCN 5th gen (Vega)", cu_min: Some(3), cu_max: Some(11), ai_accel: false, year: 2019 }),
    ("Renoir",        IgpuFacts { arch: "GCN 5th gen (Vega)", cu_min: Some(5), cu_max: Some(8),  ai_accel: false, year: 2020 }),
    ("Lucienne",      IgpuFacts { arch: "GCN 5th gen (Vega)", cu_min: Some(6), cu_max: Some(8),  ai_accel: false, year: 2021 }),
    ("Cezanne",       IgpuFacts { arch: "GCN 5th gen (Vega)", cu_min: Some(6), cu_max: Some(8),  ai_accel: false, year: 2021 }),
    ("Barcelo",       IgpuFacts { arch: "GCN 5th gen (Vega)", cu_min: Some(3), cu_max: Some(8),  ai_accel: false, year: 2022 }),
    // Zen 3+ RDNA 2 APUs
    ("Rembrandt",     IgpuFacts { arch: "RDNA 2",            cu_min: Some(6), cu_max: Some(12), ai_accel: false, year: 2022 }),
    ("Mendocino",     IgpuFacts { arch: "RDNA 2",            cu_min: Some(2), cu_max: Some(2),  ai_accel: false, year: 2022 }),
    // Zen 4 RDNA 3 APUs: the first families with AI Accelerators
    ("Phoenix",       IgpuFacts { arch: "RDNA 3",            cu_min: Some(4), cu_max: Some(12), ai_accel: true,  year: 2023 }),
    ("Hawk Point",    IgpuFacts { arch: "RDNA 3",            cu_min: Some(4), cu_max: Some(12), ai_accel: true,  year: 2024 }),
    // Zen 5 RDNA 3.5 APUs
    ("Strix Point",   IgpuFacts { arch: "RDNA 3.5",          cu_min: Some(12), cu_max: Some(16), ai_accel: true, year: 2024 }),
    ("Krackan Point", IgpuFacts { arch: "RDNA 3.5",          cu_min: Some(2),  cu_max: Some(8),  ai_accel: true, year: 2025 }),
    ("Strix Halo",    IgpuFacts { arch: "RDNA 3.5",          cu_min: Some(32), cu_max: Some(40), ai_accel: true, year: 2025 }),
];

/// Per-family lookup. Unknown families return None; the catalog never
/// guesses.
pub fn facts_for(apu: &str) -> Option<&'static IgpuFacts> {
    GENERATIONS
        .iter()
        .find(|(name, _)| *name == apu)
        .map(|(_, facts)| facts)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// AMD APU hardware (Ryzen/Athlon APU families with Radeon graphics).
    AmdApu,
    CrossPlatform,
    Browser,
    Node,
}

/// Explicitly reported host facilities required by this lowering. The default
/// is deliberately unsupported until capabilities are supplied.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RuntimeCapabilities {
    /// Host reports a HIP-capable iGPU is present and addressable.
    pub hip_device: bool,
    /// Host provides the HIP runtime API surface.
    pub hip_runtime_api: bool,
}

/// Kernel class requested from the integrated GPU plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KernelWorkload {
    GeneralCompute,
    Int8Matrix,
}

impl KernelWorkload {
    const fn as_str(self) -> &'static str {
        match self {
            Self::GeneralCompute => "general_compute",
            Self::Int8Matrix => "int8_matrix",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmdApuGpuDeclaration {
    /// Exact APU family name from the catalog; unknown names never
    /// normalize.
    pub apu: String,
    /// General HIP work is available across the catalog; Int8 matrix work
    /// requires a documented AI Accelerator for the selected iGPU family.
    pub workload: KernelWorkload,
    /// Threads per workgroup; a power of two, from one through
    /// `MAX_WORKGROUP_SIZE` (the HIP limit).
    pub workgroup_size: u32,
    /// Workgroups dispatched, from one through `MAX_WORKGROUPS`.
    pub workgroups: u32,
    /// Bound on per-workgroup dynamic local data share, from one through
    /// `MAX_LDS_BYTES`.
    pub max_lds_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmdApuGpuIr {
    apu: String,
    workload: KernelWorkload,
    workgroup_size: u32,
    workgroups: u32,
    max_lds_bytes: u64,
    facts: &'static IgpuFacts,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmdApuGpuDiagnostic {
    BadApu,
    WorkgroupSizeZero,
    WorkgroupSizeNotPowerOfTwo,
    WorkgroupSizeTooLarge,
    WorkgroupsZero,
    WorkgroupsTooLarge,
    LdsBytesZero,
    LdsBytesTooLarge,
    ThreadCountOverflow,
    UnsupportedTarget,
    UnsupportedAccelerator,
    MissingHipDevice,
    MissingHipRuntimeApi,
}

impl fmt::Display for AmdApuGpuDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadApu => "APU family is not in the AMD APU iGPU catalog",
            Self::WorkgroupSizeZero => "workgroup size must be positive",
            Self::WorkgroupSizeNotPowerOfTwo => "workgroup size must be a power of two",
            Self::WorkgroupSizeTooLarge => "workgroup size exceeds the HIP limit of 1024",
            Self::WorkgroupsZero => "workgroup count must be positive",
            Self::WorkgroupsTooLarge => "workgroup count exceeds the supported bound",
            Self::LdsBytesZero => "local data share bound must be positive",
            Self::LdsBytesTooLarge => "local data share bound exceeds the supported bound",
            Self::ThreadCountOverflow => "total thread count does not fit the supported bound",
            Self::UnsupportedTarget => "AMD APU iGPU accelerator supports only HIP targets",
            Self::UnsupportedAccelerator => {
                "family has no documented AI Accelerators for Int8-delegated workloads"
            }
            Self::MissingHipDevice => "target runtime must report a HIP device",
            Self::MissingHipRuntimeApi => "target runtime must provide the HIP runtime API",
        })
    }
}

impl std::error::Error for AmdApuGpuDiagnostic {}

/// Negotiated accelerator design and source text. The artifact is a plan and
/// a factory definition; successful construction is not proof that an iGPU
/// ran the launch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmdApuGpuArtifact {
    pub contract: &'static str,
    pub recipe_version: &'static str,
    pub canonical_ir: String,
    pub source: String,
}

impl AmdApuGpuDeclaration {
    pub fn normalize(self) -> Result<AmdApuGpuIr, AmdApuGpuDiagnostic> {
        let facts = facts_for(&self.apu).ok_or(AmdApuGpuDiagnostic::BadApu)?;
        let plan = crate::amd_apu_gpu_runtime::HipLaunchPlan::new(
            self.workgroup_size,
            self.workgroups,
            self.max_lds_bytes,
        )
        .map_err(|error| match error {
            crate::amd_apu_gpu_runtime::HipError::ZeroWorkgroupSize => {
                AmdApuGpuDiagnostic::WorkgroupSizeZero
            }
            crate::amd_apu_gpu_runtime::HipError::WorkgroupSizeNotPowerOfTwo => {
                AmdApuGpuDiagnostic::WorkgroupSizeNotPowerOfTwo
            }
            crate::amd_apu_gpu_runtime::HipError::WorkgroupSizeTooLarge => {
                AmdApuGpuDiagnostic::WorkgroupSizeTooLarge
            }
            crate::amd_apu_gpu_runtime::HipError::ZeroWorkgroups => {
                AmdApuGpuDiagnostic::WorkgroupsZero
            }
            crate::amd_apu_gpu_runtime::HipError::WorkgroupsTooLarge => {
                AmdApuGpuDiagnostic::WorkgroupsTooLarge
            }
            crate::amd_apu_gpu_runtime::HipError::ZeroLdsBytes => AmdApuGpuDiagnostic::LdsBytesZero,
            crate::amd_apu_gpu_runtime::HipError::LdsBytesTooLarge => {
                AmdApuGpuDiagnostic::LdsBytesTooLarge
            }
            crate::amd_apu_gpu_runtime::HipError::ThreadCountOverflow => {
                AmdApuGpuDiagnostic::ThreadCountOverflow
            }
        })?;
        debug_assert_eq!(plan.workgroup_size(), self.workgroup_size);
        debug_assert_eq!(plan.workgroups(), self.workgroups);
        debug_assert_eq!(plan.max_lds_bytes(), self.max_lds_bytes);
        Ok(AmdApuGpuIr {
            apu: self.apu,
            workload: self.workload,
            workgroup_size: self.workgroup_size,
            workgroups: self.workgroups,
            max_lds_bytes: self.max_lds_bytes,
            facts,
        })
    }
}

impl AmdApuGpuIr {
    pub fn apu(&self) -> &str {
        &self.apu
    }

    pub fn workload(&self) -> KernelWorkload {
        self.workload
    }

    pub fn workgroup_size(&self) -> u32 {
        self.workgroup_size
    }

    pub fn workgroups(&self) -> u32 {
        self.workgroups
    }

    pub fn max_lds_bytes(&self) -> u64 {
        self.max_lds_bytes
    }

    pub fn total_threads(&self) -> u64 {
        u64::from(self.workgroups) * u64::from(self.workgroup_size)
    }

    pub fn facts(&self) -> &'static IgpuFacts {
        self.facts
    }

    fn canonical(&self) -> String {
        let cu_min = self
            .facts
            .cu_min
            .map(|cu| cu.to_string())
            .unwrap_or_else(|| "unpublished".to_string());
        let cu_max = self
            .facts
            .cu_max
            .map(|cu| cu.to_string())
            .unwrap_or_else(|| "unpublished".to_string());
        format!(
            "contract={CONTRACT}\nrecipe_version={RECIPE_VERSION}\ntarget=amd_apu_hip\napu={}\narch={}\ncu_min={cu_min}\ncu_max={cu_max}\nvram=shared\nai_accel={}\nworkload={}\nyear={}\nworkgroup_size={}\nworkgroups={}\ntotal_threads={}\nmax_lds_bytes={}\nexecution=none_attempted\n",
            self.apu,
            self.facts.arch,
            self.facts.ai_accel,
            self.workload.as_str(),
            self.facts.year,
            self.workgroup_size,
            self.workgroups,
            self.total_threads(),
            self.max_lds_bytes,
        )
    }

    pub fn lower_checked(
        &self,
        target: Target,
        capabilities: RuntimeCapabilities,
    ) -> Result<AmdApuGpuArtifact, AmdApuGpuDiagnostic> {
        if target != Target::AmdApu {
            return Err(AmdApuGpuDiagnostic::UnsupportedTarget);
        }
        if !capabilities.hip_device {
            return Err(AmdApuGpuDiagnostic::MissingHipDevice);
        }
        if !capabilities.hip_runtime_api {
            return Err(AmdApuGpuDiagnostic::MissingHipRuntimeApi);
        }
        if self.workload == KernelWorkload::Int8Matrix && !self.facts.ai_accel {
            return Err(AmdApuGpuDiagnostic::UnsupportedAccelerator);
        }
        Ok(AmdApuGpuArtifact {
            contract: CONTRACT,
            recipe_version: RECIPE_VERSION,
            canonical_ir: self.canonical(),
            source: format!(
                "// {CONTRACT}; recipe={RECIPE_VERSION}; {} plan only, no kernel launch is attempted.\npub fn make_launch_plan() -> Result<crate::amd_apu_gpu_runtime::HipLaunchPlan, crate::amd_apu_gpu_runtime::HipError> {{\n    crate::amd_apu_gpu_runtime::HipLaunchPlan::new({}u32, {}u32, {}u64)\n}}\n",
                self.workload.as_str(),
                self.workgroup_size, self.workgroups, self.max_lds_bytes,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPABILITIES: RuntimeCapabilities = RuntimeCapabilities {
        hip_device: true,
        hip_runtime_api: true,
    };

    fn declaration(apu: &str, workgroup_size: u32, workgroups: u32) -> AmdApuGpuDeclaration {
        AmdApuGpuDeclaration {
            apu: apu.to_string(),
            workload: KernelWorkload::Int8Matrix,
            workgroup_size,
            workgroups,
            max_lds_bytes: 4096,
        }
    }

    fn first_ai_accel_family() -> &'static str {
        // Tests lower launch plans for Int8-delegated work, so start from the
        // first catalog family with documented AI Accelerators.
        GENERATIONS
            .iter()
            .find(|(_, facts)| facts.ai_accel)
            .map(|(name, _)| *name)
            .expect("catalog must contain an AI Accelerator family")
    }

    #[test]
    fn catalog_entries_have_consistent_facts() {
        assert!(!GENERATIONS.is_empty(), "catalog must not be empty");
        let mut seen = std::collections::BTreeSet::new();
        let mut previous_year = 0;
        for (name, facts) in GENERATIONS {
            assert!(seen.insert(*name), "duplicate APU family {name}");
            assert!(!facts.arch.is_empty());
            assert!(
                facts.year >= previous_year,
                "catalog must stay in chronological order"
            );
            previous_year = facts.year;
            if let (Some(min), Some(max)) = (facts.cu_min, facts.cu_max) {
                assert!(min <= max, "compute-unit range for {name}");
            }
            // AI Accelerators are documented from RDNA 3 onward; Terascale,
            // GCN and RDNA 2 iGPUs have none.
            assert_eq!(
                facts.ai_accel,
                facts.arch == "RDNA 3" || facts.arch == "RDNA 3.5",
                "AI Accelerator record for {name}"
            );
        }
    }

    #[test]
    fn declaration_normalizes_and_lowers_deterministically() {
        let apu = first_ai_accel_family();
        let ir = declaration(apu, 256, 8).normalize().unwrap();
        assert_eq!(ir.workgroup_size(), 256);
        assert_eq!(ir.workgroups(), 8);
        assert_eq!(ir.total_threads(), 2048);
        let first = ir.lower_checked(Target::AmdApu, CAPABILITIES).unwrap();
        let second = ir.lower_checked(Target::AmdApu, CAPABILITIES).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.contract, CONTRACT);
        assert!(first.canonical_ir.contains("target=amd_apu_hip\n"));
        assert!(first.canonical_ir.contains("workgroup_size=256\n"));
        assert!(first.canonical_ir.contains("total_threads=2048\n"));
        assert!(first.canonical_ir.contains("vram=shared\n"));
        assert!(first.canonical_ir.contains("execution=none_attempted\n"));
        assert!(first
            .source
            .contains("HipLaunchPlan::new(256u32, 8u32, 4096u64)"));
    }

    #[test]
    fn rejects_unknown_apus_and_bad_bounds() {
        assert_eq!(
            declaration("Strix Mountain", 256, 8).normalize(),
            Err(AmdApuGpuDiagnostic::BadApu)
        );
        let apu = first_ai_accel_family();
        assert_eq!(
            declaration(apu, 0, 8).normalize(),
            Err(AmdApuGpuDiagnostic::WorkgroupSizeZero)
        );
        assert_eq!(
            declaration(apu, 63, 8).normalize(),
            Err(AmdApuGpuDiagnostic::WorkgroupSizeNotPowerOfTwo)
        );
        assert_eq!(
            declaration(apu, MAX_WORKGROUP_SIZE * 2, 8).normalize(),
            Err(AmdApuGpuDiagnostic::WorkgroupSizeTooLarge)
        );
        assert_eq!(
            declaration(apu, 256, 0).normalize(),
            Err(AmdApuGpuDiagnostic::WorkgroupsZero)
        );
        assert_eq!(
            declaration(apu, 256, MAX_WORKGROUPS + 1).normalize(),
            Err(AmdApuGpuDiagnostic::WorkgroupsTooLarge)
        );
        let mut zero_lds = declaration(apu, 256, 8);
        zero_lds.max_lds_bytes = 0;
        assert_eq!(zero_lds.normalize(), Err(AmdApuGpuDiagnostic::LdsBytesZero));
        let mut huge_lds = declaration(apu, 256, 8);
        huge_lds.max_lds_bytes = MAX_LDS_BYTES + 1;
        assert_eq!(
            huge_lds.normalize(),
            Err(AmdApuGpuDiagnostic::LdsBytesTooLarge)
        );
        assert!(declaration(apu, MAX_WORKGROUP_SIZE, MAX_WORKGROUPS)
            .normalize()
            .is_ok());
    }

    #[test]
    fn negotiation_rejects_other_targets_and_missing_facilities() {
        let apu = first_ai_accel_family();
        let ir = declaration(apu, 256, 8).normalize().unwrap();
        for target in [Target::CrossPlatform, Target::Browser, Target::Node] {
            assert_eq!(
                ir.lower_checked(target, CAPABILITIES),
                Err(AmdApuGpuDiagnostic::UnsupportedTarget)
            );
        }
        for (missing, expected) in [
            (
                RuntimeCapabilities {
                    hip_device: false,
                    ..CAPABILITIES
                },
                AmdApuGpuDiagnostic::MissingHipDevice,
            ),
            (
                RuntimeCapabilities {
                    hip_runtime_api: false,
                    ..CAPABILITIES
                },
                AmdApuGpuDiagnostic::MissingHipRuntimeApi,
            ),
        ] {
            assert_eq!(ir.lower_checked(Target::AmdApu, missing), Err(expected));
        }
    }

    #[test]
    fn every_family_with_ai_accelerators_lowers_and_older_silicon_fails_closed() {
        let mut lowered = 0;
        for (name, facts) in GENERATIONS {
            let ir = declaration(name, 64, 2).normalize().unwrap();
            if !facts.ai_accel {
                assert_eq!(
                    ir.lower_checked(Target::AmdApu, CAPABILITIES),
                    Err(AmdApuGpuDiagnostic::UnsupportedAccelerator)
                );
                continue;
            }
            ir.lower_checked(Target::AmdApu, CAPABILITIES).unwrap();
            lowered += 1;
        }
        assert!(lowered > 0, "catalog must lower at least one family");
    }

    #[test]
    fn generated_factory_compiles_and_runs_against_apu_gpu_runtime() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        use std::time::{SystemTime, UNIX_EPOCH};

        let apu = first_ai_accel_family();
        let artifact = declaration(apu, 128, 3)
            .normalize()
            .unwrap()
            .lower_checked(Target::AmdApu, CAPABILITIES)
            .unwrap();
        let runtime_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/amd_apu_gpu_runtime.rs");
        assert!(runtime_path.is_file());
        let harness = format!(
            "#[path = {runtime_path:?}]\nmod amd_apu_gpu_runtime;\n{}\nfn main() {{\n    let plan = make_launch_plan().expect(\"factory should construct plan\");\n    assert_eq!(plan.workgroup_size(), 128);\n    assert_eq!(plan.workgroups(), 3);\n    assert_eq!(plan.total_threads(), 384);\n    assert_eq!(plan.max_lds_bytes(), 4096);\n}}\n",
            artifact.source
        );
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let output_path = std::env::temp_dir().join(format!(
            "goya-generated-amd-apu-gpu-factory-{}-{nonce}",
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

    const FAMILY: &str = "amd_apu";
    const RETRIEVED_ON: &str = "2026-11-28";
    // AMD's product-pages root is the primary reference for every catalog
    // family.
    const FAMILY_URL: &str = "https://www.amd.com/en/products/";
    const FACTS_PER_ROW: usize = 2;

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
        for fact in ["compute_units", "ai_accel"] {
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
        let facts_per_row = 2;
        assert_eq!(
            catalog.records.len(),
            GENERATIONS.len() * facts_per_row,
            "exactly one record per fact per catalog family"
        );
        for (name, _) in GENERATIONS {
            let subject = format!("amd_apu/{name}");
            let count = catalog
                .records
                .iter()
                .filter(|record| record.subject_id == subject)
                .count();
            assert_eq!(count, facts_per_row, "provenance facts for {name}");
        }
    }
}
