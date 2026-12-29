/**
 * Hand-maintained TypeScript definitions for axilog's native `Report`
 * shape (M5 Task 2).
 *
 * napi-rs's typegen only sees the Rust *function signatures* declared in
 * `src/lib.rs`; every exported function here returns a plain
 * `serde_json::Value` (see that file's module doc for why -- napi's
 * serde-json interop turns a `Value::Object` into a plain JS object
 * key-by-key, keeping the exact snake_case field names `axilog_schema`
 * already produces, rather than the camelCase rewriting `#[napi(object)]`
 * would apply). Because the return type is an opaque `Value`, napi's dts
 * generator can only ever emit `any` for `parseFile`/`parseBuffer` --  it
 * has no visibility into `axilog_schema::Report`'s actual field layout.
 *
 * This file closes that gap by hand-transcribing `axilog_schema::Report`
 * (`crates/axilog-schema/src/lib.rs` -- the serde struct definitions are
 * the source of truth; keep this file in sync with that one) into real
 * TypeScript types, and `index.d.ts` imports `Report` from here to type
 * `parseFile`/`parseBuffer`'s return value (see `index.d.ts`'s top-of-file
 * comment and `scripts/patch-dts.mjs` for how that reference survives
 * `napi build` regenerating `index.d.ts`).
 *
 * `parseFileEi`'s return value (the Elite-Insights-compatibility JSON from
 * `axilog_ei::to_ei_json`) is a materially different, larger shape (not a
 * serialized `Report`) and isn't typed here -- it stays `any` in
 * `index.d.ts`, called out in that file's doc comment.
 *
 * Numeric-field note: every Rust `u64`/`u32`/`f64` field below is typed as
 * plain `number` -- napi's serde-json bridge converts JSON numbers to JS
 * `number` (not `BigInt`), which is exact for every value this schema
 * actually produces (agent-table addresses/ids, ms durations, damage
 * totals) but would lose precision for a `u64` beyond 2^53; documented
 * here rather than silently assumed.
 */

/** One `CBTS_MARKER` assignment observed in the log (native-only, no EI equivalent). */
export interface MarkerAssignmentOut {
  agent_addr: number
  marker: string
  time_ms: number
}

/** `CBTS_TICK` tick-rate telemetry (native-only). Omitted from `EncounterOut` when the log has fewer than two `CBTS_TICK` events. */
export interface TickRateOut {
  avg: number
  min: number
  per_second: number[]
}

/** Commander-tag colour/variant, present alongside `PlayerOut.commander` when the player has a tag. */
export interface CommanderTagOut {
  variant: string
  guid: string
}

export interface TeamOut {
  color: string
  team_id: number
  /** Stable content GUID for this team, when known (omitted, not null, when absent). */
  guid?: string
  /**
   * This team's WvW world/shard id from `CBTS_WVWTEAMS`, omitted the same
   * way. Absent for logs predating that event and for any team the event
   * does not name -- a team can have a `color` (resolved from the static
   * fallback id table) but no `shard_id`.
   */
  shard_id?: number
}

/** One ownership observation. `time_ms` is log-relative milliseconds. */
export interface ObjectiveOwnerOut {
  team_id: number
  time_ms: number
}

/**
 * One WvW objective's ownership timeline, from
 * `CBTS_WVWOBJECTIVESTATUS`. Never carries an `"Unknown"`
 * `objective_type`: an objective the static catalog cannot type is dropped
 * rather than emitted untyped. `owners` keeps repeats rather than
 * collapsing them, matching GW2EI.
 */
export interface ObjectiveOut {
  map_id: number
  objective_id: number
  objective_type: 'Camp' | 'Ruins' | 'Tower' | 'Keep' | 'Castle'
  owners: ObjectiveOwnerOut[]
}

export interface PerEnemyOut {
  enemy_id: number
  total: number
}

/**
 * One `(player, enemy)` pair's offensive split -- mirrors
 * `axilog_schema::PerTargetStatsOut` / EI's `statsTargets[i][0]`.
 * `connected_hits`/`against_downed_count` are the actor-only hit-quality
 * counts restricted to that enemy; `downed`/`killed` are minion-inclusive
 * last-hit attributions, matching GW2EI. `downs_contribution_damage` is the
 * arcdps-methodology per-target down-contribution, NOT EI's own
 * 90%-to-downstate-window algorithm.
 *
 * Phase B (native-format-gap-closure Task 4) widened this from 8 fields to
 * 24. `direct_damage` is EI's per-target `directDmg` -- the damage sum
 * over `is_direct_hit` rows against this one target -- and is NOT the same
 * quantity as this schema's `connected_direct_dmg` elsewhere (a different,
 * whole-fight-only figure); collapsing the two would silently substitute
 * the wrong number under a plausible-looking name. `critable_direct_count`
 * is native-only: it is `criticalRate`'s denominator, which real EI never
 * publishes per target, so it has no `statsTargets` counterpart.
 */
export interface PerTargetStatsOut {
  enemy_id: number
  connected_hits: number
  connected_damage: number
  against_downed_count: number
  downed: number
  killed: number
  interrupts: number
  downs_contribution_damage: number
  direct_count: number
  direct_damage: number
  crit_count: number
  crit_damage: number
  flank_count: number
  glance_count: number
  critable_direct_count: number
  against_downed_damage: number
  missed: number
  evaded: number
  blocked: number
  invulned: number
  applied_total: number
  applied_duration_ms: number
  applied_downs_contribution: number
  applied_duration_downs_contribution_ms: number
}

export interface DamageOut {
  total: number
  dps: number
  per_enemy: PerEnemyOut[]
}

/**
 * One skill id's aggregated hit stats within some grouping (M12, Task 1).
 * `hits`/`min`/`max` count only CONTRIBUTING (`dmg > 0`) events, matching
 * this project's established damage predicate -- a deliberate divergence
 * from GW2EI's own `totalDamageDist[].hits` (which also counts 0-damage
 * missed/blocked/invulned/evaded attempts). `crit_hits`/`flank_hits` are
 * hit COUNTS (not damage sums).
 */
export interface SkillEntryOut {
  skill_id: number
  total: number
  hits: number
  min: number
  max: number
  crit_hits: number
  flank_hits: number
}

/** One enemy's per-skill outgoing breakdown (M12, Task 1) -- explicit `enemy_id`, not positional. */
export interface PerTargetSkillsOut {
  enemy_id: number
  skills: SkillEntryOut[]
}

/**
 * Per-skill damage distribution: outgoing (total + per-target) and
 * incoming, each grouped by skill id (M12, Task 1). `sum(outgoing[*].total)
 * == DamageOut.total` and `sum(taken[*].total) == PlayerOut.damage_taken`
 * hold exactly by construction. Pet/minion damage is folded onto the owner
 * here (using the pet's own skill id), matching `DamageOut.total`'s own
 * pet-fold -- unlike GW2EI's `totalDamageDist`, which tracks the player
 * actor only and excludes pet/minion damage entirely.
 */
export interface SkillDamageOut {
  outgoing: SkillEntryOut[]
  taken: SkillEntryOut[]
  per_target: PerTargetSkillsOut[]
}

/** One enemy's cumulative per-second outgoing-damage series (M12, Task 2). */
export interface PlayerTargetSeriesOut {
  enemy_id: number
  damage: number[]
  /**
   * The non-condition half of `damage` (MEIGAP Task 2a), GW2EI's
   * `targetPowerDamage1S` -- same buckets, same cumulative shape,
   * element-wise `<= damage`. "Power" is GW2EI's `DamageType.Power`: every
   * row whose skill id is NOT in its Condition buff catalog, i.e. strike
   * damage AND life-leech AND the non-catalogued `buff == 1` bucket.
   */
  power_damage: number[]
}

/**
 * A player's per-second detail block (M12, Task 2), opt-in -- see
 * `PlayerOut.per_second`. `damage`/`damage_taken`/every `per_target[].damage`
 * are CUMULATIVE running totals, one entry per second, bucketed the same way
 * GW2EI itself buckets them (`InterpolatedGraph`: `durationInS + 2` slots
 * when the log is not a whole number of seconds, `+ 1` when it is; bucket
 * index `ceil((t - logStart) / 1000)`) -- mirrors GW2EI's
 * `damage1S`/`damageTaken1S`/`targetDamage1S` cumulative (not
 * instant-delta) shape. NOTE: as of MEIGAP Task 2 this grid is no longer
 * the same one `Report.timeline` uses; that one keeps its own
 * floor-bucketed `duration/1000 + 1` scheme.
 */
export interface PlayerPerSecondOut {
  damage: number[]
  damage_taken: number[]
  /**
   * The non-condition half of `damage_taken` (MEIGAP Task 2a), GW2EI's
   * `powerDamageTaken1S` -- see `PlayerTargetSeriesOut.power_damage`.
   */
  power_damage_taken: number[]
  per_target: PlayerTargetSeriesOut[]
}

/** One enemy's whole-fight dps/damage summary (M12, Task 2) -- see `PlayerOut.dps_targets`. */
export interface DpsTargetOut {
  enemy_id: number
  damage: number
  dps: number
}

export interface CcOut {
  applied_total: number
  applied_duration_ms: number
  stun_breaks: number
  removed_stun_duration_ms: number
}

/** Self/group/squad boon-generation attribution, 0-100 (duration boons) / raw average-concurrent-stack-count (intensity boons) scale -- same scale as `BoonOut.presence_pct`/`avg_stacks`. */
export interface GenerationOut {
  self_pct: number
  group_pct: number
  squad_pct: number
  /**
   * WASTED counterparts (MSMALL item 2), identical scale: boon-time this
   * source generated that was destroyed before the target could spend it --
   * a stack overwritten at capacity, or stripped/cleansed with duration
   * left. GW2EI's `BuffStatistics.Wasted`.
   *
   * Rounded to 3 decimals (GW2EI's own `BuffDigit` precision, the most the
   * reference format carries) and OMITTED when exactly zero -- read them as
   * 0 when absent.
   */
  self_wasted?: number
  group_wasted?: number
  squad_wasted?: number
}

/**
 * One tracked boon's whole-fight summary for one player.
 * `presence_pct` is "% of the fight with >=1 held stack" (0-100), for every
 * boon. `avg_stacks` (time-weighted mean held-stack count) is only present
 * for the two INTENSITY-type boons (Might, Stability); omitted (not a
 * meaningless 0) for the other 10 duration-type boons.
 */
export interface BoonOut {
  id: number
  name: string
  presence_pct: number
  avg_stacks?: number
  generation: GenerationOut
}

/** Condition-cleanse/boon-strip/resurrect counts. Stun-break counts stay on `CcOut`. */
export interface SupportOut {
  cleanses: number
  cleanses_self: number
  /**
   * Conditions removed from a MINION owned by a genuine squad player --
   * the arcdps-parity extra, NOT part of GW2EI's numbers.
   *
   * GW2EI's `ConditionCleanseCount` loops `foreach (Player p in
   * log.PlayerList)`, so a condition cleansed off a ranger pet, necro
   * minion, mesmer clone or revenant spirit is counted zero times. The
   * in-game arcdps meter folds pets into their master and does count them,
   * which is why arcdps reads a few percent higher than EI for the same
   * fight (measured: +3.85% squad-wide on a 49-player WvW log).
   *
   * Never folded into `cleanses`, so EI-parity consumers are unaffected.
   * Never folded into `cleanses`. For the in-game meter's number read the
   * `cleanses_arcdps` family below instead of summing these.
   */
  cleanses_minions: number
  /**
   * The in-game arcdps meter's OWN cleanse methodology -- an independent
   * count, NOT a correction to `cleanses`/`cleanses_self`/`cleanses_minions`
   * and never to be summed with them. Transcribed from the reference code
   * arcdps' author published on 2026-08-26: stability only counts when more
   * than one stack came off, self-consumed blind never counts, the condition
   * dump a player takes on going down is subtracted back out, pets fold into
   * their master, and there is no squad/non-squad discrimination.
   *
   * Three buckets because the number the in-game meter displays depends on
   * that window's "vs npcs"/"from npcs" toggles. Sum the ones your reader
   * has enabled: `cleanses_arcdps` alone is both-off; add
   * `cleanses_arcdps_on_minion` for "vs npcs", `cleanses_arcdps_by_minion`
   * for "from npcs".
   */
  cleanses_arcdps: number
  /** "from npcs" adjustment: the remover was this player's pet/minion. */
  cleanses_arcdps_by_minion: number
  /** "vs npcs" adjustment: the condition came off a pet/minion. */
  cleanses_arcdps_on_minion: number
  strips: number
  /** The strip twin of `cleanses_arcdps`, same bucketing. */
  strips_arcdps: number
  /** "from npcs" adjustment: the boon was stripped by this player's pet. */
  strips_arcdps_by_minion: number
  /** "vs npcs" adjustment: the boon came off an enemy pet/minion. */
  strips_arcdps_on_minion: number
  /**
   * True total remaining duration (ms) of every boon counted by `strips`
   * (MEIGAP Task 3e). NOT the same number as EI's own
   * `support[0].boonStripsTime`, whose accumulator is buggy -- see the
   * Rust doc on `SupportMetrics::strips_duration_ms`.
   */
  strips_duration_ms: number
  resurrects: number
}

