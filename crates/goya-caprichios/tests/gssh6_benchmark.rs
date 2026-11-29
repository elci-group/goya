//! Manual GSSH/6 negotiation and catalog microbenchmarks. No timing threshold
//! is asserted. Results are printed as structured `BENCHMARK` lines:
//! `BENCHMARK <name> <value> <unit>`.

use goya_caprichios::registry::{self, HostProfile, Request};
use goya_caprichios::storage::{Durability, StorageDeclaration};
use goya_caprichios::{
    amd_apu_gpu_caprichio, amd_gpu_caprichio, apple_a_caprichio, apple_m_caprichio,
    batching_caprichio, catalog, checksum_caprichio, compression_caprichio, deadline_caprichio,
    exynos_accelerator_caprichio, filesystem_caprichio, http_caprichio, intel_gpu_caprichio,
    kirin_accelerator_caprichio, mediatek_accelerator_caprichio, memory_caprichio,
    nvidia_accelerator_caprichio, priority_caprichio, retry_caprichio,
    snapdragon_accelerator_caprichio, stream_caprichio, tensor_accelerator_caprichio,
};
use std::hint::black_box;
use std::time::Instant;

/// Row operations targeted per catalog sweep so each averaged number rests on
/// far more than the 1000-iteration floor while the whole run stays well
/// under a minute in release.
const TARGET_ROW_OPS: u32 = 20_000;

fn bench<F: FnMut()>(name: &str, iterations: u32, mut f: F) {
    let start = Instant::now();
    for _ in 0..iterations {
        f();
    }
    let elapsed = start.elapsed();
    let per_sec = f64::from(iterations) / elapsed.as_secs_f64();
    eprintln!("BENCHMARK {name} {per_sec:.0} ops_per_sec");
    eprintln!(
        "BENCHMARK {name}_total {:.2} ms",
        elapsed.as_secs_f64() * 1_000.0
    );
}

/// One measured op is one catalog row, so `bench` reports rows per second
/// directly; `rows` is cycled so each sweep touches every row.
fn sweep(name: &str, rows: &[&'static str], mut row_op: impl FnMut(&'static str)) {
    assert!(!rows.is_empty(), "{name} must have catalog rows");
    let repeats = (TARGET_ROW_OPS / rows.len() as u32).max(1);
    let iterations = repeats * rows.len() as u32;
    let mut index = 0usize;
    bench(name, iterations, || {
        row_op(rows[index % rows.len()]);
        index = index.wrapping_add(1);
    });
}

fn names<T>(catalog: &'static [(&'static str, T)]) -> Vec<&'static str> {
    catalog.iter().map(|(name, _)| *name).collect()
}

fn nvidia_declaration(gpu: &'static str) -> nvidia_accelerator_caprichio::NvidiaCudaDeclaration {
    nvidia_accelerator_caprichio::NvidiaCudaDeclaration {
        gpu: gpu.to_string(),
        threads_per_block: 64,
        blocks: 1,
        max_shared_mem_bytes: 4096,
    }
}

fn amd_gpu_declaration(gpu: &'static str) -> amd_gpu_caprichio::AmdGpuDeclaration {
    amd_gpu_caprichio::AmdGpuDeclaration {
        gpu: gpu.to_string(),
        workload: amd_gpu_caprichio::KernelWorkload::Int8Matrix,
        workgroup_size: 64,
        workgroups: 1,
        max_lds_bytes: 4096,
    }
}

fn amd_apu_gpu_declaration(apu: &'static str) -> amd_apu_gpu_caprichio::AmdApuGpuDeclaration {
    amd_apu_gpu_caprichio::AmdApuGpuDeclaration {
        apu: apu.to_string(),
        workload: amd_apu_gpu_caprichio::KernelWorkload::Int8Matrix,
        workgroup_size: 64,
        workgroups: 1,
        max_lds_bytes: 4096,
    }
}

fn intel_gpu_declaration(gpu: &'static str) -> intel_gpu_caprichio::IntelGpuDeclaration {
    intel_gpu_caprichio::IntelGpuDeclaration {
        gpu: gpu.to_string(),
        workgroup_size: 64,
        workgroups: 1,
        max_slm_bytes: 4096,
    }
}

fn snapdragon_declaration(
    soc: &'static str,
) -> snapdragon_accelerator_caprichio::SnapdragonAcceleratorDeclaration {
    snapdragon_accelerator_caprichio::SnapdragonAcceleratorDeclaration {
        soc: soc.to_string(),
        layers: 1,
        batch: 1,
        max_weight_bytes: 4096,
    }
}

fn exynos_declaration(
    soc: &'static str,
) -> exynos_accelerator_caprichio::ExynosAcceleratorDeclaration {
    exynos_accelerator_caprichio::ExynosAcceleratorDeclaration {
        soc: soc.to_string(),
        layers: 1,
        batch: 1,
        max_weight_bytes: 4096,
    }
}

