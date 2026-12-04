use axlog_format::columns::ColumnWriter;
use axlog_format::evtc::{render_evtc, Evtc, EvtcAgent, EvtcEvent, EvtcHeader, EvtcSkill};
use axlog_format::{
    add_section, decode_results, encode_results, from_evtc_bytes, read_axlog, read_axlog_tables,
    read_container, write_axlog, Codec, FormatError, Meta, Section, StoredResults, RSLT_ID,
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

fn base() -> Vec<u8> {
    write_axlog(&from_evtc_bytes(&synthetic_evtc(), meta()).unwrap()).unwrap()
}

fn sample() -> StoredResults {
    StoredResults {
        results_version: 7,
        options: 0b11_1111 & !0b1000,
        generated_from: "fight.axlog".into(),
        native: Some(br#"{"a":1}"#.to_vec()),
        ei: Some(br#"{"b":[1,2]}"#.to_vec()),
    }
}

fn rslt_section(r: &StoredResults) -> Section {
    Section { id: RSLT_ID, codec: Codec::Zstd, data: encode_results(r).unwrap() }
}

#[test]
fn results_round_trip() {
    let both = sample();
    let only_ei = StoredResults { native: None, ..sample() };
    let neither = StoredResults { native: None, ei: None, ..sample() };
    for r in [both, only_ei, neither] {
        assert_eq!(decode_results(&encode_results(&r).unwrap()).unwrap(), r);
    }
}

#[test]
fn missing_required_column_is_corrupt() {
    let mut w = ColumnWriter::new(1);
    w.scalars::<u8>("options", [0]);
    w.blob("generated_from", b"x");
    let b = w.finish().unwrap();
    assert!(matches!(decode_results(&b), Err(FormatError::Corrupt(_))));
}

#[test]
fn wrong_row_count_or_column_type_is_corrupt() {
    let mut w = ColumnWriter::new(2);
    w.scalars::<u32>("results_version", [1, 2]);
    w.scalars::<u8>("options", [0, 0]);
    w.blob("generated_from", b"x");
    assert!(matches!(decode_results(&w.finish().unwrap()), Err(FormatError::Corrupt(_))));
    // `native` present but not a blob is corrupt, not absent.
    let mut w = ColumnWriter::new(1);
    w.scalars::<u32>("results_version", [1]);
    w.scalars::<u8>("options", [0]);
    w.blob("generated_from", b"x");
    w.scalars::<u8>("native", [0]);
    assert!(matches!(decode_results(&w.finish().unwrap()), Err(FormatError::Corrupt(_))));
}

#[test]
fn add_section_keeps_existing_sections_byte_for_byte() {
    let base = base();
    let r = sample();
    let out = add_section(&base, &rslt_section(&r)).unwrap();
    let (cb, co) = (read_container(&base).unwrap(), read_container(&out).unwrap());
    assert_eq!(co.version, (1, 1));
    let mut want: Vec<_> = cb.ids().collect();
    want.push(RSLT_ID);
    assert_eq!(co.ids().collect::<Vec<_>>(), want);
    for id in cb.ids() {
        assert_eq!(co.section(id).unwrap(), cb.section(id).unwrap());
        assert_eq!(co.codec(id), cb.codec(id));
    }
    assert_eq!(co.codec(RSLT_ID), Some(1));
    assert_eq!(decode_results(&co.section(RSLT_ID).unwrap().unwrap()).unwrap(), r);
}

#[test]
fn add_section_refuses_a_duplicate_or_reserved_id() {
    let base = base();
    let once = add_section(&base, &rslt_section(&sample())).unwrap();
    assert!(matches!(add_section(&once, &rslt_section(&sample())), Err(FormatError::Write(_))));
    let evnt = Section { id: *b"EVNT", codec: Codec::None, data: vec![] };
    assert!(matches!(add_section(&base, &evnt), Err(FormatError::Write(_))));
}

#[test]
fn add_section_refuses_output_that_would_not_read_back() {
    // Zeros compress far past 64:1, so the section's raw size alone is over the file's budget.
    let base = base();
    let big = Section { id: *b"BIGG", codec: Codec::Zstd, data: vec![0; base.len() * 64 + (2 << 20)] };
    assert!(matches!(add_section(&base, &big), Err(FormatError::Write(_))));
}

#[test]
fn rslt_is_ignored_by_event_decoding() {
    let base = base();
    let out = add_section(&base, &rslt_section(&sample())).unwrap();
    let (a, b) = (read_axlog_tables(&base).unwrap(), read_axlog_tables(&out).unwrap());
    assert_eq!(a.header, b.header);
    assert_eq!(a.agents, b.agents);
    assert_eq!(a.skills, b.skills);
    assert_eq!(a.events.to_vec(), b.events.to_vec());
    let f = read_axlog(&out).unwrap();
    assert_eq!(f.extra.len(), 1);
    assert_eq!(f.extra[0].id, RSLT_ID);
    assert_eq!(f.extra[0].codec, Codec::Zstd);
}

#[test]
fn bad_rslt_crc_is_a_section_error_only() {
    let mut out = add_section(&base(), &rslt_section(&sample())).unwrap();
    *out.last_mut().unwrap() ^= 0xff; // RSLT is the last section, so this is a stored byte of it
    let c = read_container(&out).unwrap();
    match c.section(RSLT_ID) {
        Err(FormatError::Checksum { section }) => assert_eq!(section, "RSLT"),
        other => panic!("expected Checksum, got {other:?}"),
    }
    assert!(read_axlog_tables(&out).is_ok());
}

#[test]
fn add_section_keeps_a_corrupt_section_corrupt() {
    // Copying must not recompute a crc and so launder damage in an existing section.
    let first = add_section(&base(), &rslt_section(&sample())).unwrap();
    let mut damaged = first.clone();
    *damaged.last_mut().unwrap() ^= 0xff;
    let more = Section { id: *b"MORE", codec: Codec::None, data: b"m".to_vec() };
    let out = add_section(&damaged, &more).unwrap();
    let c = read_container(&out).unwrap();
    assert!(matches!(c.section(RSLT_ID), Err(FormatError::Checksum { .. })));
    assert_eq!(c.section(*b"MORE").unwrap().unwrap(), b"m");
}
