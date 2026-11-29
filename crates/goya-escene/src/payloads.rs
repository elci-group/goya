//! Typed evidence payload schemas (§8.2, §9).
//!
//! Directive §8.2 requires every registered evidence kind to possess a typed
//! payload schema with explicit fields, units, bounds and semantic validation
//! rules before production conformance. This module defines one struct per
//! kind in §9.1, convertible to and from the artefact's ordered
//! `BTreeMap<String, serde_json::Value>` payload representation so canonical
//! serialisation and all existing consumers stay unchanged.
//!
//! Validation is *conformance, not correctness of findings*: an observation
//! whose measurements exceed a budget is a legitimate `I.RESOURCE_SENSITIVE`
//! finding, so bounds check units, types and internal consistency — never
//! whether a measurement is "good".
//!
//! Unknown payload keys are preserved and ignored by these schemas: the
//! payload map remains extensible until per-kind schemas are frozen.
//! Required fields are the minimal core each producer in this repository
//! already emits (see `producer::event_to_evidence`); kinds with no producer
//! path yet (ESC-3 phases) declare their fields optional and validate only
//! what is present.

use crate::evidence::EvidenceKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A payload conformance failure (§8.2 semantic validation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadViolation {
    pub kind: EvidenceKind,
    pub message: String,
}

impl std::fmt::Display for PayloadViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl std::error::Error for PayloadViolation {}

// ---------------------------------------------------------------------------
// Shared field helpers. All measurement fields are unsigned integers; units
// are fixed by field name (…_ns = nanoseconds, …_bytes = bytes, byte spans
// and counts are unitless).
// ---------------------------------------------------------------------------

/// `span_start_byte` / `span_end_byte`: half-open byte offsets into the exact
/// source snapshot (§7.2). Invariant: `start <= end`; `validate_payloads`
/// additionally bounds-checks `end` against the source length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpanField {
    pub span_start_byte: u64,
    pub span_end_byte: u64,
}

/// Behaviour shared by every typed payload schema: each per-kind struct below
/// provides inherent `KIND`, `parse`, `to_payload` and `span` members with
/// these exact signatures (§8.2 — one typed schema per registered kind).
fn parse_span(map: &BTreeMap<String, serde_json::Value>) -> Result<Option<SpanField>, String> {
    let start = map.get("span_start_byte");
    let end = map.get("span_end_byte");
    match (start, end) {
        (None, None) => Ok(None),
        (start, end) => {
            let s = u64_field(start, "span_start_byte")?;
            let e = u64_field(end, "span_end_byte")?;
            if s > e {
                return Err(format!(
                    "span_start_byte {s} exceeds span_end_byte {e}; spans are half-open"
                ));
            }
            Ok(Some(SpanField { span_start_byte: s, span_end_byte: e }))
        }
    }
}

fn span_to_fields(span: Option<SpanField>, pairs: &mut Vec<(&'static str, serde_json::Value)>) {
    if let Some(s) = span {
        pairs.push(("span_start_byte", serde_json::json!(s.span_start_byte)));
        pairs.push(("span_end_byte", serde_json::json!(s.span_end_byte)));
    }
}

fn u64_field(v: Option<&serde_json::Value>, name: &str) -> Result<u64, String> {
    match v {
        None => Err(format!("missing required field {name}")),
        Some(v) => v
            .as_u64()
            .ok_or_else(|| format!("field {name} must be a non-negative integer, got {v}")),
    }
}

fn opt_u64_field(map: &BTreeMap<String, serde_json::Value>, name: &str) -> Result<Option<u64>, String> {
    match map.get(name) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("field {name} must be a non-negative integer, got {v}")),
    }
}

fn opt_string_field(map: &BTreeMap<String, serde_json::Value>, name: &str) -> Result<Option<String>, String> {
    match map.get(name) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
        Some(v) => Err(format!("field {name} must be a non-empty string, got {v}")),
    }
}

fn req_string_field(map: &BTreeMap<String, serde_json::Value>, name: &str) -> Result<String, String> {
    opt_string_field(map, name)?.ok_or_else(|| format!("missing required field {name}"))
}

