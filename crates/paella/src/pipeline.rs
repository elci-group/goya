//! The build state machine (PAELLA-001 §6–§7): S00–S11 with one report per
//! invocation, private staging, atomic publication, and a segregated
//! failed-build directory.

use crate::exec::{self, Cmd};
use crate::manifest::{self, IdentityLock, SourceKind};
use crate::native::{self, Ctx, Failure, Identity, Payload, Trace};
use crate::report::{
    Confidence, Diagnostic, Evidence, ExitClass, Outcome, PackageInfo, Report, StageId,
    StageOutcome,
};
use crate::toolchain::{self, Check, Toolchain};
use crate::util::{self, sha256_bytes, sha256_file};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Pollo sources, embedded so a build never depends on where Paella was
/// compiled from. Their hashes go into the dependency lock.
pub const POLLO_SOURCES: &[(&str, &str)] = &[
    (
        "pollo/core/pollo.hpp",
        include_str!("../pollo/core/pollo.hpp"),
    ),
    (
        "pollo/core/bundle.cpp",
        include_str!("../pollo/core/bundle.cpp"),
    ),
    (
        "pollo/core/compose.cpp",
        include_str!("../pollo/core/compose.cpp"),
    ),
    (
        "pollo/core/runtime.cpp",
        include_str!("../pollo/core/runtime.cpp"),
    ),
    (
        "pollo/core/sha256.cpp",
        include_str!("../pollo/core/sha256.cpp"),
    ),
    (
        "pollo/platform/ps4_main.cpp",
        include_str!("../pollo/platform/ps4_main.cpp"),
    ),
    (
        "pollo/host/host_main.cpp",
        include_str!("../pollo/host/host_main.cpp"),
    ),
];

pub const PROBE_SOURCE: &str = include_str!("../pollo/probe/probe.c");
pub const PROBE_ICON: &[u8] = include_bytes!("../fixtures/minimal-scene/icon0.png");

#[derive(Debug, Clone)]
pub struct Request {
    pub app: PathBuf,
    pub target: String,
    pub format: String,
    pub profile: String,
    pub out: PathBuf,
    pub toolchain_profile: Option<PathBuf>,
    pub stage_timeout: Duration,
    pub total_timeout: Duration,
    pub jobs: usize,
    pub migrate_identity: bool,
    pub min_disk: u64,
    pub min_memory: u64,
    pub keep_failed: usize,
    /// Fault injection for Paella's own tests: tool name (create-fself,
    /// create-gp4, PkgTool.Core, readoelf, ld.lld, clang, clang++) and the
    /// program that replaces it after S01 admitted the real toolchain. The
    /// CLI never sets this. Each double is recorded as S01 evidence, and a
    /// build with doubles can never report success (see `finish`).
    #[doc(hidden)]
    pub tool_doubles: Vec<(String, PathBuf)>,
}

struct Run {
    report: Report,
    /// Fault-injection doubles are active: S11 refuses to publish.
    doubles: bool,
    /// The output root once S00 accepted it; reports go nowhere else.
    out_root: Option<PathBuf>,
    started: Instant,
    total_deadline: Instant,
    stage_timeout: Duration,
    staging: Option<PathBuf>,
}

impl Run {
    fn deadline(&self) -> Instant {
        (Instant::now() + self.stage_timeout).min(self.total_deadline)
    }

    /// Run one stage, recording timing, commands and evidence. Cancellation
    /// is checked on both sides of the stage.
    fn stage<T>(
        &mut self,
        id: StageId,
        f: impl FnOnce(&mut Self, &mut Trace) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let t0 = Instant::now();
        {
            let s = self.report.stage(id);
            s.started_at = Some(util::now());
            s.deadline_s = Some(self.stage_timeout.as_secs());
        }
        let mut trace = Trace::default();
        let result = if exec::cancelled() {
            Err(cancel_failure(id))
        } else if Instant::now() >= self.total_deadline {
            Err(Failure::one(
                ExitClass::Timeout,
                Diagnostic::new(
                    ExitClass::Timeout,
                    id,
                    2,
                    "total build deadline exceeded before the stage started",
                )
                .fix("Raise --timeout."),
            ))
        } else {
            f(self, &mut trace)
        };
        let result = match result {
            Ok(v) if exec::cancelled() => {
                let _ = v;
                Err(cancel_failure(id))
            }
            other => other,
        };
        let s = self.report.stage(id);
        s.finished_at = Some(util::now());
        s.duration_ms = Some(t0.elapsed().as_millis() as u64);
        s.commands.extend(trace.commands);
        s.evidence.extend(trace.evidence);
        match result {
            Ok(v) => {
                s.outcome = StageOutcome::Passed;
                self.report.last_completed_stage = Some(id);
                Ok(v)
            }
            Err(f) => {
                s.outcome = StageOutcome::Failed;
                Err(f)
            }
        }
    }

    fn not_requested(&mut self, ids: &[StageId]) {
        for id in ids {
            self.report.stage(*id).outcome = StageOutcome::NotRequested;
        }
    }
}

fn cancel_failure(id: StageId) -> Failure {
    Failure::one(
        ExitClass::Cancel,
        Diagnostic::new(ExitClass::Cancel, id, 1, "build cancelled")
            .observed("SIGINT or SIGTERM received")
            .fix("Re-run the build when ready; nothing was published.")
            .retryable(),
    )
}

fn config(
    n: u32,
    msg: impl Into<String>,
    observed: impl Into<String>,
    expected: impl Into<String>,
    fix: impl Into<String>,
) -> Failure {
    Failure::one(
        ExitClass::Config,
        Diagnostic::new(ExitClass::Config, StageId::S00, n, msg)
            .observed(observed)
            .expected(expected)
            .fix(fix),
    )
}

/// Refuse output roots that are ambiguous or dangerous to write under.
fn check_out_root(out: &Path, app_dir: Option<&Path>) -> Result<PathBuf, Failure> {
    if out.as_os_str().is_empty() {
        return Err(config(
            10,
            "empty output path",
            "\"\"",
            "a directory path",
            "Pass --out <dir>.",
        ));
    }
    if let Ok(meta) = fs::symlink_metadata(out) {
        if meta.file_type().is_symlink() {
            return Err(config(
                11,
                "output root is a symlink",
                out.display().to_string(),
                "a real directory",
                "Pass the link's target directly.",
            ));
        }
        if !meta.is_dir() {
            return Err(config(
                12,
                "output root is not a directory",
                out.display().to_string(),
                "a directory",
                "Choose another --out.",
            ));
        }
    }
    fs::create_dir_all(out).map_err(|e| {
        Failure::one(
            ExitClass::Config,
            Diagnostic::new(
                ExitClass::Config,
                StageId::S00,
                13,
                "output root is not writable",
            )
            .observed(format!("{}: {e}", out.display()))
            .expected("a writable directory")
            .fix("Choose a writable --out directory or fix its permissions."),
        )
    })?;
    let abs = out.canonicalize().map_err(|e| {
        config(
            14,
            "output root",
            format!("{}: {e}", out.display()),
            "a resolvable path",
            "Check the path.",
        )
    })?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| h.canonicalize().ok());
    if abs == Path::new("/") || Some(&abs) == home.as_ref() || app_dir.is_some_and(|a| a == abs) {
        return Err(config(
            15,
            "output root would mix build output with other files",
            abs.display().to_string(),
            "a dedicated directory (not /, $HOME or the app directory)",
            "Pass e.g. --out ./dist.",
        ));
    }
    let probe = abs.join(format!(".paella-write-probe-{}", util::new_build_id()));
    fs::write(&probe, b"x")
        .and_then(|_| fs::remove_file(&probe))
        .map_err(|e| {
            Failure::one(
                ExitClass::Config,
                Diagnostic::new(
                    ExitClass::Config,
                    StageId::S00,
                    16,
                    "output root is not writable",
                )
                .observed(format!("{}: {e}", abs.display()))
                .expected("a writable directory")
                .fix("Choose a writable --out directory or fix its permissions."),
            )
        })?;
    Ok(abs)
}

