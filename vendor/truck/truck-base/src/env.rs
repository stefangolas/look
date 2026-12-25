//! Minimal allocation-free environment parsing helpers.

#![deny(clippy::unwrap_used)]

/// Returns `true` when environment variable `name` is set.
pub fn parse_flag(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

/// Parses environment variable `name` as a positive `usize`, falling back to
/// the available parallelism capped at `cap` (or `1` on `wasm32`), and clamping
/// the returned value to at least `1`.
pub fn parse_capped_usize(name: &str, cap: usize) -> usize {
    let mut parsed: Option<usize> = None;
    if let Some(raw) = std::env::var_os(name) {
        if let Some(text) = raw.to_str() {
            parsed = text.parse::<usize>().ok();
        }
    }
    parsed
        .unwrap_or_else(|| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                std::thread::available_parallelism()
                    .map(|count| count.get())
                    .unwrap_or(1)
                    .min(cap)
            }
            #[cfg(target_arch = "wasm32")]
            {
                let _ = cap;
                1
            }
        })
        .max(1)
}
