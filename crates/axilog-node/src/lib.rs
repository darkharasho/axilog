//! napi-rs Node addon bindings for axilog's Rust parsing core (M5 Task 1).
//!
//! Every export here is a thin wrapper around the same pipeline the CLI
//! (`crates/axilog-cli/src/main.rs`) drives: `evtc::decode_raw` ->
//! `model::resolve` -> `analysis::analyze` -> `axilog_schema::build_report`,
//! optionally through `axilog_ei::to_ei_json`. No Rust panic is allowed to
//! cross the FFI boundary: every fallible step (`io::Error`,
//! `axilog_core::evtc::EvtcError`) is mapped to a `napi::Error` carrying the
//! original Rust error text via `Display`/`ToString`, never `.unwrap()`ed.
//!
//! Return values are `serde_json::Value` (the `napi`/`serde-json` cargo
//! feature), not a `#[napi(object)]`-derived struct. napi's serde-json
//! interop converts a `Value::Object` into a plain JS object key-by-key
//! (see `napi::bindgen_runtime::js_values::serde`'s `ToNapiValue for
//! Value` impl), so the JS object's keys are exactly the serde field names
//! `Report`/`to_ei_json` already produced (snake_case, e.g.
//! `schema_version`) -- napi never re-cases them, unlike the camelCase
//! rewriting `#[napi(object)]` applies to derived-struct field names.
#![deny(clippy::all)]

use napi::bindgen_prelude::*;
use napi_derive::napi;
use serde_json::Value;

/// Rust-side error text, unwrapped from whatever `Display` the underlying
/// error type provides -- `napi::Error::from_reason` takes a plain string,
/// so every fallible step below is mapped through this instead of ever
/// unwinding across the FFI boundary.
fn napi_err(reason: impl std::fmt::Display) -> Error {
    Error::from_reason(reason.to_string())
}

/// Optional per-call parse settings (M9, Task 2). `replay: true` opts into
/// computing and embedding combat-replay POSITIONS, which land on
/// `blocks.replay.tracks`; omitted (or `false`, or the argument itself
/// omitted entirely -- napi treats a trailing `Option<T>` parameter as
/// optional in the generated TypeScript signature) leaves `tracks` off.
/// Note that `blocks.replay` itself is NOT gated: its `by_entity` down/dead
/// intervals are computed on every parse, so `coverage.replay` reads
/// `present` even with no opts, and is not a statement about positions.
/// `skill_damage: true` (M12, Task 1) opts into embedding the native
/// per-skill damage distribution block (`SkillDamageOut`) on every
/// `players[]` entry -- see `axilog_schema::Report::players`'s
/// `PlayerOut::skill_damage` doc comment for why this defaults to opt-in
/// (measured +249% JSON size on the committed fixture when always-on).
/// `timeseries: true` (M12, Task 2) opts into embedding the native
/// per-player per-second series block (`PlayerPerSecondOut`) AND the
/// per-enemy `dps_targets` summary on every `players[]` entry -- see
/// `axilog_schema::Report::players`'s `PlayerOut::per_second`/`PlayerOut::
/// dps_targets` doc comments (measured +147.7%/+36.4% JSON size
/// respectively on the committed fixture when always-on -- `dps_targets`
/// is NOT small on a real WvW log with many enemies, so both stay behind
/// this one flag).
/// `missiles: true` (final-review fix wave) opts into embedding the
/// native top-level missile (projectile) analytics block
/// (`Report::missiles`), mirroring the CLI's `--missiles` flag -- see
/// `axilog_core::analysis::missiles`'s module doc for exactly what it
/// contains. Omitted (or `false`) keeps `Report.missiles` absent, matching
/// its serde skip-when-`None`.
/// `rotation: true` (M14, Task 1) opts into embedding the native
/// per-player rotation (cast tracking) block (`SkillRotationOut[]`) on
/// every `players[]` entry -- see `axilog_schema::Report::players`'s
/// `PlayerOut::rotation` doc comment for why this defaults to opt-in
/// (well past the ~30% size-discipline guideline on the committed fixture
/// when always-on).
/// `modifiers: true` (M16) opts into the per-player damage-modifier stats
/// -- `players[].damage_mods.{outgoing, incoming}` plus the top-level
/// `damage_mod_map` on the native `Report` (`parseFile`/`parseBuffer`), and
/// EI's own `damageModifiers`/`incomingDamageModifiers`/
/// `damageModifiersTarget`/`incomingDamageModifiersTarget` plus
/// `damageModMap` on `parseFileEi`. Unlike every other option here this one
/// gates a COMPUTATION rather than a copy: `analyze()` never runs the
/// modifier engine, which is a separate pass over every damage event
/// crossed with ~200 catalogued definitions (see
/// `axilog_schema::DamageModsOut`'s doc comment). Off by default.
#[napi(object)]
#[derive(Default, Clone, Copy)]
pub struct ParseOptions {
    pub replay: Option<bool>,
    pub skill_damage: Option<bool>,
    pub timeseries: Option<bool>,
    pub missiles: Option<bool>,
    pub rotation: Option<bool>,
    pub modifiers: Option<bool>,
    /// Compute every analysis pass this build knows about -- the SDK
    /// mirror of the CLI's `--all`.
    ///
    /// Deliberately defined as "everything that exists in this version",
    /// not as an enumerated option list: a consumer that sets this keeps
    /// getting complete documents as later milestones add passes. The
    /// first axibridge cutover audit found 30 blank fields caused by
    /// exactly the opposite -- a consumer's option list drifting from the
    /// parser's.
    ///
    /// A UNION with the individual options, never an override.
    pub everything: Option<bool>,
}

