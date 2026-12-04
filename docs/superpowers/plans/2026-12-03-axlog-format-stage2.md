# `.axlog` Stage 2 Implementation Plan: axidps writes `.axlog`

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** axidps writes `<stem>.axlog` (META + AGNT/SKIL/EVNT + VIEW) beside every
`<stem>_axidps.zevtc`, stops writing `.axilog`, reads `.axlog` first for past fights, and marks
each `.zevtc` with its fight id in an AXID revision 3 row.

**Architecture:** The `.axlog` is built from the exact EVTC bytes the `.zevtc` is zipped from
(`axlog_format::from_evtc_bytes(encode(log), meta)`), so the two files cannot disagree and
squad-only naming is inherited from the `.zevtc` unchanged. The live meter's frozen `LogView`
moves from the `.axilog` file into a `VIEW` section. axlog-format gains a seekable reader so the
past-fights list reads one small section, not a 20 MB file.

**Tech Stack:** Rust 2024 (axidps), axlog-format / axilog-core by git rev, zstd, serde_json,
getrandom 0.3.

**Spec:** `docs/superpowers/specs/2026-12-03-axlog-format-design.md` (axilog), sections
"Pairing with `.zevtc`", "axidps", "Rollout order" step 2. Byte-level contract:
`docs/AXLOG-FORMAT.md`.

## Where the work happens

- **Task 1:** axilog, branch `feat/axlog-stage2`, worktree
  `/var/home/mstephens/Documents/GitHub/axilog-worktrees/axlog-stage2` (this plan lives there).
  Task 1 must be merged to axilog `main` **and pushed** before Task 2 can pin it by git rev.
  Pushing needs darkharasho's go-ahead at that point.
- **Tasks 2-5:** axidps, branch `feat/axlog-writer`, worktree
  `/var/home/mstephens/Documents/GitHub/axidps-worktrees/axlog-writer`, branched from
  `fix/sidecar-before-log` (96fe780, unmerged). It provides `write_log_atomic_with` and the
  `.axilog`-before-`.zevtc` ordering this stage reuses.

## Global Constraints

- `.zevtc` output is unchanged apart from the AXID revision 3 fight-id row.
- The `.axlog` is complete before the `.zevtc` rename. If the `.axlog` write fails, report it
  and still write the `.zevtc`. If the `.zevtc` can't be renamed into place, its `.axlog` is
  removed.
- Pairing: `X_axidps.zevtc` → `X.axlog`; `X_axidps_2.zevtc` → `X_axidps_2.axlog`. This is the
  same stem rule as `axilog_path`.
- Real names are stored for squad members only: `AGNT` comes from the same EVTC bytes as the
  `.zevtc`, which already holds only squad names.
- `META.fight_id` is 32 lowercase hex characters. The AXID row carries the same 16 bytes.
- Readers of AXID revision 2 ignore unknown rows. axilog-core does not read AXID rows at all.
- Older fights keep working: `.axilog` is still read when there is no `.axlog`, then the
  `.zevtc` is parsed as before.
- Never read `fixtures/local/` in axilog (real names). Run one cargo command at a time (memory).
  Scope tests: `cargo test -p <crate> -q`.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never put the
  owner's real name anywhere; use `darkharasho`.

## Review Focus

1. **The `.axlog` can't be written** (disk full, a directory squatting on the name). The
   `.zevtc` is still written, the failure is reported once, and no `.axlog.tmp` is left behind.
   Test in Task 4.
2. **Two fights end in the same second.** `_2` pairs with `_2`; each past fight shows its own
   summary. Test in Task 4.
3. **Old fights with only an `.axilog`, or no companion at all,** still list and open exactly
   as before. Test in Task 5.
4. **A corrupt, truncated or foreign `.axlog`** (a copied partial file, a newer major version).
   The list and the fight view fall back to `.axilog` and then the `.zevtc`, and never error
   out. Test in Task 5.
5. **A fight with no POV, no `Status` and no `Map`.** META omits those keys, nothing panics,
   and the file still reads back. Test in Task 4.

---

### Task 1 (axilog): seekable section reads, doc wording fixes

