# Platform Analysis & Backlog — 2026-12-04

Analysis of everything requested: the make/pwsh platform, env lanes, the GDK
title features (precompiled BVHs, the 30 fps lock, native resolution), indirect
rendering, render-pipeline decoupling, NVENC+DirectStorage, OptiX/PhysX, and
BCPack. Evidence is from the runtime tree (`target/build-work/verify10`, the
0013-applied candidate) and the launcher workspace. Verdicts are explicit:
**implementable-now**, **needs-probe-on-title**, or **research**.

---

## 0. What the last release got wrong (fixed by this platform work)

The 2026-12-04 local release **silently skipped 0013-apps, 0013-crates and
0014**: the freshly extracted blob is an intermediate state (it has the 0005-era
`gpu_pipeline.rs::submit(kind,key,bytes,param)` and no `station.rs`/
`prefetch.rs`), which matches neither `verify10` nor `clean_0012_release2` — the
trees the 0013/0014 hunks were diffed against. The `--3way` fallback could never
save it because the build script does `git init` **without a commit**, so no
preimage blobs exist. The release therefore shipped a runtime WITHOUT the
co-processor.

Root causes, all now addressed by `make`:
1. no committed patch preimage → `extract.ps1` extracts to `blob-base` and
   commits it; `--3way` becomes real and drift fails LOUDLY;
2. nonstandard patch prefixes (`a/clean_0012_release2/… b/verify10/…`) forcing
   the `-p2` special case → `patch-gen.ps1` regenerates the 0013 pair with clean
   `a/ b/` prefixes from `blob-base → runtime-current` and folds 0014 in;
3. the embedded patch stack drifted (EMBEDDED_PATCHES listed 0001-0010 while
   patches\ holds 0001-0014) → now 1:1, with a contract test pinning the count.

---

## 1. The make/pwsh platform (implemented)

- `Makefile` — thin driver; every target is one pwsh script (no chained shell).
- `make env` — bootstraps pwsh 7 as a bundled dependency (winget, MSI fallback)
  from Windows PowerShell 5.1, then reports the toolchain.
- `make doctor` — the CUDA 12/13 × MSVC toolset × GPU matrix, with the two
  compatibility laws written down (13.x drops sm_61; 12.x rejects MSVC 14.51+).
- `make extract` / `make patch-gen` — the canonical patch flow (above).
- `make build|test|smoke` — launcher build, workspace tests, and the smoke
  pyramid seed: fatbin architecture verification (SASS sections = AOT, PTX
  section = JIT fallback) + the device-gated CUDA parity tests + the norma fold
  parity tests.
- `make release ENV=dev|staging|prod` — env-aware release into `dist\<ENV>\`.

## 2. Envs, lanes, and the end of build-marker.json (implemented)

- The release lane is now **data on the artifact**: `KeyChainManifest.channel`
  (top-level, deliberately outside the hash-chained epoch links), stamped by
  `--rotate-keychain <tag> <cert> <keychain> dev|staging|prod`.
- The launcher derives the local lane from the manifest itself
  (`provisioner::local_bundle_channel`); **build-marker.json is gone** —
  `local_bundle_paths` no longer returns a marker flag and `provision_full_stack`
  gates the Local/Remote selector on the manifest lane.
- Build-time feature gates: `FITLIXO_ENV` (set by `make release ENV=…`, CI sets
  `prod`) → `build.rs` emits `cfg(fitlixo_env_dev|staging|prod)`; code gates
  with `#[cfg(fitlixo_env_dev)]` — no runtime env-var soup.
- Lanes: dev/staging use the `.local` cert variants; prod is the CI lane (a
  local prod build refuses). Staging exists as a third origin for update-lane
  testing before the CI prod lane ships.

## 3. The title's precompiled BVHs (needs-probe-on-title for the win, the
mechanism is implementable-now)

The title ships its static world BVHs **pre-built in the console GPU's native
node format** (64-byte box16, 128-byte box32, triangle and instance nodes),
packed ("dehydrated"), unpacked on the GPU by the title's own rehydration
compute shaders (~3,000 structures at the opening); dynamic ones are rebuilt
every frame by 52 spilled compute programs in `XboxBvhBuilder.dll`
(`docs/fork-ray-tracing.md:44-117`).

What exists today:
- `DARNER_HW_RT=1` replaces `XboxBvhBuilder.dll` wholesale (`xboxbvh.rs`, 12
  exports) and forwards every builder call to host **DXR 1.1** (`hwrt.rs`
  prebuild :4377, build :4585, batched :4550, rehydrates :4607/:4624). The
  host does NOT parse the packed node data — the rehydrate descriptors carry
  full `D3D12_RAYTRACING_GEOMETRY_DESC` buffers, so the host **re-sources**
  (rebuilds) the BLAS natively (`PREFER_FAST_TRACE`, hwrt.rs:4647-4660).
