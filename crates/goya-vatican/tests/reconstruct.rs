//! Vatican reconstruction oracle (VATICAN-0 §10).
//!
//! VAT-B01 (counter): golden scene and unit; the pure set and the scoped
//! unit agree on every vector, overflow included. VAT-B03 (stepper): scoped
//! units only, checked against a model of the C function. Both: GSSH/7-live
//! admission, per-target selection, strict C99 compilation and a scope
//! check by re-extracting the units.
//!
//! Tests skip without clang 18 (extraction) or `cc` (unit compilation).

use goya_disparate_c::{extract, extract_with_logic, probe_clang, Flags, Options};
use goya_executable::{D1Snapshot, D1Value, InputSnapshot};
use goya_fair::{ElementKind, SemanticsValue};
use goya_lang::handoff::{admit_v4_live, admit_v7_live};
use goya_lang::{
    compile_d1_interactions, select_logic_set, verify_scoped_unit, LogicSet, Preference,
    TargetLogic, TransitionError,
};
use goya_vatican::{reconstruct, Reconstruction, Refusal, RECONSTRUCTOR};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn have_clang() -> bool {
    match probe_clang(Path::new("clang")) {
        Ok((v, _)) if v.starts_with("18.") => true,
        other => {
            eprintln!("SKIP: clang 18 not available ({other:?})");
            false
        }
    }
}

fn have_cc() -> bool {
    let ok = Command::new("cc")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("SKIP: no cc");
    }
    ok
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> Reconstruction {
    let fixtures = root().join("fixtures/disparates");
    let sysroot = fixtures.join("c-sysroot");
    let opts = Options {
        flags: Flags::parse(&["-isystem", sysroot.to_str().unwrap()]).unwrap(),
        ..Options::default()
    };
    let label = name.trim_start_matches("c-raylib-");
    let extraction = extract_with_logic(&fixtures.join(name).join("app"), label, &opts).unwrap();
    reconstruct(&extraction, label).unwrap()
}

fn extract_source(name: &str, source: &str) -> goya_disparate_c::Extraction {
    let dir = scratch(name);
    std::fs::write(dir.join("main.c"), source).unwrap();
    let sysroot = root().join("fixtures/disparates/c-sysroot");
    let options = Options {
        flags: Flags::parse(&["-isystem", sysroot.to_str().unwrap()]).unwrap(),
        ..Options::default()
    };
    extract_with_logic(&dir, name, &options).unwrap()
}

fn button_program(handler: &str, call: &str) -> String {
    format!(
        "#include <raylib.h>\n#include <raygui.h>\n{handler}\n\
         int main(void) {{ InitWindow(100, 100, \"Review\");\n\
         if (GuiButton((Rectangle){{1, 1, 20, 10}}, \"Go\")) {call}; return 0; }}\n"
    )
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("goya-vatican")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_units(r: &Reconstruction, dir: &Path) {
    for (path, source) in &r.units {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, source).unwrap();
    }
}

fn golden(path: &str, actual: &str) {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(path);
    if std::env::var_os("GOLDEN_UPDATE").is_some() {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, actual).unwrap();
    }
    let expected = std::fs::read_to_string(&p).expect("golden present (run with GOLDEN_UPDATE=1)");
    assert_eq!(actual, expected, "{path} drifted from its golden file");
}

#[test]
fn counter_matches_golden_scene_and_unit() {
    if !have_clang() {
        return;
    }
    let r = fixture("c-raylib-counter");
    // The header names the reconstructor's version; the golden must not.
    golden(
        "counter.gscene",
        &r.scene.replace(RECONSTRUCTOR, "goya-vatican <version>"),
    );
    assert_eq!(r.units.len(), 1);
    golden(
        "counter/scoped/goya_action_add.c",
        &r.units["scoped/goya_action_add.c"],
    );
    // Deterministic.
    assert_eq!(fixture("c-raylib-counter"), r);
}

#[test]
fn scenes_admit_and_targets_select_their_logic_set() {
    if !have_clang() {
        return;
    }
    let linux = TargetLogic::for_platform("linux", Preference::Scoped).unwrap();
    let browser = TargetLogic::for_platform("browser", Preference::Scoped).unwrap();
    for (name, pure) in [("c-raylib-counter", true), ("c-raylib-stepper", false)] {
        let r = fixture(name);
        let handoff =
            admit_v7_live(&r.scene).unwrap_or_else(|e| panic!("{name}: {e}\n{}", r.scene));
        // Earlier profiles refuse scoped logic instead of dropping it.
        assert_eq!(admit_v4_live(&r.scene).unwrap_err().code, "GY-E1026");
        let scene = &handoff.parsed().scene;
        assert!(!scene.interactions.is_empty());
        for i in &scene.interactions {
            let scoped = i.scoped.as_ref().unwrap();
            verify_scoped_unit(i, scoped, r.units[&scoped.unit].as_bytes()).unwrap();
            assert!(matches!(
                select_logic_set(i, linux),
                Ok(LogicSet::ScopedC(_))
            ));
            match select_logic_set(i, browser) {
                Ok(LogicSet::Pure(sets)) => assert!(pure && !sets.is_empty()),
                Err(e) => assert!(!pure && e.code() == "GY-E1028", "{e}"),
                other => panic!("{other:?}"),
            }
        }
        match compile_d1_interactions(scene) {
            Ok(compiled) => assert!(pure && compiled.len() == scene.interactions.len()),
            Err(e) => assert!(!pure && e == TransitionError::PureLogicAbsent, "{e:?}"),
        }
    }
}

