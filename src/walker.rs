//! Parallel, ignore-aware repository traversal.

use crate::{estimate_tokens, TokcutError};
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A per-file token estimate and metadata record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileReport {
    /// File path relative to the scan root, normalized to `/` separators.
    pub path: String,
    /// Estimated number of tokens in the file.
    pub tokens: usize,
    /// File size in bytes.
    pub bytes: u64,
}

/// Options controlling directory traversal.
#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// File glob patterns to include; an empty list includes every file.
    pub include: Vec<String>,
    /// File glob patterns to exclude.
    pub exclude: Vec<String>,
    /// Files larger than this many bytes are skipped.
    pub max_file_size: u64,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            include: Vec::new(),
            exclude: Vec::new(),
            max_file_size: 1_048_576,
        }
    }
}

/// Scans a directory with default options and returns reports sorted by path.
pub fn scan_directory(path: impl AsRef<Path>) -> Result<Vec<FileReport>, TokcutError> {
    scan_directory_with_options(path, &ScanOptions::default())
}

/// Scans a directory in parallel, respecting Git ignores and `.tokcutignore`.
///
/// Binary files containing a null byte and files larger than
/// [`ScanOptions::max_file_size`] are skipped. The result is sorted by
/// normalized relative path so it is deterministic across worker counts.
pub fn scan_directory_with_options(
    path: impl AsRef<Path>,
    options: &ScanOptions,
) -> Result<Vec<FileReport>, TokcutError> {
    let root = path.as_ref();
    if !root.is_dir() {
        return Err(TokcutError::Io {
            path: root.to_path_buf(),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "scan path is not a directory",
            ),
        });
    }

    let include = build_globset(&options.include)?;
    let exclude = build_globset(&options.exclude)?;
    let reports = Mutex::new(Vec::new());
    let errors = Mutex::new(Vec::new());
    let mut builder = WalkBuilder::new(root);
    builder
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .add_ignore(root.join(".tokcutignore"));

    builder.build_parallel().run(|| {
        Box::new(|result| {
            let entry = match result {
                Ok(entry) => entry,
                Err(error) => {
                    if let Ok(mut collected) = errors.lock() {
                        collected.push(error.to_string());
                    }
                    return ignore::WalkState::Continue;
                }
            };
            if entry.file_name() == ".git" {
                return ignore::WalkState::Skip;
            }
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                return ignore::WalkState::Continue;
            }
            let file_path = entry.path();
            let relative = match file_path.strip_prefix(root) {
                Ok(path) => path,
                Err(_) => {
                    if let Ok(mut collected) = errors.lock() {
                        collected.push(format!(
                            "path is outside scan root: {}",
                            file_path.display()
                        ));
                    }
                    return ignore::WalkState::Continue;
                }
            };
            let relative = normalize_path(relative);
            if (!options.include.is_empty() && !include.is_match(&relative))
                || exclude.is_match(&relative)
            {
                return ignore::WalkState::Continue;
            }
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) => {
                    if let Ok(mut collected) = errors.lock() {
                        collected.push(format!("{}: {error}", file_path.display()));
                    }
                    return ignore::WalkState::Continue;
                }
            };
            if metadata.len() > options.max_file_size {
                return ignore::WalkState::Continue;
            }
            let bytes = match std::fs::read(file_path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    if let Ok(mut collected) = errors.lock() {
                        collected.push(format!("{}: {error}", file_path.display()));
                    }
                    return ignore::WalkState::Continue;
                }
            };
            if bytes.contains(&0) {
                return ignore::WalkState::Continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            let report = FileReport {
                path: relative,
                tokens: estimate_tokens(&text),
                bytes: bytes.len() as u64,
            };
            if let Ok(mut collected) = reports.lock() {
                collected.push(report);
            }
            ignore::WalkState::Continue
        })
    });

    let mut walk_errors = errors
        .into_inner()
        .map_err(|_| TokcutError::Walk("error collection lock was poisoned".to_owned()))?;
    if let Some(error) = walk_errors.pop() {
        return Err(TokcutError::Walk(error));
    }
    let mut reports = reports
        .into_inner()
        .map_err(|_| TokcutError::Walk("report collection lock was poisoned".to_owned()))?;
    reports.par_sort_unstable_by(|left, right| left.path.cmp(&right.path));
    Ok(reports)
}

fn build_globset(patterns: &[String]) -> Result<GlobSet, TokcutError> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob =
            Glob::new(pattern).map_err(|error| TokcutError::InvalidGlob(error.to_string()))?;
        builder.add(glob);
    }
    builder
        .build()
        .map_err(|error| TokcutError::InvalidGlob(error.to_string()))
}

fn normalize_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Validates a report path and resolves it safely beneath the given root.
pub(crate) fn resolve_report_path(root: &Path, report_path: &str) -> Result<PathBuf, TokcutError> {
    let path = Path::new(report_path);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(TokcutError::InvalidReportPath(report_path.to_owned()));
    }
    Ok(root.join(path))
}
