use std::ffi::OsString;
use std::path::PathBuf;

fn run(args: &[&str]) -> emperor::orchestrate::Run {
    let mut full = vec![OsString::from("emperor")];
    full.extend(args.iter().map(OsString::from));
    emperor::cli::execute(&full)
}

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../sash/fixtures")
        .join(name);
    let path = path.canonicalize().expect("fixture");
    path.display().to_string()
}

#[test]
fn check_counter_exits_zero_and_names_the_profile() {
    let scene = fixture("interactive-counter.gscene");
    let run = run(&[
        "check",
        &scene,
        "--target",
        "x86_64-unknown-linux-gnu",
        "--format",
        "json",
    ]);
    assert_eq!(run.code, 0, "{}", run.text);
    assert_eq!(run.json["compiler"], "emperor");
    assert_eq!(run.json["directive"], "GY-EMP-001");
    let stages = run.json["stages"].as_array().expect("stages");
    assert_eq!(stages.len(), 13);
    assert_eq!(stages[5]["status"], "PASS");
    assert_eq!(stages[6]["status"], "NOT_APPLICABLE");
    assert_eq!(stages[11]["status"], "BLOCKED");
    assert!(stages.iter().all(|stage| stage["status"] != "blocked"));
}

#[test]
fn static_scene_is_a_source_error() {
    let scene = fixture("static-window.gscene");
    let run = run(&["check", &scene, "--target", "x86_64-unknown-linux-gnu"]);
    assert_eq!(run.code, 1, "{}", run.text);
    assert_eq!(run.json["diagnostic"], "SASH-CAP");
}

#[test]
fn musl_target_is_blocked() {
    let scene = fixture("interactive-counter.gscene");
    let run = run(&["check", &scene, "--target", "x86_64-unknown-linux-musl"]);
    assert_eq!(run.code, 3, "{}", run.text);
    let stages = run.json["stages"].as_array().expect("stages");
    assert!(stages
        .iter()
        .all(|stage| stage["status"] != "PASS" || stage["id"].as_u64().unwrap() < 5));
    assert_eq!(stages[4]["status"], "BLOCKED");
}

#[test]
fn vatican_scene_build_cannot_bypass_the_native_target_gate() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("counter.gscene");
    let out = dir.path().join("out");
    std::fs::write(&scene, include_str!("../../goya-vatican/tests/golden/counter.gscene")).unwrap();
    let run = run(&["build", scene.to_str().unwrap(), "--out", out.to_str().unwrap(), "--target", "x86_64-unknown-linux-musl"]);
    assert_eq!(run.code, 3, "{}", run.text);
    assert!(!out.join("App").exists());
}

#[test]
fn unknown_target_is_rejected() {
    let scene = fixture("interactive-counter.gscene");
    let run = run(&["check", &scene, "--target", "wasm32-unknown-unknown"]);
    assert_eq!(run.code, 1, "{}", run.text);
}

#[test]
fn parent_directory_output_is_rejected() {
    let scene = fixture("interactive-counter.gscene");
    let run = run(&["build", &scene, "--out", "dist/../escape"]);
    assert_eq!(run.code, 1, "{}", run.text);
    assert_eq!(run.json["diagnostic"], "EMP-PATH");
}

#[test]
fn benchmark_without_a_build_directory_is_a_static_failure() {
    let scene = fixture("interactive-counter.gscene");
    // benchmark is a directory command: a scene path is treated as a build
    // directory, which has no build-report.json, so this is EMP-ELF, not a
    // silently skipped benchmark.
    let run = run(&["benchmark", &scene]);
    assert_eq!(run.code, 4, "{}", run.text);
    assert_eq!(run.json["diagnostic"], "EMP-ELF");
    let rendered = run.json.to_string();
    assert!(!rendered.contains("150 ms"));
}

#[test]
fn benchmark_requires_a_build_directory() {
    let missing = run(&["benchmark"]);
    assert_eq!(missing.code, 2, "{}", missing.text);
    assert_eq!(missing.json["diagnostic"], "EMP-USAGE");
}

