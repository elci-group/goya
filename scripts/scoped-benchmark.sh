#!/usr/bin/env bash
# Opt-in benchmark (VATICAN-0 §13): measures the statically linked scoped-C
# dispatcher against the canonical pure compiler on one identical D1
# transition. Compiles the unit through the real `emperor build` path so
# the archive and bindings manifest are the ones an app would receive, then
# rebuilds goya-scoped-runtime's benchmark test in release with them linked.
#
# Observational only: no performance objective is certified here (C5).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cat > "$work/step.c" <<'EOF'
#include <stdint.h>
typedef struct { int64_t value; } step_state;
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
    int64_t r;
    if (goya_checked_add(state->value, input->delta, &r)) return 1;
    state->value = r;
    return 0;
}
EOF

hash="$(sha256sum "$work/step.c" | cut -d' ' -f1)"

# The linked side: pure: absent, so `emperor build` compiles and archives
# the unit for the Linux target.
cat > "$work/bench-absent.gscene" <<EOF
@ontology scoped_bench {
 @state { value: int = 0 session; }
 @cell root { id: "root"; @input amount { id: "amount"; text: "1"; @iden { label: "Amount"; } } @button go { id: "go"; text: "Go"; } }
 @interaction step { id: "step"; trigger: button.go.activate; class: D1;
 state { read value: int; write value: int; }
 input { delta: int from "amount"; }
 scoped c { unit: "step.c"; entry: "step"; sha256: "$hash"; pure: absent; } }
}
EOF

# The pure side: the same transition as set statements (pure: equivalent),
# the shape the canonical D1 compiler lowers.
cat > "$work/bench-equiv.gscene" <<EOF
@ontology scoped_bench {
 @state { value: int = 0 session; }
 @cell root { id: "root"; @input amount { id: "amount"; text: "1"; @iden { label: "Amount"; } } @button go { id: "go"; text: "Go"; } }
 @interaction step { id: "step"; trigger: button.go.activate; class: D1;
 state { read value: int; write value: int; }
 input { delta: int from "amount"; }
 scoped c { unit: "step.c"; entry: "step"; sha256: "$hash"; pure: equivalent; }
 set value = state.value + input.delta; }
}
EOF

echo "==> building the scoped archive through emperor"
cargo run -q -p emperor --manifest-path "$root/Cargo.toml" -- \
    build "$work/bench-absent.gscene" --out "$work/out" >/dev/null
archive="$work/out/scoped-native/libgoya_scoped_units.a"
manifest="$work/out/scoped-native/bindings.rs"
test -f "$archive" || { echo "emperor build produced no scoped archive" >&2; exit 1; }

echo "==> measuring (release, --nocapture prints the medians)"
GOYA_SCOPED_ARCHIVE="$archive" \
GOYA_SCOPED_MANIFEST="$manifest" \
GOYA_SCOPED_BENCH_ABSENT="$work/bench-absent.gscene" \
GOYA_SCOPED_BENCH_EQUIV="$work/bench-equiv.gscene" \
cargo test --release \
    --manifest-path "$root/crates/goya-scoped-runtime/Cargo.toml" \
    --test native_benchmark -- --nocapture
