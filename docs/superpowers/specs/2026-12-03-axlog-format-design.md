# `.axlog`: our own combat log format

Status: design, awaiting approval · 2026-12-03 · darkharasho

## Why

We own the whole pipeline: axidps captures, axilog parses, axibridge aggregates. axidps
still writes an imitation of arcdps's `.zevtc`, so facts it knows for certain get dropped
or squeezed into 64-byte rows, and then axilog and axibridge guess them back. Examples:
squad and subgroup changes, roles, fight name, why a fight started or ended, real agent
stats, and who the recorder is.

We also pay for that format on every read. `decode_raw` (zip inflate plus event decode)
is about 43% of axilog's pipeline on a real log: 75 of 174 ms on a 7.6 MB zip / 37.5 MB
inflated / 583k-event log (`docs/BENCHMARKS.md:378-388`).

The goal is one format of our own that carries what we actually know and reads fast. Every
tool that only knows arcdps (Elite Insights, dps.report, uploaders) keeps working
unchanged.

## Goals

- axidps writes `<stem>.axlog` next to every `<stem>_axidps.zevtc`, from the same capture.
- axilog reads `.axlog` through the same entry points as `.zevtc`, detecting the format by
  its magic bytes, and produces identical analysis for everything both formats carry.
- Facts that `.zevtc` can't hold arrive as facts, not guesses:
  - roster and subgroups over time;
  - roles and commander;
  - fight name;
  - start and end reasons;
  - recorder identity and versions;
  - real agent stats;
  - boon source skill (see `BUFS`);
  - revives beyond hand revives (hand revives are already in `EVNT`; see `REVV`);
  - real team ids.
- Decode is clearly faster than `.zevtc`. Target: at most half of today's `decode_raw` time
  on the benchmark's real log.
- `.axlog` replaces axidps's `.axilog` summary file, so there is one companion file instead
  of two.
- axibridge parses the `.axlog` when one exists. It still uploads the `.zevtc` to dps.report.

## Non-goals

- **Writing during the fight.** axidps holds the fight in memory and builds everything when
  it ends (`processor::Fight`, `assemble::build_log`). Streaming `.axlog` to disk mid-fight,
  for crash safety or live reading, is a later revision. The section layout below leaves
  room for it. The opt-in `.axrec` recorder already covers raw capture for debugging.
- **Dropping `.zevtc`.** It stays a full, standalone arcdps-compatible log.
- **Merging logs from several recorders** (multibox / multi-POV de-duplication). Recorder
  identity and the fight id make this possible later; it is not part of this work.
- **Changing ei-json output.** New facts go into the native report only.
- **A Python SDK or CLI ei-json path for `.axlog` beyond format detection.** Detection must
  work everywhere; nothing more is required.

## Anti-goals (failure even if it "works")

- `.axlog` and `.zevtc` of the same fight disagree about anything both contain.
- A `.zevtc` parse changes in any way because `.axlog` exists.
- A new fact silently overrides something analysis computes today without a test showing
  the before and after.
- The format can't evolve without breaking old readers, or old files can't be read by new
  readers.

## Constraints found in the code

- **axilog's analysis reads raw arcdps events, not just the resolved model.**
  `analysis::analyze(enc, raw)` and about 40 analysis files consume `&RawLog`: statechange
  codes, instance ids, iff, extension rows, and `header.build` gates. So a second reader
  must produce a `RawLog` (`evtc/mod.rs:47`) identical to the one the `.zevtc` would give.
  It cannot just fill in `Encounter`.
- **Build-date gates are string comparisons on `header.build`** (`header.rs:30,44,58`).
  `.axlog` must carry the same arcdps-equivalent build string that axidps writes into the
  `.zevtc` (`assemble.rs:45`).
- **Container detection is by magic** in `inflate_zevtc` (`container.rs:9-24`): `EVTC` raw,
  `PK` zip, anything else is tried as bare deflate. The py, cli and node-ei paths call
  `decode_raw` / `inflate_zevtc` directly, so dispatch has to live in `decode_raw` (or
  below it), not only in `axilog-api`.
- **axidps already depends on `axilog-core`** by git rev (`axidps-core/Cargo.toml:11`). A
  format crate in the axilog workspace can be shared the same way.
