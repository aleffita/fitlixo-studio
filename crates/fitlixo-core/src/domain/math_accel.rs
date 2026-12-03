use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::lockfile::RuntimeBackend;

/// 2:1 surgical norm dyadic shell profile for host memory & commit stability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DyadicShellProfile {
    pub d: i64,
    pub a: i64,
    pub eta2: i64,
    pub enstrophy: i64,
    pub stretching: i64,
    pub dissipation: i64,
}

impl DyadicShellProfile {
    #[inline]
    pub const fn eff_inv(&self) -> i64 {
        self.a + (self.d - self.eta2) - (self.d + 2)
    }

    #[inline]
    pub const fn recomp_step(&self) -> Self {
        let a_next = if self.eta2 > 0 {
            self.a + 2 * self.eta2
        } else {
            self.a
        };
        let diss_next = self.dissipation + self.stretching;
        let ens_next = self.enstrophy + self.stretching - diss_next;
        Self {
            d: self.d,
            a: a_next,
            eta2: self.eta2,
            enstrophy: ens_next,
            stretching: self.stretching,
            dissipation: diss_next,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LyapunovMemoryController {
    pub profile: DyadicShellProfile,
    pub avail_phys_mb: u64,
    pub avail_commit_mb: u64,
}

impl Default for LyapunovMemoryController {
    fn default() -> Self {
        Self::new()
    }
}

impl LyapunovMemoryController {
    pub const fn new() -> Self {
        Self {
            profile: DyadicShellProfile {
                d: 3,
                a: 6,
                eta2: 2,
                enstrophy: 0,
                stretching: 0,
                dissipation: 4,
            },
            avail_phys_mb: 8192,
            avail_commit_mb: 16384,
        }
    }

    pub fn update(&mut self, avail_phys_mb: u64, avail_commit_mb: u64) {
        self.avail_phys_mb = avail_phys_mb;
        self.avail_commit_mb = avail_commit_mb;
        let min_mb = avail_phys_mb.min(avail_commit_mb);
        let (a, eta2, stretching) = if min_mb < 1024 {
            (2, 4, 8)
        } else if min_mb < 1536 {
            (4, 3, 4)
        } else if min_mb < 2560 {
            (6, 2, 2)
        } else {
            (8, 1, 0)
        };
        self.profile.a = a;
        self.profile.eta2 = eta2;
        self.profile.stretching = stretching;
        if self.profile.eff_inv() < 0 {
            self.profile = self.profile.recomp_step();
        }
    }

    pub fn trim_aggressiveness(&self) -> u8 {
        if self.avail_phys_mb < 1024 || self.avail_commit_mb < 1024 {
            3
        } else if self.avail_phys_mb < 1536 || self.avail_commit_mb < 1536 {
            2
        } else if self.avail_phys_mb < 2560 || self.profile.eff_inv() < 0 {
            1
        } else {
            0
        }
    }

    pub fn recommended_pipeline_workers(&self) -> u32 {
        if self.avail_commit_mb < 26 * 1024 {
            2
        } else if self.avail_commit_mb < 32 * 1024 {
            4
        } else {
            8
        }
    }
}

/// Delayed-GRH 3-prime spectral fingerprint (`p1=65521, p2=65519, p3=65497`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EngramFingerprint {
    pub h1: u64,
    pub h2: u64,
}

impl EngramFingerprint {
    pub fn compute(domain: u8, payload: &[u8], meta: u64) -> Self {
        let mut h1: u64 = 0xcbf2_9ce4_8422_2325 ^ (domain as u64);
        let mut r1: u64 = 1;
        let mut r2: u64 = 1;
        let mut r3: u64 = 1;
        const P1: u64 = 65521;
        const P2: u64 = 65519;
        const P3: u64 = 65497;

        let step = if payload.len() > 4096 {
            (payload.len() / 256).max(1)
        } else {
            1
        };
        let mut i = 0usize;
        while i < payload.len() {
            let b = payload[i] as u64;
            h1 ^= b;
            h1 = h1.wrapping_mul(0x1000_0000_01b3);
            r1 = (r1 * 257 + b + 1) % P1;
            r2 = (r2 * 263 + b + 3) % P2;
            r3 = (r3 * 269 + b + 5) % P3;
            i += step;
        }
        h1 ^= meta ^ ((payload.len() as u64) << 32);
        h1 = h1.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let h2 = (r1 << 32) ^ (r2 << 16) ^ r3 ^ meta ^ (domain as u64);
        Self { h1, h2 }
    }
}

pub type NodeId = usize;
pub const FALSE_NODE: NodeId = 0;
pub const TRUE_NODE: NodeId = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct RobddNode {
    var: u32,
    low: NodeId,
    high: NodeId,
}

pub struct Robdd {
    nodes: Vec<RobddNode>,
    unique_table: HashMap<(u32, NodeId, NodeId), NodeId>,
    ite_cache: HashMap<(NodeId, NodeId, NodeId), NodeId>,
}

impl Default for Robdd {
    fn default() -> Self {
        Self::new()
    }
}

impl Robdd {
    pub fn new() -> Self {
        Self {
            nodes: vec![
                RobddNode {
                    var: u32::MAX,
                    low: 0,
                    high: 0,
                },
                RobddNode {
                    var: u32::MAX,
                    low: 1,
                    high: 1,
                },
            ],
            unique_table: HashMap::new(),
            ite_cache: HashMap::new(),
        }
    }

    fn mk(&mut self, var: u32, low: NodeId, high: NodeId) -> NodeId {
        if low == high {
            return low;
        }
        if let Some(&id) = self.unique_table.get(&(var, low, high)) {
            return id;
        }
        let id = self.nodes.len();
        self.nodes.push(RobddNode { var, low, high });
        self.unique_table.insert((var, low, high), id);
        id
    }

    pub fn var(&mut self, v: u32) -> NodeId {
        self.mk(v, FALSE_NODE, TRUE_NODE)
    }

    pub fn not(&mut self, f: NodeId) -> NodeId {
        self.ite(f, FALSE_NODE, TRUE_NODE)
    }

    pub fn and(&mut self, f: NodeId, g: NodeId) -> NodeId {
        self.ite(f, g, FALSE_NODE)
    }

    pub fn or(&mut self, f: NodeId, g: NodeId) -> NodeId {
        self.ite(f, TRUE_NODE, g)
    }

    pub fn ite(&mut self, f: NodeId, g: NodeId, h: NodeId) -> NodeId {
        if f == TRUE_NODE {
            return g;
        }
        if f == FALSE_NODE {
            return h;
        }
        if g == h {
            return g;
        }
        if g == TRUE_NODE && h == FALSE_NODE {
            return f;
        }
        if let Some(&cached) = self.ite_cache.get(&(f, g, h)) {
            return cached;
        }
        let vf = self.nodes[f].var;
        let vg = self.nodes[g].var;
        let vh = self.nodes[h].var;
        let top = vf.min(vg).min(vh);

        let (fl, fh) = if vf == top {
            (self.nodes[f].low, self.nodes[f].high)
        } else {
            (f, f)
        };
        let (gl, gh) = if vg == top {
            (self.nodes[g].low, self.nodes[g].high)
        } else {
            (g, g)
        };
        let (hl, hh) = if vh == top {
            (self.nodes[h].low, self.nodes[h].high)
        } else {
            (h, h)
        };

        let low = self.ite(fl, gl, hl);
        let high = self.ite(fh, gh, hh);
        let res = self.mk(top, low, high);
        self.ite_cache.insert((f, g, h), res);
        res
    }

    pub fn canonical_hash(&self, f: NodeId) -> u64 {
        let n = self.nodes[f];
        let mut h = 0xcbf2_9ce4_8422_2325u64 ^ (n.var as u64);
        h = h.wrapping_mul(0x1000_0000_01b3) ^ (n.low as u64);
        h = h.wrapping_mul(0x1000_0000_01b3) ^ (n.high as u64);
        h ^ (h >> 33)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileStatStamp {
    pub size: u64,
    pub mtime_secs: u64,
}

impl FileStatStamp {
    pub fn from_path(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        let mtime_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Some(Self {
            size: meta.len(),
            mtime_secs,
        })
    }
}

/// O(1) Smart Boot Certification Lock (`~/.fitlixo/prep-manifest.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrepManifest {
    pub schema_version: u32,
    pub runtime: RuntimeBackend,
    pub runtime_exe_stamp: FileStatStamp,
    pub package_exe_stamp: FileStatStamp,
    pub profile_robdd_hash: u64,
    pub certified_at: DateTime<Utc>,
}

impl PrepManifest {
    pub fn default_path(fitlixo_home: &Path) -> std::path::PathBuf {
        fitlixo_home.join("prep-manifest.json")
    }

    pub fn certify(
        runtime: RuntimeBackend,
        runtime_exe: &Path,
        package_exe: &Path,
        profile_robdd_hash: u64,
    ) -> Option<Self> {
        let runtime_exe_stamp = FileStatStamp::from_path(runtime_exe)?;
        let package_exe_stamp = FileStatStamp::from_path(package_exe)?;
        Some(Self {
            schema_version: 1,
            runtime,
            runtime_exe_stamp,
            package_exe_stamp,
            profile_robdd_hash,
            certified_at: Utc::now(),
        })
    }

    pub fn is_certified_up_to_date(
        &self,
        runtime: RuntimeBackend,
        runtime_exe: &Path,
        package_exe: &Path,
        profile_robdd_hash: u64,
    ) -> bool {
        if self.runtime != runtime || self.profile_robdd_hash != profile_robdd_hash {
            return false;
        }
        let Some(rt) = FileStatStamp::from_path(runtime_exe) else {
            return false;
        };
        let Some(px) = FileStatStamp::from_path(package_exe) else {
            return false;
        };
        rt == self.runtime_exe_stamp && px == self.package_exe_stamp
    }

    pub fn load(path: &Path) -> Option<Self> {
        let raw = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyapunov_stability_across_memory_sweep() {
        let mut ctrl = LyapunovMemoryController::new();
        for mb in [512, 1024, 2048, 8192, 24_576, 36_000, 65_536] {
            ctrl.update(mb, mb);
            assert!(
                ctrl.profile.eff_inv() >= 0,
                "eff_inv must remain >= 0 at {mb} MB"
            );
        }
        ctrl.update(4096, 20_000);
        assert_eq!(ctrl.recommended_pipeline_workers(), 2);
        ctrl.update(16384, 36_000);
        assert_eq!(ctrl.recommended_pipeline_workers(), 8);
    }

    #[test]
    fn robdd_algebraic_laws() {
        let mut bdd = Robdd::new();
        let a = bdd.var(0);
        let b = bdd.var(1);
        let c = bdd.var(2);

        // Commutativity
        assert_eq!(bdd.and(a, b), bdd.and(b, a));
        assert_eq!(bdd.or(a, b), bdd.or(b, a));
        // Associativity
        let ab = bdd.and(a, b);
        let bc = bdd.and(b, c);
        let ab_c = bdd.and(ab, c);
        let a_bc = bdd.and(a, bc);
        assert_eq!(ab_c, a_bc);
        // Idempotence & Involution
        assert_eq!(bdd.and(a, a), a);
        let na_inv = bdd.not(a);
        assert_eq!(bdd.not(na_inv), a);
        // De Morgan: !(a & b) == (!a | !b)
        let lhs = bdd.not(ab);
        let na = bdd.not(a);
        let nb = bdd.not(b);
        let rhs = bdd.or(na, nb);
        assert_eq!(lhs, rhs);
        assert_eq!(bdd.canonical_hash(lhs), bdd.canonical_hash(rhs));
    }

    #[test]
    fn engram_determinism_and_domain_separation() {
        let f1 = EngramFingerprint::compute(1, b"corpus", 7);
        let f2 = EngramFingerprint::compute(1, b"corpus", 7);
        let f3 = EngramFingerprint::compute(2, b"corpus", 7);
        assert_eq!(f1, f2);
        assert_ne!(f1, f3);
    }

    #[test]
    fn prep_manifest_invalidates_on_change() {
        let dir = std::env::temp_dir().join(format!("fitlixo-prep-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rt = dir.join("darner.exe");
        let px = dir.join("title.exe");
        std::fs::write(&rt, b"rt1").unwrap();
        std::fs::write(&px, b"px1").unwrap();

        let m = PrepManifest::certify(RuntimeBackend::Darner, &rt, &px, 99).unwrap();
        assert!(m.is_certified_up_to_date(RuntimeBackend::Darner, &rt, &px, 99));
        assert!(!m.is_certified_up_to_date(RuntimeBackend::XMem, &rt, &px, 99));

        std::fs::write(&rt, b"rt2-updated").unwrap();
        assert!(!m.is_certified_up_to_date(RuntimeBackend::Darner, &rt, &px, 99));

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
