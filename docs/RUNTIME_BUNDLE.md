# FitLixo Runtime Bundle - Status (2026-12-04)

This file records the state that is present in the repository and the
`verify10` working tree. It distinguishes implemented code from paths that
are not connected or validated. It is not a claim of end-to-end GPU parity.

## Source and patch chain

The runtime source of truth is the encrypted `assets/darner_source.flx`.
`D:\repos\external\Darner` is not the source. A clean runtime is assembled by
extracting the blob and applying the patch files in lexical order.

| Patch | Contents |
|---|---|
| 0001 | Preload streaming progress |
| 0002 | Persistent shader cache |
| 0003 | Structured IPC telemetry |
| 0004 | Retro-norma and preload short-circuit |
| 0005 | Initial dual-GPU work metadata |
| 0006 | `darner.toml` config-as-data |
| 0007 | Texture repack cache writer |
| 0008 | Fault-note ring |
| 0009 | CPU indirect draw-list oracle |
| 0010 | CPU tetrahedral-cage oracle |
| 0011 | Scan index and progress watchdog |
| 0012 | Native shader metadata inventory |
| 0013-fitlixo-stationary-apps.patch | CUDA worker, fixed workspace, and embedded EIB source build |
| 0013-fitlixo-stationary-crates.patch | Lock-free station primitives, cache index, bounded prefetch scratch, and fault-ring consumer |

The two 0013 files are generated from a fresh 0001-0012 extraction versus
`verify10`. Their
paths include those comparison roots, so the local and CI release scripts
apply 0013 with `git apply -p2`; patches 0001-0012 retain their existing path
strip level. The current `verify10` tree was compared against a clean
extraction with 0001-0012 plus both 0013 patches; the `apps` and `crates`
subtrees match.

## Stationary transport

The implementation in 0013 provides:

- `darner-gpu::station::Ring<T, N>`: bounded MPMC sequence-slot ring. Full and
  empty return immediately; a rejected push can return ownership to the caller.
- `Mailbox<T>`: latest-value mailbox built on the ring, with one publisher and
  race-safe ownership transfer.
- `BlockPool<N>`: a fixed slab and bounded free-index ring. A block index is an
  ownership token; byte access is range-checked and raw asynchronous device
  access is explicitly unsafe at the call site. Runtime capacity may select a
  smaller active block count.
- The launcher core's co-processor queue uses `crossbeam_queue::ArrayQueue`
  for fixed-capacity input/output slots, work, and results. Both byte pools
  are allocated at co-processor startup; submit copies into a free input slot
  and returns `Queued`, `Dropped`, or `Unavailable` without a mutex or
  per-submit allocation. A completed result owns its output slot until the
  consumer drops it.
- The runtime CUDA worker allocates device input/output, BCPack tables,
  workspace and command buffers once. It performs H2D, kernel launch, and D2H
  on its own thread; its only device synchronization is on that worker.
  Failure paths drain the stream before returning host blocks.
- `faultring::try_pop` and `PrefetchScratch` avoid constructing a temporary
  fault `Vec` or per-fault input/output buffers. Scratch is reserved once by
  the prefetch thread.

The CUDA EIB source currently implements four operations: the runtime's
wrapping u64 fold; affine-XOR tiling used by the synthetic kernel check; RGBA8
2x downscale; and a complete BC1-BC7 BCPack decode using the in-tree Rust
decoder/tables as its specification. BCPack's lane schedule/history is
sequential in this implementation (one CUDA thread per request), so this is a
correctness/offload path, not a measured throughput claim. The affine
operation is not a substitute for the console's `darner-formats::Layout`
swizzle tables and must not be selected for arbitrary title textures.

## Runtime integration state

- `translate.rs` now submits the completed wrapping-u64 norma fold as a
  background job. The CPU value remains authoritative and is written without
  waiting; the CUDA worker compares the returned eight bytes exactly against
  that CPU scalar and records a verified/fallback/mismatch counter. This is a
  parity check, not a faster norma path.
- DirectStorage now submits BCPack after the existing CPU zlib stage. Source
  bytes are copied into fixed slots; the request returns to the scheduler
  worker while CUDA runs. A separate completion worker writes the destination
  and finishes the original scheduler sequence. Queue/device refusal uses the
  CPU decoder immediately; a CUDA failure or failed result handoff uses the
  retained CPU source in the completion worker. The title destination is not
  written by the CUDA worker. Completion coordination uses fixed slots,
  atomic state and a mailbox; the DStorage read worker does not wait for CUDA.
