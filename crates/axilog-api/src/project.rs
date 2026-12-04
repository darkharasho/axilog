//! Projection of the native 1.0 document onto a caller-chosen set of
//! dot paths (`"blocks.damage"`, `"blocks.cc.taken_events"`, ...), done
//! on the Rust side so the parts nobody asked for are never serialized.
//!
//! # What is always kept
//!
//! [`ALWAYS_KEPT`]: `axilog`, `encounter`, `entities`, `catalogs`,
//! `coverage`, `warnings`, `squad`, `revives`, `pov_targets` and `stats` (the last four only
//! when present). The first four are the identity a block is read against (entity ids,
//! catalog ids); `coverage` is what tells a consumer whether an absent block was not computed
//! or empty, so a projection without it would reintroduce exactly that ambiguity; `warnings`
//! is small and is the only place a degraded parse says so; and `squad`, `revives`,
//! `pov_targets` and `stats` are read against the entity ids, not blocks a caller selects, so
//! they stay with the ids they refer to.
//! Everything under `blocks` is dropped unless a path selects it; `blocks`
//! itself is always present, as an empty object if nothing under it was
//! selected.
//!
//! # Which paths are valid
//!
//! A path is a chain of **struct field names**, validated against the
//! document's real Rust types -- not against one parse's output, so a path
//! to a block or field this particular parse did not compute (e.g.
//! `blocks.cc.taken_events` without `timeseries`) is still valid and
//! simply comes back absent, with `coverage` saying why. The key tree is
//! recorded by serializing the types through [`KeyRecorder`], which sees
//! every field name serde would ever emit, including fields that
//! `skip_serializing_if` leaves out of a given document. So the valid set
//! cannot drift from the format: a field added to a block is projectable
//! the moment it exists.
//!
//! A path stops being addressable where the document stops being a struct:
//! entity-keyed maps (`by_entity`), arrays (`entities`), and scalars. A
//! path that continues past one of those, or names a field that does not
//! exist, is an error naming the path -- never a silent omission.

use std::collections::BTreeMap;

use serde::ser::{self, Serialize};
use serde_json::{Map, Value};

use crate::v1;

/// Top-level keys a projected document always carries -- see the module
/// doc for why each is here.
pub const ALWAYS_KEPT: &[&str] = &[
    "axilog", "encounter", "entities", "catalogs", "coverage", "warnings", "squad", "revives", "pov_targets", "stats",
];

/// A projection path that does not exist in the native format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionError {
    pub path: String,
    pub reason: String,
}

impl std::fmt::Display for ProjectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown native path \"{}\": {}", self.path, self.reason)
    }
}

impl std::error::Error for ProjectionError {}

/// The native document's field-name tree. `children == None` marks a node
/// a path cannot descend into (map, array, scalar, or an `Option` that is
/// `None` in the recorded instance).
#[derive(Debug, Default)]
struct KeyTree {
    children: Option<BTreeMap<&'static str, KeyTree>>,
    /// Anything below this node is accepted unchecked. Only the static
    /// (pre-parse) tree uses it, for the always-kept envelope keys whose
    /// field trees need a real document to record; [`project`] re-checks
    /// every path against the real document's full tree.
    unchecked: bool,
}

impl KeyTree {
    fn opaque() -> Self {
        KeyTree { children: None, unchecked: false }
    }
}

/// Every top-level key of the native document, in serialization order.
/// Kept honest by [`project`]'s exhaustive destructure of `ReportV1` (a new
/// field fails to compile there) and by a test comparing it against a real
/// document's recorded keys.
pub const TOP_LEVEL: &[&str] = &[
    "axilog", "encounter", "entities", "catalogs", "blocks", "squad", "revives", "pov_targets", "stats", "coverage", "warnings",
];

/// The key tree that needs no parsed document: every block's full field
/// tree, plus the top-level key names. Lets [`check_paths`] reject a bad
/// path before the log is even decoded.
fn static_tree() -> KeyTree {
    let mut top = BTreeMap::new();
    for &k in TOP_LEVEL {
        let node = if k == "blocks" {
            record(&all_blocks())
        } else {
            KeyTree { children: None, unchecked: true }
        };
        top.insert(k, node);
    }
    KeyTree { children: Some(top), unchecked: false }
}