/// A real release build plus the measured runs (1 warmup + 5 per benchmark)
/// takes roughly a minute on this host; that cost is accepted so the numbers
/// below are genuine measurements of a genuine artifact, not fixtures.
#[test]
fn benchmark_measures_oracle_and_elf_latency_with_machine_context() {
    let scene = fixture("interactive-counter.gscene");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("benchmark-counter");
    let out_str = out.display().to_string();
    let build = run(&[
        "build",
        &scene,
        "--out",
        &out_str,
        "--release",
        "--target",
        "x86_64-unknown-linux-gnu",
    ]);
    // Exit 3: the post-build smoke run is BLOCKED without a display.
    assert!(matches!(build.code, 0 | 3), "{}", build.text);

    let bench = run(&[
        "benchmark",
        &out_str,
        "--target",
        "x86_64-unknown-linux-gnu",
        "--format",
        "json",
    ]);
    assert_eq!(bench.code, 0, "{}", bench.text);
    assert_eq!(bench.json["benchmark_scope"], "local-host");
    assert_eq!(bench.json["operation"], "benchmark");

    let oracle = &bench.json["oracle_latency"];
    let oracle_runs = oracle["runs_seconds"].as_array().expect("oracle runs");
    assert_eq!(oracle_runs.len(), 5);
    assert!(oracle["min_seconds"].as_f64().expect("min") > 0.0);
    assert!(oracle["median_seconds"].as_f64().expect("median") > 0.0);
    assert!(oracle["mean_seconds"].as_f64().expect("mean") > 0.0);
    let elf = &bench.json["elf_verification_latency"];
    let elf_runs = elf["runs_seconds"].as_array().expect("elf runs");
    assert_eq!(elf_runs.len(), 5);
    assert_eq!(elf["in_process"], true);

    let context = &bench.json["context"];
    let cpu = context["cpu_model"].as_str().unwrap_or("");
    assert!(!cpu.is_empty(), "cpu model context: {}", context);
    assert_ne!(context["cores"].as_u64(), Some(0));
    let rustc = context["rustc"].as_str().unwrap_or("");
    assert!(rustc.starts_with("rustc "), "rustc context: {rustc}");

    // Frame rate is measured only from presented frames of a live pump on
    // a ready display; without one it is BLOCKED with a reason, never
    // estimated.
    let frame_rate = &bench.json["frame_rate"];
    match frame_rate["status"].as_str() {
        Some("MEASURED") => {
            let runs = frame_rate["runs_fps"].as_array().expect("fps runs");
            assert!(!runs.is_empty(), "{frame_rate}");
            assert_eq!(frame_rate["runs"].as_u64(), Some(runs.len() as u64));
            assert_eq!(frame_rate["frames_per_run"], 120);
            assert!(runs.iter().all(|fps| fps.as_f64().is_some_and(|v| v > 0.0)));
        }
        Some("BLOCKED") => {
            let reason = frame_rate["reason"].as_str().unwrap_or("");
            assert!(!reason.is_empty(), "{frame_rate}");
        }
        other => panic!("unexpected frame_rate status {other:?}: {frame_rate}"),
    }
    let smoke = &bench.json["smoke_latency"];
    if smoke.get("runs_seconds").is_some() {
        assert_eq!(
            smoke["runs_seconds"].as_array().expect("smoke runs").len(),
            5
        );
    } else {
        assert_eq!(smoke["status"], "BLOCKED");
    }

    let stages = bench.json["stages"].as_array().expect("stages");
    assert_eq!(stages.len(), 13);
    assert_eq!(stages[10]["name"], "static-verification");
    assert_eq!(stages[10]["status"], "PASS");
    assert_eq!(stages[11]["name"], "runtime-conformance");
    assert_eq!(stages[11]["status"], "PASS");
    assert_eq!(stages[12]["status"], "BLOCKED");
    for stage in stages.iter().take(10) {
        assert_eq!(stage["status"], "NOT_APPLICABLE", "{}", stage["name"]);
    }
}

