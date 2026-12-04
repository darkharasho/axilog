//! Small typed column table: row count, column directory, then column data.
//!
//! Layout: u32 rows, u16 column count; per column: u8 name length, name bytes, u8 type tag,
//! u64 byte length; then the column data in directory order. All little-endian.
//! Readers look columns up by name and ignore unknown ones.

use crate::error::FormatError;
use std::borrow::Cow;

pub const TAG_U8: u8 = 1;
pub const TAG_U16: u8 = 2;
pub const TAG_U32: u8 = 3;
pub const TAG_U64: u8 = 4;
pub const TAG_I16: u8 = 5;
pub const TAG_I32: u8 = 6;
pub const TAG_BYTES64: u8 = 10;
pub const TAG_BYTES4: u8 = 11;
pub const TAG_BYTES8: u8 = 12;
/// Variable-length blob; the length is not tied to the row count.
pub const TAG_BLOB: u8 = 13;
/// A fixed-width column compressed as its own zstd frame: inner tag u8 (the column's plain
/// tag), raw_len u64 (must equal `rows * width(inner)`), then the frame. Lets a reader
/// decompress a table's columns in parallel.
pub const TAG_ZSTD: u8 = 14;

/// Below this many raw bytes in total, compressed columns are decompressed on one thread.
const PARALLEL_MIN_RAW: usize = 256 << 10;
/// Most threads one table read uses.
const MAX_THREADS: usize = 8;

/// Fixed element width of a tag, or `None` for blobs and unknown tags.
fn tag_width(tag: u8) -> Option<usize> {
    Some(match tag {
        TAG_U8 => 1,
        TAG_U16 | TAG_I16 => 2,
        TAG_U32 | TAG_I32 | TAG_BYTES4 => 4,
        TAG_U64 | TAG_BYTES8 => 8,
        TAG_BYTES64 => 64,
        _ => return None,
    })
}

fn bad(msg: impl Into<String>) -> FormatError {
    FormatError::Corrupt(msg.into())
}

/// A fixed-width little-endian scalar usable as a column element.
pub trait Scalar: Copy {
    const TAG: u8;
    const WIDTH: usize;
    fn put(self, out: &mut Vec<u8>);
    fn get(b: &[u8]) -> Self;
}

