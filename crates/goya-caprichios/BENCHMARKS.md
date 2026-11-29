# Caprichios benchmark notes

These are single local smoke measurements, not regression thresholds,
cross-platform comparisons, conformance evidence, or measurements of all 80
draft catalog entries. Results change with machine load and environment.

Recorded 2026-11-16 on Linux x86_64, rustc 1.95.0 (59807616e 2026-04-14),
Chrome 157.0.8103.78. Rust tests used the release profile and one test thread.

Catalog validation, queue factory construction, memory factory construction,
progress factory construction, retry factory construction, and mixed registry
negotiation were sampled again after the catalog audit started rejecting
repeated operation and invariant text and after four recipe contract
identifiers grew longer. Those six rows are that sample. The other rows are
the earlier sample from the same machine and day.

`cargo test --offline --release -p goya-caprichios --lib benchmark_ -- --ignored --nocapture --test-threads=1`

| Workload | Iterations | Elapsed |
| --- | ---: | ---: |
| Queue factory construction | 100,000 | 28.90 ms |
| Queue push/pop round trip | 1,000,000 | 32.51 ms |
| Catalog metadata validation (80 drafts) | 10,000 | 346.76 ms |
| Bounded byte-envelope recipe construction | 100,000 | 17.90 ms |
| Byte-envelope encode/decode, 1 MiB payload | 100 | 254.60 ms |
| Bounded file-read adapter construction | 100,000 | 33.29 ms |
| Bounded file reads, 16 KiB | 10,000 | 52.48 ms |
| CORS-limited HTTP recipe construction | 100,000 | 84.85 ms |
| Memory factory construction | 100,000 | 26.73 ms |
| Memory allocate/write/read/release, 64 KiB | 10,000 | 57.50 ms |
| Progress factory construction | 100,000 | 18.11 ms |
| Retry factory construction | 100,000 | 18.35 ms |
| FNV-1a recipe construction | 100,000 | 24.89 ms |
| Mixed registry negotiation (14 narrow contracts) | 10,000 | 53.66 ms |
| Bounded stream factory construction | 100,000 | 23.57 ms |
| Bounded stream write/read, 1 KiB | 100,000 | 5.09 ms |
| RLE encode/decode, repeated 1 MiB | 20 | 16.19 ms |
| RLE encode/decode, literal-heavy 1 MiB | 20 | 38.32 ms |
| Batch factory construction | 100,000 | 26.25 ms |
| Batch add/flush, 128 items | 10,000 | 77.44 ms |
| Deadline construction and two checks | 100,000 | 8.71 ms |
| Bounded parallel callback execution | 10,000 | 1.41 ms |
| Priority queue, 32 enqueues and dequeues of 64 bytes | 1,000 | 3.52 ms |
| CSV encode/decode, 10,000 three-field records | 20 | 70.06 ms |
| ASCII set validation | 1,000,000 | 121.44 ms |

`cargo test --offline --release -p goya-caprichios --test storage_benchmark -- --ignored --nocapture`

In a separate Chrome run with a loopback origin, isolated profile, 10 warmups,
200 measured operations and 256-byte values, median committed put latency was
0.3 ms (p95 0.5 ms); median get latency was 0.3 ms (p95 0.4 ms). This is a
local smoke measurement and does not test persistence across restarts, quota,
eviction, native storage, other browsers, or any reference implementation.

`cargo test --offline --release -p goya-caprichios --test storage_reference_benchmark -- --ignored --nocapture`
compares generated IndexedDB reads with direct IndexedDB reads using the same
database, per-call open/close, transaction completion and copied 4 KiB value.
In one isolated Chrome run (50 warmups and 500 alternating samples per path),
both medians were 0.3 ms. p95 was 0.9 ms for the generated adapter and 1.0 ms
for the direct reference. These are descriptive
observations, not a claim of statistical equivalence or a performance threshold.

`cargo run --offline --release -p goya-caprichios --example construction_benchmark -- 100000`
measures compiler-side network and storage source construction only. One local
run measured 206.7 ns and 208.1 ns per construction respectively. It does not
measure network or storage throughput.

`cargo test --offline --release -p goya-caprichios --test network_benchmark -- --ignored --nocapture`
measured generated browser GET calls against a loopback HTTPS server, with an
isolated Chrome profile, self-signed certificate checks bypassed, 10 warmups,
200 sequential measured calls and 256-byte responses. One run measured median
3.8 ms and p95 6.0 ms through complete response-body consumption. This does not
measure production network, certificate validation, external latency or other
platforms.

## GSSH/6 negotiation and catalog benchmarks (2026-11-28)

A manual, ignored-by-default microbenchmark
(`tests/gssh6_benchmark.rs`, test
`library_negotiation_and_catalog_benchmark`) covering three groups:

- Catalog normalize and normalize+lower sweeps for each of the 11 registered
  hardware catalog families (`nvidia_accelerator`, `amd_gpu`,
  `amd_apu_gpu`, `intel_gpu`, `snapdragon_accelerator`,
  `exynos_accelerator`, `mediatek_accelerator`, `tensor_accelerator`,
  `kirin_accelerator`, `apple_a`, `apple_m`, reported under the module
  names ending `_caprichio`). Each measurement cycles every catalog row of
  the family through a minimal declaration (64 threads/workgroup, 1
  block/workgroup, 4096 bytes shared/LDS/SLM, 1 layer, 1 batch, 4096-byte
  weight bound). The normalize-only sweep covers every row; the
  normalize+lower sweep covers only the rows that lower successfully by
  design (the family's gating fact: NVIDIA `int8_tensor`, AMD GPU
  `matrix_int8`, AMD APU iGPU `ai_accel`, Intel `xmx`, mobile `int8_accel`,
  Apple `neural_engine != "none"`; NVIDIA and Intel lowerings report an Int8
  model, Apple lowerings an FP16 model). Normalization is host-free;
  lowering uses all-true `RuntimeCapabilities`.
