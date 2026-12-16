//! The published JSON schemas are enforced against real reports and
//! manifests. The validator is deliberately small: the keywords the two
//! schemas use (type, const, enum, pattern, required, properties,
//! additionalProperties: false, items, minItems, maxItems, minimum,
//! minLength, maxLength, oneOf, $ref into $defs); an unknown keyword fails.

use paella::pipeline::{self, Request};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn schema(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(crate_dir().join("schemas").join(name)).unwrap())
        .unwrap()
}

fn type_ok(t: &str, v: &Value) -> bool {
    match t {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        other => panic!("unknown type {other}"),
    }
}

fn validate(root: &Value, s: &Value, v: &Value, at: &str, errs: &mut Vec<String>) {
    let s = match s.get("$ref").and_then(Value::as_str) {
        Some(r) => {
            let name = r
                .strip_prefix("#/$defs/")
                .unwrap_or_else(|| panic!("unsupported $ref {r}"));
            &root["$defs"][name]
        }
        None => s,
    };
    let obj = s.as_object().unwrap();
    for k in obj.keys() {
        assert!(
            [
                "$schema",
                "$id",
                "$defs",
                "$ref",
                "title",
                "description",
                "type",
                "const",
                "enum",
                "pattern",
                "required",
                "properties",
                "additionalProperties",
                "items",
                "minItems",
                "maxItems",
                "minimum",
                "minLength",
                "maxLength",
                "oneOf"
            ]
            .contains(&k.as_str()),
            "validator does not support keyword {k}"
        );
    }
    if let Some(t) = s.get("type") {
        let ok = match t {
            Value::String(t) => type_ok(t, v),
            Value::Array(ts) => ts.iter().any(|t| type_ok(t.as_str().unwrap(), v)),
            _ => panic!("bad type"),
        };
        if !ok {
            errs.push(format!("{at}: expected type {t}, got {v}"));
            return;
        }
    }
    if let Some(c) = s.get("const") {
        if c != v {
            errs.push(format!("{at}: expected {c}, got {v}"));
        }
    }
    if let Some(Value::Array(e)) = s.get("enum") {
        if !e.contains(v) {
            errs.push(format!("{at}: {v} not in {e:?}"));
        }
    }
    if let (Some(p), Some(text)) = (s.get("pattern").and_then(Value::as_str), v.as_str()) {
        if !regex::Regex::new(p).unwrap().is_match(text) {
            errs.push(format!("{at}: {text:?} does not match {p}"));
        }
    }
    if let Some(text) = v.as_str() {
        let n = text.chars().count() as u64;
        if s.get("minLength")
            .and_then(Value::as_u64)
            .is_some_and(|m| n < m)
            || s.get("maxLength")
                .and_then(Value::as_u64)
                .is_some_and(|m| n > m)
        {
            errs.push(format!("{at}: length {n} out of range"));
        }
    }
    if let (Some(m), Some(n)) = (s.get("minimum").and_then(Value::as_i64), v.as_i64()) {
        if n < m {
            errs.push(format!("{at}: {n} < {m}"));
        }
    }
    if let Some(Value::Array(alts)) = s.get("oneOf") {
        let passing = alts
            .iter()
            .filter(|a| {
                let mut e = Vec::new();
                validate(root, a, v, at, &mut e);
                e.is_empty()
            })
            .count();
        if passing != 1 {
            errs.push(format!("{at}: {passing} oneOf alternatives match"));
        }
    }
    if let Some(o) = v.as_object() {
        if let Some(Value::Array(req)) = s.get("required") {
            for r in req {
                if !o.contains_key(r.as_str().unwrap()) {
                    errs.push(format!("{at}: missing {r}"));
                }
            }
        }
        let props = s.get("properties").and_then(Value::as_object);
        for (k, val) in o {
            match props.and_then(|p| p.get(k)) {
                Some(ps) => validate(root, ps, val, &format!("{at}.{k}"), errs),
                None if s.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    errs.push(format!("{at}: unexpected field {k}"))
                }
                None => {}
            }
        }
    }
    if let Some(a) = v.as_array() {
        if s.get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| (a.len() as u64) < m)
            || s.get("maxItems")
                .and_then(Value::as_u64)
                .is_some_and(|m| (a.len() as u64) > m)
        {
            errs.push(format!("{at}: {} items out of range", a.len()));
        }
        if let Some(is) = s.get("items") {
            for (i, x) in a.iter().enumerate() {
                validate(root, is, x, &format!("{at}[{i}]"), errs);
            }
        }
    }
}

#[track_caller]
fn assert_valid(schema_name: &str, v: &Value) {
    let s = schema(schema_name);
    let mut errs = Vec::new();
    validate(&s, &s, v, "$", &mut errs);
    assert!(errs.is_empty(), "{schema_name}: {errs:#?}");
}

