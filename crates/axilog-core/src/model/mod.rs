use crate::evtc::{RawLog, RawAgent};

#[derive(Debug, Clone, PartialEq)]
pub enum AgentKind { Player, Npc, Gadget }

#[derive(Debug, Clone)]
pub struct Player { pub agent_addr: u64, pub account: String, pub character: String,
    pub profession: String, pub elite_spec: String, pub team: String,
    /// The raw arcdps WvW team id behind [`Self::team`], when the log
    /// recorded one. Two teams the colour table cannot place both read
    /// `team == "unknown"`; this keeps them apart, and apart from no team.
    pub team_id: Option<u32>,
    pub subgroup: u8, pub in_squad: bool, pub commander: bool,
    /// The player's current squad marker (Task 7, M2 -- `CBTS_MARKER`), by
    /// resolved name (e.g. `"arrow"`) or, when the marker's GUID isn't one
    /// of the known squad-marker GUIDs, its raw hex GUID. `None` when no
    /// marker is currently assigned (or the log has no `CBTS_MARKER`
    /// events at all). See `crate::wvw::markers`.
    pub marker: Option<String>,
    /// The commander tag's colour/variant (incl. cat tags), when this
    /// player currently has one assigned -- `CBTS_MARKER` with `buff == 1`
    /// (Task 7, M2, arcdps-dev guidance item 5). Kept alongside `commander`
    /// above (which stays a plain presence bool for compatibility);
    /// `commander_tag` is the native-only richer form. `None` when the
    /// player never held a commander tag anywhere in the log.
    ///
    /// M4 post-rework EI-parity fix: prefers a still-open commander-tag
    /// instance (sharpest "who's commander right now"), but falls back to
    /// the most recent one ever observed even if since removed with no
    /// reassignment -- matching GW2EI's own `Player.IsCommander`/
    /// `hasCommanderTag`, which is "was this player EVER assigned a
    /// commander-tag marker in the log" rather than "is one still open at
    /// the log's last event". See `wvw::markers::MarkerResolution::
    /// ever_commander`'s doc comment for the real-log finding that drove
    /// this.
    pub commander_tag: Option<CommanderTag>,
    /// Guild GUID from `CBTS_GUILD`, uppercase dash-separated, or `None`
    /// when the log carries no guild row for any of this account's addrs
    /// (MEIGAP Task 3c). This is GW2EI's `players[].guildID` verbatim,
    /// including the all-zero GUID an unrepresented player reports -- see
    /// `crate::wvw::guilds` for the byte permutation and why no external
    /// data is needed.
    pub guild_id: Option<String>,
    /// Every raw agent addr observed for this account (relogs / build
    /// swaps each get a new addr from arcdps). `agent_addr` above is the
    /// representative; this always contains at least that value.
    pub agent_addrs: Vec<u64> }
#[derive(Debug, Clone)]
pub struct Enemy { pub id: u64, pub instid: u16, pub name: String,
    pub team: String,
    /// The raw arcdps WvW team id behind [`Self::team`]; see
    /// [`Player::team_id`].
    pub team_id: Option<u32>,
    pub is_player: bool,
    /// The enemy's current squad marker, mirroring `Player::marker` (Task
    /// 7, M2). Enemy commanders don't get a `commander_tag` breakdown --
    /// only `Player` does, per the Task 7 brief.
    pub marker: Option<String>,
    /// The enemy PLAYER's base profession / elite specialization, mirroring
    /// `Player::profession` / `Player::elite_spec` (MENEMYPROF).
    ///
    /// `None` for NPCs and gadgets, which have no profession concept at all
    /// -- hence `Option`, where `Player`'s equivalents are plain `String`s
    /// that are merely EMPTY when unresolved. An enemy player whose
    /// `prof`/`is_elite` pair `profession_name` cannot name still gets
    /// `Some("")` for that field, exactly as a squad player would, so "not a
    /// player" stays distinguishable from "a player whose spec we failed to
    /// resolve". An unnamed elite spec is `Some("")` and NEVER the spec id
    /// rendered as a string -- see `profession_name`'s closing comment.
    ///
    /// These come from the agent table's `prof`/`is_elite` columns, which
    /// arcdps populates for enemy players just as it does for squad members;
    /// `wvw::apply` reclassifies those agents from `players` into `enemies`
    /// and carries both fields across. Before MENEMYPROF they were dropped
    /// on that hop, which left the whole enemy roster class-less: an enemy
    /// player's spec survived only inside the WvW rank title `name` string
    /// (e.g. `"Mithril Scout"`), and every consumer that grouped enemies by
    /// class charted rank titles instead.
    pub profession: Option<String>,
    /// See [`Enemy::profession`].
    pub elite_spec: Option<String>,
    /// Every raw agent addr folded into this enemy. For NPCs/gadgets this is
    /// always exactly `[id]` (distinct spawns are distinct, never deduped).
    /// For enemy players relogging under the same account (Task 4, M2), this
    /// holds every one of that account's raw addrs; `id` is the
    /// representative. Analysis uses this so damage against any of the
    /// account's addrs (not just the representative) is still counted.
    pub agent_addrs: Vec<u64> }
