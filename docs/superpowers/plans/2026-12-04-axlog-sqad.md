# SQAD: squad roster facts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** axidps stores the squad roster it already receives (who was in the squad, their subgroup, role and ready state over time, and ready checks) in a `SQAD` section of the `.axlog`. axilog reports it as a new `squad` block, and axibridge uses the roles to find the commander when the commander tag is missing.

**Architecture:** axilog first: the section codec in `axlog-format`, then the reader and the native `squad` block. Then axidps builds the roster from `Fight.events` and `Fight.start_snapshot` and writes `SQAD` beside `META`/`VIEW` (before `RSLT`, so the stored results include it). Last, axibridge reads `squad` and changes nothing for logs without it.

**Tech Stack:** Rust (axilog, axidps), TypeScript (axibridge).

**Spec:** `axilog/docs/superpowers/specs/2026-12-03-axlog-format-design.md` (approved; `SQAD` row in the section table, "Fact sections" and "Decisions"). The spec leaves the field list to the builder; this plan decides it below.

## Global Constraints

- Facts are only ever **added** as new report fields. No existing field (`entities[].subgroup`, `entities[].commander`, anything else) changes value for any input, `.zevtc` or `.axlog`.
- Only squad members' real names are stored. `SQAD` holds no name, account or guid of a non-squad agent.
- An `.axlog` and its `.zevtc` still decode to the same events; `SQAD` is an extra section and touches no core section.
- Readers skip `SQAD` if they predate it; a reader that knows it ignores unknown `kind` values and unknown columns.
- Times use the EVTC time base (the same ms as `EVNT` rows and `entities[].commander.segments`; consumers subtract `encounter.log_start_ms`).
- `RESULTS_VERSION` guard (`crates/axilog-api/tests/results_version.rs`) must stay green; committed fixtures have no `SQAD`, so their render must not change.
- No real names or home paths in any committed text; never read or list axilog `fixtures/local/`.
- One cargo command at a time.

## Decisions (builder's calls the spec left open)

- **One table, rows are changes.** Columns: `time` (u64), `member` (u16, index into the member list; `0xFFFF` = squad-wide), `kind` (u8), `value` (u8). Plus a blob column `members`: UTF-8 JSON array of `{ "account": str, "character": str, "guid": "<32 hex>" | null }` in index order. Blob columns are not tied to `rows`, so this stays one table. Stored with `Codec::Zstd`.
- **Kinds:** 1 `join` (value 0), 2 `leave` (value 0), 3 `subgroup` (value = subgroup 1-15), 4 `role` (value = protocol role byte, 0-7, stored raw), 5 `ready` (value 0/1), 6 `ready_check` (member `0xFFFF`, value 1 start / 0 end). Readers ignore other kinds.
- **Member identity** is the account guid when known; the POV (no `AgentGuid`) and members never given a guid are keyed by agent id within the writer and stored with `guid: null`. Two ids with the same guid are one member.
- **Join/leave:** a member joins at the first of start-snapshot (time `start_ms`), `SquadMember` with role in {1,2,4,5,6}, or `SquadGroup` subgroup > 0; leaves at `SquadGroup` subgroup 0 or `SquadMember` role 0. Role 3/7 (invited) is recorded as a `role` row but neither joins nor leaves.
- **Report shape (axilog native, additive top-level block `squad`, present only when the input has `SQAD`):**
  ```json
  "squad": {
    "members": [{ "account": "...", "character": "...", "entity": 12 | null,
                  "spans": [{ "start_ms": 0, "end_ms": 0 }],
                  "subgroups": [{ "subgroup": 2, "start_ms": 0, "end_ms": 0 }],
                  "roles": [{ "role": "commander", "start_ms": 0, "end_ms": 0 }],
                  "ready": [{ "start_ms": 0, "end_ms": 0 }] }],
    "ready_checks": [{ "start_ms": 0, "end_ms": 0 }]
  }
  ```
  Open intervals end at the log's last event time. `entity` is the squad entity whose account matches, else null (member never in range). Role names: 1 `applied`, 2 `lieutenant`, 3/7 `invited`, 4/6 `member`, 5 `commander`, other `unknown`.
- **No `RESULTS_VERSION` bump:** files with `SQAD` only come from writers built on this release, and their stored results are rendered by the same axilog. The guard test decides; if it fails, bump.
- **axibridge commander:** a fight's commander is the tagged commander as today; when no squad player has the tag and `squad` names exactly one member holding `commander` for the longest time, that member is used.

## Review Focus

1. A member who leaves and rejoins mid-fight gets two `spans`, and their subgroup timeline has no row for the gap.
2. A member who is never in range (only `SquadGroup` by guid) appears with `entity: null` and their name only if the DLL named them; never a non-squad name.
3. A ready check still open when the fight ends closes at the last event time.
4. An `.axlog` with a `SQAD` whose `member` index is out of range, or whose `members` blob is not valid JSON, is reported `Corrupt` and the parse falls back the same way other damaged extra sections do (fight still parses, no `squad` block).
5. Logs without `SQAD` (all `.zevtc`, older `.axlog`) produce byte-identical output to before.

