//! ESCENE generation for the Emperor Linux compiler (GOYA-ESCENE-001
//! Phase ESC-2, §6.2).
//!
//! Unlike the Diablos Phase-0 skeleton, Emperor's pipeline genuinely lowers
//! the admitted scene to `GY-EMP-NIR/1`, generates typed Rust (`embed.rs`)
//! and links a native ELF. The artefact therefore records that work as
//! Compilation evidence: one `C.NATIVE_LOWERING` annotation per lowered
//! element at its source byte span, an implementation-generated record for
//! the emitted Rust, and an output-finalised record carrying the ELF digest
//! when linking succeeded. Coverage honestly discloses what did not run: the
//! optimisation pass is not enabled in compiler 0.0.1, and on a failed link
//! no linking evidence exists. No evidence is invented for stages that did
//! not run (ESC-INV-009); no Caprichio is reported as applied because none
//! is applied (ESC-INV-010).
//!
//! Generation failure never invalidates a successful build (ESC-INV-012):
//! callers reduce errors to a warning.

use crate::{COMPILER_VERSION, PROFILE};
use goya_escene::build::Builder;
use goya_escene::model::{ClassCoverage, Coverage, CoverageStatus, ExecutionModel, Target};
use goya_escene::rules::{CaprichioApplication, RuleRegistry};
use goya_escene::source::{sha256_hex, SourceSnapshot};
use goya_escene::{Collector, CompilationEvent, EsceneEvent};
use std::path::{Path, PathBuf};

/// One genuine lowering observation taken from the lowered IR: the element
/// identifier and the byte span of its originating declaration in the scene.
pub struct LoweringObservation {
    pub element_id: String,
    pub span: (usize, usize),
}

