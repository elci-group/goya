//! Negotiation and lowering of supported contracts.
use super::*;

/// Stamps out the uniform shape shared by every typed declaration arm:
/// fetch the declaration, normalize it into checked IR, and lower it
/// against the host profile's target and runtime facilities.
macro_rules! checked_arm {
    ($request:ident, $host:ident, $module:ident, $field:ident, $error:ident, $artifact:ident, $target:ident, $host_field:ident $(,)?) => {{
        let declaration = $request
            .$field
            .clone()
            .ok_or(NegotiationError::MissingDeclaration {
                capability: crate::$module::CONTRACT,
            })?;
        let ir = declaration.normalize().map_err(NegotiationError::$error)?;
        Artifact::$artifact(
            ir.lower_checked($host.$target, $host.$host_field)
                .map_err(NegotiationError::$error)?,
        )
    }};
}

/// Stamps out the uniform shape for single-host declaration arms:
/// fetch the declaration, normalize it into checked IR, and lower it
/// against a single host profile field.
macro_rules! checked_arm_single {
    ($request:ident, $host:ident, $module:ident, $field:ident, $error:ident, $artifact:ident, $host_field:ident $(,)?) => {{
        let declaration = $request
            .$field
            .clone()
            .ok_or(NegotiationError::MissingDeclaration {
                capability: crate::$module::CONTRACT,
            })?;
        let ir = declaration.normalize().map_err(NegotiationError::$error)?;
        Artifact::$artifact(
            ir.lower_checked($host.$host_field)
                .map_err(NegotiationError::$error)?,
        )
    }};
}