/**
 * arcdps healing-extension totals (M10, Task 1) -- outgoing healing/barrier
 * scalars, mirroring EI's `extHealingStats`/`extBarrierStats`.
 * `healing_out_allies` is `healing_out_total - healing_out_self`.
 */
export interface HealingOut {
  healing_out_total: number
  healing_out_allies: number
  healing_out_self: number
  barrier_out: number
  downed_healing_out: number
}

/**
 * The arcdps-methodology contribution family's four stats (M11, Task 2) --
 * used for both `PlayerOut.downs_contribution` (outgoing: this player's own
 * credit toward downing enemy players) and `PlayerOut.downed_by` (incoming:
 * what non-squad contributors did to THIS player before each of their own
 * downs, aggregated onto this row, not broken down by attacker). Replaces
 * the retired M1-era `down_contribution` 10s-window approximation (schema
 * 0.1 -> 0.2).
 */
export interface ContributionOut {
  damage: number
  cc: number
  strips: number
  /**
   * Removed duration (ms) of the boons counted by `strips`; EI-JSON's
   * `support[0].boonStripDownContributionTime` (in seconds) for the
   * outgoing direction.
   */
  strips_duration_ms: number
  movement_impairing: number
}

/**
 * Outgoing hit-quality stats (M13, Task 1) -- mirrors EI's `statsAll[0]`.
 * `against_downed`/`above90_*` are plain per-event wire flags (NOT
 * down-interval/health-tracker state); this block deliberately does NOT
 * fold pet/minion damage onto the owner (unlike `DamageOut`/
 * `SkillDamageOut`) -- EI's own `statsAll[0]` is actor-only. Always present
 * (not gated) -- no per-target/per-skill combinatorial blowup here.
 */
export interface HitStatsOut {
  crit_count: number
  crit_damage: number
  flank_count: number
  glance_count: number
  moving_count: number
  connected_count: number
  connected_damage: number
  direct_count: number
  direct_damage: number
  condition_count: number
  condition_damage: number
  critable_direct_count: number
  against_downed_count: number
  against_downed_damage: number
  life_leech_count: number
  life_leech_damage: number
  above90_power_count: number
  above90_power_damage: number
  above90_condition_count: number
  above90_condition_damage: number
}

/**
 * Aftercast/interrupt cast counters (MSMALL item 3). Always present,
 * same as `hit_stats`.
 *
 * Mirrors GW2EI's `JsonGameplayStatsAll` aftercast family, which lands in
 * its `statsAll[0]` as `saved`/`timeSaved`/`wasted`/`timeWasted`:
 * `saved_count` is casts that skipped their aftercast, `wasted_count` is
 * casts interrupted before firing. Durations are MILLISECONDS here (EI
 * emits seconds); `wasted_ms` is already the positive "time lost" figure.
 *
 * NOTE the name collision: `wasted_count`/`wasted_ms` are CAST-INTERRUPT
 * counters, unrelated to boon-generation waste. Both names are EI's.
 */
export interface AftercastOut {
  /** EI `statsAll[0].saved`: casts that skipped their aftercast. */
  saved_count: number
  /** EI `statsAll[0].timeSaved`, in MILLISECONDS (EI emits seconds). */
  saved_ms: number
  /** EI `statsAll[0].wasted`: casts interrupted before firing. */
  wasted_count: number
  /** EI `statsAll[0].timeWasted`, in MILLISECONDS (EI emits seconds). */
  wasted_ms: number
}

/**
 * Incoming defenses: hit-outcome counts + damage-taken breakdown (M13,
 * Task 2) -- mirrors EI's `defenses[0]`. `dodge_count` is NOT derived from
 * any incoming event (a self-cast dodge-skill count, independent of
 * `evaded_count`); `power_count`/`power_damage` always equal
 * `strike_count`/`strike_damage` + `life_leech_count`/`life_leech_damage`;
 * `life_leech_count`/`life_leech_damage` are the TRUE values (a real GW2EI
 * counting bug in its own `lifeLeechDamageTakenCount` is deliberately not
 * reproduced). Purely additive alongside `downs_taken`/`deaths`/
 * `damage_taken`/`cc`. Always present (not gated), like `hit_stats`.
 *
 * `received_cc_count`/`received_cc_duration_ms` (ms) are the INCOMING
 * mirror of the outgoing `cc` block, and count CC from every source
 * (friendly included) with no pet/minion fold -- GW2EI's own two
 * asymmetries. `boon_strips_taken`/`boon_strips_taken_duration_ms` (ms) are
 * boons stripped OFF this player; the duration is the TRUE sum, not a
 * reproduction of GW2EI's own (verified buggy) `boonStripsTime`.
 */
export interface DefensesOut {
  blocked_count: number
  evaded_count: number
  dodge_count: number
  missed_count: number
  interrupted_count: number
  invulned_count: number
  strike_count: number
  strike_damage: number
  power_count: number
  power_damage: number
  condition_count: number
  condition_damage: number
  life_leech_count: number
  life_leech_damage: number
  barrier_count: number
  barrier_damage: number
  breakbar_count: number
  breakbar_damage: number
  received_cc_count: number
  received_cc_duration_ms: number
  boon_strips_taken: number
  boon_strips_taken_duration_ms: number
}

export interface PlayerOut {
  account: string
  character: string
  profession: string
  elite_spec: string
  team: string
  subgroup: number
  in_squad: boolean
  commander: boolean
  /** The player's current squad marker, name or hex GUID fallback. Omitted when no marker is assigned. */
  marker?: string
  /** Present when `commander` is true. */
  commander_tag?: CommanderTagOut
  /**
   * Guild GUID from `CBTS_GUILD` (MEIGAP Task 3c), uppercase
   * dash-separated. Omitted when the log carries no guild row for this
   * account.
   */
  guild_id?: string
  damage: DamageOut
  downs_dealt: number
  kills_dealt: number
  downs_taken: number
  deaths: number
  damage_taken: number
  cc: CcOut
  /**
   * Outgoing arcdps-methodology contribution toward downing enemy players
   * (M11, Task 2). See `ContributionOut`.
   */
  downs_contribution: ContributionOut
  /**
   * The mirror: what non-squad contributors did to THIS player before each
   * of their own downs, aggregated onto this row, not broken down by
   * attacker (M11, Task 2).
   */
  downed_by: ContributionOut
  /** One entry per tracked boon id, in `axilog_core::analysis::buffs::BOON_IDS` order. */
  boons: BoonOut[]
  /**
   * Per-enemy offensive split (MEIGAP, Task 1d), sorted by `enemy_id` and
   * SPARSE (only enemies this player interacted with). Rides the same
   * `skillDamage: true` flag as `skill_damage` itself -- omitted entirely
   * unless requested; measured +56.5% rendered-HTML size when always-on.
   * The underlying pass always runs; only this serialized key is gated.
   */
  per_target?: PerTargetStatsOut[]
  support: SupportOut
  /**
   * arcdps healing-extension totals (M10, Task 1). Omitted entirely (not
   * present as a `null`/all-zero object) when the log carries no
   * healing-extension data at all -- a real "no data" signal, not "the
   * player never healed".
   */
  healing?: HealingOut
  /**
   * Per-skill damage distribution (M12, Task 1), opt-in like `replay`/
   * `missiles` -- present only when requested (`{ skillDamage: true }`,
   * see `ParseOptions.skillDamage` in `index.d.ts`). Omitted entirely
   * (not `null`) when not requested; measured +249% native JSON size on
   * the committed fixture when always-on, hence opt-in rather than
   * always-present like `boons`/`support`.
   */
  skill_damage?: SkillDamageOut
  /**
   * Per-second cumulative `damage`/`damage_taken`/`per_target` detail
   * (M12, Task 2), opt-in like `skill_damage` -- present only when
   * requested (`{ timeseries: true }`, see `ParseOptions.timeseries` in
   * `index.d.ts`). Omitted entirely (not `null`) when not requested;
   * measured +147.7% native JSON size on the committed fixture when
   * always-on, hence opt-in.
   */
  per_second?: PlayerPerSecondOut
  /**
   * Per-enemy whole-fight dps/damage summary (M12, Task 2). Gated by the
   * SAME `{ timeseries: true }` option as `per_second` (NOT always-on --
   * measured +36.4% native JSON size alone on the committed fixture, a
   * real WvW log can enumerate dozens of enemies per player). Omitted
   * entirely (not `[]`) when not requested.
   */
  dps_targets?: DpsTargetOut[]
  /**
   * Outgoing hit-quality stats (M13, Task 1). Always present, unlike
   * `skill_damage`/`per_second`/`dps_targets`. See `HitStatsOut`.
   */
  hit_stats: HitStatsOut
  /**
   * Aftercast/interrupt cast counters (MSMALL item 3). Always present,
   * same as `hit_stats`. See `AftercastOut`.
   */
  aftercast: AftercastOut
  /**
   * Incoming defenses: hit-outcome counts + damage-taken breakdown (M13,
   * Task 2). Always present, same as `hit_stats`. See `DefensesOut`.
   */
  defenses: DefensesOut
  /**
   * Per-skill cast list (M14, Task 1), opt-in like `skill_damage` --
   * present only when requested (`{ rotation: true }`, see
   * `ParseOptions.rotation` in `index.d.ts`). Omitted entirely (not
   * `null`) when not requested.
   */
  rotation?: SkillRotationOut[]
  /**
   * Per-modifier outgoing/incoming damage-modifier stats (M16), opt-in --
   * present only when requested (`{ modifiers: true }`, see
   * `ParseOptions.modifiers` in `index.d.ts`). Omitted entirely (not
   * `null`) when not requested. The ids index `Report.damage_mod_map`.
   */
  damage_mods?: DamageModsOut
}

/** One skill's cast list (M14, Task 1). */
export interface SkillRotationOut {
  skill_id: number
  casts: CastOut[]
}

/** One animated cast (M14, Task 1). */
export interface CastOut {
  cast_time_ms: number
  duration_ms: number
  /** Negative when the cast was interrupted/cancelled early. */
  time_gained_ms: number
  quickness: boolean
  /**
   * Skill id of the enemy strike that interrupted this cast. Absent when the
   * cast wasn't interrupted, or the caster cancelled it themselves.
   */
  interrupted_by?: number
}

/**
 * A player's damage-modifier block (M16), split by direction exactly as
 * Elite Insights' own `damageModifiers`/`incomingDamageModifiers` are.
 * Only modifiers with at least one qualifying hit appear (EI's own
 * emission rule).
 */
export interface DamageModsOut {
  outgoing: DamageModEntryOut[]
  /** Ids here are NEGATIVE -- the sign is the direction. */
  incoming: DamageModEntryOut[]
}

/** One `(player, damage modifier)` row (M16). */
export interface DamageModEntryOut {
  /** Signed modifier id; negative means incoming. Key into `Report.damage_mod_map`. */
  id: number
  /** Hits the modifier actually applied to. */
  hit_count: number
  /** Hits that were eligible for it at all. */
  total_hit_count: number
  /** `sum(gain * damage)`, rounded to 3 decimals. */
  damage_gain: number
  /** The damage aggregate `damage_gain` is measured against. */
  total_damage: number
}

/** One `Report.damage_mod_map` entry (M16) -- EI's `DamageModDesc`. */
export interface DamageModDescOut {
  name: string
  icon: string
  /** EI's full tooltip: the base description plus the derived `<br>...` suffixes. */
  description: string
  non_multiplier: boolean
  is_counter: boolean
  skill_based: boolean
  approximate: boolean
  incoming: boolean
}

/** One `Report.skill_map` entry (M14, Task 2), best-effort. */
export interface SkillMapEntryOut {
  name: string
  /** Omitted entirely -- never derivable without the external GW2 API. */
  auto_attack?: boolean
  is_swap: boolean
  can_crit: boolean
  /**
   * MPROC. All five are OMITTED when false -- a proc flag is rare, and
   * emitting ~370 x 5 literal `false`s cost 16% of the report. Absence
   * means false, not unknown. `is_instant_cast` is the strong one: a
   * finder actually fired in this log, not merely that one was available.
   */
  is_trait_proc?: boolean
  is_gear_proc?: boolean
  is_unconditional_proc?: boolean
  is_not_accurate?: boolean
  is_instant_cast?: boolean
}

export interface EnemyOut {
  id: number
  name: string
  team: string
  is_player: boolean
  /** Mirrors `PlayerOut.marker`. Omitted when absent. */
  marker?: string
  /**
   * The enemy PLAYER's base profession / elite specialization, mirroring
   * `PlayerOut.profession`/`elite_spec`.
   *
   * Omitted for NPCs and gadgets, which have no profession at all — so
   * presence works as an "is this a real player" signal without also
   * reading `is_player`. Use these to group the enemy roster by CLASS: the
   * `name` field is the player's WvW RANK TITLE ("Mithril Scout"), not
   * their profession.
   */
  profession?: string
  /** See {@link EnemyOut.profession}. */
  elite_spec?: string
}

