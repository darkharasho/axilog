# Changelog

Version-grouped from the milestone log that used to live in the README. Grouping is by git-tag
ancestry (`git log --oneline vA..vB`), so each milestone appears under the first release that
contains its merge commit. The forward-looking view — what is queued, parked and in flight — is
[`docs/ROADMAP.md`](ROADMAP.md).

Milestones are the unit of work in this project: spec → plan → subagent-driven execution in an
isolated worktree → adversarial review per task → whole-branch review → merge. Every entry below
kept the cross-cutting invariants green (existing calibration exact, no PII committed, deterministic
output, all suites passing).

<!-- RELEASE GATE: `scripts/release-notes.sh` looks for a literal `## <tag> — <date>`
     heading and fails the Release job (AFTER npm publish) if it finds none. Work in
     progress may sit under `## Unreleased`, but that heading MUST become
     `## vX.Y.Z — YYYY-MM-DD` before the tag is pushed. -->
## v1.29.0 — 2026-12-28

### Fixed
- **Sigil hits are no longer mixed up with the skill they are named after.**
  A Sigil of Fire proc is logged as `Flame Blast`, the same name as the
  engineer's flamethrower skill, so anything merging rows by name filed the
  whole squad's sigil hits under the engineer skill whenever one was in the
  fight. Sigil procs now carry a `variant_label` in `catalogs.skills`
  (`Sigil of Fire`, `Air`, `Geomancy`, `Hydromancy`, `Renewal`, `Water`,
  `Mischief`), without the sigil's tier. A name that already spelled the
  sigil out in brackets drops the brackets, so it is not shown twice.
  `RESULTS_VERSION` is 9: stored `.axlog` results from earlier versions are
  re-analyzed.

## v1.28.0 — 2026-12-23

### Changed
- **Minions' cleanses and strips count for their owner.** Elite Insights
  3.32 started crediting condition cleanses and boon strips done by a
  player's pets, spirits and other minions to that player, and AxiLog now
  does the same. A minion cleansing its own master counts as the master's
  self-cleanse. On the committed sample the 37 squad members go from
  776 / 97 to 879 / 109 cleanses, the same as EI 3.34.1; all of it comes
  from five Druids' Frost Spirit and bears. Stats that read the same strips
  (the squad strip timeline, per-player strip series, down contribution)
  follow along. This now reads above the in-game arcdps meter's
  player-only setting rather than slightly under it.
  `RESULTS_VERSION` is 8: stored `.axlog` results from earlier versions are
  re-analyzed.

## v1.27.0 — 2026-12-23

### Added
- **Enemy players' casts (`targets[].rotation`).** With `--rotation`, every
  enemy player now gets Elite Insights' `rotation[]`: their casts with
  times, in the same shape as `players[].rotation`. The native format
  carries them as enemy-player rows in `blocks.rotation`. NPC targets get
  none. On a post-rework log checked against EI 3.27, animated casts match
  exactly (674 of 674) and instant casts come in at 220 of 223. Pre-rework
  logs have no enemy cast rows from arcdps, so enemies there show instant
  casts and weapon swaps only.
- **`interrupted_by` on rotation casts.** A cast that was cut short before
  firing now names the opposing skill that interrupted it, when one did (on
  enemy players' rows too, naming the squad skill).
  arcdps ends a self-cancelled cast and an interrupted one the same way, but
  an interrupt also leaves a `result == INTERRUPT` strike on the caster, and
  on 44 real WvW logs it landed within 10 ms of the cast's end. A strike within
  10 ms counts. The field is omitted otherwise, so a cut-short cast without it
  was cancelled by the caster. About 94% of cut-short casts in those logs were
  self-cancels. The skill is referenced in `catalogs.skills`. Not written to
  ei-json.

`RESULTS_VERSION` is 7: stored `.axlog` results from earlier versions are
re-analyzed.

### Fixed
- **Instant-cast detection knows enemy specs.** Finders that check a spec
  (for example "the caster is a Druid") failed for every enemy player. One
  squad `skillMap` flag changes on the post-rework check log
  (`isInstantCast` for "You Are All Weaklings!"), and it now matches EI.

## v1.26.0 — 2026-12-05

### Added
- **`entities[].team_id`.** Each player and enemy entity now carries the raw
  arcdps WvW team id behind its `team` colour (the id `encounter.teams[]`
  pairs with a colour). `team` reads `"unknown"` both for a team the colour
  table cannot place and for no team at all, so a consumer could not tell
  two unplaced teams apart. On 184 real WvW fights, 18 have enemy players
  whose colour is `"unknown"`; every one of them now has a `team_id`, and
  several fights have two or three such teams. Team `0` ("no team") is never
  emitted. A squad member whose colour comes from the recorder's team (a
  subgroup-rescued member) takes the recorder's team id too.
  `RESULTS_VERSION` is 5: stored `.axlog` results from earlier versions are
  re-analyzed. The ei-json output is unchanged.

## v1.25.0 — 2026-12-05

### Fixed
- **Deaths nobody got up from are kept.** Dead intervals
  (`blocks.replay.by_entity[].dead`, `blocks.replay.tracks.by_entity[].dead_intervals`
  and ei-json `players[].combatReplayData.dead`) used to need a
  `CHANGE_UP` to close, so a death that ended in a despawn or was still open
  when the log ended was dropped. It now closes at the agent's last event of
  any kind (GW2EI's `LastAware`). A `CHANGE_DOWN` or second `CHANGE_DEAD`
  while a death is open now ends that death instead of replacing it. On 184
  real WvW fights, enemy deaths now match GW2EI's (ei-json `targets[]`) in
  every fight; before, 58 fights undercounted. Open down and `dc` intervals
  at log end are still dropped.

### Changed
- Player `active_ms` (ei-json `activeTimes`) and `stack_dist` now leave out
  the time after a final death, as GW2EI does.
- `RESULTS_VERSION` is now 4: native and ei-json dead intervals changed, so
  results stored at version 3 are no longer served.

## v1.24.0 — 2026-12-04

### Added
- **Strip duration in down contribution.** `blocks.contribution` rows
  (`downs_contribution` and `downed_by`) gain `strips_duration_ms`: the
  removed duration of the boons counted by `strips`, in the same window.
  ei-json fills `support[0].boonStripDownContribution` and
  `boonStripDownContributionTime` (seconds) from the outgoing row. Typings in
  the Node (`types.d.ts`) and Python (`axilog.pyi`) SDKs.

### Changed
- `RESULTS_VERSION` is now 3: native and ei-json output gained the strip
  duration fields, so results stored at version 2 are no longer served.
- **WvW map names.** `encounter.map` (and the EI-JSON `fightName`) now names
  Obsidian Sanctum (map id 899) and Armistice Bastion (1315), the two maps in
  GW2EI's `MapIDs.cs` that have no replay arena, instead of the generic
  `World vs World`. Replay geometry for them is unchanged (still the computed
  bounding box, no `arena`).

## v1.23.0 — 2026-12-04

### Added
- **Recorder target (`pov_targets`).** Native output gains an optional
  top-level `pov_targets` list read from a new `.axlog` `TRGT` section: each
  interval the recorder held a target, with the target's entity id (or null
  for an address that is no entity) and its start and end (EVTC ms). A target
  still held at log end closes at the last event; addresses of one relogged
  player make one interval.
- **Agent stats (`stats`).** Native output gains an optional top-level `stats`
  list read from a new `.axlog` `STAT` section: players' level and 12
  effective attributes (`core`) and gear attributes (`gear`, `gear_alt`) over
  the fight, one row per change, with entity ids. Unknown kinds read as
  `unknown`.
- `.axlog` container format 1.3 (`docs/AXLOG-FORMAT.md`). Both sections are
  optional and hold agent addresses only. A missing or unreadable section
  leaves its block out and the parse succeeds. Output for inputs without them
  is unchanged.

## v1.22.0 — 2026-12-04

### Added
- **Hand revives (`revives`).** Native output gains an optional top-level
  `revives` list: every hand resurrect channel (skill 1066) with its reviver
  and target (entity ids), start and end (EVTC ms), and an outcome:
  `completed`, `target_died`, `interrupted`, `cancelled` or `open`. Several
  players channelling on one target each get their own entry, and a channel
  on one player is never credited with another standing up. It is read from
  the cast and life-state rows every log already has, so `.zevtc` and
  `.axlog` give the same list; no new `.axlog` section is needed (the
  spec's `REVV` row now says so). Omitted when the log has none; kept by
  `blocks` projection. Logs from before arcdps's cast statechanges (builds
  before 2026-05) carry no cast target, so their `target` is `null`.
  Typings in the Node (`types.d.ts`) and Python (`axilog.pyi`) SDKs.

### Changed
- `RESULTS_VERSION` is now 2: native output gained `revives`, so results
  stored at version 1 are no longer served.

## v1.21.0 — 2026-12-04

### Added
- **Squad roster (`SQAD` section, `.axlog` format 1.2).** An `.axlog` can
  carry the squad as the recorder saw it: who joined and left and when,
  subgroups, roles (commander, lieutenant, member, invited, applied) and
  ready checks. Native output gains an optional `squad` block with each
  member's account, character, matching entity, membership spans, subgroup,
  role and ready intervals, plus squad-wide ready checks. Intervals are
  clamped to the log end; roles other than invited end when the member
  leaves. Files without `SQAD` (and every `.zevtc`) produce byte-identical
  output, and a corrupt `SQAD` is ignored rather than failing the parse.
  Writers must add `SQAD` before `RSLT` so stored results include it.
- `axlog_format::squad` codec, and `squad` typings in the Node
  (`types.d.ts`) and Python (`axilog.pyi`) SDKs.

## v1.20.0 — 2026-12-04

### Added
- **Stored parse results (`RSLT` section, `.axlog` format 1.1).** An `.axlog`
  can carry axilog's own native and ei-json output for one set of parse
  options, stamped with `RESULTS_VERSION`, an options byte and the file name
  it was written as. `parse`/`parseFromBuffer`/`parseAsync`/`parseBufferAsync`
  on such a file return the stored output instead of analyzing when the
  stamp matches this build, the call's options and the file's name, and the
  file passes every section checksum and the checks a fresh parse makes.
  Anything else is a normal parse, never stale numbers. The stored output
  equals a fresh parse except that `axilog.version` names the axilog that
  stored it. Readers that predate 1.1 skip the section.
- `axlog_format::add_section` appends a section to an existing `.axlog`;
  `axlog_format::check_axlog` and `Container::verify_crcs` check a file
  without decoding events.
- `axilog_api::render` / `json_bytes` (one render path shared by every
  entry point), `axilog_api::project_value` (block projection over a native
  JSON document, equal to `project`) and `axilog_api::results`
  (`results_section`, `stored_hit`, `RESULTS_VERSION`,
  `STORED_DEFAULT_OPTS`).
- `examples/to_axlog --results` writes an `.axlog` with stored results.
- `axlog_format::read_section_from` / `read_meta_from`: read one section through
  `Read + Seek` without loading the file.

### Changed
- Replay orientations (`atan2`) and damage-modifier gains (`pow`) use the
  pure-Rust `libm` crate instead of the platform's C math library, so output
  is bit-identical on every OS. No output changed on Linux x86_64.

### Internal
- `RESULTS_VERSION` guard (`crates/axilog-api/tests/results_version.rs`):
  hashes each committed fixture's `.axlog` render and fails when parse
  output changes without a `RESULTS_VERSION` bump. Runs on every CI platform.

## v1.19.0 — 2026-12-03

### Added
- **`.axlog` input.** axilog reads `.axlog`, its own columnar combat log
  format (`crates/axlog-format`, byte-level reference in
  `docs/AXLOG-FORMAT.md`), anywhere it reads `.zevtc`. The magic bytes decide
  the format, not the file extension. An `.axlog` decodes to the same events
  as the `.zevtc` it came from, so the native report and ei-json are
  byte-identical apart from the field below. Decoding takes about 0.4× as long as
  decoding the `.zevtc` on the committed fixture and 0.22× on a real 22 MB
  WvW log, and the file is 15-24% smaller (`docs/BENCHMARKS.md`).
- **`axilog convert <input> [output]`** writes a `.zevtc`/`.evtc` log as
  `.axlog`. The conversion is lossless: the EVTC bytes render back exactly,
  including agent-name junk bytes and any trailing partial event. It refuses
  to write over its input (a `.zevtc` renamed to `X.axlog`, or an output path
  naming the input).
- **`axilog.input_format`** in the native report: `"axlog"` when the input
  was an `.axlog`, absent for `.zevtc`/`.evtc`. Additive.
- **`axlog_format::write_axlog` returns `Result<Vec<u8>, FormatError>`**, as
  do `write_container`, `ColumnWriter::finish` and the table encoders. A
  writer reports a reserved or duplicate extra section id, a zstd failure or
  output its own reader would refuse as `FormatError::Write` instead of
  panicking, so axidps can report a failed `.axlog` and still write the
  `.zevtc`. Data that compresses past the format's 64:1 inflation budget is
  written uncompressed instead of failing.
- **Node SDK: one parse, several outputs.** `parse(path, opts)`,
  `parseFromBuffer(buf, opts)`, `parseAsync(path, opts)` and
  `parseBufferAsync(buf, opts)` decode and analyze a log once and return
  `{ native?, ei? }`. Options are `ParseOptions` plus:
  - `outputs: ('native' | 'ei')[]`, default `['native']`.
  - `blocks`: dot paths that project the native document (always keeping
    `axilog`, `encounter`, `entities`, `catalogs`, `coverage` and
    `warnings`), checked against the format's real fields before the log
    is read. An unknown path is an error that names it.
  - `raw: true`: compact JSON `Buffer`s instead of JS objects.

  Each output equals the dedicated function's for the same options
  (`parseFile`/`parseBuffer`, `parseFileEi`). The async variants run on the
  libuv pool. On the committed WvW fixture with `everything`, both outputs
  take ~400 ms (~290 ms with `raw`), against ~560 ms for `parseFileEi` +
  `parseFile`. The buffer variant isn't called `parseBuffer` because that
  name is the existing native-only function. Existing exports are
  unchanged, byte for byte.
