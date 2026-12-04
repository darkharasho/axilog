//! The public `.axlog` file API: whole-file read and write, and EVTC conversion.

use crate::columns::ColumnReader;
use crate::container::{
    read_container, read_section_from, store_section, write_container, write_raw, Codec, Container, Section,
    SectionId,
};
use crate::error::FormatError;
use crate::evtc::{parse_evtc, render_evtc, Evtc, EvtcAgent, EvtcHeader, EvtcSkill};
use crate::meta::{decode_meta, encode_meta, Meta, META_ID};
use crate::tables::{
    agents_from, encode_agents, encode_events, encode_events_with, encode_head, encode_skills,
    head_from, skills_from, EventColumns,
};
use std::borrow::Cow;

pub const HEAD_ID: SectionId = *b"HEAD";
pub const AGNT_ID: SectionId = *b"AGNT";
pub const SKIL_ID: SectionId = *b"SKIL";
pub const EVNT_ID: SectionId = *b"EVNT";

const RESERVED: [SectionId; 5] = [META_ID, HEAD_ID, AGNT_ID, SKIL_ID, EVNT_ID];

/// A decoded `.axlog` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxlogFile {
    pub meta: Meta,
    pub evtc: Evtc,
    /// Sections this crate version does not model (`VIEW`, fact sections, ...),
    /// kept in file order and written back unchanged. A caller that changes `evtc` must
    /// remove `RSLT` from `extra`.
    pub extra: Vec<Section>,
}

/// Parse inflated EVTC bytes into an `AxlogFile` with no extra sections.
pub fn from_evtc_bytes(evtc: &[u8], meta: Meta) -> Result<AxlogFile, FormatError> {
    Ok(AxlogFile { meta, evtc: parse_evtc(evtc)?, extra: Vec::new() })
}

/// Render the EVTC bytes back, exactly as they were parsed.
pub fn to_evtc_bytes(f: &AxlogFile) -> Vec<u8> {
    render_evtc(&f.evtc)
}

/// Serialize to `.axlog` bytes. Section order: `META`, `HEAD`, `AGNT`, `SKIL`, `EVNT`, then
/// `extra`, each with its own codec. Every section is zstd-compressed, except `EVNT`, whose
/// columns are each their own zstd frame.
///
/// If that layout would be over the reader's inflation budget (64 times the file size, floor
/// 1 MiB: only possible when the data compresses more than 64:1, such as a long run of
/// identical events), the file is written uncompressed instead: every section codec 0 and
/// `EVNT` as plain columns, which always fits.
///
/// A caller that changes `evtc` must remove `RSLT` from `extra`: stored results describe the
/// events they were made from.
///
/// # Errors
/// [`FormatError::Write`] if an `extra` section uses one of the five reserved ids, two `extra`
/// sections share an id, a table has more than `u32::MAX` rows, zstd fails, or the output
/// would still be refused by [`read_axlog`] (an `extra` section alone over the budget).
pub fn write_axlog(f: &AxlogFile) -> Result<Vec<u8>, FormatError> {
    let id_name = |id: &SectionId| String::from_utf8_lossy(id).into_owned();
    for (i, s) in f.extra.iter().enumerate() {
        if RESERVED.contains(&s.id) {
            return Err(FormatError::Write(format!(
                "extra section id {} is reserved",
                id_name(&s.id)
            )));
        }
        if f.extra[..i].iter().any(|o| o.id == s.id) {
            return Err(FormatError::Write(format!(
                "duplicate extra section id {}",
                id_name(&s.id)
            )));
        }
    }
    let meta = encode_meta(&f.meta);
    let head = encode_head(&f.evtc.header, &f.evtc.trailing)?;
    let agnt = encode_agents(&f.evtc.agents)?;
    let skil = encode_skills(&f.evtc.skills)?;
    let out = layout(f, [&meta, &head, &agnt, &skil], &encode_events(&f.evtc.events)?, true)?;
    let first = match fits(&out) {
        Ok(()) => return Ok(out),
        Err(e) => e,
    };
    let out = layout(f, [&meta, &head, &agnt, &skil], &encode_events_with(&f.evtc.events, false)?, false)?;
    fits(&out).map_err(|e| {
        FormatError::Write(format!(
            "output would not read back, compressed ({first}) or not ({e})"
        ))
    })?;
    Ok(out)
}

