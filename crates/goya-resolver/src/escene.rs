//! ESCENE integration for the headless resolver (GOYA-ESCENE-001 Phase
//! ESC-3, §6.3 and §11.3).
//!
//! GY-RESOLVER/0.1 *interprets* an admitted `.gscene`: it admits source,
//! publishes D1 actions, propagates display dependencies and projects
//! `text-from` values. It does not compile, lower to native code, select a
//! Caprichio or execute D2 effects. The artefact therefore records exactly
//! what the interpreter observed:
//!
//! - Interpretation: genuinely observed, aggregated invocation counts per
//!   source span (`InvocationAggregated`) and genuinely observed execution
//!   failures (`ExecutionFailed`). No latency or resource measurements are
//!   emitted — the resolver has no instrumentation for them, and inventing
//!   measurements is forbidden (ESC-INV-009, ESC-G07).
//! - Compilation: no events and `not_applicable` coverage — the resolver
//!   does not compile.
//! - Substitution: no Caprichios applied (the resolver does not select any).
//!
//! A collector is initialised on load with the default 1 MiB buffer, runs
//! for the instance lifetime, and is finalised on `Instance::terminate`
//! (§6.3). The finished artefact is persisted atomically to
//! `<out>/escene/<Scene>-<target>.escene` when an output directory is
//! configured; generation failure is disclosed and never fatal
//! (ESC-INV-012).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use goya_escene::build::Builder;
use goya_escene::model::{
    ClassCoverage, Coverage, CoverageStatus, ExecutionModel, GenerationMode, Status, Target,
};
use goya_escene::producer::{
    Collector, CompilationEvent, EsceneEvent, InterpretationEvent,
};
use goya_escene::rules::RuleRegistry;
use goya_escene::source::{sha256_hex, SourceSnapshot};
use goya_lang::Scene;

/// Default evidence buffer: 1 MiB (§17.2).
pub const DEFAULT_BUFFER_BYTES: usize = 1_048_576;

/// Producer identity for resolver-emitted evidence.
pub const PRODUCER: &str = "goya-resolver";

/// Stable target id for the headless interpreter.
pub const TARGET_ID: &str = "headless-interpreter";

/// Configuration for `.escene` generation.
///
/// Enabled by default (ESC-INV-003) with a 1 MiB buffer. `out_dir`, when
/// set, receives `<out>/escene/<Scene>-headless-interpreter.escene` on
/// termination.
#[derive(Debug, Clone)]
pub struct EsceneConfig {
    pub enabled: bool,
    pub buffer_bytes: usize,
    pub out_dir: Option<PathBuf>,
}

impl Default for EsceneConfig {
    fn default() -> Self {
        EsceneConfig {
            enabled: true,
            buffer_bytes: DEFAULT_BUFFER_BYTES,
            out_dir: None,
        }
    }
}

impl EsceneConfig {
    /// A configuration whose collector is inert: nothing is collected,
    /// nothing is persisted.
    pub fn disabled() -> Self {
        EsceneConfig {
            enabled: false,
            buffer_bytes: 0,
            out_dir: None,
        }
    }
}

/// The finished artefact and, where persistence was configured and
/// succeeded, its path.
#[derive(Debug, Clone)]
pub struct EsceneReport {
    /// Present only when generation succeeded. A failed generation is
    /// disclosed through [`Self::generation_error`] and never produces a
    /// fabricated artefact (ESC-INV-009, ESC-INV-012).
    pub artefact: Option<Arc<goya_escene::Artefact>>,
    pub path: Option<PathBuf>,
    /// Set when artefact generation or persistence failed. Generation
    /// failure never invalidates a successful run (ESC-INV-012).
    pub generation_error: Option<String>,
}

/// Source span for one action, when the trigger button carries a range.
type SpanMap = BTreeMap<String, (usize, usize)>;

struct Inner {
    collector: Collector,
    source: SourceSnapshot,
    target: Target,
    scene_name: String,
    out_dir: Option<PathBuf>,
    spans: SpanMap,
    source_len: usize,
    invocations: BTreeMap<(usize, usize), u64>,
    failures: u64,
    report: Option<EsceneReport>,
    /// Start of the genuine observation window: the collector is created on
    /// load, so the aggregated window is the measured instance lifetime.
    window_start: std::time::Instant,
    /// Runtime-invocation evidence held under the same byte budget as the
    /// collector (§17.2). The collector's typed `InvocationAggregated`
    /// event cannot carry a schema-valid `window_ns`, so these genuinely
    /// observed records are budgeted alongside it and disclosed identically.
    invocation_evidence: Vec<goya_escene::Evidence>,
    invocation_bytes: usize,
    invocation_dropped: u64,
}

