/// Errors from reading or writing an `.axlog` file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormatError {
    #[error("not an axlog file (bad magic)")]
    BadMagic,
    #[error("unsupported axlog major version {0}")]
    UnsupportedMajor(u16),
    #[error("truncated axlog file: {what}")]
    Truncated { what: String },
    #[error("checksum mismatch in section {section}")]
    Checksum { section: String },
    #[error("corrupt axlog file: {0}")]
    Corrupt(String),
    /// The input cannot be written as `.axlog` (a reserved or duplicate extra section id, too
    /// many rows, a zstd failure, or output this crate's reader would refuse).
    #[error("cannot write axlog file: {0}")]
    Write(String),
}