macro_rules! scalar {
    ($t:ty, $tag:expr) => {
        impl Scalar for $t {
            const TAG: u8 = $tag;
            const WIDTH: usize = std::mem::size_of::<$t>();
            fn put(self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
            fn get(b: &[u8]) -> Self {
                <$t>::from_le_bytes(b.try_into().unwrap())
            }
        }
    };
}
scalar!(u8, TAG_U8);
scalar!(u16, TAG_U16);
scalar!(u32, TAG_U32);
scalar!(u64, TAG_U64);
scalar!(i16, TAG_I16);
scalar!(i32, TAG_I32);

/// Fixed-size byte arrays usable as a column element.
pub trait FixedBytes: Copy {
    const TAG: u8;
    const WIDTH: usize;
    fn as_slice(&self) -> &[u8];
    fn from_slice(b: &[u8]) -> Self;
}

macro_rules! fixed_bytes {
    ($n:expr, $tag:expr) => {
        impl FixedBytes for [u8; $n] {
            const TAG: u8 = $tag;
            const WIDTH: usize = $n;
            fn as_slice(&self) -> &[u8] {
                self
            }
            fn from_slice(b: &[u8]) -> Self {
                b.try_into().unwrap()
            }
        }
    };
}
fixed_bytes!(64, TAG_BYTES64);
fixed_bytes!(4, TAG_BYTES4);
fixed_bytes!(8, TAG_BYTES8);

/// Builds a column table.
pub struct ColumnWriter {
    rows: usize,
    cols: Vec<(String, u8, Vec<u8>)>,
    zstd_level: Option<i32>,
}

impl ColumnWriter {
    pub fn new(rows: usize) -> Self {
        Self { rows, cols: Vec::new(), zstd_level: None }
    }

    /// Write every fixed-width column as its own zstd frame ([`TAG_ZSTD`]). Blob columns stay
    /// plain. The section holding the table is then stored without compression.
    pub fn zstd_columns(&mut self, level: i32) {
        self.zstd_level = Some(level);
    }

    fn push(&mut self, name: &str, tag: u8, data: Vec<u8>) {
        assert!(name.len() <= u8::MAX as usize, "column name too long");
        self.cols.push((name.to_string(), tag, data));
    }

    /// Add a column of scalars; `vals` must have one value per row.
    pub fn scalars<T: Scalar>(&mut self, name: &str, vals: impl IntoIterator<Item = T>) {
        let mut data = Vec::new();
        for v in vals {
            v.put(&mut data);
        }
        debug_assert_eq!(data.len(), self.rows * T::WIDTH);
        self.push(name, T::TAG, data);
    }

    /// Add a column of fixed-size byte arrays.
    pub fn bytes<T: FixedBytes>(&mut self, name: &str, vals: impl IntoIterator<Item = T>) {
        let mut data = Vec::new();
        for v in vals {
            data.extend_from_slice(v.as_slice());
        }
        debug_assert_eq!(data.len(), self.rows * T::WIDTH);
        self.push(name, T::TAG, data);
    }

    /// Add a variable-length blob column.
    pub fn blob(&mut self, name: &str, data: &[u8]) {
        self.push(name, TAG_BLOB, data.to_vec());
    }

    /// Serialize the table. Fails if there are more than `u32::MAX` rows or zstd fails.
    pub fn finish(mut self) -> Result<Vec<u8>, FormatError> {
        let rows = u32::try_from(self.rows)
            .map_err(|_| FormatError::Write(format!("{} rows is over the u32 limit", self.rows)))?;
        if let Some(level) = self.zstd_level {
            for (name, tag, data) in &mut self.cols {
                if tag_width(*tag).is_some() {
                    let frame = zstd::bulk::compress(data, level)
                        .map_err(|e| FormatError::Write(format!("column {name}: zstd: {e}")))?;
                    let mut z = Vec::with_capacity(9 + frame.len());
                    z.push(*tag);
                    z.extend_from_slice(&(data.len() as u64).to_le_bytes());
                    z.extend_from_slice(&frame);
                    *tag = TAG_ZSTD;
                    *data = z;
                }
            }
        }
        let mut out = Vec::new();
        out.extend_from_slice(&rows.to_le_bytes());
        out.extend_from_slice(&(self.cols.len() as u16).to_le_bytes());
        for (name, tag, data) in &self.cols {
            out.push(name.len() as u8);
            out.extend_from_slice(name.as_bytes());
            out.push(*tag);
            out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        }
        for (_, _, data) in &self.cols {
            out.extend_from_slice(data);
        }
        Ok(out)
    }
}

/// A parsed column table borrowing the input bytes.
pub struct ColumnReader<'a> {
    rows: usize,
    cols: Vec<(&'a str, u8, &'a [u8])>,
    /// Sum of the zstd columns' declared raw lengths.
    zstd_raw_total: u64,
}

