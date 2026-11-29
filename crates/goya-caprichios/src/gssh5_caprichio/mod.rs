//! GSSH/5 capability-backed exception resolution.
//!
//! This module implements the resolver described in
//! `docs/gssh/GSSH-5.md` (candidate profile, authored 28 November 2026;
//! decisions D16 and D17 in `docs/gssh/decisions.md`). A GSSH/5 `@platform`
//! rule may name registered capability contracts as its options; instead of
//! resolving from compiler self-knowledge, the resolver performs a checked,
//! deterministic, fail-closed negotiation against the caller-supplied host
//! profile (`crate::registry::HostProfile`).
//!
//! Per rule:
//!
//! * `cede` never resolves by contract and is refused here with
//!   `GY-E1020` (D10: a cede rule cannot excuse unsupported behavior).
//! * Every option must be an exact ID in
//!   `crate::registry::supported_contracts()`; anything else refuses with
//!   `GY-E1020` before eligibility is consulted.
//! * Platform eligibility (D16) is a fixed family→platform table; hosts
//!   never widen it. An ineligible family/platform pair refuses with
//!   `GY-E1022`.
//! * `only-use`, `must-use` and `invade` require every named option to
//!   negotiate; the first failure is the rule's error. `fallback`,
//!   `fallbacks` and `choice-use` negotiate options in authored order and
//!   the first success resolves; later options are not negotiated, and the
//!   artifact names the option that was taken.
//! * Negotiation is family-level (D17): for catalog-backed families the
//!   resolver attempts one canonical minimal declaration per catalog row
//!   in catalog order and the family resolves when a row passes the
//!   family's own `normalize()` + `lower_checked` against the host's
//!   facilities. The artifact records the passing row — a device fact,
//!   not a promise that the device ran work.
//!
//! # Workload classes
//!
//! [`Workload::Delegated`] negotiates with the family's model-quantization
//! facility set true (`int8_model` for NVIDIA, Intel GPU and the Android
//! SoC NPU families; `fp16_model` for Apple A/M; the `Int8Matrix` kernel
//! class for the AMD Radeon HIP families). [`Workload::General`]
//! negotiates without it. Every matrix-gated GPU/SoC family — NVIDIA,
//! Intel GPU, Snapdragon, Exynos, MediaTek, Tensor, Kirin, Apple A/M —
//! refuses under `General`, because its `lower_checked` requires the model
//! facility. The AMD Radeon families (`goya.hardware.gpu_compute.amd_gpu`,
//! `goya.hardware.gpu_compute.amd_apu`) are general-compute families whose
//! kernel class does not require a quantized model, so `General` maps to
//! their `GeneralCompute` class and they negotiate under both workloads.
//! CPU, storage, network and the remaining process-local families have no
//! model facility and negotiate identically under both workloads.
//!
//! # Resolution-ineligible contracts
//!
//! Registered contracts with no resolver support in this profile return
//! `GY-E1020` from negotiation (registered but not resolution-eligible,
//! per the spec's `GY-E1020` row and D17): `metal`, `http`
//! (`goya.network.http.browser_fetch_cors_limited.v1`), `keychain`, the
//! biometry, payments and Bluetooth families, and the `accelerator_model`
//! per-device IDs. The unregistered `goya.graphics.colour_cue.*`
//! contracts are refused by the registry check before negotiation.
//!
//! # Boundary
//!
//! A resolution is evidence of negotiability only: it records the passing
//! catalog row (or facility set) and the canonical IR of a checked plan.
//! Nothing in this module proves that any silicon executed work.

use crate::registry::HostProfile;
use std::fmt;

/// The profile identifier this resolver negotiates.
pub const SPEC: &str = "GSSH/5";

/// Uniform recipe version this resolver records for its own module identity.
/// Family artifacts record their own `RECIPE_VERSION` constants.
pub const RECIPE_VERSION: &str = "0.0.1";

/// Every GSSH platform name this resolver knows. Anything else is
/// `GY-E1020` (`BadPlatform`).
const PLATFORMS: &[&str] = &[
    "android",
    "android_tv",
    "ios",
    "tvos",
    "macos",
    "windows",
    "linux",
    "browser",
    "webos",
];

const PLATFORMS_LINUX_WINDOWS: &[&str] = &["linux", "windows"];
const PLATFORMS_MACOS_TVOS: &[&str] = &["macos", "tvos"];
const PLATFORMS_ANDROID: &[&str] = &["android"];
const PLATFORMS_APPLE_NEURAL: &[&str] = &["ios", "macos", "tvos"];

