# `.axlog` format reference (v1.3)

This is the contract for `.axlog` 1.3. A writer or reader built from this document alone must
interoperate with `axlog-format`: files it writes must read here, and files written here must
read there. Design rationale is in `docs/superpowers/specs/2026-12-03-axlog-format-design.md`.

The key words MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. "Refuse" means the
reader reports an error for the file (or for the section, where that is stated) instead of
returning data. The error names in brackets are the ones `axlog-format` returns
(`FormatError`); other implementations may name them differently.

All integers are little-endian. All lengths and offsets are in bytes.

## Container

```text
header     magic[8] = "AXLOG\0\r\n"
           major u16, minor u16        (this version: 1, 1)
           flags u32
           section_count u32                                  (20 bytes total)
directory  section_count entries of 33 bytes:
           id[4], codec u8, offset u64, stored_len u64, raw_len u64, crc32c u32
sections   stored bytes
```

A file whose first 8 bytes are the magic is an `.axlog` file, whatever its extension.

### Header

- Writers of this version MUST write major 1 and minor 1.
- Readers MUST refuse a major version other than the one they implement
  [`UnsupportedMajor`]. Readers MUST accept any minor version.
- Writers MUST write `flags` as 0. Readers MUST ignore `flags`. A later minor version may only
  give a flag bit a meaning that is safe to ignore (a hint). Anything a reader must understand
  to read the file correctly needs a new major version.

### Directory

Let `dir_end = 20 + 33 * section_count` and `B = max(64 * file_len, 1 MiB)`, the file's
**inflation budget** (`1 MiB` = 1,048,576).

For every entry:

- `id` is four bytes, conventionally ASCII (a fourcc). Ids MUST be unique within a file;
  readers MUST refuse a duplicate [`Corrupt`].
- `offset >= dir_end` and `offset + stored_len <= file_len`; otherwise readers MUST refuse
  [`Truncated`].
- The stored ranges `[offset, offset + stored_len)` of sections with `stored_len > 0` MUST NOT
  overlap; readers MUST refuse overlapping ranges [`Corrupt`]. Gaps between sections are
  allowed. Writers SHOULD store sections back to back in directory order.
- `codec` is 0 (none) or 1 (zstd). For codec 0, `raw_len` MUST equal `stored_len`; readers
  MUST refuse otherwise [`Corrupt`].
- The sum of `raw_len` over all entries MUST be at most `B`; readers MUST refuse otherwise,
  before decoding any section [`Corrupt`].
- `crc32c` is CRC-32C (Castagnoli) of the stored bytes, so a section is verified before it is
  decompressed. Readers MUST verify it before using a section and refuse that section on a
  mismatch, naming it [`Checksum`]. A bad section that a reader does not use does not make the
  file unreadable.
- For codec 1, the stored bytes MUST decompress to exactly `raw_len` bytes [`Corrupt`].
- A reader that needs a section stored with a codec it does not know MUST refuse it
  [`Corrupt`]. A reader MUST NOT fail because a section it does not need uses an unknown codec.

### zstd

Codec 1 sections and zstd columns (tag 14, below) hold zstd data (RFC 8878):

