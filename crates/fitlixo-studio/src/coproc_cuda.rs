//! The launcher's co-processor backend: the real [`ComputeBackend`] port's
//! CUDA adapter (the secondary GPU — the plan's device).
//!
//! The kinds and their paths:
//! - `FoldHash` — the runtime's wrapping u64 fold in the EIB CUDA kernel.
//! - `Detile` — the EIB megakernel's detile on the co-processor (the PTX
//!   beside the launcher, then the cache's CUDA folder), compared against
//!   the CPU reference in the smoke test.
//! - `MipGen` — the EIB RGBA8 2x downscale.
//! - BCPack and BVH work are not implemented by this launcher adapter; it
//!   returns an error so the caller must keep its CPU result.
//!
//! The port's contract: `run` is called ONLY on the worker thread
//! (`services::coprocessor`), so it may block on the device as long as the
//! device takes — the hot path never calls it.

use std::ffi::c_char;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use fitlixo_core::domain::coprocessor::{
    CoprocKind, CoprocOutcome, CoprocWork, CoprocessorRing, SubmitOutcome, WORK_BUFFER_BYTES,
};
use fitlixo_core::ports::{ComputeBackend, FingerprintRecord, NormAccelerator};
use fitlixo_core::services::retro_compile::fold_bases;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

pub type CUresult = i32;
pub type CUdevice = i32;
pub type CUcontext = *mut c_void;
pub type CUmodule = *mut c_void;
pub type CUfunction = *mut c_void;
pub type CUstream = *mut c_void;
pub type CUdeviceptr = u64;

const CUDA_SUCCESS: CUresult = 0;
const CU_STREAM_NON_BLOCKING: u32 = 0x01;
const OP_DETILE_AFFINE_XOR: u32 = 1;
const OP_MIP_DOWNSCALE_2X: u32 = 8;
const OP_FOLD_U64_CHUNKS: u32 = 9;
const OP_ENGRAM_BATCH: u32 = 11;
const OP_P61_FOLD: u32 = 12;

/// The largest number of partials the P61 fold can emit: `16 MiB / 8 bytes /
/// 256 threads` (the work-slot cap, in chunks, over the block size).
const P61_PARTIALS_MAX: usize = (WORK_BUFFER_BYTES / 8).div_ceil(256);

#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct EibCmd {
    opcode: u32,
    flags: u32,
    seq: u64,
    src_ptr: u64,
    dst_ptr: u64,
    aux0_ptr: u64,
    aux1_ptr: u64,
    p0: u32,
    p1: u32,
    p2: u32,
    p3: u32,
    p4: u32,
    p5: u32,
    p6: u32,
    p7: u32,
    p8: u32,
    p9: u32,
    p10: u32,
    p11: u32,
    extra64_0: u64,
    extra64_1: u64,
}

#[allow(non_snake_case)]
struct NvCudaApi {
    cuInit: unsafe extern "system" fn(u32) -> CUresult,
    cuDeviceGet: unsafe extern "system" fn(*mut CUdevice, i32) -> CUresult,
    cuCtxCreate_v2: unsafe extern "system" fn(*mut CUcontext, u32, CUdevice) -> CUresult,
    cuCtxDestroy_v2: unsafe extern "system" fn(CUcontext) -> CUresult,
    cuCtxSetCurrent: unsafe extern "system" fn(CUcontext) -> CUresult,
    cuModuleLoadData: unsafe extern "system" fn(*mut CUmodule, *const c_void) -> CUresult,
    cuModuleUnload: unsafe extern "system" fn(CUmodule) -> CUresult,
    cuModuleGetFunction:
        unsafe extern "system" fn(*mut CUfunction, CUmodule, *const c_char) -> CUresult,
    cuMemAlloc_v2: unsafe extern "system" fn(*mut CUdeviceptr, usize) -> CUresult,
    cuMemFree_v2: unsafe extern "system" fn(CUdeviceptr) -> CUresult,
    cuMemcpyHtoDAsync_v2:
        unsafe extern "system" fn(CUdeviceptr, *const c_void, usize, CUstream) -> CUresult,
    cuMemcpyDtoHAsync_v2:
        unsafe extern "system" fn(*mut c_void, CUdeviceptr, usize, CUstream) -> CUresult,
    cuMemsetD8Async: unsafe extern "system" fn(CUdeviceptr, u8, usize, CUstream) -> CUresult,
    cuLaunchKernel: unsafe extern "system" fn(
        CUfunction,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        CUstream,
        *mut *mut c_void,
        *mut *mut c_void,
    ) -> CUresult,
    cuStreamCreate: unsafe extern "system" fn(*mut CUstream, u32) -> CUresult,
    cuStreamSynchronize: unsafe extern "system" fn(CUstream) -> CUresult,
    cuStreamDestroy_v2: unsafe extern "system" fn(CUstream) -> CUresult,
}

