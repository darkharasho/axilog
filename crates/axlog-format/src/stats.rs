//! The `STAT` section: players' attributes over a fight.
//!
//! The section is a column table with one row per change, stored with
//! [`Codec::Zstd`](crate::Codec::Zstd): `time` (u64, EVTC time base), `agent` (u64, the address
//! of the agent's `AGNT` row), `kind` (u8, [`STAT_KIND_CORE`], [`STAT_KIND_GEAR`] or
//! [`STAT_KIND_GEAR_ALT`]), `level` (u16) and `a0` to `a11` (i16, the attributes in the game's
//! order, stored raw). The first row per agent and kind is its value at fight start. Unknown
//! columns are ignored and rows of unknown kinds are kept as they are; what they mean belongs
//! to the reader.

use crate::columns::{ColumnReader, ColumnWriter};
use crate::container::SectionId;
use crate::error::FormatError;

/// Section id for `STAT`.
pub const STAT_ID: SectionId = *b"STAT";

/// Level and the 12 effective attributes.
pub const STAT_KIND_CORE: u8 = 1;
/// Attributes from gear, first equipment set (`level` 0).
pub const STAT_KIND_GEAR: u8 = 2;
/// Attributes from gear, alternate equipment set (`level` 0).
pub const STAT_KIND_GEAR_ALT: u8 = 3;

/// Names of the attribute columns, in order.
pub const STAT_ATTR_COLUMNS: [&str; 12] = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "a10", "a11"];

/// One change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatRow {
    /// EVTC time base, milliseconds.
    pub time: u64,
    /// Address of the agent's `AGNT` row.
    pub agent: u64,
    pub kind: u8,
    /// Character level for [`STAT_KIND_CORE`], 0 for the gear kinds.
    pub level: u16,
    /// The attributes in the game's order, raw.
    pub attrs: [i16; 12],
}

/// Encode a section's data (uncompressed; store it with `Codec::Zstd`).
///
/// # Errors
/// [`FormatError`] only if the table cannot be built (more than `u32::MAX` rows).
pub fn encode_stats(rows: &[StatRow]) -> Result<Vec<u8>, FormatError> {
    let mut w = ColumnWriter::new(rows.len());
    w.scalars("time", rows.iter().map(|r| r.time));
    w.scalars("agent", rows.iter().map(|r| r.agent));
    w.scalars("kind", rows.iter().map(|r| r.kind));
    w.scalars("level", rows.iter().map(|r| r.level));
    for (i, name) in STAT_ATTR_COLUMNS.iter().enumerate() {
        w.scalars(name, rows.iter().map(|r| r.attrs[i]));
    }
    w.finish()
}

/// Decode a section's data.
///
/// # Errors
/// [`FormatError::Corrupt`] if the table is malformed or any of `time`, `agent`, `kind`,
/// `level` and `a0` to `a11` is missing or has the wrong type.
pub fn decode_stats(b: &[u8]) -> Result<Vec<StatRow>, FormatError> {
    let r = ColumnReader::parse(b)?;
    let time = r.scalars::<u64>("time")?;
    let agent = r.scalars::<u64>("agent")?;
    let kind = r.scalars::<u8>("kind")?;
    let level = r.scalars::<u16>("level")?;
    let attrs = STAT_ATTR_COLUMNS.iter().map(|n| r.scalars::<i16>(n)).collect::<Result<Vec<_>, _>>()?;
    Ok((0..time.len())
        .map(|i| StatRow {
            time: time[i],
            agent: agent[i],
            kind: kind[i],
            level: level[i],
            attrs: std::array::from_fn(|a| attrs[a][i]),
        })
        .collect())
}
