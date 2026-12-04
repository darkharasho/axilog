use axlog_format::evtc::{render_evtc, Evtc, EvtcAgent, EvtcEvent, EvtcHeader, EvtcSkill};
use axlog_format::{
    from_evtc_bytes, read_axlog, read_axlog_tables, read_meta, to_evtc_bytes, write_axlog,
    AxlogFile, FormatError, Meta, Section,
};

fn synthetic_evtc() -> Vec<u8> {
    let mut name = [0u8; 64];
    name[..4].copy_from_slice(b"Ann\0");
    name[10] = 0xff; // junk after the NUL, non-UTF-8
    let agent = EvtcAgent {
        addr: 0x1234,
        prof: 5,
        is_elite: 1,
        toughness: 1,
        concentration: 2,
        healing: 3,
        hitbox_width: 4,
        condition: 5,
        hitbox_height: 6,
        name,
        pad: [9, 8, 7, 6],
    };
    let skill = EvtcSkill { id: 77, name: [b'x'; 64] };
    let events = (0..50u64)
        .map(|i| EvtcEvent {
            time: 1000 + i * 7,
            src_agent: 0x1234,
            dst_agent: i,
            value: i as i32 - 20,
            skillid: 77,
            buff_dmg: 0,
            overstack: 0,
            src_instid: 3,
            dst_instid: 0,
            src_master_instid: 0,
            dst_master_instid: 0,
            iff: 0,
            buff: 0,
            result: 0,
            is_activation: 0,
            is_buffremove: 0,
            is_ninety: 0,
            is_fifty: 0,
            is_moving: 0,
            is_statechange: (i % 5) as u8,
            is_flanking: 0,
            is_shields: 0,
            is_offcycle: 0,
            pad: 0,
        })
        .collect();
    let e = Evtc {
        header: EvtcHeader { build: *b"20240101", revision: 1, boss_id: 1234, tail: 0 },
        agents: vec![agent],
        skills: vec![skill],
        events,
        trailing: vec![1, 2, 3],
    };
    render_evtc(&e)
}

fn meta() -> Meta {
    Meta { fight_name: Some("Fight".into()), map_id: Some(1155), ..Meta::default() }
}

#[test]
fn evtc_bytes_round_trip() {
    let b = synthetic_evtc();
    let f = from_evtc_bytes(&b, meta()).unwrap();
    let back = read_axlog(&write_axlog(&f).unwrap()).unwrap();
    assert_eq!(back.meta, meta());
    assert_eq!(to_evtc_bytes(&back), b);
}

#[test]
fn tables_match_whole_file_read() {
    let f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    let bytes = write_axlog(&f).unwrap();
    let t = read_axlog_tables(&bytes).unwrap();
    assert_eq!(t.meta, f.meta);
    assert_eq!(t.header, f.evtc.header);
    assert_eq!(t.agents, f.evtc.agents);
    assert_eq!(t.skills, f.evtc.skills);
    assert_eq!(t.trailing, f.evtc.trailing);
    assert_eq!(t.events.to_vec(), f.evtc.events);
    assert_eq!(t.events.map(|e| e.time), f.evtc.events.iter().map(|e| e.time).collect::<Vec<_>>());
}

