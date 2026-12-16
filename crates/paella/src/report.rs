//! The build report: one machine-readable record per invocation, whatever
//! the outcome (PAELLA-001 §7). Schema: `schemas/build-report-1.schema.json`.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

pub const SCHEMA_VERSION: u32 = 1;

/// Stable exit classes. 0 is reserved for the requested output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExitClass {
    Config,
    Toolchain,
    Env,
    Frontend,
    Asset,
    Compile,
    Link,
    Exec,
    Stage,
    Gp4,
    Pkg,
    Verify,
    Publish,
    Timeout,
    Cancel,
    Internal,
}

impl ExitClass {
    pub fn code(self) -> i32 {
        match self {
            Self::Config => 2,
            Self::Toolchain => 10,
            Self::Env => 11,
            Self::Frontend => 20,
            Self::Asset => 21,
            Self::Compile => 30,
            Self::Link => 31,
            Self::Exec => 32,
            Self::Stage => 40,
            Self::Gp4 => 41,
            Self::Pkg => 42,
            Self::Verify => 43,
            Self::Publish => 44,
            Self::Timeout => 50,
            Self::Cancel => 51,
            Self::Internal => 70,
        }
    }

    pub fn family(self) -> &'static str {
        match self {
            Self::Config => "PAELLA-CONFIG",
            Self::Toolchain => "PAELLA-TOOLCHAIN",
            Self::Env => "PAELLA-ENV",
            Self::Frontend => "PAELLA-FRONTEND",
            Self::Asset => "PAELLA-ASSET",
            Self::Compile => "PAELLA-COMPILE",
            Self::Link => "PAELLA-LINK",
            Self::Exec => "PAELLA-EXEC",
            Self::Stage => "PAELLA-STAGE",
            Self::Gp4 => "PAELLA-GP4",
            Self::Pkg => "PAELLA-PKG",
            Self::Verify => "PAELLA-VERIFY",
            Self::Publish => "PAELLA-PUBLISH",
            Self::Timeout => "PAELLA-TIMEOUT",
            Self::Cancel => "PAELLA-CANCEL",
            Self::Internal => "PAELLA-INTERNAL",
        }
    }
}

/// The stages of PAELLA-001 §6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StageId {
    S00,
    S01,
    S02,
    S03,
    S04,
    S05,
    S06,
    S07,
    S08,
    S09,
    S10,
    S11,
    S12,
}

