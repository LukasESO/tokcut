//! Fast, deterministic token estimation and repository context packing.
//!
//! The built-in counter is an offline heuristic, not an exact implementation
//! of any model-specific tokenizer. Use [`TokenCounter`] to provide a
//! model-specific counter when exact token IDs are required.

mod packer;
mod tokenizer;
mod walker;

pub use packer::{pack_context, OutputFormat, PackOptions};
pub use tokenizer::{estimate_tokens, DefaultTokenCounter, TokenCounter};
pub use walker::{scan_directory, scan_directory_with_options, FileReport, ScanOptions};

/// Errors returned by directory scanning and context packing.
#[derive(Debug, thiserror::Error)]
pub enum TokcutError {
    /// An I/O operation failed for a path.
    #[error("I/O error for {path}: {source}")]
    Io {
        /// The path that could not be accessed.
        path: std::path::PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A directory walker reported an error.
    #[error("directory traversal failed: {0}")]
    Walk(String),
    /// A path could not be represented relative to the scan root.
    #[error("failed to make path relative: {0}")]
    InvalidPath(std::path::PathBuf),
    /// A glob pattern is invalid.
    #[error("invalid glob pattern: {0}")]
    InvalidGlob(String),
    /// A report refers to a file that cannot be read for packing.
    #[error("failed to read {path} while packing: {source}")]
    PackIo {
        /// The path that could not be read.
        path: std::path::PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A report path is not a valid relative path.
    #[error("invalid relative file path: {0}")]
    InvalidReportPath(String),
    /// JSON serialization failed.
    #[error("failed to serialize JSON: {0}")]
    Json(#[from] serde_json::Error),
}