/// Maps the napi-facing `ParseOptions` (with `everything`'s union
/// semantics already folded in by `axilog_api::ParseOpts`'s own
/// `want_*` resolvers) onto the facade's `ParseOpts`. `None` (no options
/// passed at all) maps to every flag off.
fn opts_to_parse_opts(o: Option<&ParseOptions>) -> axilog_api::ParseOpts {
    let o = match o {
        Some(o) => o,
        None => return Default::default(),
    };
    axilog_api::ParseOpts {
        replay: o.replay.unwrap_or(false),
        skill_damage: o.skill_damage.unwrap_or(false),
        timeseries: o.timeseries.unwrap_or(false),
        missiles: o.missiles.unwrap_or(false),
        rotation: o.rotation.unwrap_or(false),
        modifiers: o.modifiers.unwrap_or(false),
        everything: o.everything.unwrap_or(false),
    }
}

/// Thin adapter over `axilog_api::parse_report_v1` (M17 side-channel
/// absorption: the decode -> resolve -> analyze -> build_report ->
/// build_report_v1 pipeline this used to hand-roll now lives once in
/// `axilog-api`, shared with `axilog-cli` and any other native consumer).
/// `parseFileEi` and the one-call `parse` family go through the same
/// facade's `analyze_bytes` (see `ei_json_from_bytes` / `run_parse`).
/// `generated_from` is the origin file NAME
/// (never a full path -- paths are environment-specific and routinely
/// contain a user name, which the PII policy scrubs); `parseBuffer` has no
/// file name to offer and passes `None`.
fn build_report_v1_from_bytes(
    bytes: &[u8],
    opts: Option<&ParseOptions>,
    generated_from: Option<&str>,
) -> Result<axilog_schema::v1::ReportV1> {
    axilog_api::parse_report_v1(bytes, &opts_to_parse_opts(opts), generated_from)
        .map_err(napi_err)
}

fn report_v1_to_value(report: &axilog_schema::v1::ReportV1) -> Result<Value> {
    serde_json::to_value(report).map_err(napi_err)
}

/// Parses a `.evtc`/`.zevtc` file at `path` and returns the native 1.0
/// container (Task 12) as a plain JS object (see module docs for the
/// field-name behavior). `opts.replay` (M9, Task 2) opts into embedding the
/// native combat-replay block; omitted entirely for back-compat with every
/// existing zero-arg call site. Unlike `parseBuffer`, this entry point has
/// a real file name to offer, so it threads `path`'s file name (never the
/// full path -- see `build_report_v1_from_bytes`'s doc comment) into the
/// document's `generated_from`.
#[napi]
pub fn parse_file(path: String, opts: Option<ParseOptions>) -> Result<Value> {
    let bytes = std::fs::read(&path).map_err(napi_err)?;
    let generated_from =
        std::path::Path::new(&path).file_name().and_then(|s| s.to_str());
    let report = build_report_v1_from_bytes(&bytes, opts.as_ref(), generated_from)?;
    report_v1_to_value(&report)
}