fn enum_field(v: &str, name: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&v) {
        Ok(())
    } else {
        Err(format!("field {name} value {v:?} is not one of {allowed:?}"))
    }
}

/// A budget field, when present, must be a strictly positive integer: a zero
/// budget is meaningless, and budget *absence* is expressed by omitting the
/// key (§12.2 — a rule never invents a threshold).
fn check_budget(map: &BTreeMap<String, serde_json::Value>, name: &str) -> Result<Option<u64>, String> {
    match opt_u64_field(map, name)? {
        Some(0) => Err(format!(
            "field {name} of 0 is not a valid budget; omit the key when no budget exists"
        )),
        other => Ok(other),
    }
}

fn collect(pairs: Vec<(&'static str, serde_json::Value)>) -> BTreeMap<String, serde_json::Value> {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

// ---------------------------------------------------------------------------
// §9.1 typed payloads, one per registered evidence kind.
// ---------------------------------------------------------------------------

/// §9.1 `lowering.decision` — a compile-time lowering choice the compiler made
/// for a source construct.
///
/// Fields: `decision` (required, string, one of `native`, `native_facility`,
/// `synthesised`, `compile_time`, `eliminated`, `packaged`, `decomposed`,
/// `fallback`), `pass` (optional non-empty string), `implementation_ref`
/// (optional non-empty string), plus the optional byte-span pair.
/// Units: byte offsets.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LoweringDecisionPayload {
    pub decision: Option<String>,
    pub pass: Option<String>,
    pub implementation_ref: Option<String>,
    pub span: Option<SpanField>,
}

impl LoweringDecisionPayload {
    pub const KIND: EvidenceKind = EvidenceKind::LoweringDecision;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            const DECISIONS: &[&str] = &[
                "native", "native_facility", "synthesised", "compile_time",
                "eliminated", "packaged", "decomposed", "fallback",
            ];
            let decision = req_string_field(map, "decision")?;
            enum_field(&decision, "decision", DECISIONS)?;
            Ok(Self {
                decision: Some(decision),
                pass: opt_string_field(map, "pass")?,
                implementation_ref: opt_string_field(map, "implementation_ref")?,
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(d) = &self.decision {
            pairs.push(("decision", serde_json::json!(d)));
        }
        if let Some(p) = &self.pass {
            pairs.push(("pass", serde_json::json!(p)));
        }
        if let Some(r) = &self.implementation_ref {
            pairs.push(("implementation_ref", serde_json::json!(r)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `dependency.resolution` — the outcome of resolving an external
/// dependency.
///
/// Fields: `dependency` (required, non-empty string), `status` (required, one
/// of `resolved`, `substituted`, `failed`, `deferred`). No span fields by
/// definition: dependency resolution is scene-scoped.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DependencyResolutionPayload {
    pub dependency: Option<String>,
    pub status: Option<String>,
}

impl DependencyResolutionPayload {
    pub const KIND: EvidenceKind = EvidenceKind::DependencyResolution;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            const STATUSES: &[&str] = &["resolved", "substituted", "failed", "deferred"];
            let dependency = req_string_field(map, "dependency")?;
            let status = req_string_field(map, "status")?;
            enum_field(&status, "status", STATUSES)?;
            Ok(Self { dependency: Some(dependency), status: Some(status) })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(d) = &self.dependency {
            pairs.push(("dependency", serde_json::json!(d)));
        }
        if let Some(s) = &self.status {
            pairs.push(("status", serde_json::json!(s)));
        }
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        None
    }
}

/// §9.1 `runtime.invocation` — aggregated call counts for a construct over an
/// observation window.
///
/// Fields: `invocation_count` (required, u64 ≥ 1: an emitted invocation record
/// implies at least one observed invocation), `window_ns` (required, u64
/// nanoseconds, ≥ 1), plus the optional byte-span pair. Units: count and
/// nanoseconds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RuntimeInvocationPayload {
    pub invocation_count: Option<u64>,
    pub window_ns: Option<u64>,
    pub span: Option<SpanField>,
}

impl RuntimeInvocationPayload {
    pub const KIND: EvidenceKind = EvidenceKind::RuntimeInvocation;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            let count = u64_field(map.get("invocation_count"), "invocation_count")?;
            if count == 0 {
                return Err("invocation_count must be ≥ 1; zero invocations emit no record".into());
            }
            let window = u64_field(map.get("window_ns"), "window_ns")?;
            if window == 0 {
                return Err("window_ns must be ≥ 1 nanosecond".into());
            }
            Ok(Self {
                invocation_count: Some(count),
                window_ns: Some(window),
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(c) = self.invocation_count {
            pairs.push(("invocation_count", serde_json::json!(c)));
        }
        if let Some(w) = self.window_ns {
            pairs.push(("window_ns", serde_json::json!(w)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `runtime.latency` — measured execution time against a declared budget.
///
/// Fields: `observed_ns` (required, u64 nanoseconds ≥ 0), `budget_ns`
/// (optional u64 nanoseconds; when present, strictly positive — omit the key
/// when no budget is declared, §12.2), plus the optional byte-span pair.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RuntimeLatencyPayload {
    pub observed_ns: Option<u64>,
    pub budget_ns: Option<u64>,
    pub span: Option<SpanField>,
}

impl RuntimeLatencyPayload {
    pub const KIND: EvidenceKind = EvidenceKind::RuntimeLatency;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            Ok(Self {
                observed_ns: Some(u64_field(map.get("observed_ns"), "observed_ns")?),
                budget_ns: check_budget(map, "budget_ns")?,
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(o) = self.observed_ns {
            pairs.push(("observed_ns", serde_json::json!(o)));
        }
        if let Some(b) = self.budget_ns {
            pairs.push(("budget_ns", serde_json::json!(b)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `runtime.memory` — measured resource consumption against a declared
/// budget (§9.2 example).
///
/// Fields: `resource` (required, non-empty string, e.g. `memory`), `metric`
/// (optional non-empty string, e.g. `peak_attributed_allocation`),
/// `observed_bytes` (required, u64 bytes ≥ 0), `budget_bytes` (optional u64
/// bytes, strictly positive when present), plus the optional byte-span pair.
/// Unit: bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RuntimeMemoryPayload {
    pub resource: Option<String>,
    pub metric: Option<String>,
    pub observed_bytes: Option<u64>,
    pub budget_bytes: Option<u64>,
    pub span: Option<SpanField>,
}

impl RuntimeMemoryPayload {
    pub const KIND: EvidenceKind = EvidenceKind::RuntimeMemory;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            Ok(Self {
                resource: Some(req_string_field(map, "resource")?),
                metric: opt_string_field(map, "metric")?,
                observed_bytes: Some(u64_field(map.get("observed_bytes"), "observed_bytes")?),
                budget_bytes: check_budget(map, "budget_bytes")?,
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(r) = &self.resource {
            pairs.push(("resource", serde_json::json!(r)));
        }
        if let Some(m) = &self.metric {
            pairs.push(("metric", serde_json::json!(m)));
        }
        if let Some(o) = self.observed_bytes {
            pairs.push(("observed_bytes", serde_json::json!(o)));
        }
        if let Some(b) = self.budget_bytes {
            pairs.push(("budget_bytes", serde_json::json!(b)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `runtime.redundancy` — repeated computation observed as eliminable.
///
/// Fields: `duplicate_count` (optional u64 ≥ 1: a redundancy report implies at
/// least two equivalent computations, so the duplicate count beyond the first
/// must be ≥ 1), `eliminated_implementation_ref` (optional non-empty string),
/// plus the optional byte-span pair. No producer path yet (ESC-3); fields are
/// validated only when present.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RuntimeRedundancyPayload {
    pub duplicate_count: Option<u64>,
    pub eliminated_implementation_ref: Option<String>,
    pub span: Option<SpanField>,
}

impl RuntimeRedundancyPayload {
    pub const KIND: EvidenceKind = EvidenceKind::RuntimeRedundancy;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            let duplicate_count = match opt_u64_field(map, "duplicate_count")? {
                Some(d) if d < 1 => {
                    return Err("duplicate_count must be ≥ 1 when present".into());
                }
                other => other,
            };
            Ok(Self {
                duplicate_count,
                eliminated_implementation_ref:
                    opt_string_field(map, "eliminated_implementation_ref")?,
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(d) = self.duplicate_count {
            pairs.push(("duplicate_count", serde_json::json!(d)));
        }
        if let Some(r) = &self.eliminated_implementation_ref {
            pairs.push(("eliminated_implementation_ref", serde_json::json!(r)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `runtime.exposure` — pre-exposure preparation opportunity observed
/// before a resource is first used.
///
/// Fields: `lead_time_ns` (optional u64 nanoseconds ≥ 0), plus the optional
/// byte-span pair. No producer path yet (ESC-3); fields are validated only
/// when present.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RuntimeExposurePayload {
    pub lead_time_ns: Option<u64>,
    pub span: Option<SpanField>,
}

impl RuntimeExposurePayload {
    pub const KIND: EvidenceKind = EvidenceKind::RuntimeExposure;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            Ok(Self {
                lead_time_ns: opt_u64_field(map, "lead_time_ns")?,
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(l) = self.lead_time_ns {
            pairs.push(("lead_time_ns", serde_json::json!(l)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `runtime.contention` — threads contending on a shared resource.
///
/// Fields: `thread_count` (optional u64 ≥ 2: contention requires at least two
/// participants), `resource` (optional non-empty string), plus the optional
/// byte-span pair. No producer path yet (ESC-3); fields are validated only
/// when present.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RuntimeContentionPayload {
    pub thread_count: Option<u64>,
    pub resource: Option<String>,
    pub span: Option<SpanField>,
}

impl RuntimeContentionPayload {
    pub const KIND: EvidenceKind = EvidenceKind::RuntimeContention;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            let thread_count = match opt_u64_field(map, "thread_count")? {
                Some(t) if t < 2 => {
                    return Err(
                        "thread_count must be ≥ 2 when present: contention needs two participants".into()
                    );
                }
                other => other,
            };
            Ok(Self {
                thread_count,
                resource: opt_string_field(map, "resource")?,
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(t) = self.thread_count {
            pairs.push(("thread_count", serde_json::json!(t)));
        }
        if let Some(r) = &self.resource {
            pairs.push(("resource", serde_json::json!(r)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `caprichio.application` — provenance of a Caprichio substitution
/// (ESC-INV-010: identified ≠ applied).
///
/// Fields: `caprichio_ref` (required, non-empty string), `status` (required,
/// one of `identified`, `selected`, `verified`, `applied`, `rejected`,
/// `reverted`), `category` (optional non-empty string), plus the optional
/// byte-span pair.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CaprichioApplicationPayload {
    pub caprichio_ref: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
    pub span: Option<SpanField>,
}

impl CaprichioApplicationPayload {
    pub const KIND: EvidenceKind = EvidenceKind::CaprichioApplication;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            const STATUSES: &[&str] =
                &["identified", "selected", "verified", "applied", "rejected", "reverted"];
            let caprichio_ref = req_string_field(map, "caprichio_ref")?;
            let status = req_string_field(map, "status")?;
            enum_field(&status, "status", STATUSES)?;
            Ok(Self {
                caprichio_ref: Some(caprichio_ref),
                status: Some(status),
                category: opt_string_field(map, "category")?,
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(c) = &self.caprichio_ref {
            pairs.push(("caprichio_ref", serde_json::json!(c)));
        }
        if let Some(s) = &self.status {
            pairs.push(("status", serde_json::json!(s)));
        }
        if let Some(c) = &self.category {
            pairs.push(("category", serde_json::json!(c)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `verification.equivalence` — semantic-equivalence verification outcome.
///
/// Fields: `result` (required, one of `equivalent`, `not_equivalent`,
/// `inconclusive`), plus the optional byte-span pair. No producer path yet
/// (ESC-3); fields are validated only when present.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VerificationEquivalencePayload {
    pub result: Option<String>,
    pub span: Option<SpanField>,
}

impl VerificationEquivalencePayload {
    pub const KIND: EvidenceKind = EvidenceKind::VerificationEquivalence;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            const RESULTS: &[&str] = &["equivalent", "not_equivalent", "inconclusive"];
            let result = req_string_field(map, "result")?;
            enum_field(&result, "result", RESULTS)?;
            Ok(Self { result: Some(result), span: parse_span(map)? })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(r) = &self.result {
            pairs.push(("result", serde_json::json!(r)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `verification.correctness` — correctness-check outcome for generated
/// code.
///
/// Fields: `result` (required, one of `passed`, `failed`, `inconclusive`),
/// plus the optional byte-span pair. No producer path yet (ESC-3); fields are
/// validated only when present.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VerificationCorrectnessPayload {
    pub result: Option<String>,
    pub span: Option<SpanField>,
}

impl VerificationCorrectnessPayload {
    pub const KIND: EvidenceKind = EvidenceKind::VerificationCorrectness;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            const RESULTS: &[&str] = &["passed", "failed", "inconclusive"];
            let result = req_string_field(map, "result")?;
            enum_field(&result, "result", RESULTS)?;
            Ok(Self { result: Some(result), span: parse_span(map)? })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(r) = &self.result {
            pairs.push(("result", serde_json::json!(r)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

/// §9.1 `environment.capability` — a capability or property of the target
/// environment observed during generation.
///
/// Fields: `capability` (optional non-empty string), `available` (optional
/// boolean), `output_digest` (optional non-empty `sha256:…` string), plus the
/// optional byte-span pair.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EnvironmentCapabilityPayload {
    pub capability: Option<String>,
    pub available: Option<bool>,
    pub output_digest: Option<String>,
    pub span: Option<SpanField>,
}

impl EnvironmentCapabilityPayload {
    pub const KIND: EvidenceKind = EvidenceKind::EnvironmentCapability;

    pub fn parse(map: &BTreeMap<String, serde_json::Value>) -> Result<Self, PayloadViolation> {
        let inner = |map: &BTreeMap<String, serde_json::Value>| -> Result<Self, String> {
            let available = match map.get("available") {
                None | Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::Bool(b)) => Some(*b),
                Some(v) => return Err(format!("field available must be a boolean, got {v}")),
            };
            let output_digest = match opt_string_field(map, "output_digest")? {
                Some(d) if !d.starts_with("sha256:") => {
                    return Err(format!("output_digest must be a sha256:… digest, got {d:?}"));
                }
                other => other,
            };
            Ok(Self {
                capability: opt_string_field(map, "capability")?,
                available,
                output_digest,
                span: parse_span(map)?,
            })
        };
        inner(map).map_err(|message| PayloadViolation { kind: Self::KIND, message })
    }

    pub fn to_payload(&self) -> BTreeMap<String, serde_json::Value> {
        let mut pairs: Vec<(&'static str, serde_json::Value)> = Vec::new();
        if let Some(c) = &self.capability {
            pairs.push(("capability", serde_json::json!(c)));
        }
        if let Some(a) = self.available {
            pairs.push(("available", serde_json::json!(a)));
        }
        if let Some(d) = &self.output_digest {
            pairs.push(("output_digest", serde_json::json!(d)));
        }
        span_to_fields(self.span, &mut pairs);
        collect(pairs)
    }

    pub fn span(&self) -> Option<SpanField> {
        self.span
    }
}

// ---------------------------------------------------------------------------
// Kind-dispatched validation used by `validate` (§8.2).
// ---------------------------------------------------------------------------

/// Parse the payload of an evidence record against its declared kind's typed
/// schema and return the schema's optional span for bounds checking. Every
/// §9.1 kind is recognised.
pub fn parse_payload(
    kind: EvidenceKind,
    map: &BTreeMap<String, serde_json::Value>,
) -> Result<Option<SpanField>, PayloadViolation> {
    macro_rules! try_kind {
        ($k:expr, $t:ty) => {
            if kind == $k {
                return <$t>::parse(map).map(|schema| schema.span());
            }
        };
    }
    try_kind!(EvidenceKind::LoweringDecision, LoweringDecisionPayload);
    try_kind!(EvidenceKind::DependencyResolution, DependencyResolutionPayload);
    try_kind!(EvidenceKind::RuntimeInvocation, RuntimeInvocationPayload);
    try_kind!(EvidenceKind::RuntimeLatency, RuntimeLatencyPayload);
    try_kind!(EvidenceKind::RuntimeMemory, RuntimeMemoryPayload);
    try_kind!(EvidenceKind::RuntimeRedundancy, RuntimeRedundancyPayload);
    try_kind!(EvidenceKind::RuntimeExposure, RuntimeExposurePayload);
    try_kind!(EvidenceKind::RuntimeContention, RuntimeContentionPayload);
    try_kind!(EvidenceKind::CaprichioApplication, CaprichioApplicationPayload);
    try_kind!(EvidenceKind::VerificationEquivalence, VerificationEquivalencePayload);
    try_kind!(EvidenceKind::VerificationCorrectness, VerificationCorrectnessPayload);
    try_kind!(EvidenceKind::EnvironmentCapability, EnvironmentCapabilityPayload);
    unreachable!("all §9.1 evidence kinds are recognised")
}

/// Validate every evidence payload in an artefact against its kind's typed
/// schema (§8.2). Payload spans are additionally bounds-checked against the
/// exact source snapshot length. Returns one violation per non-conforming
/// payload.
pub fn validate_payloads(
    evidence: &[crate::evidence::Evidence],
    source_len: usize,
) -> Vec<PayloadViolation> {
    let mut violations = Vec::new();
    for ev in evidence {
        match parse_payload(ev.kind, &ev.payload) {
            Ok(Some(span)) => {
                if span.span_end_byte as usize > source_len {
                    violations.push(PayloadViolation {
                        kind: ev.kind,
                        message: format!(
                            "evidence {} span {}..{} out of source bounds ({} bytes)",
                            ev.id, span.span_start_byte, span.span_end_byte, source_len
                        ),
                    });
                }
            }
            Ok(None) => {}
            Err(violation) => violations.push(PayloadViolation {
                message: format!("evidence {} payload: {}", ev.id, violation.message),
                kind: violation.kind,
            }),
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(pairs: &[(&str, serde_json::Value)]) -> BTreeMap<String, serde_json::Value> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    #[test]
    fn golden_fixture_payloads_conform() {
        let fixture = include_str!("../../../fixtures/escene/Doom-Arachnid.escene");
        let artefact: serde_json::Value = serde_json::from_str(fixture).expect("fixture is JSON");
        for ev in artefact["evidence"].as_array().unwrap() {
            let kind: EvidenceKind = serde_json::from_value(ev["kind"].clone()).unwrap();
            let payload_map = map(
                &ev["payload"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.clone()))
                    .collect::<Vec<_>>(),
            );
            parse_payload(kind, &payload_map)
                .unwrap_or_else(|e| panic!("fixture evidence {} violates its schema: {e}", ev["id"]));
        }
    }

    #[test]
    fn lowering_decision_roundtrip() {
        let p = LoweringDecisionPayload {
            decision: Some("native".into()),
            pass: Some("lower-constructs".into()),
            implementation_ref: Some("impl-0001".into()),
            span: Some(SpanField { span_start_byte: 0, span_end_byte: 17 }),
        };
        let m = p.to_payload();
        assert_eq!(LoweringDecisionPayload::parse(&m).unwrap(), p);
        assert_eq!(m["span_start_byte"], json!(0));
        assert_eq!(m["span_end_byte"], json!(17));
    }

    #[test]
    fn lowering_decision_rejects_unknown_decision() {
        let m = map(&[
            ("decision", json!("vibes")),
            ("span_start_byte", json!(0)),
            ("span_end_byte", json!(1)),
        ]);
        let err = LoweringDecisionPayload::parse(&m).unwrap_err();
        assert!(err.message.contains("decision"));
    }

    #[test]
    fn span_start_must_not_exceed_end() {
        let m = map(&[
            ("decision", json!("native")),
            ("span_start_byte", json!(10)),
            ("span_end_byte", json!(4)),
        ]);
        assert!(LoweringDecisionPayload::parse(&m).is_err());
    }

    #[test]
    fn latency_rejects_zero_budget_but_accepts_absence() {
        let with_zero = map(&[("observed_ns", json!(100)), ("budget_ns", json!(0))]);
        assert!(RuntimeLatencyPayload::parse(&with_zero).is_err());
        let without = map(&[("observed_ns", json!(100))]);
        assert!(RuntimeLatencyPayload::parse(&without).is_ok());
        let with_budget = map(&[("observed_ns", json!(100)), ("budget_ns", json!(200))]);
        assert!(RuntimeLatencyPayload::parse(&with_budget).is_ok());
    }

    #[test]
    fn latency_rejects_negative_and_float() {
        for bad in [json!(-1), json!(1.5), json!("soon")] {
            let m = map(&[("observed_ns", bad.clone())]);
            let err = RuntimeLatencyPayload::parse(&m).unwrap_err();
            assert!(err.message.contains("observed_ns"), "got {err:?} for {bad}");
        }
    }

    #[test]
    fn invocation_requires_positive_count_and_window() {
        let zero = map(&[("invocation_count", json!(0)), ("window_ns", json!(10))]);
        assert!(RuntimeInvocationPayload::parse(&zero).is_err());
        let zero_window = map(&[("invocation_count", json!(3)), ("window_ns", json!(0))]);
        assert!(RuntimeInvocationPayload::parse(&zero_window).is_err());
        let missing = map(&[("invocation_count", json!(3))]);
        assert!(RuntimeInvocationPayload::parse(&missing).is_err());
    }

    #[test]
    fn memory_schema_matches_directive_example() {
        // §9.2 resource-sensitivity example payload.
        let m = map(&[
            ("resource", json!("memory")),
            ("metric", json!("peak_attributed_allocation")),
            ("observed_bytes", json!(50_331_648u64)),
            ("budget_bytes", json!(33_554_432u64)),
            ("attribution", json!("instrumented_allocator")),
            ("sample_count", json!(120)),
            ("baseline_available", json!(false)),
        ]);
        let p = RuntimeMemoryPayload::parse(&m).unwrap();
        assert_eq!(p.observed_bytes, Some(50_331_648));
        assert_eq!(p.budget_bytes, Some(33_554_432));
        // Unknown keys (attribution, …) are preserved in the source map and
        // simply not modelled by the typed struct.
        assert!(m.contains_key("attribution"));
    }

    #[test]
    fn caprichio_application_status_vocabulary() {
        let ok = map(&[
            ("caprichio_ref", json!("cap-0001")),
            ("status", json!("applied")),
            ("category", json!("computational_reuse")),
        ]);
        assert!(CaprichioApplicationPayload::parse(&ok).is_ok());
        for bad in ["fired", "Applied", ""] {
            let m = map(&[("caprichio_ref", json!("cap-0001")), ("status", json!(bad))]);
            assert!(
                CaprichioApplicationPayload::parse(&m).is_err(),
                "status {bad:?} must be rejected"
            );
        }
        let missing = map(&[("status", json!("applied"))]);
        assert!(CaprichioApplicationPayload::parse(&missing).is_err());
    }

    #[test]
    fn dependency_resolution_vocabulary() {
        let ok = map(&[("dependency", json!("wgpu")), ("status", json!("resolved"))]);
        assert!(DependencyResolutionPayload::parse(&ok).is_ok());
        let bad = map(&[("dependency", json!("wgpu")), ("status", json!("maybe"))]);
        assert!(DependencyResolutionPayload::parse(&bad).is_err());
        let empty = map(&[("dependency", json!("")), ("status", json!("resolved"))]);
        assert!(DependencyResolutionPayload::parse(&empty).is_err());
        // Scene-scoped: no span fields by schema.
        assert!(!ok.contains_key("span_start_byte"));
    }

    #[test]
    fn verification_and_environment_schemas() {
        let eq = map(&[("result", json!("equivalent"))]);
        assert!(VerificationEquivalencePayload::parse(&eq).is_ok());
        let bad_eq = map(&[("result", json!("fine"))]);
        assert!(VerificationEquivalencePayload::parse(&bad_eq).is_err());

        let ok = map(&[("result", json!("passed"))]);
        assert!(VerificationCorrectnessPayload::parse(&ok).is_ok());

        let env = map(&[("output_digest", json!("sha256:abc"))]);
        assert!(EnvironmentCapabilityPayload::parse(&env).is_ok());
        let bad_digest = map(&[("output_digest", json!("md5:abc"))]);
        assert!(EnvironmentCapabilityPayload::parse(&bad_digest).is_err());
        let avail = map(&[("capability", json!("simd")), ("available", json!(true))]);
        assert!(EnvironmentCapabilityPayload::parse(&avail).is_ok());
        let bad_avail = map(&[("capability", json!("simd")), ("available", json!("yes"))]);
        assert!(EnvironmentCapabilityPayload::parse(&bad_avail).is_err());
    }

    #[test]
    fn empty_payload_fails_for_kinds_with_required_core() {
        let empty = BTreeMap::new();
        assert!(LoweringDecisionPayload::parse(&empty).is_err());
        assert!(RuntimeMemoryPayload::parse(&empty).is_err());
        assert!(RuntimeLatencyPayload::parse(&empty).is_err());
        assert!(RuntimeInvocationPayload::parse(&empty).is_err());
        assert!(CaprichioApplicationPayload::parse(&empty).is_err());
        assert!(DependencyResolutionPayload::parse(&empty).is_err());
        // Kinds without a producer path yet validate only what is present.
        assert!(RuntimeExposurePayload::parse(&empty).is_ok());
        assert!(RuntimeContentionPayload::parse(&empty).is_ok());
        assert!(RuntimeRedundancyPayload::parse(&empty).is_ok());
    }

    #[test]
    fn contention_and_redundancy_bounds() {
        let one_thread = map(&[("thread_count", json!(1))]);
        assert!(RuntimeContentionPayload::parse(&one_thread).is_err());
        let two = map(&[("thread_count", json!(2)), ("resource", json!("gpu_queue"))]);
        assert!(RuntimeContentionPayload::parse(&two).is_ok());
        let zero_dup = map(&[("duplicate_count", json!(0))]);
        assert!(RuntimeRedundancyPayload::parse(&zero_dup).is_err());
        let ok_dup = map(&[("duplicate_count", json!(4))]);
        assert!(RuntimeRedundancyPayload::parse(&ok_dup).is_ok());
    }

    #[test]
    fn validate_payloads_bounds_against_source() {
        let ev = crate::evidence::Evidence {
            id: "ev-1".into(),
            producer: "test".into(),
            origin: crate::evidence::Origin::Profiler,
            certainty: crate::evidence::Certainty::Measured,
            kind: EvidenceKind::RuntimeMemory,
            payload: map(&[
                ("resource", json!("memory")),
                ("observed_bytes", json!(10u64)),
                ("span_start_byte", json!(0)),
                ("span_end_byte", json!(999)),
            ]),
            window_start_ns: None,
            window_duration_ns: None,
            sample_count: None,
            parent_refs: vec![],
        };
        let violations = validate_payloads(std::slice::from_ref(&ev), 100);
        assert_eq!(violations.len(), 1);
        assert!(violations[0].message.contains("out of source bounds"));
        assert!(validate_payloads(std::slice::from_ref(&ev), 1000).is_empty());
    }

    #[test]
    fn every_kind_is_recognised() {
        // §9.1 enumerates exactly 12 kinds; all must parse without panic.
        let kinds = [
            EvidenceKind::LoweringDecision,
            EvidenceKind::DependencyResolution,
            EvidenceKind::RuntimeInvocation,
            EvidenceKind::RuntimeLatency,
            EvidenceKind::RuntimeMemory,
            EvidenceKind::RuntimeRedundancy,
            EvidenceKind::RuntimeExposure,
            EvidenceKind::RuntimeContention,
            EvidenceKind::CaprichioApplication,
            EvidenceKind::VerificationEquivalence,
            EvidenceKind::VerificationCorrectness,
            EvidenceKind::EnvironmentCapability,
        ];
        assert_eq!(kinds.len(), 12);
        for kind in kinds {
            // An empty map may or may not conform, but parsing must be total.
            let _ = parse_payload(kind, &BTreeMap::new());
        }
    }
}
