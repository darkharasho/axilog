//! Hand revives: each resurrect channel (skill 1066) paired with its target
//! and outcome, from the cast rows every `.zevtc` and `.axlog` already has.
//!
//! # Rows read
//!
//! - **Start**: a cast-start row of skill 1066 (see
//!   [`crate::analysis::rotation::cast_boundary`] for the two eras). `src` is
//!   the reviver, `dst` the downed ally being revived.
//! - **End**: the same agent's next cast-end row of skill 1066. arcdps keeps
//!   one open cast per agent and an end row carries the open cast's skill id,
//!   so the pairing is per agent and per skill, like the rotation pass. On a
//!   post-era `ANIMATION_STOP` row, `result` is arcdps's end site
//!   (`n_animationstop`: 8 interrupt, 9 death, 10 downed). Pre-era end rows
//!   have no site.
//! - **Life state**: the target's `CHANGE_UP` (stand-up) and `CHANGE_DEAD`
//!   rows, folded across every addr of that agent (a relog keeps its history).
//!
//! # Outcome, first match wins
//!
//! 1. `open`: the channel has no end row; it ends at the log's last event.
//! 2. `completed`: the target stood up within `[start, end + 250 ms]`.
//! 3. `target_died`: the target died within `[start, end + 250 ms]`.
//! 4. `interrupted`: end site 8, 9 or 10 (interrupt, reviver dead, reviver
//!    downed).
//! 5. `cancelled`: anything else.
//!
//! A second 1066 start by the same agent while a channel is still open closes
//! that channel at the new start's time, with no end site.
//!
//! Times are EVTC absolute ms (not `t0`-relative).

use std::collections::BTreeMap;

use crate::analysis::rotation::{cast_boundary, CastBoundary};
use crate::analysis::support::RESURRECT_SKILL_ID;
use crate::evtc::{sc, RawLog};
use crate::model::Encounter;

/// How long after a channel's end a stand-up or death still counts for it.
pub const SLACK_MS: u64 = 250;

/// arcdps `n_animationstop` end sites that mean the reviver was stopped.
const SITE_INTERRUPT: u8 = 8;
const SITE_DEATH: u8 = 9;
const SITE_DOWNED: u8 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    TargetDied,
    Interrupted,
    Cancelled,
    Open,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Completed => "completed",
            Outcome::TargetDied => "target_died",
            Outcome::Interrupted => "interrupted",
            Outcome::Cancelled => "cancelled",
            Outcome::Open => "open",
        }
    }
}

/// One resurrect channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revive {
    /// The reviver's agent key: `Player::agent_addr` or `Enemy::id` when the
    /// caster is in the encounter, else the raw `src_agent`.
    pub reviver: u64,
    /// The target's agent key, on the same terms; `None` when the start row's
    /// `dst` is no agent of the encounter.
    pub target: Option<u64>,
    pub start_ms: u64,
    pub end_ms: u64,
    pub outcome: Outcome,
}

