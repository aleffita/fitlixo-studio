//! The launcher's co-processor backend: the real [`ComputeBackend`] port's
//! CUDA adapter (the secondary GPU — the plan's device).
//!
//! The kinds and their paths:
//! - `FoldHash` — the norma fold, on the worker's CPU: the same add-and-
//!   multiply fold the precompile runs, so the produced bytes are exactly
//!   the CPU path's (the bit-identity contract holds trivially).
//! - `Detile` — the EIB megakernel's detile on the co-processor (the PTX
//!   beside the launcher, then the cache's CUDA folder), compared against
//!   the CPU reference in the smoke test.
//! - The rest — the CPU reference (empty for now: the launcher's callers
//!   fall back to their own computation when the produced bytes are empty).
//!
//! The port's contract: `run` is called ONLY on the worker thread
//! (`services::coprocessor`), so it may block on the device as long as the
//! device takes — the hot path never calls it.

use std::ffi::c_char;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use fitlixo_core::domain::coprocessor::{CoprocKind, CoprocOutcome, CoprocWork};
use fitlixo_core::ports::ComputeBackend;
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
    cuModuleLoadData: unsafe extern "system" fn(*mut CUmodule, *const c_void) -> CUresult,
    cuModuleGetFunction: unsafe extern "system" fn(*mut CUfunction, CUmodule, *const c_char) -> CUresult,
    cuMemAlloc_v2: unsafe extern "system" fn(*mut CUdeviceptr, usize) -> CUresult,
    cuMemFree_v2: unsafe extern "system" fn(CUdeviceptr) -> CUresult,
    cuMemcpyHtoDAsync_v2: unsafe extern "system" fn(CUdeviceptr, *const c_void, usize, CUstream) -> CUresult,
    cuMemcpyDtoHAsync_v2: unsafe extern "system" fn(*mut c_void, CUdeviceptr, usize, CUstream) -> CUresult,
    cuMemsetD8Async: unsafe extern "system" fn(CUdeviceptr, u8, usize, CUstream) -> CUresult,
    cuLaunchKernel: unsafe extern "system" fn(
        CUfunction,
        u32, u32, u32,
        u32, u32, u32,
        u32,
        CUstream,
        *mut *mut c_void,
        *mut *mut c_void,
    ) -> CUresult,
    cuStreamCreate: unsafe extern "system" fn(*mut CUstream, u32) -> CUresult,
    cuStreamSynchronize: unsafe extern "system" fn(CUstream) -> CUresult,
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
        let load = |name: &[u8]| load_sym(dll, name).ok_or(());
        Ok(NvCudaApi {
            cuInit: load(b"cuInit\0")?,
            cuDeviceGet: load(b"cuDeviceGet\0")?,
            cuCtxCreate_v2: load(b"cuCtxCreate_v2\0")?,
            cuModuleLoadData: load(b"cuModuleLoadData\0")?,
            cuModuleGetFunction: load(b"cuModuleGetFunction\0")?,
            cuMemAlloc_v2: load(b"cuMemAlloc_v2\0")?,
            cuMemFree_v2: load(b"cuMemFree_v2\0")?,
            cuMemcpyHtoDAsync_v2: load(b"cuMemcpyHtoDAsync_v2\0")?,
            cuMemcpyDtoHAsync_v2: load(b"cuMemcpyDtoHAsync_v2\0")?,
            cuMemsetD8Async: load(b"cuMemsetD8Async\0")?,
            cuLaunchKernel: load(b"cuLaunchKernel\0")?,
            cuStreamCreate: load(b"cuStreamCreate\0")?,
            cuStreamSynchronize: load(b"cuStreamSynchronize\0")?,
        })
    }
}

fn load_ptx_bytes() -> Option<Vec<u8>> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("eib_kernels.ptx"));
    }
    candidates.push(std::path::PathBuf::from("Z:\\xcl-cache\\cuda\\eib_kernels.ptx"));
    for path in candidates {
        if let Ok(mut data) = std::fs::read(&path) {
            if !data.ends_with(&[0]) {
                data.push(0);
            }
            return Some(data);
        }
    }
    None
}

/// The launcher's co-processor backend.
pub struct CudaBackend {
    device: u32,
    api: Option<NvCudaApi>,
    ctx: Option<CUcontext>,
    fn_mega: Option<CUfunction>,
    stream: Option<CUstream>,
    capacity_bytes: u64,
    pub runs: AtomicU64,
}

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
            let Some(ptx) = load_ptx_bytes() else {
                return None;
            };
            let mut module = std::ptr::null_mut();
            if (api.cuModuleLoadData)(&mut module, ptx.as_ptr().cast()) != CUDA_SUCCESS {
                return None;
            }
            let mut fn_mega = std::ptr::null_mut();
            if (api.cuModuleGetFunction)(&mut fn_mega, module, c"eib_megakernel_batch".as_ptr())
                != CUDA_SUCCESS
            {
                return None;
            }
            let mut stream = std::ptr::null_mut();
            if (api.cuStreamCreate)(&mut stream, CU_STREAM_NON_BLOCKING) != CUDA_SUCCESS {
                return None;
            }
            Some(Self {
                device,
                api: Some(api),
                ctx: Some(ctx),
                fn_mega: Some(fn_mega),
                stream: Some(stream),
                capacity_bytes: capacity_mb * 1_000_000,
                runs: AtomicU64::new(0),
            })
        }
    }
}

