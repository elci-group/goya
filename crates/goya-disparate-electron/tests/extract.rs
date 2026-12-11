use goya_disparate_electron::material::{self, Budgets, Inventory, Material};
use goya_disparate_electron::{extract_inventory, extract_path, ExtractError};
use goya_fair::{is_registered, Basis, Relation, FAIR_CONTRACT};
use goya_fair::{ElementKind, FairDocument, FairElement, RepresentabilityStatus, SemanticsValue};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const LABEL: &str = "fixtures/disparates/electron-counter";

/// Asserts the result is an `Invalid` refusal whose message names `needle`.
fn refused_with<T>(result: Result<T, ExtractError>, needle: &str) {
    let Err(ExtractError::Invalid(message)) = result else {
        panic!("expected a refusal mentioning {needle:?}");
    };
    assert!(message.contains(needle), "refusal said: {message}");
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/disparates/electron-counter")
}

fn counter() -> FairDocument {
    extract_path(&fixture(), LABEL, &Budgets::default()).expect("fixture extracts")
}

fn str_of<'d>(e: &'d FairElement, key: &str) -> Option<&'d str> {
    match e.semantics.get(key) {
        Some(SemanticsValue::Str(v)) => Some(v),
        _ => None,
    }
}

fn find<'d>(doc: &'d FairDocument, kind: ElementKind, pairs: &[(&str, &str)]) -> &'d FairElement {
    doc.elements
        .iter()
        .find(|e| e.kind == kind && pairs.iter().all(|(k, v)| str_of(e, k) == Some(*v)))
        .unwrap_or_else(|| panic!("no {kind:?} with {pairs:?}"))
}

fn inline(files: &[(&str, &str)]) -> FairDocument {
    let inventory = Inventory {
        files: files
            .iter()
            .map(|(path, text)| Material {
                path: path.to_string(),
                bytes: text.as_bytes().to_vec(),
            })
            .collect(),
        skipped: Vec::new(),
    };
    extract_inventory(inventory, "inline", None).expect("inline extracts")
}

fn reasons(doc: &FairDocument) -> Vec<&str> {
    doc.elements
        .iter()
        .filter_map(|e| e.representability.reason.as_deref())
        .collect()
}

// ---- the DEL-B01 fixture --------------------------------------------------

#[test]
fn counter_matches_golden() {
    let golden =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/electron-counter.fair.json");
    let actual = counter().canonical_json();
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
    assert_eq!(counter().canonical_json(), counter().canonical_json());
}

#[test]
fn counter_meets_the_readme_oracle() {
    let doc = counter();
    // Topology.
    let window = find(
        &doc,
        ElementKind::WindowLifecycle,
        &[("api", "new BrowserWindow")],
    );
    assert_eq!(str_of(window, "preload_path"), Some("src/preload.js"));
    assert_eq!(str_of(window, "process"), Some("main"));
    let SemanticsValue::Map(options) = &window.semantics["options"] else {
        panic!("options")
    };
    assert_eq!(options["width"], SemanticsValue::Int(320));
    assert_eq!(options["height"], SemanticsValue::Int(160));
    assert_eq!(options["title"], SemanticsValue::Str("Count".into()));
    let SemanticsValue::Map(prefs) = &options["webPreferences"] else {
        panic!("webPreferences")
    };
    assert_eq!(prefs["contextIsolation"], SemanticsValue::Bool(true));
    assert_eq!(prefs["nodeIntegration"], SemanticsValue::Bool(false));
    assert_eq!(prefs["sandbox"], SemanticsValue::Bool(true));
    find(
        &doc,
        ElementKind::WindowLifecycle,
        &[
            ("api", "BrowserWindow(instance).loadFile"),
            ("resolved_path", "src/index.html"),
        ],
    );
    find(
        &doc,
        ElementKind::WindowLifecycle,
        &[("api", "app.whenReady")],
    );
    find(
        &doc,
        ElementKind::WindowLifecycle,
        &[("api", "app.on"), ("first_argument", "window-all-closed")],
    );
    find(&doc, ElementKind::WindowLifecycle, &[("api", "app.quit")]);

    // Bridge and IPC, both sides of both channels.
    let bridge = find(
        &doc,
        ElementKind::PreloadBridge,
        &[("key", "counter"), ("process", "preload")],
    );
    let SemanticsValue::Map(members) = &bridge.semantics["members"] else {
        panic!("members")
    };
    assert_eq!(
        members.keys().map(String::as_str).collect::<Vec<_>>(),
        ["add", "get"]
    );
    for channel in ["counter:add", "counter:get"] {
        find(
            &doc,
            ElementKind::IpcChannel,
            &[("channel", channel), ("side", "main"), ("process", "main")],
        );
        find(
            &doc,
            ElementKind::IpcChannel,
            &[
                ("channel", channel),
                ("side", "renderer"),
                ("process", "preload"),
            ],
        );
    }
    let add = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "counter:add"), ("side", "main")],
    );
    assert_eq!(
        add.semantics["mutates"],
        SemanticsValue::List(vec![SemanticsValue::Str("count".into())])
    );

    // State.
    let count = find(
        &doc,
        ElementKind::StateStore,
        &[("name", "count"), ("process", "main")],
    );
    assert_eq!(str_of(count, "initial"), Some("0n"));
    find(
        &doc,
        ElementKind::StateStore,
        &[("name", "pending"), ("process", "renderer")],
    );

    // Validation logic is kept as a logic unit.
    find(
        &doc,
        ElementKind::LogicUnit,
        &[("name", "parseCanonicalI64"), ("process", "main")],
    );

    // DOM handlers.
    let paste = find(&doc, ElementKind::EventHandler, &[("event", "paste")]);
    assert_eq!(
        paste.semantics["prevents_default"],
        SemanticsValue::Bool(true)
    );
    let click = find(&doc, ElementKind::EventHandler, &[("event", "click")]);
    assert_eq!(
        click.semantics["window_calls"],
        SemanticsValue::List(vec![SemanticsValue::Str("window.counter.add".into())])
    );
    find(
        &doc,
        ElementKind::BridgeCall,
        &[("bridge", "counter.get"), ("process", "renderer")],
    );

    // Components and accessibility attributes.
    let input = find(&doc, ElementKind::Component, &[("tag", "input")]);
    let SemanticsValue::Map(attrs) = &input.semantics["attributes"] else {
        panic!("attributes")
    };
    assert_eq!(attrs["id"], SemanticsValue::Str("window-amount".into()));
    assert_eq!(attrs["aria-label"], SemanticsValue::Str("Amount".into()));
    assert_eq!(attrs["value"], SemanticsValue::Str("1".into()));
    // HTML provenance is the exact start tag, which spans two lines.
    let html = std::fs::read_to_string(fixture().join("src/index.html")).unwrap();
    let p = &input.provenance;
    let tag = &html[p.span_start.unwrap() as usize..p.span_end.unwrap() as usize];
    assert!(
        tag.starts_with("<input id=\"window-amount\"") && tag.ends_with("count\">"),
        "{tag}"
    );
    assert_eq!((p.line, p.fallback_origin), (12, false));
    let output = find(
        &doc,
        ElementKind::Component,
        &[("tag", "output"), ("text", "0")],
    );
    let SemanticsValue::Map(attrs) = &output.semantics["attributes"] else {
        panic!("attributes")
    };
    assert_eq!(attrs["aria-live"], SemanticsValue::Str("polite".into()));
    find(
        &doc,
        ElementKind::Component,
        &[("tag", "button"), ("text", "Add")],
    );
    find(
        &doc,
        ElementKind::Component,
        &[("tag", "span"), ("text", "Count")],
    );

    // Layout.
    let amount_rule = find(
        &doc,
        ElementKind::StyleRule,
        &[("selector", "#window-amount"), ("process", "renderer")],
    );
    let SemanticsValue::List(decls) = &amount_rule.semantics["declarations"] else {
        panic!("declarations")
    };
    assert!(decls.iter().any(|d| matches!(d, SemanticsValue::Map(m)
        if m["name"] == SemanticsValue::Str("left".into()) && m["value"] == SemanticsValue::Str("6.25%".into()))));

    // Every element has a process role, and no file went unresolved.
    assert!(doc
        .elements
        .iter()
        .all(|e| e.semantics.contains_key("process")));
    let unresolved: Vec<_> = doc
        .elements
        .iter()
        .filter(|e| {
            str_of(e, "process") == Some("unresolved") && e.provenance.file != "package.json"
        })
        .map(|e| e.id.as_str())
        .collect();
    assert!(unresolved.is_empty(), "unresolved roles: {unresolved:?}");
    // Nothing was judged representable: that is a later stage.
    assert!(doc.elements.iter().all(|e| matches!(
        e.representability.status,
        RepresentabilityStatus::Extracted | RepresentabilityStatus::Undetermined
    )));
    for reason in reasons(&doc) {
        assert!(is_registered(reason), "{reason} missing from the register");
    }
}

#[test]
fn counter_manifest_hashes_every_file() {
    let doc = counter();
    let paths: Vec<_> = doc.source.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "README.md",
            "package.json",
            "src/index.html",
            "src/main.js",
            "src/preload.js",
            "src/renderer.js",
            "src/style.css"
        ]
    );
}

// ---- ASAR -----------------------------------------------------------------

enum Node {
    File(Vec<u8>),
    Dir(Vec<(String, Node)>),
    Raw(serde_json::Value),
}