/// A player's resolved commander-tag colour/variant (Task 7, M2). See
/// `crate::wvw::markers::COMMANDER_TAG_VARIANTS`.
#[derive(Debug, Clone, PartialEq)]
pub struct CommanderTag {
    pub variant: String,
    pub guid: String,
    /// Terminated, half-open `[tag-on, tag-off)` windows in **arcdps
    /// session time** milliseconds -- the same base as
    /// `MarkerAssignment::time_ms`, NOT log-relative: these are raw event
    /// timestamps, so they are not comparable against `duration_ms` and
    /// must not be clipped to `[0, duration_ms]`. Rebase by the log's `t0`
    /// -- [`Encounter::log_start_ms`], which is carried alongside these
    /// values precisely so this is possible from a serialized encounter
    /// (see `analysis::distance` for the in-process equivalent) -- if you
    /// want encounter-relative values. Merged and sorted across
    /// every raw addr this player owns (relogs/build-swaps can each carry
    /// their own commander-tag instances -- see
    /// `wvw::markers::MarkerResolution::commander_segments`). Literal
    /// per-instance segments, no coverage threshold, no log-end fallback
    /// beyond a genuinely still-open instance -- see that field's doc
    /// comment for the full GW2EI-sourced rationale. Can be empty even
    /// though `commander_tag` is `Some`: that happens only if
    /// `final_commander_tag` fell back to `ever_commander` for an addr
    /// whose segment collection (a separate pass, same source events)
    /// somehow produced nothing for it -- practically never, but callers
    /// should treat empty here as "no resolved windows", not "never
    /// commanded".
    pub segments: Vec<(u64, u64)>,
}
/// One `CBTS_MARKER` assignment (not removal) event, resolved to a display
/// name (Task 7, M2). `Encounter.markers` holds every one observed in the
/// log, across all agents (squad, enemy, and NPC/gadget alike -- arcdps
/// doesn't restrict `CBTS_MARKER` to squad members).
#[derive(Debug, Clone, PartialEq)]
pub struct MarkerAssignment { pub agent_addr: u64, pub marker: String, pub time_ms: u64 }
/// One ground-placed squad marker, from `CBTS_SQUADMARKER` (statechange 53).
///
/// Unlike [`MarkerAssignment`] this is attached to a POSITION, not an agent:
/// it is the commander dropping a shape on the terrain. Windows are
/// half-open `[start_ms, end_ms)` in **arcdps session time**, the same base
/// as [`CommanderTag::segments`]; `end_ms` is `None` for a marker still
/// placed when the log ends.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundMarker {
    /// 0..=7, GW2EI's `SquadMarkerIndex` order.
    pub index: u8,
    /// `"arrow"`, `"circle"`, ... -- the same lowercase names
    /// `crate::wvw::markers::SQUAD_MARKER_NAMES` uses for the overhead
    /// variants, so a consumer can share one icon lookup.
    pub name: String,
    /// World inches, the same space replay positions use.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub start_ms: u64,
    pub end_ms: Option<u64>,
}
/// Server tick-rate telemetry derived from `CBTS_TICK` (Task 7, M2,
/// arcdps-dev guidance item 7). See
/// `crate::wvw::markers::resolve_tick_rate` for the derivation and its
/// caveats.
#[derive(Debug, Clone, PartialEq)]
pub struct TickRate { pub avg: f64, pub min: f64, pub per_second: Vec<f64> }
#[derive(Debug, Clone)]
pub struct Team {
    pub color: String,
    pub team_id: u32,
    /// Stable content GUID for this team id, when a `CBTS_IDTOGUID` (TEAM
    /// content type) mapping was present in the log (Task 2b). Lowercase
    /// hex, no dashes. `None` for logs without the event (arcdps builds
    /// before it existed, or a team id with no GUID mapping emitted).
    pub guid: Option<String>,
    /// The WvW SHARD this team's world is playing from, when the log
    /// carries a `CBTS_WVWTEAMS` event (MOBJ). Distinct from `team_id`: the
    /// team id identifies the colour side within this match, the shard id
    /// identifies the server/world instance. `None` for logs recorded
    /// before arcdps emitted the event, and for any team colour the event
    /// does not name (an id resolved only by the static fallback table).
    pub shard_id: Option<u32>,
}
#[derive(Debug, Clone)]
pub struct Encounter {
    /// The encounter category: `"wvw"`, or one of GW2EI's PvE
    /// `LogCategory` slugs (`"raid_wing"`, `"fractal"`, `"raid_encounter"`,
    /// `"golem"`, `"story"`, `"open_world"`, `"convergence"`,
    /// `"unknown_encounter"`, `"unknown"`) -- see
    /// [`crate::pve::Identity::kind`].
    ///
    /// This was hardcoded `"wvw"` for every log until PvE encounter
    /// identification landed, which is why several consumers still read it
    /// as a two-state "WvW or not": `crate::analysis::damage_mods::
    /// ModeContext::from_encounter` and `axilog_schema`'s `ei_targets`
    /// both branch on it, and both were written when `"wvw"` was the only
    /// value they could ever see.
    pub kind: String,
    /// WvW map display name. EMPTY for a PvE log: [`Self::map_id`] is
    /// still the real instance's map id, but this project has no id->name
    /// table for PvE maps, and the WvW fallback string ("World vs World")
    /// would be an outright lie on a raid log -- which is exactly the bug
    /// PvE identification fixed. The fight's name lives in
    /// [`Self::pve`]'s [`crate::pve::Identity::name`] instead.
    pub map: String,
    /// PvE encounter identity -- name, category, success, boss agents --
    /// or `None` for a WvW log (and for a log with no trigger id at all).
    /// See [`crate::pve::identify`], which is the only thing that fills it.
    pub pve: Option<crate::pve::Identity>,
    pub duration_ms: u64,
    /// The raw `CBTS_MAPID` (`sc::MAP_ID`) `src_agent` value that `map` is
    /// the display name for. Carried alongside the name rather than instead
    /// of it because the two answer different questions: the name is for
    /// people, the id is the join key into per-map geometry
    /// ([`crate::wvw::maps::map_def`]) and into any consumer's own map
    /// tables. `None` when the log has no MAP_ID event -- which must stay
    /// distinguishable from map id 0, the same argument
    /// [`Self::started_at_unix`] makes for epoch zero.
    pub map_id: Option<u32>,
    pub build: String, pub revision: u8, pub recorded_by: Option<String>,
    pub teams: Vec<Team>, pub players: Vec<Player>, pub enemies: Vec<Enemy>,
    /// Every `CBTS_MARKER` assignment observed in the log, in stream order
    /// (Task 7, M2). Empty when the log has no marker events.
    pub markers: Vec<MarkerAssignment>,
    /// Ground-placed squad markers, from `CBTS_SQUADMARKER`. Distinct from
    /// `markers` above, which is agent-attached.
    pub ground_markers: Vec<GroundMarker>,
    /// Tick-rate telemetry from `CBTS_TICK` (Task 7, M2), `None` when the
    /// log has fewer than two such events.
    pub tick_rate: Option<TickRate>,
    /// Per-objective WvW ownership timelines from `CBTS_WVWOBJECTIVESTATUS`
    /// (MOBJ), in first-seen order. Lives here rather than on `Metrics`
    /// because it is encounter metadata parsed straight from the raw log,
    /// exactly like `markers`/`teams`/`tick_rate` above -- all four are
    /// filled by `crate::wvw::apply`. Empty for non-WvW logs, for logs
    /// predating the event, and for logs whose objectives are all absent
    /// from `wvw::objectives::OBJECTIVES`.
    pub objectives: Vec<crate::wvw::objectives::ObjectiveStatus>,
    /// Wall-clock log start, seconds since the epoch, from arcdps's
    /// `CBTS_SQCOMBATSTART`/`sc::LOG_START` -- see that constant's doc
    /// comment for the payload citation trail. `None` when the log carries
    /// no such event (a truncated or synthetic log), which must stay
    /// distinguishable from epoch zero -- the reason this isn't a bare
    /// `u64` defaulting to 0. Phase B Task 8: replaces axibridge's
    /// `.zevtc`-mtime inference, which is wrong for any copied or restored
    /// file.
    pub started_at_unix: Option<u64>,
    /// The log's `t0`: the arcdps **session time** of the first event, i.e.
    /// [`crate::evtc::RawLog::log_start_ms`]. Zero for a log with no events.
    ///
    /// Every duration and timestamp this crate hands a consumer is
    /// log-relative EXCEPT two, both of which are raw event times passed
    /// through deliberately: [`MarkerAssignment::time_ms`] and
    /// [`CommanderTag::segments`]. Their doc comments say to "rebase by the
    /// log's `t0`" -- this field is that `t0`, carried so a consumer holding
    /// only the serialized encounter can actually do it. Without it those
    /// two fields are uninterpretable outside this process: session time has
    /// no fixed origin, so the values are not comparable against
    /// `duration_ms`, against each other across logs, or against anything at
    /// all.
    ///
    /// Not `Option`: unlike [`Self::started_at_unix`] (a wall-clock reading
    /// that a truncated log may genuinely lack) `t0` is defined for every
    /// log, and 0 is its honest value for one with no events.
    pub log_start_ms: u64 }