fn mediatek_declaration(
    soc: &'static str,
) -> mediatek_accelerator_caprichio::MediaTekAcceleratorDeclaration {
    mediatek_accelerator_caprichio::MediaTekAcceleratorDeclaration {
        soc: soc.to_string(),
        layers: 1,
        batch: 1,
        max_weight_bytes: 4096,
    }
}

fn tensor_declaration(
    soc: &'static str,
) -> tensor_accelerator_caprichio::TensorAcceleratorDeclaration {
    tensor_accelerator_caprichio::TensorAcceleratorDeclaration {
        soc: soc.to_string(),
        layers: 1,
        batch: 1,
        max_weight_bytes: 4096,
    }
}

fn kirin_declaration(
    soc: &'static str,
) -> kirin_accelerator_caprichio::KirinAcceleratorDeclaration {
    kirin_accelerator_caprichio::KirinAcceleratorDeclaration {
        soc: soc.to_string(),
        layers: 1,
        batch: 1,
        max_weight_bytes: 4096,
    }
}

fn apple_a_declaration(chip: &'static str) -> apple_a_caprichio::AppleADeclaration {
    apple_a_caprichio::AppleADeclaration {
        chip: chip.to_string(),
        layers: 1,
        batch: 1,
        max_weight_bytes: 4096,
    }
}

fn apple_m_declaration(chip: &'static str) -> apple_m_caprichio::AppleMDeclaration {
    apple_m_caprichio::AppleMDeclaration {
        chip: chip.to_string(),
        layers: 1,
        batch: 1,
        max_weight_bytes: 4096,
    }
}

const NVIDIA_CAPS: nvidia_accelerator_caprichio::RuntimeCapabilities =
    nvidia_accelerator_caprichio::RuntimeCapabilities {
        cuda_device: true,
        cuda_runtime_api: true,
        int8_model: true,
        utf8_strings: true,
    };

const AMD_GPU_CAPS: amd_gpu_caprichio::RuntimeCapabilities =
    amd_gpu_caprichio::RuntimeCapabilities {
        hip_device: true,
        hip_runtime_api: true,
    };

const AMD_APU_GPU_CAPS: amd_apu_gpu_caprichio::RuntimeCapabilities =
    amd_apu_gpu_caprichio::RuntimeCapabilities {
        hip_device: true,
        hip_runtime_api: true,
    };

const INTEL_GPU_CAPS: intel_gpu_caprichio::RuntimeCapabilities =
    intel_gpu_caprichio::RuntimeCapabilities {
        level_zero_device: true,
        level_zero_runtime_api: true,
        int8_model: true,
        utf8_strings: true,
    };

const SNAPDRAGON_CAPS: snapdragon_accelerator_caprichio::RuntimeCapabilities =
    snapdragon_accelerator_caprichio::RuntimeCapabilities {
        hexagon_dsp: true,
        neural_delegate: true,
        int8_model: true,
        utf8_strings: true,
    };

const EXYNOS_CAPS: exynos_accelerator_caprichio::RuntimeCapabilities =
    exynos_accelerator_caprichio::RuntimeCapabilities {
        npu_dsp: true,
        neural_delegate: true,
        int8_model: true,
        utf8_strings: true,
    };

const MEDIATEK_CAPS: mediatek_accelerator_caprichio::RuntimeCapabilities =
    mediatek_accelerator_caprichio::RuntimeCapabilities {
        apu_dsp: true,
        neural_delegate: true,
        int8_model: true,
        utf8_strings: true,
    };

const TENSOR_CAPS: tensor_accelerator_caprichio::RuntimeCapabilities =
    tensor_accelerator_caprichio::RuntimeCapabilities {
        apu_dsp: true,
        neural_delegate: true,
        int8_model: true,
        utf8_strings: true,
    };

const KIRIN_CAPS: kirin_accelerator_caprichio::RuntimeCapabilities =
    kirin_accelerator_caprichio::RuntimeCapabilities {
        apu_dsp: true,
        neural_delegate: true,
        int8_model: true,
        utf8_strings: true,
    };

const APPLE_A_CAPS: apple_a_caprichio::RuntimeCapabilities =
    apple_a_caprichio::RuntimeCapabilities {
        neural_engine: true,
        neural_delegate: true,
        fp16_model: true,
        utf8_strings: true,
    };

const APPLE_M_CAPS: apple_m_caprichio::RuntimeCapabilities =
    apple_m_caprichio::RuntimeCapabilities {
        neural_engine: true,
        neural_delegate: true,
        fp16_model: true,
        utf8_strings: true,
    };

