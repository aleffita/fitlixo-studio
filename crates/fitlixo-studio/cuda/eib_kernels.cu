// FitLixo EIB kernels. The command ABI mirrors cuda_worker.rs::EibCmd.
// This version contains byte-exact affine-XOR tiling, RGBA8 2x downscale, and
// the runtime's wrapping u64 fold. Console XG swizzles require their layout
// parameters and are intentionally not routed through affine-XOR tiling.

#include <stdint.h>

typedef unsigned char u8;
typedef unsigned int u32;
typedef unsigned long long u64;

struct __align__(16) EibCmd {
    u32 opcode;
    u32 flags;
    u64 seq;
    u64 src_ptr;
    u64 dst_ptr;
    u64 aux0_ptr;
    u64 aux1_ptr;
    u32 p0, p1, p2, p3, p4, p5, p6, p7, p8, p9, p10, p11;
    u64 extra64_0;
    u64 extra64_1;
};

static __device__ __forceinline__ u8* device_ptr(u64 p) {
    return reinterpret_cast<u8*>(static_cast<uintptr_t>(p));
}

static __device__ __forceinline__ void detile_affine_xor(const EibCmd& c) {
    const u32 x = blockIdx.x * blockDim.x + threadIdx.x;
    const u32 w = c.p0;
    const u32 h = c.p1;
    const u32 elem = c.p2;
    const u32 tw_log2 = c.p3;
    const u32 th_log2 = c.p4;
    const u32 pipe_xor = c.p5;
    if (x >= w * h || elem == 0 || tw_log2 >= 16 || th_log2 >= 16) return;

    const u32 tw = 1u << tw_log2;
    const u32 th = 1u << th_log2;
    const u32 tile_elems = tw * th;
    const u32 tiles_per_row = (w + tw - 1) / tw;
    const u32 px = x % w;
    const u32 py = x / w;
    const u32 tile = (py / th) * tiles_per_row + (px / tw);
    const u32 local = ((py & (th - 1)) << tw_log2) | (px & (tw - 1));
    const u32 swizzled = local ^ (pipe_xor & (tile_elems - 1));
    const u64 src_at = (static_cast<u64>(tile) * tile_elems + swizzled) * elem;
    const u64 dst_at = static_cast<u64>(x) * elem;
    const u64 src_len = c.extra64_0;
    const u64 dst_len = c.extra64_1;
    const u8* src = device_ptr(c.src_ptr);
    u8* dst = device_ptr(c.dst_ptr);
    for (u32 b = 0; b < elem; ++b) {
        if (src_at + b < src_len && dst_at + b < dst_len) dst[dst_at + b] = src[src_at + b];
    }
}

static __device__ __forceinline__ void mip_downscale_rgba8(const EibCmd& c) {
    const u32 dst_index = blockIdx.x * blockDim.x + threadIdx.x;
    const u32 src_w = c.p0;
    const u32 src_h = c.p1;
    const u32 dst_w = c.p2;
    const u32 dst_h = c.p3;
    if (dst_index >= dst_w * dst_h) return;
    const u32 x = dst_index % dst_w;
    const u32 y = dst_index / dst_w;
    const u32 x0 = x * 2;
    const u32 y0 = y * 2;
    const u8* src = device_ptr(c.src_ptr);
    u8* dst = device_ptr(c.dst_ptr);
    const u64 src_len = c.extra64_0;
    const u64 dst_len = c.extra64_1;
    for (u32 channel = 0; channel < 4; ++channel) {
        u32 sum = 0;
        u32 count = 0;
        for (u32 dy = 0; dy < 2; ++dy) {
            for (u32 dx = 0; dx < 2; ++dx) {
                const u32 sx = x0 + dx;
                const u32 sy = y0 + dy;
                if (sx >= src_w || sy >= src_h) continue;
                const u64 at = (static_cast<u64>(sy) * src_w + sx) * 4 + channel;
                if (at < src_len) {
                    sum += src[at];
                    ++count;
                }
            }
        }
        const u64 out_at = static_cast<u64>(dst_index) * 4 + channel;
        if (count != 0 && out_at < dst_len) dst[out_at] = static_cast<u8>(sum / count);
    }
}

