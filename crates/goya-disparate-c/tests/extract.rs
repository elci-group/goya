//! Extraction tests. They need clang 18 and skip, saying so, without it:
//! the AST shape and the golden file are pinned to that major version.

use goya_disparate_c::{extract, probe_clang, ExtractError, Flags, Options};
use goya_fair::{
    is_registered, ElementKind, FairDocument, FairElement, Relation, RepresentabilityStatus,
    SemanticsValue,
};
use std::path::{Path, PathBuf};

fn have_clang() -> bool {
    match probe_clang(Path::new("clang")) {
        Ok((v, _)) if v.starts_with("18.") => true,
        Ok((v, _)) => {
            eprintln!("SKIP: clang {v} found; these tests are pinned to clang 18");
            false
        }
        Err(e) => {
            eprintln!("SKIP: {e}");
            false
        }
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/disparates")
}

fn sysroot_opts() -> Options {
    Options {
        flags: Flags::parse(&["-isystem", "../../c-sysroot"]).unwrap(),
        ..Options::default()
    }
}

fn fixture(name: &str) -> FairDocument {
    let root = fixtures().join(name).join("app");
    extract(
        &root,
        &format!("fixtures/disparates/{name}/app"),
        &sysroot_opts(),
    )
    .expect("fixture extracts")
}

fn str_of<'d>(e: &'d FairElement, key: &str) -> Option<&'d str> {
    match e.semantics.get(key) {
        Some(SemanticsValue::Str(v)) => Some(v),
        _ => None,
    }
}

fn by(doc: &FairDocument, key: &str, value: &str) -> Vec<FairElement> {
    doc.elements
        .iter()
        .filter(|e| str_of(e, key) == Some(value))
        .cloned()
        .collect()
}

fn one(doc: &FairDocument, key: &str, value: &str) -> FairElement {
    let found = by(doc, key, value);
    assert_eq!(found.len(), 1, "expected one element with {key}={value}");
    found.into_iter().next().unwrap()
}

fn has_rel(doc: &FairDocument, subject: &str, relation: Relation, object: &str) -> bool {
    doc.relationships
        .iter()
        .any(|r| r.subject == subject && r.relation == relation && r.object == object)
}

fn ints(v: Option<&SemanticsValue>) -> Vec<i64> {
    match v {
        Some(SemanticsValue::List(items)) => items
            .iter()
            .map(|i| match i {
                SemanticsValue::Int(n) => *n,
                other => panic!("not an int: {other:?}"),
            })
            .collect(),
        other => panic!("not a list: {other:?}"),
    }
}

fn arg_value(e: &FairElement, n: usize) -> Option<&SemanticsValue> {
    match e.semantics.get("arguments") {
        Some(SemanticsValue::List(args)) => match &args[n] {
            SemanticsValue::Map(m) => m.get("value"),
            _ => None,
        },
        _ => None,
    }
}

#[test]
fn counter_matches_golden() {
    if !have_clang() {
        return;
    }
    let mut doc = fixture("c-raylib-counter");
    assert!(
        doc.extractor.version.starts_with("0.1.0+clang.18."),
        "{}",
        doc.extractor.version
    );
    // The build metadata names the host's clang and target; the golden
    // file must not depend on either.
    doc.extractor.version = "0.1.0+<clang>".into();
    let actual = doc.canonical_json();
    let golden =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/c-raylib-counter.fair.json");
    if std::env::var_os("GOLDEN_UPDATE").is_some() {
        std::fs::write(&golden, &actual).expect("write golden");
    }
    let expected =
        std::fs::read_to_string(&golden).expect("golden present (run with GOLDEN_UPDATE=1)");
    assert_eq!(
        actual, expected,
        "canonical FAIR drifted from the golden file"
    );
}

#[test]
fn counter_is_deterministic() {
    if !have_clang() {
        return;
    }
    assert_eq!(
        fixture("c-raylib-counter").canonical_json(),
        fixture("c-raylib-counter").canonical_json()
    );
}

