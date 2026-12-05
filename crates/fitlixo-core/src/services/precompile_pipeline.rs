//! `precompile_pipeline.rs` — the full precompile/preprocess pipeline:
//! the shader norma (retro_compile), the BVH trees (the pre-compiled
//! arrays the title ships), the BCPack depack, and the NVENC/HEVC/AV1
//! audio/video decode — ALL via CUDA on the available GPUs, with the
//! PRIMARY GPU dedicated to the game and the SECONDARY GPU (if any)
//! dedicated to the ENTIRE pre-processing pipeline (the AOT and the
//! JIT). With NO second GPU, the primary runs the optimized precompile
//! in the gaps — and the results MUST be bit-identical to the DXIL
//! compiler's output (the norma verify is the bit-identity check).
//!
//! The hardware acceleration stack (the user's spec):
//!   - CUDA: the fold, the depack, the hashing (the int kernels)
//!   - OptiX (if present): the BVH acceleration structure rebuilds
//!   - NVENC/HEVC/AV1 (if present): the video decode offload
//!   - the integrated GPU (if present): the extra compute for the
//!     pre-processing (the optional third device)
//!
//! The wizard onboarding: the toolset detection (nvcc, the CUDA
//! toolkit, the OptiX SDK, NVENC) integrated NATIVELY into Step 5
//! (the Install / Verify Dependencies) — the config-as-data, no env
//! vars.
//!
//! Zero floats on the state paths; the decode outputs are the buffers.

use serde::{Deserialize, Serialize};

/// The detected hardware capabilities (the wizard's Step 5 data).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareCaps {
    /// The CUDA toolkit available (nvcc present).
    pub cuda_toolkit: bool,
    /// The OptiX SDK available (the BVH acceleration).
    pub optix_available: bool,
    /// NVENC available (the NVIDIA encode hardware).
    pub nvenc_available: bool,
    /// AV1 decode available (the NVIDIA Turing+).
    pub av1_decode_available: bool,
    /// The GPU inventory: (device_id, vram_mb, is_primary).
    pub gpus: Vec<GpuInfo>,
    /// The BCPack depack via CUDA (the int kernels).
    pub bcpack_cuda: bool,
}

/// One GPU in the system.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuInfo {
    pub device_id: u32,
    pub vram_mb: u64,
    pub is_primary: bool,
    pub sm_major: u32,
    pub sm_minor: u32,
}

/// The pipeline role assignment: the PRIMARY runs the game, the
/// SECONDARY runs the entire pre-processing (or the primary runs the
/// pre-processing in the gaps if there is no secondary).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PipelineRole {
    /// The game renders on this GPU (the primary only).
    GameRender,
    /// The pre-processing pipeline: the shaders, the BVHs, the BCPack,
    /// the video decode (the secondary if present, else the primary in
    /// the gaps).
    PreProcess,
    /// The extra compute (the integrated GPU if plugged in).
    ExtraCompute,
}

/// The pipeline plan: which GPU does what (the config-as-data).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelinePlan {
    /// The assignments: the GPU → the role.
    pub assignments: Vec<(u32, PipelineRole)>,
    /// The primary device (the game render).
    pub primary_device: u32,
    /// The pre-process device (the secondary, or the primary in the gaps).
    pub preprocess_device: u32,
    /// The extra compute device (the integrated, if present).
    pub extra_device: Option<u32>,
    /// Whether the plan uses a dedicated second GPU (the optimization
    /// is drastic: the primary is free for the game).
    pub has_dedicated_preprocess: bool,
}

