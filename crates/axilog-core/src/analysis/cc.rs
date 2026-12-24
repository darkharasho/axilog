use crate::analysis::damage::InstidRegistry;
use crate::analysis::{PlayerMetrics, Timeline};
use crate::evtc::RawLog;
use crate::model::Encounter;
use std::collections::{BTreeMap, BTreeSet};

pub fn timeline(
    enc: &Encounter,
    raw: &RawLog,
    squad: &BTreeSet<u64>,
    enemies: &BTreeSet<u64>,
) -> Timeline {
    timeline_with_registry(enc, raw, &InstidRegistry::build(raw), squad, enemies)
}

/// [`timeline`] against a caller-supplied, already-built [`InstidRegistry`]
/// (MPERF Task 2) -- see
/// [`crate::analysis::damage::accumulate_pet_credit_with_registry`]'s doc
/// comment for why the registry is threaded rather than rebuilt per
/// consumer. The `raw`-only wrapper above stays for standalone/test callers.
pub fn timeline_with_registry(
    enc: &Encounter,
    raw: &RawLog,
    registry: &InstidRegistry,
    squad: &BTreeSet<u64>,
    enemies: &BTreeSet<u64>,
) -> Timeline {
    let res = 1000u64;
    let buckets = ((enc.duration_ms / res) + 1) as usize;
    let mut squad_damage = vec![0u64; buckets];
    let mut cc_applied = vec![0u32; buckets];
    let mut downs = vec![0u32; buckets];
    let mut strips = vec![0u32; buckets];
    let t0 = raw.log_start_ms();
    // M4 Task 2: era-gate `is_cc` (see its doc comment) -- post-rework logs
    // route genuine CC through `buff == 1` rows too, via the shared
    // `DamageResult` enum.
    let post_era = raw.header.is_post_buff_rework();

    // WvW: fold friendly pet/minion damage into the same per-second buckets
    // as direct squad damage, matching how `analysis::analyze` credits it
    // to owning players — otherwise sum(squad_damage) undercounts
    // sum(player.damage_total) by the pet-credit share (Finding #4).
    let (agent_team, recorded_by) = crate::wvw::resolve_teams(raw);
    let friendly_team = recorded_by.and_then(|addr| agent_team.get(&addr).copied());
    for (time, _owner, _dst, dmg) in crate::analysis::damage::pet_credit_events_with_registry(
        raw,
        registry,
        squad,
        friendly_team,
        &agent_team,
    ) {
        let rel = time.saturating_sub(t0);
        let b = (rel / res) as usize;
        if b < buckets {
            squad_damage[b] += dmg;
        }
    }

    for e in &raw.events {
        let rel = e.time.saturating_sub(t0);
        let b = (rel / res) as usize;
        if b >= buckets {
            continue;
        }
        if e.is_statechange == 0
            && e.is_activation == 0
            && e.is_buffremove == 0
            // Crowd-control application events reuse value/buff_dmg to
            // carry CC duration ms, not damage — exclude them so the
            // timeline matches `damage::accumulate`'s predicate exactly
            // (Finding #4). Unlike `is_cc` below, this exclusion is NOT
            // conditioned on `buff` at all -- it already drops every
            // `result == CROWD_CONTROL` row regardless of the buff flag
            // (M4 Task 2, verified against GW2EI's `AddDirectDamageEvent`/
            // `AddBuffDamageDamageEvent`: both branches route
            // `DamageResult.CrowdControl` to a `CrowdControlEvent`, never a
            // `HealthDamageEvent`, on EVERY era -- pre-rework, a buff==1 row
            // with raw result byte 12 decodes as the OLD `ConditionResult`
            // enum instead, which has no value 12 at all and maps to
            // `Unknown` -- i.e. "not health damage" either, so this
            // unconditional exclusion was already correct pre-era too, just
            // for a different underlying reason). So this predicate needs
            // NO era dispatch, unlike `is_cc`/`pet_credit_cc_events` below.
            && crate::analysis::damage::is_health_damage_result(e.result)
            && squad.contains(&e.src_agent)
            && enemies.contains(&e.dst_agent)
        {
            let d = if e.buff == 1 {
                e.buff_dmg.max(0) as u64
            } else {
                e.value.max(0) as u64
            };
            squad_damage[b] += d;
        }
        if e.is_statechange == 0
            && e.result == crate::evtc::result::DOWNED
            && enemies.contains(&e.dst_agent)
        {
            downs[b] += 1;
        }
        if is_cc(e, post_era) && squad.contains(&e.src_agent) && enemies.contains(&e.dst_agent) {
            cc_applied[b] += 1;
        }
    }
    // Squad boon strips, from the same primitive `support::strips` folds, so
    // this lane and `entity_series`'s per-player lane count identically.
    // Filtered to squad removers (mirroring `fold_outgoing_boon_strips`'s
    // `idx.get(&rep_addr)` squad-membership check) -- otherwise this sums
    // EVERY remover the primitive returns, including enemy-on-enemy
    // removals and unknown/unrostered removers, and would only happen to
    // equal the squad total on fixtures that never exercise that case.
    //
    // EMPTY on purpose, unlike `entity_series::build`'s real `addr_to_rep`:
    // `outgoing_boon_strips` keys its output map on `rep(credited remover)`, and
    // with an empty map `rep` is the identity, so the key is the RAW
    // `dst_agent` address. The `squad.contains(&remover)` filter below is
    // therefore checking raw-address membership, which is correct today
    // only because `squad` here is built as the address UNION (every
    // `agent_addrs` entry across all players, same as `entity_series`'s
    // `squad`), not the set of representative addresses. If this filter
    // ever moved to rep addresses (e.g. to fold a relogged account's raw
    // addrs together before the membership check), passing an empty map
    // here would silently break: a raw addr that is a relog alt would no
    // longer resolve to its rep before the `contains` check, and the squad
    // lane would undercount relative to `entity_series`'s per-player lanes
    // and to the `support`/`defenses` scalars they all claim to agree with.
    let addr_to_rep: BTreeMap<u64, u64> = BTreeMap::new();
    for (remover, events) in
        crate::analysis::support::outgoing_boon_strips(raw, enemies, &addr_to_rep, registry)
    {
        if !squad.contains(&remover) {
            continue;
        }
        for &(time, _skillid, _ms) in &events {
            let b = (time.saturating_sub(t0) / res) as usize;
            if b < buckets {
                strips[b] += 1;
            }
        }
    }

    Timeline { resolution_ms: res, squad_damage, cc_applied, downs, strips }
}

