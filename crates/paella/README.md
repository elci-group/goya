# Paella

Paella is the build driver that turns an admitted Goya scene into a PS4
homebrew package (`.pkg`) running the Pollo runtime. It implements PAELLA-001
gates P1A–P1C. A requested package build ends in exactly one of two ways:

- **`PACKAGE_READY`** (exit 0): a new `.pkg` that passed independent verification, plus its report, SHA-256 and metadata.
- **`BUILD_FAILED`** (nonzero exit): a structured report naming the first failing stage and the root cause.

No other file is ever offered as the package: not an ELF, not an
`eboot.bin`, not a GP4.

**Status (16 December 2026):** host package creation works and is verified.
Nothing has run on a PS4. Every report says
`hardware_qualification: NOT_RUN`, and no console, firmware or loader
compatibility is claimed. These packages are homebrew fake-signed packages
(`IV0000-…` content IDs, OpenOrbis stub modules), not Sony-signed.

## Commands

```
paella doctor  --target ps4 [--toolchain-profile FILE] [--no-cache] [--json]
paella build   APP_DIR [--target ps4|host] [--format pkg|executable|bundle]
               [--profile debug|release] [--out DIR] [--toolchain-profile FILE]
               [--stage-timeout S] [--timeout S] [--jobs N] [--keep-failed N]
               [--min-disk-mib N] [--min-memory-mib N] [--migrate-identity] [--json]
paella verify  FILE.pkg [--content-id ID] [--json]
paella explain build-report.json
```

| Target / format | What you get | Packaged |
|---|---|---|
| `ps4` / `pkg` (default) | Stages S00–S11, then `PACKAGE_READY` | yes |
| `host` / `executable` | `pollo-host`: the same Pollo core with a headless driver, for regression tests | no |
| `ps4` or `host` / `bundle` | The POLLO-SCENE/1 developer bundle only (explicit developer operation) | no |
| `ps4` / `ppb` | Refused (exit 2). PPB1 belongs to the P0 kit, which is not available | — |

Other combinations fail with exit 2. `--json` prints the report on stdout
and a summary on stderr. If nothing can be written to disk, the JSON report
goes to stderr.

## Stages

S00 request · S01 preflight (host, toolchain pins, real probe) · S02 admission
· S03 lowering and assets · S04 compile · S05 link · S06 `create-fself` ·
S07 staging and `param.sfo` · S08 GP4 · S09 `pkg_build` · S10 independent
verification · S11 atomic promotion · S12 console qualification (never run by
a build).

Each stage records its commands (sanitised argv, exit code or signal,
duration, log paths, a redacted stderr excerpt), its evidence and its timing.
A failure marks every later stage `NOT_RUN`.

## Exit classes

0 success · 2 CONFIG · 10 TOOLCHAIN · 11 ENV · 20 FRONTEND · 21 ASSET ·
30 COMPILE · 31 LINK · 32 EXEC · 40 STAGE · 41 GP4 · 42 PKG · 43 VERIFY ·
44 PUBLISH · 50 TIMEOUT · 51 CANCEL · 70 INTERNAL. Diagnostic codes are
`PAELLA-<FAMILY>-NNN`. The schema is in `schemas/build-report-1.schema.json`.

## Output

```
dist/<build-id>/                 published by one rename, under a lock
  <package_name>-<version>.pkg   only after S10 and S11 pass
  build-report.json / .txt
  checksums.sha256  package-manifest.json  dependency-lock.json
  logs/  evidence/               preflight, parity, readoelf, verification
dist/LAST_KNOWN_GOOD.<content-id>   rollback point, one per package identity
dist/failed/<build-id>/          failed builds: report, logs, evidence, the
                                 unverified candidate kept privately, GP4/SFO
```

A failed rebuild never touches published builds or `LAST_KNOWN_GOOD`. Every
build is clean, so there is no output cache to go stale. Only the toolchain
probe result is cached, sealed and keyed by the toolchain fingerprint. A
corrupt cache entry is discarded and the probe runs again.

## The project manifest