/// Build the pipeline plan from the detected GPUs. The PRIMARY GPU runs
/// the game; the SECONDARY GPU (if present) runs the ENTIRE
/// pre-processing; the integrated GPU (if present) takes the extra
/// compute; with NO second GPU, the primary runs the pre-compile in
/// the gaps (the optimized precompile is even more important).
pub fn build_pipeline_plan(gpus: &[GpuInfo]) -> PipelinePlan {
    let primary = gpus
        .iter()
        .find(|g| g.is_primary)
        .map(|g| g.device_id)
        .unwrap_or(0);
    let secondary = gpus.iter().find(|g| !g.is_primary).map(|g| g.device_id);
    let integrated = gpus.iter().find(|g| g.is_integrated()).map(|g| g.device_id);

    let (preprocess, has_dedicated) = match secondary {
        Some(dev) => (dev, true),
        None => (primary, false),
    };

    let mut assignments = vec![(primary, PipelineRole::GameRender)];
    if has_dedicated {
        assignments.push((preprocess, PipelineRole::PreProcess));
    } else {
        assignments.push((primary, PipelineRole::PreProcess)); // the gaps
    }
    if let Some(extra) = integrated {
        assignments.push((extra, PipelineRole::ExtraCompute));
    }

    PipelinePlan {
        assignments,
        primary_device: primary,
        preprocess_device: preprocess,
        extra_device: integrated,
        has_dedicated_preprocess: has_dedicated,
    }
}

impl GpuInfo {
    /// The integrated GPU detection: the NVIDIA integrated is rare —
    /// the check: the vram < 2 GB and the device_id != the primary.
    pub fn is_integrated(&self) -> bool {
        self.vram_mb < 2048 && !self.is_primary
    }
}

// ---- the bit-identity: the norma MUST match the DXIL compiler's output ----

/// The bit-identity check: the norma computed from the fold MUST match
/// the norma computed from the DXIL-compiled output (the same chunks,
/// the same fold → the bit-identical result). This is the CONTRACT: the
/// accelerated path produces the SAME bytes as the compiler path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BitIdentityCheck {
    /// The norma from the accelerated (CUDA fold) path.
    pub accelerated_norma: u64,
    /// The norma from the DXIL compiler path (the reference).
    pub compiler_norma: u64,
    /// The verdict: the paths are bit-identical.
    pub bit_identical: bool,
}

pub fn verify_bit_identity(accelerated: u64, compiler: u64) -> BitIdentityCheck {
    BitIdentityCheck {
        accelerated_norma: accelerated,
        compiler_norma: compiler,
        bit_identical: accelerated == compiler,
    }
}

// ---- the BCPack depack via CUDA ----

/// The BCPack depack task: the compressed BCn blocks → the linear
/// RGBA buffers (the CUDA int kernels — the CPU never touches the
/// bulk decode).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BCPackTask {
    /// The compressed block size (the BCn source).
    pub compressed_bytes: u64,
    /// The decompressed size (the RGBA target).
    pub decompressed_bytes: u64,
    /// The BC format (1..7: the BC1..BC7).
    pub bc_format: u8,
    /// The device that handles this task (from the pipeline plan).
    pub device_id: u32,
}

/// The BCPack plan: the tasks assigned to the pre-process device (the
/// secondary GPU if present — the depack is the HEAVIEST pre-process
/// workload and the CUDA int kernels are the fastest path).
pub fn plan_bcpack_tasks(
    tasks: &[BCPackTask],
    preprocess_device: u32,
    extra_device: Option<u32>,
) -> Vec<BCPackTask> {
    let mut assigned = Vec::new();
    for (i, task) in tasks.iter().enumerate() {
        let device = if let Some(extra) = extra_device {
            // Round-robin: the even tasks to the pre-process, the odd to
            // the extra compute.
            if i % 2 == 0 { preprocess_device } else { extra }
        } else {
            preprocess_device
        };
        assigned.push(BCPackTask {
            device_id: device,
            ..task.clone()
        });
    }
    assigned
}

// ---- the video/audio decode via NVENC/HEVC/AV1 ----

/// The media decode task: the video (NVDEC/AV1) or the audio (the
/// DSP offload) offloaded to the NVIDIA hardware.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaDecodeTask {
    /// The codec: 0 = H264 (NVDEC), 1 = HEVC (NVDEC), 2 = AV1 (Turing+).
    pub codec: u8,
    /// The bytes of the compressed stream.
    pub compressed_bytes: u64,
    /// The device from the pipeline plan.
    pub device_id: u32,
    /// The media type: 0 = video, 1 = audio.
    pub media_type: u8,
}

