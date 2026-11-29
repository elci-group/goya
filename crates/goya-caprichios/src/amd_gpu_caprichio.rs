//! A bounded AMD Radeon GPU-compute capability.
//!
//! The negotiated artifact is a checked launch plan and a factory binding
//! to this crate's plan runtime. It does not compile kernels, claim driver
//! access, guarantee scheduling, or prove that a GPU executed work. Hosts
//! with AMD graphics hardware report their real HIP facilities through
//! [`RuntimeCapabilities`].

use std::fmt;

pub const CONTRACT: &str = "goya.hardware.gpu_compute.amd_gpu.v1";
pub const RECIPE_VERSION: &str = "0.0.1";
pub const MAX_WORKGROUP_SIZE: u32 = crate::amd_gpu_runtime::MAX_WORKGROUP_SIZE;
pub const MAX_WORKGROUPS: u32 = crate::amd_gpu_runtime::MAX_WORKGROUPS;
pub const MAX_LDS_BYTES: u64 = crate::amd_gpu_runtime::MAX_LDS_BYTES;

/// A dated official source used for the AMD GPU fact audit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GpuSourceRef {
    pub product: &'static str,
    pub url: &'static str,
    pub checked_on: &'static str,
}

/// Official AMD product pages used to verify RDNA matrix fields and the RX
/// 9070 compute-unit count. This is an audit slice, not yet a complete
/// per-fact provenance map for every catalog row.
pub const AUDIT_SOURCES: &[GpuSourceRef] = &[
    GpuSourceRef {
        product: "Radeon RX 7600",
        url: "https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7600.html",
        checked_on: "2026-11-28",
    },
    GpuSourceRef {
        product: "Radeon RX 7900 XTX",
        url: "https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7900xtx.html",
        checked_on: "2026-11-28",
    },
    GpuSourceRef {
        product: "Radeon RX 9060 XT",
        url: "https://www.amd.com/en/products/graphics/desktops/radeon/9000-series/amd-radeon-rx-9060xt.html",
        checked_on: "2026-11-28",
    },
    GpuSourceRef {
        product: "Radeon RX 9070",
        url: "https://www.amd.com/en/support/downloads/drivers.html/graphics/radeon-rx/radeon-rx-9000-series/amd-radeon-rx-9070.html",
        checked_on: "2026-11-28",
    },
    GpuSourceRef {
        product: "Radeon RX 9070 XT",
        url: "https://www.amd.com/en/products/graphics/desktops/radeon/9000-series/amd-radeon-rx-9070xt.html",
        checked_on: "2026-11-28",
    },
];

/// Fact-level records for the reviewed AMD GPU audit slice.
///
/// This intentionally covers only the matrix fields checked against the five
/// product pages above and the corrected RX 9070 compute-unit count. It does
/// not establish provenance for the remaining fields or catalog SKUs.
pub fn provenance() -> crate::catalog::provenance::CatalogProvenance {
    const AUDITED_FACTS: &[(&str, &str)] = &[
        ("Radeon RX 7600", "matrix_int8"),
        ("Radeon RX 7600", "matrix_fp16"),
        ("Radeon RX 7900 XTX", "matrix_int8"),
        ("Radeon RX 7900 XTX", "matrix_fp16"),
        ("Radeon RX 9060 XT", "matrix_int8"),
        ("Radeon RX 9060 XT", "matrix_fp16"),
        ("Radeon RX 9070", "compute_units"),
        ("Radeon RX 9070", "matrix_int8"),
        ("Radeon RX 9070", "matrix_fp16"),
        ("Radeon RX 9070 XT", "matrix_int8"),
        ("Radeon RX 9070 XT", "matrix_fp16"),
    ];

    let records = AUDITED_FACTS
        .iter()
        .map(|(product, field)| {
            let source = AUDIT_SOURCES
                .iter()
                .find(|source| source.product == *product)
                .expect("audited fact has a listed source");
            // The RX 9060 XT source page is product-level; this audit slice
            // records the catalog's 16 GB row as the representative entry.
            let subject_id = if *product == "Radeon RX 9060 XT" {
                "Radeon RX 9060 XT 16GB"
            } else {
                product
            };
            let facts = facts_for(subject_id).expect("audited product is in the catalog");
            let value = match *field {
                "compute_units" => facts.compute_units.to_string(),
                "matrix_int8" => facts.matrix_int8.to_string(),
                "matrix_fp16" => facts.matrix_fp16.to_string(),
                _ => unreachable!("audited fact field is enumerated above"),
            };
            crate::catalog::provenance::ProvenanceRecord {
                subject_id: subject_id.to_owned(),
                fact: format!("{field}={value}"),
                source_url: source.url.to_owned(),
                // The source audit records the date it was checked; that is
                // also the retrieval date for this checked-in review record.
                retrieved_on: source.checked_on.to_owned(),
                verified_on: Some(source.checked_on.to_owned()),
                qualification: crate::catalog::provenance::QualificationStatus::SourceVerified,
            }
        })
        .collect();
    crate::catalog::provenance::CatalogProvenance { records }
}