- **One encode point exists in axidps:** `main.rs:812-819` on the writer thread, with both
  `fight` and `registry` in scope. `build_log_report` makes the `Log`, `write_fight` writes
  it, and `write_axilog` writes the summary beside it. The sidecar-order fix (branch
  `fix/sidecar-before-log`) already writes the companion file before the `.zevtc` rename.
- **Today's compression crates:** `flate2` (both repos) and `zip` (axidps). No zstd.
- **Native report versioning** (`docs/NATIVE-FORMAT.md:1237-1262`): additions only within a
  major version, absent optional fields are omitted, and a key-set golden test enforces it.
  `.axlog` copies that discipline.

## Approaches considered

- **A. Extend the AXID block inside `.zevtc`** (revision 3 with the new facts). Every copy
  of the log carries our data, including dps.report uploads. But we stay inside 64-byte
  rows and deflate, so decode can't get faster.
- **B. Our own `.axlog` next to `.zevtc`, built from the same capture.** Picked by
  darkharasho. It's the only option with both a real place for facts and a faster read,
  and it breaks no existing tool. Costs: two files per fight, and the two writers have to
  stay consistent.
- **C. `.axlog` only, with `.zevtc` exported on demand.** This breaks every tool watching
  the arcdps folder and every axidps user without axibridge. Avoiding that means always
  exporting, which is B with extra steps.

## Design

### Shape: the arcdps event stream, stored well, plus facts

The core of `.axlog` is the same agents, skills and events the `.zevtc` holds, as
`axidps_evtc::model::Log`. They are stored as compressed columns instead of 64-byte rows.
Next to them sit typed fact sections that `.zevtc` can't hold.

Why this split:
- Analysis needs a `RawLog`. Storing the arcdps-level event content means axilog's reader
  is a mechanical decode, not a second reimplementation of axidps's assembly logic. That
  logic is about 2000 lines in `assemble.rs`, and two copies would drift.
- "Same fight, same answer" becomes testable byte-for-byte: `decode(.axlog).raw ==
  decode(.zevtc).raw`.
- Facts are added beside the stream, never patched into it. A `.zevtc` parse can't be
  affected by them.

### Container

```
magic      "AXLOG\0\r\n"           8 bytes (catches text-mode corruption)
version    u16 major, u16 minor    format contract version, independent of producer version
flags      u32                     reserved, 0
directory  u32 count, then per section:
             id u32 (fourcc), codec u8 (0 = none, 1 = zstd),
             offset u64, stored_len u64, raw_len u64, crc32c u32 (of stored bytes)
sections   ...
```

- **Integers** are little-endian.
- **Table sections** (`AGNT`, `SQAD`, ...) start with a column directory (name, type).
  Readers ignore unknown columns, so adding a column is a minor bump, like adding a
  section.
- **Section ids** are fourcc codes. Readers skip ids they don't know, so new sections are a
  minor version bump. Removing a section or changing its meaning needs a major bump.
- **Each section is compressed on its own.** A reader that only needs the summary (axidps's
  past-fights list, or an axibridge index) reads the directory and one small section,
  without decompressing events.
- **Checksums** are per section: a corrupt section fails with a clear error naming it.
- **Writes are atomic** (write to `.tmp`, sync, rename), and the file is complete before the
  `.zevtc` rename (see "axidps" below).

### Sections (v1.0)

