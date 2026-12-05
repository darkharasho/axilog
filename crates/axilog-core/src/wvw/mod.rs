use crate::evtc::{ContentType, RawEvent, RawLog, sc};
use crate::model::{Encounter, Team, Player, Enemy};
use crate::analysis::damage::InstidRegistry;
use std::collections::BTreeMap;

pub mod markers;
/// The per-WvW-map static table (M15 Task 2) -- display names, arena image
/// URLs and combat-replay geometry, all transcribed from GW2EI. axilog's
/// single source of truth for all three; see [`maps`]' module doc.
pub mod maps;
/// The static WvW objective catalog and `CBTS_WVWOBJECTIVESTATUS` (sc=75)
/// ownership timelines (MOBJ). See [`objectives`]' module doc.
pub mod objectives;
pub mod guilds;

/// Collapse relog/build-swap duplicates: one Player per PERSON.
///
/// ## Key order, and why `character` is no longer a fallback
///
/// `enc.players` is the FRIENDLY roster -- the recorder's squad *and*
/// every non-squad friendly player on the map. Those two populations
/// anonymise differently, and the original "account, else `character`"
/// rule only held for the first:
///
/// * A squad member always reveals their own account, so `account` is an
///   exact person key and collapses the several agent rows a relog or
///   build swap produces.
/// * A non-squad friendly is anonymised by arcdps exactly like an enemy:
///   BLANK account, with `character` substituted by the profession/
///   elite-spec label ("Druid", "Scrapper"). Falling back to `character`
///   there merged every pug sharing a spec into one person, silently
///   capping the ally roster at "distinct specs present". On the
///   reference captures that is 38 non-squad players collapsing to 17 on
///   one log and 15 to 10 on another -- and exact on the six where no two
///   pugs happened to share a spec, which is why no fixture caught it.
///
/// So: key on `account` where it is known, and where it is not fall back
/// to INSTID -- GW2EI's non-squad `GroupBy(x => x.InstID)` regroup, the
/// same rule [`dedupe_enemy_players`] already applies to the foe side
/// (see its docs for the EI reference and for the instid-reuse hazard
/// that rule carries, which applies identically here). A blank-account
/// row whose instid cannot be resolved at all stays distinct.
/// `character` is never a key.
///
/// Account is tried FIRST here where the enemy side tries instid first,
/// because this roster contains squad members: a known account is
/// authoritative for the relog case this function exists to handle, and
/// the two agent rows of one relogged squadmate need not share an instid.
///
/// ## Before either: the agent address
///
/// Both keys above are inferences about who an agent row BELONGS to. The
/// agent address is not: one addr is one agent, by construction. arcdps
/// can nevertheless write the same addr twice in the agent table -- once
/// named, once anonymised to a WvW rank title with a blank account -- and
/// `resolve()` makes a `Player` per row, so two rows for one person reach
/// here. They are unmergeable by the keys above (the named row keys by
/// account, the anonymous one by instid; the maps never meet), and the
/// anonymous row is the one every data block lands on, so the named squad
/// member silently reads zero for everything and loses their position
/// track. See `merge_rows_sharing_an_agent_addr`.
pub fn dedupe_players(players: &mut Vec<Player>, registry: &InstidRegistry) {
    merge_rows_sharing_an_agent_addr(players);
    /// Merge key: a known account (the squad/relog rule), else the instid
    /// (GW2EI's non-squad rule), else nothing -- the row stays distinct.
    enum Key { Account(String), Instid(u16) }

    let mut by_account: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_instid: BTreeMap<u16, usize> = BTreeMap::new();
    let mut out: Vec<Player> = Vec::new();
    for p in players.drain(..) {
        let key = if !p.account.is_empty() {
            Key::Account(p.account.clone())
        } else {
            match registry.instid_of(p.agent_addr) {
                Some(instid) => Key::Instid(instid),
                None => { out.push(p); continue; }
            }
        };
        let slot = match &key {
            Key::Account(a) => by_account.get(a).copied(),
            Key::Instid(i) => by_instid.get(i).copied(),
        };
        match slot {
            Some(i) => {
                out[i].in_squad |= p.in_squad;
                out[i].commander |= p.commander;
                out[i].agent_addrs.extend(p.agent_addrs);
            }
            None => {
                match key {
                    Key::Account(a) => { by_account.insert(a, out.len()); }
                    Key::Instid(i) => { by_instid.insert(i, out.len()); }
                }
                out.push(p);
            }
        }
    }
    *players = out;
}

/// Collapse `Player` rows that share an `agent_addr` into one, promoting the
/// richer identity.
///
/// The first pass of [`dedupe_players`]. Unlike the account and instid keys
/// that follow it, this involves no inference: an agent address identifies an
/// agent exactly, so two rows carrying the same one are the same agent and
/// must not both survive.
///
/// They differ because arcdps can describe one agent twice -- the name block
/// is `character \0 account \0 subgroup`, and a non-squad player in WvW is
/// anonymised to their WvW rank title with a blank account and no subgroup. A
/// log can carry both forms for the same addr, in either order. Promotion is
/// therefore per field and order-independent: a known account, a real
/// character name, a real subgroup, squad membership and a commander tag each
/// beat their absent counterpart, whichever row they arrived on. Fields that
/// are already `Option` (marker, commander tag, guild) fill if empty.
///
/// `agent_addrs` is a set union, not a concatenation: the rows describe ONE
/// addr, so duplicating it would make a relogged player look like two.
fn merge_rows_sharing_an_agent_addr(players: &mut Vec<Player>) {
    let mut by_addr: BTreeMap<u64, usize> = BTreeMap::new();
    let mut out: Vec<Player> = Vec::with_capacity(players.len());
    for p in players.drain(..) {
        match by_addr.get(&p.agent_addr).copied() {
            Some(i) => {
                let dst = &mut out[i];
                let src_is_named = !p.account.is_empty();
                if dst.account.is_empty() && src_is_named { dst.account = p.account; }
                // A blank account is the anonymised form, so its `character`
                // is the rank title rather than a name: let the named row's
                // character win even when it arrived second.
                if (src_is_named && !p.character.is_empty()) || dst.character.is_empty() {
                    dst.character = p.character;
                }
                if dst.profession.is_empty() { dst.profession = p.profession; }
                if dst.elite_spec.is_empty() { dst.elite_spec = p.elite_spec; }
                if dst.team.is_empty() { dst.team = p.team; }
                if dst.team_id.is_none() { dst.team_id = p.team_id; }
                if dst.subgroup == 0 { dst.subgroup = p.subgroup; }
                dst.in_squad |= p.in_squad;
                dst.commander |= p.commander;
                if dst.marker.is_none() { dst.marker = p.marker; }
                if dst.commander_tag.is_none() { dst.commander_tag = p.commander_tag; }
                if dst.guild_id.is_none() { dst.guild_id = p.guild_id; }
                for addr in p.agent_addrs {
                    if !dst.agent_addrs.contains(&addr) { dst.agent_addrs.push(addr); }
                }
            }
            None => {
                by_addr.insert(p.agent_addr, out.len());
                out.push(p);
            }
        }
    }
    *players = out;
}

/// Collapse the multiple agent rows a single enemy PERSON can occupy into
/// one entry, mirroring `dedupe_players` for the squad side -- but keyed
/// primarily on INSTID, not account (MINSTID).
///
/// ## Why not account (the pre-MINSTID rule, and the bug)
///
/// Squad players always reveal their own account, so `dedupe_players` can
/// safely key on `account` (falling back to `character`). Enemy players are
/// different: arcdps only reveals an enemy's account name when it happens
/// to be known/visible, and in WvW it essentially never is -- every enemy
/// player on this project's real captures has a BLANK account. `character`
/// is no substitute either: for an anonymised enemy arcdps substitutes the
/// profession/elite-spec label ("Druid", "Harbinger"), which is shared by
/// dozens of clearly-distinct agents.
///
/// So an account-keyed dedupe degenerates to "no dedupe at all" for enemy
/// players, and the multiple agent rows one person occupies (arcdps emits a
/// fresh agent address per (re)spawn/instance for the same instid) each
/// became their own `enemies[]` row: 71 rows over 56 real people on the
/// reference capture, 13 instids carrying 2 rows each.
///
/// ## GW2EI's rule, reproduced
///
/// GW2EI regroups NON-SQUAD player agents purely by `InstID`, before any
/// downstream roster building -- `AgentManipulationHelper.cs:467-474`:
///
/// ```text
/// var nonSquadPlayersByInstids = nonSquadPlayerAgents.GroupBy(x => x.InstID)...
/// foreach (...) if (agents.Count > 1) RegroupAgents(...);
/// ```
///
/// `RegroupAgents` (same file, :283) keeps the FIRST agent of the group as
/// the representative, widens its aware window to the min/max of the group,
/// and redirects every src/dst combat row of the other members onto it --
/// i.e. the merged actor is the UNION of its parts. This function's
/// equivalent is: keep the first-seen `Player` as representative (so
/// `agent_addr`, name, spec are the first agent's) and extend
/// `agent_addrs` with the merged members', which is what every downstream
/// consumer folds over.
///
/// **Ordering matters and is deliberate.** In GW2EI the account-keyed
/// regroup on the next block (`:479-489`) applies to `AgentType.Player`
/// only -- i.e. SQUAD players (`dedupe_players` here). Non-squad players
/// are *never* account-grouped by EI. So account is not a competing key at
/// the same level: it is only used here as a FALLBACK for an enemy agent
/// whose instid could not be resolved at all (an addr that never appeared
/// on a non-extension row carrying a nonzero instid). That keeps the old
/// behaviour for such rows -- two rows that really are the same known
/// account still collapse -- while making instid the rule wherever it is
/// available, which on real logs is everywhere.
///
/// An enemy with no resolvable instid and a blank account stays a distinct
/// entry, exactly as before: never merge on `character`.
///
/// ## Instid-reuse hazard
///
/// arcdps instids are recycled over a long log, and elsewhere this codebase
/// resolves instid->addr *time-awarely* ([`InstidRegistry::resolve_at`]).
/// GW2EI's non-squad regroup is deliberately NOT time-aware -- it is a flat
/// `GroupBy(InstID)` with no aware-window or position check (contrast its
/// NPC branch at `:338-366`, which does gate on positions). Two genuinely
/// different enemy players who occupy the same instid at different times in
/// a long log therefore merge into one actor in EI, and merge here too.
/// That is a known fidelity limit of EI's rule, reproduced on purpose:
/// parity is the goal, and diverging would put every enemy-keyed
/// calibration off the reference. The key used here is
/// [`InstidRegistry::instid_of`] (the FIRST instid an addr was registered
/// under), which is this project's reconstruction of EI's
/// `AgentItem.InstID` and the same value the ei-json adapter exports as
/// `instanceID` -- so the merge granularity and the exported id agree by
/// construction.
///
/// NPCs/gadgets never go through this function at all -- distinct spawns
/// are distinct.
fn dedupe_enemy_players(players: &mut Vec<Player>, registry: &InstidRegistry) {
    /// Merge key: instid where resolvable (GW2EI's rule), else a known
    /// account, else nothing (row stays distinct).
    enum Key { Instid(u16), Account(String) }

    let mut by_instid: BTreeMap<u16, usize> = BTreeMap::new();
    let mut by_account: BTreeMap<String, usize> = BTreeMap::new();
    let mut out: Vec<Player> = Vec::new();
    for p in players.drain(..) {
        let key = match registry.instid_of(p.agent_addr) {
            Some(instid) => Key::Instid(instid),
            None if !p.account.is_empty() => Key::Account(p.account.clone()),
            None => { out.push(p); continue; }
        };
        let slot = match &key {
            Key::Instid(i) => by_instid.get(i).copied(),
            Key::Account(a) => by_account.get(a).copied(),
        };
        match slot {
            Some(i) => { out[i].agent_addrs.extend(p.agent_addrs); }
            None => {
                match key {
                    Key::Instid(i) => { by_instid.insert(i, out.len()); }
                    Key::Account(a) => { by_account.insert(a, out.len()); }
                }
                out.push(p);
            }
        }
    }
    *players = out;
}

// WvW map id (MAP_ID statechange `src_agent`) → display name.
// Ids/names cross-checked against GW2EI's `MapIDs` (LogLogic/WvW) and the
// golden fixture (Green Alpine Borderlands, id 95). Unknown ids fall back
// to the generic "World vs World" label rather than guessing.
//
// M15 Task 2: the id→name pairs moved into `maps::WVW_MAPS` so that the
// display name, the arena image URL and the combat-replay geometry can no
// longer disagree about which id is which map. Same five ids, same five
// strings, same fallback -- purely a de-duplication.
//
// GW2EI's `MapIDs.cs` also names Obsidian Sanctum (899) and Armistice
// Bastion (1315), which have no replay geometry; their names come from
// `maps::NAME_ONLY_MAPS` so `maps::map_def` still returns `None` for them.
fn map_name(map_id: u32) -> &'static str {
    maps::map_display_name(map_id).unwrap_or("World vs World")
}