#[test]
fn interaction_suite_dispatches_the_admitted_counter() {
    let scene = fixture("interactive-counter.gscene");
    let run = run(&["test", &scene, "--suite", "interaction"]);
    assert_eq!(run.code, 0, "{}", run.text);
    assert_eq!(run.json["count"].as_i64(), Some(3));
    assert_eq!(run.json["revision"].as_u64(), Some(2));
    assert_eq!(run.json["edit"], "2");
    assert_eq!(run.json["focus"], "button");
    assert_eq!(run.json["paste_ignored"], true);
    assert_eq!(run.json["copy_allowed"], true);
    assert_eq!(run.json["paste_allowed"], false);
    assert_eq!(run.json["add_hit"], true);
    assert_eq!(run.json["rects_stable"], true);
    assert_eq!(run.json["space_activates"], true);
    let stages = run.json["stages"].as_array().expect("stages");
    assert_eq!(stages.len(), 13);
    for stage in stages.iter().take(6) {
        assert_eq!(stage["status"], "PASS");
    }
    for stage in stages.iter().skip(6) {
        assert_eq!(stage["status"], "NOT_APPLICABLE");
        assert_eq!(
            stage["detail"],
            "interaction suite is scripted dispatch, not a seat or compositor launch"
        );
    }
    assert_eq!(stages[11]["name"], "runtime-conformance");
    assert_ne!(stages[11]["status"], "PASS");
    assert!(!run.json.to_string().contains("150 ms"));
    assert!(!run.text.contains("wayland"));
}

#[test]
fn format_json_before_the_scene_keeps_one_positional() {
    let scene = fixture("interactive-counter.gscene");
    let run = run(&[
        "check",
        "--format",
        "json",
        &scene,
        "--target",
        "x86_64-unknown-linux-gnu",
    ]);
    assert_eq!(run.code, 0, "{}", run.text);
    assert_eq!(run.json["output"], "json");
    assert_eq!(run.json["compiler"], "emperor");
    assert_ne!(run.json["diagnostic"], "EMP-USAGE");
}

#[test]
fn format_json_does_not_swallow_the_package_format() {
    let ahead = run(&[
        "package",
        "--format",
        "json",
        "--format",
        "linux-archive",
        "missing-demo-a-package-dir",
    ]);
    assert_eq!(ahead.code, 4, "{}", ahead.text);
    assert_eq!(ahead.json["diagnostic"], "EMP-ELF");
    let behind = run(&[
        "package",
        "--format",
        "linux-archive",
        "--format",
        "json",
        "missing-demo-a-package-dir",
    ]);
    assert_eq!(behind.code, 4, "{}", behind.text);
    assert_eq!(behind.json["diagnostic"], "EMP-ELF");
    let swallowed = run(&["package", "--format", "json", "missing-demo-a-package-dir"]);
    assert_eq!(swallowed.code, 2, "{}", swallowed.text);
    assert_eq!(swallowed.json["diagnostic"], "EMP-USAGE");
    assert!(
        swallowed.text.contains("package requires --format"),
        "{}",
        swallowed.text
    );
}

#[test]
fn desktop_profile_rejects_unknown_and_duplicate_values() {
    let scene = fixture("interactive-counter.gscene");
    let unknown = run(&[
        "build",
        &scene,
        "--out",
        "/tmp/nebula-invalid",
        "--desktop",
        "gnome",
    ]);
    assert_eq!(unknown.code, 2);
    assert_eq!(unknown.json["diagnostic"], "EMP-USAGE");

    let duplicate = run(&[
        "build",
        &scene,
        "--out",
        "/tmp/nebula-invalid",
        "--desktop",
        "cosmic",
        "--desktop",
        "cosmic",
    ]);
    assert_eq!(duplicate.code, 2);
    assert_eq!(duplicate.json["diagnostic"], "EMP-USAGE");
}

#[test]
fn cosmic_desktop_build_requires_wayland_and_config_root_requires_profile() {
    let scene = fixture("interactive-counter.gscene");
    let x11 = run(&[
        "build",
        &scene,
        "--out",
        "/tmp/nebula-invalid",
        "--desktop",
        "cosmic",
        "--window",
        "kumimanu",
    ]);
    assert_eq!(x11.code, 2);
    assert_eq!(x11.json["diagnostic"], "EMP-USAGE");

    let config_without_profile = run(&[
        "build",
        &scene,
        "--out",
        "/tmp/nebula-invalid",
        "--config-root",
        "/tmp/nebula-config",
    ]);
    assert_eq!(config_without_profile.code, 2);
    assert_eq!(config_without_profile.json["diagnostic"], "EMP-USAGE");
}

