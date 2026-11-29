// Cross-catalog conformance invariants for the hardware caprichio families.
//
// Every catalog module keeps its own in-module tests; this suite pins the
// invariants that only hold ACROSS families: catalog/lookup identity, key
// uniqueness, uniform recipe versioning, and crate-wide contract-ID
// uniqueness. It is the seed of the conformance oracle described in
// ROADMAP.md (wave W3).

use goya_caprichios::amd_apu_caprichio;
use goya_caprichios::amd_apu_gpu_caprichio;
use goya_caprichios::amd_desktop_caprichio;
use goya_caprichios::amd_epyc_caprichio;
use goya_caprichios::amd_gpu_caprichio;
use goya_caprichios::amd_threadripper_caprichio;
use goya_caprichios::apple_a_caprichio;
use goya_caprichios::apple_m_caprichio;
use goya_caprichios::exynos_accelerator_caprichio;
use goya_caprichios::intel_desktop_caprichio;
use goya_caprichios::intel_gpu_caprichio;
use goya_caprichios::intel_mobile_caprichio;
use goya_caprichios::intel_xeon_caprichio;
use goya_caprichios::kirin_accelerator_caprichio;
use goya_caprichios::mediatek_accelerator_caprichio;
use goya_caprichios::nvidia_accelerator_caprichio;
use goya_caprichios::snapdragon_accelerator_caprichio;
use goya_caprichios::tensor_accelerator_caprichio;

/// Names of one catalog, generically over the per-family facts struct.
fn names<'a, T>(catalog: &[(&'a str, T)]) -> Vec<&'a str> {
    catalog.iter().map(|(name, _)| *name).collect()
}

/// Family contracts that are documented non-participants in registry
/// negotiation: (contract ID, reason). They must never be added to
/// `supported_contracts()` without removing their entry here first.
const RESOLUTION_INELIGIBLE: &[(&str, &str)] = &[
    (
        goya_caprichios::bluetooth_facade::CONTRACT,
        "session facade family, registry wiring deferred to W1",
    ),
    (
        goya_caprichios::state_persistence::CONTRACT,
        "D11 adapters resolve via their own resolve() path per docs/gssh/GSSH-2.md persistence section",
    ),
];

