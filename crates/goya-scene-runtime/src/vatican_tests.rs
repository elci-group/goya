//! Target regressions for Vatican GSSH/7 logic selection and execution.
use super::*;

const COUNTER: &str = include_str!("../../goya-vatican/tests/golden/counter.gscene");
const SCOPED: &str = r#"@ontology scoped_app {
 @state { count: int = 0 session; }
 @cell root { id: "root"; @button next { id: "next"; text: "Next"; } }
 @interaction step { id: "step"; trigger: button.next.activate; class: D1;
   state { read count: int; write count: int; } input { }
   scoped c { unit: "scoped/step.c"; entry: "step";
     sha256: "0000000000000000000000000000000000000000000000000000000000000000";
     pure: absent; }
 }
}"#;

fn spec(source: &'static str) -> SceneSpec {
    let font = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")
        .expect("Emperor build font is installed");
    SceneSpec {
        source,
        title: "Vatican",
        graphics: &[],
        durable: false,
        font: Box::leak(font.into_boxed_slice()),
    }
}

#[test]
fn pure_vatican_counter_executes_bound_inputs_and_refuses_bad_input_atomically() {
    let mut scene = Scene::new(&spec(COUNTER), 320, 160).expect("GSSH/7-live admits");
    scene.activate_focused();
    assert_eq!(scene.state()["count"], D1Value::Int(1));
    assert!(scene.errors.is_empty(), "{:?}", scene.errors);
    scene.set_input_text("window.amount", "2").unwrap();
    scene.resize(640, 320);
    scene.activate_focused();
    assert_eq!(scene.state()["count"], D1Value::Int(3));
    scene
        .set_input_text("window.amount", "9223372036854775808")
        .unwrap();
    scene.activate_focused();
    assert_eq!(scene.state()["count"], D1Value::Int(3));
    assert!(scene.errors.last().unwrap().contains("not an i64"));
    scene
        .set_input_text("window.amount", &i64::MAX.to_string())
        .unwrap();
    scene.activate_focused();
    assert_eq!(scene.state()["count"], D1Value::Int(3));
    assert_eq!(scene.errors.len(), 2);
}

#[test]
fn scoped_only_scene_requires_an_executor_even_after_host_admission() {
    let spec = spec(SCOPED);
    assert!(Scene::new(&spec, 100, 100)
        .err()
        .unwrap()
        .contains("GY-E1028"));
    let parsed = goya_lang::handoff::admit_v7(SCOPED)
        .unwrap()
        .parsed()
        .clone();
    assert!(Scene::from_parsed(parsed, &spec, 100, 100)
        .err()
        .unwrap()
        .contains("GY-E1028"));
}

struct Executor(u8);
impl ScopedExecutor for Executor {
    fn platform(&self) -> &'static str {
        "linux"
    }
    fn execute(
        &self,
        _: &goya_lang::InteractionDecl,
        state: &BTreeMap<String, D1Value>,
        _: &BTreeMap<String, D1Value>,
    ) -> Result<BTreeMap<String, D1Value>, String> {
        match self.0 {
            0 => {
                let D1Value::Int(count) = state["count"] else {
                    unreachable!()
                };
                Ok([("count".into(), D1Value::Int(count + 1))].into())
            }
            1 => Ok([("count".into(), D1Value::Bool(true))].into()),
            2 => Ok([
                ("count".into(), D1Value::Int(1)),
                ("extra".into(), D1Value::Int(2)),
            ]
            .into()),
            _ => Err("scoped C refused overflow".into()),
        }
    }
}

/// An executor on a platform outside the GSSH/7 scoped-C table is ignored:
/// the host cannot widen the table by installing one.
struct WebExecutor(&'static str);
impl ScopedExecutor for WebExecutor {
    fn platform(&self) -> &'static str {
        self.0
    }
    fn execute(
        &self,
        _: &goya_lang::InteractionDecl,
        _: &BTreeMap<String, D1Value>,
        _: &BTreeMap<String, D1Value>,
    ) -> Result<BTreeMap<String, D1Value>, String> {
        panic!("an ineligible executor must never run")
    }
}

#[test]
fn executors_on_ineligible_platforms_do_not_widen_the_table() {
    for platform in ["browser", "webos", "amiga"] {
        let error = Scene::new_with_scoped(&spec(SCOPED), 100, 100, Some(Box::new(WebExecutor(platform))))
            .err()
            .unwrap();
        assert!(error.contains("GY-E1028"), "{platform}: {error}");
    }
}

#[test]
fn scoped_writes_commit_only_after_schema_and_execution_succeed() {
    for kind in 0..=3 {
        let mut scene =
            Scene::new_with_scoped(&spec(SCOPED), 100, 100, Some(Box::new(Executor(kind))))
                .unwrap();
        scene.activate_focused();
        assert_eq!(
            scene.state()["count"],
            D1Value::Int(if kind == 0 { 1 } else { 0 })
        );
        assert_eq!(scene.errors.len(), usize::from(kind != 0));
        assert!(!scene.state().contains_key("extra"));
    }
}