static __device__ __forceinline__ void fold_u64_chunks(const EibCmd& c) {
    if (blockIdx.x != 0 || threadIdx.x != 0 || c.extra64_1 < 8) return;
    const u8* src = device_ptr(c.src_ptr);
    u8* dst = device_ptr(c.dst_ptr);
    const u64 count = c.extra64_0 / 8;
    u64 acc = 0;
    for (u64 i = 0; i < count; ++i) {
        u64 value = 0;
        #pragma unroll
        for (u32 byte = 0; byte < 8; ++byte) {
            value |= static_cast<u64>(src[i * 8 + byte]) << (byte * 8);
        }
        acc = (acc + value) * 0x9e3779b97f4a7c15ull;
    }
    #pragma unroll
    for (u32 byte = 0; byte < 8; ++byte) dst[byte] = static_cast<u8>(acc >> (byte * 8));
}

// The launcher Engram fingerprint batch and the P61 shader norma. These
// mirror fitlixo-core's EngramFingerprint::compute and fold_shaders; the P61
// fold bases arrive from the host, so the labels live in one place.

static constexpr u64 P61 = (1ull << 61) - 1ull;

static __device__ __forceinline__ u64 fp_add(u64 a, u64 b) {
    u64 s = a + b;
    if (s >= P61) s -= P61;
    return s;
}

static __device__ __forceinline__ u64 fp_mul(u64 a, u64 b) {
    const u64 lo64 = a * b;
    const u64 hi64 = __umul64hi(a, b);
    const u64 lo = lo64 & P61;
    const u64 mid = ((lo64 >> 61) | (hi64 << 3)) & P61;
    const u64 hi = hi64 >> 58;
    u64 r = fp_add(lo, mid);
    r = fp_add(r, (hi * 8ull) & P61);
    if (r >= P61) r -= P61;
    return r & P61;
}

static __device__ __forceinline__ void engram_fingerprint(u8 domain, const u8* payload, u64 len, u64 meta, u64* out_h1, u64* out_h2) {
    u64 h1 = 0xcbf29ce484222325ull ^ static_cast<u64>(domain);
    u64 r1 = 1, r2 = 1, r3 = 1;
    u64 step = len > 4096 ? (len / 256) : 1;
    if (step == 0) step = 1;
    for (u64 i = 0; i < len; i += step) {
        const u64 b = payload[i];
        h1 ^= b;
        h1 *= 0x1000000001b3ull;
        r1 = (r1 * 257ull + b + 1ull) % 65521ull;
        r2 = (r2 * 263ull + b + 3ull) % 65519ull;
        r3 = (r3 * 269ull + b + 5ull) % 65497ull;
    }
    h1 ^= meta ^ (len << 32);
    h1 *= 0x9e3779b97f4a7c15ull;
    const u64 h2 = (r1 << 32) ^ (r2 << 16) ^ r3 ^ meta ^ static_cast<u64>(domain);
    *out_h1 = h1;
    *out_h2 = h2;
}

static __device__ __forceinline__ u64 p61_fold_term(u64 chunk, u64 base_a, u64 base_b) {
    u8 bytes[8];
    #pragma unroll
    for (u32 i = 0; i < 8; ++i) bytes[i] = static_cast<u8>(chunk >> (i * 8));
    u64 h1, h2;
    engram_fingerprint(2, bytes, 8, 8, &h1, &h2);
    return fp_add(fp_mul((h1 ^ h2) & P61, base_a), fp_mul(chunk, base_b));
}