/// Negotiate requested contract IDs in lexical order. Only the exact IDs listed by
/// [`supported_contracts`] are supported. Draft catalog IDs are not evidence of
/// conformance and return `UnsupportedCapability` until an implementation proves
/// the contract.
pub fn negotiate(
    request: &Request,
    host: HostProfile,
) -> Result<Vec<NegotiatedCapability>, NegotiationError> {
    let mut ordered = BTreeSet::new();
    for id in &request.capabilities {
        if !ordered.insert(id.as_str()) {
            return Err(NegotiationError::DuplicateCapability(id.clone()));
        }
    }

    for id in &ordered {
        if !super::supported_contracts().contains(id) {
            if catalog::find(id).is_some() {
                return Err(NegotiationError::UnsupportedCapability((*id).to_owned()));
            }
            return Err(NegotiationError::UnknownCapability((*id).to_owned()));
        }
    }

    // Check that all provided declarations match requested capabilities
    let declarations = [
        (request.network.is_some(), crate::CONTRACT, "network"),
        (
            request.storage.is_some(),
            crate::storage::CONTRACT,
            "storage",
        ),
        (
            request.memory.is_some(),
            crate::memory_caprichio::CONTRACT,
            "memory",
        ),
        (
            request.compute.is_some(),
            crate::compute_caprichio::CONTRACT,
            "compute",
        ),
        (
            request.data.is_some(),
            crate::data_caprichio::CONTRACT,
            "data",
        ),
        (
            request.progress.is_some(),
            crate::progress_caprichio::CONTRACT,
            "progress",
        ),
        (
            request.checksum.is_some(),
            crate::checksum_caprichio::CONTRACT,
            "checksum",
        ),
        (
            request.retry.is_some(),
            crate::retry_caprichio::CONTRACT,
            "retry",
        ),
        (
            request.filesystem.is_some(),
            crate::filesystem_caprichio::CONTRACT,
            "filesystem",
        ),
        (
            request.colour_cue.is_some(),
            crate::colour_cue_caprichio::CONTRACT,
            "colour_cue",
        ),
        (
            request.sso_google.is_some(),
            crate::google_sso_caprichio::CONTRACT,
            "sso_google",
        ),
        (
            request.sso_microsoft.is_some(),
            crate::microsoft_sso_caprichio::CONTRACT,
            "sso_microsoft",
        ),
        (
            request.sso_github.is_some(),
            crate::github_sso_caprichio::CONTRACT,
            "sso_github",
        ),
        (
            request.sso_x.is_some(),
            crate::x_sso_caprichio::CONTRACT,
            "sso_x",
        ),
        (
            request.sso_meta.is_some(),
            crate::meta_sso_caprichio::CONTRACT,
            "sso_meta",
        ),
        (
            request.http.is_some(),
            crate::http_caprichio::CONTRACT,
            "http",
        ),
        (
            request.stream.is_some(),
            crate::stream_caprichio::CONTRACT,
            "stream",
        ),
        (
            request.compression.is_some(),
            crate::compression_caprichio::CONTRACT,
            "compression",
        ),
        (
            request.batching.is_some(),
            crate::batching_caprichio::CONTRACT,
            "batching",
        ),
        (
            request.deadline.is_some(),
            crate::deadline_caprichio::CONTRACT,
            "deadline",
        ),
        (
            request.direct_tuning.is_some(),
            crate::direct_tuning_caprichio::CONTRACT,
            "direct_tuning",
        ),
        (request.csv.is_some(), crate::csv_caprichio::CONTRACT, "csv"),
        (
            request.priority.is_some(),
            crate::priority_caprichio::CONTRACT,
            "priority",
        ),
        (
            request.parallelism.is_some(),
            crate::parallelism_caprichio::CONTRACT,
            "parallelism",
        ),
        (
            request.input_validation.is_some(),
            crate::input_validation_caprichio::CONTRACT,
            "input_validation",
        ),
        (
            request.keychain.is_some(),
            crate::keychain_caprichio::CONTRACT,
            "keychain",
        ),
        (
            request.mediatek_neural_accel.is_some(),
            crate::mediatek_accelerator_caprichio::CONTRACT,
            "mediatek_neural_accel",
        ),
        (
            request.tensor_neural_accel.is_some(),
            crate::tensor_accelerator_caprichio::CONTRACT,
            "tensor_neural_accel",
        ),
        (
            request.kirin_neural_accel.is_some(),
            crate::kirin_accelerator_caprichio::CONTRACT,
            "kirin_neural_accel",
        ),
        (
            request.nvidia_cuda.is_some(),
            crate::nvidia_accelerator_caprichio::CONTRACT,
            "nvidia_cuda",
        ),
        (
            request.amd_gpu.is_some(),
            crate::amd_gpu_caprichio::CONTRACT,
            "amd_gpu",
        ),
        (
            request.amd_apu_gpu.is_some(),
            crate::amd_apu_gpu_caprichio::CONTRACT,
            "amd_apu_gpu",
        ),
        (
            request.intel_gpu.is_some(),
            crate::intel_gpu_caprichio::CONTRACT,
            "intel_gpu",
        ),
        (
            request.snapdragon_neural_accel.is_some(),
            crate::snapdragon_accelerator_caprichio::CONTRACT,
            "snapdragon_neural_accel",
        ),
        (
            request.exynos_neural_accel.is_some(),
            crate::exynos_accelerator_caprichio::CONTRACT,
            "exynos_neural_accel",
        ),
        (
            request.apple_a_neural_accel.is_some(),
            crate::apple_a_caprichio::CONTRACT,
            "apple_a_neural_accel",
        ),
        (
            request.apple_m_neural_accel.is_some(),
            crate::apple_m_caprichio::CONTRACT,
            "apple_m_neural_accel",
        ),
        (
            request.amd_desktop.is_some(),
            crate::amd_desktop_caprichio::CONTRACT,
            "amd_desktop",
        ),
        (
            request.amd_apu.is_some(),
            crate::amd_apu_caprichio::CONTRACT,
            "amd_apu",
        ),
        (
            request.amd_threadripper.is_some(),
            crate::amd_threadripper_caprichio::CONTRACT,
            "amd_threadripper",
        ),
        (
            request.amd_epyc.is_some(),
            crate::amd_epyc_caprichio::CONTRACT,
            "amd_epyc",
        ),
        (
            request.intel_desktop.is_some(),
            crate::intel_desktop_caprichio::CONTRACT,
            "intel_desktop",
        ),
        (
            request.intel_mobile.is_some(),
            crate::intel_mobile_caprichio::CONTRACT,
            "intel_mobile",
        ),
        (
            request.intel_xeon.is_some(),
            crate::intel_xeon_caprichio::CONTRACT,
            "intel_xeon",
        ),
        (
            request.metal_compute.is_some(),
            crate::metal_caprichio::CONTRACT,
            "metal_compute",
        ),
        (
            request.touch_id.is_some(),
            crate::touch_id_caprichio::CONTRACT,
            "touch_id",
        ),
        (
            request.face_id.is_some(),
            crate::face_id_caprichio::CONTRACT,
            "face_id",
        ),
        (
            request.apple_pay.is_some(),
            crate::apple_pay_caprichio::CONTRACT,
            "apple_pay",
        ),
        (
            request.windows_hello.is_some(),
            crate::windows_hello_caprichio::CONTRACT,
            "windows_hello",
        ),
        (
            request.google_pay.is_some(),
            crate::google_pay_caprichio::CONTRACT,
            "google_pay",
        ),
        (
            request.samsung_pay.is_some(),
            crate::samsung_pay_caprichio::CONTRACT,
            "samsung_pay",
        ),
        (
            request.bluetooth_central.is_some(),
            crate::bluetooth_caprichio::CONTRACT,
            "bluetooth_central",
        ),
        (
            request.bluetooth_gatt.is_some(),
            crate::bluetooth_control_caprichio::CONTRACT,
            "bluetooth_gatt",
        ),
        (
            request.bluetooth_stream.is_some(),
            crate::bluetooth_stream_caprichio::CONTRACT,
            "bluetooth_stream",
        ),
        (
            request.bluetooth_guard.is_some(),
            crate::bluetooth_guard_caprichio::CONTRACT,
            "bluetooth_guard",
        ),
        (
            request.bluetooth_continuity.is_some(),
            crate::bluetooth_continuity_caprichio::CONTRACT,
            "bluetooth_continuity",
        ),
        (
            request.bluetooth_access.is_some(),
            crate::bluetooth_access_caprichio::CONTRACT,
            "bluetooth_access",
        ),
        (
            request.bluetooth_profile.is_some(),
            crate::bluetooth_profile_caprichio::CONTRACT,
            "bluetooth_profile",
        ),
    ];
    for (is_some, contract, kind) in declarations {
        if is_some && !ordered.contains(contract) {
            return Err(NegotiationError::UnexpectedDeclaration { kind });
        }
    }

    // Per-model accelerator contracts are catalog identities, not
    // registry-negotiable (GSSH/6 spec, docs/gssh/GSSH-6.md); a supplied
    // declaration is refused, never dropped.
    if request.accelerator_model.is_some() {
        return Err(NegotiationError::UnexpectedDeclaration {
            kind: "accelerator_model",
        });
    }

    let mut result = Vec::with_capacity(ordered.len());
    for id in ordered {
        let artifact = match id {
            crate::CONTRACT => {
                let declaration = request
                    .network
                    .ok_or(NegotiationError::MissingDeclaration {
                        capability: crate::CONTRACT,
                    })?;
                let ir = declaration.normalize().map_err(NegotiationError::Network)?;
                Artifact::Network(
                    ir.lower_checked(host.network_target, host.network_runtime)
                        .map_err(NegotiationError::Network)?,
                )
            }
            crate::storage::CONTRACT => {
                let declaration =
                    request
                        .storage
                        .clone()
                        .ok_or(NegotiationError::MissingDeclaration {
                            capability: crate::storage::CONTRACT,
                        })?;
                let ir = declaration.normalize().map_err(NegotiationError::Storage)?;
                Artifact::Storage(
                    ir.lower(host.storage_target, host.storage_runtime)
                        .map_err(NegotiationError::Storage)?,
                )
            }
            crate::memory_caprichio::CONTRACT => {
                let declaration = request.memory.ok_or(NegotiationError::MissingDeclaration {
                    capability: crate::memory_caprichio::CONTRACT,
                })?;
                let ir = declaration.normalize().map_err(NegotiationError::Memory)?;
                Artifact::Memory(
                    ir.lower(host.memory_target, host.memory_runtime)
                        .map_err(NegotiationError::Memory)?,
                )
            }
            crate::compute_caprichio::CONTRACT => {
                let declaration = request
                    .compute
                    .ok_or(NegotiationError::MissingDeclaration {
                        capability: crate::compute_caprichio::CONTRACT,
                    })?;
                let ir = declaration.normalize().map_err(NegotiationError::Compute)?;
                Artifact::Compute(
                    ir.lower_checked(host.compute_target, host.compute_runtime)
                        .map_err(NegotiationError::Compute)?,
                )
            }
            crate::data_caprichio::CONTRACT => {
                checked_arm_single!(request, host, data_caprichio, data, Data, Data, data_host,)
            }
            crate::progress_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    progress_caprichio,
                    progress,
                    Progress,
                    Progress,
                    progress_target,
                    progress_runtime,
                )
            }
            crate::checksum_caprichio::CONTRACT => {
                checked_arm_single!(
                    request,
                    host,
                    checksum_caprichio,
                    checksum,
                    Checksum,
                    Checksum,
                    checksum_host,
                )
            }
            crate::retry_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    retry_caprichio,
                    retry,
                    Retry,
                    Retry,
                    retry_target,
                    retry_runtime,
                )
            }
            crate::filesystem_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    filesystem_caprichio,
                    filesystem,
                    Filesystem,
                    Filesystem,
                    filesystem_target,
                    filesystem_host,
                )
            }
            crate::colour_cue_caprichio::CONTRACT => {
                let declaration =
                    request
                        .colour_cue
                        .ok_or(NegotiationError::MissingDeclaration {
                            capability: crate::colour_cue_caprichio::CONTRACT,
                        })?;
                let ir = declaration
                    .normalize()
                    .map_err(NegotiationError::ColourCue)?;
                Artifact::ColourCue(
                    ir.lower(host.colour_cue_target, host.colour_cue_host)
                        .map_err(NegotiationError::ColourCue)?,
                )
            }
            crate::http_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    http_caprichio,
                    http,
                    Http,
                    Http,
                    http_target,
                    http_runtime,
                )
            }
            crate::stream_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    stream_caprichio,
                    stream,
                    Stream,
                    Stream,
                    stream_target,
                    stream_runtime,
                )
            }
            crate::compression_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    compression_caprichio,
                    compression,
                    Compression,
                    Compression,
                    compression_target,
                    compression_host,
                )
            }
            crate::batching_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    batching_caprichio,
                    batching,
                    Batching,
                    Batching,
                    batching_target,
                    batching_runtime,
                )
            }
            crate::deadline_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    deadline_caprichio,
                    deadline,
                    Deadline,
                    Deadline,
                    deadline_target,
                    deadline_runtime,
                )
            }
            crate::direct_tuning_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    direct_tuning_caprichio,
                    direct_tuning,
                    DirectTuning,
                    DirectTuning,
                    direct_tuning_target,
                    direct_tuning_runtime,
                )
            }
            crate::direct_tuning_caprichio::CONTRACT => {
                let declaration =
                    request
                        .direct_tuning
                        .ok_or(NegotiationError::MissingDeclaration {
                            capability: crate::direct_tuning_caprichio::CONTRACT,
                        })?;
                let ir = declaration
                    .normalize()
                    .map_err(NegotiationError::DirectTuning)?;
                Artifact::DirectTuning(
                    ir.lower_checked(host.direct_tuning_target, host.direct_tuning_runtime)
                        .map_err(NegotiationError::DirectTuning)?,
                )
            }
            crate::csv_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    csv_caprichio,
                    csv,
                    Csv,
                    Csv,
                    csv_target,
                    csv_host,
                )
            }
            crate::priority_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    priority_caprichio,
                    priority,
                    Priority,
                    Priority,
                    priority_target,
                    priority_host,
                )
            }
            crate::parallelism_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    parallelism_caprichio,
                    parallelism,
                    Parallelism,
                    Parallelism,
                    parallelism_target,
                    parallelism_runtime,
                )
            }
            crate::input_validation_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    input_validation_caprichio,
                    input_validation,
                    InputValidation,
                    InputValidation,
                    input_validation_target,
                    input_validation_host,
                )
            }
            crate::keychain_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    keychain_caprichio,
                    keychain,
                    Keychain,
                    Keychain,
                    keychain_target,
                    keychain_host,
                )
            }
            crate::mediatek_accelerator_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    mediatek_accelerator_caprichio,
                    mediatek_neural_accel,
                    MediaTekAccelerator,
                    MediaTekAccelerator,
                    mediatek_neural_accel_target,
                    mediatek_neural_accel_host,
                )
            }
            crate::tensor_accelerator_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    tensor_accelerator_caprichio,
                    tensor_neural_accel,
                    TensorAccelerator,
                    TensorAccelerator,
                    tensor_neural_accel_target,
                    tensor_neural_accel_host,
                )
            }
            crate::kirin_accelerator_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    kirin_accelerator_caprichio,
                    kirin_neural_accel,
                    KirinAccelerator,
                    KirinAccelerator,
                    kirin_neural_accel_target,
                    kirin_neural_accel_host,
                )
            }
            crate::nvidia_accelerator_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    nvidia_accelerator_caprichio,
                    nvidia_cuda,
                    NvidiaCuda,
                    NvidiaCuda,
                    nvidia_cuda_target,
                    nvidia_cuda_host,
                )
            }
            crate::snapdragon_accelerator_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    snapdragon_accelerator_caprichio,
                    snapdragon_neural_accel,
                    SnapdragonAccelerator,
                    SnapdragonAccelerator,
                    snapdragon_accelerator_target,
                    snapdragon_accelerator_host,
                )
            }
            crate::exynos_accelerator_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    exynos_accelerator_caprichio,
                    exynos_neural_accel,
                    ExynosAccelerator,
                    ExynosAccelerator,
                    exynos_accelerator_target,
                    exynos_accelerator_host,
                )
            }
            crate::apple_a_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    apple_a_caprichio,
                    apple_a_neural_accel,
                    AppleAAccelerator,
                    AppleAAccelerator,
                    apple_a_accelerator_target,
                    apple_a_accelerator_host,
                )
            }
            crate::apple_m_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    apple_m_caprichio,
                    apple_m_neural_accel,
                    AppleMAccelerator,
                    AppleMAccelerator,
                    apple_m_accelerator_target,
                    apple_m_accelerator_host,
                )
            }
            crate::amd_desktop_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    amd_desktop_caprichio,
                    amd_desktop,
                    AmdDesktop,
                    AmdDesktop,
                    amd_desktop_target,
                    amd_desktop_host,
                )
            }
            crate::amd_apu_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    amd_apu_caprichio,
                    amd_apu,
                    AmdApu,
                    AmdApu,
                    amd_apu_target,
                    amd_apu_host,
                )
            }
            crate::amd_threadripper_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    amd_threadripper_caprichio,
                    amd_threadripper,
                    AmdThreadripper,
                    AmdThreadripper,
                    amd_threadripper_target,
                    amd_threadripper_host,
                )
            }
            crate::amd_epyc_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    amd_epyc_caprichio,
                    amd_epyc,
                    AmdEpyc,
                    AmdEpyc,
                    amd_epyc_target,
                    amd_epyc_host,
                )
            }
            crate::intel_desktop_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    intel_desktop_caprichio,
                    intel_desktop,
                    IntelDesktop,
                    IntelDesktop,
                    intel_desktop_target,
                    intel_desktop_host,
                )
            }
            crate::intel_mobile_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    intel_mobile_caprichio,
                    intel_mobile,
                    IntelMobile,
                    IntelMobile,
                    intel_mobile_target,
                    intel_mobile_host,
                )
            }
            crate::intel_xeon_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    intel_xeon_caprichio,
                    intel_xeon,
                    IntelXeon,
                    IntelXeon,
                    intel_xeon_target,
                    intel_xeon_host,
                )
            }
            crate::amd_gpu_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    amd_gpu_caprichio,
                    amd_gpu,
                    AmdGpu,
                    AmdGpu,
                    amd_gpu_target,
                    amd_gpu_host,
                )
            }
            crate::amd_apu_gpu_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    amd_apu_gpu_caprichio,
                    amd_apu_gpu,
                    AmdApuGpu,
                    AmdApuGpu,
                    amd_apu_gpu_target,
                    amd_apu_gpu_host,
                )
            }
            crate::intel_gpu_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    intel_gpu_caprichio,
                    intel_gpu,
                    IntelGpu,
                    IntelGpu,
                    intel_gpu_target,
                    intel_gpu_host,
                )
            }
            crate::metal_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    metal_caprichio,
                    metal_compute,
                    Metal,
                    Metal,
                    metal_target,
                    metal_runtime,
                )
            }
            crate::touch_id_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    touch_id_caprichio,
                    touch_id,
                    TouchId,
                    TouchId,
                    touch_id_target,
                    touch_id_host,
                )
            }
            crate::face_id_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    face_id_caprichio,
                    face_id,
                    FaceId,
                    FaceId,
                    face_id_target,
                    face_id_host,
                )
            }
            crate::apple_pay_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    apple_pay_caprichio,
                    apple_pay,
                    ApplePay,
                    ApplePay,
                    apple_pay_target,
                    apple_pay_host,
                )
            }
            crate::windows_hello_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    windows_hello_caprichio,
                    windows_hello,
                    WindowsHello,
                    WindowsHello,
                    windows_hello_target,
                    windows_hello_host,
                )
            }
            crate::google_pay_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    google_pay_caprichio,
                    google_pay,
                    GooglePay,
                    GooglePay,
                    google_pay_target,
                    google_pay_host,
                )
            }
            crate::samsung_pay_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    samsung_pay_caprichio,
                    samsung_pay,
                    SamsungPay,
                    SamsungPay,
                    samsung_pay_target,
                    samsung_pay_host,
                )
            }
            crate::bluetooth_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    bluetooth_caprichio,
                    bluetooth_central,
                    Bluetooth,
                    Bluetooth,
                    bluetooth_central_target,
                    bluetooth_central_host,
                )
            }
            crate::bluetooth_control_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    bluetooth_control_caprichio,
                    bluetooth_gatt,
                    BluetoothGatt,
                    BluetoothGatt,
                    bluetooth_gatt_target,
                    bluetooth_gatt_host,
                )
            }
            crate::bluetooth_stream_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    bluetooth_stream_caprichio,
                    bluetooth_stream,
                    BluetoothStream,
                    BluetoothStream,
                    bluetooth_stream_target,
                    bluetooth_stream_host,
                )
            }
            crate::bluetooth_guard_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    bluetooth_guard_caprichio,
                    bluetooth_guard,
                    BluetoothGuard,
                    BluetoothGuard,
                    bluetooth_guard_target,
                    bluetooth_guard_host,
                )
            }
            crate::bluetooth_continuity_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    bluetooth_continuity_caprichio,
                    bluetooth_continuity,
                    BluetoothContinuity,
                    BluetoothContinuity,
                    bluetooth_continuity_target,
                    bluetooth_continuity_host,
                )
            }
            crate::bluetooth_access_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    bluetooth_access_caprichio,
                    bluetooth_access,
                    BluetoothAccess,
                    BluetoothAccess,
                    bluetooth_access_target,
                    bluetooth_access_host,
                )
            }
            crate::bluetooth_profile_caprichio::CONTRACT => {
                checked_arm!(
                    request,
                    host,
                    bluetooth_profile_caprichio,
                    bluetooth_profile,
                    BluetoothProfile,
                    BluetoothProfile,
                    bluetooth_profile_target,
                    bluetooth_profile_host,
                )
            }
            crate::google_sso_caprichio::CONTRACT => {
                let declaration = request.sso_google.clone().ok_or(
                    NegotiationError::MissingDeclaration {
                        capability: crate::google_sso_caprichio::CONTRACT,
                    },
                )?;
                let ir = declaration.normalize().map_err(NegotiationError::GoogleSso)?;
                Artifact::GoogleSso(
                    ir.lower_checked(host.sso_google_target, host.sso_google_host)
                        .map_err(NegotiationError::GoogleSso)?,
                )
            }
            crate::microsoft_sso_caprichio::CONTRACT => {
                let declaration = request.sso_microsoft.clone().ok_or(
                    NegotiationError::MissingDeclaration {
                        capability: crate::microsoft_sso_caprichio::CONTRACT,
                    },
                )?;
                let ir = declaration.normalize().map_err(NegotiationError::MicrosoftSso)?;
                Artifact::MicrosoftSso(
                    ir.lower_checked(host.sso_microsoft_target, host.sso_microsoft_host)
                        .map_err(NegotiationError::MicrosoftSso)?,
                )
            }
            crate::github_sso_caprichio::CONTRACT => {
                let declaration = request.sso_github.clone().ok_or(
                    NegotiationError::MissingDeclaration {
                        capability: crate::github_sso_caprichio::CONTRACT,
                    },
                )?;
                let ir = declaration.normalize().map_err(NegotiationError::GithubSso)?;
                Artifact::GithubSso(
                    ir.lower_checked(host.sso_github_target, host.sso_github_host)
                        .map_err(NegotiationError::GithubSso)?,
                )
            }
            crate::x_sso_caprichio::CONTRACT => {
                let declaration = request.sso_x.clone().ok_or(
                    NegotiationError::MissingDeclaration {
                        capability: crate::x_sso_caprichio::CONTRACT,
                    },
                )?;
                let ir = declaration.normalize().map_err(NegotiationError::XSso)?;
                Artifact::XSso(
                    ir.lower_checked(host.sso_x_target, host.sso_x_host)
                        .map_err(NegotiationError::XSso)?,
                )
            }
            crate::meta_sso_caprichio::CONTRACT => {
                let declaration = request.sso_meta.clone().ok_or(
                    NegotiationError::MissingDeclaration {
                        capability: crate::meta_sso_caprichio::CONTRACT,
                    },
                )?;
                let ir = declaration.normalize().map_err(NegotiationError::MetaSso)?;
                Artifact::MetaSso(
                    ir.lower_checked(host.sso_meta_target, host.sso_meta_host)
                        .map_err(NegotiationError::MetaSso)?,
                )
            }
            _ => unreachable!("request IDs validated before lowering"),
        };
        let id = artifact.contract();
        result.push(NegotiatedCapability { id, artifact });
    }
    Ok(result)
}