- Mixed registry negotiation: one `Request` with 15 capability IDs and 15
  declarations (network, storage, memory, compute, data, progress,
  checksum, retry, filesystem, http, stream, compression, batching,
  deadline, priority) against an all-true `HostProfile`.
- Registry metadata iteration: one full pass over `supported_contracts()`
  plus `catalog::definitions()` (80 draft definitions) per iteration.

Run command:

`cargo test --release -p goya-caprichios --test gssh6_benchmark -- --ignored --nocapture`

Each printed line follows `BENCHMARK <name> <ops_per_sec> ops_per_sec` plus
`BENCHMARK <name>_total <ms> ms`. Catalog sweeps are row-weighted (about
20,000 row operations each, cycling full catalog passes); negotiation ran
10,000 iterations; metadata iteration ran 100,000 iterations. Total measured
time was about 0.3 s, well under the roughly one-minute guard. As above,
these are single local smoke measurements, not regression thresholds or
conformance evidence; numbers compare only against this toolchain and
environment, and change with machine load (other builds were running on the
host during this sample, which is visible as run-to-run variance of up to
about 2x on the shortest measurements).

Recorded 2026-11-28 on Linux x86_64 with the same rustc as the section
above, release profile.

| Benchmark | Iterations | ops/sec | Elapsed |
| --- | ---: | ---: | ---: |
| catalog_normalize_nvidia_accelerator_caprichio | 19,967 rows | 13,548,780 rows/s | 1.47 ms |
| catalog_normalize_lower_nvidia_accelerator_caprichio | 20,000 rows | 1,402,512 rows/s | 14.26 ms |
| catalog_normalize_amd_gpu_caprichio | 19,981 rows | 29,538,772 rows/s | 0.68 ms |
| catalog_normalize_lower_amd_gpu_caprichio | 19,995 rows | 1,776,528 rows/s | 11.26 ms |
| catalog_normalize_amd_apu_gpu_caprichio | 19,992 rows | 48,818,605 rows/s | 0.41 ms |
| catalog_normalize_lower_amd_apu_gpu_caprichio | 20,000 rows | 2,190,947 rows/s | 9.13 ms |
| catalog_normalize_intel_gpu_caprichio | 19,988 rows | 48,678,609 rows/s | 0.41 ms |
| catalog_normalize_lower_intel_gpu_caprichio | 20,000 rows | 1,888,336 rows/s | 10.59 ms |
| catalog_normalize_snapdragon_accelerator_caprichio | 19,965 rows | 25,180,832 rows/s | 0.79 ms |
| catalog_normalize_lower_snapdragon_accelerator_caprichio | 19,964 rows | 2,290,481 rows/s | 8.72 ms |
| catalog_normalize_exynos_accelerator_caprichio | 19,998 rows | 43,796,675 rows/s | 0.46 ms |
| catalog_normalize_lower_exynos_accelerator_caprichio | 19,998 rows | 2,468,832 rows/s | 8.10 ms |
| catalog_normalize_mediatek_accelerator_caprichio | 20,000 rows | 49,262,054 rows/s | 0.41 ms |
| catalog_normalize_lower_mediatek_accelerator_caprichio | 20,000 rows | 2,225,711 rows/s | 8.99 ms |
| catalog_normalize_tensor_accelerator_caprichio | 20,000 rows | 50,446,578 rows/s | 0.40 ms |
| catalog_normalize_lower_tensor_accelerator_caprichio | 20,000 rows | 2,393,030 rows/s | 8.36 ms |
| catalog_normalize_kirin_accelerator_caprichio | 20,000 rows | 26,579,274 rows/s | 0.75 ms |
| catalog_normalize_lower_kirin_accelerator_caprichio | 20,000 rows | 2,552,667 rows/s | 7.83 ms |
| catalog_normalize_apple_a_caprichio | 19,994 rows | 49,318,096 rows/s | 0.41 ms |
| catalog_normalize_lower_apple_a_caprichio | 19,992 rows | 2,334,014 rows/s | 8.57 ms |
| catalog_normalize_apple_m_caprichio | 20,000 rows | 25,755,837 rows/s | 0.78 ms |
| catalog_normalize_lower_apple_m_caprichio | 20,000 rows | 1,357,736 rows/s | 14.73 ms |
| registry_negotiate_mixed (15 contracts) | 10,000 | 148,977 negotiations/s | 67.12 ms |
| registry_supported_contracts_iter | 100,000 | 13,274,437 iterations/s | 7.53 ms |
| gssh6_resolve_eight_rules | 500 | 172,308 resolutions/s (8 rules incl. catalog sweeps + lower_checked) | 2.90 ms |

These are local microbenchmark numbers only. They do not measure GPU, DSP,
NPU, or Neural Engine execution, negotiation correctness, or platform
conformance, and no family was excluded: every one of the 11 families
produced both a normalize-only and a normalize+lower measurement.