/// CC application predicate (Task 3, M2; era-gated M4 Task 2): a
/// non-statechange combat event whose `result` is `CROWD_CONTROL` —
/// `value` carries the CC duration in ms (see `result::CROWD_CONTROL`
/// docs, and `CrowdControlEvent.cs`: `Duration = evtcItem.Value`,
/// unaffected by the buff flag or era). Replaces the earlier
/// overstack-based heuristic (Task 11).
///
/// **Pre-era (`post_era == false`), the `buff == 0` check matters**: on
/// pre-`ResultEnumRework` arcdps builds (< 20260501), `CombatItem.
/// IsBuffDamageEvent`'s dispatch (`GW2EIEvtcParser/CombatItem.cs`) routes
/// `buff == 1` rows through `CombatEventFactory.AddBuffDamageDamageEvent`'s
/// PRE-`ResultEnumRework` branch, which decodes the result byte as the
/// separate, now-retired `ConditionResult` enum (`ArcDPSEnums.cs`:
/// `ExpectedToHit=0..InvulByPlayerSkill3=4, Unknown=5+`) — this enum has NO
/// value 12 at all, so byte value 12 there means "`Unknown`" (i.e. "not
/// health damage", but also NOT a `CrowdControlEvent` — GW2EI creates
/// nothing for it), spuriously colliding with `DamageResult.CrowdControl`
/// (`= 12`) if this predicate didn't guard on `buff == 0`. Debugged against
/// the golden WvW fixture (build 20260114, i.e. pre-rework): without
/// `buff == 0`, this collision surfaces on ordinary boon-stack application
/// events (Might/Stability/Fury/Vulnerability/Resolution), producing
/// nonsensical multi-minute "CC durations" — those are a different field
/// entirely, not CC.
///
/// **Post-era (`post_era == true`, arcdps `>= 20260501`), genuine CC CAN
/// arrive as `buff == 1`**: verified against GW2EI's post-`ResultEnumRework`
/// branch of `AddBuffDamageDamageEvent` (`CombatEventFactory.cs:857-881`),
/// which — unlike the pre-era branch above — decodes the result byte
/// through the SAME shared `DamageResult` enum `AddDirectDamageEvent`
/// (`buff == 0`) already uses, and routes `DamageResult.CrowdControl` to
/// `AddNonDamageDamageEvent` → a genuine `CrowdControlEvent`, exactly like a
/// `buff == 0` CC row (`CombatItem.IsBuffDamageEvent`'s own post-era branch,
/// `CombatItem.cs:226-238`, also drops the pre-era `Value == 0` guard, so a
/// buff-shaped row's `result` byte alone decides its fate post-era). This
/// resolves the M3 TODO this doc comment previously carried. So post-era,
/// this predicate must NOT require `buff == 0` — any `is_statechange == 0`
/// row with `result == CROWD_CONTROL` is real CC, regardless of the buff
/// flag.
///
/// **Damage-leak safety, verified**: post-era buff==1 CC rows must NOT also
/// leak into condi-damage accounting. Every damage/timeline/down-contribution
/// predicate in this codebase (`damage::accumulate`, `damage::
/// pet_credit_events`/`accumulate_pet_credit`, `damage::
/// accumulate_damage_taken`, `cc::timeline`'s own `squad_damage` loop above,
/// `downs::apply`'s down-contribution window) already excludes
/// `result == CROWD_CONTROL` UNCONDITIONALLY (never gated on `buff` at all)
/// — so they were already era-safe before this task with no code changes
/// needed; see `timeline`'s `squad_damage` loop doc comment above for the
/// full citation trail. Only THIS predicate (CC recognition, not damage
/// exclusion) needed era-gating.
///
/// Calibrated against the golden (pre-era) fixture: this predicate (combined
/// with pet-credit in `apply_cc`) reproduces EI's `appliedCrowdControl`/
/// `appliedCrowdControlDuration` squad totals within tolerance (34 /
/// 50460ms). `post_era` comes from `RawHeader::is_post_buff_rework` at each
/// call site.
pub(crate) fn is_cc(e: &crate::evtc::RawEvent, post_era: bool) -> bool {
    e.is_statechange == 0
        && (post_era || e.buff == 0)
        && e.result == crate::evtc::result::CROWD_CONTROL
}

/// One incoming crowd-control application, kept attributed.
///
/// `DefenseStats::received_cc_count` and the per-second `PlayerSeries::
/// cc_taken` lane both count exactly these rows and then throw away
/// everything except the tally: which skill landed it, who cast it, and
/// the instant it hit. That discarded detail is the only thing that can
/// answer "what CC'd us" -- and, for the instantaneous control effects
/// (Knockdown, Launch, Pull, Knockback, Float, Sink), it is the ONLY
/// evidence in the log at all. Those effects produce no buff apply/remove
/// pair, so they appear nowhere in `analysis::self_effects` and have no
/// entry in `analysis::control_catalog`; see that module's doc comment.
/// A consumer that wants to distinguish a pull from a knockback must map
/// `skill_id` itself, because the log does not carry the distinction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CcTakenEvent {
    /// Raw event time, on the same clock as every other `RawEvent::time`
    /// in the log -- NOT rebased to encounter start. Callers that need
    /// fight-relative milliseconds subtract `RawLog::log_start_ms` exactly
    /// as the bucketing in `timeline_with_registry` does.
    pub time: u64,
    /// The squad member who took it.
    pub dst_agent: u64,
    /// Whoever applied it. Deliberately unresolved: no pet/minion fold and
    /// no enemy-set filter, because [`Self::dst_agent`]'s scalar applies
    /// neither either (see `PlayerSeries::cc_taken`), and folding here
    /// would make the event list stop decomposing the scalar it mirrors.
    pub src_agent: u64,
    pub skill_id: u32,
    pub duration_ms: u32,
}