/// Every caprichio family CONTRACT const that is declared in lib.rs today,
/// enumerated explicitly so a family without registry wiring and without a
/// `RESOLUTION_INELIGIBLE` entry fails the oracle.
///
/// Notes from reading the modules:
/// - `http_caprichio` declares exactly one contract
///   (`goya.network.http.browser_fetch_cors_limited.v1`), which is the
///   registry-listed ID; there is no second contract to enumerate.
/// - `bluetooth_caprichio` declares only `CONTRACT` (central); it has no
///   second/facade IDs. The facade ID lives in `bluetooth_facade` and is
///   covered by `RESOLUTION_INELIGIBLE`.
fn enumerated_family_contracts() -> Vec<&'static str> {
    vec![
        // Hardware accelerator GPU families.
        goya_caprichios::nvidia_accelerator_caprichio::CONTRACT,
        goya_caprichios::amd_gpu_caprichio::CONTRACT,
        goya_caprichios::amd_apu_gpu_caprichio::CONTRACT,
        goya_caprichios::intel_gpu_caprichio::CONTRACT,
        goya_caprichios::snapdragon_accelerator_caprichio::CONTRACT,
        goya_caprichios::exynos_accelerator_caprichio::CONTRACT,
        goya_caprichios::mediatek_accelerator_caprichio::CONTRACT,
        goya_caprichios::tensor_accelerator_caprichio::CONTRACT,
        goya_caprichios::kirin_accelerator_caprichio::CONTRACT,
        goya_caprichios::apple_a_caprichio::CONTRACT,
        goya_caprichios::apple_m_caprichio::CONTRACT,
        // CPU compute families.
        goya_caprichios::amd_desktop_caprichio::CONTRACT,
        goya_caprichios::amd_apu_caprichio::CONTRACT,
        goya_caprichios::amd_threadripper_caprichio::CONTRACT,
        goya_caprichios::amd_epyc_caprichio::CONTRACT,
        goya_caprichios::intel_desktop_caprichio::CONTRACT,
        goya_caprichios::intel_mobile_caprichio::CONTRACT,
        goya_caprichios::intel_xeon_caprichio::CONTRACT,
        // Core process-local families.
        goya_caprichios::compute_caprichio::CONTRACT,
        goya_caprichios::data_caprichio::CONTRACT,
        goya_caprichios::checksum_caprichio::CONTRACT,
        goya_caprichios::retry_caprichio::CONTRACT,
        goya_caprichios::progress_caprichio::CONTRACT,
        goya_caprichios::stream_caprichio::CONTRACT,
        goya_caprichios::compression_caprichio::CONTRACT,
        goya_caprichios::batching_caprichio::CONTRACT,
        goya_caprichios::deadline_caprichio::CONTRACT,
        goya_caprichios::csv_caprichio::CONTRACT,
        goya_caprichios::priority_caprichio::CONTRACT,
        goya_caprichios::parallelism_caprichio::CONTRACT,
        goya_caprichios::input_validation_caprichio::CONTRACT,
        goya_caprichios::keychain_caprichio::CONTRACT,
        goya_caprichios::filesystem_caprichio::CONTRACT,
        goya_caprichios::memory_caprichio::CONTRACT,
        goya_caprichios::direct_tuning_caprichio::CONTRACT,
        // Network families.
        goya_caprichios::CONTRACT,
        goya_caprichios::http_caprichio::CONTRACT,
        // Storage.
        goya_caprichios::storage::CONTRACT,
        // Platform biometry and payment families.
        goya_caprichios::metal_caprichio::CONTRACT,
        goya_caprichios::touch_id_caprichio::CONTRACT,
        goya_caprichios::face_id_caprichio::CONTRACT,
        goya_caprichios::apple_pay_caprichio::CONTRACT,
        goya_caprichios::windows_hello_caprichio::CONTRACT,
        goya_caprichios::google_pay_caprichio::CONTRACT,
        goya_caprichios::samsung_pay_caprichio::CONTRACT,
        // Bluetooth families.
        goya_caprichios::bluetooth_caprichio::CONTRACT,
        goya_caprichios::bluetooth_control_caprichio::CONTRACT,
        goya_caprichios::bluetooth_stream_caprichio::CONTRACT,
        goya_caprichios::bluetooth_guard_caprichio::CONTRACT,
        goya_caprichios::bluetooth_continuity_caprichio::CONTRACT,
        goya_caprichios::bluetooth_access_caprichio::CONTRACT,
        goya_caprichios::bluetooth_profile_caprichio::CONTRACT,
        // Graphics placement.
        goya_caprichios::colour_cue_caprichio::CONTRACT,
        // Identity (SSO provider) families.
        goya_caprichios::google_sso_caprichio::CONTRACT,
        goya_caprichios::microsoft_sso_caprichio::CONTRACT,
        goya_caprichios::github_sso_caprichio::CONTRACT,
        goya_caprichios::x_sso_caprichio::CONTRACT,
        goya_caprichios::meta_sso_caprichio::CONTRACT,
        // Declared family that is explicitly ineligible (see below).
        goya_caprichios::state_persistence::CONTRACT,
    ]
}

/// One catalog family: label, key list, and its `facts_for` lookup.
type CatalogCheck<'a> = (&'a str, Vec<&'a str>, &'a dyn Fn(&str) -> bool);

/// Shared catalog invariants: non-empty, unique keys.
fn check_keys(family: &str, catalog_names: &[&str]) {
    assert!(
        !catalog_names.is_empty(),
        "{family} catalog must not be empty"
    );
    let mut seen = std::collections::BTreeSet::new();
    for name in catalog_names {
        assert!(seen.insert(*name), "{family} duplicates key {name}");
    }
}

/// Lookup identity: every catalog key resolves to a fact record.
fn check_lookup(family: &str, catalog_names: &[&str], resolves: &dyn Fn(&str) -> bool) {
    for name in catalog_names {
        assert!(
            resolves(name),
            "{family} lookup must resolve its own key {name}"
        );
    }
}

