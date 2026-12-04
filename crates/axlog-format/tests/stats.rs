use axlog_format::columns::ColumnWriter;
use axlog_format::stats::{
    decode_stats, encode_stats, StatRow, STAT_ID, STAT_KIND_CORE, STAT_KIND_GEAR, STAT_KIND_GEAR_ALT,
};
use axlog_format::FormatError;

const ATTR_COLS: [&str; 12] = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "a10", "a11"];

fn row(time: u64, agent: u64, kind: u8, level: u16, seed: i16) -> StatRow {
    let mut attrs = [0i16; 12];
    for (i, a) in attrs.iter_mut().enumerate() {
        *a = seed.wrapping_mul(i as i16 + 1);
    }
    StatRow { time, agent, kind, level, attrs }
}

fn raw_table(rows: &[StatRow], skip: Option<&str>, extra: bool) -> Vec<u8> {
    let mut w = ColumnWriter::new(rows.len());
    if skip != Some("time") {
        w.scalars("time", rows.iter().map(|r| r.time));
    }
    if skip != Some("agent") {
        w.scalars("agent", rows.iter().map(|r| r.agent));
    }
    if skip != Some("kind") {
        w.scalars("kind", rows.iter().map(|r| r.kind));
    }
    if skip != Some("level") {
        w.scalars("level", rows.iter().map(|r| r.level));
    }
    for (i, name) in ATTR_COLS.iter().enumerate() {
        if skip != Some(name) {
            w.scalars(name, rows.iter().map(|r| r.attrs[i]));
        }
    }
    if extra {
        w.scalars("a12", rows.iter().map(|r| r.attrs[0]));
        w.blob("future", b"x");
    }
    w.finish().unwrap()
}

#[test]
fn id_and_kinds() {
    assert_eq!(STAT_ID, *b"STAT");
    assert_eq!((STAT_KIND_CORE, STAT_KIND_GEAR, STAT_KIND_GEAR_ALT), (1, 2, 3));
}

#[test]
fn round_trip() {
    let rows = vec![
        row(100, 0xAAAA, STAT_KIND_CORE, 80, 1000),
        row(100, 0xAAAA, STAT_KIND_GEAR, 0, 50),
        row(100, 0xAAAA, STAT_KIND_GEAR_ALT, 0, -3),
        row(900, 0xBBBB, STAT_KIND_CORE, 80, i16::MIN),
        row(950, 0xBBBB, STAT_KIND_CORE, u16::MAX, i16::MAX),
    ];
    assert_eq!(decode_stats(&encode_stats(&rows).unwrap()).unwrap(), rows);
}

#[test]
fn zero_rows_is_valid() {
    assert_eq!(decode_stats(&encode_stats(&[]).unwrap()).unwrap(), vec![]);
}

#[test]
fn unknown_kind_survives() {
    let rows = vec![row(5, 1, 99, 7, 2)];
    assert_eq!(decode_stats(&encode_stats(&rows).unwrap()).unwrap(), rows);
}

#[test]
fn extra_column_ignored() {
    let rows = vec![row(1, 2, STAT_KIND_CORE, 80, 9)];
    assert_eq!(decode_stats(&raw_table(&rows, None, true)).unwrap(), rows);
}

#[test]
fn missing_required_column_is_corrupt() {
    let rows = vec![row(1, 2, STAT_KIND_CORE, 80, 9)];
    let required = ["time", "agent", "kind", "level"].into_iter().chain(ATTR_COLS);
    for name in required {
        let b = raw_table(&rows, Some(name), false);
        assert!(matches!(decode_stats(&b), Err(FormatError::Corrupt(_))), "missing {name}");
    }
}

#[test]
fn wrong_column_type_is_corrupt() {
    let mut w = ColumnWriter::new(1);
    w.scalars::<u64>("time", [1]);
    w.scalars::<u64>("agent", [1]);
    w.scalars::<u8>("kind", [1]);
    w.scalars::<u16>("level", [80]);
    for (i, name) in ATTR_COLS.iter().enumerate() {
        if i == 4 {
            w.scalars::<u16>(name, [1]);
        } else {
            w.scalars::<i16>(name, [1]);
        }
    }
    assert!(matches!(decode_stats(&w.finish().unwrap()), Err(FormatError::Corrupt(_))));
}

#[test]
fn garbage_is_an_error() {
    assert!(decode_stats(b"garbage").is_err());
    assert!(decode_stats(&[]).is_err());
}
