# CUDA UVA & Zero-Patch Memory Bridge

- **v0.1.0 (Live)**: `cuda_uma.rs` probes host `nvcuda.dll` / `libcuda.so.1` and `nvidia-smi` Compute Capability, VRAM, UVA interop eligibility (`cc >= 6.0`), and computes `LyapunovMemoryController` pipeline worker caps + `KEEP_FREE` RAM headroom.
- **[Roadmap v0.2.0]**: In-process CUDA-D3D12 External Memory Interop (`cuImportExternalMemory`) for zero-copy UMA residency without kernel/driver patches.