/// The oracle in fixtures/disparates/c-raylib-counter/README.md.
#[test]
fn counter_oracle() {
    if !have_clang() {
        return;
    }
    let doc = fixture("c-raylib-counter");
    let count = one(&doc, "name", "count");
    assert_eq!(count.kind, ElementKind::StateStore);
    assert_eq!(str_of(&count, "initialiser"), Some("0"));
    let add = one(&doc, "name", "add");
    let main = one(&doc, "name", "main");
    assert_eq!(
        (add.kind, main.kind),
        (ElementKind::LogicUnit, ElementKind::LogicUnit)
    );
    assert!(has_rel(&doc, &add.id, Relation::Reads, &count.id));
    assert!(has_rel(&doc, &add.id, Relation::Mutates, &count.id));
    assert!(has_rel(&doc, &main.id, Relation::Invokes, &add.id));
    let button = one(&doc, "callee", "GuiButton");
    assert!(
        has_rel(&doc, &add.id, Relation::Handles, &button.id),
        "if (GuiButton(...)) add(amount);"
    );
    let value_box = one(&doc, "callee", "GuiValueBox");
    assert!(
        !doc.relationships
            .iter()
            .any(|r| r.relation == Relation::Handles && r.object == value_box.id),
        "inline code handles the value box; no function does"
    );
    assert!(has_rel(&doc, &main.id, Relation::Reads, &count.id));
    assert!(!has_rel(&doc, &main.id, Relation::Mutates, &count.id));

    assert_eq!(doc.project.entry_points.len(), 1);
    assert_eq!(doc.project.entry_points[0].evidence, vec![main.id.clone()]);
    let frameworks: Vec<_> = doc
        .project
        .framework_detections
        .iter()
        .map(|f| f.framework.as_str())
        .collect();
    assert_eq!(frameworks, ["raygui", "raylib"]);

    // Window extent, then the two widgets, as parent-relative fractions.
    // The paired scene states the same numbers.
    let window = one(&doc, "callee", "InitWindow");
    assert_eq!(window.kind, ElementKind::WindowLifecycle);
    let (w, h) = match (arg_value(&window, 0), arg_value(&window, 1)) {
        (Some(SemanticsValue::Int(w)), Some(SemanticsValue::Int(h))) => (*w as f64, *h as f64),
        other => panic!("{other:?}"),
    };
    let scene = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../sash/fixtures/interactive-live.gscene"),
    )
    .unwrap();
    for (callee, id) in [
        ("GuiValueBox", "window.amount"),
        ("GuiButton", "window.add"),
    ] {
        let e = one(&doc, "callee", callee);
        assert_eq!(e.kind, ElementKind::Component);
        assert!(has_rel(&doc, &main.id, Relation::Invokes, &e.id));
        let r = ints(arg_value(&e, 0));
        let position = format!("position_p: ({}, {}, 0)", r[0] as f64 / w, r[1] as f64 / h);
        let extent = format!("extent_p: ({}, {}, 0)", r[2] as f64 / w, r[3] as f64 / h);
        let block = &scene[scene.find(&format!("id: \"{id}\"")).unwrap()..];
        let block = &block[..block.find('}').unwrap()];
        assert!(
            block.contains(&position) && block.contains(&extent),
            "{id}: {position} {extent}"
        );
    }
}

/// The GVI witness's inputs come out of extraction: one switch over
/// `state`, three cases, no default, a draw call under each.
#[test]
fn button_switch_and_draw_calls() {
    if !have_clang() {
        return;
    }
    let doc = fixture("c-raylib-button");
    let f = one(&doc, "name", "draw_button");
    let Some(SemanticsValue::List(switches)) = f.semantics.get("switches") else {
        panic!()
    };
    assert_eq!(switches.len(), 1);
    let SemanticsValue::Map(sw) = &switches[0] else {
        panic!()
    };
    assert_eq!(sw.get("on"), Some(&SemanticsValue::Str("state".into())));
    assert_eq!(sw.get("default"), Some(&SemanticsValue::Bool(false)));
    let draws = by(&doc, "callee", "DrawRectangle");
    let expected = [
        ("0", [100, 40], [0, 121, 241, 255]),
        ("1", [110, 44], [0, 228, 48, 255]),
        ("2", [95, 38], [230, 41, 55, 255]),
    ];
    assert_eq!(draws.len(), 3);
    for (e, (label, size, colour)) in draws.iter().zip(expected) {
        assert_eq!(str_of(e, "observed"), Some("raylib_draw_call"));
        let Some(SemanticsValue::Map(case)) = e.semantics.get("switch_case") else {
            panic!("no case")
        };
        assert_eq!(
            case.get("labels"),
            Some(&SemanticsValue::List(vec![SemanticsValue::Str(
                label.into()
            )]))
        );
        assert_eq!(
            [arg_value(e, 2), arg_value(e, 3)],
            [
                Some(&SemanticsValue::Int(size[0])),
                Some(&SemanticsValue::Int(size[1]))
            ]
        );
        assert_eq!(ints(arg_value(e, 4)), colour);
    }
}