`paella.toml` (`paella-manifest/1`, `schemas/manifest-1.schema.json`). Identity
fields are validated against the packaging tools' formats: 9-character
`title_id`, 36-character `content_id` whose title part equals the title ID,
version `NN.NN`. Toolchain sample IDs are refused. The first published build
writes `paella-identity.lock` next to the manifest; commit it. After that, an
identity change needs `--migrate-identity`.

## What runs on the console

Pollo 0.1.0 is the Paella-derived PS4 resolver. The package carries Pollo
(C++17, SDL2 from OpenOrbis) and the scene as a POLLO-SCENE/1 bundle
(`docs/FORMATS.md`). Pollo interprets that bundle. The scene is not compiled
ahead of time into application code. Pollo does not call `goya-resolver` and
does not run D1. The build report names this runtime and sets
`hardware_qualification` to `NOT_RUN`.

**Profile `pollo-static/1`:**
- What renders: `@cell` and `@button` boxes, fill, stroke, text, and absolute or proportional geometry, at 1920×1080.
- Shared action model: D-pad, left stick, Cross, Circle, and pointer press, release, and cancel.
- PS4 SDL port: D-pad or hat, left stick, Cross, and Circle. Touchpad and keyboard or mouse stay in the core and are not connected in this port.
- Cross and Circle append a `POLLO-TRACE` line. The picture stays as drawn, because this profile stores no state.
- Everything else is refused at S02 with its source span and capability name.

Before packaging, S03 composes every focus state with Pollo's compositor
and compares it against the desktop reference (`goya-scene-runtime`).

## Tests

```
cargo test -p paella                      # needs g++ with ASan/UBSan and fonts-dejavu-core
cargo test -p paella -- --ignored         # needs the pinned toolchain (docs/SETUP.md)
```

Default run (no toolchain needed):
- unit tests
- Pollo C++ vs Rust: bit-identical frames, both parsers agree on about 3,100 mutated bundles under ASan/UBSan, action traces, 100 malformed reloads
- schema enforcement
- negatives: config, identity, unsafe output roots, absent or headers-only SDK, disk, syntax, unsupported features, duplicate IDs, assets, deadline, SIGINT, parallel builds, forged files

`--ignored` (needs the pinned toolchain):
- tool doubles for: converter success without output, PkgTool nonzero, PkgTool success without output, forged package, truncated package, extra packed file, wrong GP4 identity, host object
- a real compile error and an undefined symbol
- a failed rebuild keeping the last known good package
- the guard that a build with test doubles can never publish
- a corrupt probe cache
- three byte-identical clean builds of each fixture

Test doubles exist only to exercise failure reporting. The CLI cannot set
them, and S11 refuses to publish while one is active.

## Fixtures

- `fixtures/native-control`: an original C program with only libkernel, the toolchain's known-good reference package (`PAEL00002`).
- `fixtures/minimal-scene`: an original static Goya scene with four buttons (`PAEL00001`).

Both icons are original (`scripts/make_icon.py`).

## Backlog (not done)

- **P0 kit:** Paella-Pollo-P0.zip (paella.py, main.cpp, the four LMA27 fixtures, PPB1, the Makefile) was not available. Its regression counts are not reproduced, PPB1 is not implemented, `make ps4` / `make ps4-eboot` are not migrated, and the four-fixture package does not exist.
- **P2 (hardware):** no console install or launch. Exact environment, 10 cold launches, input modalities, hotplug and 100 reloads are all open. Nothing has measured how SDL's joystick mapping behaves on a real DualShock 4. Pollo maps Cross 0, Circle 1 and D-pad 13–16 following the OpenOrbis SDL port, and has never run on hardware.
- **P3:** touchpad as an absolute pointer, keyboard/mouse, suspend/resume, latency and frame-time measurement on hardware.
- **P4:** dynamic UI (state, bindings, text-from, motion), portable services, GPU rendering, Pollo's own launcher written in Goya.
- **P5:** stable LMA27 needs a maintainer-designated stable revision, which nobody has supplied.
- **Verification:** `paella verify` alone does not decrypt the PFS. A build's S10 extracts with PkgTool and compares every file, but both PkgTool commands share LibOrbisPkg (see `docs/FORMATS.md`).
- **Signing:** release provenance signing is not configured.
- **Fuzzing:** the manifest reader is covered by negative tests, not fuzzed.