/// Generate and persist a `.escene` artefact for a build invocation.
///
/// `lowering` must contain only observations the pipeline actually produced.
/// `code_generated` is true only after `embed_rust` produced the typed Rust.
/// `linked_digest` is the SHA-256 of the produced ELF, present only when the
/// link and copy actually succeeded. Returns the artefact path on success;
/// a soft error string on generation failure — callers must treat that as
/// non-fatal (ESC-INV-012).
#[allow(clippy::too_many_arguments)]
pub fn generate(
    scene_path: &Path,
    source_bytes: &[u8],
    target_triple: &str,
    profile: &str,
    release: bool,
    window: &str,
    lowering: &[LoweringObservation],
    code_generated: bool,
    linked_digest: Option<&str>,
    out_dir: &Path,
) -> Result<PathBuf, String> {
    let stem = scene_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Scene")
        .to_string();

    let source = SourceSnapshot::capture("src-1", &scene_path.display().to_string(), source_bytes.to_vec());
    let mut collector = Collector::enabled("emperor", 1_048_576);
    collector.emit(&EsceneEvent::Compilation(CompilationEvent::SourceAccepted {
        source_id: source.id.clone(),
        byte_length: source.byte_length,
    }));
    for observation in lowering {
        collector.emit(&EsceneEvent::Compilation(
            CompilationEvent::ConstructLowered {
                span: observation.span,
                decision: "native",
                pass: "native-linux-lowering".into(),
                implementation_ref: "embed.rs".into(),
            },
        ));
    }
    if code_generated {
        collector.emit(&EsceneEvent::Compilation(
            CompilationEvent::ImplementationGenerated {
                implementation_ref: "embed.rs".into(),
                kind: "rust-source",
            },
        ));
    }
    if let Some(digest) = linked_digest {
        collector.emit(&EsceneEvent::Compilation(
            CompilationEvent::OutputFinalised {
                output_digest: format!("sha256:{digest}"),
            },
        ));
    }

    let target = Target {
        id: target_id(target_triple),
        platform: "linux".into(),
        platform_version: None,
        architecture: Some(arch_of(target_triple)),
        toolchain: "emperor".into(),
        toolchain_version: COMPILER_VERSION.into(),
        execution_model: ExecutionModel::Compiled,
        configuration_digest: format!(
            "sha256:{}",
            sha256_hex(format!("{PROFILE}|{profile}|release={release}|window={window}").as_bytes())
        ),
    };

    let artefact = Builder::new(source, target)
        .finish(
            collector.snapshot(),
            &caprichio_applications(),
            vec![],
            vec![],
            collector.snapshot().records.clone(),
            coverage(&collector, lowering, code_generated, linked_digest.is_some()),
            &RuleRegistry::v1(),
        )
        .map_err(|e| e.to_string())?;

    let dir = out_dir.join("escene");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create escene dir: {e}"))?;
    let path = dir.join(format!("{stem}-{}.escene", target_id(target_triple)));
    // Atomic persistence where the filesystem allows it (§19.2).
    let tmp = dir.join(format!(".{}.tmp", path.file_name().unwrap().to_string_lossy()));
    let payload =
        serde_json::to_vec_pretty(&artefact).map_err(|e| format!("cannot encode artefact: {e}"))?;
    std::fs::write(&tmp, &payload).map_err(|e| format!("cannot write artefact: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("cannot publish artefact: {e}"))?;
    Ok(path)
}

/// No Caprichios are applied by Emperor 0.0.1; an empty record is the honest
/// state (ESC-INV-010).
fn caprichio_applications() -> Vec<CaprichioApplication> {
    vec![]
}

fn coverage(
    collector: &Collector,
    lowering: &[LoweringObservation],
    code_generated: bool,
    linked: bool,
) -> Coverage {
    let mut limitations = Vec::new();
    if !linked {
        if code_generated {
            limitations.push(
                "native lowering and code generation completed; ELF linking did not complete in this cycle, so no output evidence is available"
                    .into(),
            );
        } else if !lowering.is_empty() {
            limitations.push(
                "native lowering completed; code generation and linking did not run in this cycle"
                    .into(),
            );
        } else {
            limitations.push(
                "only admission completed; lowering, code generation and linking did not run in this cycle"
                    .into(),
            );
        }
    }
    limitations.push("no optimisation pass is enabled in compiler 0.0.1".into());
    Coverage {
        c: ClassCoverage {
            status: CoverageStatus::Partial,
            limitations,
            dropped_events: collector.dropped_events(),
        },
        // The compiler does not execute the application, so no Interpretation
        // observations exist; the oracle run is a conformance check, not a
        // measured behavioural observation with budgets.
        i: ClassCoverage {
            status: CoverageStatus::NotApplicable,
            limitations: vec![
                "compilation does not record measured execution observations in compiler 0.0.1"
                    .into(),
            ],
            dropped_events: 0,
        },
        s: ClassCoverage {
            status: CoverageStatus::Complete,
            limitations: vec!["no Caprichios applied in this cycle".into()],
            dropped_events: 0,
        },
    }
}

fn target_id(triple: &str) -> String {
    // x86_64-unknown-linux-gnu → "linux-x86_64" style stable id.
    let mut parts = triple.split('-');
    let arch = parts.next().unwrap_or("unknown");
    let os = parts
        .find(|p| !p.is_empty() && *p != "unknown")
        .unwrap_or("linux");
    format!("{os}-{arch}")
}

fn arch_of(triple: &str) -> String {
    triple.split('-').next().unwrap_or("unknown").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use goya_escene::model::Status;
    use goya_escene::validate::validate;
    use goya_escene::Artefact;

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../sash/fixtures/interactive-counter.gscene")
    }

    fn observations(source: &str) -> Vec<LoweringObservation> {
        // Mirror the real pipeline: one observation per admitted control, at
        // the byte span of its originating declaration. Sash's span checks in
        // `lower` guarantee these spans are inside the scene.
        let _ = source;
        vec![
            LoweringObservation {
                element_id: "window.amount".into(),
                span: (60, 74),
            },
            LoweringObservation {
                element_id: "window.add".into(),
                span: (140, 150),
            },
        ]
    }

    #[test]
    fn generates_valid_artefact_with_genuine_evidence() {
        let scene = fixture();
        let bytes = std::fs::read(&scene).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let path = generate(
            &scene,
            &bytes,
            "x86_64-unknown-linux-gnu",
            "balanced",
            false,
            "wayland",
            &observations(&String::from_utf8_lossy(&bytes)),
            true,
            Some("deadbeef"),
            tmp.path(),
        )
        .expect("generation must succeed");
        let raw = std::fs::read(&path).unwrap();
        let artefact: Artefact = serde_json::from_slice(&raw).unwrap();
        assert!(validate(&artefact, &RuleRegistry::v1()).is_ok(), "artefact must conform");
        assert_eq!(artefact.header.status, Status::Complete);
        // Honest coverage.
        assert_eq!(artefact.coverage.c.status, CoverageStatus::Partial);
        assert_eq!(artefact.coverage.i.status, CoverageStatus::NotApplicable);
        assert_eq!(artefact.coverage.s.status, CoverageStatus::Complete);
        // Every lowering annotation is backed by a lowering-decision evidence
        // record and sits inside the recovered source.
        for annotation in &artefact.annotations {
            let evidence_id = annotation.evidence_refs.first().cloned();
            if annotation.code.0.starts_with("C.NATIVE_LOWERING") {
                assert!(evidence_id.is_some(), "lowering annotation must cite evidence");
                assert!(
                    artefact.evidence.iter().any(|e| Some(&e.id) == evidence_id.as_ref()),
                    "evidence reference must resolve"
                );
                let span = annotation.span.clone().expect("lowering annotation carries a span");
                assert!(
                    span.end_byte <= artefact.source.byte_length,
                    "span must lie in the source"
                );
            }
        }
        // Substitution honesty: no Caprichio annotation at all.
        assert!(
            !artefact.annotations.iter().any(|a| a.code.0.starts_with("S.")),
            "no substitution may be reported when none was applied"
        );
    }

    #[test]
    fn source_recovery_is_byte_exact() {
        let scene = fixture();
        let bytes = std::fs::read(&scene).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let path = generate(
            &scene,
            &bytes,
            "x86_64-unknown-linux-gnu",
            "balanced",
            false,
            "wayland",
            &[],
            false,
            None,
            tmp.path(),
        )
        .unwrap();
        let artefact: Artefact =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(artefact.source.recover().unwrap(), bytes);
    }

    #[test]
    fn partial_artefact_on_failed_link_discloses_linking() {
        let scene = fixture();
        let bytes = std::fs::read(&scene).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let path = generate(
            &scene,
            &bytes,
            "x86_64-unknown-linux-gnu",
            "balanced",
            false,
            "wayland",
            &observations(""),
            true,
            None,
            tmp.path(),
        )
        .unwrap();
        let artefact: Artefact =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(validate(&artefact, &RuleRegistry::v1()).is_ok());
        let limitations = artefact.coverage.c.limitations.join(" ");
        assert!(
            limitations.contains("ELF linking did not complete"),
            "failed link must be disclosed: {limitations}"
        );
        // No output-finalised evidence may exist when linking failed.
        assert!(
            !artefact
                .evidence
                .iter()
                .any(|e| e.payload.contains_key("output_digest")),
            "no output evidence may be invented for a failed link"
        );
    }
}
