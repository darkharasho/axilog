//! The top-level `pov_targets` list: the recorder's target over the fight, read from an
//! `.axlog`'s `TRGT` section. Present only when the input has a readable `TRGT`.
//!
//! Times are EVTC absolute ms, the same base as `entities[].commander.segments`; subtract
//! `encounter.log_start_ms` for encounter-relative values. A target still held at the end of
//! the log ends at the log's last event time.

use crate::v1::entities::EntityOut;
use axilog_core::evtc::TargetRow;
use axilog_core::model::Encounter;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct PovTargetOut {
    /// Entity id (index into `entities[]`) of the target, or `null` when its address is no
    /// entity.
    pub entity: Option<u32>,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Every agent address of the encounter's entities, mapped onto the entity's id: an entity's
/// own key and every raw address folded onto it (a relogged player's lives resolve to one
/// entity). First entity wins on a shared key, which puts players ahead of enemies.
pub fn entity_by_addr(enc: &Encounter, entities: &[EntityOut]) -> BTreeMap<u64, u32> {
    let mut by_key: BTreeMap<u64, u32> = BTreeMap::new();
    for e in entities {
        by_key.entry(e.agent_addr).or_insert(e.id);
    }
    let mut out: BTreeMap<u64, u32> = by_key.clone();
    let folded = enc
        .players
        .iter()
        .flat_map(|p| p.agent_addrs.iter().map(move |&a| (a, p.agent_addr)))
        .chain(enc.enemies.iter().flat_map(|e| e.agent_addrs.iter().map(move |&a| (a, e.id))));
    for (addr, key) in folded {
        if let Some(&id) = by_key.get(&key) {
            out.entry(addr).or_insert(id);
        }
    }
    out
}

/// What a row targets: an entity, or an address that is no entity.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Entity(u32),
    Addr(u64),
}

/// One interval per held target. A row naming the target already held (the same entity, or
/// the same unknown address) continues it; a 0 row closes it. Rows are taken in time order and
/// clamped to `log_end_ms`, and intervals that end up empty are dropped.
pub fn build_pov_targets(rows: &[TargetRow], by_addr: &BTreeMap<u64, u32>, log_end_ms: u64) -> Vec<PovTargetOut> {
    let mut rows = rows.to_vec();
    rows.sort_by_key(|r| r.time);
    let mut out = Vec::new();
    let mut open: Option<(Target, u64)> = None;
    let close = |open: Option<(Target, u64)>, end: u64, out: &mut Vec<PovTargetOut>| {
        if let Some((tgt, start)) = open {
            if end > start {
                let entity = match tgt {
                    Target::Entity(id) => Some(id),
                    Target::Addr(_) => None,
                };
                out.push(PovTargetOut { entity, start_ms: start, end_ms: end });
            }
        }
    };
    for r in rows {
        let time = r.time.min(log_end_ms);
        let next = (r.agent != 0).then(|| by_addr.get(&r.agent).map_or(Target::Addr(r.agent), |&id| Target::Entity(id)));
        if open.map(|(t, _)| t) == next {
            continue;
        }
        close(open.take(), time, &mut out);
        open = next.map(|t| (t, time));
    }
    close(open, log_end_ms, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(time: u64, agent: u64) -> TargetRow {
        TargetRow { time, agent }
    }

    #[test]
    fn two_addresses_of_one_entity_make_one_interval() {
        let by_addr = BTreeMap::from([(10, 0), (11, 0), (20, 1)]);
        let out = build_pov_targets(&[row(0, 10), row(5, 11), row(8, 20), row(9, 0)], &by_addr, 100);
        assert_eq!(
            out,
            vec![
                PovTargetOut { entity: Some(0), start_ms: 0, end_ms: 8 },
                PovTargetOut { entity: Some(1), start_ms: 8, end_ms: 9 },
            ]
        );
    }

    #[test]
    fn unknown_addresses_are_told_apart() {
        let out = build_pov_targets(&[row(0, 7), row(5, 8), row(6, 8)], &BTreeMap::new(), 10);
        assert_eq!(
            out,
            vec![
                PovTargetOut { entity: None, start_ms: 0, end_ms: 5 },
                PovTargetOut { entity: None, start_ms: 5, end_ms: 10 },
            ]
        );
    }

    #[test]
    fn rows_are_taken_in_time_order() {
        let by_addr = BTreeMap::from([(10, 0), (20, 1)]);
        let out = build_pov_targets(&[row(5, 20), row(0, 10)], &by_addr, 10);
        assert_eq!(
            out,
            vec![
                PovTargetOut { entity: Some(0), start_ms: 0, end_ms: 5 },
                PovTargetOut { entity: Some(1), start_ms: 5, end_ms: 10 },
            ]
        );
    }

    #[test]
    fn relogged_addresses_fold_onto_one_entity() {
        use crate::v1::entities::Role;
        use axilog_core::model::Player;
        let player = |addr: u64, addrs: Vec<u64>| Player { team_id: None,
            agent_addr: addr,
            account: format!(":P{addr}.1"),
            character: format!("C{addr}"),
            profession: "Guardian".into(),
            elite_spec: "".into(),
            team: "red".into(),
            subgroup: 1,
            in_squad: true,
            commander: false,
            marker: None,
            commander_tag: None,
            guild_id: None,
            agent_addrs: addrs,
        };
        let enc = Encounter {
            kind: "wvw".into(), pve: None, map: "".into(), duration_ms: 0, build: "".into(), revision: 1,
            recorded_by: None, teams: vec![],
            players: vec![player(10, vec![10, 11, 12]), player(20, vec![20])],
            enemies: vec![], markers: vec![], ground_markers: vec![],
            tick_rate: None, objectives: Vec::new(), started_at_unix: None, log_start_ms: 0, map_id: None,
        };
        let entity = |id: u32, agent_addr: u64| EntityOut { team_id: None,
            id, role: Role::Squad, account: None, character: None, name: None, profession: None, elite_spec: None,
            team: "red".into(), subgroup: None, commander: None, guild_id: None, marker: None,
            agent_addr, instid: None, combat_participant: true,
        };
        let by_addr = entity_by_addr(&enc, &[entity(0, 20), entity(1, 10)]);
        assert_eq!(by_addr, BTreeMap::from([(10, 1), (11, 1), (12, 1), (20, 0)]));
    }
}