/// Validates `paths` without a parsed document: everything under `blocks`
/// is checked in full; a path into one of the always-kept envelope keys
/// (which are returned whole anyway) is checked by its first segment here
/// and in full by [`project`].
pub fn check_paths(paths: &[String]) -> Result<(), ProjectionError> {
    walk_all(&static_tree(), paths).map(|_| ())
}

/// Every block present (default-valued), so the recorder sees every block
/// struct's own fields. Written as an exhaustive struct literal on
/// purpose: a block added to [`v1::Blocks`] fails to compile here until it
/// is listed, rather than silently becoming unprojectable.
fn all_blocks() -> v1::Blocks {
    let empty = || v1::series::SeriesOut::encode_u64(1000, &[]);
    v1::Blocks {
        damage: Some(Default::default()),
        defenses: Some(Default::default()),
        hit_stats: Some(Default::default()),
        cc: Some(Default::default()),
        boons: Some(Default::default()),
        support: Some(Default::default()),
        contribution: Some(Default::default()),
        healing: Some(Default::default()),
        rotation: Some(Default::default()),
        damage_mods: Some(Default::default()),
        missiles: Some(Default::default()),
        replay: Some(Default::default()),
        series: Some(v1::blocks::activity::SeriesBlock {
            squad: v1::blocks::activity::SquadSeries {
                damage: empty(),
                cc_applied: empty(),
                downs: empty(),
                strips: empty(),
            },
            by_entity: Default::default(),
        }),
        minions: Some(Default::default()),
        conditions: Some(Default::default()),
        self_effects: Some(Default::default()),
        squad_buffs: Some(Default::default()),
        focus: Some(Default::default()),
    }
}

/// The key tree for `report`'s type. `report` supplies the top-level
/// envelope (`ReportV1` has no `Default`); its `blocks` subtree is replaced
/// by [`all_blocks`]'s, so validity never depends on which blocks this
/// parse happened to compute.
fn key_tree(report: &v1::ReportV1) -> KeyTree {
    let mut tree = record(report);
    if let Some(children) = tree.children.as_mut() {
        children.insert("blocks", record(&all_blocks()));
    }
    tree
}

fn record<T: Serialize + ?Sized>(value: &T) -> KeyTree {
    // The recorder itself never fails; an error here could only come from
    // a hand-written `Serialize` impl, and an opaque node is the safe
    // reading of it (nothing below it becomes addressable).
    value.serialize(KeyRecorder).unwrap_or_default()
}

/// Validates `paths` against the native format and returns them
/// normalized: deduplicated, with any path already covered by a shorter
/// selected prefix (or by [`ALWAYS_KEPT`]) dropped.
pub fn validate_paths(report: &v1::ReportV1, paths: &[String]) -> Result<Vec<Vec<String>>, ProjectionError> {
    walk_all(&key_tree(report), paths)
}

fn walk_all(tree: &KeyTree, paths: &[String]) -> Result<Vec<Vec<String>>, ProjectionError> {
    let mut out: Vec<Vec<String>> = Vec::new();
    for path in paths {
        let segs: Vec<String> = path.split('.').map(str::to_owned).collect();
        if path.is_empty() || segs.iter().any(String::is_empty) {
            return Err(ProjectionError {
                path: path.clone(),
                reason: "empty path segment".into(),
            });
        }
        let mut node = tree;
        for (i, seg) in segs.iter().enumerate() {
            if node.unchecked {
                break;
            }
            let Some(children) = node.children.as_ref() else {
                return Err(ProjectionError {
                    path: path.clone(),
                    reason: format!(
                        "\"{}\" is a map, array or value, so nothing below it can be selected",
                        segs[..i].join(".")
                    ),
                });
            };
            let Some(child) = children.get(seg.as_str()) else {
                let parent = if i == 0 { "the document".to_owned() } else { format!("\"{}\"", segs[..i].join(".")) };
                let known: Vec<&str> = children.keys().copied().collect();
                return Err(ProjectionError {
                    path: path.clone(),
                    reason: format!("{parent} has no key \"{seg}\" (known: {})", known.join(", ")),
                });
            };
            node = child;
        }
        out.push(segs);
    }
    out.sort();
    out.dedup();
    // Drop anything under an always-kept key or under a shorter selected
    // path: its value is already in the output in full.
    let all = out.clone();
    out.retain(|p| {
        !ALWAYS_KEPT.contains(&p[0].as_str())
            && !all.iter().any(|q| q.len() < p.len() && p.starts_with(q))
    });
    Ok(out)
}