fn asar(entries: Vec<(String, Node)>) -> Vec<u8> {
    fn header(entries: &[(String, Node)], data: &mut Vec<u8>) -> serde_json::Value {
        let mut files = serde_json::Map::new();
        for (name, node) in entries {
            let value = match node {
                Node::File(bytes) => {
                    let offset = data.len();
                    data.extend_from_slice(bytes);
                    serde_json::json!({ "offset": offset.to_string(), "size": bytes.len() })
                }
                Node::Dir(children) => serde_json::json!({ "files": header(children, data) }),
                Node::Raw(v) => v.clone(),
            };
            files.insert(name.clone(), value);
        }
        serde_json::Value::Object(files)
    }
    let mut data = Vec::new();
    let json = serde_json::json!({ "files": header(&entries, &mut data) }).to_string();
    let mut pickle = Vec::new();
    let padded = (json.len() + 3) & !3;
    pickle.extend_from_slice(&((4 + padded) as u32).to_le_bytes());
    pickle.extend_from_slice(&(json.len() as u32).to_le_bytes());
    pickle.extend_from_slice(json.as_bytes());
    pickle.resize(8 + padded, 0);
    let mut out = Vec::new();
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&(pickle.len() as u32).to_le_bytes());
    out.extend_from_slice(&pickle);
    out.extend_from_slice(&data);
    out
}

fn tree(dir: &Path) -> Vec<(String, Node)> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    entries
        .into_iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_str().unwrap().to_string();
            let node = if p.is_dir() {
                Node::Dir(tree(&p))
            } else {
                Node::File(std::fs::read(&p).unwrap())
            };
            (name, node)
        })
        .collect()
}

fn from_asar(bytes: &[u8]) -> Result<FairDocument, ExtractError> {
    let inventory = material::from_asar(bytes, &Budgets::default())?;
    extract_inventory(inventory, LABEL, None)
}

#[test]
fn asar_extraction_equals_directory_extraction() {
    let archive = asar(tree(&fixture()));
    assert_eq!(
        from_asar(&archive).expect("asar extracts").canonical_json(),
        counter().canonical_json()
    );
}

#[test]
fn asar_rejects_entry_names_that_could_escape() {
    for name in ["..", ".", "a/b", "a\\b", ""] {
        let archive = asar(vec![(name.to_string(), Node::File(b"x".to_vec()))]);
        assert!(
            matches!(from_asar(&archive), Err(ExtractError::Invalid(_))),
            "{name:?} admitted"
        );
    }
}

#[test]
fn asar_rejects_out_of_range_data_and_bad_headers() {
    let past_end = asar(vec![(
        "a.js".into(),
        Node::Raw(serde_json::json!({ "offset": "0", "size": 999 })),
    )]);
    assert!(matches!(
        from_asar(&past_end),
        Err(ExtractError::Invalid(_))
    ));
    let huge_offset = asar(vec![(
        "a.js".into(),
        Node::Raw(serde_json::json!({ "offset": "18446744073709551615", "size": 1 })),
    )]);
    assert!(matches!(
        from_asar(&huge_offset),
        Err(ExtractError::Invalid(_))
    ));
    assert!(matches!(
        from_asar(b"\x04\0\0\0\xff\xff\xff\x7f"),
        Err(ExtractError::Budget(_))
    ));
    assert!(matches!(
        from_asar(b"\x05\0\0\0\0\0\0\0"),
        Err(ExtractError::Invalid(_))
    ));
    assert!(matches!(
        from_asar(b"\x04\0"),
        Err(ExtractError::Invalid(_))
    ));
}

#[test]
fn asar_checks_integrity_records() {
    let wrong = serde_json::json!({ "offset": "0", "size": 1, "integrity": { "algorithm": "SHA256", "hash": "0".repeat(64) } });
    let mut archive = asar(vec![("a.js".into(), Node::Raw(wrong))]);
    archive.push(b'x');
    assert!(
        matches!(from_asar(&archive), Err(ExtractError::Invalid(m)) if m.contains("integrity mismatch"))
    );
}

#[test]
fn asar_links_and_unpacked_files_are_recorded_not_followed() {
    let archive = asar(vec![
        ("a.js".into(), Node::File(b"let x = 1;".to_vec())),
        (
            "addon.node".into(),
            Node::Raw(serde_json::json!({ "size": 10, "unpacked": true })),
        ),
        (
            "link".into(),
            Node::Raw(serde_json::json!({ "link": "../../etc/passwd" })),
        ),
    ]);
    let doc = from_asar(&archive).expect("extracts");
    let r = reasons(&doc);
    assert!(r.contains(&"ASAR_UNPACKED_NOT_SUPPLIED"));
    assert!(r.contains(&"SYMLINK_NOT_FOLLOWED"));
    assert_eq!(doc.source.files.len(), 1);
}

#[test]
fn budgets_are_enforced() {
    let tight = Budgets {
        max_files: 2,
        ..Budgets::default()
    };
    assert!(matches!(
        extract_path(&fixture(), LABEL, &tight),
        Err(ExtractError::Budget(_))
    ));
    let small = Budgets {
        max_file_bytes: 64,
        ..Budgets::default()
    };
    assert!(matches!(
        extract_path(&fixture(), LABEL, &small),
        Err(ExtractError::Budget(_))
    ));
    let deep = asar(vec![(
        "a".into(),
        Node::Dir(vec![(
            "b".into(),
            Node::Dir(vec![("c.js".into(), Node::File(b"1".to_vec()))]),
        )]),
    )]);
    let shallow = Budgets {
        max_depth: 1,
        ..Budgets::default()
    };
    assert!(matches!(
        material::from_asar(&deep, &shallow),
        Err(ExtractError::Budget(_))
    ));
}

