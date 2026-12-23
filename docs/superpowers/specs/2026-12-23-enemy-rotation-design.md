# Enemy rotation (`targets[].rotation`) — design

Date: 2026-12-23. Size: small change.

## Why

A third-party tool (SparkyBot) wants to switch from Elite Insights to axilog. Its Enemy Intel
and replay features need enemy players' skill casts with timestamps. EI emits them under
`targets[].rotation`. axilog emits `rotation` for squad players only, so enemy casts are
missing. This is an EI parity gap that `docs/EI-PARITY.md` doesn't record.

## Goals

- Enemy players get the same `rotation` EI gives them, in EI's shape:
  `targets[].rotation = [{ id, skills: [{ castTime, duration, timeGained, quickness }] }]`.
- The native `blocks.rotation.by_entity` carries enemy-player entities too.
- Same opt-in gate as player rotation: `--rotation` / `--all` / SDK `rotation: true`.
- Calibrated against a real EI export, with the result written down in `EI-PARITY.md`.

## Non-goals

- NPC, gadget or structure targets. Enemy players only.
- New fields or a new block. Use EI's existing shape only.
- Enemy aftercast stats (saved/wasted). Those stay player-only.
- Fixing what arcdps doesn't record. Pre-rework logs have no enemy cast-start rows, and
  post-rework logs have no enemy stop rows. Output reflects what the log contains.

## Approaches

1. **Reuse the three existing cast families for enemies (picked).** Run `rotation::animated`,
   the shared instant-cast finder output, and the weapon-swap merge over the enemy players.
   Fold them with `enemy_addr_to_rep`, the same fold every other enemy pass uses. This adds
   one more consumer of the instant-cast pass instead of a second scan. Cast math is
   identical to the player side, so it matches EI's own single pipeline.
2. A separate enemy-only cast block. Rejected: consumers would need new code, and it drifts
   from EI's shape.
3. Animated casts only for enemies. Rejected: on pre-rework logs that would be empty, while
   EI shows instant casts and weapon swaps there.

## Design

- `axilog-core`:
  - Generalise `rotation::animated` / `rotation::build` to take any addr→rep map. They
    already do; the only change is the caller.
  - Check that the instant-cast finder context doesn't depend on squad membership. Where a
    finder check is squad-specific, follow EI, which runs finders for every actor.
  - Compute an enemy rotation map, keyed by enemy rep, into `Metrics` (e.g.
    `enemy_rotation`), behind the same gate.
- Schema: enemy entities get a `RotationEntity` with `casts: Some(..)` when gated on. The
  always-on aftercast half is player-only and stays at its default for enemies.
- `axilog-ei`: when the target's entity has a rotation with `casts`, emit
  `targets[].rotation` the same way `players[].rotation` does (`lib.rs:2138`). The key is
  omitted when the gate is off.
- Docs: add an `EI-PARITY.md` row with the calibration numbers, plus a CHANGELOG entry.

## Calibration

- Local, gitignored `fixtures/local/wvw-postrework.{zevtc,ei.json}` (EI 3.27, arcdps
  20260718): 51 of 56 enemy players with casts, 897 casts. Target: per-enemy cast count
  matches EI exactly, joined on `instanceID`. Explain any gaps in the parity doc.
- Committed `fixtures/wvw-small.anon.zevtc` (pre-rework): there is no EI targets data in the
  repo. Assert in a test that enemies get rotations (instants + swaps) and that NPC targets
  don't.

## Left to the builder

- The exact `Metrics` field name and where in `analysis::mod` the enemy pass runs.
- How to join enemies to EI in the calibration test (`instanceID` vs name + profession).
