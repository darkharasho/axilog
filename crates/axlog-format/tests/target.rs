use axlog_format::columns::ColumnWriter;
use axlog_format::target::{decode_targets, encode_targets, TargetRow, TRGT_ID};
use axlog_format::FormatError;

fn row(time: u64, agent: u64) -> TargetRow {
    TargetRow { time, agent }
}

#[test]
fn id_is_trgt() {
    assert_eq!(TRGT_ID, *b"TRGT");
}

#[test]
fn round_trip() {
    let rows = vec![row(100, 0x1234_5678_9abc), row(250, 0), row(300, 7), row(300, u64::MAX)];
    assert_eq!(decode_targets(&encode_targets(&rows).unwrap()).unwrap(), rows);
}

#[test]
fn zero_rows_is_valid() {
    assert_eq!(decode_targets(&encode_targets(&[]).unwrap()).unwrap(), vec![]);
}

#[test]
fn extra_column_ignored() {
    let rows = vec![row(1, 2), row(3, 0)];
    let mut w = ColumnWriter::new(rows.len());
    w.scalars("time", rows.iter().map(|r| r.time));
    w.scalars("agent", rows.iter().map(|r| r.agent));
    w.scalars("future", rows.iter().map(|r| r.time as u32));
    w.blob("notes", b"later");
    assert_eq!(decode_targets(&w.finish().unwrap()).unwrap(), rows);
}

#[test]
fn missing_required_column_is_corrupt() {
    for keep in ["time", "agent"] {
        let mut w = ColumnWriter::new(1);
        w.scalars::<u64>(keep, [1]);
        assert!(matches!(decode_targets(&w.finish().unwrap()), Err(FormatError::Corrupt(_))), "only {keep}");
    }
}

#[test]
fn wrong_column_type_is_corrupt() {
    let mut w = ColumnWriter::new(1);
    w.scalars::<u64>("time", [1]);
    w.scalars::<u32>("agent", [1]);
    assert!(matches!(decode_targets(&w.finish().unwrap()), Err(FormatError::Corrupt(_))));
}

#[test]
fn garbage_is_an_error() {
    assert!(decode_targets(b"garbage").is_err());
    assert!(decode_targets(&[]).is_err());
}