impl StageId {
    pub const ALL: [StageId; 13] = [
        Self::S00,
        Self::S01,
        Self::S02,
        Self::S03,
        Self::S04,
        Self::S05,
        Self::S06,
        Self::S07,
        Self::S08,
        Self::S09,
        Self::S10,
        Self::S11,
        Self::S12,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::S00 => "request",
            Self::S01 => "preflight",
            Self::S02 => "admission",
            Self::S03 => "lowering-and-assets",
            Self::S04 => "native-compilation",
            Self::S05 => "native-linking",
            Self::S06 => "executable-conversion",
            Self::S07 => "package-staging",
            Self::S08 => "gp4-generation",
            Self::S09 => "pkg-generation",
            Self::S10 => "independent-verification",
            Self::S11 => "promotion",
            Self::S12 => "console-qualification",
        }
    }

    /// The exit class a failure inside this stage gets when the failure has
    /// no more specific class.
    pub fn default_class(self) -> ExitClass {
        match self {
            Self::S00 => ExitClass::Config,
            Self::S01 => ExitClass::Toolchain,
            Self::S02 => ExitClass::Frontend,
            Self::S03 => ExitClass::Asset,
            Self::S04 => ExitClass::Compile,
            Self::S05 => ExitClass::Link,
            Self::S06 => ExitClass::Exec,
            Self::S07 => ExitClass::Stage,
            Self::S08 => ExitClass::Gp4,
            Self::S09 => ExitClass::Pkg,
            Self::S10 => ExitClass::Verify,
            Self::S11 => ExitClass::Publish,
            Self::S12 => ExitClass::Internal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StageOutcome {
    Passed,
    Failed,
    NotRun,
    /// The requested format does not include this stage (for example S04–S10
    /// for `--format bundle`, and S12, which is a separate command).
    NotRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Outcome {
    /// A verified `.pkg` was published (S00–S11 passed).
    PackageReady,
    /// A non-package output (host executable or scene bundle) was published.
    OutputReady,
    /// `paella doctor` found every probe passing.
    DoctorPassed,
    BuildFailed,
    DoctorFailed,
    VerifyPassed,
    VerifyFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Confirmed,
    Likely,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceSpan {
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub family: String,
    pub stage: StageId,
    pub message: String,
    pub observed: Option<String>,
    pub expected: Option<String>,
    pub remediation: String,
    pub cause_confidence: Confidence,
    pub retryable_without_change: bool,
    /// The first causal obstruction is the root; others are independent
    /// blockers found by the same stage, never cascades of the root.
    pub root_cause: bool,
    pub capability: Option<String>,
    pub source: Option<SourceSpan>,
    pub evidence: Vec<String>,
}

impl Diagnostic {
    pub fn new(class: ExitClass, stage: StageId, n: u32, message: impl Into<String>) -> Self {
        Diagnostic {
            code: format!("{}-{n:03}", class.family()),
            family: class.family().to_string(),
            stage,
            message: message.into(),
            observed: None,
            expected: None,
            remediation: String::new(),
            cause_confidence: Confidence::Confirmed,
            retryable_without_change: false,
            root_cause: true,
            capability: None,
            source: None,
            evidence: Vec::new(),
        }
    }
    pub fn observed(mut self, s: impl Into<String>) -> Self {
        self.observed = Some(s.into());
        self
    }
    pub fn expected(mut self, s: impl Into<String>) -> Self {
        self.expected = Some(s.into());
        self
    }
    pub fn fix(mut self, s: impl Into<String>) -> Self {
        self.remediation = s.into();
        self
    }
    pub fn confidence(mut self, c: Confidence) -> Self {
        self.cause_confidence = c;
        self
    }
    pub fn retryable(mut self) -> Self {
        self.retryable_without_change = true;
        self
    }
    pub fn capability(mut self, c: impl Into<String>) -> Self {
        self.capability = Some(c.into());
        self
    }
    pub fn span(mut self, s: SourceSpan) -> Self {
        self.source = Some(s);
        self
    }
    pub fn evidence(mut self, e: impl Into<String>) -> Self {
        self.evidence.push(e.into());
        self
    }
}

/// One subprocess, recorded with sanitized arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandRecord {
    pub argv: Vec<String>,
    pub cwd: String,
    pub env: Vec<String>,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub duration_ms: u64,
    pub stdout_log: Option<String>,
    pub stderr_log: Option<String>,
    pub stderr_excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub kind: String,
    pub detail: String,
    pub path: Option<String>,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageRecord {
    pub id: StageId,
    pub name: String,
    pub outcome: StageOutcome,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub duration_ms: Option<u64>,
    pub deadline_s: Option<u64>,
    pub commands: Vec<CommandRecord>,
    pub evidence: Vec<Evidence>,
}

impl StageRecord {
    pub fn pending(id: StageId) -> Self {
        StageRecord {
            id,
            name: id.name().to_string(),
            outcome: StageOutcome::NotRun,
            started_at: None,
            finished_at: None,
            duration_ms: None,
            deadline_s: None,
            commands: Vec::new(),
            evidence: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackageInfo {
    pub path: String,
    pub filename: String,
    pub size: u64,
    pub sha256: String,
    pub content_id: String,
    pub title_id: String,
    pub version: String,
    /// How the application runs inside the package. Interpreter-backed
    /// packages say so.
    pub runtime: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HardwareQualification {
    /// NOT_RUN, BLOCKED, INSTALL_FAILED, LAUNCH_FAILED, RUNTIME_FAILED or
    /// PASSED. A host build never sets anything but NOT_RUN.
    pub status: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resources {
    pub peak_rss_self_kib: u64,
    pub peak_rss_children_kib: u64,
    pub output_bytes: u64,
    pub scratch_bytes: u64,
    pub limits: Vec<String>,
    pub exceeded: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub schema_version: u32,
    pub tool: String,
    pub tool_version: String,
    pub command: String,
    pub build_id: String,
    pub argv: Vec<String>,
    pub cwd: String,
    pub target: Option<String>,
    pub format: Option<String>,
    pub profile: Option<String>,
    pub outcome: Outcome,
    pub exit_code: i32,
    pub failed_stage: Option<StageId>,
    pub last_completed_stage: Option<StageId>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub duration_ms: Option<u64>,
    pub host: serde_json::Value,
    pub manifest: Option<serde_json::Value>,
    pub inputs: Vec<Evidence>,
    pub toolchain: Option<serde_json::Value>,
    pub stages: Vec<StageRecord>,
    pub diagnostics: Vec<Diagnostic>,
    pub package: Option<PackageInfo>,
    pub outputs: Vec<Evidence>,
    /// NOT_RUN, PASSED or FAILED.
    pub package_validation: String,
    pub hardware_qualification: HardwareQualification,
    pub resources: Resources,
    /// Where this report and its logs live, if anywhere was writable.
    pub report_dir: Option<String>,
    pub limitations: Vec<String>,
}

impl Report {
    pub fn new(command: &str, build_id: String) -> Self {
        Report {
            schema_version: SCHEMA_VERSION,
            tool: "paella".into(),
            tool_version: env!("CARGO_PKG_VERSION").into(),
            command: command.into(),
            build_id,
            argv: std::env::args().map(|a| redact_arg(&a)).collect(),
            cwd: std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default(),
            target: None,
            format: None,
            profile: None,
            outcome: Outcome::BuildFailed,
            exit_code: ExitClass::Internal.code(),
            failed_stage: None,
            last_completed_stage: None,
            started_at: crate::util::now(),
            finished_at: None,
            duration_ms: None,
            host: host_info(),
            manifest: None,
            inputs: Vec::new(),
            toolchain: None,
            stages: StageId::ALL.iter().map(|s| StageRecord::pending(*s)).collect(),
            diagnostics: Vec::new(),
            package: None,
            outputs: Vec::new(),
            package_validation: "NOT_RUN".into(),
            hardware_qualification: HardwareQualification {
                status: "NOT_RUN".into(),
                reason: "Console qualification (S12) is a separate, opt-in command on an authorised console; a host build never runs it.".into(),
            },
            resources: Resources {
                peak_rss_self_kib: 0,
                peak_rss_children_kib: 0,
                output_bytes: 0,
                scratch_bytes: 0,
                limits: Vec::new(),
                exceeded: Vec::new(),
            },
            report_dir: None,
            limitations: Vec::new(),
        }
    }

    pub fn stage_ref(&self, id: StageId) -> &StageRecord {
        self.stages
            .iter()
            .find(|s| s.id == id)
            .expect("every stage is pre-filled")
    }

    pub fn stage(&mut self, id: StageId) -> &mut StageRecord {
        let i = self
            .stages
            .iter()
            .position(|s| s.id == id)
            .expect("all stages present");
        &mut self.stages[i]
    }

    /// Enforce the invariants every report must satisfy before it is
    /// written: 0 only for the requested output, PACKAGE_READY only after
    /// validation, and downstream stages NOT_RUN after a failure.
    pub fn check_invariants(&self) -> Result<(), String> {
        let success = matches!(
            self.outcome,
            Outcome::PackageReady
                | Outcome::OutputReady
                | Outcome::DoctorPassed
                | Outcome::VerifyPassed
        );
        if success != (self.exit_code == 0) {
            return Err(format!(
                "outcome {:?} with exit code {}",
                self.outcome, self.exit_code
            ));
        }
        if self.outcome == Outcome::PackageReady {
            if self.package_validation != "PASSED" {
                return Err("PACKAGE_READY without PASSED package validation".into());
            }
            if self.package.is_none() {
                return Err("PACKAGE_READY without a package record".into());
            }
            for s in &self.stages {
                if s.id <= StageId::S11 && s.outcome != StageOutcome::Passed {
                    return Err(format!("PACKAGE_READY with {:?} {:?}", s.id, s.outcome));
                }
            }
        }
        if !success && self.command == "build" {
            let failed = self
                .failed_stage
                .ok_or("failed build without failed_stage")?;
            if !self.diagnostics.iter().any(|d| d.root_cause) {
                return Err("failed build without a root-cause diagnostic".into());
            }
            for s in &self.stages {
                if s.id > failed
                    && s.id != StageId::S12
                    && !matches!(s.outcome, StageOutcome::NotRun | StageOutcome::NotRequested)
                {
                    return Err(format!(
                        "{:?} is {:?} after the failed stage {:?}",
                        s.id, s.outcome, failed
                    ));
                }
            }
            if self.package.is_some() {
                return Err("failed build carries a package record".into());
            }
        }
        if self.hardware_qualification.status != "NOT_RUN" && self.command == "build" {
            return Err("a host build may not claim a hardware qualification".into());
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("report serializes") + "\n"
    }

    /// The human-readable summary (`build-report.txt`, `paella explain`).
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "Paella {} report {}", self.command, self.build_id);
        let _ = writeln!(
            s,
            "  outcome:  {:?} (exit {})",
            self.outcome, self.exit_code
        );
        if let (Some(t), Some(f)) = (&self.target, &self.format) {
            let _ = writeln!(
                s,
                "  request:  target={t} format={f} profile={}",
                self.profile.as_deref().unwrap_or("-")
            );
        }
        if let Some(f) = self.failed_stage {
            let _ = writeln!(
                s,
                "  failed:   {:?} {} (last completed: {})",
                f,
                f.name(),
                self.last_completed_stage
                    .map_or("none".to_string(), |l| format!("{l:?} {}", l.name()))
            );
        }
        if let Some(p) = &self.package {
            let _ = writeln!(s, "  package:  {}", p.path);
            let _ = writeln!(s, "            {} bytes, sha256 {}", p.size, p.sha256);
            let _ = writeln!(
                s,
                "            content {} title {} version {}",
                p.content_id, p.title_id, p.version
            );
            let _ = writeln!(s, "            runtime {}", p.runtime);
        }
        let _ = writeln!(s, "  package validation:     {}", self.package_validation);
        let _ = writeln!(
            s,
            "  hardware qualification: {} ({})",
            self.hardware_qualification.status, self.hardware_qualification.reason
        );
        let _ = writeln!(s, "\nStages:");
        for st in &self.stages {
            let _ = writeln!(
                s,
                "  {:?} {:<26} {:<14} {}",
                st.id,
                st.name,
                format!("{:?}", st.outcome),
                st.duration_ms
                    .map(|d| format!("{d} ms"))
                    .unwrap_or_default()
            );
        }
        if !self.diagnostics.is_empty() {
            let _ = writeln!(s, "\nDiagnostics:");
            for d in &self.diagnostics {
                let _ = writeln!(
                    s,
                    "  [{}] {} ({:?}{})",
                    d.code,
                    d.message,
                    d.stage,
                    if d.root_cause {
                        ", root cause"
                    } else {
                        ", independent blocker"
                    }
                );
                if let Some(src) = &d.source {
                    let _ = writeln!(s, "      at {}:{}:{}", src.path, src.line, src.column);
                }
                if let Some(c) = &d.capability {
                    let _ = writeln!(s, "      capability: {c}");
                }
                if let Some(o) = &d.observed {
                    let _ = writeln!(s, "      observed: {o}");
                }
                if let Some(e) = &d.expected {
                    let _ = writeln!(s, "      expected: {e}");
                }
                let _ = writeln!(s, "      fix: {}", d.remediation);
                let _ = writeln!(
                    s,
                    "      confidence: {:?}; retry without change: {}",
                    d.cause_confidence, d.retryable_without_change
                );
            }
        }
        if !self.limitations.is_empty() {
            let _ = writeln!(s, "\nLimitations:");
            for l in &self.limitations {
                let _ = writeln!(s, "  - {l}");
            }
        }
        if let Some(d) = &self.report_dir {
            let _ = writeln!(s, "\nReport directory: {d}");
        }
        s
    }
}

fn host_info() -> serde_json::Value {
    let uname = |flag: &str| {
        std::process::Command::new("/usr/bin/uname")
            .arg(flag)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    serde_json::json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "kernel": uname("-r"),
        "cpus": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
    })
}

const SECRET_WORDS: [&str; 6] = [
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "API_KEY",
    "CREDENTIAL",
];

/// Replace anything that looks like a credential with `<redacted>`.
pub fn redact_arg(a: &str) -> String {
    if let Some((k, _)) = a.split_once('=') {
        let up = k.to_ascii_uppercase();
        if SECRET_WORDS.iter().any(|w| up.contains(w)) {
            return format!("{k}=<redacted>");
        }
    }
    if a.contains("://") && a.contains('@') {
        // user:pass@host in a URL
        if let Some((scheme, rest)) = a.split_once("://") {
            if let Some((_, host)) = rest.split_once('@') {
                return format!("{scheme}://<redacted>@{host}");
            }
        }
    }
    a.to_string()
}

/// Redact secrets that a tool may have echoed into its stderr.
pub fn redact_text(t: &str) -> String {
    t.lines()
        .map(|l| {
            let up = l.to_ascii_uppercase();
            if SECRET_WORDS.iter().any(|w| up.contains(w)) && (l.contains('=') || l.contains(':')) {
                "<line redacted: possible credential>".to_string()
            } else if l.contains("PRIVATE KEY-----") {
                "<line redacted: private key material>".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_classes_are_stable() {
        let all = [
            (ExitClass::Config, 2),
            (ExitClass::Toolchain, 10),
            (ExitClass::Env, 11),
            (ExitClass::Frontend, 20),
            (ExitClass::Asset, 21),
            (ExitClass::Compile, 30),
            (ExitClass::Link, 31),
            (ExitClass::Exec, 32),
            (ExitClass::Stage, 40),
            (ExitClass::Gp4, 41),
            (ExitClass::Pkg, 42),
            (ExitClass::Verify, 43),
            (ExitClass::Publish, 44),
            (ExitClass::Timeout, 50),
            (ExitClass::Cancel, 51),
            (ExitClass::Internal, 70),
        ];
        for (c, n) in all {
            assert_eq!(c.code(), n);
            assert!(c.family().starts_with("PAELLA-"));
        }
    }

    #[test]
    fn package_ready_requires_validation() {
        let mut r = Report::new("build", "t".into());
        r.outcome = Outcome::PackageReady;
        r.exit_code = 0;
        assert!(r.check_invariants().is_err());
    }

    #[test]
    fn redaction() {
        assert_eq!(redact_arg("API_TOKEN=abc"), "API_TOKEN=<redacted>");
        assert_eq!(
            redact_arg("https://u:p@example.org/x"),
            "https://<redacted>@example.org/x"
        );
        assert_eq!(redact_arg("--out"), "--out");
        assert!(redact_text("password: hunter2").contains("redacted"));
    }
}