export interface PerSecondOut {
  squad_damage: number[]
  cc_applied: number[]
  downs: number[]
  /** Boons the squad stripped off enemies, per second (1s buckets, non-cumulative). */
  strips: number[]
}

export interface TimelineOut {
  resolution_ms: number
  per_second: PerSecondOut
}

export interface EncounterOut {
  /**
   * `"wvw"`, or an Elite Insights PvE category slug: `"raid_wing"`,
   * `"raid_encounter"`, `"fractal"`, `"golem"`, `"story"`, `"open_world"`,
   * `"convergence"`, `"unknown_encounter"`, `"unknown"`.
   */
  kind: string
  /**
   * WvW map display name. An EMPTY STRING for a PvE log -- `map_id` below
   * is still the real instance map, but there is no PvE map name table
   * here, and the WvW fallback ("World vs World") would be a lie on a raid
   * log. Label a PvE fight with `encounter_name`.
   */
  map: string
  /**
   * The fight's name, for a PvE log: `"Gorseval the Multifarious"`,
   * `"Twin Largos"`, `"Harvest Temple"`. Omitted (not `null`) for WvW
   * logs, which have no encounter identity apart from their map -- test
   * for this key rather than for `kind === "wvw"`.
   *
   * Carries NO challenge-mote suffix: a CM Skorvald reads `"Skorvald"`,
   * where Elite Insights would say `"Skorvald CM"`.
   */
  encounter_name?: string
  /**
   * arcdps's header trigger species id -- the one fact the log records
   * about which encounter this is, and the join key into Elite Insights'
   * own tables. Omitted for WvW logs.
   */
  trigger_id?: number
  /**
   * The wing or fractal this encounter belongs to (`"SpiritVale"`,
   * `"ShatteredObservatory"`), from Elite Insights' `SubLogCategory`.
   * Omitted for WvW logs and for encounters with no declared grouping.
   */
  sub_category?: string
  /**
   * Whether the squad won. Omitted for WvW logs, which have no failure
   * state.
   *
   * `true` is reliable; `false` is NOT the same as "wiped". Only the
   * generic "every trigger-species agent died" rule is implemented, so
   * encounters won by reward chest or scripted event (Siege the
   * Stronghold, Twisted Castle, River of Souls, the Hall of Chains
   * statues) report `false` on a clean kill.
   */
  success?: boolean
  /**
   * The raw `CBTS_MAPID` value that `map` is the display name for. Carried
   * alongside the name, not instead of it: the name is for people, the id is
   * the join key into your own map assets (tile sets, objective catalogs,
   * landmark tables). Matching on the display string would break the moment
   * a name is reworded.
   *
   * You do NOT need this to project replay positions -- the geometry for
   * that travels with the positions as `ReplayTracks.arena`.
   *
   * Omitted (not `null`) when the log carries no MAP_ID event, which stays
   * distinguishable from map id 0.
   */
  map_id?: number
  duration_ms: number
  build: string
  revision: number
  /** `null` (not omitted) when unknown -- `Option<String>` without `skip_serializing_if`. */
  recorded_by: string | null
  teams: TeamOut[]
  /** Every `CBTS_MARKER` assignment observed in the log, across all agents -- not just squad/enemy players. Always present (possibly empty), never omitted. */
  markers: MarkerAssignmentOut[]
  /** WvW objective ownership timelines. Empty (not omitted) for non-WvW logs and for logs predating `CBTS_WVWOBJECTIVESTATUS`. */
  objectives: ObjectiveOut[]
  /** Omitted entirely (not `null`) when the log has fewer than two `CBTS_TICK` events. */
  tick_rate?: TickRateOut
  /**
   * Wall-clock log start, **seconds** since the Unix epoch, from arcdps's
   * `CBTS_LOGSTART`. Omitted entirely (not `null`) when the log carries no
   * such event -- absence stays distinguishable from epoch zero, so do not
   * default it to `0`.
   */
  started_at_unix?: number
}

/** Min/max `x`/`y` observed across every `ReplayOut.tracks[].samples` -- lets a consumer size a viewBox without a second pass over `tracks`. */
export interface ReplayBoundsOut {
  min_x: number
  min_y: number
  max_x: number
  max_y: number
}

/**
 * One tracked agent's combat-replay track (M9, Task 2). `name`/`team` mirror
 * the display-field precedence used elsewhere (`PlayerOut.character` for
 * squad players, `EnemyOut.name` for enemy-player representatives).
 * `samples` are `[t_ms, x, y]` triples (`x`/`y` rounded to 1 decimal place);
 * `down_intervals`/`dead_intervals` are `[start_ms, end_ms]` pairs.
 */
export interface ReplayTrackOut {
  name: string
  team: string
  commander: boolean
  is_squad: boolean
  samples: [number, number, number][]
  down_intervals: [number, number][]
  dead_intervals: [number, number][]
}

/**
 * Combat-replay position tracks (M9, Task 2), native-only -- present only
 * when the caller opted in (CLI `--replay` / SDK `replay: true`). See
 * `axilog_core::analysis::replay` for how `poll_ms`/samples/intervals are
 * computed.
 */
export interface ReplayOut {
  poll_ms: number
  bounds: ReplayBoundsOut
  tracks: ReplayTrackOut[]
}

/**
 * One squad player's missile totals (M10, Task 2), account-folded across
 * relog/build-swap addrs like every other per-player metric. `account`
 * (final-review fix wave) is the join key back to `Report.players[]` --
 * `agent_addr` alone isn't exposed anywhere else in the native JSON. See
 * `axilog_core::analysis::missiles`'s module doc for exactly what `fired`/
 * `hit`/`denied`/`reflected_at_self` are (and are NOT) attributable to --
 * notably `denied` deliberately does not distinguish blocked/reflected/
 * destroyed/expired outcomes, and `reflected_at_self` is an explicitly
 * labeled heuristic (GW2EI's own "Maybe"-prefixed signal), not a certainty.
 */
export interface PlayerMissilesOut {
  agent_addr: number
  account: string
  fired: number
  hit: number
  denied: number
  reflected_at_self: number
}

/**
 * Squad-wide missile totals (M10, Task 2) -- the sum of every
 * `PlayerMissilesOut` entry, plus the aggregate, unattributed "incoming,
 * denied" defensive rollup (`incoming_fired`/`incoming_denied`: no
 * per-player credit exists for who denied an incoming missile, per the
 * `axilog_core::analysis::missiles` module doc).
 */
export interface SquadMissilesOut {
  fired: number
  hit: number
  denied: number
  incoming_fired: number
  incoming_denied: number
}

/**
 * Opt-in missile (projectile) analytics (M10, Task 2), native-only --
 * present only when the caller opted in (CLI `--missiles` / SDK
 * `{ missiles: true }`, see `ParseOptions.missiles`, added final-review
 * fix wave).
 */
export interface MissilesOut {
  players: PlayerMissilesOut[]
  squad: SquadMissilesOut
}

/**
 * axilog's native report shape (`axilog_schema::Report`), as returned by
 * `parseFile`/`parseBuffer`. `schema_version` is currently always `"0.2"`.
 */
export interface Report {
  schema_version: string
  axilog_version: string
  encounter: EncounterOut
  players: PlayerOut[]
  enemies: EnemyOut[]
  timeline: TimelineOut
  /** Structured, user-facing analysis warnings (e.g. an unsupported post-rework build). Omitted entirely (not `[]`) when there are none. */
  warnings?: string[]
  /** Opt-in combat-replay block (M9, Task 2) -- present only when requested via `{ replay: true }`. Omitted entirely (not `null`) otherwise. */
  replay?: ReplayOut
  /**
   * Opt-in missile (projectile) analytics block (M10, Task 2) -- present
   * only when requested via `{ missiles: true }` (`ParseOptions.missiles`,
   * added final-review fix wave). Omitted entirely (not `null`) otherwise.
   */
  missiles?: MissilesOut
  /**
   * Best-effort skill name table (M14, Task 2), keyed by skill id as a
   * string. Always present (never opt-in), possibly empty.
   */
  skill_map: Record<string, SkillMapEntryOut>
  /**
   * Definition metadata for every damage-modifier id referenced by any
   * `players[].damage_mods` row (M16), keyed by the SIGNED id as a decimal
   * string (`"174"`, `"-431"`) -- WITHOUT Elite Insights' `"d"` prefix.
   * Present exactly when `players[].damage_mods` is, i.e. only under
   * `{ modifiers: true }`; scoped to referenced ids, not the whole catalog.
   */
  damage_mod_map?: Record<string, DamageModDescOut>
}

/* -------------------------------------------------------------------- */
/* Native format 1.0 (`axilog_schema::v1::ReportV1`), Task 12            */
/* -------------------------------------------------------------------- */

/**
 * Hand-transcribed types for `axilog_schema::v1::ReportV1`
 * (`crates/axilog-schema/src/v1/{mod.rs,envelope.rs,entities.rs,catalogs.rs,
 * series.rs,blocks/*.rs}`), the native output format 1.0 container.
 * `parseFile`/`parseBuffer` now return THIS shape, not the legacy `Report`
 * above (kept in place, unused by these two entry points as of Task 12, but
 * left untouched -- see this file's own top comment). `parseFileEi` is
 * unaffected and keeps returning the EI-compatibility JSON typed `any` in
 * `index.d.ts`.
 *
 * Same numeric-field convention as above: every Rust `u64`/`u32`/`f64`/`i32`
 * field is `number`, exact for every value this schema actually produces but
 * lossy in principle for a `u64` beyond 2^53.
 */

/** The FORMAT contract version plus the producing binary's version and the input file name. */
export interface AxilogMeta {
  /** The FORMAT contract version. Moves independently of `version`. Currently always `"1.0"`. */
  schema: string
  /** The binary that produced this document (`CARGO_PKG_VERSION`). */
  version: string
  /** The input log's file NAME, never a full path. Omitted when unknown (e.g. `parseBuffer`, which has no file name to offer). */
  generated_from?: string
  /** The input container: `"axlog"` for `.axlog` input, omitted for `.evtc`/`.zevtc`. */
  input_format?: string
}

/**
 * One `CBTS_MARKER` assignment, native 1.0 shape. `agent_addr` is always
 * present (arcdps does not restrict `CBTS_MARKER` to squad members, and many
 * carrying agents never become tracked entities); `entity_id` is present
 * only when the agent resolves to a roster entity.
 */
export interface MarkerAssignmentOutV1 {
  /** The entity this marker is on. Absent for agents that carry markers but are not tracked entities. */
  entity_id?: number
  agent_addr: number
  /** The raw 32-hex content GUID, exactly as arcdps reported it. */
  marker: string
  /**
   * Resolved from GW2EI's marker tables. All three are absent together when
   * GW2EI does not know the GUID -- real logs do carry such ids, so handle
   * the absence rather than assuming coverage.
   */
  marker_kind?: 'squad_marker' | 'commander_tag' | 'catmander_tag'
  /** `Arrow`, `Purple`, `X` -- the marker's name. */
  marker_label?: string
  /** Wiki art for the marker. */
  marker_icon?: string
  time_ms: number
}

/**
 * One ground-placed squad marker, from `CBTS_SQUADMARKER`. A different system
 * from `MarkerAssignmentOutV1`, not a variant of it: attached to a world
 * POSITION rather than an agent, and identified by a fixed index rather than
 * a content GUID.
 */
export interface GroundMarkerOutV1 {
  /** 0..=7, GW2EI's `SquadMarkerIndex` order. */
  index: number
  /** `arrow`, `circle`, ... — the same names the overhead variants use. */
  name: string
  /** Wiki art for the shape, when known. */
  icon?: string
  /** World inches, the same space `blocks.replay` tracks use. */
  x: number
  y: number
  z: number
  /** arcdps session time ms, like `MarkerAssignmentOutV1.time_ms`. */
  start_ms: number
  /** Absent for a marker still placed when the log ends. */
  end_ms?: number
}

/**
 * The 1.0 encounter envelope -- a reprojection of the legacy `EncounterOut`
 * with `markers[]` rekeyed from `agent_addr` to `entity_id`.
 */