/// The .deb path is exercised for real: a genuine build supplies the ELF and
/// desktop entry, dpkg-deb turns them into an archive, and dpkg-deb -I is run
/// back over the result so the control fields are read by dpkg itself rather
/// than trusted from our own JSON.
#[test]
fn package_deb_builds_a_real_debian_archive() {
    let scene = fixture("interactive-counter.gscene");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("deb-counter");
    let out_str = out.display().to_string();
    let build = run(&[
        "build",
        &scene,
        "--out",
        &out_str,
        "--target",
        "x86_64-unknown-linux-gnu",
    ]);
    // Exit 3: the post-build smoke run is BLOCKED without a display.
    assert!(matches!(build.code, 0 | 3), "{}", build.text);

    let packaged = run(&["package", "--format", "deb", &out_str]);
    assert_eq!(packaged.code, 0, "{}", packaged.text);
    let deb = packaged.json["deb"].as_str().expect("deb path");
    assert!(deb.ends_with("deb-counter.deb"), "{}", deb);
    let size = packaged.json["size_bytes"].as_u64().expect("size_bytes");
    assert!(size > 0, "size_bytes: {size}");
    let metadata = std::fs::metadata(deb).expect("deb metadata");
    assert_eq!(metadata.len(), size);
    assert!(metadata.len() > 0);

    let inspect = std::process::Command::new("dpkg-deb")
        .arg("-I")
        .arg(deb)
        .output()
        .expect("dpkg-deb -I");
    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let control = String::from_utf8_lossy(&inspect.stdout);
    assert!(control.contains("Package: emperor-counter"), "{}", control);
    assert!(
        control.contains(&format!("Version: {}", emperor::COMPILER_VERSION)),
        "{}",
        control
    );
    assert!(control.contains("Architecture: amd64"), "{}", control);
    assert!(
        control.contains("Maintainer: Emperor Compiler"),
        "{}",
        control
    );
    assert!(control.contains("Section: utils"), "{}", control);
    assert!(control.contains("Description:"), "{}", control);
}

#[test]
fn appimage_flatpak_and_rpm_stay_blocked() {
    for format in ["appimage", "flatpak", "rpm"] {
        let blocked = run(&["package", "--format", format, "missing-demo-a-package-dir"]);
        assert_eq!(blocked.code, 3, "{}: {}", format, blocked.text);
        assert_eq!(blocked.json["diagnostic"], "EMP-PACKAGE", "{}", format);
    }
    let appimage = run(&[
        "package",
        "--format",
        "appimage",
        "missing-demo-a-package-dir",
    ]);
    assert!(
        appimage.text.contains("no appimagetool on this host"),
        "{}",
        appimage.text
    );
    let flatpak = run(&[
        "package",
        "--format",
        "flatpak",
        "missing-demo-a-package-dir",
    ]);
    assert!(
        flatpak.text.contains("no flatpak-builder on this host"),
        "{}",
        flatpak.text
    );
    let rpm = run(&["package", "--format", "rpm", "missing-demo-a-package-dir"]);
    assert!(
        rpm.text.contains("no rpmbuild on this host"),
        "{}",
        rpm.text
    );
}

#[test]
fn window_backend_accepts_wayland_and_kumimanu_and_rejects_electron() {
    let scene = fixture("interactive-counter.gscene");
    let wayland = run(&[
        "check",
        &scene,
        "--window",
        "wayland",
        "--target",
        "x86_64-unknown-linux-gnu",
    ]);
    assert_eq!(wayland.code, 0, "{}", wayland.text);
    let kumimanu = run(&[
        "check",
        &scene,
        "--window",
        "kumimanu",
        "--target",
        "x86_64-unknown-linux-gnu",
    ]);
    assert_eq!(kumimanu.code, 0, "{}", kumimanu.text);
    assert_ne!(kumimanu.json["diagnostic"], "EMP-USAGE");
    let electron = run(&["check", &scene, "--window", "electron"]);
    assert_eq!(electron.code, 2, "{}", electron.text);
    assert_eq!(electron.json["diagnostic"], "EMP-USAGE");
    assert!(electron.text.contains("unknown window backend"));
    let duplicate = run(&[
        "check", &scene, "--window", "wayland", "--window", "kumimanu",
    ]);
    assert_eq!(duplicate.code, 2, "{}", duplicate.text);
    assert_eq!(duplicate.json["diagnostic"], "EMP-USAGE");
}