#[test]
fn zstd_columns_refused_inside_compressed_section() {
    use axlog_format::columns::{TAG_BLOB, TAG_U64, TAG_ZSTD};
    use axlog_format::{write_container, Codec};
    // An EVNT table with one zstd column claiming 7M u64 rows (56 MB). A 900 KB blob of zeros
    // makes the table big enough that its own 64x cap (~57.6 MB) would allow that, and keeps
    // the section under the container's 1 MiB floor, but the section is zstd-coded, so the
    // whole file is only a few KB. The reader must refuse before inflating any column (no
    // 56 MB allocation).
    let rows: u32 = 7_000_000;
    let raw_len = rows as u64 * 8;
    let mut zcol = vec![TAG_U64];
    zcol.extend_from_slice(&raw_len.to_le_bytes());
    zcol.extend_from_slice(&[0x28, 0xb5, 0x2f, 0xfd]); // a frame header, never inflated
    let blob = vec![0u8; 900_000];
    let mut evnt = rows.to_le_bytes().to_vec();
    evnt.extend_from_slice(&2u16.to_le_bytes());
    for (name, tag, len) in [("time", TAG_ZSTD, zcol.len()), ("filler", TAG_BLOB, blob.len())] {
        evnt.push(name.len() as u8);
        evnt.extend_from_slice(name.as_bytes());
        evnt.push(tag);
        evnt.extend_from_slice(&(len as u64).to_le_bytes());
    }
    evnt.extend_from_slice(&zcol);
    evnt.extend_from_slice(&blob);

    // Real HEAD/AGNT/SKIL from a valid file, re-wrapped with the hostile EVNT.
    let good = write_axlog(&from_evtc_bytes(&synthetic_evtc(), meta()).unwrap()).unwrap();
    let c = axlog_format::read_container(&good).unwrap();
    let sec = |id: [u8; 4]| c.section(id).unwrap().unwrap();
    let (head, agnt, skil) = (sec(*b"HEAD"), sec(*b"AGNT"), sec(*b"SKIL"));
    let file = write_container(&[
        (*b"HEAD", Codec::Zstd, &head),
        (*b"AGNT", Codec::Zstd, &agnt),
        (*b"SKIL", Codec::Zstd, &skil),
        (*b"EVNT", Codec::Zstd, &evnt),
    ])
    .unwrap();
    assert!((file.len() as u64) * 64 < raw_len, "budget must be well under the claim");
    for result in [read_axlog(&file).map(|_| ()), read_axlog_tables(&file).map(|_| ())] {
        match result {
            Err(FormatError::Corrupt(m)) => {
                assert!(m.contains("EVNT") && m.contains("compressed section"), "{m}")
            }
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }
    // The same table stored uncompressed makes the file ~1 MiB: 64x that leaves room for the
    // claim in the file's budget, so the reader passes the budget check and fails later (on
    // the missing columns) instead.
    let file0 = write_container(&[
        (*b"HEAD", Codec::Zstd, &head),
        (*b"AGNT", Codec::Zstd, &agnt),
        (*b"SKIL", Codec::Zstd, &skil),
        (*b"EVNT", Codec::None, &evnt),
    ])
    .unwrap();
    match read_axlog_tables(&file0).map(|_| ()) {
        Err(FormatError::Corrupt(m)) => assert!(!m.contains("budget"), "{m}"),
        other => panic!("expected Corrupt, got {other:?}"),
    }
}

#[test]
fn extra_sections_preserved() {
    use axlog_format::Codec;
    let mut f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    let view = Section { id: *b"VIEW", codec: Codec::Zstd, data: b"{\"live\":true}".to_vec() };
    let zzzz = Section { id: *b"ZZZZ", codec: Codec::None, data: vec![0, 1, 2, 255] };
    f.extra = vec![view, zzzz];
    let back = read_axlog(&write_axlog(&f).unwrap()).unwrap();
    assert_eq!(back.extra, f.extra);
}

#[test]
fn read_meta_skips_events() {
    let f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    let mut bytes = write_axlog(&f).unwrap();
    let last = bytes.len() - 1; // EVNT is stored last
    bytes[last] ^= 0xff;
    assert_eq!(read_meta(&bytes).unwrap(), meta());
    assert_eq!(
        read_axlog(&bytes).unwrap_err(),
        FormatError::Checksum { section: "EVNT".into() }
    );
}

#[test]
fn empty_evtc_round_trips() {
    let e = Evtc {
        header: EvtcHeader { build: *b"20240101", revision: 1, boss_id: 0, tail: 0 },
        agents: vec![],
        skills: vec![],
        events: vec![],
        trailing: vec![],
    };
    let b = render_evtc(&e);
    let f = from_evtc_bytes(&b, Meta::default()).unwrap();
    assert_eq!(to_evtc_bytes(&read_axlog(&write_axlog(&f).unwrap()).unwrap()), b);
}

#[test]
fn missing_core_section_is_corrupt() {
    use axlog_format::{write_container, Codec};
    let bytes = write_container(&[(*b"META", Codec::None, b"{}")]).unwrap();
    match read_axlog(&bytes).unwrap_err() {
        FormatError::Corrupt(m) => assert!(m.contains("HEAD"), "{m}"),
        e => panic!("{e:?}"),
    }
}

#[test]
fn missing_meta_reads_default() {
    use axlog_format::{write_container, Codec};
    let f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    let full = write_axlog(&f).unwrap();
    let c = axlog_format::read_container(&full).unwrap();
    // Keep each section's codec: EVNT holds zstd columns, which only read in a codec-0 section.
    let secs: Vec<(axlog_format::SectionId, Codec, Vec<u8>)> = c
        .ids()
        .filter(|id| id != b"META")
        .map(|id| {
            let codec = if c.codec(id) == Some(0) { Codec::None } else { Codec::Zstd };
            (id, codec, c.section(id).unwrap().unwrap())
        })
        .collect();
    let refs: Vec<_> = secs.iter().map(|(i, k, d)| (*i, *k, d.as_slice())).collect();
    let bytes = write_container(&refs).unwrap();
    assert_eq!(read_meta(&bytes).unwrap(), Meta::default());
    let back = read_axlog(&bytes).unwrap();
    assert_eq!(back.meta, Meta::default());
    assert_eq!(to_evtc_bytes(&back), synthetic_evtc());
}

fn write_error(f: &AxlogFile) -> String {
    match write_axlog(f) {
        Err(FormatError::Write(m)) => m,
        Err(e) => panic!("expected Write, got {e:?}"),
        Ok(_) => panic!("expected Write, got Ok"),
    }
}

#[test]
fn reserved_extra_id_is_an_error() {
    use axlog_format::Codec;
    let mut f: AxlogFile = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    f.extra.push(Section { id: *b"EVNT", codec: Codec::Zstd, data: vec![] });
    let m = write_error(&f);
    assert!(m.contains("reserved") && m.contains("EVNT"), "{m}");
}

#[test]
fn duplicate_extra_ids_are_an_error() {
    use axlog_format::Codec;
    let mut f: AxlogFile = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    f.extra.push(Section { id: *b"VIEW", codec: Codec::Zstd, data: vec![1] });
    f.extra.push(Section { id: *b"VIEW", codec: Codec::Zstd, data: vec![2] });
    let m = write_error(&f);
    assert!(m.contains("duplicate") && m.contains("VIEW"), "{m}");
}

#[test]
fn extra_section_over_budget_is_an_error() {
    use axlog_format::Codec;
    // 50 MB of zeros as a zstd extra: no layout of the core sections can make room for it.
    let mut f: AxlogFile = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    f.extra.push(Section { id: *b"BIGG", codec: Codec::Zstd, data: vec![0; 50 << 20] });
    assert!(write_error(&f).contains("budget"));
}

#[test]
fn extra_sections_keep_their_codec() {
    use axlog_format::columns::ColumnWriter;
    use axlog_format::Codec;
    // A future table section with zstd columns must stay codec 0 through a rewrite, or a
    // reader that knows it would refuse it as nested compression.
    let mut w = ColumnWriter::new(1000);
    w.zstd_columns(3);
    w.scalars::<u32>("x", 0..1000);
    let table = w.finish().unwrap();
    let mut f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    f.extra.push(Section { id: *b"SQAD", codec: Codec::None, data: table.clone() });
    f.extra.push(Section { id: *b"VIEW", codec: Codec::Zstd, data: b"{}".to_vec() });
    let bytes = write_axlog(&f).unwrap();
    let back = read_axlog(&bytes).unwrap();
    assert_eq!(back.extra, f.extra);
    let again = write_axlog(&back).unwrap();
    let c = axlog_format::read_container(&again).unwrap();
    assert_eq!(c.codec(*b"SQAD"), Some(0));
    assert_eq!(c.codec(*b"VIEW"), Some(1));
}

#[test]
fn extra_section_with_unknown_codec_is_skipped() {
    // A later version's codec on a section this reader does not need: skipped, not fatal.
    let good = write_axlog(&from_evtc_bytes(&synthetic_evtc(), meta()).unwrap()).unwrap();
    let mut bytes = rewrap(&good, &[(*b"NEWC", axlog_format::Codec::None, b"opaque")]);
    let c = axlog_format::read_container(&bytes).unwrap();
    let k = c.ids().position(|id| &id == b"NEWC").unwrap();
    bytes[20 + 33 * k + 4] = 7; // the entry's codec byte
    assert!(read_axlog_tables(&bytes).is_ok());
    let back = read_axlog(&bytes).unwrap();
    assert!(back.extra.is_empty(), "{:?}", back.extra);
    assert_eq!(to_evtc_bytes(&back), synthetic_evtc());
}

/// `n` all-zero events: each `EVNT` column compresses to a few bytes.
fn zero_events_evtc(n: usize) -> Vec<u8> {
    let e = Evtc {
        header: EvtcHeader { build: *b"20240101", revision: 1, boss_id: 0, tail: 0 },
        agents: vec![],
        skills: vec![],
        events: vec![
            EvtcEvent {
                time: 0, src_agent: 0, dst_agent: 0, value: 0, buff_dmg: 0, overstack: 0,
                skillid: 0, src_instid: 0, dst_instid: 0, src_master_instid: 0,
                dst_master_instid: 0, iff: 0, buff: 0, result: 0, is_activation: 0,
                is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: 0,
                is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0,
            };
            n
        ],
        trailing: vec![],
    };
    render_evtc(&e)
}

/// Rewrap a file's sections, keeping each one's codec, plus `extra` sections.
fn rewrap(file: &[u8], extra: &[(axlog_format::SectionId, axlog_format::Codec, &[u8])]) -> Vec<u8> {
    use axlog_format::Codec;
    let c = axlog_format::read_container(file).unwrap();
    let secs: Vec<(axlog_format::SectionId, Codec, Vec<u8>)> = c
        .ids()
        .map(|id| {
            let codec = if c.codec(id) == Some(0) { Codec::None } else { Codec::Zstd };
            (id, codec, c.section(id).unwrap().unwrap())
        })
        .collect();
    let mut refs: Vec<_> = secs.iter().map(|(i, k, d)| (*i, *k, d.as_slice())).collect();
    refs.extend_from_slice(extra);
    axlog_format::write_container(&refs).unwrap()
}

#[test]
fn zstd_columns_share_the_file_inflation_budget() {
    use axlog_format::Codec;
    // 10k zero events: EVNT's zstd columns declare 640 KB, the file is a few KB, so the
    // budget is the 1 MiB floor. A 500 KB zero-filled extra section (a tiny zstd frame)
    // fits the container on its own, and EVNT fits a per-table cap on its own, but the two
    // together are over the file's budget.
    let base = write_axlog(&from_evtc_bytes(&zero_events_evtc(10_000), Meta::default()).unwrap()).unwrap();
    assert!(read_axlog_tables(&base).is_ok());
    let pad = vec![0u8; 500_000];
    let small = vec![0u8; 100_000];
    let ok = rewrap(&base, &[(*b"PADD", Codec::Zstd, &small)]);
    assert!((ok.len() as u64) * 64 < 1 << 20, "the floor must be the budget");
    assert!(read_axlog_tables(&ok).is_ok());
    let over = rewrap(&base, &[(*b"PADD", Codec::Zstd, &pad)]);
    for result in [read_axlog(&over).map(|_| ()), read_axlog_tables(&over).map(|_| ())] {
        match result {
            Err(FormatError::Corrupt(m)) => assert!(m.contains("budget"), "{m}"),
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }
}


#[test]
fn over_budget_layout_falls_back_to_uncompressed() {
    // 100k identical events: 6.4 MB of EVNT columns that zstd shrinks to a few KB, far past
    // the 64x budget. The writer must still produce a file its own reader accepts.
    let evtc = zero_events_evtc(100_000);
    let f = from_evtc_bytes(&evtc, meta()).unwrap();
    let bytes = write_axlog(&f).unwrap();
    let back = read_axlog(&bytes).expect("writer output must read back");
    assert_eq!(to_evtc_bytes(&back), evtc);
    assert!(read_axlog_tables(&bytes).is_ok());
}