export interface EncounterOutV1 {
  /**
   * `"wvw"`, or an Elite Insights PvE category slug: `"raid_wing"`,
   * `"raid_encounter"`, `"fractal"`, `"golem"`, `"story"`, `"open_world"`,
   * `"convergence"`, `"unknown_encounter"`, `"unknown"`.
   */
  kind: string
  /**
   * WvW map display name. An EMPTY STRING for a PvE log -- `map_id` below
   * is still the real instance map, but there is no PvE map name table
   * here, and the WvW fallback ("World vs World") would be a lie on a raid
   * log. Label a PvE fight with `encounter_name`.
   */
  map: string
  /**
   * The fight's name, for a PvE log: `"Gorseval the Multifarious"`,
   * `"Twin Largos"`, `"Harvest Temple"`. Omitted (not `null`) for WvW
   * logs, which have no encounter identity apart from their map -- test
   * for this key rather than for `kind === "wvw"`.
   *
   * Carries NO challenge-mote suffix: a CM Skorvald reads `"Skorvald"`,
   * where Elite Insights would say `"Skorvald CM"`.
   */
  encounter_name?: string
  /**
   * arcdps's header trigger species id -- the one fact the log records
   * about which encounter this is, and the join key into Elite Insights'
   * own tables. Omitted for WvW logs.
   */
  trigger_id?: number
  /**
   * The wing or fractal this encounter belongs to (`"SpiritVale"`,
   * `"ShatteredObservatory"`), from Elite Insights' `SubLogCategory`.
   * Omitted for WvW logs and for encounters with no declared grouping.
   */
  sub_category?: string
  /**
   * Whether the squad won. Omitted for WvW logs, which have no failure
   * state.
   *
   * `true` is reliable; `false` is NOT the same as "wiped". Only the
   * generic "every trigger-species agent died" rule is implemented, so
   * encounters won by reward chest or scripted event (Siege the
   * Stronghold, Twisted Castle, River of Souls, the Hall of Chains
   * statues) report `false` on a clean kill.
   */
  success?: boolean
  /**
   * The raw `CBTS_MAPID` value that `map` is the display name for. Carried
   * alongside the name, not instead of it: the name is for people, the id is
   * the join key into your own map assets (tile sets, objective catalogs,
   * landmark tables). Matching on the display string would break the moment
   * a name is reworded.
   *
   * You do NOT need this to project replay positions -- the geometry for
   * that travels with the positions as `ReplayTracks.arena`.
   *
   * Omitted (not `null`) when the log carries no MAP_ID event, which stays
   * distinguishable from map id 0.
   */
  map_id?: number
  duration_ms: number
  build: string
  revision: number
  /** The recording player, as an entity id. Omitted when the recorder does not resolve to an entity. */
  recorded_by?: number
  teams: TeamOut[]
  markers: MarkerAssignmentOutV1[]
  ground_markers: GroundMarkerOutV1[]
  /**
   * The log's `t0` in arcdps **session-time** milliseconds -- the origin
   * every other time in this document is already measured from.
   *
   * Exactly two fields here are NOT log-relative: `markers[].time_ms` and
   * `entities[].commander.segments`. Both are raw event times, so without
   * this value they cannot be compared against `duration_ms` or against
   * anything else. Subtract this from either for an encounter-relative
   * value -- the result may be negative (a tag held before the first
   * event), which is why the rebase is left to you.
   *
   * Always present; `0` for a log with no events.
   */
  log_start_ms: number
  /** Carried verbatim from the legacy shape -- an objective belongs to the map, not to an entity, so unlike `markers` there is no join key to rekey. */
  objectives: ObjectiveOut[]
  tick_rate?: TickRateOut
  /**
   * Wall-clock log start, **seconds** since the Unix epoch, from arcdps's
   * `CBTS_LOGSTART`. Omitted when the log carries no such event -- absence
   * is deliberately distinguishable from epoch zero, so do not default it
   * to `0`. Multiply by 1000 for a JS `Date`.
   */
  started_at_unix?: number
}

/**
 * What an entity IS -- squad member, non-squad friendly, enemy player, or
 * NPC/gadget. Declaration order is `entities[]`'s sort order.
 */
export type Role = 'squad' | 'friendly_player' | 'enemy_player' | 'npc'

export interface CommanderOut {
  variant: string
  guid: string
  /**
   * Terminated, half-open `[tag-on, tag-off)` windows in **arcdps session
   * time** -- the same base as `encounter.markers[].time_ms`, NOT
   * log-relative and NOT comparable against `encounter.duration_ms`. Do not
   * clip these to `[0, duration_ms]`; subtract the log's own `t0` first if
   * you need encounter-relative values.
   *
   * Literal per-instance holds, not a coalesced whole-fight span: a
   * zero-width `[t, t]` pair from a same-timestamp reassignment is normal.
   * An empty array on a PRESENT `commander` means the tag was detected but
   * its windows could not be resolved -- not that the player never
   * commanded.
   */
  segments: [number, number][]
}

/**
 * One agent's IDENTITY only -- no statistics; those live in `blocks`, keyed
 * by `id`. The single place account and character names appear, so a PII
 * scrub is one pass rather than a hunt through nested structures.
 */
export interface EntityOut {
  /** Dense index into `entities[]`, from 0. Stable WITHIN a report only -- join across logs on `account`. */
  id: number
  role: Role
  /** Players only. */
  account?: string
  /** Players only. */
  character?: string
  /** Non-player entities only. */
  name?: string
  /** Present exactly for player roles. */
  profession?: string
  /** Empty string when the agent has no elite spec, or one this project cannot name. Never a numeric spec id. */
  elite_spec?: string
  team: string
  subgroup?: number
  commander?: CommanderOut
  guild_id?: string
  marker?: string
  /** The arcdps agent address -- a documented attribute, not a secret. */
  agent_addr: number
  instid?: number
  /**
   * Whether this entity interacted with the squad at all (dealt damage to
   * the squad, took damage from the squad, or took CC from the squad).
   * Always `true` for squad members and non-squad friendlies. Never
   * optional -- absence would be ambiguous between "did not participate"
   * and "not computed".
   */
  combat_participant: boolean
}

/** Definition metadata for one referenced skill id. */
export interface SkillEntry {
  name: string
  /**
   * Render-service or wiki URL (Phase C), resolved from `skill_icons` (the
   * GW2 API) first and `buff_icons` (GW2EI's own table) second; omitted
   * when neither knows the id. Buff ids resolve here too -- there is no
   * separate icon field on `BuffEntry`.
   */
  icon?: string
  is_swap: boolean
  can_crit: boolean
  auto_attack?: boolean
  /**
   * Which crowd-control effect this id stands for, for arcdps' generic
   * control ids -- `"knockdown" | "knockback_or_pull" | "launch" | "float"
   * | "sink" | "float_or_sink" | "fear" | "stagger" | "stun_or_daze"`.
   * Omitted for every other skill, which is nearly all of them.
   *
   * Knockback and pull share ONE arcdps id and genuinely cannot be told
   * apart from the log; `"knockback_or_pull"` says so rather than picking.
   * Separating them means measuring the victim's displacement against the
   * caster, which this format does not do for you.
   */
  control_kind?: string
  /**
   * A readable label telling apart skill ids that share a `name` --
   * render as `${name} (${variant_label})`. "Adrenaline 3" for a warrior
   * burst tier, "Primal Burst" for a Berserker primal burst, "Fire" for an
   * elementalist attunement variant, "Sigil of Fire" for a sigil proc that
   * shares a profession skill's name. From a curated table, set in every
   * report for the ids it covers, never a raw id. Same-name ids without a
   * label should be merged on `(name, variant_label)`.
   */
  variant_label?: string
  /**
   * MPROC. All five are OMITTED when false -- a proc flag is rare, and
   * emitting ~370 x 5 literal `false`s cost 16% of the report. Absence
   * means false, not unknown. `is_instant_cast` is the strong one: a
   * finder actually fired in this log, not merely that one was available.
   */
  is_trait_proc?: boolean
  is_gear_proc?: boolean
  is_unconditional_proc?: boolean
  is_not_accurate?: boolean
  is_instant_cast?: boolean
}

/**
 * Definition metadata for one referenced buff id. `kind` is GW2's real
 * three-way taxonomy (arcdps does not distinguish these structurally).
 */
export interface BuffEntry {
  name: string
  kind: 'condition' | 'boon' | 'effect'
  stacking: 'intensity' | 'duration'
  max_stacks?: number
}

/** Definition metadata for one referenced damage-modifier id. */
export interface DamageModEntry {
  name: string
  icon?: string
  /**
   * EI's full tooltip, including its derived `<br>Applied on ...` /
   * `<br>Counter` / `<br>Approximate` suffixes.
   */
  description?: string
  non_multiplier?: boolean
  is_counter?: boolean
  skill_based?: boolean
  approximate?: boolean
}

/**
 * Definition metadata for one minion group referenced by `MinionsBlock`.
 * Identity lives here rather than on the row, like every other catalog in
 * this format.
 */
export interface MinionEntry {
  species_id: number
  name: string
}

/**
 * Definition metadata for every id any block references. No human-readable
 * name appears outside `catalogs` or `entities` -- every block references
 * integers instead. Keys serialize as decimal strings.
 */
export interface Catalogs {
  skills: Record<string, SkillEntry>
  buffs: Record<string, BuffEntry>
  /** Omitted entirely (not `{}`) when no damage-modifier id was referenced (e.g. `modifiers` was not requested). */
  damage_mods?: Record<string, DamageModEntry>
  /** Omitted entirely (not `{}`) when no minion id was referenced (e.g. `skillDamage` was not requested). */
  minions?: Record<string, MinionEntry>
}

/**
 * One time series in the format's single series envelope. `enc` is `"raw"`
 * (a plain array of values) or `"rle"` (an array of `[value, run_length]`
 * pairs), chosen per series by whichever serializes smaller. `len` is the
 * DECODED length in both cases (NOT `data.length`), so a consumer can
 * allocate before decoding and validate after.
 */
export interface SeriesOut {
  interval_ms: number
  /** Decoded length, NOT `data.length`. */
  len: number
  enc: 'raw' | 'rle'
  data: unknown[]
}

/** Why a block is or is not present in `blocks`. */
/**
 * Why a block is or is not in `blocks`.
 *
 * - `present` -- computed, carried, at least one row.
 * - `not_computed` -- the compute gate was off. NOT the same as empty:
 *   it is a missing flag, not a fact about the log.
 * - `empty` -- computed and genuinely nothing to report. The block is
 *   still carried; only `not_computed`/`unsupported` omit it.
 * - `unsupported` -- RESERVED. No code path in this version emits it:
 *   nothing this container computes is era- or encounter-kind-gated.
 *   Named now so spec #2's era-gated surfaces can fill the slot without
 *   consumers having to learn a new value late. Handle it, but do not
 *   expect it from this version.
 */
export type CoverageState = 'present' | 'not_computed' | 'empty' | 'unsupported'

/**
 * Per-block computation/presence status, keyed by block name
 * (`"damage"`, `"defenses"`, `"hit_stats"`, `"cc"`, `"boons"`, `"support"`,
 * `"contribution"`, `"healing"`, `"rotation"`, `"damage_mods"`,
 * `"missiles"`, `"replay"`, `"series"`, `"conditions"`, `"self_effects"`,
 * `"squad_buffs"`,
 * `"minions"`, `"focus"`).
 * Always names every known block, including ones a given parse did not
 * compute -- those read `"not_computed"`.
 *
 * One entry is narrower than it looks: `"boons"` reports on that block's
 * always-on uptime half only, NOT on its `{ timeseries: true }` stack
 * timelines (see `BoonsBlock`). `"replay"` is the same shape of exception
 * (see `ReplayBlock`).
 */
export type Coverage = Record<string, CoverageState>

export type Severity = 'info' | 'warn' | 'error'

/**
 * A structured, user-facing analysis warning. `code` is a closed,
 * documented set: adding a code is additive, changing one's meaning is a
 * break.
 */
export interface WarningOut {
  code: string
  severity: Severity
  message: string
  /** The entity this warning is about, when it is about one. */
  entity_id?: number
}

/** The uniform entity-keyed map every block uses. Keys serialize as decimal strings. */
export type ByEntity<T> = Record<string, T>

/* --- damage block -------------------------------------------------------- */

/**
 * Aggregates `Role::Squad` entities ONLY -- not every friendly player (see
 * `by_entity`, which is the full roster).
 */
export interface DamageSquad {
  total: number
  dps: number
}

/**
 * Mirrors the legacy `SkillEntryOut` field-for-field. `hits`/`min`/`max`
 * count only CONTRIBUTING (`dmg > 0`) events. `crit_hits`/`flank_hits` are
 * hit COUNTS, not damage sums.
 */
export interface SkillRow {
  total: number
  /**
   * CONTRIBUTING (`dmg > 0`) row count. Present on player rows, ABSENT on
   * enemy rows -- those come from a different pass that never computes it,
   * so nothing divides `total` by a fabricated denominator.
   */
  hits?: number
  /**
   * `HasHit` row count -- GW2EI's `connectedHits`, which counts a
   * connecting hit that dealt zero health damage and excludes the
   * blocked/evaded/missed/invulned cases. A THIRD distinct quantity from
   * `hits` and `outcomes.attempt_hits`; they are separate fields so a
   * consumer cannot divide by the wrong denominator.
   */
  connected_hits?: number
  min: number
  max: number
  /** Hit COUNTS, not damage sums. */
  crit_hits: number
  flank_hits: number
  /**
   * Of `total`, the portion dealt by a player or a player's minion -- siege,
   * guards, NPCs and rows whose source could not be named are the
   * remainder. Lets a consumer present incoming damage the way the arcdps
   * in-game filters do, without a second distribution.
   *
   * Present on every `by_skill_taken` row and ABSENT everywhere else:
   * outgoing and per-target rows are player-sourced by construction, and
   * enemy rows come from a pass that does not classify sources. Absent
   * therefore means "not measured for this grouping", never "no player
   * damage". `player_total <= total` always.
   */
  player_total?: number
  /**
   * Present on PLAYER rows when `skillDamage` is on, absent on enemy rows.
   * Absent means "this pass did not measure this row", never "every
   * attempt connected".
   */
  outcomes?: SkillOutcomeCols
}