// WvW team id → color, from a fixed id table (Task 2, M2).
//
// GW2EI itself derives team colors dynamically from the CBTS_WVWTEAMS
// statechange (sc=74, `WvWTeamsEvent`), which carries the log's actual
// red/blue/green team ids. That event is only emitted by arcdps builds from
// ~May 2026 onward — EI has no static id→color fallback for older logs, and
// our golden fixture (Jan 2026) predates the event (verified: no sc=74
// events in `fixtures/local/wvw-small.zevtc`). So, like axibridge
// (`src/shared/wvwTeams.ts`), we fall back to a fixed table for logs
// without the event. Table reconciled by axibridge from two community
// tools: Drevarr/EVTC_parser/gw2_data.py and
// Drevarr/GW2_EI_log_combiner/config.py.
//
// Ids outside all three sets resolve to "unknown" — never silently
// defaulted to "green" (the pre-M2 placeholder bug), since that would
// mislabel neutral/unrecognized agents (e.g. team id 0 on non-WvW-team
// agents) as friendly-colored.
// M10 Task 3: widened u16 -> u32 alongside every other WvW team id -- these
// fixed ids are all small (well under u16::MAX today), but keeping the
// table's element type in lockstep with `Team::team_id`/`agent_team` avoids
// a truncating cast at every comparison site below.
const RED_TEAM_IDS: &[u32] = &[697, 705, 706, 707, 882, 885, 886, 2520, 2543];
const GREEN_TEAM_IDS: &[u32] = &[39, 2739, 2741, 2752, 2763, 2767];
const BLUE_TEAM_IDS: &[u32] = &[432, 433, 1277, 1282, 1989];

/// A raw arcdps team id as entities carry it: team 0 is "no team", so it
/// is `None`, the same as an agent with no team statechange at all.
fn team_id_of(team_id: Option<u32>) -> Option<u32> {
    team_id.filter(|&t| t != 0)
}

fn team_color(team_id: u32) -> String {
    if RED_TEAM_IDS.contains(&team_id) {
        "red".into()
    } else if GREEN_TEAM_IDS.contains(&team_id) {
        "green".into()
    } else if BLUE_TEAM_IDS.contains(&team_id) {
        "blue".into()
    } else {
        "unknown".into()
    }
}

// --- Task 2b: CBTS_WVWTEAMS (sc=74) dynamic team ids ---
//
// GW2EI's real source of truth for team colors (see the Task 2 comment
// above) is the CBTS_WVWTEAMS statechange event, which carries the log's
// *actual* red/blue/green team ids directly — no guessing needed. When
// present, it takes priority over the static table (which remains the
// fallback for logs recorded before arcdps started emitting this event).
//
// Payload, verified against the arcdps EVTC reference
// (deltaconnected.com/arcdps/evtc/README.txt):
//   CBTS_WVWTEAMS
//   // src_agent: (uint32_t*)&src_agent is uint32[6], redshard id,
//   //   blueshard id, greenshard id, redteam id, blueteam id, greenteam id
// `src_agent`/`dst_agent` are adjacent u64 fields in the raw cbtevent
// struct, so those six little-endian u32s span src_agent (2), dst_agent
// (2), value (1), buff_dmg (1), in that order — cross-checked against
// GW2EI's `WvWTeamsEvent`, which decodes the same 6-uint32 buffer from
// exactly `[SrcAgent, DstAgent, Value, BuffDmg]` and labels the resulting
// slots `[RedShardID, BlueShardID, GreenShardID, RedTeamID, BlueTeamID,
// GreenTeamID]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DynamicWvwTeamIds {
    red: u32,
    blue: u32,
    green: u32,
    /// The first three uint32 slots, `[red, blue, green]` shard ids (MOBJ).
    /// Decoded alongside the team ids because they are the same six-uint32
    /// payload; before MOBJ they were skipped as "unused by axilog today",
    /// which is no longer true -- `wvWMapData`'s `redShardID`/`blueShardID`/
    /// `greenShardID` are exactly these.
    red_shard: u32,
    blue_shard: u32,
    green_shard: u32,
}

fn parse_wvw_teams_event(e: &RawEvent) -> DynamicWvwTeamIds {
    let red_shard = e.src_agent as u32; // uint32[0]
    let blue_shard = (e.src_agent >> 32) as u32; // uint32[1]
    let green_shard = e.dst_agent as u32; // uint32[2]
    let red_team = (e.dst_agent >> 32) as u32; // uint32[3]
    let blue_team = e.value as u32; // uint32[4]
    let green_team = e.buff_dmg as u32; // uint32[5]
    DynamicWvwTeamIds {
        red: red_team,
        blue: blue_team,
        green: green_team,
        red_shard,
        blue_shard,
        green_shard,
    }
}

impl DynamicWvwTeamIds {
    /// The shard id for a TEAM ID this event itself names.
    ///
    /// Keyed on the team id and not on the resolved colour string, which
    /// would be wrong in a real case: `team_color_with` falls back to the
    /// static id table for any team id this event does not name, so a
    /// stale-table id could come back `"red"` while this event's own red
    /// team is a different id -- and would then be handed a shard belonging
    /// to some other world.
    fn shard_for_team(&self, team_id: u32) -> Option<u32> {
        if team_id == self.red {
            Some(self.red_shard)
        } else if team_id == self.blue {
            Some(self.blue_shard)
        } else if team_id == self.green {
            Some(self.green_shard)
        } else {
            None
        }
    }
}

/// Like `team_color`, but prefers the log's own dynamically-observed
/// red/blue/green ids (from CBTS_WVWTEAMS) when available, falling back to
/// the static table for any id the dynamic event doesn't cover (or when the
/// event is absent entirely).
fn team_color_with(team_id: u32, dynamic: Option<&DynamicWvwTeamIds>) -> String {
    if let Some(d) = dynamic {
        if team_id == d.red {
            return "red".into();
        } else if team_id == d.blue {
            return "blue".into();
        } else if team_id == d.green {
            return "green".into();
        }
    }
    team_color(team_id)
}

/// True if `team_id` names a real team -- one this log's own CBTS_WVWTEAMS
/// event declares, or failing that one the static colour tables know.
///
/// Used by `resolve_teams` to tell a genuine team id apart from the
/// transient stamps arcdps emits before an agent's real team lands (`0`,
/// and `1875`; see the calibration note there). Deliberately phrased as
/// "resolves to a colour" rather than a blacklist, so a future sentinel
/// costs nothing and a future real team id -- one CBTS_WVWTEAMS names but
/// the static table has not caught up with -- still counts as real.
fn is_real_team(team_id: u32, dynamic: Option<&DynamicWvwTeamIds>) -> bool {
    team_color_with(team_id, dynamic) != "unknown"
}

/// Parse per-agent WvW team ids and the POINT_OF_VIEW (recording) agent from
/// raw combat events. Shared by `apply` (friend/foe partition, below) and by
/// the analysis layer (pet/minion damage attribution in `analysis::damage`).
pub fn resolve_teams(raw: &RawLog) -> (BTreeMap<u64, u32>, Option<u64>) {
    let mut agent_team: BTreeMap<u64, u32> = BTreeMap::new();
    let mut recorded_by: Option<u64> = None;
    // The log's own red/blue/green ids, when arcdps emitted CBTS_WVWTEAMS.
    // `apply` parses this again for colour naming; it is one `find` over
    // the event list and keeping the two independent avoids threading a
    // parameter through `resolve_teams`' other callers in `analysis`.
    let dynamic = raw.events.iter()
        .find(|e| e.is_statechange == sc::WVW_TEAMS)
        .map(parse_wvw_teams_event);
    for e in &raw.events {
        if e.is_statechange == sc::TEAM_CHANGE {
            // The WvW team id is carried in the `value` field (i32 @ offset
            // 24), not `dst_agent` — verified against the golden fixture's
            // teamID (Task 16A).
            //
            // M10 Task 3: widened to `u32` (was a lossy `as u16` truncation)
            // -- dynamic WVWTEAMS ids (`DynamicWvwTeamIds`, parsed below)
            // are already u32, so a team id large enough to lose bits in the
            // old cast would have silently mismatched against them.
            let team = e.value as u32;

            // FIRST-write-wins, not last (2026-08-23). An agent is NOT
            // guaranteed exactly one TEAM_CHANGE, and the extra ones are
            // overwhelmingly noise emitted *after* the fight is over, as the
            // recording player zones out of the map. Taking the last one
            // therefore resolves the whole log against a team nobody fought
            // on.
            //
            // Calibrated against two real Edge of the Mists captures
            // (`20260822-192239`, `20260822-193429`). In both, the recorder
            // emits `1282` (its true team) mid-fight, then `433`, then
            // `2543` in the log's final millisecond -- ~14s and ~0.3s after
            // the last combat event respectively, i.e. map-transition
            // teardown. Only the 20 (resp. 10) agents still in tracking
            // range at that instant received the trailing stamp, so
            // last-write-wins split one 45-player squad into "20 friendly +
            // 25 enemy", and AxiBridge duly reported `Squad: 20` with the
            // other 25 squadmates rendered as the enemy team, while the 40
            // real enemies were dropped. First-write-wins recovers the exact
            // 45/40 split on both logs, and leaves the 10 unaffected EotM
            // logs from the same session byte-identical.
            //
            // ...but first-write-wins is only sound among ids that name a
            // real team, and `0` is not the only value that doesn't.
            //
            // Team `0` is not a team: it is carried by a disjoint set of
            // agents (45 of 243 in the log above) that are `0` on every
            // event they ever emit, never mixed with a real id.
            //
            // Neither is `1875` (2026-08-28). Across 801 real WvW captures,
            // 146 squad members in 94 logs emit `1875` before their real
            // `TEAM_CHANGE`. It is not any world's team id, and the same
            // value appears in logs whose friendly team is 2767, 433 AND
            // 707 -- so it is a transient "not assigned yet" stamp, not a
            // team. First-write-wins latched it and the friend/foe
            // partition below then threw those squad members onto the enemy
            // roster with team `"unknown"`. Only `audit:conditions`
            // downstream ever noticed, because it is the one check that
            // pins the roster per-account.
            //
            // Rather than blacklist another magic number, generalize the
            // rule the `0` case was already an instance of: prefer an id
            // that RESOLVES to a real team -- named by this log's own
            // CBTS_WVWTEAMS event, or failing that present in the static
            // colour tables -- over one that doesn't. Among real ids
            // first-write-wins still governs, which is what keeps the Edge
            // of the Mists teardown above resolving to the team the squad
            // actually fought on (`1282`, `433` and `2543` are all real).
            // An agent whose every stamp is unresolvable keeps its first,
            // exactly as a `0`-only agent keeps `0`: we have nothing better
            // to say about it.
            agent_team
                .entry(e.src_agent)
                .and_modify(|existing| {
                    if !is_real_team(*existing, dynamic.as_ref()) && is_real_team(team, dynamic.as_ref()) {
                        *existing = team;
                    }
                })
                .or_insert(team);
        } else if e.is_statechange == sc::POINT_OF_VIEW {
            recorded_by = Some(e.src_agent);
        }
    }
    (agent_team, recorded_by)
}

