//! Deterministic context serialization.

use crate::walker::{resolve_report_path, FileReport};
use crate::TokcutError;
use serde::Serialize;
use std::path::Path;

/// Output format for packed repository context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    /// Structured XML with one `<file>` element per source file.
    #[default]
    Xml,
    /// Markdown sections with language-aware fenced code blocks.
    Markdown,
    /// JSON object containing a sorted array of file records.
    Json,
}

/// Options controlling repository context output.
#[derive(Debug, Clone)]
pub struct PackOptions {
    /// Output serialization format.
    pub format: OutputFormat,
    /// Maximum sum of estimated source-file tokens to include.
    pub max_tokens: Option<usize>,
    /// Collapse repeated blank lines to one blank line.
    pub strip_blank_lines: bool,
}

impl Default for PackOptions {
    fn default() -> Self {
        Self {
            format: OutputFormat::Xml,
            max_tokens: None,
            strip_blank_lines: false,
        }
    }
}

#[derive(Serialize)]
struct PackedFile<'a> {
    path: &'a str,
    content: String,
}

#[derive(Serialize)]
struct PackedRepository<'a> {
    files: Vec<PackedFile<'a>>,
}

/// Reads and serializes reports into deterministic repository context.
///
/// Reports are sorted by normalized path regardless of input order. The
/// optional token budget is applied in that order and counts source estimates,
/// not serialization overhead.
pub fn pack_context(
    root: impl AsRef<Path>,
    reports: &[FileReport],
    options: &PackOptions,
) -> Result<String, TokcutError> {
    let mut ordered: Vec<&FileReport> = reports.iter().collect();
    ordered.sort_by(|left, right| left.path.cmp(&right.path));

    let mut files = Vec::new();
    let mut included_tokens = 0usize;
    for report in ordered {
        if options
            .max_tokens
            .is_some_and(|limit| included_tokens.saturating_add(report.tokens) > limit)
        {
            continue;
        }
        let path = resolve_report_path(root.as_ref(), &report.path)?;
        let content = std::fs::read_to_string(&path)
            .map_err(|source| TokcutError::PackIo { path, source })?;
        let content = if options.strip_blank_lines {
            collapse_blank_lines(&content)
        } else {
            content
        };
        included_tokens = included_tokens.saturating_add(report.tokens);
        files.push(PackedFile {
            path: &report.path,
            content,
        });
    }

    match options.format {
        OutputFormat::Xml => Ok(pack_xml(&files)),
        OutputFormat::Markdown => Ok(pack_markdown(&files)),
        OutputFormat::Json => Ok(serde_json::to_string_pretty(&PackedRepository { files })?),
    }
}

fn pack_xml(files: &[PackedFile<'_>]) -> String {
    let mut output = String::from("<repository>\n");
    for file in files {
        output.push_str("  <file path=\"");
        output.push_str(&escape_xml(file.path));
        output.push_str("\">\n    <content>\n");
        for line in file.content.lines() {
            output.push_str("      ");
            output.push_str(&escape_xml(line));
            output.push('\n');
        }
        output.push_str("    </content>\n  </file>\n");
    }
    output.push_str("</repository>\n");
    output
}

fn pack_markdown(files: &[PackedFile<'_>]) -> String {
    let mut output = String::new();
    for (index, file) in files.iter().enumerate() {
        if index > 0 {
            output.push('\n');
        }
        output.push_str("## `");
        output.push_str(&file.path.replace('`', "\\`"));
        output.push_str("`\n\n");
        let fence = "`".repeat(longest_backtick_run(&file.content).saturating_add(1).max(3));
        output.push_str(&fence);
        output.push_str(language_for_path(file.path));
        output.push('\n');
        output.push_str(&file.content);
        if !file.content.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(&fence);
        output.push('\n');
    }
    output
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn collapse_blank_lines(content: &str) -> String {
    let mut output = String::new();
    let mut previous_blank = false;
    for line in content.lines() {
        let blank = line.trim().is_empty();
        if blank && previous_blank {
            continue;
        }
        output.push_str(line);
        output.push('\n');
        previous_blank = blank;
    }
    output
}

fn longest_backtick_run(content: &str) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for ch in content.chars() {
        if ch == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    longest
}

fn language_for_path(path: &str) -> &'static str {
    match Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
    {
        "rs" => "rust",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "jsx",
        "ts" => "typescript",
        "tsx" => "tsx",
        "py" => "python",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "md" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" => "css",
        "sh" | "bash" => "bash",
        "go" => "go",
        "java" => "java",
        "c" | "h" => "c",
        "cpp" | "hpp" | "cc" => "cpp",
        "sql" => "sql",
        _ => "",
    }
}
