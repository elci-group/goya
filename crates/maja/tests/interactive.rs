//! Experimental interactive profile: CLI behaviour, deterministic output,
//! and Node differentials of the layout and field-conversion mirrors.
//! Node is required; set `MAJA_SKIP_NODE=1` to skip those parts explicitly.

use goya_lang::handoff::{admit_v4, convert_field};
use goya_lang::{InteractionType, InteractionValue};
use std::{ffi::OsString, fs, path::PathBuf, process::Command};

const COUNTER: &str = include_str!("../../../fixtures/nevada/counter.gscene");

/// A scene that exercises nesting, clamping, defaults, fills, strokes,
/// proportional text size and wrap.
const LAYOUT: &str = r#"@ontology lay {
    @cell root {
        id: "root";
        fill: #102030;
        @cell a {
            id: "a";
            position_p: (0.1, 0.2, 0); extent_p: (0.5, 0.3, 0);
            text: "one two three four five six"; wrap: 7; text_size_p: 0.25;
            @cell a1 { id: "a1"; position_p: (0.9, 0.9, 0); extent_p: (0.5, 0.5, 0); stroke: #ff0000; stroke_width_p: 0.7; }
            @cell a2 { id: "a2"; position_p: (-0.5, 1.5, 0); }
            @button a3 { id: "a3"; extent_p: (0.333333333, 0.1, 0); text: "Go"; text_size_p: 2.5; }
        }
        @cell b { id: "b"; extent_p: (1.0, 0.07, 0); position_p: (0, 0.93, 0); stroke: #000; stroke_width_p: 0.01; }
        @input c { id: "c"; @iden { label: "C"; } position_p: (0.7, 0.7, 0); extent_p: (0.6, 0.6, 0); }
    }
}"#;

fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("maja-interactive-{}-{name}", std::process::id()))
}

fn cli(args: &[&str]) -> (i32, String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let args = std::iter::once("maja")
        .chain(args.iter().copied())
        .map(OsString::from);
    let code = maja::run(args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn node_available() -> bool {
    let ok = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        assert!(
            std::env::var_os("MAJA_SKIP_NODE").is_some(),
            "node is required; set MAJA_SKIP_NODE=1 to skip"
        );
        eprintln!("SKIPPED: node unavailable and MAJA_SKIP_NODE set");
    }
    ok
}

fn build(source: &str, name: &str) -> PathBuf {
    let src = temp(&format!("{name}.gscene"));
    fs::write(&src, source).unwrap();
    let out = temp(name);
    let _ = fs::remove_dir_all(&out);
    let (code, stdout, stderr) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
        "--out",
        out.to_str().unwrap(),
    ]);
    fs::remove_file(&src).unwrap();
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "built: experimental interactive subset\n");
    out
}