#[test]
fn desktop_sota_stays_blocked_and_unknown_suites_exit_2() {
    let scene = fixture("interactive-counter.gscene");
    let blocked = run(&["test", &scene, "--suite", "desktop-sota"]);
    assert_eq!(blocked.code, 3, "{}", blocked.text);
    assert!(!blocked.json.to_string().contains("150 ms"));
    let unknown = run(&["test", &scene, "--suite", "seat"]);
    assert_eq!(unknown.code, 2, "{}", unknown.text);
    let conformance = run(&["test", &scene, "--suite", "conformance"]);
    assert_eq!(conformance.code, 0, "{}", conformance.text);
    assert_eq!(conformance.json["count"].as_i64(), Some(1));
    assert_eq!(conformance.json["revision"].as_u64(), Some(1));
}

/// A real release build takes roughly thirty seconds on this host; that cost
/// is accepted so the qualification below runs against a genuine artifact
/// with a genuine build report, not a fixture.
#[test]
fn qualify_runs_static_checks_and_oracle_and_blocks_the_rest() {
    let scene = fixture("interactive-counter.gscene");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("qualify-counter");
    let out_str = out.display().to_string();
    let build = run(&[
        "build",
        &scene,
        "--out",
        &out_str,
        "--release",
        "--target",
        "x86_64-unknown-linux-gnu",
    ]);
    assert!(matches!(build.code, 0 | 3), "{}", build.text);

    let qualify = run(&[
        "qualify",
        &out_str,
        "--target",
        "x86_64-unknown-linux-gnu",
        "--format",
        "json",
    ]);
    assert_eq!(qualify.code, 0, "{}", qualify.text);
    assert_eq!(qualify.json["qualification_scope"], "local-release");
    let digest = qualify.json["artifact_sha256"].as_str().expect("sha256");
    assert_eq!(digest.len(), 64);
    assert_eq!(digest, build.json["artifact_sha256"]);
    assert!(qualify.json["oracle_stdout"]
        .as_str()
        .unwrap_or("")
        .contains("count=1"));
    let smoke = qualify.json["smoke"].as_str().unwrap_or("");
    assert!(smoke == "pass" || smoke == "blocked", "smoke: {smoke}");

    let stages = qualify.json["stages"].as_array().expect("stages");
    assert_eq!(stages.len(), 13);
    assert_eq!(stages[10]["name"], "static-verification");
    assert_eq!(stages[10]["status"], "PASS");
    assert_eq!(stages[12]["name"], "packaging-signing-release");
    // The multi-machine matrix, Windows parity, and signing never run here.
    assert_eq!(stages[12]["status"], "BLOCKED");
    for stage in stages.iter().take(10) {
        assert_eq!(stage["status"], "NOT_APPLICABLE", "{}", stage["name"]);
    }
    // runtime-conformance is PASS only when a display was actually reachable;
    // headless environments leave it BLOCKED, which still exits 0.
    let conformance = stages[11]["status"].as_str().unwrap_or("");
    assert!(
        conformance == "PASS" || conformance == "BLOCKED",
        "{}",
        conformance
    );
    if smoke == "blocked" {
        assert_eq!(conformance, "BLOCKED");
    } else {
        assert_eq!(conformance, "PASS");
    }

    let headless = std::process::Command::new(env!("CARGO_BIN_EXE_emperor"))
        .args(["qualify", &out_str, "--exercise", "--format", "json"])
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("qualify without a Wayland display");
    assert_eq!(headless.status.code(), Some(3));
    let report: serde_json::Value = serde_json::from_slice(&headless.stdout).expect("report");
    let exercise = &report["interaction_exercise"];
    assert_eq!(report["artifact_sha256"], digest);
    assert_eq!(exercise["headless_script"]["status"], "pass");
    assert_eq!(exercise["wayland_script"]["status"], "blocked");
    assert!(exercise["wayland_script"]["stdout"].is_null());
    assert_eq!(exercise["native_seat_input"]["status"], "not-exercised");
    assert_eq!(report["stages"][11]["status"], "BLOCKED");

    if smoke == "pass" {
        let qualified = run(&["qualify", &out_str, "--exercise"]);
        assert_eq!(qualified.code, 0, "{}", qualified.text);
        let exercise = &qualified.json["interaction_exercise"];
        assert_eq!(exercise["headless_script"]["status"], "pass");
        assert_eq!(exercise["wayland_script"]["status"], "pass");
        assert_eq!(exercise["native_seat_input"]["status"], "not-exercised");
    }
}