#[cfg(unix)]
#[test]
fn directory_symlinks_and_dependencies_are_recorded_not_followed() {
    let root = std::env::temp_dir().join(format!("gde-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("node_modules/x")).unwrap();
    std::fs::write(root.join("node_modules/x/index.js"), "secret()").unwrap();
    std::fs::write(root.join("a.js"), "let a = 1;").unwrap();
    std::os::unix::fs::symlink("/etc", root.join("escape")).unwrap();
    let doc = extract_path(&root, "tmp", &Budgets::default()).expect("extracts");
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        doc.source
            .files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        ["a.js"]
    );
    let r = reasons(&doc);
    assert!(r.contains(&"SYMLINK_NOT_FOLLOWED"));
    assert!(r.contains(&"DEPENDENCY_TREE_NOT_ANALYSED"));
}

// ---- constructs the fixture does not exercise ------------------------------

#[test]
fn unresolvable_constructs_are_kept_as_undetermined() {
    let doc = inline(&[
        (
            "main.js",
            "const { ipcMain, BrowserView } = require('electron');\n\
         const name = 'x';\n\
         require(name);\n\
         import('./' + name);\n\
         ipcMain.on(name, () => {});\n\
         new BrowserView();\n\
         ipcMain.emit('x');\n\
         const addon = require('./build/addon.node');\n",
        ),
        ("broken.js", "this is not javascript\n"),
    ]);
    let r = reasons(&doc);
    assert_eq!(
        r.iter()
            .filter(|c| **c == "DYNAMIC_REQUIRE_UNRESOLVED")
            .count(),
        2
    );
    assert!(r.contains(&"IPC_CHANNEL_COMPUTED"));
    assert!(r.contains(&"ELECTRON_API_UNCLASSIFIED"));
    // A fatal syntax error yields one element for the file and nothing invented.
    let broken: Vec<_> = doc
        .elements
        .iter()
        .filter(|e| e.provenance.file == "broken.js")
        .collect();
    assert_eq!(broken.len(), 1);
    assert_eq!(
        broken[0].representability.reason.as_deref(),
        Some("PARSE_FAILED")
    );
    find(
        &doc,
        ElementKind::NativeModule,
        &[("module", "./build/addon.node")],
    );
    for reason in r {
        assert!(is_registered(reason), "{reason} missing from the register");
    }
}

#[test]
fn esm_imports_os_apis_files_and_storage_are_classified() {
    let doc = inline(&[(
        "main.mjs",
        "import { dialog, shell } from 'electron';\n\
         import * as fs from 'node:fs';\n\
         import { exec } from 'child_process';\n\
         dialog.showOpenDialog({});\n\
         shell.openExternal('https://example.org');\n\
         fs.writeFileSync('out.txt', 'x');\n\
         exec('ls');\n\
         localStorage.setItem('k', 'v');\n",
    )]);
    find(
        &doc,
        ElementKind::OsApiCall,
        &[("api", "dialog.showOpenDialog")],
    );
    find(
        &doc,
        ElementKind::OsApiCall,
        &[("api", "shell.openExternal")],
    );
    find(
        &doc,
        ElementKind::FilesystemOperation,
        &[("api", "fs.writeFileSync"), ("first_argument", "out.txt")],
    );
    find(
        &doc,
        ElementKind::ChildProcess,
        &[("api", "child_process.exec")],
    );
    find(
        &doc,
        ElementKind::StateStore,
        &[("api", "localStorage.setItem"), ("first_argument", "k")],
    );
    find(&doc, ElementKind::ModuleImport, &[("module", "fs")]);
}

#[test]
fn property_handlers_and_inline_html_are_recorded() {
    let doc = inline(&[
        (
            "r.js",
            "const b = document.querySelector('#go');\nb.onclick = () => window.api.go();\n",
        ),
        (
            "p.html",
            "<button id=go onclick=\"go()\">Go</button><script>inline()</script><style>p{}</style>",
        ),
        (
            "s.css",
            "@media (min-width: 10px) { p { color: red } }\np { color: blue; color: red }\n",
        ),
    ]);
    let handler = find(
        &doc,
        ElementKind::EventHandler,
        &[("event", "click"), ("via", "property")],
    );
    assert_eq!(
        handler.semantics["target"],
        SemanticsValue::Map([("dom_id".to_string(), SemanticsValue::Str("go".into()))].into())
    );
    let r = reasons(&doc);
    for code in [
        "INLINE_HANDLER_NOT_ANALYSED",
        "INLINE_SCRIPT_NOT_ANALYSED",
        "INLINE_STYLE_NOT_ANALYSED",
        "CSS_AT_RULE_NOT_ANALYSED",
    ] {
        assert!(r.contains(&code), "{code} not emitted");
    }
    // Duplicate declarations are kept in order.
    let rule = find(&doc, ElementKind::StyleRule, &[("selector", "p")]);
    let SemanticsValue::List(decls) = &rule.semantics["declarations"] else {
        panic!()
    };
    assert_eq!(decls.len(), 2);
    // Without package.json no role can be assigned.
    assert!(doc
        .elements
        .iter()
        .all(|e| str_of(e, "process") == Some("unresolved")));
}

#[test]
fn counter_is_fair2_with_everything_classified() {
    let doc = counter();
    assert_eq!(doc.contract, FAIR_CONTRACT);
    let unclassified: Vec<_> = doc
        .elements
        .iter()
        .filter(|e| e.kind == ElementKind::Unknown || e.representability.reason.is_some())
        .map(|e| e.id.as_str())
        .collect();
    assert!(unclassified.is_empty(), "{unclassified:?}");
}

fn related(
    doc: &FairDocument,
    subject: &FairElement,
    relation: Relation,
    object: &FairElement,
) -> Basis {
    doc.relationships
        .iter()
        .find(|r| r.subject == subject.id && r.relation == relation && r.object == object.id)
        .unwrap_or_else(|| panic!("no {relation:?} from {} to {}", subject.id, object.id))
        .basis
}

#[test]
fn counter_relationships_trace_add_from_click_to_state() {
    let doc = counter();
    let click = find(&doc, ElementKind::EventHandler, &[("event", "click")]);
    let paste = find(&doc, ElementKind::EventHandler, &[("event", "paste")]);
    let button = find(&doc, ElementKind::Component, &[("tag", "button")]);
    let input = find(&doc, ElementKind::Component, &[("tag", "input")]);
    let bridge = find(&doc, ElementKind::PreloadBridge, &[("key", "counter")]);
    let add_r = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "counter:add"), ("side", "renderer")],
    );
    let add_m = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "counter:add"), ("side", "main")],
    );
    let get_r = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "counter:get"), ("side", "renderer")],
    );
    let get_m = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "counter:get"), ("side", "main")],
    );
    let count = find(&doc, ElementKind::StateStore, &[("name", "count")]);
    let startup = find(&doc, ElementKind::BridgeCall, &[("bridge", "counter.get")]);

    assert_eq!(
        related(&doc, click, Relation::Handles, button),
        Basis::Derived
    );
    assert_eq!(
        related(&doc, paste, Relation::Handles, input),
        Basis::Derived
    );
    assert_eq!(
        related(&doc, click, Relation::Invokes, bridge),
        Basis::Derived
    );
    assert_eq!(
        related(&doc, bridge, Relation::Exposes, add_r),
        Basis::Extracted
    );
    assert_eq!(
        related(&doc, bridge, Relation::Exposes, get_r),
        Basis::Extracted
    );
    assert_eq!(
        related(&doc, add_r, Relation::Invokes, add_m),
        Basis::Derived
    );
    assert_eq!(
        related(&doc, get_r, Relation::Invokes, get_m),
        Basis::Derived
    );
    assert_eq!(
        related(&doc, add_m, Relation::Mutates, count),
        Basis::Derived
    );
    assert_eq!(related(&doc, add_m, Relation::Reads, count), Basis::Derived);
    assert_eq!(related(&doc, get_m, Relation::Reads, count), Basis::Derived);
    assert_eq!(
        related(&doc, startup, Relation::Invokes, bridge),
        Basis::Derived
    );
    // counter:get only reads.
    assert!(!doc
        .relationships
        .iter()
        .any(|r| r.subject == get_m.id && r.relation == Relation::Mutates));

    let window = find(
        &doc,
        ElementKind::WindowLifecycle,
        &[("api", "BrowserWindow(instance).loadFile")],
    );
    let html = find(&doc, ElementKind::Component, &[("tag", "html")]);
    assert_eq!(related(&doc, window, Relation::Loads, html), Basis::Derived);
    let rule = find(
        &doc,
        ElementKind::StyleRule,
        &[("selector", "#window-amount")],
    );
    assert_eq!(related(&doc, rule, Relation::Styles, input), Basis::Derived);
    let main = find(&doc, ElementKind::Component, &[("tag", "main")]);
    assert_eq!(
        related(&doc, main, Relation::Contains, input),
        Basis::Extracted
    );
    // `html, body` is not a simple ID selector, so it styles nothing.
    let compound = find(&doc, ElementKind::StyleRule, &[("selector", "html, body")]);
    assert!(!doc.relationships.iter().any(|r| r.subject == compound.id));
    // Derived relationships name both ends as evidence.
    for r in doc
        .relationships
        .iter()
        .filter(|r| r.basis == Basis::Derived)
    {
        assert_eq!(r.evidence, vec![r.subject.clone(), r.object.clone()]);
    }
}

#[test]
fn counter_project_record() {
    let doc = counter();
    let entries: Vec<(&str, &str)> = doc
        .project
        .entry_points
        .iter()
        .map(|e| (e.path.as_str(), e.role.as_str()))
        .collect();
    assert_eq!(
        entries,
        [
            ("src/index.html", "renderer"),
            ("src/main.js", "main"),
            ("src/preload.js", "preload"),
            ("src/renderer.js", "renderer"),
            ("src/style.css", "renderer"),
        ]
    );
    let manifest = find(
        &doc,
        ElementKind::PackageManifest,
        &[("main", "src/main.js")],
    );
    assert_eq!(
        doc.project.entry_points[1].evidence,
        vec![manifest.id.clone()]
    );
    let detections = &doc.project.framework_detections;
    assert_eq!(detections.len(), 1);
    assert_eq!(detections[0].framework, "electron");
    assert_eq!(detections[0].version.as_deref(), Some("33.2.1"));
    assert_eq!(detections[0].evidence.len(), 3);
}

#[test]
fn ambiguous_matches_produce_no_relationship() {
    let doc = inline(&[
        ("a.html", "<p id=x></p><p id=x></p>"),
        (
            "r.js",
            "const p = document.getElementById('x');\np.addEventListener('click', () => {});\n",
        ),
        ("s.css", "#x { color: red }\n"),
    ]);
    find(&doc, ElementKind::EventHandler, &[("event", "click")]);
    assert!(
        !doc.relationships
            .iter()
            .any(|r| matches!(r.relation, Relation::Handles | Relation::Styles)),
        "{:?}",
        doc.relationships
    );
}

// ---- the DEL-B01-REACT fixture, extracted from source ----------------------

fn react_source() -> FairDocument {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/disparates/electron-react-counter/src");
    extract_path(
        &path,
        "fixtures/disparates/electron-react-counter/src",
        &Budgets::default(),
    )
    .expect("react fixture source extracts")
}