/// Mixed registry negotiation with one declaration per registered narrow
/// contract, mirroring the in-crate negotiation microbenchmark.
fn mixed_request() -> Request {
    Request {
        capabilities: vec![
            goya_caprichios::CONTRACT.into(),
            goya_caprichios::storage::CONTRACT.into(),
            memory_caprichio::CONTRACT.into(),
            goya_caprichios::compute_caprichio::CONTRACT.into(),
            goya_caprichios::data_caprichio::CONTRACT.into(),
            goya_caprichios::progress_caprichio::CONTRACT.into(),
            checksum_caprichio::CONTRACT.into(),
            retry_caprichio::CONTRACT.into(),
            filesystem_caprichio::CONTRACT.into(),
            http_caprichio::CONTRACT.into(),
            stream_caprichio::CONTRACT.into(),
            compression_caprichio::CONTRACT.into(),
            batching_caprichio::CONTRACT.into(),
            deadline_caprichio::CONTRACT.into(),
            priority_caprichio::CONTRACT.into(),
        ],
        network: Some(network()),
        storage: Some(storage()),
        memory: Some(memory()),
        compute: Some(compute()),
        data: Some(data()),
        progress: Some(progress()),
        checksum: Some(checksum()),
        retry: Some(retry()),
        filesystem: Some(filesystem()),
        http: Some(http()),
        stream: Some(stream()),
        compression: Some(compression()),
        batching: Some(batching()),
        deadline: Some(deadline()),
        priority: Some(priority()),
        ..Request::default()
    }
}

fn network() -> goya_caprichios::NetworkDeclaration {
    goya_caprichios::NetworkDeclaration {
        timeout_ms: 2500,
        concurrency: 3,
        retries: 0,
        offline_queue: false,
    }
}

fn storage() -> StorageDeclaration {
    StorageDeclaration {
        namespace: "gssh6.benchmark".into(),
        max_value_bytes: 2048,
        durability: Durability::BestEffort,
        multi_key_transactions: false,
        encryption_at_rest: false,
    }
}

fn memory() -> memory_caprichio::MemoryDeclaration {
    memory_caprichio::MemoryDeclaration {
        max_total_bytes: 1_048_576,
        max_buffer_bytes: 65_536,
        max_buffers: 32,
        max_owners: 8,
        shared_across_processes: false,
        persistent: false,
        hardware_backed: false,
        zero_copy: false,
    }
}

fn compute() -> goya_caprichios::compute_caprichio::QueueDeclaration {
    goya_caprichios::compute_caprichio::QueueDeclaration { capacity: 64 }
}

fn data() -> goya_caprichios::data_caprichio::Declaration {
    goya_caprichios::data_caprichio::Declaration {
        max_payload_bytes: 4096,
    }
}

fn progress() -> goya_caprichios::progress_caprichio::ProgressDeclaration {
    goya_caprichios::progress_caprichio::ProgressDeclaration { total: 100 }
}

fn checksum() -> checksum_caprichio::Declaration {
    checksum_caprichio::Declaration {
        algorithm: checksum_caprichio::Algorithm::Fnv1a64,
        require_cryptographic_security: false,
        require_collision_resistance: false,
        require_authentication: false,
    }
}

fn retry() -> retry_caprichio::RetryDeclaration {
    retry_caprichio::RetryDeclaration {
        max_attempts: 4,
        initial_delay_ms: 10,
        max_delay_ms: 100,
    }
}

fn filesystem() -> filesystem_caprichio::ReadDeclaration {
    filesystem_caprichio::ReadDeclaration { max_bytes: 4096 }
}

fn http() -> http_caprichio::HttpDeclaration {
    http_caprichio::HttpDeclaration {
        method: http_caprichio::Method::Get,
        target: "https://api.example.test/v1/items".into(),
        redirect: http_caprichio::RedirectPolicy::Error,
        credentials: http_caprichio::CredentialPolicy::Omit,
    }
}

fn stream() -> stream_caprichio::StreamDeclaration {
    stream_caprichio::StreamDeclaration {
        max_buffered_bytes: 4096,
        max_chunks: 64,
    }
}

fn compression() -> compression_caprichio::Declaration {
    compression_caprichio::Declaration {
        max_output_bytes: 4096,
        max_encoded_bytes: 8192,
    }
}

fn batching() -> batching_caprichio::BatchDeclaration {
    batching_caprichio::BatchDeclaration {
        max_items: 4,
        max_batch_bytes: 1024,
        max_item_bytes: 256,
    }
}

fn deadline() -> deadline_caprichio::DeadlineDeclaration {
    deadline_caprichio::DeadlineDeclaration { duration_ms: 500 }
}

fn priority() -> priority_caprichio::Declaration {
    priority_caprichio::Declaration {
        max_items: 32,
        max_total_bytes: 4096,
        max_item_bytes: 1024,
    }
}

