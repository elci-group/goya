//! Negative and fault-injection cases for `paella build`. For each case:
//! the exit class, the exact failing stage, the root diagnostic, stages after
//! it NOT_RUN, no package published, and a report on disk.
//!
//! Cases that need the pinned OpenOrbis toolchain are `#[ignore]`d and run
//! by the CI toolchain job with `--ignored`, where a missing toolchain is a
//! failure, not a skip. Tool doubles exercise reporting only: they say
//! nothing about whether the real tools work.

use paella::pipeline::{self, Request};
use paella::report::{ExitClass, Outcome, Report, StageId, StageOutcome};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn scratch(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("faults")
        .join(name);
    if d.exists() {
        let _ = std::process::Command::new("chmod")
            .args(["-R", "u+rwx"])
            .arg(&d)
            .status();
        std::fs::remove_dir_all(&d).unwrap();
    }
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A private copy of a fixture app, to modify.
fn app_copy(fixture: &str, dir: &Path) -> PathBuf {
    let app = dir.join("app");
    std::fs::create_dir_all(&app).unwrap();
    for e in std::fs::read_dir(fixtures().join(fixture)).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), app.join(e.file_name())).unwrap();
    }
    app
}

fn request(app: &Path, out: &Path, target: &str, format: &str) -> Request {
    Request {
        app: app.to_path_buf(),
        target: target.into(),
        format: format.into(),
        profile: "debug".into(),
        out: out.to_path_buf(),
        toolchain_profile: None,
        stage_timeout: Duration::from_secs(600),
        total_timeout: Duration::from_secs(1200),
        jobs: 2,
        migrate_identity: false,
        min_disk: 16 << 20,
        min_memory: 16 << 20,
        keep_failed: 20,
        tool_doubles: Vec::new(),
    }
}

fn packages_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() && name != "failed" && name != ".paella" {
            out.extend(packages_under(&p));
        } else if name.ends_with(".pkg") {
            out.push(p);
        }
    }
    out
}

/// The contract every failed build must meet.
#[track_caller]
fn assert_failed(r: &Report, out: &Path, class: ExitClass, stage: StageId, code_prefix: &str) {
    assert_eq!(r.outcome, Outcome::BuildFailed, "{}", r.to_text());
    assert_eq!(r.exit_code, class.code(), "{}", r.to_text());
    assert_eq!(r.failed_stage, Some(stage), "{}", r.to_text());
    let root: Vec<_> = r.diagnostics.iter().filter(|d| d.root_cause).collect();
    assert_eq!(root.len(), 1, "exactly one root cause: {}", r.to_text());
    assert!(
        root[0].code.starts_with(code_prefix),
        "root {} should start {code_prefix}: {}",
        root[0].code,
        r.to_text()
    );
    assert_eq!(root[0].stage, stage);
    for s in &r.stages {
        if s.id > stage {
            assert!(
                matches!(s.outcome, StageOutcome::NotRun | StageOutcome::NotRequested),
                "{:?} after the failure is {:?}",
                s.id,
                s.outcome
            );
        }
    }
    assert_eq!(r.stage_ref(stage).outcome, StageOutcome::Failed);
    assert!(r.package.is_none());
    if stage <= StageId::S10 {
        assert_ne!(r.package_validation, "PASSED");
    }
    assert_eq!(r.hardware_qualification.status, "NOT_RUN");
    r.check_invariants()
        .unwrap_or_else(|e| panic!("report invariants: {e}"));
    assert!(
        packages_under(out).is_empty(),
        "no package may be published: {:?}",
        packages_under(out)
    );
    if let Some(dir) = &r.report_dir {
        let on_disk = std::fs::read_to_string(Path::new(dir).join("build-report.json"))
            .expect("report on disk");
        let v: serde_json::Value = serde_json::from_str(&on_disk).unwrap();
        assert_eq!(v["exit_code"], r.exit_code);
        assert!(
            dir.contains("/failed/"),
            "failed reports live under failed/: {dir}"
        );
    }
}

// ---------------------------------------------------------------- S00 ---

#[test]
fn incompatible_target_and_format_is_a_config_error() {
    let d = scratch("combo");
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    for (t, f) in [
        ("ps4", "executable"),
        ("host", "pkg"),
        ("ps4", "ppb"),
        ("wasm", "pkg"),
    ] {
        let r = pipeline::build(&request(&fixtures().join("minimal-scene"), &out, t, f));
        assert_failed(&r, &out, ExitClass::Config, StageId::S00, "PAELLA-CONFIG");
    }
}

