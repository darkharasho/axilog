//! Small typed column table: row count, column directory, then column data.
//!
//! Layout: u32 rows, u16 column count; per column: u8 name length, name bytes, u8 type tag,
//! u64 byte length; then the column data in directory order. All little-endian.
//! Readers look columns up by name and ignore unknown ones.

use crate::error::FormatError;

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
    rows: u32,
    cols: Vec<(String, u8, Vec<u8>)>,
}

impl ColumnWriter {
    pub fn new(rows: usize) -> Self {
        Self { rows: rows as u32, cols: Vec::new() }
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
        debug_assert_eq!(data.len(), self.rows as usize * T::WIDTH);
        self.push(name, T::TAG, data);
    }

    /// Add a column of fixed-size byte arrays.
    pub fn bytes<T: FixedBytes>(&mut self, name: &str, vals: impl IntoIterator<Item = T>) {
        let mut data = Vec::new();
        for v in vals {
            data.extend_from_slice(v.as_slice());
        }
        debug_assert_eq!(data.len(), self.rows as usize * T::WIDTH);
        self.push(name, T::TAG, data);
    }

    /// Add a variable-length blob column.
    pub fn blob(&mut self, name: &str, data: &[u8]) {
        self.push(name, TAG_BLOB, data.to_vec());
    }

    pub fn finish(self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.rows.to_le_bytes());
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
        out
    }
}

/// A parsed column table borrowing the input bytes.
pub struct ColumnReader<'a> {
    rows: usize,
    cols: Vec<(&'a str, u8, &'a [u8])>,
}

impl<'a> ColumnReader<'a> {
    /// Parse the directory. Checks every column fits the buffer and that fixed-width
    /// columns hold exactly `rows * width` bytes. Allocates nothing proportional to `rows`.
    pub fn parse(b: &'a [u8]) -> Result<Self, FormatError> {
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
        let mut cols = Vec::with_capacity(dir.len());
        for (name, tag, len) in dir {
            let end = pos
                .checked_add(len)
                .filter(|&e| e <= b.len())
                .ok_or_else(|| bad(format!("column {name}: length runs past end of section")))?;
            if let Some(w) = tag_width(tag) {
                if rows.checked_mul(w) != Some(len) {
                    return Err(bad(format!("column {name}: {len} bytes does not match {rows} rows")));
                }
            }
            cols.push((name, tag, &b[pos..end]));
            pos = end;
        }
        Ok(Self { rows, cols })
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    fn find(&self, name: &str, tag: u8) -> Result<&'a [u8], FormatError> {
        let (_, t, data) = self
            .cols
            .iter()
            .find(|(n, _, _)| *n == name)
            .ok_or_else(|| bad(format!("missing required column {name}")))?;
        if *t != tag {
            return Err(bad(format!("column {name}: unexpected type tag {t}")));
        }
        Ok(data)
    }

    /// Fetch one scalar column by name.
    pub fn scalars<T: Scalar>(&self, name: &str) -> Result<Vec<T>, FormatError> {
        Ok(self.find(name, T::TAG)?.chunks_exact(T::WIDTH).map(T::get).collect())
    }

    /// Fetch one fixed-bytes column by name.
    pub fn bytes<T: FixedBytes>(&self, name: &str) -> Result<Vec<T>, FormatError> {
        Ok(self.find(name, T::TAG)?.chunks_exact(T::WIDTH).map(T::from_slice).collect())
    }

    /// Fetch a blob column by name.
    pub fn blob(&self, name: &str) -> Result<&'a [u8], FormatError> {
        self.find(name, TAG_BLOB)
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
        let mut b = w.finish();
        b[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(ColumnReader::parse(&b).is_err());
        // Column length past end.
        let mut w = ColumnWriter::new(1);
        w.scalars::<u8>("a", [7]);
        let b = w.finish();
        assert!(ColumnReader::parse(&b[..b.len() - 1]).is_err());
        assert!(ColumnReader::parse(&[]).is_err());
        // Every truncation is an error or ok, never a panic.
        for n in 0..b.len() {
            let _ = ColumnReader::parse(&b[..n]);
        }
    }
}