/**
 * The hit-OUTCOME breakdown of one `SkillRow`.
 *
 * `glance`/`missed`/`evaded`/`blocked` are zero on a condition skill (EI
 * zeroes them inside its `if (!IndirectDamage)` guard); `invulned` is NOT,
 * because a condition tick can land on an invulnerable target and EI
 * counts it.
 */
export interface SkillOutcomeCols {
  /** GW2EI's own `hits`: every row that is not one of its no-damage markers. */
  attempt_hits: number
  glance: number
  missed: number
  evaded: number
  blocked: number
  invulned: number
  interrupted: number
  /**
   * This skill produced at least one non-direct (condition) damage row.
   * Every strike-damage surface downstream uses it as a skip filter.
   */
  indirect: boolean
}

/**
 * Mirrors the legacy `PerTargetStatsOut` field-for-field, minus `enemy_id`
 * (the enclosing map's key here, as the target's ENTITY id). `interrupts`
 * and `downs_contribution_damage` are not derivable from any other block.
 *
 * Phase B (native-format-gap-closure Task 4) widened this from 7 fields to
 * 23, mirroring `PerTargetStatsOut`'s own widening above -- see that
 * interface's doc comment for the `direct_damage`/`connected_direct_dmg`
 * distinction and why `critable_direct_count` has no ei-json counterpart.
 */
export interface PerTargetDetail {
  connected_hits: number
  connected_damage: number
  against_downed_count: number
  downed: number
  killed: number
  interrupts: number
  /**
   * arcdps-methodology down-contribution DAMAGE for downs of this specific
   * target -- NOT GW2EI's 90%-to-downstate-window algorithm.
   */
  downs_contribution_damage: number
  direct_count: number
  direct_damage: number
  crit_count: number
  crit_damage: number
  flank_count: number
  glance_count: number
  critable_direct_count: number
  against_downed_damage: number
  missed: number
  evaded: number
  blocked: number
  invulned: number
  applied_total: number
  applied_duration_ms: number
  applied_downs_contribution: number
  applied_duration_downs_contribution_ms: number
}

/**
 * One `(entity, target)` pair. `total` is ungated; `detail` and `by_skill`
 * come from the `skillDamage: true`-gated families, so a row can
 * legitimately carry `total` alone.
 */
export interface PerTarget {
  total: number
  /**
   * Grouped under one key rather than flattened so its absence has a
   * single unambiguous signal instead of 23 fabricated zeros.
   */
  detail?: PerTargetDetail
  /** Per-(entity, target, skill) outgoing damage, keyed by skill id. */
  by_skill?: Record<string, SkillRow>
}

export interface DamageEntity {
  total: number
  dps: number
  taken: number
  /**
   * Enemy players this entity landed the DOWNING blow on. An outgoing
   * outcome; the incoming mirrors are `DefensesEntity.downs_taken`/
   * `deaths`, the same split GW2EI makes.
   */
  downs_dealt: number
  /** Enemy players this entity landed the KILLING blow on. */
  kills_dealt: number
  /**
   * Breakbar damage this entity DEALT. Outgoing, hence here rather than on
   * `defenses`, whose `breakbar_count`/`breakbar_damage` are its INCOMING
   * mirror. Feeds ei-json's `dpsAll[0].breakbarDamage`.
   */
  breakbar_damage_dealt: number
  /**
   * Keyed by the TARGET's entity id. Sparse; omitted when empty. A UNION of
   * three legacy per-enemy families, so a target can appear with `detail`
   * and no damage `total`.
   */
  per_target?: Record<string, PerTarget>
  /** OUTGOING per-skill damage, keyed by skill id. Present only when the per-skill compute gate (`skillDamage: true`) was on. */
  by_skill?: Record<string, SkillRow>
  /** INCOMING per-skill damage, keyed by skill id -- mirroring this row's own `total`/`taken` pair. Same gate as `by_skill`. */
  by_skill_taken?: Record<string, SkillRow>
}

export interface DamageBlock {
  squad: DamageSquad
  by_entity: ByEntity<DamageEntity>
}

/* --- defenses / hit_stats / cc blocks ------------------------------------ */

/** Incoming defenses. Mirrors the legacy `DefensesOut` field-for-field. */
export interface DefensesEntity {
  blocked_count: number
  evaded_count: number
  dodge_count: number
  missed_count: number
  interrupted_count: number
  invulned_count: number
  strike_count: number
  strike_damage: number
  power_count: number
  power_damage: number
  condition_count: number
  condition_damage: number
  life_leech_count: number
  life_leech_damage: number
  barrier_count: number
  barrier_damage: number
  breakbar_count: number
  breakbar_damage: number
  /** Incoming crowd control. */
  received_cc_count: number
  received_cc_duration_ms: number
  /** Boons stripped OFF this player -- the incoming counterpart of `SupportEntity.strips`. */
  boon_strips_taken: number
  boon_strips_taken_duration_ms: number
  /**
   * Times this entity entered downstate -- GW2EI's
   * `defenses[0].downCount`. The outgoing mirrors live on
   * `DamageEntity.downs_dealt`/`kills_dealt`.
   */
  downs_taken: number
  /** Times this entity died -- GW2EI's `defenses[0].deadCount`. */
  deaths: number
}

export interface DefensesBlock {
  by_entity: ByEntity<DefensesEntity>
}

/**
 * Outgoing hit quality. Mirrors the legacy `HitStatsOut` field-for-field.
 * `above90_*` counts/damage are against a target at or above 90% health.
 */
export interface HitStatsEntity {
  crit_count: number
  crit_damage: number
  flank_count: number
  glance_count: number
  moving_count: number
  connected_count: number
  connected_damage: number
  direct_count: number
  direct_damage: number
  condition_count: number
  condition_damage: number
  critable_direct_count: number
  against_downed_count: number
  against_downed_damage: number
  life_leech_count: number
  life_leech_damage: number
  above90_power_count: number
  above90_power_damage: number
  above90_condition_count: number
  above90_condition_damage: number
}

export interface HitStatsBlock {
  by_entity: ByEntity<HitStatsEntity>
}

/** Aggregates `Role::Squad` entities ONLY. */
export interface CcSquad {
  applied_total: number
  applied_duration_ms: number
}

/**
 * Mirrors the legacy `CcOut` field-for-field. Incoming CC lives on
 * `DefensesEntity.received_cc_count`/`received_cc_duration_ms` instead.
 */
export interface CcEntity {
  applied_total: number
  applied_duration_ms: number
  stun_breaks: number
  removed_stun_duration_ms: number
}

/**
 * One incoming crowd-control application, kept attributed -- the detail
 * behind `DefensesEntity.received_cc_count` and the `series.cc_taken` lane,
 * both of which count exactly these rows and then keep only the tally.
 */
export interface CcTakenRow {
  /** Milliseconds from fight start, on the same footing as the series buckets. */
  time_ms: number
  /**
   * Entity id of whoever applied it. Omitted when the caster is not in the
   * roster at all (a gadget, an environmental source) -- the row is still
   * kept, because it happened to a real player.
   */
  src?: number
  /**
   * ALMOST NEVER the skill that was cast. arcdps substitutes one of its own
   * generic control ids, so this names the EFFECT and the cause is lost.
   * Resolve it through `catalogs.skills[skill_id].control_kind` rather than
   * hardcoding ids. Measured on real 40-player WvW fights: every incoming-CC
   * row carried a generic id, none carried a real skill.
   */
  skill_id: number
  duration_ms: number
}

export interface CcBlock {
  squad: CcSquad
  by_entity: ByEntity<CcEntity>
  /**
   * Every incoming CC application, keyed by the entity that TOOK it.
   *
   * Gated on `timeseries`, like the `cc_taken` lane it decomposes, while
   * the rest of this block is always computed -- so `coverage.cc` does NOT
   * speak for it and this field's own absence is the gate signal:
   * `undefined` means the pass never ran, an empty object means it ran and
   * the squad took no CC. Rows are chronological within each entity, and
   * each entity's row count equals its `received_cc_count`.
   */
  taken_events?: ByEntity<CcTakenRow[]>
}

/* --- boons / support / contribution / healing blocks --------------------- */

/**
 * Mirrors the legacy `GenerationOut` field-for-field. WASTED fields are
 * rounded to 3 decimals and omitted when exactly zero -- read them as 0
 * when absent.
 */
export interface GenerationRow {
  self_pct: number
  group_pct: number
  squad_pct: number
  self_wasted?: number
  group_wasted?: number
  squad_wasted?: number
}

/**
 * One `[[time_ms_from_log_start, stacks], ...]` step timeline.
 *
 * Always opens with a `[0, 0]` pair and never carries two pairs at one
 * timestamp. Duration buffs report 0/1; only intensity buffs (Might,
 * Stability, most damaging conditions) exceed 1.
 */
export type StateTimeline = [number, number][]

/**
 * A buff's stack timeline split by who applied it, keyed by SOURCE ENTITY
 * ID -- joining back into `entities[]` like every other key in this format.
 *
 * The upstream analysis keys these by the applier's character NAME; native
 * does not, both because a name is identity data this format confines to
 * `entities[]` and because two players sharing a character name collide
 * onto one key.
 */
export interface PerSourceStates {
  /** Keyed by the applying entity's id. */
  by_source: Record<string, StateTimeline>
  /**
   * Every applier that resolves to no `entities[]` row at all, merged into
   * one timeline -- so those applications are neither dropped nor given a
   * fabricated entity id. Normally absent.
   */
  unresolved?: StateTimeline
}

/**
 * Mirrors the legacy `BoonOut` field-for-field, minus `id` (the map key) and
 * `name` (resolve via `catalogs.buffs`) -- plus the two timeline fields,
 * which need `{ timeseries: true }`.
 */
export interface BoonRow {
  uptime_pct: number
  avg_stacks?: number
  generation: GenerationRow
  /**
   * The fused stack timeline. `{ timeseries: true }` only.
   *
   * May be `[]`, meaning the pass ran and this entity never held the buff
   * -- a real timeline always has at least its leading `[0, 0]`, so `[]` is
   * unambiguous, and the field's presence is the signal the gate was on.
   */
  states?: StateTimeline
  /** The same timeline split by applier. `{ timeseries: true }` only. */
  per_source?: PerSourceStates
  /**
   * The boon this entity APPLIED, split by the skill that probably caused
   * it. An ESTIMATE from cast->apply timing: arcdps records no causing
   * skill. `other_ms` (trait/relic procs, unmatched pulses) is typically
   * 30-70% and must be shown. Absent when the entity applied none of this
   * boon, and on pre-2026-05 logs.
   */
  sources?: BoonSourcesRow
}

/**
 * Applied duration in ms summed over targets (stack-ms for Might and
 * Stability). Skill ids resolve through `catalogs.skills`.
 */
export interface BoonSourcesRow {
  by_skill: Record<string, number>
  other_ms: number
}

/**
 * entity id -> buff id -> row. Two levels of real ids, no positional joins.
 *
 * Two gates, like `ReplayBlock`: the uptime/generation numbers are computed
 * on every parse, `BoonRow.states`/`per_source` need `{ timeseries: true }`.
 * So `coverage.boons === "present"` is about the uptime half ONLY and says
 * nothing about whether timelines are here -- check the fields.
 */
export interface BoonsBlock {
  by_entity: ByEntity<Record<string, BoonRow>>
}

/**
 * One enemy's condition timeline, split by the squad member who applied it.
 *
 * There is no sibling fused `states` here, unlike `BoonRow`: the enemy-side
 * pass computes only the source split, and summing sources would not
 * reconstruct a total (two appliers holding the same duration condition
 * overlap rather than stack).
 */
export interface ConditionRow {
  per_source: PerSourceStates
}

/**
 * enemy entity id -> condition buff id -> row. Wholly gated on
 * `{ timeseries: true }`, so unlike `boons` its `coverage` entry does settle
 * the question.
 *
 * Appliers are narrowed to the SQUAD -- an enemy-applied condition on
 * another enemy is real but has no consumer -- so
 * `PerSourceStates.unresolved` is always absent here.
 */
export interface ConditionsBlock {
  by_entity: ByEntity<Record<string, ConditionRow>>
}

/**
 * One condition or control effect held BY a squad player: how long it was
 * up, and when.
 *
 * The squad-side counterpart to `ConditionRow` (enemy-side) and the missing
 * half of `BoonRow` (squad-side, but only the 12 boons). `CcBlock` is not a
 * substitute — it counts crowd-control events, which carries no timeline.
 */
