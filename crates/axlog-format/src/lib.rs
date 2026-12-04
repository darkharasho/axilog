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

pub use file::{
    from_evtc_bytes, read_axlog, read_axlog_tables, read_meta, read_meta_from, to_evtc_bytes, write_axlog,
    AxlogFile, AxlogTables,
};
pub use meta::Meta;
pub use tables::EventColumns;
