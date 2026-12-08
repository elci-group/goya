//! The sole unsafe boundary for Emperor's statically linked scoped C.
//!
//! The compiler emits a C dispatcher and this crate's immutable bindings
//! from the same admitted scene. The dispatcher checks all slice lengths
//! before copying into the unit's C structs. The bridge stages outputs,
//! checks boolean values and read-only keys, and returns declared writes
//! only. The scene runtime owns durable saving and transactional commit.

use goya_executable::D1Value;
use goya_lang::{InteractionDecl, InteractionType};
use goya_scene_runtime::ScopedExecutor;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Key {
    name: &'static str,
    boolean: bool,
    writable: bool,
    readable: bool,
}

struct Binding {
    name: &'static str,
    sha256: &'static str,
    entry: &'static str,
    unit: &'static str,
    state: &'static [Key],
    inputs: &'static [Key],
}

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));

#[cfg(goya_scoped_linked)]
extern "C" {
    fn goya_scoped_dispatch(
        index: usize,
        state: *const i64,
        state_len: usize,
        inputs: *const i64,
        input_len: usize,
        output: *mut i64,
        output_len: usize,
    ) -> std::ffi::c_int;
}

/// Executes only the units statically linked into the current app.
pub struct NativeExecutor;

impl NativeExecutor {
    /// A normal workspace build has no linked units and returns `None`.
    pub fn linked() -> Option<Self> {
        (!BINDINGS.is_empty()).then_some(Self)
    }
}

fn schema_matches(binding: &Binding, interaction: &InteractionDecl) -> bool {
    let mut state = BTreeMap::new();
    for key in interaction
        .state_reads
        .iter()
        .chain(&interaction.state_writes)
    {
        state.insert(key.name.as_str(), key.value_type);
    }
    state.len() == binding.state.len()
        && binding.state.iter().all(|key| {
            let ty = if key.boolean {
                InteractionType::Bool
            } else {
                InteractionType::Int
            };
            state.get(key.name) == Some(&ty)
                && interaction.state_writes.iter().any(|k| k.name == key.name) == key.writable
                && interaction.state_reads.iter().any(|k| k.name == key.name) == key.readable
        })
        && interaction.inputs.len() == binding.inputs.len()
        && binding.inputs.iter().all(|key| {
            let ty = if key.boolean {
                InteractionType::Bool
            } else {
                InteractionType::Int
            };
            interaction
                .inputs
                .iter()
                .any(|k| k.name == key.name && k.value_type == ty)
        })
}

fn encode(keys: &[Key], values: &BTreeMap<String, D1Value>) -> Result<Vec<i64>, String> {
    keys.iter()
        .map(|key| match (key.boolean, values.get(key.name)) {
            (false, Some(D1Value::Int(v))) => Ok(*v),
            (true, Some(D1Value::Bool(v))) => Ok(i64::from(*v)),
            _ => Err(format!("scoped C: missing or mistyped key {}", key.name)),
        })
        .collect()
}

fn dispatch(index: usize, state: &[i64], inputs: &[i64]) -> Result<Vec<i64>, String> {
    #[cfg(goya_scoped_linked)]
    {
        let mut output = vec![0; state.len()];
        // SAFETY: the compiler-generated dispatcher checks index and exact
        // lengths before any access. All pointers remain valid for these
        // lengths for the duration of this synchronous call. Its linked
        // units were hash-verified at build time. No callback or pointer is
        // retained by the generated dispatcher or Vatican's scoped subset.
        let code = unsafe {
            goya_scoped_dispatch(
                index,
                state.as_ptr(),
                state.len(),
                inputs.as_ptr(),
                inputs.len(),
                output.as_mut_ptr(),
                output.len(),
            )
        };
        match code {
            0 => Ok(output),
            1 => Err("scoped C: arithmetic overflow".into()),
            2 => Err("scoped C: division by zero".into()),
            other => Err(format!("scoped C: unit refused transition ({other})")),
        }
    }
    #[cfg(not(goya_scoped_linked))]
    {
        let _ = (index, state, inputs);
        Err("scoped C: no native units linked".into())
    }
}