/// `report` projected onto `paths` (see the module doc), as a JSON value.
///
/// Only the always-kept envelope and the selected parts are serialized;
/// each selected block is serialized once however many paths reach into
/// it. A valid path whose value is absent from this document (block not
/// computed, optional field skipped) is simply absent from the output.
pub fn project(report: &v1::ReportV1, paths: &[String]) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let paths = validate_paths(report, paths)?;
    // Exhaustive destructure: a new top-level field fails to compile here
    // until someone decides whether it is always kept.
    let v1::ReportV1 {
        axilog,
        encounter,
        entities,
        source_order: _,
        catalogs,
        blocks,
        squad,
        revives,
        pov_targets,
        stats,
        coverage,
        warnings,
    } = report;
    let mut out = Map::new();
    out.insert("axilog".into(), serde_json::to_value(axilog)?);
    out.insert("encounter".into(), serde_json::to_value(encounter)?);
    out.insert("entities".into(), serde_json::to_value(entities)?);
    out.insert("catalogs".into(), serde_json::to_value(catalogs)?);
    out.insert("coverage".into(), serde_json::to_value(coverage)?);
    if let Some(squad) = squad {
        out.insert("squad".into(), serde_json::to_value(squad)?);
    }
    if let Some(revives) = revives {
        out.insert("revives".into(), serde_json::to_value(revives)?);
    }
    if let Some(pov_targets) = pov_targets {
        out.insert("pov_targets".into(), serde_json::to_value(pov_targets)?);
    }
    if let Some(stats) = stats {
        out.insert("stats".into(), serde_json::to_value(stats)?);
    }
    if !warnings.is_empty() {
        out.insert("warnings".into(), serde_json::to_value(warnings)?);
    }
    if paths.is_empty() {
        // `blocks` stays an (empty) object rather than going missing, so
        // `doc.blocks.<name>` reads `undefined` instead of throwing.
        out.insert("blocks".into(), Value::Object(Map::new()));
        return Ok(Value::Object(out));
    }
    // Every remaining path starts with `blocks` (the only top-level key
    // not always kept).
    if paths.iter().any(|p| p.len() == 1) {
        out.insert("blocks".into(), serde_json::to_value(blocks)?);
        return Ok(Value::Object(out));
    }
    let blocks_out = pick_blocks(&paths, |name| block_value(blocks, name))?;
    out.insert("blocks".into(), Value::Object(blocks_out));
    Ok(Value::Object(out))
}

/// The selected parts of each block named by `paths` (each at least two
/// segments, `blocks.<name>[.<sub>...]`), grouped so a block is looked up
/// once however many paths reach into it. `lookup` returns a block's value
/// by name, `None` when the document does not carry it. Shared by
/// [`project`] and [`project_value`] so they pick identically.
fn pick_blocks<E>(
    paths: &[Vec<String>],
    mut lookup: impl FnMut(&str) -> Result<Option<Value>, E>,
) -> Result<Map<String, Value>, E> {
    let mut by_block: BTreeMap<&str, Vec<&[String]>> = BTreeMap::new();
    for p in paths {
        by_block.entry(p[1].as_str()).or_default().push(&p[2..]);
    }
    let mut blocks_out = Map::new();
    for (name, subpaths) in by_block {
        let Some(mut value) = lookup(name)? else { continue };
        if subpaths.iter().any(|s| s.is_empty()) {
            blocks_out.insert(name.to_owned(), value);
            continue;
        }
        let mut picked = Map::new();
        for sub in subpaths {
            if let Some(v) = take_path(&mut value, sub) {
                insert_path(&mut picked, sub, v);
            }
        }
        blocks_out.insert(name.to_owned(), Value::Object(picked));
    }
    Ok(blocks_out)
}

