# ESPANA-ADMIT-001 — Consumed-id refusal and revocation retirement

**Status:** Admitted for implementation. This directive does not change `ie-contract`, add a network transport, or add TLS.
**Repository:** `/home/sal/goya`
**Crates:** `crates/ie-cpu/src/ledger.rs` and `crates/ie-loopback/src/lib.rs` only.

## 1. Why this increment

`Ledger::submit` deduplicates a request id that is still queued or finished. After `poll` moves that id into the consumed ring, `submit` of the same id admits a new execution. A revoked provider also leaves finished tensors pollable. Both contradict one-shot admission.

The frozen conformance in `crates/ie-conformance/tests/ledger_faults.rs` stays in force:

- a live duplicate returns the current status and does not double-queue;
- the first `poll` of a finished result returns it once, and the second returns `PEER_LOST`;
- an unknown id returns `INVALID_TENSOR` from `poll` and from `cancel`;
- `cancel` of a finished result does not turn it into `Cancelled` and does not destroy it;
- `cancel` of a queued request releases the slot, and that id is not retained, so a later `submit` of a different id still fits;
- `cancel` after the result was consumed returns `INVALID_TENSOR`.

## 2. Consumed ids

In `Ledger::submit`, when `request_id` is absent from `entries` and present in `consumed`, return `Err(TypedError::PeerLost)`. Do not enqueue. Do not execute.

When the consumed ring drops an id because retention overflowed, that id may be admitted again. That bound already exists. Do not enlarge it.

`cancel` of a queued request keeps the current behaviour: the entry is removed, the slot is released, and the id is not written into `consumed`. The conformance comment that a cancelled id may be submitted fresh stays true.

## 3. Revocation

Add `Ledger::retire()`. It moves every queued and finished id into `consumed`, removes those entries, and leaves the registered model digests in place. Apply the existing consumed-ring trim so `retire` cannot grow `consumed` without bound.

`Provider::revoke` already bumps `epoch` and clears leases. It must also call `retire` on its ledger. After `revoke`:

- `poll` of a previously submitted id returns `PEER_LOST`;
- `submit` of that id, once a new lease exists, returns `PEER_LOST` while the id remains consumed;
- `register_model` digests are still registered;
- a new request id on a new lease still runs.

## 4. Tests

Add ledger tests:

- `poll` then `submit` of the same id returns `PeerLost` and leaves `queue_depth` unchanged;
- `retire` then `poll` returns `PeerLost`, and `run_one` does not execute the retired job.

Add one loopback test:

- submit and complete a request, `revoke`, then `poll` returns `PeerLost`;
- a new lease after `revoke` still executes a new request id against the same registered model.

Run:

```sh
cargo test --locked --offline -p ie-cpu -p ie-loopback -p ie-conformance --lib --tests
```

Use a private `CARGO_TARGET_DIR` if another agent is building this workspace.

## 5. Rejection

Do not edit `local.rs`, `ie-contract`, or `ie-uds`. Do not add TCP, TLS, or a GPU. `host_has_espana` stays a stub. No speedup is claimed.
