//! ESCENE integration tests for the Aragon compiler (GOYA-ESCENE-001
//! Phase ESC-2): artefact validity, byte-exact source recovery, and honest
//! evidence — no annotation may claim work the pipeline did not do
//! (ESC-INV-009).

use goya_escene::model::CoverageStatus;
use goya_escene::validate::validate;
use goya_escene::RuleRegistry;
use goya_sdk::escene::{generate_for_source, AragonTarget, EsceneGeneration};
use goya_sdk::AndroidSceneOptions;
use std::path::PathBuf;

const SCENE: &str = r#"@ontology counter {
  @persistence { cache_targets: null; }
  @state { total: int = 0 session; note: text = "none" session; }
  @cell root { id: "root"; fill: #f4f1ea;
    @cell title { id: "title"; position_p: (0.04, 0.02, 0); extent_p: (0.76, 0.05, 0); text: "Goya counter"; text-size-p: 0.6; }
    @input amount { id: "field.amount"; @iden { label: "Amount"; hint: "A whole number to add"; } position_p: (0.04, 0.085, 0); extent_p: (0.5, 0.065, 0); stroke: #555555; stroke-width-p: 0.04; }
    @input memo { id: "field.memo"; @iden { label: "Memo"; } position_p: (0.05, 0.3, 0); extent_p: (0.9, 0.08, 0); }
    @button add { id: "button.add"; position_p: (0.59, 0.085, 0); extent_p: (0.31, 0.065, 0); text: "Add"; text-size-p: 0.4; }
    @cell list { id: "list"; position_p: (0.05, 0.45, 0); extent_p: (0.9, 0.5, 0); scroll: true;
      @cell para { id: "para"; extent_p: (0.8, 2.4, 0); wrap: 12; text: "A paragraph wrapped by the reference wrapper." }
    }
  }
  @interaction add { id: "action.add"; trigger: button.add.activate; class: D1;
    state { read total: int; write total: int; write note: text; }
    input { amount: int from "field.amount"; memo: text from "field.memo"; }
    set total = state.total + input.amount; set note = input.memo; }
}"#;

/// Admitted by GSSH/4, refused by Aragon: a stroke colour without
/// `stroke-width-p` is a non-admission translation failure.
const REFUSED_SCENE: &str = r#"@ontology demo {
  @cell root { id: "root"; stroke: #555555; }
}"#;

fn temp_source(name: &str, body: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, body).unwrap();
    (dir, path)
}

