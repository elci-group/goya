#![cfg(test)]

use super::*;
use crate::registry::HostProfile;

#[cfg(test)]
use crate::accelerator_caprichio::{
    AcceleratorRuntimeCapabilities as AcceleratorModelHost,
    AcceleratorTarget as AcceleratorModelTarget,
};
use crate::amd_apu_caprichio::{RuntimeCapabilities as AmdApuHost, Target as AmdApuTarget};
use crate::amd_apu_gpu_caprichio::{
    RuntimeCapabilities as AmdApuGpuHost, Target as AmdApuGpuTarget,
};
use crate::amd_desktop_caprichio::{
    RuntimeCapabilities as AmdDesktopHost, Target as AmdDesktopTarget,
};
use crate::amd_epyc_caprichio::{RuntimeCapabilities as AmdEpycHost, Target as AmdEpycTarget};
use crate::amd_gpu_caprichio::{RuntimeCapabilities as AmdGpuHost, Target as AmdGpuTarget};
use crate::amd_threadripper_caprichio::{
    RuntimeCapabilities as AmdThreadripperHost, Target as AmdThreadripperTarget,
};
use crate::apple_a_caprichio::{
    RuntimeCapabilities as AppleAAcceleratorHost, Target as AppleAAcceleratorTarget,
};
use crate::apple_m_caprichio::{
    RuntimeCapabilities as AppleMAcceleratorHost, Target as AppleMAcceleratorTarget,
};
use crate::apple_pay_caprichio::{RuntimeCapabilities as ApplePayHost, Target as ApplePayTarget};
use crate::batching_caprichio::{RuntimeCapabilities as BatchRuntime, Target as BatchTarget};
use crate::bluetooth_access_caprichio::{
    RuntimeCapabilities as BluetoothAccessHost, Target as BluetoothAccessTarget,
};
use crate::bluetooth_caprichio::{RuntimeCapabilities as BluetoothHost, Target as BluetoothTarget};
use crate::bluetooth_continuity_caprichio::{
    RuntimeCapabilities as BluetoothContinuityHost, Target as BluetoothContinuityTarget,
};
use crate::bluetooth_control_caprichio::{
    RuntimeCapabilities as BluetoothGattHost, Target as BluetoothGattTarget,
};
use crate::bluetooth_guard_caprichio::{
    RuntimeCapabilities as BluetoothGuardHost, Target as BluetoothGuardTarget,
};
use crate::bluetooth_profile_caprichio::{
    RuntimeCapabilities as BluetoothProfileHost, Target as BluetoothProfileTarget,
};
use crate::bluetooth_stream_caprichio::{
    RuntimeCapabilities as BluetoothStreamHost, Target as BluetoothStreamTarget,
};
use crate::checksum_caprichio::HostProfile as ChecksumHost;
use crate::compression_caprichio::{HostProfile as CompressionHost, Target as CompressionTarget};
use crate::compute_caprichio::{RuntimeCapabilities as ComputeRuntime, Target as ComputeTarget};
use crate::csv_caprichio::{HostProfile as CsvHost, Target as CsvTarget};
use crate::data_caprichio::{HostProfile as DataHost, PointerWidth};
use crate::deadline_caprichio::{RuntimeCapabilities as DeadlineRuntime, Target as DeadlineTarget};
use crate::direct_tuning_caprichio::{
    RuntimeCapabilities as DirectTuningRuntime, Target as DirectTuningTarget,
};
use crate::exynos_accelerator_caprichio::{
    RuntimeCapabilities as ExynosAcceleratorHost, Target as ExynosAcceleratorTarget,
};
use crate::face_id_caprichio::{RuntimeCapabilities as FaceIdHost, Target as FaceIdTarget};
use crate::filesystem_caprichio::{HostProfile as FileHost, Target as FileTarget};
use crate::google_pay_caprichio::{
    RuntimeCapabilities as GooglePayHost, Target as GooglePayTarget,
};
use crate::http_caprichio::{RuntimeCapabilities as HttpRuntime, Target as HttpTarget};
use crate::input_validation_caprichio::{
    HostProfile as InputValidationHost, Target as InputValidationTarget,
};
use crate::intel_desktop_caprichio::{
    RuntimeCapabilities as IntelDesktopHost, Target as IntelDesktopTarget,
};
use crate::intel_gpu_caprichio::{RuntimeCapabilities as IntelGpuHost, Target as IntelGpuTarget};
use crate::intel_mobile_caprichio::{
    RuntimeCapabilities as IntelMobileHost, Target as IntelMobileTarget,
};
use crate::intel_xeon_caprichio::{
    RuntimeCapabilities as IntelXeonHost, Target as IntelXeonTarget,
};
use crate::keychain_caprichio::{RuntimeCapabilities as KeychainHost, Target as KeychainTarget};
use crate::kirin_accelerator_caprichio::{
    RuntimeCapabilities as KirinAcceleratorHost, Target as KirinAcceleratorTarget,
};
use crate::mediatek_accelerator_caprichio::{
    RuntimeCapabilities as MediaTekAcceleratorHost, Target as MediaTekAcceleratorTarget,
};
use crate::memory_caprichio::{RuntimeCapabilities as MemoryRuntime, Target as MemoryTarget};
use crate::metal_caprichio::{RuntimeCapabilities as MetalRuntime, Target as MetalTarget};
use crate::nvidia_accelerator_caprichio::{
    RuntimeCapabilities as NvidiaCudaHost, Target as NvidiaCudaTarget,
};
use crate::parallelism_caprichio::{
    RuntimeCapabilities as ParallelismRuntime, Target as ParallelismTarget,
};
use crate::priority_caprichio::{HostProfile as PriorityHost, Target as PriorityTarget};
use crate::progress_caprichio::{RuntimeCapabilities as ProgressRuntime, Target as ProgressTarget};
use crate::retry_caprichio::{RuntimeCapabilities as RetryRuntime, Target as RetryTarget};
use crate::samsung_pay_caprichio::{
    RuntimeCapabilities as SamsungPayHost, Target as SamsungPayTarget,
};
use crate::snapdragon_accelerator_caprichio::{
    RuntimeCapabilities as SnapdragonAcceleratorHost, Target as SnapdragonAcceleratorTarget,
};
use crate::storage::{RuntimeCapabilities as StorageRuntime, Target as StorageTarget};
use crate::stream_caprichio::{RuntimeCapabilities as StreamRuntime, Target as StreamTarget};
use crate::tensor_accelerator_caprichio::{
    RuntimeCapabilities as TensorAcceleratorHost, Target as TensorAcceleratorTarget,
};
use crate::touch_id_caprichio::{RuntimeCapabilities as TouchIdHost, Target as TouchIdTarget};
use crate::windows_hello_caprichio::{
    RuntimeCapabilities as WindowsHelloHost, Target as WindowsHelloTarget,
};
use crate::{RuntimeCapabilities as NetworkRuntime, Target as NetworkTarget};