- Patch 0009 (`drawlist.rs`) and 0010 (`bvhcage.rs`) are **CPU oracles** only —
  the two-stage prefix scan (culling/LOD) and the tetra-cage deform are not
  connected to DXR or to the co-processor. `CoprocKind::BvhBuild` exists but
  has no kernel and no production submit site (the CUDA worker rejects it).

What "recomputing the precompiled BVHs" therefore means, concretely:
1. **Cage deform on the co-processor** (implementable-now): port
   `bvhcage.rs::bake_rest_to_deformed` to a CUDA kernel (exact 3×4 affine,
   `mini_blas_key` dedup so shared rest poses build once), submit as
   `CoprocKind::BvhBuild`, consume into `hwrt.rs` instance updates. The
   bit-identity oracle already exists in Rust. This replaces per-frame BLAS
   rebuilds of animated geometry ("hundreds of ms → a few dozen floats per
   object").
2. **Static prebuilt data**: NOT a recompute problem — HWRT already re-sources
   them from geometry descriptors. The gap is the **rehydration shaders**
   (they run translated on the host GPU today); if a title run shows them
   hot, they are ordinary compute and could be profiled against a CUDA port,
   but that is measure-first, not implement-first.
3. **drawlist scan on the co-processor** (implementable-now): the prefix scan
   is integer work, ideal for the secondary GPU; the CPU oracle defines the
   bit-identity contract.

Probes required (title run): which meshes rebuild per frame (water/vegetation/
skin), whether their rest topologies share `mini_blas_key`s, and the actual
cost of the 52-program builder path (`DARNER_HW_RT_WHY`,
`docs/fork-ray-tracing.md:148-189` defect list).

## 4. The 30 fps lock — uncapped FPS (implementable-now, refinements
need-title-probes)

The lock is three layers; the current work covers most of it:
- **Title patches** (`frame_rate.rs`): three BLAKE3-pinned sites — the two
  settings loads (feed `frame_us`), and the sim-rate site without which the
  game runs at 2× speed at 60 fps. The title's own limiter and script rate
  follow automatically.
- **Host clock** (`frame.rs`): the whole console pacing API
  (`SetFrameIntervalX`/`ScheduleFrameEventX`/`WaitFrameEventX`) is emulated on
  an absolute tick clock; the launcher resolves the coupled interval
  (`run.rs:851-892`) with `DARNER_TITLE_FPS=off` as the uncapped path.
- **Present**: sync interval 0 with `ALLOW_TEARING` — the host never blocks on
  vsync.

Remaining for a complete uncapped implementation (each is a probe, not a
rewrite):
1. the per-frame **amount scaler** at +0x234490 (1.0 below 60, 0.7 at 40, 0.5
   from 60) — game-feel compensation, unpatched;
2. the **seven title timers** are observed (`DARNER_TIMER_LOG`) but not
   rewritten;
3. `ScheduleFrameEventX` **event offsets are discarded** — if the title paces
   by offsets, the tick must close the loop on `presented()` (the feedback
   primitive exists, `frame.rs:316`);
4. the frame clock is read-once — no adaptive/vsync-aligned mode.

## 5. Native 720p/1080p (native-1440/native-4K: implementable-now; true native
1080/720: impossible as an output)

- **Native 1440 exists** (`native_1440p.rs`: scene == output, hash-gated
  patches). **Native 4K scene exists** (`prepare_native_scene`, temporal scale
  1.0, `DARNER_NATIVE_4K=1`) but nothing in `play.rs` sets it — it is only
  reachable via `--set`/darner.toml.
- The launcher's `1080to1440` is an **upscale** (1080 scene → 1440 output), and
  `--compact` keeps the stock 720p-into-1080p. **True native 1080/720 outputs
  do not exist**: the title halts below 1440 lines (`int3` at +0x247AF2D,
  native_1440p.rs:69-76).
- To implement: add `ScalingMode::Native(u16)` in the launcher, emit
  `--res 1440` (+ `DARNER_NATIVE_4K=1` for the 4K-scene variant), and surface
  the choice in the wizard. Heap budget for the 4K scene is already flagged
  (`heap_budget.rs:3-11`).

## 6. Indirect rendering & the render-pipeline decoupling

- The stationary transport (rings, block pools, chains, bit-identity oracles)
  is the decoupling substrate and is proven by four production paths (fold,
  BCPack, detile, mipgen).
- `drawlist.rs` is the indirect-draw **oracle**; wiring it to the co-processor
  (integer scan) then feeding the host's `ExecuteIndirect` argument buffers is
  the implementable-now step toward GPU-driven culling.
