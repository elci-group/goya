//! Compile selected, hash-verified GSSH/7 units into a static native bridge.
//! No source application is executed during compilation.

use goya_lang::{InteractionDecl, InteractionType, LogicSet, ParsedScene, Preference, TargetLogic};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) struct ScopedBuild {
    pub archive: PathBuf,
    pub manifest: PathBuf,
    pub interactions: usize,
}

fn keys(i: &InteractionDecl) -> BTreeMap<&str, InteractionType> {
    i.state_reads
        .iter()
        .chain(&i.state_writes)
        .map(|k| (k.name.as_str(), k.value_type))
        .collect()
}

fn c_type(ty: InteractionType) -> Result<&'static str, String> {
    match ty {
        InteractionType::Int => Ok("int64_t"),
        InteractionType::Bool => Ok("uint8_t"),
        _ => Err("scoped C supports only int and bool".into()),
    }
}

fn decl(
    s: &mut String,
    name: &str,
    keys: &BTreeMap<&str, InteractionType>,
) -> Result<String, String> {
    if keys.is_empty() {
        return Ok("void".into());
    }
    let _ = writeln!(s, "typedef struct {{");
    for (key, ty) in keys {
        let _ = writeln!(s, "    {} {key};", c_type(*ty)?);
    }
    let _ = writeln!(s, "}} {name};");
    Ok(name.to_string())
}