fn invalid(schema_name: &str, v: &Value) -> bool {
    let s = schema(schema_name);
    let mut errs = Vec::new();
    validate(&s, &s, v, "$", &mut errs);
    !errs.is_empty()
}

fn report_json(r: &paella::report::Report) -> Value {
    r.check_invariants()
        .unwrap_or_else(|e| panic!("invariants: {e}\n{}", r.to_text()));
    serde_json::from_str(&r.to_json()).unwrap()
}

fn request(app: &Path, out: &Path, target: &str, format: &str) -> Request {
    Request {
        app: app.into(),
        target: target.into(),
        format: format.into(),
        profile: "debug".into(),
        out: out.into(),
        toolchain_profile: None,
        stage_timeout: Duration::from_secs(600),
        total_timeout: Duration::from_secs(1200),
        jobs: 2,
        migrate_identity: false,
        min_disk: 16 << 20,
        min_memory: 16 << 20,
        keep_failed: 5,
        tool_doubles: Vec::new(),
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("schemas")
        .join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn every_report_kind_matches_the_schema() {
    let d = scratch("reports");
    let fx = crate_dir().join("fixtures/minimal-scene");
    let mut reports = vec![
        pipeline::build(&request(&fx, &d.join("out"), "ps4", "ppb")), // config failure
        pipeline::build(&request(&fx, &d.join("out"), "ps4", "bundle")), // OUTPUT_READY
        pipeline::verify_file(&crate_dir().join("fixtures/minimal-scene/icon0.png"), None), // VERIFY_FAILED
        pipeline::doctor("ps4", Some(&d.join("no-profile.toml")), &d, true), // DOCTOR_FAILED
    ];
    let mut bad = request(&fx, &d.join("out"), "ps4", "pkg");
    bad.toolchain_profile = Some(d.join("no-profile.toml"));
    reports.push(pipeline::build(&bad)); // S01 failure
    let outcomes: Vec<String> = reports.iter().map(|r| format!("{:?}", r.outcome)).collect();
    assert_eq!(
        outcomes,
        [
            "BuildFailed",
            "OutputReady",
            "VerifyFailed",
            "DoctorFailed",
            "BuildFailed"
        ]
    );
    for r in &reports {
        assert_valid("build-report-1.schema.json", &report_json(r));
    }
    // The copies written to disk match too.
    let on_disk = PathBuf::from(reports[1].report_dir.clone().unwrap()).join("build-report.json");
    assert_valid(
        "build-report-1.schema.json",
        &serde_json::from_str(&std::fs::read_to_string(on_disk).unwrap()).unwrap(),
    );
}

#[test]
fn the_validator_rejects_drift() {
    let d = scratch("drift");
    let r = pipeline::build(&request(
        &crate_dir().join("fixtures/minimal-scene"),
        &d.join("out"),
        "ps4",
        "ppb",
    ));
    let good = report_json(&r);
    let mut extra = good.clone();
    extra["surprise"] = Value::Bool(true);
    let mut code = good.clone();
    code["exit_code"] = Value::from(1);
    let mut stages = good.clone();
    stages["stages"].as_array_mut().unwrap().pop();
    let mut hw = good.clone();
    hw["hardware_qualification"]["status"] = Value::from("WORKS_ON_MY_PS4");
    for (what, v) in [
        ("extra field", extra),
        ("exit code 1", code),
        ("12 stages", stages),
        ("hardware status", hw),
    ] {
        assert!(
            invalid("build-report-1.schema.json", &v),
            "schema accepted {what}"
        );
    }
}

#[test]
fn fixture_manifests_match_and_bad_identities_do_not() {
    for f in ["minimal-scene", "native-control"] {
        let text =
            std::fs::read_to_string(crate_dir().join("fixtures").join(f).join("paella.toml"))
                .unwrap();
        let v: Value = serde_json::to_value(toml::from_str::<toml::Value>(&text).unwrap()).unwrap();
        assert_valid("manifest-1.schema.json", &v);
        let mut bad = v.clone();
        bad["app"]["content_id"] = Value::from("UP0000-CUSA00000_00-0000000000000000x");
        assert!(invalid("manifest-1.schema.json", &bad));
        let mut extra = v.clone();
        extra["source"]["shell"] = Value::from("make");
        assert!(invalid("manifest-1.schema.json", &extra));
    }
}

#[test]
#[ignore = "needs the pinned OpenOrbis toolchain; CI runs it with --ignored"]
fn a_package_ready_report_matches_the_schema() {
    let d = scratch("ready");
    let r = pipeline::build(&request(
        &crate_dir().join("fixtures/native-control"),
        &d.join("out"),
        "ps4",
        "pkg",
    ));
    assert_eq!(
        format!("{:?}", r.outcome),
        "PackageReady",
        "{}",
        r.to_text()
    );
    assert_valid("build-report-1.schema.json", &report_json(&r));
    let doctor = pipeline::doctor("ps4", None, &d, false);
    assert_valid("build-report-1.schema.json", &report_json(&doctor));
}