/// Published accelerator facts for one AMD GPU SKU.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GpuFacts {
    /// Product-series tag: `5000`, `6000`, `7000`, `9000`, or `Instinct`.
    pub series: &'static str,
    /// Chip code name (for example `Navi 10`, `Aldebaran`).
    pub chip: &'static str,
    /// Architecture name AMD publishes (for example `RDNA 3`, `CDNA 2`).
    pub arch: &'static str,
    /// Published compute-unit count.
    pub compute_units: u32,
    /// Published stream-processor count; `None` where AMD published none.
    pub stream_processors: Option<u32>,
    /// Published VRAM, in bytes.
    pub vram_bytes: Option<u64>,
    /// Published Infinity Cache, in bytes; `None` for parts without it.
    pub infinity_cache_bytes: Option<u64>,
    /// AMD-documented Int8 matrix acceleration, including RDNA matrix throughput.
    pub matrix_int8: bool,
    /// AMD-documented FP16 matrix acceleration.
    pub matrix_fp16: bool,
    /// First release year.
    pub year: u16,
}

/// Catalog order is tier/model-number order within each series block;
/// series blocks appear in ascending order, and the `year` field records
/// each SKU's launch year. Facts come from AMD product documentation and
/// the public Radeon record; dual-VRAM SKUs are recorded as separate
/// entries. `matrix_int8` and `matrix_fp16` are true only where AMD
/// documents matrix throughput (including Radeon RDNA 3/4 matrix
/// accelerators); older Radeon parts and Instinct MI50 have no published
/// matrix figures in this catalog.
#[rustfmt::skip]
pub const GPUS: &[(&str, GpuFacts)] = &[
    // RX 5000 series (RDNA)
    ("Radeon RX 5600 XT", GpuFacts { series: "5000", chip: "Navi 10", arch: "RDNA",    compute_units: 36, stream_processors: Some(2304), vram_bytes: Some(6 << 30),  infinity_cache_bytes: None,      matrix_int8: false, matrix_fp16: false, year: 2020 }),
    ("Radeon RX 5700",    GpuFacts { series: "5000", chip: "Navi 10", arch: "RDNA",    compute_units: 36, stream_processors: Some(2304), vram_bytes: Some(8 << 30),  infinity_cache_bytes: None,      matrix_int8: false, matrix_fp16: false, year: 2019 }),
    ("Radeon RX 5700 XT", GpuFacts { series: "5000", chip: "Navi 10", arch: "RDNA",    compute_units: 40, stream_processors: Some(2560), vram_bytes: Some(8 << 30),  infinity_cache_bytes: None,      matrix_int8: false, matrix_fp16: false, year: 2019 }),
    // RX 6000 series (RDNA 2)
    ("Radeon RX 6500 XT", GpuFacts { series: "6000", chip: "Navi 24", arch: "RDNA 2",  compute_units: 16, stream_processors: Some(1024), vram_bytes: Some(4 << 30),  infinity_cache_bytes: Some(16 << 20), matrix_int8: false, matrix_fp16: false, year: 2022 }),
    ("Radeon RX 6600",    GpuFacts { series: "6000", chip: "Navi 23", arch: "RDNA 2",  compute_units: 28, stream_processors: Some(1792), vram_bytes: Some(8 << 30),  infinity_cache_bytes: Some(32 << 20), matrix_int8: false, matrix_fp16: false, year: 2021 }),
    ("Radeon RX 6600 XT", GpuFacts { series: "6000", chip: "Navi 23", arch: "RDNA 2",  compute_units: 32, stream_processors: Some(2048), vram_bytes: Some(8 << 30),  infinity_cache_bytes: Some(32 << 20), matrix_int8: false, matrix_fp16: false, year: 2021 }),
    ("Radeon RX 6650 XT", GpuFacts { series: "6000", chip: "Navi 23", arch: "RDNA 2",  compute_units: 32, stream_processors: Some(2048), vram_bytes: Some(8 << 30),  infinity_cache_bytes: Some(32 << 20), matrix_int8: false, matrix_fp16: false, year: 2022 }),
    ("Radeon RX 6700 XT", GpuFacts { series: "6000", chip: "Navi 22", arch: "RDNA 2",  compute_units: 40, stream_processors: Some(2560), vram_bytes: Some(12 << 30), infinity_cache_bytes: Some(96 << 20), matrix_int8: false, matrix_fp16: false, year: 2021 }),
    ("Radeon RX 6750 XT", GpuFacts { series: "6000", chip: "Navi 22", arch: "RDNA 2",  compute_units: 40, stream_processors: Some(2560), vram_bytes: Some(12 << 30), infinity_cache_bytes: Some(96 << 20), matrix_int8: false, matrix_fp16: false, year: 2022 }),
    ("Radeon RX 6800",    GpuFacts { series: "6000", chip: "Navi 21", arch: "RDNA 2",  compute_units: 60, stream_processors: Some(3840), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(128 << 20), matrix_int8: false, matrix_fp16: false, year: 2020 }),
    ("Radeon RX 6800 XT", GpuFacts { series: "6000", chip: "Navi 21", arch: "RDNA 2",  compute_units: 72, stream_processors: Some(4608), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(128 << 20), matrix_int8: false, matrix_fp16: false, year: 2020 }),
    ("Radeon RX 6900 XT", GpuFacts { series: "6000", chip: "Navi 21", arch: "RDNA 2",  compute_units: 80, stream_processors: Some(5120), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(128 << 20), matrix_int8: false, matrix_fp16: false, year: 2020 }),
    ("Radeon RX 6950 XT", GpuFacts { series: "6000", chip: "Navi 21", arch: "RDNA 2",  compute_units: 80, stream_processors: Some(5120), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(128 << 20), matrix_int8: false, matrix_fp16: false, year: 2022 }),
    // RX 7000 series (RDNA 3)
    ("Radeon RX 7600",    GpuFacts { series: "7000", chip: "Navi 33", arch: "RDNA 3",  compute_units: 32, stream_processors: Some(2048), vram_bytes: Some(8 << 30),  infinity_cache_bytes: Some(32 << 20), matrix_int8: true, matrix_fp16: true, year: 2023 }),
    ("Radeon RX 7600 XT", GpuFacts { series: "7000", chip: "Navi 33", arch: "RDNA 3",  compute_units: 32, stream_processors: Some(2048), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(32 << 20), matrix_int8: true, matrix_fp16: true, year: 2024 }),
    ("Radeon RX 7700 XT", GpuFacts { series: "7000", chip: "Navi 32", arch: "RDNA 3",  compute_units: 54, stream_processors: Some(3456), vram_bytes: Some(12 << 30), infinity_cache_bytes: Some(64 << 20), matrix_int8: true, matrix_fp16: true, year: 2023 }),
    ("Radeon RX 7800 XT", GpuFacts { series: "7000", chip: "Navi 32", arch: "RDNA 3",  compute_units: 60, stream_processors: Some(3840), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(64 << 20), matrix_int8: true, matrix_fp16: true, year: 2023 }),
    ("Radeon RX 7900 GRE", GpuFacts { series: "7000", chip: "Navi 31", arch: "RDNA 3", compute_units: 68, stream_processors: Some(4352), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(64 << 20), matrix_int8: true, matrix_fp16: true, year: 2024 }),
    ("Radeon RX 7900 XT", GpuFacts { series: "7000", chip: "Navi 31", arch: "RDNA 3",  compute_units: 84, stream_processors: Some(5376), vram_bytes: Some(20 << 30), infinity_cache_bytes: Some(80 << 20), matrix_int8: true, matrix_fp16: true, year: 2022 }),
    ("Radeon RX 7900 XTX", GpuFacts { series: "7000", chip: "Navi 31", arch: "RDNA 3", compute_units: 96, stream_processors: Some(6144), vram_bytes: Some(24 << 30), infinity_cache_bytes: Some(96 << 20), matrix_int8: true, matrix_fp16: true, year: 2022 }),
    // RX 9000 series (RDNA 4)
    ("Radeon RX 9060 XT 8GB", GpuFacts { series: "9000", chip: "Navi 44", arch: "RDNA 4", compute_units: 32, stream_processors: Some(2048), vram_bytes: Some(8 << 30), infinity_cache_bytes: Some(32 << 20), matrix_int8: true, matrix_fp16: true, year: 2025 }),
    ("Radeon RX 9060 XT 16GB", GpuFacts { series: "9000", chip: "Navi 44", arch: "RDNA 4", compute_units: 32, stream_processors: Some(2048), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(32 << 20), matrix_int8: true, matrix_fp16: true, year: 2025 }),
    ("Radeon RX 9070",    GpuFacts { series: "9000", chip: "Navi 48", arch: "RDNA 4",  compute_units: 56, stream_processors: Some(3584), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(64 << 20), matrix_int8: true, matrix_fp16: true, year: 2025 }),
    ("Radeon RX 9070 XT", GpuFacts { series: "9000", chip: "Navi 48", arch: "RDNA 4",  compute_units: 64, stream_processors: Some(4096), vram_bytes: Some(16 << 30), infinity_cache_bytes: Some(64 << 20), matrix_int8: true, matrix_fp16: true, year: 2025 }),
    // Instinct accelerators (CDNA); Matrix Core parts
    ("Instinct MI50",     GpuFacts { series: "Instinct", chip: "Vega 20", arch: "GCN 5.1", compute_units: 60, stream_processors: Some(3840), vram_bytes: Some(16 << 30), infinity_cache_bytes: None, matrix_int8: false, matrix_fp16: false, year: 2019 }),
    ("Instinct MI100",    GpuFacts { series: "Instinct", chip: "Arcturus", arch: "CDNA",   compute_units: 120, stream_processors: None, vram_bytes: Some(32 << 30), infinity_cache_bytes: None, matrix_int8: true, matrix_fp16: true, year: 2020 }),
    ("Instinct MI250X",   GpuFacts { series: "Instinct", chip: "Aldebaran", arch: "CDNA 2", compute_units: 220, stream_processors: Some(14080), vram_bytes: Some(128 << 30), infinity_cache_bytes: None, matrix_int8: true, matrix_fp16: true, year: 2021 }),
    ("Instinct MI300A",   GpuFacts { series: "Instinct", chip: "Aqua Vanjaram", arch: "CDNA 3", compute_units: 228, stream_processors: None, vram_bytes: Some(128 << 30), infinity_cache_bytes: None, matrix_int8: true, matrix_fp16: true, year: 2023 }),
    ("Instinct MI300X",   GpuFacts { series: "Instinct", chip: "Aqua Vanjaram", arch: "CDNA 3", compute_units: 304, stream_processors: None, vram_bytes: Some(192 << 30), infinity_cache_bytes: None, matrix_int8: true, matrix_fp16: true, year: 2023 }),
];