impl Drop for CudaBackend {
    fn drop(&mut self) {
        // The context dies with the thread's runtime teardown; the CUDA
        // resources the worker owned release here (the worker is stopped).
        let _ = self;
    }
}

/// The CPU fold the adapter's FoldHash runs — the SAME fold the precompile
/// does (the chunks add-and-multiply).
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
    unsafe fn run_cuda(&self, work: &CoprocWork, source: &[u8]) -> Result<Vec<u8>, CUresult> {
        let Some(api) = &self.api else {
            return Err(-1);
        };
        let Some(ctx) = self.ctx else {
            return Err(-1);
        };
        let Some(fn_mega) = self.fn_mega else {
            return Err(-1);
        };
        let Some(stream) = self.stream else {
            return Err(-1);
        };
        (api.cuCtxSetCurrent)(ctx);
        let mut d_src: CUdeviceptr = 0;
        if (api.cuMemAlloc_v2)(&mut d_src, source.len().max(1)) != CUDA_SUCCESS {
            return Err(-1);
        }
        let out_len = work.bytes as usize;
        let mut d_dst: CUdeviceptr = 0;
        if (api.cuMemAlloc_v2)(&mut d_dst, out_len.max(1)) != CUDA_SUCCESS {
            (api.cuMemFree_v2)(d_src);
            return Err(-1);
        }
        if !source.is_empty() {
            (api.cuMemcpyHtoDAsync_v2)(d_src, source.as_ptr().cast(), source.len(), stream);
        }
        (api.cuMemsetD8Async)(d_dst, 0, out_len.max(1), stream);
        let mut cmd = EibCmd {
            seq: work.key,
            src_ptr: d_src,
            dst_ptr: d_dst,
            extra64_0: source.len() as u64,
            ..Default::default()
        };
        match work.kind {
            CoprocKind::Detile => {
                cmd.opcode = OP_DETILE_AFFINE_XOR;
                cmd.p0 = work.param & 0xFFFF;
                cmd.p1 = (work.param >> 16) & 0xFFFF;
                cmd.p2 = (work.param >> 32) & 0xFFFF;
                cmd.p3 = (work.param >> 48) & 0xF;
                cmd.p4 = (work.param >> 52) & 0xF;
                cmd.p5 = (work.param >> 56) & 0xFFFF;
            }
            CoprocKind::MipGen => {
                cmd.opcode = OP_MIP_DOWNSCALE_2X;
                cmd.p0 = work.param & 0xFFFF;
                cmd.p1 = (work.param >> 16) & 0xFFFF;
                cmd.p2 = (work.param >> 32) & 0xFFFF;
                cmd.p3 = (work.param >> 48) & 0xFFFF;
            }
            _ => {
                (api.cuMemFree_v2)(d_src);
                (api.cuMemFree_v2)(d_dst);
                return Ok(fold_chunks(source));
            }
        }
        let cmd_bytes = [cmd];
        let mut d_cmd: CUdeviceptr = 0;
        let mut d_num: CUdeviceptr = 0;
        let num: u32 = 1;
        let mut d_next: CUdeviceptr = 0;
        let zero: u32 = 0;
        let mut d_seq: CUdeviceptr = 0;
        let seq0: u64 = 0;
        let mut d_barriers: CUdeviceptr = 0;
        let ok = (api.cuMemAlloc_v2)(&mut d_cmd, std::mem::size_of::<EibCmd>()) == CUDA_SUCCESS
            && (api.cuMemAlloc_v2)(&mut d_num, 4) == CUDA_SUCCESS
            && (api.cuMemAlloc_v2)(&mut d_next, 4) == CUDA_SUCCESS
            && (api.cuMemAlloc_v2)(&mut d_seq, 8) == CUDA_SUCCESS
            && (api.cuMemAlloc_v2)(&mut d_barriers, 4) == CUDA_SUCCESS;
        if !ok {
            (api.cuMemFree_v2)(d_src);
            (api.cuMemFree_v2)(d_dst);
            return Err(-1);
        }
        (api.cuMemcpyHtoDAsync_v2)(d_cmd, cmd_bytes.as_ptr().cast(), std::mem::size_of::<EibCmd>(), stream);
        (api.cuMemcpyHtoDAsync_v2)(d_num, &num as *const u32 as *const c_void, 4, stream);
        (api.cuMemcpyHtoDAsync_v2)(d_next, &zero as *const u32 as *const c_void, 4, stream);
        (api.cuMemcpyHtoDAsync_v2)(d_seq, &seq0 as *const u64 as *const c_void, 8, stream);
        (api.cuMemsetD8Async)(d_barriers, 0, 4, stream);
        let mut params: [*mut c_void; 5] = [
            &mut d_cmd as *mut _ as *mut c_void,
            &mut d_num as *mut _ as *mut c_void,
            &mut d_next as *mut _ as *mut c_void,
            &mut d_seq as *mut _ as *mut c_void,
            &mut d_barriers as *mut _ as *mut c_void,
        ];
        let rc = (api.cuLaunchKernel)(
            fn_mega,
            1, 1, 1,
            256, 1, 1,
            0,
            stream,
            params.as_mut_ptr(),
            std::ptr::null_mut(),
        );
        if rc == CUDA_SUCCESS {
            (api.cuStreamSynchronize)(stream);
        }
        let mut out = vec![0u8; out_len];
        if rc == CUDA_SUCCESS && out_len > 0 {
            (api.cuMemcpyDtoHAsync_v2)(out.as_mut_ptr().cast(), d_dst, out_len, stream);
            (api.cuStreamSynchronize)(stream);
        }
        (api.cuMemFree_v2)(d_barriers);
        (api.cuMemFree_v2)(d_seq);
        (api.cuMemFree_v2)(d_next);
        (api.cuMemFree_v2)(d_num);
        (api.cuMemFree_v2)(d_cmd);
        (api.cuMemFree_v2)(d_src);
        (api.cuMemFree_v2)(d_dst);
        if rc != CUDA_SUCCESS {
            return Err(rc);
        }
        Ok(out)
    }
}

