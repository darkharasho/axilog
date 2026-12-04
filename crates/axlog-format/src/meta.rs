//! The `META` section: recording metadata stored as JSON.

use crate::error::FormatError;
use serde::{Deserialize, Serialize};

/// Section id for `META`.
pub const META_ID: [u8; 4] = *b"META";

/// Recording metadata. Every field is optional; absent fields are omitted
/// from the JSON and unknown keys are ignored when reading.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    /// Producer contract: 32 lowercase hex characters. Readers do not
    /// validate this and tolerate whatever a producer wrote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fight_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorder_account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorder_character: Option<String>,
    /// For example `"axidps-core 1.4.0"` or `"axilog-convert 1.19.0"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub producer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dll_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_unix_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_unix_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fight_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dropped_events: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pov_instid: Option<u16>,
}

pub fn encode_meta(m: &Meta) -> Vec<u8> {
    serde_json::to_vec(m).expect("Meta serializes to JSON")
}

pub fn decode_meta(b: &[u8]) -> Result<Meta, FormatError> {
    // serde would also read a struct from a JSON array; the format says object.
    if b.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return Err(FormatError::Corrupt("meta: not a JSON object".into()));
    }
    serde_json::from_slice(b).map_err(|e| FormatError::Corrupt(format!("meta: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_round_trip() {
        let m = Meta {
            fight_id: Some("0123456789abcdef0123456789abcdef".into()),
            recorder_account: Some("Acct.1234".into()),
            recorder_character: Some("Char".into()),
            producer: Some("axidps-core 1.4.0".into()),
            dll_version: Some("1.2.3".into()),
            protocol_version: Some(7),
            map_id: Some(1155),
            map_name: Some("Eternal Battlegrounds".into()),
            start_unix_ms: Some(1_700_000_000_000),
            end_unix_ms: Some(1_700_000_060_000),
            start_reason: Some("combat".into()),
            end_reason: Some("exit".into()),
            fight_name: Some("Fight".into()),
            dropped_events: Some(3),
            pov_instid: Some(42),
        };
        assert_eq!(decode_meta(&encode_meta(&m)).unwrap(), m);
    }

    #[test]
    fn meta_omits_absent() {
        assert_eq!(encode_meta(&Meta::default()), b"{}");
    }

    #[test]
    fn meta_ignores_unknown_keys() {
        let m = decode_meta(br#"{"fight_name":"x","later_field":1}"#).unwrap();
        assert_eq!(m.fight_name.as_deref(), Some("x"));
    }

    #[test]
    fn meta_bad_json_is_corrupt() {
        assert!(matches!(decode_meta(b"nope"), Err(FormatError::Corrupt(_))));
    }

    #[test]
    fn meta_types_are_enforced() {
        // The documented JSON types: a known key of the wrong type, out of range, or
        // repeated makes META corrupt; null reads as absent.
        for bad in [
            &br#"{"pov_instid":70000}"#[..],
            br#"{"pov_instid":-1}"#,
            br#"{"map_id":1.5}"#,
            br#"{"map_id":"1155"}"#,
            br#"{"fight_name":1}"#,
            br#"{"fight_name":"a","fight_name":"b"}"#,
            br#"[]"#,
            br#" ["x"]"#,
            br#""x""#,
            br#"null"#,
        ] {
            let r = decode_meta(bad);
            assert!(matches!(r, Err(FormatError::Corrupt(_))), "{}: {r:?}", String::from_utf8_lossy(bad));
        }
        assert_eq!(decode_meta(br#"{"map_id":null}"#).unwrap(), Meta::default());
        let m = decode_meta(br#"{"start_unix_ms":18446744073709551615,"pov_instid":65535}"#).unwrap();
        assert_eq!((m.start_unix_ms, m.pov_instid), (Some(u64::MAX), Some(u16::MAX)));
    }
}
