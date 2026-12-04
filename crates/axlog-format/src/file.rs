//! The public `.axlog` file API: whole-file read and write, and EVTC conversion.

use crate::columns::ColumnReader;
use crate::container::{read_container, write_container, Codec, Container, Section, SectionId};
use crate::error::FormatError;
use crate::evtc::{parse_evtc, render_evtc, Evtc, EvtcAgent, EvtcHeader, EvtcSkill};
use crate::meta::{decode_meta, encode_meta, Meta, META_ID};
use crate::tables::{
    agents_from, encode_agents, encode_events, encode_head, encode_skills, head_from,
    skills_from, EventColumns,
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
    /// kept in file order and written back unchanged.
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
/// `extra`. Every section is zstd-compressed, except `EVNT`, whose columns are each their own
/// zstd frame.
///
/// # Panics
/// If an `extra` section uses one of the five reserved ids, or two `extra` sections share an
/// id. Both are programmer errors; section ids are unique within a file.
pub fn write_axlog(f: &AxlogFile) -> Vec<u8> {
    for (i, s) in f.extra.iter().enumerate() {
        assert!(
            !f.extra[..i].iter().any(|o| o.id == s.id),
            "duplicate extra section id {}",
            String::from_utf8_lossy(&s.id)
        );
        assert!(
            !RESERVED.contains(&s.id),
            "extra section id {} is reserved",
            String::from_utf8_lossy(&s.id)
        );
    }
    let meta = encode_meta(&f.meta);
    let head = encode_head(&f.evtc.header, &f.evtc.trailing);
    let agnt = encode_agents(&f.evtc.agents);
    let skil = encode_skills(&f.evtc.skills);
    let evnt = encode_events(&f.evtc.events);
    let mut sections: Vec<(SectionId, Codec, &[u8])> = vec![
        (META_ID, Codec::Zstd, &meta),
        (HEAD_ID, Codec::Zstd, &head),
        (AGNT_ID, Codec::Zstd, &agnt),
        (SKIL_ID, Codec::Zstd, &skil),
        // Already compressed column by column; see `encode_events`.
        (EVNT_ID, Codec::None, &evnt),
    ];
    sections.extend(f.extra.iter().map(|s| (s.id, Codec::Zstd, s.data.as_slice())));
    write_container(&sections)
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

/// Decode a whole `.axlog` file.
pub fn read_axlog(bytes: &[u8]) -> Result<AxlogFile, FormatError> {
    let c = read_container(bytes)?;
    let t = read_tables(&c)?;
    let events = t.events.to_vec();
    let mut extra = Vec::new();
    for id in c.ids() {
        if !RESERVED.contains(&id) {
            let data = c.section(id)?.unwrap_or_default();
            extra.push(Section { id, data });
        }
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
