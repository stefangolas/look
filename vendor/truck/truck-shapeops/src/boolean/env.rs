//! Typed runtime environment configuration for `truck-shapeops`.

#![deny(clippy::unwrap_used)]

/// Typed snapshot of `truck-shapeops` runtime environment flags.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KernelEnv {
    /// Whether `LOOK_DIAG` is set.
    pub(crate) look_diag: bool,
    /// Whether `LOOK_PROVENANCE` is set.
    pub(crate) look_provenance: bool,
}

impl KernelEnv {
    /// Reads the current configuration from process environment variables.
    pub(crate) fn from_env() -> Self {
        Self {
            look_diag: truck_base::env::parse_flag("LOOK_DIAG"),
            look_provenance: truck_base::env::parse_flag("LOOK_PROVENANCE"),
        }
    }
}

/// Returns the active [`KernelEnv`].
pub(crate) fn current() -> KernelEnv {
    KernelEnv::from_env()
}

/// Returns the configured `LOOK_DIAG` log path, if set.
pub(crate) fn diag_path() -> Option<std::ffi::OsString> {
    std::env::var_os("LOOK_DIAG")
}
