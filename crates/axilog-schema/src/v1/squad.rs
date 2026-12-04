//! The top-level `squad` block: the squad roster over the fight, read from an `.axlog`'s
//! `SQAD` section. Present only when the input has a readable `SQAD`.
//!
//! Times are EVTC absolute ms, the same base as `entities[].commander.segments`; subtract
//! `encounter.log_start_ms` for encounter-relative values. An interval still open at the end
//! of the log ends at the log's last event time.

use crate::v1::entities::{EntityOut, Role};
use axilog_core::evtc::{
    SquadRoster, SquadRow, KIND_JOIN, KIND_LEAVE, KIND_READY, KIND_READY_CHECK, KIND_ROLE, KIND_SUBGROUP, SQUAD_WIDE,
};
use serde::Serialize;

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct SpanOut {
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct SubgroupSpanOut {
    pub subgroup: u8,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct RoleSpanOut {
    /// `applied`, `lieutenant`, `invited`, `member`, `commander` or `unknown`.
    pub role: &'static str,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct SquadMemberOut {
    pub account: String,
    pub character: String,
    /// The `Role::Squad` entity with this account, or `null` for a member who was never in
    /// range.
    pub entity: Option<u32>,
    /// Times in the squad. A member who left and rejoined has one span per stay.
    pub spans: Vec<SpanOut>,
    /// Subgroup while in the squad; no row covers a gap between spans, and a rejoin has none
    /// until a new subgroup row arrives.
    pub subgroups: Vec<SubgroupSpanOut>,
    /// Role over time. Clipped to `spans`, except an invited role, which can exist outside
    /// one (an invited member has a role and no span).
    pub roles: Vec<RoleSpanOut>,
    /// Times the member was marked ready.
    pub ready: Vec<SpanOut>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct SquadBlock {
    pub members: Vec<SquadMemberOut>,
    pub ready_checks: Vec<SpanOut>,
}

fn role_name(v: u8) -> &'static str {
    match v {
        1 => "applied",
        2 => "lieutenant",
        3 | 7 => "invited",
        4 | 6 => "member",
        5 => "commander",
        _ => "unknown",
    }
}

fn norm_account(a: &str) -> &str {
    a.trim_start_matches(':')
}

/// One timeline whose value can change: `set` opens/changes it, `close` ends it.
struct Timeline<T: Copy + PartialEq> {
    open: Option<(T, u64)>,
    done: Vec<(T, u64, u64)>,
}

impl<T: Copy + PartialEq> Timeline<T> {
    fn new() -> Self {
        Self { open: None, done: Vec::new() }
    }
    /// Make the interval equal `want` from `time` on.
    fn sync(&mut self, want: Option<T>, time: u64) {
        match (self.open, want) {
            (Some((v, _)), Some(w)) if v == w => {}
            (cur, w) => {
                // An interval that opens and closes at the same instant is a transient of rows
                // sharing a time (a stale value before the row that replaces it), not a fact.
                if let Some((v, s)) = cur.filter(|&(_, s)| s < time) {
                    self.done.push((v, s, time));
                }
                self.open = w.map(|w| (w, time));
            }
        }
    }
    /// Close the open interval at `end` and return every interval clamped to `end`. Rows can
    /// arrive after the last combat event, so an interval may start or end past `end`; both
    /// ends are clamped and an interval left empty (start >= end) is dropped.
    fn finish(mut self, end: u64) -> Vec<(T, u64, u64)> {
        if let Some((v, s)) = self.open.take() {
            self.done.push((v, s, end));
        }
        self.done.into_iter().map(|(v, s, e)| (v, s.min(end), e.min(end))).filter(|&(_, s, e)| s < e).collect()
    }
}

fn build_member(rows: &[&SquadRow], log_end_ms: u64) -> (Vec<SpanOut>, Vec<SubgroupSpanOut>, Vec<RoleSpanOut>, Vec<SpanOut>) {
    let (mut in_squad, mut sub, mut role, mut ready) = (false, None::<u8>, None::<u8>, false);
    let mut spans = Timeline::<()>::new();
    let mut subs = Timeline::<u8>::new();
    let mut roles = Timeline::<u8>::new();
    let mut readies = Timeline::<()>::new();
    for r in rows {
        match r.kind {
            KIND_JOIN => in_squad = true,
            KIND_LEAVE => {
                in_squad = false;
                ready = false;
                sub = None;
                role = None;
            }
            KIND_SUBGROUP => sub = (r.value != 0).then_some(r.value),
            KIND_ROLE => role = (r.value != 0).then_some(r.value),
            KIND_READY => ready = r.value != 0,
            _ => continue,
        }
        spans.sync(in_squad.then_some(()), r.time);
        subs.sync(sub.filter(|_| in_squad), r.time);
        roles.sync(role.filter(|&v| in_squad || matches!(v, 3 | 7)), r.time);
        readies.sync((ready && in_squad).then_some(()), r.time);
    }
    (
        spans.finish(log_end_ms).into_iter().map(|(_, s, e)| SpanOut { start_ms: s, end_ms: e }).collect(),
        subs.finish(log_end_ms).into_iter().map(|(v, s, e)| SubgroupSpanOut { subgroup: v, start_ms: s, end_ms: e }).collect(),
        roles.finish(log_end_ms).into_iter().map(|(v, s, e)| RoleSpanOut { role: role_name(v), start_ms: s, end_ms: e }).collect(),
        readies.finish(log_end_ms).into_iter().map(|(_, s, e)| SpanOut { start_ms: s, end_ms: e }).collect(),
    )
}

/// Build the block. `log_end_ms` is the time of the log's last event.
///
/// Membership comes only from `join`/`leave` rows (the writer decides which roles join). A
/// role value of 0 or a subgroup of 0 ends that timeline. Subgroup, role and ready intervals
/// exist only while the member is in the squad, so a gap between two stays has none and a
/// leave ends them. The one exception is an invited role (protocol values 3 and 7), which
/// can exist with no span: an invited member has a role and no span. A role runs until the
/// next role row, a role of 0, a leave, or the end of the log; a leave clears the role, so a
/// rejoin has no role until a new role row arrives. Every
/// interval is clamped to `log_end_ms` and an empty one is dropped. Rows are applied in
/// time order, ties in stored order. Members who share an account get the same entity.
pub fn build_squad(roster: &SquadRoster, entities: &[EntityOut], log_end_ms: u64) -> SquadBlock {
    let mut order: Vec<&SquadRow> = roster.rows.iter().collect();
    order.sort_by_key(|r| r.time);
    let members = roster
        .members
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let mine: Vec<&SquadRow> = order.iter().copied().filter(|r| r.member as usize == i && r.member != SQUAD_WIDE).collect();
            let (spans, subgroups, roles, ready) = build_member(&mine, log_end_ms);
            let want = norm_account(&m.account);
            let entity = entities
                .iter()
                .find(|e| e.role == Role::Squad && e.account.as_deref().is_some_and(|a| norm_account(a).eq_ignore_ascii_case(want)))
                .map(|e| e.id);
            SquadMemberOut { account: m.account.clone(), character: m.character.clone(), entity, spans, subgroups, roles, ready }
        })
        .collect();
    let mut checks = Timeline::<()>::new();
    for r in order.iter().filter(|r| r.kind == KIND_READY_CHECK && r.member == SQUAD_WIDE) {
        checks.sync((r.value != 0).then_some(()), r.time);
    }
    let ready_checks = checks.finish(log_end_ms).into_iter().map(|(_, s, e)| SpanOut { start_ms: s, end_ms: e }).collect();
    SquadBlock { members, ready_checks }
}