/// The statically linked scoped-C path, end to end: `emperor build`
/// hash-verifies and compiles a branching handler into the App's static
/// archive, and the built App runs it headlessly through the scene
/// runtime's stage-and-commit path. A refused transition (i64 overflow)
/// leaves the committed state untouched.
#[test]
fn scoped_c_app_builds_links_and_commits_branching_writes_headlessly() {
    let dir = tempfile::tempdir().unwrap();
    let unit = r#"
#include <stdint.h>
typedef struct { uint8_t enabled; int64_t value; } step_state;
typedef struct { int64_t delta; } step_input;
static int goya_checked_add(int64_t a, int64_t b, int64_t *r)
{
    if ((b > 0 && a > INT64_MAX - b) || (b < 0 && a < INT64_MIN - b))
        return 1;
    *r = a + b;
    return 0;
}
int step(step_state *state, const step_input *input);
int step(step_state *state, const step_input *input) {
    int64_t p_delta = input->delta;
    (void)p_delta;
    if (((int64_t)state->enabled) != 0) {
        int64_t t1;
        if (goya_checked_add(state->value, p_delta, &t1)) return 1;
        state->value = t1;
    }
    return 0;
}
"#;
    std::fs::write(dir.path().join("step.c"), unit).unwrap();
    let scene = format!(
        r#"@ontology scoped_cli {{
 @state {{ enabled: bool = true session; value: int = 0 session; }}
 @cell root {{ id: "root"; @input amount {{ id: "amount"; text: "1"; @iden {{ label: "Amount"; }} }} @button go {{ id: "go"; text: "Go"; }} }}
 @interaction step {{ id: "step"; trigger: button.go.activate; class: D1;
 state {{ read enabled: bool; read value: int; write value: int; }}
 input {{ delta: int from "amount"; }}
 scoped c {{ unit: "step.c"; entry: "step"; sha256: "{}"; pure: absent; }} }}
}}"#,
        emperor::sha256_hex(unit.as_bytes())
    );
    let scene_path = dir.path().join("scoped.gscene");
    std::fs::write(&scene_path, scene).unwrap();
    let out = dir.path().join("out");
    let out_str = out.display().to_string();

    // The post-build smoke run is BLOCKED (exit 3) without a Wayland
    // display; the build itself must still succeed.
    let build = run(&["build", scene_path.to_str().unwrap(), "--out", &out_str]);
    assert!(matches!(build.code, 0 | 3), "{}", build.text);
    assert_eq!(
        build.json["logic_sets"][0],
        serde_json::json!({ "interaction": "step", "selected": "scoped_c" }),
        "{}",
        build.text
    );
    let stages = build.json["stages"].as_array().expect("stages");
    assert!(stages.iter().any(|s| {
        s["status"] == "PASS"
            && s["detail"]
                .as_str()
                .is_some_and(|d| d.contains("scoped C interactions verified and compiled"))
    }), "{}", build.text);

    let app_report = |args: &[&str]| {
        let output = std::process::Command::new(out.join("App"))
            .args(args)
            .env_remove("WAYLAND_DISPLAY")
            .output()
            .expect("run the built scoped App");
        assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("app JSON report");
        report
    };

    // The enabled branch adds the bound input through the native
    // dispatcher and the write is committed only after execution succeeds.
    let added = app_report(&["--input", "amount=2", "--exercise", "O"]);
    assert_eq!(added["state"]["enabled"], true, "{}", added);
    assert_eq!(added["state"]["value"], 2, "{}", added);
    assert_eq!(
        added["errors"].as_array().map(Vec::len),
        Some(0),
        "{}",
        added
    );

    // The same binary refuses the overflow atomically: one committed
    // activation to i64::MAX, then a refused one that leaves it unchanged.
    let overflow = app_report(&[
        "--input",
        "amount=9223372036854775807",
        "--exercise",
        "OO",
    ]);
    assert_eq!(overflow["state"]["value"], 9223372036854775807i64, "{}", overflow);
    let errors = overflow["errors"].as_array().expect("errors array");
    assert_eq!(errors.len(), 1, "{}", overflow);
    assert!(
        errors[0].as_str().unwrap_or("").contains("arithmetic overflow"),
        "{}",
        overflow
    );
}