fn scratch(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("goya-disparate-c")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, bytes) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }
    dir
}

fn plain(dir: &Path) -> Result<FairDocument, ExtractError> {
    extract(dir, "t", &Options::default())
}

#[test]
fn failures_become_registered_undetermined_elements() {
    if !have_clang() {
        return;
    }
    let dir = scratch(
        "failures",
        &[
            ("ok.c", b"int ok(void) { return 1; }\n"),
            (
                "bad.c",
                b"int a(void) { return 1; }\nint b(void) { return 1 }\n",
            ),
            ("latin1.c", b"/* caf\xe9 */ int x;\n"),
            ("-flag.c", b"int dash(void) { return 0; }\n"),
        ],
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/hostname", dir.join("link.h")).unwrap();
    let doc = plain(&dir).unwrap();
    doc.validate().unwrap();
    let reason = |file: &str| {
        doc.elements
            .iter()
            .find(|e| {
                e.provenance.file == file
                    && e.representability.status == RepresentabilityStatus::Undetermined
                    && e.kind == ElementKind::Unknown
                    && str_of(e, "observed") != Some("c_macro")
            })
            .and_then(|e| e.representability.reason.clone())
    };
    assert_eq!(reason("bad.c").as_deref(), Some("PARSE_FAILED"));
    assert_eq!(reason("latin1.c").as_deref(), Some("NON_UTF8_SOURCE"));
    #[cfg(unix)]
    assert_eq!(reason("link.h").as_deref(), Some("SYMLINK_NOT_FOLLOWED"));
    let bad = doc
        .elements
        .iter()
        .find(|e| e.provenance.file == "bad.c")
        .unwrap();
    assert_eq!(
        bad.provenance.line, 2,
        "the parse failure points at the error line"
    );
    assert_eq!(one(&doc, "name", "ok").kind, ElementKind::LogicUnit);
    assert_eq!(
        one(&doc, "name", "dash").kind,
        ElementKind::LogicUnit,
        "a file named like a flag is still a file"
    );
    assert!(
        doc.source.files.iter().all(|f| f.path != "link.h"),
        "links are not in the manifest"
    );
    for e in &doc.elements {
        if let Some(r) = &e.representability.reason {
            assert!(is_registered(r), "{r}");
        }
    }
}

/// `#line` changes what diagnostics say, not where elements are recorded:
/// provenance is the real file and line.
#[test]
fn a_line_directive_does_not_move_provenance() {
    if !have_clang() {
        return;
    }
    let dir = scratch(
        "line",
        &[(
            "a.c",
            b"int a;\n#line 40 \"elsewhere.c\"\nint b;\n#line 9 \"a.c\"\nint c;\n",
        )],
    );
    let doc = plain(&dir).unwrap();
    for (name, line) in [("a", 1), ("b", 3), ("c", 5)] {
        let e = one(&doc, "name", name);
        assert_eq!(
            (e.provenance.file.as_str(), e.provenance.line),
            ("a.c", line),
            "{name}"
        );
    }
}

#[test]
fn missing_clang_is_an_error() {
    let dir = scratch("noclang", &[("a.c", b"int a;\n")]);
    let opts = Options {
        clang: PathBuf::from("/nonexistent/clang"),
        ..Options::default()
    };
    assert!(matches!(
        extract(&dir, "t", &opts),
        Err(ExtractError::Clang(_))
    ));
}

#[test]
fn state_flow_through_pointers_and_statics() {
    if !have_clang() {
        return;
    }
    let src = b"int g; int arr[3]; struct P { int x; } p;\n\
        int f(int *q) {\n\
          static int calls;\n\
          calls++;\n\
          arr[1] = 2;\n\
          p.x = 3;\n\
          q = &g;\n\
          return g + *q;\n\
        }\n";
    let doc = plain(&scratch("flow", &[("a.c", src)])).unwrap();
    let f = one(&doc, "name", "f");
    let id = |n: &str| one(&doc, "name", n).id;
    assert!(has_rel(&doc, &f.id, Relation::Mutates, &id("arr")));
    assert!(has_rel(&doc, &f.id, Relation::Mutates, &id("p")));
    assert!(has_rel(&doc, &f.id, Relation::Mutates, &id("calls")));
    assert!(has_rel(&doc, &f.id, Relation::Reads, &id("calls")));
    assert!(has_rel(&doc, &f.id, Relation::Reads, &id("g")));
    assert!(
        !has_rel(&doc, &f.id, Relation::Mutates, &id("g")),
        "taking an address is not a write"
    );
    assert_eq!(
        f.semantics.get("escaping_globals"),
        Some(&SemanticsValue::List(vec![SemanticsValue::Str("g".into())]))
    );
    assert_eq!(
        str_of(&one(&doc, "name", "calls"), "scope"),
        Some("function f")
    );
}

/// A compile database supplies an include path and a macro that the
/// source needs. Admitted flags are rebased from the build directory to the
/// root; everything else is dropped and recorded.
#[test]
fn compile_database_supplies_per_file_flags() {
    if !have_clang() {
        return;
    }
    let dir = scratch(
        "compile-db",
        &[
            ("inc/cfg.h", b"#define LIMIT 3\n"),
            (
                "src/main.c",
                b"#include \"cfg.h\"\n#ifdef FEATURE\nint feature(void) { return LIMIT; }\n#endif\nint base(void) { return 0; }\n",
            ),
            ("tools/gen.c", b"int gen(void) { return 2; }\n"),
        ],
    );
    let build = dir.join("build");
    std::fs::create_dir_all(&build).unwrap();
    let db = build.join("compile_commands.json");
    std::fs::write(
        &db,
        r#"[
  {"directory": ".", "file": "../src/main.c",
   "command": "/usr/bin/cc -O2 -DFEATURE -I../inc -fplugin=evil.so -o main.o -c ../src/main.c"},
  {"directory": ".", "file": "../src/main.c",
   "arguments": ["cc", "-DOTHER", "-c", "../src/main.c"]}
]"#,
    )
    .unwrap();

    // Without the database the header is not found.
    let bare = plain(&dir).unwrap();
    let failed = bare.elements.iter().find(|e| {
        e.provenance.file == "src/main.c"
            && e.representability.reason.as_deref() == Some("PARSE_FAILED")
    });
    assert!(failed.is_some(), "cfg.h needs -I../inc");

    let opts = Options {
        compile_db: Some(db),
        ..Options::default()
    };
    let doc = extract(&dir, "t", &opts).unwrap();
    doc.validate().unwrap();
    assert_eq!(
        one(&doc, "name", "feature").kind,
        ElementKind::LogicUnit,
        "FEATURE came from the database"
    );
    assert_eq!(one(&doc, "name", "base").kind, ElementKind::LogicUnit);
    assert_eq!(
        one(&doc, "name", "gen").kind,
        ElementKind::LogicUnit,
        "a file outside the database still parses"
    );

    let commands = by(&doc, "observed", "c_compile_command");
    assert_eq!(commands.len(), 2);
    let main = commands
        .iter()
        .find(|e| e.provenance.file == "src/main.c")
        .unwrap();
    let list = |e: &FairElement, k: &str| match e.semantics.get(k) {
        Some(SemanticsValue::List(v)) => v
            .iter()
            .map(|x| match x {
                SemanticsValue::Str(s) => s.clone(),
                _ => panic!(),
            })
            .collect::<Vec<_>>(),
        other => panic!("{k}: {other:?}"),
    };
    assert_eq!(
        list(main, "arguments"),
        ["-std=gnu17", "-D", "FEATURE", "-I", "inc"]
    );
    assert_eq!(list(main, "dropped_flags"), ["-O2", "-c", "-fplugin", "-o"]);
    assert_eq!(
        main.semantics.get("entries"),
        Some(&SemanticsValue::Int(2)),
        "the first of two entries is used"
    );
    assert!(
        main.provenance.fallback_origin,
        "the fact comes from the database, not the source"
    );
    let gen = commands
        .iter()
        .find(|e| e.provenance.file == "tools/gen.c")
        .unwrap();
    assert_eq!(
        gen.semantics.get("in_compile_db"),
        Some(&SemanticsValue::Bool(false))
    );
}