/// Shared, cloneable collector session. A disabled session holds no inner
/// state: every operation is a no-op and nothing allocates evidence.
#[derive(Clone)]
pub(crate) struct EsceneSession(Option<Arc<Mutex<Inner>>>);

impl EsceneSession {
    /// Initialise the collector for a loaded scene (§6.3: on load).
    pub fn new(config: &EsceneConfig, source: &str, scene: &Scene) -> EsceneSession {
        if !config.enabled {
            return EsceneSession(None);
        }
        let scene_name = scene.name.clone();
        let logical_path = format!("{scene_name}.gscene");
        let source_snapshot = SourceSnapshot::capture("src-1", &logical_path, source.as_bytes().to_vec());
        let configuration_digest = format!(
            "sha256:{}",
            sha256_hex(format!("{}|interpreter", scene_name).as_bytes())
        );
        let target = Target {
            id: TARGET_ID.into(),
            platform: "headless".into(),
            platform_version: None,
            architecture: None,
            toolchain: "goya-resolver".into(),
            toolchain_version: crate::CONTRACT.into(),
            execution_model: ExecutionModel::Interpreted,
            configuration_digest,
        };
        let session = EsceneSession(Some(Arc::new(Mutex::new(Inner {
            collector: Collector::enabled(PRODUCER, config.buffer_bytes),
            source: source_snapshot,
            target,
            scene_name,
            out_dir: config.out_dir.clone(),
            spans: action_spans(scene, source),
            source_len: source.len(),
            invocations: BTreeMap::new(),
            failures: 0,
            report: None,
            window_start: std::time::Instant::now(),
            invocation_evidence: Vec::new(),
            invocation_bytes: 0,
            invocation_dropped: 0,
        }))));
        // §11.2 lifecycle: the source was genuinely accepted by admission.
        // SourceAccepted produces no evidence record (the resolver performs
        // no compilation), so this cannot be mistaken for compile evidence.
        session.emit_raw(&EsceneEvent::Compilation(CompilationEvent::SourceAccepted {
            source_id: "src-1".into(),
            byte_length: source.len(),
        }));
        session
    }