/// Append `s` to an existing `.axlog` file, copying every section it already has byte for byte
/// (stored bytes, codec and crc unchanged, no recompression) and writing format version 1.2.
///
/// # Errors
/// [`FormatError::Write`] if `s.id` is reserved or already present, or the result would be
/// refused by the reader's size rules (the same check [`write_axlog`] applies). Any error
/// reading `axlog` is returned as is.
pub fn add_section(axlog: &[u8], s: &Section) -> Result<Vec<u8>, FormatError> {
    let name = String::from_utf8_lossy(&s.id).into_owned();
    if RESERVED.contains(&s.id) {
        return Err(FormatError::Write(format!("section id {name} is reserved")));
    }
    let c = read_container(axlog)?;
    if c.ids().any(|id| id == s.id) {
        return Err(FormatError::Write(format!("duplicate section id {name}")));
    }
    let mut entries = c.raw_entries()?;
    entries.push(store_section(s.id, s.codec, &s.data)?);
    let out = write_raw(&entries)?;
    fits(&out).map_err(|e| FormatError::Write(format!("output would not read back: {e}")))?;
    Ok(out)
}

/// Lay out the container: the four small sections zstd-coded when `compress` (else codec 0),
/// `EVNT` always codec 0, then the extras with their own codecs.
fn layout(
    f: &AxlogFile,
    [meta, head, agnt, skil]: [&[u8]; 4],
    evnt: &[u8],
    compress: bool,
) -> Result<Vec<u8>, FormatError> {
    let small = if compress { Codec::Zstd } else { Codec::None };
    let mut sections: Vec<(SectionId, Codec, &[u8])> = vec![
        (META_ID, small, meta),
        (HEAD_ID, small, head),
        (AGNT_ID, small, agnt),
        (SKIL_ID, small, skil),
        // Compressed column by column, or stored plain; see `encode_events`.
        (EVNT_ID, Codec::None, evnt),
    ];
    sections.extend(f.extra.iter().map(|s| (s.id, s.codec, s.data.as_slice())));
    write_container(&sections)
}

/// Check written bytes against the reader's size rules: the container's directory and the
/// tables' zstd columns against the file's inflation budget. Reads directories only.
fn fits(out: &[u8]) -> Result<(), FormatError> {
    fits_container(&read_container(out)?)
}

fn fits_container(c: &Container<'_>) -> Result<(), FormatError> {
    let mut budget = c.spare_budget();
    for id in [HEAD_ID, AGNT_ID, SKIL_ID, EVNT_ID] {
        let data = section_bytes(c, id)?;
        table(c, id, &data, &mut budget)?;
    }
    Ok(())
}

/// The checks [`read_axlog_tables`] makes that need no event decoding: every section's crc
/// (unknown sections too), `META` decodes if present, `HEAD`, `AGNT`, `SKIL` and `EVNT` are
/// present, and their zstd columns fit the file's inflation budget. The small sections are
/// decompressed; event columns are not.
pub fn check_axlog(c: &Container<'_>) -> Result<(), FormatError> {
    c.verify_crcs()?;
    if let Some(b) = c.section(META_ID)? {
        decode_meta(&b)?;
    }
    fits_container(c)
}

/// A `.axlog` file with every section decoded except the events, which are kept as checked
/// columns ([`EventColumns`]) instead of `Vec<EvtcEvent>`. For callers that turn events into
/// their own row type in one pass. Unknown sections are skipped.
pub struct AxlogTables {
    pub meta: Meta,
    pub header: EvtcHeader,
    pub agents: Vec<EvtcAgent>,
    pub skills: Vec<EvtcSkill>,
    /// EVTC bytes after the last whole event; see [`Evtc::trailing`].
    pub trailing: Vec<u8>,
    pub events: EventColumns<'static>,
}

/// Decode a `.axlog` file's tables, leaving the events as columns (see [`AxlogTables`]).
pub fn read_axlog_tables(bytes: &[u8]) -> Result<AxlogTables, FormatError> {
    let c = read_container(bytes)?;
    read_tables(&c)
}

/// Fetch a required column-table section. Uncompressed sections are borrowed from the file.
fn section_bytes<'a>(c: &Container<'a>, id: SectionId) -> Result<Cow<'a, [u8]>, FormatError> {
    c.section_ref(id)?.ok_or_else(|| {
        FormatError::Corrupt(format!("missing section {}", String::from_utf8_lossy(&id)))
    })
}

