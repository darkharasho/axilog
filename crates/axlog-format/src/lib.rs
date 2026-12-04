//! The `.axlog` combat log format.

pub mod container;
pub mod error;

pub use container::{
    is_axlog, read_container, write_container, Codec, Container, Section, SectionId, MAGIC, VERSION,
};
pub use error::FormatError;
pub mod evtc;
pub mod columns;
pub mod tables;
pub mod meta;