/// Friend/foe colouring derived from arcdps's own per-event `iff` flag.
///
/// `iff` is the game's own affinity byte, and it is *pairwise*: on a combat
/// event it states whether `src` and `dst` are on opposite sides
/// (`IFF_FOE`, 1) or the same one (`IFF_FRIEND`, 0). It is NOT a per-agent
/// label -- a squad member hitting an enemy emits `iff == 1` just as the
/// enemy hitting back does, so counting `iff` bytes per agent classifies
/// every fighter on both sides as a foe. Read as a relation, though, it
/// induces a graph whose 2-colouring from a known-side vertex partitions
/// the whole roster: the recorder (`POINT_OF_VIEW`) is friendly by
/// definition, an `iff == 0` edge preserves colour, an `iff == 1` edge
/// flips it.
///
/// This is the same "`iff` beats a static team lookup" precedent
/// `analysis::damage::accumulate_pet_credit` and the hostile-NPC retain in
/// `apply` already rest on, generalized from a single edge to the
/// transitive closure.
///
/// Why it is needed (2026-08-28): `TEAM_CHANGE` alone cannot resolve a
/// squad on Edge of the Mists. Across 4084 real WvW captures, 40 squad
/// members in 7 logs stamp a *real* team id that is not the recorder's
/// before stamping their true one -- `2543` and `433` against a recorder on
/// `1282` -- so `is_real_team` cannot filter it the way it filters `0` and
/// `1875`, and first-write-wins latches the wrong one. One agent
/// (`:billkamm.9201`, `20260822-194516`) stamps `433`, `2543`, `886` and
/// `2543` again inside a single log; there is no ordering rule over team
/// ids that recovers the truth there. `iff` does: in `20260822-194714` the
/// squad's actual opponents sit on team `886`, an id no squad member ever
/// carries, and every exile trades friendly-flagged events with the squad.
///
/// Returns `addr -> true` for the recorder's side, `false` for the
/// opposing side. Agents that never trade a classifiable event with the
/// coloured component are absent from the map -- callers must fall back
/// for those; see `apply`.
///
/// Weighted majority, not first-touch. A single stray edge is enough to
/// mis-colour a vertex under plain BFS (calibration: `:Fibbs.1623` in
/// `20260822-194714` has one foe-flagged edge against dozens of friendly
/// ones and BFS filed a known squad member as an enemy). Each round scores
/// every uncoloured vertex against the colours fixed in PREVIOUS rounds
/// only -- so the result cannot depend on iteration order -- and takes the
/// strict majority; ties stay uncoloured and may resolve in a later round
/// as more of their neighbourhood settles.
fn affinity_partition(
    raw: &RawLog,
    recorded_by: Option<u64>,
    player_addrs: &std::collections::BTreeSet<u64>,
) -> BTreeMap<u64, bool> {
    let mut color: BTreeMap<u64, bool> = BTreeMap::new();
    let Some(recorder) = recorded_by else { return color };

    // Undirected weighted edges: `a -> b -> (same_side_events,
    // opposite_side_events)`. Stored both ways so a round can score any
    // vertex from its own adjacency alone.
    let mut edges: BTreeMap<u64, BTreeMap<u64, (u64, u64)>> = BTreeMap::new();
    for e in &raw.events {
        // Statechange rows reuse these fields for unrelated payloads, and
        // activation/buff-removal rows carry no affinity we want to trust.
        if e.is_statechange != 0 || e.is_activation != 0 || e.is_buffremove != 0 {
            continue;
        }
        // 2 is IFF_UNKNOWN -- arcdps telling us it does not know, which is
        // not evidence in either direction.
        if e.iff > 1 {
            continue;
        }
        // Skip rows that landed nothing (no damage, no buff duration):
        // they are overwhelmingly bookkeeping and carry a stale `iff`.
        if e.value == 0 && e.buff_dmg == 0 {
            continue;
        }
        let (src, dst) = (e.src_agent, e.dst_agent);
        // Player-to-player only. NPCs, pets and siege have their own
        // hostility rules (the `iff_confirmed_hostile_npcs` retain in
        // `apply`), and minions would otherwise drag their owner's colour
        // onto whatever they happen to stand next to.
        if src == dst || !player_addrs.contains(&src) || !player_addrs.contains(&dst) {
            continue;
        }
        let same = e.iff == 0;
        for (a, b) in [(src, dst), (dst, src)] {
            let slot = edges.entry(a).or_default().entry(b).or_insert((0, 0));
            if same { slot.0 += 1 } else { slot.1 += 1 }
        }
    }

    color.insert(recorder, true);
    loop {
        let mut settled: Vec<(u64, bool)> = Vec::new();
        for (addr, neighbours) in &edges {
            if color.contains_key(addr) {
                continue;
            }
            let (mut friend, mut foe) = (0u64, 0u64);
            for (other, &(same, opp)) in neighbours {
                match color.get(other) {
                    // Same-side edge to a friend, or opposite-side edge to
                    // an enemy, both argue "friendly"; the mirror pair
                    // argues "enemy".
                    Some(true) => { friend += same; foe += opp }
                    Some(false) => { friend += opp; foe += same }
                    None => {}
                }
            }
            if friend > foe {
                settled.push((*addr, true));
            } else if foe > friend {
                settled.push((*addr, false));
            }
        }
        if settled.is_empty() {
            break;
        }
        color.extend(settled);
    }
    color
}

/// Agent addrs that take part in the fight: the source of a strike, condi
/// tick or cast, the target of a strike or condi tick, or the source of an
/// enter-combat statechange. Movement, buff applies and other statechanges
/// do not count -- an idle squad member elsewhere on the map has plenty of
/// those.
fn combat_participants(raw: &RawLog) -> std::collections::HashSet<u64> {
    let mut active = std::collections::HashSet::new();
    for e in &raw.events {
        if e.is_statechange != sc::NONE {
            if e.is_statechange == sc::ENTER_COMBAT {
                active.insert(e.src_agent);
            }
            continue;
        }
        if e.is_activation != 0 {
            active.insert(e.src_agent);
            continue;
        }
        if e.is_buffremove != 0 {
            continue;
        }
        let strike = e.buff == 0;
        let condi_tick = e.buff == 1 && e.buff_dmg != 0;
        if strike || condi_tick {
            active.insert(e.src_agent);
            active.insert(e.dst_agent);
        }
    }
    active
}

