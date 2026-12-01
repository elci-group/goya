# IBERIA-GEN-001 — Local generation and one-shot admission

**Status:** Admitted for implementation. This directive does not change `ie-contract`, the JSON package, the ONNX profile, or the wire codec.
**Repository:** `/home/sal/goya`
**Crate:** `crates/ie-cpu` module `local` only.

## 1. Why this increment

`ie_cpu::local::Runtime` allocates request ids, bounds payload and work, and returns each completion once. It has no generation. A caller that abandons a queue cannot invalidate the completions already retained, so a late `poll` can still observe work from before the recovery.

The España ledger is a different type. This directive does not modify it.

## 2. Behaviour

`Runtime` starts at generation `1`.

`generation()` reports the current value.

`Completion` gains two public fields:

- `generation: u64`, the generation at `submit`;
- `memory_charge_bytes: u64`, the graph payload bytes already computed by `graph.payload_bytes()` before the job is queued.

`recover()`:

1. increments the generation;
2. drops every pending job without executing it;
3. drops every retained completion;
4. leaves the model registry in place.

`poll` of an id that was dropped, already taken, or never submitted stays `TypedError::PeerLost`. Do not add a contract error variant.

`submit` after `recover` allocates the next request id and stamps the new generation. Ids are not reused.

`cancel` of a still-pending job keeps today's terminal `Cancelled` completion, and that completion carries the generation from `submit`. `recover` drops it along with every other retained completion.

## 3. Tests

In `local.rs`:

- a completion from generation 1 reports `generation == 1` and a `memory_charge_bytes` equal to the graph payload;
- `recover` before `run_one` leaves `run_one` with nothing to run, and `poll` of the dropped id is `PeerLost`;
- `recover` after `run_one` makes the unpolled completion unreadable;
- a job submitted after `recover` reports generation `2`;
- registered models still execute after `recover`.

Existing local tests must pass. Update struct literals if `Completion` is constructed in tests.

## 4. Rejection

Do not edit `ie-contract`, `ledger.rs`, `ie-loopback`, `ie-uds`, or `ie-conformance`. Do not add a GPU or a second numerical domain. FP32 `add` and `matmul` remain the only operations. No speedup is claimed.
