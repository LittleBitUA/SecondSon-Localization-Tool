//! Error type of the crate.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    /// Structural problem of an XPPS file or of an edit (mirrors Python `XppsError`).
    #[error("{0}")]
    Xpps(String),
    #[error("I/O error ({path}): {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Other(String),
}

impl CoreError {
    pub fn xpps<S: Into<String>>(s: S) -> CoreError {
        CoreError::Xpps(s.into())
    }
    pub fn io<P: AsRef<std::path::Path>>(p: P, e: std::io::Error) -> CoreError {
        CoreError::Io { path: p.as_ref().display().to_string(), source: e }
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;

/// `Err(CoreError::Xpps(format!(..)))` shortcut.
#[macro_export]
macro_rules! xerr {
    ($($arg:tt)*) => { $crate::error::CoreError::Xpps(format!($($arg)*)) };
}