/// How a rule's options are to be resolved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Directive {
    /// Every named option must negotiate.
    OnlyUse,
    /// At least one named option must negotiate; the first success wins.
    ChoiceUse,
    /// Options negotiate in authored order; the first success wins.
    Fallback,
    /// Plural form of [`Directive::Fallback`].
    Fallbacks,
    /// Every named option must negotiate.
    MustUse,
    /// Every named option must negotiate.
    Invade,
    /// Never resolves by contract.
    Cede,
}

impl Directive {
    /// The GSSH directive spelling this variant stands for.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OnlyUse => "only-use",
            Self::ChoiceUse => "choice-use",
            Self::Fallback => "fallback",
            Self::Fallbacks => "fallbacks",
            Self::MustUse => "must-use",
            Self::Invade => "invade",
            Self::Cede => "cede",
        }
    }
}

/// One `@platform` rule as produced by GSSH/4 admission: its platform, the
/// feature it excuses, its directive, and the option strings (here: the
/// registered capability contract IDs it names).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rule {
    pub platform: &'static str,
    pub feature: String,
    pub directive: Directive,
    pub options: Vec<String>,
}

/// The workload class the resolution request serves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Workload {
    /// Delegated matrix work: the family's model-quantization facility is
    /// set true where the family has one.
    Delegated,
    /// General compute: no model facility is reported.
    General,
}

/// The resolution artifact for one resolved rule. Byte-identical for
/// identical (rules, host profile) at one crate revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resolution {
    pub platform: &'static str,
    pub feature: String,
    pub directive: Directive,
    pub contract: &'static str,
    pub recipe: &'static str,
    pub recipe_version: &'static str,
    /// The catalog row name that passed; empty for catalog-less families.
    pub sample: String,
    pub canonical_ir: String,
}

impl Resolution {
    /// The fixed marker every GSSH/5 artifact carries.
    pub fn marker(&self) -> &'static str {
        "resolution=registry_negotiated"
    }
}

/// Source-bound refusal diagnostics of the GSSH/5 resolver. The three
/// profile codes are `GY-E1020`, `GY-E1021` and `GY-E1022`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Gssh5Diagnostic {
    /// `GY-E1020`: the option names a contract outside the resolution
    /// registry (not registered, or registered but not resolution-eligible).
    UnknownCapability(String),
    /// `GY-E1021`: the named contract failed negotiation against the host
    /// profile; the underlying family diagnostic is attached.
    NegotiationFailed {
        contract: &'static str,
        reason: String,
    },
    /// `GY-E1022`: the contract's family is not eligible for the rule's
    /// platform.
    PlatformIneligible {
        contract: &'static str,
        platform: &'static str,
    },
    /// `GY-E1020`: a directive that cannot resolve by contract (`cede`).
    UnsupportedDirective,
    /// `GY-E1020`: the rule's platform is not a GSSH platform name.
    BadPlatform,
}

impl fmt::Display for Gssh5Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCapability(id) => write!(
                f,
                "GY-E1020: option names a contract outside the resolution registry: {id}"
            ),
            Self::NegotiationFailed { contract, reason } => write!(
                f,
                "GY-E1021: contract {contract} failed negotiation: {reason}"
            ),
            Self::PlatformIneligible { contract, platform } => write!(
                f,
                "GY-E1022: contract {contract} is not eligible for platform {platform}"
            ),
            Self::UnsupportedDirective => write!(
                f,
                "GY-E1020: directive cannot be resolved by capability contracts"
            ),
            // The unit variant cannot embed the offending name; the message
            // stays exact on the reserved code.
            Self::BadPlatform => write!(f, "GY-E1020: unknown GSSH platform"),
        }
    }
}

impl std::error::Error for Gssh5Diagnostic {}

/// Family tag of a contract for the D16 eligibility table. Contracts in no
/// listed family return `None` and are eligible on every platform.
fn family_of(contract: &str) -> Option<&'static str> {
    match contract {
        crate::nvidia_accelerator_caprichio::CONTRACT
        | crate::amd_gpu_caprichio::CONTRACT
        | crate::amd_apu_gpu_caprichio::CONTRACT
        | crate::intel_gpu_caprichio::CONTRACT => Some("gpu_compute"),
        crate::metal_caprichio::CONTRACT => Some("apple_silicon_metal"),
        crate::snapdragon_accelerator_caprichio::CONTRACT
        | crate::exynos_accelerator_caprichio::CONTRACT
        | crate::mediatek_accelerator_caprichio::CONTRACT
        | crate::tensor_accelerator_caprichio::CONTRACT
        | crate::kirin_accelerator_caprichio::CONTRACT => Some("neural_accel_soc"),
        crate::apple_a_caprichio::CONTRACT | crate::apple_m_caprichio::CONTRACT => {
            Some("neural_accel_apple")
        }
        crate::amd_desktop_caprichio::CONTRACT
        | crate::amd_apu_caprichio::CONTRACT
        | crate::amd_threadripper_caprichio::CONTRACT
        | crate::amd_epyc_caprichio::CONTRACT
        | crate::intel_desktop_caprichio::CONTRACT
        | crate::intel_mobile_caprichio::CONTRACT
        | crate::intel_xeon_caprichio::CONTRACT => Some("cpu_compute"),
        _ => None,
    }
}

