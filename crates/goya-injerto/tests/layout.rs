use goya_injerto::{hash, layout};
use std::{collections::BTreeMap, process::Command};

#[derive(Clone)]
enum Value {
    Int(u32),
    Float(f32),
    Dimension(u32),
    Literal(String),
    Reference(u32),
}
#[derive(Clone)]
struct Node {
    name: String,
    attrs: Vec<(String, Value)>,
    children: Vec<Node>,
}
fn attribute(n: &str, v: Value) -> (String, Value) {
    (n.into(), v)
}
fn text(s: &str) -> Node {
    Node {
        name: "TextView".into(),
        attrs: vec![
            attribute("layout_width", Value::Dimension(1)),
            attribute("layout_height", Value::Int(u32::MAX)),
            attribute("layout_weight", Value::Float(1.)),
            attribute("text", Value::Literal(s.into())),
        ],
        children: vec![],
    }
}
fn row() -> Node {
    Node {
        name: "LinearLayout".into(),
        attrs: vec![
            attribute("layout_width", Value::Int(u32::MAX)),
            attribute("layout_height", Value::Int(u32::MAX)),
            attribute("orientation", Value::Int(0)),
        ],
        children: vec![text("Left ✓"), text("Right")],
    }
}
fn set(n: &mut Node, key: &str, v: Value) {
    n.attrs.retain(|(k, _)| k != key);
    n.attrs.push(attribute(key, v));
}
fn w16(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes());
}
fn w32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn chunk(t: usize, h: usize, len: usize) -> Vec<u8> {
    let mut b = vec![0; len];
    w16(&mut b, 0, t);
    w16(&mut b, 2, h);
    w32(&mut b, 4, len as u32);
    b
}
fn compiled(root: &Node) -> Vec<u8> {
    let ns = "http://schemas.android.com/apk/res/android";
    let mut strings = BTreeMap::<String, u32>::new();
    fn intern(s: &str, pool: &mut BTreeMap<String, u32>) {
        let next = pool.len() as u32;
        pool.entry(s.into()).or_insert(next);
    }
    fn collect(n: &Node, pool: &mut BTreeMap<String, u32>) {
        intern(&n.name, pool);
        for (k, v) in &n.attrs {
            intern(k, pool);
            if let Value::Literal(s) = v {
                intern(s, pool);
            }
        }
        for c in &n.children {
            collect(c, pool);
        }
    }
    intern(ns, &mut strings);
    collect(root, &mut strings);
    let mut ordered: Vec<_> = strings.iter().collect();
    ordered.sort_by_key(|(_, i)| **i);
    let start = 28 + strings.len() * 4;
    let mut pool = chunk(1, 28, start);
    w32(&mut pool, 8, strings.len() as u32);
    w32(&mut pool, 16, 0x100);
    w32(&mut pool, 20, start as u32);
    for (s, i) in ordered {
        assert!(s.len() < 128);
        let offset = (pool.len() - start) as u32;
        w32(&mut pool, 28 + *i as usize * 4, offset);
        pool.push(s.encode_utf16().count() as u8);
        pool.push(s.len() as u8);
        pool.extend_from_slice(s.as_bytes());
        pool.push(0);
    }
    while !pool.len().is_multiple_of(4) {
        pool.push(0);
    }
    let len = pool.len() as u32;
    w32(&mut pool, 4, len);
    fn emit(n: &Node, strings: &BTreeMap<String, u32>, ns: &str, out: &mut Vec<u8>) {
        let mut start = chunk(0x102, 16, 36 + n.attrs.len() * 20);
        w32(&mut start, 16, u32::MAX);
        w32(&mut start, 20, strings[&n.name]);
        w16(&mut start, 24, 20);
        w16(&mut start, 26, 20);
        w16(&mut start, 28, n.attrs.len());
        for (i, (key, v)) in n.attrs.iter().enumerate() {
            let at = 36 + i * 20;
            w32(&mut start, at, strings[ns]);
            w32(&mut start, at + 4, strings[key]);
            w32(&mut start, at + 8, u32::MAX);
            w16(&mut start, at + 12, 8);
            let (t, data) = match v {
                Value::Int(v) => (0x10, *v),
                Value::Float(v) => (4, v.to_bits()),
                Value::Dimension(v) => (5, *v),
                Value::Literal(s) => (3, strings[s]),
                Value::Reference(v) => (1, *v),
            };
            start[at + 15] = t;
            w32(&mut start, at + 16, data);
        }
        out.extend(start);
        for c in &n.children {
            emit(c, strings, ns, out);
        }
        let mut end = chunk(0x103, 16, 24);
        w32(&mut end, 16, u32::MAX);
        w32(&mut end, 20, strings[&n.name]);
        out.extend(end);
    }
    let mut xml = chunk(3, 8, 8);
    xml.extend(pool);
    emit(root, &strings, ns, &mut xml);
    let len = xml.len() as u32;
    w32(&mut xml, 4, len);
    xml
}