/// A function called in the then-branch of `if (call())` handles that call.
/// The else-branch and a negated condition are not "on activation".
#[test]
fn guarded_calls_become_handles() {
    if !have_clang() {
        return;
    }
    let src = b"#include <stdlib.h>\n\
        void a(void) {}\nvoid b(void) {}\nvoid c(void) {}\nvoid d(void) {}\n\
        void f(void) {\n\
          if (getenv(\"A\")) { if (1) a(); }\n\
          if (getenv(\"B\")) b(); else c();\n\
          if (!getenv(\"D\")) d();\n\
        }\n";
    let doc = plain(&scratch("guards", &[("g.c", src)])).unwrap();
    let handled: Vec<(String, String)> = doc
        .relationships
        .iter()
        .filter(|r| r.relation == Relation::Handles)
        .map(|r| {
            let name = |id: &str| {
                doc.elements
                    .iter()
                    .find(|e| e.id == id)
                    .and_then(|e| {
                        str_of(e, "name")
                            .or_else(|| str_of(e, "callee"))
                            .map(str::to_string)
                    })
                    .unwrap()
            };
            let line = doc
                .elements
                .iter()
                .find(|e| e.id == r.object)
                .unwrap()
                .provenance
                .line;
            (name(&r.subject), format!("{}@{line}", name(&r.object)))
        })
        .collect();
    assert_eq!(
        handled,
        [
            ("a".to_string(), "getenv@7".to_string()),
            ("b".to_string(), "getenv@8".to_string())
        ]
    );
}