**Files:**
- Modify: `crates/axlog-format/src/container.rs` (split directory parsing out of
  `read_container`)
- Modify: `crates/axlog-format/src/file.rs`, `crates/axlog-format/src/lib.rs` (exports)
- Test: `crates/axlog-format/tests/seek.rs`
- Modify: `docs/AXLOG-FORMAT.md`, `docs/CHANGELOG.md` (`## Unreleased`)

**Interfaces:**
- Produces:
  - `pub fn read_section_from<R: std::io::Read + std::io::Seek>(r: &mut R, id: [u8; 4]) -> Result<Option<Vec<u8>>, FormatError>`
  - `pub fn read_meta_from<R: Read + Seek>(r: &mut R) -> Result<Meta, FormatError>` (an absent
    `META` gives `Meta::default()`, like `read_meta`).

Both read the 20-byte header and the directory, run **exactly the same validation** as
`read_container`, then seek to and read only the one section's stored bytes. The validation is:
magic/truncation, major version, bounds against the file length (`r.seek(SeekFrom::End(0))`),
codec-0 length, the inflation cap, duplicate ids, overlap. After that comes the crc32c check
and decompression. To keep a single copy of that logic, extract
`fn parse_directory(head: &[u8], file_len: u64) -> Result<(u16, u16, Vec<Entry>, u64), FormatError>`
(where `head` is the header plus directory bytes). Both `read_container` and the new functions
call it, and so does the section decode.

- [ ] **Step 1: Write the failing tests** in `tests/seek.rs`. Build files with `write_axlog`
  from `from_evtc_bytes(include_bytes!(fixture evtc), meta)` plus an extra
  `Section { id: *b"VIEW", codec: Codec::Zstd, data }`.
  - `seek_matches_in_memory_for_every_section`: for every id in `read_container(&bytes)?.ids()`,
    `read_section_from(&mut Cursor::new(&bytes), id)? == read_container(&bytes)?.section(id)?`.
  - `meta_from_reads_only_header_directory_and_meta`: wrap the cursor in a counting reader. Assert
    `read_meta_from` returns the written `Meta` and that the bytes read are at most
    `20 + count*33 + meta_stored_len`.
  - `missing_section_is_none`: `read_section_from(.., *b"SQAD")? == None`.
  - `bad_crc_names_section`: flip one byte inside `VIEW`'s stored range and expect
    `Err(FormatError::Checksum { section })` with `section == "VIEW"`.
  - `truncated_and_foreign_inputs`: the first 10 bytes give `Truncated`; `b"PK\x03\x04..."` gives
    `BadMagic`; a file cut mid-`EVNT` makes `read_meta_from` fail `Truncated` (bounds are checked
    against the real length, as in `read_container`); major version 2 gives `UnsupportedMajor(2)`.
- [ ] **Step 2: Run them and confirm they fail.** `cargo test -p axlog-format -q --test seek`
  should fail to compile because `read_section_from` doesn't exist yet.
- [ ] **Step 3: Implement.** Extract `parse_directory` and add the two functions. Every existing
  test must stay green unchanged, since `read_container` behaviour can't change.
- [ ] **Step 4: Run the tests.** `cargo test -p axlog-format -q` should pass everything: the
  61 existing tests plus the new ones.
- [ ] **Step 5: Fix the docs.**
  - `docs/AXLOG-FORMAT.md`, the `META` rules: "So does a key that appears twice" becomes "So does
    a known key that appears twice". Unknown keys are ignored, duplicates included.
  - `docs/AXLOG-FORMAT.md`, the column rules: "A column with a fixed-width tag (1-12 below)"
    becomes "A column with a fixed-width tag (1-6 and 10-12 below)".
  - Add a `## Unreleased` entry in `docs/CHANGELOG.md` above `## v1.19.0`: under `### Added`,
    "`axlog_format::read_section_from` / `read_meta_from`: read one section through
    `Read + Seek` without loading the file."
- [ ] **Step 6: Commit.** `feat(axlog-format): read one section through Read + Seek`, with the
  doc fixes in a separate commit: `docs(axlog-format): known-key duplicates; fixed-width tag range`.