/// The media decode plan: the tasks to the primary GPU's NVDEC (the
/// decode does NOT use the shader units — it can run DURING the game
/// without stealing the GPU time from the render).
pub fn plan_media_decode(
    tasks: &[MediaDecodeTask],
    caps: &HardwareCaps,
    primary_device: u32,
) -> Vec<MediaDecodeTask> {
    tasks
        .iter()
        .map(|task| {
            let device = if caps.nvenc_available || caps.av1_decode_available {
                primary_device // the NVDEC is a dedicated block on the GPU
            } else {
                task.device_id // the CPU fallback
            };
            MediaDecodeTask {
                device_id: device,
                ..task.clone()
            }
        })
        .collect()
}

// ---- the wizard onboarding: the toolset detection (Step 5) ----

/// The toolset verification: what the wizard's Step 5 checks (the
/// config-as-data, no env vars).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolsetStatus {
    pub nvcc_path: Option<String>,
    pub cuda_toolkit_version: Option<String>,
    pub optix_sdk_path: Option<String>,
    pub nvenc_dll_present: bool,
    pub av1_codec_supported: bool,
    pub missing_for_full_pipeline: Vec<String>,
}

/// The toolset check: what is missing for the FULL hardware pipeline.
pub fn check_toolset(caps: &HardwareCaps, toolset: &ToolsetStatus) -> Vec<String> {
    let mut missing = Vec::new();
    if !caps.cuda_toolkit {
        missing.push("CUDA Toolkit (nvcc) — the shader fold & the BCPack kernels".into());
    }
    if caps.optix_available && toolset.optix_sdk_path.is_none() {
        missing.push("OptiX SDK path — the BVH acceleration rebuilds".into());
    }
    if !caps.nvenc_available {
        missing.push("NVENC — the video decode offload (the NVIDIA GPU required)".into());
    }
    if !caps.av1_decode_available {
        missing.push("AV1 decode — the Turing+ NVIDIA GPU (or the CPU fallback)".into());
    }
    missing
}

/// Parse `"7.5"` into `(7, 5)`; `"0"`/`"-"`/garbage → `(0, 0)`.
fn parse_compute_cap(cap: &str) -> (u32, u32) {
    let mut parts = cap.split('.');
    let major = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    (major, minor)
}

/// Build the pipeline view from the launcher's existing probes: the device
/// inventory (`detect_devices`) and the CUDA UVA report (`probe_cuda_uma`).
/// No new OS probe; `nvcc`/OptiX paths are build-time only and stay `None`.
pub fn caps_from_probe(
    devices: &[crate::domain::coprocessor::CoprocDevice],
    cuda: &crate::services::cuda_uma::CudaUmaReport,
) -> HardwareCaps {
    let (sm_major, sm_minor) = parse_compute_cap(&cuda.compute_cap);
    let nvidia = cuda.cuda_driver_present;
    HardwareCaps {
        cuda_toolkit: nvidia,
        optix_available: false,
        nvenc_available: nvidia,
        av1_decode_available: sm_major > 7 || (sm_major == 7 && sm_minor >= 5),
        gpus: devices
            .iter()
            .map(|d| GpuInfo {
                device_id: d.device_id,
                vram_mb: d.vram_mb,
                is_primary: d.is_primary,
                sm_major,
                sm_minor,
            })
            .collect(),
        bcpack_cuda: nvidia,
    }
}