/// [`project`] over an already-serialized native document: the same
/// output, without the typed report. Paths are validated against the
/// static key tree ([`check_paths`] rules, normalized like [`validate_paths`]).
/// The always-kept keys present in `doc` are copied (`warnings` only when
/// present); a block absent or `null` in `doc` is left out.
pub fn project_value(doc: &Value, paths: &[String]) -> Result<Value, ProjectionError> {
    let paths = walk_all(&static_tree(), paths)?;
    let mut out = Map::new();
    for &key in ALWAYS_KEPT {
        if let Some(v) = doc.get(key) {
            out.insert(key.to_owned(), v.clone());
        }
    }
    let doc_blocks = doc.get("blocks").and_then(Value::as_object);
    let blocks_out = if paths.is_empty() {
        Map::new()
    } else if paths.iter().any(|p| p.len() == 1) {
        doc_blocks
            .map(|b| b.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default()
    } else {
        let lookup = |name: &str| -> Result<Option<Value>, std::convert::Infallible> {
            Ok(doc_blocks.and_then(|b| b.get(name)).filter(|v| !v.is_null()).cloned())
        };
        match pick_blocks(&paths, lookup) {
            Ok(m) => m,
            Err(never) => match never {},
        }
    };
    out.insert("blocks".into(), Value::Object(blocks_out));
    Ok(Value::Object(out))
}

/// One block serialized on its own, `None` when this document does not
/// carry it. Exhaustive destructure, same reason as [`all_blocks`].
fn block_value(blocks: &v1::Blocks, name: &str) -> Result<Option<Value>, serde_json::Error> {
    let v1::Blocks {
        damage,
        defenses,
        hit_stats,
        cc,
        boons,
        support,
        contribution,
        healing,
        rotation,
        damage_mods,
        missiles,
        replay,
        series,
        minions,
        conditions,
        self_effects,
        squad_buffs,
        focus,
    } = blocks;
    fn v<T: Serialize>(b: &Option<T>) -> Result<Option<Value>, serde_json::Error> {
        b.as_ref().map(serde_json::to_value).transpose()
    }
    match name {
        "damage" => v(damage),
        "defenses" => v(defenses),
        "hit_stats" => v(hit_stats),
        "cc" => v(cc),
        "boons" => v(boons),
        "support" => v(support),
        "contribution" => v(contribution),
        "healing" => v(healing),
        "rotation" => v(rotation),
        "damage_mods" => v(damage_mods),
        "missiles" => v(missiles),
        "replay" => v(replay),
        "series" => v(series),
        "minions" => v(minions),
        "conditions" => v(conditions),
        "self_effects" => v(self_effects),
        "squad_buffs" => v(squad_buffs),
        "focus" => v(focus),
        // Unreachable after `validate_paths`, which checks block names
        // against the same struct.
        _ => Ok(None),
    }
}

fn take_path(value: &mut Value, path: &[String]) -> Option<Value> {
    let (last, parents) = path.split_last()?;
    let mut cur = value;
    for seg in parents {
        cur = cur.as_object_mut()?.get_mut(seg)?;
    }
    cur.as_object_mut()?.remove(last)
}

fn insert_path(out: &mut Map<String, Value>, path: &[String], v: Value) {
    let (last, parents) = path.split_last().expect("non-empty path");
    let mut cur = out;
    for seg in parents {
        cur = cur
            .entry(seg.clone())
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .expect("projection inserts objects only at struct positions");
    }
    cur.insert(last.clone(), v);
}

// ---------------------------------------------------------------------
// KeyRecorder: a serde `Serializer` that records struct field names.
// ---------------------------------------------------------------------

#[derive(Debug)]
struct RecordError(String);

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RecordError {}

impl ser::Error for RecordError {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        RecordError(msg.to_string())
    }
}

/// Records the field-name tree of whatever it serializes. Structs recurse
/// (both `serialize_field` and `skip_field`, which serde-derive calls for
/// a field `skip_serializing_if` left out -- that is what makes skipped
/// fields addressable); `Some`/newtypes are transparent; everything else
/// is an opaque leaf whose contents are never visited.
struct KeyRecorder;