#[test]
fn function_bodies_are_classified() {
    if !have_clang() {
        return;
    }
    let src = b"#include <stdbool.h>\n\
        static int n = 0;\nstatic int m = 0;\nstatic bool on = false;\nlong wide = 0;\n\
        int helper(void) { return 1; }\n\
        void d1_add(int k) { n = n + k + 2; m = m + -3; }\n\
        void d1_flag(void) { on = true; }\n\
        void sequential(void) { n = n + 1; m = n; }\n\
        void right_nested(int a, int b) { n = n + (a + b); }\n\
        void branchy(int k) { int t = k * 2; if (t > 10 && !on) { n -= t; } else n++; on = !on; return; }\n\
        void calls(void) { n = helper(); }\n\
        void loops(void) { while (n < 3) n++; }\n\
        void widens(void) { wide = 1; }\n\
        void pointer(int *p) { *p = 1; }\n";
    let doc = plain(&scratch("bodies", &[("b.c", src)])).unwrap();
    let shape = |f: &str| {
        let e = one(&doc, "name", f);
        (
            str_of(&e, "body").unwrap().to_string(),
            str_of(&e, "body_limit").map(str::to_string),
        )
    };
    let d1 = ("d1".to_string(), None);
    let scoped = ("scoped".to_string(), None);
    let open = |why: &str| ("open".to_string(), Some(why.to_string()));
    assert_eq!(shape("d1_add"), d1);
    assert_eq!(shape("d1_flag"), d1);
    // `m = n` reads `n` after it was written: D1 would read the old value.
    assert_eq!(shape("sequential"), scoped);
    assert_eq!(shape("right_nested"), scoped);
    assert_eq!(shape("branchy"), scoped);
    assert_eq!(shape("helper"), open("returns a value"));
    assert_eq!(shape("calls"), open("call"));
    assert_eq!(shape("loops"), open("WhileStmt"));
    assert_eq!(shape("widens"), open("type long"));
    assert_eq!(shape("pointer"), open("type int *"));

    let logic = goya_disparate_c::extract_with_logic(
        &scratch("bodies", &[("b.c", src)]),
        "t",
        &Options::default(),
    )
    .unwrap();
    let keys: Vec<&str> = logic.bodies.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        ["branchy", "d1_add", "d1_flag", "right_nested", "sequential"]
    );
    use goya_disparate_c::body::{Place, Stmt};
    let Stmt::Assign { place, .. } = &logic.bodies["d1_add"].stmts[0] else {
        panic!("assignment expected");
    };
    assert_eq!(place, &Place::Global("b.c:n".into()));
}