#[test]
fn react_source_matches_golden() {
    let golden =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/electron-react-counter.fair.json");
    let actual = react_source().canonical_json();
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
fn react_source_is_deterministic() {
    assert_eq!(
        react_source().canonical_json(),
        react_source().canonical_json()
    );
}

#[test]
fn react_source_classifies_react_constructs() {
    let doc = react_source();
    // Hooks.
    let count = find(
        &doc,
        ElementKind::StateStore,
        &[("hook", "useState"), ("name", "count")],
    );
    assert_eq!(str_of(count, "hook"), Some("useState"));
    assert_eq!(str_of(count, "initial"), Some("0"));
    find(&doc, ElementKind::StateStore, &[("name", "amount")]);
    find(&doc, ElementKind::StateStore, &[("name", "pending")]);
    let effect = find(&doc, ElementKind::Hook, &[("hook", "useEffect")]);
    assert!(effect.semantics.contains_key("window_calls"));
    let add = find(&doc, ElementKind::Hook, &[("name", "handleAdd")]);
    assert_eq!(str_of(add, "hook"), Some("useCallback"));
    // The JSX tree, with ids that the joins need.
    let input = find(&doc, ElementKind::Component, &[("tag", "input")]);
    let button = find(&doc, ElementKind::Component, &[("tag", "button")]);
    // Both frameworks are detected from imports alone: the source tree has
    // no package.json, so no version is recorded.
    let frameworks: Vec<&str> = doc
        .project
        .framework_detections
        .iter()
        .map(|f| f.framework.as_str())
        .collect();
    assert_eq!(frameworks, ["electron", "react"]);
    assert!(doc
        .project
        .framework_detections
        .iter()
        .all(|f| f.version.is_none()));
    // Synthetic handlers.
    let click = find(&doc, ElementKind::EventHandler, &[("event", "click")]);
    assert_eq!(str_of(click, "via"), Some("jsx_prop"));
    let paste = find(&doc, ElementKind::EventHandler, &[("event", "paste")]);
    assert_eq!(
        paste.semantics.get("prevents_default"),
        Some(&SemanticsValue::Bool(true))
    );
    let change = find(&doc, ElementKind::EventHandler, &[("event", "change")]);
    // The click-to-state chain over the React tree.
    assert_eq!(
        related(&doc, click, Relation::Handles, button),
        Basis::Derived
    );
    assert_eq!(
        related(&doc, paste, Relation::Handles, input),
        Basis::Derived
    );
    let amount = find(&doc, ElementKind::StateStore, &[("name", "amount")]);
    assert_eq!(
        related(&doc, change, Relation::Mutates, amount),
        Basis::Derived
    );
    let bridge = find(&doc, ElementKind::PreloadBridge, &[("key", "counter")]);
    assert_eq!(
        related(&doc, click, Relation::Invokes, bridge),
        Basis::Derived
    );
    // The hook state `count` in the renderer, not the main-process `count`.
    let hook_count = find(
        &doc,
        ElementKind::StateStore,
        &[("hook", "useState"), ("name", "count")],
    );
    assert_eq!(
        related(&doc, click, Relation::Mutates, hook_count),
        Basis::Derived
    );
    let rule = find(&doc, ElementKind::StyleRule, &[("selector", "#window-add")]);
    assert_eq!(
        related(&doc, rule, Relation::Styles, button),
        Basis::Derived
    );
    let app_component = find(&doc, ElementKind::Component, &[("tag", "App")]);
    let strict = find(&doc, ElementKind::Component, &[("tag", "StrictMode")]);
    assert_eq!(
        related(&doc, strict, Relation::Contains, app_component),
        Basis::Extracted
    );
}

#[test]
fn react_source_has_no_unclassified_elements() {
    let doc = react_source();
    let unclassified: Vec<_> = doc
        .elements
        .iter()
        .filter(|e| e.kind == ElementKind::Unknown || e.representability.reason.is_some())
        .map(|e| e.id.as_str())
        .collect();
    assert!(unclassified.is_empty(), "{unclassified:?}");
}

#[test]
fn jsx_fragments_arrows_and_member_tags_are_tree_built() {
    let doc = inline(&[(
        "app.tsx",
        r#"
import React from 'react';
const items = ['a'];
function List() {
  return (
    <>
      <ul>
        {items.map((item) => (
          <li key={item}>{item}</li>
        ))}
      </ul>
      <React.Fragment>
        <p id="end">done</p>
      </React.Fragment>
    </>
  );
}
"#,
    )]);
    // Fragments produce no element; children attach to the nearest ancestor.
    let ul = find(&doc, ElementKind::Component, &[("tag", "ul")]);
    let li = find(&doc, ElementKind::Component, &[("tag", "li")]);
    assert_eq!(related(&doc, ul, Relation::Contains, li), Basis::Extracted);
    fn parent_of(e: &FairElement) -> Option<&str> {
        str_of(e, "parent")
    }
    assert_eq!(parent_of(ul), None, "ul sits under a fragment");
    // A member-expression tag keeps its dotted name, and is a real ancestor.
    let p = find(&doc, ElementKind::Component, &[("tag", "p")]);
    let fragment = find(&doc, ElementKind::Component, &[("tag", "React.Fragment")]);
    assert_eq!(
        related(&doc, fragment, Relation::Contains, p),
        Basis::Extracted
    );
    assert_eq!(
        parent_of(fragment),
        None,
        "React.Fragment sits in a fragment"
    );
    // Text reaches its parent through the expression-container arrow.
    let text = str_of(p, "text");
    assert_eq!(text, Some("done"), "{:?}", p.semantics);
}

#[test]
fn bridges_exposed_by_name_and_nested_members_join() {
    let doc = inline(&[
        (
            "preload.js",
            r#"
const { contextBridge, ipcRenderer } = require('electron');
const api = {
  fs: {
    readFile: () => ipcRenderer.invoke('fs:readFile'),
    writeFile: () => ipcRenderer.invoke('fs:writeFile'),
  },
  ping: () => ipcRenderer.invoke('ping'),
};
contextBridge.exposeInMainWorld('api', api);
"#,
        ),
        (
            "main.js",
            r#"
const { ipcMain } = require('electron');
ipcMain.handle('fs:readFile', () => '');
ipcMain.handle('fs:writeFile', () => {});
ipcMain.handle('ping', () => 'pong');
"#,
        ),
        (
            "renderer.js",
            r#"
window.api.fs.readFile('a');
window.api.ping();
"#,
        ),
    ]);
    let bridge = find(&doc, ElementKind::PreloadBridge, &[("key", "api")]);
    let members = bridge
        .semantics
        .get("members")
        .expect("members recorded")
        .clone();
    let SemanticsValue::Map(members) = members else {
        panic!("members is a map");
    };
    for name in ["fs.readFile", "fs.writeFile", "ping"] {
        assert!(members.contains_key(name), "missing member {name}");
    }
    // exposes: the nested members' renderer-side calls are in the bridge.
    let read_r = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "fs:readFile"), ("side", "renderer")],
    );
    assert_eq!(
        related(&doc, bridge, Relation::Exposes, read_r),
        Basis::Extracted
    );
    // invokes: renderer bridge calls, including the nested path.
    let call = find(
        &doc,
        ElementKind::BridgeCall,
        &[("bridge", "api.fs.readFile")],
    );
    assert_eq!(
        related(&doc, call, Relation::Invokes, bridge),
        Basis::Derived
    );
    let read_m = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "fs:readFile"), ("side", "main")],
    );
    assert_eq!(
        related(&doc, read_r, Relation::Invokes, read_m),
        Basis::Derived
    );
}

#[test]
fn class_rules_style_every_component_carrying_the_token() {
    let doc = inline(&[
        (
            "index.html",
            "<div class=\"card wide\"></div><span class=\"card\"></span><em class=\"cardwide\"></em>",
        ),
        (
            "style.css",
            ".card { color: red; }\n.cardwide { color: blue; }\n.card.wide { margin: 0; }\n",
        ),
    ]);
    let rule = find(&doc, ElementKind::StyleRule, &[("selector", ".card")]);
    let div = find(&doc, ElementKind::Component, &[("tag", "div")]);
    let span = find(&doc, ElementKind::Component, &[("tag", "span")]);
    let em = find(&doc, ElementKind::Component, &[("tag", "em")]);
    // A class rule styles every component with the token, not one unique match.
    assert_eq!(related(&doc, rule, Relation::Styles, div), Basis::Derived);
    assert_eq!(related(&doc, rule, Relation::Styles, span), Basis::Derived);
    // `cardwide` is a different token than `card`.
    assert!(!doc
        .relationships
        .iter()
        .any(|r| r.subject == rule.id && r.object == em.id));
    // A compound selector is not a simple class, so it joins nothing.
    let compound = find(&doc, ElementKind::StyleRule, &[("selector", ".card.wide")]);
    assert!(!doc.relationships.iter().any(|r| r.subject == compound.id));
}

#[test]
fn corpus_sources_match_goldens() {
    for label in [
        "electron-file-explorer",
        "electron-text-editor",
        "electron-task-manager",
        "electron-markdown-preview",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../fixtures/disparates/{label}/src"));
        let doc = extract_path(
            &path,
            &format!("fixtures/disparates/{label}/src"),
            &Budgets::default(),
        )
        .unwrap_or_else(|e| panic!("{label}: {e}"));
        let golden =
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/golden/{label}.fair.json"));
        let actual = doc.canonical_json();
        if std::env::var_os("GOLDEN_UPDATE").is_some() {
            std::fs::write(&golden, &actual).expect("write golden");
        }
        let expected =
            std::fs::read_to_string(&golden).expect("golden present (run with GOLDEN_UPDATE=1)");
        assert_eq!(actual, expected, "{label} drifted from its golden file");
        assert_eq!(
            actual,
            extract_path(
                &path,
                &format!("fixtures/disparates/{label}/src"),
                &Budgets::default()
            )
            .expect("re-extract")
            .canonical_json(),
            "{label} is not deterministic"
        );
        assert!(
            !doc.elements
                .iter()
                .any(|e| e.representability.reason.as_deref() == Some("PARSE_FAILED")),
            "{label} has parse failures"
        );
    }
}

#[test]
fn corpus_bridges_and_channels_join() {
    // Named-const bridge with flat members.
    let tasks = || {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/disparates/electron-task-manager/src");
        extract_path(
            &path,
            "fixtures/disparates/electron-task-manager/src",
            &Budgets::default(),
        )
        .expect("task-manager extracts")
    };
    let doc = tasks();
    let bridge = find(&doc, ElementKind::PreloadBridge, &[("key", "tasks")]);
    assert_eq!(str_of(bridge, "exposed_via"), Some("binding"));
    for member in ["list", "add", "toggle", "delete"] {
        assert!(
            bridge
                .semantics
                .get("members")
                .is_some_and(|m| { matches!(m, SemanticsValue::Map(m) if m.contains_key(member)) }),
            "missing member {member}"
        );
    }
    let call = find(&doc, ElementKind::BridgeCall, &[("bridge", "tasks.add")]);
    assert_eq!(
        related(&doc, call, Relation::Invokes, bridge),
        Basis::Derived
    );
    let add_m = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "tasks:add"), ("side", "main")],
    );
    let add_r = find(
        &doc,
        ElementKind::IpcChannel,
        &[("channel", "tasks:add"), ("side", "renderer")],
    );
    assert_eq!(
        related(&doc, add_r, Relation::Invokes, add_m),
        Basis::Derived
    );

    // Named-const bridge with nested members.
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/disparates/electron-markdown-preview/src");
    let doc = extract_path(
        &path,
        "fixtures/disparates/electron-markdown-preview/src",
        &Budgets::default(),
    )
    .expect("markdown-preview extracts");
    let bridge = find(&doc, ElementKind::PreloadBridge, &[("key", "electronAPI")]);
    for member in [
        "fs.readFile",
        "fs.writeFile",
        "dialog.openFile",
        "dialog.saveFile",
    ] {
        assert!(
            bridge
                .semantics
                .get("members")
                .is_some_and(|m| { matches!(m, SemanticsValue::Map(m) if m.contains_key(member)) }),
            "missing member {member}"
        );
    }
    let call = find(
        &doc,
        ElementKind::BridgeCall,
        &[("bridge", "electronAPI.dialog.openFile")],
    );
    assert_eq!(
        related(&doc, call, Relation::Invokes, bridge),
        Basis::Derived
    );
    // The static BrowserWindow call the sweep classified.
    find(
        &doc,
        ElementKind::WindowLifecycle,
        &[("api", "BrowserWindow.getAllWindows")],
    );
}

