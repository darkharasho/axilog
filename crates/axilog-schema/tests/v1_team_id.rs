//! `entities[].team_id` (1.26.0): the raw arcdps WvW team id behind each
//! entity's `team` colour, so a team the colour table cannot place stays
//! distinct from another such team and from no team at all.
mod common;

use axilog_schema::v1::entities::Role;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn players_carry_the_team_id_behind_their_colour() {
    let (_, _, _, v1) = common::fixture_report();
    let players: Vec<_> = v1
        .entities
        .iter()
        .filter(|e| matches!(e.role, Role::Squad | Role::FriendlyPlayer | Role::EnemyPlayer))
        .collect();
    assert!(!players.is_empty());

    // Every player with a placed colour has an id, and team 0 never appears.
    for e in &players {
        if e.team != "unknown" {
            assert!(e.team_id.is_some(), "entity {} has colour {} but no team_id", e.id, e.team);
        }
        assert_ne!(e.team_id, Some(0), "team 0 is 'no team' and must be absent");
    }

    // One colour, one id: the id is the colour's source, not a second opinion.
    let mut ids_by_colour: BTreeMap<&str, BTreeSet<u32>> = BTreeMap::new();
    for e in players.iter().filter(|e| e.team != "unknown") {
        ids_by_colour.entry(e.team.as_str()).or_default().insert(e.team_id.unwrap());
    }
    assert!(ids_by_colour.len() >= 2, "the fixture has the squad's team and at least one enemy team");
    for (colour, ids) in &ids_by_colour {
        assert_eq!(ids.len(), 1, "colour {colour} maps to several team ids: {ids:?}");
    }

    // The squad shares the recorder's team.
    let squad_ids: BTreeSet<_> = players.iter().filter(|e| matches!(e.role, Role::Squad)).filter_map(|e| e.team_id).collect();
    assert_eq!(squad_ids.len(), 1, "squad members split across team ids: {squad_ids:?}");
}

#[test]
fn team_id_serializes_only_when_present() {
    let (_, _, _, v1) = common::fixture_report();
    let json = serde_json::to_value(&v1).unwrap();
    for e in json["entities"].as_array().unwrap() {
        match e.get("team_id") {
            Some(id) => assert!(id.as_u64().unwrap() > 0),
            None => {}
        }
    }
}