#[test]
fn constant_locals_keep_literal_initial_values() {
    if !have_clang() {
        return;
    }
    let src = b"void take(int *p);\n\
        void f(void) {\n\
          int kept = 1; int negative = -4; int edited = 2; int bumped = 0;\n\
          int computed = kept + 1; int twice = 1; static int st = 3;\n\
          take(&kept); edited = 5; bumped++;\n\
          { int twice = 2; (void)twice; }\n\
          (void)negative; (void)computed; (void)st;\n\
        }\n";
    let logic = goya_disparate_c::extract_with_logic(
        &scratch("locals", &[("l.c", src)]),
        "t",
        &Options::default(),
    )
    .unwrap();
    let locals: Vec<(&str, i64)> = logic.constant_locals["f"]
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    // Address-taken `kept` stays: a value box owns its variable.
    assert_eq!(locals, [("kept", 1), ("negative", -4)]);
}

#[test]
fn draw_switches_are_read_exactly() {
    if !have_clang() {
        return;
    }
    let sysroot = fixtures().join("c-sysroot");
    let src = b"#include <raylib.h>\n\
        void ok(int s) { switch (s) { case 0: DrawRectangle(0, 0, 1, 1, RED); break;\n\
          case -1: case 2: DrawRectangle(1, 1, 2, 2, BLUE); DrawRectangle(0, 0, 1, 1, GREEN); break;\n\
          default: DrawRectangle(0, 0, 3, 3, RED); } }\n\
        void fallthrough(int s) { switch (s) { case 0: DrawRectangle(0, 0, 1, 1, RED);\n\
          case 1: DrawRectangle(0, 0, 2, 2, RED); break; } }\n\
        void computed(int s) { switch (s) { case 0: DrawRectangle(s, 0, 1, 1, RED); break; } }\n\
        void extra(int s) { int n = 0; switch (s) { case 0: DrawRectangle(0, 0, 1, 1, RED); break; } (void)n; }\n\
        void branch(int s) { switch (s) { case 0: if (s) DrawRectangle(0, 0, 1, 1, RED); break; } }\n\
        static int g;\n\
        void global(void) { switch (g) { case 0: DrawRectangle(0, 0, 1, 1, RED); break; } }\n";
    let opts = Options {
        flags: Flags::parse(&["-isystem", sysroot.to_str().unwrap()]).unwrap(),
        ..Options::default()
    };
    let logic =
        goya_disparate_c::extract_with_logic(&scratch("switches", &[("s.c", src)]), "t", &opts)
            .unwrap();
    let keys: Vec<&str> = logic.draw_switches.keys().map(String::as_str).collect();
    assert_eq!(keys, ["ok"]);
    let sw = &logic.draw_switches["ok"];
    assert_eq!((sw.param.as_str(), sw.index), ("s", 0));
    let shape: Vec<(Vec<i64>, usize)> = sw
        .cases
        .iter()
        .map(|(labels, draws)| (labels.clone(), draws.len()))
        .collect();
    assert_eq!(shape, [(vec![0], 1), (vec![-1, 2], 2)]);
    assert_eq!(sw.default.as_ref().map(Vec::len), Some(1));
    assert_eq!(
        sw.cases[1].1[0].args[4],
        SemanticsValue::List(
            [0, 121, 241, 255]
                .into_iter()
                .map(SemanticsValue::Int)
                .collect()
        )
    );
}