/// Parse a column table from a section. Its zstd columns (tag 14) draw on `budget`, the
/// file's inflation budget left after the sections and the tables parsed before it; only the
/// directory is read, nothing is inflated. A zstd column is refused inside a compressed
/// section, so compression never nests.
fn table<'b>(
    c: &Container<'_>,
    id: SectionId,
    data: &'b [u8],
    budget: &mut u64,
) -> Result<ColumnReader<'b>, FormatError> {
    let name = String::from_utf8_lossy(&id).into_owned();
    // The directory is checked against the budget below, after the nesting rule, so a
    // nested zstd column is reported as such.
    let r = ColumnReader::parse_capped(data, u64::MAX)?;
    if c.codec(id) != Some(Codec::None as u8) && r.has_zstd_columns() {
        return Err(FormatError::Corrupt(format!(
            "section {name}: zstd columns inside a compressed section"
        )));
    }
    let need = r.zstd_raw_total();
    if need > *budget {
        return Err(FormatError::Corrupt(format!(
            "section {name}: zstd columns declare {need} bytes, over the {} bytes left of the \
             file's inflation budget",
            *budget
        )));
    }
    *budget -= need;
    Ok(r)
}

fn read_tables(c: &Container<'_>) -> Result<AxlogTables, FormatError> {
    let meta = match c.section(META_ID)? {
        Some(b) => decode_meta(&b)?,
        None => Meta::default(),
    };
    let mut budget = c.spare_budget();
    let head = section_bytes(c, HEAD_ID)?;
    let (header, trailing) = head_from(&table(c, HEAD_ID, &head, &mut budget)?)?;
    let agnt = section_bytes(c, AGNT_ID)?;
    let agents = agents_from(&table(c, AGNT_ID, &agnt, &mut budget)?)?;
    let skil = section_bytes(c, SKIL_ID)?;
    let skills = skills_from(&table(c, SKIL_ID, &skil, &mut budget)?)?;
    // Borrowed when stored uncompressed (the writer's choice for `EVNT`, whose columns are
    // compressed one by one), so the section is not copied before its columns are inflated.
    let evnt = section_bytes(c, EVNT_ID)?;
    let events = EventColumns::from_reader(&table(c, EVNT_ID, &evnt, &mut budget)?)?.into_owned();
    Ok(AxlogTables { meta, header, agents, skills, trailing, events })
}

/// Decode a whole `.axlog` file. Unknown sections are kept in [`AxlogFile::extra`] with their
/// codec, except sections stored with a codec this version does not know, which are dropped.
/// Unknown columns inside the known tables are not kept, so a `read_axlog` -> [`write_axlog`]
/// round trip drops them and writes version 1.2.
pub fn read_axlog(bytes: &[u8]) -> Result<AxlogFile, FormatError> {
    let c = read_container(bytes)?;
    let t = read_tables(&c)?;
    let events = t.events.to_vec();
    let mut extra = Vec::new();
    for id in c.ids() {
        if RESERVED.contains(&id) {
            continue;
        }
        let codec = match c.codec(id) {
            Some(0) => Codec::None,
            Some(1) => Codec::Zstd,
            // A codec from a later version: this reader cannot decode the section, so it
            // skips it, like any section it does not know.
            _ => continue,
        };
        let data = c.section(id)?.unwrap_or_default();
        extra.push(Section { id, codec, data });
    }
    let AxlogTables { meta, header, agents, skills, trailing, .. } = t;
    Ok(AxlogFile { meta, evtc: Evtc { header, agents, skills, events, trailing }, extra })
}

/// Read only the `META` section; no other section is decompressed.
pub fn read_meta(bytes: &[u8]) -> Result<Meta, FormatError> {
    let c = read_container(bytes)?;
    match c.section(META_ID)? {
        Some(b) => decode_meta(&b),
        None => Ok(Meta::default()),
    }
}

/// Like [`read_meta`], but through `Read + Seek`: only the header, the directory and `META`
/// are read, so a few bytes of a large file suffice.
pub fn read_meta_from<R: std::io::Read + std::io::Seek>(r: &mut R) -> Result<Meta, FormatError> {
    match read_section_from(r, META_ID)? {
        Some(b) => decode_meta(&b),
        None => Ok(Meta::default()),
    }
}
