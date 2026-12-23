# Enemy rotation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Enemy players get EI's `rotation` (casts with times) in the native `blocks.rotation` and in ei-json `targets[].rotation`, behind the existing `--rotation` gate.

**Architecture:** Run the existing three cast families (animated, instant-cast finders, weapon swaps) once over squad AND enemy-player addrs, then split the result: squad reps feed `PlayerMetrics::rotation` as today, enemy reps feed a new `Metrics::enemy_rotation`. The schema carries it to `EnemyOut::rotation` (gated), `build_rotation` adds enemy-player entities, and the ei adapter emits `targets[].rotation` with the same grouping code players use.

**Tech Stack:** Rust workspace (`axilog-core`, `axilog-schema`, `axilog-ei`), cargo test.

**Spec:** `docs/superpowers/specs/2026-12-23-enemy-rotation-design.md`

## Global Constraints

- Builds at low priority: `nice -n 19 cargo ...` with `CARGO_BUILD_JOBS=6`.
- Squad output must not change. Every existing golden (`rotation_golden.rs`, `ei_golden.rs`, the native baseline sha256) stays green with no edits.
- Gate off → no enemy rows in `blocks.rotation` and no `targets[].rotation` key (omitted, not empty).
- Enemy players only (`Enemy::is_player`). NPC/gadget targets never get rotation.
- EI shape exactly: `[{ "id": <skill id>, "skills": [{ "castTime", "duration", "timeGained", "quickness" }] }]`, same grouping and ordering as `players[].rotation`.
- Enemy entities carry `aftercast` at its default (aftercast stays player-only).

## Review Focus

- Enemy relog (one enemy, several `agent_addrs`): casts from all addrs fold onto one entry, keyed by `Enemy.id`. Test in Task 1.
- Squad instant-cast output unchanged when enemy casters are added to the animated map (`Check::NoAnimatedCast` reads per-caster windows). Covered by the unchanged squad goldens in Task 1 Step 5.
- Enemy player present but casting nothing with the gate on: native row `casts: Some([])`, ei `rotation: []` (same as players). Test in Task 2.
- Pre-rework log (committed fixture) has zero enemy animated rows: enemies still get instants/swaps, no panic on empty animated map. Test in Task 3.
- PvE log: boss targets are NPCs and get no `rotation` key. Test in Task 3.

---

### Task 1: Core — enemy rotation in `Metrics`

