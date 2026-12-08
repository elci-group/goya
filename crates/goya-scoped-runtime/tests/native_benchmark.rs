//! Opt-in benchmark (VATICAN-0 §13): the linked scoped-C dispatcher
//! against the canonical pure compiler, executing one identical D1
//! transition (`value += delta` with a checked add). The comparison is
//! observational: it records measured medians, it does not certify a
//! performance objective (that is C5 evidence, out of scope here).
//!
//! Run it through `scripts/scoped-benchmark.sh`, which compiles the unit
//! into the static archive with `emperor build` and rebuilds this test
//! with `GOYA_SCOPED_ARCHIVE`/`GOYA_SCOPED_MANIFEST` set. A plain
//! workspace build links no units, so this test reports not-exercised.

use goya_executable::{D1Snapshot, D1Value, InputSnapshot};
use goya_lang::InteractionDecl;
use goya_scene_runtime::ScopedExecutor;
use goya_scoped_runtime::NativeExecutor;
use std::collections::BTreeMap;
use std::time::Instant;

const ITERATIONS: u64 = 200_000;
const WARMUP: u64 = 20_000;
const RUNS: usize = 5;

fn read_scene(env: &str) -> Option<goya_lang::Scene> {
    match std::env::var(env) {
        Ok(path) => {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("benchmark scene {path}: {e}"));
            Some(goya_lang::parse_strict_gssh7_live(&source)
                .unwrap_or_else(|e| panic!("benchmark scene {path}: {e}"))
                .scene)
        }
        Err(_) => None,
    }
}

fn median(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.total_cmp(b));
    samples[samples.len() / 2]
}

fn measure<T>(mut f: impl FnMut() -> T) -> f64 {
    for _ in 0..WARMUP {
        f();
    }
    let mut samples = Vec::new();
    for _ in 0..RUNS {
        let started = Instant::now();
        for _ in 0..ITERATIONS {
            f();
        }
        samples.push(started.elapsed().as_nanos() as f64 / ITERATIONS as f64);
    }
    median(samples)
}

#[test]
fn linked_dispatcher_against_pure_compiler() {
    let absent = read_scene("GOYA_SCOPED_BENCH_ABSENT");
    let equivalent = read_scene("GOYA_SCOPED_BENCH_EQUIV");
    let (absent, equivalent) = match (absent, equivalent) {
        (Some(absent), Some(equivalent)) => (absent, equivalent),
        _ => {
            eprintln!(
                "not-exercised: no units are linked in this build; run \
                 scripts/scoped-benchmark.sh to measure the linked dispatcher"
            );
            return;
        }
    };
    let executor = NativeExecutor::linked().expect("archive linked when bindings are present");
    let scoped_decl: InteractionDecl = absent
        .interactions
        .iter()
        .find(|i| i.name == "step")
        .expect("bench interaction")
        .clone();

    let state: BTreeMap<String, D1Value> =
        [("value".to_string(), D1Value::Int(0))].into();
    let inputs: BTreeMap<String, D1Value> =
        [("delta".to_string(), D1Value::Int(1))].into();

    // The two sides must compute the same transition before any timing.
    let compiled = goya_lang::compile_d1_interactions(&equivalent)
        .expect("pure bench interaction compiles");
    let program = compiled
        .iter()
        .find(|c| c.name() == "step")
        .expect("pure bench program");
    let pure_once = program
        .execute(
            &D1Snapshot::new(0, state.clone()).expect("snapshot"),
            &InputSnapshot::new(inputs.clone()).expect("inputs"),
        )
        .expect("pure transition");
    let scoped_once = executor
        .execute(&scoped_decl, &state, &inputs)
        .expect("scoped transition");
    assert_eq!(
        pure_once.next_state.get("value"),
        Some(&D1Value::Int(1)),
        "pure side"
    );
    assert_eq!(
        scoped_once.get("value"),
        Some(&D1Value::Int(1)),
        "scoped side"
    );

    let pure_ns = measure(|| {
        program
            .execute(
                &D1Snapshot::new(0, state.clone()).expect("snapshot"),
                &InputSnapshot::new(inputs.clone()).expect("inputs"),
            )
            .expect("pure transition")
    });
    let scoped_ns = measure(|| {
        executor
            .execute(&scoped_decl, &state, &inputs)
            .expect("scoped transition")
    });
    println!(
        "scoped bench (median of {RUNS} runs of {ITERATIONS}): \
         pure {pure_ns:.1} ns/op, scoped {scoped_ns:.1} ns/op, \
         ratio {:.2}",
        scoped_ns / pure_ns
    );
}
