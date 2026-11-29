//! ESCENE generation for the Aragon compiler (GOYA-ESCENE-001 Phase ESC-2,
//! §6.2), following the `goya-diablos::escene` integration pattern.
//!
//! Unlike the Diablos Phase-0 skeleton, Aragon's Android scene pipeline is
//! real: GSSH/4 admission, per-construct lowering to Kotlin with exact source
//! ranges (`AndroidSourceMap`), and file emission. The artefact therefore
//! carries genuine lowering evidence: one `ConstructLowered` event per
//! generated-file source origin, and `C.NATIVE_LOWERING` annotations produced
//! by the shared classifier from that evidence. No evidence is invented for
//! stages that did not run (ESC-INV-009); a failed compilation emits a partial
//! artefact disclosing the failure and emits no lowering annotations.
//!
//! Generation failure never invalidates a successful compile (ESC-INV-012).

use crate::android_scene::{compile_android_scene_with, compile_tv_scene, AndroidSceneOptions};
use goya_escene::build::Builder;
use goya_escene::model::{
    ClassCoverage, Coverage, CoverageStatus, ExecutionModel, Status, Target,
};
use goya_escene::rules::{CaprichioApplication, RuleRegistry};
use goya_escene::source::SourceSnapshot;
use goya_escene::{
    Collector, CompilationEvent, EsceneEvent,
};

/// Which Aragon compilation target a `.escene` artefact describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AragonTarget {
    /// Android (phone/tablet) Kotlin emission.
    Android,
    /// Android TV Kotlin emission.
    AndroidTv,
}

impl AragonTarget {
    fn platform(self) -> &'static str {
        match self {
            AragonTarget::Android => "android",
            AragonTarget::AndroidTv => "android_tv",
        }
    }

    fn id(self) -> &'static str {
        match self {
            AragonTarget::Android => "android",
            AragonTarget::AndroidTv => "android-tv",
        }
    }
}

/// Outcome of an `.escene` generation attempt for one compilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EsceneGeneration {
    /// Artefact persisted at this path.
    Generated(std::path::PathBuf),
    /// Nothing was generated, by design (disabled, or GSSH/4 admission
    /// rejected the scene, per §6.1).
    Skipped(&'static str),
}

/// Generate and persist a `.escene` for one Aragon compilation of `source`.
///
/// On success the artefact records the genuine lowering decisions from the
/// compiler's source map. On a compilation failure that is not an admission
/// rejection, a partial artefact with `Status::Partial` and no lowering
/// evidence is emitted. Returns a soft error string on generation failure —
/// callers must treat that as non-fatal for the compilation itself
/// (ESC-INV-012).
pub fn generate_for_source(
    source: &str,
    scene_path: &std::path::Path,
    out_dir: &std::path::Path,
    target: AragonTarget,
    options: &AndroidSceneOptions,
    enabled: bool,
) -> Result<EsceneGeneration, String> {
    if !enabled {
        return Ok(EsceneGeneration::Skipped("disabled"));
    }
    let scene_path = scene_path.to_path_buf();
    let source = source.to_string();
    let options = options.clone();

    // Run the real pipeline first: the artefact describes what it did.
    let compiled = match target {
        AragonTarget::Android => compile_android_scene_with(&source, &options),
        AragonTarget::AndroidTv => compile_tv_scene(&source),
    };
    match compiled {
        Ok(scene) => persist(
            &source, &scene_path, out_dir, target, &options, Status::Complete, None, |collector| {
                collector.emit(&EsceneEvent::Compilation(CompilationEvent::SourceAccepted {
                    source_id: "src-1".into(),
                    byte_length: source.len(),
                }));
                // Genuine lowering evidence: every distinct generated-file
                // origin maps one authored construct to one Kotlin file.
                let mut seen = std::collections::BTreeSet::new();
                for entry in &scene.source_map.entries {
                    let key = (
                        entry.source.start,
                        entry.source.end,
                        entry.file.clone(),
                        format!("{:?}", entry.origin),
                    );
                    if !seen.insert(key) {
                        continue;
                    }
                    collector.emit(&EsceneEvent::Compilation(
                        CompilationEvent::ConstructLowered {
                            span: (entry.source.start, entry.source.end),
                            decision: "synthesised",
                            pass: "aragon-android-scene".into(),
                            implementation_ref: entry.file.clone(),
                        },
                    ));
                }
            },
        ),
        Err(error) => {
            if matches!(error.reason, crate::android_scene::AndroidSceneReason::Admission(_)) {
                // §6.1: admission rejections skip artefact generation.
                return Ok(EsceneGeneration::Skipped("admission rejected"));
            }
            let range = error.range;
            let reason = error.to_string();
            persist(
                &source, &scene_path, out_dir, target, &options, Status::Partial,
                Some(format!("compilation failed: {reason}")), |collector| {
                    collector.emit(&EsceneEvent::Compilation(CompilationEvent::SourceAccepted {
                        source_id: "src-1".into(),
                        byte_length: source.len(),
                    }));
                    collector.emit(&EsceneEvent::Compilation(CompilationEvent::TranslationFailed {
                        span: Some((range.start, range.end)),
                        reason_code: "ARAGON_TRANSLATION_FAILED".into(),
                    }));
                },
            )
        }
    }
}