/// Where a column's plain bytes come from.
enum Source<'a> {
    Plain(&'a [u8]),
    Zstd { raw_len: usize, frame: &'a [u8] },
}

/// Split a [`TAG_ZSTD`] column into (inner tag, raw_len, frame).
fn zstd_parts(data: &[u8]) -> Option<(u8, u64, &[u8])> {
    let inner = *data.first()?;
    let raw_len = u64::from_le_bytes(data.get(1..9)?.try_into().ok()?);
    Some((inner, raw_len, &data[9..]))
}

fn inflate(name: &str, raw_len: usize, frame: &[u8]) -> Result<Vec<u8>, FormatError> {
    let out = zstd::bulk::decompress(frame, raw_len)
        .map_err(|e| bad(format!("column {name}: zstd: {e}")))?;
    if out.len() != raw_len {
        return Err(bad(format!("column {name}: decompressed to {} bytes, expected {raw_len}", out.len())));
    }
    Ok(out)
}

impl<'a> ColumnReader<'a> {
    /// Parse the directory. Checks every column fits the buffer, that names are unique, that
    /// fixed-width columns hold exactly `rows * width` bytes, and that compressed columns of a
    /// known inner type declare exactly that many raw bytes, within a cap. Unknown tags, and
    /// compressed columns of an unknown inner tag, are accepted at any length. Allocates nothing proportional to `rows`; decompresses nothing.
    ///
    /// The zstd columns' raw lengths may total at most 64 times the table's size (floor
    /// 1 MiB). A whole-file reader uses [`parse_capped`](Self::parse_capped) with the file's
    /// remaining budget instead.
    pub fn parse(b: &'a [u8]) -> Result<Self, FormatError> {
        Self::parse_capped(b, (b.len() as u64).saturating_mul(64).max(1 << 20))
    }

    /// Like [`parse`](Self::parse), with the zstd columns' raw lengths capped at `raw_cap`
    /// bytes in total.
    pub fn parse_capped(b: &'a [u8], raw_cap: u64) -> Result<Self, FormatError> {
        let trunc = |w: &str| FormatError::Truncated { what: format!("column table {w}") };
        if b.len() < 6 {
            return Err(trunc("header"));
        }
        let rows = u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize;
        let ncols = u16::from_le_bytes(b[4..6].try_into().unwrap()) as usize;
        let mut pos = 6usize;
        let mut dir: Vec<(&'a str, u8, usize)> = Vec::new();
        for _ in 0..ncols {
            let nl = *b.get(pos).ok_or_else(|| trunc("directory"))? as usize;
            pos += 1;
            let name_end = pos.checked_add(nl).filter(|&e| e <= b.len()).ok_or_else(|| trunc("directory"))?;
            let name = std::str::from_utf8(&b[pos..name_end]).map_err(|_| bad("column name is not UTF-8"))?;
            pos = name_end;
            let ent_end = pos.checked_add(9).filter(|&e| e <= b.len()).ok_or_else(|| trunc("directory"))?;
            let tag = b[pos];
            let len = u64::from_le_bytes(b[pos + 1..ent_end].try_into().unwrap());
            pos = ent_end;
            let len = usize::try_from(len).map_err(|_| bad(format!("column {name}: length too large")))?;
            dir.push((name, tag, len));
        }
        // Column names are unique within a table.
        let mut seen = std::collections::HashSet::with_capacity(dir.len());
        for &(name, _, _) in &dir {
            if !seen.insert(name) {
                return Err(bad(format!("duplicate column {name}")));
            }
        }
        let mut raw_total = 0u64;
        let mut cols = Vec::with_capacity(dir.len());
        for (name, tag, len) in dir {
            let end = pos
                .checked_add(len)
                .filter(|&e| e <= b.len())
                .ok_or_else(|| bad(format!("column {name}: length runs past end of section")))?;
            let data = &b[pos..end];
            if let Some(w) = tag_width(tag) {
                if rows.checked_mul(w) != Some(len) {
                    return Err(bad(format!("column {name}: {len} bytes does not match {rows} rows")));
                }
            }
            if tag == TAG_ZSTD {
                let (inner, raw_len, _) = zstd_parts(data)
                    .ok_or_else(|| bad(format!("column {name}: zstd column header cut short")))?;
                // An inner tag without a width this reader knows is a column from a later
                // minor version: opaque, never inflated, and only an error if asked for
                // (`source`). Its raw_len still counts toward the cap.
                if let Some(w) = tag_width(inner) {
                    if (rows as u64).checked_mul(w as u64) != Some(raw_len) {
                        return Err(bad(format!(
                            "column {name}: raw_len {raw_len} does not match {rows} rows"
                        )));
                    }
                }
                raw_total = raw_total.saturating_add(raw_len);
                if raw_total > raw_cap {
                    return Err(bad(format!(
                        "column {name}: zstd columns over the {raw_cap}-byte inflation budget"
                    )));
                }
            }
            cols.push((name, tag, data));
            pos = end;
        }
        Ok(Self { rows, cols, zstd_raw_total: raw_total })
    }

    /// Sum of the zstd columns' declared raw lengths, known and opaque alike.
    pub fn zstd_raw_total(&self) -> u64 {
        self.zstd_raw_total
    }

    /// True if a column called `name` exists, whatever its type.
    pub fn has(&self, name: &str) -> bool {
        self.cols.iter().any(|(n, _, _)| *n == name)
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    fn source(&self, name: &str, tag: u8) -> Result<Source<'a>, FormatError> {
        let (_, t, data) = self
            .cols
            .iter()
            .find(|(n, _, _)| *n == name)
            .ok_or_else(|| bad(format!("missing required column {name}")))?;
        if *t == tag {
            return Ok(Source::Plain(data));
        }
        if *t == TAG_ZSTD && tag_width(tag).is_some() {
            // `parse` checked the header, and raw_len for every inner tag with a known width.
            let (inner, raw_len, frame) = zstd_parts(data).expect("checked by parse");
            if inner == tag {
                return Ok(Source::Zstd { raw_len: raw_len as usize, frame });
            }
            return Err(bad(format!("column {name}: unexpected type tag {inner}")));
        }
        Err(bad(format!("column {name}: unexpected type tag {t}")))
    }

    /// One fixed-width column's plain bytes (`rows * width`), borrowed when stored plain and
    /// decompressed when stored as [`TAG_ZSTD`]. `tag` is the column's plain type tag.
    pub fn plain(&self, name: &str, tag: u8) -> Result<Cow<'a, [u8]>, FormatError> {
        match self.source(name, tag)? {
            Source::Plain(d) => Ok(Cow::Borrowed(d)),
            Source::Zstd { raw_len, frame } => inflate(name, raw_len, frame).map(Cow::Owned),
        }
    }

    /// True if any column is stored as a [`TAG_ZSTD`] column.
    pub fn has_zstd_columns(&self) -> bool {
        self.cols.iter().any(|c| c.1 == TAG_ZSTD)
    }

    /// Like [`plain`](Self::plain) for several columns at once, decompressing the compressed
    /// ones in parallel (scoped threads, largest first) when there is enough data to pay off.
    pub fn plain_many(&self, wanted: &[(&str, u8)]) -> Result<Vec<Cow<'a, [u8]>>, FormatError> {
        let total: usize = wanted
            .iter()
            .filter_map(|&(name, tag)| match self.source(name, tag) {
                Ok(Source::Zstd { raw_len, .. }) => Some(raw_len),
                _ => None,
            })
            .sum();
        let threads = if total < PARALLEL_MIN_RAW {
            1
        } else {
            std::thread::available_parallelism().map_or(1, |n| n.get()).min(MAX_THREADS)
        };
        self.plain_many_threads(wanted, threads)
    }

    /// [`plain_many`](Self::plain_many) on at most `threads` threads (1 = this thread only).
    /// Separate so tests can force the parallel path on any machine.
    pub(crate) fn plain_many_threads(
        &self,
        wanted: &[(&str, u8)],
        threads: usize,
    ) -> Result<Vec<Cow<'a, [u8]>>, FormatError> {
        let sources = wanted
            .iter()
            .map(|&(name, tag)| self.source(name, tag))
            .collect::<Result<Vec<_>, _>>()?;
        let mut jobs: Vec<(usize, usize, &'a [u8])> = sources
            .iter()
            .enumerate()
            .filter_map(|(i, s)| match *s {
                Source::Zstd { raw_len, frame } => Some((i, raw_len, frame)),
                Source::Plain(_) => None,
            })
            .collect();
        jobs.sort_by_key(|&(_, raw_len, _)| std::cmp::Reverse(raw_len));
        let threads = threads.min(jobs.len());
        let mut inflated: Vec<Option<Vec<u8>>> = vec![None; wanted.len()];
        let run = |next: &std::sync::atomic::AtomicUsize| {
            let mut done = Vec::new();
            loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(i, raw_len, frame)) = jobs.get(k) else { break };
                done.push((i, inflate(wanted[i].0, raw_len, frame)));
            }
            done
        };
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results: Vec<(usize, Result<Vec<u8>, FormatError>)> = if threads <= 1 {
            run(&next)
        } else {
            std::thread::scope(|sc| {
                let handles: Vec<_> = (0..threads).map(|_| sc.spawn(|| run(&next))).collect();
                handles
                    .into_iter()
                    .flat_map(|h| h.join().expect("column decompress thread panicked"))
                    .collect()
            })
        };
        for (i, r) in results {
            inflated[i] = Some(r?);
        }
        Ok(sources
            .into_iter()
            .zip(inflated)
            .map(|(s, z)| match s {
                Source::Plain(d) => Cow::Borrowed(d),
                Source::Zstd { .. } => Cow::Owned(z.expect("every compressed column was inflated")),
            })
            .collect())
    }

    /// Fetch one scalar column by name.
    pub fn scalars<T: Scalar>(&self, name: &str) -> Result<Vec<T>, FormatError> {
        Ok(self.plain(name, T::TAG)?.chunks_exact(T::WIDTH).map(T::get).collect())
    }

    /// Fetch one fixed-bytes column by name.
    pub fn bytes<T: FixedBytes>(&self, name: &str) -> Result<Vec<T>, FormatError> {
        Ok(self.plain(name, T::TAG)?.chunks_exact(T::WIDTH).map(T::from_slice).collect())
    }

    /// Fetch a blob column by name.
    pub fn blob(&self, name: &str) -> Result<&'a [u8], FormatError> {
        match self.source(name, TAG_BLOB)? {
            Source::Plain(d) => Ok(d),
            Source::Zstd { .. } => unreachable!("blobs are never zstd columns"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_inputs_error() {
        // Row count far larger than data.
        let mut w = ColumnWriter::new(1);
        w.scalars::<u64>("a", [7]);
        let mut b = w.finish().unwrap();
        b[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(ColumnReader::parse(&b).is_err());
        // Column length past end.
        let mut w = ColumnWriter::new(1);
        w.scalars::<u8>("a", [7]);
        let b = w.finish().unwrap();
        assert!(ColumnReader::parse(&b[..b.len() - 1]).is_err());
        assert!(ColumnReader::parse(&[]).is_err());
        // Every truncation is an error or ok, never a panic.
        for n in 0..b.len() {
            let _ = ColumnReader::parse(&b[..n]);
        }
    }

    /// A table with plain and zstd columns, big enough that `plain_many` goes parallel.
    fn mixed(rows: usize) -> (Vec<u64>, Vec<u8>, Vec<[u8; 4]>, Vec<u8>) {
        let a: Vec<u64> = (0..rows as u64).map(|i| i.wrapping_mul(0x9E37_79B9_7F4A_7C15)).collect();
        let b: Vec<u8> = (0..rows).map(|i| (i % 7) as u8).collect();
        let c: Vec<[u8; 4]> = (0..rows).map(|i| (i as u32).to_le_bytes()).collect();
        let mut w = ColumnWriter::new(rows);
        w.zstd_columns(3);
        w.scalars("a", a.iter().copied());
        w.scalars("b", b.iter().copied());
        w.bytes("c", c.iter().copied());
        w.blob("blob", b"kept plain");
        (a, b, c, w.finish().unwrap())
    }

    #[test]
    fn zstd_columns_round_trip() {
        for rows in [0, 1, 100, 100_000] {
            let (a, b, c, bytes) = mixed(rows);
            let r = ColumnReader::parse(&bytes).unwrap();
            assert!(r.cols.iter().filter(|c| c.0 != "blob").all(|c| c.1 == TAG_ZSTD));
            assert_eq!(r.scalars::<u64>("a").unwrap(), a);
            assert_eq!(r.scalars::<u8>("b").unwrap(), b);
            assert_eq!(r.bytes::<[u8; 4]>("c").unwrap(), c);
            assert_eq!(r.blob("blob").unwrap(), b"kept plain");
            let many = r.plain_many(&[("b", TAG_U8), ("a", TAG_U64)]).unwrap();
            assert_eq!(&*many[0], b.as_slice());
            assert_eq!(many[1].len(), rows * 8);
            assert!(r.scalars::<u32>("a").is_err(), "wrong inner type");
            assert!(r.plain_many(&[("a", TAG_U64), ("nope", TAG_U8)]).is_err());
        }
    }

    /// Build a one-column table with raw directory fields.
    fn one_col(rows: u32, tag: u8, data: &[u8]) -> Vec<u8> {
        let mut out = rows.to_le_bytes().to_vec();
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&[1, b'z', tag]);
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn zcol(inner: u8, raw_len: u64, frame: &[u8]) -> Vec<u8> {
        let mut d = vec![inner];
        d.extend_from_slice(&raw_len.to_le_bytes());
        d.extend_from_slice(frame);
        d
    }

    #[test]
    fn parallel_inflate_matches_serial() {
        let (a, b, _, bytes) = mixed(5_000);
        let r = ColumnReader::parse(&bytes).unwrap();
        let want = [("a", TAG_U64), ("b", TAG_U8), ("c", TAG_BYTES4)];
        let serial = r.plain_many_threads(&want, 1).unwrap();
        for threads in [2, 3, 4, 16] {
            assert_eq!(r.plain_many_threads(&want, threads).unwrap(), serial, "{threads} threads");
        }
        assert_eq!(&*serial[1], b.as_slice());
        assert_eq!(serial[0].len(), a.len() * 8);
    }

    #[test]
    fn parallel_inflate_corrupt_frame_errors() {
        // Three zstd columns; the middle one's frame is garbage. Forced onto 4 threads.
        let rows = 5_000usize;
        let good = zstd::bulk::compress(&vec![3u8; rows], 3).unwrap();
        let cols: [(&str, Vec<u8>); 3] = [
            ("a", zcol(TAG_U8, rows as u64, &good)),
            ("b", zcol(TAG_U8, rows as u64, &[0xde, 0xad, 0xbe, 0xef, 1, 2, 3])),
            ("c", zcol(TAG_U8, rows as u64, &good)),
        ];
        let mut t = (rows as u32).to_le_bytes().to_vec();
        t.extend_from_slice(&3u16.to_le_bytes());
        for (name, data) in &cols {
            t.extend_from_slice(&[1, name.as_bytes()[0], TAG_ZSTD]);
            t.extend_from_slice(&(data.len() as u64).to_le_bytes());
        }
        for (_, data) in &cols {
            t.extend_from_slice(data);
        }
        let r = ColumnReader::parse(&t).unwrap();
        let want = [("a", TAG_U8), ("b", TAG_U8), ("c", TAG_U8)];
        for threads in [1, 2, 4] {
            match r.plain_many_threads(&want, threads) {
                Err(FormatError::Corrupt(m)) => assert!(m.contains("column b"), "{m}"),
                other => panic!("{threads} threads: expected Corrupt, got {other:?}"),
            }
        }
    }

    #[test]
    fn hostile_zstd_columns_error() {
        let frame = zstd::bulk::compress(&[5u8; 16], 3).unwrap();
        let ok = one_col(16, TAG_ZSTD, &zcol(TAG_U8, 16, &frame));
        assert_eq!(ColumnReader::parse(&ok).unwrap().scalars::<u8>("z").unwrap(), vec![5; 16]);
        // Header cut short.
        assert!(ColumnReader::parse(&one_col(16, TAG_ZSTD, &[TAG_U8, 16, 0])).is_err());
        // raw_len not rows * width.
        assert!(ColumnReader::parse(&one_col(16, TAG_ZSTD, &zcol(TAG_U8, 15, &frame))).is_err());
        // Inner tag without a fixed width: opaque (see `future_zstd_column_is_opaque`).
        let r = one_col(16, TAG_ZSTD, &zcol(TAG_BLOB, 16, &frame));
        assert!(ColumnReader::parse(&r).unwrap().blob("z").is_err());
        // A huge row count with a matching raw_len is refused before anything is allocated.
        let huge = one_col(u32::MAX, TAG_ZSTD, &zcol(TAG_U64, u32::MAX as u64 * 8, &frame));
        assert!(ColumnReader::parse(&huge).is_err());
        // Frame that inflates to the wrong length, or is garbage.
        let short = zstd::bulk::compress(&[5u8; 15], 3).unwrap();
        let r = one_col(16, TAG_ZSTD, &zcol(TAG_U8, 16, &short));
        assert!(ColumnReader::parse(&r).unwrap().scalars::<u8>("z").is_err());
        let r = one_col(16, TAG_ZSTD, &zcol(TAG_U8, 16, &[1, 2, 3, 4]));
        assert!(ColumnReader::parse(&r).unwrap().scalars::<u8>("z").is_err());
        // Every truncation is an error or ok, never a panic.
        for n in 0..ok.len() {
            if let Ok(r) = ColumnReader::parse(&ok[..n]) {
                let _ = r.scalars::<u8>("z");
            }
        }
    }

    /// A table with one known u8 column `a` and one extra column `(name, tag, data)`.
    fn with_extra(rows: u32, name: &str, tag: u8, data: &[u8]) -> Vec<u8> {
        let a = vec![7u8; rows as usize];
        let mut out = rows.to_le_bytes().to_vec();
        out.extend_from_slice(&2u16.to_le_bytes());
        for (n, t, len) in [("a", TAG_U8, a.len()), (name, tag, data.len())] {
            out.push(n.len() as u8);
            out.extend_from_slice(n.as_bytes());
            out.push(t);
            out.extend_from_slice(&(len as u64).to_le_bytes());
        }
        out.extend_from_slice(&a);
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn future_zstd_column_is_opaque() {
        // A later minor version may wrap a new fixed-width type (here inner tag 99, width
        // unknown to this reader) in a zstd column. Its raw_len is not rows * anything we
        // know, and its frame is never inflated: the rest of the table must still read.
        for inner in [99u8, 0, TAG_BLOB, TAG_ZSTD] {
            let b = with_extra(4, "future", TAG_ZSTD, &zcol(inner, 1234, &[1, 2, 3]));
            let r = ColumnReader::parse(&b).unwrap_or_else(|e| panic!("inner {inner}: {e:?}"));
            assert_eq!(r.scalars::<u8>("a").unwrap(), vec![7; 4]);
            // Asking for it as any type this reader knows is a type mismatch.
            match r.scalars::<u32>("future") {
                Err(FormatError::Corrupt(m)) => assert!(m.contains("future"), "{m}"),
                other => panic!("expected Corrupt, got {other:?}"),
            }
            assert!(r.blob("future").is_err());
        }
        // Its raw_len still counts toward the inflation cap.
        let b = with_extra(4, "future", TAG_ZSTD, &zcol(99, u64::MAX, &[]));
        assert!(ColumnReader::parse(&b).is_err());
        // A zstd column must still carry its 9-byte header.
        let b = with_extra(4, "future", TAG_ZSTD, &[99, 1, 2]);
        assert!(ColumnReader::parse(&b).is_err());
    }

    #[test]
    fn unknown_plain_tag_any_length_is_ignored() {
        for len in [0usize, 1, 5, 1000] {
            let b = with_extra(4, "future", 200, &vec![9u8; len]);
            let r = ColumnReader::parse(&b).unwrap();
            assert_eq!(r.scalars::<u8>("a").unwrap(), vec![7; 4]);
            assert!(r.scalars::<u8>("future").is_err());
        }
    }

    #[test]
    fn duplicate_column_name_is_corrupt() {
        let b = with_extra(4, "a", TAG_U8, &[1, 2, 3, 4]);
        match ColumnReader::parse(&b) {
            Err(FormatError::Corrupt(m)) => assert!(m.contains("duplicate column a"), "{m}"),
            Ok(_) => panic!("expected Corrupt, got Ok"),
            Err(e) => panic!("expected Corrupt, got {e:?}"),
        }
        // Even when the duplicate is an unknown tag.
        assert!(ColumnReader::parse(&with_extra(4, "a", 200, &[1])).is_err());
    }

    #[test]
    fn too_many_rows_is_a_write_error() {
        let w = ColumnWriter::new(u32::MAX as usize + 1);
        assert!(matches!(w.finish(), Err(FormatError::Write(_))));
    }

    #[test]
    fn zstd_column_of_concatenated_frames_reads() {
        let mut frames = zstd::bulk::compress(&[1u8; 10], 3).unwrap();
        frames.extend_from_slice(&zstd::bulk::compress(&[2u8; 6], 1).unwrap());
        let t = one_col(16, TAG_ZSTD, &zcol(TAG_U8, 16, &frames));
        let got = ColumnReader::parse(&t).unwrap().scalars::<u8>("z").unwrap();
        assert_eq!(got, [vec![1u8; 10], vec![2u8; 6]].concat());
    }
}
