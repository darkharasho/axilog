//! The `.axlog` combat log format.

pub mod container;
pub mod error;

pub use container::{
    is_axlog, read_container, read_section_from, write_container, Codec, Container, Section, SectionId, MAGIC, VERSION,
};
pub use error::FormatError;
pub mod evtc;
pub mod columns;
pub mod tables;
pub mod meta;
pub mod file;
pub mod results;
pub mod squad;
pub mod stats;
pub mod target;

pub use file::{
    add_section, check_axlog, from_evtc_bytes, read_axlog, read_axlog_tables, read_meta, read_meta_from, to_evtc_bytes, write_axlog,
    AxlogFile, AxlogTables,
};
pub use meta::Meta;
pub use tables::EventColumns;
pub use results::{decode_results, encode_results, StoredResults, RSLT_ID};
pub use squad::{
    decode_squad, encode_squad, SquadMember, SquadRoster, SquadRow, KIND_JOIN, KIND_LEAVE, KIND_READY, KIND_READY_CHECK,
    KIND_ROLE, KIND_SUBGROUP, SQAD_ID, SQUAD_WIDE,
};
pub use stats::{
    decode_stats, encode_stats, StatRow, STAT_ATTR_COLUMNS, STAT_ID, STAT_KIND_CORE, STAT_KIND_GEAR, STAT_KIND_GEAR_ALT,
};
pub use target::{decode_targets, encode_targets, TargetRow, TRGT_ID};