- Writers MUST NOT use dictionaries (the frame's dictionary id is absent or 0).
- Writers MUST keep the window size at or below 2^27 bytes (128 MiB). Readers MUST accept
  windows up to 2^27 and MAY refuse larger ones.
- The data MAY be several concatenated frames; readers MUST accept that and decode the frames
  in order. Writers SHOULD write one frame and SHOULD record its content size.
- Readers MUST NOT depend on the frame's content-size field; `raw_len` is authoritative.

## Sections

| Id | Required | Encoding | Contents |
|---|---|---|---|
| `META` | no | JSON object | Recording metadata. A missing `META` reads as empty metadata. |
| `HEAD` | yes | column table, 1 row | The EVTC header and any trailing bytes. |
| `AGNT` | yes | column table | Agent table. |
| `SKIL` | yes | column table | Skill table. |
| `EVNT` | yes | column table | Event table. |
| `RSLT` | no | column table, 1 row | Parse results stored by the writer. |
| `SQAD` | no | column table | Squad roster and its changes over the fight. |
| `TRGT` | no | column table | The recorder's target over the fight. |
| `STAT` | no | column table | Players' attributes over the fight. |

- A file MUST contain `HEAD`, `AGNT`, `SKIL` and `EVNT`. Readers MUST refuse a file missing
  one, naming it [`Corrupt`].
- Readers MUST ignore sections whose ids they do not know. Other ids (`VIEW`, the stage 2 and
  stage 4 fact sections) are defined by later versions.
- Writers MAY store any section with codec 0 or 1, except that a column table holding a zstd
  column (tag 14) MUST be stored with codec 0. Readers MUST accept either codec for every
  section above.
- `axlog-format` writes `META`, `HEAD`, `AGNT`, `SKIL` and `EVNT` in that order, then any
  other sections. Readers MUST NOT depend on section order.

### `RSLT`

Parse results the writer stored, so a reader can serve them instead of analysing the fight
again. A one-row column table, normally stored with codec 1. `RSLT` is a render of the file
as it stands when it is computed, so a writer MUST add `SQAD`, `TRGT` and `STAT` (and any
other section that changes the render) before computing and adding `RSLT`; stored results
computed earlier are served without the blocks those sections add. Columns:

| Column | Type | Meaning |
|---|---|---|
| `results_version` | u32 | Version of the results and of the JSON shapes in `native` and `ei`. |
| `options` | u8 | The resolved render flags, as the bits below. Bits 6 and 7 MUST be zero. |
| `generated_from` | blob, UTF-8 | The file name the results were generated from. |
| `native` | blob, optional | The native JSON document. Absent: that output is not held. |
| `ei` | blob, optional | The EI JSON document. Absent: that output is not held. |

| `options` bit | Flag |
|---|---|
| 0 | replay |
| 1 | skill_damage |
| 2 | timeseries |
| 3 | missiles |
| 4 | rotation |
| 5 | modifiers |

- Readers that use `RSLT` MUST treat any error in it (checksum, codec, table, JSON) as absent
  results, never as an error for the file.
- Readers MUST NOT serve `RSLT` from a file they would refuse to parse. `axilog-api` serves it
  only when every section's checksum matches, `META` (if present) decodes, `HEAD`, `AGNT`,
  `SKIL` and `EVNT` are present and their zstd columns fit the inflation budget; otherwise it
  parses the file, which reports the error.
- Results are platform-independent: axilog computes them with the same pure-Rust float math
  on every platform, so a file written on one OS serves the same numbers on another.
- A writer that changes `HEAD`, `AGNT`, `SKIL` or `EVNT` MUST drop `RSLT`: the results describe
  those exact events.
- `results_version` and the JSON shapes are axilog's (`axilog_api::results::RESULTS_VERSION`),
  so other readers may ignore the section.
- Readers that do not use `RSLT` skip it like any unknown section.

### `SQAD`

The squad roster over the fight: who was a squad member and how their subgroup, role and
ready state changed. One row per change. Normally stored with codec 1. A writer MUST add
`SQAD` before it computes and adds `RSLT`, because `RSLT` is a render of the file as it
stands. Columns:

| Column | Type | Meaning |
|---|---|---|
| `time` | u64 | Change time, EVTC time base (the same milliseconds as `EVNT` rows). |
| `member` | u16 | Index into `members`, or `0xFFFF` for a squad-wide row. |
| `kind` | u8 | What changed, from the table below. |
| `value` | u8 | The new value, per kind. |
| `members` | blob, UTF-8 JSON | Array of `{"account": string, "character": string, "guid": string or null}` in index order. `guid` is 32 lowercase hex characters, or null when unknown. |

| `kind` | Name | `value` |
|---|---|---|
| 1 | join | 0 |
| 2 | leave | 0 |
| 3 | subgroup | subgroup, 1-15 |
| 4 | role | protocol role byte, stored raw |
| 5 | ready | 0 or 1 |
| 6 | ready_check | 1 start, 0 end; `member` is `0xFFFF` |

- All five columns are required; a missing one, a wrong tag, or `members` that is not the JSON
  above (including a `guid` that is not 32 lowercase hex characters or null) makes the section
  corrupt [`Corrupt`].
- Every `member` MUST be less than the number of entries in `members`, or `0xFFFF`; readers
  MUST refuse the section otherwise [`Corrupt`].
- Readers MUST keep and ignore rows whose `kind` they do not know, and ignore unknown columns.
- Only squad members appear: `members` holds no name, account or guid of anyone outside the
  squad.
- Zero rows with a non-empty `members` is valid.
- Readers that use `SQAD` MUST treat any error in it as an absent roster, never as an error for
  the file. Readers that do not use it skip it like any unknown section.

### `TRGT`

The recorder's target over the fight. One row per change, in time order. Normally stored with
codec 1. Columns:

| Column | Type | Meaning |
|---|---|---|
| `time` | u64 | Change time, EVTC time base (the same milliseconds as `EVNT` rows). |
| `agent` | u64 | The target's agent address (the `addr` of its `AGNT` row), or 0 when the target was cleared. |

- Both columns are required; a missing one or a wrong tag makes the section corrupt
  [`Corrupt`]. Readers MUST ignore unknown columns.
- The first row is the target at fight start (its `time` is the fight's start) when the
  recorder had one.
- A non-zero `agent` MUST be the address of a row in `AGNT`. Writers drop target changes to an
  agent that is not in `AGNT`; a clear is still written as 0.
- Zero rows is valid.
- Readers that use `TRGT` MUST treat any error in it as an absent section, never as an error
  for the file. Readers that do not use it skip it like any unknown section.

### `STAT`

Players' attributes over the fight. One row per change per agent and kind. Normally stored with
codec 1. Columns:

| Column | Type | Meaning |
|---|---|---|
| `time` | u64 | Change time, EVTC time base (the same milliseconds as `EVNT` rows). |
| `agent` | u64 | The agent's address (the `addr` of its `AGNT` row). |
| `kind` | u8 | Which attributes the row holds, from the table below. |
| `level` | u16 | Character level for `core`; 0 for the gear kinds. |
| `a0` ... `a11` | i16 each | The 12 attributes in the game's order (index 1 power ... 7 condition damage, 9 expertise), stored raw. |

| `kind` | Name | Attributes |
|---|---|---|
| 1 | core | The effective attributes the game holds for the character. |
| 2 | gear | Attributes from gear, first equipment set. |
| 3 | gear_alt | Attributes from gear, alternate equipment set. |

- All sixteen columns are required; a missing one or a wrong tag makes the section corrupt
  [`Corrupt`].
- The first row per agent and kind is its value at fight start (its `time` is the fight's
  start); later rows are changes.
- Every `agent` MUST be the address of a row in `AGNT`. Writers drop rows for agents that are
  not in it. The section holds addresses only, never names, accounts or guids.
- Readers MUST keep and ignore rows whose `kind` they do not know, and ignore unknown columns.
- Zero rows is valid.
- Readers that use `STAT` MUST treat any error in it as an absent section, never as an error
  for the file. Readers that do not use it skip it like any unknown section.

### `META`

A UTF-8 JSON object. Every key is optional.

- Writers SHOULD omit an absent value rather than write `null`; readers MUST treat `null` as
  absent.
- Readers MUST ignore keys they do not know.
- A known key with the wrong JSON type, or a number out of range or not an integer, makes
  `META` corrupt [`Corrupt`]. So does a known key that appears twice, and any input that is not a
  JSON object. Writers MUST NOT repeat a key.

| Key | JSON type | Meaning |
|---|---|---|
| `fight_id` | string | 128-bit fight id as 32 lowercase hex characters. Producer contract: readers do not validate it. |
| `recorder_account` | string | Account name of the recording player. |
| `recorder_character` | string | Character name of the recording player. |
| `producer` | string | Writing program and version, e.g. `"axidps-core 1.4.0"`, `"axilog-convert 1.19.0"`. |
| `dll_version` | string | Recorder DLL version. |
| `protocol_version` | integer, u32 | Recorder protocol version. |
| `map_id` | integer, u32 | Game map id. |
| `map_name` | string | Map name. |
| `start_unix_ms` | integer, u64 | Fight start, Unix time in milliseconds. |
| `end_unix_ms` | integer, u64 | Fight end, Unix time in milliseconds. |
| `start_reason` | string | Why recording started. |
| `end_reason` | string | Why recording ended. |
| `fight_name` | string | Fight name. |
| `dropped_events` | integer, u64 | Events the recorder dropped. |
| `pov_instid` | integer, u16 | Instance id of the recording player. |

### Column table

```text
rows u32, column_count u16
per column: name_len u8, name bytes (UTF-8), type_tag u8, data_len u64
column data, in directory order, back to back after the directory
```

Readers find columns by name. Rules:

- A column's data MUST lie within the section [`Corrupt`]. Readers ignore any bytes after the
  last column; writers MUST NOT write any.
- Names MUST be valid UTF-8 [`Corrupt`] and unique within a table: readers MUST refuse a table
  in which a name appears twice, whatever the columns' tags [`Corrupt`].
- A column with a fixed-width tag (1-6 and 10-12 below) MUST hold exactly `rows * width` bytes
  [`Corrupt`].
- A blob column (tag 13) may have any length; it is not tied to `rows`.
- A column with a tag the reader does not know (0, 7-9, 15-255 in this version) is accepted at
  any length and ignored.
- A required column that is missing makes the table corrupt, naming the column [`Corrupt`].
- A required column with the wrong tag makes the table corrupt [`Corrupt`]. A column of type T
  is found under tag T, or as a zstd column (tag 14) with inner tag T; both give the same
  values.

| Tag | Type | Width |
|---|---|---|
| 1 | u8 | 1 |
| 2 | u16 | 2 |
| 3 | u32 | 4 |
| 4 | u64 | 8 |
| 5 | i16 | 2 |
| 6 | i32 | 4 |
| 10 | bytes64 | 64 |
| 11 | bytes4 | 4 |
| 12 | bytes8 | 8 |
| 13 | blob | any, not tied to `rows` |
| 14 | zstd column | see below |

Tags 7, 8 and 9 are unassigned.

#### Zstd columns (tag 14)

A fixed-width column may be stored compressed as its own zstd data:

```text
inner_tag u8      the column's own type tag
raw_len u64       the column's uncompressed length
data              zstd data that decompresses to exactly raw_len bytes
```

- `data_len` MUST be at least 9 [`Corrupt`].
- Writers of this version MUST use a fixed-width inner tag (1-6, 10-12) and MUST set `raw_len`
  to `rows * width(inner_tag)`. Blob columns are never zstd columns.
- If the reader knows the inner tag's width, `raw_len` MUST equal `rows * width`; readers MUST
  refuse otherwise [`Corrupt`].
- If the reader does not know the inner tag (anything outside 1-6, 10-12, including 13 and
  14), the column is an unknown column: readers MUST accept the table, MUST NOT require any
  relation between `raw_len` and `rows`, and MUST NOT decompress it. Asking for that column as
  any type the reader knows is a type mismatch [`Corrupt`]. This lets a later minor version
  add a fixed-width type and store it compressed.
- Decompressing MUST give exactly `raw_len` bytes [`Corrupt`]. Each zstd column is separate
  data, so a reader can decompress a table's columns in parallel; `axlog-format` does, on
  scoped threads.
- A column table holding a zstd column MUST be in a codec-0 section. Readers MUST refuse a
  table in a codec-1 section that holds one, before decompressing anything [`Corrupt`], so
  compression never nests.

### Size rules

Readers check these from the directories, before decompressing anything:

1. The sum of every section's `raw_len` is at most `B` (see Directory).
2. In the column tables a reader decodes, the `raw_len` of every zstd column, known and unknown
   inner tags alike, adds up to at most `B` minus the sum in rule 1. Readers MUST refuse a
   table that takes the total over [`Corrupt`].

Writers MUST keep the sum of every section's `raw_len` plus the `raw_len` of every zstd column
in every column-table section at or below `B`. A reader that decodes only some tables then
always stays within it. Together the rules bound everything a reader inflates by
`max(64 * file_len, 1 MiB)`, whatever the file says.

Rule 2 can only fail when data compresses more than 64:1 overall, such as a long run of
identical events. `axlog-format`'s writer then writes the file uncompressed instead: every
section codec 0 and `EVNT` as plain columns (see "Writer behaviour").

### `HEAD` columns (1 row)

`rows` MUST be 1 [`Corrupt`]. All columns are required.

| Column | Type |
|---|---|
| `build` | bytes8 |
| `revision` | u8 |
| `boss_id` | u16 |
| `tail` | u8 |
| `trailing` | blob: the EVTC bytes after the last whole 64-byte event |

### `AGNT` columns

All required, one row per agent:

`addr` u64, `prof` u32, `is_elite` u32, `toughness` i16, `concentration` i16, `healing` i16,
`hitbox_width` u16, `condition` i16, `hitbox_height` u16, `name` bytes64 (stored raw: bytes
after the first NUL and non-UTF-8 bytes are kept), `pad` bytes4.

### `SKIL` columns

All required, one row per skill: `id` i32, `name` bytes64 (raw).

### `EVNT` columns

All required, one row per event:

`time` u64 (delta from the previous event's time, wrapping; the first row's delta is from 0),
`src_agent` u64, `dst_agent` u64, `value` i32, `buff_dmg` i32, `overstack` u32, `skillid` u32,
`src_instid` u16, `dst_instid` u16, `src_master_instid` u16, `dst_master_instid` u16, then u8
columns `iff`, `buff`, `result`, `is_activation`, `is_buffremove`, `is_ninety`, `is_fifty`,
`is_moving`, `is_statechange`, `is_flanking`, `is_shields`, `is_offcycle`, then `pad` u32.

`src_agent` and `dst_agent` hold the EVTC values unchanged: agent addresses in most rows, other
data in some statechange rows.

Rendering the four tables back as EVTC (header, agent count and agents, skill count and skills,
64-byte revision-1 events, then `trailing`) gives the original EVTC bytes exactly.

## Versioning

- 1.1 added `RSLT`.
- 1.2 added `SQAD`; readers that predate it skip it.
- 1.3 added `TRGT` and `STAT`; readers that predate them skip them.
- Adding a section, a column, a column type tag, a `META` key, or a codec for sections that
  readers can skip is a minor version bump. A reader with a lower minor version still reads the
  file, skipping what it does not know.
- A major version bump is needed to remove a section or column, change the meaning, type or
  encoding of an existing one, give `flags` a meaning a reader must understand, or store any
  1.0 section (`META`, `HEAD`, `AGNT`, `SKIL`, `EVNT`) with a codec other than 0 or 1.
- Readers refuse a different major version [`UnsupportedMajor`].
- Corruption is reported per section: a checksum mismatch names the section. A file with
  `RSLT` and a corrupt section is not served from `RSLT`, so the error is still reported.

## Writer behaviour (`axlog-format`)

Not part of the format; recorded so files from this crate are predictable.

- `write_axlog` stores `META`, `HEAD`, `AGNT` and `SKIL` with codec 1 (zstd level 3), and
  `EVNT` with codec 0 with every column a zstd column (level 3). If that layout breaks the size
  rules, it writes every section with codec 0 and `EVNT` as plain columns instead, which always
  fits. It returns an error, never a partial file, for a reserved or duplicate extra section id,
  a table over `u32::MAX` rows, a zstd failure, or output that would still be refused.
- `read_axlog` keeps sections it does not know in `AxlogFile::extra`, with their codec, and
  `write_axlog` writes them back unchanged with that codec. Sections stored with a codec this
  crate does not know are dropped. Unknown columns inside `HEAD`, `AGNT`, `SKIL` and `EVNT`,
  unknown `META` keys and the header's minor version and flags are not kept: a
  `read_axlog` -> `write_axlog` round trip drops them and writes version 1.3. Only unknown
  sections are carried through.
- `add_section(axlog, section)` appends one section to an existing file. It copies every
  existing section's stored bytes, codec and checksum unchanged (nothing is recompressed, and
  damage in an existing section stays detectable), compresses the new section per its codec,
  and writes version 1.3. It returns an error for a reserved or duplicate id, or when the result
  would be refused by the size rules above. `AxlogFile::extra` and `write_axlog` carry
  `RSLT` like any unknown section, so a caller that changes the events must remove it.
- `read_axlog` and `read_axlog_tables` also read `EVNT` stored as plain columns in a codec-1
  section, the layout the first stage 1 builds wrote.