export interface SelfEffectRow {
  /** Percent of the fight with at least one stack held. */
  uptime_pct: number
  /**
   * Time-weighted mean stack count. Present for intensity-stacking effects
   * (the 6 `BuffStackType.Stacking` conditions), omitted for duration ones
   * rather than
   * reported as a meaningless zero — the same rule `BoonRow.avg_stacks`
   * follows.
   */
  avg_stacks?: number
  /**
   * The fused stack timeline. NOT optional, unlike `BoonRow.states`: this
   * whole block rides one gate, so if the block is here the timeline is.
   */
  states: StateTimeline
}

/**
 * squad entity id -> buff id -> row, for the 14 conditions plus Stun (872)
 * and Daze (833). Wholly gated on `{ timeseries: true }`, so unlike `boons`
 * its `coverage` entry does settle the question.
 */
export interface SelfEffectsBlock {
  by_entity: ByEntity<Record<string, SelfEffectRow>>
}

/**
 * One squad player's uptime for one non-boon, non-condition buff.
 *
 * No `states`: nothing plots a sigil's stack count over time, and a
 * timeline per player per sigil would multiply this block's payload by an
 * order of magnitude for a graph no consumer draws.
 */
export interface SquadBuffRow {
  /** Percent of the fight with at least one stack held. */
  uptime_pct: number
  /**
   * Time-weighted mean stack count. Present for intensity-stacking buffs,
   * omitted for duration ones rather than reported as a meaningless zero --
   * the same rule `BoonRow.avg_stacks` and `SelfEffectRow.avg_stacks`
   * follow.
   */
  avg_stacks?: number
}

/**
 * squad entity id -> buff id -> row, for every buff that is neither one of
 * the 12 boons nor a condition/control effect: sigils, relics, food,
 * utilities, auras, signets, trait buffs.
 *
 * The third piece of the population Elite Insights keeps in one
 * `buffUptimes` array, and the only one of the three that is ALWAYS-ON --
 * it emits uptime only, at the cost `boons`' own always-on half already
 * carries, so no option gates it. The three id sets are disjoint by
 * construction, which is what lets a consumer concatenate them.
 */
export interface SquadBuffsBlock {
  by_entity: ByEntity<Record<string, SquadBuffRow>>
}

/**
 * How much of the enemy's attention each squad player drew, from the enemy
 * cast-start census arcdps's enemy-event filter leaves in the log: a
 * cast-start row survives the filter exactly when its target is squad-side,
 * which makes the surviving rows a census of enemy activity aimed at the
 * squad rather than a sample of it.
 *
 * Always-on, like `SquadBuffsBlock` -- one linear scan of the event list.
 *
 * ABSENT ENTIRELY on a log from an arcdps build before 2026-05: that era
 * emits no enemy cast-start rows at all (measured across 4,143 real WvW
 * logs), so no flag and no future pass can fill this in. `coverage.focus`
 * then reads `"unsupported"` and this block is omitted -- treat that as
 * "not measurable here", NEVER as "nobody was targeted". `"empty"` is
 * reserved for a log that could have carried the census and did not.
 *
 * Counts casts from enemy PLAYERS only, so on a PvE log every row is zero
 * and `coverage.focus` reads `"empty"`: an NPC does not choose a target the
 * way a player does.
 */
export interface FocusBlock {
  /** Squad players in the `focus_index` denominator. */
  squad_size: number
  /** Enemy cast-starts aimed at any squad member. */
  total_casts: number
  /**
   * Enemy cast-starts aimed at squad MINIONS -- pets, clones, phantasms,
   * spirit weapons, turrets, gyros -- 8.3% of the census on a 4,143-log WvW
   * corpus. NOT part of `total_casts` and not scored into `focus_index`:
   * folding them in measurably weakens the index's commander separation on
   * every holdout slice, because a cast aimed at your pet is not the enemy
   * shooting you.
   */
  total_minion_casts: number
  /**
   * The window before a down that `FocusEntityRow.pre_down_casts` counts
   * in. Read it from here rather than hardcoding it.
   */
  pre_down_window_ms: number
  /**
   * Mean damage of one connecting enemy strike on a squad member in this
   * log. The scale `FocusSkillRow.damage_total` is read against. Strike
   * damage only -- condition ticks and defiance-bar results excluded.
   */
  mean_strike_damage: number
  /**
   * Per-skill diagnostics, ascending by skill id. POOL THESE ACROSS LOGS:
   * the median enemy skill connects three times in one WvW log, which is
   * why each row carries `hits` and `damage_total` rather than a mean.
   */
  skills?: FocusSkillRow[]
  by_entity: ByEntity<FocusEntityRow>
}

/** One squad player's share of the enemy's attention. */
export interface FocusEntityRow {
  /** Enemy cast-starts whose target was this player. */
  casts_drawn: number
  /**
   * Enemy cast-starts whose target was one of this player's minions,
   * attributed through the row's owner instid. A separate axis from
   * `casts_drawn`, never summed into it.
   */
  casts_drawn_minions: number
  /**
   * This player's share of `FocusBlock.total_casts` over an even
   * `1 / squad_size` share. `1` is exactly average, `3` is three times what
   * an evenly-targeted squad member would draw. Zero for everyone when
   * `total_casts` is zero.
   */
  focus_index: number
  downs: number
  /**
   * Casts aimed at this player within `pre_down_window_ms` of one of their
   * downs. Windows around successive downs may overlap and a cast inside
   * two of them counts twice -- deliberately, so a player downed twice
   * under sustained fire reads high.
   */
  pre_down_casts: number
  /**
   * `casts_drawn` split by enemy skill, ascending by skill id. Sums to
   * `casts_drawn` exactly; minion-targeted casts are excluded. Absent when
   * the player drew no casts.
   */
  casts_by_skill?: FocusEntitySkillRow[]
}

/** One enemy skill's cast-starts aimed at one squad player. */
export interface FocusEntitySkillRow {
  /** Resolves through `Catalogs.skills`. */
  skill: number
  casts: number
}

/**
 * One enemy skill's activity against the squad. The two halves come from
 * DIFFERENT event streams and neither bounds the other: a skill can have
 * casts and no hits (missed, blocked, target moved) or hits and no casts
 * (an instant, which emits no animation row).
 */
export interface FocusSkillRow {
  /** Resolves through `Catalogs.skills`. */
  skill: number
  casts_at_squad: number
  hits: number
  damage_total: number
}

/**
 * Per-player minion damage-TAKEN rollups, gated on `{ skillDamage: true }`.
 * One entry per player that HAS minions -- a player with none is absent
 * rather than carrying an empty array.
 */
export interface MinionsBlock {
  by_entity: ByEntity<MinionRow[]>
}

/**
 * One minion group belonging to one player. `minion_id` resolves through
 * `Catalogs.minions`, which carries the species id and name -- identity
 * lives there because no block in this format inlines a readable name.
 */
export interface MinionRow {
  minion_id: number
  /** The damage this species took, keyed by skill id. */
  taken: Record<string, MinionSkillTakenRow>
}

/**
 * One minion group's damage-taken row for one skill.
 *
 * Deliberately NOT a `SkillRow`: that row carries `crit_hits`/`flank_hits`,
 * which a damage-taken rollup does not have, while this one carries the
 * outcome counters inline rather than nested in `outcomes`.
 */
export interface MinionSkillTakenRow {
  total: number
  /** Attempts, marker rows excluded. */
  hits: number
  /** `HasHit` rows only. */
  connected_hits: number
  min: number
  max: number
  blocked: number
  evaded: number
  glance: number
  missed: number
  invulned: number
  interrupted: number
  /** Condition damage rather than strike damage. */
  indirect: boolean
}

/** Mirrors the legacy `SupportOut` field-for-field. */
export interface SupportEntity {
  cleanses: number
  cleanses_self: number
  /**
   * Conditions removed from a MINION owned by a genuine squad player --
   * the arcdps-parity extra, NOT part of GW2EI's numbers.
   *
   * GW2EI's `ConditionCleanseCount` loops `foreach (Player p in
   * log.PlayerList)`, so a condition cleansed off a ranger pet, necro
   * minion, mesmer clone or revenant spirit is counted zero times. The
   * in-game arcdps meter folds pets into their master and does count them,
   * which is why arcdps reads a few percent higher than EI for the same
   * fight (measured: +3.85% squad-wide on a 49-player WvW log).
   *
   * Never folded into `cleanses`, so EI-parity consumers are unaffected.
   * Never folded into `cleanses`. For the in-game meter's number read the
   * `cleanses_arcdps` family below instead of summing these.
   */
  cleanses_minions: number
  /**
   * The in-game arcdps meter's OWN cleanse methodology -- an independent
   * count, NOT a correction to `cleanses`/`cleanses_self`/`cleanses_minions`
   * and never to be summed with them. Transcribed from the reference code
   * arcdps' author published on 2026-08-26: stability only counts when more
   * than one stack came off, self-consumed blind never counts, the condition
   * dump a player takes on going down is subtracted back out, pets fold into
   * their master, and there is no squad/non-squad discrimination.
   *
   * Three buckets because the number the in-game meter displays depends on
   * that window's "vs npcs"/"from npcs" toggles. Sum the ones your reader
   * has enabled: `cleanses_arcdps` alone is both-off; add
   * `cleanses_arcdps_on_minion` for "vs npcs", `cleanses_arcdps_by_minion`
   * for "from npcs".
   */
  cleanses_arcdps: number
  /** "from npcs" adjustment: the remover was this player's pet/minion. */
  cleanses_arcdps_by_minion: number
  /** "vs npcs" adjustment: the condition came off a pet/minion. */
  cleanses_arcdps_on_minion: number
  strips: number
  /** The strip twin of `cleanses_arcdps`, same bucketing. */
  strips_arcdps: number
  /** "from npcs" adjustment: the boon was stripped by this player's pet. */
  strips_arcdps_by_minion: number
  /** "vs npcs" adjustment: the boon came off an enemy pet/minion. */
  strips_arcdps_on_minion: number
  strips_duration_ms: number
  resurrects: number
}

export interface SupportBlock {
  by_entity: ByEntity<SupportEntity>
}

/** Mirrors the legacy `ContributionOut` field-for-field. */
export interface ContributionRow {
  damage: number
  cc: number
  strips: number
  /**
   * Removed duration (ms) of the boons counted by `strips`; EI-JSON's
   * `support[0].boonStripDownContributionTime` (in seconds) for the
   * outgoing direction.
   */
  strips_duration_ms: number
  movement_impairing: number
}

/** Both directions of the arcdps-methodology down contribution. */
export interface ContributionEntity {
  downs_contribution: ContributionRow
  downed_by: ContributionRow
  /**
   * `downs_contribution.damage` sliced by the skill that dealt it, keyed by
   * skill id as a decimal string. Sparse -- only skills with a nonzero
   * credit appear -- and omitted entirely when there are none. Ungated:
   * the contribution pass is always-on, unlike the per-skill DAMAGE rows on
   * `blocks.damage`, which is why it lives here rather than beside them.
   */
  downs_contribution_by_skill?: Record<string, number>
}

export interface ContributionBlock {
  by_entity: ByEntity<ContributionEntity>
}

/** Mirrors the legacy `HealingOut` field-for-field. */
export interface HealingEntity {
  outgoing_total: number
  outgoing_allies: number
  outgoing_self: number
  barrier_out: number
  downed_healing_out: number
  /**
   * Whether this player's OWN arcdps healing-stats addon reported to the
   * log -- GW2EI's `RunningExtension` roster membership.
   *
   * This is NOT implied by `outgoing_total > 0`. A peer's addon can relay
   * heals on a player's behalf, so a row with real healing numbers and
   * `runs_extension: false` is normal: those numbers are what someone else
   * saw, not a complete self-report. Use this, not the totals, to decide
   * whether to mark a player's healing "partial".
   */
  runs_extension: boolean
  /**
   * The per-ally / per-skill breakdowns. Omitted when that pass did not
   * run -- the "not measured" signal, as distinct from a measured zero.
   *
   * Note the cumulative healing SERIES is not here; it lives at
   * `EntitySeries.healing_1s`, because what a field belongs to in this
   * format is its grid and its gate, not its subject matter.
   */
  detail?: HealingDetailCols
}

/**
 * The three per-ally / per-skill breakdowns of one entity's outgoing
 * healing and barrier.
 */
export interface HealingDetailCols {
  /**
   * Keyed by the ALLY's entity id (EI's positional
   * `outgoingHealingAllies`/`outgoingBarrierAllies` over `log.Friendlies`).
   * Within a PRESENT map, an absent ally is a MEASURED zero; the optional
   * `HealingEntity.detail` one level up carries "not measured". The healer
   * appears at its own id -- self-healing is one of these cells, exactly as
   * in GW2EI, not a separate scalar.
   */
  by_ally: Record<string, AllyHealingRow>
  /** EI's `totalHealingDist`, keyed by skill id. */
  by_skill: Record<string, HealSkillRow>
  /**
   * EI's `totalBarrierDist`, keyed by skill id. A separate map rather than
   * a column on `by_skill`: a skill can appear in one and not the other,
   * and merging them would force every healing row to publish a barrier it
   * never measured.
   */
  barrier_by_skill: Record<string, HealSkillRow>
}

