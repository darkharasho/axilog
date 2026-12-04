//! Container layout (all little-endian):
//!
//! ```text
//! header:    magic[8] major u16, minor u16, flags u32, section_count u32   (20 bytes)
//! directory: section_count * entry (33 bytes):
//!            id[4], codec u8, offset u64, stored_len u64, raw_len u64, crc32c u32
//! sections:  stored bytes, in directory order
//! ```
//!
//! The crc32c covers the stored (possibly compressed) bytes.

use crate::error::FormatError;
use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};

pub const MAGIC: [u8; 8] = *b"AXLOG\0\r\n";
pub const VERSION: (u16, u16) = (1, 1);

pub type SectionId = [u8; 4];

const HEADER_LEN: usize = 20;
const ENTRY_LEN: usize = 33;
/// Floor for the `raw_len` sanity cap, so tiny files with small sections still read.
const MIN_RAW_CAP: u64 = 1 << 20;
const ZSTD_LEVEL: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Codec {
    None = 0,
    Zstd = 1,
}

/// A decoded section; `data` is uncompressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub id: SectionId,
    /// How the section is stored. A section holding zstd columns (tag 14) must stay
    /// [`Codec::None`], so a rewrite keeps the codec a section was read with.
    pub codec: Codec,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
struct Entry {
    id: SectionId,
    codec: u8,
    offset: usize,
    stored_len: usize,
    raw_len: u64,
    crc: u32,
}

/// A parsed directory over borrowed bytes. Sections are decoded on demand.
#[derive(Debug, Clone)]
pub struct Container<'a> {
    bytes: &'a [u8],
    pub version: (u16, u16),
    entries: Vec<Entry>,
    /// What the inflation budget has left after every section's `raw_len`.
    spare_budget: u64,
}

fn name(id: SectionId) -> String {
    String::from_utf8_lossy(&id).into_owned()
}

/// True if `bytes` starts with the `.axlog` magic.
pub fn is_axlog(bytes: &[u8]) -> bool {
    bytes.starts_with(&MAGIC)
}

/// One directory entry's worth of already-stored bytes, for [`write_raw`].
pub(crate) struct RawEntry<'a> {
    pub id: SectionId,
    /// The codec byte as stored (kept verbatim, so a codec this version does not know survives).
    pub codec: u8,
    pub raw_len: u64,
    pub stored: Cow<'a, [u8]>,
    /// The crc32c of `stored`. A copied section keeps the one it had, so a rewrite never
    /// turns a corrupt section into one that looks sound.
    pub crc: u32,
}

/// Write a container from entries whose stored bytes are final.
pub(crate) fn write_raw(entries: &[RawEntry<'_>]) -> Result<Vec<u8>, FormatError> {
    let count = u32::try_from(entries.len())
        .map_err(|_| FormatError::Write(format!("{} sections", entries.len())))?;
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.0.to_le_bytes());
    out.extend_from_slice(&VERSION.1.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    let mut offset = (HEADER_LEN + ENTRY_LEN * entries.len()) as u64;
    for e in entries {
        out.extend_from_slice(&e.id);
        out.push(e.codec);
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&(e.stored.len() as u64).to_le_bytes());
        out.extend_from_slice(&e.raw_len.to_le_bytes());
        out.extend_from_slice(&e.crc.to_le_bytes());
        offset += e.stored.len() as u64;
    }
    for e in entries {
        out.extend_from_slice(&e.stored);
    }
    Ok(out)
}

/// Store one section's data per its codec.
pub(crate) fn store_section<'a>(id: SectionId, codec: Codec, data: &'a [u8]) -> Result<RawEntry<'a>, FormatError> {
    let stored = match codec {
        Codec::None => Cow::Borrowed(data),
        Codec::Zstd => zstd::bulk::compress(data, ZSTD_LEVEL)
            .map(Cow::Owned)
            .map_err(|e| FormatError::Write(format!("section {}: zstd: {e}", name(id))))?,
    };
    let crc = crc32c::crc32c(&stored);
    Ok(RawEntry { id, codec: codec as u8, raw_len: data.len() as u64, stored, crc })
}

