//! The public `.axlog` file API: whole-file read and write, and EVTC conversion.

use crate::container::{read_container, write_container, Codec, Section, SectionId};
use crate::error::FormatError;
use crate::evtc::{parse_evtc, render_evtc, Evtc};
use crate::meta::{decode_meta, encode_meta, Meta, META_ID};
use crate::tables::{
    decode_agents, decode_events, decode_head, decode_skills, encode_agents, encode_events,
    encode_head, encode_skills,
};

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
/// `extra`; every section is zstd-compressed.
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
        (EVNT_ID, Codec::Zstd, &evnt),
    ];
    sections.extend(f.extra.iter().map(|s| (s.id, Codec::Zstd, s.data.as_slice())));
    write_container(&sections)
}

/// Decode a whole `.axlog` file.
pub fn read_axlog(bytes: &[u8]) -> Result<AxlogFile, FormatError> {
    let c = read_container(bytes)?;
    let need = |id: SectionId| {
        c.section(id)?.ok_or_else(|| {
            FormatError::Corrupt(format!("missing section {}", String::from_utf8_lossy(&id)))
        })
    };
    let meta = match c.section(META_ID)? {
        Some(b) => decode_meta(&b)?,
        None => Meta::default(),
    };
    let (header, trailing) = decode_head(&need(HEAD_ID)?)?;
    let agents = decode_agents(&need(AGNT_ID)?)?;
    let skills = decode_skills(&need(SKIL_ID)?)?;
    let events = decode_events(&need(EVNT_ID)?)?;
    let mut extra = Vec::new();
    for id in c.ids() {
        if !RESERVED.contains(&id) {
            let data = c.section(id)?.unwrap_or_default();
            extra.push(Section { id, data });
        }
    }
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