#[test]
fn units_compile_strictly_and_stay_in_scope() {
    if !have_clang() || !have_cc() {
        return;
    }
    for name in ["c-raylib-counter", "c-raylib-stepper"] {
        let r = fixture(name);
        let dir = scratch(&format!("scope-{name}"));
        write_units(&r, &dir);
        for path in r.units.keys() {
            let out = Command::new("cc")
                .args([
                    "-std=c99",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-pedantic",
                    "-c",
                    "-o",
                ])
                .arg(dir.join(format!("{path}.o")))
                .arg(dir.join(path))
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{path}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        // Re-extract the units: no state, no I/O, no calls but the checked
        // helpers, no include but <stdint.h>.
        let doc = extract(&dir.join("scoped"), "units", &Options::default()).unwrap();
        let str_of = |e: &goya_fair::FairElement, k: &str| match e.semantics.get(k) {
            Some(SemanticsValue::Str(s)) => Some(s.clone()),
            _ => None,
        };
        for e in &doc.elements {
            match e.kind {
                ElementKind::LogicUnit => {
                    let Some(SemanticsValue::List(calls)) = e.semantics.get("calls") else {
                        panic!("{}: no calls facet", e.id);
                    };
                    for c in calls {
                        let SemanticsValue::Str(c) = c else { panic!() };
                        assert!(c.starts_with("goya_checked_"), "{}: calls {c}", e.id);
                    }
                    let Some(SemanticsValue::List(opaque)) = e.semantics.get("opaque") else {
                        panic!();
                    };
                    assert!(opaque.is_empty(), "{}: {opaque:?}", e.id);
                }
                ElementKind::ModuleImport => {
                    assert_eq!(str_of(e, "header").as_deref(), Some("stdint.h"), "{}", e.id)
                }
                ElementKind::Unknown => {
                    let observed = str_of(e, "observed").unwrap_or_default();
                    assert!(
                        observed.starts_with("c_type")
                            || observed == "c_typedef"
                            || observed == "c_struct",
                        "{}: {observed}",
                        e.id
                    );
                }
                other => panic!("{}: unexpected {other:?}", e.id),
            }
        }
    }
}

/// Compiles `unit` with a harness that reads lines of whitespace-separated
/// integers — state values, then input values, in struct order — and
/// prints `<ret> <state values...>` for each.
fn run_unit(
    name: &str,
    unit: &str,
    entry: &str,
    state: &[&str],
    input: &[&str],
    vectors: &[Vec<i64>],
) -> Vec<String> {
    let dir = scratch(name);
    std::fs::write(dir.join("unit.c"), unit).unwrap();
    let mut h = String::from(
        "#include <stdio.h>\n#include <inttypes.h>\n#include \"unit.c\"\nint main(void)\n{\n",
    );
    h += &format!("    {entry}_state s;\n");
    if !input.is_empty() {
        h += &format!("    {entry}_input in;\n");
    }
    let reads: Vec<String> = state
        .iter()
        .map(|k| format!("&s.{k}"))
        .chain(input.iter().map(|k| format!("&in.{k}")))
        .collect();
    let fmt = vec!["%\" SCNd64 \""; reads.len()].join(" ");
    h += &format!(
        "    while (scanf(\"{fmt}\", {}) == {}) {{\n",
        reads.join(", "),
        reads.len()
    );
    h += &format!(
        "        int ret = {entry}(&s, {});\n",
        if input.is_empty() { "NULL" } else { "&in" }
    );
    h += "        printf(\"%d\", ret);\n";
    for k in state {
        h += &format!("        printf(\" %\" PRId64, s.{k});\n");
    }
    h += "        printf(\"\\n\");\n    }\n    return 0;\n}\n";
    std::fs::write(dir.join("harness.c"), h).unwrap();
    let exe = dir.join("harness");
    let out = Command::new("cc")
        .args(["-std=c99", "-Wall", "-Wextra", "-Werror", "-o"])
        .arg(&exe)
        .arg(dir.join("harness.c"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdin: String = vectors
        .iter()
        .map(|v| v.iter().map(i64::to_string).collect::<Vec<_>>().join(" ") + "\n")
        .collect();
    let mut child = Command::new(&exe)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn counter_pure_and_scoped_sets_agree() {
    if !have_clang() || !have_cc() {
        return;
    }
    let r = fixture("c-raylib-counter");
    let handoff = admit_v7_live(&r.scene).unwrap();
    let compiled = compile_d1_interactions(&handoff.parsed().scene).unwrap();
    let add = &compiled[0];
    let vectors: Vec<Vec<i64>> = vec![
        vec![0, 1],
        vec![5, -7],
        vec![2_147_483_647, 1], // past C's 32-bit int: widened, not UB
        vec![i64::MAX - 1, 1],
        vec![i64::MAX, 1],
        vec![i64::MIN, -1],
        vec![i64::MIN, i64::MAX],
        vec![-3, 3],
    ];
    let c = run_unit(
        "diff-counter",
        &r.units["scoped/goya_action_add.c"],
        "goya_action_add",
        &["count"],
        &["amount"],
        &vectors,
    );
    assert_eq!(c.len(), vectors.len());
    for (v, c) in vectors.iter().zip(&c) {
        let state =
            D1Snapshot::new(0, BTreeMap::from([("count".into(), D1Value::Int(v[0]))])).unwrap();
        let input =
            InputSnapshot::new(BTreeMap::from([("amount".into(), D1Value::Int(v[1]))])).unwrap();
        let d1 = match add.execute(&state, &input) {
            Ok(o) => match o.next_state["count"] {
                D1Value::Int(n) => format!("0 {n}"),
                ref other => panic!("{other:?}"),
            },
            Err(_) => "refused".to_string(),
        };
        let scoped = if c.starts_with("0 ") {
            c.clone()
        } else {
            "refused".into()
        };
        assert_eq!(d1, scoped, "vector {v:?}");
    }
    assert_eq!(c[2], "0 2147483648");
    assert!(c[4].starts_with('1'));
}

#[test]
fn stepper_units_match_the_c_model() {
    if !have_clang() || !have_cc() {
        return;
    }
    let r = fixture("c-raylib-stepper");
    // The C function, widened: next = level + by * 2, clamped to 0..=10.
    let model = |level: i64, by: i64| -> String {
        match by.checked_mul(2).and_then(|d| level.checked_add(d)) {
            Some(n) => format!("0 {}", n.clamp(0, 10)),
            None => "refused".into(),
        }
    };
    let levels: Vec<i64> = (-5..=15)
        .chain([i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX])
        .collect();
    for (unit, by) in [("goya_action_step_down", -1), ("goya_action_step_up", 1)] {
        let vectors: Vec<Vec<i64>> = levels.iter().map(|l| vec![*l]).collect();
        let out = run_unit(
            &format!("diff-{unit}"),
            &r.units[&format!("scoped/{unit}.c")],
            unit,
            &["level"],
            &[],
            &vectors,
        );
        assert_eq!(out.len(), levels.len());
        for (l, c) in levels.iter().zip(&out) {
            let c = if c.starts_with("0 ") {
                c.clone()
            } else {
                "refused".into()
            };
            assert_eq!(c, model(*l, by), "{unit} at level {l}");
        }
    }
}

/// The direct GIR translation of a case's `DrawRectangle(x, y, w, h, c)`
/// calls on a `canvas` in points (1 raylib pixel = 1 pt = 1000 mp).
fn direct(
    canvas: (u32, u32),
    rects: &[(i32, i32, i32, i32, [u8; 3])],
) -> goya_graphics_ir::Drawing {
    use goya_graphics_ir::{
        Affine, Drawing, Fill, FillRule, Item, Path, Point, Rgba8, Segment, Style,
    };
    let mp = |v: i32| v * 1000;
    Drawing {
        width: canvas.0 * 1000,
        height: canvas.1 * 1000,
        items: rects
            .iter()
            .map(|&(x, y, w, h, [r, g, b])| Item {
                path: std::sync::Arc::new(
                    Path::new(vec![
                        Segment::MoveTo(Point::new(mp(x), mp(y))),
                        Segment::LineTo(Point::new(mp(x + w), mp(y))),
                        Segment::LineTo(Point::new(mp(x + w), mp(y + h))),
                        Segment::LineTo(Point::new(mp(x), mp(y + h))),
                        Segment::Close,
                    ])
                    .unwrap(),
                ),
                style: Style {
                    fill: Some(Fill {
                        colour: Rgba8::new(r, g, b, 255),
                        rule: FillRule::NonZero,
                    }),
                    stroke: None,
                },
                transform: Affine::IDENTITY,
                opacity: 255,
            })
            .collect(),
    }
}

/// A drawing as placed geometry: each item's points mapped exactly through
/// its transform (in 1/65536 mp), with its style and opacity.
#[allow(clippy::type_complexity)]
fn placed(
    d: &goya_graphics_ir::Drawing,
) -> (
    u32,
    u32,
    Vec<(Vec<(u8, Vec<(i128, i128)>)>, goya_graphics_ir::Style, u8)>,
) {
    use goya_graphics_ir::Segment;
    let items = d
        .items
        .iter()
        .map(|item| {
            let points = item
                .path
                .segments()
                .iter()
                .map(|s| match s {
                    Segment::MoveTo(p) | Segment::LineTo(p) => (
                        if matches!(s, Segment::MoveTo(_)) {
                            0
                        } else {
                            1
                        },
                        vec![item.transform.apply_scaled(*p)],
                    ),
                    Segment::QuadTo(c, p) => (
                        2,
                        vec![
                            item.transform.apply_scaled(*c),
                            item.transform.apply_scaled(*p),
                        ],
                    ),
                    Segment::CubicTo(a, b, p) => (
                        3,
                        vec![
                            item.transform.apply_scaled(*a),
                            item.transform.apply_scaled(*b),
                            item.transform.apply_scaled(*p),
                        ],
                    ),
                    Segment::Close => (4, vec![]),
                })
                .collect();
            (points, item.style, item.opacity)
        })
        .collect();
    (d.width, d.height, items)
}

/// Every state of the scene's one graphic, resolved through a compiled GVI
/// inventory, equals the direct translation of its C case, as a drawing
/// and in pixels under the GIR reference renderer. This is the VATICAN-0
/// probe-2 witness, with the state model now built by Vatican.
fn check_graphic(scene: &str, dimension: &str, expected: &[(&str, goya_graphics_ir::Drawing)]) {
    use goya_graphics_ir::reference::{render, RenderLimits};
    use goya_gvi::{compile, Budget, GviLimits, Inventory};
    let handoff = admit_v7_live(scene).unwrap_or_else(|e| panic!("{e}\n{scene}"));
    let parsed = handoff.parsed();
    let [g] = parsed.declarations.graphics.as_slice() else {
        panic!("one graphic expected");
    };
    // The targets' own compile path (Arachnid, Aragon) accepts it.
    let compiled = goya_scene_graphics::compile(&parsed.scene.name, g).unwrap();
    assert_eq!(compiled.states, expected.len());
    let (source, model) = goya_scene_graphics::lower(&parsed.scene.name, g).unwrap();
    let budget = Budget::default();
    let bytes = compile(&source, &model, &budget, &goya_gva::GvaLimits::default()).unwrap();
    let binding = model.binding(source.items.len() as u32, &budget).unwrap();
    let inv = Inventory::open(&bytes, &binding, &GviLimits::default()).unwrap();
    let paths = inv.decode_geometry().unwrap();
    assert_eq!(inv.state_count(), expected.len());
    let limits = RenderLimits::default();
    for (value, want) in expected {
        let state = inv.state(&[(dimension, value)]).unwrap();
        let got = inv.resolve(&state).unwrap().drawing(&paths);
        // GVI may store a shape at the origin with a translation; compare
        // the exact image of every point instead of the representation.
        assert_eq!(placed(&got), placed(want), "state {value}: drawing");
        assert!(
            render(&got, 1.0, &limits).unwrap() == render(want, 1.0, &limits).unwrap(),
            "state {value}: pixels"
        );
    }
}

#[test]
fn button_draw_switch_becomes_an_exact_graphic() {
    if !have_clang() {
        return;
    }
    let r = fixture("c-raylib-button");
    assert!(r.units.is_empty());
    // No scoped logic: today's GSSH/4-live targets admit it as it is.
    admit_v4_live(&r.scene).unwrap();
    golden(
        "button.gscene",
        &r.scene.replace(RECONSTRUCTOR, "goya-vatican <version>"),
    );
    // The witness's cases: raylib BLUE, GREEN and RED, no default.
    let canvas = (110, 44);
    check_graphic(
        &r.scene,
        "state",
        &[
            ("v0", direct(canvas, &[(0, 0, 100, 40, [0, 121, 241])])),
            ("v1", direct(canvas, &[(0, 0, 110, 44, [0, 228, 48])])),
            ("v2", direct(canvas, &[(0, 0, 95, 38, [230, 41, 55])])),
            ("other", direct(canvas, &[])),
        ],
    );
}

#[test]
fn lamp_graphic_is_drawn_from_scene_state() {
    if !have_clang() {
        return;
    }
    let r = fixture("c-raylib-lamp");
    golden(
        "lamp.gscene",
        &r.scene.replace(RECONSTRUCTOR, "goya-vatican <version>"),
    );
    let canvas = (90, 90);
    check_graphic(
        &r.scene,
        "m",
        &[
            ("v0", direct(canvas, &[(10, 10, 80, 80, [80, 80, 80])])),
            (
                "v1",
                direct(
                    canvas,
                    &[
                        (10, 10, 80, 80, [0, 228, 48]),
                        (30, 30, 40, 40, [245, 245, 245]),
                    ],
                ),
            ),
            ("other", direct(canvas, &[(10, 10, 80, 80, [230, 41, 55])])),
        ],
    );
    // The draw rules follow `state.mode`; 1 and 2 share a value.
    assert!(r.scene.contains(
        "@draw draw_lamp { m: \"v0\" when state.mode is 0; m: \"v1\" when state.mode is 1; m: \"v1\" when state.mode is 2; m: \"other\"; }"
    ));
    let handoff = admit_v7_live(&r.scene).unwrap();
    let cycle = &handoff.parsed().scene.interactions[0];
    let linux = TargetLogic::for_platform("linux", Preference::Pure).unwrap();
    assert!(matches!(
        select_logic_set(cycle, linux),
        Ok(LogicSet::ScopedC(_))
    ));
    if !have_cc() {
        return;
    }
    let levels: Vec<i64> = (-2..=4).chain([i64::MAX, i64::MIN]).collect();
    let out = run_unit(
        "diff-lamp",
        &r.units["scoped/goya_action_cycle.c"],
        "goya_action_cycle",
        &["mode"],
        &[],
        &levels.iter().map(|l| vec![*l]).collect::<Vec<_>>(),
    );
    for (l, c) in levels.iter().zip(&out) {
        let want = if *l >= 2 { 0 } else { l + 1 };
        assert_eq!(c, &format!("0 {want}"), "cycle at mode {l}");
    }
}

/// Independent GIR paths for the vector interpretation of VAT-B05.
/// In particular, this does not use the scene geometry lowering helpers.
fn vector_item(circle: bool, reverse: bool, rgb: [u8; 3], radius: f64) -> goya_graphics_ir::Item {
    use goya_graphics_ir::{
        Affine, Fill, FillRule, Item, LineCap, LineJoin, Path, Point, Rgba8, Segment, Stroke, Style,
    };
    let p = |x: f64, y: f64| Point::new((x * 1000.0).round() as i32, (y * 1000.0).round() as i32);
    let colour = Rgba8::new(rgb[0], rgb[1], rgb[2], 255);
    let (segments, style) = if circle {
        // Quarter-circle cubic from the analytic tangent construction.
        let k = (std::f64::consts::PI / 8.0).tan() * 4.0 / 3.0;
        let r = radius;
        let q = k * r;
        (
            vec![
                Segment::MoveTo(p(30.0 + r, 30.0)),
                Segment::CubicTo(
                    p(30.0 + r, 30.0 + q),
                    p(30.0 + q, 30.0 + r),
                    p(30.0, 30.0 + r),
                ),
                Segment::CubicTo(
                    p(30.0 - q, 30.0 + r),
                    p(30.0 - r, 30.0 + q),
                    p(30.0 - r, 30.0),
                ),
                Segment::CubicTo(
                    p(30.0 - r, 30.0 - q),
                    p(30.0 - q, 30.0 - r),
                    p(30.0, 30.0 - r),
                ),
                Segment::CubicTo(
                    p(30.0 + q, 30.0 - r),
                    p(30.0 + r, 30.0 - q),
                    p(30.0 + r, 30.0),
                ),
                Segment::Close,
            ],
            Style {
                fill: Some(Fill {
                    colour,
                    rule: FillRule::NonZero,
                }),
                stroke: None,
            },
        )
    } else {
        let (a, b) = if reverse {
            (p(52.0, 8.0), p(8.0, 52.0))
        } else {
            (p(8.0, 12.0), p(52.0, 48.0))
        };
        (
            vec![Segment::MoveTo(a), Segment::LineTo(b)],
            Style {
                fill: None,
                stroke: Some(Stroke {
                    colour,
                    width: 1000,
                    cap: LineCap::Round,
                    join: LineJoin::Round,
                }),
            },
        )
    };
    Item {
        path: std::sync::Arc::new(Path::new(segments).unwrap()),
        style,
        transform: Affine::IDENTITY,
        opacity: 255,
    }
}

#[test]
fn mixed_shapes_preserve_every_vector_state() {
    if !have_clang() {
        return;
    }
    let r = fixture("c-raylib-shapes");
    assert_eq!(r, fixture("c-raylib-shapes"));
    assert!(r.units.is_empty());
    admit_v4_live(&r.scene).unwrap();
    assert!(r.scene.contains("ellipse: (30, 30, 12.5, 12.5)"));
    assert!(r.scene.contains("@draw draw_shapes { mode: \"vm1\"; }"));
    assert!(r
        .notes
        .iter()
        .any(|n| n.what.contains("four-cubic ellipse")));
    assert!(r
        .notes
        .iter()
        .any(|n| n.what.contains("one-point round stroke")));
    let canvas = (55, 55);
    let mut first = direct(canvas, &[]);
    first
        .items
        .push(vector_item(true, false, [0, 121, 241], 12.5));
    first
        .items
        .push(vector_item(false, false, [230, 41, 55], 0.0));
    let mut second = direct(canvas, &[(5, 5, 50, 50, [80, 80, 80])]);
    second
        .items
        .push(vector_item(true, false, [0, 228, 48], 10.0));
    // A double literal is narrowed by raylib's float parameter before the
    // GIR millipoint rounding. This value straddles a rounding boundary.
    second.items.push(vector_item(
        true,
        false,
        [0, 121, 241],
        f64::from(12.3455_f32),
    ));
    let mut other = direct(canvas, &[]);
    other
        .items
        .push(vector_item(false, true, [0, 121, 241], 0.0));
    check_graphic(
        &r.scene,
        "mode",
        &[("vm1", first), ("v2", second), ("other", other)],
    );
}

#[test]
fn unsupported_shape_geometry_is_reported_without_partial_graphics() {
    if !have_clang() {
        return;
    }
    let dir = scratch("invalid-shapes");
    let app = dir.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("main.c"), r#"
#include <raylib.h>
void outside(int s) { switch(s) { case 0: DrawCircle(2, 2, 3.0f, RED); break; } }
void empty(int s) { switch(s) { case 0: DrawCircle(30, 30, 0, RED); break; } }
void huge(int s) { switch(s) { case 0: DrawRectangle(4096, 0, 2147483647, 1, RED); break; } }
void cap(int s) { switch(s) { case 0: DrawLine(0, 1, 2, 3, RED); break; } }
void partial(int s) { switch(s) { case 0: DrawRectangle(0, 0, 2, 2, RED); break; case 1: DrawCircle(1, 1, -1, RED); break; } }
void alpha(int s) { switch(s) { case 0: DrawCircle(30, 30, 2, (Color){0,0,0,128}); break; } }
void cast(int s) { switch(s) { case 0: DrawCircle(30, 30, (int)12.5, RED); break; } }
void computed(int s) { switch(s) { case 0: DrawLine(s, 1, 2, 3, RED); break; } }
"#).unwrap();
    let sysroot = root().join("fixtures/disparates/c-sysroot");
    let opts = Options {
        flags: Flags::parse(&["-isystem", sysroot.to_str().unwrap()]).unwrap(),
        ..Options::default()
    };
    let extraction = extract_with_logic(&app, "invalid", &opts).unwrap();
    assert!(!extraction.draw_switches.contains_key("cast"));
    assert!(!extraction.draw_switches.contains_key("computed"));
    assert_eq!(extraction.draw_switches.len(), 6);
    let r = reconstruct(&extraction, "invalid").unwrap();
    assert!(!r.scene.contains("@graphic"));
    assert_eq!(
        r.notes
            .iter()
            .filter(|n| n.what.contains("but no graphic:"))
            .count(),
        6
    );
}

#[test]
fn parse_failures_refuse_reconstruction_and_cli_writes_nothing() {
    if !have_clang() {
        return;
    }
    let extraction = extract_source("parse-refusal", "int main( { malformed C; }");
    let error = reconstruct(&extraction, "broken").unwrap_err();
    assert!(
        matches!(&error, Refusal::ParseFailed { diagnostics } if diagnostics.len() == 1 && diagnostics[0].contains("main.c"))
    );
    assert!(error.to_string().contains("source parsing failed"));
    let dir = scratch("parse-refusal-cli");
    std::fs::write(dir.join("main.c"), "int main( { malformed C; }").unwrap();
    let out = dir.join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_goya-vatican"))
        .arg("reconstruct")
        .arg(&dir)
        .arg(&out)
        .arg("--name")
        .arg("broken")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("source parsing failed"));
    assert!(!out.exists(), "refusal must precede every output write");
}

#[test]
fn boolean_constant_parameters_keep_pure_and_scoped_types_equivalent() {
    if !have_clang() {
        return;
    }
    for literal in [0, 1, 2, -7] {
        let source = button_program(
            "static _Bool flag; void set_flag(_Bool b) { flag = b; }",
            &format!("set_flag({literal})"),
        );
        let extraction = extract_source(&format!("bool-param-{literal}"), &source);
        let r = reconstruct(&extraction, "booleans").unwrap();
        let value = literal != 0;
        assert!(r.scene.contains(&format!("set flag = {value};")));
        let handoff = admit_v7_live(&r.scene).unwrap();
        let compiled = compile_d1_interactions(&handoff.parsed().scene).unwrap();
        let state =
            D1Snapshot::new(0, BTreeMap::from([("flag".into(), D1Value::Bool(!value))])).unwrap();
        let input = InputSnapshot::new(BTreeMap::new()).unwrap();
        assert_eq!(
            compiled[0].execute(&state, &input).unwrap().next_state["flag"],
            D1Value::Bool(value)
        );
        if have_cc() {
            let dir = scratch(&format!("bool-param-cc-{literal}"));
            let unit = &r.units["scoped/goya_action_set_flag.c"];
            let harness = format!("{unit}\nint main(void) {{ goya_action_set_flag_state s = {{0}}; return goya_action_set_flag(&s, 0) || s.flag != {}; }}\n", i32::from(value));
            let path = dir.join("check.c");
            std::fs::write(&path, harness).unwrap();
            let exe = dir.join("check");
            let result = Command::new("cc")
                .args(["-std=c99", "-Wall", "-Wextra", "-Werror", "-pedantic"])
                .arg(&path)
                .arg("-o")
                .arg(&exe)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(Command::new(exe).status().unwrap().success());
        }
    }
}

#[test]
fn repeated_state_assignments_use_scoped_logic_and_keep_statement_order() {
    if !have_clang() {
        return;
    }
    let source = button_program(
        "static int count; void twice(void) { count = 1; count = 2; }",
        "twice()",
    );
    let extraction = extract_source("repeat-write", &source);
    let r = reconstruct(&extraction, "repeated").unwrap();
    let handoff = admit_v7_live(&r.scene).unwrap();
    let action = &handoff.parsed().scene.interactions[0];
    assert!(action.assignments.is_empty());
    assert!(matches!(
        select_logic_set(
            action,
            TargetLogic::for_platform("linux", Preference::Pure).unwrap()
        ),
        Ok(LogicSet::ScopedC(_))
    ));
    assert_eq!(
        select_logic_set(
            action,
            TargetLogic::for_platform("browser", Preference::Pure).unwrap()
        )
        .unwrap_err()
        .code(),
        "GY-E1028"
    );
    if have_cc() {
        let output = run_unit(
            "repeat-write-unit",
            &r.units["scoped/goya_action_twice.c"],
            "goya_action_twice",
            &["count"],
            &[],
            &[vec![0], vec![9]],
        );
        assert_eq!(output, ["0 2", "0 2"]);
    }
}

#[test]
fn final_profile_admission_refuses_invalid_generated_identifiers() {
    if !have_clang() {
        return;
    }
    // Generated scoped entry identifiers are capped at 63 bytes by GSSH/7.
    let name = "a".repeat(70);
    let source = button_program(
        &format!("static int count; void {name}(void) {{ count = 1; }}"),
        &format!("{name}()"),
    );
    let extraction = extract_source("final-admission", &source);
    assert!(
        matches!(reconstruct(&extraction, "admission"), Err(Refusal::InvalidScene { code, .. }) if code == "GY-E1027")
    );
}

#[test]
fn unused_parameters_and_locals_do_not_break_strict_unit_compilation() {
    if !have_clang() || !have_cc() {
        return;
    }
    let source = button_program(
        "static int count; void set_count(int unused) { int spare = 3; count = 1; }",
        "set_count(99)",
    );
    let extraction = extract_source("unused-values", &source);
    let r = reconstruct(&extraction, "unused_values").unwrap();
    let output = run_unit(
        "unused-values-unit",
        &r.units["scoped/goya_action_set_count.c"],
        "goya_action_set_count",
        &["count"],
        &[],
        &[vec![0]],
    );
    assert_eq!(output, ["0 1"]);
}

#[test]
fn cli_rejects_output_names_that_escape_the_output_directory() {
    for name in [
        "../escaped",
        "/absolute",
        "..",
        "nested\\file",
        "C:drive",
        "",
    ] {
        let dir = scratch(&format!("output-name-{}", name.len()));
        let out = dir.join("output");
        let result = Command::new(env!("CARGO_BIN_EXE_goya-vatican"))
            .arg("reconstruct")
            .arg(dir.join("nonexistent-input"))
            .arg(&out)
            .arg("--name")
            .arg(name)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("single filename component"));
        assert!(!out.exists());
    }
}

#[test]
fn unreachable_and_conditional_calls_do_not_become_persistent_ui() {
    if !have_clang() {
        return;
    }
    let source = r#"
#include <raylib.h>
#include <raygui.h>
void pic(int s) { switch (s) { case 0: DrawRectangle(1, 1, 20, 20, RED); break; } }
void unused(void) { GuiButton((Rectangle){1, 1, 20, 10}, "Never"); pic(0); }
int main(void) {
    InitWindow(100, 100, "Visible");
    if (0) { GuiButton((Rectangle){1, 1, 20, 10}, "Hidden"); pic(0); ClearBackground(RED); }
    return 0;
}
"#;
    let extraction = extract_source("placement-context", source);
    let r = reconstruct(&extraction, "placement").unwrap();
    assert!(
        r.scene.contains("@graphic pic"),
        "the reusable picture remains declared"
    );
    assert!(
        !r.scene.contains("@button"),
        "source-only widgets are not visible scene nodes"
    );
    assert!(
        !r.scene.contains("@draw"),
        "unreachable or conditional calls do not draw"
    );
    assert!(
        !r.scene.contains("fill: #e62937;\n"),
        "conditional clearing does not become root fill"
    );
    assert!(r
        .notes
        .iter()
        .any(|n| n.what.contains("not placed in the scene")));
    assert!(r.notes.iter().any(|n| n.what.contains("not drawn")));
}

#[test]
fn source_names_that_slug_to_c_keywords_get_collision_safe_state_keys() {
    if !have_clang() {
        return;
    }
    let source = button_program(
        "static int INT; static int state_int; void update(void) { INT = 1; state_int = 2; }",
        "update()",
    );
    let extraction = extract_source("keyword-state", &source);
    let r = reconstruct(&extraction, "keywords").unwrap();
    assert!(r.scene.contains("state_int: int = 0 session;"));
    assert!(r.scene.contains("state_int_2: int = 0 session;"));
    let admitted = admit_v7_live(&r.scene).unwrap();
    let compiled = compile_d1_interactions(&admitted.parsed().scene).unwrap();
    let state = D1Snapshot::new(
        0,
        BTreeMap::from([
            ("state_int".into(), D1Value::Int(0)),
            ("state_int_2".into(), D1Value::Int(0)),
        ]),
    )
    .unwrap();
    let out = compiled[0]
        .execute(&state, &InputSnapshot::new(BTreeMap::new()).unwrap())
        .unwrap();
    assert_eq!(out.next_state["state_int"], D1Value::Int(1));
    assert_eq!(out.next_state["state_int_2"], D1Value::Int(2));
    if have_cc() {
        let output = run_unit(
            "keyword-state-unit",
            &r.units["scoped/goya_action_update.c"],
            "goya_action_update",
            &["state_int", "state_int_2"],
            &[],
            &[vec![0, 0]],
        );
        assert_eq!(output, ["0 1 2"]);
    }
}

#[test]
fn scoped_handlers_with_no_writes_admit_without_claiming_a_pure_set() {
    if !have_clang() {
        return;
    }
    for (name, handler, call) in [
        (
            "read_only",
            "static int count; void read_only(void) { if (count) return; }",
            "read_only()",
        ),
        ("no_keys", "void no_keys(void) { return; }", "no_keys()"),
    ] {
        let extraction = extract_source(name, &button_program(handler, call));
        let r = reconstruct(&extraction, name).unwrap();
        let admitted = admit_v7_live(&r.scene).unwrap();
        let action = &admitted.parsed().scene.interactions[0];
        assert!(action.state_writes.is_empty());
        assert!(action.assignments.is_empty());
        assert!(matches!(
            select_logic_set(
                action,
                TargetLogic::for_platform("linux", Preference::Pure).unwrap()
            ),
            Ok(LogicSet::ScopedC(_))
        ));
        assert_eq!(
            compile_d1_interactions(&admitted.parsed().scene).unwrap_err(),
            TransitionError::PureLogicAbsent
        );
        if !have_cc() {
            continue;
        }
        let entry = format!("goya_action_{name}");
        let unit = &r.units[&format!("scoped/{entry}.c")];
        if name == "read_only" {
            let output = run_unit(
                "read-only-unit",
                unit,
                &entry,
                &["count"],
                &[],
                &[vec![0], vec![7]],
            );
            assert_eq!(output, ["0 0", "0 7"]);
        } else {
            let dir = scratch("no-keys-unit");
            let source = dir.join("check.c");
            std::fs::write(
                &source,
                format!("{unit}\nint main(void) {{ return {entry}(0, 0); }}\n"),
            )
            .unwrap();
            let exe = dir.join("check");
            let result = Command::new("cc")
                .args(["-std=c99", "-Wall", "-Wextra", "-Werror", "-pedantic"])
                .arg(&source)
                .arg("-o")
                .arg(&exe)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(Command::new(exe).status().unwrap().success());
        }
    }
}

#[test]
fn scoped_checked_arithmetic_helpers_preserve_boundary_outcomes() {
    if !have_clang() || !have_cc() {
        return;
    }
    let vectors = [
        (0_i64, 0_i64),
        (i64::MIN, -1),
        (i64::MAX, 1),
        (i64::MIN, 1),
        (i64::MIN, 2),
        (i64::MAX, 2),
        (-7, 3),
        (7, -3),
        (-7, -3),
        (i64::MAX, i64::MAX),
    ];
    for (name, operator) in [
        ("subtract", "-"),
        ("multiply", "*"),
        ("divide", "/"),
        ("remainder", "%"),
    ] {
        let handler = format!("static int a; static int b; static int result; void {name}(void) {{ result = a {operator} b; }}");
        let extraction = extract_source(name, &button_program(&handler, &format!("{name}()")));
        let r = reconstruct(&extraction, name).unwrap();
        let entry = format!("goya_action_{name}");
        let unit = &r.units[&format!("scoped/{entry}.c")];
        let inputs: Vec<_> = vectors.iter().map(|(a, b)| vec![*a, *b, 99]).collect();
        let output = run_unit(name, unit, &entry, &["a", "b", "result"], &[], &inputs);
        assert_eq!(output.len(), vectors.len());
        for ((a, b), output) in vectors.iter().zip(output) {
            let result = match operator {
                "-" => a.checked_sub(*b),
                "*" => a.checked_mul(*b),
                "/" => a.checked_div(*b),
                "%" => a.checked_rem(*b),
                _ => unreachable!(),
            };
            let (code, result) = match result {
                Some(value) => (0, value),
                None if *b == 0 && matches!(operator, "/" | "%") => (2, 99),
                None => (1, 99),
            };
            assert_eq!(
                output,
                format!("{code} {a} {b} {result}"),
                "{name}({a}, {b})"
            );
        }
    }
    let extraction = extract_source(
        "negate",
        &button_program(
            "static int a; static int result; void negate(void) { result = -a; }",
            "negate()",
        ),
    );
    let r = reconstruct(&extraction, "negate").unwrap();
    let unit = &r.units["scoped/goya_action_negate.c"];
    assert!(unit.contains("goya_checked_sub(INT64_C(0), state->a,"));
    let values = [i64::MIN, i64::MAX, -7, 0, 7];
    let output = run_unit(
        "negate",
        unit,
        "goya_action_negate",
        &["a", "result"],
        &[],
        &values.iter().map(|a| vec![*a, 99]).collect::<Vec<_>>(),
    );
    for (a, output) in values.iter().zip(output) {
        let expected = match a.checked_neg() {
            Some(value) => format!("0 {a} {value}"),
            None => format!("1 {a} 99"),
        };
        assert_eq!(output, expected);
    }
}