/** One cell of `HealingDetailCols.by_ally`. */
export interface AllyHealingRow {
  healing: number
  /** The subset of `healing` that landed while the ally was downed. */
  downed_healing: number
  barrier: number
}

/**
 * One skill's row of EI's `totalHealingDist` / `totalBarrierDist`.
 *
 * `hits`/`min`/`max` count EVERY event in the group -- GW2EI's healing dist
 * has no `HasHit` gate, unlike its damage dist, which is why this row
 * carries one hit count where `SkillRow` carries three.
 */
export interface HealSkillRow {
  total: number
  /**
   * EI's `totalDownedHealing`. Omitted when zero, which is ALWAYS on a
   * barrier row: `EXTJsonBarrierDist` has no downed field at all, so a zero
   * there would invent a measurement GW2EI never makes.
   */
  total_downed?: number
  hits: number
  min: number
  max: number
  /** The group contains at least one healing-over-time tick. */
  indirect: boolean
}

export interface HealingBlock {
  /**
   * The addon's own registration descriptor -- GW2EI's `usedExtensions`
   * entry minus the roster, which lives per-entity on
   * `HealingEntity.runs_extension`. Absent only on a block that somehow
   * exists without a registration row; the whole block is omitted when the
   * extension is absent, so in practice this is present.
   */
  extension?: HealingExtensionDesc
  by_entity: ByEntity<HealingEntity>
}

/**
 * Mirrors GW2EI's `ExtensionDesc` minus `runningExtension` and `name` --
 * this descriptor hangs off the healing block, so which extension it
 * describes is never in question.
 */
export interface HealingExtensionDesc {
  /**
   * The addon's self-reported version string, e.g. `"2.16rc1"`.
   * `"Unknown"` when the registration row carries no decodable one --
   * GW2EI's own default for the same field.
   */
  version: string
  revision: number
  signature: number
}

/* --- rotation / damage_mods / missiles / replay / series blocks ---------- */

/**
 * One cast. Mirrors the legacy `CastOut` field-for-field, plus `skill_id`
 * hoisted from the enclosing skill grouping so this is a flat,
 * time-ordered cast list per entity.
 */
export interface CastRow {
  skill_id: number
  cast_time_ms: number
  duration_ms: number
  /** Negative when the cast was interrupted/cancelled early. */
  time_gained_ms: number
  quickness: number
  /**
   * Skill id of the enemy strike that interrupted this cast. Absent when the
   * cast wasn't interrupted, or the caster cancelled it themselves.
   */
  interrupted_by?: number
}

/**
 * Mirrors the legacy `AftercastOut`. Durations are MILLISECONDS (GW2EI
 * emits the same quantities as seconds).
 *
 * NOTE the name collision GW2EI bequeathed: `wasted_count` is a
 * CAST-INTERRUPT count, unrelated to the boon-generation `*_wasted` fields
 * under `boons`.
 */
export interface Aftercast {
  /** Casts that skipped their aftercast. */
  saved_count: number
  saved_ms: number
  /** Casts interrupted before firing. */
  wasted_count: number
  /** Already the positive "time lost" figure. */
  wasted_ms: number
}

export interface RotationEntity {
  /**
   * This entity's casts, in cast-start order. Present exactly when the cast
   * gate (`rotation: true`) was on -- an EMPTY array means the pass ran and
   * this entity cast nothing, while an absent field means it never ran.
   * `aftercast` below is always-on, so the block's `coverage` cannot answer
   * that question and this field's presence is the gate record.
   */
  casts?: CastRow[]
  /**
   * Cast counters, computed unconditionally for squad players (always
   * present on their rows). Absent on enemy-player rows: aftercast is
   * measured for the squad only.
   */
  aftercast?: Aftercast
}

export interface RotationBlock {
  by_entity: ByEntity<RotationEntity>
}

/**
 * One damage-modifier row. `id` (the map key) is SIGNED -- negative means
 * incoming -- so one map naturally separates outgoing from incoming.
 */
export interface DamageModRow {
  hit_count: number
  total_hit_count: number
  damage_gain: number
  total_damage: number
}

/**
 * One entity's damage modifiers, in the two scopes GW2EI evaluates them at.
 * Neither is derivable from the other: `overall` counts every qualifying
 * hit, including hits on agents that are not targets at all (enemy minions),
 * while `per_target` restricts to one foe.
 */
export interface DamageModEntity {
  /** Whole fight. Keyed by the signed damage-modifier id as a decimal string. */
  overall: Record<string, DamageModRow>
  /**
   * Restricted to one foe, keyed by the TARGET's entity id then by the
   * signed modifier id. Sparse in both dimensions. The per-target split is
   * the expensive half and the native path does not compute it, so an
   * absent `per_target` on a present block means "the split was not
   * computed", not "there was none".
   */
  per_target?: Record<string, Record<string, DamageModRow>>
}

export interface DamageModsBlock {
  by_entity: ByEntity<DamageModEntity>
  /**
   * SPEC name (`"Firebrand"`, matching an entity's `elite_spec` or, for a
   * core build, its `profession`) -> the signed modifier ids that belong
   * to that spec rather than to the shared pool -- relics, food, squad
   * buffs, whose gain every benefiting player is credited with. Elite
   * Insights' top-level `personalDamageMods`.
   *
   * Omitted when the classification is unavailable. Read an absent or
   * empty map as UNCLASSIFIED, never as "nothing is personal": filtering
   * on the latter reading hides every modifier there is.
   */
  personal?: Record<string, number[]>
}

export interface MissilesSquad {
  fired: number
  hit: number
  denied: number
  incoming_fired: number
  incoming_denied: number
}

/** Mirrors the legacy `PlayerMissilesOut`, minus `agent_addr`/`account` (identity already lives on this row's own `entities[]` entry). */
export interface MissilesEntity {
  fired: number
  hit: number
  denied: number
  reflected_at_self: number
}

/**
 * `squad` is REQUIRED, like every other squad aggregate in this format
 * (`damage`, `cc`, `series`): when the block is present, so is its
 * aggregate.
 */
export interface MissilesBlock {
  squad: MissilesSquad
  by_entity: ByEntity<MissilesEntity>
}

export interface ReplayBounds {
  min_x: number
  min_y: number
  max_x: number
  max_y: number
}

/**
 * One entity's replay track. `samples` are `[t_ms, x, y]` triples;
 * `down_intervals`/`dead_intervals` are `[start_ms, end_ms]` pairs.
 * `name`/`team`/`commander`/`is_squad` are dropped versus the legacy
 * `ReplayTrackOut` -- they live on this entity's own `entities[]` row.
 *
 * The intervals are ALSO on `ReplayIntervals`, and that is deliberate: the
 * track roster covers enemy players too, whom the always-on intervals pass
 * never walks, so dropping them here would lose that history entirely. For
 * an entity present in both, the two copies are the same values.
 */
export interface ReplayTrack {
  samples: [number, number, number][]
  down_intervals: [number, number][]
  dead_intervals: [number, number][]
  /**
   * Disconnect/not-yet-spawned windows, half-open like the two above. See
   * `ReplayIntervals.dc` for the GW2EI divergence and the log-end rule.
   */
  dc_intervals: [number, number][]
}

/**
 * One SQUAD entity's activity window. `down`/`dead` are `[start_ms, end_ms]`
 * pairs.
 *
 * `active_ms` is carried rather than derivable: matching GW2EI, it subtracts
 * dead time and NOT down time. Recomputing it as "neither downed nor dead"
 * under-reports every player who went down.
 */
export interface ReplayIntervals {
  start_ms: number
  end_ms: number
  active_ms: number
  down: [number, number][]
  dead: [number, number][]
  /**
   * Disconnect/not-yet-spawned windows (`CBTS_DESPAWN` to the matching
   * `CBTS_SPAWN`), half-open `[start_ms, end_ms)` like `down`/`dead`, and
   * NOT mutually exclusive with them -- an agent can despawn while dead.
   *
   * An agent still disconnected at log end gets **no interval at all** for
   * that trailing window; it is dropped, not closed at the log's end. So
   * `end_ms - start_ms` minus summed `dc` over-counts activity for anyone
   * who disconnects and never returns -- use `active_ms`.
   */
  dc: [number, number][]
  /**
   * GW2EI's `distToCom` -- mean distance to the commander over this actor's
   * active polls, in world inches.
   *
   * Three states, and the first two must not be collapsed: **absent** means
   * the position pass never ran (`{ replay: true }` was not passed, nothing
   * was measured); **`-1`** means the pass ran and nothing qualified (GW2EI's
   * own sentinel); **`>= 0`** is a real distance (`0` is legitimate -- the
   * commander's own value).
   *
   * These two scalars are the only part of `ReplayBlock.by_entity` that
   * depends on the `{ replay: true }` gate; every interval field above is
   * computed on every parse and is identical with and without it.
   */
  dist_to_com?: number
  /** GW2EI's `stackDist`, against the squad centre. Same three states and same gate as `dist_to_com`. */
  stack_dist?: number
}

/**
 * The fixed world rectangle a WvW map's arena image covers, and the image
 * itself: everything needed to project `ReplayTrack.samples` onto a map
 * without knowing anything about GW2 map geometry.
 *
 * Positions in this format are raw world (game-inch) coordinates -- what
 * arcdps records, and projection-independent. Plotting them needs the
 * per-map world rect, which is static GW2 data axilog already holds, so the
 * rect travels with the samples rather than being re-transcribed by every
 * consumer.
 *
 * World y grows northward, image y grows downward, so the y axis flips:
 *
 * ```js
 * const px = (x - a.world_min_x) / (a.world_max_x - a.world_min_x) * a.image_width
 * const py = (1 - (y - a.world_min_y) / (a.world_max_y - a.world_min_y)) * a.image_height
 * ```
 *
 * Scale both by `canvas / image_*` to render at any size. Nothing here is
 * pre-rounded or pre-rescaled -- GW2EI's `combatReplayMetaData` carries the
 * image size squeezed to a 750px maximum dimension and an `inchToPixel`
 * rounded to three decimals, both artifacts of its renderer. You can derive
 * those from these numbers; you cannot recover these from those.
 */
export interface Arena {
  /** The arena image's native width in pixels. */
  image_width: number
  /** The arena image's native height in pixels. */
  image_height: number
  image_url: string
  /** World (game-inch) x of the image's LEFT edge. */
  world_min_x: number
  /** World y of the image's BOTTOM edge -- the LARGER `py`, because of the flip. */
  world_min_y: number
  /** World x of the image's RIGHT edge. */
  world_max_x: number
  /** World y of the image's TOP edge. */
  world_max_y: number
}

/** The gated half of `ReplayBlock` -- present only under `{ replay: true }`. */
export interface ReplayTracks {
  /** Shared polling interval for every track. */
  poll_ms: number
  bounds?: ReplayBounds
  /**
   * The static geometry that turns `ReplayTrack.samples` into a picture.
   *
   * Omitted when the log's map id has no known arena. You then have only
   * `bounds`, which is the union of the OBSERVED positions rather than a
   * fixed frame -- so it is not comparable between two logs on the same map.
   */
  arena?: Arena
  /** Keyed by entity id. Wider than `ReplayBlock.by_entity`: enemy players appear here too. */
  by_entity: ByEntity<ReplayTrack>
}

/**
 * Two halves on two different gates -- the only block in the format shaped
 * this way. `by_entity` (down/dead intervals, squad only) is computed on
 * every parse; `tracks` (positions) needs `{ replay: true }`. So
 * `coverage.replay === "present"` does NOT mean positions are available --
 * check `tracks` for that.
 */
export interface ReplayBlock {
  /** Keyed by entity id. Squad players only. */
  by_entity: ByEntity<ReplayIntervals>
  tracks?: ReplayTracks
  /**
   * Glider deploy/stow windows. Omitted (not `[]`) when the log has none.
   *
   * A flat list rather than an entity-keyed map: `CBTS_GLIDER` is not
   * restricted to the squad, so a window can belong to an agent that never
   * becomes a tracked entity. `agent_addr` is always present, `entity_id`
   * only when the join resolves.
   */
  gliding?: GliderOut[]
  /** Transformation (mount/tonic/form) windows. Same shape rules as `gliding`. */
  transformations?: TransformationOut[]
  /**
   * Capture-point areas as decoded. Empty on every log written before
   * arcdps build 20260602, which does not emit the family at all.
   */
  captures?: CaptureOut[]
  /** The renderable projection of `captures`. Neither form reconstructs the other. */
  decorations?: DecorationOut[]
}

/**
 * One glider deployment. A MISSING `end_ms` means the glider was still
 * deployed at the last event in the log -- not that it closed at log end.
 */
