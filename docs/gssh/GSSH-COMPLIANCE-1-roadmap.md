# GSSH-COMPLIANCE/1 roadmap — total project compliance

Status: **Candidate roadmap**. First drafted on 30 November 2026 on
`diablos/phase0`, as the GSSH/6 roadmap. Renamed and ported to this line on 8
December 2026 (D22).

The target is a project-wide compliance claim. It is not a migration that
forces every tool onto the newest profile. Four kinds of fact stay separate:

* parser admission;
* implemented behaviour;
* runtime checks;
* native platform qualification.

## Baseline on this line (8 December 2026)

* **Profiles.**
  * GSSH/2 and GSSH/7 are approved.
  * GSSH/3, GSSH/3-live, GSSH/5 (static phrasing) and GSSH/6 (capability
    resolution) are Candidates.
  * GSSH/4 and GSSH/4-live are the base for new work (D15).
* **Register.** `python3 scripts/gssh_compliance.py` passes with 34 rows,
  covering 19 detected Rust roots. The status snapshot:
  * 1 implemented;
  * 2 pinned;
  * 20 partial;
  * 10 blocked (external checkouts not present);
  * 1 provider.

  `--require-complete` rejects the 30 partial and blocked rows. CI runs the
  validator and its 12 regression tests.
* **New since the port.**
  * Rows for goya-scene-runtime, goya-scoped-runtime, goya-vatican, arachnid
    (the crate), goya-scene-graphics and goya-viuda. These crates called
    admission APIs but had no row.
  * The GSSH/7 `logic_sets` dimension.
  * `window_controls_gap` for desktop rows whose window-control assembly is
    absent.
* **Corpora.**
  * `strict_corpus.rs` covers GSSH/1 to GSSH/3 on this line.
  * `gssh7_corpus.rs` covers GSSH/7 (see [GSSH-7-rollout.md](GSSH-7-rollout.md)).
  * The extension of the strict corpus to GSSH/4-live lives on
    `diablos/phase0`.

## Workstreams

### W0 — Register and gate

Done on `diablos/phase0`, and ported here. Exit criteria:

* every discovered admission root has a row;
* CI validates the register;
* no row implies compliance from parser success alone.

### W1 — Shared conformance oracle

Cover every profile with positive, negative, mutation and exact-span tests:

* GSSH/7 is done;
* GSSH/3 to GSSH/4-live arrive with the `diablos/phase0` merge;
* GSSH/5 phrasing is still open.

GSSH/6 is a resolver delta, so its oracle is the resolver suite
(`goya-caprichios`), not a parser corpus. Bind each row to the common
fixtures and to its own refusal and lowering suite.

### W2 — Close GSSH/6 and the runtime boundary

These items were drafted as "close GSSH/5" before the renumbering:

* finish the D19 obligations for every resolution-eligible family:
  * an unreported host negotiates nothing;
  * per-fact provenance;
  * recorded benchmarks;
  * uniform recipe versions;
* integrate the resolver into a real consumer;
* keep GSSH/6 a Candidate until owner review.

### W3 — Consumer closure in dependency order

1. goya-lang, the shared corpora and goya-resolver;
2. Aragon and Nevada;
3. Maja, Sash, Emperor, Neptune, AVR/Rugid, Arachnid and Viuda;
4. parity tools, previews, examples, Manuscrito and integration consumers.

Each row ends in one of two states. Either it migrates, or it is `pinned`
with a tested reason. GSSH/7 adoption follows R4 and R5 of the roll-out.
Desktop rows also close the window-control dimension once `goya-ggm` is
merged.

### W4 — Qualification and evidence

Each claimed result attaches:

* platform;
* OS, device and toolchain version;
* command;
* artifact digest;
* limitations.

Checks that cannot be run stay blocked; they never pass.

### W5 — Ratification

Ratify GSSH-COMPLIANCE/1 only after W0 to W4 pass and every exception row
has an owner, a rationale and a review date. CI also runs:

* the strict corpora;
* the resolver and consumer suites;
* formatting and lint;
* `uni`.

## Completion measure

The project is compliant when all of these hold:

* 100% of maintained consumers and providers are registered;
* all active entry points pass the shared oracle;
* each consumer either preserves or exactly refuses every admitted semantic;
* every advertised runtime or platform claim has matching evidence.

Any `partial` or `blocked` row prevents a total claim.

## Execution records

The W0, W1 and W2 execution records of 30 November 2026 are in
`docs/gssh/GSSH-6-roadmap.md` on the `diablos/phase0` working tree
(uncommitted, `/home/sal/goya`). They cover:

* the swarm audits;
* the inventory validator;
* the `HostReport` boundary;
* `Resolver::preflight_capabilities`;
* the desktop window-control library;
* the Mesh proposal intake.

They describe code that is not yet on this line, so they were not copied.
Bring them over with the merge (GSSH-7-rollout R9), and read "GSSH/5" in
them as GSSH/6.