- [ ] **Step 7: Hand-off gate.** Report to the controller. Merging to axilog `main` and pushing
  need darkharasho's go-ahead. Tasks 2-5 pin the pushed commit.

### Task 2 (axidps): pin axilog, fight id, AXID revision 3

**Files:**
- Modify: `crates/axidps-core/Cargo.toml`
  - bump `axilog-core`'s `rev` to the Task 1 merge commit;
  - add `axlog-format = { git = "https://github.com/darkharasho/axilog", rev = <same> }` and
    `getrandom = "0.3"`.
- Modify: `crates/axidps-core/src/processor.rs` (`Fight.fight_id`, set in `start`)
- Modify: `crates/axidps-core/src/extension.rs` (`REVISION = 3`, `ROW_FIGHT_ID`, `rows` param)
- Modify: `crates/axidps-core/src/assemble.rs:1106` (pass `f.fight_id`)
- Test: in-file `#[cfg(test)]` modules of `extension.rs`, `processor.rs`, `assemble.rs`

**Interfaces:**
- Produces:
  - `Fight.fight_id: [u8; 16]`: random and non-zero for every fight `Processor::start` makes.
    Test literals may use `[0; 16]`.
  - `extension::REVISION: u64 = 3`
  - `extension::ROW_FIGHT_ID: u32 = 0x102`
  - `extension::rows(start_ms, end_ms, group_state, dropped, dll_version, fight_id: [u8; 16])`.
    The fight-id row comes right after the versions row and has `time = start_ms`,
    `pad = SIG`, `skillid = ROW_FIGHT_ID`, `src_agent = u64::from_le_bytes(id[0..8])`, and
    `dst_agent = u64::from_le_bytes(id[8..16])`.
  - `extension::fight_id_hex(id: &[u8; 16]) -> String`: the bytes in order, as 32 lowercase hex
    characters.
- Update the revision doc comment on `REVISION`: "3: adds the fight-id row (`ROW_FIGHT_ID`),
  pairing the log with its `.axlog`."

- [ ] **Step 1: Bump the pin and build.** Bump the pin first, then run
  `cargo test -p axidps-core -q`. It must be green before any new code, because 1.18 → 1.19
  claims "no output changes". If anything differs, stop and report.
- [ ] **Step 2: Write the failing tests.**
  - `fight_id_row_follows_versions_row`: `rows(10, 20, [0;16], 0, 0, id)` with
    `id = [1,2,...,16]`. The registration row's `src_agent >> 32 == 3`. The row after
    `ROW_VERSIONS` has `skillid == 0x102`, `src_agent == 0x0807060504030201`,
    `dst_agent == 0x100f0e0d0c0b0a09` and `time == 10`.
  - `fight_id_hex_is_lowercase_byte_order`: `fight_id_hex(&[0xAB,0,..,0x01])` starts with `"ab00"`
    and ends with `"01"`, length 32.
  - `each_fight_gets_its_own_id`: in processor tests, run two fights through the existing
    helpers (`ended(...)`). Their ids are non-zero and different.
  - In `assemble.rs`: `build_log`'s events contain exactly one AXID row with
    `skillid == ROW_FIGHT_ID`, carrying `f.fight_id`.
- [ ] **Step 3: Run them and confirm they fail.** `cargo test -p axidps-core -q extension`
  should fail.
- [ ] **Step 4: Implement.** Use `getrandom::fill(&mut id)`. If it fails, which shouldn't happen,
  fall back to a non-zero id hashed from `(start_ms, now nanos)` rather than panicking. Add
  `fight_id: [0; 16]` to every other `Fight { .. }` literal the compiler finds.
- [ ] **Step 5: Run the tests.** `cargo test -p axidps-core -q` should pass. Any golden test
  that pins the AXID rows is updated for the one new row and revision 3, and nothing else may
  change. Say which in the report.
- [ ] **Step 6: Commit.** `Logs: AXID revision 3 carries a per-fight id`

### Task 3 (axidps): start and end reasons on `Fight`

**Files:**
- Modify: `crates/axidps-core/src/processor.rs`
- Test: `processor.rs` tests

