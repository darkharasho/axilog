//! Columnar encodings of the EVTC agent, skill and event tables, plus the header.

use crate::columns::{ColumnReader, ColumnWriter};
use crate::error::FormatError;
use crate::evtc::{EvtcAgent, EvtcEvent, EvtcHeader, EvtcSkill};

pub fn encode_head(h: &EvtcHeader, trailing: &[u8]) -> Vec<u8> {
    let mut w = ColumnWriter::new(1);
    w.bytes("build", [h.build]);
    w.scalars("revision", [h.revision]);
    w.scalars("boss_id", [h.boss_id]);
    w.scalars("tail", [h.tail]);
    w.blob("trailing", trailing);
    w.finish()
}

pub fn decode_head(b: &[u8]) -> Result<(EvtcHeader, Vec<u8>), FormatError> {
    let r = ColumnReader::parse(b)?;
    if r.rows() != 1 {
        return Err(FormatError::Corrupt("head section must have one row".into()));
    }
    fn one<T>(v: Vec<T>) -> T {
        v.into_iter().next().unwrap()
    }
    let header = EvtcHeader {
        build: one(r.bytes::<[u8; 8]>("build")?),
        revision: one(r.scalars::<u8>("revision")?),
        boss_id: one(r.scalars::<u16>("boss_id")?),
        tail: one(r.scalars::<u8>("tail")?),
    };
    Ok((header, r.blob("trailing")?.to_vec()))
}

pub fn encode_agents(a: &[EvtcAgent]) -> Vec<u8> {
    let mut w = ColumnWriter::new(a.len());
    w.scalars("addr", a.iter().map(|x| x.addr));
    w.scalars("prof", a.iter().map(|x| x.prof));
    w.scalars("is_elite", a.iter().map(|x| x.is_elite));
    w.scalars("toughness", a.iter().map(|x| x.toughness));
    w.scalars("concentration", a.iter().map(|x| x.concentration));
    w.scalars("healing", a.iter().map(|x| x.healing));
    w.scalars("hitbox_width", a.iter().map(|x| x.hitbox_width));
    w.scalars("condition", a.iter().map(|x| x.condition));
    w.scalars("hitbox_height", a.iter().map(|x| x.hitbox_height));
    w.bytes("name", a.iter().map(|x| x.name));
    w.bytes("pad", a.iter().map(|x| x.pad));
    w.finish()
}

pub fn decode_agents(b: &[u8]) -> Result<Vec<EvtcAgent>, FormatError> {
    let r = ColumnReader::parse(b)?;
    let addr = r.scalars::<u64>("addr")?;
    let prof = r.scalars::<u32>("prof")?;
    let is_elite = r.scalars::<u32>("is_elite")?;
    let toughness = r.scalars::<i16>("toughness")?;
    let concentration = r.scalars::<i16>("concentration")?;
    let healing = r.scalars::<i16>("healing")?;
    let hitbox_width = r.scalars::<u16>("hitbox_width")?;
    let condition = r.scalars::<i16>("condition")?;
    let hitbox_height = r.scalars::<u16>("hitbox_height")?;
    let name = r.bytes::<[u8; 64]>("name")?;
    let pad = r.bytes::<[u8; 4]>("pad")?;
    Ok((0..r.rows())
        .map(|i| EvtcAgent {
            addr: addr[i],
            prof: prof[i],
            is_elite: is_elite[i],
            toughness: toughness[i],
            concentration: concentration[i],
            healing: healing[i],
            hitbox_width: hitbox_width[i],
            condition: condition[i],
            hitbox_height: hitbox_height[i],
            name: name[i],
            pad: pad[i],
        })
        .collect())
}

pub fn encode_skills(s: &[EvtcSkill]) -> Vec<u8> {
    let mut w = ColumnWriter::new(s.len());
    w.scalars("id", s.iter().map(|x| x.id));
    w.bytes("name", s.iter().map(|x| x.name));
    w.finish()
}

pub fn decode_skills(b: &[u8]) -> Result<Vec<EvtcSkill>, FormatError> {
    let r = ColumnReader::parse(b)?;
    let id = r.scalars::<i32>("id")?;
    let name = r.bytes::<[u8; 64]>("name")?;
    Ok((0..r.rows()).map(|i| EvtcSkill { id: id[i], name: name[i] }).collect())
}