/// Build. Returns the final report; the caller prints it and exits with
/// `report.exit_code`.
pub fn build(req: &Request) -> Report {
    let build_id = util::new_build_id();
    let mut run = Run {
        report: Report::new("build", build_id.clone()),
        started: Instant::now(),
        total_deadline: Instant::now() + req.total_timeout,
        stage_timeout: req.stage_timeout,
        staging: None,
        doubles: !req.tool_doubles.is_empty(),
        out_root: None,
    };
    run.report.target = Some(req.target.clone());
    run.report.format = Some(req.format.clone());
    run.report.profile = Some(req.profile.clone());
    run.report.resources.limits = vec![
        format!("stage deadline {} s", req.stage_timeout.as_secs()),
        format!("total deadline {} s", req.total_timeout.as_secs()),
        format!("parallel jobs {}", req.jobs),
        format!("minimum free disk {} MiB", req.min_disk >> 20),
        format!("minimum available memory {} MiB", req.min_memory >> 20),
    ];
    let result = drive(&mut run, req);
    finish(run, req, result)
}

struct Published {
    dir: PathBuf,
}

fn drive(run: &mut Run, req: &Request) -> Result<Published, Failure> {
    // ---------------------------------------------------------- S00
    let (loaded, out_root) = run.stage(StageId::S00, |run, trace| {
        // The output root first: every later refusal can then leave its
        // report there. A refused root receives nothing.
        let app_dir = req.app.canonicalize().ok().map(|a| if a.is_file() { a.parent().map(Path::to_path_buf).unwrap_or(a) } else { a });
        let out_root = check_out_root(&req.out, app_dir.as_deref())?;
        run.out_root = Some(out_root.clone());
        let fmt_ok = match (req.target.as_str(), req.format.as_str()) {
            ("ps4", "pkg") | ("host", "executable") | ("ps4" | "host", "bundle") => true,
            (_, "ppb") => return Err(config(1, "format `ppb` (PPB1) is not implemented by this Paella", "--format ppb",
                "pkg, executable or bundle",
                "PPB1 is the P0 kit's static bundle; the kit (Paella-Pollo-P0.zip) is not available to this build. Use --format bundle for the POLLO-SCENE/1 developer bundle.")),
            ("ps4", other) => return Err(config(2, format!("format `{other}` is not a PS4 package format"), other.to_string(),
                "pkg (the PS4 target's only deliverable), or bundle for a developer bundle",
                "Use --format pkg. An eboot.bin, ELF, GP4 or ZIP is not a package and is never delivered as one.")),
            ("host", other) => return Err(config(3, format!("format `{other}` is not available for the host target"), other.to_string(), "executable or bundle", "Use --format executable.")),
            (t, _) => return Err(config(4, format!("unknown target `{t}`"), t.to_string(), "ps4 or host", "Use --target ps4.")),
        };
        debug_assert!(fmt_ok);
        if !matches!(req.profile.as_str(), "debug" | "release") {
            return Err(config(5, "unknown build profile", req.profile.clone(), "debug or release", "Use --profile debug or --profile release."));
        }
        let loaded = manifest::load(&req.app).map_err(|e| config(6, "manifest unreadable or invalid", e, format!("a {} file", manifest::MANIFEST_SCHEMA), "Fix the manifest at the reported position."))?;
        let errs = manifest::validate(&loaded.manifest);
        if !errs.is_empty() {
            let mut ds = Vec::new();
            for (i, e) in errs.iter().enumerate() {
                let mut d = Diagnostic::new(ExitClass::Config, StageId::S00, 20 + i as u32, format!("manifest field `{}` is invalid", e.field))
                    .observed(e.observed.clone()).expected(e.expected.clone()).fix(format!("Correct `{}` in {}.", e.field, loaded.path.display()));
                d.root_cause = i == 0;
                ds.push(d);
            }
            return Err(Failure { class: ExitClass::Config, diagnostics: ds });
        }
        if req.target == "ps4" && loaded.manifest.target.ps4.is_none() {
            return Err(config(7, "manifest has no [target.ps4]", "absent", "[target.ps4] with abi, firmware, loader and paid", "Add the PS4 target table."));
        }
        if loaded.manifest.source.kind == SourceKind::NativeControl && req.format != "pkg" {
            return Err(config(8, "a native-control source only builds as a PS4 package", req.format.clone(), "--target ps4 --format pkg", "Build the control app as a package."));
        }
        // Identity persistence.
        match manifest::read_identity(&loaded.dir) {
            Err(e) => return Err(config(30, "identity lock unreadable", e, "a valid paella-identity.lock", "Restore the lock from version control.")),
            Ok(Some(lock)) if (lock.content_id != loaded.manifest.app.content_id || lock.title_id != loaded.manifest.app.title_id) && !req.migrate_identity => {
                return Err(config(31, "package identity changed since it was first published",
                    format!("manifest {} / {}", loaded.manifest.app.content_id, loaded.manifest.app.title_id),
                    format!("{} / {} (recorded by build {})", lock.content_id, lock.title_id, lock.first_build_id),
                    "Restore the recorded identity, or pass --migrate-identity to publish under a new identity deliberately (installed copies will not update in place)."));
            }
            Ok(_) => {}
        }
        if loaded.dir.canonicalize().ok().as_deref() == Some(out_root.as_path()) {
            return Err(config(15, "output root would mix build output with other files", out_root.display().to_string(),
                "a dedicated directory (not /, $HOME or the app directory)", "Pass e.g. --out ./dist."));
        }
        run.report.manifest = Some(serde_json::json!({
            "path": loaded.path.display().to_string(),
            "sha256": loaded.sha256,
            "name": loaded.manifest.app.name,
            "title_id": loaded.manifest.app.title_id,
            "content_id": loaded.manifest.app.content_id,
            "version": loaded.manifest.app.version,
            "source_kind": loaded.manifest.source.kind,
            "runtime": loaded.manifest.runtime.as_ref().map(|r| format!("pollo {} {}", r.pollo, r.profile)),
            "target_ps4": loaded.manifest.target.ps4,
        }));
        trace.note("request", format!("build {} target={} format={} profile={}", run.report.build_id, req.target, req.format, req.profile), Some(&loaded.path));
        Ok((loaded, out_root))
    })?;
    let m = &loaded.manifest;
    let staging = out_root
        .join(".paella")
        .join("staging")
        .join(&run.report.build_id);
    fs::create_dir_all(staging.join("work"))
        .map_err(|e| native::io(StageId::S01, ExitClass::Env, "creating staging", e))?;
    fs::create_dir_all(staging.join("logs"))
        .map_err(|e| native::io(StageId::S01, ExitClass::Env, "creating staging", e))?;
    fs::create_dir_all(staging.join("evidence"))
        .map_err(|e| native::io(StageId::S01, ExitClass::Env, "creating staging", e))?;
    run.staging = Some(staging.clone());
    let work = staging.join("work");
    let logs = staging.join("logs");
    let evidence = staging.join("evidence");
    let release = req.profile == "release";

    // ---------------------------------------------------------- S01
    let tc: Option<Toolchain> = run.stage(StageId::S01, |run, trace| {
        let host = toolchain::host_checks(&out_root, &work, req.min_disk, req.min_memory);
        let mut checks = host.clone();
        let tc = if req.target == "ps4" && req.format == "pkg" {
            let (profile, source) =
                match toolchain::resolve_profile(req.toolchain_profile.as_deref()) {
                    Ok(p) => p,
                    Err(c) => {
                        checks.push(c);
                        return Err(checks_failure(&checks, ExitClass::Toolchain));
                    }
                };
            let (tc, tchecks) = toolchain::admit(&profile, source, &work);
            checks.extend(tchecks);
            if let Some(tc) = &tc {
                run.report.toolchain = Some(tc.summary());
                // Sample identities may not be reused.
                let samples = manifest::sample_title_ids(&tc.root);
                if samples.contains(&m.app.title_id) {
                    return Err(config(
                        40,
                        "title ID belongs to a toolchain sample",
                        m.app.title_id.clone(),
                        "a title ID of your own",
                        "Choose an unused four-letter prefix and number; never reuse sample IDs.",
                    ))
                    .map_err(|mut f| {
                        f.diagnostics[0].stage = StageId::S01;
                        f
                    });
                }
                match probe(tc, &work.join("probe"), run.stage_timeout, req.jobs) {
                    Ok(note) => checks.push(Check::pass("native-probe", note)),
                    Err(why) => checks.push(Check::fail(
                        "native-probe",
                        why,
                        "compile, link, convert, package and read back a minimal native program",
                        "Run `paella doctor --target ps4 --json` and fix the first failing check.",
                    )),
                }
            }
            tc
        } else if req.target == "host" && req.format == "executable" {
            let cxx = host_cxx();
            match exec::run(
                &Cmd::new(&cxx, &work, "S01-host-cxx-version", Duration::from_secs(30))
                    .arg("--version"),
                &logs,
            ) {
                Ok(r) if r.ok() => checks.push(Check::pass(
                    "host-c++",
                    r.stdout.lines().next().unwrap_or_default().to_string(),
                )),
                Ok(r) => checks.push(Check::fail(
                    "host-c++",
                    r.record.stderr_excerpt,
                    "a host C++17 compiler",
                    "Install clang++ or g++.",
                )),
                Err(e) => checks.push(Check::fail(
                    "host-c++",
                    e,
                    "a host C++17 compiler",
                    "Install clang++ or g++.",
                )),
            }
            None
        } else {
            None
        };
        let path = evidence.join("preflight.json");
        let _ = fs::write(
            &path,
            serde_json::to_string_pretty(&checks).unwrap_or_default(),
        );
        trace.note("preflight", format!("{} checks", checks.len()), Some(&path));
        let tc = tc.map(|mut tc| {
            for (name, prog) in &req.tool_doubles {
                let slot = match name.as_str() {
                    "create-fself" => &mut tc.create_fself,
                    "create-gp4" => &mut tc.create_gp4,
                    "PkgTool.Core" => &mut tc.pkgtool,
                    "readoelf" => &mut tc.readoelf,
                    "ld.lld" => &mut tc.ld_lld,
                    "clang" => &mut tc.clang,
                    "clang++" => &mut tc.clangxx,
                    other => panic!("unknown tool double {other}"),
                };
                *slot = prog.clone();
                trace.note(
                    "TEST-DOUBLE",
                    format!(
                        "{name} replaced by {} for fault injection; this build cannot succeed",
                        prog.display()
                    ),
                    Some(prog),
                );
            }
            tc
        });
        if checks.iter().any(|c| !c.ok) {
            // Host constraints (output, scratch, disk, memory) are ENV; the rest is TOOLCHAIN.
            let class = if host.iter().any(|c| !c.ok) {
                ExitClass::Env
            } else {
                ExitClass::Toolchain
            };
            return Err(checks_failure(&checks, class));
        }
        Ok(tc)
    })?;

    // ---------------------------------------------------------- S02
    let entry_path = util::contained(&loaded.dir, &m.source.entry).map_err(|e| {
        Failure::one(
            ExitClass::Frontend,
            Diagnostic::new(
                ExitClass::Frontend,
                StageId::S02,
                90,
                "source entry unreadable",
            )
            .observed(e)
            .fix("Fix source.entry."),
        )
    });
    let admitted = run.stage(StageId::S02, |run, trace| {
        let entry = entry_path?;
        let bytes = fs::read(&entry).map_err(|e| Failure::one(ExitClass::Frontend, Diagnostic::new(ExitClass::Frontend, StageId::S02, 91, "source entry unreadable")
            .observed(format!("{}: {e}", entry.display())).fix("Fix source.entry.")))?;
        if bytes.len() > 4 << 20 {
            return Err(Failure::one(ExitClass::Frontend, Diagnostic::new(ExitClass::Frontend, StageId::S02, 92, "source larger than 4 MiB").observed(format!("{} bytes", bytes.len())).fix("Split the source.")));
        }
        run.report.inputs.push(Evidence { kind: "source".into(), detail: m.source.revision.clone().unwrap_or_else(|| "revision: content hash".into()), path: Some(entry.display().to_string()), sha256: Some(sha256_bytes(&bytes)) });
        match m.source.kind {
            SourceKind::NativeControl => {
                trace.note("admission", "native-control source: Paella's toolchain reference program, not a Goya application; no Goya admission applies", Some(&entry));
                Ok(None)
            }
            SourceKind::Gscene => {
                let source = String::from_utf8(bytes).map_err(|_| Failure::one(ExitClass::Frontend, Diagnostic::new(ExitClass::Frontend, StageId::S02, 93, "source is not UTF-8").fix("Save the scene as UTF-8.")))?;
                let a = crate::frontend::admit(&m.source.entry, &source).map_err(|d| Failure::one(ExitClass::Frontend, d))?;
                let refusals = crate::frontend::static_profile_refusals(&a);
                if !refusals.is_empty() {
                    return Err(Failure { class: ExitClass::Frontend, diagnostics: refusals });
                }
                trace.note("admission", format!("{} admitted by {}; within {}", m.source.entry, a.admission, manifest::STATIC_PROFILE), Some(&entry));
                trace.note("profile", crate::frontend::STATIC_PROFILE_SUPPORT, None);
                Ok(Some(a))
            }
        }
    })?;

    // ---------------------------------------------------------- S03
    let src_dir = work.join("src");
    let scene_bytes: Option<Vec<u8>> = run.stage(StageId::S03, |run, trace| {
        for (rel, text) in POLLO_SOURCES {
            let p = src_dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).map_err(|e| native::io(StageId::S03, ExitClass::Asset, "writing sources", e))?;
            fs::write(&p, text).map_err(|e| native::io(StageId::S03, ExitClass::Asset, "writing sources", e))?;
            run.report.inputs.push(Evidence { kind: "pollo-source".into(), detail: rel.to_string(), path: None, sha256: Some(sha256_bytes(text.as_bytes())) });
        }
        let icon = util::contained(&loaded.dir, &m.app.icon).map_err(|e| Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 1, "icon missing or outside the app directory")
            .observed(e).fix("Provide a 512x512 PNG at app.icon.")))?;
        if req.format == "pkg" {
            let bytes = fs::read(&icon).map_err(|e| Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 4, "icon unreadable")
                .observed(format!("{}: {e}", icon.display())).fix("Provide a 512x512 PNG at app.icon.")))?;
            match crate::formats::png_size(&bytes) {
                Ok((512, 512)) => {}
                other => return Err(Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 5, "icon is not a 512x512 PNG")
                    .observed(match other { Ok((w, h)) => format!("PNG {w}x{h}"), Err(e) => e })
                    .expected("PNG, 512x512 (sce_sys/icon0.png)").fix("Provide a 512x512 PNG at app.icon."))),
            }
        }
        run.report.inputs.push(Evidence { kind: "icon".into(), detail: m.app.icon.clone(), path: Some(icon.display().to_string()), sha256: sha256_file(&icon).ok() });
        for f in &m.assets.files {
            let p = util::contained(&loaded.dir, f).map_err(|e| Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 2, "asset missing or outside the app directory")
                .observed(e).fix(format!("Fix assets.files entry `{f}`."))))?;
            if !fs::symlink_metadata(&p).map(|m| m.is_file()).unwrap_or(false) {
                return Err(Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 3, "asset is not a regular file").observed(p.display().to_string()).fix("List files only.")));
            }
            run.report.inputs.push(Evidence { kind: "asset".into(), detail: f.clone(), path: Some(p.display().to_string()), sha256: sha256_file(&p).ok() });
        }
        let Some(a) = &admitted else {
            let p = src_dir.join("control/main.c");
            fs::create_dir_all(p.parent().unwrap()).map_err(|e| native::io(StageId::S03, ExitClass::Asset, "writing sources", e))?;
            let entry = util::contained(&loaded.dir, &m.source.entry).map_err(|e| Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 4, "source").observed(e).fix("Fix source.entry.")))?;
            fs::copy(&entry, &p).map_err(|e| native::io(StageId::S03, ExitClass::Asset, "copying control source", e))?;
            trace.note("lowering", "native-control: no lowering; source copied as is", Some(&p));
            return Ok(None);
        };
        let font = m.assets.font.as_ref().expect("validated");
        let font_bytes = fs::read(&font.path).map_err(|e| Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 5, "font unreadable")
            .observed(format!("{}: {e}", font.path)).fix("Install the font or change assets.font.path (and its sha256).")))?;
        let got = sha256_bytes(&font_bytes);
        if got != font.sha256.to_ascii_lowercase() {
            return Err(Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 6, "font differs from its pinned hash")
                .observed(format!("{}: {got}", font.path)).expected(font.sha256.clone()).fix("Use the pinned font, or review and re-pin deliberately.")));
        }
        run.report.inputs.push(Evidence { kind: "font".into(), detail: format!("{} ({})", font.path, font.license), path: Some(font.path.clone()), sha256: Some(got) });
        let lowered = crate::lower::lower(a, &font_bytes).map_err(|e| Failure::one(ExitClass::Frontend, Diagnostic::new(ExitClass::Frontend, StageId::S03, 7, "scene cannot be lowered to pollo-static/1")
            .observed(e).fix("Simplify the scene to the static profile.")))?;
        if lowered.bytes.len() as u64 > m.budgets.max_bundle_bytes {
            let msg = format!("bundle {} bytes exceeds budget {}", lowered.bytes.len(), m.budgets.max_bundle_bytes);
            run.report.resources.exceeded.push(msg.clone());
            if m.budgets.hard {
                return Err(Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 8, "scene bundle exceeds its hard budget").observed(msg).fix("Raise budgets.max_bundle_bytes or reduce text and strokes.")));
            }
        }
        let parity_path = evidence.join("parity.json");
        let _ = fs::write(&parity_path, serde_json::to_string_pretty(&lowered.parity).unwrap_or_default());
        let _ = fs::write(evidence.join("reference-initial.png"), &lowered.reference_png);
        let _ = fs::write(evidence.join("playback-initial.png"), &lowered.playback_png);
        if let Some(bad) = lowered.parity.iter().find(|p| !p.pass) {
            return Err(Failure::one(ExitClass::Asset, Diagnostic::new(ExitClass::Asset, StageId::S03, 9, "bundle playback differs from the desktop reference")
                .observed(format!("focus {:?}: max channel diff {}, {:.4}% pixels over 2", bad.focus, bad.max_channel_diff, bad.fraction_over_2 * 100.0))
                .expected(format!("max diff <= {}, <= {:.2}% pixels over 2", crate::lower::PARITY_MAX_CHANNEL_DIFF, crate::lower::PARITY_MAX_DIFF_FRACTION * 100.0))
                .fix("This is a Paella lowering defect; report it with evidence/parity.json.").confidence(Confidence::Likely)));
        }
        let worst = lowered.parity.iter().map(|p| p.max_channel_diff).max().unwrap_or(0);
        trace.note("parity", format!("{} focus states match the desktop reference composite (worst channel diff {worst})", lowered.parity.len()), Some(&parity_path));
        let b = &lowered.bundle;
        if req.target == "ps4" {
            let pad = crate::gamepad::lower_ps4(b, &lowered.visible_focus).map_err(|reason|
                Failure::one(ExitClass::Frontend, Diagnostic::new(ExitClass::Frontend, StageId::S03, 10, "gamepad navigation cannot be lowered")
                    .observed(reason).fix("Give every button visible focus and a directional path both from and back to the initial button. Check the button bounds.")))?;
            let header = "goya_gamepad.h";
            fs::write(src_dir.join("pollo/core").join(header), &pad.header)
                .map_err(|e| native::io(StageId::S03, ExitClass::Asset, "writing controller adapter", e))?;
            for (file, text) in [(header, pad.header), ("gamepad.json", pad.evidence)] {
                let path = evidence.join(file);
                fs::write(&path, &text).map_err(|e| native::io(StageId::S03, ExitClass::Asset, "writing gamepad evidence", e))?;
                trace.note("gamepad", file, Some(&path));
                run.report.inputs.push(Evidence { kind: "gamepad".into(), detail: file.into(), path: None, sha256: Some(sha256_bytes(text.as_bytes())) });
            }
        }
        trace.note("bundle", format!("POLLO-SCENE/1 {}x{}: {} ops, {} sprites, {} buttons", b.width, b.height, b.ops.len(), b.sprites.len(), b.buttons.len()), None);
        let gen = src_dir.join("pollo/build_info.cpp");
        fs::write(&gen, build_info(&lowered.bytes, &m.app.name, &req.profile)).map_err(|e| native::io(StageId::S03, ExitClass::Asset, "writing build_info.cpp", e))?;
        let bpath = work.join("scene.pscn");
        fs::write(&bpath, &lowered.bytes).map_err(|e| native::io(StageId::S03, ExitClass::Asset, "writing bundle", e))?;
        trace.note("scene-bundle", format!("{} bytes", lowered.bytes.len()), Some(&bpath));
        Ok(Some(lowered.bytes))
    })?;

    // ------------------------------------------------------- bundle only
    if req.format == "bundle" {
        run.not_requested(&[
            StageId::S04,
            StageId::S05,
            StageId::S06,
            StageId::S07,
            StageId::S08,
            StageId::S09,
            StageId::S10,
        ]);
        let bytes = scene_bytes.expect("bundle format needs a gscene");
        return run.stage(StageId::S11, |run, trace| {
            publish_files(
                run,
                &out_root,
                &staging,
                &[("scene.pscn".to_string(), bytes)],
                trace,
                None,
            )
        });
    }
    if req.target == "host" {
        return host_executable(run, req, &out_root, &staging, scene_bytes.expect("gscene"));
    }
    let tc = tc.expect("S01 admitted a toolchain");
    let ps4 = m.target.ps4.as_ref().expect("validated");
    let id = Identity {
        title: m.app.name.clone(),
        title_id: m.app.title_id.clone(),
        content_id: m.app.content_id.clone(),
        version: m.app.version.clone(),
        category: m.app.category.clone(),
        paid: ps4.paid.clone(),
    };
    let jobs = req.jobs;
    let make_ctx = |run: &Run| Ctx {
        tc: &tc,
        work: work.clone(),
        logs: logs.clone(),
        evidence: evidence.clone(),
        deadline: run.deadline(),
        jobs,
    };

    // ---------------------------------------------------------- S04
    let objs = run.stage(StageId::S04, |run, trace| {
        let ctx = make_ctx(run);
        let (sources, include): (Vec<PathBuf>, Vec<PathBuf>) = match m.source.kind {
            SourceKind::NativeControl => (vec![src_dir.join("control/main.c")], vec![]),
            SourceKind::Gscene => (
                [
                    "pollo/core/bundle.cpp",
                    "pollo/core/compose.cpp",
                    "pollo/core/runtime.cpp",
                    "pollo/core/sha256.cpp",
                    "pollo/platform/ps4_main.cpp",
                    "pollo/build_info.cpp",
                ]
                .iter()
                .map(|s| src_dir.join(s))
                .collect(),
                vec![src_dir.join("pollo/core")],
            ),
        };
        native::compile(&ctx, &sources, &include, release, trace)
    })?;
    // ---------------------------------------------------------- S05
    let elf = run.stage(StageId::S05, |run, trace| {
        let libs = match m.source.kind {
            SourceKind::NativeControl => native::CONTROL_LIBS,
            SourceKind::Gscene => native::POLLO_LIBS,
        };
        native::link(&make_ctx(run), &objs, libs, trace)
    })?;
    // ---------------------------------------------------------- S06
    let eboot = run.stage(StageId::S06, |run, trace| {
        native::convert(&make_ctx(run), &elf, &id.paid, trace)
    })?;
    // ---------------------------------------------------------- S07
    let icon = util::contained(&loaded.dir, &m.app.icon)
        .map_err(|e| native::io(StageId::S07, ExitClass::Stage, "icon", e))?;
    let (pkgroot, staged) = run.stage(StageId::S07, |run, trace| {
        let mut files = Vec::new();
        if let Some(b) = &scene_bytes {
            let p = work.join("scene.pscn");
            debug_assert!(
                p.exists() && b.len() as u64 == fs::metadata(&p).map(|m| m.len()).unwrap_or(0)
            );
            files.push(("assets/misc/pollo-scene.pscn".to_string(), p, false));
        }
        for f in &m.assets.files {
            let p = util::contained(&loaded.dir, f)
                .map_err(|e| native::io(StageId::S07, ExitClass::Asset, "asset", e))?;
            files.push((format!("assets/{f}"), p, false));
        }
        native::stage_tree(
            &make_ctx(run),
            &id,
            &eboot,
            &icon,
            &Payload { files },
            trace,
        )
    })?;
    // ---------------------------------------------------------- S08
    let gp4 = run.stage(StageId::S08, |run, trace| {
        native::gp4(&make_ctx(run), &id, &pkgroot, &staged, trace)
    })?;
    // ---------------------------------------------------------- S09
    let candidate = run.stage(StageId::S09, |run, trace| {
        native::build_pkg(&make_ctx(run), &id, &gp4, &pkgroot, trace)
    })?;
    // ---------------------------------------------------------- S10
    let verification = run.stage(StageId::S10, |run, trace| {
        let v = native::verify(&make_ctx(run), &id, &candidate, &pkgroot, &staged, trace)?;
        let size = fs::metadata(&candidate).map(|m| m.len()).unwrap_or(0);
        if size > m.budgets.max_package_bytes {
            let msg = format!(
                "package {size} bytes exceeds budget {}",
                m.budgets.max_package_bytes
            );
            run.report.resources.exceeded.push(msg.clone());
            if m.budgets.hard {
                return Err(Failure::one(
                    ExitClass::Verify,
                    Diagnostic::new(
                        ExitClass::Verify,
                        StageId::S10,
                        30,
                        "package exceeds its hard size budget",
                    )
                    .observed(msg)
                    .fix("Raise budgets.max_package_bytes or shrink the assets."),
                ));
            }
        }
        Ok(v)
    });
    let verification = match verification {
        Ok(v) => v,
        Err(f) => {
            // Keep the unverified candidate privately, never under a .pkg name.
            let private = staging.join("private");
            let _ = fs::create_dir_all(&private);
            let _ = fs::rename(
                &candidate,
                private.join(format!("{}.pkg.UNVERIFIED", id.content_id)),
            );
            return Err(f);
        }
    };
    run.report.package_validation = "PASSED".into();

    // ---------------------------------------------------------- S11
    let pkg_name = format!("{}-{}.pkg", m.app.package_name, m.app.version);
    let staged_json = serde_json::to_string_pretty(&serde_json::json!({
        "schema": "paella-package-manifest/1",
        "content_id": id.content_id,
        "title_id": id.title_id,
        "title": id.title,
        "version": id.version,
        "category": id.category,
        "paid": id.paid,
        "runtime": runtime_label(m),
        "intended_firmware": ps4.firmware,
        "intended_loader": ps4.loader,
        "staged_tree": staged,
        "extracted_tree": verification.extracted,
        "redistribution": redistribution(m),
    }))
    .unwrap_or_default();
    let lock_json = serde_json::to_string_pretty(&serde_json::json!({
        "schema": "paella-dependency-lock/1",
        "paella": env!("CARGO_PKG_VERSION"),
        "pollo": crate::POLLO_VERSION,
        "toolchain": tc.summary(),
        "inputs": run.report.inputs,
    }))
    .unwrap_or_default();
    let result = run.stage(StageId::S11, |run, trace| {
        let pkg_bytes_len = fs::metadata(&candidate).map(|m| m.len()).unwrap_or(0);
        let pkg_sha = sha256_file(&candidate)
            .map_err(|e| native::io(StageId::S11, ExitClass::Publish, "hashing candidate", e))?;
        let info = PackageInfo {
            path: out_root
                .join(&run.report.build_id)
                .join(&pkg_name)
                .display()
                .to_string(),
            filename: pkg_name.clone(),
            size: pkg_bytes_len,
            sha256: pkg_sha.clone(),
            content_id: id.content_id.clone(),
            title_id: id.title_id.clone(),
            version: id.version.clone(),
            runtime: runtime_label(m),
        };
        let extra = vec![
            (
                "package-manifest.json".to_string(),
                staged_json.clone().into_bytes(),
            ),
            (
                "dependency-lock.json".to_string(),
                lock_json.clone().into_bytes(),
            ),
        ];
        publish_files(
            run,
            &out_root,
            &staging,
            &extra,
            trace,
            Some((&candidate, &pkg_name, info)),
        )
    })?;
    // Identity persists from the first successful publication.
    if manifest::read_identity(&loaded.dir)
        .ok()
        .flatten()
        .is_none_or(|l| l.content_id != m.app.content_id || l.title_id != m.app.title_id)
    {
        let lock = IdentityLock {
            schema: "paella-identity/1".into(),
            content_id: m.app.content_id.clone(),
            title_id: m.app.title_id.clone(),
            first_build_id: run.report.build_id.clone(),
            recorded_at: util::now(),
        };
        if let Err(e) = manifest::write_identity(&loaded.dir, &lock) {
            run.report
                .limitations
                .push(format!("identity lock not written: {e}"));
        }
    }
    Ok(result)
}