/// D16 platform eligibility: a fixed family→platform mapping. Hosts never
/// widen it. Contracts in no listed family are eligible everywhere; unknown
/// platform names are eligible nowhere.
pub fn platform_eligible(contract: &str, platform: &str) -> bool {
    if !PLATFORMS.contains(&platform) {
        return false;
    }
    let eligible = match family_of(contract) {
        Some("gpu_compute") | Some("cpu_compute") => PLATFORMS_LINUX_WINDOWS,
        Some("apple_silicon_metal") => PLATFORMS_MACOS_TVOS,
        Some("neural_accel_soc") => PLATFORMS_ANDROID,
        Some("neural_accel_apple") => PLATFORMS_APPLE_NEURAL,
        _ => PLATFORMS,
    };
    eligible.contains(&platform)
}

/// The GSSH/5 resolver. Resolves every rule in order against `host` under
/// `workload`; the first refusal of any rule is the call's error. The
/// returned vector is byte-identical for identical inputs at one crate
/// revision.
pub fn resolve(
    rules: &[Rule],
    workload: Workload,
    host: &HostProfile,
) -> Result<Vec<Resolution>, Gssh5Diagnostic> {
    let mut resolutions = Vec::with_capacity(rules.len());
    for rule in rules {
        if rule.directive == Directive::Cede {
            return Err(Gssh5Diagnostic::UnsupportedDirective);
        }
        if !PLATFORMS.contains(&rule.platform) {
            return Err(Gssh5Diagnostic::BadPlatform);
        }
        let resolution = match rule.directive {
            Directive::OnlyUse | Directive::MustUse | Directive::Invade => {
                // Every option must negotiate; the first failure aborts the
                // rule with its own error. The artifact names the rule's
                // first (principal) option.
                let mut principal: Option<Resolution> = None;
                for option in &rule.options {
                    let resolution = resolve_option(rule, option, workload, host)?;
                    if principal.is_none() {
                        principal = Some(resolution);
                    }
                }
                principal.ok_or_else(empty_rule_error)?
            }
            Directive::Fallback | Directive::Fallbacks | Directive::ChoiceUse => {
                // Options negotiate in authored order; the first success
                // resolves and later options are never negotiated. If every
                // option fails, the last option's error is reported.
                let mut taken: Option<Resolution> = None;
                let mut last_error = None;
                for option in &rule.options {
                    match resolve_option(rule, option, workload, host) {
                        Ok(resolution) => {
                            taken = Some(resolution);
                            break;
                        }
                        Err(error) => last_error = Some(error),
                    }
                }
                taken.ok_or_else(|| last_error.unwrap_or_else(empty_rule_error))?
            }
            Directive::Cede => unreachable!("cede is refused before negotiation"),
        };
        resolutions.push(resolution);
    }
    Ok(resolutions)
}

fn empty_rule_error() -> Gssh5Diagnostic {
    Gssh5Diagnostic::NegotiationFailed {
        contract: "",
        reason: "rule names no capability contracts".to_string(),
    }
}

fn resolve_option(
    rule: &Rule,
    option: &str,
    workload: Workload,
    host: &HostProfile,
) -> Result<Resolution, Gssh5Diagnostic> {
    let contract = match crate::registry::supported_contracts()
        .iter()
        .copied()
        .find(|id| *id == option)
    {
        Some(contract) => contract,
        None => return Err(Gssh5Diagnostic::UnknownCapability(option.to_string())),
    };
    if !platform_eligible(contract, rule.platform) {
        return Err(Gssh5Diagnostic::PlatformIneligible {
            contract,
            platform: rule.platform,
        });
    }
    negotiate_family(
        contract,
        rule.platform,
        &rule.feature,
        rule.directive,
        workload,
        host,
    )
}

pub(super) fn negotiation_failed(contract: &'static str, mut reason: String) -> Gssh5Diagnostic {
    if reason.is_empty() {
        reason = "family catalog produced no candidate declaration".to_string();
    }
    Gssh5Diagnostic::NegotiationFailed { contract, reason }
}

mod families;

use families::negotiate_family;

#[cfg(test)]
mod tests;