/// Per-GPU lookup. Unknown SKUs return None; the catalog never guesses.
pub fn facts_for(gpu: &str) -> Option<&'static GpuFacts> {
    GPUS.iter()
        .find(|(name, _)| *name == gpu)
        .map(|(_, facts)| facts)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// AMD HIP hardware (Radeon RX gaming GPUs and Instinct accelerators).
    AmdHip,
    CrossPlatform,
    Browser,
    Node,
}

/// Explicitly reported host facilities required by this lowering. The default
/// is deliberately unsupported until capabilities are supplied.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RuntimeCapabilities {
    /// Host reports a HIP-capable device is present and addressable.
    pub hip_device: bool,
    /// Host provides the HIP runtime API surface.
    pub hip_runtime_api: bool,
}

/// Declared kernel class requested from the GPU plan. This label is not a
/// kernel graph or model payload; matrix support describes the precision
/// path, and the artifact does not execute a kernel.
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
pub struct AmdGpuDeclaration {
    /// Exact GPU name from the catalog; unknown names never normalize.
    pub gpu: String,
    /// General HIP work is available across the catalog; Int8 matrix work
    /// requires AMD-published matrix capability for the selected SKU.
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
pub struct AmdGpuIr {
    gpu: String,
    workload: KernelWorkload,
    workgroup_size: u32,
    workgroups: u32,
    max_lds_bytes: u64,
    facts: &'static GpuFacts,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmdGpuDiagnostic {
    BadGpu,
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

impl fmt::Display for AmdGpuDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadGpu => "GPU is not in the AMD Radeon catalog",
            Self::WorkgroupSizeZero => "workgroup size must be positive",
            Self::WorkgroupSizeNotPowerOfTwo => "workgroup size must be a power of two",
            Self::WorkgroupSizeTooLarge => "workgroup size exceeds the HIP limit of 1024",
            Self::WorkgroupsZero => "workgroup count must be positive",
            Self::WorkgroupsTooLarge => "workgroup count exceeds the supported bound",
            Self::LdsBytesZero => "local data share bound must be positive",
            Self::LdsBytesTooLarge => "local data share bound exceeds the supported bound",
            Self::ThreadCountOverflow => "total thread count does not fit the supported bound",
            Self::UnsupportedTarget => "AMD Radeon accelerator supports only HIP targets",
            Self::UnsupportedAccelerator => {
                "GPU has no documented Int8 matrix acceleration for this workload"
            }
            Self::MissingHipDevice => "target runtime must report a HIP device",
            Self::MissingHipRuntimeApi => "target runtime must provide the HIP runtime API",
        })
    }
}