/// [`taken_events`] against a resolved [`Encounter`], with each victim
/// folded onto the account's representative agent address.
///
/// The squad set is the union of every address an account owned (relogs
/// and build swaps each get a fresh addr from arcdps), but downstream
/// joins key on the single representative -- so an event recorded against
/// an alternate address would resolve to no entity and vanish, losing
/// every CC a player took after relogging. The same `squad`/`addr_to_rep`
/// pair `entity_series::build_from` builds, for the same reason.
pub fn taken_events_for(enc: &Encounter, raw: &RawLog) -> Vec<CcTakenEvent> {
    let squad: BTreeSet<u64> = enc
        .players
        .iter()
        .flat_map(|p| p.agent_addrs.iter().copied())
        .collect();
    let addr_to_rep: BTreeMap<u64, u64> = enc
        .players
        .iter()
        .flat_map(|p| p.agent_addrs.iter().map(move |&a| (a, p.agent_addr)))
        .collect();
    let mut events = taken_events(raw, &squad);
    for e in &mut events {
        if let Some(&rep) = addr_to_rep.get(&e.dst_agent) {
            e.dst_agent = rep;
        }
    }
    events
}

/// Every incoming-CC row, attributed -- the detail behind
/// `DefenseStats::received_cc_count`.
///
/// Selection is `is_cc` plus the `dst in squad` gate and NOTHING else,
/// character for character the same pair `defenses::
/// accumulate_breakbar_and_received_cc` applies. That is what makes the
/// returned length equal to the summed scalar; the test module pins it.
///
/// Returned in chronological order. `raw.events` is already time-ordered
/// in a well-formed log, but this sorts rather than trusting that: a
/// consumer walking these against a replay playhead stops at the first
/// event past the head, so a single out-of-order row would silently drop
/// every event behind it.
pub fn taken_events(raw: &RawLog, squad: &BTreeSet<u64>) -> Vec<CcTakenEvent> {
    let post_era = raw.header.is_post_buff_rework();
    let mut out: Vec<CcTakenEvent> = raw
        .events
        .iter()
        .filter(|e| is_cc(e, post_era) && squad.contains(&e.dst_agent))
        .map(|e| CcTakenEvent {
            time: e.time,
            dst_agent: e.dst_agent,
            src_agent: e.src_agent,
            skill_id: e.skillid,
            // `max(0)` before the cast, matching the scalar's own
            // `e.value.max(0) as u64` -- a negative would otherwise wrap
            // to an enormous duration.
            duration_ms: e.value.max(0) as u32,
        })
        .collect();
    out.sort_by_key(|e| e.time);
    out
}

/// Pet/minion-sourced CC application events credited to the owning squad
/// player: `(owner, dst, duration_ms)`. Mirrors `damage::pet_credit_events`'s
/// owner resolution (via `src_master_instid` looked up against the shared,
/// time-aware `damage::InstidRegistry` -- Task 4, M2) but selects `is_cc`
/// rows instead of excluding them, and reads the CC duration from `value`
/// instead of damage from `value`/`buff_dmg`.
///
/// Required to match EI: GW2EI's `SingleActor.InitOutgoingCrowdControlEvents`
/// folds each player's minions' `GetOutgoingCrowdControlEvents` into the
/// owning player's own outgoing-CC list (same as it does for damage) —
/// confirmed by reading GW2EI's `SingleActor.cs` on GitHub. Calibrated
/// against the golden WvW fixture (Task 3, M2): squad
/// `cc_applied`/`cc_duration_ms` sums only land within 2% of EI's golden
/// 34 / 50460ms when pet-sourced CC is included; excluding it undercounts.
///
/// Unlike `damage::pet_credit_events`, this DOES restrict `dst_agent` to
/// the `enemies` set (rather than relying solely on `iff`). Debugged
/// against the golden fixture: some pet-sourced CC rows carry `dst_agent ==
/// 0` (periodic/self ground-effect ticks with no real target — e.g. a
/// ranger pet's repeating ~280ms-interval skill), which pass the `iff`
/// check but were never "CC applied to an enemy" and aren't in EI's count.
/// Restricting to `enemies` drops those and reproduces the golden fixture
/// exactly (34 / 50460ms, not just within tolerance).
pub(crate) fn pet_credit_cc_events(
    raw: &RawLog,
    registry: &InstidRegistry,
    squad: &BTreeSet<u64>,
    enemies: &BTreeSet<u64>,
    friendly_team: Option<u32>,
    agent_team: &std::collections::BTreeMap<u64, u32>,
) -> Vec<(u64, u64, u64)> {
    pet_credit_cc_events_timed(raw, registry, squad, enemies, friendly_team, agent_team)
        .into_iter()
        .map(|(owner, dst, dur, _time)| (owner, dst, dur))
        .collect()
}

