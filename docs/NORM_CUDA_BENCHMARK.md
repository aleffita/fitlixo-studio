# Norm-Covariant Compiler and CUDA Benchmark

**Status:** exploratory measurements, 2026-12-04. This report does not claim game-shader parity or a complete symbolic-regression compiler. No project source or patch was changed to produce these measurements.

## Executive result

The exact P61 norm fold in `fitlixo-core` is highly parallelizable. A scratch CUDA implementation produced the same scalar as the Rust implementation for every tested input. On the RTX 2060, the end-to-end fold of 26,000 precomputed fingerprints fell from 0.706 ms to 0.114 ms. Hashing and folding 26,000 synthetic 4 KiB payloads fell from 333.267 ms to 20.501 ms, including host-to-device and device-to-host copies.

This establishes a useful CUDA acceleration for fingerprinting/reduction. It does not establish that the norm generates shader code, that a symbolic-regression compiler has been synthesized, or that a D3D12 shader can run without an accepted shader representation. The promising compiler hypothesis is broader: use CUDA offline to search/evaluate a closed transformation family and emit an AOT compiler artifact. That synthesis step has not yet been implemented or benchmarked.

## Keep three meanings separate

1. **Mathematical norm/state.** Family 002 proves finite algebraic identities for the complexified Ozdemir algebra, including norm multiplicativity and determinant identities. Family 008 defines a discrete state morphism and proves selected invariants under its hypotheses. The cited transcript's fuller norm-covariant state includes an interpreter law `L_h`, but the inspected `UnifiedState` does not contain a shader grammar or compiler artifact.
2. **FitLixo `ShaderNorma`.** `retro_compile.rs` computes a 61-bit P61 fold from supplied `u64` fingerprints. `chunk_from_container` can produce a fingerprint, but the core `retro_compile` function receives fingerprints rather than shader semantics. The `norma_scalar` is a corpus fingerprint, not shader bytecode.
3. **Compiler/runtime artifact.** The Darner shader emitter constructs DXIL. The aggregate norm cannot reconstruct an individual shader or prove that a transformed shader has the same behavior.

The formal `N_{4,4}` is indefinite and is preserved by a norm-one rotor in `SelfExpansionFunctor.lean`. Preservation is an invariant, not a decreasing compiler-error measure. In the unified morphism, capacity increases and the RG matrix is squared; the corresponding gap amplifies under the theorem's assumptions. A compiler-convergence claim needs a separate well-founded ranking over shader IR plus a semantic-preservation relation.

## Exact CUDA norm benchmark

The CPU harness used copies of the current `math_accel.rs` and `retro_compile.rs` source files in a scratch crate under `D:\convergence-probes`; the fold and fingerprint functions themselves were unmodified. The CUDA implementation computed each per-item contribution in parallel and combined contributions with a tree reduction modulo `2^61 - 1`. It used the same `EngramFingerprint`, bases, field multiplication, and fold order semantics. Every result matched the Rust scalar bit-for-bit.

The fingerprint-only inputs were deterministic synthetic `u64` values masked to P61. The raw-container case used 26,000 deterministic synthetic payloads of 4,096 bytes each, hashed with the existing `chunk_from_container(domain=1, payload, len)` function, then passed through `fold_shaders`. No game or proprietary shader payload was used.

| Workload | CPU Rust median (ms) | RTX 2060 kernel (ms) | RTX 2060 H2D + kernel + D2H (ms) | RTX end-to-end gain | GTX 1050 Ti kernel (ms) | GTX 1050 Ti H2D + kernel + D2H (ms) | GTX end-to-end gain |
|---|---:|---:|---:|---:|---:|---:|---:|
| 26,000 fingerprints, 208 KB | 0.7055 | 0.016224 | 0.113600 | 6.21x | 0.037888 | 0.338400 | 2.08x |
| 262,144 fingerprints, 2 MB | 7.1259 | 0.041696 | 0.391000 | 18.22x | 0.201728 | 2.910400 | 2.45x |
| 1,000,000 fingerprints, 8 MB | 27.1988 | 0.093664 | 0.972400 | 27.97x | 0.552960 | 10.457600 | 2.60x |
| 4,000,000 fingerprints, 32 MB | 109.3511 | 0.340576 | 4.070500 | 26.86x | 2.114560 | 41.125600 | 2.66x |
| 26,000 x 4 KiB raw payloads, 106.5 MB | 333.2667 | 9.727936 | 20.500500 | 16.26x | 62.804993 | 192.382400 | 1.73x |

