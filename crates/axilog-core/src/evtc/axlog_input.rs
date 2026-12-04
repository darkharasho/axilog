//! Maps a decoded `.axlog` straight to the `Raw*` types (no EVTC bytes rendered). Events go
//! from the `EVNT` columns to `RawEvent` in one pass, with no `Vec<EvtcEvent>` in between.

use super::header::build_string;
use super::skill::skill_name_string;
use super::{RawAgent, RawEvent, RawHeader, RawSkill};
use axlog_format::AxlogTables;

pub(crate) type RawTables = (RawHeader, Vec<RawAgent>, Vec<RawSkill>, Vec<RawEvent>);

pub(crate) fn raw_from_axlog(t: &AxlogTables) -> RawTables {
    let header = RawHeader {
        build: build_string(&t.header.build),
        revision: t.header.revision,
        boss_id: t.header.boss_id,
    };
    let agents = t
        .agents
        .iter()
        .map(|a| RawAgent {
            addr: a.addr,
            prof: a.prof,
            is_elite: a.is_elite,
            toughness: a.toughness,
            concentration: a.concentration,
            healing: a.healing,
            hitbox_width: a.hitbox_width,
            condition: a.condition,
            hitbox_height: a.hitbox_height,
            name_raw: a.name.to_vec(),
        })
        .collect();
    let skills = t
        .skills
        .iter()
        .map(|s| RawSkill { id: s.id as u32, name: skill_name_string(&s.name) })
        .collect();
    let events = t.events.map(|v| RawEvent {
        time: v.time,
        src_agent: v.src_agent,
        dst_agent: v.dst_agent,
        value: v.value,
        buff_dmg: v.buff_dmg,
        overstack: v.overstack,
        skillid: v.skillid,
        src_instid: v.src_instid,
        dst_instid: v.dst_instid,
        src_master_instid: v.src_master_instid,
        dst_master_instid: v.dst_master_instid,
        iff: v.iff,
        buff: v.buff,
        result: v.result,
        is_activation: v.is_activation,
        is_buffremove: v.is_buffremove,
        is_ninety: v.is_ninety,
        is_fifty: v.is_fifty,
        is_moving: v.is_moving,
        is_statechange: v.is_statechange,
        is_flanking: v.is_flanking,
        is_shields: v.is_shields,
        is_offcycle: v.is_offcycle,
        pad: v.pad,
    });
    (header, agents, skills, events)
}