impl std::error::Error for AmdGpuDiagnostic {}

/// Negotiated accelerator design and source text. The artifact is a plan and
/// a factory definition; successful construction is not proof that a GPU ran
/// the launch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmdGpuArtifact {
    pub contract: &'static str,
    pub recipe_version: &'static str,
    pub canonical_ir: String,
    pub source: String,
}

impl AmdGpuDeclaration {
    pub fn normalize(self) -> Result<AmdGpuIr, AmdGpuDiagnostic> {
        let facts = facts_for(&self.gpu).ok_or(AmdGpuDiagnostic::BadGpu)?;
        let plan = crate::amd_gpu_runtime::HipLaunchPlan::new(
            self.workgroup_size,
            self.workgroups,
            self.max_lds_bytes,
        )
        .map_err(|error| match error {
            crate::amd_gpu_runtime::HipError::ZeroWorkgroupSize => {
                AmdGpuDiagnostic::WorkgroupSizeZero
            }
            crate::amd_gpu_runtime::HipError::WorkgroupSizeNotPowerOfTwo => {
                AmdGpuDiagnostic::WorkgroupSizeNotPowerOfTwo
            }
            crate::amd_gpu_runtime::HipError::WorkgroupSizeTooLarge => {
                AmdGpuDiagnostic::WorkgroupSizeTooLarge
            }
            crate::amd_gpu_runtime::HipError::ZeroWorkgroups => AmdGpuDiagnostic::WorkgroupsZero,
            crate::amd_gpu_runtime::HipError::WorkgroupsTooLarge => {
                AmdGpuDiagnostic::WorkgroupsTooLarge
            }
            crate::amd_gpu_runtime::HipError::ZeroLdsBytes => AmdGpuDiagnostic::LdsBytesZero,
            crate::amd_gpu_runtime::HipError::LdsBytesTooLarge => {
                AmdGpuDiagnostic::LdsBytesTooLarge
            }
            crate::amd_gpu_runtime::HipError::ThreadCountOverflow => {
                AmdGpuDiagnostic::ThreadCountOverflow
            }
        })?;
        debug_assert_eq!(plan.workgroup_size(), self.workgroup_size);
        debug_assert_eq!(plan.workgroups(), self.workgroups);
        debug_assert_eq!(plan.max_lds_bytes(), self.max_lds_bytes);
        Ok(AmdGpuIr {
            gpu: self.gpu,
            workload: self.workload,
            workgroup_size: self.workgroup_size,
            workgroups: self.workgroups,
            max_lds_bytes: self.max_lds_bytes,
            facts,
        })
    }
}

