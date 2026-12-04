# `.axlog` Stage 1: Format Crate, Converter and axilog Reader — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Define `.axlog` in a new `axlog-format` crate, convert any `.zevtc` to `.axlog`, and make
every axilog entry point read `.axlog` with results identical to the `.zevtc` it came from.

**Architecture:**
- **`axlog-format`** is a dependency-light crate (zstd, crc32c, serde_json). It owns:
  - the container (magic, version, section directory, per-section zstd and crc32c);
  - a byte-exact model of the arcdps EVTC body (header, agents, skills, events and trailing bytes)
    that it parses from and renders back to raw EVTC bytes;
  - the columnar codecs for the `AGNT` / `SKIL` / `EVNT` sections and the `META` section.
- **Writers start from EVTC bytes.** Both writers (this stage's converter, and axidps in stage 2)
  call `from_evtc_bytes(evtc, meta)`. So the core of an `.axlog` is by construction the same bytes
  as the `.zevtc`.
- **axilog-core dispatches on magic.**
  - `decode_raw` maps the decoded model straight into `RawLog`, which is the fast path.
  - `inflate_zevtc` renders EVTC bytes, so every raw-bytes caller works unchanged.

**Tech Stack:** Rust 2021, rust-version 1.74 (workspace); crates `zstd`, `crc32c`, `serde` /
`serde_json`, `thiserror`; criterion bench in `axilog-cli`.

**Spec:** `docs/superpowers/specs/2026-12-03-axlog-format-design.md`. This plan covers its rollout
step 1 only. Stages 2 (axidps writes `.axlog`), 3 (axibridge prefers `.axlog`) and 4 (fact
sections) get their own plans once this one has merged.

## Global Constraints

- **Magic:** `"AXLOG\0\r\n"`, 8 bytes. Then u16 major and u16 minor (this release: 1.0), then a u32
  flags field (0), all little-endian.
- **Directory entry:** id u32 (fourcc), codec u8 (0 = none, 1 = zstd), offset u64, stored_len u64,
  raw_len u64, crc32c u32 of the stored bytes.
- **Compatibility:**
  - Readers skip unknown section ids and ignore unknown columns.
  - A higher minor version reads.
  - A higher major version is refused with a clear error.
- **Facts are additive only.** A `.zevtc` parse must not change in any way. For an `.axlog` input the
  native report and ei-json are byte-identical to the `.zevtc`'s, except for the one additive meta
  field from Task 7.
- **Never read `fixtures/local/`** (real account names). Use `fixtures/wvw-small.anon.zevtc` and the
  `fixtures/pve` files. The real-log benchmark only runs when `AXILOG_BENCH_LOG` is set.
- **Tests:** `cargo test -p <crate> -q`, scoped to one crate. Don't run the whole workspace in one go.
- **No push, publish or version bump.** Commit messages end with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never use the owner's real name; use
  `darkharasho`.
- **Work location:** a worktree outside the repo: `../axilog-worktrees/axlog-stage1`, branch
  `feat/axlog-format`, from `main` with `docs/axlog-format` merged in.

## Review Focus

1. **Trailing bytes.** An EVTC body whose event area isn't a multiple of 64 bytes must round-trip
   byte-exactly. `decode_raw` ignores the remainder today; the converter must not lose it.
2. **Agent name buffers.** Bytes after the first NULs, and non-UTF-8 bytes, must be preserved
   exactly. axilog parses them with `name_parts` and arcdps leaves junk there.
3. **Empty log.** Zero events, and zero agents and skills, must round-trip, decode, and give
   `log_start_ms() == 0`.
4. **Magic decides, not the extension.** A `.zevtc` renamed to `.axlog`, or the reverse, must parse
   correctly. Bytes that start with the `.axlog` magic but are cut short must give
   `EvtcError::Container` naming the problem, and must never panic or fall through to the deflate
   fallback.
5. **A directory that points past the end of the file**, or overlapping or huge `raw_len` values,
   must give an error, not a panic and not a huge allocation. Cap `raw_len` against a sane bound,
   such as 64 × the file size.

Each of these is pinned by a test in the task that owns the code (Tasks 1, 2 and 6).

---

### Task 1: `axlog-format` crate and the container

**Files:**
- Create: `crates/axlog-format/Cargo.toml`
- Create: `crates/axlog-format/src/lib.rs`
- Create: `crates/axlog-format/src/container.rs`
- Create: `crates/axlog-format/src/error.rs`
- Modify: `Cargo.toml`. Add the crate to `members`, and add `zstd = "0.13"` and `crc32c = "0.6"` to
  `[workspace.dependencies]`.
- Test: `crates/axlog-format/src/container.rs` (`#[cfg(test)]`)

**Interfaces:**
- Produces:
  - `pub const MAGIC: [u8; 8] = *b"AXLOG\0\r\n";`
  - `pub const VERSION: (u16, u16) = (1, 0);`
  - `pub type SectionId = [u8; 4];`
  - `pub enum Codec { None = 0, Zstd = 1 }`
  - `pub struct Section { pub id: SectionId, pub data: Vec<u8> }`, where `data` is uncompressed.
  - `pub fn write_container(sections: &[(SectionId, Codec, &[u8])]) -> Vec<u8>`
  - `pub fn read_container(bytes: &[u8]) -> Result<Container, FormatError>`. `Container` holds the
    version, plus `fn section(&self, id: SectionId) -> Result<Option<Vec<u8>>, FormatError>`, which
    decompresses and checks the crc on demand, so a caller that only wants `META` never touches
    `EVNT`.
  - `pub fn is_axlog(bytes: &[u8]) -> bool`, which checks the magic only.
  - `pub enum FormatError`, via thiserror, with variants `BadMagic`, `UnsupportedMajor(u16)`,
    `Truncated { what: String }`, `Checksum { section: String }`, `Corrupt(String)`.

- [ ] **Step 1: Write failing tests**
  - `round_trips_sections`: two sections, one `Codec::None` and one `Codec::Zstd`. Read back equal
    data; `version == (1, 0)`.
  - `unknown_sections_are_skipped`: write ids `META`, `ZZZZ` and `EVNT`. `section(*b"ZZZZ")` returns
    the bytes, and a reader that only asks for `META` and `EVNT` works.
  - `higher_minor_reads`: patch the minor to 7 and it still reads.
  - `higher_major_refused`: patch the major to 2, expect `UnsupportedMajor(2)`.
  - `bad_crc_names_section`: flip one stored byte of `EVNT`, expect
    `Checksum { section: "EVNT" }`.
  - `truncated_file_errors`: every prefix length from 0 to the full length either errors or reads.
    It never panics.
  - `directory_past_eof_errors`: patch one offset to `u64::MAX`; expect `Truncated` or `Corrupt`.
  - `huge_raw_len_refused`: set one `raw_len` to `u64::MAX`; expect `Corrupt` without allocating
    that much.
  - `is_axlog_checks_magic`: true for a written file; false for `b"EVTC..."`, `b"PK.."` and
    empty input.
- [ ] **Step 2: Run them and confirm they fail.** Run `cargo test -p axlog-format -q`; it should fail
  because the items aren't defined.
- [ ] **Step 3: Implement the container in `container.rs`.**
  - Write sections after the directory, in the order given.
  - Read with bounds-checked slicing only (`get(..)`).
  - Decompress zstd with `zstd::bulk::decompress(data, raw_len)` after checking `raw_len` against the
    cap from Review Focus 5. Then check that the length equals `raw_len`.
  - crc32c covers the stored (compressed) bytes, so corruption is caught before decompressing.
- [ ] **Step 4: Run the tests and confirm they pass.**
- [ ] **Step 5: Commit** with the message `feat(axlog-format): container with versioned, checksummed sections`.

### Task 2: Byte-exact EVTC model

**Files:**
- Create: `crates/axlog-format/src/evtc.rs`
- Test: `crates/axlog-format/src/evtc.rs` (`#[cfg(test)]`)

**Interfaces:**
- Produces, mirroring the arcdps layout that axilog-core decodes in `evtc/{header,agent,skill,event}.rs`.
  Check the offsets against those files and `HEADER_SIZE 16`, `AGENT_SIZE 96`, `SKILL_SIZE 68`,
  `EVENT_SIZE_REV1 64`.
  - `pub struct EvtcHeader { pub build: [u8; 8], pub revision: u8, pub boss_id: u16, pub tail: u8 }`.
    This is the 12 bytes after `"EVTC"`; `tail` is the unused last byte.
  - `pub struct EvtcAgent`:
    - `addr: u64`, `prof: u32`, `is_elite: u32`;
    - `toughness: i16`, `concentration: i16`, `healing: i16`, `hitbox_width: u16`, `condition: i16`,
      `hitbox_height: u16`;
    - `name: [u8; 64]`, `pad: [u8; 4]`.
  - `pub struct EvtcSkill { pub id: i32, pub name: [u8; 64] }`
  - `pub struct EvtcEvent`: the 64-byte cbtevent with every field `RawEvent` has
    (`event.rs:1089-1195`) and the same types, including `is_fifty`, `is_flanking`, `is_shields`,
    `is_offcycle` and `pad: u32`.
  - `pub struct Evtc { pub header: EvtcHeader, pub agents: Vec<EvtcAgent>, pub skills: Vec<EvtcSkill>, pub events: Vec<EvtcEvent>, pub trailing: Vec<u8> }`.
    Derive `Debug, Clone, PartialEq, Eq` on all of these.
  - `pub fn parse_evtc(raw: &[u8]) -> Result<Evtc, FormatError>`. The input is an inflated EVTC body
    starting with `"EVTC"`. Revision isn't checked here.
  - `pub fn render_evtc(e: &Evtc) -> Vec<u8>`

- [ ] **Step 1: Write failing tests**
  - `render_parse_identity_synthetic`: build an `Evtc` with 2 agents, 2 skills and 3 events with
    distinct non-zero values in every field. `parse_evtc(&render_evtc(&e)) == e`, and rendering
    again gives identical bytes.
  - `trailing_bytes_preserved` (Review Focus 1): append 5 junk bytes after the events. The round trip
    gives `trailing.len() == 5` and identical bytes.
  - `name_bytes_preserved` (Review Focus 2): an agent name of `b"Char\0:Acc.1234\0 3\0\xff\xfejunk"`
    padded to 64 bytes round-trips exactly.
  - `empty_log` (Review Focus 3): zero agents, skills and events round-trip.
  - `truncated_agent_table_errors`: an agent count larger than the available bytes gives an error,
    not a panic.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement `parse_evtc` and `render_evtc` in `evtc.rs`.**
  - The layout is: header (16), u32 agent count, agents × 96, u32 skill count, skills × 68, then
    events × 64, and whatever is left over goes into `trailing`.
- [ ] **Step 4: Run the tests and confirm they pass.**
- [ ] **Step 5: Commit** with the message `feat(axlog-format): byte-exact EVTC model (parse/render)`.

### Task 3: Columnar `AGNT` / `SKIL` / `EVNT` sections

**Files:**
- Create: `crates/axlog-format/src/columns.rs`, a small typed column writer and reader with a column
  directory.
- Create: `crates/axlog-format/src/tables.rs`, which encodes and decodes agents, skills and events.
- Test: `crates/axlog-format/src/tables.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `Evtc*` types from Task 2, and `FormatError`.
- Produces:
  - `pub fn encode_agents(a: &[EvtcAgent]) -> Vec<u8>` and
    `pub fn decode_agents(b: &[u8]) -> Result<Vec<EvtcAgent>, FormatError>`
  - The same pair for skills (`encode_skills` / `decode_skills`) and events (`encode_events` /
    `decode_events`).
  - Header and trailing bytes go in a small `HEAD` section:
    `pub fn encode_head(h: &EvtcHeader, trailing: &[u8]) -> Vec<u8>` and the matching
    `decode_head`.
- **Table section layout:**
  - u32 row count, then u16 column count;
  - per column: name length (u8), name bytes, type tag (u8), and the column's byte length (u64);
  - then the column data.
  - A reader looks columns up by name, ignores unknown ones, and errors if a required column is
    missing.
- **Event encoding (starting point):**
  - one fixed-width little-endian array per field, named like the `RawEvent` field;
  - `time` stored as the wrapping difference from the previous row (the first row is absolute);
  - the whole section is zstd-compressed by the container (level 3).

  Task 9 may change the encoding to hit its target. If it does, it adds new column names or type
  tags; it never reuses an existing one with a different meaning.

- [ ] **Step 1: Write failing tests**
  - `events_round_trip`: 10,000 events built by a seeded xorshift so every field gets varied values,
    including `u64::MAX` times and times that go backwards.
    `decode_events(&encode_events(&ev)) == ev`.
  - `agents_and_skills_round_trip`, using Task 2's synthetic tables.
  - `unknown_column_ignored`: add an extra column `"future"` to an encoded event table; it still
    decodes equal.
  - `missing_required_column_errors`: drop the `"skillid"` column; expect `Corrupt` naming it.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement `columns.rs` and `tables.rs`.**
- [ ] **Step 4: Run the tests and confirm they pass.**
- [ ] **Step 5: Commit** with the message `feat(axlog-format): columnar agent/skill/event sections`.

### Task 4: `META` section

**Files:**
- Create: `crates/axlog-format/src/meta.rs`
- Test: same file.

**Interfaces:**
- Produces `pub struct Meta`, with serde `Serialize`/`Deserialize`, `#[serde(default)]`, and every
  field optional so that absent fields are omitted:
  - `fight_id: Option<String>`: 32 lowercase hex characters;
  - `recorder_account: Option<String>`, `recorder_character: Option<String>`;
  - `producer: Option<String>`: for example `"axidps-core 1.4.0"` or `"axilog-convert 1.19.0"`;
  - `dll_version: Option<String>`, `protocol_version: Option<u32>`;
  - `map_id: Option<u32>`, `map_name: Option<String>`;
  - `start_unix_ms: Option<u64>`, `end_unix_ms: Option<u64>`;
  - `start_reason: Option<String>`, `end_reason: Option<String>`;
  - `fight_name: Option<String>`;
  - `dropped_events: Option<u64>`;
  - `pov_instid: Option<u16>`.

  Section id `*b"META"`, stored as JSON. The build string and `boss_id` aren't in `Meta`; they're
  already in `HEAD`.
- `pub fn encode_meta(m: &Meta) -> Vec<u8>` and
  `pub fn decode_meta(b: &[u8]) -> Result<Meta, FormatError>`

- [ ] **Step 1: Write failing tests**
  - `meta_round_trip`: all fields set.
  - `meta_omits_absent`: `Meta::default()` encodes to `{}`.
  - `meta_ignores_unknown_keys`: `{"fight_name":"x","later_field":1}` decodes with
    `fight_name == Some("x")`.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the tests and confirm they pass.**
- [ ] **Step 5: Commit** with the message `feat(axlog-format): META section`.

### Task 5: Public file API

**Files:**
- Modify: `crates/axlog-format/src/lib.rs`
- Create: `crates/axlog-format/src/file.rs`
- Create: `docs/AXLOG-FORMAT.md`, the byte-level format reference: container, section ids, column
  names and types, and the versioning rules from the spec.
- Test: `crates/axlog-format/tests/file.rs`

**Interfaces:**
- Consumes: Tasks 1 to 4.
- Produces:
  - `pub struct AxlogFile { pub meta: Meta, pub evtc: Evtc, pub extra: Vec<Section> }`. `extra` holds
    the opaque sections this crate version doesn't model, such as `VIEW` from stage 2 and the fact
    sections from stage 4. They're written and read back unchanged.
  - `pub fn from_evtc_bytes(evtc: &[u8], meta: Meta) -> Result<AxlogFile, FormatError>`
  - `pub fn write_axlog(f: &AxlogFile) -> Vec<u8>`. Section order: `META`, `HEAD`, `AGNT`, `SKIL`,
    `EVNT`, then `extra`. `META` is zstd-compressed too.
  - `pub fn read_axlog(bytes: &[u8]) -> Result<AxlogFile, FormatError>`
  - `pub fn read_meta(bytes: &[u8]) -> Result<Meta, FormatError>`, which decompresses `META` only.
  - `pub fn to_evtc_bytes(f: &AxlogFile) -> Vec<u8>`, which is `render_evtc`.

- [ ] **Step 1: Write failing tests** in `tests/file.rs`.
  - `evtc_bytes_round_trip`: build synthetic EVTC bytes with Task 2's `render_evtc`, then
    `to_evtc_bytes(&read_axlog(&write_axlog(&from_evtc_bytes(&b, meta)?))?) == b`.
  - `extra_sections_preserved`: an extra `VIEW` section round-trips byte-exactly.
  - `read_meta_skips_events`: a file whose `EVNT` crc has been corrupted still gives `read_meta`
    `Ok`, while `read_axlog` errors with `Checksum { section: "EVNT" }`.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement `file.rs`, and re-export the public items from `lib.rs`. Write
  `docs/AXLOG-FORMAT.md`.**
- [ ] **Step 4: Run the tests and confirm they pass.** Run `cargo test -p axlog-format -q` and
  `cargo clippy -p axlog-format -- -D warnings`.
- [ ] **Step 5: Commit** with the message `feat(axlog-format): file API (from/to EVTC, read_meta) and format reference`.

### Task 6: axilog-core reads `.axlog`

**Files:**
- Modify: `crates/axilog-core/Cargo.toml`. Add `axlog-format = { path = "../axlog-format" }`.
- Modify: `crates/axilog-core/src/evtc/container.rs`:
  - `inflate_zevtc` (lines 9-24);
  - `decode_raw` (lines 71-102).
- Modify: `crates/axilog-core/src/evtc/{mod.rs:47, header.rs:4, agent.rs:4, skill.rs:4, event.rs:1089}`.
  Add `PartialEq` to the `derive` of `RawLog`, `RawHeader`, `RawAgent`, `RawSkill`, `RawEvent` and
  `GuidMapping`.
- Modify: `crates/axilog-core/src/evtc/mod.rs`. Add `EvtcError::Axlog(String)`, or map into
  `Container`; this is the builder's choice, but the message must say ".axlog".
- Test: `crates/axilog-core/tests/axlog_input.rs`

**Interfaces:**
- Consumes: `axlog_format::{is_axlog, read_axlog, read_meta, to_evtc_bytes, from_evtc_bytes, Meta, AxlogFile}`.
- Produces:
  - **`inflate_zevtc(bytes)`:** when the input is `.axlog`, it returns
    `to_evtc_bytes(&read_axlog(bytes)?)`.
  - **`decode_raw(bytes)`:** when the input is `.axlog`, it reads the `AxlogFile` and maps it to
    `RawLog` field by field without rendering bytes. This is the fast path. Then it checks
    `revision == 1`, runs `repair::repair_orphaned_agents`, and runs `decode_guid_mappings`, exactly
    as for `.zevtc`.
    - Do the field mapping in a new fn `fn raw_from_axlog(f: &AxlogFile) -> RawLog` in a new file
      `evtc/axlog_input.rs`.
    - `RawHeader.build` is the `build` bytes up to the first NUL, converted to text the way
      `decode_header` does.
    - `RawAgent.name_raw` is the full 64 name bytes, as `decode_agents` keeps them; check this.
    - `RawSkill.name` is converted the way `decode_skills` does.
  - **`pub fn decode_raw_with_meta(bytes: &[u8]) -> Result<(RawLog, Option<axlog_format::Meta>), EvtcError>`.**
    It returns `Some(meta)` only for `.axlog` input. `decode_raw` calls it and drops the meta.
  - **`pub fn input_is_axlog(bytes: &[u8]) -> bool`**, re-exported from `axlog_format::is_axlog`.

- [ ] **Step 1: Write failing tests** in `tests/axlog_input.rs`.
  - `axlog_decodes_identically_to_zevtc`: for `fixtures/wvw-small.anon.zevtc` and every
    `fixtures/pve/*.zevtc`:
    - `let evtc = inflate_zevtc(&z)?;`
    - `let ax = write_axlog(&from_evtc_bytes(&evtc, Meta::default())?);`
    - `assert_eq!(decode_raw(&ax)?, decode_raw(&z)?)`
  - `axlog_inflates_to_same_evtc`: `inflate_zevtc(&ax)? == inflate_zevtc(&z)?`
  - `meta_only_for_axlog`: `decode_raw_with_meta(&z)?.1.is_none()`, and for the `.axlog` built with
    `fight_name: Some("t")` it is `Some` with that name.
  - `magic_not_extension` (Review Focus 4): write the `.zevtc` bytes to a temp file named `x.axlog`
    and read them back, and the reverse; both decode equal.
  - `truncated_axlog_is_container_error` (Review Focus 4): every 997th prefix of `ax` longer than 8
    bytes errors, and the error text contains "axlog". It must not be a deflate error and must not
    panic.
  - `empty_evtc_axlog` (Review Focus 3): a synthetic EVTC with no events decodes with
    `log_start_ms() == 0`.
- [ ] **Step 2: Run them and confirm they fail.** Run `cargo test -p axilog-core -q --test axlog_input`.
- [ ] **Step 3: Implement the dispatch and `raw_from_axlog`.**
- [ ] **Step 4: Run the tests and confirm they pass.** Also run `cargo test -p axilog-core -q`; the
  existing suite must stay green.
- [ ] **Step 5: Commit** with the message `feat(core): decode .axlog by magic into the same RawLog as .zevtc`.

### Task 7: Report equivalence and `input_format`

**Files:**
- Modify: `crates/axilog-schema/src/v1/envelope.rs:76-85`. Add
  `#[serde(skip_serializing_if = "Option::is_none")] pub input_format: Option<String>` to
  `AxilogMeta`. It's set to `"axlog"` only for `.axlog` input, and stays `None` for `.zevtc`, so
  `.zevtc` output is byte-identical to today's.
- Modify: `crates/axilog-schema/tests/v1-keyset.golden.txt` (or wherever the golden lives). Add the
  key, marked optional.
- Modify: `docs/NATIVE-FORMAT.md`. Document `axilog.input_format` as an additive 1.x field.
- Modify: `crates/axilog-api/src/lib.rs:44-60`. Use `decode_raw_with_meta` and set `input_format`.
  The `.axlog` meta isn't used anywhere else yet; stage 4 adds its consumers.
- Test: `crates/axilog-api/tests/axlog_equivalence.rs`
- Test: `crates/axilog-node/__test__/axlog.test.mjs`

**Interfaces:**
- Consumes: `decode_raw_with_meta` from Task 6.
- Produces: `report.axilog.input_format == Some("axlog")` for `.axlog` input.

- [ ] **Step 1: Write failing tests**
  - In `axlog_equivalence.rs`, for the wvw fixture and each pve fixture, using the
    option sets default and `everything`:
    - The native v1 JSON of the `.axlog`, with `axilog.input_format` removed, equals the `.zevtc`'s
      exactly (`serde_json::Value` equality, and the same string after serializing).
    - The ei-json is byte-identical.
    - `zevtc_report_has_no_input_format`: the `.zevtc` report has no `input_format` key at all.
  - In `axlog.test.mjs`, the converted fixture is written to a temp `.axlog`:
    - `parseFile(tmp)` deep-equals `parseFile(zevtc)`, ignoring `axilog.input_format`.
    - The same holds for `parseBuffer`.
    - `parseFileEi` is identical.
- [ ] **Step 2: Run them and confirm they fail.** Run
  `cargo test -p axilog-api -q --test axlog_equivalence`; for Node, run `npm test` in
  `crates/axilog-node` after `npm run build`.
- [ ] **Step 3: Implement.** Check that the py, cli (`main.rs:304,586`) and node-ei
  (`axilog-node/src/lib.rs:223`) paths go through `decode_raw` / `inflate_zevtc`, so they inherit
  `.axlog` support. Fix any path that reads bytes another way.
- [ ] **Step 4: Run the tests and confirm they pass,** including
  `cargo test -p axilog-schema -q` (the golden tests).
- [ ] **Step 5: Commit** with the message `feat(api): .axlog input reports identical to .zevtc, plus axilog.input_format`.

### Task 8: `axilog convert` CLI

**Files:**
- Modify: `crates/axilog-cli/src/main.rs`. Add `Cmd::Convert { input: PathBuf, output: Option<PathBuf> }`
  next to the existing variants (`enum Cmd` at line 12).
- Test: `crates/axilog-cli/tests/convert.rs`

**Interfaces:**
- Consumes: `inflate_zevtc`, `axlog_format::{from_evtc_bytes, write_axlog, Meta}`.
- Behaviour:
  - `axilog convert in.zevtc [out.axlog]` writes an `.axlog`. The default output path is the input
    path with an `.axlog` extension. `Meta` is `producer: Some(format!("axilog-convert {version}"))`
    and nothing else.
  - The write is atomic: a temp file in the same directory, then rename.
  - If the input is already `.axlog`, it exits non-zero with `input is already .axlog`.

- [ ] **Step 1: Write failing tests**
  - `convert_then_parse_matches`: run the binary (`env!("CARGO_BIN_EXE_axilog")`) on the wvw fixture
    in a temp dir. The output exists and `decode_raw` gives the same result as the fixture.
  - `convert_refuses_axlog_input`: converting the output again exits non-zero, and stderr contains
    "already .axlog".
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the tests and confirm they pass.** Run `cargo test -p axilog-cli -q --test convert`.
- [ ] **Step 5: Commit** with the message `feat(cli): axilog convert .zevtc -> .axlog`.

### Task 9: Decode benchmark, meeting the target

**Files:**
- Modify: `crates/axilog-cli/benches/pipeline.rs:45-90`. In `bench_pipeline`, build the `.axlog`
  once from `bytes`, then add:
  - `group.bench_function("decode_raw (.axlog)", ...)`;
  - a printed line with the `.zevtc` size and `.axlog` size in bytes.
- Modify: `docs/BENCHMARKS.md`. Add a dated section with fixture results, and real-log results if
  `AXILOG_BENCH_LOG` is available on this machine.
- Modify: `CHANGELOG.md`. Add an Unreleased entry for `.axlog` input, `axilog convert` and
  `input_format`.
- Possibly modify: `crates/axlog-format/src/tables.rs` (encoding tuning).

**Target (from the spec):** `decode_raw` on `.axlog` takes at most 50% of `decode_raw` on the
`.zevtc`, on the real log (583k events, 74.977 ms baseline at `BENCHMARKS.md:378-381`). On the
committed fixture, use the ~8.4-9.2 ms baseline. If no real log is available, meet the target on the
fixture and say in the benchmark notes that the real-log check is still pending.

- [ ] **Step 1: Add the bench arm, then run
  `cargo bench -p axilog-cli --bench pipeline -- decode_raw`.** Record the fixture numbers. Run the
  real-log arm only if the owner has set `AXILOG_BENCH_LOG`; never go looking in `fixtures/local/`
  for a path.
- [ ] **Step 2: If the target is missed, tune `encode_events` / `decode_events`.** Re-run the Task 3
  and Task 6 tests after each change. Options, in order:
  1. Decode straight into `Vec<RawEvent>`. Skip the `EvtcEvent` middle step in `raw_from_axlog`, so
     there's one transposition, not two.
  2. Mostly-zero u8/u32 columns (`pad`, `is_offcycle`, `overstack`, ...) become sparse: a presence
     bitmap plus the non-zero values, under a new type tag.
  3. Compress each column as its own zstd frame and decompress the frames in parallel with
     `std::thread::scope`.
  4. Lower the zstd level for `EVNT`.

  Stop at the first option that meets the target, and record each attempt's numbers in
  `BENCHMARKS.md`.
- [ ] **Step 3: Run the full checks:**
  - `cargo test -p axlog-format -q`;
  - `cargo test -p axilog-core -q`;
  - `cargo test -p axilog-api -q`;
  - `cargo test -p axilog-cli -q`;
  - `cargo clippy --workspace -- -D warnings`;
  - Node: `npm test`.
- [ ] **Step 4: Commit** with the message `perf(axlog-format): decode benchmark and encoding tuned to <result>`.

---

## Later stages (separate plans, after this merges)

- **Stage 2, axidps:**
  - At `main.rs:812-819`, call `from_evtc_bytes(encoded_zevtc_body, meta_from(fight, registry))`.
  - Add the `VIEW` section (`LogView`) as an `extra`, through `write_log_atomic_with`.
  - Retire `.axilog`, while still reading old ones in `past_fights.rs`.
  - Add the AXID revision 3 fight-id row.
- **Stage 3, axibridge:** when it sees a `.zevtc`, parse its paired `.axlog` (naming fixed in
  stage 2) if it exists. Upload
  the `.zevtc`. Hash the file that was parsed.
- **Stage 4, facts:** one plan per section (`SQAD`, `REVV`, `BUFS`, `TRGT`), each covering the axidps
  capture, the section codec in `axlog-format`, the additive native-report fields, and the axibridge
  switch-over.