pub fn agent_kind(a: &RawAgent) -> AgentKind {
    if a.is_elite != 0xffff_ffff { AgentKind::Player }
    else if (a.prof >> 16) == 0xffff { AgentKind::Gadget }
    else { AgentKind::Npc }
}

pub fn profession_name(prof: u32, is_elite: u32) -> (String, String) {
    // Core professions by prof code.
    let base = match prof {
        1 => "Guardian", 2 => "Warrior", 3 => "Engineer", 4 => "Ranger",
        5 => "Thief", 6 => "Elementalist", 7 => "Mesmer", 8 => "Necromancer",
        9 => "Revenant", _ => "",
    };
    let base = if base.is_empty() { prof.to_string() } else { base.to_string() };

    // Elite specializations keyed by GW2 API specialization id (`is_elite`),
    // covering HoT/PoF/EoD/SotO plus specs observed beyond that era in the
    // calibration fixture (73/75/80/81 — see fixtures/wvw-small.ei.json /
    // `professions_match_ei_golden`, which verified these against EI's
    // golden `profession` field for the same accounts) and the 74/76/77/78/79
    // tail named by elimination (see `post_soto_specs_are_named_by_profession`).
    //
    // An id missing from this table does not read as "unknown" downstream: it
    // reads as the BASE profession, so a Conduit renders as a plain
    // "Revenant". Audit this table against a fresh capture whenever a new
    // expansion ships — the failure is silent and looks like correct data.
    let spec = if is_elite == 0 {
        String::new()
    } else {
        match is_elite {
            5 => "Druid",           // Ranger (HoT)
            7 => "Daredevil",       // Thief (HoT)
            18 => "Berserker",      // Warrior (HoT)
            27 => "Dragonhunter",   // Guardian (HoT)
            34 => "Reaper",         // Necromancer (HoT)
            40 => "Chronomancer",   // Mesmer (HoT)
            43 => "Scrapper",       // Engineer (HoT)
            48 => "Tempest",        // Elementalist (HoT)
            52 => "Herald",         // Revenant (HoT)
            55 => "Soulbeast",      // Ranger (PoF)
            56 => "Weaver",         // Elementalist (PoF)
            57 => "Holosmith",      // Engineer (PoF)
            58 => "Deadeye",        // Thief (PoF)
            59 => "Mirage",         // Mesmer (PoF)
            60 => "Scourge",        // Necromancer (PoF)
            61 => "Spellbreaker",   // Warrior (PoF)
            62 => "Firebrand",      // Guardian (PoF)
            63 => "Renegade",       // Revenant (PoF)
            64 => "Harbinger",      // Necromancer (EoD)
            65 => "Willbender",     // Guardian (EoD)
            66 => "Virtuoso",       // Mesmer (EoD)
            67 => "Catalyst",       // Elementalist (EoD)
            68 => "Bladesworn",     // Warrior (EoD)
            69 => "Vindicator",     // Revenant (EoD)
            70 => "Mechanist",      // Engineer (EoD)
            71 => "Specter",        // Thief (EoD)
            72 => "Untamed",        // Ranger (SotO)
            73 => "Troubadour",     // Mesmer (post-SotO; fixture-verified)
            74 => "Paragon",        // Warrior (post-SotO; fixture-verified,
                                    // M15 Task 2): the local post-rework
                                    // capture has exactly one unmapped
                                    // elite id on a Warrior (74) and EI's
                                    // export for that log reports exactly
                                    // one Warrior spec we did not name,
                                    // "Paragon" -- same by-elimination
                                    // method used for 73/75/80/81 above.
                                    // EI's own `Spec.Paragon` is grouped
                                    // under Warrior in
                                    // `ParserIcons.BaseResProfIcons`.
            75 => "Amalgam",        // Engineer (post-SotO; fixture-verified)
            76 => "Ritualist",      // Necromancer (post-SotO; fixture-verified,
                                    // MENEMYPROF). Identified more strongly
                                    // than the by-elimination entries above:
                                    // the post-rework capture's sole
                                    // spec-76 agent and EI's sole
                                    // "Ritualist pl-2533" target are the
                                    // SAME actor -- instid 2533 on both
                                    // sides -- so this is a direct join, not
                                    // a count match. The base profession is
                                    // Necromancer per that agent's arcdps
                                    // `prof` field.
            77 => "Antiquary",      // Thief (post-SotO; fixture-verified)
            78 => "Galeshot",       // Ranger (post-SotO; fixture-verified)
            79 => "Conduit",        // Revenant (post-SotO; fixture-verified).
                                    // 77/78/79 are the tail of the same
                                    // batch as 73-76/80/81 and were named
                                    // together, by the same elimination:
                                    // Thief, Ranger and Revenant were the
                                    // only professions still lacking a
                                    // post-SotO spec, and Antiquary,
                                    // Galeshot and Conduit the only unplaced
                                    // names. Each id's BASE profession is
                                    // read straight off the agent table --
                                    // Thief/77 and Revenant/79 in
                                    // `fixtures/wvw-small.anon.zevtc`,
                                    // Ranger/78 and Revenant/79 in
                                    // axibridge's
                                    // `testdata/20260117-175120.zevtc` -- so
                                    // only the name, not the profession, is
                                    // inferred. `icons.rs` groups its
                                    // catalog by profession and already
                                    // files these three names under exactly
                                    // those professions.
            80 => "Evoker",         // Elementalist (post-SotO; fixture-verified)
            81 => "Luminary",       // Guardian (post-SotO; fixture-verified)
            _ => "",
        }
        .to_string()
    };
    // An elite-spec id the table above does not name stays EMPTY rather than
    // degrading to the id rendered as a string. `elite_spec` is a display
    // name everywhere it is consumed -- the EI adapter's `profession` field
    // is `elite_spec` when non-empty else `profession`, and axibridge's
    // class-breakdown panels do the same -- so a numeric fallback puts "79"
    // where a class name belongs, which is worse than the true, less
    // specific "Revenant". `base` above keeps its numeric fallback because
    // an unknown base profession has nothing truer to fall back TO.
    //
    // Naming a new spec is a deliberate, evidence-backed act (see the
    // by-elimination and instid-join provenance on 73-76/80/81), never a
    // guess; ids 77 and 79 are live in the committed fixture and still
    // unnamed for exactly that reason.
    (base, spec)
}