unsafe fn load_sym<T>(dll: HMODULE, name: &[u8]) -> Option<T> {
    let p = GetProcAddress(dll, name.as_ptr());
    p.map(|f| std::mem::transmute_copy(&f))
}

fn load_api() -> Result<NvCudaApi, ()> {
    unsafe {
        let dll = LoadLibraryA(b"nvcuda.dll\0".as_ptr());
        if dll.is_null() {
            return Err(());
        }
        Ok(NvCudaApi {
            cuInit: load_sym(dll, b"cuInit\0").ok_or(())?,
            cuDeviceGet: load_sym(dll, b"cuDeviceGet\0").ok_or(())?,
            cuCtxCreate_v2: load_sym(dll, b"cuCtxCreate_v2\0").ok_or(())?,
            cuCtxDestroy_v2: load_sym(dll, b"cuCtxDestroy_v2\0").ok_or(())?,
            cuCtxSetCurrent: load_sym(dll, b"cuCtxSetCurrent\0").ok_or(())?,
            cuModuleLoadData: load_sym(dll, b"cuModuleLoadData\0").ok_or(())?,
            cuModuleUnload: load_sym(dll, b"cuModuleUnload\0").ok_or(())?,
            cuModuleGetFunction: load_sym(dll, b"cuModuleGetFunction\0").ok_or(())?,
            cuMemAlloc_v2: load_sym(dll, b"cuMemAlloc_v2\0").ok_or(())?,
            cuMemFree_v2: load_sym(dll, b"cuMemFree_v2\0").ok_or(())?,
            cuMemcpyHtoDAsync_v2: load_sym(dll, b"cuMemcpyHtoDAsync_v2\0").ok_or(())?,
            cuMemcpyDtoHAsync_v2: load_sym(dll, b"cuMemcpyDtoHAsync_v2\0").ok_or(())?,
            cuMemsetD8Async: load_sym(dll, b"cuMemsetD8Async\0").ok_or(())?,
            cuLaunchKernel: load_sym(dll, b"cuLaunchKernel\0").ok_or(())?,
            cuStreamCreate: load_sym(dll, b"cuStreamCreate\0").ok_or(())?,
            cuStreamSynchronize: load_sym(dll, b"cuStreamSynchronize\0").ok_or(())?,
            cuStreamDestroy_v2: load_sym(dll, b"cuStreamDestroy_v2\0").ok_or(())?,
        })
    }
}

/// The CUDA module image: the AOT fatbin when the build produced one, else the
/// PTX (the driver JITs it). `None` disables the co-processor. Both files are
/// written by `build.rs`, possibly empty.
fn load_module_bytes() -> Option<Vec<u8>> {
    let fatbin = include_bytes!(concat!(env!("OUT_DIR"), "/eib_kernels.fatbin"));
    if !fatbin.is_empty() {
        return Some(fatbin.to_vec());
    }
    let ptx = include_bytes!(concat!(env!("OUT_DIR"), "/eib_kernels.ptx"));
    if ptx.is_empty() {
        return None;
    }
    let mut data = ptx.to_vec();
    if !data.ends_with(&[0]) {
        data.push(0);
    }
    Some(data)
}

/// The launcher's co-processor backend.
pub struct CudaBackend {
    device: u32,
    api: NvCudaApi,
    ctx: CUcontext,
    module: CUmodule,
    fn_mega: CUfunction,
    /// The launcher Engram fingerprint batch (`fitlixo_engram_batch_v1`), when
    /// the module has it.
    fn_engram: Option<CUfunction>,
    /// The P61 fold's two servers, when the module has them.
    fn_p61_partials: Option<CUfunction>,
    fn_p61_finish: Option<CUfunction>,
    stream: CUstream,
    d_src: CUdeviceptr,
    d_dst: CUdeviceptr,
    d_cmd: CUdeviceptr,
    d_num: CUdeviceptr,
    d_next: CUdeviceptr,
    d_seq: CUdeviceptr,
    d_barriers: CUdeviceptr,
    /// The P61 fold's per-CTA partials.
    d_p61: CUdeviceptr,
    capacity_bytes: u64,
    pub runs: AtomicU64,
}

// SAFETY: CUDA context/stream/module/device-buffer values are opaque handles.
// The adapter is moved to exactly one worker thread, which calls
// `cuCtxSetCurrent` before every operation; no handle is used concurrently.
unsafe impl Send for CudaBackend {}