/// Write a container. Fails only if zstd fails or there are more than `u32::MAX` sections.
pub fn write_container(sections: &[(SectionId, Codec, &[u8])]) -> Result<Vec<u8>, FormatError> {
    let entries: Vec<RawEntry<'_>> = sections
        .iter()
        .map(|(id, codec, data)| store_section(*id, *codec, data))
        .collect::<Result<_, _>>()?;
    write_raw(&entries)
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// The inflation budget for a file of `file_len` bytes: 64 times its size, floor 1 MiB.
pub(crate) fn inflate_cap(file_len: usize) -> u64 {
    (file_len as u64).saturating_mul(64).max(MIN_RAW_CAP)
}

fn truncated(what: &str) -> FormatError {
    FormatError::Truncated {
        what: what.to_string(),
    }
}

/// Validate the header and directory in `head` (the header plus directory bytes, or the
/// whole file) against the real file length. Returns the version, the entries and what the
/// inflation budget has left. Shared by whole-file and seekable reads, so both accept
/// exactly the same files.
fn parse_directory(
    head: &[u8],
    file_len: u64,
) -> Result<(u16, u16, Vec<Entry>, u64), FormatError> {
    if !is_axlog(head) {
        // A strict prefix of the magic is a cut-short axlog file, not a foreign one.
        if !head.is_empty() && MAGIC.starts_with(head) {
            return Err(truncated("header"));
        }
        return Err(FormatError::BadMagic);
    }
    let major = u16_at(head, 8).ok_or_else(|| truncated("header"))?;
    let minor = u16_at(head, 10).ok_or_else(|| truncated("header"))?;
    let _flags = u32_at(head, 12).ok_or_else(|| truncated("header"))?;
    let count = u32_at(head, 16).ok_or_else(|| truncated("header"))? as usize;
    if major != VERSION.0 {
        return Err(FormatError::UnsupportedMajor(major));
    }
    let dir_end = count
        .checked_mul(ENTRY_LEN)
        .and_then(|n| n.checked_add(HEADER_LEN))
        .filter(|&e| e <= head.len() && e as u64 <= file_len)
        .ok_or_else(|| truncated("section directory"))?;
    let cap = inflate_cap(usize::try_from(file_len).unwrap_or(usize::MAX));
    let mut raw_total = 0u64;
    let mut seen = std::collections::HashSet::with_capacity(count);
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let at = HEADER_LEN + i * ENTRY_LEN;
        let e = &head[at..at + ENTRY_LEN];
        let id: SectionId = [e[0], e[1], e[2], e[3]];
        let codec = e[4];
        let (offset, stored_len, raw_len) = (
            u64_at(e, 5).unwrap_or(0),
            u64_at(e, 13).unwrap_or(0),
            u64_at(e, 21).unwrap_or(0),
        );
        let crc = u32_at(e, 29).unwrap_or(0);
        let end = offset.checked_add(stored_len);
        let in_file = offset >= dir_end as u64 && end.is_some_and(|x| x <= file_len);
        if !in_file {
            return Err(truncated(&format!(
                "section {} extends past end of file",
                name(id)
            )));
        }
        if codec == Codec::None as u8 && raw_len != stored_len {
            return Err(FormatError::Corrupt(format!(
                "section {}: codec 0 with raw_len {raw_len} != stored_len {stored_len}",
                name(id)
            )));
        }
        raw_total = raw_total.saturating_add(raw_len);
        if raw_total > cap {
            return Err(FormatError::Corrupt(format!(
                "section {}: sections declare more than the {cap}-byte inflation budget",
                name(id)
            )));
        }
        if !seen.insert(id) {
            return Err(FormatError::Corrupt(format!(
                "duplicate section id {}",
                name(id)
            )));
        }
        entries.push(Entry {
            id,
            codec,
            offset: offset as usize,
            stored_len: stored_len as usize,
            raw_len,
            crc,
        });
    }
    // Stored ranges may not overlap (empty sections overlap nothing), so one stored byte is
    // never inflated twice.
    let mut ranges: Vec<&Entry> = entries.iter().filter(|e| e.stored_len > 0).collect();
    ranges.sort_unstable_by_key(|e| e.offset);
    for w in ranges.windows(2) {
        if w[1].offset < w[0].offset + w[0].stored_len {
            return Err(FormatError::Corrupt(format!(
                "sections {} and {} overlap",
                name(w[0].id),
                name(w[1].id)
            )));
        }
    }
    Ok((major, minor, entries, cap - raw_total))
}