/// Parses an already-read `.evtc`/`.zevtc` buffer and returns the native
/// 1.0 container (Task 12) as a plain JS object. `opts.replay` (M9, Task 2)
/// opts into embedding the native combat-replay block; `opts.skill_damage`
/// (M12, Task 1) opts into embedding the native per-skill damage
/// distribution block; `opts.missiles` (final-review fix wave) opts into
/// embedding the native top-level missile analytics block. A buffer has no
/// file name to offer, so `generated_from` is always absent here.
#[napi]
pub fn parse_buffer(buf: Buffer, opts: Option<ParseOptions>) -> Result<Value> {
    let report = build_report_v1_from_bytes(buf.as_ref(), opts.as_ref(), None)?;
    report_v1_to_value(&report)
}

/// Parses a `.evtc`/`.zevtc` file at `path` and returns the Elite
/// Insights-compatibility JSON (`axilog_ei::to_ei_json`) as a plain JS
/// object. `opts` (final-review fix wave) accepts the same `ParseOptions`
/// shape `parseFile`/`parseBuffer` do -- `opts.skill_damage`/
/// `opts.timeseries` are what actually let `totalDamageDist`/`damage1S`/
/// `dpsTargets`/etc (M12, Task 3's ei-json mapping) surface in the
/// returned JSON, since `axilog_ei::to_ei_json` reads them straight off
/// the native `Report` this function builds internally; previously this
/// function always built that `Report` with both flags forced `false`,
/// silently discarding any M12 detail regardless of what a caller wanted
/// (axibridge consumes ei-json exclusively through this function).
/// As of MEIGAP2 those two flags gate three more GW2EI surfaces:
/// `opts.skill_damage` additionally carries the player distributions'
/// outcome columns (`connectedHits`/`glance`/`missed`/`evaded`/`blocked`/
/// `invulned`/`interrupted`/`indirectDamage`, plus per-skill
/// `downContribution` on the outgoing one), and `opts.timeseries`
/// additionally carries `healthPercents` and `boonsStates` -- GW2EI's own
/// `RawFormatTimelineArrays` gate on both. `instanceID`,
/// `dpsAll[0].breakbarDamage` and `targets[].dpsAll` need no flag, matching
/// GW2EI, which always emits them.
/// `opts.replay` (M15, Task 3) adds GW2EI's own combat-replay surface --
/// per-actor `combatReplayData.{positions, orientations, dc, iconURL}` plus
/// the top-level `combatReplayMetaData` (see `axilog_ei::to_ei_json`; it
/// roughly triples the payload, hence opt-in). `opts.missiles` is accepted
/// for parity with `parseFile` but has no effect on the output -- EI's JSON
/// shape has no comparable field for it. Omitting `opts`
/// entirely keeps every existing zero-arg call site's behavior unchanged.
#[napi]
pub fn parse_file_ei(path: String, opts: Option<ParseOptions>) -> Result<Value> {
    let bytes = std::fs::read(&path).map_err(napi_err)?;
    ei_json_from_bytes(&bytes, opts.as_ref())
}

/// The ei-json pipeline: `axilog_api::analyze_bytes` run `for_ei` (it adds
/// the damage-modifier per-target split and the EI-shaped replay), then
/// `axilog_ei::to_ei_json`. `generated_from` stays `None`, as it always
/// has on this path -- `to_ei_json` does not read it.
fn ei_json_from_bytes(bytes: &[u8], opts: Option<&ParseOptions>) -> Result<Value> {
    let a = axilog_api::analyze_bytes(bytes, &opts_to_parse_opts(opts), None, true)
        .map_err(napi_err)?;
    Ok(axilog_ei::to_ei_json(&a.report, a.ei_replay.as_ref()))
}