/// The toolset status from the same probes; the missing list is filled from
/// [`check_toolset`].
pub fn toolset_from_probe(cuda: &crate::services::cuda_uma::CudaUmaReport) -> ToolsetStatus {
    let (sm_major, sm_minor) = parse_compute_cap(&cuda.compute_cap);
    ToolsetStatus {
        nvcc_path: None,
        cuda_toolkit_version: None,
        optix_sdk_path: None,
        nvenc_dll_present: cuda.cuda_driver_present,
        av1_codec_supported: sm_major > 7 || (sm_major == 7 && sm_minor >= 5),
        missing_for_full_pipeline: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu_primary() -> GpuInfo {
        GpuInfo {
            device_id: 0,
            vram_mb: 6144,
            is_primary: true,
            sm_major: 7,
            sm_minor: 5,
        }
    }

    fn gpu_secondary() -> GpuInfo {
        GpuInfo {
            device_id: 1,
            vram_mb: 4096,
            is_primary: false,
            sm_major: 6,
            sm_minor: 1,
        }
    }

    #[test]
    fn the_dedicated_secondary_takes_the_entire_preprocess() {
        let gpus = vec![gpu_primary(), gpu_secondary()];
        let plan = build_pipeline_plan(&gpus);
        assert!(plan.has_dedicated_preprocess);
        assert_eq!(plan.primary_device, 0);
        assert_eq!(plan.preprocess_device, 1);
        assert_eq!(plan.assignments.len(), 2);
    }

    #[test]
    fn the_no_secondary_falls_back_to_the_primary_gaps() {
        let gpus = vec![gpu_primary()];
        let plan = build_pipeline_plan(&gpus);
        assert!(!plan.has_dedicated_preprocess);
        assert_eq!(plan.preprocess_device, 0);
        // Both roles on the primary (the gaps between the frames).
        assert!(plan.assignments.contains(&(0, PipelineRole::GameRender)));
        assert!(plan.assignments.contains(&(0, PipelineRole::PreProcess)));
    }

    #[test]
    fn the_bit_identity_is_the_contract() {
        let check = verify_bit_identity(0xABCD, 0xABCD);
        assert!(check.bit_identical);
        let check = verify_bit_identity(0xABCD, 0xABCE);
        assert!(!check.bit_identical);
    }

    #[test]
    fn the_bcpack_tasks_round_robin_across_the_gpus() {
        let tasks: Vec<BCPackTask> = (0..6)
            .map(|i| BCPackTask {
                compressed_bytes: 1000 + i,
                decompressed_bytes: 4000 + i,
                bc_format: 7,
                device_id: 0,
            })
            .collect();
        let assigned = plan_bcpack_tasks(&tasks, 1, Some(2));
        assert_eq!(assigned.len(), 6);
        // The round-robin: even → the pre-process, odd → the extra.
        assert_eq!(assigned[0].device_id, 1);
        assert_eq!(assigned[1].device_id, 2);
        assert_eq!(assigned[2].device_id, 1);
    }

    #[test]
    fn the_bcpack_all_tasks_on_the_preprocess_without_extra() {
        let tasks: Vec<BCPackTask> = (0..4)
            .map(|_i| BCPackTask {
                compressed_bytes: 1000,
                decompressed_bytes: 4000,
                bc_format: 7,
                device_id: 0,
            })
            .collect();
        let assigned = plan_bcpack_tasks(&tasks, 1, None);
        for t in &assigned {
            assert_eq!(t.device_id, 1);
        }
    }

    #[test]
    fn the_media_decode_goes_to_the_nvdec_block() {
        let caps = HardwareCaps {
            cuda_toolkit: true,
            optix_available: false,
            nvenc_available: true,
            av1_decode_available: true,
            gpus: vec![gpu_primary()],
            bcpack_cuda: true,
        };
        let tasks = vec![MediaDecodeTask {
            codec: 2, // AV1
            compressed_bytes: 1_000_000,
            device_id: 0,
            media_type: 0, // video
        }];
        let planned = plan_media_decode(&tasks, &caps, 0);
        assert_eq!(planned[0].device_id, 0); // the NVDEC block
    }

    #[test]
    fn the_toolset_reports_the_missing_for_the_full_pipeline() {
        let caps = HardwareCaps {
            cuda_toolkit: false,
            optix_available: true,
            nvenc_available: false,
            av1_decode_available: false,
            gpus: vec![gpu_primary()],
            bcpack_cuda: false,
        };
        let toolset = ToolsetStatus {
            nvcc_path: None,
            cuda_toolkit_version: None,
            optix_sdk_path: None,
            nvenc_dll_present: false,
            av1_codec_supported: false,
            missing_for_full_pipeline: Vec::new(),
        };
        let missing = check_toolset(&caps, &toolset);
        assert!(missing.len() >= 3); // the CUDA, the NVENC, the AV1
    }

    #[test]
    fn the_integrated_gpu_takes_the_extra_compute() {
        let gpus = vec![
            gpu_primary(),
            gpu_secondary(),
            GpuInfo {
                device_id: 2,
                vram_mb: 1024,
                is_primary: false,
                sm_major: 7,
                sm_minor: 5,
            },
        ];
        let plan = build_pipeline_plan(&gpus);
        assert_eq!(plan.extra_device, Some(2));
        assert!(plan.assignments.contains(&(2, PipelineRole::ExtraCompute)));
    }
}