/// Verify a section's crc, then decompress it.
fn decode_section<'s>(e: &Entry, stored: &'s [u8]) -> Result<Cow<'s, [u8]>, FormatError> {
    let id = e.id;
    if crc32c::crc32c(stored) != e.crc {
        return Err(FormatError::Checksum { section: name(id) });
    }
    let raw = match e.codec {
        0 => Cow::Borrowed(stored),
        1 => Cow::Owned(zstd::bulk::decompress(stored, e.raw_len as usize).map_err(|err| {
            FormatError::Corrupt(format!("section {}: zstd: {err}", name(id)))
        })?),
        c => {
            return Err(FormatError::Corrupt(format!(
                "section {}: unknown codec {c}",
                name(id)
            )))
        }
    };
    if raw.len() as u64 != e.raw_len {
        return Err(FormatError::Corrupt(format!(
            "section {}: length {} != declared {}",
            name(id),
            raw.len(),
            e.raw_len
        )));
    }
    Ok(raw)
}

pub fn read_container(bytes: &[u8]) -> Result<Container<'_>, FormatError> {
    let (major, minor, entries, spare_budget) = parse_directory(bytes, bytes.len() as u64)?;
    Ok(Container {
        bytes,
        version: (major, minor),
        entries,
        spare_budget,
    })
}

fn io_err(what: &str, e: std::io::Error) -> FormatError {
    FormatError::Corrupt(format!("{what}: {e}"))
}

/// Read the stored bytes of section `id` through `Read + Seek`, touching only the header,
/// the directory and that section. Validation matches [`read_container`].
pub fn read_section_from<R: Read + Seek>(
    r: &mut R,
    id: SectionId,
) -> Result<Option<Vec<u8>>, FormatError> {
    let file_len = r.seek(SeekFrom::End(0)).map_err(|e| io_err("seek", e))?;
    r.seek(SeekFrom::Start(0)).map_err(|e| io_err("seek", e))?;
    let mut head = Vec::new();
    r.take(HEADER_LEN as u64)
        .read_to_end(&mut head)
        .map_err(|e| io_err("read header", e))?;
    // With a full header, also read the directory it announces (never past the file's end).
    if let Some(count) = u32_at(&head, 16).filter(|_| is_axlog(&head)) {
        let dir_len =
            (count as u64 * ENTRY_LEN as u64).min(file_len.saturating_sub(HEADER_LEN as u64));
        r.take(dir_len)
            .read_to_end(&mut head)
            .map_err(|e| io_err("read directory", e))?;
    }
    let (_, _, entries, _) = parse_directory(&head, file_len)?;
    let Some(e) = entries.iter().find(|e| e.id == id) else {
        return Ok(None);
    };
    r.seek(SeekFrom::Start(e.offset as u64))
        .map_err(|e| io_err("seek", e))?;
    let mut stored = Vec::with_capacity(e.stored_len);
    r.take(e.stored_len as u64)
        .read_to_end(&mut stored)
        .map_err(|err| io_err("read section", err))?;
    if stored.len() != e.stored_len {
        return Err(truncated(&format!("section {}", name(id))));
    }
    Ok(Some(decode_section(e, &stored)?.into_owned()))
}

impl<'a> Container<'a> {
    /// The file's inflation budget (64 times its size, floor 1 MiB) minus every section's
    /// `raw_len`. Zstd columns (tag 14) in the tables a reader decodes must fit in this.
    pub fn spare_budget(&self) -> u64 {
        self.spare_budget
    }