impl CudaBackend {
    /// Open the backend on the plan's device. `None`: no CUDA, no PTX, or
    /// the device refused — the caller then runs without a co-processor
    /// (the plan's absence is the single-GPU shape).
    pub fn open(device: u32, capacity_mb: u64) -> Option<Self> {
        let Ok(api) = load_api() else {
            return None;
        };
        unsafe {
            if (api.cuInit)(0) != CUDA_SUCCESS {
                return None;
            }
            let mut dev = 0 as CUdevice;
            if (api.cuDeviceGet)(&mut dev, device as i32) != CUDA_SUCCESS {
                return None;
            }
            let mut ctx = std::ptr::null_mut();
            if (api.cuCtxCreate_v2)(&mut ctx, 0, dev) != CUDA_SUCCESS {
                return None;
            }
            let Some(image) = load_module_bytes() else {
                (api.cuCtxDestroy_v2)(ctx);
                return None;
            };
            let mut module = std::ptr::null_mut();
            if (api.cuModuleLoadData)(&mut module, image.as_ptr().cast()) != CUDA_SUCCESS {
                (api.cuCtxDestroy_v2)(ctx);
                return None;
            }
            let get = |module: CUmodule, name: &std::ffi::CStr| -> Option<CUfunction> {
                let mut f = std::ptr::null_mut();
                if (api.cuModuleGetFunction)(&mut f, module, name.as_ptr()) == CUDA_SUCCESS {
                    Some(f)
                } else {
                    None
                }
            };
            let Some(fn_mega) = get(module, c"fitlixo_eib_megakernel_v1") else {
                (api.cuModuleUnload)(module);
                (api.cuCtxDestroy_v2)(ctx);
                return None;
            };
            // The launcher-only entry points: optional, so a module built from an
            // older source still opens (those kinds then fall back to the CPU).
            let fn_engram = get(module, c"fitlixo_engram_batch_v1");
            let fn_p61_partials = get(module, c"fitlixo_p61_partials_v1");
            let fn_p61_finish = get(module, c"fitlixo_p61_finish_v1");
            let mut stream = std::ptr::null_mut();
            if (api.cuStreamCreate)(&mut stream, CU_STREAM_NON_BLOCKING) != CUDA_SUCCESS {
                (api.cuModuleUnload)(module);
                (api.cuCtxDestroy_v2)(ctx);
                return None;
            }
            let mut d_src = 0;
            let mut d_dst = 0;
            let mut d_cmd = 0;
            let mut d_num = 0;
            let mut d_next = 0;
            let mut d_seq = 0;
            let mut d_barriers = 0;
            let mut d_p61 = 0;
            let buffers: [(&mut CUdeviceptr, usize); 8] = [
                (&mut d_src, WORK_BUFFER_BYTES),
                (&mut d_dst, WORK_BUFFER_BYTES),
                (&mut d_cmd, std::mem::size_of::<EibCmd>()),
                (&mut d_num, 4),
                (&mut d_next, 4),
                (&mut d_seq, 8),
                (&mut d_barriers, 4),
                (&mut d_p61, P61_PARTIALS_MAX * 8),
            ];
            let mut allocation_failed = false;
            for (buffer, bytes) in buffers {
                if (api.cuMemAlloc_v2)(buffer, bytes) != CUDA_SUCCESS {
                    allocation_failed = true;
                    break;
                }
            }
            if allocation_failed {
                for allocated in [d_src, d_dst, d_cmd, d_num, d_next, d_seq, d_barriers, d_p61] {
                    if allocated != 0 {
                        (api.cuMemFree_v2)(allocated);
                    }
                }
                (api.cuStreamDestroy_v2)(stream);
                (api.cuModuleUnload)(module);
                (api.cuCtxDestroy_v2)(ctx);
                return None;
            }
            Some(Self {
                device,
                api,
                ctx,
                module,
                fn_mega,
                fn_engram,
                fn_p61_partials,
                fn_p61_finish,
                stream,
                d_src,
                d_dst,
                d_cmd,
                d_num,
                d_next,
                d_seq,
                d_barriers,
                d_p61,
                capacity_bytes: capacity_mb.saturating_mul(1_000_000),
                runs: AtomicU64::new(0),
            })
        }
    }
}