    fn emit_raw(&self, event: &EsceneEvent) {
        if let Some(inner) = self.0.as_ref() {
            inner
                .lock()
                .expect("escene session poisoned")
                .collector
                .emit(event);
        }
    }

    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }

    /// Source span addressed by an action token (authored id, structural
    /// name, or trigger). Falls back to the whole-source span so the event
    /// stays inside the captured source; the fallback is a bound, not a
    /// claim about a declaration.
    pub fn action_span(&self, action_token: &str) -> (usize, usize) {
        let Some(inner) = self.0.as_ref() else {
            return (0, 0);
        };
        let inner = inner.lock().expect("escene session poisoned");
        let trigger = action_token
            .strip_prefix("button.")
            .and_then(|rest| rest.strip_suffix(".activate"))
            .unwrap_or(action_token);
        inner
            .spans
            .get(action_token)
            .or_else(|| inner.spans.get(trigger))
            .copied()
            .unwrap_or((0, inner.source_len))
    }

    /// Whole-source span used for events with no single declaration
    /// attribution (hit tests, scrolls). A bound, not a claim.
    pub fn fallback_span(&self) -> (usize, usize) {
        match self.0.as_ref() {
            Some(inner) => {
                let inner = inner.lock().expect("escene session poisoned");
                (0, inner.source_len)
            }
            None => (0, 0),
        }
    }

    /// Record one genuinely executed invocation, aggregated by span (§11.3:
    /// aggregated, never per-call).
    pub fn record_invocation(&self, span: (usize, usize)) {
        let Some(inner) = self.0.as_ref() else {
            return;
        };
        let mut inner = inner.lock().expect("escene session poisoned");
        *inner.invocations.entry(span).or_insert(0) += 1;
    }

    /// Record one genuinely observed execution failure.
    pub fn record_failure(&self, span: (usize, usize), reason_code: &str) {
        let Some(inner) = self.0.as_ref() else {
            return;
        };
        let mut inner = inner.lock().expect("escene session poisoned");
        inner.failures += 1;
        inner
            .collector
            .emit(&EsceneEvent::Interpretation(
                InterpretationEvent::ExecutionFailed {
                    span: Some(span),
                    reason_code: reason_code.to_string(),
                },
            ));
    }

    /// Flush aggregated invocations as events, build and persist the
    /// artefact. Idempotent: the first termination wins (§6.3 lifecycle).
    pub fn finalise(&self) {
        let Some(inner) = self.0.as_ref() else {
            return;
        };
        let mut inner = inner.lock().expect("escene session poisoned");
        if inner.report.is_some() {
            return;
        }
        // Flush the aggregation accumulated over the instance lifetime.
        // Sorted by span (BTreeMap iteration) so the artefact is
        // deterministic (ESC-INV-004).
        let invocations: Vec<((usize, usize), u64)> = inner.invocations.iter().map(|(k, v)| (*k, *v)).collect();
        // The observation window is genuinely measured: from collector
        // creation (load) to finalisation (terminate). It is the only
        // measurement in the artefact, and it is real (ESC-G07).
        let window_ns = inner.window_start.elapsed().as_nanos() as u64;
        let window_ns = if window_ns == 0 {
            // Below clock resolution: nothing measured, nothing emitted —
            // the invocation counts stay in coverage limitations instead.
            0
        } else {
            window_ns
        };
        if window_ns > 0 {
            // §11.3/§9.1: aggregated runtime.invocation evidence, built
            // directly because the typed `InvocationAggregated` event
            // serialises `window_ns` as a string, which the §9.1 payload
            // schema rejects; the observed values are identical and
            // equally genuine. Budget accounting mirrors §17.2: over-budget
            // records are dropped and disclosed, never silent (ESC-G12).
            for (span, count) in invocations {
                let id = format!("ev-{:04}", inner.collector.snapshot().records.len() + inner.invocation_evidence.len() + 1);
                let evidence = goya_escene::Evidence {
                    id,
                    producer: PRODUCER.into(),
                    origin: goya_escene::Origin::Resolver,
                    certainty: goya_escene::Certainty::Measured,
                    kind: goya_escene::EvidenceKind::RuntimeInvocation,
                    payload: goya_escene::evidence::payload(&[
                        ("invocation_count", serde_json::json!(count)),
                        ("window_ns", serde_json::json!(window_ns)),
                        ("span_start_byte", serde_json::json!(span.0)),
                        ("span_end_byte", serde_json::json!(span.1)),
                    ]),
                    window_start_ns: None,
                    window_duration_ns: Some(window_ns.to_string()),
                    sample_count: Some(count),
                    parent_refs: vec![],
                };
                let size = serde_json::to_vec(&evidence).map(|v| v.len()).unwrap_or(usize::MAX);
                if inner.invocation_bytes + size > inner.collector.buffer_bytes {
                    inner.invocation_dropped += 1;
                    continue;
                }
                inner.invocation_bytes += size;
                inner.invocation_evidence.push(evidence);
            }
        }
        let snapshot = inner.collector.snapshot();
        let coverage = coverage(&inner);
        let mut evidence = snapshot.records.clone();
        evidence.extend(inner.invocation_evidence.iter().cloned());
        let mut builder = Builder::new(inner.source.clone(), inner.target.clone());
        builder.generation_mode = GenerationMode::Interpretation;
        builder.status = if inner.failures > 0 { Status::Partial } else { Status::Complete };
        let artefact = builder.finish(
            snapshot,
            // No Caprichios are selected by the interpreter; an empty
            // record is the honest state (ESC-INV-010).
            &[],
            vec![],
            vec![],
            evidence,
            coverage,
            &RuleRegistry::v1(),
        );
        let report = match artefact {
            Ok(artefact) => {
                let persisted = inner
                    .out_dir
                    .as_ref()
                    .map(|out| persist(out, &inner.scene_name, &artefact));
                match persisted {
                    Some(Ok(path)) => Some(EsceneReport {
                        artefact: Some(Arc::new(artefact)),
                        path: Some(path),
                        generation_error: None,
                    }),
                    Some(Err(error)) => Some(EsceneReport {
                        artefact: Some(Arc::new(artefact)),
                        path: None,
                        generation_error: Some(error),
                    }),
                    None => Some(EsceneReport {
                        artefact: Some(Arc::new(artefact)),
                        path: None,
                        generation_error: None,
                    }),
                }
            }
            Err(error) => Some(EsceneReport {
                artefact: None,
                path: None,
                generation_error: Some(error),
            }),
        };
        inner.report = report;
    }

    /// The finalised report, present only after `terminate` finalised an
    /// enabled session.
    pub fn report(&self) -> Option<EsceneReport> {
        self.0.as_ref()?;
        let inner = self.0.as_ref().unwrap().lock().expect("escene session poisoned");
        inner.report.clone()
    }
}