#[test]
fn accelerator_catalogs_satisfy_cross_family_invariants() {
    let catalogs: Vec<CatalogCheck> = vec![
        (
            "nvidia",
            names(nvidia_accelerator_caprichio::GPUS),
            &|name: &str| nvidia_accelerator_caprichio::facts_for(name).is_some(),
        ),
        ("amd_gpu", names(amd_gpu_caprichio::GPUS), &|name: &str| {
            amd_gpu_caprichio::facts_for(name).is_some()
        }),
        (
            "amd_apu_gpu",
            names(amd_apu_gpu_caprichio::GENERATIONS),
            &|name: &str| amd_apu_gpu_caprichio::facts_for(name).is_some(),
        ),
        (
            "intel_gpu",
            names(intel_gpu_caprichio::GPUS),
            &|name: &str| intel_gpu_caprichio::facts_for(name).is_some(),
        ),
        (
            "snapdragon",
            names(snapdragon_accelerator_caprichio::GENERATIONS),
            &|name: &str| snapdragon_accelerator_caprichio::facts_for(name).is_some(),
        ),
        (
            "exynos",
            names(exynos_accelerator_caprichio::GENERATIONS),
            &|name: &str| exynos_accelerator_caprichio::facts_for(name).is_some(),
        ),
        (
            "mediatek",
            names(mediatek_accelerator_caprichio::GENERATIONS),
            &|name: &str| mediatek_accelerator_caprichio::facts_for(name).is_some(),
        ),
        (
            "tensor",
            names(tensor_accelerator_caprichio::GENERATIONS),
            &|name: &str| tensor_accelerator_caprichio::facts_for(name).is_some(),
        ),
        (
            "kirin",
            names(kirin_accelerator_caprichio::GENERATIONS),
            &|name: &str| kirin_accelerator_caprichio::facts_for(name).is_some(),
        ),
        (
            "apple_a",
            names(apple_a_caprichio::GENERATIONS),
            &|name: &str| apple_a_caprichio::facts_for(name).is_some(),
        ),
        (
            "apple_m",
            names(apple_m_caprichio::GENERATIONS),
            &|name: &str| apple_m_caprichio::facts_for(name).is_some(),
        ),
    ];
    let mut all_keys = std::collections::BTreeMap::new();
    for (family, catalog_names, resolves) in &catalogs {
        check_keys(family, catalog_names);
        check_lookup(family, catalog_names, resolves);
        for name in catalog_names {
            assert!(
                all_keys.insert(*name, *family).is_none(),
                "chip key {name} collides across families"
            );
        }
    }
}

#[test]
fn cpu_compute_catalogs_satisfy_cross_family_invariants() {
    let catalogs: Vec<CatalogCheck> = vec![
        (
            "amd_desktop",
            names(amd_desktop_caprichio::GENERATIONS),
            &|name: &str| amd_desktop_caprichio::facts_for(name).is_some(),
        ),
        (
            "amd_apu",
            names(amd_apu_caprichio::GENERATIONS),
            &|name: &str| amd_apu_caprichio::facts_for(name).is_some(),
        ),
        (
            "amd_threadripper",
            names(amd_threadripper_caprichio::GENERATIONS),
            &|name: &str| amd_threadripper_caprichio::facts_for(name).is_some(),
        ),
        (
            "amd_epyc",
            names(amd_epyc_caprichio::GENERATIONS),
            &|name: &str| amd_epyc_caprichio::facts_for(name).is_some(),
        ),
        (
            "intel_desktop",
            names(intel_desktop_caprichio::GENERATIONS),
            &|name: &str| intel_desktop_caprichio::facts_for(name).is_some(),
        ),
        (
            "intel_mobile",
            names(intel_mobile_caprichio::GENERATIONS),
            &|name: &str| intel_mobile_caprichio::facts_for(name).is_some(),
        ),
        (
            "intel_xeon",
            names(intel_xeon_caprichio::GENERATIONS),
            &|name: &str| intel_xeon_caprichio::facts_for(name).is_some(),
        ),
    ];
    for (family, catalog_names, resolves) in &catalogs {
        check_keys(family, catalog_names);
        check_lookup(family, catalog_names, resolves);
    }
}