export interface GliderOut {
  entity_id?: number
  agent_addr: number
  start_ms: number
  end_ms?: number
}

/** One transformation window. */
export interface TransformationOut {
  entity_id?: number
  agent_addr: number
  /**
   * The arcdps SESSION-LOCAL id -- meaningless across logs on its own.
   * `guid` is the portable identity, and is omitted when the log carried no
   * `CBTS_IDTOGUID` mapping for this id.
   */
  transformation_id: number
  guid?: string
  start_ms: number
  end_ms?: number
}

/**
 * The arcdps "wrbg" capture owner. `white` is unowned/neutral. An owner
 * index arcdps adds later serializes as `unknown_<n>` rather than folding
 * into `white`, which is why this is not a closed union.
 */
export type CaptureOwner = 'white' | 'red' | 'blue' | 'green' | string

/** One capture-point area over its lifetime. */
export interface CaptureOut {
  /** Almost never resolves -- a capture point is a gadget, not a tracked entity. */
  entity_id?: number
  agent_addr: number
  start_ms: number
  /**
   * Omitted when the area never got a hide row and no later show superseded
   * it. Deliberately NOT defaulted to the gadget's last-aware time here --
   * that substitution is a rendering decision, made in `DecorationOut`.
   */
  end_ms?: number
  original_owner: CaptureOwner
  /** Omitted when no geometry row ever arrived. Such an area produces no decoration. */
  shape?: CaptureShapeOut
  owner_states: OwnerStateOut[]
  progress_states: ProgressStateOut[]
}

/**
 * The capture area's geometry, in WORLD coordinates. The circle case is the
 * arcdps single-point overload (radius around the gadget), not a degenerate
 * polygon.
 */
export type CaptureShapeOut =
  | { kind: 'circle'; radius: number }
  | { kind: 'polygon'; points: [number, number][] }

/** At `time_ms` the area was held by `from` and being taken by `by`. */
export interface OwnerStateOut {
  time_ms: number
  from: CaptureOwner
  by: CaptureOwner
}

/** A run of progress samples sharing one owner pair. */
export interface ProgressStateOut {
  from: CaptureOwner
  by: CaptureOwner
  /** `by` is nobody, so the bar is falling back toward `from` rather than being captured. */
  decaying: boolean
  /** `[time_ms, percent]`, percent in 0..100 at 2 decimal places. */
  progress: [number, number][]
}

/** One drawable environment decoration. */
export interface DecorationOut {
  kind: 'capture_outline' | 'capture_progress'
  /**
   * Log-relative ms, SIGNED. Unlike every other time in this format this can
   * be negative by exactly one millisecond: the capture-progress splitter
   * synthesizes a sample at `time - 1`.
   */
  start_ms: number
  end_ms: number
  /** World-space `[x, y]` the shape is drawn around. */
  anchor: [number, number]
  /**
   * CSS `rgba(...)`. For a progress bar the two colour slots do NOT have
   * fixed owner roles: capturing puts the capper here, decaying the holder.
   */
  color: string
  secondary_color?: string
  shape: DecorationShapeOut
}

/** A decoration's geometry, RELATIVE to `DecorationOut.anchor`. */
export type DecorationShapeOut =
  | { kind: 'circle'; radius: number; filled: boolean }
  | { kind: 'polygon'; points: [number, number][]; filled: boolean }
  | { kind: 'progress_bar'; width: number; height: number; progress: [number, number][] }

export interface SquadSeries {
  damage: SeriesOut
  cc_applied: SeriesOut
  downs: SeriesOut
  /** Boons the squad removed from enemies, per second. Folded from the same `support::outgoing_boon_strips` primitive as the `strips` scalar, so this lane sums to the squad total by construction. */
  strips: SeriesOut
}

/** Mirrors the legacy `PlayerTargetSeriesOut`, minus `enemy_id` (that's the map key here, joined by entity id). */
export interface TargetSeries {
  damage: SeriesOut
  power_damage: SeriesOut
}

/** Mirrors the legacy `PlayerPerSecondOut` field-for-field. `per_target` is keyed by the TARGET's entity id. */
export interface EntitySeries {
  damage: SeriesOut
  /**
   * The non-condition half of OUTGOING `damage`. In practice present only
   * on ENEMY rows: no pass computes an outgoing power split for players.
   * Absent means "no pass measured this", which a zero-filled series would
   * misreport as "measured, and it was all condition damage".
   */
  power_damage?: SeriesOut
  damage_taken: SeriesOut
  power_damage_taken: SeriesOut
  per_target?: Record<string, TargetSeries>
  /**
   * `[[time_ms, percent], ...]` -- a STEP function, which is why this is a
   * plain pair list rather than a `SeriesOut`: re-sampling it onto a fixed
   * grid would either invent readings between updates or lose updates
   * inside a bucket. A value holds until the next pair. Absent when the
   * entity emitted no health updates at all (EI omits `healthPercents` for
   * such a player rather than writing `[]`).
   */
  health_percents?: Array<[number, number]>
  /**
   * Cumulative outgoing healing from the arcdps healing extension -- EI's
   * `extHealingStats.healing1S`. Absent for enemies, and for everyone on a
   * log with no healing extension.
   */
  healing_1s?: SeriesOut
  /**
   * Cumulative INCOMING healing from the arcdps healing extension -- the
   * receiver-indexed counterpart of `healing_1s`, on the same grid.
   * Absent for enemies, and for everyone on a log with no healing
   * extension. ALLY-ATTRIBUTED: a heal only counts here when its
   * recipient is one of the tracked players, so this is incoming healing
   * from tracked recipients, not total incoming healing.
   */
  healing_received_1s?: SeriesOut
  /**
   * Cumulative INCOMING barrier. Same grid, same gate, and same
   * ally-attribution caveat as `healing_received_1s`.
   */
  barrier_received_1s?: SeriesOut
  /**
   * Outgoing crowd control applied by this entity, per second. Present only
   * with `timeseries: true`. Sums to `blocks.cc.by_entity[id].applied_total`
   * WITHIN THE ENCOUNTER WINDOW -- an event timestamped past the encounter's
   * duration is dropped from the lane rather than clamped into the last
   * bucket, so the sum can read strictly below the scalar on such a log.
   * PER-BUCKET, not cumulative -- unlike the three healing lanes above.
   */
  cc_applied?: SeriesOut
  /**
   * Crowd control landed ON this entity, per second. Present only with
   * `timeseries: true`. Sums to
   * `blocks.defenses.by_entity[id].received_cc_count` WITHIN THE ENCOUNTER
   * WINDOW -- see `cc_applied` for the same out-of-window caveat.
   *
   * NOT the mirror image of `cc_applied`: the incoming scalar applies no
   * source filter and no pet/minion fold, so friendly-sourced CC on a squad
   * player counts here while `cc_applied` counts only CC onto enemies and
   * folds in the actor's minions. Summing this lane across the squad does
   * not equal summing `cc_applied` across it.
   */
  cc_taken?: SeriesOut
  /**
   * Boons this entity removed from enemies, per second. Present only with
   * `timeseries: true`. Sums to `blocks.support.by_entity[id].strips` WITHIN
   * THE ENCOUNTER WINDOW -- see `cc_applied` for the same out-of-window
   * caveat.
   */
  strips?: SeriesOut
  /**
   * Boons removed FROM this entity, per second. Present only with
   * `timeseries: true`. Sums to
   * `blocks.defenses.by_entity[id].boon_strips_taken` WITHIN THE ENCOUNTER
   * WINDOW -- see `cc_applied` for the same out-of-window caveat.
   */
  strips_taken?: SeriesOut
}

/**
 * `squad` is REQUIRED (see `MissilesBlock`). The squad series is computed
 * unconditionally; only `by_entity` needs `timeseries: true`.
 */
export interface SeriesBlock {
  squad: SquadSeries
  by_entity: ByEntity<EntitySeries>
}

/**
 * Every statistic block. A block is omitted entirely when `coverage` says
 * `not_computed`/`unsupported`; an `empty` block is still carried, so a
 * consumer can tell "computed and there was nothing" from "never ran".
 */
export interface Blocks {
  damage?: DamageBlock
  defenses?: DefensesBlock
  hit_stats?: HitStatsBlock
  cc?: CcBlock
  boons?: BoonsBlock
  support?: SupportBlock
  contribution?: ContributionBlock
  healing?: HealingBlock
  rotation?: RotationBlock
  damage_mods?: DamageModsBlock
  missiles?: MissilesBlock
  replay?: ReplayBlock
  series?: SeriesBlock
  conditions?: ConditionsBlock
  self_effects?: SelfEffectsBlock
  squad_buffs?: SquadBuffsBlock
  minions?: MinionsBlock
  focus?: FocusBlock
}

/** A time interval in EVTC absolute ms (subtract `encounter.log_start_ms` for encounter-relative). */
export interface SpanOut {
  start_ms: number
  end_ms: number
}

export interface SubgroupSpanOut {
  subgroup: number
  start_ms: number
  end_ms: number
}

export interface RoleSpanOut {
  /** `applied`, `lieutenant`, `invited`, `member`, `commander` or `unknown`. */
  role: string
  start_ms: number
  end_ms: number
}

export interface SquadMemberOut {
  account: string
  character: string
  /** The `squad`-role entity with this account, or `null` for a member never in range. */
  entity: number | null
  /** Times in the squad; one span per stay. */
  spans: SpanOut[]
  subgroups: SubgroupSpanOut[]
  /** Clipped to `spans`, except an invited role, which may exist outside one. */
  roles: RoleSpanOut[]
  ready: SpanOut[]
}

/** The squad roster over the fight, from an `.axlog`'s `SQAD` section. */
export interface SquadBlock {
  members: SquadMemberOut[]
  ready_checks: SpanOut[]
}

/**
 * One hand resurrect channel (skill 1066). `reviver` and `target` are
 * entity ids (indices into `entities[]`). Times are EVTC absolute ms, like
 * `entities[].commander.segments`.
 */
export interface ReviveOut {
  reviver: number
  /** `null` when the cast's target is no entity (always on logs before arcdps put the target on cast-start rows). */
  target: number | null
  start_ms: number
  end_ms: number
  /** `completed`, `target_died`, `interrupted`, `cancelled` or `open`. */
  outcome: string
}

/**
 * One interval the recorder held a target, from an `.axlog`'s `TRGT`
 * section. Times are EVTC absolute ms, like `entities[].commander.segments`.
 */
export interface PovTargetOut {
  /** Entity id (index into `entities[]`), or `null` when the target's address is no entity. */
  entity: number | null
  start_ms: number
  end_ms: number
}

/**
 * One attributes row, from an `.axlog`'s `STAT` section. `time_ms` is EVTC
 * absolute ms; the first row per entity and kind is its value at fight start.
 */
export interface StatOut {
  /** Entity id (index into `entities[]`), or `null` when the row's address is no entity. */
  entity: number | null
  /** `core`, `gear`, `gear_alt` or `unknown`. */
  kind: string
  time_ms: number
  /** Character level for `core`; 0 for the gear kinds. */
  level: number
  /** 12 raw values in the game's order (index 1 power ... 7 condition damage, 9 expertise). */
  attributes: number[]
}

/**
 * axilog's native output format 1.0 container (`axilog_schema::v1::
 * ReportV1`), as returned by `parseFile`/`parseBuffer` (Task 12).
 */
export interface ReportV1 {
  axilog: AxilogMeta
  encounter: EncounterOutV1
  entities: EntityOut[]
  catalogs: Catalogs
  blocks: Blocks
  coverage: Coverage
  /** Structured, user-facing analysis warnings. Omitted entirely (not `[]`) when there are none. */
  warnings?: WarningOut[]
  /** The squad roster. Present only when the input is an `.axlog` with a readable `SQAD` section. */
  squad?: SquadBlock
  /** Every hand resurrect channel. Omitted when the log has none. */
  revives?: ReviveOut[]
  /** The recorder's target over the fight. Present only when the input is an `.axlog` with a readable `TRGT` section. */
  pov_targets?: PovTargetOut[]
  /** Players' attributes over the fight. Present only when the input is an `.axlog` with a readable `STAT` section. */
  stats?: StatOut[]
}

/**
 * What `parse`/`parseFromBuffer`/`parseAsync`/`parseBufferAsync` return:
 * one key per name in `opts.outputs` (default `['native']`), absent for
 * the rest.
 *
 * `native` is what `parseFile` returns. With `opts.blocks` it is a
 * projection: the envelope (`axilog`, `encounter`, `entities`, `catalogs`,
 * `coverage`, `warnings`, `squad`, `revives`, `pov_targets`, `stats`) is whole, and `blocks` carries only the selected
 * paths -- the type does not narrow, so a projected `blocks.cc` may lack
 * fields `CcBlock` declares. `ei` is what `parseFileEi` returns.
 */
export interface ParseResult {
  native?: ReportV1
  ei?: any
}

/** `ParseResult` with `opts.raw: true`: each output as compact JSON bytes. */
export interface ParseRawResult {
  native?: Buffer
  ei?: Buffer
}
