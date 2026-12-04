//! The `RSLT` section: parse results stored by the writer, so a reader can serve them instead
//! of analysing the fight again.
//!
//! The section is a one-row column table, stored with [`Codec::Zstd`](crate::Codec::Zstd):
//! `results_version` (u32), `options` (u8), `generated_from` (blob, UTF-8), and the optional
//! blobs `native` and `ei`. A missing blob column means that output is not held. Unknown
//! columns are ignored. What `results_version`, `options` and the blobs mean belongs to the
//! reader that uses them; this module only stores and returns them.

use crate::columns::{ColumnReader, ColumnWriter};
use crate::container::SectionId;
use crate::error::FormatError;

/// Section id for `RSLT`.
pub const RSLT_ID: SectionId = *b"RSLT";

/// The contents of an `RSLT` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredResults {
    pub results_version: u32,
    /// Resolved render flags as bits: 0 replay, 1 skill_damage, 2 timeseries, 3 missiles,
    /// 4 rotation, 5 modifiers. Bits 6-7 are zero.
    pub options: u8,
    /// The file name the results were generated from.
    pub generated_from: String,
    /// The native document's JSON, if held.
    pub native: Option<Vec<u8>>,
    /// The EI document's JSON, if held.
    pub ei: Option<Vec<u8>>,
}

/// Encode a section's data (uncompressed; store it with `Codec::Zstd`).
pub fn encode_results(r: &StoredResults) -> Result<Vec<u8>, FormatError> {
    let mut w = ColumnWriter::new(1);
    w.scalars("results_version", [r.results_version]);
    w.scalars("options", [r.options]);
    w.blob("generated_from", r.generated_from.as_bytes());
    if let Some(n) = &r.native {
        w.blob("native", n);
    }
    if let Some(e) = &r.ei {
        w.blob("ei", e);
    }
    w.finish()
}

/// Decode a section's data.
///
/// # Errors
/// [`FormatError::Corrupt`] if the table is malformed, a required column is missing or has the
/// wrong type, there is not exactly one row, or `generated_from` is not UTF-8.
pub fn decode_results(b: &[u8]) -> Result<StoredResults, FormatError> {
    let r = ColumnReader::parse(b)?;
    if r.rows() != 1 {
        return Err(FormatError::Corrupt(format!("RSLT has {} rows, expected 1", r.rows())));
    }
    // `rows() == 1` and `parse` checked the column widths, so each vector holds one value.
    let results_version = r.scalars::<u32>("results_version")?[0];
    let options = r.scalars::<u8>("options")?[0];
    let generated_from = std::str::from_utf8(r.blob("generated_from")?)
        .map_err(|_| FormatError::Corrupt("RSLT generated_from is not UTF-8".into()))?
        .to_string();
    let optional = |name: &str| -> Result<Option<Vec<u8>>, FormatError> {
        if r.has(name) { Ok(Some(r.blob(name)?.to_vec())) } else { Ok(None) }
    };
    Ok(StoredResults { results_version, options, generated_from, native: optional("native")?, ei: optional("ei")? })
}