**Files:**
- Modify: `crates/axilog-core/src/analysis/mod.rs` (struct `Metrics` ~line 325; rotation pass ~lines 760-783; the `Metrics { .. }` literal ~line 888; test helpers that build `Metrics` literals)
- Modify: `crates/axilog-core/src/analysis/rotation.rs` (module doc lines 1-8 and 81: "squad player" → "squad player or enemy player"; replace `non_squad_source_is_ignored` comment wording, keep the test — the map still decides who's in)
- Modify: every other `Metrics { .. }` literal in the workspace (`grep -rn "log_skill_names: Default::default()" crates`) — add `enemy_rotation: Default::default()`
- Test: `crates/axilog-core/src/analysis/mod.rs` `#[cfg(test)]` module

**Interfaces:**
- Produces: `pub enemy_rotation: BTreeMap<u64, rotation::RotationMetrics>` on `Metrics`, keyed by `Enemy.id`, one entry per enemy PLAYER that has any cast. Always computed (the gate is applied in the schema, same as player rotation).

- [ ] **Step 1: Write the failing test** `enemy_rotation_folds_relog_addrs_and_skips_npcs` in `analysis::mod` tests. Build a `RawLog` (reuse the existing test builders near `per_enemy_damage_folds_across_deduped_enemy_addrs`, line ~971) with one squad player, one enemy player with two addrs (relog), one NPC enemy; give each a `WEAPON_SWAP` statechange row (the simplest cast family). Assert:
  - `m.enemy_rotation.len() == 1`, keyed by the enemy player's `Enemy.id`
  - its total cast count (`rotation::total_casts`) == number of swap rows across both addrs
  - the NPC's id is absent
  - the squad player's `rotation` still has its swap

- [ ] **Step 2: Run it** — `nice -n 19 cargo test -p axilog-core enemy_rotation_folds` → FAIL (no field).

- [ ] **Step 3: Implement.** In the rotation pass build `cast_map = addr_to_rep ∪ {addr → e.id for e in enc.enemies if e.is_player, addr in e.agent_addrs}` (squad and enemy addrs are disjoint). Pass `cast_map` to `rotation::animated`; run `instant_cast::compute` and `rotation::build` unchanged on that. Split `rotation_by_rep`: reps that are an enemy-player `Enemy.id` go to `enemy_rotation`, the rest to players as today. `skill_map::build` keeps receiving the same `instants` (enemy instants may now add skillMap entries only if skill_map scopes to referenced ids — check it still scopes to squad references; if it changes `skillMap`, restrict its input to squad casters so the squad golden is unchanged).

- [ ] **Step 4: Run it** → PASS.

- [ ] **Step 5: Run the core suite** — `nice -n 19 cargo test -p axilog-core` → all pass, `rotation_golden` unchanged.

- [ ] **Step 6: Commit** — `feat(core): compute enemy player rotations`

### Task 2: Schema — carry enemy rotation to `EnemyOut` and `blocks.rotation`

**Files:**
- Modify: `crates/axilog-schema/src/lib.rs` (`EnemyOut` ~line 1316; both `EnemyOut{..}` constructions ~lines 1746 and 1757; test literals ~1833)
- Modify: `crates/axilog-schema/src/v1/blocks/activity.rs` (`build_rotation` ~line 1059; `RotationEntity::casts` doc: "player" → "player or enemy player")
- Modify: `docs/NATIVE-FORMAT.md` (rotation block section: enemy-player entities appear when `--rotation` is on, `aftercast` zero for them)
- Test: `crates/axilog-schema/src/v1/blocks/activity.rs` tests

**Interfaces:**
- Consumes: `Metrics::enemy_rotation` (Task 1).
- Produces: `EnemyOut::rotation: Option<Vec<SkillRotationOut>>`, `#[serde(skip)]`, `Some` iff `include_rotation` (an enemy with no casts gets `Some(vec![])`), built with the same `SkillRotationOut`/`CastOut` mapping as `PlayerOut::rotation` (~line 1689; extract a `fn rotation_out(r: &RotationMetrics) -> Vec<SkillRotationOut>` and use it for both). `build_rotation` inserts a `RotationEntity { casts: Some(..), aftercast: Default::default() }` for every `report.ei_targets` entry with `is_player && rotation.is_some()`, keyed by `index.by_enemy_id(e.id)`.

- [ ] **Step 1: Write failing tests** in `activity.rs` tests:
  - `build_rotation_adds_enemy_players_when_gated`: a `Report` with one `ei_targets` enemy player with `rotation: Some(one skill, two casts)` and one NPC with `rotation: None` → `by_entity` has the enemy's entity with 2 `CastRow`s sorted by `(cast_time_ms, skill_id)` and default `aftercast`; no NPC row.
  - `build_rotation_no_enemy_rows_when_ungated`: same report with enemy `rotation: None` → no enemy row.
  - `build_rotation_enemy_with_no_casts_is_some_empty`: `rotation: Some(vec![])` → row with `casts == Some(vec![])`.

- [ ] **Step 2: Run** — `nice -n 19 cargo test -p axilog-schema build_rotation_` → FAIL.

- [ ] **Step 3: Implement** the field, the shared `rotation_out` helper, both constructions (`rotation: include_rotation.then(|| metrics.enemy_rotation.get(&e.id).map(rotation_out).unwrap_or_default())`), and the `build_rotation` loop.

- [ ] **Step 4: Run** → PASS; then `nice -n 19 cargo test -p axilog-schema -p axilog-cli` → native baseline sha256 unchanged.

- [ ] **Step 5: Commit** — `feat(schema): enemy players in the rotation block`

### Task 3: ei-json — `targets[].rotation`, calibration, docs

**Files:**
- Modify: `crates/axilog-ei/src/lib.rs` (player rotation emit ~lines 2138-2159 → extract `fn ei_rotation_json(casts: &[CastRow]) -> Value`; `target_json` ~line 2397 inserts `"rotation"` when the entity's `blocks.rotation` row has `casts: Some`)
- Create: `crates/axilog-ei/tests/enemy_rotation_ei.rs`
- Modify: `docs/EI-PARITY.md` (new row after `players[].rotation[]`, line ~74), `docs/CHANGELOG.md` (Unreleased entry)

**Interfaces:**
- Consumes: `blocks.rotation.by_entity[entity_id].casts` for enemy entities (Task 2).
- Produces: `targets[i].rotation` in EI shape, only for enemy players, only when gated.

- [ ] **Step 1: Write failing tests** in `enemy_rotation_ei.rs` (follow `crates/axilog-ei/tests/common` for parsing a fixture with options):
  - `committed_fixture_enemy_players_get_rotation`: `fixtures/wvw-small.anon.zevtc` with rotation on → at least one `targets[]` with `enemyPlayer: true` has a non-empty `rotation`; every entry has `id` and `skills[*]` with exactly the four keys; no target with `enemyPlayer: false` has `rotation`.
  - `committed_fixture_no_rotation_key_when_ungated`: rotation off → no `targets[]` has a `rotation` key.
  - `pve_boss_targets_have_no_rotation`: one log from `fixtures/pve/` with rotation on → no `targets[]` has `rotation`.
  - `postrework_enemy_casts_match_ei` (skips with a printed note when `fixtures/local/wvw-postrework.zevtc` is absent, same pattern as `crates/axilog-core/tests/postrework_golden.rs`): join our `targets[]` to `fixtures/local/wvw-postrework.ei.json`'s `targets[]` on `instanceID` (fall back to name + profession if instids collide); print per-family counts (animated = `duration > 1`, swap = id `-2`, instant = rest) for both sides; assert per-enemy animated count EXACT and swap count EXACT; for instants, print the diff and assert total within the same tolerance `rotation_golden.rs` uses for squad instants.

- [ ] **Step 2: Run** — `nice -n 19 cargo test -p axilog-ei --test enemy_rotation_ei` → FAIL.

- [ ] **Step 3: Implement** the extraction and the `target_json` insert.

- [ ] **Step 4: Run** → PASS. If `postrework_enemy_casts_match_ei` animated counts differ, investigate before loosening (likely candidates: enemy start-only casts and the `CutAt` sanitize pass, or `expected_duration_from` on start rows with no stop).

- [ ] **Step 5: Docs.** `EI-PARITY.md` row: `targets[].rotation[]` (`ei-json`) | Emitted, opt-in | enemy players only, same pipeline as `players[].rotation`, pre-rework logs have instants + swaps only (arcdps records no enemy cast rows), post-rework start-only (no enemy stop rows); calibration numbers from Step 4. CHANGELOG: one line under Unreleased.

- [ ] **Step 6: Full suite** — `CARGO_BUILD_JOBS=6 nice -n 19 cargo test --workspace` → all pass; `cargo clippy --workspace` clean.

- [ ] **Step 7: Commit** — `feat(ei): targets[].rotation for enemy players`