/// Rewrites every player's character/account name in the `.zevtc` at
/// `in_path` to a deterministic `Anon<N>` placeholder and writes the
/// result to `out_path` (same transform as `axilog anonymize` / the core
/// `anonymize_raw_evtc` function -- reused here, not duplicated). Returns
/// the number of player agents rewritten.
#[napi]
pub fn anonymize_file(in_path: String, out_path: String) -> Result<u32> {
    let bytes = std::fs::read(&in_path).map_err(napi_err)?;
    let mut data = axilog_core::evtc::inflate_zevtc(&bytes).map_err(napi_err)?;
    let rewritten = axilog_core::evtc::anonymize_raw_evtc(&mut data).map_err(napi_err)?;

    let entry_name = std::path::Path::new(&out_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("log");
    let zipped = axilog_core::evtc::zip_deflate(&format!("{entry_name}.evtc"), &data);
    std::fs::write(&out_path, zipped).map_err(napi_err)?;

    Ok(rewritten as u32)
}

// ---------------------------------------------------------------------
// One-call parse: `parse` / `parseBuffer`-style entry points that decode
// and analyze a log ONCE and render any of the outputs from that one
// analysis, optionally projected, optionally as raw JSON bytes, and
// optionally off the JS thread.
// ---------------------------------------------------------------------

/// Options for `parse`/`parseFromBuffer`/`parseAsync`/`parseBufferAsync`:
/// every `ParseOptions` field with the same name and meaning, plus
/// `outputs`, `blocks` and `raw`.
///
/// `outputs` picks what to render from the one analysis: `'native'` (what
/// `parseFile` returns) and/or `'ei'` (what `parseFileEi` returns).
/// Defaults to `['native']`. An unknown name is an error.
///
/// `blocks` projects the native document onto a list of dot paths
/// (`'blocks.damage'`, `'blocks.cc.taken_events'`, ...). The envelope keys
/// `axilog`, `encounter`, `entities`, `catalogs`, `coverage` and
/// `warnings` are always kept (`coverage` so an absent block still says
/// whether it was not computed or empty); everything under `blocks` is
/// dropped unless a path selects it. Paths are checked against the
/// format's real field names before the log is decoded -- an unknown path
/// is an error that names it. A valid path whose value this parse did not
/// compute is simply absent. Requires `'native'` in `outputs`. Omit it
/// for the whole document.
///
/// `raw: true` returns each output as a `Buffer` of compact JSON instead
/// of a JS object -- no JS object is built at all. Key order follows the
/// Rust structs, so compare parsed values, not bytes, against `parseFile`.
///
/// On an `.axlog` path whose `RSLT` matches this build's `RESULTS_VERSION`,
/// the call's options and the file's name, the stored output is returned
/// instead of analyzing; it equals a fresh parse except that
/// `axilog.version` names the axilog that stored it.
#[napi(object)]
#[derive(Default, Clone)]
pub struct ParseCallOptions {
    pub replay: Option<bool>,
    pub skill_damage: Option<bool>,
    pub timeseries: Option<bool>,
    pub missiles: Option<bool>,
    pub rotation: Option<bool>,
    pub modifiers: Option<bool>,
    /// See `ParseOptions.everything`.
    pub everything: Option<bool>,
    #[napi(ts_type = "Array<'native' | 'ei'>")]
    pub outputs: Option<Vec<String>>,
    pub blocks: Option<Vec<String>>,
    pub raw: Option<bool>,
}

/// A validated `ParseCallOptions`. `Send`, so it can ride an `AsyncTask`.
struct Request {
    opts: ParseOptions,
    native: bool,
    ei: bool,
    blocks: Option<Vec<String>>,
    raw: bool,
}

impl Request {
    fn from_options(o: Option<ParseCallOptions>) -> Result<Self> {
        let o = o.unwrap_or_default();
        let opts = ParseOptions {
            replay: o.replay,
            skill_damage: o.skill_damage,
            timeseries: o.timeseries,
            missiles: o.missiles,
            rotation: o.rotation,
            modifiers: o.modifiers,
            everything: o.everything,
        };
        let (mut native, mut ei) = (false, false);
        match o.outputs.as_deref() {
            None => native = true,
            Some([]) => {
                return Err(napi_err(
                    "outputs is empty: name at least one of 'native', 'ei' (or omit it for ['native'])",
                ))
            }
            Some(list) => {
                for name in list {
                    match name.as_str() {
                        "native" => native = true,
                        "ei" => ei = true,
                        other => {
                            return Err(napi_err(format!(
                                "unknown output \"{other}\": expected 'native' or 'ei'"
                            )))
                        }
                    }
                }
            }
        }
        if let Some(paths) = o.blocks.as_deref() {
            if !native {
                return Err(napi_err(
                    "blocks projects the native document: add 'native' to outputs",
                ));
            }
            // Fail before the (expensive) decode, not after it.
            axilog_api::project::check_paths(paths).map_err(napi_err)?;
        }
        Ok(Request { opts, native, ei, blocks: o.blocks, raw: o.raw.unwrap_or(false) })
    }
}

/// One rendered output: a JSON value still to be turned into a JS object,
/// or finished compact JSON bytes.
enum Payload {
    Json(Value),
    Raw(Vec<u8>),
}

impl Payload {
    fn from_value(v: Value, raw: bool) -> Result<Self> {
        if raw {
            to_json_bytes(&v).map(Payload::Raw)
        } else {
            Ok(Payload::Json(v))
        }
    }
}

fn to_json_bytes<T: serde::Serialize + ?Sized>(value: &T) -> Result<Vec<u8>> {
    axilog_api::json_bytes(value).map_err(napi_err)
}

impl ToNapiValue for Payload {
    unsafe fn to_napi_value(env: sys::napi_env, val: Self) -> Result<sys::napi_value> {
        match val {
            Payload::Json(v) => Value::to_napi_value(env, v),
            Payload::Raw(bytes) => Buffer::to_napi_value(env, Buffer::from(bytes)),
        }
    }
}

/// `{ native?, ei? }`: only the requested keys are set (absent, not
/// `undefined`, for the rest).
pub struct ParseOutput {
    native: Option<Payload>,
    ei: Option<Payload>,
}

impl TypeName for ParseOutput {
    fn type_name() -> &'static str {
        "ParseResult"
    }
    fn value_type() -> ValueType {
        ValueType::Object
    }
}