impl ScopedExecutor for NativeExecutor {
    /// Emperor links these units for its Linux desktop target.
    fn platform(&self) -> &'static str {
        "linux"
    }
    fn execute(
        &self,
        interaction: &InteractionDecl,
        state: &BTreeMap<String, D1Value>,
        inputs: &BTreeMap<String, D1Value>,
    ) -> Result<BTreeMap<String, D1Value>, String> {
        let (index, binding) = BINDINGS
            .iter()
            .enumerate()
            .find(|(_, b)| b.name == interaction.name)
            .ok_or_else(|| format!("scoped C: no linked binding for {}", interaction.name))?;
        if !interaction.scoped.as_ref().is_some_and(|s| {
            s.sha256 == binding.sha256 && s.entry == binding.entry && s.unit == binding.unit
        }) || !schema_matches(binding, interaction)
        {
            return Err("scoped C: linked binding does not match the admitted interaction".into());
        }
        let before = encode(binding.state, state)?;
        let input = encode(binding.inputs, inputs)?;
        let output = dispatch(index, &before, &input)?;
        let mut writes = BTreeMap::new();
        for ((key, old), value) in binding.state.iter().zip(before).zip(output) {
            if key.boolean && value != 0 && value != 1 {
                return Err(format!("scoped C: noncanonical boolean {}", key.name));
            }
            if !key.writable && old != value {
                return Err(format!("scoped C: read-only state {} changed", key.name));
            }
            if key.writable {
                writes.insert(
                    key.name.to_string(),
                    if key.boolean {
                        D1Value::Bool(value != 0)
                    } else {
                        D1Value::Int(value)
                    },
                );
            }
        }
        Ok(writes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &[Key] = &[
        Key {
            name: "enabled",
            boolean: true,
            writable: false,
            readable: true,
        },
        Key {
            name: "value",
            boolean: false,
            writable: true,
            readable: false,
        },
    ];
    const INPUTS: &[Key] = &[Key {
        name: "delta",
        boolean: false,
        writable: false,
        readable: false,
    }];

    fn interaction() -> InteractionDecl {
        let source = format!(
            r#"@ontology app {{
 @state {{ enabled: bool = true session; value: int = 0 session; }}
 @cell root {{ id: "root"; @input amount {{ id: "amount"; text: "1"; @iden {{ label: "Amount"; }} }} @button go {{ id: "go"; text: "Go"; }} }}
 @interaction step {{ id: "step"; trigger: button.go.activate; class: D1;
 state {{ read enabled: bool; write value: int; }} input {{ delta: int from "amount"; }}
 scoped c {{ unit: "step.c"; entry: "step"; sha256: "{}"; pure: absent; }} }} }}"#,
            "0".repeat(64)
        );
        goya_lang::parse_strict_gssh7_live(&source)
            .expect("admission")
            .scene
            .interactions
            .remove(0)
    }

    #[test]
    fn schema_binding_preserves_read_permissions_and_scalar_types() {
        let binding = Binding {
            name: "step",
            sha256: "",
            entry: "step",
            unit: "step.c",
            state: STATE,
            inputs: INPUTS,
        };
        let i = interaction();
        assert!(schema_matches(&binding, &i));
        let mut changed = i.clone();
        changed.state_reads.push(changed.state_writes[0].clone());
        assert!(!schema_matches(&binding, &changed));
        let mut changed = i.clone();
        changed.state_writes[0].value_type = InteractionType::Bool;
        assert!(!schema_matches(&binding, &changed));
        let mut changed = i;
        changed.inputs[0].name = "different".into();
        assert!(!schema_matches(&binding, &changed));
    }

    #[test]
    fn scalar_encoding_is_ordered_and_rejects_missing_or_mistyped_keys() {
        let values = [
            ("enabled".into(), D1Value::Bool(true)),
            ("value".into(), D1Value::Int(i64::MIN)),
        ]
        .into();
        assert_eq!(encode(STATE, &values).expect("encode"), [1, i64::MIN]);
        assert!(encode(STATE, &BTreeMap::new()).is_err());
        let mut wrong = values;
        wrong.insert("enabled".into(), D1Value::Int(1));
        assert!(encode(STATE, &wrong).is_err());
    }
}