pub fn encode_events(e: &[EvtcEvent]) -> Vec<u8> {
    let mut w = ColumnWriter::new(e.len());
    let mut prev = 0u64;
    w.scalars(
        "time",
        e.iter().map(|x| {
            let d = x.time.wrapping_sub(prev);
            prev = x.time;
            d
        }),
    );
    w.scalars("src_agent", e.iter().map(|x| x.src_agent));
    w.scalars("dst_agent", e.iter().map(|x| x.dst_agent));
    w.scalars("value", e.iter().map(|x| x.value));
    w.scalars("buff_dmg", e.iter().map(|x| x.buff_dmg));
    w.scalars("overstack", e.iter().map(|x| x.overstack));
    w.scalars("skillid", e.iter().map(|x| x.skillid));
    w.scalars("src_instid", e.iter().map(|x| x.src_instid));
    w.scalars("dst_instid", e.iter().map(|x| x.dst_instid));
    w.scalars("src_master_instid", e.iter().map(|x| x.src_master_instid));
    w.scalars("dst_master_instid", e.iter().map(|x| x.dst_master_instid));
    w.scalars("iff", e.iter().map(|x| x.iff));
    w.scalars("buff", e.iter().map(|x| x.buff));
    w.scalars("result", e.iter().map(|x| x.result));
    w.scalars("is_activation", e.iter().map(|x| x.is_activation));
    w.scalars("is_buffremove", e.iter().map(|x| x.is_buffremove));
    w.scalars("is_ninety", e.iter().map(|x| x.is_ninety));
    w.scalars("is_fifty", e.iter().map(|x| x.is_fifty));
    w.scalars("is_moving", e.iter().map(|x| x.is_moving));
    w.scalars("is_statechange", e.iter().map(|x| x.is_statechange));
    w.scalars("is_flanking", e.iter().map(|x| x.is_flanking));
    w.scalars("is_shields", e.iter().map(|x| x.is_shields));
    w.scalars("is_offcycle", e.iter().map(|x| x.is_offcycle));
    w.scalars("pad", e.iter().map(|x| x.pad));
    w.finish()
}