#[test]
fn weighted_geometry_reflows_under_strict_admission() {
    let mut root = row();
    set(&mut root.children[0], "layout_weight", Value::Float(7.));
    set(&mut root.children[1], "layout_weight", Value::Float(3.));
    let source = compiled(&root);
    let preview = layout::reconstruct(&source).unwrap();
    assert_eq!(preview.scene_sha256, hash(preview.scene.as_bytes()));
    assert_eq!(preview.source_layout_sha256, hash(&source));
    assert_eq!(preview.compatibility, "not_assessed");
    assert!(preview.source_apk_sha256.is_none());
    let parsed = goya_lang::handoff::admit_v3(&preview.scene).unwrap();
    for (w, h) in [(1000., 500.), (700., 1000.), (1920., 1080.)] {
        let frame = goya_lang::layout(&parsed.parsed().scene, w, h);
        assert_eq!(frame.nodes.len(), 3);
        let left = &frame.nodes[1];
        let right = &frame.nodes[2];
        assert_eq!(left.text.as_deref(), Some("Left ✓"));
        assert_eq!(right.text.as_deref(), Some("Right"));
        assert!((left.rect.width as f64 - w * 700.).abs() <= 1.);
        assert!((right.rect.x as f64 - w * 700.).abs() <= 1.);
        assert_eq!(left.rect.height, (h * 1000.) as i64);
        assert!((right.rect.width as f64 - w * 300.).abs() <= 1.);
    }
    assert_eq!(preview.origins.len(), 3);
    for o in &preview.origins {
        assert_eq!(
            &source[o.source_byte_offset..o.source_byte_offset + 2],
            &[2, 1]
        );
    }
    assert_eq!(preview.scene, layout::reconstruct(&source).unwrap().scene);
}
#[test]
fn nested_vertical_and_unweighted_sole_child() {
    let mut root = row();
    let mut nested = row();
    set(&mut nested, "orientation", Value::Int(1));
    set(&mut nested, "layout_width", Value::Dimension(1));
    set(&mut nested, "layout_weight", Value::Float(1.));
    for child in &mut nested.children {
        set(child, "layout_width", Value::Int(u32::MAX));
        set(child, "layout_height", Value::Dimension(1));
    }
    root.children[1] = nested;
    let preview = layout::reconstruct(&compiled(&root)).unwrap();
    let p = goya_lang::handoff::admit_v3(&preview.scene).unwrap();
    let frame = goya_lang::layout(&p.parsed().scene, 1000., 800.);
    assert_eq!(frame.nodes.len(), 5);
    assert_eq!(frame.nodes[4].rect.x, 500000);
    assert_eq!(frame.nodes[4].rect.y, 400000);
    assert_eq!(frame.nodes[4].rect.height, 400000);
    let mut sole = row();
    sole.children.truncate(1);
    sole.children[0].attrs.retain(|(k, _)| k != "layout_weight");
    set(&mut sole.children[0], "layout_width", Value::Int(u32::MAX));
    assert!(layout::reconstruct(&compiled(&sole)).is_ok());
}
#[test]
fn refuse_unrepresented_widgets_attributes_text_and_resources() {
    let mut cases = Vec::new();
    let mut n = row();
    n.children[0].name = "Button".into();
    cases.push(n);
    let mut n = row();
    set(&mut n.children[0], "padding", Value::Dimension(1));
    cases.push(n);
    let mut n = row();
    set(&mut n.children[0], "text", Value::Reference(0x7f010000));
    cases.push(n);
    let mut n = row();
    set(
        &mut n.children[0],
        "text",
        Value::Literal("A \"quoted\" label".into()),
    );
    cases.push(n);
    let mut n = row();
    set(&mut n.children[0], "layout_width", Value::Int(u32::MAX - 1));
    cases.push(n);
    let mut n = row();
    set(&mut n, "layout_width", Value::Dimension(1));
    cases.push(n);
    let mut n = row();
    n.children[0].children.push(text("Bad"));
    cases.push(n);
    for n in cases {
        let error = layout::reconstruct(&compiled(&n)).unwrap_err();
        assert!(error.starts_with("INJ-L100:"), "{error}");
        assert!(error.contains("binary XML byte"), "{error}");
    }
}
#[test]
fn refuse_invalid_weights_and_duplicate_ids() {
    for weight in [0., -1., f32::NAN, f32::INFINITY, 1000001., 0.00000001] {
        let mut n = row();
        set(&mut n.children[0], "layout_weight", Value::Float(weight));
        assert!(layout::reconstruct(&compiled(&n)).is_err());
    }
    let mut n = row();
    for c in &mut n.children {
        set(c, "id", Value::Reference(0x7f010000));
    }
    assert!(layout::reconstruct(&compiled(&n))
        .unwrap_err()
        .contains("duplicate"));
}
#[test]
fn literal_backslashes_and_newlines_are_preserved() {
    let mut n = row();
    set(
        &mut n.children[0],
        "text",
        Value::Literal("one\\ntwo\nthree\tfour".into()),
    );
    let p = layout::reconstruct(&compiled(&n)).unwrap();
    let scene = goya_lang::handoff::admit_v3(&p.scene).unwrap();
    assert_eq!(
        scene.parsed().scene.root.children[0].text.as_deref(),
        Some("one\\ntwo\nthree\tfour")
    );
}