impl ToNapiValue for ParseOutput {
    unsafe fn to_napi_value(env: sys::napi_env, val: Self) -> Result<sys::napi_value> {
        let mut obj = Object::new(&Env::from_raw(env))?;
        if let Some(p) = val.native {
            obj.set("native", p)?;
        }
        if let Some(p) = val.ei {
            obj.set("ei", p)?;
        }
        Object::to_napi_value(env, obj)
    }
}

/// The whole one-call pipeline, minus the final JS conversion: one decode,
/// one analysis, then each requested output rendered from it. Pure Rust,
/// so it runs unchanged on the libuv pool for the async variants.
///
/// When both outputs are asked for, the analysis is run `for_ei` (the
/// ei-json renderer needs the damage-mod per-target split and the
/// EI-shaped replay); ei-json is rendered first, then
/// `Analysis::strip_ei_only` removes the ei-only extras so the native
/// document is exactly `parseFile`'s.
fn run_parse(bytes: &[u8], generated_from: Option<&str>, req: &Request) -> Result<ParseOutput> {
    let rendered = axilog_api::render(
        bytes,
        &opts_to_parse_opts(Some(&req.opts)),
        axilog_api::Outputs {
            native: req.native,
            ei: req.ei,
        },
        generated_from,
    )
    .map_err(napi_err)?;
    let ei = rendered
        .ei
        .map(|v| Payload::from_value(v, req.raw))
        .transpose()?;
    let native = match rendered.native {
        None => None,
        Some(report) => Some(match (&req.blocks, req.raw) {
            (None, false) => Payload::Json(report_v1_to_value(&report)?),
            // Straight from the structs: no intermediate `Value` tree.
            (None, true) => Payload::Raw(to_json_bytes(&report)?),
            (Some(paths), raw) => {
                let v = axilog_api::project::project(&report, paths).map_err(napi_err)?;
                Payload::from_value(v, raw)?
            }
        }),
    };
    Ok(ParseOutput { native, ei })
}

fn file_name(path: &str) -> Option<String> {
    std::path::Path::new(path).file_name().and_then(|s| s.to_str()).map(str::to_owned)
}