- **`axilog_api::analyze_bytes` / `Analysis` / `axilog_api::project`.** The
  shared single-analysis pipeline behind the above, the Node ei-json path
  and `parse_report_v1`, and the native-document projection.

### Changed
- **`axilog_core::evtc::EvtcError` has a new variant, `Axlog(String)`**, for
  an invalid `.axlog` input. `EvtcError` is not `#[non_exhaustive]`, so code
  outside the workspace that matches it exhaustively needs a new arm.
- **One `InstidRegistry` per parse.** `analyze` and the optional passes
  (`damage_mods`, `enemy_series`, `entity_series`, `minions`,
  `dist_outcomes`, `healing_detail`, `target_conditions`, `self_effects`,
  `squad_buffs`) share one registry instead of each building its own on the
  `axilog-api` and Node paths. New `analysis::analyze_with_registry`,
  `entity_series::build_from_with_registry` and
  `dist_outcomes::build_for_encounter`. No output changes.
- **Node `parseFileEi` uses the `axilog-api` pipeline** instead of its own
  copy of it. No output change: the committed ei-json digest still holds.
- **`generation::run_sim` is public.** Callers outside the crate can now run
  Regeneration through `HealingLogic`, as `simulate_boon_generation_ms`
  does; `run_segments` always uses the queue logic. Additive: no output
  changes.

## v1.18.0 — 2026-11-11

### Added
- **Boon generation by skill (estimate).** `blocks.boons` rows gain
  `sources: { by_skill, other_ms }`: the boon an entity applied, split by
  the skill that probably caused it. arcdps records no causing skill, so
  axilog matches each burst of applications to the applier's casts by timing,
  using a signature table learned from 800 real post-rework WvW logs
  (`analysis::boon_sources`, regenerated by
  `examples/boon_source_signatures.rs`). On 200 held-out logs it credits
  50-70% of most boons' applied duration to a skill (Stability 70%,
  Resistance 57%; Aegis only 6%). The rest goes to `other_ms`: trait and
  relic procs, unmatched pulses, and bursts two skills both fit. Post-rework
  logs only; the field is absent elsewhere. Additive: existing fields and
  pre-rework output are unchanged.

## v1.17.0 — 2026-11-10