#[test]
fn source_pages_resolve_renderer_roles() {
    let doc = react_source();
    // The page's root-relative script, the component it imports, and the
    // stylesheet that component imports are all renderer code, with the
    // resolving element as evidence.
    for path in [
        "renderer/src/main.tsx",
        "renderer/src/App.tsx",
        "renderer/src/style.css",
    ] {
        assert!(
            doc.elements
                .iter()
                .filter(|e| e.provenance.file == path)
                .all(|e| str_of(e, "process") == Some("renderer")),
            "{path} is not fully renderer"
        );
    }
    let entries: Vec<(&str, &str)> = doc
        .project
        .entry_points
        .iter()
        .map(|e| (e.path.as_str(), e.role.as_str()))
        .collect();
    for path in [
        "renderer/src/main.tsx",
        "renderer/src/App.tsx",
        "renderer/src/style.css",
    ] {
        assert!(
            entries.contains(&(path, "renderer")),
            "no renderer entry for {path}"
        );
    }
    // main.ts is the main process, but this tree has no package.json to
    // prove it, so it stays unresolved.
    assert!(doc
        .elements
        .iter()
        .filter(|e| e.provenance.file == "main.ts")
        .all(|e| str_of(e, "process") == Some("unresolved")));
}

#[test]
fn ambiguous_page_references_join_nothing() {
    let doc = inline(&[
        (
            "pages/index.html",
            "<html><body><script src=\"/app.js\"></script></body></html>",
        ),
        ("app.js", ""),
        ("pages/app.js", ""),
    ]);
    // `/app.js` resolves against the page directory and the tree root; both
    // exist, so the join is ambiguous and produces no entry.
    assert!(doc.project.entry_points.is_empty());
    assert!(doc
        .elements
        .iter()
        .all(|e| str_of(e, "process") == Some("unresolved")));
}

#[test]
fn sibling_source_maps_record_original_origins() {
    // A hand-written v3 map for a two-line bundle: generated line 1 column 0
    // comes from `../src/one.ts` line 5, line 2 column 0 from `../src/two.ts`
    // line 7 (the mappings are `AAIA;ACEA` in base64 VLQ).
    let doc = inline(&[
        (
            "dist/app.js",
            "function a() { return 1; }\nfunction b() { return 2; }\n",
        ),
        (
            "dist/app.js.map",
            r#"{"version":3,"file":"app.js","sources":["../src/one.ts","../src/two.ts"],"sourcesContent":[null,null],"names":[],"mappings":"AAIA;ACEA"}"#,
        ),
        ("dist/app.js.map.bak", "not a map that is read"),
    ]);
    let a = find(&doc, ElementKind::LogicUnit, &[("name", "a")]);
    let origin = a.semantics.get("source_origin");
    let SemanticsValue::Map(origin) = origin.expect("a has a source origin") else {
        panic!("source_origin is a map");
    };
    assert_eq!(
        origin.get("source"),
        Some(&SemanticsValue::Str("../src/one.ts".into()))
    );
    assert_eq!(origin.get("line"), Some(&SemanticsValue::Int(5)));
    // The element's own provenance stays exact on the bundle.
    assert_eq!(a.provenance.file, "dist/app.js");
    let b = find(&doc, ElementKind::LogicUnit, &[("name", "b")]);
    let SemanticsValue::Map(origin) = b.semantics.get("source_origin").expect("b mapped") else {
        panic!("source_origin is a map");
    };
    assert_eq!(
        origin.get("source"),
        Some(&SemanticsValue::Str("../src/two.ts".into()))
    );
    assert_eq!(origin.get("line"), Some(&SemanticsValue::Int(7)));
}

