//! Family-level negotiation for the GSSH/5 resolver.
//!
//! Split out of the resolver facade to keep each file within the
//! architecture-health budget; the public surface lives in the parent
//! module.

use super::{negotiation_failed, Directive, Gssh5Diagnostic, Resolution, Workload};
use crate::registry::HostProfile;

/// Family-level negotiation. For catalog-backed families the resolver
/// constructs the canonical minimal declaration per catalog row in catalog
/// order and returns on the first row that normalizes and lowers against
/// the host's facilities; `sample` records that row. Catalog-less families
/// negotiate on one minimal declaration against their facilities alone and
/// record an empty `sample`. Contracts with no resolver support are
/// resolution-ineligible and return `GY-E1020`.
#[allow(clippy::too_many_lines)]
pub(super) fn negotiate_family(
    contract: &'static str,
    platform: &'static str,
    feature: &str,
    directive: Directive,
    workload: Workload,
    host: &HostProfile,
) -> Result<Resolution, Gssh5Diagnostic> {
    let delegated = matches!(workload, Workload::Delegated);
    match contract {
        // ------------------------------------------------------------------
        // Catalog-backed GPU families.
        // ------------------------------------------------------------------
        crate::nvidia_accelerator_caprichio::CONTRACT => {
            let mut facilities = host.nvidia_cuda_host;
            facilities.int8_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::nvidia_accelerator_caprichio::GPUS {
                let declaration = crate::nvidia_accelerator_caprichio::NvidiaCudaDeclaration {
                    gpu: (*name).to_string(),
                    threads_per_block: 64,
                    blocks: 1,
                    max_shared_mem_bytes: 4096,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.nvidia_cuda_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "nvidia-cuda-checked-launch-plan",
                            recipe_version: crate::nvidia_accelerator_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::amd_gpu_caprichio::CONTRACT => {
            let kernel_workload = match workload {
                Workload::Delegated => crate::amd_gpu_caprichio::KernelWorkload::Int8Matrix,
                Workload::General => crate::amd_gpu_caprichio::KernelWorkload::GeneralCompute,
            };
            let mut reason = String::new();
            for (name, _) in crate::amd_gpu_caprichio::GPUS {
                let declaration = crate::amd_gpu_caprichio::AmdGpuDeclaration {
                    gpu: (*name).to_string(),
                    workload: kernel_workload,
                    workgroup_size: 64,
                    workgroups: 1,
                    max_lds_bytes: 4096,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.amd_gpu_target, host.amd_gpu_host))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "amd-radeon-checked-launch-plan",
                            recipe_version: crate::amd_gpu_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::amd_apu_gpu_caprichio::CONTRACT => {
            let kernel_workload = match workload {
                Workload::Delegated => crate::amd_apu_gpu_caprichio::KernelWorkload::Int8Matrix,
                Workload::General => crate::amd_apu_gpu_caprichio::KernelWorkload::GeneralCompute,
            };
            let mut reason = String::new();
            for (name, _) in crate::amd_apu_gpu_caprichio::GENERATIONS {
                let declaration = crate::amd_apu_gpu_caprichio::AmdApuGpuDeclaration {
                    apu: (*name).to_string(),
                    workload: kernel_workload,
                    workgroup_size: 64,
                    workgroups: 1,
                    max_lds_bytes: 4096,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.amd_apu_gpu_target, host.amd_apu_gpu_host))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "amd-apu-igpu-checked-launch-plan",
                            recipe_version: crate::amd_apu_gpu_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::intel_gpu_caprichio::CONTRACT => {
            let mut facilities = host.intel_gpu_host;
            facilities.int8_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::intel_gpu_caprichio::GPUS {
                let declaration = crate::intel_gpu_caprichio::IntelGpuDeclaration {
                    gpu: (*name).to_string(),
                    workgroup_size: 64,
                    workgroups: 1,
                    max_slm_bytes: 4096,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.intel_gpu_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "intel-xe-checked-launch-plan",
                            recipe_version: crate::intel_gpu_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        // ------------------------------------------------------------------
        // Catalog-backed SoC neural families (Android NPU namespace).
        // ------------------------------------------------------------------
        crate::snapdragon_accelerator_caprichio::CONTRACT => {
            let mut facilities = host.snapdragon_accelerator_host;
            facilities.int8_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::snapdragon_accelerator_caprichio::GENERATIONS {
                let declaration =
                    crate::snapdragon_accelerator_caprichio::SnapdragonAcceleratorDeclaration {
                        soc: (*name).to_string(),
                        layers: 1,
                        batch: 1,
                        max_weight_bytes: 4096,
                    };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.snapdragon_accelerator_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "snapdragon-hexagon-bounded-delegate-plan",
                            recipe_version: crate::snapdragon_accelerator_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::exynos_accelerator_caprichio::CONTRACT => {
            let mut facilities = host.exynos_accelerator_host;
            facilities.int8_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::exynos_accelerator_caprichio::GENERATIONS {
                let declaration =
                    crate::exynos_accelerator_caprichio::ExynosAcceleratorDeclaration {
                        soc: (*name).to_string(),
                        layers: 1,
                        batch: 1,
                        max_weight_bytes: 4096,
                    };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.exynos_accelerator_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "exynos-npu-bounded-delegate-plan",
                            recipe_version: crate::exynos_accelerator_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::mediatek_accelerator_caprichio::CONTRACT => {
            let mut facilities = host.mediatek_neural_accel_host;
            facilities.int8_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::mediatek_accelerator_caprichio::GENERATIONS {
                let declaration =
                    crate::mediatek_accelerator_caprichio::MediaTekAcceleratorDeclaration {
                        soc: (*name).to_string(),
                        layers: 1,
                        batch: 1,
                        max_weight_bytes: 4096,
                    };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.mediatek_neural_accel_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "mediatek-npu-bounded-delegate-plan",
                            recipe_version: crate::mediatek_accelerator_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::tensor_accelerator_caprichio::CONTRACT => {
            let mut facilities = host.tensor_neural_accel_host;
            facilities.int8_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::tensor_accelerator_caprichio::GENERATIONS {
                let declaration =
                    crate::tensor_accelerator_caprichio::TensorAcceleratorDeclaration {
                        soc: (*name).to_string(),
                        layers: 1,
                        batch: 1,
                        max_weight_bytes: 4096,
                    };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.tensor_neural_accel_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "tensor-npu-bounded-delegate-plan",
                            recipe_version: crate::tensor_accelerator_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::kirin_accelerator_caprichio::CONTRACT => {
            let mut facilities = host.kirin_neural_accel_host;
            facilities.int8_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::kirin_accelerator_caprichio::GENERATIONS {
                let declaration = crate::kirin_accelerator_caprichio::KirinAcceleratorDeclaration {
                    soc: (*name).to_string(),
                    layers: 1,
                    batch: 1,
                    max_weight_bytes: 4096,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.kirin_neural_accel_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "kirin-npu-bounded-delegate-plan",
                            recipe_version: crate::kirin_accelerator_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        // ------------------------------------------------------------------
        // Catalog-backed Apple neural families.
        // ------------------------------------------------------------------
        crate::apple_a_caprichio::CONTRACT => {
            let mut facilities = host.apple_a_accelerator_host;
            facilities.fp16_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::apple_a_caprichio::GENERATIONS {
                let declaration = crate::apple_a_caprichio::AppleADeclaration {
                    chip: (*name).to_string(),
                    layers: 1,
                    batch: 1,
                    max_weight_bytes: 4096,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.apple_a_accelerator_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "apple-a-ane-bounded-delegate-plan",
                            recipe_version: crate::apple_a_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::apple_m_caprichio::CONTRACT => {
            let mut facilities = host.apple_m_accelerator_host;
            facilities.fp16_model = delegated;
            let mut reason = String::new();
            for (name, _) in crate::apple_m_caprichio::GENERATIONS {
                let declaration = crate::apple_m_caprichio::AppleMDeclaration {
                    chip: (*name).to_string(),
                    layers: 1,
                    batch: 1,
                    max_weight_bytes: 4096,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.apple_m_accelerator_target, facilities))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "apple-m-ane-bounded-delegate-plan",
                            recipe_version: crate::apple_m_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        // ------------------------------------------------------------------
        // Catalog-backed CPU families. No model facility: they negotiate
        // identically under both workload classes.
        // ------------------------------------------------------------------
        crate::amd_desktop_caprichio::CONTRACT => {
            let mut reason = String::new();
            for (name, _) in crate::amd_desktop_caprichio::GENERATIONS {
                let declaration = crate::amd_desktop_caprichio::AmdDesktopDeclaration {
                    cpu: (*name).to_string(),
                    worker_threads: 1,
                    batch: 1,
                    workspace_bytes: 4096,
                    isa: crate::amd_desktop_caprichio::Isa::Sse3,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.amd_desktop_target, host.amd_desktop_host))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "amd-desktop-bounded-worker-plan",
                            recipe_version: crate::amd_desktop_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::amd_apu_caprichio::CONTRACT => {
            let mut reason = String::new();
            for (name, _) in crate::amd_apu_caprichio::GENERATIONS {
                let declaration = crate::amd_apu_caprichio::AmdApuDeclaration {
                    apu: (*name).to_string(),
                    worker_threads: 1,
                    batch: 1,
                    workspace_bytes: 4096,
                    isa: crate::amd_apu_caprichio::Isa::Sse3,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.amd_apu_target, host.amd_apu_host))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "amd-apu-bounded-worker-plan",
                            recipe_version: crate::amd_apu_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::amd_threadripper_caprichio::CONTRACT => {
            let mut reason = String::new();
            for (name, _) in crate::amd_threadripper_caprichio::GENERATIONS {
                let declaration = crate::amd_threadripper_caprichio::AmdThreadripperDeclaration {
                    cpu: (*name).to_string(),
                    worker_threads: 1,
                    batch: 1,
                    workspace_bytes: 4096,
                    isa: crate::amd_threadripper_caprichio::Isa::Sse3,
                };
                match declaration.normalize().and_then(|ir| {
                    ir.lower_checked(host.amd_threadripper_target, host.amd_threadripper_host)
                }) {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "amd-threadripper-bounded-worker-plan",
                            recipe_version: crate::amd_threadripper_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::amd_epyc_caprichio::CONTRACT => {
            let mut reason = String::new();
            for (name, _) in crate::amd_epyc_caprichio::GENERATIONS {
                let declaration = crate::amd_epyc_caprichio::AmdEpycDeclaration {
                    cpu: (*name).to_string(),
                    worker_threads: 1,
                    batch: 1,
                    workspace_bytes: 4096,
                    isa: crate::amd_epyc_caprichio::Isa::Sse3,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.amd_epyc_target, host.amd_epyc_host))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "amd-epyc-bounded-worker-plan",
                            recipe_version: crate::amd_epyc_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::intel_desktop_caprichio::CONTRACT => {
            let mut reason = String::new();
            for (name, _) in crate::intel_desktop_caprichio::GENERATIONS {
                let declaration = crate::intel_desktop_caprichio::IntelDesktopDeclaration {
                    cpu: (*name).to_string(),
                    worker_threads: 1,
                    batch: 1,
                    workspace_bytes: 4096,
                    isa: crate::intel_desktop_caprichio::Isa::Sse3,
                };
                match declaration.normalize().and_then(|ir| {
                    ir.lower_checked(host.intel_desktop_target, host.intel_desktop_host)
                }) {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "intel-desktop-bounded-worker-plan",
                            recipe_version: crate::intel_desktop_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::intel_mobile_caprichio::CONTRACT => {
            let mut reason = String::new();
            for (name, _) in crate::intel_mobile_caprichio::GENERATIONS {
                let declaration = crate::intel_mobile_caprichio::IntelMobileDeclaration {
                    cpu: (*name).to_string(),
                    worker_threads: 1,
                    batch: 1,
                    workspace_bytes: 4096,
                    isa: crate::intel_mobile_caprichio::Isa::Sse3,
                };
                match declaration.normalize().and_then(|ir| {
                    ir.lower_checked(host.intel_mobile_target, host.intel_mobile_host)
                }) {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "intel-mobile-bounded-worker-plan",
                            recipe_version: crate::intel_mobile_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        crate::intel_xeon_caprichio::CONTRACT => {
            let mut reason = String::new();
            for (name, _) in crate::intel_xeon_caprichio::GENERATIONS {
                let declaration = crate::intel_xeon_caprichio::IntelXeonDeclaration {
                    cpu: (*name).to_string(),
                    worker_threads: 1,
                    batch: 1,
                    workspace_bytes: 4096,
                    isa: crate::intel_xeon_caprichio::Isa::Sse3,
                };
                match declaration
                    .normalize()
                    .and_then(|ir| ir.lower_checked(host.intel_xeon_target, host.intel_xeon_host))
                {
                    Ok(artifact) => {
                        return Ok(Resolution {
                            platform,
                            feature: feature.to_string(),
                            directive,
                            contract,
                            recipe: "intel-xeon-bounded-worker-plan",
                            recipe_version: crate::intel_xeon_caprichio::RECIPE_VERSION,
                            sample: (*name).to_string(),
                            canonical_ir: artifact.canonical_ir,
                        });
                    }
                    Err(error) => reason = error.to_string(),
                }
            }
            Err(negotiation_failed(contract, reason))
        }
        // ------------------------------------------------------------------
        // Catalog-less families. Facilities-only negotiation, empty sample.
        // ------------------------------------------------------------------
        crate::CONTRACT => {
            let declaration = crate::NetworkDeclaration {
                timeout_ms: 5000,
                concurrency: 1,
                retries: 0,
                offline_queue: false,
            };
            let recipe = match host.network_target {
                crate::Target::Browser => "browser-fetch",
                crate::Target::Node => "node-fetch",
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.network_target, host.network_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe,
                    recipe_version: crate::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::storage::CONTRACT => {
            let declaration = crate::storage::StorageDeclaration {
                namespace: "goya.gssh5".to_string(),
                max_value_bytes: 4096,
                durability: crate::storage::Durability::BestEffort,
                multi_key_transactions: false,
                encryption_at_rest: false,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower(host.storage_target, host.storage_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: artifact.recipe,
                    recipe_version: crate::storage::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::memory_caprichio::CONTRACT => {
            let declaration = crate::memory_caprichio::MemoryDeclaration {
                max_total_bytes: 4096,
                max_buffer_bytes: 4096,
                max_buffers: 1,
                max_owners: 1,
                shared_across_processes: false,
                persistent: false,
                hardware_backed: false,
                zero_copy: false,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower(host.memory_target, host.memory_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: artifact.recipe,
                    recipe_version: crate::memory_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::compute_caprichio::CONTRACT => {
            let declaration = crate::compute_caprichio::QueueDeclaration { capacity: 1 };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.compute_target, host.compute_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: "process-local-bounded-fifo-queue",
                    recipe_version: crate::compute_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::data_caprichio::CONTRACT => {
            let declaration = crate::data_caprichio::Declaration {
                max_payload_bytes: 4096,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.data_host))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: crate::data_caprichio::RECIPE,
                    recipe_version: crate::data_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::checksum_caprichio::CONTRACT => {
            let declaration = crate::checksum_caprichio::Declaration {
                algorithm: crate::checksum_caprichio::Algorithm::Fnv1a64,
                require_cryptographic_security: false,
                require_collision_resistance: false,
                require_authentication: false,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.checksum_host))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: crate::checksum_caprichio::RECIPE,
                    recipe_version: crate::checksum_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::stream_caprichio::CONTRACT => {
            let declaration = crate::stream_caprichio::StreamDeclaration {
                max_buffered_bytes: 4096,
                max_chunks: 1,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.stream_target, host.stream_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: "process-local-bounded-byte-stream",
                    recipe_version: crate::stream_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::compression_caprichio::CONTRACT => {
            let declaration = crate::compression_caprichio::Declaration {
                max_output_bytes: 4096,
                max_encoded_bytes: 8192,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.compression_target, host.compression_host))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: crate::compression_caprichio::RECIPE,
                    recipe_version: crate::compression_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::batching_caprichio::CONTRACT => {
            let declaration = crate::batching_caprichio::BatchDeclaration {
                max_items: 1,
                max_batch_bytes: 4096,
                max_item_bytes: 4096,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.batching_target, host.batching_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: "process-local-bounded-batch-builder",
                    recipe_version: crate::batching_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::deadline_caprichio::CONTRACT => {
            let declaration = crate::deadline_caprichio::DeadlineDeclaration { duration_ms: 1 };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.deadline_target, host.deadline_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: "cooperative-process-local-monotonic-deadline",
                    recipe_version: crate::deadline_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::direct_tuning_caprichio::CONTRACT => {
            let declaration = crate::direct_tuning_caprichio::DirectTuningDeclaration {
                channel: 1,
                preview_only: false,
            };
            match declaration.normalize().and_then(|ir| {
                ir.lower_checked(host.direct_tuning_target, host.direct_tuning_runtime)
            }) {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: "process-local-direct-tuning-relay",
                    recipe_version: crate::direct_tuning_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::csv_caprichio::CONTRACT => {
            let declaration = crate::csv_caprichio::Declaration {
                delimiter: b',',
                max_total_bytes: 4096,
                max_records: 1,
                max_cells: 1,
                max_fields_per_record: 1,
                max_field_bytes: 512,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.csv_target, host.csv_host))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: crate::csv_caprichio::RECIPE,
                    recipe_version: crate::csv_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::progress_caprichio::CONTRACT => {
            let declaration = crate::progress_caprichio::ProgressDeclaration { total: 1 };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.progress_target, host.progress_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: "process-local-fixed-total-progress",
                    recipe_version: crate::progress_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::retry_caprichio::CONTRACT => {
            let declaration = crate::retry_caprichio::RetryDeclaration {
                max_attempts: 1,
                initial_delay_ms: 1,
                max_delay_ms: 1,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.retry_target, host.retry_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: "process-local-bounded-retry-policy",
                    recipe_version: crate::retry_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::filesystem_caprichio::CONTRACT => {
            let declaration = crate::filesystem_caprichio::ReadDeclaration { max_bytes: 4096 };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.filesystem_target, host.filesystem_host))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: crate::filesystem_caprichio::RECIPE,
                    recipe_version: crate::filesystem_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::priority_caprichio::CONTRACT => {
            let declaration = crate::priority_caprichio::Declaration {
                max_items: 1,
                max_total_bytes: 4096,
                max_item_bytes: 1024,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.priority_target, host.priority_host))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: crate::priority_caprichio::RECIPE,
                    recipe_version: crate::priority_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::parallelism_caprichio::CONTRACT => {
            let declaration = crate::parallelism_caprichio::ParallelismDeclaration {
                max_items: 1,
                max_concurrency: 1,
            };
            match declaration
                .normalize()
                .and_then(|ir| ir.lower_checked(host.parallelism_target, host.parallelism_runtime))
            {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: "bounded-process-local-parallel-executor",
                    recipe_version: crate::parallelism_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        crate::input_validation_caprichio::CONTRACT => {
            let declaration = crate::input_validation_caprichio::Declaration {
                min_bytes: 1,
                max_bytes: 16,
                allowed: crate::input_validation_caprichio::AllowedAscii::Digits,
            };
            match declaration.normalize().and_then(|ir| {
                ir.lower_checked(host.input_validation_target, host.input_validation_host)
            }) {
                Ok(artifact) => Ok(Resolution {
                    platform,
                    feature: feature.to_string(),
                    directive,
                    contract,
                    recipe: crate::input_validation_caprichio::RECIPE,
                    recipe_version: crate::input_validation_caprichio::RECIPE_VERSION,
                    sample: String::new(),
                    canonical_ir: artifact.canonical_ir,
                }),
                Err(error) => Err(negotiation_failed(contract, error.to_string())),
            }
        }
        // Registered but resolution-ineligible (D17): no resolver support in
        // this profile. The GY-E1020 code covers registered-but-ineligible
        // contracts per the spec's refusal table.
        _ => Err(Gssh5Diagnostic::UnknownCapability(contract.to_string())),
    }
}