### Added
- **Revenant damage modifiers.** Revenant, Herald, Renegade, Vindicator and
  Conduit had no damage modifiers at all, because the catalog only took
  per-profession definitions seen in the WvW reference capture, and that
  capture had no Revenant modifiers. All of GW2EI's Revenant-family
  definitions are now transcribed (87 added; 21 skipped with reasons in the
  catalog's skip table, mostly BuffOnFoe rows GW2EI itself drops in WvW).
  The motivating one is **Rite of the Great Dwarf** in incoming damage
  modifiers (−33%, or −50% with Versed in Stone). It is an ally buff, so it
  shows up on every profession it covered. Across 300 real WvW logs it lands
  in 23, next to Demonic Resistance, Vengeful Hammers, Determined Resolution
  (Numinous Gift) and the outgoing Revenant traits. Only `--modifiers` /
  `computeDamageModifiers` output changes; flagless output is byte-identical.

### Changed
- `scripts/gen_damage_mod_catalog.py` now reproduces the committed catalog
  byte-for-byte. It had drifted from the icon mirror and the `stack_type`
  promotion in `buff_stack.rs`, so a regenerate would have silently reverted
  both.

## v1.16.2 — 2026-11-02

### Fixed
- **Squad members who never fought are no longer on the roster.** A player
  in the squad who strikes nothing, takes no strike or condition tick, casts
  nothing and never enters combat is now dropped, exactly as Elite Insights
  drops them from `players[]`. They used to inflate squad counts (the
  `squad` role, EI-shape `players[]`, every per-squad denominator) in
  axibridge and axipulse. On `wvw-small` the roster goes 42 -> 41 and the
  squad 38 -> 37, matching the golden EI export; squad damage is unchanged,
  and squad-wide boon generation rescales by 38/37 because it is now
  averaged over the members who were actually there. The recorder is always
  kept, and non-squad players are untouched. Their replay rows (e.g.
  `blocks.replay.gliding`) still appear, carrying `agent_addr` only.

## v1.16.1 — 2026-10-19

### Fixed
- **Allies on arcdps 2026-10-18 logs no longer count as enemies.** That arcdps
  build records `TEAM_CHANGE` value 0 for every non-squad player, so nobody
  outside the squad had a real team and the whole field (allied pugs included)
  landed in the enemy roster: 77 "enemies" on a fight with 53. The iff graph
  cannot rescue allies, because arcdps never logs events between two non-squad
  players and allies never trade events with the squad. Enemies in the fight
  always trade foe-flagged events with the squad, so a player whose only team
  stamp is 0 and who has no affinity evidence is now treated as a non-squad
  ally and takes the recorder's colour. Older builds are untouched: 0 of 1,584
  pre-20261018 captures has a 0-only player. Enemy team colours (red vs green)
  remain unrecoverable on that build; they stay team 0.

## v1.16.0 — 2026-10-04

### Added
- **`blocks.focus.by_entity[].casts_by_skill`: enemy casts aimed at each
  squad player, split by skill.** The block already counted casts per player
  (`casts_drawn`) and per skill across the whole squad (`skills[]`), but not
  the two together, so a consumer could not say "Meteor Shower was cast at
  this player 14 times". Each row is `{ skill, casts }`, ascending by skill
  id, summing to `casts_drawn` exactly; minion-targeted casts stay out, as
  they do everywhere else in the block. Additive, omitted when empty, and
  absent on pre-2026-05 logs along with the rest of the block. Requested for
  AxiBridge's per-player incoming skill breakdown.

## v1.15.0 — 2026-10-03

### Added
- **The instant-cast finder catalog reads the lambda checkers it used to skip:
  571 → 603 of GW2EI's 649 finders.** Reported in Discord: guardian's
  "Advance!" never appeared in AxiBridge's APM breakdown. It is an instant
  cast, so arcdps emits no activation event for it, and GW2EI synthesizes one
  — but every guardian shout spawns the SAME `GuardianShout` effect, so the
  only thing telling "Advance!" apart from "Stand Your Ground!" is a
  `.UsingChecker(lambda)` identifying it by self-applied Aegis of 20s to 40s.
  `scripts/gen_instant_cast_catalog.py` skipped any finder carrying such a
  lambda — correctly, since dropping the condition would WIDEN the finder —
  so no finder for skill 9084 existed at all and the cast reached neither
  `rotation` nor `skillMap`.

  A large minority of those lambdas are not arbitrary closures: they are
  conjunctions of calls to NAMED `CombatData`/`AgentItem` helpers. Five
  `Check` variants now express them — `RelatedHit` (`HasRelatedHit`),
  `RelatedEffectDst` (`HasRelatedEffectDst`), `RelatedBuff`
  (`HasGainedBuff`/`HasLostBuff`/`HasLostBuffStack`), `SelfBuffApply` (the
  `GetBuffApplyDataByIDBySrc` + `FindRelatedEvents` duration-window and
  stack-count shapes) and `Species` (`IsSpecies`) — and the generator
  decomposes a lambda body into them, falling back to a skip when any
  conjunct does not match. Two existing checks absorbed more: `IsCasting`
  is `Check::NoAnimatedCast`, and an `AppliedDuration` comparison on the
  triggering event is `Check::Duration`.

  The matchers are ANCHORED on purpose. A lambda that only partly matches a
  known shape still skips, because a partial match that silently dropped the
  rest of the condition is the exact failure mode the generator exists to
  prevent. 46 finders remain skipped and each now names WHICH unmodelled
  thing it reads instead of all 70 reporting "arbitrary predicate": 16 need
  the weaver dual-attunement history, 7 key on a GW2EI-synthesized negative
  species id that `RevenantHelper.ProcessGadgets` assigns in a pre-pass, 8
  need a subclass this project does not decode, and only 3 are genuinely
  arbitrary.

  Measured on `fixtures/wvw-small.anon.zevtc` against a GW2EI CLI oracle
  built from upstream `cc820b66`:
  - 21 new casts across 9 players — "Advance!" ×10, "Stand Your Ground!" ×8,
    Distortion ×2, Lesser Signet of Stone ×1 — and **every one matches EI's
    own `rotation` exactly, per player**.
  - Instant-cast recovery 336/369 → **357/369 (91.1% → 96.7%)**.
  - The casts axilog emits that EI does not stayed at **19, unchanged** — no
    over-firing was introduced. The casts EI emits that axilog does not fell
    52 → 31.
  - Purely additive in the native document: no key added or removed anywhere,
    no block but `blocks.rotation.by_entity.*.casts` changed length, and no
    pre-existing cast row was removed or altered.

  AxiBridge needs only a dependency bump; nothing on the application side
  filters the APM used-skills list, so the missing rows were missing data.

### Changed
- The replay-enabled HTML size gate moved 600KB → 620KB. The four
  newly-detected skills each gain a `skill_map` row (454 bytes) and the
  fixture was sitting 392 bytes under the limit — 0.07% headroom, against a
  guard whose neighbours are documented as holding ~19KB. `rotation` itself
  is not embedded in that fixture.

## v1.14.1 — 2026-10-01

### Fixed
- **One agent address is now one player.** arcdps can write the same agent
  twice in the agent table — once with the real
  `character \0 account \0 subgroup` triple, once anonymised to the player's
  WvW rank title with a blank account and no subgroup — and `resolve()` makes
  one `Player` per raw agent row, so both reached `wvw::dedupe_players`. The
  account and instid keys there could never merge them: the named row keys by
  account, the anonymous one by instid, and the two maps never meet.

  Every data block (replay track, boons, damage, defenses, hit_stats,
  rotation, focus, …) landed on the anonymous row, so the named squad member
  read zero for *everything* and carried no position track at all. In AxiBridge
  that dropped the player from the combat replay outright — including, on the
  log that surfaced this, the squad commander, whose tag and range rings
  therefore never rendered.

  `dedupe_players` now merges rows sharing an `agent_addr` first. Unlike the
  account and instid keys that follow it, this is not an inference: an agent
  address identifies an agent exactly. The merge promotes identity per field
  and independently of agent-table order — a known account, a real character
  name, a real subgroup, squad membership and a commander tag each beat their
  absent counterpart — and unions `agent_addrs` rather than concatenating, so a
  relogged player still reads as one person.

  Measured over 400 real WvW logs: 6 affected, 11 squad members losing their
  track entirely, 1 of them a commander. All 6 now report zero duplicate-addr
  groups and zero squad members without a track. No committed fixture changes,
  so every digest baseline is unmoved.

## v1.14.0 — 2026-09-12

### Added
- **`variant_label` on `catalogs.skills[skill_id]`.** A readable label for
  skill ids that share a `name`, so a consumer can render
  `${name} (${variant_label})` instead of indistinguishable rows: the
  adrenaline tier of a warrior burst (`"Adrenaline 3"`), a Berserker primal
  burst (`"Primal Burst"`), or an elementalist attunement variant (`"Fire"`).
  Comes from a curated table generated from the GW2 API and is set for every
  id that table covers, in every report, so an id's label never varies
  between logs. Never a raw skill id: other same-name ids carry no label and
  should be merged on `(name, variant_label)`. Purely additive to the wire
  document; both SDK stubs and the key-set golden updated to match.

## v1.13.1 — 2026-09-04

### Fixed
- **`playerTotal` now reaches the EI-shaped document.** v1.13.0 added
  `player_total` to every `blocks.damage.by_entity[].by_skill_taken[]` row,
  but only to the native container. The consumer it was built for reads
  ei-json exclusively through `parseFileEi`, so the field it needed was
  unreachable from the surface it reads. `dist_rows_ei_json` now emits it as
  `playerTotal` on `totalDamageTaken` rows.

  The emit is gated on the field's own `Option` rather than on the call
  site, so it scopes itself to the one grouping that measures the split:
  outgoing and per-target rows carry `None` and keep their previous key set
  byte for byte. `playerTotal` is an axilog extension — GW2EI has no such
  key — and it *refines* `totalDamage` rather than partitioning it, so sums
  over the distribution are unchanged. Absent still means "not measured",
  never "no player damage".

  Purely additive to the wire document, verified by leaf-diffing a build of
  the parent commit against this one: 1,391 leaves added, 0 removed, 0
  changed, every one of them a `playerTotal` under
  `players[].totalDamageTaken`.

## v1.13.0 — 2026-09-04

### Added
- **`player_total` on every `blocks.damage.by_entity[].by_skill_taken[]` row.**
  The portion of that skill's incoming damage dealt by a player or a player's
  minion; siege, guards, NPCs and unattributable rows are the remainder. This
  lets a consumer present incoming damage the way the arcdps in-game filters
  do — separating what other players did to you from what the environment
  did — without shipping a second distribution.

  Present on `by_skill_taken` rows only. On `by_skill`/`per_target` it is
  absent because those rows are player-sourced by construction, and on enemy
  rows because that pass does not classify sources. **Absent means "not
  measured for this grouping", never "no player damage."** `player_total <=
  total` holds per row, and the split is a refinement of `total` rather than
  a filter on it, so `sum(by_skill_taken[*].total) == taken` is unchanged.

  Strictly additive, verified as such: a structural diff of the full native
  document against the previous baseline showed 0 removed keys, 0 changed
  values and 1,391 added keys, all of them this field. The legacy document is
  byte-identical — the field is `#[serde(skip)]` on `SkillEntryOut`, which
  carries it only to reach the 1.0 block builder.

### Fixed
- **`InstidRegistry::build` no longer registers agent addr `0`, which could
  shadow an instid's real owner.** arcdps emits damage rows with a real
  `src_instid` but `src_agent == 0` when the source is outside the POV
  client's update bubble and the target is a squad member near its edge: the
  client is told which instid hit but holds no agent record to name it.
  Registering that null as an ownership change made `resolve_at` answer
  `Some(0)` — an addr in no agent table — for the rest of the window.

  Measured over 400 real WvW captures: 222,892 null registrations, shadowing
  1,827 of 11,480,017 master-instid lookups across 398 of the 400 logs.
  **Squad-facing impact was nonetheless exactly zero** (0 rows, 0 damage, 0
  healing), and structurally so — null registrations only arise from
  out-of-bubble agents, which are never squad members, and every consumer
  already drops non-squad resolutions. No shipped metric changes, and the
  native/legacy documents are unmoved apart from the additive field above.

  It is fixed here because it is a precondition for the source split, which
  is the first consumer that wants those out-of-bubble agents. Resolving
  their `src_instid` — time-windowed, since ~16% of the affected rows use an
  instid bound to more than one agent in the same log — recovers 94.2% of
  that damage to a player and 3.0% to a non-player, dropping the residual
  unattributable share of incoming direct damage from 3.60% to 0.10%.
  Confirmed with arcdps upstream that no arcdps-side change is coming or
  needed: it streams, and would have to buffer the orphaned rows and
  retro-patch them, whereas a completed log can simply look the binding up.

## v1.12.0 — 2026-09-02

### Changed
- **`blocks.focus` is now `unsupported` (and omitted) on pre-2026-05 logs,
  instead of `empty` with a zeroed roster.** The enemy cast-start census
  only exists in the post-rework `CBTS_ANIMATIONSTART` statechange encoding.
  Measured over 4,143 real WvW logs: the 2,334 pre-rework ones carry **zero**
  enemy cast rows in either era's encoding, while carrying 7.34M enemy→squad
  strike rows in the same files — so there is nothing an older decoding path
  could recover. Until now those logs shipped a full zeroed `by_entity`
  roster under `coverage.focus: "empty"`, which a consumer reads as "the
  squad drew no enemy attention" when the truth is "this log cannot answer
  the question". That was 56% of the corpus, and it included this repo's own
  `wvw-small.anon.zevtc` fixture (build `20260114`) — so every schema test of
  this block was asserting on a structurally empty one.

  `coverage.focus` now reads `"unsupported"` and the block is omitted, the
  same rule `blocks.healing` already follows for a log recorded without the
  healing extension. **Consumers must treat a missing `blocks.focus` as "not
  measurable here", never as "nobody was targeted".**

### Added
- **`total_minion_casts` / `casts_drawn_minions` on `blocks.focus`.** Enemy
  casts aimed at squad pets, clones, phantasms, spirit weapons, turrets and
  gyros survive the same dst-driven filter and carry their owner's instid in
  `dst_master_instid`. They are 8.3% of the census on the 4,143-log corpus
  and were previously discarded, which quietly undercounted pet professions.

  They are attributed to the owner on their own axis and deliberately kept
  out of `casts_drawn`, `total_casts`, `focus_index` and `pre_down_casts`:
  folding them into the index measurably *weakens* its commander separation
  on every holdout slice (2.70→2.36, 2.82→2.45, 2.81→2.48 across three
  disjoint slices). A cast aimed at your pet is enemy effort spent on your
  account, but it is not the enemy shooting *you*.
- **`examples/enemy_cast_census.rs`** — the probe behind the numbers above.
  Separates enemy-filtered casters from agents arcdps tracked at full
  fidelity (via `CBTS_BUFFINITIAL`, which the filter never emits), which is
  what makes the "exactly zero `ANIMATIONSTOP`" and "zero null `dst`" results
  exact rather than approximate.
- **`docs/enemy-cast-census.md`** — the write-up of the filter's behaviour,
  intended for the arcdps author.

## v1.11.0 — 2026-09-01

### Added
- **`blocks.focus` — enemy attention per squad player.** arcdps's enemy-event
  filter is DST-driven for `CBTS_ANIMATIONSTART`: an enemy cast-start row
  survives into the log exactly when its `dst_agent` is a squad member. The
  surviving rows are therefore a *census* of enemy activity aimed at the
  squad, not a sample of it, and this block reports it.

  `focus_index` is a player's share of those aimed casts divided by an even
  `1/squad_size` share — `1.0` is exactly average attention, `3.0` is three
  times what an evenly-targeted squad member draws. Also per player:
  `casts_drawn`, `downs`, and `pre_down_casts` (casts aimed at them in the
  3s before a down, the window carried on the wire as `pre_down_window_ms`).
  `skills[]` carries per-skill `casts_at_squad` / `hits` / `damage_total`
  against a whole-log `mean_strike_damage`.

  Validated on ~1,400 real WvW logs held out from the corpus the pass was
  developed on, across three disjoint slices: the commander reads 1.92× /
  1.86× / 1.47× against a median other squad member's 0.56× / 0.53× /
  0.64× — roughly 3× the attention, consistently. Pre-down lift 1.58× /
  1.52× / 1.37×.

  A damage-weighted variant (per-skill empirical weights, empirical-Bayes
  shrinkage toward a 60-skill corpus prior) was built and then **rejected**:
  on the same holdout it never beat plain cast counting (1.87 vs 1.92, 1.86
  vs 1.86, 1.40 vs 1.47). `analysis::focus`' module doc records the full
  table so it is not re-derived. The reason it could not work is worth
  carrying: the median enemy skill connects **three times** in one WvW log,
  which is why `skills[]` ships `(hits, damage_total)` pairs — poolable
  across logs — rather than a per-log mean.

  Always-on (one linear scan of the event list, like `squad_buffs`), so no
  flag gates it. Counts casts from enemy **players** only — an NPC does not
  choose a target the way a player does — so on a PvE log every row is zero
  and `coverage.focus` reads `empty`.

  Two limits are structural, both from the same filter: no enemy
  `CBTS_ANIMATIONSTOP` row survives (no durations, no interrupts), and an
  untargeted ground AoE emits no row at all.

  Additive under the 1.x rules. The native-JSON baseline was re-digested
  after a recursive leaf diff against the previous build showed exactly two
  added subtrees and zero other changes.

### Fixed
- **The HTML report's embedded assets are pinned to LF.** `report.css`,
  `report.js` and `skeleton.html` are baked into the report verbatim with
  `include_str!`, so a Windows checkout converting them to CRLF added one
  byte per line — 2,009 lines — and pushed the replay-enabled fixture render
  from 599,608 to 601,617 bytes, past `golden_html.rs`' 600KB gate. That gate
  had been the Windows job's failure for four consecutive releases. The
  budget was never the problem and is unchanged; the checkout was. A
  `.gitattributes` rule now holds the whole asset directory at LF, which also
  restores the cross-platform byte-identity the crate's determinism tests
  otherwise imply.
- **The `parseFileEi` byte-identity baseline is current again.** It had gone
  stale for the third time, by +736 code units. Attributed by leaf-diffing a
  worktree build at the recorded anchor against HEAD: exactly four keys
  added, zero removed, zero changed — the `skillMap` entries for arcdps's
  generic control effect ids (23294/23295/23296/23299) that v1.10.0's CC
  attribution lane began naming. Nothing axibridge already reads moved. It
  stayed hidden by the same mechanism as last time: main's Linux job died at
  the version-sync gate on every release from v1.8.0 through v1.10.2 and
  never reached the Node SDK tests.

## v1.10.2 — 2026-08-31

### Fixed
- **Non-squad friendly players no longer collapse by elite spec.**
  `wvw::dedupe_players` keyed on `account`, falling back to `character`,
  and it runs on `enc.players` — which is the whole *friendly* roster, the
  recorder's squad and every non-squad friendly on the map. Squad members
  always reveal an account so they were unaffected, but arcdps anonymises
  non-squad friendlies exactly like enemies: blank account, with
  `character` substituted by the profession/elite-spec label ("Druid",
  "Scrapper"). The fallback therefore merged every pug sharing a spec into
  one person, silently capping the ally roster at *distinct specs present*.

  The enemy side already had the fix — `dedupe_enemy_players` regroups on
  instid, mirroring GW2EI's non-squad `GroupBy(x => x.InstID)`, and its own
  doc comment describes this exact hazard — the rule was just never routed
  over the friendly non-squad agents.

  `dedupe_players` now keys on `account` where known (still the primary
  key, so a relogged squadmate collapses regardless of instid) and falls
  back to **instid** where it is blank, never to `character`. A
  blank-account row with no resolvable instid stays distinct. Both dedupes
  now share one `InstidRegistry` instead of building two.

  Verified against a GW2EI 3.21 CLI oracle over all 8 reference captures:
  the non-squad friendly count now matches EI's non-squad player count on
  8/8. It was 38 → 17 on `20260117-175120` and 15 → 10 on
  `20260128-190427`; the other six were already exact only because no two
  pugs there happened to share a spec, which is why no fixture caught
  this. Squad and enemy counts are unchanged on all 8.

## v1.10.1 — 2026-08-30

### Fixed
- **`blocks.replay` no longer interpolates across gaps arcdps never
  claimed.** `analysis::replay` lerped between whichever two
  `CBTS_POSITION` events bracketed a grid point, with no bound. But arcdps
  polls position every 300ms and **emits nothing when the value is
  unchanged** (confirmed by its author, deltaconnected, 2026-08-30), so a
  gap proves the agent was *stationary* and that the move happened inside
  the last poll window before the event that reported it — the exact
  opposite of a drift. The naive lerp was therefore wrong for every gap,
  and catastrophic for the long ones: arcdps stops reporting entirely
  while a player is dead / loading / waypointing and resumes at the
  respawn point, so the track fabricated a smooth march across the map at
  impossible speed. On `20260830-180925.zevtc` one player was interpolated
  **56,668 inches while dead**, at 23x run speed, dragging their death
  circle ~19,000 inches off the death spot — which is how this surfaced,
  reported downstream as "the downed/dead circles seem delayed".

  `hold_until_change_window` now inserts a synthetic sample carrying the
  earlier position at `b.t - 300` for any wider gap: the agent holds still
  for the part arcdps proved it was still, then covers the move across the
  window it could have happened in. Deliberately a held line rather than a
  teleport-and-vanish — arcdps's author asked for the relocation to stay
  visible ("perhaps theres a way to keep the line for it while doing so,
  so its not a vanishing act").

  Measured against GW2EI's own exported `combatReplayData`, the calibration
  gate (`tests/replay_golden.rs`) moved from **99.77% → 99.97%** of samples
  within 1 map-pixel on the secondary fixture (100.00% on the primary). An
  independent implementation agreeing *more* after the change is the
  evidence that this is closer to truth and not merely different; GW2EI has
  the same bug in weaker form, holding only when the gap exceeds
  `300 + rate` **and** velocity is ≈0.

  Note this changes replay sample values, and with them the `dist_to_com` /
  `stack_dist` scalars reduced from the tracks. The
  `native-json-baseline.sha256.json` digest was re-taken accordingly, after
  a full structural diff against a worktree build of the previous commit
  proved that nothing outside `blocks.replay` moved.

### Added
- **`sc::TELEPORT` (85) is decoded, and a teleport target is treated as a
  position fact.** Its payload uses `CBTS_POSITION`'s exact packed layout
  and carries the relocation's *destination*, so it folds straight into the
  same position list. Because a teleport timestamps the move exactly, it
  also **collapses the poll window to an instant** — spending 300ms of
  ignorance on a move whose time is known would place a fabricated mid-air
  sample on any grid point inside it.

  This is a no-op on today's logs (arcdps emits an ordinary position event
  immediately before every teleport, so blinks and portals already arrive
  fully bracketed within one poll). It matters for the sequence arcdps's
  author says future builds will emit for a death respawn — `unalive ->
  alive -> teleport` — where nothing reported position while dead and the
  preceding fact is seconds stale. Today that case is already handled to
  within one poll by the window rule above; the event will silently sharpen
  it to exact, with no further change needed here.

  Hand-counted from the arcdps `evtc/README.txt` statechange enum (between
  `TICK` 84 and `JUMP` 86). GW2EI models this statechange nowhere, so there
  is no cross-implementation check for the ordinal.

### Unchanged
- `analysis::ei_replay` deliberately keeps GW2EI's weaker `gap > 300 + rate
  && vel ≈ 0` rule. That module exists for EI parity, not for correctness;
  making it more accurate would make it less parity-faithful.

## v1.10.0 — 2026-08-29

### Added
- **`blocks.cc.taken_events` — incoming CC, kept attributed.** v1.9.0's
  `cc_taken` lane charts how MUCH crowd control landed on the squad each
  second; it cannot say what any of it was. Both that lane and the
  `received_cc_count` scalar walk the same rows and keep only the tally,
  discarding the instant, the caster and the effect. `taken_events` keeps
  them: one row per incoming CC application, keyed by the entity that took
  it, chronological, with each entity's row count equal to its
  `received_cc_count` exactly (pinned by test). Gated on `timeseries` like
  the lane it decomposes — inside a block that is otherwise always-on, so
  its own absence is the gate signal rather than `coverage.cc`.

  For the six instantaneous control effects — Knockdown, Launch, Pull,
  Knockback, Float, Sink — this is the **only** evidence anywhere in the log
  that they happened. They produce no buff apply/remove pair, which is why
  `blocks.self_effects` and `analysis::control_catalog` deliberately carry
  only Stun and Daze.

- **`catalogs.skills[].control_kind` — what a CC row's id actually means.**
  A CC row's `skill_id` is almost never the skill that was cast: arcdps
  substitutes one of its own generic control ids, so the row names the
  effect and the cause is discarded. Measured on two real 40-player WvW
  fights — all 674 and all 908 incoming-CC rows carried a generic id, none
  carried a real skill. `control_kind` classifies those ids from arcdps' own
  table (`knockdown`, `knockback_or_pull`, `launch`, `float`, `sink`,
  `float_or_sink`, `fear`, `stagger`, `stun_or_daze`), so consumers stop
  hardcoding the `23294..=23307` band. A table and not a range test: that
  band interleaves control effects with `Generic Kill`, `Generic Evade` and
  `Generic Emote`, which a range would misclassify as crowd control. Omitted
  for every other id.

  **Knockback and pull share one arcdps id and are not separable from the
  log.** `knockback_or_pull` says so rather than picking a side; telling
  them apart means measuring the victim's displacement against the caster,
  which this format does not do for consumers.

Both additions are purely additive on the wire — verified before
re-digesting by deep-diffing the whole native document against the 1.9.0
build: nothing removed, no existing value changed. The key-set golden gained
7 keys and the baseline digest moved by 5917 bytes on the committed fixture.

## v1.9.0 — 2026-08-29

### Added
- **A `cc_taken` per-entity lane — the incoming half of the CC picture.**
  v1.8.0 gave `EntitySeries` lanes for outgoing CC and both boon-strip
  directions, but incoming CC stayed a whole-fight scalar
  (`blocks.defenses.by_entity[].received_cc_count`), so it was the one
  direction that could not be charted over time. `EntitySeries.cc_taken`
  decomposes that scalar per second, on the same grid, behind the same
  `timeseries: true` gate as its three neighbours, and a sum-invariant
  test pins it against the scalar with the same within-the-encounter-window
  caveat the other lanes carry.

  **It is not the mirror image of `cc_applied`, and that is GW2EI's
  asymmetry rather than ours.** The incoming scalar applies no source
  filter (`SingleActor.GetIncomingCrowdControlData` has no `ToFriendly`
  predicate, unlike the outgoing initializer) and no pet/minion fold, so
  friendly-sourced CC on a squad player counts here while `cc_applied`
  counts only CC onto enemies and folds in the actor's minions. Summing
  `cc_taken` across the squad therefore does not equal summing
  `cc_applied` across it. Reproducing `cc_applied`'s guards instead would
  have made the lane disagree with the scalar it decomposes; the
  friendly-sourced case has its own test so that stays true.

  Populated inside the existing CC event scan rather than as another full
  pass — `is_cc` is the expensive part on a large log and both directions
  classify identically before diverging on their guards, the same trade
  `defenses::accumulate_breakbar_and_received_cc` already makes.

  Purely additive on the wire: the golden key set gains five `cc_taken`
  keys and loses none, and a recursive diff of the native `--format json`
  output before and after reported 41 added `cc_taken` keys and zero other
  differences, which is what the re-digested
  `native-json-baseline.sha256.json` records.

## v1.8.3 — 2026-08-28

### Fixed
- **Squad members stamped onto a real-but-wrong team id.** v1.8.2 closed the
  sentinel case and named its own residual: in Edge of the Mists captures, 40
  subgroup-tagged players resolve to a *real* id that differs from the
  recorder's and were still filed onto the enemy roster. A full sweep of the
  4,084 local captures put it at 40 players across 7 logs — 37 on Edge of the
  Mists (5 logs, three sessions, not one) and 3 on Red Desert Borderland.

  The mechanism is a transient spawn-in stamp. In `20260822-194714` the real
  opposition sits on team `886`, an id no squad member ever carries; the
  exiles stamp `2543` at t=14–50s and only then the recorder's `1282` at
  t=67–95s. `2543` is structurally the `1875` case — a stamp that precedes the
  agent's real team — but it is a *real* id, so `is_real_team` cannot filter
  it and first-write-wins keeps it. Two things amplify it: `2543` and `886`
  are both in `RED_TEAM_IDS`, and `wvw::apply` partitions on team *ids* rather
  than colours, so even an exile on `433` — the same blue as the recorder's
  `1282` — misfiles.

  Team ids are therefore not the strongest signal available. arcdps stamps
  every damage event with `iff`, its own friend/foe verdict, which is
  independent of `TEAM_CHANGE` and is written at the moment of the hit rather
  than at spawn-in. It is *pairwise* — it describes the src↔dst relation, not
  either agent — so it cannot be read as a per-agent label; it has to be
  solved as a graph. `affinity_partition` builds that graph over player agents
  only, seeds the recorder as friendly, and relaxes a majority-weighted
  2-colouring outward until no vertex changes. Weighted majority rather than
  first-touch BFS because a single stray foe-flagged edge would otherwise
  exile a player carrying dozens of friendly ones.

  The authority order is now `iff` → team id → subgroup tag. A player the
  graph never reaches — no classifiable event in either direction — falls
  through to the v1.8.2 subgroup rule unchanged. Any player classified
  friendly whose observed id differs from the recorder's now inherits the
  recorder's colour, which the previous narrow rule did not need: leaving
  `2543` in place would paint a squad member with the enemy's colour.

  All 37 genuine exiles are recovered. The remaining 3, in `20260726-194109`,
  are correctly *not* — and they falsify a premise v1.8.2 stated. Its note
  that arcdps fills the subgroup only for the recorder's own squad does not
  hold: those three carry both a subgroup and an account name yet are real
  enemies, with rank-title character names and, for one, 513 inbound and 311
  outbound foe-flagged events. That player was a genuine squadmate in twelve
  logs earlier the same day, so the tag is stale roster state that survives a
  world change. `iff` overrules it; the narrow v1.8.2 fallback happened to be
  safe here only because these ids resolve.

  Measured against the full corpus rather than the affected logs alone: a
  300-log A/B leaves 299 byte-identical and changes only one already-known
  log, with no player moved onto the enemy roster in either direction. Parse
  cost is unchanged (5.99s vs 6.17s on a 47 MB capture). Pinned by three unit
  tests in `wvw::eotm_teardown_tests` — foe-flagged events outranking a stale
  tag, a friendly rescue off a real-but-wrong id including the colour it
  inherits, and the degree-zero fall-through to the tag. The v1.8.2 test
  asserting that a tag never overrides a resolvable id is removed: it encoded
  the rule this supersedes.

## v1.8.2 — 2026-08-28

### Fixed
- **Squad members whose team id *never* resolves.** v1.8.1's prefer-a-real-id
  rule can only help an agent that emits a real team id at some point. It
  cannot help one whose every `TEAM_CHANGE` is the `1875` sentinel: there is
  nothing better to prefer, so the friend/foe partition still filed those
  players onto the enemy roster with team `"unknown"`. A sweep of 4,084 local
  WvW captures found 73 such players across 70 logs.

  For those agents `TEAM_CHANGE` is not the only authority. arcdps writes the
  squad subgroup into the EVTC agent name block (`character \0 account \0
  subgroup`) and fills it *only* for the recorder's own squad — the same test
  GW2EI uses for `_nonSquadFriendlies` — so `Player::in_squad` is evidence of
  membership independent of any team id. `wvw::apply` now falls back to it
  when, and only when, the agent's team id resolves to no team at all, and a
  rescued member inherits the recorder's team colour rather than being left
  on `"unknown"`, which every consumer that groups by team reads as an enemy
  again.

  Deliberately scoped to agents whose team says *nothing*. Where an id
  resolves, `TEAM_CHANGE` stays the authority — a subgroup-tagged agent
  sitting on some other real team is the Edge of the Mists teardown case,
  which first-write-wins already governs — so the fallback can only move
  agents the partition was going to mis-file anyway.

  The same sweep surfaced a **separate, still-open** residual it does not
  address: in five Edge of the Mists captures from one session, 40
  subgroup-tagged players resolve to a real id (`2543`/`433`) that differs
  from the recorder's (`1282`) and are still filed as enemies. That is a
  first-write-wins outcome among real ids, not a sentinel, and closing it
  needs its own calibration of which of the two ids the fight actually
  happened on.

  Pinned by two unit tests in `wvw::eotm_teardown_tests` (rescue, and
  non-override of a resolvable id) and by
  `sentinel_only_team_id_falls_back_to_the_subgroup_tag`, a real-capture hook
  against `20260824-175919`.

- **Stale native-json baseline digest.** The v1.8.1 release did not re-digest
  `native-json-baseline.sha256.json`, and `1.8.0`/`1.8.1` are the same byte
  length, so `facade_identity` was left red on main reporting the confusing
  "length matched but the digest did not" half — the same way v1.7.0 shipped
  one. Re-digested, after proving the drift is the version string and nothing
  else: substituting `1.8.0` back into the new capture reproduces the
  committed digest byte for byte.

## v1.8.1 — 2026-08-28

### Fixed
- **Squad members exiled to the enemy roster by a sentinel team id.**
  `wvw::resolve_teams` resolves each agent's WvW team first-write-wins, a
  rule calibrated in v1.7.x against Edge of the Mists teardown, where the
  recorder zones out and re-stamps every tracked agent with a team nobody
  fought on. That rule already carved out team `0` as "not a team", but
  `0` is not the only non-team value arcdps emits: across 801 real WvW
  captures, 146 squad members in 94 logs emit `1875` before their real
  `TEAM_CHANGE`. `1875` is not any world's team id — the same value turns
  up in logs whose friendly team is 2767, 433 *and* 707 — so first-write-
  wins latched it, the friend/foe partition then filed those players as
  enemies with team `"unknown"`, and their damage, boons and conditions
  vanished from every squad total.

  Fixed by generalizing the rule the `0` carve-out was already an instance
  of: prefer a team id that *resolves* to a real team — named by the log's
  own `CBTS_WVWTEAMS` event, or present in the static colour tables — over
  one that does not. First-write-wins still governs among real ids, so the
  Edge of the Mists teardown keeps resolving to the team the squad
  actually fought on, and an agent whose every stamp is unresolvable keeps
  its first, exactly as a `0`-only agent keeps `0`.

  Pinned by unit tests covering all three cases (sentinel shadowed,
  sentinel-only, real-id teardown) plus `dynamic_wvw_teams_ids_count_as_real`,
  and by `tests/sentinel_team_calibration.rs`, a real-capture hook that
  uses the EVTC agent block's squad subgroup — an authority independent of
  `TEAM_CHANGE` — as ground truth that no subgroup-tagged player is ever
  filed as an enemy.

## v1.8.0 — 2026-08-28

### Added
- **Per-second CC and boon-strip series.** `SquadSeries` gains a required
  `strips` lane, and `EntitySeries` gains `cc_applied`, `strips` and
  `strips_taken` — the last three gated on `timeseries: true` like the
  existing healing lanes. Every lane is folded from the primitive that
  already produces its scalar counterpart (`is_cc`,
  `support::outgoing_boon_strips`, `defenses::incoming_boon_strips`), and
  sum-invariant tests pin each series against that scalar. The equality
  holds within the encounter window: buckets are sized from
  `duration_ms`, so an event timestamped past the encounter end is dropped
  from the lane while still counting toward the scalar. This matches the
  pre-existing squad `cc_applied` lane, and the field docs on all three
  surfaces say so.
- `analysis::entity_series`, a new module building the per-entity lanes,
  indexed positionally over the `players` slice in the same order as
  `healing_detail`. `build_from(&enc, &raw, &metrics)` is the constructor
  callers should use; `build` remains available for callers that already
  hold the resolved roster.

### Changed
- `support::outgoing_boon_strips` and `defenses::incoming_boon_strips` now
  return `(time_ms, skillid, duration_ms)` rather than `(skillid,
  duration_ms)`. The added field is the **raw** event time, not
  log-relative — consumers must subtract `RawLog::log_start_ms()`. Both
  existing folds ignore it, so `strips`, `strips_duration_ms` and
  `boon_strips_taken` are unchanged for every fixture.

## v1.7.2 — 2026-08-27

### Fixed
- **Buff names no longer render as `"Skill <id>"`.** `skill_map::resolve_name`
  walked five rungs — the log's own skill table, `pseudo_name`, the GW2 API
  catalog, GW2EI's name overrides, then its `SkillIDs.cs` symbols — and not
  one of them is a buff table. A boon, condition, sigil, relic or food buff
  whose name the capturing client had not cached therefore fell all the way
  to the `"Skill <id>"` placeholder, even where this crate's own buff
  catalog named it in the same document. Most visibly **Resolution**, which
  a damage distribution could render as `"Skill 873"` while the buff catalog
  beside it said Resolution.

  `analysis::buffs::name` — which already composes the 12 boons, the 14
  conditions, the 2 control effects and GW2EI's 2,267-entry `BUFF_META` for
  the native buff catalog — is now a rung, placed above the symbol rung and
  below everything that carries a real skill name. Measured over a 407-log
  sample of a ~4,000-log WvW corpus: of the 29 ids still hitting the
  placeholder, it names 873.

  The ranking is the larger half. `BUFF_META` and `SKILL_SYMBOL_NAMES` both
  cover 2,260 ids and disagree on 1,430, and on those the buff table carries
  GW2's real display string where the symbol rung carries a de-camel-cased
  C# identifier — `"Clove and Veggie Flatbread"` over
  `"Clove And Veggie Flatbread"`, `"Marked (Blue Keep)"` over
  `"Marked Keep Blue"`. This rung is therefore deliberately not
  additive-by-construction, unlike its neighbours: it displaces a symbol
  1,430 times and can still never touch a name from the log table,
  `pseudo_name`, the API catalog or the override table. Both halves are
  pinned by `crates/axilog-core/tests/buff_name_rung.rs`.

## v1.7.1 — 2026-08-26

### Added
- **`personalDamageMods` — which damage modifiers are a player's OWN.** The
  EI-shaped export gained Elite Insights' top-level `personalDamageMods`
  (`JsonLogBuilder.cs:315`), and the native container its counterpart
  `blocks.damage_mods.personal`: a map from spec name to the signed
  modifier ids that belong to that spec rather than to the shared pool —
  relics, food, squad buffs — whose damage gain is credited to every player
  who benefited rather than to whoever provided it.

  **The omission was not cosmetic.** This is the ONLY field that draws that
  line, and a consumer holding an empty set has to choose between reading it
  as "unclassified" and as "nothing is personal". AxiBridge read it the
  second way and filtered every modifier out of its Damage Modifiers panel —
  blank for every natively parsed log, reported 2026-08-26. The data was
  fully computed the whole time; only the classification was missing. The
  parity table's old entry called the field "a pure re-index of data
  `damageModMap` and the per-player arrays already carry", which was wrong
  on both counts, and the reason it gave for skipping it — that the spec
  spelling was not reproducible here — was wrong too: `players[].profession`
  has carried exactly GW2EI's `Spec.ToString()` all along.

  GW2EI's rule is reproduced exactly, including the `SpecSpecificShared`
  subtlety that a shallower reading would miss: EI tests the descriptor's
  `Srcs`, not the source bucket `DamageModifiersContainer` filed the
  modifier under, so a `.UsingSpecSpecificShared()` modifier is OFFERED to
  everyone while counting as personal only for its own spec.

  Calibrated against the reference export (`fixtures/local/
  wvw-postrework.ei.json`, EI 3.27.0.0): the **same 14 spec keys**, and
  across all **69 ids both engines emit, zero classification disagreements
  in either direction**. Six ids the export calls personal are absent here
  because this engine's catalog does not emit those modifiers at all — a
  pre-existing coverage gap, asserted as such by the test rather than
  tolerated as slack. Rides `damageModMap`'s existing `--modifiers` gate:
  the two describe the same id space, so emitting one without the other
  would hand a consumer a partition of a table it cannot see.

### Fixed
- The native-json baseline digest had been red on `main` since the v1.7.0
  release, which bumped `axilog.version` without re-digesting. `"1.6.2"` and
  `"1.7.0"` are the same byte length, so the guard reported the confusing
  half of its failure — length matched, digest did not. Proven to be the
  version string and nothing else before regenerating: the pre-change
  capture contains exactly one occurrence of `"1.7.0"`, and substituting
  `"1.6.2"` back for it reproduces the old digest byte for byte.

## v1.7.0 — 2026-08-26

### Added
- **Cleanses and strips counted the way the in-game arcdps meter counts
  them.** Six new `SupportMetrics` fields — `cleanses_arcdps`,
  `strips_arcdps`, and a `_by_minion` / `_on_minion` bucket for each — filled
  by a new `analysis::arcdps_parity` pass. It is a transcription of the
  meter's own counting code, supplied by deltaconnected (arcdps' author), not
  an adjustment layered on Elite Insights' number: it drops single-stack
  stability removals, drops self-consumed blinds, folds pets into their
  master on both the holder and remover side, and subtracts the self-removal
  burst a player produces on going down. EI-shaped keys are
  `condiCleanseArcdps*` / `boonStripsArcdps*`.

  **Three buckets, not one, and that is the load-bearing design decision.**
  There is no single "arcdps number" — the meter's displayed total depends on
  that window's "vs npcs" / "from npcs" inclusion toggles, which the reader
  sets. On `fixtures/wvw-small.anon.zevtc` the buckets are 900 / 46 / 157, so
  the toggle choice moves the total by 26%; a hardcoded single number would
  be wrong for most readers. Sum rule: base alone = both toggles off,
  `+ _on_minion` = "vs npcs", `+ _by_minion` = "from npcs".

  Three independent, untuned measurements corroborate the transcription. The
  base bucket reads **900 against EI's 898** — the same population, 0.2%
  apart, a prediction that could easily have failed. `_on_minion` = 46,
  *exactly* what the independently-derived `cleanses_minions` counter finds
  by a completely different route, which identifies the long-reported +3-4%
  field gap as the "vs npcs" bucket. And the EI-minus-arcdps strip residue is
  precisely 14, the stability single-stack population.

  The pass is purely additive: it writes no existing field, and the
  native-json leaf diff is 252 added, 0 removed, **0 changed**, so every
  EI-calibrated golden is untouched.

### Fixed
- **The down-undo readback is a bounded chain walk, not a time window.**
  Corrected against further detail from deltaconnected: step back from the
  down over rows between the downed agent and itself, ending at the first
  entry that is not a buff removal, walking *through* buff damage
  (`statechange == CBTS_COMBAT && buff` — arcdps' chain locks around the
  condi sim loop and a log does not, so ticks land between the server's
  buffremove rows), any "determined" apply, and zero-source server rows.

  Two adaptations are forced by reading a log rather than arcdps' live
  buffer, and both were measured against all 25 downs in the fixture rather
  than assumed. Statechange rows are skipped rather than treated as chain
  entries — breaking on them truncated 4 of 25 bursts to nothing, every one
  on an `sc == 62` row that is not a buff event at all. And the walk stays
  bounded: arcdps' chain is a bounded live ring buffer, a log has no horizon,
  so unbounded one burst reached 23 rows against a true 10. Bounded and
  skipping statechanges, the chain agrees with the previous plain window on
  all 25 downs, so the calibration and the native-json digest are unchanged.

  Also: **"determined" is not one id.** The catalog carries three — 762, 785
  and 788 — all sharing one wiki icon. The reference's
  `SKILL_DETERMINED_PLAYER = 788` is correct for the training golem it was
  read off; WvW player downs carry 762, and 788 appears there on a non-player
  agent. All three are walked through.

- Node and Python stubs told consumers to sum
  `cleanses + cleanses_self + cleanses_minions` for arcdps parity. That is
  not how arcdps counts; they now point at the `cleanses_arcdps` family.

## v1.6.2 — 2026-08-26

### Fixed
- **The tail of `Skill <id>` placeholders, closed from one table instead of
  one row at a time.** v1.6.1 fixed the naming *chain* and was verified on
  the committed fixtures. Measured afterwards against a real ~4,000-log WvW
  corpus — the evidence the fixtures could not supply, because none of them
  contain these ids — **22 distinct ids still rendered as the literal
  placeholder**. `resolve_name` gains a fifth and final named rung,
  `skill_symbol_names`, generated from every `const long` in GW2EI's
  `SkillIDs.cs`: 5,568 positive ids, de-camel-cased, so
  `GladiatorsDefenseAnimation` becomes "Gladiators Defense Animation".
  Measured on the same 60-log sample, distinct placeholders fall from **38
  to 20**.

  A symbol is not a display name, and that is the point of ranking it last.
  `SkillIDs.cs` exists so GW2EI's own code can refer to an id, not so a
  player can read it, so the result is clumsy where a real name would not
  be — but the comparison at this rung is against `Skill 23288`, never
  against a name. The rung sits below the log's own skill table, the pseudo
  names, the GW2 API catalog and GW2EI's `OverridenSkillNames`, and
  immediately above the placeholder, so it is **additive by construction**:
  it can only displace the placeholder, never a name a higher-authority rung
  produced. That property is guarded directly rather than asserted —
  `symbol_rung_never_displaces_a_higher_rung` walks all 5,568 entries and
  checks both directions.

- **Weaver dual-attunement ids are named.** `41166`/`42264`/`43470`/`44857`
  were a ledgered known gap expected to need a bespoke `WeaverHelper.cs`
  port; they now resolve to "Dual Water/Air/Fire/Earth Attunement" from the
  same generated table, so the follow-up is closed rather than deferred
  again.

### Known limits
- **20 ids still render as `Skill <id>`, and cannot currently be named.**
  Verified individually: they are absent from the log's skill table, from
  `/v2/skills` (which does answer for real ids — `5491` returns Fireball),
  and from every file in GW2EI's parser sources. Nothing available names
  them, so they keep the placeholder deliberately: an honest "we do not
  know" beats inventing a label.

## v1.6.1 — 2026-08-26

### Fixed
- **Healing skills render their real names instead of `Skill <id>`.** A WvW
  player reported eleven skill ids showing as the literal placeholder
  `Skill 13721`, `Skill 1066` and so on in AxiBridge's Support & Healing
  tables. The cause was structural rather than a missing entry: the catalog
  that names ids for the v1 document could reach the GW2 API name table and
  the curated pseudo-id names, but **not the log's own skill table** — the
  one source that names an id no public catalog covers. Damage skills were
  unaffected because they are almost always in the API catalog; a skill that
  only ever heals frequently is not. So the gap presented as "healing skills
  have no names" while actually being "one naming rung was unreachable from
  this call site."

  `Metrics` now carries the log's skill-table text (`log_skill_names`),
  ungated — a name is a property of the log, not of which analysis passes
  were requested — and `skill_map::resolve_name` became the single shared
  chain both the skill and buff catalogs terminate in. Any future block that
  references an out-of-scope id is named for free, which was the point: the
  request was explicitly for a systemic fix rather than eleven special cases.

  The full ladder, in order: the log's own skill table (rejecting empty and
  all-digit strings, since arcdps writes a bare numeric placeholder for some
  ids) → curated pseudo-id names for negative synthetic ids → the GW2 API
  `skill_icons` table → GW2EI's `OverridenSkillNames` → `Skill <id>`.

- **Ids ArenaNet never published are named from GW2EI's override table.**
  Id `1066` (`Resurrect`) is the case that proves the rung is needed: it is
  absent from `/v2/skills` entirely, and arcdps writes its name into the log
  as the literal string `"1066"`, which the chain correctly rejects as a
  non-name. A new generated catalog, `skill_name_overrides` (293 positive
  entries transcribed from GW2EI's `OverridenSkillNames`, 332 considered /
  39 non-positive skipped), supplies it.

  **That table ranks LAST by measurement, not by convention.** Ranked first,
  it would have renamed 17 ids that an earlier rung had already resolved
  correctly, against only 2 ids it actually rescued from the placeholder — so
  it is demoted to a rung that can only ever displace `Skill <id>`. The
  shipped chain's zero-rename property (`MAX_RENAMES = 0`) and the
  `skill_icons`-beats-overrides ordering on all 35 double-covered ids are
  both pinned by `crates/axilog-core/tests/name_override_precedence.rs`.

- **Healing-over-time effects now resolve in both catalogs.** Following
  GW2EI's own routing, an indirect (buff-based) healing row's id is
  referenced into `catalogs.buffs` as well as `catalogs.skills`, so a report
  reader that looks in either map finds it. `BuffEntry::name` shares the same
  resolution chain, replacing the empty string those entries used to default
  to — 13 of the 15 new buff entries on the reference fixture were empty
  before. The EI-shaped `buffMap` is correspondingly no longer just the 12
  tracked boons.

- **Healing skills get correct `isSwap`/`canCrit` flags.** Ids the skill map
  never covered previously fell back to hardcoded defaults, which assumed
  every such skill could crit. Both flags are now computed from the id by the
  same pure functions the skill map itself uses, so covered and uncovered ids
  cannot disagree.

### Testing
- `crates/axilog-ei/tests/name_leak_golden.rs` walks every id-bearing row in
  the EI-shaped output — nine arrays, 6,520 rows with all gates on — and
  fails the build if any id renders as a placeholder or an empty name. Each
  array carries an independently-stated non-vacuity floor, so an array
  silently dropping out of the walk is itself a failure. This is the guard
  that stops the class of bug from returning rather than just this instance.

### Notes
- **The honest residual.** Of the eleven reported ids, five are confirmed
  against committed fixtures (`1066 → Resurrect`,
  `13721 → Restorative Mantras`, `53183 → Illusionary Inspiration`, plus
  `30301` and `77020` decoded from the reporter's own log). The remaining six
  — `14219`, `28313`, `45103`, `72365`, `76947`, `78971` — appear in no
  fixture available to this project. They have exactly one possible naming
  source left, the log's own skill row, so they are fixed **iff** arcdps
  wrote a real string for them in that log. If arcdps wrote a numeric
  placeholder instead, as it did for `1066`, they will still show as
  `Skill <id>` and will need an override-table entry.
- **The invariant is an allowlist, not zero.** On the committed fixture the
  output carries 508 skill and 205 buff catalog entries with **7 placeholders
  remaining**, all seven on a documented allowlist: four Weaver dual-attunement
  ids (`41166`, `42264`, `43470`, `44857`), nameable from GW2EI's buff table by
  a rung deliberately deferred to a later release, and four (`30060`, `31311`,
  `54960`, `69665`) that the live `/v2/skills` API reports as non-existent.
- **Size.** The `catalogs` block grows 146,068 → 148,645 bytes on the
  reference fixture (**+2,577, +1.76%**) — short name rows against a document
  whose bulk is replay data.
- AxiBridge picks this up with a dependency bump; no application-side change
  is required.

## v1.6.0 — 2026-08-23

### Added
- **`cleanses_minions` — the arcdps-parity cleanse bucket GW2EI throws
  away.** A player reported that AxiBridge showed fewer cleanses than the
  in-game arcdps meter for the same fight, same recorder, same start time.
  It is not a counting bug on either side. GW2EI's
  `SupportStatistics.ConditionCleanseCount` accumulates inside
  `foreach (Player p in log.PlayerList)` (`SupportStatistics.cs:61`), so a
  condition cleansed off a **ranger pet, necro minion, mesmer clone or
  revenant spirit is counted zero times**. The in-game meter has no
  `PlayerList` concept — it folds pets into their master — so it counts
  them. That single exclusion is the entire discrepancy.

  The fix is a new `SupportMetrics::cleanses_minions` counter, surfaced as
  `blocks.support.by_entity.<id>.cleanses_minions` on the v1 wire schema
  and as `condiCleanseMinions` on the EI-shaped output. When the cleanse
  recipient fails the `real_players` test, its `src_master_instid` is
  resolved through the pass's shared `InstidRegistry` (single-hop, the same
  resolution `minions::build` and `dist_outcomes` already use); if the
  master is a squad player, the removal lands in the new bucket. Consumers
  wanting arcdps parity sum `cleanses + cleanses_self + cleanses_minions`.

  **Scope was calibrated against a real log, not assumed.** The obvious
  reading — "arcdps just doesn't have EI's `PlayerList` guard, so drop it"
  — is wrong. Bucketing every buff-removal row on
  `testdata/20260128-190427.zevtc` (34 squad accounts) by recipient class
  gives `self 1009, squad player 3464, non-squad player 479, minion of
  squad 151, minion of other 12`. So:

  | definition | total | vs EI |
  |---|---|---|
  | EI-equivalent (`self` + squad) | 4473 | — |
  | **+ minions of squad** | **4624** | **+3.38%** |
  | + all minions | 4636 | +3.64% |
  | + all friendlies (drop the guard) | 5115 | +14.35% |

  Two independent field reports put the arcdps/EI gap at +3.3% and +4.1%.
  Only the minions-of-squad definition lands there; dropping the guard
  overshoots by 4x. arcdps tracks the squad and its pets, it does not adopt
  unrelated friendlies — so non-squad friendly *players* stay uncounted
  (they have no master, so `resolve_at` yields `None` and they fall
  through). `iff` was `Friend` on 100% of squad-remover rows, ruling out
  enemy contamination. Both `BuffRemoveSingle` (3768) and
  `BuffRemoveManual` (38739) remain ignored, as in EI: counting either
  would put the gap above 40%, not 4%.

  **Every existing number is bit-identical.** The new bucket is a separate
  field, never folded into `cleanses`, so `support_matches_ei_golden`
  passes unchanged. Verified structurally as well as by suite: the full
  native JSON for the fixture was diffed leaf-by-leaf against a build of
  the parent commit — 42 differences, every one an *added*
  `cleanses_minions` key, nothing removed and no existing value moved.
  On the AxiBridge fixture the field reads +3.85% squad-wide (+2.1% to
  +5.2% per player), and the per-player counts match an independent probe
  written directly against the raw EVTC bytes.

  Note for consumers: this is **not** a GW2EI field, and a document
  produced by any other parser will not have it. A missing key must be
  treated as "unavailable", not as zero — reading it as zero silently
  relabels an EI-scoped number as an arcdps-scoped one.

## v1.5.1 — 2026-08-23

### Fixed
- **WvW team resolution no longer splits the squad in half.** `wvw::resolve_teams`
  built its agent -> team map **last-write-wins**, on an explicitly stated
  assumption in the code that "every agent gets exactly one `TEAM_CHANGE`
  event". That assumption is false, and the extra events are not mid-fight
  noise: they are emitted at log *teardown*, as the recording player zones out
  of the map. Since `friendly_team` is the recorder's team, one trailing stamp
  decided friend/foe for the entire log.

  In the reference log (`20260822-192239.zevtc`, duration 82623 ms, last real
  combat event at t=68307 ms) the recorder emits
  `[(1282, t=66760), (433, t=68512), (2543, t=82335)]`. Last-write-wins picked
  **2543** — a team nobody fought on, stamped 14 seconds after combat ended.
  Only the 20 agents still in tracking range at that instant carried the
  matching stamp and stayed in `players[]`; the other 25 squad members fell to
  the `else` branch and were emitted as enemies, while the 40 real enemies
  dropped out of the report entirely. Per-agent histograms show the split
  cleanly — FIRST team `{886: 40, 1282: 45}`, LAST team
  `{707: 1, 886: 39, 1282: 25, 2543: 20}`.

  Resolution is now **first-write-wins**, with team `0` treated as a
  placeholder rather than a team: prefer any real id over it, but keep it when
  it is all an agent ever emits (a disjoint set of 45-of-243 agents in the
  reference log are `0` on every event they emit, never mixed with a real id).

  Healthy logs differed only in that the recorder's trailing event happened to
  still carry its real team, so this was a coin flip on whether a map
  transition landed inside the recording window — not a property of the fight
  or the map. Verified across all 12 EotM logs from the reporting session:
  every fight now resolves a consistent roster against red enemies (192239:
  45 squad / 40 enemy, was 20 / 25; 193429: 46 / 43, was 10 / 36), and the 10
  previously-healthy logs are unchanged.

  The M4 Keep Lord `iff` override's comment asserted last-write-wins and is
  corrected. The override is deliberately kept: the Lord now resolves hostile
  on its own, but `iff` remains the stronger signal and still covers an NPC
  whose first observed team is already friendly. Both new regression tests were
  flip-tested against the rules they pin.

  Note this does not retroactively correct anything already parsed and
  published — affected logs must be re-parsed with this build.

## v1.5.0 — 2026-08-21

### Added
- **PvE encounter identification.** Every log this project had ever parsed
  came out as a WvW log: `model::resolve` hardcoded `kind: "wvw"` and
  `map: "World vs World"`, and `axilog_ei` rendered `fightName` as
  `"Detailed WvW - {map}"` unconditionally. A raid, a strike and a fractal
  were therefore indistinguishable from each other and from a borderlands
  zerg — axibridge listed a night of Wing 1–4 raids as four "World vs World"
  fights, which is how this was found.

  arcdps records exactly one fact about the encounter: the trigger species
  id, in bytes 13–14 of the evtc header. The new `pve` module turns it into
  a name, a category and a success verdict:

  - **Name.** GW2EI's *default* rule (`LogLogic.GetLogicName`) is "the
    character name of the target whose species is the trigger id" — the
    boss's own agent name, already in the log. So the general case needs no
    table, and names encounters GW2EI has never heard of as readily as ones
    it has. `pve::encounters` is the correction layer: a generated
    transcription of GW2EI's 90 `LogData.DetectLogic` cases, supplying the
    category (which nothing in the log states) plus a fixed name for the 38
    fights that are not named after any one agent — "Twin Largos", "Bandit
    Trio", "Harvest Temple", "Siege the Stronghold".
  - **Category.** `Encounter::kind` now carries GW2EI's own `LogCategory`
    slug: `raid_wing`, `raid_encounter`, `fractal`, `golem`, `story`,
    `open_world`, `convergence`, `unknown_encounter`, or `wvw` as before.
    EI's vocabulary is kept verbatim rather than collapsed to
    "raid"/"strike", because `RaidEncounter` spans festival bosses, IBS/EoD
    strikes *and* the SotO and Visions of Eternity encounters.
  - **Success.** Only GW2EI's *generic* rule (`SetSuccessByDeath`): every
    agent of the trigger species died. Asymmetric on purpose and documented
    as such — `true` is reliable, `false` is not, because encounters GW2EI
    succeeds by reward chest or scripted event (Twisted Castle, River of
    Souls, the Hall of Chains statues) report `false` on a clean kill.

  New wire fields on `encounter`, all omitted for WvW so no existing
  document changes shape: `encounter_name`, `trigger_id`, `sub_category`,
  `success`. `map` is now an EMPTY STRING for a PvE log — `map_id` is still
  the real instance id, but there is no PvE map-name table here and the WvW
  fallback string was the lie being fixed.

  Thirteen anonymized fixtures are committed (`fixtures/pve/`, 18 MB) — the
  repo's first PvE goldens, and the reason this class of bug could survive a
  fully green suite for as long as it did. They are picked to exercise
  branches, not to be a pile of raid logs: four `LogCategory` kinds, eight
  sub-categories, a matched kill/wipe pair on the same boss (Keep
  Construct), the gadget-triggered Dragonvoid (which is also the one fight
  named from the catalog rather than from its own agent), a conditional
  `DetectLogic` case (Xera), and three golem benchmarks.

### Fixed
- **`targets[]` was empty on every PvE log, and would have been 265 rows
  long.** Target selection was written twice and the two copies disagreed
  the moment non-WvW encounters became possible: `build_report`'s
  `ei_targets` gated on `kind != "wvw"` (which would have kept *every*
  ambient NPC in a raid instance — 265 of them on the Gorseval fixture,
  including 46 "Spirit Energy" and 21 crows), while `v1::entities`'
  `SourceOrder` filtered on `is_player` with no gate at all. `axilog_ei`
  reads the row COUNT from one and the ROWS from the other, so the
  disagreement rendered as an empty `targets[]` rather than as any error.
  Both now call one predicate, `Encounter::is_ei_target`, and a PvE log
  reports its boss.
- **Damage modifiers ran in the wrong mode for PvE.** `ModeContext::
  from_encounter` mapped anything not `"wvw"` to `ParseMode::Unknown` +
  `SkillMode::PvE`, under a comment noting that no such encounter existed.
  It now transcribes GW2EI's per-category assignment, so raids, strikes,
  fractals and convergences get `ParseMode::Instanced` — several modifiers
  are WvW/sPvP-only or are dropped outside instanced content, so the old
  answer selected the wrong modifier set.

### Known gaps
- **No challenge-mote detection.** A CM Skorvald is named `"Skorvald"`,
  where GW2EI says `"Skorvald CM"`. GW2EI decides this per encounter, with
  45 bespoke detectors keyed on boss health pools, specific skill casts and
  game-build gates; none of that is transcribed. A few encounters get it
  free, because ArenaNet gave the challenge version its own species id
  (`MinisterLiCM`, `DecimaCM`, the Old Lion's Court prototypes).
- **No per-encounter success rules.** The fixtures do cover the negative
  (five of the thirteen are failures, including a matched Keep Construct
  kill/wipe pair), but the rule itself is still only GW2EI's generic one.
  Two measured near-misses worth knowing:
  - GW2EI's `Golem.CheckSuccess` counts a benchmark as a success if the
    golem died **or** ended below 2% health. The death half is implemented;
    the two aborted golem fixtures end at 97% and 60%, so they agree with
    GW2EI by a wide margin — but a benchmark ending at, say, 1.5% would
    diverge. `golem_success_agrees_with_gw2ei_2_percent_rule` measures this
    rather than assuming it, and is where such a capture would surface.
  - Kanaxai's trigger id IS the challenge-mode species, and the fixture
    still reads `"Kanaxai, Scythe of House Aurkus"` with no suffix — which
    is EI-exact, because its `GetLogMode` returns `Mode.CMNoName` and
    `CompleteLogName` only appends for `CM`/`LegendaryCM`. Correct here by
    coincidence rather than by implementing anything.
- **No PvE key-set golden.** `v1-keyset.golden.txt` is built from the WvW
  fixture, so the four new `encounter` keys are absent from it by
  construction and `v1_sdk_stubs` cannot see them; they are listed
  explicitly in `PVE_ONLY_WIRE_FIELDS` as a stopgap.
- **No PvE target analysis beyond the trigger species.** GW2EI promotes
  split phases, adds friendly NPCs and names sub-targets per encounter;
  `targets[]` here is the boss and nothing else.

## v1.4.1 — 2026-08-21

### Fixed
- **Post-SotO elite specs 77/78/79 are named.** `profession_name`'s table had
  holes at three elite-spec ids, so Antiquary (Thief), Galeshot (Ranger) and
  Conduit (Revenant) all resolved to an empty `elite_spec`. Downstream that
  does not read as "unknown" — it reads as *core build*, so a Conduit
  rendered as a plain "Revenant" and a Galeshot as a plain "Ranger". Silent
  by construction: the output looked like valid data.

  The three ids were placed by elimination against the arcdps agent table's
  raw `prof` column in two independent fixtures — `wvw-small.anon.zevtc`
  (Thief/77, Revenant/79) and a WvW capture carrying Ranger/78 — leaving
  Thief, Ranger and Revenant as the only professions still missing a
  post-SotO spec and those three as the only unplaced names. `icons.rs`
  corroborates independently: its catalog is grouped by profession and had
  already filed the three names under exactly those professions.

  Two pins moved with the fix. `unmapped_elite_spec_falls_back_to_the_base_
  profession` used id 79 as its stand-in for "unnamed", so once Conduit
  shipped in game that test had quietly become a regression test *for* this
  bug; it now uses id 255. `no_agent_reports_a_numeric_elite_spec` pinned the
  known-unnamed population at 5 agents and is now empty, which is the outcome
  it existed to detect. Machine-diffed against the previous baseline: 206,050
  leaves both sides, nothing added or removed, exactly 5 leaves changed, every
  one an `elite_spec` blank → name.

## v1.4.0 — 2026-08-20

### Added
- **GW2 API skill names.** `skill_icons` gained a second generated table,
  `SKILL_NAMES` (4,610 of the API's 4,702 skills), and `skill_map::
  resolve_name` consults it before falling back to the `"Skill <id>"`
  placeholder. arcdps writes no display name for a skill the client had not
  cached, so a rotation entry could render as `"Skill 14404"` where the
  skill is Signet of Might. Ranked BELOW the log's own table on purpose: it
  can only displace the placeholder, never rename something the log already
  named. `catalogs::finish` gained the same rung for referenced-but-unmapped
  ids, which had their own copy of the placeholder. Machine-diffed against
  the previous baseline: exactly 61 leaves moved, every one a
  `catalogs.skills.*.name`, every one placeholder → real name.

- **`blocks.squad_buffs`** — squad-side uptime for every buff that is
  neither one of the 12 boons nor a condition/control effect: sigils,
  relics, food, utilities, auras, signets, trait buffs. `uptime_pct` and an
  optional `avg_stacks` per (squad player, buff).

  This is the third and last piece of the population Elite Insights keeps in
  one `buffUptimes` array. `blocks.boons` owned the 12 boons and
  `blocks.self_effects` the 16 conditions and control effects; the long tail
  had no home at all, so an EI-shaped consumer reading it got nothing.
  Measured on one real WvW log: EI emitted 36 `buffUptimes` rows for its
  first player where axilog emitted 12.

  ALWAYS-ON, unlike its two siblings: it emits uptime only, at the cost
  `blocks.boons`' own always-on half already carries. The three id sets are
  disjoint by construction, which is what lets the EI adapter concatenate
  `blocks.boons` and this block back into EI's single array.

  Calibrated against a real Elite Insights export: **1,196 cells, agreeing
  to 0.0005pp / 0.00055rel — the floor EI's own `Math.Round(x, 3)`
  serialization imposes** — outside 11 enumerated ids whose residual is
  locked by its own test rather than hidden under a loose tolerance. Two
  GW2EI rules are ported with it: `BuffClassification.Hidden` buffs are
  dropped from the array (`JsonPlayerBuilder.cs:266-269`), and a non-Weaver
  elementalist's four Weaver dual-attunement ids are deleted
  (`ElementalistHelper.RemoveDualBuffs`) rather than reported as duplicates
  of that player's plain attunement rows.

### Fixed
- `buffs::stack_type_for` consulted only `damage_mods::catalog::buff_stack`,
  whose own module doc says it is not a general buff catalog. Every
  conditional-loss buff outside it silently skipped the `RemovedDuration`
  band aid and simulated with the wrong stack count. It now falls back to
  the generated GW2EI catalog, which took Unblockable from 0.293 relative
  error against EI to the serialization floor.

## v1.3.0 — 2026-08-19

### Added
- `blocks.self_effects` — what was on a SQUAD player. The 14 conditions plus
  Stun (872) and Daze (833), each with `uptime_pct`, an optional
  `avg_stacks`, and a fused `states` stack timeline. Rides the existing
  `--timeseries` gate; one gate, so `coverage.self_effects` settles the
  whole question.

  This closes a real hole rather than adding a convenience. `blocks.boons`
  covered squad players but only the 12 boons; `blocks.conditions` covered
  the 14 conditions but only on enemies; nothing answered "what was on me".
  `blocks.cc` is not a substitute — it counts crowd-control events, a
  different measurement that carries no timeline — so a consumer rendering
  hard- and soft-CC timelines had nothing to read and rendered empty lanes.

  Stun and Daze needed a new id table (`analysis::control_catalog`): Elite
  Insights classifies both `Other`, so neither appeared in any table here.
  Both are duration-stacking with capacity 1, measured off the log's own
  `sc::BUFF_INFO` rows and agreeing with EI's `buffMap`. They are also the
  first buffs this project simulates at capacity 1, which reaches an arm of
  `run_duration` that no boon (minimum capacity 5) and no condition (minimum
  3) ever did; that arm already implemented the correct `ForceOverrideLogic`
  semantics, and only its comment needed correcting.

  Calibrated against a real Elite Insights export's per-player
  `buffUptimes`: values and key set both.

## v1.2.0 — 2026-08-18

### Added
- The arcdps healing-extension ROSTER — which players' own addon reported,
  GW2EI's `RunningExtension`. `blocks.healing.by_entity[].runs_extension`
  carries it per player, `blocks.healing.extension` carries the addon's
  registration descriptor (version/revision/signature), and `--format
  ei-json` reproduces GW2EI's `usedExtensions[]` entry from both.

  This was the one healing fact the native format could not answer, and its
  absence was not cosmetic: a consumer marking healing numbers "complete"
  vs. "partial" had nothing to key on, so an EI-shaped consumer that read
  `usedExtensions` flagged EVERY player partial on an axilog-parsed log.
  Nonzero healing is not a substitute — a peer's addon relays heals on other
  players' behalf, so 46 players had healing numbers on one real 55-player
  log where only 26 were running the addon.

  Roster verified EXACT against Elite Insights on 8 real WvW logs (zero set
  differences); see `docs/EI-PARITY.md`.

## v1.1.0 — 2026-08-18

### Added
- `axilog-api`: a shared `parse_report_v1` entry point. The native paths of
  `axilog-node` (`parseFile`, `parseBuffer`) and `axilog-cli` (`--format
  json`) now call it instead of each hand-rolling the same ~90-line analysis
  orchestration. The ei-json paths (`parseFileEi`, `--format ei-json`) and
  `axilog-py` still hand-roll their own: ei-json needs a per-target
  `damage_mods` split and the replay inputs that the facade does not
  compute.
- `blocks.series.by_entity[].healing_received_1s` and
  `.barrier_received_1s`: cumulative per-receiver healing and barrier, on
  the same 1s grid as `healing_1s` and behind the same `timeseries` gate.

### Changed
- `parse --format json` no longer filters `recorded_by_unresolved` out of
  stderr. Every `ReportV1` warning now reaches stderr unfiltered, so a log
  that trips this diagnostic emits a `warning:` line 1.0.0 suppressed.
  Stdout is unaffected.

### Unchanged
- ei-json output is byte-identical to 1.0.0. The compat projection gains
  nothing from this release.

## v1.0.0 — 2026-08-18

**1.0 is a promise, not a feature.** Nothing in this release changes an output — the native
format has been `"1.0"` since v0.3.3 and every metric is still asserted against a real reference
export in CI. What changes is what the version number commits to. From here:

- **Native format 1.0 is frozen.** Fields are added, never removed or re-meaninged, inside the
  `1.0` schema string. The one breaking change of the 0.3 line — `down_contribution` splitting
  into `downs_contribution`/`downed_by` — is the last of its kind before a 2.0.
- **The Node and Python surfaces are stable.** `@axiapps/axilog` and `axilog` on PyPI ship the
  same core as the CLI, as native extension modules rather than subprocess wrappers, and their
  exported names are covered by semver from this tag on.
- **The CLI's flags and formats are stable.** `axilog parse --help` stays the measured reference
  for what each flag computes and costs.

This entry also covers v0.3.7 through v0.3.12, which shipped without their own changelog sections:

- **Icons for every buff, condition, skill and marker.** `catalogs.buffs` entries carry icons
  (v0.3.7), GW2EI's skill-icon override catalog is applied (v0.3.9), boon and condition icons are
  traced from the GW2 wiki art rather than hotlinked (v0.3.11), and every icon the format emits is
  mirrored onto a domain we control (v0.3.12) — so a consumer rendering an axilog report is not
  one upstream deletion away from a page of broken images.
- **Squad markers and commander tags decode.** Marker and commander-tag GUIDs resolve to names
  (v0.3.10), and ground-placed squad markers come through with their positions (v0.3.11), which
  is what lets a consumer draw them on a replay map at all.
- **Account names lost a leading colon.** arcdps prefixes account names with `:`; axilog now
  strips it, so `":Player.1234"` no longer has to be cleaned up by every consumer independently
  (v0.3.7).
- **The release pipeline checks every version site before publishing, not after.** A stale
  `index.js` literal shipped to npm in v0.3.12 and was reported after it was unfixable; the
  pre-publish gate exists so that specific failure cannot recur.

## v0.3.6 — 2026-08-17

**The native container now carries the log's `t0` as `encounter.log_start_ms`.** Two fields in
the 1.0 document are deliberately NOT log-relative — `markers[].time_ms` and
`entities[].commander.segments` — because both are raw arcdps event times and clipping them into
the fight window would destroy real information. Their doc comments told a consumer to "rebase by
the log's `t0`", but nothing in the container was that `t0`, so from JSON alone the rebase was
impossible: arcdps session time has no fixed origin, which left both fields incomparable against
`duration_ms`, against each other across logs, and against anything else. On the committed fixture
the commander's segments read `[[33847418, 33847418], [33847418, 33896600]]` against a
`duration_ms` of `49285` — nothing in those numbers says which base they are in.

`encounter.log_start_ms` is that origin, sourced from `RawLog::log_start_ms` via a new
`Encounter::log_start_ms`. Purely additive, so 1.0 stays frozen and no existing field changes
meaning. The rebase is still left to the consumer rather than done at the serialization boundary,
because a commander tag held before the log's first event rebases negative and `u64` cannot carry
that — clamping here would silently lose data the consumer can represent correctly.
`v1_shape::the_two_session_time_fields_rebase_into_the_fight_by_log_start_ms` asserts the round
trip closes on the real fixture rather than arguing it in prose.

## v0.3.5 — 2026-08-17

**Native map geometry — `encounter.map_id` and `blocks.replay.tracks.arena`.** The native
format carried replay positions as raw world (game-inch) coordinates and nothing to plot them
with: no map id, no projection. The only place the per-map world rect existed on the way out was
`analysis::ei_replay::MapTransform`, i.e. inside the EI compatibility adapter — so a consumer
reading native could not draw a map without also parsing ei-json, or without re-transcribing
`wvw::maps::WVW_MAPS` into its own codebase and owning the drift.

Both are now emitted natively. `encounter.map_id` is the raw `CBTS_MAPID` value the `map`
display name is derived from, present with or without `--replay`, for consumers joining against
their own map assets. `blocks.replay.tracks.arena` carries the arena image's native size and URL
plus the world rect it covers, so world → pixel is a four-line formula the consumer can apply at
any canvas size. Nothing is pre-rounded or pre-rescaled: GW2EI's `combatReplayMetaData` squeezes
`sizes` to a 750px maximum dimension and rounds `inchToPixel` to three decimals, both artifacts of
its renderer, and both derivable from `arena` rather than the reverse. Scaling `arena` to EI's own
canvas reproduces EI's pixel on all five mapped ids, asserted against `MapTransform` itself
(`arena_tests::projection_reproduces_gw2eis_transform_on_every_map`) rather than argued in prose.

`arena` is omitted for a map id with no hand-authored arena image; the consumer then has only
`bounds`, which is the union of the observed positions rather than a fixed frame and is therefore
not comparable across logs.

**1.0 is frozen.** `docs/NATIVE-FORMAT.md`'s compatibility rules were explicitly suspended while
the format had no external consumer, with the suspension written to end "the moment one does". It
has: axibridge reads the native document in production as of its unit-2 cutover. Renames,
removals, retypes and meaning changes now require a major bump, gated by the key-set golden. This
release's additions are additive — nine new keys, none removed.

## v0.3.4 — 2026-08-16

**MSDELAY — the instant-cast server delay constant.** `SERVER_DELAY` was 150 ms; arcdps' own
figure is 10 ms. The two casts the wider window had been inventing were both spurious, so the
per-skill absolute error against the rotation golden went 54 → 52 and skills 56873 and 78358 went
from one cast over the golden to exact. Instant-cast coverage reads 338/364 rather than 340/364
for the same reason: fewer casts, none of them real losses.

Also in this release: the Windows `LNK1201` link failure (the CLI binary and the Python cdylib were
both named `axilog`, so their PDBs collided), and the 0.3.3 lockfile refresh.

## v0.3.3 — 2026-08-16

The native output format program, end to end. **Container 1.0** — six top-level keys, an
`entities[]` roster with roles and deterministic ids, referenced-ids-only `catalogs`, gated
`blocks`, honest `coverage` states and a raw/RLE series envelope — emitted from `--format json` and
both SDKs, with the legacy report proven to reproject losslessly out of it. **Phase A** absorbed the
EI side channel into those blocks (`dist_outcomes`, `healing_detail`, `boon_states`,
`target_conditions`, enemy per-skill damage and outgoing series, minions, health percents), which
let `ei-json` be rendered from the native report alone and `EiInputs` be deleted; `--all` and the
consumer-parse-cost benchmark landed with it. **Phase B** closed the gaps only native can close: the
23-field per-target split (hit quality, missed/evaded/blocked/invulned, applied CC), `distToCom` and
`stackDist` computed engine-side, commander-tag segments, `dc` despawn intervals, and the log-start
anchor centralised across its 16 call sites. **Phase C** shipped two generated icon catalogs —
4,656 skills from the GW2 API (plus `autoAttack` from `slot == "Weapon_1"`) and 2,267 buffs from
GW2EI's own table.

**MOBJ — WvW objective ownership.** Objective ownership timelines and shard ids parsed off the
encounter and emitted in both formats.

**MPROC / MCAST — instant casts.** GW2EI's `InstantCastFinder` machinery ported, a
565-of-649 catalog machine-extracted from the C# sources, the five `skillMap` proc/instant flags
emitted, arcdps effect events decoded across all three generations to feed the effect-keyed
finders, and instant casts merged with weapon swaps into the rotation per `InitCastEvents`.
Calibration: animated casts exact (1,222/1,222), weapon swaps exact (134/134), instant casts
bounded at 92.9%.

**Replay extras.** Glider, transformation and gadget capture. Both SDK type stubs were re-synced
with the 1.0 container and are now guarded in CI against the key-set golden. 1,069 tests.

## v0.3.2 — 2026-08-10

Enemy `profession`/`elite_spec` carried through to the enemy roster and declared in the Node types;
three CI failures fixed; the README rewritten from 778 lines to 232, with the deep reference moved
into `docs/`.

## v0.3.1 — 2026-08-10

**MSMALL — the deferred accuracy tail.** `HealingLogic` for Regeneration (GW2EI's only
`HealingLogic` buff) plus boon-generation `wasted` in `selfBuffs`/`groupBuffs`/`squadBuffs`,
including waste-only sources — this closed the last half-open axibridge audit row. `statsAll[0].
saved`/`timeSaved`/`wasted`/`timeWasted`, exact on 44/44 accounts, which turned out not to need the
`InstantCastEvent` pipeline; the ties-to-even fix behind it also took per-cast `timeGained` to
exactly 0 delta across all 10,878 local-capture casts. Presence tolerance tightened 2.0pp → 0.05pp
with the export's 3-decimal floor named. Breakbar damage excluded from down contribution (the
participation carve-out kept). `LazySeq` given a real take-once `debug_assert`; the Node
`index.d.ts` made regen-clean and guarded in CI.

**MROSTER — curate the `ei-json` `targets[]` roster.** `targets[]` was every enemy agent the log
enumerated (624 on the real capture) against the 57 GW2EI's WvW logic exposes. Curated to GW2EI's
own rule — enemy players only (`WvWLogic.cs:325-375`) — leaving 71. A correctness fix and a large
free performance win, because nine per-player arrays are positionally joined to `targets[]`:
`ei-json` flagless −71.1%, `--timeseries` −86.2%, matched axibridge surface −82.6% and 2.60 s →
1.70 s on the real log. Native `--format json` and `--format html` byte-identical before and after.

**MINSTID — regroup enemy players by instid.** `wvw::dedupe_enemy_players` now keys on `InstID`,
GW2EI's own non-squad rule (`AgentManipulationHelper.cs:467-474`), instead of the account that WvW
anonymization leaves empty. Native `enemies[]` 140 → 125 rows (71 → 56 enemy players), `ei-json`
`targets[]` 71 → 56 over EI's exact 56 instids, and the damage-mitigation `min` mean-of-minima
residual 16/206 → 0/206. Every merged row was verified to be the sum/union of its parts; the
instid-joined calibrations widened from 43 targets to all 56, which exposed 3 pre-existing
damage-credit divergences (allowlisted and diagnosed in `meigap2_ei_golden`).

## v0.3.0 — 2026-08-10

**MEIGAP — `ei-json` adapter gap closure for axibridge.** The axibridge cutover audit found 30 of
118 read fields blank under `ei-json`. Closed the per-player generation-attribution arrays
(`selfBuffs`/`groupBuffs`/`squadBuffs`), `buffUptimes[].states`/`.statesPerSource`, incoming
CC/strips/`boonStripsTime`, the per-target offensive split in `statsTargets`, the enemy-side
`targets[]` mirrors, the healing/barrier detail, `minions[]` and `guildID`.

**MEIGAP2 — the six open-cheap audit rows.** Player-side distribution outcome columns,
`healthPercents`, `instanceID`, `boonsStates`/`boonsAppliedCount`, `targets[].dpsAll[0].damage` and
`dpsAll[0].breakbarDamage`.

**MSTREAM — streaming `ei-json` serialization.** Stream the document instead of materializing the
whole `serde_json::Value` tree: peak RSS −95% (20× lower), output verified byte-identical across 96
flag/output combinations. This flipped the one column Elite Insights still won.

## v0.2.0 — 2026-08-09

**M15 — combat-replay positions in EI's shape.** A second, independent fixed-rate engine
(`analysis::ei_replay`) emitting `combatReplayData.{positions, orientations, dc, iconURL}` and the
top-level `combatReplayMetaData`, 100% f32-*text*-exact on both eras (37/37 and 44/44 players,
50,999 samples); unified 5-map geometry table and 45-icon table, machine-diffed against GW2EI.
`wvWMapData` objective capture left as a documented gap.

**MCONDCAT — condition-skill-id classification catalog.** Reproduced
`SkillEvent.ConditionDamageBased(log)` exactly via the complete 14-id `Buff.BuffClassification.
Condition` catalog instead of the old "buff == 1 and not life-leech" approximation, adding the
fourth `HitKind` bucket both modules had misclassified. Closed the empirically-confirmed post-era
gap (up to 51.4% relative divergence on `powerDamageTakenCount`); every previously report-only
golden check is now hard-exact on all 44 accounts of a real post-era capture.

**M16 — damage modifiers.** A GW2EI-cited attribution engine (10 gain computers) over a
205-definition catalog regenerable from GW2EI source, emitted behind `--modifiers`; 69 of the
reference export's 75 ids covered, `damageModMap` 69/69 character-identical.

**MBUFFSIM — buff-simulator stacking fidelity.** Isolate-first diagnosis overturned the premise:
the simulator was faithful; the real defects were two missing event-pipeline rules
(`BuffRemoveSingleEvent.OverstackOrNaturalEnd` and the `StackingConditionalLoss` `RemovedDuration`
band aid). Stability allowlist 7 → 0, average-stack tolerance 0.05 → 0.005, damage-modifier rows
682 → 779 exact, 0 previously-exact cells disturbed.

**MATTRIB — orphaned-instid attribution repair.** GW2EI's `CompleteAgents` repair transcribed
exactly (two probe points at ±300 ms, *not* a widened window) into `decode_raw`. Also root-caused
and fixed M16's residual: a self-damage filter on the incoming modifier pool GW2EI does not have.
Modifier rows 792/958 exact, every denominator residual pinned at 0.0.

## v0.1.1 — 2026-08-09

**M13 — hit quality and defenses.** Outgoing `statsAll` hit-quality (20 fields, exact vs EI) and
incoming defenses (block/evade/dodge/miss/interrupt/invuln counts plus the
strike/power/condition/life-leech/barrier/breakbar damage-taken breakdown), `ei-json` mapping and
`--view defense`. Surpasses EI on one field: the true life-leech count, which EI's own verified bug
zeroes.

**M14 — rotation and `skillMap`.** Per-player cast tracking (an `AnimatedCastEvent`-pipeline subset,
opt-in `--rotation`, cast count exact vs EI), a best-effort always-on `skillMap` scoped to
referenced skill ids, extended `is_swap`, `ei-json` mapping and `--view rotation`. Closed the last
axibridge-flagged Tier-1 analysis gap.

**MPERF — performance.** Criterion bench harness and CI job; `InstidRegistry` built once (11 full-log
builds → 1); shared `BoonInputs`; time-ordered contribution index; flat-`Vec` registry; healing gate
hoist. Fixture pipeline 50.5 → 28.9 ms, real 583k-event log 325.5 → 174.5 ms (`analyze` 2.63×).
Output verified byte-identical to pre-MPERF `main` across 30/30 surfaces.

**MPUB — registry publishing.** npm `@axiapps/axilog` (plus 5 platform packages) and PyPI `axilog`
both live, install-smoke verified from the public registries. PyPI uses trusted publishing (OIDC);
npm uses an `NPM_TOKEN` secret in `release.yml`. Both idempotent; future releases publish to both
automatically on tag push.

## v0.1.0 — 2026-08-09

The first release: 22 assets (5 CLI binaries + checksums, 6 npm tarballs, 4 wheels + an sdist).

**M11 (done):** the arcdps-methodology contribution family (`downs_contribution`/`downed_by`,
schema 0.1 → 0.2) — a health-anchored attribution window, max(last-≥99%-health − 2000 ms, log start,
prev-down + 2100 ms reset), with four stats (damage/CC/strips/movement-impairing) in both
directions, replacing the retired M1-era 10 s-window approximation. Plus the axibridge Tier-1
surface (`activeTimes`, `combatReplayData.{start,end,down,dead}`).

**M12 (done):** per-skill damage distribution (`totalDamageDist` exact vs EI) behind
`--skill-damage`, per-second cumulative series (`damage1S`/`targetDamage1S`/`damageTaken1S`) and
`dpsTargets` behind `--timeseries`, the `ei-json` mapping for all of it, and matching SDK options.

**M1 (done):** EVTC/zevtc decode, agent/skill resolution, WvW team/friend-foe resolution, damage +
DPS, downs/kills/deaths/down-contribution, CC + per-second timeline, native JSON schema, CLI
(`parse` with `json`/`table`/`csv`/`ei-json`), EI-compat adapter, golden parity test + CI.

**M2 (done):** real elite-spec profession naming, real team IDs from the log itself (`CBTS_WVWTEAMS`)
with a static fallback table, `CBTS_IDTOGUID` content-GUID decoding (teams now, skill/species
retained for M3), CC/stun-break metrics from real `CROWD_CONTROL`/`CBTS_STUNBREAK` events, enemy
relog dedupe, time-aware pet-damage/CC attribution across instid reuse, `axilog anonymize` +
PII-safe committed golden fixture (CI now runs real parity checks, not skip-and-pass), EI adapter
`statsAll` CC fields, squad markers (`CBTS_MARKER`) + commander-tag colour/variant + tick-rate
telemetry (`CBTS_TICK`) — native-schema-only.

**M3 (done):** the 12 tracked boons' stack-count timelines, uptime/presence/average-stacks, and
self/group/squad generation attribution (calibrated exact-to-near-exact vs. EI, see
[`docs/EI-PARITY.md`](EI-PARITY.md)); condi-cleanse/boon-strip/resurrect support stats
(calibrated exact vs. EI, no allowlist); exposed in the native schema (`players[].boons[]`,
`players[].support`), the EI adapter
(`buffMap`, `buffUptimes[]`, extended `support[0]`), and two new CLI table views (`--view
support`/`--view boons`).

**M4 (done):** post-`20260501` (buff-statechange-rework) log support — era-gated boon/support/CC
extraction (dedicated `BUFF_APPLY`/`BUFF_CHANGE`/`BUFF_REMOVE_SINGLE`/`BUFF_REMOVE_ALL`
statechanges, `ANIMATION_START`-gated resurrect detection, `buff == 1` CC rows), verified by
construction against GW2EI source + synthetic era-equivalence tests (no real post-rework capture
existed yet); downgraded the M3-era unconditional post-rework warning to fire only on genuinely
zero extracted buff events; added `tests/postrework_golden.rs`, a real-capture calibration hook
that activates automatically the moment a `fixtures/local/wvw-postrework.zevtc` fixture exists —
see [`docs/EI-PARITY.md`](EI-PARITY.md#supported-log-eras).

**M5 (done):** Node SDK (`crates/axilog-node`, `@axiapps/axilog`) — napi-rs native addon exporting
`parseFile`/`parseBuffer`/`parseFileEi`/`anonymizeFile` over the same decode → resolve → analyze →
build_report pipeline the CLI drives (no reimplementation, no JSON-over-subprocess); hand-maintained
TypeScript types (`types.d.ts`) for the native schema, patched into the generated `index.d.ts`; a
`node --test` suite covering all four exports plus a dual-path parity test against the CLI's own
`--format json` output; CI builds the addon on Linux/Windows/macOS and runs the node test suite on
Linux (see `.github/workflows/ci.yml`). npm publishing was deferred to MPUB.

**M6 (done):** Python SDK (`crates/axilog-py`, package `axilog`) — PyO3 native extension module
(`abi3-py39`) exporting `parse_file`/`parse_bytes`/`parse_file_ei`/`anonymize_file` over the same
decode → resolve → analyze → build_report pipeline the CLI and Node SDK drive (no
reimplementation); hand-maintained typed stubs (`axilog.pyi` + `py.typed`) for the native schema,
auto-bundled into the wheel by maturin; a stdlib `unittest` suite covering all four exports plus a
CLI-parity test against the CLI's own `--format json` output; CI builds the extension on
Linux/Windows/macOS (`maturin build`) and runs `maturin develop` + the unittest suite on Linux (see
`.github/workflows/ci.yml`). PyPI publishing was deferred to MPUB.

**M7 (done):** self-contained HTML report (`crates/axilog-html`, `axilog parse --format html`) —
dark-theme (light-mode toggle) single-file document, zero external requests, built from
`include_str!`-inlined `report.css`/`report.js` assets around the embedded `Report` JSON; header
(map/duration/recorder/commander/warnings/team chips); sortable Damage/Support/Boons tabs (keyboard-
accessible tab bar and column-sort buttons, `aria-sort` on the `<th>` per WAI-ARIA, squad-totals
footer row, muted non-squad rows, boon generation-mode self/group/squad toggle); an inline responsive
SVG damage timeline (squad-damage area/line, downs-on-the-line markers, normalized CC-applied bar
overlay, mm:ss/k-format axes) built by pure, node-tested path-generation functions
(`buildTimelinePaths`); an XSS contract (log-derived strings via `textContent` only, JSON escaped
`<`-safe for inline `<script>` embedding) with regression tests for both halves; a golden structural
test against the real committed fixture (calibrated squad-damage/support sums, all view/timeline
containers, byte-for-byte determinism, size budgets: <250KB total report, <50KB combined raw CSS+JS).
`-o/--output FILE` (any `--format`, not just html) added to the CLI alongside it.

**M8 (done):** tag-triggered release pipeline (`.github/workflows/release.yml`, `v*` tags) — CLI
binaries for all 5 targets, `@axiapps/axilog` npm main + platform packages (all 5), and `axilog`
Python wheels (abi3, 4 platforms) + sdist, all attached to one GitHub Release with a consolidated
`SHA256SUMS`; a version single-source guard (`scripts/check-versions.sh`, wired into `ci.yml`)
keeps `Cargo.toml`/`package.json`/npm platform packages/`pyproject.toml` from drifting apart, plus
a tag==Cargo-version guard (`scripts/check-tag-version.sh`) before every release; `npm publish`/
`twine upload` are wired in but gated on `NPM_TOKEN`/`PYPI_TOKEN` repository secrets being
configured (log-skip otherwise — the Release itself, with every artifact attached, is created
either way) and on the triggering event being a real tag push, never a `workflow_dispatch` dry
run. See [`RELEASING.md`](../RELEASING.md) for the full flow.

**M9 (done):** animated combat replay — `axilog_core::analysis::replay::build_replay` decodes
`CBTS_POSITION`/`CBTS_VELOCITY`/`CBTS_FACING` packed-float payloads (ordinals/layout verified
against the arcdps README and GW2EI's `MovementEvent` source) into per-squad-player and
per-enemy-player-representative position tracks, downsampled to a 300ms grid (matching GW2EI's own
combat-replay polling) with linear interpolation between bracketing samples, plus down/dead
intervals from existing event analysis — calibrated to ≥95% of samples within 1.0 map-pixel of
GW2EI's exported `combatReplayData` on both golden fixtures (in practice 99.77–100%, see
`crates/axilog-core/tests/replay_golden.rs`); an opt-in `replay: Option<ReplayOut>` schema block
(`axilog-schema`) wired through `axilog parse --replay` (json/html) and both SDKs
(`replay`/`replay=False` params, additive/back-compat); the HTML report's animated **Replay tab**
— SVG stage, play/pause/scrub/speed controls, pure node-tested
interpolation (`positionsAt`/`replayViewBox`/`isDownAt`/`isDeadAt`), rendered only when `--replay`
data is present. Size gates: replay-enabled reports <600KB, combined raw CSS+JS <60KB (raised from
M7's 50KB — controller-authorized, the animated stage/controls needed the extra headroom).

**M10 (done):** arcdps healing-extension stats (`players[].healing`: `healing_out_total`/
`healing_out_allies`/`healing_out_self`/`barrier_out`/`downed_healing_out`), calibrated exact
(`healing_out_self`/`downed_healing_out`, 41/41 accounts) to near-exact (`healing_out_total`/
`healing_out_allies` within 0.68%/0.71% squad-wide) against EI — except `barrier_out`, held to an
explicitly authorized wider 8.0% squad-wide tolerance (a single repeating-skill peer-report
cluster this project's byte-level replication of GW2EI's `SanitizeForSrc` rule can't perfectly
reconstruct without also replicating GW2EI's internal per-agent-lifetime identity tracking — see
`axilog_core::analysis::healing`'s module doc for the full trace); omitted entirely (not a
`null`/all-zero block) when the log carries no healing-extension data, a real "no data" signal
surfaced via a `Report.warnings` entry; new CLI `--view healing`. Opt-in missile (projectile)
analytics (`--missiles`, native-only): per-squad-player `fired`/`hit`/`denied`/
`reflected_at_self` plus a squad-wide `incoming_fired`/`incoming_denied` defensive rollup —
deliberately honest about its scope: the arcdps wire format carries no blocked/reflected/
destroyed reason code, so `denied` is one undifferentiated bucket, and there is no per-player
"who denied this" credit anywhere (only the aggregate `squad.incoming_denied`); `missiles.
players[]` entries carry `account` so they join back to `players[]` without needing `--replay`
too. A combat-participant enemy filter (`Report.enemies`, and the HTML team chips that read it)
now excludes NPC/gadget agents the squad never interacted with (no damage/CC either direction) —
a real WvW log enumerates every nearby lootable/tactivator/chest as an "enemy", most of which are
never actually part of the fight. (`ei-json`'s `targets[]`/`statsTargets[]` were left on the full
unfiltered roster at the time; MROSTER later curated them to GW2EI's own WvW rule instead — the two
surfaces are now independent filters over the same enemy list, see `Report::ei_targets`.) Team ids
(`TeamOut.team_id` and the model/analysis layers feeding it) widened `u16` → `u32`, removing a
truncating cast on dynamic `CBTS_WVWTEAMS` ids (future-proofing; no real fixture currently has an
id large enough for the truncation to have mattered).

---

For what is queued, parked or in flight after v0.3.1 — PvE encounter logic, `wvWMapData` objectives,
HTML report extras — see [`docs/ROADMAP.md`](ROADMAP.md).