#[test]
fn dependencies_are_classified_against_the_installed_tree() {
    let root = std::env::temp_dir().join(format!("goya-dep-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).expect("mkdir src");
    std::fs::create_dir_all(root.join("node_modules/react")).expect("mkdir react");
    std::fs::create_dir_all(root.join("node_modules/@scope/pkg")).expect("mkdir scoped");
    std::fs::create_dir_all(root.join("node_modules/left-out")).expect("mkdir extra");
    std::fs::write(
        root.join("package.json"),
        r#"{"name":"t","version":"0.1.0","main":"src/main.js","dependencies":{"react":"^18","../escape":"1"},"devDependencies":{"@scope/pkg":"1.0.0"},"optionalDependencies":{"missing":"*"}}"#,
    )
    .expect("write package.json");
    std::fs::write(root.join("src/main.js"), "require('react');").expect("write main.js");
    std::fs::write(
        root.join("node_modules/react/package.json"),
        r#"{"name":"react","version":"18.3.1"}"#,
    )
    .expect("write react package.json");
    std::fs::write(
        root.join("node_modules/@scope/pkg/package.json"),
        r#"{"name":"@scope/pkg","version":"1.0.0"}"#,
    )
    .expect("write scoped package.json");
    // `left-out` is installed but not a manifest dependency: not classified.
    std::fs::write(
        root.join("node_modules/left-out/package.json"),
        r#"{"name":"left-out","version":"9.9.9"}"#,
    )
    .expect("write extra package.json");

    let doc = extract_path(&root, "dep-test", &Budgets::default()).expect("extracts");
    let manifest = find(&doc, ElementKind::PackageManifest, &[("name", "t")]);
    let SemanticsValue::Map(installed) = manifest
        .semantics
        .get("dependencies_installed")
        .expect("dependencies classified")
    else {
        panic!("dependencies_installed is a map");
    };
    assert_eq!(
        installed.get("react"),
        Some(&SemanticsValue::Str("18.3.1".into()))
    );
    assert_eq!(
        installed.get("@scope/pkg"),
        Some(&SemanticsValue::Str("1.0.0".into()))
    );
    // An invalid dependency name is refused, not followed.
    assert_eq!(installed.get("missing"), Some(&SemanticsValue::Bool(false)));
    // Installed-but-undeclared packages are not classified, and a name that
    // could escape the tree is refused, not followed.
    assert!(!installed.contains_key("left-out"));
    assert_eq!(
        installed.get("../escape"),
        Some(&SemanticsValue::Str("invalid name".into()))
    );
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn the_bundled_distribution_resolves_window_page_and_preload() {
    // `app-dist` is the built output: main.js is TypeScript compiled through
    // a CommonJS interop wrapper (`node_path_1.default.join`), and the page
    // sits beside it in the tree.
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/disparates/electron-react-counter/app-dist");
    let doc = extract_path(
        &path,
        "fixtures/disparates/electron-react-counter/app-dist",
        &Budgets::default(),
    )
    .expect("app-dist extracts");
    let entries: Vec<(&str, &str)> = doc
        .project
        .entry_points
        .iter()
        .map(|e| (e.path.as_str(), e.role.as_str()))
        .collect();
    assert_eq!(
        entries.iter().filter(|(_, role)| *role == "main").count(),
        1
    );
    assert!(entries.contains(&("preload.js", "preload")));
    assert!(entries.contains(&("renderer/index.html", "renderer")));
    // The window's loadFile joins the page it loads.
    let loads: Vec<_> = doc
        .relationships
        .iter()
        .filter(|r| r.relation == Relation::Loads)
        .collect();
    assert_eq!(loads.len(), 1);
    assert!(loads[0].subject.starts_with("main.js#"));
    assert_eq!(loads[0].object, "renderer/index.html#component.0001");
    // Every preload element carries the preload role.
    assert!(doc
        .elements
        .iter()
        .filter(|e| e.provenance.file == "preload.js")
        .all(|e| str_of(e, "process") == Some("preload")));
}

// ---- packed distribution targets (tar.gz, zip) -----------------------------

const EOCD: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;

fn ustar_entry(name: &str, data: &[u8], typeflag: u8) -> Vec<u8> {
    let mut header = vec![0u8; 512];
    let name_bytes = name.as_bytes();
    let name_len = name_bytes.len().min(100);
    header[..name_len].copy_from_slice(&name_bytes[..name_len]);
    let size_field = format!("{:011o}\0", data.len());
    header[124..124 + size_field.len()].copy_from_slice(size_field.as_bytes());
    header[156] = typeflag;
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    let mut sum = 0u64;
    for (index, byte) in header.iter().enumerate() {
        sum += if (148..156).contains(&index) {
            u64::from(b' ')
        } else {
            u64::from(*byte)
        };
    }
    let checksum = format!("{:06o}\0 ", sum);
    header[148..156].copy_from_slice(checksum.as_bytes());
    let mut out = header;
    out.extend_from_slice(data);
    let padding = (512 - data.len() % 512) % 512;
    out.extend(std::iter::repeat_n(0u8, padding));
    out
}

fn tar_gz(entries: Vec<Vec<u8>>) -> Vec<u8> {
    use std::io::Write;
    let mut tar = Vec::new();
    for entry in entries {
        tar.extend(entry);
    }
    tar.extend(vec![0u8; 1024]);
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&tar).expect("gzip write");
    encoder.finish().expect("gzip finish")
}

fn tar_blocks_from_tree(entries: &[(String, Node)], prefix: &str) -> Vec<Vec<u8>> {
    let mut blocks = Vec::new();
    for (name, node) in entries {
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        match node {
            Node::File(bytes) => blocks.push(ustar_entry(&path, bytes, b'0')),
            Node::Dir(children) => blocks.extend(tar_blocks_from_tree(children, &path)),
            Node::Raw(_) => {}
        }
    }
    blocks
}

#[test]
fn tar_gz_extraction_equals_directory_extraction() {
    let archive = tar_gz(tar_blocks_from_tree(&tree(&fixture()), ""));
    let inventory = material::from_tar_gz(&archive, &Budgets::default()).expect("tar.gz extracts");
    let doc = extract_inventory(inventory, LABEL, None).expect("extracts");
    assert_eq!(doc.canonical_json(), counter().canonical_json());
}

#[test]
fn tar_gz_hostile_and_special_entries() {
    let budgets = Budgets::default();
    // A name that escapes the root is refused, not skipped.
    let escape = tar_gz(vec![ustar_entry("../evil.js", b"x", b'0')]);
    assert!(matches!(
        material::from_tar_gz(&escape, &budgets),
        Err(ExtractError::Invalid(_))
    ));
    // A corrupted header checksum is refused.
    let mut corrupt = tar_gz(vec![ustar_entry("a.js", b"x", b'0')]);
    corrupt[3] ^= 0xff;
    assert!(matches!(
        material::from_tar_gz(&corrupt, &budgets),
        Err(ExtractError::Invalid(_))
    ));
    // Links and devices are recorded and skipped.
    let links = tar_gz(vec![
        ustar_entry("link.js", b"target.js", b'2'),
        ustar_entry("dev", b"", b'3'),
    ]);
    let inventory = material::from_tar_gz(&links, &budgets).expect("extracts");
    assert!(inventory.files.is_empty());
    assert!(inventory
        .skipped
        .iter()
        .any(|s| s.path == "link.js" && s.reason == "SYMLINK_NOT_FOLLOWED"));
    assert!(inventory
        .skipped
        .iter()
        .any(|s| s.path == "dev" && s.reason == "EXCLUDED_DIRECTORY"));
    // A gzip bomb over the file budget is a budget error.
    let tiny = Budgets {
        max_file_bytes: 4,
        ..Budgets::default()
    };
    let big = tar_gz(vec![ustar_entry("big.js", &[b'x'; 100], b'0')]);
    assert!(matches!(
        material::from_tar_gz(&big, &tiny),
        Err(ExtractError::Budget(_))
    ));
    // A long GNU name and a PAX path both carry the real file through.
    let long_name = format!("{}.js", "d".repeat(150));
    let long = tar_gz(vec![
        ustar_entry(&long_name, b"content", b'0'),
        ustar_entry("pax-index", b"", b'x'),
    ]);
    assert!(material::from_tar_gz(&long, &budgets).is_ok());
}

fn zip_archive(entries: Vec<(&str, u16, Vec<u8>, u32, u32)>) -> Vec<u8> {
    // (name, method, stored-or-deflated bytes, uncompressed length, crc)
    let mut out = Vec::new();
    let mut offsets = Vec::new();
    for (name, method, data, uncompressed, crc) in &entries {
        offsets.push(out.len() as u32);
        let local_at = out.len();
        out.extend_from_slice(&LOCAL.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // time + date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // compressed
        out.extend_from_slice(&(*uncompressed).to_le_bytes()); // uncompressed
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        let _ = local_at;
    }
    let directory_at = out.len();
    for (index, (name, method, data, uncompressed, crc)) in entries.iter().enumerate() {
        out.extend_from_slice(&CENTRAL.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version made by
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // time + date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // compressed
        out.extend_from_slice(&(*uncompressed).to_le_bytes()); // uncompressed
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out.extend_from_slice(&0u16.to_le_bytes()); // disk start
        out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        out.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        out.extend_from_slice(&offsets[index].to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    let central_size = (out.len() - directory_at) as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&EOCD.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // this disk
    out.extend_from_slice(&0u16.to_le_bytes()); // directory disk
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&directory_at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    out
}

fn deflate(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(data).expect("deflate write");
    encoder.finish().expect("deflate finish")
}

#[test]
fn zip_stored_and_deflated_entries_extract() {
    let source = b"exports.add = (a, b) => a + b;\n";
    let archive = zip_archive(vec![
        (
            "main.js",
            0u16,
            source.to_vec(),
            source.len() as u32,
            crc32fast::hash(source),
        ),
        (
            "renderer.js",
            8u16,
            deflate(source),
            source.len() as u32,
            crc32fast::hash(source),
        ),
    ]);
    eprintln!(
        "archive len {} source {} deflated {} local2 {}",
        archive.len(),
        source.len(),
        deflate(source).len(),
        30 + "renderer.js".len() + deflate(source).len()
    );
    let inventory = match material::from_zip(&archive, &Budgets::default()) {
        Ok(i) => i,
        Err(e) => panic!("zip extracts: {e}"),
    };
    assert_eq!(inventory.files.len(), 2);
    assert_eq!(inventory.files[0].path, "main.js");
    assert_eq!(inventory.files[0].bytes, source);
    assert_eq!(inventory.files[1].bytes, source);
}

#[test]
fn zip_hostile_entries_are_refused() {
    let budgets = Budgets::default();
    let source = b"app";
    // A wrong CRC is refused: the directory's word must match the bytes.
    let bad_crc = zip_archive(vec![(
        "a.js",
        0,
        source.to_vec(),
        source.len() as u32,
        0xdead_beef,
    )]);
    assert!(matches!(
        material::from_zip(&bad_crc, &budgets),
        Err(ExtractError::Invalid(_))
    ));
    // An escaping name is refused.
    let escape = zip_archive(vec![(
        "../a.js",
        0,
        source.to_vec(),
        source.len() as u32,
        crc32fast::hash(source),
    )]);
    assert!(matches!(
        material::from_zip(&escape, &budgets),
        Err(ExtractError::Invalid(_))
    ));
    // The encryption flag is refused outright.
    let mut encrypted = zip_archive(vec![(
        "a.js",
        0,
        source.to_vec(),
        source.len() as u32,
        crc32fast::hash(source),
    )]);
    encrypted[local_flags_offset(0)] |= 1;
    assert!(matches!(
        material::from_zip(&encrypted, &budgets),
        Err(ExtractError::Invalid(_))
    ));
    // Not a zip at all.
    assert!(matches!(
        material::from_zip(b"definitely not a zip archive", &budgets),
        Err(ExtractError::Invalid(_))
    ));
}

/// Byte offset of the local header's flags field for the first entry.
fn local_flags_offset(index: usize) -> usize {
    // local header: 30 bytes fixed + name (here always "a.js", 4 bytes)
    // + data ("app", 3 bytes) per preceding entry.
    index * 37 + 6
}

#[test]
fn packed_targets_are_dispatched_by_extension() {
    let root = std::env::temp_dir().join(format!("goya-archive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let archive = tar_gz(vec![ustar_entry(
        "package.json",
        br#"{"name":"packed","version":"1.0.0","main":"main.js"}"#,
        b'0',
    )]);
    let tgz = root.join("app.tar.gz");
    std::fs::write(&tgz, &archive).expect("write tar.gz");
    let doc = extract_path(&tgz, "app.tar.gz", &Budgets::default()).expect("tar.gz dispatches");
    assert_eq!(
        str_of(
            find(&doc, ElementKind::PackageManifest, &[("name", "packed")]),
            "name"
        ),
        Some("packed")
    );
    let zip = root.join("app.zip");
    std::fs::write(
        &zip,
        zip_archive(vec![(
            "package.json",
            0,
            br#"{"name":"packed-zip","version":"1.0.0"}"#.to_vec(),
            39,
            crc32fast::hash(br#"{"name":"packed-zip","version":"1.0.0"}"#),
        )]),
    )
    .expect("write zip");
    let doc = extract_path(&zip, "app.zip", &Budgets::default()).expect("zip dispatches");
    assert!(doc
        .elements
        .iter()
        .any(|e| str_of(e, "name") == Some("packed-zip")));
    let unsupported = root.join("app.unknown-ext");
    std::fs::write(&unsupported, b"whatever").expect("write");
    assert!(matches!(
        extract_path(&unsupported, "app.unknown-ext", &Budgets::default()),
        Err(ExtractError::Invalid(_))
    ));
    std::fs::remove_dir_all(&root).expect("cleanup");
}

#[test]
fn debian_packages_unpack_their_data_tree() {
    // An ar archive: debian-binary, control.tar.gz (metadata, discarded),
    // data.tar.gz (the installed tree, under the Debian `./` prefix).
    let control = tar_gz(vec![
        ustar_entry("./", b"", b'5'),
        ustar_entry("./control", b"Package: app\n", b'0'),
    ]);
    let data = tar_gz(vec![
        ustar_entry("./", b"", b'5'),
        ustar_entry("./opt/", b"", b'5'),
        ustar_entry(
            "./opt/app/package.json",
            br#"{"name":"debbed","version":"3.1.0","main":"main.js"}"#,
            b'0',
        ),
        ustar_entry(
            "./opt/app/main.js",
            b"function main() {\n  return 0;\n}\nmain();\n",
            b'0',
        ),
    ]);
    fn ar_member(name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let name_field = format!("{name}/");
        let mut header = vec![0u8; 60];
        header[..name_field.len()].copy_from_slice(name_field.as_bytes());
        header[48..48 + format!("{:10}", data.len()).len()]
            .copy_from_slice(format!("{:10}", data.len()).as_bytes());
        header[58..60].copy_from_slice(b"`\n"); // ar member magic
        out.extend(header);
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(b'\n');
        }
        out
    }
    let mut deb = Vec::new();
    deb.extend_from_slice(b"!<arch>\n");
    deb.extend(ar_member("debian-binary", b"2.0\n"));
    deb.extend(ar_member("control.tar.gz", &control));
    deb.extend(ar_member("data.tar.gz", &data));
    let inventory = material::from_deb(&deb, &Budgets::default()).expect("deb extracts");
    let paths: Vec<&str> = inventory.files.iter().map(|f| f.path.as_str()).collect();
    // Raw inventory order is archive order; extract_inventory sorts.
    assert_eq!(paths, ["opt/app/package.json", "opt/app/main.js"]);
    // The control archive is recorded as metadata, never as application
    // material, and the Debian `./` prefix is gone.
    assert!(inventory
        .skipped
        .iter()
        .any(|s| s.path == "control.tar.gz" && s.reason == "EXCLUDED_DIRECTORY"));

    // Through the whole extractor, the payload becomes FAIR. The manifest
    // lookup is tree-root-only, and Debian trees install the app under
    // `opt/<name>/`, so the manifest element is legitimately absent here;
    // the JS is still classified.
    let doc = extract_inventory(inventory, "app.deb", None).expect("extracts");
    assert!(doc
        .elements
        .iter()
        .all(|e| e.kind != ElementKind::PackageManifest));
    find(&doc, ElementKind::LogicUnit, &[("name", "main")]);

    // An xz-compressed data payload is refused rather than extracting a
    // hollow tree.
    let mut xz_deb = deb.clone();
    let data_offset = xz_deb
        .windows(12)
        .position(|w| w == *b"data.tar.gz/")
        .expect("data member found");
    xz_deb.splice(
        data_offset..data_offset + 12,
        b"data.tar.xz/".iter().copied(),
    );
    assert!(matches!(
        material::from_deb(&xz_deb, &Budgets::default()),
        Err(ExtractError::Invalid(_))
    ));
    // Not an ar archive at all.
    assert!(matches!(
        material::from_deb(b"just some bytes", &Budgets::default()),
        Err(ExtractError::Invalid(_))
    ));
}

// ---- RPM -------------------------------------------------------------------

/// A cpio `newc` entry: six-byte magic, thirteen 8-hex-digit fields, the
/// name (length includes its NUL), the data, each padded to four bytes.
fn cpio_entry(name: &str, data: &[u8], mode: u64) -> Vec<u8> {
    let mut header = String::new();
    header.push_str("070701");
    let fields = [
        1, // ino
        mode,
        0, // uid
        0, // gid
        1, // nlink
        0, // mtime
        data.len() as u64,
        0, // devmajor
        0, // devminor
        0, // rdevmajor
        0, // rdevminor
        name.len() as u64 + 1,
        0, // check
    ];
    for field in fields {
        header.push_str(&format!("{field:08X}"));
    }
    let mut out = header.into_bytes();
    let mut name_bytes = name.as_bytes().to_vec();
    name_bytes.push(0);
    out.extend_from_slice(&name_bytes);
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}

fn cpio_trailer() -> Vec<u8> {
    let mut out = cpio_entry("TRAILER!!!", b"", 0);
    while out.len() % 512 != 0 {
        out.push(0);
    }
    out
}

/// An RPM header: magic, a version word, the index count and store size,
/// then 16-byte index entries (tag, type, offset, count) and the store.
/// `pad` mirrors rpm tools, which pad the signature header to an 8-byte
/// boundary but write the main header flush before the payload.
fn rpm_header(entries: &[(u32, u32, u32, u32)], store: &[u8], pad: bool) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0x8E, 0xAD, 0xE6, 0x81]);
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    out.extend_from_slice(&(store.len() as u32).to_be_bytes());
    for (tag, kind, offset, count) in entries {
        out.extend_from_slice(&tag.to_be_bytes());
        out.extend_from_slice(&kind.to_be_bytes());
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&count.to_be_bytes());
    }
    out.extend_from_slice(store);
    if pad {
        while out.len() % 8 != 0 {
            out.push(0);
        }
    }
    out
}

/// A minimal but real-format RPM: lead, an empty signature header, a main
/// header naming the payload format and compressor, and the gzipped cpio
/// payload itself.
fn rpm_package(compressor: &str, payload: &[u8]) -> Vec<u8> {
    let mut lead = vec![0u8; 96];
    lead[0..4].copy_from_slice(&[0xED, 0xAB, 0xEE, 0xDB]);
    lead[4] = 3;
    lead[5] = 0;
    lead[10..10 + 12].copy_from_slice(b"counter-app\0");
    lead[78..80].copy_from_slice(&5u16.to_be_bytes()); // signature type: header

    let format = b"cpio\0";
    let compressor_bytes = format!("{compressor}\0").into_bytes();
    let mut store = Vec::new();
    store.extend_from_slice(format);
    let compressor_at = store.len();
    store.extend_from_slice(&compressor_bytes);

    let mut out = lead;
    out.extend(rpm_header(&[], &[], true));
    out.extend(rpm_header(
        &[
            (1124, 6, 0, format.len() as u32),
            (1125, 6, compressor_at as u32, compressor_bytes.len() as u32),
        ],
        &store,
        false,
    ));
    out.extend_from_slice(payload);
    out
}

#[test]
fn rpm_packages_unpack_their_data_tree() {
    let mut cpio = Vec::new();
    cpio.extend(cpio_entry("./", b"", 0o040_755));
    cpio.extend(cpio_entry("./opt/", b"", 0o040_755));
    cpio.extend(cpio_entry("./opt/counter/", b"", 0o040_755));
    cpio.extend(cpio_entry(
        "./opt/counter/package.json",
        br#"{"name":"rpmed","version":"1.4.0","main":"main.js"}"#,
        0o100_644,
    ));
    cpio.extend(cpio_entry(
        "./opt/counter/main.js",
        b"function main() {\n  return 0;\n}\nmain();\n",
        0o100_644,
    ));
    cpio.extend(cpio_trailer());
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&cpio).expect("gzip write");
    let payload = gz.finish().expect("gzip finish");
    let rpm = rpm_package("gzip", &payload);

    let inventory = material::from_rpm(&rpm, &Budgets::default()).expect("rpm extracts");
    let paths: Vec<&str> = inventory.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["opt/counter/package.json", "opt/counter/main.js"]);
    // Through the whole extractor, the payload becomes FAIR. The installed
    // tree is under `opt/`, so the manifest lookup at the tree root finds
    // nothing; the JS is still classified.
    let doc = extract_inventory(inventory, "app.rpm", None).expect("extracts");
    find(&doc, ElementKind::LogicUnit, &[("name", "main")]);

    // Another payload compression is refused with a rebuild note rather
    // than extracting a hollow tree, and garbage input is refused too.
    let zstd = rpm_package("zstd", &payload);
    refused_with(material::from_rpm(&zstd, &Budgets::default()), "zstd");
    refused_with(
        material::from_rpm(b"not an rpm at all, just bytes", &Budgets::default()),
        "no lead magic",
    );
}