fn checks_failure(checks: &[Check], class: ExitClass) -> Failure {
    let mut ds = Vec::new();
    for (i, c) in checks.iter().filter(|c| !c.ok).enumerate() {
        let mut d = Diagnostic::new(
            class,
            StageId::S01,
            1 + i as u32,
            format!("preflight check `{}` failed", c.name),
        )
        .observed(c.observed.clone())
        .expected(c.expected.clone())
        .fix(c.remediation.clone());
        d.root_cause = i == 0;
        ds.push(d);
    }
    Failure {
        class,
        diagnostics: ds,
    }
}

fn runtime_label(m: &manifest::Manifest) -> String {
    match m.source.kind {
        SourceKind::NativeControl => "native control program (no Goya runtime)".into(),
        SourceKind::Gscene => format!("Pollo {} interpreter, profile {}, with the embedded POLLO-SCENE/1 bundle (not ahead-of-time compiled application code)", crate::POLLO_VERSION, crate::manifest::STATIC_PROFILE),
    }
}

fn redistribution(m: &manifest::Manifest) -> serde_json::Value {
    let mut items = vec![
        serde_json::json!({"item": "sce_module/libc.prx, sce_module/libSceFios2.prx, sce_sys/about/right.sprx", "origin": "OpenOrbis v0.5.4 sample modules (OPENORBIS-HOMEBREW marker)", "license": "GPL-3.0-only"}),
        serde_json::json!({"item": "statically linked libc, libc++, crt1.o", "origin": "OpenOrbis v0.5.4 toolchain", "license": "see the OpenOrbis LICENSE and per-library notices"}),
        serde_json::json!({"item": "application", "origin": m.app.author, "license": m.app.license}),
    ];
    if m.source.kind == SourceKind::Gscene {
        items.push(serde_json::json!({"item": "libSDL2.a (statically linked)", "origin": "OpenOrbis v0.5.4 SDL2 port", "license": "Zlib"}));
        items.push(serde_json::json!({"item": "Pollo runtime", "origin": "Goya project", "license": "MIT OR Apache-2.0"}));
        if let Some(f) = &m.assets.font {
            items.push(serde_json::json!({"item": "glyph rasters in assets/misc/pollo-scene.pscn", "origin": f.path, "license": f.license}));
        }
    }
    serde_json::Value::Array(items)
}