/// Strips the leading `:` arcdps writes in front of every account name.
///
/// The agent name buffer is `character \0 account \0 subgroup \0`, and the
/// account field arrives from the game as `:Name.1234`. That colon is a
/// wire-format artifact, not part of the account: Elite Insights strips it,
/// every GW2 API and every player-facing surface spells the account without
/// it, and shipping it through made account names render as `:Name.1234` in
/// downstream consumers.
///
/// This is the ONE place a `Player.account` is built from raw bytes, so it is
/// the one place the strip belongs. `RawAgent::name_parts` deliberately stays
/// verbatim — it reports what the file says, and `anonymize` rewrites that
/// same buffer and must keep the colon it found there.
///
/// The prefix is constant across every account, so removing it cannot merge
/// two distinct accounts and leaves every account-keyed fold intact. An
/// account that is *only* a colon is left alone rather than emptied, because
/// an empty account means "anonymized enemy" to `wvw::dedupe_players`.
fn normalize_account(raw: &str) -> String {
    match raw.strip_prefix(':') {
        Some(rest) if !rest.is_empty() => rest.to_string(),
        _ => raw.to_string(),
    }
}

impl Encounter {
    /// Whether `enemy` belongs in Elite Insights' `targets[]` for this
    /// encounter -- the enemies the fight is ABOUT, as opposed to
    /// [`Self::enemies`], which is every hostile agent in the log.
    ///
    /// GW2EI picks this per `LogLogic`, so there is no one rule; these are
    /// the two this project implements:
    ///
    /// - **WvW** -- enemy PLAYERS. NPCs in a WvW log are guards, dolyaks
    ///   and siege, none of which are the point (MROSTER).
    /// - **PvE** -- the trigger species, from
    ///   [`crate::pve::Identity::target_addrs`]. A raid instance is mostly
    ///   ambient NPCs: the committed Gorseval fixture carries 265 enemies,
    ///   of which one is Gorseval.
    ///
    /// This exists as ONE function because it had been written twice, and
    /// the two copies disagreed the moment PvE kinds became possible:
    /// `axilog_schema::build_report`'s `ei_targets` gated on
    /// `kind != "wvw"`, while `v1::entities`' `SourceOrder` filtered on
    /// `is_player` with no gate at all -- and `axilog_ei` reads the LENGTH
    /// from one and the ROWS from the other, so a disagreement between them
    /// renders as an empty `targets[]` rather than as any error.
    pub fn is_ei_target(&self, enemy: &Enemy) -> bool {
        match &self.pve {
            None => enemy.is_player,
            Some(pve) => pve.target_addrs.contains(&enemy.id),
        }
    }
}