// One thread per record. Source: `count` u64 metas, `count` u64 lengths,
// `count` u64 domains, then the concatenated payloads. Output: h1, h2 per
// record, interleaved.
extern "C" __global__ void fitlixo_engram_batch_v1(
    const EibCmd* commands,
    const u32* command_count,
    u32* next_command,
    u64* sequence,
    u32* barriers) {
    (void)next_command;
    (void)sequence;
    (void)barriers;
    if (*command_count == 0) return;
    const EibCmd c = commands[0];
    const u32 rec = blockIdx.x * blockDim.x + threadIdx.x;
    const u32 count = c.p0;
    if (rec >= count) return;
    const u8* src = device_ptr(c.src_ptr);
    const u64* metas = reinterpret_cast<const u64*>(src);
    const u64* lens = metas + count;
    const u64* domains = lens + count;
    const u8* blob = src + static_cast<u64>(count) * 24ull;
    u64 off = 0;
    for (u32 i = 0; i < rec; ++i) off += lens[i];
    u64 h1, h2;
    engram_fingerprint(static_cast<u8>(domains[rec]), blob + off, lens[rec], metas[rec], &h1, &h2);
    u64* dst = reinterpret_cast<u64*>(device_ptr(c.dst_ptr));
    dst[2ull * rec] = h1;
    dst[2ull * rec + 1] = h2;
}

// Source: base_a, base_b (two u64), then the chunks. Each CTA reduces 256
// chunks to a partial at aux0_ptr; fitlixo_p61_finish_v1 reduces the partials
// to the scalar at dst_ptr. Both launches share one stream, in order.
extern "C" __global__ void fitlixo_p61_partials_v1(
    const EibCmd* commands,
    const u32* command_count,
    u32* next_command,
    u64* sequence,
    u32* barriers) {
    (void)next_command;
    (void)sequence;
    (void)barriers;
    if (*command_count == 0) return;
    const EibCmd c = commands[0];
    const u64* src = reinterpret_cast<const u64*>(device_ptr(c.src_ptr));
    const u64 base_a = src[0];
    const u64 base_b = src[1];
    const u64* chunks = src + 2;
    const u64 count = c.extra64_0 / 8 - 2;
    __shared__ u64 sums[256];
    const u32 tid = threadIdx.x;
    const u64 i = static_cast<u64>(blockIdx.x) * blockDim.x + tid;
    sums[tid] = i < count ? p61_fold_term(chunks[i], base_a, base_b) : 0ull;
    __syncthreads();
    for (u32 s = blockDim.x / 2; s != 0; s >>= 1) {
        if (tid < s) sums[tid] = fp_add(sums[tid], sums[tid + s]);
        __syncthreads();
    }
    if (tid == 0) reinterpret_cast<u64*>(device_ptr(c.aux0_ptr))[blockIdx.x] = sums[0];
}

extern "C" __global__ void fitlixo_p61_finish_v1(
    const EibCmd* commands,
    const u32* command_count,
    u32* next_command,
    u64* sequence,
    u32* barriers) {
    (void)next_command;
    (void)sequence;
    (void)barriers;
    if (*command_count == 0 || blockIdx.x != 0) return;
    const EibCmd c = commands[0];
    const u64* partials = reinterpret_cast<const u64*>(device_ptr(c.aux0_ptr));
    const u32 n = c.p4;
    __shared__ u64 sums[256];
    const u32 tid = threadIdx.x;
    u64 local = 0;
    for (u32 i = tid; i < n; i += blockDim.x) local = fp_add(local, partials[i]);
    sums[tid] = local;
    __syncthreads();
    for (u32 s = blockDim.x / 2; s != 0; s >>= 1) {
        if (tid < s) sums[tid] = fp_add(sums[tid], sums[tid + s]);
        __syncthreads();
    }
    if (tid == 0) reinterpret_cast<u64*>(device_ptr(c.dst_ptr))[0] = sums[0];
}

extern "C" __global__ void fitlixo_eib_megakernel_v1(
    const EibCmd* commands,
    const u32* command_count,
    u32* next_command,
    u64* sequence,
    u32* barriers) {
    // A launch describes exactly one work item; every CTA shares the command
    // while its linear thread range remains disjoint. The remaining arguments
    // keep the established ABI for the bounded command batch protocol.
    if (*command_count == 0) return;
    (void)next_command;
    (void)sequence;
    const EibCmd command = commands[0];
    if (command.opcode == 1) {
        detile_affine_xor(command);
    } else if (command.opcode == 8) {
        mip_downscale_rgba8(command);
    } else if (command.opcode == 9) {
        fold_u64_chunks(command);
    }
    if (threadIdx.x == 0) {
        atomicAdd(barriers, 1u);
    }
}