/// A host that reports every facility as available. Individual tests
/// mutate a copy to fail exactly one family.
#[allow(clippy::too_many_lines)]
fn host() -> HostProfile {
    HostProfile {
        network_target: NetworkTarget::Browser,
        network_runtime: NetworkRuntime {
            fetch: true,
            abort_controller: true,
            url: true,
            uint8_array: true,
            timers: true,
        },
        storage_target: StorageTarget::Browser,
        storage_runtime: StorageRuntime { indexed_db: true },
        memory_target: MemoryTarget::ProcessLocal,
        memory_runtime: MemoryRuntime {
            memory_runtime: true,
            pointer_width_bits: usize::BITS,
        },
        compute_target: ComputeTarget::ProcessLocal,
        compute_runtime: ComputeRuntime {
            process_local_memory: true,
            standard_mutex: true,
            pointer_width_bits: usize::BITS as u8,
        },
        data_host: DataHost {
            pointer_width: PointerWidth::Bits64,
            standard_allocator: true,
            byte_slices: true,
        },
        progress_target: ProgressTarget::ProcessLocal,
        progress_runtime: ProgressRuntime {
            process_local_memory: true,
        },
        checksum_host: ChecksumHost {
            standard_library: true,
            byte_slices: true,
            u64_arithmetic: true,
        },
        retry_target: RetryTarget::ProcessLocal,
        retry_runtime: RetryRuntime {
            process_local_memory: true,
            standard_duration: true,
        },
        filesystem_target: FileTarget::ProcessLocalRust,
        filesystem_host: FileHost {
            standard_library: true,
            file_read: true,
            pointer_width_bits: usize::BITS as u8,
        },
        http_target: HttpTarget::Browser,
        http_runtime: HttpRuntime {
            fetch: true,
            url: true,
            response_headers: true,
        },
        stream_target: StreamTarget::ProcessLocalRust,
        stream_runtime: StreamRuntime {
            process_local_memory: true,
            standard_mutex: true,
            pointer_width_bits: usize::BITS as u8,
        },
        compression_target: CompressionTarget::ProcessLocalRust,
        compression_host: CompressionHost {
            pointer_width_bits: usize::BITS as u8,
            standard_allocator: true,
            byte_slices: true,
        },
        batching_target: BatchTarget::ProcessLocalRust,
        batching_runtime: BatchRuntime {
            process_local_memory: true,
            standard_mutex: true,
            pointer_width_bits: usize::BITS as u8,
        },
        deadline_target: DeadlineTarget::ProcessLocalRust,
        deadline_runtime: DeadlineRuntime {
            process_local_memory: true,
            monotonic_clock: true,
            checked_instant_add: true,
        },
        direct_tuning_target: DirectTuningTarget::ProcessLocalRust,
        direct_tuning_runtime: DirectTuningRuntime {
            process_local_memory: true,
            monotonic_clock: true,
            tuning_relay: true,
        },
        csv_target: CsvTarget::ProcessLocalRust,
        csv_host: CsvHost {
            pointer_width_bits: usize::BITS as u8,
            standard_library: true,
            utf8_strings: true,
        },
        priority_target: PriorityTarget::ProcessLocalRust,
        priority_host: PriorityHost {
            pointer_width_bits: usize::BITS as u8,
            standard_library: true,
            standard_mutex: true,
            fallible_reservation: true,
        },
        parallelism_target: ParallelismTarget::ProcessLocalRust,
        parallelism_runtime: ParallelismRuntime {
            process_local_memory: true,
            standard_threads: true,
            panic_unwind: true,
            target_pointer_width_bits: usize::BITS as u8,
        },
        input_validation_target: InputValidationTarget::ProcessLocalRust,
        input_validation_host: InputValidationHost {
            pointer_width_bits: usize::BITS as u8,
            standard_library: true,
            utf8_strings: true,
        },
        keychain_target: KeychainTarget::Ios,
        keychain_host: KeychainHost {
            keychain_services: true,
            hardware_backed_keys: true,
            utf8_strings: true,
        },
        metal_target: MetalTarget::AppleSilicon,
        metal_runtime: MetalRuntime {
            metal_device: true,
            command_queue: true,
            unified_memory: true,
            msl_version_3: true,
        },
        touch_id_target: TouchIdTarget::Ios,
        touch_id_host: TouchIdHost {
            touch_id_sensor: true,
            local_authentication: true,
            secure_enclave_match: true,
            utf8_strings: true,
        },
        face_id_target: FaceIdTarget::Ios,
        face_id_host: FaceIdHost {
            face_id_sensor: true,
            camera_available: true,
            local_authentication: true,
            secure_enclave_match: true,
            utf8_strings: true,
        },
        apple_pay_target: ApplePayTarget::Ios,
        apple_pay_host: ApplePayHost {
            pass_kit: true,
            secure_element_credential: true,
            network_session: true,
            utf8_strings: true,
        },
        apple_a_accelerator_target: AppleAAcceleratorTarget::AppleA,
        apple_a_accelerator_host: AppleAAcceleratorHost {
            neural_engine: true,
            neural_delegate: true,
            fp16_model: true,
            utf8_strings: true,
        },
        apple_m_accelerator_target: AppleMAcceleratorTarget::AppleM,
        apple_m_accelerator_host: AppleMAcceleratorHost {
            neural_engine: true,
            neural_delegate: true,
            fp16_model: true,
            utf8_strings: true,
        },
        mediatek_neural_accel_target: MediaTekAcceleratorTarget::MediaTek,
        mediatek_neural_accel_host: MediaTekAcceleratorHost {
            apu_dsp: true,
            neural_delegate: true,
            int8_model: true,
            utf8_strings: true,
        },
        tensor_neural_accel_target: TensorAcceleratorTarget::Tensor,
        tensor_neural_accel_host: TensorAcceleratorHost {
            apu_dsp: true,
            neural_delegate: true,
            int8_model: true,
            utf8_strings: true,
        },
        kirin_neural_accel_target: KirinAcceleratorTarget::Kirin,
        kirin_neural_accel_host: KirinAcceleratorHost {
            apu_dsp: true,
            neural_delegate: true,
            int8_model: true,
            utf8_strings: true,
        },
        nvidia_cuda_target: NvidiaCudaTarget::NvidiaCuda,
        nvidia_cuda_host: NvidiaCudaHost {
            cuda_device: true,
            cuda_runtime_api: true,
            int8_model: true,
            utf8_strings: true,
        },
        snapdragon_accelerator_target: SnapdragonAcceleratorTarget::Snapdragon,
        snapdragon_accelerator_host: SnapdragonAcceleratorHost {
            hexagon_dsp: true,
            neural_delegate: true,
            int8_model: true,
            utf8_strings: true,
        },
        exynos_accelerator_target: ExynosAcceleratorTarget::Exynos,
        exynos_accelerator_host: ExynosAcceleratorHost {
            npu_dsp: true,
            neural_delegate: true,
            int8_model: true,
            utf8_strings: true,
        },
        amd_desktop_target: AmdDesktopTarget::AmdDesktop,
        amd_desktop_host: AmdDesktopHost {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        amd_apu_target: AmdApuTarget::AmdApu,
        amd_apu_host: AmdApuHost {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        amd_gpu_target: AmdGpuTarget::AmdHip,
        amd_gpu_host: AmdGpuHost {
            hip_device: true,
            hip_runtime_api: true,
        },
        amd_apu_gpu_target: AmdApuGpuTarget::AmdApu,
        amd_apu_gpu_host: AmdApuGpuHost {
            hip_device: true,
            hip_runtime_api: true,
        },
        amd_threadripper_target: AmdThreadripperTarget::AmdThreadripper,
        amd_threadripper_host: AmdThreadripperHost {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        amd_epyc_target: AmdEpycTarget::AmdEpyc,
        amd_epyc_host: AmdEpycHost {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        intel_desktop_target: IntelDesktopTarget::IntelDesktop,
        intel_desktop_host: IntelDesktopHost {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        intel_mobile_target: IntelMobileTarget::IntelMobile,
        intel_mobile_host: IntelMobileHost {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        intel_xeon_target: IntelXeonTarget::IntelXeon,
        intel_xeon_host: IntelXeonHost {
            x86_64_runtime: true,
            avx: true,
            avx2: true,
            avx512: true,
            utf8_strings: true,
        },
        intel_gpu_target: IntelGpuTarget::IntelLevelZero,
        intel_gpu_host: IntelGpuHost {
            level_zero_device: true,
            level_zero_runtime_api: true,
            int8_model: true,
            utf8_strings: true,
        },
        accelerator_model_target: AcceleratorModelTarget::Device,
        accelerator_model_host: AcceleratorModelHost {
            gpu_driver: true,
            utf8_strings: true,
        },
        windows_hello_target: WindowsHelloTarget::Windows,
        windows_hello_host: WindowsHelloHost {
            hello_sensor: true,
            hello_provider: true,
            tpm_backed_match: true,
            utf8_strings: true,
        },
        google_pay_target: GooglePayTarget::Android,
        google_pay_host: GooglePayHost {
            google_pay_services: true,
            secure_element_credential: true,
            network_session: true,
            utf8_strings: true,
        },
        samsung_pay_target: SamsungPayTarget::SamsungAndroid,
        samsung_pay_host: SamsungPayHost {
            samsung_pay_services: true,
            samsung_device: true,
            secure_element_credential: true,
            network_session: true,
            utf8_strings: true,
        },
        bluetooth_central_target: BluetoothTarget::Ios,
        bluetooth_central_host: BluetoothHost {
            core_bluetooth_central: true,
            bluetooth_powered: true,
            bluetooth_permission: true,
            utf8_strings: true,
        },
        bluetooth_gatt_target: BluetoothGattTarget::Ios,
        bluetooth_gatt_host: BluetoothGattHost {
            core_bluetooth_gatt: true,
            bluetooth_powered: true,
            bluetooth_permission: true,
            utf8_strings: true,
        },
        bluetooth_stream_target: BluetoothStreamTarget::Ios,
        bluetooth_stream_host: BluetoothStreamHost {
            core_bluetooth_gatt: true,
            characteristic_notifications: true,
            characteristic_indications: true,
            bluetooth_powered: true,
            bluetooth_permission: true,
            utf8_strings: true,
        },
        bluetooth_guard_target: BluetoothGuardTarget::Ios,
        bluetooth_guard_host: BluetoothGuardHost {
            bluetooth_permission_query: true,
            bluetooth_authorisation_store: true,
            utf8_strings: true,
        },
        bluetooth_continuity_target: BluetoothContinuityTarget::Ios,
        bluetooth_continuity_host: BluetoothContinuityHost {
            bluetooth_state_restoration: true,
            persistent_storage: true,
            bluetooth_power_monitoring: true,
            utf8_strings: true,
        },
        bluetooth_access_target: BluetoothAccessTarget::Ios,
        bluetooth_access_host: BluetoothAccessHost {
            accessibility_event_surface: true,
            accessible_labels_supported: true,
            utf8_strings: true,
        },
        bluetooth_profile_target: BluetoothProfileTarget::Ios,
        bluetooth_profile_host: BluetoothProfileHost { utf8_strings: true },
        colour_cue_target: crate::colour_cue_caprichio::Target::CpuOnly,
        colour_cue_host: crate::colour_cue_caprichio::RuntimeCapabilities {
            software_present: true,
        },
        sso_google_target: crate::google_sso_caprichio::Target::Browser,
        sso_google_host: crate::google_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
        sso_microsoft_target: crate::microsoft_sso_caprichio::Target::Browser,
        sso_microsoft_host: crate::microsoft_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
        sso_github_target: crate::github_sso_caprichio::Target::Browser,
        sso_github_host: crate::github_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
        sso_x_target: crate::x_sso_caprichio::Target::Browser,
        sso_x_host: crate::x_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
        sso_meta_target: crate::meta_sso_caprichio::Target::Browser,
        sso_meta_host: crate::meta_sso_caprichio::RuntimeCapabilities {
            https_client: true,
            external_user_agent: true,
            secure_storage: true,
            utf8_strings: true,
        },
    }
}

const NVIDIA_CONTRACT: &str = "goya.hardware.gpu_compute.nvidia_cuda.v1";
const AMD_DESKTOP_CONTRACT: &str = "goya.hardware.cpu_compute.amd_desktop.v1";
const APPLE_A_CONTRACT: &str = "goya.hardware.neural_accel.apple_a.v1";
const APPLE_M_CONTRACT: &str = "goya.hardware.neural_accel.apple_m.v1";
const SNAPDRAGON_CONTRACT: &str = "goya.hardware.neural_accel.snapdragon.v1";

fn rule(platform: &'static str, directive: Directive, options: &[&str]) -> Rule {
    Rule {
        platform,
        feature: "gpu.compute".to_string(),
        directive,
        options: options.iter().map(|option| (*option).to_string()).collect(),
    }
}

#[test]
fn eligibility_table_matches_the_spec_pairs() {
    // gpu_compute families serve linux and windows only.
    assert!(platform_eligible(NVIDIA_CONTRACT, "linux"));
    assert!(platform_eligible(NVIDIA_CONTRACT, "windows"));
    assert!(!platform_eligible(NVIDIA_CONTRACT, "macos"));
    // SoC neural families serve android only.
    assert!(platform_eligible(SNAPDRAGON_CONTRACT, "android"));
    assert!(!platform_eligible(SNAPDRAGON_CONTRACT, "linux"));
    assert!(!platform_eligible(SNAPDRAGON_CONTRACT, "android_tv"));
    // Apple neural families serve ios, macos and tvos.
    for platform in ["ios", "macos", "tvos"] {
        assert!(platform_eligible(APPLE_M_CONTRACT, platform));
    }
    assert!(!platform_eligible(APPLE_M_CONTRACT, "windows"));
    // Contracts in no listed family serve every platform, even unusual
    // ones such as webos.
    assert!(platform_eligible("goya.network.fetch.v1", "webos"));
    assert!(platform_eligible("goya.network.fetch.v1", "android"));
    // Unknown platform names are eligible nowhere.
    for platform in ["plan9", "", "Linux", "windowsxp"] {
        assert!(!platform_eligible(NVIDIA_CONTRACT, platform));
        assert!(!platform_eligible("goya.network.fetch.v1", platform));
    }
}

#[test]
fn only_use_resolves_the_first_passing_nvidia_catalog_row() {
    // The catalog opens with GTX 10-series parts that carry no Tensor
    // Cores; under Delegated they fail their own lower_checked and the
    // first Tensor-Core row, "RTX 2060", is the passing sample.
    let rules = [rule("linux", Directive::OnlyUse, &[NVIDIA_CONTRACT])];
    let resolutions = resolve(&rules, Workload::Delegated, &host()).unwrap();
    assert_eq!(resolutions.len(), 1);
    let resolution = &resolutions[0];
    assert_eq!(resolution.contract, NVIDIA_CONTRACT);
    assert_eq!(resolution.recipe, "nvidia-cuda-checked-launch-plan");
    assert_eq!(resolution.recipe_version, "0.0.1");
    assert_eq!(resolution.sample, "RTX 2060");
    assert_eq!(resolution.directive, Directive::OnlyUse);
    assert_eq!(resolution.directive.as_str(), "only-use");
    assert!(resolution.platform == "linux");
    assert!(!resolution.canonical_ir.is_empty());
    assert!(resolution.canonical_ir.contains("gpu=RTX 2060\n"));
    assert!(resolution
        .canonical_ir
        .contains("execution=none_attempted\n"));
    assert_eq!(resolution.marker(), "resolution=registry_negotiated");
}

#[test]
fn resolution_is_deterministic_for_identical_requests() {
    let rules = [
        rule("linux", Directive::OnlyUse, &[NVIDIA_CONTRACT]),
        rule(
            "linux",
            Directive::Fallback,
            &[NVIDIA_CONTRACT, AMD_DESKTOP_CONTRACT],
        ),
        rule("linux", Directive::MustUse, &[AMD_DESKTOP_CONTRACT]),
    ];
    let host = host();
    let first = resolve(&rules, Workload::Delegated, &host).unwrap();
    let second = resolve(&rules, Workload::Delegated, &host).unwrap();
    assert_eq!(first, second);
}

#[test]
fn missing_host_facility_refuses_with_e1021() {
    let mut host = host();
    host.nvidia_cuda_host.cuda_device = false;
    let rules = [rule("linux", Directive::OnlyUse, &[NVIDIA_CONTRACT])];
    let error = resolve(&rules, Workload::Delegated, &host).unwrap_err();
    match error {
        Gssh5Diagnostic::NegotiationFailed { contract, .. } => {
            assert_eq!(contract, NVIDIA_CONTRACT);
        }
        other => panic!("expected NegotiationFailed, got {other:?}"),
    }
    assert!(error.to_string().contains("GY-E1024"));
    assert!(error.to_string().contains(NVIDIA_CONTRACT));
}

#[test]
fn unregistered_option_refuses_with_e1020() {
    let unknown = "goya.hardware.gpu_compute.does_not_exist.v1";
    let rules = [rule("linux", Directive::OnlyUse, &[unknown])];
    let error = resolve(&rules, Workload::Delegated, &host()).unwrap_err();
    assert_eq!(
        error,
        Gssh5Diagnostic::UnknownCapability(unknown.to_string())
    );
    assert!(error.to_string().contains("GY-E1023"));
    assert!(error.to_string().contains(unknown));
}

#[test]
fn ineligible_family_platform_pair_refuses_with_e1022() {
    // Eligibility is a family property, not a host property: even a host
    // that reports Snapdragon facilities cannot serve a linux rule.
    let rules = [rule("linux", Directive::OnlyUse, &[SNAPDRAGON_CONTRACT])];
    let error = resolve(&rules, Workload::Delegated, &host()).unwrap_err();
    assert_eq!(
        error,
        Gssh5Diagnostic::PlatformIneligible {
            contract: SNAPDRAGON_CONTRACT,
            platform: "linux",
        }
    );
    assert!(error.to_string().contains("GY-E1025"));
}

#[test]
fn cede_never_resolves_by_contract() {
    let rules = [rule("linux", Directive::Cede, &[NVIDIA_CONTRACT])];
    let error = resolve(&rules, Workload::Delegated, &host()).unwrap_err();
    assert_eq!(error, Gssh5Diagnostic::UnsupportedDirective);
    assert!(error.to_string().contains("GY-E1023"));
}

#[test]
fn unknown_platform_refuses_as_bad_platform() {
    let rules = [rule("plan9", Directive::OnlyUse, &[NVIDIA_CONTRACT])];
    let error = resolve(&rules, Workload::Delegated, &host()).unwrap_err();
    assert_eq!(error, Gssh5Diagnostic::BadPlatform);
    assert!(error.to_string().contains("GY-E1023"));
}

#[test]
fn fallback_takes_the_first_option_that_resolves() {
    // Option 1 (apple_a) fails for a linux rule: the A-series family is
    // not eligible there (D18). The fallback proceeds to the desktop CPU
    // family, which is eligible on linux and negotiates.
    let rules = [rule(
        "linux",
        Directive::Fallback,
        &[APPLE_A_CONTRACT, AMD_DESKTOP_CONTRACT],
    )];
    let resolutions = resolve(&rules, Workload::Delegated, &host()).unwrap();
    assert_eq!(resolutions.len(), 1);
    let resolution = &resolutions[0];
    assert_eq!(resolution.contract, AMD_DESKTOP_CONTRACT);
    assert_eq!(resolution.recipe, "amd-desktop-bounded-worker-plan");
    assert_eq!(resolution.sample, "Phenom II");
    assert!(!resolution.canonical_ir.is_empty());
}

#[test]
fn fallback_past_a_host_facility_failure() {
    // On macos the A-series family is eligible, but this host reports no
    // Neural Engine, so its negotiation fails; the fallback reaches the
    // M-series family and resolves there.
    let mut host = host();
    host.apple_a_accelerator_host.neural_engine = false;
    let rules = [rule(
        "macos",
        Directive::Fallback,
        &[APPLE_A_CONTRACT, APPLE_M_CONTRACT],
    )];
    let resolutions = resolve(&rules, Workload::Delegated, &host).unwrap();
    assert_eq!(resolutions.len(), 1);
    assert_eq!(resolutions[0].contract, APPLE_M_CONTRACT);
    assert_eq!(resolutions[0].sample, "M1");
}

#[test]
fn choice_use_takes_the_first_success() {
    let rules = [rule(
        "linux",
        Directive::ChoiceUse,
        &[NVIDIA_CONTRACT, AMD_DESKTOP_CONTRACT],
    )];
    let resolutions = resolve(&rules, Workload::Delegated, &host()).unwrap();
    assert_eq!(resolutions.len(), 1);
    assert_eq!(resolutions[0].contract, NVIDIA_CONTRACT);
    assert_eq!(resolutions[0].sample, "RTX 2060");
    assert_eq!(resolutions[0].directive.as_str(), "choice-use");
}

#[test]
fn general_workload_refuses_matrix_gated_families() {
    // Under General the resolver reports no Int8 model facility, so the
    // NVIDIA family's own lower_checked refuses every catalog row.
    let rules = [rule("linux", Directive::OnlyUse, &[NVIDIA_CONTRACT])];
    let error = resolve(&rules, Workload::General, &host()).unwrap_err();
    match error {
        Gssh5Diagnostic::NegotiationFailed { contract, .. } => {
            assert_eq!(contract, NVIDIA_CONTRACT);
        }
        other => panic!("expected NegotiationFailed, got {other:?}"),
    }
    assert!(error.to_string().contains("GY-E1024"));
}

#[test]
fn general_matches_delegated_on_cpu_families() {
    // CPU families have no model facility: both workload classes
    // negotiate identically.
    let rules = [rule("linux", Directive::MustUse, &[AMD_DESKTOP_CONTRACT])];
    let delegated = resolve(&rules, Workload::Delegated, &host()).unwrap();
    let general = resolve(&rules, Workload::General, &host()).unwrap();
    assert_eq!(delegated, general);
    assert_eq!(delegated[0].sample, "Phenom II");
    assert_eq!(delegated[0].recipe_version, "0.0.1");
}

#[test]
fn cpu_family_negotiates_on_linux_and_fails_closed_without_a_runtime() {
    let rules = [rule("linux", Directive::MustUse, &[AMD_DESKTOP_CONTRACT])];
    let resolutions = resolve(&rules, Workload::General, &host()).unwrap();
    assert_eq!(resolutions[0].contract, AMD_DESKTOP_CONTRACT);
    assert_eq!(resolutions[0].sample, "Phenom II");
    assert!(resolutions[0].canonical_ir.contains("target=amd_desktop\n"));
    assert!(resolutions[0].canonical_ir.contains("isa=sse3\n"));

    let mut host = host();
    host.amd_desktop_host.x86_64_runtime = false;
    let error = resolve(&rules, Workload::General, &host).unwrap_err();
    match error {
        Gssh5Diagnostic::NegotiationFailed { contract, .. } => {
            assert_eq!(contract, AMD_DESKTOP_CONTRACT);
        }
        other => panic!("expected NegotiationFailed, got {other:?}"),
    }
    assert!(error.to_string().contains("GY-E1024"));
}

#[test]
fn empty_rules_resolve_to_an_empty_vector() {
    let resolutions = resolve(&[], Workload::Delegated, &host()).unwrap();
    assert!(resolutions.is_empty());
}

#[test]
fn only_use_requires_every_option_to_negotiate() {
    // The second option carries no host facilities on this mutated host,
    // so the strict directive refuses with that option's error even
    // though the first option resolved.
    let mut host = host();
    host.amd_desktop_host.x86_64_runtime = false;
    let rules = [rule(
        "linux",
        Directive::MustUse,
        &[NVIDIA_CONTRACT, AMD_DESKTOP_CONTRACT],
    )];
    let error = resolve(&rules, Workload::Delegated, &host).unwrap_err();
    match error {
        Gssh5Diagnostic::NegotiationFailed { contract, .. } => {
            assert_eq!(contract, AMD_DESKTOP_CONTRACT);
        }
        other => panic!("expected NegotiationFailed, got {other:?}"),
    }
}

#[test]
fn catalog_less_families_negotiate_with_empty_samples() {
    let rules = [
        rule("webos", Directive::MustUse, &["goya.network.fetch.v1"]),
        rule("webos", Directive::MustUse, &["goya.storage.kv.v1"]),
        rule(
            "webos",
            Directive::MustUse,
            &["goya.compute.work_queue.bounded_process_local.v1"],
        ),
    ];
    let resolutions = resolve(&rules, Workload::General, &host()).unwrap();
    assert_eq!(resolutions.len(), 3);
    for resolution in &resolutions {
        assert_eq!(resolution.sample, "");
        assert!(!resolution.canonical_ir.is_empty());
    }
    assert_eq!(resolutions[0].recipe, "browser-fetch");
    assert_eq!(resolutions[0].recipe_version, "0.0.1");
    assert_eq!(resolutions[1].recipe, "browser-indexeddb");
}

#[test]
fn registered_but_resolution_ineligible_contracts_refuse_with_e1020() {
    // metal is registered but has no resolver support in this profile
    // (D19); eligibility passes on macos, negotiation refuses with the
    // GY-E1023 code.
    let metal = "goya.hardware.gpu_compute.apple_silicon_metal.v1";
    assert!(platform_eligible(metal, "macos"));
    let rules = [rule("macos", Directive::OnlyUse, &[metal])];
    let error = resolve(&rules, Workload::Delegated, &host()).unwrap_err();
    assert_eq!(error, Gssh5Diagnostic::UnknownCapability(metal.to_string()));
    assert!(error.to_string().contains("GY-E1023"));
}
