//! Typed runtime environment configuration for `truck123d::realize`.

/// Typed snapshot of `truck123d::realize` runtime environment flags.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KernelEnv {
    /// Outer worker thread count for `member_map` (`LOOK_MEMBER_THREADS`, default cap 4).
    pub(crate) look_member_threads: usize,
    /// Whether `LOOK_TABLE_TIMING` is set.
    pub(crate) table_timing: bool,
}

impl KernelEnv {
    /// Reads the current configuration from process environment variables.
    pub(crate) fn from_env() -> Self {
        Self {
            look_member_threads: truck_base::env::parse_capped_usize("LOOK_MEMBER_THREADS", 4),
            table_timing: truck_base::env::parse_flag("LOOK_TABLE_TIMING"),
        }
    }
}

/// Returns the active [`KernelEnv`].
pub(crate) fn current() -> KernelEnv {
    KernelEnv::from_env()
}