pub fn apply(enc: &mut Encounter, raw: &RawLog) {
    let (agent_team, recorded_by) = resolve_teams(raw);

    // MAP_ID statechange carries the WvW map id in `src_agent` (Task 2, M2).
    if let Some(map_id) = raw.events.iter()
        .find(|e| e.is_statechange == sc::MAP_ID)
        .map(|e| e.src_agent as u32)
    {
        enc.map = map_name(map_id).to_string();
        enc.map_id = Some(map_id);
    }

    // CBTS_WVWTEAMS (sc=74): the log's real red/blue/green team ids, when
    // arcdps emitted the event (Task 2b). `find` takes the first — arcdps
    // emits this once per log, at most.
    let dynamic = raw.events.iter()
        .find(|e| e.is_statechange == sc::WVW_TEAMS)
        .map(parse_wvw_teams_event);

    // CBTS_SQCOMBATSTART (sc=9, LOG_START): wall-clock log start (Phase B
    // Task 8). See `sc::LOG_START`'s doc comment for the payload citation
    // trail -- `value` is the SERVER unix timestamp, `buff_dmg` the local
    // one, and the server field is what gets emitted. `as u32` first mirrors
    // arcdps's own `uint32_t` wire type before widening, matching
    // `DynamicWvwTeamIds`'s casts just above.
    enc.started_at_unix = raw.events.iter()
        .find(|e| e.is_statechange == sc::LOG_START)
        .map(|e| e.value as u32 as u64);

    // CBTS_IDTOGUID (sc=46) TEAM mappings: team id -> stable content GUID
    // (Task 2b). M10 Task 3: `local_id` is already `u32` on `GuidMapping` --
    // this used to truncate it to u16 for no reason (never a real precision
    // issue for team ids, but a lossy cast all the same).
    let team_guids: BTreeMap<u32, String> = raw.guid_map.iter()
        .filter(|g| g.content_type == ContentType::Team)
        .map(|g| (g.local_id, g.guid_hex()))
        .collect();

    let mut team_ids: Vec<u32> = agent_team.values().copied().collect();
    team_ids.sort_unstable(); team_ids.dedup();
    enc.teams = team_ids.iter().map(|&id| {
        let color = team_color_with(id, dynamic.as_ref());
        // Shards come from the same sc=74 event as the dynamic team ids, so
        // a team whose colour was resolved by the STATIC fallback table
        // (i.e. the event is absent, or names other ids) gets `None` rather
        // than a shard belonging to some other match. See `shard_for_team`.
        let shard_id = dynamic.as_ref().and_then(|d| d.shard_for_team(id));
        Team { color, team_id: id, guid: team_guids.get(&id).cloned(), shard_id }
    }).collect();

    // CBTS_WVWOBJECTIVESTATUS (sc=75) objective ownership timelines (MOBJ).
    enc.objectives = objectives::objectives(raw);

    // Friend/foe partition (Task 16A calibration fix).
    //
    // `model::resolve` classifies agents purely from the EVTC agent block
    // (`is_elite != 0xffffffff` => Player), which cannot distinguish squad
    // members from enemy players in WvW — both are real players. It stuffs
    // every player agent into `enc.players` and every NPC/gadget into
    // `enc.enemies`. Here we use each agent's WvW team id relative to the
    // recorder's own team (POINT_OF_VIEW) to split real squad members from
    // enemy players, and to drop friendly-side NPCs/gadgets (pets, siege,
    // guards on our own team) out of `enc.enemies`.
    let friendly_team = recorded_by.and_then(|addr| agent_team.get(&addr).copied());

    // Every player agent arrives in `enc.players` -- squad AND enemy alike
    // (`model::resolve` cannot tell them apart) -- so this set is the whole
    // roster, which is exactly the vertex set the affinity graph needs.
    let roster_addrs: std::collections::BTreeSet<u64> =
        enc.players.iter().flat_map(|p| p.agent_addrs.iter().copied()).collect();
    let affinity = affinity_partition(raw, recorded_by, &roster_addrs);

    let mut friendly_players = Vec::new();
    let mut enemy_players: Vec<Player> = Vec::new();
    // Squad members whose own team id disagrees with the recorder's (or
    // resolves to nothing at all). The colour loop further down reads this
    // set and gives them the recorder's colour -- leaving their observed id
    // in place would paint a squad member with the enemy's colour, which is
    // how the Edge of the Mists misfiling stayed visible even once the
    // partition itself was right.
    let mut colour_from_recorder: std::collections::BTreeSet<u64> = Default::default();
    for p in enc.players.drain(..) {
        let observed = agent_team.get(&p.agent_addr).copied();
        // Unconstrained player agent (no observed team): not confirmed to
        // be on the recorder's team, so default to enemy — safer than
        // silently inflating the squad.
        let mut is_friendly = observed.is_some() && observed == friendly_team;

        // arcdps's own `iff` flag outranks the team id where it has an
        // opinion (see `affinity_partition`). It is per-event evidence from
        // the fight itself, whereas a `TEAM_CHANGE` id is a single stamp
        // that Edge of the Mists demonstrably emits before the agent's real
        // team lands. This both rescues squad members stamped onto a
        // hostile-but-real id and, in the other direction, keeps genuine
        // enemies who carry an account and a subgroup off the squad --
        // three of them in `20260726-194109`, tagged exactly like
        // squadmates yet trading 824 foe-flagged events with the squad.
        let affinity_says = p.agent_addrs.iter().find_map(|a| affinity.get(a).copied());
        if let Some(friendly) = affinity_says {
            is_friendly = friendly;
        }

        // Subgroup override (2026-08-28). `resolve_teams` prefers an id
        // that resolves to a real team over one that doesn't, which
        // recovers every agent that emits a sentinel BEFORE its real
        // `TEAM_CHANGE`. It cannot help an agent whose every stamp is
        // unresolvable: across the same 801-capture calibration set, 14
        // squad members in 13 logs emit `1875` and never anything else,
        // so there is no better id to prefer and the partition filed them
        // as enemies with team `"unknown"`.
        //
        // For those, `TEAM_CHANGE` is not the only authority. arcdps writes
        // the squad subgroup into the EVTC agent name block (`character \0
        // account \0 subgroup`), and it is usually the recorder's own squad
        // that carries it, so `in_squad` (see `model::resolve`) is evidence
        // the team ids in these logs do not carry.
        //
        // It is NOT proof, and this comment used to claim it was ("filled
        // ONLY for the recorder's own squad"). Calibration disproved that
        // (2026-08-28): in `20260726-194109` three agents carry an account
        // AND a subgroup and are unambiguously enemies -- rank-title
        // character names ("Bronze Invader", "Diamond Soldier", "Platinum
        // Colonel") and 824 foe-flagged combat events against the squad.
        // One of them, `:IronOre.7826`, was a genuine squadmate in twelve
        // logs recorded earlier the same day; the tag is stale roster state
        // that survives the recorder changing worlds, not a live squad
        // assertion. So the tag can only ever be a fallback, never an
        // authority.
        //
        // Scoped to agents the affinity graph could not reach -- an agent
        // that never landed or received a single classifiable event, so
        // there is no `iff` evidence about it in either direction. Where
        // `iff` HAS spoken it outranks the tag unconditionally, which is
        // what keeps the `20260726-194109` enemies off the squad roster.
        //
        // Widened (2026-08-28) from "no team id resolves" to "no affinity
        // evidence"; the graph is what makes that safe. Of the 40 Edge of
        // the Mists exiles, 9 have graph degree 0 -- present for the fight
        // but never in it -- and every one is a real squad member sitting
        // on a real-but-wrong id (`2543`/`433`/`886` against a recorder on
        // `1282`), which the old scoping could not touch because the id
        // resolved. The residual risk is the mirror case: a genuine enemy
        // that is subgroup-tagged AND never trades an event with anyone.
        // Across 4084 captures the only tagged enemies observed are the
        // `20260726-194109` three, and they trade 824 events, so the graph
        // catches them. An idle tagged enemy would be mis-filed -- a
        // deliberate trade for the 9 squad members recovered, since a
        // no-combat agent contributes nothing to either side's totals.
        if !is_friendly && p.in_squad && affinity_says.is_none() {
            is_friendly = true;
        }

        // Zero-team fallback (2026-10-19). arcdps build `20261018` stamps
        // `TEAM_CHANGE` 0 on every non-squad player -- allies and enemies
        // alike -- so the id-equality test above files the whole map,
        // allies included, as enemies. The affinity graph cannot rescue
        // the allies: arcdps never records an event between two friendly
        // players outside the squad, and a non-squad ally neither hits nor
        // is hit by the squad, so they have graph degree 0. Enemies in the
        // fight, by contrast, all trade foe-flagged events with the squad
        // and are decided above. What is left with stamp 0 and no `iff`
        // evidence is allies plus the odd idle bystander.
        //
        // Calibration: `20261018-205946` (Mignon, Red Desert BL), 77
        // non-squad players all on 0; 53 trade only FOE events with the
        // squad -- exactly the 53 Blue a squadmate on an older arcdps
        // counted for the same fight -- and 24 trade none, against that
        // squadmate's 19 non-squad allies. Across 1584 captures on older
        // builds no player agent is ever 0-only, so this cannot move them.
        // An idle enemy is misfiled as an ally, the same deliberate trade
        // as the subgroup rescue: it contributes nothing to either side.
        if !is_friendly && observed == Some(0) && affinity_says.is_none() {
            is_friendly = true;
        }

        if is_friendly {
            if observed != friendly_team {
                colour_from_recorder.insert(p.agent_addr);
            }
            friendly_players.push(p);
        } else {
            enemy_players.push(p);
        }
    }
    enc.players = friendly_players;

    // Enemy agent-row dedupe (Task 4, M2; rekeyed on instid by MINSTID):
    // collapse the several agent rows one enemy PERSON occupies into a
    // single Enemy, aggregating their raw addrs -- GW2EI's non-squad
    // `GroupBy(x => x.InstID)` regroup. See `dedupe_enemy_players` for the
    // key order (instid, then a known account as fallback, never
    // `character`) and the instid-reuse hazard EI's rule carries.
    // One registry serves both dedupes (each is a full event scan plus a
    // 64k-slot allocation, so it is built once and shared).
    let instids = InstidRegistry::build(raw);
    dedupe_enemy_players(&mut enemy_players, &instids);
    for p in enemy_players {
        let team = agent_team.get(&p.agent_addr).map(|&t| team_color_with(t, dynamic.as_ref())).unwrap_or_default();
        enc.enemies.push(Enemy { team_id: team_id_of(agent_team.get(&p.agent_addr).copied()),
            id: p.agent_addr,
            instid: 0,
            name: p.character,
            team,
            is_player: true,
            marker: None,
            // MENEMYPROF: these agents were resolved as full `Player`s by
            // `model::resolve` (they ARE players -- arcdps fills their
            // `prof`/`is_elite` agent-table columns exactly as it does for
            // squad members), and this loop is the ONLY hop where that gets
            // discarded. Carry both across. Without this the enemy roster is
            // class-less and consumers grouping enemies by profession fall
            // back to the `name` string, which in WvW is the player's RANK
            // title ("Mithril Scout"), not their class.
            profession: Some(p.profession),
            elite_spec: Some(p.elite_spec),
            agent_addrs: p.agent_addrs,
        });
    }

    // M4 post-rework real-log calibration finding: objective NPCs (Keep/
    // Camp/Tower Lords) can emit a SECOND `TEAM_CHANGE` mid-recording when
    // the objective flips ownership (e.g. the squad captures the keep the
    // Lord belongs to). `agent_team` above is a static single-value map
    // (`resolve_teams`), so an agent that reads as "ours" does so for its
    // ENTIRE presence in the log — including the damage dealt to it while
    // it was still on a hostile team, before the flip.
    //
    // NOTE (2026-08-23): `resolve_teams` was last-write-wins when this
    // retain was written, which is what made the flip resolve friendly. It
    // is now FIRST-write-wins, so the Keep Lord below resolves to its
    // pre-flip hostile team (433) on its own and this override is no longer
    // load-bearing for that case. It is kept deliberately: `iff` remains
    // the stronger signal, and it still covers an NPC whose first observed
    // team is already the friendly one. Verified against a real post-rework
    // WvW capture (`fixtures/local/wvw-postrework.zevtc`): its Keep Lord
    // had `TEAM_CHANGE` to team 433 (hostile) followed ~0.5s later by
    // `TEAM_CHANGE` to 2767 (the recorder's own team), so the static map
    // resolved it as friendly and this retain dropped it entirely — even
    // though arcdps' own per-event `iff` byte tagged every one of the
    // 7144 combat events targeting it as FOE (`iff == 1`) throughout the
    // whole ~5m48s fight. That single dropped NPC accounted for ~6.3M of
    // the ~6.4M squadTotalDamage gap against the EI golden JSON (98%+ of
    // the miss).
    //
    // Fix: for NPC/gadget agents, trust arcdps' own per-event `iff` (Foe)
    // on combat events squad members dealt to them as an override signal,
    // the same "iff is more reliable than a static team lookup" precedent
    // `analysis::damage::accumulate_pet_credit`'s docs already establish
    // for pet/minion damage attribution. An NPC/gadget that squad members
    // ever landed an `iff == FOE` hit on is kept as hostile regardless of
    // what its LAST `TEAM_CHANGE` says; only agents with neither iff
    // evidence nor a non-friendly static team fall back to the pre-existing
    // "no team record at all => drop as neutral" rule (still needed so
    // truly friendly-side untracked NPCs -- our own siege, pets, guards --
    // don't inflate squad damage totals).
    let squad_addrs: std::collections::BTreeSet<u64> =
        enc.players.iter().flat_map(|p| p.agent_addrs.iter().copied()).collect();
    let iff_confirmed_hostile_npcs: std::collections::BTreeSet<u64> = raw
        .events
        .iter()
        .filter(|e| e.is_statechange == 0 && e.iff == 1 && squad_addrs.contains(&e.src_agent))
        .map(|e| e.dst_agent)
        .collect();
    enc.enemies.retain(|en| {
        if en.is_player {
            return true; // already resolved above
        }
        if iff_confirmed_hostile_npcs.contains(&en.id) {
            return true;
        }
        match agent_team.get(&en.id) {
            Some(&t) => friendly_team.map(|ft| t != ft).unwrap_or(true),
            None => false,
        }
    });

    // The colour the recorder's own team resolves to, when it resolves at
    // all -- what a subgroup-rescued squad member inherits below.
    let friendly_color = friendly_team
        .map(|t| team_color_with(t, dynamic.as_ref()))
        .filter(|c| c != "unknown");
    for p in &mut enc.players {
        // A subgroup-rescued member is on the recorder's team by the same
        // evidence that rescued it (arcdps only tags the recorder's own
        // squad), so it takes the recorder's colour. Its own team id
        // resolves to "unknown" by construction -- leaving that in place
        // would put a squad member on no team at all, which every consumer
        // that groups or colours by team reads as an enemy again.
        if colour_from_recorder.contains(&p.agent_addr) {
            if let Some(color) = friendly_color.as_ref() {
                p.team = color.clone();
                p.team_id = team_id_of(friendly_team);
                continue;
            }
        }
        if let Some(&t) = agent_team.get(&p.agent_addr) {
            p.team = team_color_with(t, dynamic.as_ref());
            p.team_id = team_id_of(Some(t));
        }
    }
    for en in &mut enc.enemies {
        if let Some(&t) = agent_team.get(&en.id) {
            en.team = team_color_with(t, dynamic.as_ref());
            en.team_id = team_id_of(Some(t));
        }
    }
    if let Some(addr) = recorded_by {
        if let Some(p) = enc.players.iter().find(|p| p.agent_addr == addr) {
            enc.recorded_by = Some(p.account.clone());
        }
    }
    // Friendly-roster dedupe. Keyed on account where known, else instid --
    // NOT `character`, which for the non-squad friendlies in this same
    // vector is a shared elite-spec label. See `dedupe_players`.
    dedupe_players(&mut enc.players, &instids);

    // Idle squad members. arcdps writes the whole squad into the agent
    // table, including members elsewhere on the map who never take part in
    // the fight. EI's `players[]` leaves them out (`fixtures/wvw-small`: 41
    // rows, while the log carries a 42nd squad member present for all 49s
    // with only movement and buff rows), and keeping them inflated every
    // squad total consumers read. Runs after the dedupe so a relogged
    // account counts activity on any of its addrs. Idle NON-squad players
    // stay: EI keeps all 4 idle pugs in the same fixture. The recorder is
    // never dropped.
    let active = combat_participants(raw);
    enc.players.retain(|p| {
        !p.in_squad
            || recorded_by.is_some_and(|r| p.agent_addrs.contains(&r))
            || p.agent_addrs.iter().any(|a| active.contains(a))
    });

    // CBTS_MARKER (sc=37) / CBTS_TICK (sc=84): Task 7, M2. Runs last, after
    // dedupe, so `agent_addrs` on each final Player/Enemy already covers
    // every raw addr an account owns (relog/build-swap) -- `final_marker`/
    // `final_commander_tag` pick the freshest state across all of them.
    // CBTS_GUILD (sc=29): MEIGAP Task 3c. Also after dedupe, for the same
    // reason -- a relogged account's guild row may sit on any of its addrs,
    // so the lookup walks `agent_addrs` and takes the first hit in ADDR
    // order (deterministic; `guilds::collect_guild_event`, called from the
    // marker scan below, already applied GW2EI's per-agent
    // `FirstOrDefault` in event order).
    let mut guild_by_addr: BTreeMap<u64, String> = BTreeMap::new();
    let marker_res = markers::resolve_markers_and_guilds(raw, &mut guild_by_addr);
    for p in &mut enc.players {
        p.guild_id =
            p.agent_addrs.iter().find_map(|addr| guild_by_addr.get(addr)).cloned();
        p.marker = markers::final_marker(&marker_res.open, &p.agent_addrs);
        p.commander_tag = markers::final_commander_tag(
            &marker_res.open,
            &marker_res.ever_commander,
            &marker_res.commander_segments,
            &p.agent_addrs,
        );
        p.commander = p.commander_tag.is_some();
    }
    for en in &mut enc.enemies {
        en.marker = markers::final_marker(&marker_res.open, &en.agent_addrs);
    }
    enc.markers = marker_res.assignments;
    enc.ground_markers = markers::resolve_ground_markers(raw);
    enc.tick_rate = markers::resolve_tick_rate(raw, enc.duration_ms);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Encounter, Player};
    use crate::evtc::{RawAgent, RawHeader};
    fn player(addr: u64, acc: &str) -> Player {
        Player { team_id: None, agent_addr: addr, account: acc.into(), character: "C".into(),
            profession: "Thief".into(), elite_spec: "".into(), team: "".into(),
            subgroup: 1, in_squad: true, commander: false, marker: None, commander_tag: None, guild_id: None,
            agent_addrs: vec![addr] }
    }
    /// A log with no events -- so `InstidRegistry::instid_of` resolves
    /// nothing and `dedupe_enemy_players` exercises its account fallback.
    fn empty_log() -> crate::evtc::RawLog {
        crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: vec![], skills: vec![], events: vec![], guid_map: vec![],
        }
    }
    /// A plain (non-statechange) row registering `addr` under `instid`,
    /// which is all `InstidRegistry::instid_of` needs.
    fn damage_event(addr: u64, instid: u16) -> RawEvent {
        RawEvent { time: 0, src_agent: addr, dst_agent: 0, value: 1, buff_dmg: 0,
            overstack: 0, skillid: 1, src_instid: instid, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff: 0, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: 0, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }
    fn agent(addr: u64, is_elite: u32, name: &[u8]) -> RawAgent {
        RawAgent { addr, prof: 5, is_elite,
            toughness: 0, concentration: 0, healing: 0, hitbox_width: 0,
            condition: 0, hitbox_height: 0, name_raw: name.to_vec() }
    }
    fn team_change(addr: u64, team: u32) -> RawEvent {
        RawEvent { time: 0, src_agent: addr, dst_agent: 0, value: team as i32, buff_dmg: 0,
            overstack: 0, skillid: 0, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff: 0, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: sc::TEAM_CHANGE, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }
    fn point_of_view(addr: u64) -> RawEvent {
        RawEvent { time: 0, src_agent: addr, dst_agent: 0, value: 0, buff_dmg: 0,
            overstack: 0, skillid: 0, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff: 0, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: sc::POINT_OF_VIEW, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }
    /// Synthetic CBTS_WVWTEAMS event with all-zero shard ids. Most callers
    /// only care about team ids; see `wvw_teams_event_with_shards` for the
    /// full 6xu32 payload.
    pub(in crate::wvw) fn wvw_teams_event(red: u32, blue: u32, green: u32) -> RawEvent {
        wvw_teams_event_with_shards(red, blue, green, 0, 0, 0)
    }
    /// Synthetic CBTS_WVWTEAMS event. Packs all six ids into the same
    /// `uint32[6]` layout `parse_wvw_teams_event` reads back:
    /// `[red_shard, blue_shard, green_shard, red_team, blue_team,
    /// green_team]` spanning `src_agent`(2), `dst_agent`(2), `value`(1),
    /// `buff_dmg`(1).
    pub(in crate::wvw) fn wvw_teams_event_with_shards(
        red: u32, blue: u32, green: u32,
        red_shard: u32, blue_shard: u32, green_shard: u32,
    ) -> RawEvent {
        let src_agent = red_shard as u64 | ((blue_shard as u64) << 32);
        let dst_agent = green_shard as u64 | ((red as u64) << 32);
        RawEvent { time: 0, src_agent, dst_agent, value: blue as i32, buff_dmg: green as i32,
            overstack: 0, skillid: 0, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff: 0, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: sc::WVW_TEAMS, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }
    /// Synthetic CBTS_IDTOGUID event mapping a WvW team id to a stable GUID
    /// (content type TEAM = 4).
    fn team_guid_event(team_id: u32, guid: [u8; 16]) -> RawEvent {
        RawEvent {
            time: 0,
            src_agent: u64::from_le_bytes(guid[0..8].try_into().unwrap()),
            dst_agent: u64::from_le_bytes(guid[8..16].try_into().unwrap()),
            value: 0, buff_dmg: 0, overstack: 4, skillid: team_id,
            src_instid: 0, dst_instid: 0, src_master_instid: 0, dst_master_instid: 0,
            iff: 0, buff: 0, result: 0, is_activation: 0, is_buffremove: 0,
            is_ninety: 0, is_fifty: 0, is_moving: 0,
            is_statechange: sc::ID_TO_GUID,
            is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0,
        }
    }
    #[test]
    fn dedupes_players_by_account() {
        let mut enc = Encounter { kind: "wvw".into(), pve: None, map:"".into(), duration_ms:0,
            build:"".into(), revision:1, recorded_by:None, teams:vec![],
            players: vec![player(1, ":A.1"), player(2, ":A.1"), player(3, ":B.2")],
            enemies: vec![], markers: vec![], ground_markers: vec![], tick_rate: None, objectives: Vec::new(), started_at_unix: None, log_start_ms: 0, map_id: None };
        dedupe_players(&mut enc.players, &InstidRegistry::build(&empty_log()));
        assert_eq!(enc.players.len(), 2);
    }
    #[test]
    fn dedupe_collects_all_agent_addrs_for_relog() {
        // Same account, two raw agent addrs (relog / build swap). The
        // survivor must retain BOTH addrs so downstream analysis can sum
        // damage across the full account, not just the representative.
        let mut enc = Encounter { kind: "wvw".into(), pve: None, map:"".into(), duration_ms:0,
            build:"".into(), revision:1, recorded_by:None, teams:vec![],
            players: vec![player(1, ":A.1"), player(2, ":A.1")],
            enemies: vec![], markers: vec![], ground_markers: vec![], tick_rate: None, objectives: Vec::new(), started_at_unix: None, log_start_ms: 0, map_id: None };
        dedupe_players(&mut enc.players, &InstidRegistry::build(&empty_log()));
        assert_eq!(enc.players.len(), 1);
        assert_eq!(enc.players[0].agent_addr, 1);
        let mut addrs = enc.players[0].agent_addrs.clone();
        addrs.sort_unstable();
        assert_eq!(addrs, vec![1, 2]);
    }

    /// Synthetic direct-damage combat event (`is_statechange == 0`),
    /// mirroring the shape `analysis::damage::accumulate` reads.
    fn strike(src: u64, dst: u64, iff: u8, value: i32) -> RawEvent {
        RawEvent { time: 0, src_agent: src, dst_agent: dst, value, buff_dmg: 0,
            overstack: 0, skillid: 0, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: 0, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }

    /// M4 post-rework real-log finding: an objective NPC (Keep/Camp/Tower
    /// Lord) whose LAST recorded `TEAM_CHANGE` happens to equal the
    /// recorder's own team (e.g. the objective flips to the squad's color
    /// moments after the Lord's own team briefly registered) must still be
    /// classified as a hostile enemy, since arcdps' own per-event `iff`
    /// tags squad-sourced hits on it as FOE throughout. The static
    /// last-write-wins `agent_team` map alone would wrongly drop it as
    /// "friendly", silently discarding every point of damage dealt to it
    /// (reproduces the real fixture's ~6.3M/6.4M squadTotalDamage gap at
    /// unit-test scale). See the long doc comment on the `retain` call this
    /// guards in `apply` above.
    #[test]
    fn npc_with_stale_friendly_team_change_stays_enemy_when_iff_confirms_hostile() {
        let raw = RawLog {
            header: RawHeader { build: "20260718".into(), revision: 1, boss_id: 1 },
            agents: vec![
                agent(1, 27, b"Alice\x00:Alice.1234\x005\x00"), // squad player
                agent(2, 0xffff_ffff, b"Keep Lord\0"),     // objective NPC
            ],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 100),        // recorder's team
                team_change(2, 200),        // Lord starts on a hostile team
                strike(1, 2, 1, 500),        // squad hits it while still hostile (iff=FOE)
                team_change(2, 100),        // keep flips to the recorder's own color afterward
            ],
            guid_map: vec![],
        };
        let enc = crate::model::resolve(&raw);

        assert_eq!(enc.enemies.len(), 1, "the Lord must stay classified as an enemy");
        assert_eq!(enc.enemies[0].id, 2);
        assert!(!enc.enemies[0].is_player);
    }

    /// Counterpart: an NPC/gadget that squad members never actually landed
    /// an `iff == FOE` hit on, and whose last team resolves to the
    /// recorder's own team, is still correctly dropped as friendly/neutral
    /// -- the iff-override doesn't just blanket-keep every NPC regardless
    /// of team.
    #[test]
    fn friendly_npc_with_no_hostile_iff_evidence_stays_dropped() {
        let raw = RawLog {
            header: RawHeader { build: "20260718".into(), revision: 1, boss_id: 1 },
            agents: vec![
                agent(1, 27, b"Alice\x00:Alice.1234\x005\x00"), // squad player
                agent(2, 0xffff_ffff, b"Friendly Siege\0"), // our own siege
            ],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 100),
                team_change(2, 100), // same team as recorder, never flips
                // no combat events targeting it at all
            ],
            guid_map: vec![],
        };
        let enc = crate::model::resolve(&raw);
        assert_eq!(enc.enemies.len(), 0, "friendly-team NPC with no hostile iff evidence must not appear as an enemy");
    }

    /// Synthetic `CBTS_MARKER` event (`sc::MARKER`), mirroring
    /// `markers::tests::marker_ev`.
    fn marker(time: u64, src: u64, value: i32, buff: u8) -> RawEvent {
        RawEvent { time, src_agent: src, dst_agent: 0, value, buff_dmg: 0,
            overstack: 0, skillid: 0, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff: 0, buff, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: sc::MARKER, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }
    fn marker_guid(local_id: u32, guid_bytes: [u8; 16]) -> RawEvent {
        RawEvent {
            time: 0,
            src_agent: u64::from_le_bytes(guid_bytes[0..8].try_into().unwrap()),
            dst_agent: u64::from_le_bytes(guid_bytes[8..16].try_into().unwrap()),
            value: 0, buff_dmg: 0, overstack: 1, skillid: local_id,
            src_instid: 0, dst_instid: 0, src_master_instid: 0, dst_master_instid: 0,
            iff: 0, buff: 0, result: 0, is_activation: 0, is_buffremove: 0,
            is_ninety: 0, is_fifty: 0, is_moving: 0,
            is_statechange: sc::ID_TO_GUID, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0,
        }
    }

    /// M4 post-rework real-log calibration finding, end-to-end through
    /// `model::resolve`: a commander is assigned a recognized commander-tag
    /// marker near the start of the log, then a removal event with NO
    /// reassignment for the rest of the (much longer) fight. Before the
    /// `ever_commander` fallback, this silently produced zero commanders --
    /// reproduces the real fixture's exact anomaly at unit-test scale (see
    /// `markers::MarkerResolution::ever_commander`'s doc comment for the
    /// full real-log finding this guards).
    #[test]
    fn commander_detected_after_early_removal_with_no_reassignment_for_rest_of_fight() {
        // PurpleCommanderTag GUID, same bytes `markers::tests` uses.
        let guid_bytes: [u8; 16] = [
            0x19, 0x93, 0xfa, 0xdb, 0x6f, 0xb7, 0x0e, 0x43,
            0x83, 0xa2, 0x23, 0xa5, 0x4d, 0x31, 0x1f, 0x7d,
        ];
        let raw = RawLog {
            header: RawHeader { build: "20260718".into(), revision: 1, boss_id: 1 },
            agents: vec![agent(1, 27, b"Alice\x00:Alice.1234\x005\x00")],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 100),
                marker_guid(3201, guid_bytes),
                marker(100, 1, 3201, 1), // commander tag assigned near log start
                marker(350, 1, 0, 0),    // removed moments later
                // ... 5+ minutes of fight with no further marker activity ...
            ],
            guid_map: vec![],
        };
        let mut raw = raw;
        raw.guid_map = crate::evtc::decode_guid_mappings(&raw.events);

        let enc = crate::model::resolve(&raw);
        assert_eq!(enc.players.len(), 1);
        assert!(enc.players[0].commander, "commander must still be detected despite the early, unreciprocated removal");
        let tag = enc.players[0].commander_tag.as_ref().expect("commander_tag must be Some");
        assert_eq!(tag.variant, "purple-commander");
    }

    /// Task 2b: a CBTS_WVWTEAMS event, when present, resolves team colors
    /// directly from its red/blue/green ids -- even for ids that aren't in
    /// the static fallback table at all. This proves the dynamic path is
    /// actually driving the result (not just coincidentally agreeing with
    /// the static table).
    #[test]
    fn dynamic_wvwteams_event_overrides_static_table() {
        let raw = RawLog {
            header: RawHeader { build: "20260701".into(), revision: 1, boss_id: 1 },
            agents: vec![
                agent(1, 27, b"Alice\x00:Alice.1234\x005\x00"),
                // An enemy player carries no squad subgroup. These fixtures
                // have no combat events, so the affinity graph is silent and
                // the tag decides -- tagging Bob would make him a squadmate.
                agent(2, 27, b"Bob\x00:Bob.5678\x00\x00"),
            ],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 5001), // recorder -- not in any static id set
                team_change(2, 6002), // enemy -- not in any static id set
                wvw_teams_event(/*red*/ 6002, /*blue*/ 7003, /*green*/ 5001),
            ],
            guid_map: vec![],
        };
        let enc = crate::model::resolve(&raw);

        assert_eq!(enc.players.len(), 1);
        assert_eq!(enc.players[0].team, "green", "recorder's team (5001) is the dynamic green id");

        assert_eq!(enc.enemies.len(), 1);
        assert!(enc.enemies[0].is_player);
        assert_eq!(enc.enemies[0].team, "red", "enemy team (6002) is the dynamic red id");

        let team_5001 = enc.teams.iter().find(|t| t.team_id == 5001).expect("team 5001 present");
        assert_eq!(team_5001.color, "green");
        let team_6002 = enc.teams.iter().find(|t| t.team_id == 6002).expect("team 6002 present");
        assert_eq!(team_6002.color, "red");
    }

    /// MOBJ: the sc=74 payload's first three uint32 slots are the shard
    /// ids, and each lands on the team the SAME event names -- keyed on
    /// team id, never on the resolved colour string.
    #[test]
    fn wvwteams_shard_ids_attach_to_the_teams_that_event_names() {
        let raw = RawLog {
            header: RawHeader { build: "20260701".into(), revision: 1, boss_id: 1 },
            agents: vec![agent(1, 27, b"Alice\x00:Alice.1234\x005\x00")],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 5001),
                // A team id the event does NOT name, but which the STATIC
                // table calls red (705 is in RED_TEAM_IDS). It must come
                // back shardless: the event's red shard belongs to 6002.
                team_change(2, 705),
                wvw_teams_event_with_shards(
                    /*red*/ 6002, /*blue*/ 7003, /*green*/ 5001,
                    /*red_shard*/ 1008, /*blue_shard*/ 1009, /*green_shard*/ 1010,
                ),
            ],
            guid_map: vec![],
        };
        let enc = crate::model::resolve(&raw);
        let team = |id: u32| enc.teams.iter().find(|t| t.team_id == id).expect("team present");

        assert_eq!(team(5001).shard_id, Some(1010), "green team gets the green shard");
        assert_eq!(
            (team(705).color.as_str(), team(705).shard_id),
            ("red", None),
            "a statically-coloured team the event does not name gets no shard"
        );
    }

    /// MOBJ: `apply` fills `enc.objectives` from sc=75, so the ownership
    /// timelines reach the encounter the same way markers and teams do.
    /// `wvw::objectives`' own tests cover the merge/catalog rules.
    #[test]
    fn apply_fills_objectives_from_status_events() {
        let status = |map_id: i32, objective_id: u32, team: i32, time: u64| RawEvent {
            time, src_agent: 0, dst_agent: 0, value: map_id, buff_dmg: team,
            overstack: 0, skillid: objective_id, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff: 0, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0,
            is_statechange: sc::WVW_OBJECTIVE_STATUS,
            is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0,
        };
        let raw = RawLog {
            header: RawHeader { build: "20260701".into(), revision: 1, boss_id: 1 },
            agents: vec![agent(1, 27, b"Alice\x00:Alice.1234\x005\x00")],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 5001),
                status(96, 37, 433, 0),      // Blue Garrison, first sighting
                status(96, 37, 2767, 44684), // ... recaptured
            ],
            guid_map: vec![],
        };
        let enc = crate::model::resolve(&raw);
        assert_eq!(enc.objectives.len(), 1);
        assert_eq!(enc.objectives[0].kind, objectives::ObjectiveType::Keep);
        assert_eq!(enc.objectives[0].owners, vec![(433, 0), (2767, 44684)]);
    }

    /// Without a CBTS_WVWTEAMS event, team ids outside the static table
    /// resolve to "unknown" -- the fallback-of-last-resort, never silently
    /// green (regression guard for the pre-M2 placeholder bug).
    #[test]
    fn no_wvwteams_event_falls_back_to_static_table() {
        let raw = RawLog {
            header: RawHeader { build: "20260114".into(), revision: 1, boss_id: 1 },
            agents: vec![agent(1, 27, b"Alice\x00:Alice.1234\x005\x00")],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 55555), // not in any static id set, no dynamic event either
            ],
            guid_map: vec![],
        };
        let enc = crate::model::resolve(&raw);
        assert_eq!(enc.players[0].team, "unknown");
    }

    /// The friendly roster carries non-squad players too, and arcdps
    /// anonymises those exactly like enemies: blank account, `character`
    /// replaced by the elite-spec label. Two different pugs playing Druid
    /// are two people -- the old `character` fallback merged them, which
    /// capped the whole ally count at "distinct specs present".
    #[test]
    fn dedupe_players_does_not_merge_blank_account_pugs_by_spec_label() {
        let mut a = player(9, "");
        a.character = "Druid".into();
        a.in_squad = false;
        let mut b = player(10, "");
        b.character = "Druid".into();
        b.in_squad = false;
        let mut players = vec![a, b];
        dedupe_players(&mut players, &InstidRegistry::build(&empty_log()));
        assert_eq!(players.len(), 2, "same-spec pugs are distinct people");
    }

    /// The other half of the rule: a blank-account friendly whose agent
    /// rows DO share an instid is one person (a respawn/instance under the
    /// same instid), and collapses -- GW2EI's non-squad
    /// `GroupBy(x => x.InstID)` regroup, the union of its parts.
    #[test]
    fn dedupe_players_merges_blank_account_pugs_sharing_an_instid() {
        let mut a = player(9, "");
        a.character = "Druid".into();
        a.in_squad = false;
        let mut b = player(10, "");
        b.character = "Druid".into();
        b.in_squad = false;
        let mut c = player(11, "");
        c.character = "Druid".into();
        c.in_squad = false;
        let mut raw = empty_log();
        raw.events = vec![damage_event(9, 7), damage_event(10, 7), damage_event(11, 8)];
        let mut players = vec![a, b, c];
        dedupe_players(&mut players, &InstidRegistry::build(&raw));
        assert_eq!(players.len(), 2, "same-instid rows are one person");
        assert_eq!(players[0].agent_addr, 9, "representative is the first agent row");
        let mut addrs = players[0].agent_addrs.clone();
        addrs.sort_unstable();
        assert_eq!(addrs, vec![9, 10], "merged row is the union of its parts");
        assert_eq!(players[1].agent_addrs, vec![11]);
    }

    /// Account stays the primary key, and it outranks instid: a squad
    /// member who relogs gets a fresh agent addr that need not carry the
    /// same instid, and must still collapse to one Player.
    #[test]
    fn dedupe_players_merges_relog_across_differing_instids() {
        let mut raw = empty_log();
        raw.events = vec![damage_event(1, 7), damage_event(2, 8)];
        let mut players = vec![player(1, ":A.1"), player(2, ":A.1")];
        dedupe_players(&mut players, &InstidRegistry::build(&raw));
        assert_eq!(players.len(), 1, "one account is one person regardless of instid");
        let mut addrs = players[0].agent_addrs.clone();
        addrs.sort_unstable();
        assert_eq!(addrs, vec![1, 2]);
    }

    /// ONE AGENT ADDRESS IS ONE AGENT -- the only identity in an EVTC log
    /// that needs no heuristic at all.
    ///
    /// Observed in `20260926-200837.zevtc`: arcdps wrote the commander
    /// twice in the agent table, once with the real
    /// `character\0account\0subgroup` triple and once anonymised to his
    /// WvW rank title with a blank account and no subgroup. `resolve()`
    /// makes one `Player` per raw agent row, so both rows survive --
    /// and they share an agent addr AND an instid.
    ///
    /// The account/instid keys below could never merge them: the named row
    /// keys by account, the anonymous one by instid, and the two maps never
    /// meet. Downstream every data block (replay track, boons, damage,
    /// defenses) lands on the anonymous row, so the real squad commander
    /// reads zero for everything and carries no position track -- which in
    /// AxiBridge drops him from the replay entirely, tag and all. Six of
    /// 400 real logs are affected, costing 11 squad members their track.
    ///
    /// So addr is merged first, and the merge PROMOTES identity: whichever
    /// row knows the account, the character, the subgroup or squad
    /// membership wins, regardless of which came first in the agent table.
    #[test]
    fn dedupe_players_merges_rows_sharing_an_agent_addr() {
        let mut named = player(11349117696740390626, ":bro.2856");
        named.character = "Dub Grumble".into();
        named.subgroup = 2;
        named.in_squad = true;
        named.commander = true;
        let mut anonymous = player(11349117696740390626, "");
        anonymous.character = "Mithril Raider".into();
        anonymous.subgroup = 0;
        anonymous.in_squad = false;
        anonymous.commander = false;

        // Anonymous row first: the fix must not depend on table order.
        let mut players = vec![anonymous, named];
        dedupe_players(&mut players, &InstidRegistry::build(&empty_log()));

        assert_eq!(players.len(), 1, "one agent addr is one person");
        let p = &players[0];
        assert_eq!(p.account, ":bro.2856", "the known account wins over the blank one");
        assert_eq!(p.character, "Dub Grumble", "the real name wins over the rank title");
        assert_eq!(p.subgroup, 2, "the real subgroup wins over 0");
        assert!(p.in_squad, "squad membership is promoted");
        assert!(p.commander, "the tag is promoted");
        assert_eq!(p.agent_addrs, vec![11349117696740390626], "no addr is invented");
    }

    /// A blank-account row whose addr never registered under any instid
    /// has no usable key at all, and stays distinct rather than falling
    /// back to the spec label.
    #[test]
    fn dedupe_players_keeps_unresolvable_blank_account_rows_distinct() {
        let mut a = player(9, "");
        a.character = "Scrapper".into();
        let mut b = player(10, "");
        b.character = "Scrapper".into();
        let mut players = vec![a, b];
        dedupe_players(&mut players, &InstidRegistry::build(&empty_log()));
        assert_eq!(players.len(), 2);
    }

    /// Task 4 (M2): two enemy-player entries sharing the same known account
    /// (a relog/build-swap mid-recording) collapse into one, aggregating
    /// both raw addrs -- mirroring `dedupes_players_by_account` for the
    /// squad side.
    #[test]
    fn dedupe_enemy_players_collapses_same_account() {
        let mut enemies = vec![player(9, ":Foe.1"), player(10, ":Foe.1"), player(11, ":Bar.2")];
        dedupe_enemy_players(&mut enemies, &InstidRegistry::build(&empty_log()));
        assert_eq!(enemies.len(), 2);
        let foe = enemies.iter().find(|p| p.account == ":Foe.1").expect("foe present");
        assert_eq!(foe.agent_addr, 9, "representative is first-seen addr");
        let mut addrs = foe.agent_addrs.clone();
        addrs.sort_unstable();
        assert_eq!(addrs, vec![9, 10]);
    }

    /// Task 4 (M2): enemy players with an empty (unknown) account are never
    /// merged, even if they happen to share a `character` value -- WvW
    /// enemy players without a visible account get a generic
    /// profession/elite-spec placeholder as `character`, which is not a
    /// real, distinguishing name (see `dedupe_enemy_players` docs). This is
    /// the deliberate divergence from `dedupe_players`, which falls back to
    /// `character` for the squad side.
    #[test]
    fn dedupe_enemy_players_does_not_merge_blank_accounts() {
        let mut a = player(9, "");
        a.character = "Druid".into();
        let mut b = player(10, "");
        b.character = "Druid".into(); // same generic spec label, different agent
        let mut enemies = vec![a, b];
        dedupe_enemy_players(&mut enemies, &InstidRegistry::build(&empty_log()));
        assert_eq!(enemies.len(), 2, "blank-account enemies must stay distinct");
    }

    /// MINSTID: two anonymised enemy agent rows (blank account, generic
    /// spec `character`) that share an INSTID are one person and collapse
    /// into one entry -- GW2EI's non-squad `GroupBy(x => x.InstID)` regroup
    /// (`AgentManipulationHelper.cs:467-474`). A third agent on a different
    /// instid stays distinct. This is the case the old account-keyed rule
    /// could not see at all, since WvW anonymisation blanks every enemy
    /// account.
    #[test]
    fn dedupe_enemy_players_merges_shared_instid_when_accounts_are_blank() {
        let mut a = player(9, "");
        a.character = "Druid".into();
        let mut b = player(10, "");
        b.character = "Druid".into();
        let mut c = player(11, "");
        c.character = "Druid".into();
        // addrs 9 and 10 both register under instid 7; addr 11 under 8.
        let mut raw = empty_log();
        raw.events = vec![
            damage_event(9, 7),
            damage_event(10, 7),
            damage_event(11, 8),
        ];
        let mut enemies = vec![a, b, c];
        dedupe_enemy_players(&mut enemies, &InstidRegistry::build(&raw));
        assert_eq!(enemies.len(), 2, "same-instid enemy agent rows are one person");
        assert_eq!(enemies[0].agent_addr, 9, "representative is the first agent row");
        let mut addrs = enemies[0].agent_addrs.clone();
        addrs.sort_unstable();
        assert_eq!(addrs, vec![9, 10], "merged row is the union of its parts");
        assert_eq!(enemies[1].agent_addrs, vec![11]);
    }

    /// Task 2b: a CBTS_IDTOGUID (content type TEAM) mapping attaches a
    /// stable GUID to the matching `enc.teams[]` entry; a team id with no
    /// such mapping gets `guid: None` rather than a stand-in value.
    #[test]
    fn team_guid_mapping_attaches_to_matching_team() {
        let guid_bytes: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let raw = RawLog {
            header: RawHeader { build: "20260701".into(), revision: 1, boss_id: 1 },
            agents: vec![
                agent(1, 27, b"Alice\x00:Alice.1234\x005\x00"),
                // An enemy player carries no squad subgroup. These fixtures
                // have no combat events, so the affinity graph is silent and
                // the tag decides -- tagging Bob would make him a squadmate.
                agent(2, 27, b"Bob\x00:Bob.5678\x00\x00"),
            ],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 2767),
                team_change(2, 433),
                team_guid_event(2767, guid_bytes),
                // no GUID mapping for 433
            ],
            guid_map: vec![],
        };
        // guid_map is normally populated by decode_raw; wire it up here to
        // mirror what decode_raw does, since this RawLog is built by hand.
        let mut raw = raw;
        raw.guid_map = crate::evtc::decode_guid_mappings(&raw.events);

        let enc = crate::model::resolve(&raw);
        let team_2767 = enc.teams.iter().find(|t| t.team_id == 2767).expect("team 2767 present");
        assert_eq!(team_2767.guid.as_deref(), Some("0102030405060708090a0b0c0d0e0f10"));
        let team_433 = enc.teams.iter().find(|t| t.team_id == 433).expect("team 433 present");
        assert_eq!(team_433.guid, None);
    }

    /// A statechange event carrying none of the payload any particular
    /// `sc::` constant cares about -- callers fill in only the field(s)
    /// their statechange actually uses (Phase B Task 8).
    fn base_state_event(time: u64, is_statechange: u8) -> RawEvent {
        RawEvent { time, src_agent: 0, dst_agent: 0, value: 0, buff_dmg: 0,
            overstack: 0, skillid: 0, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff: 0, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0, is_moving: 0,
            is_statechange, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }
    /// Writes the SERVER unix timestamp onto a `LOG_START` event's payload
    /// -- `value`, per `sc::LOG_START`'s doc comment (`buff_dmg` carries the
    /// local/recording-machine timestamp instead). The one place this field
    /// assignment appears in these tests.
    fn set_log_start_server_time(ev: &mut RawEvent, unix_seconds: u32) {
        ev.value = unix_seconds as i32;
    }
    fn resolve_encounter_from(events: Vec<RawEvent>) -> Encounter {
        let raw = RawLog {
            header: RawHeader { build: "".into(), revision: 1, boss_id: 1 },
            agents: vec![], skills: vec![], events, guid_map: vec![],
        };
        crate::model::resolve(&raw)
    }

    /// arcdps records a wall clock at log start. axilog defined the
    /// ordinal and never read it, which is why axibridge infers the start
    /// time from the .zevtc file's mtime -- wrong for any copied or
    /// restored file.
    #[test]
    fn extracts_the_log_start_wall_clock() {
        let mut ev = base_state_event(0, sc::LOG_START);
        set_log_start_server_time(&mut ev, 1_760_000_000);
        let enc = resolve_encounter_from(vec![ev]);
        assert_eq!(enc.started_at_unix, Some(1_760_000_000));
    }

    /// Absence is a real state -- a truncated or synthetic log may carry no
    /// LOG_START at all, and that must stay distinguishable from epoch
    /// zero.
    #[test]
    fn reports_absence_not_zero_without_a_log_start() {
        let enc = resolve_encounter_from(vec![]);
        assert_eq!(enc.started_at_unix, None);
    }
}