fn command(mut command: Command) -> Result<(), String> {
    let output = command
        .output()
        .map_err(|e| format!("scoped C toolchain: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "scoped C toolchain: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(())
}

/// Only units selected for this concrete Linux compiler are read. A pure
/// set needs no C artifact. Paths and digests are checked before compilation.
pub(crate) fn prepare(
    source_path: &Path,
    parsed: &ParsedScene,
    out: &Path,
) -> Result<Option<ScopedBuild>, String> {
    let target =
        TargetLogic::for_platform("linux", Preference::Pure).ok_or("unknown Linux target")?;
    let selected = parsed
        .scene
        .interactions
        .iter()
        .filter_map(|i| match goya_lang::select_logic_set(i, target) {
            Ok(LogicSet::ScopedC(unit)) => Some(Ok((i, unit))),
            Ok(LogicSet::Pure(_)) => None,
            Err(e) => Some(Err(e.to_string())),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if selected.is_empty() {
        return Ok(None);
    }
    let root = fs::canonicalize(source_path.parent().unwrap_or(Path::new(".")))
        .map_err(|e| format!("scoped C source root: {e}"))?;
    let dir = out.join("scoped-native");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let mut declarations = String::from("#include <stdint.h>\n#include <stddef.h>\n");
    let mut cases = String::new();
    let mut manifest = String::from("const BINDINGS: &[Binding] = &[\n");
    let mut objects = Vec::new();
    for (index, (interaction, unit)) in selected.iter().enumerate() {
        let source = fs::canonicalize(root.join(&unit.unit))
            .map_err(|e| format!("scoped C {}: {e}", unit.unit))?;
        if !source.starts_with(&root) {
            return Err(format!(
                "scoped C unit {} escapes the scene directory",
                unit.unit
            ));
        }
        let bytes = fs::read(&source).map_err(|e| e.to_string())?;
        if bytes.len() > 4 * 1024 * 1024 {
            return Err("scoped C unit exceeds 4 MiB".into());
        }
        goya_lang::verify_scoped_unit(interaction, unit, &bytes).map_err(|e| e.to_string())?;
        // Compile the verified bytes, not the original path: a later file
        // change cannot substitute another unit after digest verification.
        let verified = dir.join(format!("unit-{index}.c"));
        fs::write(&verified, bytes).map_err(|e| e.to_string())?;
        let object = dir.join(format!("unit-{index}.o"));
        let mut cc = Command::new("cc");
        cc.args([
            "-std=c99",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic",
            "-O2",
            "-c",
        ])
        .arg(verified)
        .arg("-o")
        .arg(&object);
        command(cc)?;
        objects.push(object);
        let state = keys(interaction);
        let inputs: BTreeMap<&str, InteractionType> = interaction
            .inputs
            .iter()
            .map(|k| (k.name.as_str(), k.value_type))
            .collect();
        let st = decl(&mut declarations, &format!("{}_state", unit.entry), &state)?;
        let it = decl(&mut declarations, &format!("{}_input", unit.entry), &inputs)?;
        let _ = writeln!(
            declarations,
            "extern int {}({st} *state, const {it} *input);",
            unit.entry
        );
        let _ = writeln!(cases, "    case {index}: {{\n        if (state_len != {} || input_len != {} || output_len != {}) return 3;", state.len(), inputs.len(), state.len());
        for (label, ty, list, values) in
            [("s", &st, &state, "state"), ("i", &it, &inputs, "inputs")]
        {
            if list.is_empty() {
                continue;
            }
            let _ = writeln!(cases, "        {ty} {label};");
            for (n, (key, key_ty)) in list.iter().enumerate() {
                if *key_ty == InteractionType::Bool {
                    let _ = writeln!(
                        cases,
                        "        if ({values}[{n}] != 0 && {values}[{n}] != 1) return 3;"
                    );
                }
                let _ = writeln!(
                    cases,
                    "        {label}.{key} = ({}){values}[{n}];",
                    c_type(*key_ty)?
                );
            }
        }
        let sp = if state.is_empty() { "NULL" } else { "&s" };
        let ip = if inputs.is_empty() { "NULL" } else { "&i" };
        let _ = writeln!(
            cases,
            "        int result = {}({sp}, {ip});\n        if (result != 0) return result;",
            unit.entry
        );
        for (n, key) in state.keys().enumerate() {
            let _ = writeln!(cases, "        output[{n}] = (int64_t)s.{key};");
        }
        let _ = writeln!(cases, "        return 0;\n    }}");
        let _ = writeln!(
            manifest,
            "    Binding {{ name: {:?}, sha256: {:?}, entry: {:?}, unit: {:?}, state: &[",
            interaction.name, unit.sha256, unit.entry, unit.unit
        );
        for (key, ty) in &state {
            let writable = interaction.state_writes.iter().any(|k| k.name == *key);
            let readable = interaction.state_reads.iter().any(|k| k.name == *key);
            let _ = writeln!(
                manifest,
                "        Key {{ name: {key:?}, boolean: {}, writable: {writable}, readable: {readable} }},",
                *ty == InteractionType::Bool
            );
        }
        manifest.push_str("    ], inputs: &[\n");
        for (key, ty) in &inputs {
            let _ = writeln!(
                manifest,
                "        Key {{ name: {key:?}, boolean: {}, writable: false, readable: false }},",
                *ty == InteractionType::Bool
            );
        }
        manifest.push_str("    ] },\n");
    }
    manifest.push_str("];\n");
    let dispatcher = dir.join("dispatch.c");
    let dispatcher_object = dir.join("dispatch.o");
    let dispatch = format!("{declarations}\nint goya_scoped_dispatch(size_t index, const int64_t *state, size_t state_len, const int64_t *inputs, size_t input_len, int64_t *output, size_t output_len)\n{{\n    (void)state; (void)inputs; (void)output;\n    switch (index) {{\n{cases}    default: return 4;\n    }}\n}}\n");
    fs::write(&dispatcher, dispatch).map_err(|e| e.to_string())?;
    let mut cc = Command::new("cc");
    cc.args([
        "-std=c99",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-pedantic",
        "-O2",
        "-c",
    ])
    .arg(&dispatcher)
    .arg("-o")
    .arg(&dispatcher_object);
    command(cc)?;
    objects.push(dispatcher_object);
    let archive = dir.join("libgoya_scoped_units.a");
    // Rebuild the archive from this selection alone; ar would otherwise
    // retain stale members when rebuilding an app with fewer interactions.
    if archive.exists() {
        fs::remove_file(&archive).map_err(|e| e.to_string())?;
    }
    let mut ar = Command::new("ar");
    ar.arg("rcsD").arg(&archive).args(objects);
    command(ar)?;
    let manifest_path = dir.join("bindings.rs");
    fs::write(&manifest_path, manifest).map_err(|e| e.to_string())?;
    Ok(Some(ScopedBuild {
        archive,
        manifest: manifest_path,
        interactions: selected.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: &str = r#"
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

    fn scene(hash: &str) -> ParsedScene {
        goya_lang::parse_strict_gssh7_live(&format!(r#"
@ontology native_test {{
 @state {{ enabled: bool = true session; value: int = 0 session; }}
 @cell root {{ id: "root"; @input amount {{ id: "amount"; text: "1"; @iden {{ label: "Amount"; }} }} @button go {{ id: "go"; text: "Go"; }} }}
 @interaction step {{ id: "step"; trigger: button.go.activate; class: D1;
 state {{ read enabled: bool; read value: int; write value: int; }}
 input {{ delta: int from "amount"; }}
 scoped c {{ unit: "step.c"; entry: "step"; sha256: "{hash}"; pure: absent; }}
 }}
}}
"#)).expect("test scene admits")
    }

    #[test]
    fn compiled_dispatch_preserves_types_checks_lengths_and_reports_overflow() {
        let temp = tempfile::tempdir().expect("tempdir");
        let source = temp.path().join("app.gscene");
        fs::write(&source, "").expect("source");
        fs::write(temp.path().join("step.c"), UNIT).expect("unit");
        let parsed = scene(&crate::sha256_hex(UNIT.as_bytes()));
        let built = prepare(&source, &parsed, &temp.path().join("build"))
            .expect("compile")
            .expect("selected scoped");
        assert_eq!(built.interactions, 1);
        let manifest = fs::read_to_string(&built.manifest).expect("manifest");
        assert!(manifest.contains("boolean: true, writable: false"));
        let harness = temp.path().join("harness.c");
        fs::write(&harness, r#"
#include <stdint.h>
#include <stddef.h>
extern int goya_scoped_dispatch(size_t, const int64_t *, size_t, const int64_t *, size_t, int64_t *, size_t);
int main(void) {
 int64_t state[2] = {1, 40}, input[1] = {2}, output[2] = {-1, -1};
 if (goya_scoped_dispatch(0, state, 2, input, 1, output, 2) != 0 || output[0] != 1 || output[1] != 42 || state[1] != 40) return 1;
 if (goya_scoped_dispatch(0, state, 1, input, 1, output, 2) != 3) return 2;
 if (goya_scoped_dispatch(7, state, 2, input, 1, output, 2) != 4) return 3;
 state[1] = INT64_MAX;
 if (goya_scoped_dispatch(0, state, 2, input, 1, output, 2) != 1 || state[1] != INT64_MAX) return 4;
 state[0] = 0;
 if (goya_scoped_dispatch(0, state, 2, input, 1, output, 2) != 0 || output[1] != INT64_MAX) return 5;
 state[0] = 2;
 if (goya_scoped_dispatch(0, state, 2, input, 1, output, 2) != 3) return 6;
 return 0;
}
"#).expect("harness");
        let executable = temp.path().join("native-check");
        let mut cc = Command::new("cc");
        cc.args(["-std=c99", "-Wall", "-Wextra", "-Werror", "-pedantic"])
            .arg(harness)
            .arg(&built.archive)
            .arg("-o")
            .arg(&executable);
        command(cc).expect("link");
        assert!(Command::new(executable)
            .status()
            .expect("execute generated dispatcher")
            .success());
    }

    #[test]
    fn changed_or_escaping_units_are_refused_before_compilation() {
        let temp = tempfile::tempdir().expect("tempdir");
        let source = temp.path().join("app.gscene");
        fs::write(&source, "").expect("source");
        fs::write(temp.path().join("step.c"), UNIT).expect("unit");
        let parsed = scene(&"0".repeat(64));
        let error = prepare(&source, &parsed, &temp.path().join("build"))
            .err()
            .expect("digest mismatch");
        assert!(error.contains("GY-E1029"), "{error}");
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().expect("outside");
            let outside_unit = outside.path().join("outside.c");
            fs::write(&outside_unit, UNIT).expect("outside unit");
            fs::remove_file(temp.path().join("step.c")).expect("remove test unit");
            std::os::unix::fs::symlink(outside_unit, temp.path().join("step.c"))
                .expect("test symlink");
            let parsed = scene(&crate::sha256_hex(UNIT.as_bytes()));
            let error = prepare(&source, &parsed, &temp.path().join("build"))
                .err()
                .expect("path escape");
            assert!(error.contains("escapes"), "{error}");
        }
    }
}
