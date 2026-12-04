//! The `TRGT` section: the recorder's target over a fight.
//!
//! The section is a column table with one row per change, stored with
//! [`Codec::Zstd`](crate::Codec::Zstd): `time` (u64, EVTC time base) and `agent` (u64, the
//! address of the target's `AGNT` row, or 0 for no target). Rows are in time order; the first
//! row is the target at fight start when the recorder had one. Unknown columns are ignored.

use crate::columns::{ColumnReader, ColumnWriter};
use crate::container::SectionId;
use crate::error::FormatError;

/// Section id for `TRGT`.
pub const TRGT_ID: SectionId = *b"TRGT";

/// One target change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetRow {
    /// EVTC time base, milliseconds.
    pub time: u64,
    /// Address of the target's `AGNT` row, or 0 when the target was cleared.
    pub agent: u64,
}

/// Encode a section's data (uncompressed; store it with `Codec::Zstd`).
///
/// # Errors
/// [`FormatError`] only if the table cannot be built (more than `u32::MAX` rows).
pub fn encode_targets(rows: &[TargetRow]) -> Result<Vec<u8>, FormatError> {
    let mut w = ColumnWriter::new(rows.len());
    w.scalars("time", rows.iter().map(|r| r.time));
    w.scalars("agent", rows.iter().map(|r| r.agent));
    w.finish()
}

/// Decode a section's data.
///
/// # Errors
/// [`FormatError::Corrupt`] if the table is malformed or `time` or `agent` is missing or has
/// the wrong type.
pub fn decode_targets(b: &[u8]) -> Result<Vec<TargetRow>, FormatError> {
    let r = ColumnReader::parse(b)?;
    let time = r.scalars::<u64>("time")?;
    let agent = r.scalars::<u64>("agent")?;
    Ok(time.into_iter().zip(agent).map(|(time, agent)| TargetRow { time, agent }).collect())
}