pub fn decode_events(b: &[u8]) -> Result<Vec<EvtcEvent>, FormatError> {
    let r = ColumnReader::parse(b)?;
    let mut time = r.scalars::<u64>("time")?;
    let mut acc = 0u64;
    for t in &mut time {
        acc = acc.wrapping_add(*t);
        *t = acc;
    }
    let src_agent = r.scalars::<u64>("src_agent")?;
    let dst_agent = r.scalars::<u64>("dst_agent")?;
    let value = r.scalars::<i32>("value")?;
    let buff_dmg = r.scalars::<i32>("buff_dmg")?;
    let overstack = r.scalars::<u32>("overstack")?;
    let skillid = r.scalars::<u32>("skillid")?;
    let src_instid = r.scalars::<u16>("src_instid")?;
    let dst_instid = r.scalars::<u16>("dst_instid")?;
    let src_master_instid = r.scalars::<u16>("src_master_instid")?;
    let dst_master_instid = r.scalars::<u16>("dst_master_instid")?;
    let iff = r.scalars::<u8>("iff")?;
    let buff = r.scalars::<u8>("buff")?;
    let result = r.scalars::<u8>("result")?;
    let is_activation = r.scalars::<u8>("is_activation")?;
    let is_buffremove = r.scalars::<u8>("is_buffremove")?;
    let is_ninety = r.scalars::<u8>("is_ninety")?;
    let is_fifty = r.scalars::<u8>("is_fifty")?;
    let is_moving = r.scalars::<u8>("is_moving")?;
    let is_statechange = r.scalars::<u8>("is_statechange")?;
    let is_flanking = r.scalars::<u8>("is_flanking")?;
    let is_shields = r.scalars::<u8>("is_shields")?;
    let is_offcycle = r.scalars::<u8>("is_offcycle")?;
    let pad = r.scalars::<u32>("pad")?;
    Ok((0..r.rows())
        .map(|i| EvtcEvent {
            time: time[i],
            src_agent: src_agent[i],
            dst_agent: dst_agent[i],
            value: value[i],
            buff_dmg: buff_dmg[i],
            overstack: overstack[i],
            skillid: skillid[i],
            src_instid: src_instid[i],
            dst_instid: dst_instid[i],
            src_master_instid: src_master_instid[i],
            dst_master_instid: dst_master_instid[i],
            iff: iff[i],
            buff: buff[i],
            result: result[i],
            is_activation: is_activation[i],
            is_buffremove: is_buffremove[i],
            is_ninety: is_ninety[i],
            is_fifty: is_fifty[i],
            is_moving: is_moving[i],
            is_statechange: is_statechange[i],
            is_flanking: is_flanking[i],
            is_shields: is_shields[i],
            is_offcycle: is_offcycle[i],
            pad: pad[i],
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    fn name(r: &mut Rng) -> [u8; 64] {
        let mut n = [0u8; 64];
        for b in n.iter_mut() {
            *b = r.next() as u8;
        }
        n
    }

    fn events(n: usize) -> Vec<EvtcEvent> {
        let mut r = Rng(0x9E37_79B9_7F4A_7C15);
        (0..n)
            .map(|i| {
                let a = r.next();
                let b = r.next();
                let c = r.next();
                let time = match i % 50 {
                    0 => u64::MAX,
                    1 => 0,
                    _ if r.next() % 5 == 0 => r.next(),
                    _ => 1000 + (i as u64 * 7) % 100,
                };
                EvtcEvent {
                    time,
                    src_agent: a,
                    dst_agent: b,
                    value: c as i32,
                    buff_dmg: (c >> 32) as i32,
                    overstack: (a >> 7) as u32,
                    skillid: (b >> 9) as u32,
                    src_instid: a as u16,
                    dst_instid: (a >> 16) as u16,
                    src_master_instid: b as u16,
                    dst_master_instid: (b >> 16) as u16,
                    iff: c as u8,
                    buff: (c >> 8) as u8,
                    result: (c >> 16) as u8,
                    is_activation: (c >> 24) as u8,
                    is_buffremove: (a >> 40) as u8,
                    is_ninety: (a >> 48) as u8,
                    is_fifty: (b >> 40) as u8,
                    is_moving: (b >> 48) as u8,
                    is_statechange: (c >> 40) as u8,
                    is_flanking: (c >> 48) as u8,
                    is_shields: (a >> 56) as u8,
                    is_offcycle: (b >> 56) as u8,
                    pad: (c >> 3) as u32,
                }
            })
            .collect()
    }

    #[test]
    fn events_round_trip() {
        let ev = events(10_000);
        assert!(ev.iter().any(|e| e.time == u64::MAX));
        assert!(ev.windows(2).any(|w| w[1].time < w[0].time));
        assert_eq!(decode_events(&encode_events(&ev)).unwrap(), ev);
        assert_eq!(decode_events(&encode_events(&[])).unwrap(), vec![]);
    }

    #[test]
    fn agents_and_skills_round_trip() {
        let mut r = Rng(42);
        let agents: Vec<EvtcAgent> = (0..200)
            .map(|_| {
                let v = r.next();
                EvtcAgent {
                    addr: v,
                    prof: (v >> 3) as u32,
                    is_elite: (v >> 5) as u32,
                    toughness: v as i16,
                    concentration: (v >> 16) as i16,
                    healing: (v >> 32) as i16,
                    hitbox_width: (v >> 8) as u16,
                    condition: (v >> 24) as i16,
                    hitbox_height: (v >> 40) as u16,
                    name: name(&mut r),
                    pad: [v as u8, (v >> 8) as u8, 0xff, 0],
                }
            })
            .collect();
        let skills: Vec<EvtcSkill> =
            (0..200).map(|_| EvtcSkill { id: r.next() as i32, name: name(&mut r) }).collect();
        assert_eq!(decode_agents(&encode_agents(&agents)).unwrap(), agents);
        assert_eq!(decode_skills(&encode_skills(&skills)).unwrap(), skills);
        assert_eq!(decode_agents(&encode_agents(&[])).unwrap(), vec![]);
        assert_eq!(decode_skills(&encode_skills(&[])).unwrap(), vec![]);
    }

    #[test]
    fn head_round_trip() {
        let h = EvtcHeader { build: *b"20240101", revision: 1, boss_id: 0x4321, tail: 0x7f };
        let (h2, t) = decode_head(&encode_head(&h, &[1, 2, 3])).unwrap();
        assert_eq!((h2, t), (h.clone(), vec![1, 2, 3]));
        let (_, t) = decode_head(&encode_head(&h, &[])).unwrap();
        assert!(t.is_empty());
    }

    /// Rebuild an encoded table, optionally dropping a column and appending one.
    fn rewrite(b: &[u8], drop: Option<&str>, extra: Option<(&str, &[u8])>) -> Vec<u8> {
        let rows = &b[0..4];
        let n = u16::from_le_bytes(b[4..6].try_into().unwrap()) as usize;
        let mut pos = 6;
        let mut dir = Vec::new();
        for _ in 0..n {
            let nl = b[pos] as usize;
            let name = String::from_utf8(b[pos + 1..pos + 1 + nl].to_vec()).unwrap();
            let tag = b[pos + 1 + nl];
            let len = u64::from_le_bytes(b[pos + 2 + nl..pos + 10 + nl].try_into().unwrap()) as usize;
            dir.push((name, tag, len));
            pos += 10 + nl;
        }
        let mut cols = Vec::new();
        for (name, tag, len) in dir {
            if drop != Some(name.as_str()) {
                cols.push((name, tag, b[pos..pos + len].to_vec()));
            }
            pos += len;
        }
        if let Some((name, data)) = extra {
            cols.push((name.to_string(), 13, data.to_vec()));
        }
        let mut out = rows.to_vec();
        out.extend_from_slice(&(cols.len() as u16).to_le_bytes());
        for (name, tag, data) in &cols {
            out.push(name.len() as u8);
            out.extend_from_slice(name.as_bytes());
            out.push(*tag);
            out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        }
        for (_, _, data) in &cols {
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn unknown_column_ignored() {
        let ev = events(100);
        let b = rewrite(&encode_events(&ev), None, Some(("future", &[1, 2, 3])));
        assert_eq!(decode_events(&b).unwrap(), ev);
    }

    #[test]
    fn missing_required_column_errors() {
        let ev = events(100);
        let b = rewrite(&encode_events(&ev), Some("skillid"), None);
        match decode_events(&b) {
            Err(FormatError::Corrupt(m)) => assert!(m.contains("skillid"), "{m}"),
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }

    #[test]
    fn hostile_bytes_never_panic() {
        let b = encode_events(&events(20));
        for n in 0..b.len() {
            assert!(decode_events(&b[..n]).is_err());
        }
        let mut huge = b.clone();
        huge[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_events(&huge).is_err());
    }
}