---

## Part A: axilog (branch `feat/sqad`)

### Task A1: `SQAD` codec in `axlog-format`

**Files:** Create `crates/axlog-format/src/squad.rs`; modify `crates/axlog-format/src/lib.rs`, `docs/AXLOG-FORMAT.md` (section table + a `SQAD` subsection); test `crates/axlog-format/tests/squad.rs`.

**Interfaces — Produces:**
- `pub const SQAD_ID: SectionId = *b"SQAD";`
- `pub struct SquadMember { pub account: String, pub character: String, pub guid: Option<[u8; 16]> }`
- `pub struct SquadRow { pub time: u64, pub member: u16, pub kind: u8, pub value: u8 }`
- `pub struct SquadRoster { pub members: Vec<SquadMember>, pub rows: Vec<SquadRow> }`
- `pub const SQUAD_WIDE: u16 = 0xFFFF;` and kind consts `KIND_JOIN=1 … KIND_READY_CHECK=6`
- `pub fn encode_squad(r: &SquadRoster) -> Result<Vec<u8>, FormatError>`; `pub fn decode_squad(b: &[u8]) -> Result<SquadRoster, FormatError>`

- [ ] Tests: round trip (3 members, one guid null, rows of every kind); unknown kind 99 survives decode untouched; extra unknown column ignored; `member` index ≥ members.len() and ≠ 0xFFFF → `Corrupt`; `members` not JSON → `Corrupt`; zero rows with members is valid. Run `cargo test -p axlog-format --test squad`, see them fail, implement (follow `results.rs`), pass, commit.

### Task A2: reader and native `squad` block

**Files:** the axilog code that reads extra sections of an `.axlog` (where `META`/`RSLT` are read on parse), `crates/axilog-schema/src/v1/` (new `squad.rs` block type, registered in the envelope as optional top-level `squad`), `docs/NATIVE-FORMAT.md`; tests beside the existing `.axlog` parse tests.

**Interfaces — Consumes:** A1. **Produces:** native top-level `squad` as in Decisions, omitted (not `null`) when absent.

- [ ] Tests: an `.axlog` built from a committed fixture plus a hand-made `SQAD` (use `add_section`) renders `squad` with the expected spans/subgroups/roles/ready/ready_checks, including Review Focus 1 and 3; `entity` matches by account and is null for an unmatched member; a corrupt `SQAD` → parse succeeds without `squad` (Review Focus 4); every committed fixture's output unchanged and the `RESULTS_VERSION` guard green (Review Focus 5). Implement, run the crate tests one at a time, commit.

### Task A3: release axilog 1.21.0

- [ ] CHANGELOG "Added" entry, version bump, PR, CI green on all platforms, merge, tag `v1.21.0`, watch release (npm, PyPI, GitHub Release).

## Part B: axidps (branch `feat/sqad`)

### Task B1: build and write the roster

**Files:** create `crates/axidps-core/src/squad_roster.rs`; modify `crates/axidps-core/src/axlog_out.rs` (push `SQAD` into `file.extra`), the `write_axlog_file` call site in `crates/axidps-core/src/main.rs`; bump axilog dependency to 1.21.0.

**Interfaces — Produces:** `pub fn squad_roster(f: &Fight, reg: &Registry) -> Option<axlog_format::squad::SquadRoster>` (None when there's no squad at all); `write_axlog_file` gains a `squad: Option<&SquadRoster>` parameter.

- [ ] Tests (from `assemble::tests::{fight, world}` helpers): snapshot members join at `start_ms` with their subgroup; `SquadGroup` regroup → `subgroup` row; `SquadGroup` 0 → `leave`, later >0 → `join` (Review Focus 1); `SquadMember` role 5 → `role` row; `ready` true/false rows; `ReadyCheck` start/stop as squad-wide rows; POV keyed without guid; a non-squad player's `SquadMember` with role 0 never adds a member; out-of-range member from `SquadGroup` only, named only if the registry has a name (Review Focus 2); the written `.axlog` decodes `SQAD` equal to the built roster and its core sections still match the `.zevtc`. Commit.

### Task B2: release `v1.2.0-rc.4`

- [ ] PR, CI, merge, cache-warm, tag, `tools/sign-release`, verify prerelease assets.

## Part C: axibridge (branch `feat/sqad-commander`)

### Task C1: commander from roles

**Files:** the axilog native report types in axibridge (add optional `squad`), `src/renderer/stats/utils/computePrimaryCommander.ts`, `src/renderer/stats/slice/fightCommander.ts`; tests beside each.

- [ ] Tests: report with a tagged commander → unchanged result; no tag and `squad` with one longest-held `commander` → that member; no tag, no `squad` → unchanged (null/alphabetical as today); two members tied on commander time → unchanged fallback. Implement, `vitest --maxWorkers=2` on those files, commit, PR, merge, release with the next axibridge version.