/// All-true host profile; every facility is explicitly reported.
fn host() -> HostProfile {
    HostProfile {
        network_target: goya_caprichios::Target::Browser,
        network_runtime: goya_caprichios::RuntimeCapabilities {
            fetch: true,
            abort_controller: true,
            url: true,
            uint8_array: true,
            timers: true,
        },
        storage_target: goya_caprichios::storage::Target::Browser,
        storage_runtime: goya_caprichios::storage::RuntimeCapabilities { indexed_db: true },
        memory_target: memory_caprichio::Target::ProcessLocal,
        memory_runtime: memory_caprichio::RuntimeCapabilities {
            memory_runtime: true,
            pointer_width_bits: usize::BITS,
        },
        compute_target: goya_caprichios::compute_caprichio::Target::ProcessLocal,
        compute_runtime: goya_caprichios::compute_caprichio::RuntimeCapabilities {
            process_local_memory: true,
            standard_mutex: true,
            pointer_width_bits: usize::BITS as u8,
        },
        data_host: goya_caprichios::data_caprichio::HostProfile {
            pointer_width: goya_caprichios::data_caprichio::PointerWidth::Bits64,
            standard_allocator: true,
            byte_slices: true,
        },
        progress_target: goya_caprichios::progress_caprichio::Target::ProcessLocal,
        progress_runtime: goya_caprichios::progress_caprichio::RuntimeCapabilities {
            process_local_memory: true,
        },
        checksum_host: checksum_caprichio::HostProfile {
            standard_library: true,
            byte_slices: true,
            u64_arithmetic: true,
        },
        retry_target: retry_caprichio::Target::ProcessLocal,
        retry_runtime: retry_caprichio::RuntimeCapabilities {
            process_local_memory: true,
            standard_duration: true,
        },
        filesystem_target: filesystem_caprichio::Target::ProcessLocalRust,
        filesystem_host: filesystem_caprichio::HostProfile {
            standard_library: true,
            file_read: true,
            pointer_width_bits: usize::BITS as u8,
        },
        http_target: http_caprichio::Target::Browser,
        http_runtime: http_caprichio::RuntimeCapabilities {
            fetch: true,
            url: true,
            response_headers: true,
        },
        stream_target: stream_caprichio::Target::ProcessLocalRust,
        stream_runtime: stream_caprichio::RuntimeCapabilities {
            process_local_memory: true,
            standard_mutex: true,
            pointer_width_bits: usize::BITS as u8,
        },
        compression_target: compression_caprichio::Target::ProcessLocalRust,
        compression_host: compression_caprichio::HostProfile {
            pointer_width_bits: usize::BITS as u8,
            standard_allocator: true,
            byte_slices: true,
        },
        batching_target: batching_caprichio::Target::ProcessLocalRust,
        batching_runtime: batching_caprichio::RuntimeCapabilities {
            process_local_memory: true,
            standard_mutex: true,
            pointer_width_bits: usize::BITS as u8,
        },
        deadline_target: deadline_caprichio::Target::ProcessLocalRust,
        deadline_runtime: deadline_caprichio::RuntimeCapabilities {
            process_local_memory: true,
            monotonic_clock: true,
            checked_instant_add: true,
        },
        direct_tuning_target: goya_caprichios::direct_tuning_caprichio::Target::ProcessLocalRust,
        direct_tuning_runtime: goya_caprichios::direct_tuning_caprichio::RuntimeCapabilities {
            process_local_memory: true,
            monotonic_clock: true,
            tuning_relay: true,
        },
        csv_target: goya_caprichios::csv_caprichio::Target::ProcessLocalRust,
        csv_host: goya_caprichios::csv_caprichio::HostProfile {
            pointer_width_bits: usize::BITS as u8,
            standard_library: true,
            utf8_strings: true,
        },
        priority_target: priority_caprichio::Target::ProcessLocalRust,
        priority_host: priority_caprichio::HostProfile {
            pointer_width_bits: usize::BITS as u8,
            standard_library: true,
            standard_mutex: true,
            fallible_reservation: true,
        },
        parallelism_target: goya_caprichios::parallelism_caprichio::Target::ProcessLocalRust,
        parallelism_runtime: goya_caprichios::parallelism_caprichio::RuntimeCapabilities {
            process_local_memory: true,
            standard_threads: true,
            panic_unwind: true,
            target_pointer_width_bits: usize::BITS as u8,
        },
        input_validation_target:
            goya_caprichios::input_validation_caprichio::Target::ProcessLocalRust,
        input_validation_host: goya_caprichios::input_validation_caprichio::HostProfile {
            pointer_width_bits: usize::BITS as u8,
            standard_library: true,
            utf8_strings: true,
        },
        keychain_target: goya_caprichios::keychain_caprichio::Target::Ios,
        keychain_host: goya_caprichios::keychain_caprichio::RuntimeCapabilities {
            keychain_services: true,
            hardware_backed_keys: true,
            utf8_strings: true,
        },
        metal_target: goya_caprichios::metal_caprichio::Target::AppleSilicon,
        metal_runtime: goya_caprichios::metal_caprichio::RuntimeCapabilities {
            metal_device: true,
            command_queue: true,
            unified_memory: true,
            msl_version_3: true,
        },
        touch_id_target: goya_caprichios::touch_id_caprichio::Target::Ios,
        touch_id_host: goya_caprichios::touch_id_caprichio::RuntimeCapabilities {
            touch_id_sensor: true,
            local_authentication: true,
            secure_enclave_match: true,
            utf8_strings: true,
        },
        face_id_target: goya_caprichios::face_id_caprichio::Target::Ios,
        face_id_host: goya_caprichios::face_id_caprichio::RuntimeCapabilities {
            face_id_sensor: true,
            camera_available: true,
            local_authentication: true,
            secure_enclave_match: true,
            utf8_strings: true,
        },
        apple_pay_target: goya_caprichios::apple_pay_caprichio::Target::Ios,
        apple_pay_host: goya_caprichios::apple_pay_caprichio::RuntimeCapabilities {
            pass_kit: true,
            secure_element_credential: true,
            network_session: true,
            utf8_strings: true,
        },
        apple_a_accelerator_target: apple_a_caprichio::Target::AppleA,
        apple_a_accelerator_host: APPLE_A_CAPS,
        apple_m_accelerator_target: apple_m_caprichio::Target::AppleM,
        apple_m_accelerator_host: APPLE_M_CAPS,
        mediatek_neural_accel_target: mediatek_accelerator_caprichio::Target::MediaTek,
        mediatek_neural_accel_host: MEDIATEK_CAPS,
        tensor_neural_accel_target: tensor_accelerator_caprichio::Target::Tensor,
        tensor_neural_accel_host: TENSOR_CAPS,
        kirin_neural_accel_target: kirin_accelerator_caprichio::Target::Kirin,
        kirin_neural_accel_host: KIRIN_CAPS,
        nvidia_cuda_target: nvidia_accelerator_caprichio::Target::NvidiaCuda,
        nvidia_cuda_host: NVIDIA_CAPS,
        snapdragon_accelerator_target: snapdragon_accelerator_caprichio::Target::Snapdragon,
        snapdragon_accelerator_host: SNAPDRAGON_CAPS,
        exynos_accelerator_target: exynos_accelerator_caprichio::Target::Exynos,
        exynos_accelerator_host: EXYNOS_CAPS,
        amd_desktop_target: goya_caprichios::amd_desktop_caprichio::Target::AmdDesktop,
        amd_desktop_host: goya_caprichios::amd_desktop_caprichio::RuntimeCapabilities {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        amd_apu_target: goya_caprichios::amd_apu_caprichio::Target::AmdApu,
        amd_apu_host: goya_caprichios::amd_apu_caprichio::RuntimeCapabilities {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        amd_gpu_target: amd_gpu_caprichio::Target::AmdHip,
        amd_gpu_host: AMD_GPU_CAPS,
        amd_apu_gpu_target: amd_apu_gpu_caprichio::Target::AmdApu,
        amd_apu_gpu_host: AMD_APU_GPU_CAPS,
        amd_threadripper_target:
            goya_caprichios::amd_threadripper_caprichio::Target::AmdThreadripper,
        amd_threadripper_host: goya_caprichios::amd_threadripper_caprichio::RuntimeCapabilities {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        amd_epyc_target: goya_caprichios::amd_epyc_caprichio::Target::AmdEpyc,
        amd_epyc_host: goya_caprichios::amd_epyc_caprichio::RuntimeCapabilities {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        intel_desktop_target: goya_caprichios::intel_desktop_caprichio::Target::IntelDesktop,
        intel_desktop_host: goya_caprichios::intel_desktop_caprichio::RuntimeCapabilities {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        intel_mobile_target: goya_caprichios::intel_mobile_caprichio::Target::IntelMobile,
        intel_mobile_host: goya_caprichios::intel_mobile_caprichio::RuntimeCapabilities {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        intel_xeon_target: goya_caprichios::intel_xeon_caprichio::Target::IntelXeon,
        intel_xeon_host: goya_caprichios::intel_xeon_caprichio::RuntimeCapabilities {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        intel_gpu_target: intel_gpu_caprichio::Target::IntelLevelZero,
        intel_gpu_host: INTEL_GPU_CAPS,
        accelerator_model_target: goya_caprichios::accelerator_caprichio::AcceleratorTarget::Device,
        accelerator_model_host:
            goya_caprichios::accelerator_caprichio::AcceleratorRuntimeCapabilities {
                gpu_driver: true,
                utf8_strings: true,
            },
        windows_hello_target: goya_caprichios::windows_hello_caprichio::Target::Windows,
        windows_hello_host: goya_caprichios::windows_hello_caprichio::RuntimeCapabilities {
            hello_sensor: true,
            hello_provider: true,
            tpm_backed_match: true,
            utf8_strings: true,
        },
        google_pay_target: goya_caprichios::google_pay_caprichio::Target::Android,
        google_pay_host: goya_caprichios::google_pay_caprichio::RuntimeCapabilities {
            google_pay_services: true,
            secure_element_credential: true,
            network_session: true,
            utf8_strings: true,
        },
        samsung_pay_target: goya_caprichios::samsung_pay_caprichio::Target::SamsungAndroid,
        samsung_pay_host: goya_caprichios::samsung_pay_caprichio::RuntimeCapabilities {
            samsung_pay_services: true,
            samsung_device: true,
            secure_element_credential: true,
            network_session: true,
            utf8_strings: true,
        },
        bluetooth_central_target: goya_caprichios::bluetooth_caprichio::Target::Ios,
        bluetooth_central_host: goya_caprichios::bluetooth_caprichio::RuntimeCapabilities {
            core_bluetooth_central: true,
            bluetooth_powered: true,
            bluetooth_permission: true,
            utf8_strings: true,
        },
        bluetooth_gatt_target: goya_caprichios::bluetooth_control_caprichio::Target::Ios,
        bluetooth_gatt_host: goya_caprichios::bluetooth_control_caprichio::RuntimeCapabilities {
            core_bluetooth_gatt: true,
            bluetooth_powered: true,
            bluetooth_permission: true,
            utf8_strings: true,
        },
        bluetooth_stream_target: goya_caprichios::bluetooth_stream_caprichio::Target::Ios,
        bluetooth_stream_host: goya_caprichios::bluetooth_stream_caprichio::RuntimeCapabilities {
            core_bluetooth_gatt: true,
            characteristic_notifications: true,
            characteristic_indications: true,
            bluetooth_powered: true,
            bluetooth_permission: true,
            utf8_strings: true,
        },
        bluetooth_guard_target: goya_caprichios::bluetooth_guard_caprichio::Target::Ios,
        bluetooth_guard_host: goya_caprichios::bluetooth_guard_caprichio::RuntimeCapabilities {
            bluetooth_permission_query: true,
            bluetooth_authorisation_store: true,
            utf8_strings: true,
        },
        bluetooth_continuity_target: goya_caprichios::bluetooth_continuity_caprichio::Target::Ios,
        bluetooth_continuity_host:
            goya_caprichios::bluetooth_continuity_caprichio::RuntimeCapabilities {
                bluetooth_state_restoration: true,
                persistent_storage: true,
                bluetooth_power_monitoring: true,
                utf8_strings: true,
            },
        bluetooth_access_target: goya_caprichios::bluetooth_access_caprichio::Target::Ios,
        bluetooth_access_host: goya_caprichios::bluetooth_access_caprichio::RuntimeCapabilities {
            accessibility_event_surface: true,
            accessible_labels_supported: true,
            utf8_strings: true,
        },
        bluetooth_profile_target: goya_caprichios::bluetooth_profile_caprichio::Target::Ios,
        bluetooth_profile_host: goya_caprichios::bluetooth_profile_caprichio::RuntimeCapabilities {
            utf8_strings: true,
        },
        colour_cue_target: goya_caprichios::colour_cue_caprichio::Target::CpuOnly,
        colour_cue_host: goya_caprichios::colour_cue_caprichio::RuntimeCapabilities {
            software_present: true,
        },
        sso_google_target: goya_caprichios::google_sso_caprichio::Target::Browser,
        sso_google_host: goya_caprichios::google_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
        sso_microsoft_target: goya_caprichios::microsoft_sso_caprichio::Target::Browser,
        sso_microsoft_host: goya_caprichios::microsoft_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
        sso_github_target: goya_caprichios::github_sso_caprichio::Target::Browser,
        sso_github_host: goya_caprichios::github_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
        sso_x_target: goya_caprichios::x_sso_caprichio::Target::Browser,
        sso_x_host: goya_caprichios::x_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
        sso_meta_target: goya_caprichios::meta_sso_caprichio::Target::Browser,
        sso_meta_host: goya_caprichios::meta_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
    }
}

fn catalog_benchmarks() {
    let nvidia_all = names(nvidia_accelerator_caprichio::GPUS);
    let nvidia_lower = nvidia_accelerator_caprichio::GPUS
        .iter()
        .filter(|(_, facts)| facts.int8_tensor)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_nvidia_accelerator_caprichio",
        &nvidia_all,
        |gpu| {
            black_box(
                nvidia_declaration(gpu)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_nvidia_accelerator_caprichio",
        &nvidia_lower,
        |gpu| {
            let ir = nvidia_declaration(gpu)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(
                    nvidia_accelerator_caprichio::Target::NvidiaCuda,
                    NVIDIA_CAPS,
                )
                .expect("gated row must lower"),
            );
        },
    );

    let amd_gpu_all = names(amd_gpu_caprichio::GPUS);
    let amd_gpu_lower = amd_gpu_caprichio::GPUS
        .iter()
        .filter(|(_, facts)| facts.matrix_int8)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep("catalog_normalize_amd_gpu_caprichio", &amd_gpu_all, |gpu| {
        black_box(
            amd_gpu_declaration(gpu)
                .normalize()
                .expect("row must normalize"),
        );
    });
    sweep(
        "catalog_normalize_lower_amd_gpu_caprichio",
        &amd_gpu_lower,
        |gpu| {
            let ir = amd_gpu_declaration(gpu)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(amd_gpu_caprichio::Target::AmdHip, AMD_GPU_CAPS)
                    .expect("gated row must lower"),
            );
        },
    );

    let amd_apu_gpu_all = names(amd_apu_gpu_caprichio::GENERATIONS);
    let amd_apu_gpu_lower = amd_apu_gpu_caprichio::GENERATIONS
        .iter()
        .filter(|(_, facts)| facts.ai_accel)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_amd_apu_gpu_caprichio",
        &amd_apu_gpu_all,
        |apu| {
            black_box(
                amd_apu_gpu_declaration(apu)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_amd_apu_gpu_caprichio",
        &amd_apu_gpu_lower,
        |apu| {
            let ir = amd_apu_gpu_declaration(apu)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(amd_apu_gpu_caprichio::Target::AmdApu, AMD_APU_GPU_CAPS)
                    .expect("gated row must lower"),
            );
        },
    );

    let intel_gpu_all = names(intel_gpu_caprichio::GPUS);
    let intel_gpu_lower = intel_gpu_caprichio::GPUS
        .iter()
        .filter(|(_, facts)| facts.xmx)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_intel_gpu_caprichio",
        &intel_gpu_all,
        |gpu| {
            black_box(
                intel_gpu_declaration(gpu)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_intel_gpu_caprichio",
        &intel_gpu_lower,
        |gpu| {
            let ir = intel_gpu_declaration(gpu)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(intel_gpu_caprichio::Target::IntelLevelZero, INTEL_GPU_CAPS)
                    .expect("gated row must lower"),
            );
        },
    );

    let snapdragon_all = names(snapdragon_accelerator_caprichio::GENERATIONS);
    let snapdragon_lower = snapdragon_accelerator_caprichio::GENERATIONS
        .iter()
        .filter(|(_, facts)| facts.int8_accel)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_snapdragon_accelerator_caprichio",
        &snapdragon_all,
        |soc| {
            black_box(
                snapdragon_declaration(soc)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_snapdragon_accelerator_caprichio",
        &snapdragon_lower,
        |soc| {
            let ir = snapdragon_declaration(soc)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(
                    snapdragon_accelerator_caprichio::Target::Snapdragon,
                    SNAPDRAGON_CAPS,
                )
                .expect("gated row must lower"),
            );
        },
    );

    let exynos_all = names(exynos_accelerator_caprichio::GENERATIONS);
    let exynos_lower = exynos_accelerator_caprichio::GENERATIONS
        .iter()
        .filter(|(_, facts)| facts.int8_accel)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_exynos_accelerator_caprichio",
        &exynos_all,
        |soc| {
            black_box(
                exynos_declaration(soc)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_exynos_accelerator_caprichio",
        &exynos_lower,
        |soc| {
            let ir = exynos_declaration(soc)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(exynos_accelerator_caprichio::Target::Exynos, EXYNOS_CAPS)
                    .expect("gated row must lower"),
            );
        },
    );

    let mediatek_all = names(mediatek_accelerator_caprichio::GENERATIONS);
    let mediatek_lower = mediatek_accelerator_caprichio::GENERATIONS
        .iter()
        .filter(|(_, facts)| facts.int8_accel)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_mediatek_accelerator_caprichio",
        &mediatek_all,
        |soc| {
            black_box(
                mediatek_declaration(soc)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_mediatek_accelerator_caprichio",
        &mediatek_lower,
        |soc| {
            let ir = mediatek_declaration(soc)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(
                    mediatek_accelerator_caprichio::Target::MediaTek,
                    MEDIATEK_CAPS,
                )
                .expect("gated row must lower"),
            );
        },
    );

    let tensor_all = names(tensor_accelerator_caprichio::GENERATIONS);
    let tensor_lower = tensor_accelerator_caprichio::GENERATIONS
        .iter()
        .filter(|(_, facts)| facts.int8_accel)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_tensor_accelerator_caprichio",
        &tensor_all,
        |soc| {
            black_box(
                tensor_declaration(soc)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_tensor_accelerator_caprichio",
        &tensor_lower,
        |soc| {
            let ir = tensor_declaration(soc)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(tensor_accelerator_caprichio::Target::Tensor, TENSOR_CAPS)
                    .expect("gated row must lower"),
            );
        },
    );

    let kirin_all = names(kirin_accelerator_caprichio::GENERATIONS);
    let kirin_lower = kirin_accelerator_caprichio::GENERATIONS
        .iter()
        .filter(|(_, facts)| facts.int8_accel)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_kirin_accelerator_caprichio",
        &kirin_all,
        |soc| {
            black_box(
                kirin_declaration(soc)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_kirin_accelerator_caprichio",
        &kirin_lower,
        |soc| {
            let ir = kirin_declaration(soc)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(kirin_accelerator_caprichio::Target::Kirin, KIRIN_CAPS)
                    .expect("gated row must lower"),
            );
        },
    );

    let apple_a_all = names(apple_a_caprichio::GENERATIONS);
    let apple_a_lower = apple_a_caprichio::GENERATIONS
        .iter()
        .filter(|(_, facts)| facts.neural_engine != "none")
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_apple_a_caprichio",
        &apple_a_all,
        |chip| {
            black_box(
                apple_a_declaration(chip)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_apple_a_caprichio",
        &apple_a_lower,
        |chip| {
            let ir = apple_a_declaration(chip)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(apple_a_caprichio::Target::AppleA, APPLE_A_CAPS)
                    .expect("gated row must lower"),
            );
        },
    );

    let apple_m_all = names(apple_m_caprichio::GENERATIONS);
    let apple_m_lower = apple_m_caprichio::GENERATIONS
        .iter()
        .filter(|(_, facts)| facts.neural_engine != "none")
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    sweep(
        "catalog_normalize_apple_m_caprichio",
        &apple_m_all,
        |chip| {
            black_box(
                apple_m_declaration(chip)
                    .normalize()
                    .expect("row must normalize"),
            );
        },
    );
    sweep(
        "catalog_normalize_lower_apple_m_caprichio",
        &apple_m_lower,
        |chip| {
            let ir = apple_m_declaration(chip)
                .normalize()
                .expect("row must normalize");
            black_box(
                ir.lower_checked(apple_m_caprichio::Target::AppleM, APPLE_M_CAPS)
                    .expect("gated row must lower"),
            );
        },
    );
}

fn negotiation_benchmark() {
    let request = mixed_request();
    bench("registry_negotiate_mixed", 10_000, || {
        black_box(registry::negotiate(&request, host()).expect("mixed request must negotiate"));
    });
}

fn gssh6_resolution_benchmark() {
    use goya_caprichios::gssh6_caprichio::{resolve, Directive, Rule, Workload};
    let rules = vec![
        Rule {
            platform: "linux",
            feature: "gpu.compute".into(),
            directive: Directive::OnlyUse,
            options: vec!["goya.hardware.gpu_compute.nvidia_cuda.v1".into()],
        },
        Rule {
            platform: "linux",
            feature: "gpu.radeon".into(),
            directive: Directive::ChoiceUse,
            options: vec![
                "goya.hardware.gpu_compute.amd_gpu.v1".into(),
                "goya.hardware.gpu_compute.intel_gpu.v1".into(),
            ],
        },
        Rule {
            platform: "macos",
            feature: "neural.inference".into(),
            directive: Directive::OnlyUse,
            options: vec!["goya.hardware.neural_accel.apple_m.v1".into()],
        },
        Rule {
            platform: "ios",
            feature: "neural.inference".into(),
            directive: Directive::OnlyUse,
            options: vec!["goya.hardware.neural_accel.apple_a.v1".into()],
        },
        Rule {
            platform: "linux",
            feature: "cpu.compute".into(),
            directive: Directive::OnlyUse,
            options: vec!["goya.hardware.cpu_compute.amd_desktop.v1".into()],
        },
        Rule {
            platform: "android",
            feature: "neural.inference".into(),
            directive: Directive::OnlyUse,
            options: vec!["goya.hardware.neural_accel.snapdragon.v1".into()],
        },
        Rule {
            platform: "linux",
            feature: "storage.state".into(),
            directive: Directive::OnlyUse,
            options: vec!["goya.storage.kv.v1".into()],
        },
        Rule {
            platform: "linux",
            feature: "network.fetch".into(),
            directive: Directive::OnlyUse,
            options: vec!["goya.network.fetch.v1".into()],
        },
    ];
    let mut resolved = 0usize;
    bench("gssh6_resolve_eight_rules", 500, || {
        let outcome = resolve(&rules, Workload::Delegated, &host());
        if outcome.as_ref().map(|r| r.len()).unwrap_or(0) == rules.len() {
            resolved += 1;
        }
        black_box(resolved);
        black_box(outcome.is_ok());
    });
    black_box(resolved);
}

fn metadata_benchmark() {
    bench("registry_supported_contracts_iter", 100_000, || {
        let mut characters = 0usize;
        for contract in registry::supported_contracts() {
            characters += contract.len();
        }
        for definition in catalog::definitions() {
            characters += definition.id.len();
        }
        black_box(characters);
    });
}

/// Explicitly run with `cargo test --release -p goya-caprichios --test
/// gssh6_benchmark -- --ignored --nocapture`.
#[test]
#[ignore = "manual negotiation and catalog benchmark"]
fn library_negotiation_and_catalog_benchmark() {
    catalog_benchmarks();
    negotiation_benchmark();
    metadata_benchmark();
    gssh6_resolution_benchmark();
}