/// Every resurrect channel in `raw`, ordered by start time, then reviver.
pub fn build(raw: &RawLog, enc: &Encounter) -> Vec<Revive> {
    let post_era = raw.header.is_post_buff_rework();
    let is_start = |e: &crate::evtc::RawEvent| {
        e.skillid == RESURRECT_SKILL_ID && cast_boundary(e, post_era) == Some(CastBoundary::Start)
    };
    if !raw.events.iter().any(is_start) {
        return Vec::new();
    }

    // Every addr of an encounter agent, folded onto the key its entity is
    // built from.
    let mut key: BTreeMap<u64, u64> = BTreeMap::new();
    for e in &enc.enemies {
        key.insert(e.id, e.id);
        for &a in &e.agent_addrs {
            key.insert(a, e.id);
        }
    }
    for p in &enc.players {
        key.insert(p.agent_addr, p.agent_addr);
        for &a in &p.agent_addrs {
            key.insert(a, p.agent_addr);
        }
    }
    let log_end = raw.events.last().map_or(0, |e| e.time);

    // Stand-up and death times per agent key.
    let mut ups: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut deaths: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    // Open channel per raw caster addr, as an index into `out`.
    let mut open: BTreeMap<u64, usize> = BTreeMap::new();
    // (channel, end site, closed). The outcome is decided after the scan.
    let mut out: Vec<(Revive, Option<u8>, bool)> = Vec::new();

    for e in &raw.events {
        match e.is_statechange {
            sc::CHANGE_UP => {
                ups.entry(*key.get(&e.src_agent).unwrap_or(&e.src_agent)).or_default().push(e.time);
                continue;
            }
            sc::CHANGE_DEAD => {
                deaths.entry(*key.get(&e.src_agent).unwrap_or(&e.src_agent)).or_default().push(e.time);
                continue;
            }
            _ => {}
        }
        if e.skillid != RESURRECT_SKILL_ID {
            continue;
        }
        match cast_boundary(e, post_era) {
            Some(CastBoundary::Start) => {
                if let Some(i) = open.remove(&e.src_agent) {
                    out[i].0.end_ms = e.time;
                    out[i].2 = true;
                }
                open.insert(e.src_agent, out.len());
                out.push((
                    Revive {
                        reviver: *key.get(&e.src_agent).unwrap_or(&e.src_agent),
                        target: key.get(&e.dst_agent).copied(),
                        start_ms: e.time,
                        end_ms: log_end,
                        outcome: Outcome::Open,
                    },
                    None,
                    false,
                ));
            }
            Some(CastBoundary::End) => {
                if let Some(i) = open.remove(&e.src_agent) {
                    out[i].0.end_ms = e.time;
                    out[i].1 = post_era.then_some(e.result);
                    out[i].2 = true;
                }
            }
            None => {}
        }
    }

    let within = |times: Option<&Vec<u64>>, s: u64, end: u64| {
        times.is_some_and(|ts| ts.iter().any(|&t| t >= s && t <= end + SLACK_MS))
    };
    let mut revives: Vec<Revive> = out
        .into_iter()
        .map(|(mut r, site, ended)| {
            r.outcome = if !ended {
                Outcome::Open
            } else if r.target.is_some_and(|t| within(ups.get(&t), r.start_ms, r.end_ms)) {
                Outcome::Completed
            } else if r.target.is_some_and(|t| within(deaths.get(&t), r.start_ms, r.end_ms)) {
                Outcome::TargetDied
            } else if matches!(site, Some(SITE_INTERRUPT | SITE_DEATH | SITE_DOWNED)) {
                Outcome::Interrupted
            } else {
                Outcome::Cancelled
            };
            r
        })
        .collect();
    revives.sort_by_key(|r| (r.start_ms, r.reviver));
    revives
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evtc::{RawEvent, RawHeader};
    use crate::model::Player;

    const POST: &str = "20261115";
    const PRE: &str = "20250101";
    const A: u64 = 100;
    const B: u64 = 200;
    const R1: u64 = 300;
    const R2: u64 = 400;

    fn ev() -> RawEvent {
        RawEvent {
            time: 0, src_agent: 0, dst_agent: 0, value: 0, buff_dmg: 0, overstack: 0,
            skillid: 0, src_instid: 0, dst_instid: 0, src_master_instid: 0,
            dst_master_instid: 0, iff: 0, buff: 0, result: 0, is_activation: 0,
            is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: 0, is_flanking: 0,
            is_shields: 0, is_offcycle: 0, pad: 0,
        }
    }

    /// Post-era cast start: `src` channels on `dst`.
    fn start(time: u64, src: u64, dst: u64) -> RawEvent {
        RawEvent { time, src_agent: src, dst_agent: dst, skillid: RESURRECT_SKILL_ID, is_statechange: sc::ANIMATION_START, result: 1, ..ev() }
    }

    /// Post-era cast end with end site `site`.
    fn stop(time: u64, src: u64, site: u8, dur: i32) -> RawEvent {
        RawEvent { time, src_agent: src, skillid: RESURRECT_SKILL_ID, is_statechange: sc::ANIMATION_STOP, is_activation: 4, value: dur, result: site, ..ev() }
    }

    fn state(time: u64, src: u64, change: u8) -> RawEvent {
        RawEvent { time, src_agent: src, is_statechange: change, ..ev() }
    }

    fn raw(build: &str, mut events: Vec<RawEvent>) -> RawLog {
        events.sort_by_key(|e| e.time);
        RawLog {
            header: RawHeader { build: build.into(), revision: 1, boss_id: 1 },
            agents: vec![], skills: vec![], events, guid_map: vec![],
        }
    }

    fn player(addr: u64) -> Player {
        Player { team_id: None,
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
            commander_tag: None, guild_id: None,
            agent_addrs: vec![addr],
        }
    }

    fn enc() -> Encounter {
        Encounter {
            kind: "wvw".into(), pve: None, map: "".into(), duration_ms: 0, build: "".into(), revision: 1,
            recorded_by: None, teams: vec![],
            players: vec![player(A), player(B), player(R1), player(R2)],
            enemies: vec![], markers: vec![], ground_markers: vec![],
            tick_rate: None, objectives: Vec::new(), started_at_unix: None, log_start_ms: 0, map_id: None,
        }
    }

    fn rv(reviver: u64, target: Option<u64>, start_ms: u64, end_ms: u64, outcome: Outcome) -> Revive {
        Revive { reviver, target, start_ms, end_ms, outcome }
    }

    #[test]
    fn a_completed_revive() {
        let r = raw(POST, vec![
            state(1_000, A, sc::CHANGE_DOWN),
            start(2_000, R1, A),
            stop(5_000, R1, 6, 3_000),
            state(5_100, A, sc::CHANGE_UP),
            state(9_000, A, sc::CHANGE_DOWN),
        ]);
        assert_eq!(build(&r, &enc()), vec![rv(R1, Some(A), 2_000, 5_000, Outcome::Completed)]);
    }

    #[test]
    fn two_revivers_on_one_target_both_complete() {
        let r = raw(POST, vec![
            state(1_000, A, sc::CHANGE_DOWN),
            start(2_000, R1, A),
            start(3_000, R2, A),
            stop(5_000, R1, 6, 3_000),
            stop(5_000, R2, 6, 2_000),
            state(5_000, A, sc::CHANGE_UP),
            state(9_000, A, sc::CHANGE_DOWN),
        ]);
        assert_eq!(
            build(&r, &enc()),
            vec![
                rv(R1, Some(A), 2_000, 5_000, Outcome::Completed),
                rv(R2, Some(A), 3_000, 5_000, Outcome::Completed),
            ]
        );
    }

    /// A channel on A while B stands up is not a revive of B, and A did not
    /// stand up, so it is not completed either.
    #[test]
    fn a_channel_on_one_player_is_not_credited_with_another_standing_up() {
        let r = raw(POST, vec![
            state(1_000, A, sc::CHANGE_DOWN),
            state(1_000, B, sc::CHANGE_DOWN),
            start(2_000, R1, A),
            stop(5_000, R1, 6, 3_000),
            state(5_000, B, sc::CHANGE_UP),
            state(9_000, A, sc::CHANGE_DEAD),
        ]);
        assert_eq!(build(&r, &enc()), vec![rv(R1, Some(A), 2_000, 5_000, Outcome::Cancelled)]);
    }

    #[test]
    fn target_dies_mid_channel() {
        let r = raw(POST, vec![
            state(1_000, A, sc::CHANGE_DOWN),
            start(2_000, R1, A),
            state(3_000, A, sc::CHANGE_DEAD),
            stop(3_100, R1, 6, 1_100),
            state(20_000, A, sc::CHANGE_UP),
        ]);
        assert_eq!(build(&r, &enc()), vec![rv(R1, Some(A), 2_000, 3_100, Outcome::TargetDied)]);
    }

    #[test]
    fn reviver_interrupted_downed_or_killed() {
        for site in [SITE_INTERRUPT, SITE_DEATH, SITE_DOWNED] {
            let r = raw(POST, vec![
                state(1_000, A, sc::CHANGE_DOWN),
                start(2_000, R1, A),
                stop(2_500, R1, site, 500),
                state(9_000, A, sc::CHANGE_UP),
            ]);
            assert_eq!(build(&r, &enc()), vec![rv(R1, Some(A), 2_000, 2_500, Outcome::Interrupted)], "site {site}");
        }
    }

    #[test]
    fn a_channel_with_no_end_is_open_to_the_last_event() {
        let r = raw(POST, vec![
            state(1_000, A, sc::CHANGE_DOWN),
            start(2_000, R1, A),
            state(7_000, B, sc::CHANGE_DOWN),
        ]);
        assert_eq!(build(&r, &enc()), vec![rv(R1, Some(A), 2_000, 7_000, Outcome::Open)]);
    }

    #[test]
    fn no_resurrect_casts_means_no_revives() {
        let r = raw(POST, vec![
            state(1_000, A, sc::CHANGE_DOWN),
            RawEvent { time: 2_000, src_agent: R1, dst_agent: A, skillid: 5, is_statechange: sc::ANIMATION_START, ..ev() },
            RawEvent { time: 3_000, src_agent: R1, skillid: 5, is_statechange: sc::ANIMATION_STOP, result: 8, ..ev() },
            state(3_000, A, sc::CHANGE_UP),
        ]);
        assert!(build(&r, &enc()).is_empty());
    }

    #[test]
    fn a_stand_up_within_the_slack_after_the_end_still_completes() {
        let r = raw(POST, vec![
            start(2_000, R1, A),
            stop(5_000, R1, 6, 3_000),
            state(5_000 + SLACK_MS, A, sc::CHANGE_UP),
            start(10_000, R2, A),
            stop(11_000, R2, 6, 1_000),
            state(11_000 + SLACK_MS + 1, A, sc::CHANGE_UP),
        ]);
        let out = build(&r, &enc());
        assert_eq!(out[0].outcome, Outcome::Completed);
        assert_eq!(out[1].outcome, Outcome::Cancelled);
    }

    #[test]
    fn an_unknown_target_is_none_and_a_relog_addr_folds_onto_its_player() {
        let mut e = enc();
        e.players[0].agent_addrs = vec![A, 101];
        let r = raw(POST, vec![
            start(2_000, R1, 101),
            stop(4_000, R1, 6, 2_000),
            state(4_000, 101, sc::CHANGE_UP),
            start(6_000, R2, 999),
            stop(7_000, R2, 6, 1_000),
        ]);
        assert_eq!(
            build(&r, &e),
            vec![
                rv(R1, Some(A), 2_000, 4_000, Outcome::Completed),
                rv(R2, None, 6_000, 7_000, Outcome::Cancelled),
            ]
        );
    }

    #[test]
    fn a_second_start_closes_the_open_channel() {
        let r = raw(POST, vec![
            start(2_000, R1, A),
            start(3_000, R1, B),
            stop(4_000, R1, 6, 1_000),
            state(4_000, B, sc::CHANGE_UP),
        ]);
        assert_eq!(
            build(&r, &enc()),
            vec![
                rv(R1, Some(A), 2_000, 3_000, Outcome::Cancelled),
                rv(R1, Some(B), 3_000, 4_000, Outcome::Completed),
            ]
        );
    }

    /// Pre-era rows: an ordinary combat row with `is_activation` 1 starts,
    /// 3..=6 ends. There is no end site, so a stopped channel is `cancelled`.
    #[test]
    fn pre_era_rows_pair_the_same_way() {
        let r = raw(PRE, vec![
            RawEvent { time: 2_000, src_agent: R1, dst_agent: A, skillid: RESURRECT_SKILL_ID, is_activation: 1, ..ev() },
            RawEvent { time: 5_000, src_agent: R1, skillid: RESURRECT_SKILL_ID, is_activation: 5, result: 8, ..ev() },
            state(5_000, A, sc::CHANGE_UP),
            RawEvent { time: 6_000, src_agent: R2, dst_agent: B, skillid: RESURRECT_SKILL_ID, is_activation: 2, ..ev() },
            RawEvent { time: 6_500, src_agent: R2, skillid: RESURRECT_SKILL_ID, is_activation: 4, result: 8, ..ev() },
        ]);
        assert_eq!(
            build(&r, &enc()),
            vec![
                rv(R1, Some(A), 2_000, 5_000, Outcome::Completed),
                rv(R2, Some(B), 6_000, 6_500, Outcome::Cancelled),
            ]
        );
    }
}