impl Drop for CudaBackend {
    fn drop(&mut self) {
        // SAFETY: Coprocessor drops the backend after stopping its worker; the
        // context is made current before its stationary workspace is freed.
        unsafe {
            (self.api.cuCtxSetCurrent)(self.ctx);
            (self.api.cuStreamSynchronize)(self.stream);
            for ptr in [
                self.d_barriers,
                self.d_seq,
                self.d_next,
                self.d_num,
                self.d_cmd,
                self.d_dst,
                self.d_src,
                self.d_p61,
            ] {
                (self.api.cuMemFree_v2)(ptr);
            }
            (self.api.cuStreamDestroy_v2)(self.stream);
            (self.api.cuModuleUnload)(self.module);
            (self.api.cuCtxDestroy_v2)(self.ctx);
        }
    }
}

struct PendingStream<'a> {
    api: &'a NvCudaApi,
    stream: CUstream,
    armed: bool,
}

impl Drop for PendingStream<'_> {
    fn drop(&mut self) {
        if self.armed {
            // SAFETY: the worker owns the context and drains queued source
            // reads before the stationary input buffer is returned.
            unsafe { (self.api.cuStreamSynchronize)(self.stream) };
        }
    }
}

/// The CPU fold the adapter's FoldHash runs — the SAME fold the precompile
/// does (the chunks add-and-multiply).
#[cfg(test)]
fn fold_chunks(source: &[u8]) -> Vec<u8> {
    let mut acc = 0u64;
    for c in source.chunks_exact(8) {
        let v = u64::from_le_bytes(c.try_into().unwrap_or([0; 8]));
        acc = acc.wrapping_add(v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    acc.to_le_bytes().to_vec()
}

/// The CPU detile reference (the kernel's exact semantics), for the test.
pub fn cpu_detile(
    tiled: &[u8],
    w: u32,
    h: u32,
    elem: u32,
    tw_log2: u32,
    th_log2: u32,
    pipe_xor: u32,
) -> Vec<u8> {
    let tw = 1u32 << tw_log2;
    let th = 1u32 << th_log2;
    let tile_elems = tw * th;
    let tiles_per_row = w.div_ceil(tw);
    let mut linear = vec![0u8; (w * h) as usize * elem as usize];
    for idx in 0..w * h {
        let x = idx % w;
        let y = idx / w;
        let tile_idx = (y >> th_log2) * tiles_per_row + (x >> tw_log2);
        let local_idx = ((y & (th - 1)) << tw_log2) | (x & (tw - 1));
        let swizzled = local_idx ^ (pipe_xor & (tile_elems - 1));
        let src_off = ((tile_idx * tile_elems + swizzled) * elem) as usize;
        let dst_off = (idx * elem) as usize;
        for b in 0..elem as usize {
            if src_off + b < tiled.len() && dst_off + b < linear.len() {
                linear[dst_off + b] = tiled[src_off + b];
            }
        }
    }
    linear
}

/// The CPU tiler (the forward form the test feeds the kernel).
pub fn cpu_tiler(
    linear: &[u8],
    w: u32,
    h: u32,
    elem: u32,
    tw_log2: u32,
    th_log2: u32,
    pipe_xor: u32,
) -> Vec<u8> {
    let tw = 1u32 << tw_log2;
    let th = 1u32 << th_log2;
    let tile_elems = tw * th;
    let tiles_per_row = w.div_ceil(tw);
    let mut tiled = vec![0u8; (w * h) as usize * elem as usize];
    for idx in 0..w * h {
        let x = idx % w;
        let y = idx / w;
        let tile_idx = (y >> th_log2) * tiles_per_row + (x >> tw_log2);
        let local_idx = ((y & (th - 1)) << tw_log2) | (x & (tw - 1));
        let swizzled = local_idx ^ (pipe_xor & (tile_elems - 1));
        let dst_off = ((tile_idx * tile_elems + swizzled) * elem) as usize;
        let src_off = (idx * elem) as usize;
        for b in 0..elem as usize {
            if dst_off + b < tiled.len() && src_off + b < linear.len() {
                tiled[dst_off + b] = linear[src_off + b];
            }
        }
    }
    tiled
}

impl CudaBackend {
    /// Run ONE work item on the device (the worker's thread).
    unsafe fn run_cuda(
        &self,
        work: &CoprocWork,
        source: &[u8],
        output: &mut [u8],
    ) -> Result<usize, CUresult> {
        let api = &self.api;
        let out_len = usize::try_from(work.bytes).map_err(|_| -1)?;
        if source.len() > WORK_BUFFER_BYTES || out_len > output.len() {
            return Err(-1);
        }
        // SAFETY: this backend's sole worker owns the context and persistent
        // buffers; the stream guard completes any queued transfer on failure.
        unsafe {
            if (api.cuCtxSetCurrent)(self.ctx) != CUDA_SUCCESS {
                return Err(-1);
            }
            let mut stream_guard = PendingStream {
                api,
                stream: self.stream,
                armed: true,
            };
            let mut cmd = EibCmd {
                seq: work.key,
                src_ptr: self.d_src,
                dst_ptr: self.d_dst,
                extra64_0: source.len() as u64,
                extra64_1: out_len as u64,
                ..Default::default()
            };
            match work.kind {
                CoprocKind::Detile => {
                    cmd.opcode = OP_DETILE_AFFINE_XOR;
                    cmd.p0 = (work.param & 0xFFFF) as u32;
                    cmd.p1 = ((work.param >> 16) & 0xFFFF) as u32;
                    cmd.p2 = ((work.param >> 32) & 0xFFFF) as u32;
                    cmd.p3 = ((work.param >> 48) & 0xF) as u32;
                    cmd.p4 = ((work.param >> 52) & 0xF) as u32;
                    cmd.p5 = ((work.param >> 56) & 0xFF) as u32;
                }
                CoprocKind::MipGen => {
                    cmd.opcode = OP_MIP_DOWNSCALE_2X;
                    cmd.p0 = (work.param & 0xFFFF) as u32;
                    cmd.p1 = ((work.param >> 16) & 0xFFFF) as u32;
                    cmd.p2 = ((work.param >> 32) & 0xFFFF) as u32;
                    cmd.p3 = ((work.param >> 48) & 0xFFFF) as u32;
                }
                CoprocKind::WrappingFold64 => {
                    cmd.opcode = OP_FOLD_U64_CHUNKS;
                }
                CoprocKind::EngramBatch => {
                    cmd.opcode = OP_ENGRAM_BATCH;
                    cmd.p0 = work.param as u32;
                }
                CoprocKind::P61Fold => {
                    cmd.opcode = OP_P61_FOLD;
                    cmd.aux0_ptr = self.d_p61;
                }
                _ => return Err(-1),
            }
            let grid_x = match work.kind {
                CoprocKind::Detile => cmd.p0.saturating_mul(cmd.p1),
                CoprocKind::MipGen => cmd.p2.saturating_mul(cmd.p3),
                CoprocKind::WrappingFold64 => 1,
                CoprocKind::EngramBatch => work.param as u32,
                // The chunk count is the source minus the two base words.
                CoprocKind::P61Fold => ((source.len() as u64 / 8).saturating_sub(2)).div_ceil(256) as u32,
                _ => 1,
            };
            if work.kind == CoprocKind::P61Fold {
                cmd.p4 = grid_x;
            }
            let h2d = (api.cuMemcpyHtoDAsync_v2)(
                self.d_src,
                source.as_ptr().cast(),
                source.len(),
                self.stream,
            );
            if h2d != CUDA_SUCCESS {
                return Err(h2d);
            }
            let memset = (api.cuMemsetD8Async)(self.d_dst, 0, out_len.max(1), self.stream);
            if memset != CUDA_SUCCESS {
                return Err(memset);
            }
            let num: u32 = 1;
            let zero: u32 = 0;
            let seq0: u64 = 0;
            for (dst, src, bytes) in [
                (
                    self.d_cmd,
                    (&cmd as *const EibCmd).cast(),
                    std::mem::size_of::<EibCmd>(),
                ),
                (self.d_num, (&num as *const u32).cast(), 4),
                (self.d_next, (&zero as *const u32).cast(), 4),
                (self.d_seq, (&seq0 as *const u64).cast(), 8),
            ] {
                let rc = (api.cuMemcpyHtoDAsync_v2)(dst, src, bytes, self.stream);
                if rc != CUDA_SUCCESS {
                    return Err(rc);
                }
            }
            let rc = (api.cuMemsetD8Async)(self.d_barriers, 0, 4, self.stream);
            if rc != CUDA_SUCCESS {
                return Err(rc);
            }
            let mut params: [*mut c_void; 5] = [
                &self.d_cmd as *const _ as *mut c_void,
                &self.d_num as *const _ as *mut c_void,
                &self.d_next as *const _ as *mut c_void,
                &self.d_seq as *const _ as *mut c_void,
                &self.d_barriers as *const _ as *mut c_void,
            ];
            let rc = if work.kind == CoprocKind::P61Fold {
                let partials = self.fn_p61_partials.ok_or(-1)?;
                let finish = self.fn_p61_finish.ok_or(-1)?;
                let rc = (api.cuLaunchKernel)(
                    partials,
                    grid_x.max(1),
                    1,
                    1,
                    256,
                    1,
                    1,
                    0,
                    self.stream,
                    params.as_mut_ptr(),
                    std::ptr::null_mut(),
                );
                if rc == CUDA_SUCCESS {
                    (api.cuLaunchKernel)(
                        finish,
                        1,
                        1,
                        1,
                        256,
                        1,
                        1,
                        0,
                        self.stream,
                        params.as_mut_ptr(),
                        std::ptr::null_mut(),
                    )
                } else {
                    rc
                }
            } else if work.kind == CoprocKind::EngramBatch {
                let func = self.fn_engram.ok_or(-1)?;
                (api.cuLaunchKernel)(
                    func,
                    grid_x.max(1),
                    1,
                    1,
                    256,
                    1,
                    1,
                    0,
                    self.stream,
                    params.as_mut_ptr(),
                    std::ptr::null_mut(),
                )
            } else {
                (api.cuLaunchKernel)(
                    self.fn_mega,
                    grid_x.max(1),
                    1,
                    1,
                    256,
                    1,
                    1,
                    0,
                    self.stream,
                    params.as_mut_ptr(),
                    std::ptr::null_mut(),
                )
            };
            if rc != CUDA_SUCCESS {
                return Err(rc);
            }
            if out_len != 0 {
                let rc = (api.cuMemcpyDtoHAsync_v2)(
                    output.as_mut_ptr().cast(),
                    self.d_dst,
                    out_len,
                    self.stream,
                );
                if rc != CUDA_SUCCESS {
                    return Err(rc);
                }
            }
            let rc = (api.cuStreamSynchronize)(self.stream);
            if rc != CUDA_SUCCESS {
                return Err(rc);
            }
            stream_guard.armed = false;
            Ok(out_len)
        }
    }
}

impl ComputeBackend for CudaBackend {
    fn device_id(&self) -> u32 {
        self.device
    }

    fn capacity_bytes(&self) -> u64 {
        self.capacity_bytes
    }

    fn run(
        &self,
        work: CoprocWork,
        source: &[u8],
        output: &mut [u8],
    ) -> Result<CoprocOutcome, String> {
        self.runs.fetch_add(1, Ordering::Relaxed);
        let out_len = usize::try_from(work.bytes).map_err(|_| "output size overflow")?;
        if out_len > output.len() {
            return Err("output exceeds the stationary result slot".into());
        }
        let produced = match work.kind {
            CoprocKind::WrappingFold64
            | CoprocKind::Detile
            | CoprocKind::MipGen
            | CoprocKind::EngramBatch
            | CoprocKind::P61Fold => unsafe {
                self.run_cuda(&work, source, &mut output[..out_len])
                    .map_err(|rc| format!("the co-processor's kernel failed ({rc})"))?
            },
            _ => return Err("no CUDA kernel is registered for this work kind".into()),
        };
        let hash = u64::from_le_bytes(
            blake3::hash(&output[..produced]).as_bytes()[..8]
                .try_into()
                .unwrap_or([0; 8]),
        );
        Ok(CoprocOutcome {
            kind: work.kind,
            key: work.key,
            produced_hash: hash,
            device_id: self.device,
        })
    }
}

/// The launcher's [`NormAccelerator`]: it drives the running co-processor's ring
/// from the background vault scanner. Each call submits one job and polls the
/// result ring; a missing/refusing device returns `None` so the caller keeps
/// its CPU path. The scanner thread may block here — never a frame.
pub struct CudaFingerprintBatcher {
    ring: CoprocessorRing,
}

impl CudaFingerprintBatcher {
    pub fn new(ring: CoprocessorRing) -> Self {
        Self { ring }
    }

    fn wait(&self, key: u64, len: usize) -> Option<Vec<u8>> {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            while let Some(result) = self.ring.try_take() {
                if result.outcome.key != key {
                    continue;
                }
                return (result.bytes().len() == len).then(|| result.bytes().to_vec());
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

/// The Engram batch source: `count` metas, `count` lengths, `count` domains,
/// then the concatenated payloads (the layout `fitlixo_engram_batch_v1` reads).
fn pack_engram_batch(records: &[FingerprintRecord<'_>]) -> Vec<u8> {
    let count = records.len();
    let mut packed = Vec::with_capacity(count * 24);
    for r in records {
        packed.extend_from_slice(&r.meta.to_le_bytes());
    }
    for r in records {
        packed.extend_from_slice(&(r.payload.len() as u64).to_le_bytes());
    }
    for r in records {
        packed.extend_from_slice(&(r.domain as u64).to_le_bytes());
    }
    for r in records {
        packed.extend_from_slice(r.payload);
    }
    packed
}

/// The P61 fold source: the two bases, then the chunks.
fn pack_p61(base_a: u64, base_b: u64, chunks: &[u64]) -> Vec<u8> {
    let mut packed = Vec::with_capacity(16 + chunks.len() * 8);
    packed.extend_from_slice(&base_a.to_le_bytes());
    packed.extend_from_slice(&base_b.to_le_bytes());
    for chunk in chunks {
        packed.extend_from_slice(&chunk.to_le_bytes());
    }
    packed
}

impl NormAccelerator for CudaFingerprintBatcher {
    fn fingerprint_batch(&self, records: &[FingerprintRecord<'_>]) -> Option<Vec<(u64, u64)>> {
        if records.is_empty() {
            return Some(Vec::new());
        }
        let packed = pack_engram_batch(records);
        if packed.len() > WORK_BUFFER_BYTES {
            return None;
        }
        let count = records.len();
        let key = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
        let work = CoprocWork::new(CoprocKind::EngramBatch, key, (count as u64) * 16, count as u64);
        if !matches!(self.ring.submit(work, &packed), SubmitOutcome::Queued) {
            return None;
        }
        let out = self.wait(key, count * 16)?;
        let mut pairs = Vec::with_capacity(count);
        for i in 0..count {
            let h1 = u64::from_le_bytes(out[i * 16..i * 16 + 8].try_into().ok()?);
            let h2 = u64::from_le_bytes(out[i * 16 + 8..i * 16 + 16].try_into().ok()?);
            pairs.push((h1, h2));
        }
        Some(pairs)
    }

    fn fold_p61(&self, chunks: &[u64]) -> Option<u64> {
        const MAX_CHUNKS: usize = (WORK_BUFFER_BYTES - 16) / 8;
        if chunks.is_empty() {
            return Some(0);
        }
        let (base_a, base_b) = fold_bases();
        let mut total = 0u64;
        for part in chunks.chunks(MAX_CHUNKS) {
            let packed = pack_p61(base_a, base_b, part);
            let key = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
            let work = CoprocWork::new(CoprocKind::P61Fold, key, 8, 0);
            if !matches!(self.ring.submit(work, &packed), SubmitOutcome::Queued) {
                return None;
            }
            let out = self.wait(key, 8)?;
            total = fp_add_p61(total, u64::from_le_bytes(out[..8].try_into().ok()?));
        }
        Some(total)
    }
}

/// The P61 addition of two fold partials (the fold is additive, so a chunked
/// job combines its parts exactly).
fn fp_add_p61(a: u64, b: u64) -> u64 {
    (((a as u128) + (b as u128)) % 0x1FFF_FFFF_FFFF_FFFFu128) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_layout_matches_the_cuda_source_abi() {
        assert_eq!(std::mem::size_of::<EibCmd>(), 112);
        assert_eq!(std::mem::align_of::<EibCmd>(), 16);
        assert_eq!(std::mem::offset_of!(EibCmd, p0), 48);
        assert_eq!(std::mem::offset_of!(EibCmd, extra64_0), 96);
    }

    #[test]
    fn the_fold_is_deterministic_and_key_independent() {
        let chunks: Vec<u8> = [1u64, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect();
        let a = fold_chunks(&chunks);
        let b = fold_chunks(&chunks);
        assert_eq!(a, b);
        assert_eq!(a.len(), 8);
        let mut want = 0u64;
        for v in [1u64, 2, 3] {
            want = want.wrapping_add(v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
        assert_eq!(u64::from_le_bytes(a.try_into().unwrap()), want);
    }

    #[test]
    fn the_cuda_fold_matches_the_cpu_reference() {
        let Some(backend) = CudaBackend::open(1, 3584) else {
            eprintln!("SKIPPED the_cuda_fold_matches_the_cpu_reference: no CUDA device 1 or PTX");
            return;
        };
        let source: Vec<u8> = [1u64, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect();
        let work = CoprocWork {
            kind: CoprocKind::WrappingFold64,
            key: 2,
            bytes: 8,
            param: 0,
        };
        let mut output = [0u8; 8];
        backend
            .run(work, &source, &mut output)
            .expect("the fold kernel runs");
        let expected = fold_chunks(&source);
        assert_eq!(&output[..], &expected[..]);
    }

    #[test]
    fn the_cpu_tiler_and_detile_are_inverses() {
        let w = 16;
        let h = 16;
        let elem = 4;
        let linear: Vec<u8> = (0..(w * h * elem) as u32)
            .map(|v| (v as u8) ^ 0x77)
            .collect();
        let tiled = cpu_tiler(&linear, w, h, elem, 2, 2, 0);
        let back = cpu_detile(&tiled, w, h, elem, 2, 2, 0);
        assert_eq!(back, linear);
    }

    #[test]
    fn the_cuda_detile_matches_the_cpu_reference() {
        // The smoke test on the real co-processor. SKIPPED (passing) without
        // CUDA or the PTX.
        let Some(backend) = CudaBackend::open(1, 3584) else {
            eprintln!("SKIPPED the_cuda_detile_matches_the_cpu_reference: no CUDA device 1 or PTX");
            return;
        };
        let w = 16u32;
        let h = 16u32;
        let elem = 4u32;
        let linear: Vec<u8> = (0..(w * h * elem) as u32)
            .map(|v| (v as u8) ^ 0xA5)
            .collect();
        let tiled = cpu_tiler(&linear, w, h, elem, 2, 2, 0);
        let param = (w as u64)
            | ((h as u64) << 16)
            | ((elem as u64) << 32)
            | (2u64 << 48)
            | (2u64 << 52)
            | (0u64 << 56);
        let work = CoprocWork {
            kind: CoprocKind::Detile,
            key: 1,
            bytes: (w * h * elem) as u64,
            param,
        };
        let mut output = vec![0; linear.len()];
        let outcome = backend
            .run(work, &tiled, &mut output)
            .expect("the kernel runs");
        assert_eq!(
            output, linear,
            "the CUDA detile must match the CPU reference"
        );
        assert_eq!(
            outcome.produced_hash,
            u64::from_le_bytes(blake3::hash(&linear).as_bytes()[..8].try_into().unwrap())
        );
    }

    #[test]
    fn the_cuda_engram_batch_matches_the_cpu_reference() {
        use fitlixo_core::domain::math_accel::EngramFingerprint;
        let Some(backend) = CudaBackend::open(1, 3584) else {
            eprintln!("SKIPPED the_cuda_engram_batch_matches_the_cpu_reference: no CUDA device 1");
            return;
        };
        let payloads: [&[u8]; 3] = [b"alpha", b"", b"a longer payload to sample"];
        let records: Vec<FingerprintRecord<'_>> = payloads
            .iter()
            .enumerate()
            .map(|(i, payload)| FingerprintRecord {
                domain: 1,
                meta: 0xA5A5_0000 + i as u64,
                payload,
            })
            .collect();
        let work = CoprocWork {
            kind: CoprocKind::EngramBatch,
            key: 1,
            bytes: (records.len() as u64) * 16,
            param: records.len() as u64,
        };
        let mut output = vec![0u8; records.len() * 16];
        backend
            .run(work, &pack_engram_batch(&records), &mut output)
            .expect("the engram batch kernel runs");
        for (i, record) in records.iter().enumerate() {
            let fp = EngramFingerprint::compute(record.domain, record.payload, record.meta);
            let h1 = u64::from_le_bytes(output[i * 16..i * 16 + 8].try_into().unwrap());
            let h2 = u64::from_le_bytes(output[i * 16 + 8..i * 16 + 16].try_into().unwrap());
            assert_eq!((h1, h2), (fp.h1, fp.h2), "record {i}");
        }
    }

    #[test]
    fn the_cuda_p61_fold_matches_the_cpu_reference() {
        use fitlixo_core::services::retro_compile::fold_shaders;
        let Some(backend) = CudaBackend::open(1, 3584) else {
            eprintln!("SKIPPED the_cuda_p61_fold_matches_the_cpu_reference: no CUDA device 1");
            return;
        };
        let chunks: Vec<u64> = (0..1000u64)
            .map(|i| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) & 0x1FFF_FFFF_FFFF_FFFF)
            .collect();
        let (base_a, base_b) = fold_bases();
        let work = CoprocWork {
            kind: CoprocKind::P61Fold,
            key: 1,
            bytes: 8,
            param: 0,
        };
        let mut output = [0u8; 8];
        backend
            .run(work, &pack_p61(base_a, base_b, &chunks), &mut output)
            .expect("the p61 fold kernel runs");
        assert_eq!(
            u64::from_le_bytes(output),
            fold_shaders(&chunks),
            "the CUDA P61 fold must match fold_shaders"
        );
    }

    #[test]
    fn the_p61_partial_combination_is_the_field_add() {
        // The chunked fold relies on fold(A ++ B) = fold(A) + fold(B).
        let a = 0x1234_5678_9abc_defu64 & 0x1FFF_FFFF_FFFF_FFFF;
        let b = 0x0fed_cba9_8765_432u64 & 0x1FFF_FFFF_FFFF_FFFF;
        let expected = (((a as u128) + (b as u128)) % 0x1FFF_FFFF_FFFF_FFFFu128) as u64;
        assert_eq!(fp_add_p61(a, b), expected);
    }
}