pub fn resolve(raw: &RawLog) -> Encounter {
    let mut players = Vec::new();
    let mut enemies = Vec::new();
    for a in &raw.agents {
        match agent_kind(a) {
            AgentKind::Player => {
                let (character, raw_account, sub) = a.name_parts();
                let account = normalize_account(&raw_account);
                let (profession, elite_spec) = profession_name(a.prof, a.is_elite);
                players.push(Player { team_id: None,
                    agent_addr: a.addr, account, character, profession, elite_spec,
                    team: String::new(), subgroup: sub.unwrap_or(0),
                    // GW2 squad subgroups are 1-15, so a friendly player
                    // with no subgroup in the agent name buffer is not in
                    // the squad -- GW2EI's `_nonSquadFriendlies`, which it
                    // reports as `notInSquad: true`. Calibrated against the
                    // EI reference by `in_squad_matches_ei_golden_not_in_squad`.
                    //
                    // This was hardcoded `true` until MFRIENDLY, which made
                    // `notInSquad` uniformly false in `--format ei-json` (so
                    // no consumer could split pugs from the squad), left the
                    // 1.0 format's `Role::FriendlyPlayer` unreachable, and
                    // let every "squad" aggregate silently include pugs.
                    in_squad: sub.unwrap_or(0) != 0,
                    commander: false, marker: None, commander_tag: None, guild_id: None,
                    agent_addrs: vec![a.addr],
                });
            }
            _ => {
                let (name, _, _) = a.name_parts();
                // NPCs and gadgets: no profession concept -- see
                // `Enemy::profession`. Enemy PLAYERS never reach this arm;
                // `agent_kind` classifies them as `AgentKind::Player` above,
                // and `wvw::apply` is what later moves them into `enemies`
                // (carrying their profession with them).
                enemies.push(Enemy { team_id: None, id: a.addr, instid: 0, name,
                    team: String::new(), is_player: false, marker: None,
                    profession: None, elite_spec: None,
                    agent_addrs: vec![a.addr] });
            }
        }
    }
    let duration_ms = raw.events.last().map(|e| e.time).unwrap_or(0)
        .saturating_sub(raw.log_start_ms());
    // Encounter identity BEFORE `wvw::apply`, because `kind` decides
    // whether that pass's map-name result is meaningful at all. Everything
    // else `apply` does -- teams, commander tags, markers, tick rate,
    // player dedupe -- is as load-bearing on a raid log as on a WvW one, so
    // it still runs unconditionally.
    let pve = crate::pve::identify(raw);
    let mut enc = Encounter {
        kind: pve.as_ref().map(|p| p.kind).unwrap_or("wvw").into(),
        map: "World vs World".into(),
        pve,
        duration_ms,
        build: raw.header.build.clone(), revision: raw.header.revision,
        recorded_by: None, teams: Vec::new(), players, enemies,
        markers: Vec::new(), ground_markers: Vec::new(),
        tick_rate: None, objectives: Vec::new(), started_at_unix: None, map_id: None,
        log_start_ms: raw.log_start_ms(),
    };
    crate::wvw::apply(&mut enc, raw);
    // `wvw::apply` resolves `map` from the MAP_ID event against the WvW map
    // table, and falls back to the literal "World vs World" for any id that
    // table does not know -- which is EVERY PvE map. Clearing it here is
    // what keeps a Spirit Vale log from claiming to be a WvW borderland;
    // `map_id` survives, so a consumer with its own PvE map table can still
    // name it.
    if enc.pve.is_some() {
        enc.map = String::new();
    }
    enc
}