#[test]
fn malformed_identity_is_refused_with_every_field_named() {
    let d = scratch("identity");
    let app = app_copy("minimal-scene", &d);
    let m = std::fs::read_to_string(app.join("paella.toml"))
        .unwrap()
        .replace(
            "IV0000-PAEL00001_00-PAELLAMINSCENE01",
            "IV0000-PAEL00009_00-short",
        )
        .replace("version = \"01.00\"", "version = \"1.0\"");
    std::fs::write(app.join("paella.toml"), m).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let r = pipeline::build(&request(&app, &out, "ps4", "pkg"));
    assert_failed(&r, &out, ExitClass::Config, StageId::S00, "PAELLA-CONFIG");
    let all = r.to_json();
    assert!(
        all.contains("app.content_id") && all.contains("app.version"),
        "both bad fields named: {all}"
    );
}

#[test]
fn unknown_manifest_fields_are_refused() {
    let d = scratch("unknown-field");
    let app = app_copy("minimal-scene", &d);
    let m = std::fs::read_to_string(app.join("paella.toml"))
        .unwrap()
        .replace("[source]", "[source]\nshell = \"rm -rf /\"");
    std::fs::write(app.join("paella.toml"), m).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let r = pipeline::build(&request(&app, &out, "ps4", "bundle"));
    assert_failed(&r, &out, ExitClass::Config, StageId::S00, "PAELLA-CONFIG");
}

#[test]
fn a_changed_identity_needs_explicit_migration() {
    let d = scratch("migrate");
    let app = app_copy("minimal-scene", &d);
    let lock = std::fs::read_to_string(app.join("paella-identity.lock"))
        .unwrap()
        .replace(
            "IV0000-PAEL00001_00-PAELLAMINSCENE01",
            "IV0000-PAEL00001_00-PAELLAOLDNAME001",
        );
    std::fs::write(app.join("paella-identity.lock"), lock).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let r = pipeline::build(&request(&app, &out, "ps4", "pkg"));
    assert_failed(&r, &out, ExitClass::Config, StageId::S00, "PAELLA-CONFIG");
    assert!(r.to_json().contains("--migrate-identity"));
}

#[test]
fn unwritable_and_unsafe_output_roots_are_refused() {
    let d = scratch("unwritable");
    let out = d.join("ro");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o555)).unwrap();
    let r = pipeline::build(&request(
        &fixtures().join("minimal-scene"),
        &out,
        "ps4",
        "bundle",
    ));
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(r.exit_code, ExitClass::Config.code(), "{}", r.to_text());
    assert_eq!(r.failed_stage, Some(StageId::S00));
    assert!(
        r.report_dir.is_none(),
        "nowhere to write: the report goes to stderr only"
    );
    // A symlink as the output root, and the app directory itself.
    let link = d.join("link");
    std::os::unix::fs::symlink(&out, &link).unwrap();
    for bad in [link.as_path(), &fixtures().join("minimal-scene")] {
        let r = pipeline::build(&request(
            &fixtures().join("minimal-scene"),
            bad,
            "ps4",
            "bundle",
        ));
        assert_eq!(
            (r.exit_code, r.failed_stage),
            (2, Some(StageId::S00)),
            "{}",
            r.to_text()
        );
    }
}

// ---------------------------------------------------------------- S01 ---

fn profile_for_root(d: &Path, root: &Path) -> PathBuf {
    let p = d.join("toolchain.toml");
    std::fs::write(&p, format!(
        "schema = \"paella-toolchain/1\"\npins = \"openorbis-v0.5.4\"\nopenorbis_root = \"{}\"\nclang = \"/nonexistent/clang\"\nclangxx = \"/nonexistent/clang++\"\nld_lld = \"/nonexistent/ld.lld\"\nopenssl11_lib_dir = \"/nonexistent\"\n",
        root.display())).unwrap();
    p
}

