# RUNTIME STATE — the single source of truth for the merge in progress
# (2026-12-04). If anything is interrupted, THIS document + git history in
# runtime\darner is everything needed to resume.

## 1. The decision (final)

The runtime source lives in a **git subrepo**: `runtime\darner`.
- Branch `main` = the pristine vendored blob extraction (base commit records
  the blob's SHA256; runtime-init re-extracts and rebases when the blob
  changes).
- Branch `fitlixo` (checked out) = base + the FitLixo patch stack, hand-merged.
  THIS IS THE DEV TREE. All runtime work happens here.
- The blob (`assets\darner_source.flx`) is OURS: once the fitlixo branch is
  complete and verified, it gets REBAKED (zip + seal) so the patch stack
  RETIRES — CI extracts a blob that already contains everything and builds.
  Patches become historical documents only (git history keeps them).
- `target\` is transient only: builds run from `git worktree add` of fitlixo.
- Legacy dirs (verify10, clean_0012*, gateB, t7, darner-patched-build,
  p61-shadow, blob-base, runtime-current) are DELETED. Do not resurrect them.

## 2. Where the merge stands RIGHT NOW

- runtime\darner: branch fitlixo, HEAD = 5909fb0 "blob base 7dcd4294...".
  NO patch applied yet (the earlier partial attempts were reset with
  `git reset --hard 5909fb0; git clean -fd`).
- target\runtime\extracted\ holds the **15 pure-add files** extracted from the
  patch stack (full contents): fitlixo_ipc.rs, gpu_pipeline.rs (0005 version),
  fitlixo.rs, texrepack.rs (0007 version), faultring.rs, drawlist.rs,
  bvhcage.rs, scanindex.rs, native_inventory.rs, eib_kernels.cu, cuda_worker.rs,
  prefetch.rs, placement.rs, station.rs, engram.rs.
  NOTE: gpu_pipeline.rs/texrepack.rs/fitlixo_ipc.rs have LATER versions in the
  stack (0013 rewrites gpu_pipeline + texrepack; 0004 modifies fitlixo_ipc) —
  the in-order patch application handles that naturally.
- The old patch application (before the reset) proved:
  - 0007-0010 apply CLEAN against the base even at -p1.
  - 0011/0012 reject only in apps\darner\src\main.rs (1 hunk: prepare_host()
    before translate::precompile — ALREADY MERGED BY HAND once; redo after
    reset) and apps\darner\src\translate.rs (2 hunks: the scan-index/fast-path
    + watchdog restructure; the intent is fully documented in
    target\runtime\rejects\0011-...\translate.rs.rej and
    0012-...\translate.rs.rej — those saved copies survive).
  - 0013/0014 rejects concentrate in the MODIFIED files (main.rs,
    translate.rs, run.rs, gpu_pipeline.rs, build.rs); all pure-add files
    applied cleanly.

## 3. The merge procedure (execute top to bottom, no builds between)

For each patch in lexical order, strip level first (-p1 for all except 0014
which is -p2), ALWAYS with --ignore-whitespace --reject:
  0001-preload-streaming-progress, 0002-persistent-shader-cache,
  0003-structured-ipc-hook, 0004-retro-norma-precompile,
  0005-dual-gpu-pipeline, 0006-config-as-data, 0007-texture-repack,
  0008-fault-ring, 0009-indirect-draw-list, 0010-bvh-tetra-cages,
  0011-scan-index-watchdog, 0012-native-inventory,
  0013-stationary-crates, 0013-stationary-apps, 0014-p61-norm.
- Move .rej files to target\runtime\rejects\<patchname>\ immediately (a later
  patch's .rej overwrites same-path .rej).
- Merge every reject (intent-preserving) BEFORE the next patch when they touch
  the same file; otherwise batching merges at the end is fine.
- Commit after each patch: git add -A; git commit -q -m "fitlixo: <name>".
- ONE `cargo check -p darner` after 0006, after 0013-apps, and after 0014.
- ONE full test pass at the very end: cargo test -p darner-gpu --lib frame::;
  cargo test -p darner --lib cuda_worker; cargo test -p darner-shader --lib;
  cargo test -p darner-core.

## 4. The base vs the patches (the drift facts, measured)

- The base (blob) is a NEWER upstream VIctory: translate.rs `precompile` was
  refactored upstream — `progress_line(n, at, secs)` helper with
  `is_multiple_of(1000)`, and NO norma/IPC/preload_scan code. The per-container
  closure computes `let hash = blake3::hash(&bytes);` — the norma chunk
  (`u64::from_le_bytes(hash.as_bytes()[..8])`) hooks right there.
- The blob has NO gpu_pipeline.rs, NO fitlixo_ipc.rs, NO station.rs, NO
  engram.rs (verified: files absent).
- 0001-0006 fail --check against the bare base even at the right strip level:
  CONTEXT DRIFT, not already-applied. The probe that suggested "already
  applied" was wrong (it lacked --ignore-whitespace and was run out of order).
- 0007-0010 apply clean (-p1).
- Patch intents (cheat sheet): see the merge task spec reproduced in section 6.

## 5. Critical integration points (the drift-prone seams)

- translate.rs precompile (refactored upstream): 0001 (preload progress),
  0003 (IPC events), 0004 (norma chunks: `let chunk_bytes = hash.as_bytes()[..8]`
  in the per-container Ok(_) arm; the norma write after the loop), 0011 (scan
  index + watchdog), 0012 (native inventory), 0013 (submit_fold_chunks),
  0014 (engram::fold_p61 + submit_p61_fold). ALL of these re-home into the new
  precompile shape.
- main.rs: mod declarations (fitlixo_ipc, gpu_pipeline, cuda_worker,
  scanindex, native_inventory, engram, prefetch) + the preload path
  (prepare_host + precompile + gpu_pipeline::initialize +
  cuda_worker::spawn_worker).
- run.rs: the [fitlixo] config bridge + coprocessor init + texrepack/faultring
  spawns.
- darner-core config.rs: the [fitlixo] config block (0006).
- d3d12x.rs: shader cache identity (0002) + precompile entry (0001).
- The launcher side (separate workspace, ALREADY compiles green): NormAccelerator
  port, EngramBatch/P61Fold kinds, CudaFingerprintBatcher, AOT fatbin build.rs
  (sm_61+sm_75+PTX via CUDA 12.6+vcvars), env lanes (KeyChainManifest.channel,
  local_bundle_channel, FITLIXO_ENV cfgs), precompile_pipeline surfacing.
  PENDING there: ScalingMode::Native (launcher) + DARNER_NATIVE_4K emission.

## 6. Patch intent cheat sheet (compressed)

0001 IPC preload progress; 0002 shader-cache identity; 0003 fitlixo_ipc.rs
(TelemetryServer + typed events); 0004 norma (wrapping-u64 fold of blake3[0..8]
chunks -> norma.bin + retro_norma event); 0005 gpu_pipeline.rs v1 (CoprocKind,
submit, CoprocPlan::from_config); 0006 darner-core fitlixo.rs ([fitlixo] bridge,
env materialization); 0007 texrepack.rs v1 + run.rs spawn; 0008 faultring.rs +
xmem fault notes; 0009 drawlist.rs; 0010 bvhcage.rs; 0011 scanindex.rs +
precompile restructure + watchdog; 0012 native_inventory.rs + decode/store;
0013-crates station.rs (Ring/Mailbox/BlockPool) + placement.rs + texrepack
rewrite + bcpack CUDA tables + dstorage accelerator; 0013-apps cuda_worker.rs +
gpu_pipeline.rs rewrite (PipeState/Chain/submit_background/submit_fold_chunks)
+ eib_kernels.cu (opcodes 1/8/9/10) + prefetch rewrite + build.rs compile_eib_ptx
+ main.rs init/spawn + translate submit_fold_chunks; 0014 engram.rs +
CoprocKind::P61Fold + opcode 12 + cuda_worker dispatch + translate P61 norma.

## 7. After the merge (the fixed sequence)

1. cargo check -p darner; the four test commands above; fix anything.
2. make patch-gen (export main..fitlixo as the 0013 pair; byte-stable;
   self-check: fresh base + patch == fitlixo tree).
3. REBAKE the blob: zip runtime\darner (fitlixo tree) ->
   --seal-blob -> assets\darner_source.flx (+ wrap-blob-layer). The patch
   stack then RETIRES (keep the files as history or delete; EMBEDDED_PATCHES
   goes empty and the contract test with it; provision_source_and_patches
   becomes extract-only).
4. Launcher ScalingMode::Native + DARNER_NATIVE_4K emission (runtime knob
   already exists at run.rs 573-580 via the [fitlixo.extra] bridge — the
   launcher only needs to emit the key).
5. The feature agents (frame event-offset honoring + data-driven title patch
   sites; BvhBuild cage-deform kernel + drawlist scan kernel + ZlibInflate)
   run on the clean tree AFTER the merge lands.
6. make release ENV=dev; smokes; hand to the user.

## 8. OptiX/PhysX verdicts (probe-backed, docs\PLATFORM_ROADMAP.md holds the
full version)

- OptiX: the blocker is the FORMAT WALL (OptiX builds are not DXR-consumable;
  no conversion API exists). Dead unless DARNER_BENCH_CSV proves BLAS batches
  dominate the render queue (STATS[12], BUDGET[6-8] — the probes exist).
- PhysX: zero surface in-tree (no imports, no module); console PhysX GPU work
  already flows through the d3d12x translation. The deciding probe is
  `darner census --list-missing` on the title package.
- BCPack UVA zero-copy: the one concrete seam (kernel_writing bracket +
  pages_written + 64 KiB section import eligibility already classified) —
  cuImportExternalMemory plumbing in into_destination/into_pages only.