#[cfg(test)]
mod eotm_teardown_tests {
    use super::*;
    use crate::model::{Encounter, Player};
    use crate::evtc::{RawAgent, RawHeader};

    fn ev(addr: u64, sc_kind: u8, value: i32) -> RawEvent {
        RawEvent { time: 0, src_agent: addr, dst_agent: 0, value, buff_dmg: 0,
            overstack: 0, skillid: 0, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff: 0, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0,
            is_moving: 0, is_statechange: sc_kind, is_flanking: 0, is_shields: 0,
            is_offcycle: 0, pad: 0 }
    }

    fn player(addr: u64) -> Player {
        Player { team_id: None, agent_addr: addr, account: format!("A{addr}"), character: "C".into(),
            profession: "Thief".into(), elite_spec: "".into(), team: "".into(),
            subgroup: 1, in_squad: true, commander: false, marker: None,
            commander_tag: None, guild_id: None, agent_addrs: vec![addr] }
    }

    /// Regression: an Edge of the Mists map-transition at log teardown must
    /// not re-team the squad.
    ///
    /// Shape taken from the real capture `20260822-192239.zevtc`. The
    /// recorder and a SUBSET of the squad (only those still in tracking
    /// range at that instant) emit trailing `TEAM_CHANGE`s to `433` then
    /// `2543` *after* the fight, as the player zones out. Under the old
    /// last-write-wins rule `friendly_team` became `2543`, so only the
    /// agents carrying that trailing stamp stayed in `players` and the rest
    /// of the squad was emitted as the enemy team.
    #[test]
    fn eotm_post_fight_team_change_does_not_split_the_squad() {
        const SQUAD: u32 = 1282;
        const ENEMY: u32 = 886;
        let recorder = 0x7d0u64;
        // 6 squad members (incl. the recorder) + 4 enemies.
        let squad: Vec<u64> = vec![recorder, 2, 3, 4, 5, 6];
        let enemies: Vec<u64> = vec![101, 102, 103, 104];

        let mut events = vec![ev(recorder, sc::POINT_OF_VIEW, 0)];
        for &a in &squad { events.push(ev(a, sc::TEAM_CHANGE, SQUAD as i32)); }
        // Every squad member is in combat (statechange, so no iff edge):
        // an idle squad member would be dropped from the roster instead.
        for &a in &squad { events.push(ev(a, sc::ENTER_COMBAT, 0)); }
        for &a in &enemies { events.push(ev(a, sc::TEAM_CHANGE, ENEMY as i32)); }
        // Teardown: the recorder and only HALF the squad get re-stamped.
        for &a in &[recorder, 2, 3] {
            events.push(ev(a, sc::TEAM_CHANGE, 433));
            events.push(ev(a, sc::TEAM_CHANGE, 2543));
        }

        let agents: Vec<RawAgent> = squad.iter().chain(enemies.iter()).map(|&addr| {
            RawAgent { addr, prof: 5, is_elite: 1, toughness: 0, concentration: 0,
                healing: 0, hitbox_width: 0, condition: 0, hitbox_height: 0,
                name_raw: b"C\0A\0".to_vec() }
        }).collect();

        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents, skills: vec![], events, guid_map: vec![],
        };