#[test]
fn an_absent_sdk_fails_preflight() {
    let d = scratch("absent-sdk");
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut req = request(&fixtures().join("minimal-scene"), &out, "ps4", "pkg");
    req.toolchain_profile = Some(profile_for_root(&d, &d.join("no-such-root")));
    let r = pipeline::build(&req);
    assert_failed(
        &r,
        &out,
        ExitClass::Toolchain,
        StageId::S01,
        "PAELLA-TOOLCHAIN",
    );
    // A profile path that does not exist at all.
    req.toolchain_profile = Some(d.join("missing.toml"));
    let r = pipeline::build(&req);
    assert_failed(
        &r,
        &out,
        ExitClass::Toolchain,
        StageId::S01,
        "PAELLA-TOOLCHAIN",
    );
}

#[test]
fn a_headers_only_checkout_or_broken_tools_fail_preflight() {
    let d = scratch("headers-only");
    let root = d.join("PS4Toolchain");
    std::fs::create_dir_all(root.join("include/orbis")).unwrap();
    std::fs::write(root.join("include/orbis/libkernel.h"), "/* header */").unwrap();
    std::fs::create_dir_all(root.join("bin/linux")).unwrap();
    for t in ["create-fself", "create-gp4", "PkgTool.Core", "readoelf"] {
        let p = root.join("bin/linux").join(t);
        std::fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut req = request(&fixtures().join("minimal-scene"), &out, "ps4", "pkg");
    req.toolchain_profile = Some(profile_for_root(&d, &root));
    let r = pipeline::build(&req);
    assert_failed(
        &r,
        &out,
        ExitClass::Toolchain,
        StageId::S01,
        "PAELLA-TOOLCHAIN",
    );
    let j = r.to_json();
    assert!(
        j.contains("link.x") || j.contains("pin"),
        "names what is missing: {j}"
    );
}

#[test]
fn insufficient_disk_is_an_environment_failure() {
    let d = scratch("disk");
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut req = request(&fixtures().join("minimal-scene"), &out, "ps4", "bundle");
    req.min_disk = u64::MAX / 2;
    let r = pipeline::build(&req);
    assert_failed(&r, &out, ExitClass::Env, StageId::S01, "PAELLA-ENV");
}

// ---------------------------------------------------------------- S02 ---

fn scene_case(name: &str, edit: impl Fn(String) -> String) -> (Report, PathBuf) {
    let d = scratch(name);
    let app = app_copy("minimal-scene", &d);
    let src = std::fs::read_to_string(app.join("app.gscene")).unwrap();
    std::fs::write(app.join("app.gscene"), edit(src)).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    (pipeline::build(&request(&app, &out, "ps4", "bundle")), out)
}

#[test]
fn a_syntax_error_reports_its_source_span() {
    let (r, out) = scene_case("syntax", |s| s.replace("fill: #181c28;", "fill: #181c2;"));
    assert_failed(
        &r,
        &out,
        ExitClass::Frontend,
        StageId::S02,
        "PAELLA-FRONTEND",
    );
    let d = r.diagnostics.iter().find(|d| d.root_cause).unwrap();
    let span = d.source.as_ref().expect("source span");
    assert_eq!(span.line, 5);
    assert!(span.path.ends_with("app.gscene"));
}

#[test]
fn an_unsupported_feature_names_the_capability() {
    // Dynamic text from state: canonical Goya, outside pollo-static/1.
    let (r, out) = scene_case("unsupported", |s| {
        s
        .replace("  @cell root {", "  @state { servings: int = 0 session; }\n  @cell root {")
        .replace("@button serve { id: \"serve\";",
            "@cell count { id: \"count\"; position_p: (0, 0, 0); extent_p: (0.1, 0.1, 0); text: \"Served: \"; text-from: state.servings; }\n    @button serve { id: \"serve\";")
    });
    assert_failed(
        &r,
        &out,
        ExitClass::Frontend,
        StageId::S02,
        "PAELLA-FRONTEND",
    );
    let d = r.diagnostics.iter().find(|d| d.root_cause).unwrap();
    assert!(d.capability.is_some(), "capability named: {d:?}");
    assert!(d.source.is_some());
}

#[test]
fn duplicate_ids_are_refused() {
    let (r, out) = scene_case("duplicate", |s| {
        s.replace("id: \"row.saffron\"", "id: \"row.rice\"")
    });
    assert_failed(
        &r,
        &out,
        ExitClass::Frontend,
        StageId::S02,
        "PAELLA-FRONTEND",
    );
}

// ---------------------------------------------------------------- S03 ---

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_missing_or_wrong_icon_is_an_asset_failure() {
    // Only a package uses the icon; S01 admits the toolchain first.
    let d = scratch("icon");
    let app = app_copy("minimal-scene", &d);
    std::fs::remove_file(app.join("icon0.png")).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let r = pipeline::build(&request(&app, &out, "ps4", "pkg"));
    assert_failed(&r, &out, ExitClass::Asset, StageId::S03, "PAELLA-ASSET");
    // A file that is not a 512x512 PNG.
    std::fs::write(app.join("icon0.png"), b"GIF89a not a png").unwrap();
    let r = pipeline::build(&request(&app, &out, "ps4", "pkg"));
    assert_failed(&r, &out, ExitClass::Asset, StageId::S03, "PAELLA-ASSET");
}

#[test]
fn an_icon_path_escaping_the_app_is_refused() {
    let d = scratch("escape");
    let app = app_copy("minimal-scene", &d);
    std::fs::write(d.join("outside.png"), b"x").unwrap();
    std::os::unix::fs::symlink(d.join("outside.png"), app.join("link.png")).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    for icon in ["../outside.png", "link.png", "/etc/passwd"] {
        let m = std::fs::read_to_string(fixtures().join("minimal-scene/paella.toml"))
            .unwrap()
            .replace("icon = \"icon0.png\"", &format!("icon = \"{icon}\""));
        std::fs::write(app.join("paella.toml"), m).unwrap();
        let r = pipeline::build(&request(&app, &out, "ps4", "bundle"));
        assert!(
            r.exit_code == ExitClass::Config.code() || r.exit_code == ExitClass::Asset.code(),
            "{icon}: {}",
            r.to_text()
        );
        assert!(packages_under(&out).is_empty());
    }
}

#[test]
fn a_font_that_does_not_match_its_pin_is_refused() {
    let d = scratch("font");
    let app = app_copy("minimal-scene", &d);
    let m = std::fs::read_to_string(app.join("paella.toml"))
        .unwrap()
        .replace(
            "ae7b7855e115a5966d8b1b3f80f254ccc117ec86f9965e202ee2940453837280",
            &"0".repeat(64),
        );
    std::fs::write(app.join("paella.toml"), m).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let r = pipeline::build(&request(&app, &out, "ps4", "bundle"));
    assert_failed(&r, &out, ExitClass::Asset, StageId::S03, "PAELLA-ASSET");
}

// ------------------------------------------------- deadlines, cancel ---

#[test]
fn the_total_deadline_stops_the_build() {
    let d = scratch("timeout");
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut req = request(&fixtures().join("minimal-scene"), &out, "ps4", "bundle");
    req.total_timeout = Duration::from_millis(300);
    let r = pipeline::build(&req);
    assert_eq!(r.exit_code, ExitClass::Timeout.code(), "{}", r.to_text());
    assert!(packages_under(&out).is_empty());
    assert!(r.check_invariants().is_ok());
    assert!(
        !out.read_dir()
            .unwrap()
            .flatten()
            .any(|e| pipeline::is_build_id(&e.file_name().to_string_lossy())),
        "nothing published"
    );
}

#[test]
fn sigint_cancels_without_publishing() {
    let d = scratch("cancel");
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_paella"))
        .args(["build"])
        .arg(fixtures().join("minimal-scene"))
        .args(["--target", "ps4", "--format", "bundle", "--json", "--out"])
        .arg(&out)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(800));
    // SAFETY: signalling our own child.
    unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
    let st = child.wait().unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(child.stdout.as_mut().unwrap(), &mut s).unwrap();
    assert_eq!(st.code(), Some(ExitClass::Cancel.code()), "report: {s}");
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["outcome"], "BUILD_FAILED");
    assert!(v["report_dir"].as_str().unwrap().contains("/failed/"));
    assert!(
        !out.read_dir()
            .unwrap()
            .flatten()
            .any(|e| pipeline::is_build_id(&e.file_name().to_string_lossy())),
        "nothing published"
    );
}

