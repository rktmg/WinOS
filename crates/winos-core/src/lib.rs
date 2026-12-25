//! Platform-independent core of WinOS.
pub mod archive;
pub mod assets;
pub mod backup;
pub mod model;
pub mod paths;
pub mod pe;
pub mod registry;
pub mod store;

/// Errors shown to the user carry a plain sentence; the cause is kept for the log.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}: {1}")]
    Io(String, #[source] std::io::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("Not enough storage: {need_mb} MB needed, {free_mb} MB free")]
    NoSpace { need_mb: u64, free_mb: u64 },
    #[error("Cancelled")]
    Cancelled,
}
pub type Result<T> = std::result::Result<T, Error>;

pub trait IoContext<T> {
    fn ctx(self, what: impl Into<String>) -> Result<T>;
}
impl<T> IoContext<T> for std::io::Result<T> {
    fn ctx(self, what: impl Into<String>) -> Result<T> {
        self.map_err(|e| Error::Io(what.into(), e))
    }
}
pub fn invalid<T>(s: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(s.into()))
}
