//! The `SQAD` section: the squad roster over a fight (members, and subgroup, role and ready
//! changes over time, plus ready checks).
//!
//! The section is a column table with one row per change, stored with
//! [`Codec::Zstd`](crate::Codec::Zstd): `time` (u64), `member` (u16, index into the member
//! list, or [`SQUAD_WIDE`]), `kind` (u8) and `value` (u8), plus the blob column `members`: a
//! UTF-8 JSON array of `{"account", "character", "guid"}` in index order, where `guid` is 32
//! lowercase hex characters or null. Unknown columns are ignored and rows of unknown kinds
//! are kept as they are; what they mean belongs to the reader.

use crate::columns::{ColumnReader, ColumnWriter};
use crate::container::SectionId;
use crate::error::FormatError;
use serde::{Deserialize, Serialize};

/// Section id for `SQAD`.
pub const SQAD_ID: SectionId = *b"SQAD";

/// `member` value for rows that concern the whole squad.
pub const SQUAD_WIDE: u16 = 0xFFFF;

/// Member joined the squad (value 0).
pub const KIND_JOIN: u8 = 1;
/// Member left the squad (value 0).
pub const KIND_LEAVE: u8 = 2;
/// Member's subgroup changed (value = subgroup, 1-15).
pub const KIND_SUBGROUP: u8 = 3;
/// Member's role changed (value = protocol role byte, stored raw).
pub const KIND_ROLE: u8 = 4;
/// Member's ready state changed (value 0 or 1).
pub const KIND_READY: u8 = 5;
/// A ready check started (value 1) or ended (value 0); `member` is [`SQUAD_WIDE`].
pub const KIND_READY_CHECK: u8 = 6;

/// A squad member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SquadMember {
    pub account: String,
    pub character: String,
    /// The account guid, if known.
    pub guid: Option<[u8; 16]>,
}

/// One change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SquadRow {
    /// EVTC time base, milliseconds.
    pub time: u64,
    /// Index into the member list, or [`SQUAD_WIDE`].
    pub member: u16,
    pub kind: u8,
    pub value: u8,
}

/// The contents of a `SQAD` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SquadRoster {
    pub members: Vec<SquadMember>,
    pub rows: Vec<SquadRow>,
}

#[derive(Serialize, Deserialize)]
struct MemberJson {
    account: String,
    character: String,
    guid: Option<String>,
}

fn corrupt(msg: impl Into<String>) -> FormatError {
    FormatError::Corrupt(msg.into())
}

fn guid_to_hex(g: &[u8; 16]) -> String {
    g.iter().map(|b| format!("{b:02x}")).collect()
}

fn guid_from_hex(s: &str) -> Result<[u8; 16], FormatError> {
    let b = s.as_bytes();
    if b.len() != 32 {
        return Err(corrupt("SQAD member guid is not 32 hex characters"));
    }
    let nib = |c: u8| match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        _ => Err(corrupt("SQAD member guid is not lowercase hex")),
    };
    let mut out = [0u8; 16];
    for (i, o) in out.iter_mut().enumerate() {
        *o = (nib(b[2 * i])? << 4) | nib(b[2 * i + 1])?;
    }
    Ok(out)
}

/// Encode a section's data (uncompressed; store it with `Codec::Zstd`).
///
/// # Errors
/// [`FormatError::Corrupt`] if a row names a member that does not exist (and is not
/// [`SQUAD_WIDE`]), or there are `0xFFFF` or more members.
pub fn encode_squad(r: &SquadRoster) -> Result<Vec<u8>, FormatError> {
    if r.members.len() >= SQUAD_WIDE as usize {
        return Err(corrupt("SQAD has too many members"));
    }
    if let Some(x) = r.rows.iter().find(|x| x.member != SQUAD_WIDE && x.member as usize >= r.members.len()) {
        return Err(corrupt(format!("SQAD row names member {} of {}", x.member, r.members.len())));
    }
    let json: Vec<MemberJson> = r
        .members
        .iter()
        .map(|m| MemberJson {
            account: m.account.clone(),
            character: m.character.clone(),
            guid: m.guid.as_ref().map(guid_to_hex),
        })
        .collect();
    let blob = serde_json::to_vec(&json).map_err(|e| corrupt(format!("SQAD members: {e}")))?;
    let mut w = ColumnWriter::new(r.rows.len());
    w.scalars("time", r.rows.iter().map(|x| x.time));
    w.scalars("member", r.rows.iter().map(|x| x.member));
    w.scalars("kind", r.rows.iter().map(|x| x.kind));
    w.scalars("value", r.rows.iter().map(|x| x.value));
    w.blob("members", &blob);
    w.finish()
}

/// Decode a section's data.
///
/// # Errors
/// [`FormatError::Corrupt`] if the table is malformed, a required column is missing or has the
/// wrong type, `members` is not the expected JSON, a guid is malformed, or a row's `member` is
/// neither a valid index nor [`SQUAD_WIDE`].
pub fn decode_squad(b: &[u8]) -> Result<SquadRoster, FormatError> {
    let r = ColumnReader::parse(b)?;
    let times = r.scalars::<u64>("time")?;
    let member = r.scalars::<u16>("member")?;
    let kind = r.scalars::<u8>("kind")?;
    let value = r.scalars::<u8>("value")?;
    let json: Vec<MemberJson> =
        serde_json::from_slice(r.blob("members")?).map_err(|e| corrupt(format!("SQAD members is not valid JSON: {e}")))?;
    let members = json
        .into_iter()
        .map(|m| {
            let guid = m.guid.as_deref().map(guid_from_hex).transpose()?;
            Ok(SquadMember { account: m.account, character: m.character, guid })
        })
        .collect::<Result<Vec<_>, FormatError>>()?;
    let mut rows = Vec::with_capacity(times.len());
    for i in 0..times.len() {
        if member[i] != SQUAD_WIDE && member[i] as usize >= members.len() {
            return Err(corrupt(format!("SQAD row {i} names member {} of {}", member[i], members.len())));
        }
        rows.push(SquadRow { time: times[i], member: member[i], kind: kind[i], value: value[i] });
    }
    Ok(SquadRoster { members, rows })
}