**Interfaces:**
- Produces:
  - `pub enum StartReason { Combat, LogControl }`
  - `pub enum EndReason { MapExit, LogControl, Status, SquadLeftCombat, RegroupTimeout }`
  - both enums derive `Debug, Clone, Copy, PartialEq, Eq` and have
    `pub fn as_str(self) -> &'static str`, returning `"combat"`, `"log_control"`, `"map_exit"`,
    `"status"`, `"squad_out_of_combat"` and `"regroup_timeout"`;
  - `Fight.start_reason: StartReason` and `Fight.end_reason: Option<EndReason>`. The latter is
    `None` while recording, and always `Some` on `FightOutcome::Ended`.
- The reason is **what ended it**, even when the end time moves back to the last squad exit
  (`end_waiting`).
- Set it by giving `end_now`/`end_at`/`end_waiting` a `reason: EndReason` parameter:
  - the `Map` change at about line 397 → `MapExit`;
  - `LogAction::End` → `LogControl`;
  - the tripped `Status` at about line 384 → `Status`;
  - `regroup_ms == 0` immediate end → `SquadLeftCombat`;
  - the wait-expiry path at about line 633 → `RegroupTimeout`.
- `start(time, None)` → `LogControl`; `start(time, Some(_))` → `Combat`.

- [ ] **Step 1: Write the failing tests.** Reuse each existing end-path test, and assert
  `fight.end_reason` / `fight.start_reason` on the fight it already ends. Name a test after its
  path, for example `log_control_end_is_its_reason` and `regroup_expiry_is_its_reason`. Cover
  all five end reasons and both start reasons.
- [ ] **Step 2: Run them and confirm they fail.** `cargo test -p axidps-core -q processor`
  should fail.
- [ ] **Step 3: Implement as specified above.**
- [ ] **Step 4: Run the tests.** `cargo test -p axidps-core -q` should pass.
- [ ] **Step 5: Commit.** `Fights: record why each one started and ended`

### Task 4 (axidps): write `.axlog` instead of `.axilog`

**Files:**
- Create: `crates/axidps-core/src/axlog_out.rs` (and `pub mod axlog_out;` in `lib.rs`)
- Modify: `crates/axidps-core/src/output.rs` (`write_fight`)
- Modify: `crates/axidps-core/src/main.rs:792-840` (`report`)
- Modify: `crates/axidps-protocol/src/ident.rs` (add `unpack_version`)
- Modify: `crates/axidps-core/src/log_view.rs`: `write_axilog` becomes `#[cfg(test)]`. Tests
  still use it to make legacy fixtures; nothing ships that writes `.axilog`.
- Test: `axlog_out.rs` tests and `output.rs` tests (the three sidecar tests from 96fe780 are
  rewritten for `.axlog`)

**Interfaces:**
- Consumes:
  - `Fight.fight_id`, `extension::fight_id_hex` (Task 2);
  - `Fight.start_reason` / `end_reason` (Task 3);
  - `axlog_format::{Meta, Section, Codec, from_evtc_bytes, write_axlog}`.
- Produces:
  - `ident::unpack_version(v: u32) -> String`: the inverse of `pack_version` for
    `MAJOR.MINOR.PATCH` (pre 255) and `MAJOR.MINOR.PATCH-rc.N` (pre N in 1..=254); pre 0 gives
    `MAJOR.MINOR.PATCH-pre`.
  - `axlog_out::VIEW_ID: [u8; 4] = *b"VIEW"`
  - `axlog_out::axlog_path(zevtc: &Path) -> PathBuf`: the same stem rule as
    `log_view::axilog_path`, with extension `axlog`.
  - `axlog_out::fight_meta(f: &Fight, reg: &Registry, end_unix_ms: u64, fight_name: Option<String>) -> Meta`
  - `axlog_out::write_axlog_file(path: &Path, evtc: &[u8], meta: Meta, view: Option<&LogView>) -> io::Result<()>`:
    `from_evtc_bytes`, then push `Section { id: VIEW_ID, codec: Codec::Zstd, data: serde_json::to_vec(view) }`
    when there is a view, then `write_axlog`. Next, write `<path>.tmp`, sync and rename. On any
    error, remove the tmp. A `FormatError` maps to `io::ErrorKind::InvalidData`.
  - `output::write_fight(dir, log, end_unix_s, to_local, meta: Meta, view: Option<&LogView>, companion_failed: impl FnOnce(&Path, io::Error)) -> io::Result<PathBuf>`.
    It encodes once (`let evtc = encode(log)`), passes the same bytes to `write_log_atomic_with`,
    and inside `beside` writes `axlog_path(zevtc)`. The `.axlog` is written for every fight, view
    or not.