// ------------------------------------------------------ publication ---

#[test]
fn parallel_builds_get_separate_ids_and_both_publish_cleanly() {
    let d = scratch("parallel");
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let reqs: Vec<Request> = (0..3)
        .map(|_| request(&fixtures().join("minimal-scene"), &out, "ps4", "bundle"))
        .collect();
    let reports: Vec<Report> = std::thread::scope(|s| {
        let hs: Vec<_> = reqs
            .iter()
            .map(|r| s.spawn(move || pipeline::build(r)))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut ids: Vec<_> = reports.iter().map(|r| r.build_id.clone()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 3);
    let mut first_plan = None;
    for r in &reports {
        assert_eq!(r.outcome, Outcome::OutputReady, "{}", r.to_text());
        let dir = PathBuf::from(r.report_dir.as_ref().unwrap());
        let plan = std::fs::read(dir.join("evidence/gamepad.json")).unwrap();
        let header = std::fs::read(dir.join("evidence/goya_gamepad.h")).unwrap();
        let info: serde_json::Value = serde_json::from_slice(&plan).unwrap();
        assert_eq!(info["initial"], "rice");
        assert_eq!(info["targets"].as_array().unwrap().len(), 4);
        assert_eq!(info["adapter_sha256"], paella::util::sha256_bytes(&header));
        assert_eq!(first_plan.get_or_insert_with(|| plan.clone()), &plan);
        let sums = std::fs::read_to_string(dir.join("checksums.sha256")).unwrap();
        for line in sums.lines() {
            let (hash, name) = line.split_once("  ").unwrap();
            let bytes = std::fs::read(dir.join(name)).unwrap();
            assert_eq!(
                paella::util::sha256_bytes(&bytes),
                hash,
                "{name} in {}",
                dir.display()
            );
        }
    }
    assert!(
        std::fs::read_dir(out.join(".paella/staging"))
            .map(|d| d.count())
            .unwrap_or(0)
            == 0,
        "staging cleaned"
    );
}

#[test]
fn verify_rejects_forged_and_truncated_files() {
    let d = scratch("verify");
    let forged = d.join("FORGED-1.00.pkg");
    std::fs::write(&forged, b"\x7fCNTthis is not a package at all").unwrap();
    let r = pipeline::verify_file(&forged, None);
    assert_eq!(
        (r.outcome, r.exit_code),
        (Outcome::VerifyFailed, ExitClass::Verify.code())
    );
    let zip = d.join("renamed.pkg");
    std::fs::write(&zip, b"PK\x03\x04 a zip renamed").unwrap();
    assert_eq!(
        pipeline::verify_file(&zip, None).exit_code,
        ExitClass::Verify.code()
    );
}

// ------------------------------------- toolchain-backed (run with --ignored) ---

const NEEDS_TC: &str = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored";

fn script(d: &Path, name: &str, body: &str) -> PathBuf {
    let p = d.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn real_tool(name: &str) -> PathBuf {
    let (profile, src) = paella::toolchain::resolve_profile(None).expect(NEEDS_TC);
    let (tc, checks) = paella::toolchain::admit(&profile, src, &std::env::temp_dir());
    let tc = tc.unwrap_or_else(|| panic!("toolchain not admitted: {checks:?}"));
    match name {
        "PkgTool.Core" => tc.pkgtool,
        "create-gp4" => tc.create_gp4,
        "create-fself" => tc.create_fself,
        _ => unreachable!(),
    }
}

fn doubled(name: &str, fixture: &str, tool: &str, body: &str) -> (Report, PathBuf) {
    let d = scratch(name);
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut req = request(&fixtures().join(fixture), &out, "ps4", "pkg");
    req.tool_doubles = vec![(
        tool.to_string(),
        script(
            &d,
            "double",
            &body.replace("REAL", &real_tool(tool).display().to_string()),
        ),
    )];
    (pipeline::build(&req), out)
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn converter_success_without_output() {
    let (r, out) = doubled("fself-empty", "native-control", "create-fself", "exit 0");
    assert_failed(&r, &out, ExitClass::Exec, StageId::S06, "PAELLA-EXEC");
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn packaging_tool_nonzero() {
    let (r, out) = doubled("pkg-nonzero", "native-control", "PkgTool.Core",
        "if [ \"$1\" = pkg_build ]; then echo 'simulated failure' >&2; exit 3; fi\nexec REAL \"$@\"");
    assert_failed(&r, &out, ExitClass::Pkg, StageId::S09, "PAELLA-PKG");
    assert!(
        r.to_json().contains("simulated failure"),
        "real stderr carried"
    );
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn packaging_tool_success_without_output() {
    let (r, out) = doubled(
        "pkg-silent",
        "native-control",
        "PkgTool.Core",
        "if [ \"$1\" = pkg_build ]; then exit 0; fi\nexec REAL \"$@\"",
    );
    assert_failed(&r, &out, ExitClass::Pkg, StageId::S09, "PAELLA-PKG");
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_forged_package_is_never_promoted() {
    let (r, out) = doubled("pkg-forged", "native-control", "PkgTool.Core",
        "if [ \"$1\" = pkg_build ]; then printf '\\177CNTforged' > \"$3/IV0000-PAEL00002_00-PAELLACONTROL001.pkg\"; exit 0; fi\nexec REAL \"$@\"");
    assert_failed(&r, &out, ExitClass::Verify, StageId::S10, "PAELLA-VERIFY");
    assert_eq!(r.package_validation, "FAILED");
    let failed = PathBuf::from(r.report_dir.unwrap());
    assert!(
        failed
            .join("private/IV0000-PAEL00002_00-PAELLACONTROL001.pkg.UNVERIFIED")
            .exists(),
        "candidate kept privately"
    );
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_truncated_package_fails_verification() {
    let (r, out) = doubled("pkg-truncated", "native-control", "PkgTool.Core",
        "if [ \"$1\" = pkg_build ]; then REAL \"$@\" || exit $?; f=\"$3/IV0000-PAEL00002_00-PAELLACONTROL001.pkg\"; head -c 300000 \"$f\" > \"$f.t\" && mv \"$f.t\" \"$f\"; exit 0; fi\nexec REAL \"$@\"");
    assert_failed(&r, &out, ExitClass::Verify, StageId::S10, "PAELLA-VERIFY");
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn an_extra_file_in_the_package_is_caught() {
    // The tool packs a file Paella never staged.
    let (r, out) = doubled("pkg-extra", "native-control", "PkgTool.Core",
        "if [ \"$1\" = pkg_build ]; then mkdir -p assets/misc && echo extra > assets/misc/extra.txt; sed -i 's#<files img_no=\"0\">#<files img_no=\"0\"><file targ_path=\"assets/misc/extra.txt\" orig_path=\"assets/misc/extra.txt\" />#' \"$2\"; fi\nexec REAL \"$@\"");
    assert_failed(&r, &out, ExitClass::Verify, StageId::S10, "PAELLA-VERIFY");
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_gp4_with_the_wrong_identity_is_refused() {
    let (r, out) = doubled("gp4-identity", "native-control", "create-gp4",
        "REAL \"$@\" || exit $?\nsed -i 's/PAEL00002_00-PAELLACONTROL001/PAEL00002_00-PAELLAIMPOSTOR01/' pkg.gp4");
    assert_failed(&r, &out, ExitClass::Gp4, StageId::S08, "PAELLA-GP4");
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn an_unknown_symbol_is_a_link_failure_naming_it() {
    let d = scratch("link");
    let app = app_copy("native-control", &d);
    let src = std::fs::read_to_string(app.join("main.c"))
        .unwrap()
        .replace(
        "int main(void) {",
        "extern int paella_no_such_symbol(void);\nint main(void) {\n    paella_no_such_symbol();",
    );
    std::fs::write(app.join("main.c"), src).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let r = pipeline::build(&request(&app, &out, "ps4", "pkg"));
    assert_failed(&r, &out, ExitClass::Link, StageId::S05, "PAELLA-LINK");
    assert!(r.to_json().contains("paella_no_such_symbol"));
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_compile_error_is_reported_from_the_compiler() {
    let d = scratch("compile");
    let app = app_copy("native-control", &d);
    std::fs::write(
        app.join("main.c"),
        "int main(void) { return undeclared_thing; }\n",
    )
    .unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let r = pipeline::build(&request(&app, &out, "ps4", "pkg"));
    assert_failed(&r, &out, ExitClass::Compile, StageId::S04, "PAELLA-COMPILE");
    assert!(r.to_json().contains("undeclared_thing"));
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_host_object_is_refused_at_compilation() {
    let d = scratch("host-object");
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut req = request(&fixtures().join("native-control"), &out, "ps4", "pkg");
    let cc = script(&d, "cc", "o=''; prev=''; for a in \"$@\"; do [ \"$prev\" = -o ] && o=\"$a\"; prev=\"$a\"; done\nexec /usr/bin/cc -c -x c /dev/null -o \"$o\"");
    req.tool_doubles = vec![("clang".into(), cc)];
    let r = pipeline::build(&req);
    assert_failed(&r, &out, ExitClass::Compile, StageId::S04, "PAELLA-COMPILE");
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_failed_rebuild_keeps_the_last_known_good_package() {
    let d = scratch("lkg");
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let good = pipeline::build(&request(
        &fixtures().join("native-control"),
        &out,
        "ps4",
        "pkg",
    ));
    assert_eq!(good.outcome, Outcome::PackageReady, "{}", good.to_text());
    let pkg = good.package.clone().unwrap();
    let lkg =
        std::fs::read_to_string(out.join("LAST_KNOWN_GOOD.IV0000-PAEL00002_00-PAELLACONTROL001"))
            .unwrap();
    let mut req = request(&fixtures().join("native-control"), &out, "ps4", "pkg");
    req.tool_doubles = vec![(
        "PkgTool.Core".into(),
        script(
            &d,
            "double",
            &format!(
                "if [ \"$1\" = pkg_build ]; then exit 9; fi\nexec {} \"$@\"",
                real_tool("PkgTool.Core").display()
            ),
        ),
    )];
    let bad = pipeline::build(&req);
    assert_eq!(bad.exit_code, ExitClass::Pkg.code());
    assert_eq!(
        std::fs::read_to_string(out.join("LAST_KNOWN_GOOD.IV0000-PAEL00002_00-PAELLACONTROL001"))
            .unwrap(),
        lkg
    );
    assert_eq!(
        paella::util::sha256_file(Path::new(&pkg.path)).unwrap(),
        pkg.sha256,
        "the good package is untouched"
    );
    assert_eq!(packages_under(&out), vec![PathBuf::from(&pkg.path)]);
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn test_doubles_can_never_produce_a_deliverable() {
    // A double that behaves exactly like the real tool still cannot publish.
    let (r, out) = doubled(
        "double-guard",
        "native-control",
        "create-gp4",
        "exec REAL \"$@\"",
    );
    assert_eq!(r.exit_code, ExitClass::Internal.code(), "{}", r.to_text());
    assert_eq!(r.failed_stage, Some(StageId::S11));
    assert!(packages_under(&out).is_empty());
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn three_clean_builds_are_byte_identical() {
    // SOURCE_DATE_EPOCH reaches the build through the CLI's environment.
    let d = scratch("repro");
    let mut hashes = Vec::new();
    for fixture in ["native-control", "minimal-scene"] {
        let mut set = Vec::new();
        for i in 0..3 {
            let out = d.join(format!("{fixture}-{i}"));
            let o = std::process::Command::new(env!("CARGO_BIN_EXE_paella"))
                .args(["build"])
                .arg(fixtures().join(fixture))
                .args(["--json", "--out"])
                .arg(&out)
                .env("SOURCE_DATE_EPOCH", "1797465600")
                .output()
                .unwrap();
            let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
            assert_eq!(
                v["outcome"],
                "PACKAGE_READY",
                "{}",
                String::from_utf8_lossy(&o.stderr)
            );
            set.push(v["package"]["sha256"].as_str().unwrap().to_string());
        }
        set.dedup();
        assert_eq!(set.len(), 1, "{fixture}: {set:?}");
        hashes.push(set.remove(0));
    }
    eprintln!("reproducible package hashes: {hashes:?}");
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_corrupt_probe_cache_is_discarded_and_reprobed() {
    let d = scratch("cache");
    let cache = d.join("cache");
    let run = || {
        std::process::Command::new(env!("CARGO_BIN_EXE_paella"))
            .args(["doctor", "--target", "ps4", "--json"])
            .env("PAELLA_CACHE_DIR", &cache)
            .output()
            .unwrap()
    };
    let first = run();
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let probes: Vec<_> = std::fs::read_dir(cache.join("probes"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(probes.len(), 1);
    std::fs::write(&probes[0], b"{ \"not\": \"a sealed probe record\" ").unwrap();
    let second = run();
    assert_eq!(
        second.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let text = String::from_utf8_lossy(&second.stdout);
    assert!(
        text.contains("compiled, linked, converted, packaged and verified"),
        "re-probed, not trusted: {text}"
    );
}
