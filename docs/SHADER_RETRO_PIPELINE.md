# The Shader Retro-Compilation Pipeline (2026-12-03)

## Two different norm artifacts

The code has two distinct folds. They both return `u64`, but they do not use
the same algebra and neither one is executable shader code:

- `patches/0004-fitlixo-retro-norma-precompile.patch` takes the first eight
  bytes of each BLAKE3 container hash and applies the runtime's wrapping-u64
  recurrence: `acc = (acc + chunk) * 0x9e3779b97f4a7c15`. The local 0013 runtime
  patch sends this same fold to CUDA for a background CPU/GPU scalar parity
  check; the CPU value remains authoritative.
- `crates/fitlixo-core/src/services/retro_compile.rs::fold_shaders` computes
  `EngramFingerprint` scalars and folds their contributions in the field
  `P61 = 2^61 - 1`. This fold is additive across partitions, so partial folds
  can be combined exactly with field addition.

The wrapping recurrence is order-sensitive and is not the P61 additive fold.
Do not use equality of these two scalars as a shader, DXIL, PSO, or image
bit-identity claim. `verify_norma` refolds its supplied fingerprints in O(n);
it is distinct from any O(1) manifest or file-stamp boot shortcut.

## The dual-GPU pipeline: `patches/0005-fitlixo-dual-gpu-pipeline.patch`

`gpu_pipeline.rs` in the vendored Darner: the pipeline plan from the
detected hardware, the task router (the BCPack round-robin, the fold
→ the pre-process GPU, the video → the primary's NVDEC, the audio →
the pre-process GPU), and the progress atomics for the IPC events.

## Scalar parity is not shader bit identity

`precompile_pipeline.rs::verify_bit_identity` compares two `u64` values. A
passing result proves only that the two supplied scalar calculations agree.
It does not compare per-shader DXIL bytes, pipeline state, GPU execution, or
rendered output. A shader-level identity claim needs a defined per-shader
identity and a translation or execution equivalence check.

The current Darner shader emitter writes DXIL itself; it does not invoke the
external `dxc.exe` process on the production translation path. D3D12 still
consumes DXIL and the inspected host path requires Shader Model 6.6. Removing
DXC invocation and removing the DXIL target are separate engineering goals.

## The wizard integration (Step 5)

`precompile_pipeline.rs` (fitlixo-core): the HardwareCaps detection
(the CUDA toolkit, the OptiX SDK, the NVENC, the AV1, the BCPack),
the PipelinePlan (the primary = the game, the secondary = the entire
pre-process, the integrated = the extra compute), the ToolsetStatus
(the missing list for the full pipeline), and the BCPack/media plans.

## Measured scope

The exact P61 CUDA benchmark, the runtime wrapping-fold distinction, toolchain
compatibility, and the limits of the available symbolic-regression evidence
are documented in [Norm-Covariant Compiler and CUDA Benchmark](NORM_CUDA_BENCHMARK.md).
