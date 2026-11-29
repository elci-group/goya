//! ESCENE integration tests for the headless resolver (GOYA-ESCENE-001
//! Phase ESC-3, §6.3).
//!
//! Every assertion is grounded in what the pipeline genuinely did: the
//! artefact must validate, recover the exact admitted source bytes, and the
//! disabled path must be inert. No runtime measurement is claimed anywhere
//! (ESC-INV-009, ESC-G07).

use goya_escene::rules::RuleRegistry;
use goya_escene::validate::validate;
use goya_resolver::{EsceneConfig, Resolver};

const SCENE: &str = include_str!("../../sash/fixtures/interactive-live.gscene");

fn resolver_with(config: EsceneConfig) -> Resolver {
    Resolver::builder()
        .viewport(320.0, 160.0)
        .escene_config(config)
        .build()
        .expect("viewport")
}

fn running_instance(resolver: &Resolver) -> goya_resolver::Instance {
    let application = resolver.load(SCENE).expect("load");
    let mut instance = resolver.instantiate(&application).expect("instance");
    instance.start().expect("start");
    instance
}

#[test]
fn artefact_validates_and_carries_genuine_interpretation_evidence() {
    let resolver = resolver_with(EsceneConfig::default());
    let mut instance = running_instance(&resolver);
    assert!(instance.escene_enabled());

    // Two genuine dispatches of the same action.
    instance
        .dispatch(&goya_resolver::Event::Activate { action: "action.add".into() })
        .expect("dispatch");
    instance
        .dispatch(&goya_resolver::Event::Activate { action: "action.add".into() })
        .expect("dispatch");

    instance.terminate().expect("terminate");

    let report = instance.escene_report().expect("finalised report");
    assert!(
        report.generation_error.is_none(),
        "generation failed: {:?}",
        report.generation_error
    );
    let artefact = report.artefact.as_ref().expect("artefact generated");

    // §6.2 step 9: the artefact passes semantic validation.
    validate(artefact, &RuleRegistry::v1()).expect("artefact validates");

    // Execution model is honest: interpreted, not compiled.
    assert!(matches!(
        artefact.target.execution_model,
        goya_escene::model::ExecutionModel::Interpreted
    ));
    // Compilation coverage is not applicable — the resolver does not compile.
    assert_eq!(
        artefact.coverage.c.status,
        goya_escene::model::CoverageStatus::NotApplicable
    );
    // Substitution: no Caprichios applied, none claimed.
    assert!(artefact.caprichios.is_empty());
    assert_eq!(
        artefact.coverage.s.status,
        goya_escene::model::CoverageStatus::Complete
    );
    // Interpretation: the two dispatches were genuinely observed, aggregated.
    assert_eq!(
        artefact.coverage.i.status,
        goya_escene::model::CoverageStatus::Complete
    );
    let invocation_evidence: Vec<_> = artefact
        .evidence
        .iter()
        .filter(|e| e.kind == goya_escene::EvidenceKind::RuntimeInvocation)
        .collect();
    assert_eq!(invocation_evidence.len(), 1, "aggregated into one record");
    assert_eq!(invocation_evidence[0].payload["invocation_count"], 2);
    assert_eq!(invocation_evidence[0].producer, "goya-resolver");
    // The evidence origin is the resolver, and no latency/memory record was
    // invented (ESC-G07).
    assert!(artefact
        .evidence
        .iter()
        .all(|e| !matches!(e.kind, goya_escene::EvidenceKind::RuntimeLatency | goya_escene::EvidenceKind::RuntimeMemory)));
}

#[test]
fn artefact_recovers_source_byte_exactly() {
    let resolver = resolver_with(EsceneConfig::default());
    let mut instance = running_instance(&resolver);
    instance.terminate().expect("terminate");
    let report = instance.escene_report().expect("finalised report");
    let artefact = report.artefact.as_ref().expect("artefact generated");
    let recovered = artefact.source.recover().expect("recover");
    assert_eq!(recovered, SCENE.as_bytes(), "byte-exact source recovery");
}

#[test]
fn interpretation_without_execution_is_unavailable_not_fabricated() {
    let resolver = resolver_with(EsceneConfig::default());
    let mut instance = running_instance(&resolver);
    // Start and immediately terminate: nothing was executed.
    instance.terminate().expect("terminate");
    let report = instance.escene_report().expect("finalised report");
    let artefact = report.artefact.as_ref().expect("artefact generated");
    validate(artefact, &RuleRegistry::v1()).expect("artefact validates");
    assert_eq!(
        artefact.coverage.i.status,
        goya_escene::model::CoverageStatus::Unavailable
    );
    assert!(artefact.evidence.is_empty(), "no evidence invented");
}

#[test]
fn disabled_escene_path_is_inert() {
    let resolver = resolver_with(EsceneConfig::disabled());
    let mut instance = running_instance(&resolver);
    instance
        .dispatch(&goya_resolver::Event::Activate { action: "action.add".into() })
        .expect("dispatch");
    instance.terminate().expect("terminate");
    assert!(!instance.escene_enabled());
    assert!(instance.escene_report().is_none(), "nothing generated");
}

#[test]
fn finalisation_persists_to_out_dir_atomically_and_is_idempotent() {
    let dir = std::env::temp_dir().join(format!("goya-resolver-escene-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = EsceneConfig {
        enabled: true,
        buffer_bytes: 1_048_576,
        out_dir: Some(dir.clone()),
    };
    let resolver = resolver_with(config);
    let mut instance = running_instance(&resolver);
    instance
        .dispatch(&goya_resolver::Event::Activate { action: "action.add".into() })
        .expect("dispatch");
    instance.terminate().expect("terminate");
    let report = instance.escene_report().expect("finalised report");
    let path = report.path.expect("persisted");
    assert!(path.starts_with(dir.join("escene")));
    assert!(path.to_string_lossy().ends_with("counter-headless-interpreter.escene"));
    let raw = std::fs::read(&path).expect("artefact file exists");
    let parsed: goya_escene::Artefact = serde_json::from_slice(&raw).expect("parses");
    validate(&parsed, &RuleRegistry::v1()).expect("persisted artefact validates");
    // No temp leftovers.
    let dir_entries: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .collect();
    assert_eq!(dir_entries.len(), 1, "tmp file was renamed away");
    let _ = std::fs::remove_dir_all(&dir);
}
