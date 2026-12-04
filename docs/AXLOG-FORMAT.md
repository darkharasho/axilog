# `.axlog` format reference (v1.0)

Byte-level reference for the container and the sections written by `axlog-format` 1.0.
Design rationale is in `docs/superpowers/specs/2026-12-03-axlog-format-design.md`.
All integers are little-endian.

## Container

```text
header     magic[8] = "AXLOG\0\r\n"
           major u16, minor u16        (this release: 1.0)
           flags u32                   (0, reserved)
           section_count u32                                  (20 bytes total)
directory  section_count entries of 33 bytes:
           id[4] (fourcc), codec u8 (0 = none, 1 = zstd),
           offset u64, stored_len u64, raw_len u64, crc32c u32
sections   stored bytes, in directory order
```

- `offset` is from the start of the file and must lie at or after the end of the directory.
- `crc32c` covers the stored (possibly compressed) bytes, so a section is verified before it is
  decompressed.
- `raw_len` is the uncompressed length. A reader refuses a `raw_len` above 64 times the file
  size (floor 1 MiB) and checks the decoded length matches.
- Every section is compressed on its own, so a reader can decode one section without the rest.
  This crate writes every section with zstd level 3, except `EVNT`, which it stores with codec
  0 because each of its columns is already its own zstd frame (type tag 14, below).
- A file whose first bytes are the magic is an `.axlog` file whatever its extension.

## Sections

Order as written: `META`, `HEAD`, `AGNT`, `SKIL`, `EVNT`, then any extra sections.

| Id | Encoding | Contents |
|---|---|---|
| `META` | JSON object | Recording metadata. Every field is optional and absent fields are omitted. Unknown keys are ignored. A missing `META` reads as empty metadata. |
| `HEAD` | column table, 1 row | The EVTC header and any trailing bytes. |
| `AGNT` | column table | Agent table. |
| `SKIL` | column table | Skill table. |
| `EVNT` | column table | Event table. Written with codec 0; its columns are zstd columns (tag 14). |

`HEAD`, `AGNT`, `SKIL` and `EVNT` are required; a missing one is an error naming it.
Section ids are unique within a file; a duplicate id makes the file corrupt (`read_container`
returns `Corrupt` naming it) and `write_axlog` panics on duplicate extras.
Other section ids (`VIEW`, the stage 2 and stage 4 fact sections) are carried through as
opaque bytes by `read_axlog` and `write_axlog`.

### Column table

```text
rows u32, column_count u16
per column: name_len u8, name bytes (UTF-8), type_tag u8, data_len u64
column data, in directory order
```

Readers look columns up by name and ignore unknown ones. A fixed-width column must hold
exactly `rows * width` bytes.

Any fixed-width column (tags 1-12) may instead be stored as a **zstd column**, tag 14:

```text
inner_tag u8      the column's own type tag (1-12)
raw_len u64       must equal rows * width(inner_tag)
frame             one zstd frame that inflates to exactly raw_len bytes
```

A reader asking for a column of type T accepts either tag T or tag 14 with inner tag T, and
gives the same values. Each zstd column is a separate frame, so a reader can inflate a table's
columns in parallel; `axlog-format` does, on scoped threads. Blob columns (tag 13) are never
zstd columns.

Size bound, checked from the directories before anything is inflated:

- Zstd columns are only allowed in a section stored with codec 0. A column table in a codec-1
  section that contains a tag-14 column is corrupt, so compression never nests.
- In a table, the zstd columns' `raw_len` values may total at most 64 times the table's byte
  length (floor 1 MiB).

Together these keep every inflated byte within the container's rule. A codec-1 section
inflates to at most 64 times the file size. Codec-0 tables are bytes of the file, so their
zstd columns inflate to at most 64 times the file size in total, plus the 1 MiB floor per
table.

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
| 13 | blob | any (not tied to rows) |
| 14 | zstd column | any; inflates to `rows * width(inner_tag)` |

### `HEAD` columns (1 row)

| Column | Type |
|---|---|
| `build` | bytes8 |
| `revision` | u8 |
| `boss_id` | u16 |
| `tail` | u8 |
| `trailing` | blob: bytes after the last whole 64-byte event |

### `AGNT` columns

`addr` u64, `prof` u32, `is_elite` u32, `toughness` i16, `concentration` i16, `healing` i16,
`hitbox_width` u16, `condition` i16, `hitbox_height` u16, `name` bytes64 (stored raw: bytes
after the first NUL and non-UTF-8 bytes are kept), `pad` bytes4.

### `SKIL` columns

`id` i32, `name` bytes64 (raw).

### `EVNT` columns

`time` u64 (delta from the previous event, wrapping, first row from 0), `src_agent` u64,
`dst_agent` u64, `value` i32, `buff_dmg` i32, `overstack` u32, `skillid` u32, `src_instid` u16,
`dst_instid` u16, `src_master_instid` u16, `dst_master_instid` u16, then u8 columns `iff`,
`buff`, `result`, `is_activation`, `is_buffremove`, `is_ninety`, `is_fifty`, `is_moving`,
`is_statechange`, `is_flanking`, `is_shields`, `is_offcycle`, then `pad` u32.

This crate writes every `EVNT` column as a zstd column (tag 14, level 3) and the section with
codec 0. It reads `EVNT` either way: plain columns in a zstd section, as the first stage 1
builds wrote, also decode.

Rendering the tables back gives the original EVTC bytes exactly, including trailing bytes.

## Versioning

- Readers skip section ids they do not know, and ignore columns they do not know.
- Adding a section or a column is a minor bump. A reader with a lower minor version still reads
  the file.
- Removing a section or changing its meaning needs a major bump. A reader refuses a higher
  major version with an `UnsupportedMajor` error.
- Corruption is reported per section: a checksum mismatch names the section.
