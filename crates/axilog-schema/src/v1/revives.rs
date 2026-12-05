//! The top-level `revives` list: every hand resurrect channel (skill 1066)
//! with its reviver, target and outcome. Built from the cast and life-state
//! rows every log has (see [`axilog_core::analysis::revives`]), so `.zevtc`
//! and `.axlog` inputs give the same list. Omitted when there is none.
//!
//! Times are EVTC absolute ms, the same base as `entities[].commander.segments`;
//! subtract `encounter.log_start_ms` for encounter-relative values.

use crate::v1::entities::EntityOut;
use axilog_core::analysis::revives::Revive;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct ReviveOut {
    /// Entity id (index into `entities[]`) of the player channelling.
    pub reviver: u32,
    /// Entity id of the player being revived, or `null` when the cast's
    /// target is no entity.
    pub target: Option<u32>,
    pub start_ms: u64,
    pub end_ms: u64,
    /// `completed`, `target_died`, `interrupted`, `cancelled` or `open`.
    pub outcome: &'static str,
}

/// Maps each channel's agent keys onto entity ids. A channel whose reviver is
/// no entity is dropped. `None` when nothing is left, so the key is omitted.
pub fn build_revives(revives: &[Revive], entities: &[EntityOut]) -> Option<Vec<ReviveOut>> {
    // An entity's `agent_addr` is the key the core pass folds every addr onto
    // (`Player::agent_addr`, `Enemy::id`). First entity wins, which puts players
    // (sorted first) ahead of an enemy in the unlikely case of a shared value.
    let mut by_key: BTreeMap<u64, u32> = BTreeMap::new();
    for e in entities {
        by_key.entry(e.agent_addr).or_insert(e.id);
    }
    let out: Vec<ReviveOut> = revives
        .iter()
        .filter_map(|r| {
            Some(ReviveOut {
                reviver: *by_key.get(&r.reviver)?,
                target: r.target.and_then(|t| by_key.get(&t).copied()),
                start_ms: r.start_ms,
                end_ms: r.end_ms,
                outcome: r.outcome.as_str(),
            })
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v1::entities::Role;
    use axilog_core::analysis::revives::Outcome;

    fn entity(id: u32, role: Role, agent_addr: u64) -> EntityOut {
        EntityOut { team_id: None,
            id, role, account: None, character: None, name: None, profession: None, elite_spec: None,
            team: "red".into(), subgroup: None, commander: None, guild_id: None, marker: None,
            agent_addr, instid: None, combat_participant: true,
        }
    }

    fn rv(reviver: u64, target: Option<u64>, outcome: Outcome) -> Revive {
        Revive { reviver, target, start_ms: 10, end_ms: 20, outcome }
    }

    #[test]
    fn agent_keys_become_entity_ids() {
        let ents = vec![entity(0, Role::Squad, 500), entity(1, Role::Squad, 300), entity(2, Role::FriendlyPlayer, 700)];
        let out = build_revives(
            &[rv(300, Some(500), Outcome::Completed), rv(700, None, Outcome::Open), rv(500, Some(999), Outcome::Cancelled)],
            &ents,
        )
        .unwrap();
        assert_eq!(
            out,
            vec![
                ReviveOut { reviver: 1, target: Some(0), start_ms: 10, end_ms: 20, outcome: "completed" },
                ReviveOut { reviver: 2, target: None, start_ms: 10, end_ms: 20, outcome: "open" },
                ReviveOut { reviver: 0, target: None, start_ms: 10, end_ms: 20, outcome: "cancelled" },
            ]
        );
        let v = serde_json::to_value(&out[1]).unwrap();
        assert!(v["target"].is_null(), "an unknown target is null, not omitted");
    }

    #[test]
    fn no_channels_is_none() {
        assert_eq!(build_revives(&[], &[entity(0, Role::Squad, 1)]), None);
    }

    #[test]
    fn a_reviver_that_is_no_entity_is_dropped() {
        assert_eq!(build_revives(&[rv(42, Some(1), Outcome::Completed)], &[entity(0, Role::Squad, 1)]), None);
    }
}
