use axlog_format::evtc::{render_evtc, Evtc, EvtcAgent, EvtcEvent, EvtcHeader, EvtcSkill};
use axlog_format::{
    from_evtc_bytes, read_container, read_meta_from, read_section_from, write_axlog, Codec,
    FormatError, Meta, Section,
};
use std::io::{Cursor, Read, Seek, SeekFrom};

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

fn file_bytes() -> Vec<u8> {
    let mut f = from_evtc_bytes(&synthetic_evtc(), meta()).unwrap();
    f.extra = vec![Section {
        id: *b"VIEW",
        codec: Codec::Zstd,
        data: br#"{"live":true,"pad":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#.to_vec(),
    }];
    write_axlog(&f).unwrap()
}

/// Counts the bytes handed out by `read`.
struct Counting<R> {
    inner: R,
    read: u64,
}
impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        Ok(n)
    }
}
impl<R: Seek> Seek for Counting<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

/// The stored range of `id`, read from the directory (entry: id, codec, offset, stored_len, ...).
fn stored_range(bytes: &[u8], id: [u8; 4]) -> (usize, usize) {
    let count = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    for i in 0..count {
        let e = &bytes[20 + i * 33..20 + (i + 1) * 33];
        if e[..4] == id {
            let offset = u64::from_le_bytes(e[5..13].try_into().unwrap()) as usize;
            let len = u64::from_le_bytes(e[13..21].try_into().unwrap()) as usize;
            return (offset, len);
        }
    }
    panic!("no section {id:?}");
}

#[test]
fn seek_matches_in_memory_for_every_section() {
    let bytes = file_bytes();
    let c = read_container(&bytes).unwrap();
    let ids: Vec<_> = c.ids().collect();
    assert!(ids.contains(b"VIEW") && ids.contains(b"EVNT"));
    for id in ids {
        assert_eq!(
            read_section_from(&mut Cursor::new(&bytes), id).unwrap(),
            c.section(id).unwrap(),
            "{id:?}"
        );
    }
}

#[test]
fn meta_from_reads_only_header_directory_and_meta() {
    let bytes = file_bytes();
    let count = read_container(&bytes).unwrap().ids().count() as u64;
    let (_, meta_len) = stored_range(&bytes, *b"META");
    let mut r = Counting { inner: Cursor::new(&bytes), read: 0 };
    assert_eq!(read_meta_from(&mut r).unwrap(), meta());
    assert!(r.read <= 20 + count * 33 + meta_len as u64, "read {} bytes", r.read);
    assert!(r.read < bytes.len() as u64);
}

#[test]
fn missing_section_is_none() {
    let bytes = file_bytes();
    assert_eq!(read_section_from(&mut Cursor::new(&bytes), *b"SQAD").unwrap(), None);
}

#[test]
fn bad_crc_names_section() {
    let mut bytes = file_bytes();
    let (offset, len) = stored_range(&bytes, *b"VIEW");
    bytes[offset + len / 2] ^= 0xff;
    assert_eq!(
        read_section_from(&mut Cursor::new(&bytes), *b"VIEW").unwrap_err(),
        FormatError::Checksum { section: "VIEW".into() }
    );
}

#[test]
fn truncated_and_foreign_inputs() {
    let bytes = file_bytes();
    assert!(matches!(
        read_section_from(&mut Cursor::new(&bytes[..10]), *b"META").unwrap_err(),
        FormatError::Truncated { .. }
    ));
    assert_eq!(
        read_section_from(&mut Cursor::new(&b"PK\x03\x04 and then some more bytes"[..]), *b"META")
            .unwrap_err(),
        FormatError::BadMagic
    );
    let (offset, len) = stored_range(&bytes, *b"EVNT");
    let cut = &bytes[..offset + len / 2];
    assert!(matches!(
        read_meta_from(&mut Cursor::new(cut)).unwrap_err(),
        FormatError::Truncated { .. }
    ));
    let mut v2 = bytes.clone();
    v2[8..10].copy_from_slice(&2u16.to_le_bytes());
    assert_eq!(
        read_meta_from(&mut Cursor::new(&v2)).unwrap_err(),
        FormatError::UnsupportedMajor(2)
    );
}