Kernel-only speedup ranges from 43.5x to 321.1x on the RTX 2060 and 5.3x to 51.7x on the GTX 1050 Ti. The end-to-end measurements include data copies, but exclude device/context initialization and disk I/O. GPU timings are medians of repeated CUDA-event or wall-clock measurements; CPU timings are release-build medians. The 4-million-item input is a scaling case: at 32 MB it exceeds the current 16 MiB co-processor work slot and would need to be split into multiple jobs. The fold's additive homomorphism permits exact partial reductions.

The CUDA executables were built as SASS-only cubins (`sm_75` and `sm_61`). `cuobjdump` reported no embedded PTX, and both binaries passed with `CUDA_CACHE_DISABLE=1`. This proves that this fixed CUDA kernel can run without PTX JIT after AOT compilation. It says nothing about D3D12 shader execution.

## Async execution mesh context

The GLEAM reference is [Adaptive Network-Efficient CUDA API Remoting for Cross-Device GPU Sharing over LANs](https://arxiv.org/abs/2607.23115). It is a GPU-resource mesh using CUDA API remoting over a LAN, not a geometric mesh-shader technique and not a two-GPU-only design. Its reusable ideas are classifying which calls can be asynchronous, simulating trivial client state, batching/prefetching handle-producing calls, scheduling against both network and GPU contention, and bounding in-flight state. Its AI/LAN throughput figures are not rendering benchmarks and are not transferred here.

Darner has a related but different asynchronous boundary already. In the inspected `target/build-work/gateB/crates/darner-gpu/src/list/thin.rs`, `DARNER_THIN` captures title command-list calls and translates them on worker threads while the title continues recording. The submission lane preserves command ordering and fence dependencies; `DARNER_THIN_BAKE` keeps a sensitive bake sequence ordered. These are command-recording/translation stages, not a render-world or physics/ECS thread. The title executes its own native game loop; the inspected Darner Rust source does not own a general entity/physics scheduler.

A separate `Thread.Sleep` producer/renderer/GPU model tested queue and latency policy over 100 frames per case. It is a scheduling model, not a game or hardware benchmark:

| Scenario | Synchronous completions/s | Async latest-wins completions/s | Replaced snapshots | p95 input-to-completion, sync -> async |
|---|---:|---:|---:|---:|
| Balanced | 32.04 | 63.05 | 0% | 47.42 -> 47.39 ms |
| Simulation-bound | 21.46 | 32.06 | 0% | 63.20 -> 63.09 ms |
| Render-CPU-bound | 21.34 | 31.62 | 49% | 63.58 -> 77.43 ms |
| GPU-bound | 31.82 | 31.73 | 48% | 78.46 -> 109.56 ms |

The model demonstrates why a latest-wins snapshot queue is not enough: rendered and GPU-in-flight work also needs a frame-latency budget. It does not justify dropping command-list operations, which must remain ordered and lossless. Its script/results are in `D:\Temp\fitlixo-async-render-probe-e26da5edff1f40deba617b89f5640722`.

The original D3D12 replay fixture used `ResourceDescriptorHeap[pick]` and direct heap indexing, which require SM 6.6. Merely changing the target profile to SM 6.5 failed. In a scratch copy, replacing direct indexing with a descriptor table plus `NonUniformResourceIndex`, binding that table, and compiling `ms_6_5`/`ps_6_5` produced a working PSO and a passing one-mesh-draw record/replay comparison on the selected adapter. This validates that fixture adaptation; it does not validate every translated title shader or the asynchronous renderer.

## The existing EIB fold is a different operation

The current EIB `FoldHash` kernel in `cuda/eib_kernels.cu` performs a single-thread wrapping-u64 recurrence:

```text
acc = (acc + value) * 0x9e3779b97f4a7c15  (mod 2^64)
```

The P61 `fold_shaders` operation instead fingerprints each `u64` with `EngramFingerprint`, multiplies in the field `2^61 - 1`, and adds the per-item contributions. The scratch benchmark reproduced the EIB kernel body as a control; its output did not equal the P61 norm for any tested fingerprint input. Its RTX 2060 single-thread kernel medians were 1.470 ms at 26,000 items and 243.408 ms at 4,000,000 items. These are not equivalent algorithms, so they must not be compared as if one were a slower implementation of the other.

The distinction also appears in the current local 0013 patch draft: `translate.rs` submits its completed wrapping-u64 fold to the stationary worker for a background scalar parity check. That is not the P61 `retro_compile::fold_shaders` operation and is not shader-output parity. The launcher `verify_bit_identity` currently compares two `u64` norm values; it does not compare translated shader bytes, pipeline state, or rendered images.

## What the mathematical closure contributes

The useful connection is not “the scalar norm is the compiler.” It is that an explicitly closed transformation algebra can provide a finite candidate space and invariants for a compiler synthesizer:

1. Define the shader source domain precisely: decoded GFX10 instruction/IR, resource bindings, wave semantics, stage signatures, and supported host features.
2. Define a closed set of rewrite/lowering operators and a state that includes the interpreter/compiler law being synthesized (`L_h` in the norm-covariant formulation).
3. Use CUDA to enumerate or score independent candidates in batches, construct lookup/rule tables, and parallelize exact fingerprint/reduction work.
4. Accept a generated rule only if a well-founded rank decreases or a finite search terminates, and a separate translation validator proves or differentially tests bit-level shader semantics.
5. Emit the accepted compiler/rule artifact AOT. The runtime can then use the generated translator asynchronously, without spawning `dxc.exe`.

The `N_{4,4}` preservation theorem can be an invariant on this process if a formal encoding of shader states and rewrites is supplied. It is not, by itself, a ranking that proves compiler convergence. The current Lean `UnifiedState` and `NormRecompilation.lean` do not define the map from shader IR to the norm state or a rule that emits a shader compiler. The Riemann repository's `probe_01` is a finite arithmetic probe: its shell recurrence explicitly chooses factors 1.045 and 0.75 and a clamp. The stored `probe_receipts.json` contains no timing data, and the probes are not measurements of shader compilation or CUDA throughput.

## DXC, DXIL, and the current host

In the inspected Darner `gateB` snapshot, the runtime shader emitter writes LLVM bitcode in a DXIL container itself; `dxc.exe` use found in the emitter tree is in test/dumpbin and differential-test helpers. Thus eliminating the external DXC process is already distinct from eliminating DXIL. The D3D12 host still requires DXIL and the current emitter/host path requires SM 6.6 and directly indexed descriptor heaps (`ResourceDescriptorHeap[]`/`SamplerDescriptorHeap[]`). The host rejects a device that reports less than SM 6.6.

A separate scratch replay adapted one simple mesh-shader fixture from direct heap indexing to a descriptor table and `ms_6_5`/`ps_6_5`; that fixture created a PSO, executed one mesh draw, and recorded/replayed an identical image. This proves that this fixture can be lowered to SM 6.5, not that the whole Darner translator can. Supporting SM 6.5 in Darner requires lowering the binding model and validating all used shader operations. Removing DXIL from the current D3D12 host requires a different shader backend or a replacement renderer, not only a CUDA norm kernel.

## Toolchain and runtime wiring

- The custom RTX 2060 cubin used CUDA 13.3, `sm_75`, and contained no PTX.
- The custom GTX 1050 Ti cubin used CUDA 12.6 with the installed MSVC 14.29 host toolset, `sm_61`, and contained no PTX. The default MSVC 14.51 selection failed CUDA 12.6's host-compiler checks; pinning 14.29 was required.
- The local CUDA 13.3 `nvcc` does not list `compute_61`; the `build.rs` command `nvcc --ptx -O3 --std=c++14 -arch=compute_61` failed with `Unsupported gpu architecture 'compute_61'`.
- The current `build.rs` emits PTX for `compute_61`; the CUDA driver JIT-compiles PTX on module load. A no-JIT deployment should ship architecture-matched cubins/fatbins (or use an explicit supported PTX policy), and should pin a compatible host compiler/toolkit. The SASS-only scratch binaries demonstrate the former for one architecture each.
- The launcher co-processor worker is separate from Darner's shader translator. In the tracked launcher sources searched for this report, the worker API exists but no production caller submits the P61 `FoldHash`. The current local 0013 runtime patch draft submits a different wrapping-u64 fold as a parity check. Neither path currently uses the measured custom P61 CUDA kernel.

## Related probes and scope

- The four CPU/CUDA norm cases and one raw-container case are in `D:\convergence-probes\fitlixo-norm-cuda-20261204\cpu-bench.csv` and `gpu-bench-sm75-sass.csv` / `gpu-bench-sm61.csv`. The source, copied Rust modules, inputs, expected scalars, binaries, and toolchain outputs are in the same scratch directory.
- The earlier synthetic producer/render/GPU `Thread.Sleep` model is at `D:\Temp\fitlixo-async-render-probe-e26da5edff1f40deba617b89f5640722`; it shows scheduling tradeoffs only, not Darner frame performance.
- Darner's `thin::` recording tests (10), `queue::behind::tests` (9), and `frame::tests` (4) passed in the generated `gateB` snapshot. The SM 6.5 replay compatibility fixture also passed. These checks do not measure symbolic-regression synthesis or game output.
- The Darner source references are from the generated, ignored `target/build-work/gateB` snapshot, not a verified rebuild of the encrypted release source. The current worktree also contains parallel 0013 changes; this report does not modify them.
- No game/title corpus, real shader payloads, full symbolic-regression search, or end-to-end precompile was benchmarked. The next required dataset is the actual extracted container/fingerprint corpus plus a correctness oracle for generated compiler rules.

## Launcher integration (2026-12-04)

The launcher vault scanner (`crates/fitlixo-core/src/services/shader_recompiler.rs`) now hashes file samples through a port, `ports::NormAccelerator`, and folds the per-file P61 chunks into the vault norma. When the co-processor is online, `CudaFingerprintBatcher` (in `crates/fitlixo-studio/src/coproc_cuda.rs`) drives its ring; otherwise each sample is hashed with `EngramFingerprint::compute` and the norma with `fold_shaders`. Both paths produce the same `(h1, h2)` pairs and the same scalar.

The CUDA side (`crates/fitlixo-studio/cuda/eib_kernels.cu`) adds three entry points next to the existing megakernel: `fitlixo_engram_batch_v1` (one thread per file sample), and the P61 fold's `fitlixo_p61_partials_v1` + `fitlixo_p61_finish_v1` (per-CTA partials, then a single-CTA reduction). The P61 fold bases come from `retro_compile::fold_bases()` on the host, so the label constants live in one place. The new `CoprocKind::{EngramBatch, P61Fold}` are dispatched by `CudaBackend::run_cuda`.

`crates/fitlixo-studio/build.rs` now prefers an AOT fatbin (`sm_61` + `sm_75`) so the module runs on the 1050 Ti and the 2060 with no PTX and no driver JIT; it needs the CUDA 12.x toolkit and its supported MSVC host compiler (14.29 here). When that is missing it falls back to a `sm_75` fatbin, then to PTX (`compute_61`/`compute_75`), then to a disabled co-processor. A missing or broken toolchain never fails the build.

The vault norma is written to `<data_dir>/vault/engram_norma.bin` (profile hash, chunk count, scalar) and reported in the launcher log; `ShaderRecompileReport` carries `norma_scalar`, `norma_containers`, and `norma_accelerated`.

## Runtime integration (patch 0014)

`patches/0014-fitlixo-p61-norm.patch` carries the same operation into the vendored Darner runtime, applied on top of 0013 with `-p2` (the local and CI release scripts already apply `0013-` that way; both now apply `0014-` too). It adds:

- `apps/darner/src/engram.rs`: the Engram fingerprint and P61 fold (the CPU reference), with the fold bases from the same fixed labels as `fitlixo-core`.
- `apps/darner/src/gpu_pipeline.rs`: `CoprocKind::P61Fold`, `submit_p61_fold`, and P61 verified/mismatch/fallback counters.
- `apps/darner/cuda/eib_kernels.cu`: opcode `12` (`fold_p61_chunks`), a single-CTA serial fold that reads the two bases from the source prefix (like the existing wrapping fold, a parity check off the hot path).
- `apps/darner/src/cuda_worker.rs`: the opcode dispatch, the CPU fallback (`cpu_reference_into`), and the P61 result reporting.
- `apps/darner/src/translate.rs`: the runtime norma is now the P61 Engram fold, submitted for background parity.

The patch's folding must match `fitlixo-core::retro_compile::fold_shaders`; the launcher-side tests pin that, and the runtime CPU fallback in `engram.rs` is the same arithmetic. The runtime norma is a runtime-internal artifact; it is not the same corpus as the launcher vault norma (the runtime folds container BLAKE3 chunks, the launcher folds file samples), but the fold and bases are identical.

## What was not implemented

The game AI has no entry point in the reachable source: the title runs its own native loop and the runtime exposes only narrow input/camera hooks, so offloading it needs a clean-room interface that does not exist here. The async render pipeline and the GLEAM-style remote-GPU mesh are architectural changes without a contract or dataset in the tree, and the symbolic-regression compiler has no algorithm or oracle. None of those were fabricated.