    /// Ids of all sections present, in file order.
    pub fn ids(&self) -> impl Iterator<Item = SectionId> + '_ {
        self.entries.iter().map(|e| e.id)
    }

    /// Every section as stored: no crc check, no decompression. For copying into a new file.
    pub(crate) fn raw_entries(&self) -> Result<Vec<RawEntry<'a>>, FormatError> {
        self.entries
            .iter()
            .map(|e| {
                let stored = self
                    .bytes
                    .get(e.offset..e.offset + e.stored_len)
                    .ok_or_else(|| truncated(&format!("section {}", name(e.id))))?;
                Ok(RawEntry { id: e.id, codec: e.codec, raw_len: e.raw_len, stored: Cow::Borrowed(stored), crc: e.crc })
            })
            .collect()
    }

    /// Check every section's crc32c against the directory, over the stored bytes: nothing is
    /// decompressed. The first bad section is reported as [`FormatError::Checksum`].
    pub fn verify_crcs(&self) -> Result<(), FormatError> {
        for e in &self.entries {
            let stored = self
                .bytes
                .get(e.offset..e.offset + e.stored_len)
                .ok_or_else(|| truncated(&format!("section {}", name(e.id))))?;
            if crc32c::crc32c(stored) != e.crc {
                return Err(FormatError::Checksum { section: name(e.id) });
            }
        }
        Ok(())
    }

    /// The codec a section is stored with (0 = none, 1 = zstd), or `None` if absent.
    pub fn codec(&self, id: SectionId) -> Option<u8> {
        self.entries.iter().find(|e| e.id == id).map(|e| e.codec)
    }

    /// Decode one section: verify its crc, then decompress. `Ok(None)` if absent.
    pub fn section(&self, id: SectionId) -> Result<Option<Vec<u8>>, FormatError> {
        Ok(self.section_ref(id)?.map(Cow::into_owned))
    }

    /// Like [`section`](Self::section), but an uncompressed section is borrowed from the file
    /// bytes instead of copied.
    pub fn section_ref(&self, id: SectionId) -> Result<Option<Cow<'a, [u8]>>, FormatError> {
        let Some(e) = self.entries.iter().find(|e| e.id == id) else {
            return Ok(None);
        };
        let stored = self
            .bytes
            .get(e.offset..e.offset + e.stored_len)
            .ok_or_else(|| truncated(&format!("section {}", name(id))))?;
        Ok(Some(decode_section(e, stored)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let big: Vec<u8> = (0..5000u32).flat_map(|i| (i % 7).to_le_bytes()).collect();
        write_container(&[
            (*b"META", Codec::None, b"hello meta"),
            (*b"EVNT", Codec::Zstd, &big),
        ])
        .unwrap()
    }

    fn patch(b: &mut [u8], at: usize, v: &[u8]) {
        b[at..at + v.len()].copy_from_slice(v);
    }

    #[test]
    fn round_trips_sections() {
        let big: Vec<u8> = (0..5000u32).flat_map(|i| (i % 7).to_le_bytes()).collect();
        let f = sample();
        let c = read_container(&f).unwrap();
        assert_eq!(c.version, (1, 1));
        assert_eq!(c.section(*b"META").unwrap().unwrap(), b"hello meta");
        assert_eq!(c.section(*b"EVNT").unwrap().unwrap(), big);
        assert_eq!(c.section(*b"NOPE").unwrap(), None);
    }

    #[test]
    fn unknown_sections_are_skipped() {
        let f = write_container(&[
            (*b"META", Codec::None, b"m"),
            (*b"ZZZZ", Codec::Zstd, b"future stuff"),
            (*b"EVNT", Codec::None, b"e"),
        ])
        .unwrap();
        let c = read_container(&f).unwrap();
        assert_eq!(c.section(*b"ZZZZ").unwrap().unwrap(), b"future stuff");
        assert_eq!(c.section(*b"META").unwrap().unwrap(), b"m");
        assert_eq!(c.section(*b"EVNT").unwrap().unwrap(), b"e");
    }

    #[test]
    fn higher_minor_reads() {
        let mut f = sample();
        patch(&mut f, 10, &7u16.to_le_bytes());
        assert_eq!(read_container(&f).unwrap().version, (1, 7));
    }

    #[test]
    fn higher_major_refused() {
        let mut f = sample();
        patch(&mut f, 8, &2u16.to_le_bytes());
        assert_eq!(
            read_container(&f).unwrap_err(),
            FormatError::UnsupportedMajor(2)
        );
    }

    #[test]
    fn bad_crc_names_section() {
        let mut f = sample();
        let last = f.len() - 1; // EVNT is stored last
        f[last] ^= 0xff;
        let c = read_container(&f).unwrap();
        assert_eq!(
            c.section(*b"EVNT").unwrap_err(),
            FormatError::Checksum {
                section: "EVNT".into()
            }
        );
        assert!(c.section(*b"META").is_ok());
    }

    #[test]
    fn verify_crcs_checks_every_section() {
        let f = sample();
        assert_eq!(read_container(&f).unwrap().verify_crcs(), Ok(()));
        let mut bad = f.clone();
        let last = bad.len() - 1; // EVNT is stored last
        bad[last] ^= 0xff;
        assert_eq!(
            read_container(&bad).unwrap().verify_crcs(),
            Err(FormatError::Checksum { section: "EVNT".into() })
        );
        let mut bad = f;
        bad[HEADER_LEN + 2 * ENTRY_LEN] ^= 0xff; // first byte of META, stored first
        assert_eq!(
            read_container(&bad).unwrap().verify_crcs(),
            Err(FormatError::Checksum { section: "META".into() })
        );
    }

    #[test]
    fn truncated_file_errors() {
        let f = sample();
        for n in 0..=f.len() {
            if let Ok(c) = read_container(&f[..n]) {
                for id in c.ids().collect::<Vec<_>>() {
                    let _ = c.section(id);
                }
            }
        }
        assert!(read_container(&f[..f.len() - 1]).is_err());
        assert!(read_container(&f[..0]).is_err());
    }

    #[test]
    fn directory_past_eof_errors() {
        let mut f = sample();
        patch(&mut f, HEADER_LEN + 5, &u64::MAX.to_le_bytes());
        assert!(matches!(
            read_container(&f).unwrap_err(),
            FormatError::Truncated { .. } | FormatError::Corrupt(_)
        ));
    }

    #[test]
    fn huge_raw_len_refused() {
        let mut f = sample();
        patch(&mut f, HEADER_LEN + ENTRY_LEN + 21, &u64::MAX.to_le_bytes());
        assert!(matches!(
            read_container(&f).unwrap_err(),
            FormatError::Corrupt(_)
        ));
    }

    #[test]
    fn duplicate_section_ids_are_corrupt() {
        let f = write_container(&[
            (*b"VIEW", Codec::None, b"one"),
            (*b"VIEW", Codec::None, b"two"),
        ])
        .unwrap();
        match read_container(&f).unwrap_err() {
            FormatError::Corrupt(m) => assert!(m.contains("VIEW"), "{m}"),
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn is_axlog_checks_magic() {
        assert!(is_axlog(&sample()));
        assert!(!is_axlog(b"EVTC20240101"));
        assert!(!is_axlog(b"PK\x03\x04"));
        assert!(!is_axlog(b""));
    }

    /// A container with raw directory entries: `(id, codec, offset, stored_len, raw_len)`,
    /// followed by `body`. Offsets are relative to the end of the directory. Crcs are 0.
    fn raw_file(entries: &[([u8; 4], u8, u64, u64, u64)], body: &[u8]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        let dir_end = (HEADER_LEN + ENTRY_LEN * entries.len()) as u64;
        for &(id, codec, off, stored, raw) in entries {
            out.extend_from_slice(&id);
            out.push(codec);
            out.extend_from_slice(&(dir_end + off).to_le_bytes());
            out.extend_from_slice(&stored.to_le_bytes());
            out.extend_from_slice(&raw.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
        }
        out.extend_from_slice(body);
        out
    }

    fn corrupt_msg(f: &[u8]) -> String {
        match read_container(f) {
            Err(FormatError::Corrupt(m)) => m,
            Err(e) => panic!("expected Corrupt, got {e:?}"),
            Ok(_) => panic!("expected Corrupt, got Ok"),
        }
    }

    #[test]
    fn many_sections_read_quickly() {
        // ~100k directory entries (3.3 MB of directory). A quadratic duplicate check would
        // do ~5e9 comparisons here.
        let n = 100_000u32;
        let ids: Vec<[u8; 4]> = (0..n).map(|i| i.to_le_bytes()).collect();
        let secs: Vec<(SectionId, Codec, &[u8])> =
            ids.iter().map(|id| (*id, Codec::None, &b""[..])).collect();
        let f = write_container(&secs).unwrap();
        let t = std::time::Instant::now();
        assert_eq!(read_container(&f).unwrap().ids().count(), n as usize);
        // The last id repeats the first: still caught.
        let mut dup = secs.clone();
        dup.push((ids[0], Codec::None, b""));
        let f = write_container(&dup).unwrap();
        assert!(corrupt_msg(&f).contains("duplicate"));
        assert!(t.elapsed() < std::time::Duration::from_secs(5), "{:?}", t.elapsed());
    }

    #[test]
    fn overlapping_sections_refused() {
        let body = [0u8; 64];
        // Same bytes twice.
        let f = raw_file(&[(*b"AAAA", 0, 0, 64, 64), (*b"BBBB", 0, 0, 64, 64)], &body);
        assert!(corrupt_msg(&f).contains("overlap"));
        // Partial overlap, listed out of file order.
        let f = raw_file(&[(*b"AAAA", 0, 32, 32, 32), (*b"BBBB", 0, 0, 33, 33)], &body);
        assert!(corrupt_msg(&f).contains("overlap"));
        // Adjacent, and empty sections anywhere, are fine.
        let f = raw_file(
            &[(*b"AAAA", 0, 32, 32, 32), (*b"BBBB", 0, 0, 32, 32), (*b"CCCC", 0, 10, 0, 0)],
            &body,
        );
        assert!(read_container(&f).is_ok());
    }

    #[test]
    fn total_raw_len_capped() {
        // A small file: the budget is the 1 MiB floor. Each section alone is under it, the
        // two together are not.
        let body = [0u8; 64];
        let half = (MIN_RAW_CAP / 2) + 1;
        let f = raw_file(&[(*b"AAAA", 1, 0, 32, half), (*b"BBBB", 1, 32, 32, half)], &body);
        assert!(corrupt_msg(&f).contains("budget"), "{}", corrupt_msg(&f));
        let f = raw_file(&[(*b"AAAA", 1, 0, 32, half - 1), (*b"BBBB", 1, 32, 32, half - 1)], &body);
        assert!(read_container(&f).is_ok());
        // ~30k entries pointing at one tiny frame: refused by the overlap rule before any
        // inflation, whatever the budget.
        let entries: Vec<_> =
            (0..30_000u32).map(|i| (i.to_le_bytes(), 1u8, 0u64, 16u64, 1u64 << 20)).collect();
        assert!(read_container(&raw_file(&entries, &body)).is_err());
    }

    #[test]
    fn codec0_raw_len_must_equal_stored_len() {
        let body = [0u8; 64];
        let f = raw_file(&[(*b"AAAA", 0, 0, 64, 65)], &body);
        let m = corrupt_msg(&f);
        assert!(m.contains("AAAA") && m.contains("raw_len"), "{m}");
        let f = raw_file(&[(*b"AAAA", 0, 0, 64, 63)], &body);
        assert!(read_container(&f).is_err());
    }

    #[test]
    fn nonzero_flags_ignored() {
        let mut f = sample();
        patch(&mut f, 12, &0xffff_ffffu32.to_le_bytes());
        let c = read_container(&f).unwrap();
        assert_eq!(c.section(*b"META").unwrap().unwrap(), b"hello meta");
    }

    #[test]
    fn concatenated_zstd_frames_read() {
        let (a, b) = (vec![1u8; 3000], vec![2u8; 5000]);
        let mut stored = zstd::bulk::compress(&a, 3).unwrap();
        stored.extend_from_slice(&zstd::bulk::compress(&b, 19).unwrap());
        let mut f = raw_file(&[(*b"AAAA", 1, 0, stored.len() as u64, 8000)], &stored);
        let crc = crc32c::crc32c(&stored).to_le_bytes();
        patch(&mut f, HEADER_LEN + 29, &crc);
        let got = read_container(&f).unwrap().section(*b"AAAA").unwrap().unwrap();
        assert_eq!(got, [a, b].concat());
    }
}