/// The pure fallback is real, not just declared: a scene mixing a scoped
/// unit (`pure: absent`) with an equivalent pure interaction
/// (`pure: equivalent`) links only the absent unit, and the built App runs
/// the equivalent one through the D1 VM — it must work although the native
/// dispatcher has no binding for it, and its writes must match its `set`
/// statements.
#[test]
fn mixed_scene_links_only_absent_units_and_falls_back_to_pure() {
    let dir = tempfile::tempdir().unwrap();
    let step_unit = r#"
#include <stdint.h>
typedef struct { uint8_t enabled; int64_t value; } step_state;
typedef struct { int64_t delta; } step_input;
static int goya_checked_add(int64_t a, int64_t b, int64_t *r)
{
    if ((b > 0 && a > INT64_MAX - b) || (b < 0 && a < INT64_MIN - b))
        return 1;
    *r = a + b;
    return 0;
}
int step(step_state *state, const step_input *input);
int step(step_state *state, const step_input *input) {
    int64_t p_delta = input->delta;
    (void)p_delta;
    if (((int64_t)state->enabled) != 0) {
        int64_t t1;
        if (goya_checked_add(state->value, p_delta, &t1)) return 1;
        state->value = t1;
    }
    return 0;
}
"#;
    // Same logic as the pure `set count = count + 1;` beside it.
    let mirror_unit = r#"
#include <stdint.h>
typedef struct { int64_t count; } mirror_state;
int mirror(mirror_state *state);
int mirror(mirror_state *state) { state->count = state->count + 1; return 0; }
"#;
    std::fs::write(dir.path().join("step.c"), step_unit).unwrap();
    std::fs::write(dir.path().join("mirror.c"), mirror_unit).unwrap();
    let scene = format!(
        r#"@ontology scoped_mixed {{
 @state {{ enabled: bool = true session; value: int = 0 session; count: int = 0 session; }}
 @cell root {{ id: "root"; @input amount {{ id: "amount"; text: "2"; @iden {{ label: "Amount"; }} }} @button go {{ id: "go"; text: "Go"; remote-digit: 1; }} @button bump {{ id: "bump"; text: "Bump"; remote-digit: 2; }} }}
 @interaction step {{ id: "step"; trigger: button.go.activate; class: D1;
 state {{ read enabled: bool; read value: int; write value: int; }}
 input {{ delta: int from "amount"; }}
 scoped c {{ unit: "step.c"; entry: "step"; sha256: "{}"; pure: absent; }} }}
 @interaction mirror {{ id: "mirror"; trigger: button.bump.activate; class: D1;
 state {{ read count: int; write count: int; }}
 input {{ }}
 scoped c {{ unit: "mirror.c"; entry: "mirror"; sha256: "{}"; pure: equivalent; }}
 set count = state.count + 1; }}
}}"#,
        emperor::sha256_hex(step_unit.as_bytes()),
        emperor::sha256_hex(mirror_unit.as_bytes())
    );
    let scene_path = dir.path().join("mixed.gscene");
    std::fs::write(&scene_path, scene).unwrap();
    let out = dir.path().join("out");
    let out_str = out.display().to_string();

    let build = run(&["build", scene_path.to_str().unwrap(), "--out", &out_str]);
    assert!(matches!(build.code, 0 | 3), "{}", build.text);
    let logic_sets = build.json["logic_sets"].as_array().expect("logic sets");
    let selected = |name: &str| {
        logic_sets
            .iter()
            .find(|s| s["interaction"] == name)
            .expect("interaction report")["selected"]
            .clone()
    };
    assert_eq!(selected("step"), "scoped_c", "{}", build.text);
    assert_eq!(selected("mirror"), "pure", "{}", build.text);
    // Only the absent unit is in the archive; the equivalent one is not.
    let manifest =
        std::fs::read_to_string(out.join("scoped-native").join("bindings.rs")).expect("manifest");
    assert!(manifest.contains(r#"name: "step""#), "{manifest}");
    assert!(!manifest.contains(r#"name: "mirror""#), "{manifest}");

    let output = std::process::Command::new(out.join("App"))
        .args(["--exercise", "12"])
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("run the built mixed App");
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("app JSON report");
    // Digit 1 fired the native step (0 + 2), digit 2 fired the pure mirror.
    assert_eq!(report["state"]["value"], 2, "{}", report);
    assert_eq!(report["state"]["count"], 1, "{}", report);
    assert_eq!(
        report["errors"].as_array().map(Vec::len),
        Some(0),
        "{}",
        report
    );
}