// ---- AppImage / squashfs ---------------------------------------------------

/// A squashfs 4.0 image: a root directory carrying `files` (paths may name
/// one directory level), one block-aligned data block per file, raw
/// metadata blocks, and no fragments. `compression` replaces the
/// compression type field, to synthesize images the extractor must refuse.
fn squashfs_image(files: &[(&str, &[u8])], compression: u16) -> Vec<u8> {
    const BLOCK: u64 = 65_536;
    let mut dirs: Vec<String> = vec![String::new()];
    let mut sorted: Vec<(&str, &[u8])> = files.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    for (path, _) in &sorted {
        if let Some((dir, _)) = path.rsplit_once('/') {
            if !dirs.contains(&dir.to_string()) {
                dirs.push(dir.to_string());
            }
        }
    }
    dirs.sort();

    // Data region: one block slot per file, block-aligned, after the
    // 96-byte superblock.
    let mut data = vec![0u8; files.len() * BLOCK as usize];
    let mut file_blocks: Vec<(u32, u32, bool, u64)> = Vec::new(); // block, stored, compressed, size
    for (index, (_, bytes)) in sorted.iter().enumerate() {
        let compressed = compression == COMPRESSION_TEST_GZIP;
        let stored: Vec<u8> = if compressed {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder.write_all(bytes).expect("deflate write");
            encoder.finish().expect("deflate finish")
        } else {
            bytes.to_vec()
        };
        let stored_len = stored.len() as u32;
        let at = index * BLOCK as usize;
        data[at..at + stored.len()].copy_from_slice(&stored);
        file_blocks.push((index as u32, stored_len, compressed, bytes.len() as u64));
    }

    // Inode table: every directory, then every file, all in one raw
    // metadata block. Offsets are recorded as they are emitted.
    let mut inodes: Vec<u8> = Vec::new();
    let mut inode_offsets: BTreeMap<String, u16> = BTreeMap::new();
    let mut push_u16 = |buffer: &mut Vec<u8>, value: u16| {
        buffer.extend_from_slice(&value.to_le_bytes());
    };
    let mut push_u32 = |buffer: &mut Vec<u8>, value: u32| {
        buffer.extend_from_slice(&value.to_le_bytes());
    };
    for dir in &dirs {
        inode_offsets.insert(dir.clone(), inodes.len() as u16);
        push_u16(&mut inodes, 1); // type: directory
        push_u16(&mut inodes, 0o755);
        push_u16(&mut inodes, 0); // uid
        push_u16(&mut inodes, 0); // guid
        push_u32(&mut inodes, 0); // mtime
        push_u32(&mut inodes, 0); // start_block: filled below
        push_u32(&mut inodes, 2); // nlink
        push_u16(&mut inodes, 0); // file_size: filled below
        push_u16(&mut inodes, 0); // offset
        push_u32(&mut inodes, 0); // i_parent
    }
    for (index, (path, _)) in sorted.iter().enumerate() {
        inode_offsets.insert(path.to_string(), inodes.len() as u16);
        let (block, stored, compressed, size) = file_blocks[index];
        push_u16(&mut inodes, 2); // type: regular file
        push_u16(&mut inodes, 0o644);
        push_u16(&mut inodes, 0);
        push_u16(&mut inodes, 0);
        push_u32(&mut inodes, 0); // mtime
        push_u32(&mut inodes, block); // start_block (block units)
        push_u32(&mut inodes, 0xFFFF_FFFF); // fragment: none
        push_u32(&mut inodes, 0); // block offset into fragment
        push_u32(&mut inodes, size as u32);
        let list_entry = if compressed {
            stored
        } else {
            stored | 0x0100_0000
        };
        push_u32(&mut inodes, list_entry);
    }
    let mut inode_table = inodes;

    // Directory table: one block per directory, each naming its entries.
    let mut dir_table: Vec<u8> = Vec::new();
    let mut dir_starts: BTreeMap<String, usize> = BTreeMap::new();
    for dir in &dirs {
        dir_starts.insert(dir.clone(), dir_table.len());
        let mut names: Vec<(String, u16, u16)> = Vec::new(); // (name, offset, type)
        for d in &dirs {
            let parent = d.rsplit_once('/').map_or("", |(p, _)| p);
            if parent == *dir && !d.is_empty() {
                let name = d.rsplit('/').next().unwrap_or(d).to_string();
                let offset = inode_offsets[d];
                names.push((name, offset, 1));
            }
        }
        for (path, _) in sorted.clone() {
            let (parent, name) = path.rsplit_once('/').map_or(("", path), |(p, n)| (p, n));
            if parent == *dir {
                names.push((name.to_string(), inode_offsets[path], 2));
            }
        }
        names.sort();
        let count = names.len() as u32 - 1;
        dir_table.extend_from_slice(&count.to_le_bytes());
        dir_table.extend_from_slice(&0u32.to_le_bytes()); // inode table block
        dir_table.extend_from_slice(&1u32.to_le_bytes()); // inode number
        for (name, offset, kind) in names {
            dir_table.extend_from_slice(&offset.to_le_bytes());
            dir_table.extend_from_slice(&0i16.to_le_bytes());
            dir_table.extend_from_slice(&kind.to_le_bytes());
            dir_table.extend_from_slice(&(name.len() as u16).to_le_bytes());
            let mut name_bytes = name.into_bytes();
            name_bytes.push(0);
            dir_table.extend_from_slice(&name_bytes);
        }
    }
    // Write each directory's table offset and block length into its inode:
    // base (12 bytes), then start_block at +12 and file_size at +20.
    for dir in &dirs {
        let at = inode_offsets[dir] as usize + 12;
        let start = dir_starts[dir] as u32;
        inode_table[at..at + 4].copy_from_slice(&start.to_le_bytes());
        let end = dir_starts
            .iter()
            .filter(|(_, candidate)| **candidate > dir_starts[dir])
            .map(|(_, candidate)| *candidate)
            .min()
            .unwrap_or(dir_table.len());
        let len = (end - dir_starts[dir]) as u16;
        inode_table[at + 8..at + 10].copy_from_slice(&len.to_le_bytes());
    }

    // Assemble: superblock, data region, then the two raw metadata blocks.
    let inode_table_start = 96 + data.len();
    let directory_table_start = inode_table_start + inode_table.len() + 2;
    let total = directory_table_start + dir_table.len() + 2;
    let mut out: Vec<u8> = Vec::with_capacity(total);
    out.extend_from_slice(b"hsqs");
    out.extend_from_slice(&((dirs.len() + sorted.len()) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // mkfs time
    out.extend_from_slice(&65_536u32.to_le_bytes()); // block size
    out.extend_from_slice(&0u32.to_le_bytes()); // fragments
    out.extend_from_slice(&compression.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes()); // block log
    out.extend_from_slice(&0u16.to_le_bytes()); // flags
    out.extend_from_slice(&1u16.to_le_bytes()); // no_ids
    out.extend_from_slice(&4u16.to_le_bytes()); // major
    out.extend_from_slice(&0u16.to_le_bytes()); // minor
    out.extend_from_slice(&(u64::from(inode_offsets[""])).to_le_bytes()); // root inode
    out.extend_from_slice(&(total as u64).to_le_bytes()); // bytes used
    out.extend_from_slice(&(inode_table_start as u64).to_le_bytes());
    out.extend_from_slice(&(directory_table_start as u64).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // id table
    out.extend_from_slice(&0u64.to_le_bytes()); // export table
    out.extend_from_slice(&0u64.to_le_bytes()); // fragment table
    out.extend_from_slice(&0u64.to_le_bytes()); // xattr table
    out.extend_from_slice(&data);
    out.extend_from_slice(&((inode_table.len() as u16) | 0x8000).to_le_bytes());
    out.extend_from_slice(&inode_table);
    out.extend_from_slice(&((dir_table.len() as u16) | 0x8000).to_le_bytes());
    out.extend_from_slice(&dir_table);
    out
}

const COMPRESSION_TEST_GZIP: u16 = 1;

#[test]
fn app_images_unpack_their_squashfs_tree() {
    let files: Vec<(&str, &[u8])> = vec![
        (
            "package.json",
            br#"{"name":"appimaged","version":"0.9.0","main":"main.js"}"#,
        ),
        ("main.js", b"function main() {\n  return 0;\n}\nmain();\n"),
        (
            "renderer/index.html",
            b"<html><body><p id='count'>0</p></body></html>",
        ),
    ];
    let image = squashfs_image(&files, COMPRESSION_TEST_GZIP);
    let inventory = material::from_app_image(&image, &Budgets::default()).expect("image extracts");
    let mut paths: Vec<&str> = inventory.files.iter().map(|f| f.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["main.js", "package.json", "renderer/index.html"]);
    assert_eq!(
        inventory
            .files
            .iter()
            .find(|f| f.path == "package.json")
            .expect("package.json present")
            .bytes,
        &b"{\"name\":\"appimaged\",\"version\":\"0.9.0\",\"main\":\"main.js\"}"[..]
    );

    // Behind an ELF runtime stub, the image is still found by its magic.
    let mut stubbed = vec![0u8; 4096];
    stubbed[0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
    stubbed.extend_from_slice(&image);
    let inventory =
        material::from_app_image(&stubbed, &Budgets::default()).expect("stubbed image extracts");
    assert_eq!(inventory.files.len(), 3);

    // Through the whole extractor, the payload becomes FAIR, dispatched by
    // the .appimage extension.
    let root = std::env::temp_dir().join(format!("goya-appimage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let appimage = root.join("counter.AppImage");
    std::fs::write(&appimage, &stubbed).expect("write appimage");
    let doc = extract_path(&appimage, "counter.AppImage", &Budgets::default())
        .expect("appimage dispatches");
    assert!(doc
        .elements
        .iter()
        .any(|e| e.kind == ElementKind::Component));

    // An unsupported compression type is refused before any block is read,
    // garbage carries no image, and a type-1 AppImage (ISO 9660 hybrid) is
    // refused by name.
    let xz_image = squashfs_image(&files, 4);
    refused_with(
        material::from_app_image(&xz_image, &Budgets::default()),
        "compression 4",
    );
    refused_with(
        material::from_app_image(b"neither stub nor image", &Budgets::default()),
        "no squashfs image",
    );
    let mut iso = vec![0u8; 0x9000];
    iso[0x8001..0x8006].copy_from_slice(b"CD001");
    refused_with(
        material::from_app_image(&iso, &Budgets::default()),
        "type-1",
    );
    std::fs::remove_dir_all(&root).expect("cleanup");
}

/// electron-builder's Windows default (NSIS) and macOS DMG targets are
/// refused with guidance towards the targets this extractor does decode.
#[test]
fn nsis_and_dmg_targets_are_refused_with_guidance() {
    let root = std::env::temp_dir().join(format!("goya-refusal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let exe = root.join("counter-setup.exe");
    std::fs::write(&exe, b"MZ fake installer").expect("write exe");
    refused_with(
        extract_path(&exe, "counter-setup.exe", &Budgets::default()),
        ".zip target",
    );
    let dmg = root.join("counter.dmg");
    std::fs::write(&dmg, b"fake udif image").expect("write dmg");
    refused_with(
        extract_path(&dmg, "counter.dmg", &Budgets::default()),
        ".zip target",
    );
    std::fs::remove_dir_all(&root).expect("cleanup");
}

/// The Phase 1 exit condition: the reference application extracted from its
/// app root — the source tree plus its built renderer — joins every window
/// to its page, including the source-level `loadFile` whose target exists
/// only in the built output. Byte-for-byte golden.
#[test]
fn react_app_root_resolves_window_page_at_source_level() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/disparates/electron-react-counter");
    let doc = extract_path(
        &path,
        "fixtures/disparates/electron-react-counter",
        &Budgets::default(),
    )
    .expect("root extracts");
    let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/electron-react-counter-root.fair.json");
    let actual = doc.canonical_json();
    if std::env::var_os("GOLDEN_UPDATE").is_some() {
        std::fs::write(&golden, &actual).expect("write golden");
    }
    let expected = std::fs::read_to_string(&golden).expect("root golden present");
    assert_eq!(actual, expected, "the app root drifted from its golden");

    // The source-level window resolves its built-page target and joins it.
    let window = doc
        .elements
        .iter()
        .find(|e| e.kind == ElementKind::WindowLifecycle && e.provenance.file == "src/main.ts")
        .filter(|e| str_of(e, "api") == Some("BrowserWindow(instance).loadFile"))
        .expect("source loadFile present");
    assert_eq!(
        str_of(window, "resolved_path"),
        Some("dist/renderer/index.html")
    );
    assert!(doc.relationships.iter().any(|r| {
        r.relation == Relation::Loads
            && r.subject.starts_with("src/main.ts#")
            && r.object.starts_with("dist/renderer/index.html#")
    }));
    // The other two built shapes join their own pages too.
    assert_eq!(
        doc.relationships
            .iter()
            .filter(|r| r.relation == Relation::Loads)
            .count(),
        3
    );
    // Every element is extracted or an explicitly recorded skip: the
    // dependency tree and the packaged Electron runtime.
    assert!(doc.elements.iter().all(|e| {
        e.representability.status == RepresentabilityStatus::Extracted
            || matches!(
                e.representability.reason.as_deref(),
                Some("DEPENDENCY_TREE_NOT_ANALYSED") | Some("EXCLUDED_DIRECTORY")
            )
    }));
    // The source page's components remain the source-level classification.
    assert!(doc
        .elements
        .iter()
        .any(|e| e.kind == ElementKind::Component && e.provenance.file == "renderer/src/App.tsx"));
    // No Goya source was generated (nothing to judge representability on).
    assert!(!doc
        .elements
        .iter()
        .any(|e| e.representability.status == RepresentabilityStatus::Translated));
}