/// [`pet_credit_cc_events`] with the source event's absolute time appended
/// (CC-strip-timelines Task 2, `entity_series`'s per-second CC series needs
/// the timestamp to bucket pet-credited CC same as direct CC). The untimed
/// version above delegates here -- a single traversal definition, so a
/// change to the credit rule cannot apply to one and not the other.
pub(crate) fn pet_credit_cc_events_timed(
    raw: &RawLog,
    registry: &InstidRegistry,
    squad: &BTreeSet<u64>,
    enemies: &BTreeSet<u64>,
    friendly_team: Option<u32>,
    agent_team: &std::collections::BTreeMap<u64, u32>,
) -> Vec<(u64, u64, u64, u64)> {
    let post_era = raw.header.is_post_buff_rework();
    let mut out = Vec::new();
    for e in &raw.events {
        if !is_cc(e, post_era) { continue; }
        if !enemies.contains(&e.dst_agent) { continue; } // must be a real, known enemy
        if e.iff == 0 { continue; } // FRIEND: not CC applied to an enemy
        if squad.contains(&e.src_agent) { continue; } // real players: handled directly below
        if agent_team.get(&e.src_agent).copied() != friendly_team { continue; } // not our pet
        let owner = match registry.resolve_at(e.src_master_instid, e.time) {
            Some(addr) if squad.contains(&addr) => addr,
            _ => continue,
        };
        out.push((owner, e.dst_agent, e.value.max(0) as u64, e.time));
    }
    out
}

pub fn apply_cc(
    players: &mut [PlayerMetrics],
    raw: &RawLog,
    squad: &BTreeSet<u64>,
    enemies: &BTreeSet<u64>,
    addr_to_rep: &std::collections::BTreeMap<u64, u64>,
    enemy_addr_to_rep: &std::collections::BTreeMap<u64, u64>,
) {
    apply_cc_with_registry(
        players,
        raw,
        &InstidRegistry::build(raw),
        squad,
        enemies,
        addr_to_rep,
        enemy_addr_to_rep,
    );
}

