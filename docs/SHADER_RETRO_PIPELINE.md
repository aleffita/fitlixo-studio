# The Shader Retro-Compilation Pipeline (2026-12-03)

## The norma: the O(1) boot lock for the shader content

`patches/0004-fitlixo-retro-norma-precompile.patch`: the precompile
pass computes the norma (the fold of ALL container fingerprints) and
writes it to `pipelines/norma.bin`. The next boot checks the norma in
O(1) instead of scanning 77k pipelines. The norma is the Pedersen
homomorphism: `fold(A++B) = fold(A) + fold(B)` — the incremental
precompile extends WITHOUT refolding.

## The dual-GPU pipeline: `patches/0005-fitlixo-dual-gpu-pipeline.patch`

`gpu_pipeline.rs` in the vendored Darner: the pipeline plan from the
detected hardware, the task router (the BCPack round-robin, the fold
→ the pre-process GPU, the video → the primary's NVDEC, the audio →
the pre-process GPU), and the progress atomics for the IPC events.

## The bit-identity contract

The norma verify IS the bit-identity check: the accelerated path
(the CUDA fold) produces the SAME norma as the compiler path (the
DXIL-compiled output's fingerprints folded) — the same chunks, the
same fold → the bit-identical result. The `verify_bit_identity` in
`retro_compile.rs` is the check.

## The wizard integration (Step 5)

`precompile_pipeline.rs` (fitlixo-core): the HardwareCaps detection
(the CUDA toolkit, the OptiX SDK, the NVENC, the AV1, the BCPack),
the PipelinePlan (the primary = the game, the secondary = the entire
pre-process, the integrated = the extra compute), the ToolsetStatus
(the missing list for the full pipeline), and the BCPack/media plans.