        let (agent_team, recorded_by) = resolve_teams(&raw);
        assert_eq!(recorded_by, Some(recorder));
        assert_eq!(
            agent_team.get(&recorder).copied(),
            Some(SQUAD),
            "recorder must keep the team it FOUGHT on, not the one it zoned into",
        );

        let mut enc = Encounter { kind: "wvw".into(), pve: None, map: "".into(),
            duration_ms: 0, build: "".into(), revision: 1, recorded_by: None,
            teams: vec![], enemies: vec![], markers: vec![], ground_markers: vec![],
            tick_rate: None, objectives: Vec::new(), started_at_unix: None,
            log_start_ms: 0, map_id: None,
            // Enemy players carry no squad subgroup (`in_squad: false`).
            // This log has no combat events, so the affinity graph is
            // silent and the subgroup tag is the deciding evidence for any
            // agent the team ids would file as an enemy.
            players: squad.iter().map(|&a| player(a))
                .chain(enemies.iter().map(|&a| Player { in_squad: false, subgroup: 0, ..player(a) }))
                .collect() };
        apply(&mut enc, &raw);

        assert_eq!(enc.players.len(), squad.len(), "whole squad must stay friendly");
        assert_eq!(
            enc.enemies.iter().filter(|e| e.is_player).count(),
            enemies.len(),
            "no squad member may be emitted as an enemy",
        );
    }

    /// Team `0` is a placeholder, not a team: prefer any real id over it,
    /// but keep it when it is all an agent ever emits.
    #[test]
    fn team_zero_never_shadows_a_real_team_id() {
        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: vec![], skills: vec![],
            events: vec![
                ev(1, sc::TEAM_CHANGE, 0),
                ev(1, sc::TEAM_CHANGE, 1282),
                ev(2, sc::TEAM_CHANGE, 0),
            ],
            guid_map: vec![],
        };
        let (agent_team, _) = resolve_teams(&raw);
        assert_eq!(agent_team.get(&1).copied(), Some(1282));
        assert_eq!(agent_team.get(&2).copied(), Some(0));
    }

    /// `0` is not the only non-team value arcdps stamps before an agent's
    /// real team lands. Calibrated against 801 real WvW captures: 146
    /// squad members across 94 logs emit `1875` -- a value that is not any
    /// world's team id, and that shows up alongside friendly teams 2767,
    /// 433 AND 707 -- before their real `TEAM_CHANGE`. First-write-wins
    /// latched the sentinel and threw them onto the enemy roster.
    #[test]
    fn unresolvable_team_id_never_shadows_a_real_one() {
        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: vec![], skills: vec![],
            events: vec![
                // The real regression, reduced: agent 1 is squad member
                // `Caedeus` in `20260117-180458`.
                ev(1, sc::TEAM_CHANGE, 1875),
                ev(1, sc::TEAM_CHANGE, 2767),
                // An agent whose only id is the sentinel keeps it, exactly
                // as team `0` does -- we have nothing better to say.
                ev(2, sc::TEAM_CHANGE, 1875),
                // First-write-wins still governs among REAL ids: this is
                // the Edge of the Mists teardown the rule exists for, where
                // the recorder zones out and re-stamps every tracked agent.
                ev(3, sc::TEAM_CHANGE, 1282),
                ev(3, sc::TEAM_CHANGE, 433),
                ev(3, sc::TEAM_CHANGE, 2543),
            ],
            guid_map: vec![],
        };
        let (agent_team, _) = resolve_teams(&raw);
        assert_eq!(agent_team.get(&1).copied(), Some(2767), "sentinel must not shadow a real team");
        assert_eq!(agent_team.get(&2).copied(), Some(1875), "keep the sentinel when it is all we have");
        assert_eq!(agent_team.get(&3).copied(), Some(1282), "first-write-wins still governs real ids");
    }

    /// A combat row carrying arcdps's affinity byte: `iff == 0` says `src`
    /// and `dst` are on the same side, `1` says opposite sides. `value`
    /// must be non-zero for `affinity_partition` to count the row.
    fn iff_event(src: u64, dst: u64, iff: u8) -> RawEvent {
        RawEvent { time: 0, src_agent: src, dst_agent: dst, value: 100, buff_dmg: 0,
            overstack: 0, skillid: 1, src_instid: 0, dst_instid: 0,
            src_master_instid: 0, dst_master_instid: 0, iff, buff: 0, result: 0,
            is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0,
            is_moving: 0, is_statechange: 0, is_flanking: 0, is_shields: 0,
            is_offcycle: 0, pad: 0 }
    }

    fn player_sub(addr: u64, subgroup: u8) -> Player {
        Player { subgroup, in_squad: subgroup != 0, ..player(addr) }
    }

    fn wvw_encounter(players: Vec<Player>) -> Encounter {
        Encounter { kind: "wvw".into(), pve: None, map: "".into(),
            duration_ms: 0, build: "".into(), revision: 1, recorded_by: None,
            teams: vec![], enemies: vec![], markers: vec![], ground_markers: vec![],
            tick_rate: None, objectives: Vec::new(), started_at_unix: None,
            log_start_ms: 0, map_id: None, players }
    }

    fn player_agents(addrs: &[u64]) -> Vec<RawAgent> {
        addrs.iter().map(|&addr| RawAgent {
            addr, prof: 5, is_elite: 1, toughness: 0, concentration: 0,
            healing: 0, hitbox_width: 0, condition: 0, hitbox_height: 0,
            name_raw: b"C\0A\0".to_vec(),
        }).collect()
    }

    /// `resolve_teams`' prefer-a-real-id rule can only help an agent that
    /// emits a real id at some point. Across the 801-capture calibration
    /// set, 14 squad members in 13 logs emit `1875` and NOTHING else, so
    /// there is nothing to prefer -- and the friend/foe partition filed
    /// them onto the enemy roster with team `"unknown"`.
    ///
    /// The EVTC agent name block carries the squad subgroup, and arcdps
    /// fills it only for the recorder's own squad. That is independent
    /// evidence of membership, so the partition falls back to it when the
    /// team id says nothing at all.
    #[test]
    fn subgroup_tag_rescues_a_member_whose_only_team_id_is_unresolvable() {
        const SQUAD: u32 = 2767;
        const ENEMY: u32 = 886;
        let recorder = 1u64;
        let addrs = [recorder, 2, 101, 102];

        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: player_agents(&addrs), skills: vec![],
            events: vec![
                ev(recorder, sc::POINT_OF_VIEW, 0),
                ev(recorder, sc::TEAM_CHANGE, SQUAD as i32),
                // The regression: a squad member whose only stamp is the
                // sentinel.
                ev(2, sc::TEAM_CHANGE, 1875),
                // In combat (no iff edge), so it is not an idle member.
                ev(2, sc::ENTER_COMBAT, 0),
                ev(101, sc::TEAM_CHANGE, ENEMY as i32),
                // Same unresolvable id, but NO subgroup -- an enemy or a
                // non-squad ally. Nothing vouches for it, so it stays off
                // the squad roster.
                ev(102, sc::TEAM_CHANGE, 1875),
            ],
            guid_map: vec![],
        };

        let mut enc = wvw_encounter(vec![
            player_sub(recorder, 1), player_sub(2, 3),
            player_sub(101, 0), player_sub(102, 0),
        ]);
        apply(&mut enc, &raw);

        let squad_addrs: Vec<u64> = enc.players.iter().map(|p| p.agent_addr).collect();
        assert_eq!(squad_addrs, vec![recorder, 2], "the subgroup tag must rescue agent 2");
        let enemy_addrs: Vec<u64> = enc.enemies.iter().map(|e| e.id).collect();
        assert_eq!(enemy_addrs, vec![101, 102], "an untagged sentinel agent stays an enemy");

        let recorder_color = enc.players[0].team.clone();
        assert_ne!(recorder_color, "unknown");
        assert_eq!(
            enc.players[1].team, recorder_color,
            "a rescued member is on the recorder's team by the same evidence that rescued it",
        );
    }

    /// arcdps `20261018` stamps team 0 on every non-squad player. Enemies
    /// still trade foe-flagged events with the squad and are decided by
    /// the affinity graph; a 0-stamped player with no `iff` evidence at
    /// all is a non-squad ally and must not land on the enemy roster.
    #[test]
    fn zero_stamped_player_with_no_iff_evidence_is_an_ally() {
        const SQUAD: u32 = 707;
        let recorder = 1u64;
        let addrs = [recorder, 2, 101, 201];
        let mut events = vec![
            ev(recorder, sc::POINT_OF_VIEW, 0),
            ev(recorder, sc::TEAM_CHANGE, SQUAD as i32),
            ev(2, sc::TEAM_CHANGE, SQUAD as i32),
            ev(101, sc::TEAM_CHANGE, 0), // enemy, fights the squad
            ev(201, sc::TEAM_CHANGE, 0), // non-squad ally, never touches it
        ];
        for _ in 0..4 {
            events.push(iff_event(recorder, 101, 1));
            events.push(iff_event(101, 2, 1));
        }

        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20261018".into(), revision: 1, boss_id: 1 },
            agents: player_agents(&addrs), skills: vec![], events, guid_map: vec![],
        };
        let mut enc = wvw_encounter(vec![
            player_sub(recorder, 1), player_sub(2, 1), player_sub(101, 0), player_sub(201, 0),
        ]);
        apply(&mut enc, &raw);

        assert_eq!(
            enc.players.iter().map(|p| p.agent_addr).collect::<Vec<_>>(),
            vec![recorder, 2, 201],
            "a 0-stamped player nobody fought is an ally",
        );
        assert_eq!(enc.enemies.iter().map(|e| e.id).collect::<Vec<_>>(), vec![101]);
        let ally = enc.players.iter().find(|p| p.agent_addr == 201).unwrap();
        assert!(!ally.in_squad);
        assert_eq!(ally.team, enc.players[0].team, "an ally takes the recorder's colour");
    }

    /// `iff` outranks the subgroup tag (2026-08-28).
    ///
    /// The tag used to be treated as proof of squad membership, on the
    /// premise that arcdps fills it only for the recorder's own squad.
    /// `20260726-194109` disproves that: three agents carry an account AND
    /// a subgroup and are unambiguously enemies -- rank-title character
    /// names and hundreds of foe-flagged combat events against the squad.
    /// One had been a genuine squadmate in logs recorded earlier the same
    /// day, so the tag is stale roster state, not a live assertion.
    ///
    /// So where the affinity graph reaches an agent, it decides, and the
    /// tag does not get a vote.
    #[test]
    fn foe_flagged_events_outrank_a_stale_subgroup_tag() {
        const SQUAD: u32 = 2767;
        let recorder = 1u64;
        let addrs = [recorder, 2, 3];
        let mut events = vec![
            ev(recorder, sc::POINT_OF_VIEW, 0),
            ev(recorder, sc::TEAM_CHANGE, SQUAD as i32),
            ev(2, sc::TEAM_CHANGE, SQUAD as i32),
            // The stale tag: agent 3 is subgroup-tagged and stamps a real
            // team id that is not the recorder's -- exactly the shape the
            // old rule filed as a teardown artefact.
            ev(3, sc::TEAM_CHANGE, 433),
        ];
        // ...but the squad fights it, and arcdps flags every hit FOE.
        for _ in 0..8 {
            events.push(iff_event(recorder, 3, 1));
            events.push(iff_event(2, 3, 1));
        }
        // Agent 2 is a squadmate, and its events with the recorder say so.
        for _ in 0..4 {
            events.push(iff_event(recorder, 2, 0));
        }

        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: player_agents(&addrs), skills: vec![], events, guid_map: vec![],
        };
        let mut enc = wvw_encounter(vec![
            player_sub(recorder, 1), player_sub(2, 2), player_sub(3, 4),
        ]);
        apply(&mut enc, &raw);

        assert_eq!(
            enc.players.iter().map(|p| p.agent_addr).collect::<Vec<_>>(),
            vec![recorder, 2],
            "a subgroup-tagged agent the squad fights is an enemy, tag or not",
        );
        assert_eq!(enc.enemies.iter().map(|e| e.id).collect::<Vec<_>>(), vec![3]);
    }

    /// The Edge of the Mists residual (2026-08-28): a squad member whose
    /// FIRST `TEAM_CHANGE` is a real-but-wrong id.
    ///
    /// `is_real_team` cannot filter this the way it filters `0` and `1875`
    /// -- `2543` names an actual team -- so first-write-wins latches it and
    /// the id-equality partition threw 40 squad members across 7 captures
    /// onto the enemy roster. Worse, `2543` is RED while the recorder's
    /// `1282` is blue, so they were painted with the enemy's colour too.
    /// `iff` recovers them: they trade friend-flagged events with the squad
    /// throughout.
    #[test]
    fn friendly_iff_rescues_a_member_stamped_onto_a_real_but_wrong_team() {
        const SQUAD: u32 = 1282; // blue
        const SPAWN_IN: u32 = 2543; // red, and NOT the team anyone fought
        const ENEMY: u32 = 886; // red, the real opposition
        let recorder = 1u64;
        let addrs = [recorder, 2, 101];
        let mut events = vec![
            ev(recorder, sc::POINT_OF_VIEW, 0),
            ev(recorder, sc::TEAM_CHANGE, SQUAD as i32),
            ev(2, sc::TEAM_CHANGE, SPAWN_IN as i32),
            ev(2, sc::TEAM_CHANGE, SQUAD as i32),
            ev(101, sc::TEAM_CHANGE, ENEMY as i32),
        ];
        for _ in 0..6 {
            events.push(iff_event(recorder, 2, 0));
            events.push(iff_event(recorder, 101, 1));
            events.push(iff_event(2, 101, 1));
        }

        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: player_agents(&addrs), skills: vec![], events, guid_map: vec![],
        };
        let mut enc = wvw_encounter(vec![
            player_sub(recorder, 1), player_sub(2, 3), player_sub(101, 0),
        ]);
        apply(&mut enc, &raw);

        assert_eq!(
            enc.players.iter().map(|p| p.agent_addr).collect::<Vec<_>>(),
            vec![recorder, 2],
            "the spawn-in stamp must not exile a squad member",
        );
        assert_eq!(enc.enemies.iter().map(|e| e.id).collect::<Vec<_>>(), vec![101]);
        let recorder_color = enc.players[0].team.clone();
        assert_eq!(recorder_color, "blue");
        assert_eq!(
            enc.players[1].team, recorder_color,
            "a rescued member takes the recorder's colour, not the red its stray id resolves to",
        );
    }

    /// A squad member the affinity graph cannot reach -- in combat but never
    /// trading an event with another player (graph degree 0; 9 of the 40
    /// exiles). No `iff` evidence exists in either direction, so the
    /// subgroup tag is all there is, and it gets the vote it does not get
    /// above. (A member with no combat at all is dropped from the roster
    /// outright: see `combat_participants`.)
    #[test]
    fn subgroup_tag_rescues_a_member_with_no_combat_evidence() {
        const SQUAD: u32 = 1282;
        const SPAWN_IN: u32 = 2543;
        let recorder = 1u64;
        let addrs = [recorder, 2, 101];
        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: player_agents(&addrs), skills: vec![],
            events: vec![
                ev(recorder, sc::POINT_OF_VIEW, 0),
                ev(recorder, sc::TEAM_CHANGE, SQUAD as i32),
                // Tagged, stamped onto a real-but-wrong id, and it never
                // trades an event with a player: nothing but the tag can
                // save it.
                ev(2, sc::TEAM_CHANGE, SPAWN_IN as i32),
                ev(2, sc::ENTER_COMBAT, 0),
                // Untagged and equally idle: nothing vouches for it.
                ev(101, sc::TEAM_CHANGE, SPAWN_IN as i32),
            ],
            guid_map: vec![],
        };
        let mut enc = wvw_encounter(vec![
            player_sub(recorder, 1), player_sub(2, 3), player_sub(101, 0),
        ]);
        apply(&mut enc, &raw);

        assert_eq!(
            enc.players.iter().map(|p| p.agent_addr).collect::<Vec<_>>(),
            vec![recorder, 2],
        );
        assert_eq!(enc.enemies.iter().map(|e| e.id).collect::<Vec<_>>(), vec![101]);
    }

    /// The dynamic CBTS_WVWTEAMS event is the log's own source of truth for
    /// which ids are real, so an id it names counts as real even when the
    /// static colour table has never heard of it.
    #[test]
    fn dynamic_wvw_teams_ids_count_as_real() {
        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: vec![], skills: vec![],
            events: vec![
                super::tests::wvw_teams_event(9001, 9002, 9003),
                ev(1, sc::TEAM_CHANGE, 1875),
                ev(1, sc::TEAM_CHANGE, 9002),
                // ...and first-write-wins holds among ids it names.
                ev(2, sc::TEAM_CHANGE, 9001),
                ev(2, sc::TEAM_CHANGE, 9003),
            ],
            guid_map: vec![],
        };
        let (agent_team, _) = resolve_teams(&raw);
        assert_eq!(agent_team.get(&1).copied(), Some(9002));
        assert_eq!(agent_team.get(&2).copied(), Some(9001));
    }
}