struct StructRecorder(BTreeMap<&'static str, KeyTree>);

/// Accepts and ignores elements of a map/seq/tuple/enum variant.
struct Ignore;

type R = Result<KeyTree, RecordError>;

impl ser::Serializer for KeyRecorder {
    type Ok = KeyTree;
    type Error = RecordError;
    type SerializeSeq = Ignore;
    type SerializeTuple = Ignore;
    type SerializeTupleStruct = Ignore;
    type SerializeTupleVariant = Ignore;
    type SerializeMap = Ignore;
    type SerializeStruct = StructRecorder;
    type SerializeStructVariant = Ignore;

    fn serialize_bool(self, _: bool) -> R { Ok(KeyTree::opaque()) }
    fn serialize_i8(self, _: i8) -> R { Ok(KeyTree::opaque()) }
    fn serialize_i16(self, _: i16) -> R { Ok(KeyTree::opaque()) }
    fn serialize_i32(self, _: i32) -> R { Ok(KeyTree::opaque()) }
    fn serialize_i64(self, _: i64) -> R { Ok(KeyTree::opaque()) }
    fn serialize_u8(self, _: u8) -> R { Ok(KeyTree::opaque()) }
    fn serialize_u16(self, _: u16) -> R { Ok(KeyTree::opaque()) }
    fn serialize_u32(self, _: u32) -> R { Ok(KeyTree::opaque()) }
    fn serialize_u64(self, _: u64) -> R { Ok(KeyTree::opaque()) }
    fn serialize_f32(self, _: f32) -> R { Ok(KeyTree::opaque()) }
    fn serialize_f64(self, _: f64) -> R { Ok(KeyTree::opaque()) }
    fn serialize_char(self, _: char) -> R { Ok(KeyTree::opaque()) }
    fn serialize_str(self, _: &str) -> R { Ok(KeyTree::opaque()) }
    fn serialize_bytes(self, _: &[u8]) -> R { Ok(KeyTree::opaque()) }
    fn serialize_none(self) -> R { Ok(KeyTree::opaque()) }
    fn serialize_some<T: ?Sized + Serialize>(self, v: &T) -> R { v.serialize(self) }
    fn serialize_unit(self) -> R { Ok(KeyTree::opaque()) }
    fn serialize_unit_struct(self, _: &'static str) -> R { Ok(KeyTree::opaque()) }
    fn serialize_unit_variant(self, _: &'static str, _: u32, _: &'static str) -> R {
        Ok(KeyTree::opaque())
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(self, _: &'static str, v: &T) -> R {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> R {
        Ok(KeyTree::opaque())
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Ignore, RecordError> { Ok(Ignore) }
    fn serialize_tuple(self, _: usize) -> Result<Ignore, RecordError> { Ok(Ignore) }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Ignore, RecordError> {
        Ok(Ignore)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Ignore, RecordError> {
        Ok(Ignore)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Ignore, RecordError> { Ok(Ignore) }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<StructRecorder, RecordError> {
        Ok(StructRecorder(BTreeMap::new()))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Ignore, RecordError> {
        Ok(Ignore)
    }
}

impl ser::SerializeStruct for StructRecorder {
    type Ok = KeyTree;
    type Error = RecordError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, key: &'static str, v: &T) -> Result<(), RecordError> {
        self.0.insert(key, v.serialize(KeyRecorder)?);
        Ok(())
    }
    fn skip_field(&mut self, key: &'static str) -> Result<(), RecordError> {
        self.0.entry(key).or_insert_with(KeyTree::opaque);
        Ok(())
    }
    fn end(self) -> R {
        Ok(KeyTree { children: Some(self.0), unchecked: false })
    }
}

macro_rules! ignore_impl {
    ($trait:ident, $method:ident $(, $extra:ident)*) => {
        impl ser::$trait for Ignore {
            type Ok = KeyTree;
            type Error = RecordError;
            fn $method<T: ?Sized + Serialize>(&mut self, $($extra: &'static str,)* _: &T) -> Result<(), RecordError> {
                Ok(())
            }
            fn end(self) -> R { Ok(KeyTree::opaque()) }
        }
    };
}
ignore_impl!(SerializeSeq, serialize_element);
ignore_impl!(SerializeTuple, serialize_element);
ignore_impl!(SerializeTupleStruct, serialize_field);
ignore_impl!(SerializeTupleVariant, serialize_field);
ignore_impl!(SerializeStructVariant, serialize_field, _key);

impl ser::SerializeMap for Ignore {
    type Ok = KeyTree;
    type Error = RecordError;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, _: &T) -> Result<(), RecordError> { Ok(()) }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, _: &T) -> Result<(), RecordError> { Ok(()) }
    fn end(self) -> R { Ok(KeyTree::opaque()) }
}