/// Generated identity for the Pollo executable. It carries no build ID or
/// time: the same inputs give the same executable, byte for byte. The
/// inputs ID ties a console log line back to a report's inputs.
fn build_info(bundle: &[u8], title: &str, profile: &str) -> String {
    let esc = |s: &str| {
        s.chars()
            .filter(|c| c.is_ascii_graphic() || *c == ' ')
            .filter(|c| *c != '"' && *c != '\\')
            .collect::<String>()
    };
    let sha = sha256_bytes(bundle);
    let inputs = &sha256_bytes(
        format!("pollo {} {profile}\n{sha}\n{title}\n", crate::POLLO_VERSION).as_bytes(),
    )[..16];
    format!(
        "// Generated by Paella. Do not edit.\n#include \"pollo.hpp\"\nnamespace pollo {{\nconst char* const kInputsId = \"{inputs}\";\nconst char* const kTitle = \"{title}\";\nconst char* const kBundleSha256 = \"{sha}\";\nconst unsigned long kBundleSize = {size}UL;\n}}\n",
        title = esc(title),
        size = bundle.len()
    )
}

fn host_cxx() -> PathBuf {
    for c in ["/usr/bin/clang++", "/usr/bin/c++", "/usr/bin/g++"] {
        if Path::new(c).exists() {
            return PathBuf::from(c);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let p = PathBuf::from(home).join(".local/opt/llvm-18/bin/clang++");
        if p.exists() {
            return p;
        }
    }
    PathBuf::from("/usr/bin/c++")
}

/// `--target host --format executable`: the same Pollo core with the
/// headless host driver, for regression tests and desktop comparison.
fn host_executable(
    run: &mut Run,
    req: &Request,
    out_root: &Path,
    staging: &Path,
    scene: Vec<u8>,
) -> Result<Published, Failure> {
    let work = staging.join("work");
    let logs = staging.join("logs");
    let src = work.join("src");
    let exe = work.join("pollo-host");
    run.stage(StageId::S04, |run, trace| {
        let cxx = host_cxx();
        let mut cmd = Cmd::new(&cxx, &work, "S04-host-c++", run.stage_timeout)
            .args([
                "-std=c++17",
                "-Wall",
                "-Wextra",
                if req.profile == "release" {
                    "-O2"
                } else {
                    "-O0"
                },
                "-g",
            ])
            .arg("-I")
            .arg(src.join("pollo/core").as_os_str());
        for s in [
            "pollo/core/bundle.cpp",
            "pollo/core/compose.cpp",
            "pollo/core/runtime.cpp",
            "pollo/core/sha256.cpp",
            "pollo/host/host_main.cpp",
            "pollo/build_info.cpp",
        ] {
            cmd = cmd.arg(src.join(s).as_os_str());
        }
        cmd = cmd.arg("-o").arg(exe.as_os_str());
        let ran = exec::run(&cmd, &logs)
            .map_err(|e| native::io(StageId::S04, ExitClass::Compile, "host compile", e))?;
        trace.commands.push(ran.record.clone());
        if ran.record.timed_out {
            return Err(Failure::one(
                ExitClass::Timeout,
                Diagnostic::new(
                    ExitClass::Timeout,
                    StageId::S04,
                    1,
                    "host compile exceeded the stage deadline",
                )
                .fix("Raise --stage-timeout."),
            ));
        }
        if !ran.ok() {
            let first = ran
                .stderr
                .lines()
                .find(|l| l.contains("error"))
                .unwrap_or("")
                .to_string();
            return Err(Failure::one(
                ExitClass::Compile,
                Diagnostic::new(ExitClass::Compile, StageId::S04, 1, "host compile failed")
                    .observed(first)
                    .fix("Read the S04 log."),
            ));
        }
        Ok(())
    })?;
    run.stage(StageId::S05, |_, trace| {
        let b = fs::read(&exe)
            .map_err(|e| native::io(StageId::S05, ExitClass::Link, "reading host executable", e))?;
        let e = crate::formats::read_elf(&b).map_err(|e| {
            Failure::one(
                ExitClass::Link,
                Diagnostic::new(
                    ExitClass::Link,
                    StageId::S05,
                    1,
                    "host output is not an ELF",
                )
                .observed(e)
                .fix("Check the host compiler."),
            )
        })?;
        trace.note(
            "host-executable",
            format!(
                "x86-64 host ELF, interpreter {:?}; host-only by design",
                e.interp
            ),
            Some(&exe),
        );
        Ok(())
    })?;
    run.not_requested(&[
        StageId::S06,
        StageId::S07,
        StageId::S08,
        StageId::S09,
        StageId::S10,
    ]);
    let exe_bytes = fs::read(&exe).map_err(|e| {
        native::io(
            StageId::S11,
            ExitClass::Publish,
            "reading host executable",
            e,
        )
    })?;
    run.stage(StageId::S11, |run, trace| {
        let r = publish_files(
            run,
            out_root,
            staging,
            &[
                ("pollo-host".into(), exe_bytes),
                ("scene.pscn".into(), scene),
            ],
            trace,
            None,
        )?;
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(r.dir.join("pollo-host"), fs::Permissions::from_mode(0o755));
        Ok(r)
    })
}

/// Assemble `<staging>/publish`, write the success report into it, rename
/// it to `<out>/<build-id>` (same filesystem, atomic), then hash the
/// published files again.
fn publish_files(
    run: &mut Run,
    out_root: &Path,
    staging: &Path,
    files: &[(String, Vec<u8>)],
    trace: &mut Trace,
    pkg: Option<(&Path, &str, PackageInfo)>,
) -> Result<Published, Failure> {
    let st = StageId::S11;
    if run.doubles {
        return Err(Failure::one(
            ExitClass::Internal,
            Diagnostic::new(
                ExitClass::Internal,
                st,
                98,
                "test doubles were active; nothing is published",
            )
            .observed("a fault-injection build reached promotion")
            .expected("test doubles only on failing paths")
            .fix("Test-only fault injection must not produce deliverables."),
        ));
    }
    let lock_path = out_root.join(".paella").join("publish.lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| native::io(st, ExitClass::Publish, "publish lock", e))?;
    {
        use std::os::unix::io::AsRawFd;
        // SAFETY: a valid open descriptor.
        let rc = unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) };
        if rc != 0 {
            return Err(native::io(
                st,
                ExitClass::Publish,
                "publish lock",
                std::io::Error::last_os_error(),
            ));
        }
    }
    let publish = staging.join("publish");
    fs::create_dir_all(&publish)
        .map_err(|e| native::io(st, ExitClass::Publish, "publish dir", e))?;
    let mut sums = String::new();
    for (name, bytes) in files {
        fs::write(publish.join(name), bytes)
            .map_err(|e| native::io(st, ExitClass::Publish, "writing output", e))?;
        sums.push_str(&format!("{}  {name}\n", sha256_bytes(bytes)));
    }
    let mut package = None;
    if let Some((cand, name, info)) = &pkg {
        fs::rename(cand, publish.join(name))
            .map_err(|e| native::io(st, ExitClass::Publish, "moving the verified package", e))?;
        sums = format!("{}  {name}\n{sums}", info.sha256);
        package = Some(info.clone());
    }
    fs::write(publish.join("checksums.sha256"), &sums)
        .map_err(|e| native::io(st, ExitClass::Publish, "checksums", e))?;
    for d in ["logs", "evidence"] {
        let _ = fs::rename(staging.join(d), publish.join(d));
    }
    let final_dir = out_root.join(&run.report.build_id);
    if final_dir.exists() {
        return Err(Failure::one(
            ExitClass::Publish,
            Diagnostic::new(ExitClass::Publish, st, 1, "build directory already exists")
                .observed(final_dir.display().to_string())
                .fix(
                    "Build IDs are unique; something else wrote here. Investigate before retrying.",
                ),
        ));
    }
    // The success report goes in before the rename, so the package and its
    // report appear together.
    run.report.stage(st).outcome = StageOutcome::Passed;
    run.report.last_completed_stage = Some(st);
    run.report.outcome = if package.is_some() {
        Outcome::PackageReady
    } else {
        Outcome::OutputReady
    };
    run.report.exit_code = 0;
    run.report.package = package.clone();
    run.report.report_dir = Some(final_dir.display().to_string());
    run.report.outputs = files
        .iter()
        .map(|(n, b)| Evidence {
            kind: "output".into(),
            detail: n.clone(),
            path: Some(final_dir.join(n).display().to_string()),
            sha256: Some(sha256_bytes(b)),
        })
        .collect();
    run.report.finished_at = Some(util::now());
    run.report.duration_ms = Some(run.started.elapsed().as_millis() as u64);
    let (s, c) = util::peak_rss_kib();
    run.report.resources.peak_rss_self_kib = s;
    run.report.resources.peak_rss_children_kib = c;
    if let Err(e) = run.report.check_invariants() {
        return Err(Failure::one(
            ExitClass::Internal,
            Diagnostic::new(
                ExitClass::Internal,
                st,
                2,
                format!("report invariant violated: {e}"),
            )
            .fix("Paella bug; nothing published."),
        ));
    }
    fs::write(publish.join("build-report.json"), run.report.to_json())
        .map_err(|e| native::io(st, ExitClass::Publish, "report", e))?;
    fs::write(publish.join("build-report.txt"), run.report.to_text())
        .map_err(|e| native::io(st, ExitClass::Publish, "report", e))?;
    fs::rename(&publish, &final_dir).map_err(|e| {
        native::io(
            st,
            ExitClass::Publish,
            "atomic rename into the output root",
            e,
        )
    })?;
    // Verify after publication.
    if let Some(info) = &package {
        let p = final_dir.join(&info.filename);
        let ok = fs::metadata(&p)
            .map(|m| m.len() == info.size)
            .unwrap_or(false)
            && sha256_file(&p).map(|h| h == info.sha256).unwrap_or(false);
        if !ok {
            let failed = out_root.join("failed").join(&run.report.build_id);
            let _ = fs::create_dir_all(out_root.join("failed"));
            let _ = fs::rename(&final_dir, &failed);
            run.report.package = None;
            return Err(Failure::one(
                ExitClass::Publish,
                Diagnostic::new(
                    ExitClass::Publish,
                    st,
                    3,
                    "published package does not match the verified candidate",
                )
                .observed(p.display().to_string())
                .fix("Check the output filesystem; the build was withdrawn to failed/."),
            ));
        }
        // One record per package identity, so several apps can share an
        // output root and each keeps its own rollback point.
        util::write_atomic(
            &out_root.join(format!("LAST_KNOWN_GOOD.{}", info.content_id)),
            format!(
                "{}\n{}  {}\n",
                run.report.build_id, info.sha256, info.filename
            )
            .as_bytes(),
        )
        .map_err(|e| native::io(st, ExitClass::Publish, "LAST_KNOWN_GOOD", e))?;
    }
    trace.note("published", final_dir.display().to_string(), None);
    let _ = fs::remove_dir_all(staging);
    drop(lock);
    Ok(Published { dir: final_dir })
}