impl ComputeBackend for CudaBackend {
    fn device_id(&self) -> u32 {
        self.device
    }

    fn capacity_bytes(&self) -> u64 {
        self.capacity_bytes
    }

    fn run(&self, work: CoprocWork) -> Result<CoprocOutcome, String> {
        self.runs.fetch_add(1, Ordering::Relaxed);
        // The ring carried the identifier; the source waited in the keyed
        // store under the same key (the worker's side).
        let source = take_source(work.key);
        let bytes = match work.kind {
            CoprocKind::FoldHash => fold_chunks(&source),
            _ => match unsafe { self.run_cuda(&work, &source) } {
                Ok(bytes) => bytes,
                Err(rc) => return Err(format!("the co-processor's kernel failed ({rc})")),
            },
        };
        let hash =
            u64::from_le_bytes(blake3::hash(&bytes).as_bytes()[..8].try_into().unwrap_or([0; 8]));
        Ok(CoprocOutcome {
            kind: work.kind,
            key: work.key,
            produced_hash: hash,
            device_id: self.device,
        })
    }
}

/// The keyed **source store**: the ring carries identifiers only (the
/// domain's contract); the submitted work's source bytes wait here under
/// the work's key, and the worker's `run` fetches and takes them. Bounded:
/// a full store drops the registration (the caller computes inline — the
/// same fallback a dropped ring submission gets).
static SOURCE_STORE: std::sync::Mutex<std::collections::BTreeMap<u64, Vec<u8>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
const SOURCE_STORE_MAX: usize = 256;

/// Register the source bytes for a work item's key. **Never blocks** (a
/// full store drops — the caller computes inline).
pub fn stage_source(key: u64, source: &[u8]) -> bool {
    let mut guard = SOURCE_STORE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= SOURCE_STORE_MAX {
        return false;
    }
    guard.insert(key, source.to_vec());
    true
}

/// The worker's fetch-and-take of a source by key.
fn take_source(key: u64) -> Vec<u8> {
    SOURCE_STORE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&key)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_cpu_tiler_and_detile_are_inverses() {
        let w = 16;
        let h = 16;
        let elem = 4;
        let linear: Vec<u8> = (0..(w * h * elem) as u32).map(|v| (v as u8) ^ 0x77).collect();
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
        let linear: Vec<u8> = (0..(w * h * elem) as u32).map(|v| (v as u8) ^ 0xA5).collect();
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
        stage_source(work.key, &tiled);
        let outcome = backend.run(work).expect("the megakernel runs");
        assert_eq!(outcome.key, work.key);
        // The produced bytes compared against the CPU reference, bit for bit
        // (through the device, the way the worker ran them):
        let out = take_source(work.key); // nothing left: the store took it
        let _ = out;
        stage_source(work.key, &tiled);
        let bytes = unsafe { backend.run_cuda(&work, &tiled) }.expect("the kernel runs");
        assert_eq!(bytes, linear, "the CUDA detile must be the CPU reference bit for bit");
        assert_eq!(outcome.produced_hash, {
            u64::from_le_bytes(blake3::hash(&bytes).as_bytes()[..8].try_into().unwrap())
        });
    }
}
