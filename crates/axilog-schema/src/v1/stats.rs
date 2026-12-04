//! The top-level `stats` list: players' attributes over the fight, read from an `.axlog`'s
//! `STAT` section. Present only when the input has a readable `STAT`.
//!
//! Times are EVTC absolute ms, the same base as `entities[].commander.segments`; subtract
//! `encounter.log_start_ms` for encounter-relative values.

use axilog_core::evtc::{StatRow, STAT_KIND_CORE, STAT_KIND_GEAR, STAT_KIND_GEAR_ALT};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct StatOut {
    /// Entity id (index into `entities[]`), or `null` when the row's address is no entity.
    pub entity: Option<u32>,
    /// `core`, `gear`, `gear_alt` or `unknown`.
    pub kind: &'static str,
    /// When the value took effect; the first row per entity and kind is its value at fight
    /// start.
    pub time_ms: u64,
    /// Character level for `core`; 0 for the gear kinds.
    pub level: u16,
    /// The 12 attributes in the game's order (index 1 power ... 7 condition damage, 9
    /// expertise), raw.
    pub attributes: [i16; 12],
}

fn kind_name(k: u8) -> &'static str {
    match k {
        STAT_KIND_CORE => "core",
        STAT_KIND_GEAR => "gear",
        STAT_KIND_GEAR_ALT => "gear_alt",
        _ => "unknown",
    }
}

/// The rows in time order (stable: rows at one time keep their stored order), with addresses
/// mapped through `by_addr` (see [`crate::v1::targets::entity_by_addr`]).
pub fn build_stats(rows: &[StatRow], by_addr: &BTreeMap<u64, u32>) -> Vec<StatOut> {
    let mut out: Vec<StatOut> = rows
        .iter()
        .map(|r| StatOut {
            entity: by_addr.get(&r.agent).copied(),
            kind: kind_name(r.kind),
            time_ms: r.time,
            level: r.level,
            attributes: r.attrs,
        })
        .collect();
    out.sort_by_key(|s| s.time_ms);
    out
}