/// Turn a result into the final report and write it somewhere durable.
fn finish(mut run: Run, req: &Request, result: Result<Published, Failure>) -> Report {
    match result {
        Ok(p) => {
            let _ = p;
            // Already written inside publish_files.
            run.report
        }
        Err(f) => {
            let failed_stage = run
                .report
                .stages
                .iter()
                .find(|s| s.outcome == StageOutcome::Failed)
                .map(|s| s.id)
                .or_else(|| f.diagnostics.first().map(|d| d.stage))
                .unwrap_or(StageId::S00);
            if run.report.stage(failed_stage).outcome != StageOutcome::Failed {
                run.report.stage(failed_stage).outcome = StageOutcome::Failed;
            }
            run.report.failed_stage = Some(failed_stage);
            run.report.outcome = Outcome::BuildFailed;
            run.report.exit_code = f.class.code();
            run.report.package = None;
            if run.report.package_validation == "PASSED" && failed_stage > StageId::S10 {
                // Verified but not published: say so precisely.
                run.report.limitations.push("The candidate passed verification but was not published; it is kept privately in the failed build directory.".into());
            } else if failed_stage == StageId::S10 {
                run.report.package_validation = "FAILED".into();
            }
            for s in run.report.stages.iter_mut() {
                if s.id > failed_stage && s.outcome == StageOutcome::Passed {
                    s.outcome = StageOutcome::NotRun;
                }
            }
            let mut ds = f.diagnostics;
            if !ds.iter().any(|d| d.root_cause) {
                if let Some(d) = ds.first_mut() {
                    d.root_cause = true;
                }
            }
            if ds.is_empty() {
                ds.push(
                    Diagnostic::new(
                        ExitClass::Internal,
                        failed_stage,
                        99,
                        "failure without a diagnostic",
                    )
                    .confidence(Confidence::Unknown)
                    .fix("Paella bug."),
                );
            }
            run.report.diagnostics.extend(ds);
            run.report.finished_at = Some(util::now());
            run.report.duration_ms = Some(run.started.elapsed().as_millis() as u64);
            let (s, c) = util::peak_rss_kib();
            run.report.resources.peak_rss_self_kib = s;
            run.report.resources.peak_rss_children_kib = c;
            write_failed(&mut run, req);
            run.report
        }
    }
}