#[test]
fn reconstruction_requires_a_supported_main_call_context() {
    if !have_clang() {
        return;
    }
    let source = r#"#include <raylib.h>
#include <raygui.h>
#define R (Rectangle){1,1,20,10}
static int n;
void action(void) { n++; }
void pic(int s) { switch(s) { case 0: DrawRectangle(0,0,2,2,RED); break; } }
void unused(void) { GuiButton(R,"Unused"); }
int main(void) {
    InitWindow(100,100,"Context");
    if (0) pic(0);
    if (n) { if (GuiButton(R,"Nested")) action(); } else pic(2);
    n && GuiButton(R,"Short");
    for (int i=0; i<0; i++) pic(3);
    while (!WindowShouldClose()) {
        if (GuiButton(R,"Live")) action();
        pic(1);
    }
    return 0;
    GuiButton(R,"After");
}
"#;
    let root = scratch("placement-context", &[("main.c", source.as_bytes())]);
    let sysroot = fixtures().join("c-sysroot");
    let opts = Options {
        flags: Flags::parse(&["-isystem", sysroot.to_str().unwrap()]).unwrap(),
        ..Options::default()
    };
    let result = goya_disparate_c::extract_with_logic(&root, "context", &opts).unwrap();
    let key = |needle: &str| ("main.c".to_string(), source.find(needle).unwrap() as u64);
    for needle in [
        "pic(0)",
        "pic(2)",
        "pic(3)",
        "GuiButton(R,\"Unused\")",
        "GuiButton(R,\"Nested\")",
        "GuiButton(R,\"Short\")",
        "GuiButton(R,\"After\")",
    ] {
        assert!(
            result.reconstruction_limits.contains_key(&key(needle)),
            "{needle} must not be made visible"
        );
    }
    for needle in ["InitWindow(100", "GuiButton(R,\"Live\")", "pic(1)"] {
        assert!(
            !result.reconstruction_limits.contains_key(&key(needle)),
            "{needle} is in the supported main/frame context"
        );
    }
    // The actual handler site, not merely its nearest button guard, keeps
    // the outer `if (n)` condition and cannot create an interaction.
    assert_eq!(result.guarded_calls.len(), 2);
    let nested = result
        .guarded_calls
        .iter()
        .find(|c| c.guard == key("GuiButton(R,\"Nested\")"))
        .unwrap();
    assert!(result.reconstruction_limits.contains_key(&nested.site));
    let live = result
        .guarded_calls
        .iter()
        .find(|c| c.guard == key("GuiButton(R,\"Live\")"))
        .unwrap();
    assert!(!result.reconstruction_limits.contains_key(&live.site));
    // The picture's source shape still exists as extraction evidence.
    assert!(result.draw_switches.contains_key("pic"));
}

#[test]
fn draw_switches_require_external_raylib_declarations() {
    if !have_clang() {
        return;
    }
    let source = b"typedef struct Color { unsigned char r,g,b,a; } Color;\n\
        static int calls;\n\
        void DrawRectangle(int x,int y,int w,int h,Color c) { calls++; }\n\
        void pic(int s) { switch(s) { case 0: DrawRectangle(1,1,20,20,(Color){255,0,0,255}); break; } }\n";
    let result = goya_disparate_c::extract_with_logic(
        &scratch("draw-lookalike", &[("main.c", source)]),
        "lookalike",
        &Options::default(),
    )
    .unwrap();
    assert!(result.draw_switches.is_empty());
    assert!(str_of(&one(&result.document, "name", "pic"), "picture").is_none());
    assert!(has_rel(
        &result.document,
        &one(&result.document, "name", "pic").id,
        Relation::Invokes,
        &one(&result.document, "name", "DrawRectangle").id
    ));

    // A definition in another TU overrides the external declaration too;
    // the adapter check therefore runs again after project-wide merging.
    let root = scratch("draw-provider-other-tu", &[
        ("a.c", b"#include <raylib.h>\nvoid pic(int s) { switch(s) { case 0: DrawRectangle(1,1,20,20,RED); break; } }"),
        ("b.c", b"#include <raylib.h>\nvoid DrawRectangle(int x,int y,int w,int h,Color c) { }"),
    ]);
    let sysroot = fixtures().join("c-sysroot");
    let opts = Options {
        flags: Flags::parse(&["-isystem", sysroot.to_str().unwrap()]).unwrap(),
        ..Options::default()
    };
    let result = goya_disparate_c::extract_with_logic(&root, "other-tu", &opts).unwrap();
    assert!(result.draw_switches.is_empty());
}

#[test]
fn duplicate_state_assignments_are_scoped_only() {
    if !have_clang() {
        return;
    }
    let doc = plain(&scratch(
        "duplicate-assignment",
        &[("main.c", b"static int n; void twice(void) { n=1; n=2; }")],
    ))
    .unwrap();
    assert_eq!(str_of(&one(&doc, "name", "twice"), "body"), Some("scoped"));
}