/// [`apply_cc`] against a caller-supplied, already-built [`InstidRegistry`]
/// (MPERF Task 2) -- see
/// [`crate::analysis::damage::accumulate_pet_credit_with_registry`]'s doc
/// comment for why the registry is threaded rather than rebuilt per
/// consumer. The `raw`-only wrapper above stays for standalone/test callers.
pub fn apply_cc_with_registry(
    players: &mut [PlayerMetrics],
    raw: &RawLog,
    registry: &InstidRegistry,
    squad: &BTreeSet<u64>,
    enemies: &BTreeSet<u64>,
    addr_to_rep: &std::collections::BTreeMap<u64, u64>,
    enemy_addr_to_rep: &std::collections::BTreeMap<u64, u64>,
) {
    use std::collections::BTreeMap;
    let idx: BTreeMap<u64, usize> =
        players.iter().enumerate().map(|(i, p)| (p.agent_addr, i)).collect();
    let rep = |addr: u64| addr_to_rep.get(&addr).copied().unwrap_or(addr);
    // Enemy relog fold for `cc_per_target`'s key -- must match
    // `PerTargetOffense`'s own key (`per_target::build`'s `dst`) so a
    // relogged enemy doesn't split into two rows here while collapsing to
    // one everywhere else.
    let enemy_rep = |addr: u64| enemy_addr_to_rep.get(&addr).copied().unwrap_or(addr);
    let post_era = raw.header.is_post_buff_rework();

    // Direct (player-sourced) CC applied to an enemy.
    for e in &raw.events {
        if is_cc(e, post_era) && squad.contains(&e.src_agent) && enemies.contains(&e.dst_agent) {
            if let Some(&i) = idx.get(&rep(e.src_agent)) {
                let dur = e.value.max(0) as u64;
                players[i].cc_applied += 1;
                players[i].cc_duration_ms += dur;
                let t = players[i].cc_per_target.entry(enemy_rep(e.dst_agent)).or_default();
                t.0 += 1;
                t.1 += dur;
            }
        }
    }

    // Pet/minion-sourced CC, credited to the owning squad player (see
    // `pet_credit_cc_events` docs — required to match EI).
    let (agent_team, recorded_by) = crate::wvw::resolve_teams(raw);
    let friendly_team = recorded_by.and_then(|addr| agent_team.get(&addr).copied());
    for (owner, dst, duration_ms) in
        pet_credit_cc_events(raw, registry, squad, enemies, friendly_team, &agent_team)
    {
        if let Some(&i) = idx.get(&rep(owner)) {
            players[i].cc_applied += 1;
            players[i].cc_duration_ms += duration_ms;
            let t = players[i].cc_per_target.entry(enemy_rep(dst)).or_default();
            t.0 += 1;
            t.1 += duration_ms;
        }
    }

    // CBTS_STUNBREAK: keyed by `src_agent`, the agent whose stun broke
    // early (see `sc::STUN_BREAK` docs). `value` is the remaining stun
    // duration (ms) that was cancelled.
    for e in &raw.events {
        if e.is_statechange == crate::evtc::sc::STUN_BREAK && squad.contains(&e.src_agent) {
            if let Some(&i) = idx.get(&rep(e.src_agent)) {
                players[i].stun_breaks += 1;
                players[i].removed_stun_duration_ms += e.value.max(0) as u64;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evtc::{RawEvent, RawHeader, RawLog};
    use crate::model::Encounter;
    use std::collections::BTreeSet;
    fn dmg(time: u64, src: u64, dst: u64, v: i32) -> RawEvent {
        RawEvent {
            time,
            src_agent: src,
            dst_agent: dst,
            value: v,
            buff_dmg: 0,
            overstack: 0,
            skillid: 1,
            src_instid: 0,
            dst_instid: 0,
            src_master_instid: 0,
            dst_master_instid: 0,
            iff: 1,
            buff: 0,
            result: 0,
            is_activation: 0,
            is_buffremove: 0,
            is_ninety: 0, is_fifty: 0, is_moving: 0,
            is_statechange: 0,
            is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0,
        }
    }
    /// The attributed incoming-CC pass. The scalar
    /// `DefenseStats::received_cc_count` counts these same rows, so the
    /// event list must decompose it exactly -- that is the pin that keeps
    /// the two from drifting apart.
    mod taken_events_tests {
        use super::*;

        fn cc_from(time: u64, src: u64, dst: u64, skill: u32, duration_ms: i32) -> RawEvent {
            let mut e = cc_ev(time, src, dst, duration_ms);
            e.skillid = skill;
            e
        }

        fn raw_of(events: Vec<RawEvent>) -> RawLog {
            RawLog {
                header: RawHeader {
                    build: "".into(),
                    revision: 1,
                    boss_id: 1,
                },
                agents: vec![],
                skills: vec![],
                events,
                guid_map: vec![],
            }
        }

        #[test]
        fn attributes_an_incoming_cc_row_to_its_skill_source_and_instant() {
            let raw = raw_of(vec![cc_from(4200, 9, 1, 30725, 2000)]);
            let squad: BTreeSet<u64> = [1u64].into_iter().collect();
            let got = taken_events(&raw, &squad);
            assert_eq!(
                got,
                vec![CcTakenEvent {
                    time: 4200,
                    dst_agent: 1,
                    src_agent: 9,
                    skill_id: 30725,
                    duration_ms: 2000
                }],
                "the pass must carry the skill, the source and the instant the scalar throws away"
            );
        }

        #[test]
        fn ignores_cc_the_squad_applied_to_someone_else() {
            // Outgoing CC is `cc_applied`'s business. Only `dst in squad`
            // rows belong here -- the same gate the received scalar uses.
            let raw = raw_of(vec![cc_from(1000, 1, 9, 5000, 500)]);
            let squad: BTreeSet<u64> = [1u64].into_iter().collect();
            assert!(taken_events(&raw, &squad).is_empty());
        }

        #[test]
        fn ignores_ordinary_damage_landing_on_the_squad() {
            let raw = raw_of(vec![dmg(1000, 9, 1, 4000)]);
            let squad: BTreeSet<u64> = [1u64].into_iter().collect();
            assert!(taken_events(&raw, &squad).is_empty());
        }

        #[test]
        fn decomposes_the_received_cc_scalar_row_for_row() {
            // The contract with `DefenseStats::received_cc_count`: one event
            // per counted row, and the durations sum to the counted total.
            // A future change to either predicate that breaks this pin is
            // the drift this test exists to catch.
            let raw = raw_of(vec![
                cc_from(1000, 9, 1, 30725, 2000),
                cc_from(1000, 8, 1, 5000, 300),
                cc_from(9000, 9, 2, 30725, 1000),
                cc_from(2000, 1, 9, 5000, 500),
            ]);
            let squad: BTreeSet<u64> = [1u64, 2u64].into_iter().collect();
            let got = taken_events(&raw, &squad);
            assert_eq!(got.len(), 3, "three rows landed on the squad");
            assert_eq!(
                got.iter().filter(|e| e.dst_agent == 1).count(),
                2,
                "player 1 took two of them"
            );
            assert_eq!(
                got.iter().map(|e| u64::from(e.duration_ms)).sum::<u64>(),
                3300
            );
        }

        #[test]
        fn returns_events_in_chronological_order() {
            // Consumers stamp these onto a replay playhead and stop scanning
            // once they pass it; out-of-order events would silently drop.
            let raw = raw_of(vec![
                cc_from(9000, 9, 1, 1, 100),
                cc_from(1000, 9, 1, 1, 100),
                cc_from(5000, 9, 1, 1, 100),
            ]);
            let squad: BTreeSet<u64> = [1u64].into_iter().collect();
            let times: Vec<u64> = taken_events(&raw, &squad).iter().map(|e| e.time).collect();
            assert_eq!(times, vec![1000, 5000, 9000]);
        }

        #[test]
        fn folds_a_relogged_victim_onto_their_representative_address() {
            // A player who relogs mid-recording owns several agent addrs.
            // The schema joins on the representative one, so an event
            // recorded against an alternate would otherwise resolve to no
            // entity and be dropped -- silently losing every CC taken after
            // the relog.
            use crate::model::{Encounter, Player};
            let player = Player { team_id: None,
                agent_addr: 1,
                account: "a.1".into(),
                character: "".into(),
                profession: "".into(),
                elite_spec: "".into(),
                team: "".into(),
                subgroup: 1,
                in_squad: true,
                commander: false,
                marker: None,
                commander_tag: None,
                guild_id: None,
                agent_addrs: vec![1, 77],
            };
            let enc = Encounter {
                kind: "wvw".into(),
                pve: None,
                map: "".into(),
                duration_ms: 10_000,
                build: "".into(),
                revision: 1,
                recorded_by: None,
                teams: vec![],
                players: vec![player],
                enemies: vec![],
                markers: vec![],
                ground_markers: vec![],
                tick_rate: None,
                objectives: Vec::new(),
                started_at_unix: None,
                log_start_ms: 0,
                map_id: None,
            };
            let raw = raw_of(vec![cc_from(1000, 9, 77, 30725, 500)]);
            let got = taken_events_for(&enc, &raw);
            assert_eq!(got.len(), 1, "the alternate address is still in squad");
            assert_eq!(got[0].dst_agent, 1, "folded onto the representative addr");
        }

        #[test]
        fn clamps_a_negative_duration_to_zero_rather_than_wrapping() {
            let raw = raw_of(vec![cc_from(1000, 9, 1, 1, -5)]);
            let squad: BTreeSet<u64> = [1u64].into_iter().collect();
            assert_eq!(taken_events(&raw, &squad)[0].duration_ms, 0);
        }
    }

    #[test]
    fn buckets_squad_damage_per_second() {
        let enc = Encounter {
            kind: "wvw".into(), pve: None,
            map: "".into(),
            duration_ms: 2500,
            build: "".into(),
            revision: 1,
            recorded_by: None,
            teams: vec![],
            players: vec![],
            enemies: vec![],
            markers: vec![], ground_markers: vec![],
            tick_rate: None, objectives: Vec::new(), started_at_unix: None, log_start_ms: 0, map_id: None,
        };
        let raw = RawLog {
            header: RawHeader { build: "".into(), revision: 1, boss_id: 1 },
            agents: vec![],
            skills: vec![],
            events: vec![dmg(100, 1, 9, 50), dmg(1200, 1, 9, 70), dmg(2400, 1, 9, 30)],
            guid_map: vec![],
        };
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let tl = timeline(&enc, &raw, &squad, &enemies);
        assert_eq!(tl.resolution_ms, 1000);
        assert_eq!(tl.squad_damage.len(), 3); // seconds 0,1,2
        assert_eq!(tl.squad_damage[0], 50);
        assert_eq!(tl.squad_damage[1], 70);
        assert_eq!(tl.squad_damage[2], 30);
    }

    fn cc_ev(time: u64, src: u64, dst: u64, duration_ms: i32) -> RawEvent {
        let mut e = dmg(time, src, dst, duration_ms);
        e.result = crate::evtc::result::CROWD_CONTROL;
        e
    }
    fn team_change(agent: u64, team_id: i32) -> RawEvent {
        let mut e = dmg(0, agent, 0, team_id);
        e.is_statechange = crate::evtc::sc::TEAM_CHANGE;
        e
    }
    fn pov(agent: u64) -> RawEvent {
        let mut e = dmg(0, agent, 0, 0);
        e.is_statechange = crate::evtc::sc::POINT_OF_VIEW;
        e
    }
    fn raw_from(events: Vec<RawEvent>) -> RawLog {
        RawLog {
            header: RawHeader { build: "".into(), revision: 1, boss_id: 1 },
            agents: vec![],
            skills: vec![],
            events,
            guid_map: vec![],
        }
    }

    #[test]
    fn apply_cc_credits_direct_events_and_sums_duration() {
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let raw = raw_from(vec![cc_ev(100, 1, 9, 1500), cc_ev(200, 1, 9, 500)]);
        let mut players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let addr_to_rep: std::collections::BTreeMap<u64, u64> = [(1u64, 1u64)].into_iter().collect();
        apply_cc(&mut players, &raw, &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(players[0].cc_applied, 2);
        assert_eq!(players[0].cc_duration_ms, 2000);
    }

    #[test]
    fn apply_cc_ignores_non_cc_and_non_enemy_events() {
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        // Plain damage (not CC) and a CC event against a non-enemy dst.
        let raw = raw_from(vec![dmg(50, 1, 9, 999), cc_ev(100, 1, 2, 1500)]);
        let mut players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let addr_to_rep: std::collections::BTreeMap<u64, u64> = [(1u64, 1u64)].into_iter().collect();
        apply_cc(&mut players, &raw, &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(players[0].cc_applied, 0);
        assert_eq!(players[0].cc_duration_ms, 0);
    }

    /// Pet/minion-sourced CC must be credited to the owning squad player
    /// (see `pet_credit_cc_events` docs — required to match EI's
    /// `appliedCrowdControl`, which folds minion CC into the owner).
    #[test]
    fn apply_cc_credits_pet_sourced_cc_to_owner() {
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let mut seed = dmg(50, 1, 9, 10); // registers agent 1's instid in the log-wide table
        seed.src_instid = 11;
        let mut pet_cc = cc_ev(100, 2, 9, 800); // pet agent 2, owned by agent 1
        pet_cc.src_instid = 22;
        pet_cc.src_master_instid = 11; // points back to owner's instid
        let raw = raw_from(vec![
            team_change(1, 10), // owner's WvW team
            team_change(2, 10), // pet: same team as owner
            team_change(9, 20), // enemy: different team
            pov(1),             // recorder is the owner, so friendly_team = 10
            seed,
            pet_cc,
        ]);
        let mut players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let addr_to_rep: std::collections::BTreeMap<u64, u64> = [(1u64, 1u64)].into_iter().collect();
        apply_cc(&mut players, &raw, &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(players[0].cc_applied, 1);
        assert_eq!(players[0].cc_duration_ms, 800);
    }

    #[test]
    fn apply_cc_tracks_stun_breaks() {
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let mut sb1 = dmg(100, 1, 0, 750);
        sb1.is_statechange = crate::evtc::sc::STUN_BREAK;
        let mut sb2 = dmg(200, 1, 0, 250);
        sb2.is_statechange = crate::evtc::sc::STUN_BREAK;
        let raw = raw_from(vec![sb1, sb2]);
        let mut players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let addr_to_rep: std::collections::BTreeMap<u64, u64> = [(1u64, 1u64)].into_iter().collect();
        apply_cc(&mut players, &raw, &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(players[0].stun_breaks, 2);
        assert_eq!(players[0].removed_stun_duration_ms, 1000);
    }

    fn raw_post(events: Vec<RawEvent>) -> RawLog {
        RawLog {
            header: RawHeader { build: "20260501".into(), revision: 1, boss_id: 1 },
            agents: vec![],
            skills: vec![],
            events,
            guid_map: vec![],
        }
    }

    /// M4 Task 2: a `buff == 1` CC-shaped row (result == CROWD_CONTROL) must
    /// NOT be counted under a pre-era header -- see `is_cc`'s doc comment
    /// (pre-era, `buff == 1` rows decode through the retired `ConditionResult`
    /// enum, where byte 12 is meaningless, not genuine CC).
    #[test]
    fn buff_flagged_cc_row_not_counted_pre_era() {
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let mut e = cc_ev(100, 1, 9, 1500);
        e.buff = 1;
        let raw = raw_from(vec![e]); // pre-era header (empty build)
        let mut players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let addr_to_rep: std::collections::BTreeMap<u64, u64> = [(1u64, 1u64)].into_iter().collect();
        apply_cc(&mut players, &raw, &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(players[0].cc_applied, 0, "pre-era buff==1 CC-shaped row must not be counted");
        assert_eq!(players[0].cc_duration_ms, 0);
    }

    /// M4 Task 2 core deliverable: the SAME `buff == 1` CC-shaped row IS
    /// counted under a post-era (>= 20260501) header -- verified against
    /// GW2EI's post-`ResultEnumRework` `AddBuffDamageDamageEvent` branch
    /// (`CombatEventFactory.cs:857-881`), which routes `DamageResult.
    /// CrowdControl` to a genuine `CrowdControlEvent` regardless of the buff
    /// flag. This is the era-equivalence pairing with the pre-era test
    /// above: pre-era rejects it, post-era accepts it, same event otherwise.
    #[test]
    fn buff_flagged_cc_row_counted_post_era() {
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let mut e = cc_ev(100, 1, 9, 1500);
        e.buff = 1;
        let raw = raw_post(vec![e]);
        let mut players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let addr_to_rep: std::collections::BTreeMap<u64, u64> = [(1u64, 1u64)].into_iter().collect();
        apply_cc(&mut players, &raw, &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(players[0].cc_applied, 1, "post-era buff==1 CC-shaped row must be counted");
        assert_eq!(players[0].cc_duration_ms, 1500);
    }

    /// Post-era, an ordinary `buff == 0` CC row must still count exactly the
    /// same as pre-era (era-equivalence for the already-working case, not
    /// just the new buff==1 case).
    #[test]
    fn buff_zero_cc_row_is_era_equivalent() {
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let pre = raw_from(vec![cc_ev(100, 1, 9, 1500)]);
        let post = raw_post(vec![cc_ev(100, 1, 9, 1500)]);
        let mut pre_players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let mut post_players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let addr_to_rep: std::collections::BTreeMap<u64, u64> = [(1u64, 1u64)].into_iter().collect();
        apply_cc(&mut pre_players, &pre, &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        apply_cc(&mut post_players, &post, &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(pre_players[0].cc_applied, post_players[0].cc_applied);
        assert_eq!(pre_players[0].cc_duration_ms, post_players[0].cc_duration_ms);
        assert_eq!(post_players[0].cc_applied, 1);
        assert_eq!(post_players[0].cc_duration_ms, 1500);
    }

    /// A post-era `buff == 1` CC row must not alter `timeline`'s
    /// `squad_damage` bucket (it must be excluded from damage regardless of
    /// buff, per the `squad_damage` loop's doc comment) while still landing
    /// in the `cc_applied` bucket.
    #[test]
    fn timeline_post_era_buff_cc_excluded_from_damage_but_counted_as_cc() {
        let enc = Encounter {
            kind: "wvw".into(), pve: None, map: "".into(), duration_ms: 1000, build: "".into(),
            revision: 1, recorded_by: None, teams: vec![], players: vec![], enemies: vec![],
            markers: vec![], ground_markers: vec![], tick_rate: None, objectives: Vec::new(), started_at_unix: None, log_start_ms: 0, map_id: None,
        };
        let mut e = cc_ev(100, 1, 9, 5000); // would look like 5000 damage if not excluded
        e.buff = 1;
        e.buff_dmg = 5000; // buff-damage field also populated -- must still be ignored
        let raw = raw_post(vec![e]);
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let tl = timeline(&enc, &raw, &squad, &enemies);
        assert_eq!(tl.squad_damage[0], 0, "CC row must not leak into squad_damage even when buff==1 post-era");
        assert_eq!(tl.cc_applied[0], 1, "post-era buff==1 CC row must still be counted as CC");
    }

    /// M4 Task 2: pet/minion-sourced CC via a `buff == 1` row must also be
    /// credited to the owner post-era (era-gating applies uniformly through
    /// the shared `is_cc` predicate `pet_credit_cc_events` calls).
    #[test]
    fn pet_credit_cc_counts_buff_flagged_row_post_era_only() {
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64].into_iter().collect();
        let mut seed = dmg(50, 1, 9, 10);
        seed.src_instid = 11;
        let mut pet_cc = cc_ev(100, 2, 9, 800);
        pet_cc.src_instid = 22;
        pet_cc.src_master_instid = 11;
        pet_cc.buff = 1;
        let events = vec![
            team_change(1, 10),
            team_change(2, 10),
            team_change(9, 20),
            pov(1),
            seed,
            pet_cc,
        ];

        let mut pre_players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        let addr_to_rep: std::collections::BTreeMap<u64, u64> = [(1u64, 1u64)].into_iter().collect();
        apply_cc(&mut pre_players, &raw_from(events.clone()), &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(pre_players[0].cc_applied, 0, "pre-era buff==1 pet CC must not be credited");

        let mut post_players = vec![PlayerMetrics { agent_addr: 1, ..Default::default() }];
        apply_cc(&mut post_players, &raw_post(events), &squad, &enemies, &addr_to_rep, &std::collections::BTreeMap::new());
        assert_eq!(post_players[0].cc_applied, 1, "post-era buff==1 pet CC must be credited to owner");
        assert_eq!(post_players[0].cc_duration_ms, 800);
    }

    /// A single squad player (agent 1) with two known enemies (9, 10) --
    /// the minimal roster `splits_applied_cc_by_target` needs.
    fn two_enemy_player_fixture() -> Vec<PlayerMetrics> {
        vec![PlayerMetrics { agent_addr: 1, ..Default::default() }]
    }

    /// A `RawLog` with one direct CC application per `(dst, duration_ms)`
    /// pair, all sourced from squad agent 1 -- the shape
    /// `splits_applied_cc_by_target` needs to exercise per-target
    /// accumulation without also exercising the pet-credit path.
    fn raw_with_cc_on(hits: &[(u64, i32)]) -> RawLog {
        let events = hits
            .iter()
            .enumerate()
            .map(|(i, &(dst, duration_ms))| cc_ev(100 + i as u64, 1, dst, duration_ms))
            .collect();
        raw_from(events)
    }

    /// EI's `appliedCrowdControl`/`appliedCrowdControlDuration` split by
    /// target. The whole-fight versions already exist on `CcEntity`; this
    /// is the same accumulation additionally keyed by the enemy.
    #[test]
    fn splits_applied_cc_by_target() {
        // Two CC applications on enemy 9 (300ms, 200ms) and one on 10 (450ms).
        let mut players = two_enemy_player_fixture();
        let raw = raw_with_cc_on(&[(9, 300), (9, 200), (10, 450)]);
        let registry = InstidRegistry::build(&raw);
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64, 10].into_iter().collect();
        apply_cc_with_registry(
            &mut players, &raw, &registry, &squad, &enemies,
            &std::collections::BTreeMap::new(), &std::collections::BTreeMap::new(),
        );

        assert_eq!(players[0].cc_applied, 3, "whole-fight total is unchanged");
        assert_eq!(players[0].cc_duration_ms, 950);
        assert_eq!(players[0].cc_per_target[&9], (2, 500));
        assert_eq!(players[0].cc_per_target[&10], (1, 450));
    }

    /// Relog folding (task-3-brief.md:126, controller's prose-wins ruling):
    /// `cc_per_target` must be keyed by the enemy REPRESENTATIVE id, not the
    /// raw `dst_agent` address. Two distinct addresses (9 pre-relog, 90
    /// post-relog) folding to the same representative id must collapse into
    /// ONE row with counts/duration summed -- not two rows. This is the
    /// assertion that would fail if the fold were ever reverted to keying
    /// on `e.dst_agent` directly.
    #[test]
    fn folds_cc_per_target_across_relogged_enemy_addresses() {
        let mut players = two_enemy_player_fixture();
        let raw = raw_with_cc_on(&[(9, 300), (90, 200)]);
        let registry = InstidRegistry::build(&raw);
        let squad: BTreeSet<u64> = [1u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [9u64, 90].into_iter().collect();
        let enemy_addr_to_rep: std::collections::BTreeMap<u64, u64> =
            [(9u64, 9u64), (90u64, 9u64)].into_iter().collect();
        apply_cc_with_registry(
            &mut players, &raw, &registry, &squad, &enemies,
            &std::collections::BTreeMap::new(), &enemy_addr_to_rep,
        );

        assert_eq!(
            players[0].cc_per_target.len(),
            1,
            "a relogged enemy's two addresses must fold into ONE row, not two"
        );
        assert_eq!(players[0].cc_per_target[&9], (2, 500));
    }

    /// A minimal `RawEvent` with every field zeroed, for tests that only
    /// care about a handful of overridden fields (mirrors
    /// `support::tests::base_event`).
    fn base_event() -> RawEvent {
        RawEvent {
            time: 0, src_agent: 0, dst_agent: 0, value: 0, buff_dmg: 0, overstack: 0,
            skillid: 0, src_instid: 0, dst_instid: 0, src_master_instid: 0,
            dst_master_instid: 0, iff: 0, buff: 0, result: 0, is_activation: 0,
            is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: 0,
            is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0,
        }
    }

    /// Builds the `(Encounter, RawLog, InstidRegistry, squad, enemies)`
    /// tuple `timeline_with_registry` needs, for a squad of `{100}` and
    /// enemies of `{200}` over a 3000ms fight (4 one-second buckets) --
    /// enough headroom for a t=2500ms event to land in bucket 2 with a
    /// trailing bucket 3 to prove `sum == 1` isn't a fluke of truncation.
    fn timeline_fixture_with(
        events: Vec<RawEvent>,
    ) -> (Encounter, RawLog, InstidRegistry, BTreeSet<u64>, BTreeSet<u64>) {
        let enc = Encounter {
            kind: "wvw".into(), pve: None, map: "".into(), duration_ms: 3000, build: "".into(),
            revision: 1, recorded_by: None, teams: vec![], players: vec![], enemies: vec![],
            markers: vec![], ground_markers: vec![], tick_rate: None, objectives: Vec::new(),
            started_at_unix: None, log_start_ms: 0, map_id: None,
        };
        // `RawLog::log_start_ms` reads the FIRST event's raw `time`
        // (`evtc/mod.rs`), so anchor it at a NON-ZERO sentinel (1000ms) --
        // anchoring at 0 would make `time.saturating_sub(t0)` an identity
        // and hide a missing `- t0` entirely (a test built that way stays
        // green even if the subtraction is deleted). At 1000ms, dropping
        // `- t0` shifts every bucket index by one, which the paired test
        // below is written to catch.
        let mut sentinel = base_event();
        sentinel.time = 1000;
        let mut all_events = vec![sentinel];
        all_events.extend(events);
        let raw = raw_from(all_events);
        let registry = InstidRegistry::build(&raw);
        let squad: BTreeSet<u64> = [100u64].into_iter().collect();
        let enemies: BTreeSet<u64> = [200u64].into_iter().collect();
        (enc, raw, registry, squad, enemies)
    }

    #[test]
    fn timeline_buckets_squad_strips() {
        // One boon strip by a squad player off an enemy at t=3500ms, with
        // the fixture's log-start sentinel anchored at t=1000ms (see
        // `timeline_fixture_with`). The correct, log-relative bucket is
        // (3500 - 1000) / 1000 = 2. Without the `- t0` subtraction the
        // event would land in bucket 3 (3500 / 1000) instead -- verified by
        // temporarily deleting `saturating_sub(t0)` in
        // `timeline_with_registry` and confirming this test goes red
        // before restoring it.
        let mut e = base_event();
        e.time = 3500;
        e.is_buffremove = crate::evtc::buff_remove::ALL;
        e.skillid = 740; // Might
        e.src_agent = 200; // victim (enemy) — role inversion
        e.dst_agent = 100; // remover (squad)
        e.value = 3000;

        let (enc, raw, registry, squad, enemies) = timeline_fixture_with(vec![e]);
        let tl = timeline_with_registry(&enc, &raw, &registry, &squad, &enemies);
        assert_eq!(tl.strips[2], 1, "strip at 3500ms with log start 1000ms lands in bucket 2");
        assert_eq!(tl.strips.iter().sum::<u32>(), 1);
    }
}