fn write_failed(run: &mut Run, req: &Request) {
    let Some(staging) = run.staging.clone() else {
        // Failed before staging existed. Write under the output root only if
        // S00 accepted it; a refused root (the app directory, $HOME, a
        // symlink, unwritable) gets nothing: stdout/stderr only.
        let _ = req;
        if let Some(abs) = run.out_root.clone() {
            let dir = abs.join("failed").join(&run.report.build_id);
            if fs::create_dir_all(&dir).is_ok() {
                run.report.report_dir = Some(dir.display().to_string());
                let _ = fs::write(dir.join("build-report.json"), run.report.to_json());
                let _ = fs::write(dir.join("build-report.txt"), run.report.to_text());
            }
        }
        return;
    };
    let out_root = staging
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(Path::to_path_buf);
    let Some(out_root) = out_root else { return };
    let failed_root = out_root.join("failed");
    let dir = failed_root.join(&run.report.build_id);
    if fs::create_dir_all(&failed_root).is_err() {
        return;
    }
    // Keep logs, evidence, private candidate and safe metadata (gp4, sfo);
    // drop bulky intermediates (objects, extracted trees).
    let keep = staging.join("keep");
    let _ = fs::create_dir_all(&keep);
    for d in ["logs", "evidence", "private"] {
        let _ = fs::rename(staging.join(d), keep.join(d));
    }
    let work = staging.join("work");
    let meta = keep.join("intermediate");
    let _ = fs::create_dir_all(&meta);
    for f in ["pkgroot/pkg.gp4", "pkgroot/sce_sys/param.sfo", "scene.pscn"] {
        let p = work.join(f);
        if p.is_file() {
            let _ = fs::copy(&p, meta.join(f.replace('/', "_")));
        }
    }
    run.report.report_dir = Some(dir.display().to_string());
    // Logs and evidence moved: point the report at where they now live.
    let moved = |p: &str| {
        p.replace(
            &staging.join("logs").display().to_string(),
            &dir.join("logs").display().to_string(),
        )
        .replace(
            &staging.join("evidence").display().to_string(),
            &dir.join("evidence").display().to_string(),
        )
    };
    for st in run.report.stages.iter_mut() {
        for c in st.commands.iter_mut() {
            c.stdout_log = c.stdout_log.as_deref().map(moved);
            c.stderr_log = c.stderr_log.as_deref().map(moved);
        }
        for e in st.evidence.iter_mut() {
            e.path = e.path.as_deref().map(moved);
        }
    }
    for d in run.report.diagnostics.iter_mut() {
        d.remediation = moved(&d.remediation);
        d.evidence = d.evidence.iter().map(|e| moved(e)).collect();
    }
    let _ = fs::write(keep.join("build-report.json"), run.report.to_json());
    let _ = fs::write(keep.join("build-report.txt"), run.report.to_text());
    if fs::rename(&keep, &dir).is_ok() {
        let _ = fs::remove_dir_all(&staging);
    }
    prune_failed(&failed_root, req.keep_failed);
}

