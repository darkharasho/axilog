/// Errors from reading an `.axlog` container.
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
}