| Id | Contents | Replaces / feeds |
|---|---|---|
| `META` | Fight id, recorder, versions, build string, timing, reasons, name, map, drop count | AXID versions/drops rows, summary line |
| `AGNT` | Agent table: arcdps fields plus real identity | `.zevtc` agent table |
| `SKIL` | Skill table: id and name | `.zevtc` skill table |
| `EVNT` | Event columns, the exact content of `.zevtc` events | `.zevtc` event rows |
| `SQAD` | Roster timeline: join, leave, subgroup, role, commander, ready check | squad guesses in axilog/axibridge |
| `BUFS` | Not written. Reserved for the boon source skill per buff application. The game's buff-apply message (0x2e0), which axidps's capture fully decodes, has no source-skill field: the game builds the instance from the buff's own definition. Reverse-engineered (2026-12-05): that message is the only way the client ever creates a buff instance, so the client never learns the source skill and there is nothing to capture. Guessing from same-moment strikes matched exactly one skill for only 7–22% of boons, so it stays unwritten | (new) |
| `REVV` | Not written. Hand revives (reviver, target, start, end, end site) are already in `EVNT` and reported as the native `revives` list. Reserved for causes `EVNT` lacks. Measured on 988 squad stand-ups in real axidps logs (2026-12-05): hand revive 14%, rally (an enemy the downed player damaged in the last 10 s went down or died within 300 ms before) about 20%, three or more getting up together 4%, and 62% with no cause visible in `EVNT`. Lead: the client receives a per-character behavior signal `BehaviorSrvSignalResurrect` with fields `signal`, `resurrectType`, `fromSnapshot` (schema beside `BehaviorSrvSignalDowned`/`Death`/`Damage`), so the cause appears to reach the client. Capturing it and learning what each `resurrectType` value means needs in-game testing | `reviveDerivation.ts` heuristics, via native `revives` |
| `TRGT` | Recorder's target changes (protocol `Event::Target`) | (new; dropped today) |
| `STAT` | Players' attributes over the fight: `CoreStats` (level plus 12) and `GearAttrs` (both equipment sets), per agent address, at fight start plus changes | (new; dropped today) |
| `VIEW` | axidps live-meter view (today's `LogView`) | `.axilog` summary file |

Field details:

- **`META`**: small; encoded as JSON or a fixed struct (builder's call).
  - fight id: a random 128-bit id, also written into the `.zevtc` (see "Pairing");
  - recorder: account, character, axidps core / DLL / protocol versions;
  - the arcdps-equivalent build string and revision;
  - `boss_id`;
  - map id and name;
  - start and end unix ms;
  - start reason and end reason, from `LogControl` / `DiscardReason` / map exit / regroup
    timeout;
  - fight name, from `fight_name.rs`;
  - dropped ring events;
  - `pov` instance id.
- **`AGNT`**: every `RawAgent` field (so the `RawLog` can be rebuilt exactly), plus:
  - full account and character names **for squad members only**. Non-squad players
    (allies and enemies) keep the same rank-title / spec placeholder the `.zevtc` uses
    (`assemble.rs:178-195`); their real names are never written to `.axlog`
    (darkharasho's decision, to keep pug and enemy names out of shared reports);
  - account and guild GUIDs;
  - kind;
  - real game team id;
  - master.

  Agent stats are not in `AGNT`: it is an exact image of the EVTC agent table (rendering it
  back gives the original bytes, and a `.zevtc` and its `.axlog` decode to the same `AGNT`),
  and stats change during a fight, which needs a time-keyed table. They live in `STAT`.
- **`EVNT`**: one column per `RawEvent` field.
  - **Time** is delta-encoded from the previous event.
  - **Agent addresses** are mapped to indices into `AGNT`.
    *Not done in stage 1.* `src_agent` and `dst_agent` are stored as the raw u64 EVTC values.
    The round trip must be lossless, and in several statechange rows these fields are not
    addresses at all but carry other data, so an index mapping would need an escape for
    every value that is not a known address. Removing or re-encoding `src_agent` /
    `dst_agent` later is a major version bump.
  - **Rarely-set columns** are sparse: a presence bitmap plus values.
    *Measured and rejected in stage 1:* sparse columns made decode slower (expanding them
    back to dense columns cost more than the smaller inflation saved; `docs/BENCHMARKS.md`,
    "`.axlog` decode", attempts 2a and 2b), so the format has no sparse tag.
  - Then each column, or the whole section, is compressed with zstd. The exact column
    grouping is the builder's call, tuned by benchmark.
  - **Extension rows** (healing `0x9c9b3c99`, AXID) are stored as ordinary events, so
    `RawLog` is identical.
- **`SQAD`, `TRGT`, `STAT`** (and `BUFS` and `REVV`, if they are ever written): compact
  typed tables keyed by time and agent. `TRGT` and `STAT` name agents by address (the `addr`
  of their `AGNT` row), never by name, account or guid.
  Weapon swap, jump, teleport and transform are already `.zevtc` statechange rows
  (`casts.rs:470-535`), so they live in `EVNT` only. No second copy anywhere: every fact
  has exactly one home.
  - `BUFS` would refer to `EVNT` rows by row index. It is not written: the buff-apply
    message (0x2e0) carries target, source, buff, instance, duration, level and active, and no
    source skill, and it is the only way the client creates a buff instance (reverse-engineered
    2026-12-05), so no capture can add one. `BUFS` stays reserved and unwritten.
  - darkharasho confirmed axidps will capture real team ids and agent stats; agent stats go
    in `STAT`.
  - `REVV` is not written. A hand revive's reviver, target, start, end and end site are
    already in `EVNT`: the 1066 cast start has `dst` = the downed ally, and the cast end
    carries the duration and arcdps's end site (`result`). A `REVV` table would store those
    facts twice. axilog pairs them into the native `revives` list for `.zevtc` and `.axlog`
    alike. What only a new capture could add is why someone stood up without a hand revive
    (banner, Illusion of Life, signet, rally). Measured on 988 squad stand-ups in real
    axidps logs: hand revive 14%, a rally-shaped kill about 20%, a mass stand-up 4%, and 62%
    with nothing in `EVNT` that explains them. Lead for that capture: the client receives a
    per-character behavior signal, `BehaviorSrvSignalResurrect`, whose schema has the fields
    `signal`, `resurrectType` and `fromSnapshot` (it sits with `BehaviorSrvSignalDowned`,
    `...Death` and `...Damage`). The type's values have no names in the binary, so mapping
    them to banner / Illusion of Life / rally / hand revive needs a capture plus standing up
    each way in game. `REVV` stays reserved for it.
  - If a capture isn't ready when the writer ships, its section is simply absent.
- **`VIEW`**: today's `LogView`, gzip JSON, moved as-is (zstd JSON is fine too). Not
  redesigned here.

### Pairing with `.zevtc`

- **Names:** `X_axidps.zevtc` pairs with `X.axlog`. A `_2` / `_3` collision follows the
  rule the sidecar-order fix already implements (`X_axidps_2.zevtc` with
  `X_axidps_2.axilog` today, so `X_axidps_2.axlog`). Follow that code.
- **Fight id:** the AXID extension gets revision 3, with one more row holding the fight id.
  A `.zevtc` found anywhere (shared, renamed, downloaded from dps.report) can then be
  matched to its `.axlog`. Readers of revision 2 ignore unknown AXID rows.
- **Retiring `.axilog`:** axidps stops writing it. `past_fights.rs` / `LogView::open` read
  `META` plus `VIEW` from `.axlog`. For older fights they still read `.axilog`, and then fall
  back to parsing the `.zevtc`, as now.

### axilog

- **New crate `axlog-format`** in the axilog workspace. It holds the container, the section
  codecs, and both the writer and the reader. Its dependencies are only `zstd`, `crc32c`
  and serde for `META`. It doesn't depend on `axilog-core`; its own plain structs mirror
  `RawLog`. axidps depends on it by git rev, like `axilog-core` today. One crate owning both
  directions is what keeps the writer and reader from drifting.
- **`decode_raw` dispatches on magic:** `AXLOG\0\r\n` goes to the `.axlog` path, and
  everything else goes to the existing `.zevtc` path. Every entry point, including py, cli
  and node-ei, inherits this. The unknown-magic fallback to bare deflate stays for `.zevtc`.
- **`decode_raw` returns the `RawLog` plus `Option<Facts>`** (`META`, rich `AGNT` fields,
  `SQAD`, `TRGT`, `STAT`, and `BUFS` / `REVV` if ever written). The exact signature is the builder's call; the existing
  `decode_raw` can stay as a wrapper that drops facts.
- **Repair:** `repair_orphaned_agents` and guid decoding still run on the rebuilt `RawLog`,
  so the result matches `.zevtc` exactly.
- **Using facts: additive only** (design call, see below). Facts appear in new native-report
  fields and blocks. They never overwrite a field the `.zevtc` path also fills (e.g.
  `entities[].subgroup`, entity names, `kind`), so entity order and ids, and every existing
  value, are identical between the two inputs. Each new consumer lands as its own change
  with tests.
  - The first ones: fight name and start/end reasons into encounter metadata; real subgroup
    timeline and roles into squad output; boon source skill into boon generation by skill.
    Hand revives need no section: they are read from `EVNT` into the native `revives` list.
- **Native report:** new data appears as additive 1.x fields or blocks, with the golden
  key-set updated, per `NATIVE-FORMAT.md`. An `.axlog` report records its input as
  `axilog.input_format: "axlog"` (omitted for `.zevtc`, so `.zevtc` output is unchanged). ei-json is unchanged.
- **Node `parse`** (branch `feat/one-call-parse`) accepts `.axlog` paths and buffers with no
  API change.

### axidps

- **Writing the file:** at `main.rs:812-819`, after `build_log_report`, write the `.axlog`
  from the same `Log`, plus `fight` and `registry` for the facts. Use the
  `write_log_atomic_with` hook from `fix/sidecar-before-log`, so the order becomes:
  1. `.zevtc.tmp`;
  2. `.axlog`;
  3. rename to `.zevtc`.

  If the `.axlog` write fails, report it and still write the `.zevtc`, as the sidecar does
  now.
- **Capture changes**, done separately and each optional for the writer:
  - boon source skill on `BuffApply` (blocked: the message has no such field; see `BUFS`);
  - explicit revive events;
  - keeping `SquadMember` / `SquadGroup` / `ReadyCheck` / `LogControl` and the movement
    events in `Fight`, instead of dropping them at assembly.
- **`.zevtc` output is unchanged** apart from the AXID revision 3 fight-id row. Whether to
  also fill the zeroed agent stats in `.zevtc` (`assemble.rs:208-213`) is a separate
  decision and out of scope here.

### axibridge

- **Which file it parses:** when it sees `X_axidps.zevtc`, it parses `X.axlog` if that file
  exists; otherwise it parses the `.zevtc`. The `.axlog` is always complete before the
  `.zevtc` appears, so no extra waiting is needed.
- **Uploads:** the dps.report upload stays the `.zevtc`.
- **Cache key:** it hashes the file it parsed, so an `.axlog` and a `.zevtc` of the same
  fight cache separately. That's correct, because the `.axlog` result has more in it.
- **Using the new facts:** as they appear in the native report, axibridge stops deriving
  them (`reviveDerivation.ts`, `computePrimaryCommander.ts`, subgroup guesses, `wvwTeams.ts`
  team mapping). Each one keeps its old path for `.zevtc`-only logs.

### Testing

- **Equivalence (the core guarantee):** for every fixture axidps can produce, and for a
  converter run over existing `.zevtc` fixtures, decoding the `.axlog` gives a `RawLog`
  equal to decoding the `.zevtc`, and the native report and ei-json are byte-identical
  apart from additive fact fields and `axilog.input_format`.
- **Converter:** `axlog-format` (or the axilog CLI) can build an `.axlog` from any `.zevtc`
  with no facts. It's used for the equivalence tests and the benchmark corpus, and it's
  handy for users.
- **Round trip:** writer to reader gives identical structs, including every section.
- **Robustness:**
  - unknown section ids are skipped;
  - a truncated file or a bad checksum gives a clear error;
  - an unknown higher minor version still reads;
  - a higher major version is refused with a clear error.
- **Benchmark:** a `decode_axlog` stage in `crates/axilog-cli/benches/pipeline.rs` next to
  `decode_raw`, on the same real log, plus file size against the `.zevtc`.

### Rollout order

1. `axlog-format` crate, converter, decode dispatch and equivalence tests. The format
   exists and is proven before anything writes it.
2. axidps writes `.axlog` with `META` / `AGNT` / `SKIL` / `EVNT` / `VIEW`, retires
   `.axilog`, and adds the AXID revision 3 fight-id row.
3. axibridge prefers `.axlog`.
4. Fact sections and their axilog consumers, one at a time (`SQAD`, then `TRGT` and
   `STAT`), each paired with its axidps capture change and axibridge simplification. Hand
   revives came from `EVNT` instead (native `revives`); `REVV` and `BUFS` wait on the
   reverse-engineering described above.

## Decisions and calls made while writing

- **Facts are additive only** in the native report. Overwriting existing fields when the
  input is `.axlog` would make the same fight report differently by file, and could reorder
  entities (a breaking change per `NATIVE-FORMAT.md`). axibridge moves to each new field
  explicitly.
- **No `MOVE` section.** Movement is already in the event stream; only target changes were
  lost (`TRGT`).
- **`_2` naming** follows the sidecar-order branch's code.
- **Adding columns inside a section** is a minor version bump (column directory per table).

- **Squad-only names** (darkharasho): `.axlog` stores real names only for squad members,
  exactly like `.zevtc`. A test asserts no non-squad real name reaches `AGNT`.

## Left to the builder

- Exact column grouping, sparse encoding and zstd level for `EVNT`, chosen by benchmark
  against the decode target.
- `META` encoding (JSON or fixed binary).
- Signatures for returning facts from decode.
- Whether the converter lives in the CLI or the format crate.
- The exact field lists of `SQAD` / `TRGT` / `STAT` (and `BUFS` / `REVV`, if written), from what axidps's protocol events
  carry.
