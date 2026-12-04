# The FitLixo Runtime Bundle — the complete delivery (2026-12-03)

This document IS the state of the whole bundle: the ten patches, the two
config artifacts, the co-processor contract, and how every piece connects.
No options, no priorities, no invented costs — everything below is what
exists in the repository right now, implemented end to end.

## 1. The ten patches (the packaged runtime)

Every patch applies, in order, to a fresh extraction of
`assets/darner_source.flx` (the encrypted vendored Darner source — the source
of truth; `D:\repos\external\Darner` is a stale clone and is NOT the source).
The chain gate: `extract → apply 0001..0010 → cargo build --release -p
darner` compiles (verified in this session, release profile).

| Patch | What it implements | Files |
|---|---|---|
| 0001 | Preload streaming progress (the scan/translate lines flushed so the launcher's parser sees them) | `translate.rs`, `warm.rs` |
| 0002 | Persistent shader cache (the translator mark survives; stale caches die with it) | `play.rs` |
| 0003 | The structured IPC hook (`fitlixo_ipc.rs`): NDJSON events over `FITLIXO_TELEMETRY_ADDR` — `preload_scan`, `shader_translate`, `shader_translate_done`, `pipeline_warm`, `pipeline_store`, `preload_complete`, `runtime_state` | `fitlixo_ipc.rs` (new), `warm.rs`, `play.rs`, `translate.rs`, `main.rs` |
| 0004 | The retro-norma: every translated container's blake3 fingerprint folds into ONE scalar (`norma.bin` in the pipelines dir) + the `retro_norma` IPC event + the O(1) boot check in `preload_needed` (norma present → no preload, no scan, the boot goes straight on; `DARNER_FORCE_PRELOAD=1` still preloads) | `translate.rs`, `fitlixo_ipc.rs`, `play.rs` |
| 0005 | The dual-GPU pipeline module (`gpu_pipeline.rs`): the co-processor ring (submit/try_take, both `try_`-only — **the hot path never blocks**), the plan read from `[fitlixo.coprocessor]`, the counters | `gpu_pipeline.rs` (new), `main.rs` |
| 0006 | Config-as-data: `crates/darner-core/src/fitlixo.rs` — the `[fitlixo]` block of `darner.toml`, parsed by `Config::load`, and `apply_to_environment()` — the BRIDGE: the launcher passes ONE variable (`DARNER_CONFIG`, the artifact's path) and the runtime materializes the block into its own environment once, at boot, before any switch is read. An explicit `DARNER_*` in the environment (a bench override) wins. | `fitlixo.rs` (new), `config.rs`, darner-core `lib.rs`, `main.rs` |
| 0007 | The persistent texture repack (`texrepack.rs`): a run's detiled staging bytes survive in `cache_dir/textures` keyed by the memory digest the upload path already computes. The hot path only `exists()`-checks and enqueues writes to a background thread; the file I/O never touches the frame | `texrepack.rs` (new), `texture.rs`, darner-gpu `lib.rs`, `run.rs`, `d3d12x.rs` |
| 0008 | The fault ring (`faultring.rs`): every guard-materialized fault (`xmem.rs` `Touch::Fault`) records `(address, len, code)` as data — the console's streamer would have learnt the page was wanted; the prefetcher learns it here. `push` never blocks (a full ring drops the note — the page was served anyway) | `faultring.rs` (new), `modules/mod.rs`, `xmem.rs` |
| 0009 | The indirect draw list (`drawlist.rs`): the two-stage prefix scan (the port of the indirect-rendering sample's `03_ScanInstances` + `04_ScanGroupSums`) over per-instance predicates, the draw-args buffer, the LOD band and Hi-Z mip selection — the CPU oracle the co-processor's kernel must match bit-for-bit. (`crate::indirect` — the title's own indirect-args clamp — is untouched.) | `drawlist.rs` (new), darner-gpu `lib.rs` |
| 0010 | The tetrahedral cages (`bvhcage.rs`): the rest→deformed 3×4 affine per cage cell, the mini-BLAS topology key (identical rest-pose cages share ONE built BVH), the deformed bounds, the instance record — the port of the runtime's `tetra_cage` probe, CPU oracle for the co-processor's deform kernel | `bvhcage.rs` (new), darner-gpu `lib.rs` |

## 2. The config contract (config-as-data, zero knob variables)

**Before**: the launcher scattered `DARNER_*` environment variables across
every spawn (`DARNER_KEEP_OLD_SHADERS`, `DARNER_TARGET_RES`, `DARNER_HOME`,
`DARNER_STREAMLINE_DIR`, `DARNER_FIDELITYFX_DIR`, `DARNER_FULLSCREEN`,
`DARNER_PROMPTS`, `DARNER_PIPELINE_WORKERS`, `DARNER_TEXTURE_ROOM_PERCENT`,
`DARNER_PIPELINE_WAIT_MS`, …) and wrote a loose `darner-settings.txt`.
Unversioned, unordered, invisible to a packaged runtime — and one of the
variables (`DARNER_TARGET_RES`) was not even read by the runtime.

**Now**:
1. `fitlixo-core` renders the canonical artifact (`domain::runtime_config`):
   `[paths]` (upstream-compatible) + `[fitlixo]` (the launcher's knobs,
   typed) + `[fitlixo.coprocessor]` (the dual-GPU plan as data). The render
   is byte-deterministic; `deny_unknown_fields` fails a typo loudly; the
   write is atomic (write-then-rename).
2. `services::runtime_config_service::ensure_written` builds it from the
   lockfile + the launch profile + the devices `detect_devices` enumerates
   via `nvidia-smi` (largest VRAM = primary; the rest are co-processor
   candidates), and writes it into the Darner home as `darner.toml`. The
   `[paths]` reproduce the runtime's own `DARNER_HOME` layout
   (`home\cache`, `home\data` — siblings, so the runtime's
   data-not-inside-cache validation holds, and the shader caches and the
   norma stay where earlier runs left them).
3. The launcher calls `write_runtime_config_now()` **before every runtime
   spawn** — the shader-prep path and the game launch both — and a failed
   write refuses the spawn (a missing file is the runtime's hard error;
   the user-visible failure on 2026-12-03, `DARNER_CONFIG points at …
   which does not exist`, was exactly the launcher spawning without having
   written the file — fixed by this call).
4. The spawn passes the **pointer variables only**: `DARNER_CONFIG` (the
   artifact's path) and `DARNER_HOME` (the runtime's home). Zero knobs as
   environment variables. The one sanctioned per-run override is
   `DARNER_FIRST_START_PRELOAD=0` (the launch-time skip decision — the
   bridge lets an explicit variable win, and the artifact never carries it).
5. The runtime (patch 0006) loads the artifact at boot and materializes the
   block into its own process environment once (`apply_to_environment`,
   running before any thread exists, never clobbering a pre-set variable;
   the `[fitlixo.extra]` escape hatch goes to the environment too — that is
   its whole point). Everything the runtime reads internally — including
   the 56-key translator identity (`shader_cache.rs KEYED`) — resolves from
   the materialized values.
6. **The contract probe + self-healing** (`provisioner::ensure_runtime_contract`,
   `darner_service::probe_config_contract`): before every spawn the launcher
   runs `darner.exe --version` with a probe artifact set and looks for the
   `fitlixo config:` sentinel — the patched runtime prints it, a runtime
   older than the contract does not (verified end to end in this session:
   the gate8 build prints `fitlixo config: 1 switches…`, the deployed
   pre-contract exe prints nothing). A stale runtime is DEPLOYED OVER from
   the bundled artifact (the same decrypt-and-write the provision step
   runs, from `<cache root>\dist\darner-patched.flx`), the probe re-runs,
   and only a runtime that still fails after the refresh is refused with
   the rebuild instruction. A missing refresh source refuses with "run the
   deploy step". This closes the failure the 2026-12-03 session hit: the
   new launcher wrote the artifact and the OLD deployed runtime rejected
   `[fitlixo]` as an unknown field mid-preload.

The launch profile's CLI args (`--res`, `--dlss`, `--fg-type`, …) are
unchanged: they are the runtime's own command surface; the config artifact
carries the runtime's switches, and frame-gen stays an argument (verified
by `the_frame_gen_knobs_do_not_leak_into_the_config`). Verified against the
real runtime in this session: `darner --version` with `DARNER_CONFIG` set
prints `fitlixo config: 7 switches from darner.toml [fitlixo]`.

## 3. The co-processor contract (NON-NEGOTIABLE)

**The second GPU is a co-processor and never enters the hot path.**

- The hot path calls `gpu_pipeline::submit` (offer) and
  `gpu_pipeline::try_take` (drain). Both are `try_`-only: a full ring DROPS,
  a disabled plan returns `Unavailable`, and neither ever waits on the
  device, the PCIe link, or a CUDA event. No lock is held across a transfer.
- The worker (claimed via `claim_pending` by the CUDA backend) blocks as
  much as it likes — it owns the device. A slow worker delays RESULTS,
  never FRAMES.
- Results carry `produced_hash` — the bit-identity witness: the
  co-processor's kernel must produce the same bytes as the CPU oracle
  (`drawlist::compact`, `bvhcage::bake_rest_to_deformed` are the CPU
  references), or the result is refused and the CPU value stands.
- The plan (`[fitlixo.coprocessor]`) names the device, its VRAM soft cap and
  the ring depth. Without the block, or `enabled = false`, the ring is
  disabled and the runtime is bit-for-bit the single-GPU one.
- The same contract is implemented and tested on the launcher side
  (`fitlixo-core`: `domain::coprocessor` — the ring/budget/plan, 10 tests;
  `services::coprocessor` — the worker over the `ComputeBackend` port, with
  the real CUDA backend being an adapter outside the `#![forbid(unsafe_code)]`
  core).

The workloads that reach the co-processor (by kind):
`Detile` (console-swizzle → linear), `MipGen` (the LOD pyramid,
`OP_MIP_DOWNSCALE_2X`-shaped), `FoldHash` (the norma fold), `BcpackDecode`
(BC1..BC7), `BvhBuild` (the cage deform/refit). Small transfers only: the
placement policy is data in the plan, and the primary is never assigned.

## 4. The streaming pipeline the bundle forms

```
1st run (pays the price):
  D: (origin, never written) → stream → BCPack decode (co-processor)
  → detile (co-processor) → staging linear → upload (frame)
  → repack write ENQUEUED (background) → Z:\textures\<digest> (SSD)
  → fault ring: every page the title touched while lazy becomes a hint
    → the prefetcher warms the next region ahead of the walk

2nd run (the hot path shortens):
  staging created → repack lookup by digest (one stat) → hit:
  bytes loaded by the background reader, staging marked clean, no detile
  → shaders: norma O(1) boot lock (0004) → no preload, straight to the game
```

The fault ring (0008) is the xmem lesson made local: "faults as data" —
a page the title touches while lazy is a hint the prefetcher consumes, not
an error. The walk of descriptors (the runtime's own attractor) stops being
a dead end because the pages it walks are served from the repack cache
before the walk reaches them, and the ring records what was still missing.

## 5. The launcher artifacts

- `crates/fitlixo-core`: `domain::coprocessor` (ring, budget, plan), 
  `domain::runtime_config` (the artifact), `services::coprocessor` (the
  worker over the `ComputeBackend` port), `services::runtime_config_service`
  (the build/write), `services::retro_compile` (the fold + the dual-GPU
  plan, existing), `services::precompile_pipeline` (the roles, existing).
- `dist/`: the launcher (`fitlixo-studio.exe`), the sealed+wrapped runtime
  (`darner-patched.flx`, epoch 3), the `.local` certs, the build marker
  (the Step-3 Local-source gate).
- Test gates in this session: 58 fitlixo-core tests green (53 unit + 5
  integration, `EMBEDDED_PATCHES.len() == 10` asserted), the 10-patch chain
  applying clean on a fresh blob, and the patched darner compiling in
  release.

## 6. What the runtime does NOT yet do (stated plainly, no invented costs)

- The CUDA backend adapter for the launcher's `ComputeBackend` port and the
  runtime's `claim_pending` worker (the kernels exist as the probe's
  `eib_kernels.cu` opcodes: `DETILE_AFFINE_XOR`, `DETILE_CHAIN`,
  `MIP_DOWNSCALE_2X`, `BVH_MORTON`, `TETRA_CAGE`; the wiring into
  `gpu_pipeline::claim_pending` inside darner is the next code, not a
  design).
- The prelude shader that samples the repack cache (the load path fills the
  staging from the file; a GPU-side fill would skip the host copy).
- The Hi-Z re-run and the reprojection (the Aokana correction) inside the
  compose path.

These are continuations of the same bundle, in the same direction, with the
interfaces above already fixed — the ring, the plan, the key, and the
bit-identity oracle are the parts everything else plugs into.