#[cfg(test)]
mod tests {
    use crate::evtc::{RawLog, RawHeader, RawAgent, RawEvent, sc};
    use super::{normalize_account, resolve};
    fn agent(addr: u64, is_elite: u32, name: &[u8]) -> RawAgent {
        RawAgent { addr, prof: 5, is_elite,
            toughness:0, concentration:0, healing:0, hitbox_width:0,
            condition:0, hitbox_height:0, name_raw: name.to_vec() }
    }
    fn team_change(addr: u64, team: u32) -> RawEvent {
        RawEvent { time:0, src_agent:addr, dst_agent:0, value: team as i32, buff_dmg:0,
            overstack:0, skillid:0, src_instid:0, dst_instid:0,
            src_master_instid:0, dst_master_instid:0, iff:0, buff:0, result:0,
            is_activation:0, is_buffremove:0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: sc::TEAM_CHANGE, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }
    fn point_of_view(addr: u64) -> RawEvent {
        RawEvent { time:0, src_agent:addr, dst_agent:0, value:0, buff_dmg:0,
            overstack:0, skillid:0, src_instid:0, dst_instid:0,
            src_master_instid:0, dst_master_instid:0, iff:0, buff:0, result:0,
            is_activation:0, is_buffremove:0, is_ninety: 0, is_fifty: 0, is_moving: 0, is_statechange: sc::POINT_OF_VIEW, is_flanking: 0, is_shields: 0, is_offcycle: 0, pad: 0 }
    }
    #[test]
    fn unmapped_elite_spec_falls_back_to_the_base_profession() {
        // An elite-spec id this project's table does not name. The spec name
        // must degrade to EMPTY, not to the id rendered as a string. Every
        // consumer treats `elite_spec` as a display name and falls back to
        // `profession` when it is blank, so an unnamed spec should read as
        // "Revenant" -- which is true -- rather than "255", which is a number
        // masquerading as a class name. axibridge renders exactly this string
        // in its class-breakdown panels.
        //
        // Uses an id no expansion has shipped rather than a real-but-unnamed
        // one: 77/78/79 used to stand in here and the assertion silently
        // became a regression test for the BUG once those specs existed in
        // game (see `post_soto_specs_are_named_by_profession` below).
        let (base, spec) = super::profession_name(9, 255);
        assert_eq!(base, "Revenant");
        assert_eq!(spec, "", "an unnamed elite spec must not render as its id");

        // Named specs are untouched.
        let (base, spec) = super::profession_name(9, 52);
        assert_eq!((base.as_str(), spec.as_str()), ("Revenant", "Herald"));
    }

    /// The three post-SotO specs that shipped after the 73/74/75/76/80/81
    /// batch was named. Leaving them unmapped did not read as "unknown" to a
    /// user -- it read as a WRONG class: axibridge's class breakdown showed a
    /// Conduit as a plain "Revenant", reported from a live raid night.
    ///
    /// Identified by the same by-elimination method as 73/74/75/80/81, with
    /// two independent fixtures supplying the base profession from the agent
    /// table's `prof` field:
    ///
    /// - `fixtures/wvw-small.anon.zevtc` carries Thief/77 and Revenant/79.
    /// - axibridge's `testdata/20260117-175120.zevtc` carries Ranger/78 and
    ///   Revenant/79.
    ///
    /// Thief, Ranger and Revenant were exactly the three professions with no
    /// named post-SotO spec, and Antiquary/Galeshot/Conduit were exactly the
    /// three unplaced names. `icons.rs` corroborates each assignment
    /// independently: its catalog is grouped by profession, and it already
    /// lists Galeshot beside Untamed, Antiquary beside Specter, and Conduit
    /// beside Vindicator.
    #[test]
    fn post_soto_specs_are_named_by_profession() {
        let cases = [
            (5u32, 77u32, "Thief", "Antiquary"),
            (4, 78, "Ranger", "Galeshot"),
            (9, 79, "Revenant", "Conduit"),
        ];
        for (prof, is_elite, want_base, want_spec) in cases {
            let (base, spec) = super::profession_name(prof, is_elite);
            assert_eq!(
                (base.as_str(), spec.as_str()),
                (want_base, want_spec),
                "prof={prof} is_elite={is_elite}",
            );
        }
    }

    /// arcdps prefixes every account in the agent name buffer with `:`.
    /// Shipping that through made accounts render as `:Name.1234` downstream
    /// (confirmed on a Windows install), and every golden test that joins our
    /// output to a real Elite Insights export had to `trim_start_matches(':')`
    /// to make the join land.
    #[test]
    fn normalize_account_strips_the_arcdps_colon() {
        assert_eq!(normalize_account(":Alice.1234"), "Alice.1234");
        // Idempotent: an already-clean account is untouched, so re-normalizing
        // a value that came from somewhere else cannot eat a real character.
        assert_eq!(normalize_account("Alice.1234"), "Alice.1234");
        // An anonymized enemy has no account at all, and `wvw::dedupe_players`
        // reads emptiness as exactly that -- so neither "" nor a degenerate
        // lone colon may be turned into the other.
        assert_eq!(normalize_account(""), "");
        assert_eq!(normalize_account(":"), ":");
    }

    #[test]
    fn splits_players_from_npcs() {
        // The friend/foe partition (Task 16A) needs WvW team ids and a
        // recorder (POINT_OF_VIEW) to tell squad players from enemy
        // players — is_elite alone can't do it, since enemy players also
        // have is_elite != 0xffffffff. Alice is on the recorder's team
        // (100); the "Enemy Zerg" NPC is on a different team (200), so it
        // stays classified as a hostile enemy.
        let raw = RawLog {
            header: RawHeader { build: "20260114".into(), revision: 1, boss_id: 1 },
            agents: vec![
                agent(1, 27, b"Alice\x00:Alice.1234\x005\x00"), // player
                agent(2, 0xffff_ffff, b"Enemy Zerg\0"),   // npc/enemy
            ],
            skills: vec![],
            events: vec![
                point_of_view(1),
                team_change(1, 100),
                team_change(2, 200),
            ],
            guid_map: vec![],
        };
        let enc = resolve(&raw);
        assert_eq!(enc.players.len(), 1);
        // The raw name buffer says `:Alice.1234`; `normalize_account` strips
        // the arcdps colon so `Player.account` reads the way Elite Insights,
        // the GW2 API and every player-facing surface spell it.
        assert_eq!(enc.players[0].account, "Alice.1234");
        assert_eq!(enc.players[0].subgroup, 5);
        assert_eq!(enc.enemies.len(), 1);
        assert_eq!(enc.enemies[0].id, 2);
        assert!(!enc.enemies[0].is_player);
    }
}
