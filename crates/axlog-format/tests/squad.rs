use axlog_format::columns::ColumnWriter;
use axlog_format::squad::{
    decode_squad, encode_squad, SquadMember, SquadRoster, SquadRow, KIND_JOIN, KIND_LEAVE, KIND_READY,
    KIND_READY_CHECK, KIND_ROLE, KIND_SUBGROUP, SQAD_ID, SQUAD_WIDE,
};
use axlog_format::FormatError;

fn members() -> Vec<SquadMember> {
    vec![
        SquadMember { account: "Ann.1234".into(), character: "Ann Char".into(), guid: Some([0xAB; 16]) },
        SquadMember {
            account: "Bob.5678".into(),
            character: "Bob \"Q\" Ünï".into(),
            guid: Some(*b"0123456789abcdef"),
        },
        SquadMember { account: "Cy.9999".into(), character: "Cy".into(), guid: None },
    ]
}

fn row(time: u64, member: u16, kind: u8, value: u8) -> SquadRow {
    SquadRow { time, member, kind, value }
}

fn raw_table(rows: &[SquadRow], members_blob: &[u8], extra: bool) -> Vec<u8> {
    let mut w = ColumnWriter::new(rows.len());
    w.scalars("time", rows.iter().map(|r| r.time));
    w.scalars("member", rows.iter().map(|r| r.member));
    w.scalars("kind", rows.iter().map(|r| r.kind));
    w.scalars("value", rows.iter().map(|r| r.value));
    w.blob("members", members_blob);
    if extra {
        w.scalars("future", rows.iter().map(|r| r.time as u32));
    }
    w.finish().unwrap()
}

const BLOB: &[u8] = br#"[{"account":"A","character":"a","guid":null},{"account":"B","character":"b","guid":null}]"#;

#[test]
fn id_is_sqad() {
    assert_eq!(SQAD_ID, *b"SQAD");
}

#[test]
fn round_trip() {
    let r = SquadRoster {
        members: members(),
        rows: vec![
            row(0, 0, KIND_JOIN, 0),
            row(0, 1, KIND_JOIN, 0),
            row(10, 0, KIND_SUBGROUP, 3),
            row(20, 1, KIND_ROLE, 5),
            row(30, 2, KIND_READY, 1),
            row(40, SQUAD_WIDE, KIND_READY_CHECK, 1),
            row(50, SQUAD_WIDE, KIND_READY_CHECK, 0),
            row(60, 1, KIND_LEAVE, 0),
        ],
    };
    let bytes = encode_squad(&r).unwrap();
    assert_eq!(decode_squad(&bytes).unwrap(), r);
}

#[test]
fn unknown_kind_survives() {
    let r = SquadRoster { members: members(), rows: vec![row(5, 1, 99, 7)] };
    let got = decode_squad(&encode_squad(&r).unwrap()).unwrap();
    assert_eq!(got.rows, vec![row(5, 1, 99, 7)]);
}

#[test]
fn extra_column_ignored() {
    let rows = vec![row(1, 0, KIND_JOIN, 0)];
    let got = decode_squad(&raw_table(&rows, BLOB, true)).unwrap();
    assert_eq!(got.rows, rows);
    assert_eq!(got.members.len(), 2);
}

#[test]
fn member_out_of_range_is_corrupt() {
    for m in [2u16, 3, 0xFFFE] {
        let b = raw_table(&[row(1, m, KIND_JOIN, 0)], BLOB, false);
        assert!(matches!(decode_squad(&b), Err(FormatError::Corrupt(_))), "member {m}");
    }
    let ok = raw_table(&[row(1, SQUAD_WIDE, KIND_READY_CHECK, 1), row(1, 1, KIND_JOIN, 0)], BLOB, false);
    assert!(decode_squad(&ok).is_ok());
}

#[test]
fn members_not_json_is_corrupt() {
    let b = raw_table(&[], b"not json", false);
    assert!(matches!(decode_squad(&b), Err(FormatError::Corrupt(_))));
}

#[test]
fn bad_guid_is_corrupt() {
    for g in ["zz", "ABCDEF0123456789ABCDEF0123456789", "0123"] {
        let blob = format!(r#"[{{"account":"A","character":"a","guid":"{g}"}}]"#);
        let b = raw_table(&[], blob.as_bytes(), false);
        assert!(matches!(decode_squad(&b), Err(FormatError::Corrupt(_))), "guid {g}");
    }
}

#[test]
fn missing_required_column_is_corrupt() {
    let mut w = ColumnWriter::new(0);
    w.scalars::<u64>("time", []);
    w.scalars::<u16>("member", []);
    w.scalars::<u8>("kind", []);
    w.scalars::<u8>("value", []);
    assert!(matches!(decode_squad(&w.finish().unwrap()), Err(FormatError::Corrupt(_))));
}

#[test]
fn zero_rows_with_members_is_valid() {
    let r = SquadRoster { members: members(), rows: vec![] };
    assert_eq!(decode_squad(&encode_squad(&r).unwrap()).unwrap(), r);
}

#[test]
fn too_many_members_is_error_on_encode() {
    let m = SquadMember { account: "a".into(), character: "c".into(), guid: None };
    let r = SquadRoster { members: vec![m; 0xFFFF + 1], rows: vec![] };
    assert!(encode_squad(&r).is_err());
}