/// Keep the newest `keep` failed builds. Only directories whose names are
/// Paella build IDs are ever removed.
fn prune_failed(root: &Path, keep: usize) {
    let Ok(rd) = fs::read_dir(root) else { return };
    let mut ids: Vec<String> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_build_id(n))
        .collect();
    ids.sort();
    if ids.len() > keep {
        for n in &ids[..ids.len() - keep] {
            let _ = fs::remove_dir_all(root.join(n));
        }
    }
}

pub fn is_build_id(n: &str) -> bool {
    let b = n.as_bytes();
    n.len() == 25
        && b[8] == b'T'
        && b[15] == b'Z'
        && b[16] == b'-'
        && n[..8].chars().all(|c| c.is_ascii_digit())
        && n[9..15].chars().all(|c| c.is_ascii_digit())
        && n[17..].chars().all(|c| c.is_ascii_hexdigit())
}

// ------------------------------------------------------------- probe ---

const PROBE_ID: (&str, &str) = ("PAEL99999", "IV0000-PAEL99999_00-PAELLAPROBE00000");

#[derive(serde::Serialize, serde::Deserialize)]
struct ProbeRecord {
    fingerprint: String,
    passed_at: String,
    package_sha256: String,
    note: String,
    /// SHA-256 over the other fields: a damaged cache entry is ignored.
    seal: String,
}

fn seal(r: &ProbeRecord) -> String {
    sha256_bytes(
        format!(
            "{}|{}|{}|{}",
            r.fingerprint, r.passed_at, r.package_sha256, r.note
        )
        .as_bytes(),
    )
}