fn read_artefact(path: &std::path::Path) -> goya_escene::Artefact {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn successful_compile_emits_a_valid_artefact_with_genuine_lowering_evidence() {
    let (dir, scene) = temp_source("counter.gscene", SCENE);
    let out = dir.path().join("dist");
    let result = generate_for_source(
        SCENE,
        &scene,
        &out,
        AragonTarget::Android,
        &AndroidSceneOptions::default(),
        true,
    )
    .unwrap();
    let path = match result {
        EsceneGeneration::Generated(path) => path,
        other => panic!("expected a generated artefact, got {other:?}"),
    };
    assert_eq!(
        path,
        out.join("escene").join("counter-android.escene"),
        "artefact lands at <out>/escene/<Scene>-<Target>.escene"
    );

    let artefact = read_artefact(&path);
    assert!(
        validate(&artefact, &RuleRegistry::v1()).is_ok(),
        "artefact must conform: {:?}",
        validate(&artefact, &RuleRegistry::v1())
    );
    // The lowering evidence is genuine: the source map of a real compile
    // produced one lowering decision per generated-file origin.
    assert!(
        !artefact.annotations.is_empty(),
        "a successful compile must carry lowering annotations"
    );
    assert!(artefact.annotations.iter().any(|a| a.code.0.starts_with("C.NATIVE_LOWERING")));
    assert_eq!(artefact.coverage.c.status, CoverageStatus::Complete);
    assert!(
        artefact.evidence.iter().any(|e| e.payload.contains_key("decision")),
        "the lowering evidence must carry its decision payload"
    );
}

#[test]
fn source_recovery_is_byte_exact() {
    let (dir, scene) = temp_source("counter.gscene", SCENE);
    let out = dir.path().join("dist");
    let path = match generate_for_source(
        SCENE,
        &scene,
        &out,
        AragonTarget::Android,
        &AndroidSceneOptions::default(),
        true,
    )
    .unwrap()
    {
        EsceneGeneration::Generated(path) => path,
        other => panic!("expected a generated artefact, got {other:?}"),
    };
    let artefact = read_artefact(&path);
    assert_eq!(artefact.source.recover().unwrap(), SCENE.as_bytes());
    let original = std::fs::read(&scene).unwrap();
    assert_eq!(artefact.source.recover().unwrap(), original);
}

#[test]
fn failed_compile_emits_a_partial_artefact_without_lowering_claims() {
    let (dir, scene) = temp_source("refused.gscene", REFUSED_SCENE);
    let out = dir.path().join("dist");
    let path = match generate_for_source(
        REFUSED_SCENE,
        &scene,
        &out,
        AragonTarget::Android,
        &AndroidSceneOptions::default(),
        true,
    )
    .unwrap()
    {
        EsceneGeneration::Generated(path) => path,
        other => panic!("expected a partial artefact, got {other:?}"),
    };
    let artefact = read_artefact(&path);
    assert!(
        validate(&artefact, &RuleRegistry::v1()).is_ok(),
        "partial artefact must still conform"
    );
    assert_eq!(artefact.coverage.c.status, CoverageStatus::Partial);
    assert!(
        artefact
            .coverage
            .c
            .limitations
            .iter()
            .any(|l| l.contains("compilation failed")),
        "coverage must disclose the compilation failure"
    );
    // No annotation claims lowering that did not happen (ESC-INV-009).
    assert!(
        !artefact.annotations.iter().any(|a| a.code.0.starts_with("C.NATIVE_LOWERING")),
        "blocked lowering must not be reported as realised"
    );
    assert!(
        !artefact
            .evidence
            .iter()
            .any(|e| e.kind == goya_escene::EvidenceKind::LoweringDecision),
        "no lowering evidence may exist for a compile that emitted nothing"
    );
}

#[test]
fn admission_rejection_skips_generation() {
    let (dir, scene) = temp_source("bad.gscene", "not a gscene at all");
    let result = generate_for_source(
        "not a gscene at all",
        &scene,
        &dir.path().join("dist"),
        AragonTarget::Android,
        &AndroidSceneOptions::default(),
        true,
    )
    .unwrap();
    assert_eq!(result, EsceneGeneration::Skipped("admission rejected"));
    assert!(!dir.path().join("dist").join("escene").exists());
}

#[test]
fn disabled_generation_is_skipped() {
    let (dir, scene) = temp_source("counter.gscene", SCENE);
    let result = generate_for_source(
        SCENE,
        &scene,
        &dir.path().join("dist"),
        AragonTarget::Android,
        &AndroidSceneOptions::default(),
        false,
    )
    .unwrap();
    assert_eq!(result, EsceneGeneration::Skipped("disabled"));
    assert!(!dir.path().join("dist").join("escene").exists());
}

#[test]
fn tv_target_persists_under_its_own_target_id() {
    let (dir, scene) = temp_source("counter.gscene", SCENE);
    let out = dir.path().join("dist");
    let path = match generate_for_source(
        SCENE,
        &scene,
        &out,
        AragonTarget::AndroidTv,
        &AndroidSceneOptions::default(),
        true,
    )
    .unwrap()
    {
        EsceneGeneration::Generated(path) => path,
        other => panic!("expected a generated artefact, got {other:?}"),
    };
    assert!(path.ends_with("counter-android-tv.escene"));
    let artefact = read_artefact(&path);
    assert_eq!(artefact.target.platform, "android_tv");
    assert!(validate(&artefact, &RuleRegistry::v1()).is_ok());
    // No Caprichio is ever recorded as applied: Aragon applies none
    // (ESC-INV-009 / ESC-INV-010).
    assert!(artefact.caprichios.is_empty());
    assert!(
        !artefact
            .evidence
            .iter()
            .any(|e| e.kind == goya_escene::EvidenceKind::CaprichioApplication),
        "no substitution evidence may exist without an applied Caprichio"
    );
}
