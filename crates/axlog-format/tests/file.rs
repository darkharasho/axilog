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
    let back = read_axlog(&write_axlog(&f)).unwrap();
    assert_eq!(back.meta, meta());
    assert_eq!(to_evtc_bytes(&back), b);
}

#[test]
fn tables_match_whole_file_read() {
    let f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    let bytes = write_axlog(&f);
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
fn extra_sections_preserved() {
    let mut f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    let view = Section { id: *b"VIEW", data: b"{\"live\":true}".to_vec() };
    let zzzz = Section { id: *b"ZZZZ", data: vec![0, 1, 2, 255] };
    f.extra = vec![view, zzzz];
    let back = read_axlog(&write_axlog(&f)).unwrap();
    assert_eq!(back.extra, f.extra);
}

#[test]
fn read_meta_skips_events() {
    let f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    let mut bytes = write_axlog(&f);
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
    assert_eq!(to_evtc_bytes(&read_axlog(&write_axlog(&f)).unwrap()), b);
}

#[test]
fn missing_core_section_is_corrupt() {
    use axlog_format::{write_container, Codec};
    let bytes = write_container(&[(*b"META", Codec::None, b"{}")]);
    match read_axlog(&bytes).unwrap_err() {
        FormatError::Corrupt(m) => assert!(m.contains("HEAD"), "{m}"),
        e => panic!("{e:?}"),
    }
}

#[test]
fn missing_meta_reads_default() {
    use axlog_format::{write_container, Codec};
    let f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    let full = write_axlog(&f);
    let c = axlog_format::read_container(&full).unwrap();
    let secs: Vec<(axlog_format::SectionId, Vec<u8>)> = c
        .ids()
        .filter(|id| id != b"META")
        .map(|id| (id, c.section(id).unwrap().unwrap()))
        .collect();
    let refs: Vec<_> = secs.iter().map(|(i, d)| (*i, Codec::Zstd, d.as_slice())).collect();
    let bytes = write_container(&refs);
    assert_eq!(read_meta(&bytes).unwrap(), Meta::default());
    let back = read_axlog(&bytes).unwrap();
    assert_eq!(back.meta, Meta::default());
    assert_eq!(to_evtc_bytes(&back), synthetic_evtc());
}

#[test]
#[should_panic(expected = "reserved")]
fn reserved_extra_id_panics() {
    let mut f: AxlogFile = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    f.extra.push(Section { id: *b"EVNT", data: vec![] });
    let _ = write_axlog(&f);
}

#[test]
#[should_panic(expected = "duplicate")]
fn duplicate_extra_ids_panic() {
    let mut f: AxlogFile = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    f.extra.push(Section { id: *b"VIEW", data: vec![1] });
    f.extra.push(Section { id: *b"VIEW", data: vec![2] });
    let _ = write_axlog(&f);
}