- The full "async render / world-processing decoupling" remains
  **needs-probe-on-title**: the title runs its own loop; the runtime owns
  command capture/translation (`DARNER_THIN`) and submission ordering
  (`queue::behind`), which are the seams a GPU-driven path would extend — but
  any deeper split (physics/ECS off the title thread) requires title-side
  evidence of where the frame time actually goes.

## 7. BCPack (complete, verified)

End-to-end and consistent: DStorage request → CPU read → zlib → accelerator
submit (8 stationary slots) → CUDA opcode 10 with the in-tree tables
(`CUDA_TABLES_SIZE` 88696 matches the static asserts) → status readback → D2H
into the stationary chain → completion worker → CPU fallback on any failure →
slot release. 1,076 synthetic goldens across BC1-BC7 plus a truncated-lane case
are declared. **The remaining BCPack work is not decode — it is the CPU round
trip** (see §9).

## 8. OptiX / PhysX (research, no code exists)

- OptiX: mentioned as the intended BVH accelerator in `precompile_pipeline` but
  `optix_available` is hardcoded `false` and no OptiX code exists. The
  competition/baseline is the existing **DXR 1.1** path (which is hardware and
  already replaces the 52-program builder). An OptiX BVH rebuild only makes
  sense if a title probe shows the DXR rebuild path itself is the bottleneck —
  otherwise it adds a second acceleration-stack dependency for no measured win.
- PhysX: **zero references** in the repo or the vendored tree. Anything here is
  green-field and gated on title evidence of a PhysX-bearing workload.

## 9. NVENC/HEVC + DirectStorage ("blink" GPU-accelerated path) — research,
with one implementable-now seam

- Today **no asset class bypasses the CPU end-to-end**: BCPack decodes on GPU
  but pays H2D→D2H through the stationary slab; zlib is CPU-only; every
  destination write is CPU memory; the native DStorage bridge is file→CPU
  memory only.
- The real GPU→GPU seam is already visible: `complete_bcpack_request`
  (dstorage.rs:1841-1853) copies the CUDA result back to CPU and then
  `into_destination` (3380-3428) writes CPU memory into GPU-visible pages.
  With UVA (`cuda_uma::uva_interop_eligible`, already probed) the CUDA result
  could be written **directly into the destination pages** (cuMemHostRegister
  / external-memory interop), deleting two CPU copies. That is the
  implementable-now step and the honest first milestone of the "blink-style"
  path.
- NVDEC/HEVC for Bink assets: the runtime today only *skips* Bink
  (`DARNER_SKIP_BINK`) — the title's own DLL decodes. Re-implementing decode
  with NVDEC means an HLE replacement of the Bink surface path (net-new, and
  the win depends on whether video decode is even hot in the title's frame).
  Research, measure-first.

## 10. Acceptance criteria & the test pyramid (what each change must pass)

1. **Build-time**: `make doctor` green on the toolchain matrix; fatbin lists
   the SASS cubins for the shipped GPUs + a PTX section for forward-compat.
2. **Unit/contract**: workspace tests (norma fold homomorphism, ring
   back-pressure, keychain lane parse, embedded-patch count).
3. **Device parity (smoke)**: the CUDA-gated tests on the real co-processor
   (`the_cuda_*_matches_the_cpu_reference`) — bit-identity oracles for every
   offloaded kind.
4. **Patch-chain**: `make extract && make patch-gen` then a fresh
   `darner-patched-build` applies the whole stack with the default strip level;
   any drift fails the build loudly (never silently skipped).
5. **E2E (manual, the user's gate)**: wizard onboarding with the toolset/pipeline
   card, native-resolution switch, uncapped-FPS run with `DARNER_TIMER_LOG`,
   HWRT run with `DARNER_HW_RT_WHY`, co-processor counters in the logs.

## 11. Sequenced backlog

| # | Item | Verdict | Depends on |
|---|------|---------|-----------|
| 1 | Cage deform CUDA kernel (`BvhBuild`) | implementable-now | probe: which meshes rebuild/frame |
| 2 | drawlist scan on the co-processor | implementable-now | none |
| 3 | UVA zero-copy BCPack destination write | implementable-now | none (UVA probed) |
| 4 | `ScalingMode::Native` + `DARNER_NATIVE_4K` wiring | implementable-now | none |
| 5 | Amount-scaler + timer rewrite (uncapped FPS) | needs-probe-on-title | title run |
| 6 | Event-offset clock closed loop | needs-probe-on-title | title run |
| 7 | GPU zlib in the DStorage chain | implementable-now (nvcomp-class) | none |
| 8 | OptiX BVH rebuild | research | probe: DXR rebuild cost |
| 9 | NVDEC/HEVC Bink replacement | research | probe: video cost |
| 10 | Full render-thread split | research | probes: frame-time attribution |