/// Assemble, validate and atomically persist the artefact (§19.2).
#[allow(clippy::too_many_arguments)]
fn persist(
    source: &str,
    scene_path: &std::path::Path,
    out_dir: &std::path::Path,
    target: AragonTarget,
    options: &AndroidSceneOptions,
    status: Status,
    failure_note: Option<String>,
    emit_events: impl FnOnce(&mut Collector),
) -> Result<EsceneGeneration, String> {
    let stem = scene_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Scene")
        .to_string();

    let snapshot = SourceSnapshot::capture("src-1", &scene_path.display().to_string(), source.as_bytes().to_vec());
    let mut collector = Collector::enabled("aragon", 1_048_576);
    emit_events(&mut collector);

    let config_digest = format!(
        "sha256:{}",
        goya_escene::source::sha256_hex(
            format!("{}|{}|{}", options.package, options.spec_object, target.platform()).as_bytes()
        )
    );
    let escene_target = Target {
        id: target.id().to_string(),
        platform: target.platform().into(),
        platform_version: None,
        // Generated Kotlin runs on a JVM; it is not bound to one CPU
        // architecture, so none is claimed.
        architecture: None,
        toolchain: "aragon".into(),
        toolchain_version: env!("CARGO_PKG_VERSION").into(),
        execution_model: ExecutionModel::Compiled,
        configuration_digest: config_digest,
    };

    let failure = status != Status::Complete;
    let mut c_limitations = Vec::new();
    if failure {
        c_limitations.push(match &failure_note {
            Some(note) => format!("{note}; no lowering evidence available"),
            None => "compilation failed before Kotlin emission completed; no lowering evidence available".into(),
        });
    }
    let dropped = collector.dropped_events();
    if dropped > 0 {
        c_limitations.push(format!("{dropped} evidence events dropped by the collection budget"));
    }

    let artefact = Builder {
        status,
        ..Builder::new(snapshot, escene_target)
    }
    .finish(
            collector.snapshot(),
            &caprichio_applications(),
            vec![],
            vec![],
            collector.snapshot().records.clone(),
            coverage(&c_limitations, dropped),
            &RuleRegistry::v1(),
        )?;

    let dir = out_dir.join("escene");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create escene dir: {e}"))?;
    let path = dir.join(format!("{}-{}.escene", stem, target.id()));
    // Atomic persistence where the filesystem allows it (§19.2).
    let tmp = dir.join(format!(".{}.tmp", path.file_name().unwrap().to_string_lossy()));
    let payload = serde_json::to_vec_pretty(&artefact).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, &payload).map_err(|e| format!("cannot write artefact: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("cannot publish artefact: {e}"))?;
    Ok(EsceneGeneration::Generated(path))
}

fn caprichio_applications() -> Vec<CaprichioApplication> {
    // Aragon applies no Caprichios; an empty record is the honest state
    // (ESC-INV-010). Identified-but-unapplied candidates are never recorded
    // as applied (ESC-INV-009).
    vec![]
}

fn coverage(c_limitations: &[String], dropped: u64) -> Coverage {
    Coverage {
        c: ClassCoverage {
            status: if c_limitations.is_empty() {
                CoverageStatus::Complete
            } else {
                CoverageStatus::Partial
            },
            limitations: c_limitations.to_vec(),
            dropped_events: dropped,
        },
        // Compilation does not execute the application.
        i: ClassCoverage {
            status: CoverageStatus::NotApplicable,
            limitations: vec!["compilation mode does not execute the application".into()],
            dropped_events: 0,
        },
        s: ClassCoverage {
            status: CoverageStatus::Complete,
            limitations: vec!["no Caprichios applied in this cycle".into()],
            dropped_events: 0,
        },
    }
}