impl AmdGpuIr {
    pub fn gpu(&self) -> &str {
        &self.gpu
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

    pub fn facts(&self) -> &'static GpuFacts {
        self.facts
    }

    fn canonical(&self) -> String {
        let sp = self
            .facts
            .stream_processors
            .map(|sp| sp.to_string())
            .unwrap_or_else(|| "unpublished".to_string());
        let vram_gib = self
            .facts
            .vram_bytes
            .map(|bytes| (bytes >> 30).to_string())
            .unwrap_or_else(|| "unpublished".to_string());
        let ic_mib = self
            .facts
            .infinity_cache_bytes
            .map(|bytes| (bytes >> 20).to_string())
            .unwrap_or_else(|| "none".to_string());
        format!(
            "contract={CONTRACT}\nrecipe_version={RECIPE_VERSION}\ntarget=amd_hip\ngpu={}\nchip={}\narch={}\ncompute_units={}\nstream_processors={sp}\nvram_gib={vram_gib}\ninfinity_cache_mib={ic_mib}\nmatrix_int8={}\nmatrix_fp16={}\nworkload={}\nyear={}\nworkgroup_size={}\nworkgroups={}\ntotal_threads={}\nmax_lds_bytes={}\nexecution=none_attempted\n",
            self.gpu,
            self.facts.chip,
            self.facts.arch,
            self.facts.compute_units,
            self.facts.matrix_int8,
            self.facts.matrix_fp16,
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
    ) -> Result<AmdGpuArtifact, AmdGpuDiagnostic> {
        if target != Target::AmdHip {
            return Err(AmdGpuDiagnostic::UnsupportedTarget);
        }
        if !capabilities.hip_device {
            return Err(AmdGpuDiagnostic::MissingHipDevice);
        }
        if !capabilities.hip_runtime_api {
            return Err(AmdGpuDiagnostic::MissingHipRuntimeApi);
        }
        if self.workload == KernelWorkload::Int8Matrix && !self.facts.matrix_int8 {
            return Err(AmdGpuDiagnostic::UnsupportedAccelerator);
        }
        Ok(AmdGpuArtifact {
            contract: CONTRACT,
            recipe_version: RECIPE_VERSION,
            canonical_ir: self.canonical(),
            source: format!(
                "// {CONTRACT}; recipe={RECIPE_VERSION}; {} plan only, no kernel launch is attempted.\npub fn make_launch_plan() -> Result<crate::amd_gpu_runtime::HipLaunchPlan, crate::amd_gpu_runtime::HipError> {{\n    crate::amd_gpu_runtime::HipLaunchPlan::new({}u32, {}u32, {}u64)\n}}\n",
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

    fn declaration(gpu: &str, workgroup_size: u32, workgroups: u32) -> AmdGpuDeclaration {
        AmdGpuDeclaration {
            gpu: gpu.to_string(),
            workload: KernelWorkload::Int8Matrix,
            workgroup_size,
            workgroups,
            max_lds_bytes: 4096,
        }
    }

    fn first_matrix_gpu() -> &'static str {
        // Tests lower launch plans for Int8-delegated work, so start from the
        // first catalog entry with documented matrix acceleration.
        GPUS.iter()
            .find(|(_, facts)| facts.matrix_int8)
            .map(|(name, _)| *name)
            .expect("catalog must contain a matrix-capable GPU")
    }

    #[test]
    fn catalog_entries_have_consistent_facts() {
        assert!(!GPUS.is_empty(), "catalog must not be empty");
        let mut seen = std::collections::BTreeSet::new();
        for (name, facts) in GPUS {
            assert!(seen.insert(*name), "duplicate GPU {name}");
            assert!(matches!(
                facts.series,
                "5000" | "6000" | "7000" | "9000" | "Instinct"
            ));
            assert!(facts.compute_units > 0);
            assert!((2016..=2030).contains(&facts.year));
            assert!(!facts.chip.is_empty());
            if facts.matrix_int8 {
                assert!(
                    facts.matrix_fp16,
                    "Int8 matrix acceleration implies FP16 matrix acceleration for {name}"
                );
            } else {
                assert!(
                    !facts.matrix_fp16,
                    "FP16 matrix acceleration implies Int8 matrix acceleration for {name}"
                );
            }
            if let Some(sp) = facts.stream_processors {
                assert_eq!(sp, facts.compute_units * 64, "stream processors for {name}");
            }
        }
        // Series blocks appear in ascending order and never interleave.
        let series_order: Vec<&str> = GPUS.iter().map(|(_, f)| f.series).collect();
        let mut compact: Vec<&str> = series_order.clone();
        compact.dedup();
        assert_eq!(
            compact,
            ["5000", "6000", "7000", "9000", "Instinct"]
                .iter()
                .copied()
                .filter(|s| GPUS.iter().any(|(_, f)| f.series == *s))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn declaration_normalizes_and_lowers_deterministically() {
        let gpu = first_matrix_gpu();
        let ir = declaration(gpu, 256, 8).normalize().unwrap();
        assert_eq!(ir.workgroup_size(), 256);
        assert_eq!(ir.workgroups(), 8);
        assert_eq!(ir.total_threads(), 2048);
        let first = ir.lower_checked(Target::AmdHip, CAPABILITIES).unwrap();
        let second = ir.lower_checked(Target::AmdHip, CAPABILITIES).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.contract, CONTRACT);
        assert!(first.canonical_ir.contains("target=amd_hip\n"));
        assert!(first.canonical_ir.contains("workgroup_size=256\n"));
        assert!(first.canonical_ir.contains("total_threads=2048\n"));
        assert!(first.canonical_ir.contains("execution=none_attempted\n"));
        assert!(first
            .source
            .contains("HipLaunchPlan::new(256u32, 8u32, 4096u64)"));
    }

    #[test]
    fn rejects_unknown_gpus_and_bad_bounds() {
        assert_eq!(
            declaration("Radeon FFT", 256, 8).normalize(),
            Err(AmdGpuDiagnostic::BadGpu)
        );
        let gpu = first_matrix_gpu();
        assert_eq!(
            declaration(gpu, 0, 8).normalize(),
            Err(AmdGpuDiagnostic::WorkgroupSizeZero)
        );
        assert_eq!(
            declaration(gpu, 63, 8).normalize(),
            Err(AmdGpuDiagnostic::WorkgroupSizeNotPowerOfTwo)
        );
        assert_eq!(
            declaration(gpu, MAX_WORKGROUP_SIZE * 2, 8).normalize(),
            Err(AmdGpuDiagnostic::WorkgroupSizeTooLarge)
        );
        assert_eq!(
            declaration(gpu, 256, 0).normalize(),
            Err(AmdGpuDiagnostic::WorkgroupsZero)
        );
        assert_eq!(
            declaration(gpu, 256, MAX_WORKGROUPS + 1).normalize(),
            Err(AmdGpuDiagnostic::WorkgroupsTooLarge)
        );
        let mut zero_lds = declaration(gpu, 256, 8);
        zero_lds.max_lds_bytes = 0;
        assert_eq!(zero_lds.normalize(), Err(AmdGpuDiagnostic::LdsBytesZero));
        let mut huge_lds = declaration(gpu, 256, 8);
        huge_lds.max_lds_bytes = MAX_LDS_BYTES + 1;
        assert_eq!(
            huge_lds.normalize(),
            Err(AmdGpuDiagnostic::LdsBytesTooLarge)
        );
        assert!(declaration(gpu, MAX_WORKGROUP_SIZE, MAX_WORKGROUPS)
            .normalize()
            .is_ok());
    }

    #[test]
    fn negotiation_rejects_other_targets_and_missing_facilities() {
        let gpu = first_matrix_gpu();
        let ir = declaration(gpu, 256, 8).normalize().unwrap();
        for target in [Target::CrossPlatform, Target::Browser, Target::Node] {
            assert_eq!(
                ir.lower_checked(target, CAPABILITIES),
                Err(AmdGpuDiagnostic::UnsupportedTarget)
            );
        }
        for (missing, expected) in [
            (
                RuntimeCapabilities {
                    hip_device: false,
                    ..CAPABILITIES
                },
                AmdGpuDiagnostic::MissingHipDevice,
            ),
            (
                RuntimeCapabilities {
                    hip_runtime_api: false,
                    ..CAPABILITIES
                },
                AmdGpuDiagnostic::MissingHipRuntimeApi,
            ),
        ] {
            assert_eq!(ir.lower_checked(Target::AmdHip, missing), Err(expected));
        }
    }

    #[test]
    fn every_gpu_with_matrix_cores_lowers_and_non_matrix_silicon_fails_closed() {
        let mut lowered = 0;
        for (name, facts) in GPUS {
            let ir = declaration(name, 64, 2).normalize().unwrap();
            if !facts.matrix_int8 {
                assert_eq!(
                    ir.lower_checked(Target::AmdHip, CAPABILITIES),
                    Err(AmdGpuDiagnostic::UnsupportedAccelerator)
                );
                continue;
            }
            ir.lower_checked(Target::AmdHip, CAPABILITIES).unwrap();
            lowered += 1;
        }
        assert!(lowered > 0, "catalog must lower at least one GPU");
    }

    #[test]
    fn generated_factory_compiles_and_runs_against_amd_runtime() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        use std::time::{SystemTime, UNIX_EPOCH};

        let gpu = first_matrix_gpu();
        let artifact = declaration(gpu, 128, 3)
            .normalize()
            .unwrap()
            .lower_checked(Target::AmdHip, CAPABILITIES)
            .unwrap();
        let runtime_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/amd_gpu_runtime.rs");
        assert!(runtime_path.is_file());
        let harness = format!(
            "#[path = {runtime_path:?}]\nmod amd_gpu_runtime;\n{}\nfn main() {{\n    let plan = make_launch_plan().expect(\"factory should construct plan\");\n    assert_eq!(plan.workgroup_size(), 128);\n    assert_eq!(plan.workgroups(), 3);\n    assert_eq!(plan.total_threads(), 384);\n    assert_eq!(plan.max_lds_bytes(), 4096);\n}}\n",
            artifact.source
        );
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let output_path = std::env::temp_dir().join(format!(
            "goya-generated-amd-gpu-factory-{}-{nonce}",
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

#[cfg(test)]
mod provenance_tests {
    use super::*;

    #[test]
    fn provenance_covers_audited_facts_and_validates() {
        let catalog = provenance();
        catalog
            .validate()
            .expect("provenance catalog must validate");
        assert_eq!(catalog.records.len(), 11);
        assert!(catalog.records.iter().all(|record| {
            record.qualification == crate::catalog::provenance::QualificationStatus::SourceVerified
        }));
        assert!(catalog.records.iter().any(|record| {
            record.subject_id == "Radeon RX 9070" && record.fact == "compute_units=56"
        }));
    }
}