`fight_meta` mapping. Omit a key whenever its source is absent:

| META key | Source |
|---|---|
| `fight_id` | `fight_id_hex(&f.fight_id)` |
| `recorder_account`, `recorder_character` | `reg.agent(f.pov?)`'s `account` / `character`, if non-empty |
| `producer` | `format!("axidps-core {}", axidps_protocol::ident::build_version())` |
| `dll_version` | `unpack_version(dll_version)` from `f.status` (`Event::Status`), omitted when 0 |
| `protocol_version` | `axidps_protocol::v2::PROTOCOL_VERSION` |
| `map_id` | `f.map`'s `Event::Map { map_id, .. }` |
| `map_name` | omitted in this stage (there's no source yet) |
| `start_unix_ms` / `end_unix_ms` | `end_unix_ms - (f.end_ms - f.start_ms)` / `end_unix_ms` |
| `start_reason` / `end_reason` | `f.start_reason.as_str()` / `f.end_reason.map(as_str)` |
| `fight_name` | the `fight_name` argument (`main.rs` passes the frozen view's `summary.name`) |
| `dropped_events` | `f.dropped` |
| `pov_instid` | `f.pov` as `u16` (omitted if it doesn't fit) |

In `main.rs`, the writer closure builds `fight_meta(&fight, &registry, end_unix_s.max(0) as u64 * 1000, record.as_ref().and_then(|v| v.summary().name))`
and calls the new `write_fight`. The error closure keeps today's message,
`cannot write {path}: {e}`.

- [ ] **Step 1: Write the failing tests.**
  - `unpack_inverts_pack`: in `ident.rs`, for each of `"1.1.7"`, `"2.0.0-rc.6"` and `"0.1.0"`,
    `unpack_version(pack_version(s)) == s`.
  - `axlog_mirrors_the_zevtc` (output tests): build a non-trivial `Log` using the same helper
    `assemble.rs` tests use for a fight with squad and non-squad players. Call `write_fight`.
    `read_axlog(.axlog bytes)` then `to_evtc_bytes` must equal `unzevtc(.zevtc bytes)`. Also,
    `axilog_core::evtc::decode_raw` of both files gives equal `RawLog`s.
  - `axlog_keeps_non_squad_names_out`: in that same log, every non-squad player's agent-name
    bytes in the `.axlog`'s `AGNT` equal the `.zevtc`'s placeholder. Neither file contains the
    non-squad real account string.
  - `meta_from_fight`: from a fight with pov, status, map and reasons, `fight_meta` gives
    exactly the table's values. A fight with `pov: None, status: None, map: None` gives `Meta`
    with only `fight_id`, `producer`, `protocol_version`, start/end ms, reasons and
    `dropped_events`. Its file still `read_axlog`s.
  - `view_round_trips`: `write_axlog_file` with `Some(view)`; `read_section_from(file, VIEW_ID)`
    deserializes to a `LogView` whose `summary()` equals the original.
  - Rewrite the three 96fe780 tests for `.axlog`:
    - `the_axlog_is_saved_before_its_log_appears`: names are
      `["20261118-200601.axlog", "20261118-200601_axidps.zevtc"]`. At rename time the `.zevtc`
      is still `.zevtc.tmp`.
    - `a_second_log_of_the_same_second_pairs_with_its_own_axlog`: `_2` pairs with `_2`, and
      each `META.end_unix_ms` is its own.
    - `an_axlog_that_cannot_be_saved_still_lets_the_log_through`: a directory sits at the
      `.axlog` path, `companion_failed` gets that path, the `.zevtc` exists, and no
      `.axlog.tmp` remains.
  - `no_axilog_is_written`: after `write_fight`, the directory has no `*.axilog`.
- [ ] **Step 2: Run them and confirm they fail.** `cargo test -p axidps-core -q output` and
  `cargo test -p axidps-protocol -q ident` should both fail.
- [ ] **Step 3: Implement the interfaces above.**
- [ ] **Step 4: Run the tests.** `cargo test -p axidps-core -q` and
  `cargo test -p axidps-protocol -q` should pass, and `cargo build -p axidps-core` should
  succeed. `main.rs` must compile with the new `write_fight`.
- [ ] **Step 5: Commit.** `Logs: save an .axlog beside each log instead of the .axilog`

### Task 5 (axidps): past fights read the `.axlog` first

**Files:**
- Modify: `crates/axidps-core/src/log_view.rs` (`LogView::open`, `summary_of`)
- Modify: `docs/plugins/api/fight-feeds.md:17` (the `past` row: "read back from the `.axlog`
  core saves beside its log (`<time>.axlog`, the `VIEW` section)"; older fights keep their
  `.axilog`, or are read with axilog)
- Test: `log_view.rs` tests

**Interfaces:**
- Consumes:
  - `axlog_out::{axlog_path, VIEW_ID}` (Task 4);
  - `axlog_format::{read_meta_from, read_section_from}` (Task 1).
- The read order, each step falling through on **any** error:
  - `LogView::open(path)`:
    1. `.axlog` `VIEW` (deserialize `LogView`; take `summary` from `META` as below so it matches
       the list);
    2. `.axilog`;
    3. `from_bytes(read(.axlog))` (decode_raw reads `.axlog` by magic) when the `.axlog` exists
       without a `VIEW`;
    4. `from_bytes(read(.zevtc))`.
  - `summary_of(path)`:
    1. `.axlog` `META` →
       `Summary { end_unix_ms, duration_ms: end - start, map: map_id.unwrap_or(0), name: fight_name }`.
       This only applies when `end_unix_ms` and `start_unix_ms` are both present; otherwise fall
       through.
    2. The `.axilog` head.
    3. `scan_zevtc`, as today.

- [ ] **Step 1: Write the failing tests.**
  - `summary_comes_from_axlog_meta`: write only an `.axlog` (no `.zevtc` on disk, like the
    existing test at about line 1219). `summary_of` returns META's values.
  - `open_reads_the_view_section`: `LogView::open` returns the `VIEW`'s rows unchanged.
  - `old_fight_with_axilog_still_opens`: only `.axilog` + `.zevtc` present, and the behaviour
    is unchanged.
  - `broken_axlog_falls_back`: for each of a truncated `.axlog`, a bad-CRC `VIEW`, and a
    major-2 header, beside a valid `.axilog`, both functions return the `.axilog`'s data. With
    no `.axilog`, they return the `.zevtc`'s data. Neither returns `Err`.
  - `axlog_without_view_is_parsed`: an `.axlog` with no `VIEW` and no `.zevtc` on disk.
    `open` succeeds via `decode_raw` of the `.axlog`.
- [ ] **Step 2: Run them and confirm they fail.** `cargo test -p axidps-core -q log_view`
  should fail.
- [ ] **Step 3: Implement the read order.** Open the file once per call and pass
  `&mut BufReader<File>` to the axlog-format readers.
- [ ] **Step 4: Run the tests.** `cargo test -p axidps-core -q` should pass. Also run the
  real-folder check, if the controller has a log dir:
  `AXIDPS_LOG_DIR=<dir> cargo test --release -p axidps-core -q -- --ignored past_fights`.
- [ ] **Step 5: Commit.** `Past fights: read the .axlog first`

---

## After Task 5 (controller)

- Whole-branch review (opus).
- Then run one real fight end to end with darkharasho: a live session writes `.axlog` +
  `.zevtc`, then `axilog parse X.axlog` vs `axilog parse X_axidps.zevtc --format json`. Only
  `axilog.input_format` should differ.
- Update the `pipeline-plan` canvas Stage 2 section after each task.