fn run_node(dir: &std::path::Path, driver: &str) -> String {
    fs::write(dir.join("package.json"), "{\"type\":\"module\"}\n").unwrap();
    fs::write(dir.join("driver.js"), driver).unwrap();
    let output = Command::new("node")
        .arg(dir.join("driver.js"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn counter_builds_deterministically_with_hashed_manifest() {
    let first = build(COUNTER, "det-a");
    let second = build(COUNTER, "det-b");
    let mut names: Vec<_> = fs::read_dir(&first)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "app.css",
            "app.js",
            "d1.js",
            "index.html",
            "layout.js",
            "manifest.json",
            "scene.js"
        ]
    );
    for name in &names {
        assert_eq!(
            fs::read(first.join(name)).unwrap(),
            fs::read(second.join(name)).unwrap(),
            "{name} differs between builds"
        );
    }
    let manifest = fs::read_to_string(first.join("manifest.json")).unwrap();
    use sha2::{Digest, Sha256};
    for name in names.iter().filter(|n| *n != "manifest.json") {
        let digest: String = Sha256::digest(fs::read(first.join(name)).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(
            manifest.contains(&format!("\"{name}\": \"{digest}\"")),
            "{name} hash missing"
        );
    }
    assert!(manifest.contains("\"handoff\": \"GSSH/4\""));
    assert!(manifest.contains("\"action.add\": ["));
    let tmp = temp("det-a").to_string_lossy().into_owned();
    for name in &names {
        let text = fs::read_to_string(first.join(name)).unwrap();
        assert!(!text.contains(&tmp), "{name} embeds a host path");
    }
    let scene = fs::read_to_string(first.join("scene.js")).unwrap();
    assert!(scene.contains(r#"["window.add", "action.add", [["amount", "int", "window.amount"]]]"#));
    assert!(scene.contains(r#"["count", "int", "0", "session"]"#));
    // Existing output is never replaced.
    let src = temp("again.gscene");
    fs::write(&src, COUNTER).unwrap();
    let (code, _, stderr) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
        "--out",
        first.to_str().unwrap(),
    ]);
    assert_eq!(code, 5, "{stderr}");
    fs::remove_file(src).unwrap();
    fs::remove_dir_all(first).unwrap();
    fs::remove_dir_all(second).unwrap();
}

#[test]
fn window_controls_default_to_plain_and_honour_chrome_selection() {
    use goya_lang::desktop;
    let dir = build(COUNTER, "chrome-plain");
    let html = fs::read_to_string(dir.join("index.html")).unwrap();
    assert!(html.contains("id=\"goya-min\""));
    assert!(html.contains("id=\"goya-max\""));
    assert!(html.contains("id=\"goya-close\""));
    let scene = fs::read_to_string(dir.join("scene.js")).unwrap();
    let plain = desktop::library(desktop::DEFAULT_CHROME).unwrap();
    assert!(scene.contains(&format!("\"#{:06x}\"", plain.colours.bar)));
    assert!(scene.contains("state: \"fullscreen\""));
    assert!(scene.contains("authored: false"));
    fs::remove_dir_all(dir).unwrap();

    let src = temp("ink.gscene");
    fs::write(&src, COUNTER).unwrap();
    let out = temp("chrome-ink");
    let _ = fs::remove_dir_all(&out);
    let (code, _, stderr) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
        "--chrome",
        "goya.chrome.ink",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    let ink = desktop::library("goya.chrome.ink").unwrap();
    let scene = fs::read_to_string(out.join("scene.js")).unwrap();
    assert!(scene.contains(&format!("\"#{:06x}\"", ink.colours.bar)));
    assert!(scene.contains("chromeName: \"goya.chrome.ink\""));
    fs::remove_dir_all(out).unwrap();

    let (code, _, stderr) = cli(&[
        "check",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v1",
        "--chrome",
        "goya.chrome.ink",
    ]);
    assert_eq!(code, 4, "{stderr}");
    assert!(stderr.contains("MAJA-CLI-E0007"), "{stderr}");

    let authored = r#"@ontology demo {
        @desktop { controls: { bar: #112233; glyph: #445566; close: #778899; close_glyph: #aabbcc; desk: #ddeeff; }; }
        @cell root { id: "root"; text: "Hi"; }
    }"#;
    fs::write(&src, authored).unwrap();
    let (code, _, stderr) = cli(&[
        "check",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
        "--chrome",
        "goya.chrome.plain",
    ]);
    assert_eq!(code, 4, "{stderr}");
    assert!(stderr.contains("MAJA-E0200"), "{stderr}");
    assert!(stderr.contains("--chrome cannot override"), "{stderr}");
    let painted = temp("painted");
    let _ = fs::remove_dir_all(&painted);
    let (code, _, stderr) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
        "--out",
        painted.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    let scene = fs::read_to_string(painted.join("scene.js")).unwrap();
    assert!(scene.contains("\"#112233\""));
    assert!(scene.contains("chromeName: null"));
    assert!(scene.contains("authored: true"));
    fs::remove_file(src).unwrap();
    fs::remove_dir_all(painted).unwrap();
}

#[test]
fn place_desktop_matches_the_rust_mirror() {
    if !node_available() {
        return;
    }
    use goya_lang::desktop::{self, DesktopPosition, DesktopState, PlaceSpec};
    let dir = build(COUNTER, "place-desktop");
    let driver = r#"
import { placeDesktop, minimizedChip } from "./layout.js";
const cases = [
  ["fs", placeDesktop({ state: "fullscreen", position: "center", extent: null }, 1920, 1080)],
  ["center", placeDesktop({ state: "windowed", position: "center", extent: [960, 640] }, 1920, 1080)],
  ["clamp", placeDesktop({ state: "windowed", position: [100, 50], extent: [900, 100] }, 800, 600)],
  ["neg", placeDesktop({ state: "windowed", position: [-10, 900], extent: [200, 200] }, 1000, 800)],
  ["max", placeDesktop({ state: "maximized", position: "center", extent: null }, 1920, 1080)],
  ["chip", minimizedChip(1920, 1080)],
  ["bad", placeDesktop({ state: "fullscreen", position: "center", extent: null }, 0, 100)],
];
for (const [name, value] of cases) console.log(name + " " + JSON.stringify(value));
"#;
    let output = run_node(&dir, driver);
    let expect_place = |name: &str, spec: PlaceSpec, work_w, work_h| {
        let placed = desktop::place(spec, work_w, work_h).unwrap();
        let line = format!(
            "{name} {{\"state\":\"{}\",\"x\":{},\"y\":{},\"width\":{},\"height\":{},\"frame\":{}}}",
            placed.state.as_str(),
            placed.x,
            placed.y,
            placed.width,
            placed.height,
            placed.frame
        );
        assert!(output.contains(&line), "missing {line} in {output}");
    };
    expect_place(
        "fs",
        PlaceSpec {
            state: DesktopState::Fullscreen,
            position: DesktopPosition::Center,
            extent_dip: None,
        },
        1920,
        1080,
    );
    expect_place(
        "center",
        PlaceSpec {
            state: DesktopState::Windowed,
            position: DesktopPosition::Center,
            extent_dip: Some((960, 640)),
        },
        1920,
        1080,
    );
    expect_place(
        "clamp",
        PlaceSpec {
            state: DesktopState::Windowed,
            position: DesktopPosition::Dip { x: 100, y: 50 },
            extent_dip: Some((900, 100)),
        },
        800,
        600,
    );
    expect_place(
        "neg",
        PlaceSpec {
            state: DesktopState::Windowed,
            position: DesktopPosition::Dip { x: -10, y: 900 },
            extent_dip: Some((200, 200)),
        },
        1000,
        800,
    );
    expect_place(
        "max",
        PlaceSpec {
            state: DesktopState::Maximized,
            position: DesktopPosition::Center,
            extent_dip: None,
        },
        1920,
        1080,
    );
    let (x, y, width, height) = desktop::minimized_chip(1920, 1080).unwrap();
    assert!(output.contains(&format!(
        "chip {{\"x\":{x},\"y\":{y},\"width\":{width},\"height\":{height}}}"
    )));
    assert!(output.contains("bad null"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_refuses_with_source_ranges_and_rejects_release() {
    let src = temp("refuse.gscene");
    fs::write(
        &src,
        COUNTER.replace(
            "text: \"Counter\";",
            "text: \"Counter\"; text-anchor: middle;",
        ),
    )
    .unwrap();
    let (code, out, err) = cli(&[
        "check",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
    ]);
    assert_eq!(code, 4);
    assert!(out.is_empty());
    assert!(err.starts_with("MAJA-E0200: "), "{err}");
    assert!(err.contains("[bytes "), "{err}");
    fs::write(&src, COUNTER).unwrap();
    let (code, out, _) = cli(&[
        "check",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
    ]);
    assert_eq!(code, 0);
    assert_eq!(out, "admitted: experimental interactive subset\n");
    let dest = temp("release");
    let (code, _, err) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
        "--release",
        "--out",
        dest.to_str().unwrap(),
    ]);
    assert_eq!(code, 4);
    assert!(err.starts_with("MAJA-CLI-E0006"));
    assert!(!dest.exists());
    // The v1 static profile still refuses GSSH/2 declarations.
    let (code, _, err) = cli(&[
        "check",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v1",
    ]);
    assert_eq!(code, 4);
    assert!(err.starts_with("GY-E1006"), "{err}");
    fs::remove_file(src).unwrap();
}

/// A scene with two sibling scroll viewports whose direct children
/// overflow, grandchildren clamped inside them, negative fractions and
/// content that does not overflow.
const SCROLL: &str = include_str!("../../../tests/maja/fixtures/scroll.gscene");

#[test]
fn layout_mirror_matches_reference_layout() {
    if !node_available() {
        return;
    }
    let scene_js = layout_differential(LAYOUT, "layout");
    assert!(
        scene_js.contains("text: \"one two\\u000athree\\u000afour\\u000afive\\u000asix\""),
        "wrap must come from the reference frame: {scene_js}"
    );
}

#[test]
fn layout_mirror_matches_reference_scroll_layout_and_limits() {
    if !node_available() {
        return;
    }
    let scene_js = layout_differential(SCROLL, "scroll");
    assert!(scene_js.contains("scroll: true"));
}

/// Compare `resolve` and `scrollLimits` with `goya_lang::layout` and
/// `Frame::scroll_limits` at several viewports. Returns `scene.js`.
fn layout_differential(source: &str, name: &str) -> String {
    let dir = build(source, name);
    let viewports: [(f64, f64); 8] = [
        (0.0, 0.0),
        (1.0, 1.0),
        (320.0, 568.0),
        (375.5, 812.25),
        (1280.0, 720.0),
        (1919.0, 1079.0),
        (3.0, 7.0),
        (100000.0, 1.0),
    ];
    let mut driver = String::from(
        "import { CELLS } from \"./scene.js\";\nimport { resolve, scrollLimits } from \"./layout.js\";\nconst out = [];\n",
    );
    for (w, h) in viewports {
        driver.push_str(&format!(
            "{{ const r = resolve(CELLS, {w:?}, {h:?}); const l = scrollLimits(CELLS, r); r.forEach((n, i) => out.push(`${{n.rect.x}},${{n.rect.y}},${{n.rect.width}},${{n.rect.height}},${{n.textSize}},${{n.strokeWidth}},${{l[i] === null ? \"-\" : l[i].join(\":\")}}`)); }}\n"
        ));
    }
    driver.push_str("process.stdout.write(out.join(\"\\n\") + \"\\n\");\n");
    let actual = run_node(&dir, &driver);
    let scene = &admit_v4(source).unwrap().parsed().scene.clone();
    let mut expected = String::new();
    for (w, h) in viewports {
        let frame = goya_lang::layout(scene, w, h);
        for node in &frame.nodes {
            let opt = |v: Option<i64>| v.map_or("null".to_owned(), |v| v.to_string());
            let limits = if node.scroll {
                let (x, y) = frame.scroll_limits(&node.name);
                format!("{x}:{y}")
            } else {
                "-".to_owned()
            };
            expected.push_str(&format!(
                "{},{},{},{},{},{},{limits}\n",
                node.rect.x,
                node.rect.y,
                node.rect.width,
                node.rect.height,
                opt(node.text_size_mp),
                opt(node.stroke_width_mp),
            ));
        }
    }
    assert_eq!(actual, expected);
    if name == "scroll" {
        assert!(
            expected
                .lines()
                .any(|l| !l.ends_with(",-") && !l.ends_with(",0:0")),
            "scroll corpus never overflows"
        );
    }
    let scene_js = fs::read_to_string(dir.join("scene.js")).unwrap();
    fs::remove_dir_all(dir).unwrap();
    scene_js
}

#[test]
fn field_conversion_mirror_matches_convert_field() {
    if !node_available() {
        return;
    }
    let dir = build(COUNTER, "convert");
    let limit = "a".repeat(64 * 1024);
    let over = format!("{limit}a");
    let multibyte = "€".repeat(64 * 1024 / 3);
    let multibyte_over = format!("{multibyte}€");
    let cases: Vec<&str> = vec![
        "0",
        "1",
        "-1",
        "42",
        "-0",
        "+1",
        "01",
        "1_000",
        " 1",
        "1 ",
        "1.0",
        "1e3",
        "",
        "-",
        "--1",
        "٣",
        "１",
        "9223372036854775807",
        "-9223372036854775808",
        "9223372036854775808",
        "-9223372036854775809",
        "99999999999999999999999",
        "00",
        "-01",
        "γειά 🌍",
        "\u{0}\n\t",
        &limit,
        &over,
        &multibyte,
        &multibyte_over,
    ];
    let json = |s: &str| {
        let mut out = String::from("\"");
        for unit in s.encode_utf16() {
            match unit {
                0x22 => out.push_str("\\\""),
                0x5c => out.push_str("\\\\"),
                0x20..=0x7e => out.push(unit as u8 as char),
                _ => out.push_str(&format!("\\u{unit:04x}")),
            }
        }
        out.push('"');
        out
    };
    let mut driver = String::from(
        "import { convertField } from \"./layout.js\";\nconst out = [];\nconst show = (r) => r.ok ? `ok:${r.value.type}:${Buffer.from(String(r.value.value), \"utf8\").toString(\"hex\")}` : `err:${r.error}`;\n",
    );
    let mut expected = String::new();
    for text in &cases {
        for (ty, name) in [
            (InteractionType::Int, "int"),
            (InteractionType::Text, "text"),
            (InteractionType::Bool, "bool"),
        ] {
            driver.push_str(&format!(
                "out.push(show(convertField(\"{name}\", {})));\n",
                json(text)
            ));
            let line = match convert_field(ty, text) {
                Ok(InteractionValue::Int(n)) => format!(
                    "ok:int:{}",
                    n.to_string()
                        .bytes()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                ),
                Ok(InteractionValue::Text(s)) => format!(
                    "ok:text:{}",
                    s.bytes().map(|b| format!("{b:02x}")).collect::<String>()
                ),
                Ok(InteractionValue::Bool(_)) => unreachable!(),
                Err(goya_lang::handoff::FieldConversionError::NotCanonicalInt) => {
                    "err:NOT_CANONICAL_INT".into()
                }
                Err(goya_lang::handoff::FieldConversionError::TextLimit) => "err:TEXT_LIMIT".into(),
                Err(goya_lang::handoff::FieldConversionError::Unsupported) => {
                    "err:UNSUPPORTED".into()
                }
            };
            expected.push_str(&line);
            expected.push('\n');
        }
    }
    driver.push_str("process.stdout.write(out.join(\"\\n\") + \"\\n\");\n");
    assert_eq!(run_node(&dir, &driver), expected);
    // A lone surrogate cannot reach Rust; the mirror refuses it.
    let lone = run_node(
        &dir,
        "import { convertField } from \"./layout.js\";\nprocess.stdout.write(convertField(\"text\", \"a\\ud800\").error + \"\\n\");\n",
    );
    assert_eq!(lone, "INVALID_TEXT\n");
    fs::remove_dir_all(dir).unwrap();
}

/// Durable keys of every type next to a session key; `add` writes two
/// durable keys in one transition.
const DURABLE: &str = r#"@ontology notes {
    @state {
        count: int = 0 durable;
        label: text = "start" durable;
        flag: bool = false durable;
        ticks: int = 0 session;
    }
    @cell root {
        id: "root";
        @input amount { id: "field.amount"; @iden { label: "Amount"; } }
        @input name { id: "field.name"; @iden { label: "Name"; } }
        @button add { id: "button.add"; }
        @button tick { id: "button.tick"; }
        @button raise { id: "button.raise"; }
    }
    @interaction add {
        id: "action.add";
        trigger: button.add.activate;
        class: D1;
        state { read count: int; write count: int; write label: text; }
        input { amount: int from "field.amount"; value: text from "field.name"; }
        set count = state.count + input.amount;
        set label = input.value;
    }
    @interaction tick {
        id: "action.tick";
        trigger: button.tick.activate;
        class: D1;
        state { read ticks: int; write ticks: int; }
        input { }
        set ticks = state.ticks + 1;
    }
    @interaction raise {
        id: "action.raise";
        trigger: button.raise.activate;
        class: D1;
        state { write flag: bool; }
        input { }
        set flag = true;
    }
}"#;

/// Fake `localStorage` that counts writes and can fail reads or writes.
const FAKE_STORAGE: &str = r#"const store = new Map();
const io = { failGet: false, failSet: false, sets: 0 };
globalThis.localStorage = {
  getItem(k) { if (io.failGet) throw new Error("SecurityError"); return store.has(k) ? store.get(k) : null; },
  setItem(k, v) { if (io.failSet) throw new Error("QuotaExceededError"); io.sets++; store.set(k, String(v)); },
};
const show = (m) => [...m].map(([k, v]) => `${k}=${v.type}:${String(v.value).length > 12 ? `${String(v.value).length}ch` : v.value}`).join(",");
"#;

#[test]
fn durable_state_adapter_follows_gssh2_restore_rules() {
    let dir = build(DURABLE, "durable");
    let scene = fs::read_to_string(dir.join("scene.js")).unwrap();
    assert!(scene.contains("export const ONTOLOGY = \"notes\";"));
    assert!(scene.contains(r#"["count", "int", "0", "durable"]"#));
    assert!(scene.contains(r#"["ticks", "int", "0", "session"]"#));
    let manifest = fs::read_to_string(dir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"storage.js\": \""));
    let app = fs::read_to_string(dir.join("app.js")).unwrap();
    assert!(app.contains("import { restore, persister } from \"./storage.js\";"));
    // Session-only scenes do not get the adapter.
    let session = build(COUNTER, "session-only");
    assert!(!session.join("storage.js").exists());
    assert!(fs::read_to_string(session.join("app.js"))
        .unwrap()
        .contains("const restore = null, persister = null;"));
    fs::remove_dir_all(session).unwrap();
    if !node_available() {
        fs::remove_dir_all(dir).unwrap();
        return;
    }
    let driver = format!(
        r#"import {{ restore, persister, recordKey }} from "./storage.js";
import {{ createRuntime, intValue, textValue }} from "./d1.js";
import {{ INITIAL_STATE, ONTOLOGY }} from "./scene.js";
{FAKE_STORAGE}
const out = [];
const K = recordKey(ONTOLOGY);
const boot = async () => {{
  const r = await restore(ONTOLOGY, INITIAL_STATE);
  const rt = createRuntime(r.state);
  const p = persister(ONTOLOGY, INITIAL_STATE, r.preserved, r.seen);
  return {{ r, rt, hook: (w) => {{ const x = p(rt.snapshot().state, w); return x.ok ? true : x.conflict ? "STORAGE_CONFLICT" : false; }} }};
}};
out.push(K);
// Missing record: authored initial values.
let {{ r, rt, hook }} = await boot();
out.push(`missing:${{r.ok}}:${{r.code}}:${{show(r.state)}}`);
// A session-only transition never touches storage.
out.push(`tick:${{rt.dispatch("action.tick", new Map(), hook).ok}}:${{io.sets}}:${{store.has(K)}}`);
// Two durable writes in one transition: one setItem with the whole durable snapshot.
out.push(`add:${{rt.dispatch("action.add", new Map([["amount", intValue(-5n)], ["value", textValue("γειά 🌍")]]), hook).ok}}:${{io.sets}}`);
out.push(store.get(K));
// Reload: durable keys restored, session key back to its initial value.
({{ r, rt, hook }} = await boot());
out.push(`reload:${{r.ok}}:${{rt.revision}}:${{show(r.state)}}`);
// A refused write refuses the commit; state, revision and record unchanged.
io.failSet = true;
let before = store.get(K);
const refused = rt.dispatch("action.raise", new Map(), hook);
out.push(`refused:${{refused.code}}:${{rt.revision}}:${{rt.get("flag").value}}:${{store.get(K) === before}}`);
io.failSet = false;
// Corrupt records fail restore with the authored values and stay untouched.
const big = "a".repeat(65537);
for (const [name, text] of [
  ["not-json", "{{"],
  ["array", "[]"],
  ["format", '{{"format":"goya.state.v2","values":{{}}}}'],
  ["extra", '{{"format":"goya.state.v1","values":{{}},"x":1}}'],
  ["values", '{{"format":"goya.state.v1","values":[]}}'],
  ["retyped", '{{"format":"goya.state.v1","values":{{"count":["text","5"]}}}}'],
  ["unknown-type", '{{"format":"goya.state.v1","values":{{"count":["float","5"]}}}}'],
  ["leading-zero", '{{"format":"goya.state.v1","values":{{"count":["int","05"]}}}}'],
  ["number", '{{"format":"goya.state.v1","values":{{"count":["int",5]}}}}'],
  ["overflow", '{{"format":"goya.state.v1","values":{{"count":["int","9223372036854775808"]}}}}'],
  ["arity", '{{"format":"goya.state.v1","values":{{"count":["int","5","x"]}}}}'],
  ["bool-text", '{{"format":"goya.state.v1","values":{{"flag":["bool","true"]}}}}'],
  ["surrogate", '{{"format":"goya.state.v1","values":{{"label":["text","\\ud800"]}}}}'],
  ["text-limit", `{{"format":"goya.state.v1","values":{{"label":["text","${{big}}"]}}}}`],
  ["all-or-nothing", '{{"format":"goya.state.v1","values":{{"count":["int","3"],"flag":["bool",1]}}}}'],
  ["partial", '{{"format":"goya.state.v1","values":{{"count":["int","3"]}}}}'],
]) {{
  store.set(K, text);
  const x = await restore(ONTOLOGY, INITIAL_STATE);
  out.push(`${{name}}:${{x.ok}}:${{x.code}}:${{show(x.state)}}:${{store.get(K) === text}}`);
}}
io.failGet = true;
const u = await restore(ONTOLOGY, INITIAL_STATE);
out.push(`unavailable:${{u.ok}}:${{u.code}}`);
io.failGet = false;
// After a failed restore the first durable commit replaces the record;
// entries this scene does not declare durable are kept, without touching
// Object.prototype.
store.set(K, '{{"format":"goya.state.v1","values":{{"ticks":["int","9"],"__proto__":["int","1"],"count":["bool",true]}}}}');
({{ r, rt, hook }} = await boot());
out.push(`mismatch:${{r.code}}:${{show(r.state)}}`);
out.push(`replace:${{rt.dispatch("action.raise", new Map(), hook).ok}}`);
out.push(store.get(K));
out.push(`proto:${{Object.prototype[0] === undefined && {{}}.length === undefined}}`);
({{ r }} = await boot());
out.push(`after:${{r.ok}}:${{show(r.state)}}`);
// Two windows (decision D8): B's commit after A's is refused as a conflict
// and A's record survives; B recovers by reloading.
const a = await boot(), b = await boot();
out.push(`a:${{a.rt.dispatch("action.add", new Map([["amount", intValue(1n)], ["value", textValue("A")]]), a.hook).ok}}`);
before = store.get(K);
const conflict = b.rt.dispatch("action.add", new Map([["amount", intValue(2n)], ["value", textValue("B")]]), b.hook);
out.push(`b:${{conflict.code}}:${{b.rt.revision}}:${{b.rt.get("label").value}}:${{store.get(K) === before}}`);
out.push(`b-session:${{b.rt.dispatch("action.tick", new Map(), b.hook).ok}}`);
const b2 = await boot();
out.push(`b-reload:${{show(b2.r.state)}}:${{b2.rt.dispatch("action.add", new Map([["amount", intValue(2n)], ["value", textValue("B")]]), b2.hook).ok}}`);
out.push(`a-again:${{a.rt.dispatch("action.raise", new Map(), a.hook).code}}`);
// Clearing the record elsewhere is a conflict too.
store.delete(K);
out.push(`cleared:${{b2.rt.dispatch("action.raise", new Map(), b2.hook).code}}:${{store.has(K)}}`);
process.stdout.write(out.join("\n") + "\n");
"#
    );
    let got = run_node(&dir, &driver);
    fs::remove_dir_all(dir).unwrap();
    let initial = "count=int:0,label=text:start,flag=bool:false,ticks=int:0";
    let mut expected = vec![
        "goya.state.v1/notes".to_owned(),
        format!("missing:true:null:{initial}"),
        "tick:true:0:false".into(),
        "add:true:1".into(),
        r#"{"format":"goya.state.v1","values":{"count":["int","-5"],"label":["text","γειά 🌍"],"flag":["bool",false]}}"#.into(),
        "reload:true:0:count=int:-5,label=text:γειά 🌍,flag=bool:false,ticks=int:0".into(),
        "refused:STORAGE_FAILED:0:false:true".into(),
    ];
    for (name, code) in [
        ("not-json", "RECORD_UNDECODABLE"),
        ("array", "RECORD_UNDECODABLE"),
        ("format", "RECORD_UNDECODABLE"),
        ("extra", "RECORD_UNDECODABLE"),
        ("values", "RECORD_UNDECODABLE"),
        ("retyped", "RECORD_TYPE_MISMATCH"),
        ("unknown-type", "RECORD_UNDECODABLE"),
        ("leading-zero", "RECORD_UNDECODABLE"),
        ("number", "RECORD_UNDECODABLE"),
        ("overflow", "RECORD_UNDECODABLE"),
        ("arity", "RECORD_UNDECODABLE"),
        ("bool-text", "RECORD_UNDECODABLE"),
        ("surrogate", "RECORD_UNDECODABLE"),
        ("text-limit", "RECORD_UNDECODABLE"),
        ("all-or-nothing", "RECORD_UNDECODABLE"),
    ] {
        expected.push(format!("{name}:false:{code}:{initial}:true"));
    }
    expected.extend([
        "partial:true:null:count=int:3,label=text:start,flag=bool:false,ticks=int:0:true".into(),
        "unavailable:false:STORAGE_UNAVAILABLE".into(),
        format!("mismatch:RECORD_TYPE_MISMATCH:{initial}"),
        "replace:true".into(),
        r#"{"format":"goya.state.v1","values":{"ticks":["int","9"],"__proto__":["int","1"],"count":["int","0"],"label":["text","start"],"flag":["bool",true]}}"#.into(),
        "proto:true".into(),
        "after:true:count=int:0,label=text:start,flag=bool:true,ticks=int:0".into(),
        "a:true".into(),
        "b:STORAGE_CONFLICT:0:start:true".into(),
        "b-session:true".into(),
        "b-reload:count=int:1,label=text:A,flag=bool:true,ticks=int:0:true".into(),
        "a-again:STORAGE_CONFLICT".into(),
        "cleared:STORAGE_CONFLICT:false".into(),
    ]);
    assert_eq!(got.lines().collect::<Vec<_>>(), expected);
}

/// Fake IndexedDB: string-keyed object stores; transactions run one at a
/// time (as overlapping `readwrite` scopes do), each request completes in a
/// later task, and an aborted transaction leaves the store unchanged.
const FAKE_IDB: &str = r#"const dbs = new Map();
const io = { failOpen: false, failPut: false, puts: 0 };
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const queue = [];
let running = false;
function kick() {
  if (running) return;
  running = true;
  (async () => { while (queue.length) await queue.shift()(); running = false; })();
}
function transaction(store, mode) {
  const pending = [];
  let staged = null;
  const t = { error: null, aborted: false, abort() { t.aborted = true; } };
  t.objectStore = () => ({
    get(k) { const r = {}; pending.push(() => { r.result = staged.get(k); r.onsuccess?.(); }); return r; },
    put(v, k) {
      if (mode !== "readwrite") throw new Error("ReadOnlyError");
      const r = {};
      pending.push(() => {
        if (io.failPut) { t.error = new Error("QuotaExceededError"); t.aborted = true; return; }
        io.puts++; staged.set(k, v); r.onsuccess?.();
      });
      return r;
    },
  });
  queue.push(async () => {
    staged = new Map(store);
    // Requests are placed in the task that created the transaction; it
    // commits once a task ends with none left.
    await tick();
    while (pending.length && !t.aborted) { pending.shift()(); await tick(); }
    await tick();
    if (t.aborted) { t.onabort?.(); return; }
    store.clear();
    for (const [k, v] of staged) store.set(k, v);
    t.oncomplete?.();
  });
  kick();
  return t;
}
globalThis.indexedDB = {
  open(name) {
    const req = {};
    setTimeout(() => {
      if (io.failOpen) { req.error = new Error("SecurityError"); req.onerror?.(); return; }
      const fresh = !dbs.has(name);
      if (fresh) dbs.set(name, new Map());
      const stores = dbs.get(name);
      req.result = {
        objectStoreNames: { contains: (n) => stores.has(n) },
        createObjectStore(n) { stores.set(n, new Map()); },
        close() {},
        transaction(n, mode) { return transaction(stores.get(n), mode); },
      };
      if (fresh) req.onupgradeneeded?.();
      req.onsuccess?.();
    }, 0);
    return req;
  },
};
const records = () => dbs.get("goya.state.v1").get("records");
const show = (m) => [...m].map(([k, v]) => `${k}=${v.type}:${String(v.value).length > 12 ? `${String(v.value).length}ch` : v.value}`).join(",");
"#;

#[test]
fn indexeddb_store_is_declared_and_commits_only_after_its_write() {
    let source = DURABLE.replacen(
        "@ontology notes {",
        r#"@ontology notes { @persistence { cache_targets: { browser: "browser.indexeddb.v1"; }; }"#,
        1,
    );
    let dir = build(&source, "durable-idb");
    let manifest = fs::read_to_string(dir.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"handoff\": \"GSSH/4\""), "{manifest}");
    assert!(manifest.contains("\"durable_store\": \"browser.indexeddb.v1\""));
    let storage = fs::read_to_string(dir.join("storage.js")).unwrap();
    // IndexedDB is the store; localStorage is read only to migrate (D13).
    assert!(storage.contains(
        "const PRIMARY = idbStore;\nconst SECONDARY = localStore;\nconst MIGRATION = \"copy\";"
    ));
    assert!(manifest.contains("\"migration\": \"copy\""));
    // Choosing the store explicitly gives no warning; relying on the default
    // builds but warns on stderr at the first durable key (decision D11).
    let src = temp("warn.gscene");
    fs::write(&src, &source).unwrap();
    let (code, _, stderr) = cli(&[
        "check",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
    ]);
    assert_eq!((code, stderr.as_str()), (0, ""));
    fs::write(&src, DURABLE).unwrap();
    let (code, stdout, stderr) = cli(&[
        "check",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
    ]);
    fs::remove_file(&src).unwrap();
    let start = DURABLE.find("count: int = 0 durable;").unwrap();
    assert_eq!(code, 0);
    assert_eq!(stdout, "admitted: experimental interactive subset\n");
    assert!(stderr.starts_with("warning: MAJA-W0001: "), "{stderr}");
    assert!(stderr.contains("browser.local-storage.v1"), "{stderr}");
    assert!(
        stderr.ends_with(&format!("[bytes {start}..{}]\n", start + 23)),
        "{stderr}"
    );
    // The default store is unchanged for scenes without a declaration.
    let local = build(DURABLE, "durable-local");
    let manifest = fs::read_to_string(local.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"handoff\": \"GSSH/4\""));
    assert!(manifest.contains("\"durable_store\": \"browser.local-storage.v1\""));
    assert!(fs::read_to_string(local.join("storage.js"))
        .unwrap()
        .contains("const PRIMARY = localStore;\nconst SECONDARY = idbStore;"));
    fs::remove_dir_all(local).unwrap();
    if !node_available() {
        fs::remove_dir_all(dir).unwrap();
        return;
    }
    let driver = format!(
        r#"import {{ restore, persister, recordKey, ADAPTER }} from "./storage.js";
import {{ createRuntime, intValue, textValue }} from "./d1.js";
import {{ INITIAL_STATE, ONTOLOGY }} from "./scene.js";
{FAKE_IDB}
const out = [ADAPTER];
const K = recordKey(ONTOLOGY);
const add = (n, s) => new Map([["amount", intValue(n)], ["value", textValue(s)]]);
// The shell's activation protocol (app.js `activate`).
const boot = async () => {{
  const r = await restore(ONTOLOGY, INITIAL_STATE);
  const rt = createRuntime(r.state);
  const p = persister(ONTOLOGY, INITIAL_STATE, r.preserved, r.seen);
  const act = async (id, inputs) => {{
    const prep = rt.prepare(id, inputs);
    if (!prep.ok) return prep;
    const w = await p(rt.snapshot().state, prep.writes);
    return w.ok ? prep.commit() : prep.abandon(w.conflict ? "STORAGE_CONFLICT" : "STORAGE_FAILED");
  }};
  return {{ r, rt, act }};
}};
let {{ r, rt, act }} = await boot();
out.push(`missing:${{r.ok}}:${{r.code}}:${{show(r.state)}}`);
out.push(`tick:${{(await act("action.tick", new Map())).ok}}:${{io.puts}}:${{records().has(K)}}`);
out.push(`add:${{(await act("action.add", add(-5n, "γειά 🌍"))).ok}}:${{io.puts}}`);
out.push(records().get(K));
({{ r, rt, act }} = await boot());
out.push(`reload:${{r.ok}}:${{rt.revision}}:${{show(r.state)}}`);
// While a durable write is in flight nothing else may dispatch, and the
// transition is not visible until the write has completed.
const first = act("action.raise", new Map());
const during = `${{rt.dispatch("action.tick", new Map()).code}}:${{rt.prepare("action.tick", new Map()).code}}:${{rt.get("flag").value}}:${{rt.revision}}`;
out.push(`pending:${{during}}:${{(await first).ok}}:${{rt.get("flag").value}}:${{rt.revision}}`);
out.push(`after:${{(await act("action.tick", new Map())).ok}}`);
// A prepared transition settles once.
const prep = rt.prepare("action.tick", new Map());
out.push(`settle:${{prep.commit().ok}}:${{prep.commit().code}}:${{prep.abandon().code}}`);
// A failed write refuses the commit and leaves the record.
io.failPut = true;
let before = records().get(K);
const refused = await act("action.add", add(1n, "x"));
out.push(`refused:${{refused.code}}:${{rt.get("count").value}}:${{records().get(K) === before}}`);
io.failPut = false;
// Restore rules are shared with the localStorage backend; a stored value
// that is not record text is undecodable.
for (const [name, value] of [
  ["not-json", "{{"],
  ["retyped", '{{"format":"goya.state.v1","values":{{"count":["text","5"]}}}}'],
  ["object", {{ format: "goya.state.v1", values: {{}} }}],
]) {{
  records().set(K, value);
  const x = await restore(ONTOLOGY, INITIAL_STATE);
  out.push(`${{name}}:${{x.ok}}:${{x.code}}:${{records().get(K) === value}}`);
}}
// The first durable commit after a failed restore replaces the record.
({{ r, rt, act }} = await boot());
out.push(`replace:${{r.code}}:${{(await act("action.raise", new Map())).ok}}:${{typeof records().get(K)}}`);
// Two windows (decision D8): the later writer is refused, the record kept.
const a = await boot(), b = await boot();
out.push(`a:${{(await a.act("action.add", add(1n, "A"))).ok}}`);
before = records().get(K);
const conflict = await b.act("action.add", add(2n, "B"));
out.push(`b:${{conflict.code}}:${{b.rt.revision}}:${{records().get(K) === before}}`);
// Simultaneous writers: the transactions are serialised, so exactly one wins.
const x = await boot(), y = await boot();
const raced = await Promise.all([x.act("action.add", add(3n, "X")), y.act("action.add", add(4n, "Y"))]);
out.push(`race:${{raced.map((z) => z.ok ? "ok" : z.code).join(",")}}:${{JSON.parse(records().get(K)).values.label[1]}}`);
// An unavailable database: authored values, and writes refused.
io.failOpen = true;
const fresh = await import("./storage.js?unavailable");
const u = await fresh.restore(ONTOLOGY, INITIAL_STATE);
out.push(`unavailable:${{u.ok}}:${{u.code}}:${{show(u.state)}}`);
const w = await fresh.persister(ONTOLOGY, INITIAL_STATE, u.preserved, u.seen)(u.state, new Map([["count", intValue(1n)]]));
out.push(`unavailable-write:${{w.ok}}:${{w.conflict}}`);
process.stdout.write(out.join("\n") + "\n");
"#
    );
    let got = run_node(&dir, &driver);
    fs::remove_dir_all(dir).unwrap();
    let initial = "count=int:0,label=text:start,flag=bool:false,ticks=int:0";
    let expected = vec![
        "browser.indexeddb.v1".to_owned(),
        format!("missing:true:null:{initial}"),
        "tick:true:0:false".into(),
        "add:true:1".into(),
        r#"{"format":"goya.state.v1","values":{"count":["int","-5"],"label":["text","γειά 🌍"],"flag":["bool",false]}}"#.into(),
        "reload:true:0:count=int:-5,label=text:γειά 🌍,flag=bool:false,ticks=int:0".into(),
        "pending:REENTRANT_DISPATCH:REENTRANT_DISPATCH:false:0:true:true:1".into(),
        "after:true".into(),
        "settle:true:REENTRANT_DISPATCH:REENTRANT_DISPATCH".into(),
        "refused:STORAGE_FAILED:-5:true".into(),
        "not-json:false:RECORD_UNDECODABLE:true".into(),
        "retyped:false:RECORD_TYPE_MISMATCH:true".into(),
        "object:false:RECORD_UNDECODABLE:true".into(),
        "replace:RECORD_UNDECODABLE:true:string".into(),
        "a:true".into(),
        "b:STORAGE_CONFLICT:0:true".into(),
        "race:ok,STORAGE_CONFLICT:X".into(),
        format!("unavailable:false:STORAGE_UNAVAILABLE:{initial}"),
        "unavailable-write:false:false".into(),
    ];
    assert_eq!(got.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn records_migrate_between_browser_stores_by_rule() {
    const REC: &str =
        r#"{"format":"goya.state.v1","values":{"count":["int","42"],"label":["text","old"]}}"#;
    let idb = r#"browser: "browser.indexeddb.v1";"#;
    // (case, persistence block, seed, expected first restore, expected second)
    let cases = [
        ("copy", format!("@persistence {{ cache_targets: {{ {idb} }}; }}"), "ls.set(K, REC);",
         "browser.indexeddb.v1:copy:true:null:browser.local-storage.v1:count=int:42,label=text:old,flag=bool:false,ticks=int:0:local=kept:idb=REC"),
        ("move", format!("@persistence {{ cache_targets: {{ {idb} }}; migration: move; }}"), "ls.set(K, REC);",
         "browser.indexeddb.v1:move:true:null:browser.local-storage.v1:count=int:42,label=text:old,flag=bool:false,ticks=int:0:local=null:idb=REC"),
        ("none", format!("@persistence {{ cache_targets: {{ {idb} }}; migration: {{ browser: none; android: move; }}; }}"), "ls.set(K, REC);",
         "browser.indexeddb.v1:none:true:null:null:count=int:0,label=text:start,flag=bool:false,ticks=int:0:local=kept:idb=null"),
        ("to-local", String::new(), "seedIdb(REC);",
         "browser.local-storage.v1:copy:true:null:browser.indexeddb.v1:count=int:42,label=text:old,flag=bool:false,ticks=int:0:local=REC:idb=kept"),
        ("undecodable", format!("@persistence {{ cache_targets: {{ {idb} }}; }}"), "ls.set(K, \"{\");",
         "browser.indexeddb.v1:copy:false:RECORD_UNDECODABLE:null:count=int:0,label=text:start,flag=bool:false,ticks=int:0:local=kept:idb=null"),
        ("both", format!("@persistence {{ cache_targets: {{ {idb} }}; }}"), "ls.set(K, REC); seedIdb(REC.replace('42', '7'));",
         "browser.indexeddb.v1:copy:true:null:null:count=int:7,label=text:old,flag=bool:false,ticks=int:0:local=kept:idb=other"),
    ];
    for (name, block, seed, expected) in cases {
        let source = DURABLE.replacen(
            "@ontology notes {",
            &format!("@ontology notes {{ {block}"),
            1,
        );
        let dir = build(&source, &format!("migrate-{name}"));
        if !node_available() {
            fs::remove_dir_all(dir).unwrap();
            return;
        }
        let driver = format!(
            r#"import {{ restore, recordKey, ADAPTER, MIGRATION_RULE }} from "./storage.js";
import {{ INITIAL_STATE, ONTOLOGY }} from "./scene.js";
{FAKE_IDB}
const ls = new Map();
globalThis.localStorage = {{
  getItem: (k) => ls.has(k) ? ls.get(k) : null,
  setItem: (k, v) => {{ ls.set(k, String(v)); }},
  removeItem: (k) => {{ ls.delete(k); }},
}};
const K = recordKey(ONTOLOGY);
const REC = {rec};
const seedIdb = (text) => dbs.set("goya.state.v1", new Map([["records", new Map([[K, text]])]]));
const describe = (value, seeded) => value === undefined || value === null ? "null" : value === REC ? (seeded ? "kept" : "REC") : value === "{{" ? "kept" : "other";
const seededLocal = () => {{ {seed} }};
seededLocal();
const localSeeded = ls.has(K), idbSeeded = dbs.has("goya.state.v1");
const r = await restore(ONTOLOGY, INITIAL_STATE);
const idbNow = dbs.get("goya.state.v1")?.get("records")?.get(K);
console.log([ADAPTER, MIGRATION_RULE, r.ok, r.code, r.migrated, show(r.state), `local=${{describe(ls.get(K), localSeeded)}}`, `idb=${{describe(idbNow, idbSeeded)}}`].map(String).join(":"));
// Once copied, the record is the store's own: nothing migrates again.
const again = await restore(ONTOLOGY, INITIAL_STATE);
console.log(`again:${{again.migrated}}:${{show(again.state)}}`);
"#,
            rec = serde_json_string(REC),
        );
        let got = run_node(&dir, &driver);
        fs::remove_dir_all(dir).unwrap();
        let lines: Vec<_> = got.lines().collect();
        assert_eq!(lines[0], expected, "{name}");
        let state = expected.split(':').nth(5).map(|_| {
            let parts: Vec<_> = expected.split(':').collect();
            // The state field spans the fields after `migrated` up to `local=`.
            let start = parts.iter().position(|p| p.starts_with("count=")).unwrap();
            let end = parts.iter().position(|p| p.starts_with("local=")).unwrap();
            parts[start..end].join(":")
        });
        assert_eq!(lines[1], format!("again:null:{}", state.unwrap()), "{name}");
    }
}

/// A JavaScript string literal for `text` (ASCII inputs only here).
fn serde_json_string(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

#[test]
fn durable_restore_refuses_snapshots_over_the_d1_limit() {
    if !node_available() {
        return;
    }
    // 17 text keys of 64 KiB exceed the 1 MiB snapshot limit; 15 do not.
    const N: usize = 17;
    let decls: String = (0..N)
        .map(|i| format!("t{i:02}: text = \"\" durable; "))
        .collect();
    let writes: String = (0..N).map(|i| format!("write t{i:02}: text; ")).collect();
    let sets: String = (0..N).map(|i| format!("set t{i:02} = input.v; ")).collect();
    let source = format!(
        r#"@ontology big {{ @state {{ {decls}}} @cell root {{ id: "root"; @input v {{ id: "f"; @iden {{ label: "Value"; }} }} @button go {{ id: "b"; }} }} @interaction go {{ id: "action.go"; trigger: button.go.activate; class: D1; state {{ {writes}}} input {{ v: text from "f"; }} {sets}}} }}"#
    );
    let dir = build(&source, "durable-limit");
    let driver = format!(
        r#"import {{ restore, recordKey }} from "./storage.js";
import {{ INITIAL_STATE, ONTOLOGY }} from "./scene.js";
{FAKE_STORAGE}
const full = "a".repeat(65536);
for (const n of [15, 17]) {{
  const values = {{}};
  for (let i = 0; i < n; i++) values[`t${{String(i).padStart(2, "0")}}`] = ["text", full];
  store.set(recordKey(ONTOLOGY), JSON.stringify({{ format: "goya.state.v1", values }}));
  const r = await restore(ONTOLOGY, INITIAL_STATE);
  console.log(`${{n}}:${{r.ok}}:${{r.code}}:${{[...r.state.values()].filter((v) => v.value.length).length}}`);
}}
"#
    );
    let got = run_node(&dir, &driver);
    fs::remove_dir_all(dir).unwrap();
    assert_eq!(got, "15:true:null:15\n17:false:RECORD_LIMIT:0\n");
}

#[test]
fn live_profile_builds_display_bindings() {
    let source = include_str!("../../../tests/maja/fixtures/display-counter.gscene");
    let src = temp("display.gscene");
    fs::write(&src, source).unwrap();
    // v2 refuses `text-from`; v3 builds it.
    let (code, _, err) = cli(&[
        "check",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v2",
    ]);
    assert_eq!(code, 4);
    assert!(err.starts_with("GY-E1012"), "{err}");
    let out = temp("display");
    let _ = fs::remove_dir_all(&out);
    let (code, stdout, stderr) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v3",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "built: experimental interactive subset\n");
    let (code, _, err) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v3",
        "--release",
        "--out",
        temp("display-release").to_str().unwrap(),
    ]);
    assert_eq!(code, 4);
    assert!(err.starts_with("MAJA-CLI-E0006"));
    fs::remove_file(src).unwrap();
    let scene = fs::read_to_string(out.join("scene.js")).unwrap();
    assert!(scene.starts_with("// Generated by Maja (maja.web.local.v3)."));
    assert!(scene.contains(
        r#"text: "Count: ", scroll: false, textFrom: "count", iden: null, present: null, fillTo: null, draw: null, appear: null }"#
    ));
    assert!(scene.contains(
        r#"text: "Add", scroll: false, textFrom: null, iden: null, present: null, fillTo: null, draw: null, appear: null }"#
    ));
    let manifest = fs::read_to_string(out.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"profile\": \"maja.web.local.v3\""));
    assert!(manifest.contains("\"handoff\": \"GSSH/4-live\""));
    assert!(out.join("storage.js").exists());
    fs::remove_dir_all(out).unwrap();
}

/// v3 lowers one `@graphic` to GY-GVI/0 and keeps `present-when` and `fill-to`.
#[test]
fn live_profile_paints_a_graphic() {
    const CARD: &str = r#"@ontology deck {
      @graphic card {
        id: "graphic.card";
        canvas: (40, 40);
        @shape back { rect: (0, 0, 40, 40, 4); fill: #2b4c7e; }
        @shape mark { ellipse: (20, 20, 6, 6); fill: #f4f1ea; }
        @dimension face {
          step-s: 0.05;
          @value down { hide: mark; }
          @value up { hide: back; }
        }
      }
      @state { open: bool = false session; }
      @cell root { id: "root"; fill: #f4f1ea; fill-to: #e6edf3; fill-period-s: 30;
        @cell art { id: "art"; position_p: (0, 0, 0); extent_p: (1, 1, 0);
          @draw card { face: "up" when state.open is true; face: "down"; }
        }
        @button flip { id: "flip"; present-when: state.open is false; position_p: (0, 0, 0); extent_p: (1, 1, 0); text: "Flip"; }
      }
      @interaction flip { id: "action.flip"; trigger: button.flip.activate; class: D1; state { write open: bool; } input { } set open = true; }
    }"#;
    let src = temp("card.gscene");
    fs::write(&src, CARD).unwrap();
    let (code, _, err) = cli(&["check", src.to_str().unwrap(), "--profile", "maja.web.local.v2"]);
    assert_eq!(code, 4, "{err}");
    assert!(err.starts_with("GY-E1012"), "{err}");
    let out = temp("card");
    let _ = fs::remove_dir_all(&out);
    let (code, stdout, stderr) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v3",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "built: experimental interactive subset\n");
    fs::remove_file(src).unwrap();
    let scene = fs::read_to_string(out.join("scene.js")).unwrap();
    assert!(scene.contains(r#""card""#), "{scene}");
    assert!(scene.contains("present: [\"open\", \"is\", false]"));
    assert!(scene.contains("fillTo: [\"#e6edf3\", 30.0]"));
    assert!(scene.contains(r#"draw: { g: "card""#));
    assert!(out.join("gvi.js").is_file());
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("id=\"goya-min\""));
    assert!(index.contains("src=\"gvi.js\""));
    let app = fs::read_to_string(out.join("app.js")).unwrap();
    assert!(app.contains("setupGraphics()"));
    assert!(app.contains("goya-gv"));
    fs::remove_dir_all(out).unwrap();
}

/// TV remote copy stays in the scene for Arachnid. The browser build does not
/// tell the player to press OK or to move with the remote's arrow keys.
#[test]
fn browser_build_drops_tv_remote_instructions() {
    const SCENE: &str = r#"@ontology pairs {
      @cell root { id: "root";
        text: "Find the eight pairs. Arrow keys move between cards; OK turns one over."; wrap: 46;
        @cell mismatch { id: "mismatch"; text: "Not a match. Press OK to turn them back."; }
        @button turn { id: "turn"; @iden { label: "Card 1, face down"; hint: "Press OK to turn it over"; } }
        @button compare { id: "compare"; @iden { label: "Card 2, face down"; hint: "Press OK to turn it over and compare"; } }
        @button back { id: "back"; @iden { label: "Card 3: not a match"; hint: "Press OK to turn the two cards back"; } }
        @button again { id: "again"; text: "New game"; @iden { label: "New game"; hint: "Deal the cards again"; } }
        @button confirm { id: "confirm"; text: "OK"; }
      }
    }"#;
    let dir = build(SCENE, "remote-copy");
    let scene = fs::read_to_string(dir.join("scene.js")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(!scene.contains("Press OK"), "{scene}");
    assert!(!scene.contains("OK turns"), "{scene}");
    assert!(!scene.contains("Arrow keys"), "{scene}");
    assert!(
        scene.contains(r#"text: "Find the eight pairs.""#),
        "{scene}"
    );
    assert!(
        scene.contains(r#"text: "Not a match. Turn them back.""#),
        "{scene}"
    );
    assert!(
        scene.contains(r#"iden: ["Card 1, face down", "Turn it over"]"#),
        "{scene}"
    );
    assert!(
        scene.contains(r#"iden: ["Card 2, face down", "Turn it over and compare"]"#),
        "{scene}"
    );
    assert!(
        scene.contains(r#"iden: ["Card 3: not a match", "Turn the two cards back"]"#),
        "{scene}"
    );
    assert!(
        scene.contains(r#"iden: ["New game", "Deal the cards again"]"#),
        "{scene}"
    );
    assert!(scene.contains(r#"text: "OK""#), "{scene}");
}

/// `shownText`, `displayContext`, `describeChange` and `announcement` in
/// layout.js against `goya_lang::display_binding` (decision D9).
#[test]
fn display_binding_mirror_matches_reference() {
    use goya_lang::display_binding as reference;
    use InteractionValue::{Bool, Int, Text};
    const NONE: &str = "<none>";
    if !node_available() {
        return;
    }
    let dir = build(COUNTER, "display-mirror");
    let js_str = |s: &str| {
        let mut out = String::from("\"");
        for unit in s.encode_utf16() {
            match unit {
                0x22 => out.push_str("\\\""),
                0x5c => out.push_str("\\\\"),
                0x20..=0x7e => out.push(unit as u8 as char),
                _ => out.push_str(&format!("\\u{unit:04x}")),
            }
        }
        out.push('"');
        out
    };
    let js_val = |v: &InteractionValue| match v {
        Int(n) => format!("{{type:\"int\",value:{n}n}}"),
        Text(t) => format!("{{type:\"text\",value:{}}}", js_str(t)),
        Bool(b) => format!("{{type:\"bool\",value:{b}}}"),
    };
    let contexts: [Option<&str>; 10] = [
        Some("Count: "),
        Some("Done:\r\n"),
        Some("Total (€):\t\n"),
        Some("Ratio::"),
        Some(" : "),
        None,
        Some(""),
        Some("γειά:  "),
        Some("a\u{feff}"),
        Some(" lead: x "),
    ];
    let pairs = [
        (Int(0), Int(0)),
        (Int(-12), Int(-7)),
        (Int(i64::MAX), Int(i64::MIN)),
        (Int(i64::MIN), Int(i64::MAX)),
        (Int(5), Int(-5)),
        (Text("none".into()), Text(String::new())),
        (Text("a".into()), Text("a".into())),
        (Text(String::new()), Text("γειά 🌍".into())),
        (Text("q\"uote".into()), Text("x\ny".into())),
        (Bool(false), Bool(true)),
        (Bool(true), Bool(false)),
        (Bool(true), Bool(true)),
    ];
    let mut driver = String::from(
        "import { shownText, displayContext, describeChange, announcement } from \"./layout.js\";\nconst out = [];\nconst q = (s) => s === null ? \"null\" : Buffer.from(s, \"utf8\").toString(\"hex\");\n",
    );
    let mut expected = Vec::new();
    for c in contexts {
        let arg = c.map_or("undefined".into(), js_str);
        driver.push_str(&format!("out.push(q(displayContext({arg}, \"key\")));\n"));
        expected.push(reference::context(c, "key"));
    }
    for (old, new) in &pairs {
        driver.push_str(&format!(
            "out.push(q(shownText({})));\nout.push(q(describeChange(\"Ctx\", {}, {})));\n",
            js_val(new),
            js_val(old),
            js_val(new)
        ));
        expected.push(reference::shown_text(new));
        expected.push(reference::describe_change("Ctx", old, new).unwrap_or_else(|| NONE.into()));
    }
    let list: Vec<String> = pairs
        .iter()
        .map(|(o, n)| format!("[\"Ctx\", {}, {}]", js_val(o), js_val(n)))
        .collect();
    driver.push_str(&format!(
        "out.push(q(announcement([{}])));\nout.push(q(announcement([[\"Ctx\", {}, {}]])));\nprocess.stdout.write(out.join(\"\\n\") + \"\\n\");\n",
        list.join(", "),
        js_val(&Int(1)),
        js_val(&Int(1))
    ));
    expected.push(reference::announcement(pairs.iter().map(|(o, n)| ("Ctx", o, n))).unwrap());
    expected.push(NONE.into());
    let got = run_node(&dir, &driver);
    fs::remove_dir_all(dir).unwrap();
    // One line per value: UTF-8 hex, or "null" for no change.
    let expected: String = expected
        .iter()
        .map(|s| {
            if s == NONE {
                "null\n".to_owned()
            } else {
                s.bytes().map(|b| format!("{b:02x}")).collect::<String>() + "\n"
            }
        })
        .collect();
    assert_eq!(got, expected);
}

/// GSSH/7 (D21) on the browser: Vatican's VAT-B01 counter carries a scoped C
/// unit beside an equivalent pure set. Maja admits it under GSSH/7-live, runs
/// the pure set on the D1 runtime and never ships the unit; a scene whose
/// only logic is scoped C is refused with GY-E1028 at the block.
#[test]
fn gssh7_scene_runs_its_pure_set_and_ships_no_unit() {
    let source = include_str!("../../goya-vatican/tests/golden/counter.gscene");
    let src = temp("vatican-counter.gscene");
    fs::write(&src, source).unwrap();
    let out = temp("vatican-counter");
    let _ = fs::remove_dir_all(&out);
    let (code, stdout, stderr) = cli(&[
        "build",
        src.to_str().unwrap(),
        "--profile",
        "maja.web.local.v3",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "built: experimental interactive subset\n");
    let manifest = fs::read_to_string(out.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"handoff\": \"GSSH/7-live\""), "{manifest}");
    for entry in fs::read_dir(&out).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        for unit in ["goya_action_add", "scoped/", "46530fbf1ba3a5e2"] {
            assert!(!text.contains(unit), "{} ships {unit}", path.display());
        }
    }

    let absent = temp("vatican-absent.gscene");
    fs::write(
        &absent,
        source
            .replace("pure: equivalent; }", "pure: absent; }")
            .replace("    set count = state.count + input.amount;\n", ""),
    )
    .unwrap();
    let (code, _, err) = cli(&["check", absent.to_str().unwrap(), "--profile", "maja.web.local.v3"]);
    assert_eq!(code, 4);
    assert!(err.starts_with("GY-E1028"), "{err}");
    fs::remove_file(absent).unwrap();
    fs::remove_file(src).unwrap();

    if !node_available() {
        fs::remove_dir_all(out).unwrap();
        return;
    }
    let output = run_node(
        &out,
        r#"import { createRuntime, intValue } from "./d1.js";
import { INITIAL_STATE } from "./scene.js";
const state = new Map(INITIAL_STATE.map(([key, type, value]) => [key, Object.freeze({ type, value: type === "int" ? BigInt(value) : value })]));
const rt = createRuntime(state);
const add = (n) => rt.dispatch("action.add", new Map([["amount", intValue(n)]]), () => true);
const out = [];
out.push(`a:${add(2n).ok}:${rt.get("count").value}`);
out.push(`b:${add(40n).ok}:${rt.get("count").value}`);
// 64-bit overflow refuses the transition, as the scoped unit would (D20).
out.push(`c:${add(9223372036854775807n).ok}:${rt.get("count").value}`);
console.log(out.join("\n"));
"#,
    );
    assert_eq!(output, "a:true:2\nb:true:42\nc:false:42\n");
    fs::remove_dir_all(out).unwrap();
}
