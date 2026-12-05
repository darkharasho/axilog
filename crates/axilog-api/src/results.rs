//! Parse results stored in an `.axlog` file's `RSLT` section, and the lookup that serves them.
//!
//! A writer renders both outputs once ([`results_section`]) and stores them with a stamp. A
//! later parse call whose stamp matches ([`stored_hit`]) is served from storage instead of
//! analysing the fight again; anything that does not match, or does not read cleanly, is a miss
//! and the caller parses as usual.

use crate::project::{check_paths, project_value, ALWAYS_KEPT};
use crate::{json_bytes, render, Outputs, ParseOpts};
use axlog_format::{check_axlog, decode_results, encode_results, read_container, StoredResults, RSLT_ID};
use serde::de::IgnoredAny;
use serde_json::Value;

/// Changes when, and only when, any parse output for any input changes, ignoring the axilog
/// version string the native document carries (`axilog.version`). A stored result with a
/// different value is never served. `tests/results_version.rs` hashes the outputs and fails
/// when they change without this number changing.
///
/// The guard hashes only [`STORED_DEFAULT_OPTS`] renders of `.axlog` input. A writer that
/// stores results for other options must extend it to those options first.
pub const RESULTS_VERSION: u32 = 5;

/// axibridge's default parse options (`mapParserSettingsToAxilogOptions({})`); what axidps
/// stores.
pub const STORED_DEFAULT_OPTS: ParseOpts = ParseOpts {
    replay: true,
    skill_damage: true,
    timeseries: true,
    missiles: false,
    rotation: true,
    modifiers: true,
    everything: false,
};

/// The resolved render flags (`everything` folded in) as bits: 0 replay, 1 skill_damage,
/// 2 timeseries, 3 missiles, 4 rotation, 5 modifiers. Bits 6-7 are zero.
pub fn options_byte(opts: &ParseOpts) -> u8 {
    // Exhaustive on purpose: a new `ParseOpts` field must not compile until it has a bit
    // here and a row in docs/AXLOG-FORMAT.md's options table, or a call setting it would be
    // served results rendered without it.
    let ParseOpts { replay, skill_damage, timeseries, missiles, rotation, modifiers, everything } = *opts;
    u8::from(replay || everything)
        | u8::from(skill_damage || everything) << 1
        | u8::from(timeseries || everything) << 2
        | u8::from(missiles || everything) << 3
        | u8::from(rotation || everything) << 4
        | u8::from(modifiers || everything) << 5
}

/// Why a results section could not be made.
#[derive(Debug)]
pub enum ResultsError {
    /// The input is not an `.axlog` file.
    NotAxlog,
    Parse(crate::EvtcError),
    Json(serde_json::Error),
    Format(axlog_format::FormatError),
}

impl std::fmt::Display for ResultsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAxlog => f.write_str("stored results need .axlog input"),
            Self::Parse(e) => write!(f, "parse failed: {e}"),
            Self::Json(e) => write!(f, "json failed: {e}"),
            Self::Format(e) => write!(f, "section failed: {e}"),
        }
    }
}

impl std::error::Error for ResultsError {}

/// The data of an `RSLT` section for `axlog` (store it with `Codec::Zstd`): both outputs
/// rendered with `opts` and stamped with `generated_from`, the file name the `.axlog` will be
/// parsed under.
///
/// # Errors
/// [`ResultsError::NotAxlog`] for any other input, since the stored results must describe
/// exactly what a later parse of this file reads.
pub fn results_section(axlog: &[u8], opts: &ParseOpts, generated_from: &str) -> Result<Vec<u8>, ResultsError> {
    if !axlog_format::is_axlog(axlog) {
        return Err(ResultsError::NotAxlog);
    }
    let r = render(axlog, opts, Outputs { native: true, ei: true }, Some(generated_from)).map_err(ResultsError::Parse)?;
    let native = r.native.as_ref().map(json_bytes).transpose().map_err(ResultsError::Json)?;
    let ei = r.ei.as_ref().map(json_bytes).transpose().map_err(ResultsError::Json)?;
    encode_results(&StoredResults {
        results_version: RESULTS_VERSION,
        options: options_byte(opts),
        generated_from: generated_from.to_owned(),
        native,
        ei,
    })
    .map_err(ResultsError::Format)
}

/// What a parse call asks for.
pub struct ServeRequest<'a> {
    pub opts: ParseOpts,
    pub outputs: Outputs,
    /// Native block paths to keep (see [`project_value`]); `None` for the whole document.
    pub blocks: Option<&'a [String]>,
    /// The caller wants JSON bytes; with `false` it wants parsed values.
    pub raw: bool,
}

/// One served output.
pub enum Stored {
    /// The stored JSON bytes, untouched.
    Raw(Vec<u8>),
    Value(Value),
}

/// The outputs served; `None` for an output not asked for.
pub struct StoredHit {
    pub native: Option<Stored>,
    pub ei: Option<Stored>,
}

/// Serve `req` from the `RSLT` section of `bytes`, or `None` (a miss) unless the stored stamp
/// matches and everything served reads cleanly. A corrupt section is a miss, not an error.
///
/// The file must also pass every check a fresh parse makes before it decodes events
/// ([`check_axlog`]: every section's crc, `META`, the required tables, the inflation budget),
/// so a file a fresh parse would reject is never served.
///
/// `generated_from` must be the file name the call parses under; `None` never hits.
pub fn stored_hit(bytes: &[u8], req: &ServeRequest<'_>, generated_from: Option<&str>) -> Option<StoredHit> {
    if !axlog_format::is_axlog(bytes) {
        return None;
    }
    let container = read_container(bytes).ok()?;
    let data = container.section(RSLT_ID).ok()??;
    check_axlog(&container).ok()?;
    let stored = decode_results(&data).ok()?;
    if stored.results_version != RESULTS_VERSION
        || stored.options != options_byte(&req.opts)
        || generated_from != Some(stored.generated_from.as_str())
    {
        return None;
    }
    if let Some(paths) = req.blocks {
        // Paths into an always-kept key below its first segment are not validated statically.
        let deep = paths.iter().any(|p| {
            let mut segs = p.split('.');
            segs.next().is_some_and(|k| ALWAYS_KEPT.contains(&k)) && segs.next().is_some()
        });
        if deep || check_paths(paths).is_err() {
            return None;
        }
    }
    let native = match req.outputs.native {
        true => Some(serve(stored.native.as_deref()?, req.raw, req.blocks)?),
        false => None,
    };
    // `blocks` only narrows the native document.
    let ei = match req.outputs.ei {
        true => Some(serve(stored.ei.as_deref()?, req.raw, None)?),
        false => None,
    };
    Some(StoredHit { native, ei })
}

/// Parse `blob` exactly once: as a `Value` when it is served as one (projected when `blocks`
/// is set), validated only when served raw.
fn serve(blob: &[u8], raw: bool, blocks: Option<&[String]>) -> Option<Stored> {
    match (raw, blocks) {
        (true, None) => {
            serde_json::from_slice::<IgnoredAny>(blob).ok()?;
            Some(Stored::Raw(blob.to_vec()))
        }
        (_, blocks) => {
            let doc: Value = serde_json::from_slice(blob).ok()?;
            Some(Stored::Value(match blocks {
                Some(paths) => project_value(&doc, paths).ok()?,
                None => doc,
            }))
        }
    }
}