- The runtime test source now iterates all 1,076 in-tree synthetic BCPack
  goldens across BC1-BC7 plus a truncated-lane case. These parity tests have
  not been executed. The decoder runs serially per request and has 16-MiB
  input/output caps; oversize requests fall back to CPU.
- There are still no production CUDA producers for title texture detile/mip,
  cages, or simulation. `prefetch` still detiles textures on its own CPU thread
  and only enqueues the persistent cache write.
- No consumer applies CUDA-produced texture-detile bytes to live staging.
  BCPack is the exception: its DirectStorage completion path consumes the CUDA
  output. Other generic non-fold runtime results are still not produced or
  consumed by title paths.
- The launcher exposes `Coprocessor::submit(work, source)` and has a bounded
  payload/result pools, but no production caller submits work. The standalone
  CUDA backend's synthetic check is not evidence of launcher/runtime
  integration.
- The old D3D12 `second.rs` simulation worker was removed from the 0013 tree:
  it used channels/mutexes and consumed dispatches without executing or
  returning them. CUDA is the only co-processor backend in this iteration.
- The user-facing DirectStorage zlib stage still runs on its existing CPU
  workers; only the following BCPack stage is offloaded. The CUDA BCPack path
  is not yet measured on the target adapter.
- `texture::prefetch_covering_with_scratch` consults the atomic repack index,
  then reads and detiles on the background thread. Repack writes and startup
  indexing are asynchronous. Loading a repack file into a live staging buffer
  is disabled: there is no safe completion hand-off before the first upload,
  and the previous synchronous `std::fs::read` path could stall the render
  thread.
- `native_inventory` records native GFX10 stage, wave, VGPR, group-size and
  code-hash metadata. It does not execute native programs or route them to a
  CUDA/OptiX kernel. The existing Rust emitter creates DXIL for its supported
  subset without invoking `dxc.exe`; the inventory is not a native-GFX10
  execution path and does not replace the host DXIL execution route.
- The user-provided SM6.5 replay probe demonstrates that a synthetic mesh/pixel
  shader can run when direct `ResourceDescriptorHeap[]` access is rewritten to
  descriptor tables plus `NonUniformResourceIndex`. It does not demonstrate
  that the runtime emitter performs that rewrite. The current emitter still
  emits `createHandleFromHeap` and root signatures still request directly
  indexed heaps; real translated shaders remain gated on the SM6.6/binding
  requirements. No global SM6.5 downgrade was made.
- `xboxbvh`/`hwrt` already translate the title's builder calls to host DXR
  1.1 BLAS/TLAS commands when enabled. `bvhcage.rs` and `drawlist.rs` remain
  separate CPU references; there is no cage-deform/OptiX route joining those
  references to the DXR structures, nor GPU Hi-Z/reprojection, draw-list
  submission, or texback consumer in 0013.
- PhysX is not dynamically probed or bound in the current worker. There is no
  general PhysX GPU solver integration; no solver support is claimed.

## Config and earlier pipeline

The existing launcher contract remains: `darner.toml` is written before
runtime spawn, carries `[paths]`, `[fitlixo]`, and `[fitlixo.coprocessor]`, and
the runtime materializes it before reading switches. The config contract probe
and self-healing deployment remain in the launcher.

Patches 0001-0012 still provide preload telemetry, cache identity, norma/index
artifacts, fault notes, CPU draw/cage references, and native-program inventory.
Those features are separate from the unfinished GPU execution integration
listed above.

## Verification boundary

No build, test suite, release build, CUDA compile, or precompile was run in this
continuation, per the current instruction to defer builds until implementation
work is complete. `rustfmt --check` was run on the changed service/worker files;
`rustfmt --emit stdout` parsed the modified large runtime modules without
rewriting unrelated lines. These checks do not establish type correctness,
kernel compilation, runtime behavior, output identity, or performance. The
patch-chain check applied 0013 with `-p2` to a fresh 0001-0012 extraction and
compared the resulting `apps`/`crates` trees with `verify10`.