/// Compile, link, convert, package and read back a minimal C program with
/// the admitted toolchain. A passing result is cached by the full toolchain
/// fingerprint; a cache entry is used only if its seal and fingerprint match.
pub fn probe(
    tc: &Toolchain,
    work: &Path,
    timeout: Duration,
    jobs: usize,
) -> Result<String, String> {
    let cache = toolchain::cache_dir()
        .join("probes")
        .join(format!("{}.json", tc.fingerprint));
    if let Ok(text) = fs::read_to_string(&cache) {
        match serde_json::from_str::<ProbeRecord>(&text) {
            Ok(r) if r.fingerprint == tc.fingerprint && r.seal == seal(&r) => {
                return Ok(format!(
                    "cached probe for fingerprint {} (passed {}; package sha256 {})",
                    &tc.fingerprint[..16],
                    r.passed_at,
                    r.package_sha256
                ));
            }
            _ => {
                let _ = fs::remove_file(&cache);
            }
        }
    }
    let _ = fs::remove_dir_all(work);
    let logs = work.join("logs");
    let evidence = work.join("evidence");
    for d in [&logs, &evidence, &work.join("src")] {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let src = work.join("src/probe.c");
    fs::write(&src, PROBE_SOURCE).map_err(|e| e.to_string())?;
    let icon = work.join("icon0.png");
    fs::write(&icon, PROBE_ICON).map_err(|e| e.to_string())?;
    let ctx = Ctx {
        tc,
        work: work.to_path_buf(),
        logs,
        evidence,
        deadline: Instant::now() + timeout,
        jobs,
    };
    let id = Identity {
        title: "Paella toolchain probe".into(),
        title_id: PROBE_ID.0.into(),
        content_id: PROBE_ID.1.into(),
        version: "01.00".into(),
        category: "gd".into(),
        paid: "0x3800000000000011".into(),
    };
    let mut t = Trace::default();
    let msg = |f: Failure| {
        f.diagnostics
            .first()
            .map(|d| {
                format!(
                    "{:?} {}: {} ({})",
                    d.stage,
                    d.code,
                    d.message,
                    d.observed.clone().unwrap_or_default()
                )
            })
            .unwrap_or_default()
    };
    let objs = native::compile(&ctx, &[src], &[], false, &mut t).map_err(msg)?;
    let elf = native::link(&ctx, &objs, native::CONTROL_LIBS, &mut t).map_err(msg)?;
    let eboot = native::convert(&ctx, &elf, &id.paid, &mut t).map_err(msg)?;
    let (root, staged) =
        native::stage_tree(&ctx, &id, &eboot, &icon, &Payload { files: vec![] }, &mut t)
            .map_err(msg)?;
    let gp4 = native::gp4(&ctx, &id, &root, &staged, &mut t).map_err(msg)?;
    let pkg = native::build_pkg(&ctx, &id, &gp4, &root, &mut t).map_err(msg)?;
    native::verify(&ctx, &id, &pkg, &root, &staged, &mut t).map_err(msg)?;
    let sha = sha256_file(&pkg).map_err(|e| e.to_string())?;
    let note = format!(
        "probe compiled, linked, converted, packaged and verified in {} commands",
        t.commands.len()
    );
    let mut rec = ProbeRecord {
        fingerprint: tc.fingerprint.clone(),
        passed_at: util::now(),
        package_sha256: sha,
        note: note.clone(),
        seal: String::new(),
    };
    rec.seal = seal(&rec);
    if let Some(parent) = cache.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = util::write_atomic(
        &cache,
        serde_json::to_string_pretty(&rec)
            .unwrap_or_default()
            .as_bytes(),
    );
    let _ = fs::remove_dir_all(work);
    let _ = SystemTime::now();
    Ok(note)
}

// ------------------------------------------------------------ doctor ---

pub fn doctor(
    target: &str,
    toolchain_profile: Option<&Path>,
    scratch_root: &Path,
    no_cache: bool,
) -> Report {
    let mut report = Report::new("doctor", util::new_build_id());
    report.target = Some(target.to_string());
    for s in report.stages.iter_mut() {
        s.outcome = StageOutcome::NotRequested;
    }
    let scratch = scratch_root.join(format!("paella-doctor-{}", report.build_id));
    let _ = fs::create_dir_all(&scratch);
    let mut checks = toolchain::host_checks(&scratch, &scratch, 512 << 20, 512 << 20);
    if target != "ps4" {
        checks.push(Check::fail(
            "target",
            target.to_string(),
            "ps4",
            "Only the PS4 target has a doctor.",
        ));
    } else {
        match toolchain::resolve_profile(toolchain_profile) {
            Err(c) => checks.push(c),
            Ok((profile, source)) => {
                let (tc, tchecks) = toolchain::admit(&profile, source, &scratch);
                checks.extend(tchecks);
                if let Some(tc) = tc {
                    report.toolchain = Some(tc.summary());
                    if no_cache {
                        let _ = fs::remove_file(
                            toolchain::cache_dir()
                                .join("probes")
                                .join(format!("{}.json", tc.fingerprint)),
                        );
                    }
                    match probe(&tc, &scratch.join("probe"), Duration::from_secs(900), 4) {
                        Ok(n) => checks.push(Check::pass("native-probe", n)),
                        Err(e) => checks.push(Check::fail(
                            "native-probe",
                            e,
                            "a verified minimal package",
                            "Fix the first failing step named above.",
                        )),
                    }
                }
            }
        }
    }
    let failed: Vec<&Check> = checks.iter().filter(|c| !c.ok).collect();
    for (i, c) in failed.iter().enumerate() {
        let class = if c.name.starts_with("output")
            || c.name.starts_with("scratch")
            || c.name == "memory"
        {
            ExitClass::Env
        } else {
            ExitClass::Toolchain
        };
        let mut d = Diagnostic::new(
            class,
            StageId::S01,
            1 + i as u32,
            format!("check `{}` failed", c.name),
        )
        .observed(c.observed.clone())
        .expected(c.expected.clone())
        .fix(c.remediation.clone());
        d.root_cause = i == 0;
        report.diagnostics.push(d);
    }
    report.outcome = if failed.is_empty() {
        Outcome::DoctorPassed
    } else {
        Outcome::DoctorFailed
    };
    report.exit_code = if failed.is_empty() {
        0
    } else if report.diagnostics[0].family == "PAELLA-ENV" {
        ExitClass::Env.code()
    } else {
        ExitClass::Toolchain.code()
    };
    report
        .stages
        .iter_mut()
        .find(|s| s.id == StageId::S01)
        .unwrap()
        .outcome = if failed.is_empty() {
        StageOutcome::Passed
    } else {
        StageOutcome::Failed
    };
    report
        .stages
        .iter_mut()
        .find(|s| s.id == StageId::S01)
        .unwrap()
        .evidence = checks
        .iter()
        .map(|c| Evidence {
            kind: if c.ok {
                "check-pass".into()
            } else {
                "check-fail".into()
            },
            detail: format!("{}: {}", c.name, c.observed),
            path: None,
            sha256: None,
        })
        .collect();
    report.finished_at = Some(util::now());
    let _ = fs::remove_dir_all(&scratch);
    report
}

// ------------------------------------------------------------ verify ---

/// `paella verify <pkg>`: Paella's own reader on any package, with the
/// toolchain's validator when a toolchain is admitted.
pub fn verify_file(pkg: &Path, expect_content_id: Option<&str>) -> Report {
    let mut report = Report::new("verify", util::new_build_id());
    for s in report.stages.iter_mut() {
        s.outcome = StageOutcome::NotRequested;
    }
    let mut problems = Vec::new();
    let mut detail = Vec::new();
    match fs::read(pkg) {
        Err(e) => problems.push(format!("{}: {e}", pkg.display())),
        Ok(b) => match crate::formats::read_pkg(&b) {
            Err(e) => problems.push(e),
            Ok(r) => {
                problems.extend(r.failures());
                if let Some(cid) = expect_content_id {
                    if r.content_id != cid {
                        problems.push(format!(
                            "content ID {} differs from expected {cid}",
                            r.content_id
                        ));
                    }
                }
                for c in &r.checks {
                    detail.push(Evidence {
                        kind: if c.1 {
                            "check-pass".into()
                        } else {
                            "check-fail".into()
                        },
                        detail: format!("{}: {}", c.0, c.2),
                        path: None,
                        sha256: None,
                    });
                }
                detail.push(Evidence {
                    kind: "identity".into(),
                    detail: format!("content ID {}", r.content_id),
                    path: Some(pkg.display().to_string()),
                    sha256: Some(sha256_bytes(&b)),
                });
            }
        },
    }
    let s10 = report
        .stages
        .iter_mut()
        .find(|s| s.id == StageId::S10)
        .unwrap();
    s10.evidence = detail;
    s10.outcome = if problems.is_empty() {
        StageOutcome::Passed
    } else {
        StageOutcome::Failed
    };
    for (i, p) in problems.iter().enumerate() {
        let mut d = Diagnostic::new(
            ExitClass::Verify,
            StageId::S10,
            1 + i as u32,
            "package failed verification",
        )
        .observed(p.clone())
        .fix("Do not install this file.");
        d.root_cause = i == 0;
        report.diagnostics.push(d);
    }
    report.outcome = if problems.is_empty() {
        Outcome::VerifyPassed
    } else {
        Outcome::VerifyFailed
    };
    report.exit_code = if problems.is_empty() {
        0
    } else {
        ExitClass::Verify.code()
    };
    report.package_validation = if problems.is_empty() {
        "PASSED".into()
    } else {
        "FAILED".into()
    };
    report.limitations.push("`paella verify` checks the container, digests, entry table and PARAM_SFO with Paella's own reader. It does not decrypt the PFS: a build's S10 additionally extracts and compares every file.".into());
    report.finished_at = Some(util::now());
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_id_shape() {
        assert!(is_build_id(&util::new_build_id()));
        assert!(!is_build_id("my-important-dir"));
        assert!(!is_build_id("../../etc"));
    }
}