#[cfg(test)]
mod map_name_tests {
    use super::*;
    use crate::evtc::RawHeader;
    use crate::model::Encounter;

    /// `encounter.map` after `apply` on a log whose only event is the
    /// MAP_ID statechange carrying `map_id` in `src_agent`.
    fn map_for(map_id: u32) -> String {
        let raw = crate::evtc::RawLog {
            header: RawHeader { build: "20260101".into(), revision: 1, boss_id: 1 },
            agents: vec![], skills: vec![], guid_map: vec![],
            events: vec![RawEvent { time: 0, src_agent: map_id as u64, dst_agent: 0, value: 0,
                buff_dmg: 0, overstack: 0, skillid: 0, src_instid: 0, dst_instid: 0,
                src_master_instid: 0, dst_master_instid: 0, iff: 0, buff: 0, result: 0,
                is_activation: 0, is_buffremove: 0, is_ninety: 0, is_fifty: 0,
                is_moving: 0, is_statechange: sc::MAP_ID, is_flanking: 0, is_shields: 0,
                is_offcycle: 0, pad: 0 }],
        };
        let mut enc = Encounter { kind: "wvw".into(), pve: None, map: "".into(),
            duration_ms: 0, build: "".into(), revision: 1, recorded_by: None,
            teams: vec![], enemies: vec![], markers: vec![], ground_markers: vec![],
            tick_rate: None, objectives: Vec::new(), started_at_unix: None,
            log_start_ms: 0, map_id: None, players: vec![] };
        apply(&mut enc, &raw);
        assert_eq!(enc.map_id, Some(map_id));
        enc.map
    }

    #[test]
    fn every_gw2ei_wvw_map_id_has_a_name() {
        assert_eq!(map_for(38), "Eternal Battlegrounds");
        assert_eq!(map_for(95), "Green Alpine Borderlands");
        assert_eq!(map_for(96), "Blue Alpine Borderlands");
        assert_eq!(map_for(968), "Edge of the Mists");
        assert_eq!(map_for(1099), "Red Desert Borderlands");
        // Named by GW2EI's `MapIDs.cs` but without replay geometry.
        assert_eq!(map_for(899), "Obsidian Sanctum");
        assert_eq!(map_for(1315), "Armistice Bastion");
    }

    #[test]
    fn named_maps_without_geometry_stay_out_of_the_geometry_table() {
        assert!(maps::map_def(899).is_none());
        assert!(maps::map_def(1315).is_none());
    }

    #[test]
    fn unknown_map_ids_fall_back_to_world_vs_world() {
        assert_eq!(map_for(0), "World vs World");
        assert_eq!(map_for(1234), "World vs World");
    }
}