/// `run_parse` over the file at `path`: read once, and when it is an `.axlog`
/// whose stored results match this call, serve them instead of analyzing.
fn run_parse_path(path: &str, req: &Request) -> Result<ParseOutput> {
    let bytes = std::fs::read(path).map_err(napi_err)?;
    let name = file_name(path);
    let serve = axilog_api::results::ServeRequest {
        opts: opts_to_parse_opts(Some(&req.opts)),
        outputs: axilog_api::Outputs { native: req.native, ei: req.ei },
        blocks: req.blocks.as_deref(),
        raw: req.raw,
    };
    match axilog_api::results::stored_hit(&bytes, &serve, name.as_deref()) {
        Some(hit) => {
            let payload = |s: axilog_api::results::Stored| match s {
                axilog_api::results::Stored::Raw(b) => Ok(Payload::Raw(b)),
                axilog_api::results::Stored::Value(v) => Payload::from_value(v, req.raw),
            };
            Ok(ParseOutput {
                native: hit.native.map(payload).transpose()?,
                ei: hit.ei.map(payload).transpose()?,
            })
        }
        None => run_parse(&bytes, name.as_deref(), req),
    }
}

/// Parses the log at `path` ONCE and returns `{ native?, ei? }` -- see
/// `ParseCallOptions` for `outputs`, `blocks` and `raw`. With
/// `outputs: ['native']` and no `blocks` the `native` value equals
/// `parseFile(path, opts)`; with `outputs: ['ei']`, `ei` equals
/// `parseFileEi(path, opts)` -- for both at once, from one decode and one
/// analysis. `native.axilog.generated_from` is the file NAME, as in
/// `parseFile`. Synchronous: blocks the calling thread (see `parseAsync`).
#[napi(ts_return_type = "ParseResult")]
pub fn parse(path: String, opts: Option<ParseCallOptions>) -> Result<ParseOutput> {
    let req = Request::from_options(opts)?;
    run_parse_path(&path, &req)
}

/// `parse` over an already-read buffer. Like `parseBuffer`, there is no
/// file name, so `native.axilog.generated_from` is absent.
///
/// Not called `parseBuffer`: that name is taken by the existing
/// native-only function, whose signature and return shape stay as they
/// are.
#[napi(ts_return_type = "ParseResult")]
pub fn parse_from_buffer(buf: Buffer, opts: Option<ParseCallOptions>) -> Result<ParseOutput> {
    let req = Request::from_options(opts)?;
    run_parse(buf.as_ref(), None, &req)
}

/// Where an async parse gets its bytes. A path is read on the worker; a
/// buffer is copied on the JS thread before the task is queued, so the
/// worker never touches JS memory and the caller may reuse the buffer.
enum Source {
    Path(String),
    Bytes(Vec<u8>),
}

pub struct ParseTask {
    source: Source,
    /// An option error is carried into the task rather than thrown, so the
    /// async variants always return a promise and report it as a
    /// rejection; `compute` fails on it before reading anything.
    req: std::result::Result<Request, String>,
}

impl ParseTask {
    fn new(source: Source, opts: Option<ParseCallOptions>) -> AsyncTask<ParseTask> {
        let req = Request::from_options(opts).map_err(|e| e.reason.clone());
        AsyncTask::new(ParseTask { source, req })
    }
}

impl Task for ParseTask {
    type Output = ParseOutput;
    type JsValue = ParseOutput;

    fn compute(&mut self) -> Result<ParseOutput> {
        let req = self.req.as_ref().map_err(napi_err)?;
        match &self.source {
            Source::Path(path) => run_parse_path(path, req),
            Source::Bytes(bytes) => run_parse(bytes, None, req),
        }
    }

    fn resolve(&mut self, _env: Env, output: ParseOutput) -> Result<ParseOutput> {
        Ok(output)
    }
}

/// `parse`, off the JS thread: the read, decode, analysis, projection and
/// (with `raw`) JSON encoding all run on the libuv thread pool. Only the
/// final conversion to JS objects runs on the JS thread -- with
/// `raw: true` that is just wrapping the bytes in a `Buffer`. Every error,
/// including an option error (unknown output or block path), is a
/// rejection, never a synchronous throw; an option error rejects before
/// the log is read.
#[napi(ts_return_type = "Promise<ParseResult>")]
pub fn parse_async(path: String, opts: Option<ParseCallOptions>) -> AsyncTask<ParseTask> {
    ParseTask::new(Source::Path(path), opts)
}

/// `parseFromBuffer`, off the JS thread (see `parseAsync`). The buffer is
/// copied before the task is queued.
#[napi(ts_return_type = "Promise<ParseResult>")]
pub fn parse_buffer_async(buf: Buffer, opts: Option<ParseCallOptions>) -> AsyncTask<ParseTask> {
    ParseTask::new(Source::Bytes(buf.to_vec()), opts)
}