#[test]
fn reject_namespaced_widgets_and_cdata() {
    let mut bytes = compiled(&row());
    let start = goya_injerto::android::binary_xml(&bytes).unwrap().elements[0].byte_offset;
    w32(&mut bytes, start + 16, 0);
    let end = bytes.len() - 24;
    w32(&mut bytes, end + 16, 0);
    assert!(layout::reconstruct(&bytes)
        .unwrap_err()
        .contains("unnamespaced"));
    let mut bytes = compiled(&row());
    bytes.extend(chunk(0x104, 16, 28));
    let len = bytes.len() as u32;
    w32(&mut bytes, 4, len);
    assert!(layout::reconstruct(&bytes).unwrap_err().contains("CDATA"));
}

#[test]
#[ignore = "requires INJERTO_AAPT2 and INJERTO_ANDROID_JAR pointing to a local Android SDK"]
fn aapt2_cli_round_trip() {
    let aapt2 = std::env::var("INJERTO_AAPT2").expect("set INJERTO_AAPT2");
    let jar = std::env::var("INJERTO_ANDROID_JAR").expect("set INJERTO_ANDROID_JAR");
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/layout-demo");
    let root = std::env::temp_dir().join(format!(
        "injerto-aapt-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let compiled = root.join("compiled.zip");
    let apk = root.join("fixture.apk");
    for args in [
        vec![
            "compile".into(),
            "--dir".into(),
            fixture.join("res").into_os_string(),
            "-o".into(),
            compiled.clone().into_os_string(),
        ],
        vec![
            "link".into(),
            "-I".into(),
            jar.into(),
            "--manifest".into(),
            fixture.join("AndroidManifest.xml").into_os_string(),
            "-o".into(),
            apk.clone().into_os_string(),
            compiled.into_os_string(),
        ],
    ] {
        let r = Command::new(&aapt2).args(args).output().unwrap();
        assert!(r.status.success(), "{:?}", r);
    }
    let bin = env!("CARGO_BIN_EXE_injerto");
    let out = root.join("preview");
    let run = |layout: &str, output: &std::path::Path| {
        Command::new(bin)
            .arg("preview-layout")
            .arg(&apk)
            .arg("--layout")
            .arg(layout)
            .arg("--output")
            .arg(output)
            .output()
            .unwrap()
    };
    let r = run("res/layout/main.xml", &out);
    assert!(r.status.success(), "{:?}", r);
    let source = std::fs::read_to_string(out.join("layout.gscene")).unwrap();
    let admitted = goya_lang::handoff::admit_v3(&source).unwrap();
    let frame = goya_lang::layout(&admitted.parsed().scene, 1000., 800.);
    assert_eq!(frame.nodes.len(), 5);
    assert_eq!(frame.nodes[1].rect.width, 700000);
    assert_eq!(frame.nodes[2].rect.x, 700000);
    assert_eq!(frame.nodes[3].rect.height, 200000);
    assert_eq!(frame.nodes[4].rect.y, 200000);
    assert_eq!(frame.nodes[4].rect.height, 600000);
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.join("layout-preview.json")).unwrap()).unwrap();
    assert_eq!(report["scene_sha256"], hash(source.as_bytes()));
    assert_eq!(
        report["source_apk_sha256"],
        hash(&std::fs::read(&apk).unwrap())
    );
    assert_eq!(report["contract"], "GSSH/3");
    assert_eq!(report["origins"].as_array().unwrap().len(), 5);
    let mut analysis = goya_injerto::analyse(
        &[std::fs::read(&apk).unwrap()],
        goya_injerto::Limits::default(),
    )
    .unwrap();
    let resource = analysis.report.apks[0]
        .entries
        .iter_mut()
        .find(|e| e.path == "resources.arsc")
        .unwrap();
    resource.path = "res/layout/main.xml".into();
    assert!(layout::preview(&analysis, "res/layout/main.xml")
        .unwrap_err()
        .contains("matched 2"));
    resource_restore_and_check_digest(&mut analysis);
    let again = root.join("again");
    assert!(run("res/layout/main.xml", &again).status.success());
    assert_eq!(
        source,
        std::fs::read_to_string(again.join("layout.gscene")).unwrap()
    );
    assert_eq!(
        std::fs::read(out.join("layout-preview.json")).unwrap(),
        std::fs::read(again.join("layout-preview.json")).unwrap()
    );
    let missing = root.join("missing");
    assert_eq!(
        run("res/layout/absent.xml", &missing).status.code(),
        Some(4)
    );
    assert!(!missing.exists());
    assert_eq!(run("res/layout/main.xml", &out).status.code(), Some(4));
    std::fs::remove_dir_all(root).unwrap();
}

fn resource_restore_and_check_digest(analysis: &mut goya_injerto::Analysis) {
    analysis.report.apks[0]
        .entries
        .iter_mut()
        .find(|e| e.kind == "resource_table")
        .unwrap()
        .path = "resources.arsc".into();
    let artifact = &analysis.report.apks[0]
        .entries
        .iter()
        .find(|e| e.path == "res/layout/main.xml")
        .unwrap()
        .artifact;
    analysis
        .artifacts
        .iter_mut()
        .find(|(name, _)| name == artifact)
        .unwrap()
        .1
        .push(0);
    assert!(layout::preview(analysis, "res/layout/main.xml")
        .unwrap_err()
        .contains("digest mismatch"));
}