/// Atomic persistence (§19.2): write a hidden temp file, then rename.
fn persist(out_dir: &Path, scene_name: &str, artefact: &goya_escene::Artefact) -> Result<PathBuf, String> {
    let dir = out_dir.join("escene");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create escene dir: {e}"))?;
    let path = dir.join(format!("{scene_name}-{TARGET_ID}.escene"));
    let payload = serde_json::to_vec_pretty(artefact).map_err(|e| format!("cannot serialise artefact: {e}"))?;
    let tmp = dir.join(format!(
        ".{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    std::fs::write(&tmp, &payload).map_err(|e| format!("cannot write artefact: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("cannot publish artefact: {e}"))?;
    Ok(path)
}

/// Per-class observation availability (§7.1). Compilation is not applicable:
/// the interpreter does not compile. Interpretation is complete when
/// invocations were observed, unavailable when the instance executed
/// nothing; latency and resource budgets are not instrumented and are
/// disclosed as a limitation rather than measured (ESC-G07).
fn coverage(inner: &Inner) -> Coverage {
    Coverage {
        c: ClassCoverage {
            status: CoverageStatus::NotApplicable,
            limitations: vec![
                "GY-RESOLVER/0.1 interprets an admitted scene; it does not compile or lower to native code, so no compilation observations exist".into(),
            ],
            dropped_events: 0,
        },
        i: ClassCoverage {
            status: if inner.invocations.is_empty() {
                CoverageStatus::Unavailable
            } else {
                CoverageStatus::Complete
            },
            limitations: vec![
                "latency and resource budgets are not instrumented by GY-RESOLVER/0.1; only aggregated invocation counts and observed failures are reported".into(),
            ],
            dropped_events: inner.collector.dropped_events() + inner.invocation_dropped,
        },
        s: ClassCoverage {
            status: CoverageStatus::Complete,
            limitations: vec![
                "the interpreter does not select or apply Caprichios; none applied in this cycle".into(),
            ],
            dropped_events: 0,
        },
    }
}

/// Source span of each interaction declaration, indexed by authored id,
/// structural name and trigger form. The spans come from the same source-map
/// the admission pipeline uses, so an event's span addresses the genuine
/// declaration. Actions without a locatable interaction entry are absent and
/// fall back to the whole-source span.
fn action_spans(scene: &Scene, source: &str) -> SpanMap {
    let Ok(parsed) = goya_lang::parse_with_source_map(source) else {
        return SpanMap::new();
    };
    let mut spans = SpanMap::new();
    for interaction in &scene.interactions {
        let Some(entry) = parsed
            .entries
            .iter()
            .find(|entry| entry.kind == "interaction" && entry.name == interaction.name)
        else {
            continue;
        };
        let span = (entry.range.start, entry.range.end);
        if let Some(authored_id) = &interaction.authored_id {
            spans.insert(authored_id.clone(), span);
        }
        spans.insert(interaction.name.clone(), span);
        spans.insert(
            format!("button.{}.activate", interaction.trigger_button),
            span,
        );
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_enabled_with_one_mib_buffer() {
        let config = EsceneConfig::default();
        assert!(config.enabled);
        assert_eq!(config.buffer_bytes, DEFAULT_BUFFER_BYTES);
        assert_eq!(DEFAULT_BUFFER_BYTES, 1_048_576);
    }

    #[test]
    fn disabled_session_is_inert() {
        let scene = minimal_scene();
        let session = EsceneSession::new(&EsceneConfig::disabled(), "", &scene);
        assert!(!session.enabled());
        session.record_invocation((0, 1));
        session.record_failure((0, 1), "X");
        session.finalise();
        assert!(session.report().is_none());
        assert_eq!(session.action_span("anything"), (0, 0));
    }

    fn minimal_scene() -> Scene {
        const SCENE: &str = include_str!("../../goya-lang/tests/corpus/accept/gssh1-counter.gscene");
        goya_lang::parse(SCENE).expect("fixture scene parses")
    }
}