#[test]
fn hardware_contracts_are_unique_and_uniformly_versioned() {
    let contracts = [
        nvidia_accelerator_caprichio::CONTRACT,
        amd_gpu_caprichio::CONTRACT,
        amd_apu_gpu_caprichio::CONTRACT,
        intel_gpu_caprichio::CONTRACT,
        snapdragon_accelerator_caprichio::CONTRACT,
        exynos_accelerator_caprichio::CONTRACT,
        mediatek_accelerator_caprichio::CONTRACT,
        tensor_accelerator_caprichio::CONTRACT,
        kirin_accelerator_caprichio::CONTRACT,
        apple_a_caprichio::CONTRACT,
        apple_m_caprichio::CONTRACT,
        amd_desktop_caprichio::CONTRACT,
        amd_apu_caprichio::CONTRACT,
        amd_threadripper_caprichio::CONTRACT,
        amd_epyc_caprichio::CONTRACT,
        intel_desktop_caprichio::CONTRACT,
        intel_mobile_caprichio::CONTRACT,
        intel_xeon_caprichio::CONTRACT,
    ];
    let mut seen = std::collections::BTreeSet::<&'static str>::new();
    for contract in contracts {
        assert!(seen.insert(contract), "duplicate contract {contract}");
    }
    // Contract-ID uniqueness holds across ALL family contracts (eligible and
    // explicitly ineligible), not only the hardware catalogs above. An
    // ineligible entry that names the same const as an enumerated family is
    // the same module listed twice, not a collision; any other overlap is.
    let families = enumerated_family_contracts();
    let mut all_family_ids = std::collections::BTreeSet::new();
    for id in &families {
        assert!(
            all_family_ids.insert(*id),
            "duplicate contract ID {id} across family modules"
        );
    }
    for (id, reason) in RESOLUTION_INELIGIBLE {
        if families.contains(id) {
            continue;
        }
        assert!(
            all_family_ids.insert(id),
            "ineligible contract ID {id} ({reason}) collides with a family contract"
        );
    }
    for version in [
        nvidia_accelerator_caprichio::RECIPE_VERSION,
        amd_gpu_caprichio::RECIPE_VERSION,
        amd_apu_gpu_caprichio::RECIPE_VERSION,
        intel_gpu_caprichio::RECIPE_VERSION,
        snapdragon_accelerator_caprichio::RECIPE_VERSION,
        exynos_accelerator_caprichio::RECIPE_VERSION,
        mediatek_accelerator_caprichio::RECIPE_VERSION,
        tensor_accelerator_caprichio::RECIPE_VERSION,
        kirin_accelerator_caprichio::RECIPE_VERSION,
        apple_a_caprichio::RECIPE_VERSION,
        apple_m_caprichio::RECIPE_VERSION,
        amd_desktop_caprichio::RECIPE_VERSION,
        amd_apu_caprichio::RECIPE_VERSION,
        amd_threadripper_caprichio::RECIPE_VERSION,
        amd_epyc_caprichio::RECIPE_VERSION,
        intel_desktop_caprichio::RECIPE_VERSION,
        intel_mobile_caprichio::RECIPE_VERSION,
        intel_xeon_caprichio::RECIPE_VERSION,
    ] {
        assert_eq!(version, "0.0.1", "recipe versions must move together");
    }
    // Every listed contract is a registered, negotiable capability.
    for contract in seen {
        assert!(
            goya_caprichios::registry::supported_contracts().contains(&contract),
            "{contract} must be registered with the registry"
        );
    }
}

#[test]
fn every_family_contract_is_registered_or_explicitly_ineligible() {
    let families = enumerated_family_contracts();
    let supported = goya_caprichios::registry::supported_contracts();

    // Each family contract is either registered or an explicit, documented
    // ineligible entry — never silently unresolved.
    for contract in &families {
        let registered = supported.contains(contract);
        let ineligible = RESOLUTION_INELIGIBLE.iter().any(|(id, _)| id == contract);
        assert!(
            registered || ineligible,
            "{contract} is neither registered with supported_contracts() nor listed in RESOLUTION_INELIGIBLE"
        );
        assert!(
            !(registered && ineligible),
            "{contract} is both registered and marked RESOLUTION_INELIGIBLE"
        );
    }

    // Ineligible contracts must truly be absent from the registry.
    for (id, reason) in RESOLUTION_INELIGIBLE {
        assert!(
            !supported.contains(id),
            "ineligible contract {id} ({reason}) must not be registered"
        );
    }

    // Bidirectional coverage: every registry entry must be named by the
    // enumeration (or the hardware catalogs it already includes), so the
    // enumeration cannot rot as families are added.
    let enumerated = families
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    for contract in supported {
        assert!(
            enumerated.contains(contract),
            "registry-supported contract {contract} is missing from the oracle's family enumeration"
        );
    }

    // Registration completeness: supported_contracts() itself has no
    // duplicates.
    let mut supported_seen = std::collections::BTreeSet::new();
    for contract in supported {
        assert!(
            supported_seen.insert(*contract),
            "supported_contracts() duplicates {contract}"
        );
    }
}
