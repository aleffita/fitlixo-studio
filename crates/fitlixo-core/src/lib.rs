#![forbid(unsafe_code)]

pub mod adapters;
pub mod domain;
pub mod ports;
pub mod services;

pub use adapters::OsCommandExecutor;
pub use domain::bindings::KeyBindings;
pub use domain::f1_settings::{F1Preset, F1Settings};
pub use domain::lockfile::{
    DarnerConfig, FitLixoLockfile, RuntimeBackend, ShaderAccelConfig, SourceLayerConfig,
    TrustState, XMemConfig,
};
pub use domain::math_accel::{EngramFingerprint, LyapunovMemoryController, PrepManifest, Robdd};
pub use domain::profile::{
    DlssMode, FrameGenMode, LaunchProfile, PrecompileMode, RayTracingMode, ScalingMode,
};
pub use domain::qr::{LIVEPIX_HANDLE, LIVEPIX_URL, encode_livepix_matrix, livepix_qr_svg};
pub use ports::{CommandExecutor, CommandOutput};
