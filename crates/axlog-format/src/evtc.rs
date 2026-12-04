//! Byte-exact model of the arcdps EVTC body: `render_evtc(parse_evtc(x)) == x`.

use crate::error::FormatError;

const HEADER_SIZE: usize = 16;
const AGENT_SIZE: usize = 96;
const SKILL_SIZE: usize = 68;
const EVENT_SIZE: usize = 64;

/// The 12 bytes after `"EVTC"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvtcHeader {
    pub build: [u8; 8],
    pub revision: u8,
    pub boss_id: u16,
    /// Unused last header byte.
    pub tail: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvtcAgent {
    pub addr: u64,
    pub prof: u32,
    pub is_elite: u32,
    pub toughness: i16,
    pub concentration: i16,
    pub healing: i16,
    pub hitbox_width: u16,
    pub condition: i16,
    pub hitbox_height: u16,
    pub name: [u8; 64],
    pub pad: [u8; 4],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvtcSkill {
    pub id: i32,
    pub name: [u8; 64],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvtcEvent {
    pub time: u64,
    pub src_agent: u64,
    pub dst_agent: u64,
    pub value: i32,
    pub buff_dmg: i32,
    pub overstack: u32,
    pub skillid: u32,
    pub src_instid: u16,
    pub dst_instid: u16,
    pub src_master_instid: u16,
    pub dst_master_instid: u16,
    pub iff: u8,
    pub buff: u8,
    pub result: u8,
    pub is_activation: u8,
    pub is_buffremove: u8,
    pub is_ninety: u8,
    pub is_fifty: u8,
    pub is_moving: u8,
    pub is_statechange: u8,
    pub is_flanking: u8,
    pub is_shields: u8,
    pub is_offcycle: u8,
    pub pad: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evtc {
    pub header: EvtcHeader,
    pub agents: Vec<EvtcAgent>,
    pub skills: Vec<EvtcSkill>,
    pub events: Vec<EvtcEvent>,
    /// Bytes after the last whole event (event area not a multiple of 64).
    pub trailing: Vec<u8>,
}

fn trunc(what: &str) -> FormatError {
    FormatError::Truncated { what: what.to_string() }
}

fn u16le(s: &[u8]) -> u16 {
    u16::from_le_bytes(s.try_into().unwrap())
}
fn u32le(s: &[u8]) -> u32 {
    u32::from_le_bytes(s.try_into().unwrap())
}
fn u64le(s: &[u8]) -> u64 {
    u64::from_le_bytes(s.try_into().unwrap())
}

/// Parse an inflated EVTC body (starting with `"EVTC"`). Revision is not checked.
pub fn parse_evtc(raw: &[u8]) -> Result<Evtc, FormatError> {
    if raw.len() < HEADER_SIZE {
        return Err(trunc("evtc header"));
    }
    if &raw[0..4] != b"EVTC" {
        return Err(FormatError::Corrupt("evtc magic missing".into()));
    }
    let header = EvtcHeader {
        build: raw[4..12].try_into().unwrap(),
        revision: raw[12],
        boss_id: u16le(&raw[13..15]),
        tail: raw[15],
    };
    let mut pos = HEADER_SIZE;

    let table = |pos: usize, size: usize, what: &str| -> Result<(usize, usize), FormatError> {
        let cnt_end = pos.checked_add(4).filter(|&e| e <= raw.len()).ok_or_else(|| trunc(what))?;
        let count = u32le(&raw[pos..cnt_end]) as usize;
        let bytes = count.checked_mul(size).ok_or_else(|| trunc(what))?;
        let end = cnt_end.checked_add(bytes).filter(|&e| e <= raw.len()).ok_or_else(|| trunc(what))?;
        Ok((cnt_end, end))
    };

    let (start, end) = table(pos, AGENT_SIZE, "evtc agent table")?;
    let agents = raw[start..end]
        .chunks_exact(AGENT_SIZE)
        .map(|a| EvtcAgent {
            addr: u64le(&a[0..8]),
            prof: u32le(&a[8..12]),
            is_elite: u32le(&a[12..16]),
            toughness: u16le(&a[16..18]) as i16,
            concentration: u16le(&a[18..20]) as i16,
            healing: u16le(&a[20..22]) as i16,
            hitbox_width: u16le(&a[22..24]),
            condition: u16le(&a[24..26]) as i16,
            hitbox_height: u16le(&a[26..28]),
            name: a[28..92].try_into().unwrap(),
            pad: a[92..96].try_into().unwrap(),
        })
        .collect();
    pos = end;

    let (start, end) = table(pos, SKILL_SIZE, "evtc skill table")?;
    let skills = raw[start..end]
        .chunks_exact(SKILL_SIZE)
        .map(|s| EvtcSkill { id: u32le(&s[0..4]) as i32, name: s[4..68].try_into().unwrap() })
        .collect();
    pos = end;

    let rest = &raw[pos..];
    let chunks = rest.chunks_exact(EVENT_SIZE);
    let trailing = chunks.remainder().to_vec();
    let events = chunks
        .map(|e| EvtcEvent {
            time: u64le(&e[0..8]),
            src_agent: u64le(&e[8..16]),
            dst_agent: u64le(&e[16..24]),
            value: u32le(&e[24..28]) as i32,
            buff_dmg: u32le(&e[28..32]) as i32,
            overstack: u32le(&e[32..36]),
            skillid: u32le(&e[36..40]),
            src_instid: u16le(&e[40..42]),
            dst_instid: u16le(&e[42..44]),
            src_master_instid: u16le(&e[44..46]),
            dst_master_instid: u16le(&e[46..48]),
            iff: e[48],
            buff: e[49],
            result: e[50],
            is_activation: e[51],
            is_buffremove: e[52],
            is_ninety: e[53],
            is_fifty: e[54],
            is_moving: e[55],
            is_statechange: e[56],
            is_flanking: e[57],
            is_shields: e[58],
            is_offcycle: e[59],
            pad: u32le(&e[60..64]),
        })
        .collect();

    Ok(Evtc { header, agents, skills, events, trailing })
}

/// Render back to the exact EVTC bytes.
pub fn render_evtc(e: &Evtc) -> Vec<u8> {
    let mut out = Vec::with_capacity(
        HEADER_SIZE
            + 8
            + e.agents.len() * AGENT_SIZE
            + e.skills.len() * SKILL_SIZE
            + e.events.len() * EVENT_SIZE
            + e.trailing.len(),
    );
    out.extend_from_slice(b"EVTC");
    out.extend_from_slice(&e.header.build);
    out.push(e.header.revision);
    out.extend_from_slice(&e.header.boss_id.to_le_bytes());
    out.push(e.header.tail);

    out.extend_from_slice(&(e.agents.len() as u32).to_le_bytes());
    for a in &e.agents {
        out.extend_from_slice(&a.addr.to_le_bytes());
        out.extend_from_slice(&a.prof.to_le_bytes());
        out.extend_from_slice(&a.is_elite.to_le_bytes());
        out.extend_from_slice(&a.toughness.to_le_bytes());
        out.extend_from_slice(&a.concentration.to_le_bytes());
        out.extend_from_slice(&a.healing.to_le_bytes());
        out.extend_from_slice(&a.hitbox_width.to_le_bytes());
        out.extend_from_slice(&a.condition.to_le_bytes());
        out.extend_from_slice(&a.hitbox_height.to_le_bytes());
        out.extend_from_slice(&a.name);
        out.extend_from_slice(&a.pad);
    }

    out.extend_from_slice(&(e.skills.len() as u32).to_le_bytes());
    for s in &e.skills {
        out.extend_from_slice(&s.id.to_le_bytes());
        out.extend_from_slice(&s.name);
    }

    for v in &e.events {
        out.extend_from_slice(&v.time.to_le_bytes());
        out.extend_from_slice(&v.src_agent.to_le_bytes());
        out.extend_from_slice(&v.dst_agent.to_le_bytes());
        out.extend_from_slice(&v.value.to_le_bytes());
        out.extend_from_slice(&v.buff_dmg.to_le_bytes());
        out.extend_from_slice(&v.overstack.to_le_bytes());
        out.extend_from_slice(&v.skillid.to_le_bytes());
        out.extend_from_slice(&v.src_instid.to_le_bytes());
        out.extend_from_slice(&v.dst_instid.to_le_bytes());
        out.extend_from_slice(&v.src_master_instid.to_le_bytes());
        out.extend_from_slice(&v.dst_master_instid.to_le_bytes());
        out.extend_from_slice(&[
            v.iff,
            v.buff,
            v.result,
            v.is_activation,
            v.is_buffremove,
            v.is_ninety,
            v.is_fifty,
            v.is_moving,
            v.is_statechange,
            v.is_flanking,
            v.is_shields,
            v.is_offcycle,
        ]);
        out.extend_from_slice(&v.pad.to_le_bytes());
    }
    out.extend_from_slice(&e.trailing);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name64(s: &[u8]) -> [u8; 64] {
        let mut n = [0u8; 64];
        n[..s.len()].copy_from_slice(s);
        n
    }

    fn agent(k: u8) -> EvtcAgent {
        let k16 = k as i16;
        EvtcAgent {
            addr: 0x1122_3344_5566_7700 + k as u64,
            prof: 5 + k as u32,
            is_elite: 27 + k as u32,
            toughness: -1 - k16,
            concentration: 2 + k16,
            healing: -3 - k16,
            hitbox_width: 400 + k as u16,
            condition: -5 - k16,
            hitbox_height: 500 + k as u16,
            name: name64(b"Char\0:Acc.1234\0 3\0"),
            pad: [k, k + 1, k + 2, k + 3],
        }
    }

    fn event(k: u8) -> EvtcEvent {
        EvtcEvent {
            time: 1000 + k as u64,
            src_agent: 0xAAAA_0000 + k as u64,
            dst_agent: 0xBBBB_0000 + k as u64,
            value: -500 - k as i32,
            buff_dmg: 321 + k as i32,
            overstack: 654 + k as u32,
            skillid: 77 + k as u32,
            src_instid: 101 + k as u16,
            dst_instid: 102 + k as u16,
            src_master_instid: 103 + k as u16,
            dst_master_instid: 104 + k as u16,
            iff: 1 + k,
            buff: 2 + k,
            result: 3 + k,
            is_activation: 4 + k,
            is_buffremove: 5 + k,
            is_ninety: 6 + k,
            is_fifty: 7 + k,
            is_moving: 8 + k,
            is_statechange: 9 + k,
            is_flanking: 10 + k,
            is_shields: 11 + k,
            is_offcycle: 12 + k,
            pad: 0xDEAD_0000 + k as u32,
        }
    }

    fn sample() -> Evtc {
        Evtc {
            header: EvtcHeader { build: *b"20240101", revision: 1, boss_id: 0x4321, tail: 0x7f },
            agents: vec![agent(1), agent(2)],
            skills: vec![
                EvtcSkill { id: 12345, name: name64(b"Fireball") },
                EvtcSkill { id: -7, name: name64(b"Neg\0junk") },
            ],
            events: vec![event(1), event(2), event(3)],
            trailing: vec![],
        }
    }

    #[test]
    fn render_parse_identity_synthetic() {
        let e = sample();
        let bytes = render_evtc(&e);
        assert_eq!(bytes.len(), 16 + 4 + 2 * 96 + 4 + 2 * 68 + 3 * 64);
        let p = parse_evtc(&bytes).unwrap();
        assert_eq!(p, e);
        assert_eq!(render_evtc(&p), bytes);
    }

    #[test]
    fn trailing_bytes_preserved() {
        let mut bytes = render_evtc(&sample());
        bytes.extend_from_slice(&[9, 8, 7, 6, 5]);
        let p = parse_evtc(&bytes).unwrap();
        assert_eq!(p.trailing.len(), 5);
        assert_eq!(p.events.len(), 3);
        assert_eq!(render_evtc(&p), bytes);
    }

    #[test]
    fn name_bytes_preserved() {
        let mut e = sample();
        e.agents[0].name = name64(b"Char\0:Acc.1234\0 3\0\xff\xfejunk");
        let bytes = render_evtc(&e);
        let p = parse_evtc(&bytes).unwrap();
        assert_eq!(p.agents[0].name, e.agents[0].name);
        assert_eq!(render_evtc(&p), bytes);
    }

    #[test]
    fn empty_log() {
        let e = Evtc {
            header: EvtcHeader { build: *b"20240101", revision: 1, boss_id: 0, tail: 0 },
            agents: vec![],
            skills: vec![],
            events: vec![],
            trailing: vec![],
        };
        let bytes = render_evtc(&e);
        assert_eq!(bytes.len(), 24);
        assert_eq!(parse_evtc(&bytes).unwrap(), e);
    }

    #[test]
    fn truncated_agent_table_errors() {
        let mut bytes = render_evtc(&sample());
        bytes.truncate(16 + 4 + 96 + 10);
        assert!(parse_evtc(&bytes).is_err());
        let mut huge = b"EVTC20240101\x01\0\0\0".to_vec();
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_evtc(&huge).is_err());
        assert!(parse_evtc(b"EVT").is_err());
    }
}
