//! Point provenance (diagnostic only, `LOOK_PROVENANCE=1`): for every named
//! point, the rules that set its NAME and its POSITION, in order, with the
//! distance and the tolerance that decided. The R3 unpaired-cell trace and the
//! R6 assembly trace print the record of each endpoint of a failing cell, so a
//! refusal names its cause ("face 99 splits 59-61 at 0x4e1: named by exit
//! match at 3.82e-3 under tau_in") instead of needing a reconstruction.
//! Decides nothing.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// At most this many events are kept per id (the first ones: the origin).
const PER_ID: usize = 32;

static ON: OnceLock<bool> = OnceLock::new();
static LOG: OnceLock<Mutex<HashMap<u64, Vec<String>>>> = OnceLock::new();

/// Whether provenance is recorded.
pub(crate) fn on() -> bool {
    *ON.get_or_init(|| {
        std::env::var_os("LOOK_PROVENANCE").is_some() || std::env::var_os("LOOK_DIAG").is_some()
    })
}

/// Records one event for `id` (only when on; `what` is built lazily). With
/// the decision log on, the event is also written there as a `note` record.
pub(crate) fn note(id: u64, what: impl FnOnce() -> String) {
    if !on() {
        return;
    }
    let event = what();
    if super::dlog::on() {
        let text = event.clone();
        super::dlog::record("note", "provenance")
            .id(id)
            .text(|| text)
            .emit();
    }
    remember(id, event);
}

/// Adds `event` to the in-memory record of `id` only (the decision log
/// writes its own records and keeps their summary here).
pub(crate) fn remember(id: u64, event: String) {
    if !on() {
        return;
    }
    let log = LOG.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut log) = log.lock() {
        let list = log.entry(id).or_default();
        if list.len() < PER_ID {
            if !list.contains(&event) {
                list.push(event);
            }
        }
    }
}

/// The record of `id`, oldest first, joined (empty when off or unknown).
pub(crate) fn line(id: u64) -> String {
    if !on() {
        return String::new();
    }
    LOG.get()
        .and_then(|log| {
            log.lock().ok().map(|log| {
                log.get(&id)
                    .map(|list| list.join(" | "))
                    .unwrap_or_default()
            })
        })
        .unwrap_or_default()
}

/// A readable name for an identity: its namespace and the fields packed into
/// it (`seed 0x1b9`, `vertex L9:0x90`, `arc 0x186:3`, `local L3 f8 v12`).
pub(crate) fn name(id: u64) -> String {
    use super::nassemble::{LOCAL_ID_BASE, SHARED_ARC_BASE, SHARED_ID_BASE};
    const PROMOTED: u64 = 0x7600_0000_0000_0000;
    if id >= 0x8000_0000_0000_0000 {
        format!("band {:#x}", id & !0x8000_0000_0000_0000)
    } else if id & 0xff00_0000_0000_0000 == PROMOTED {
        let rest = id & !PROMOTED;
        format!("vertex L{}:{:#x}", rest >> 32, rest & 0xffff_ffff)
    } else if id >= 0x6000_0000_0000_0000 {
        format!("triple {:#x}", id - 0x6000_0000_0000_0000)
    } else if id >= SHARED_ARC_BASE {
        let rest = id - SHARED_ARC_BASE;
        format!("arc {:#x}:{}", rest >> 24, rest & 0x00ff_ffff)
    } else if id >= SHARED_ID_BASE {
        format!("seed {:#x}", id - SHARED_ID_BASE)
    } else if id >= LOCAL_ID_BASE {
        let rest = id - LOCAL_ID_BASE;
        format!(
            "local L{} f{} v{}",
            rest >> 40,
            (rest >> 20) & 0x000f_ffff,
            rest & 0x000f_ffff
        )
    } else {
        format!("authored {id:#x}")
    }
}

/// Forgets every record (start of one evaluation).
pub(crate) fn clear() {
    if !on() {
        return;
    }
    if let Some(log) = LOG.get() {
        if let Ok(mut log) = log.lock() {
            log.clear();
        }
    }
}
