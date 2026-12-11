use std::fs;
use std::process::Command;
use tokcut::{
    estimate_tokens, pack_context, scan_directory, scan_directory_with_options, FileReport,
    OutputFormat, PackOptions, ScanOptions,
};

#[test]
fn estimates_text_deterministically_and_splits_code_identifiers() {
    assert_eq!(estimate_tokens(""), 0);
    assert_eq!(estimate_tokens("hello"), 2);
    assert_eq!(estimate_tokens("hello"), estimate_tokens("hello"));
    assert_eq!(estimate_tokens("camelCase"), 3);
    assert_eq!(estimate_tokens("a + b;"), 4);
}

#[test]
fn scan_respects_git_and_tokcut_ignore_and_skips_binary_files() {
    let directory = tempfile::tempdir().expect("temporary directory");
    fs::create_dir(directory.path().join(".git")).expect("create repository marker");
    fs::write(directory.path().join(".git/config"), "repository metadata")
        .expect("write repository metadata");
    fs::write(directory.path().join(".gitignore"), "ignored.rs\n").expect("write gitignore");
    fs::write(directory.path().join(".tokcutignore"), "private.rs\n").expect("write tokcutignore");
    fs::write(directory.path().join("keep.rs"), "fn main() {}\n").expect("write source");
    fs::write(directory.path().join("ignored.rs"), "ignored").expect("write ignored file");
    fs::write(directory.path().join("private.rs"), "private").expect("write private file");
    fs::write(directory.path().join("binary.dat"), [0, 1, 2]).expect("write binary");

    let reports = scan_directory(directory.path()).expect("scan directory");
    let paths: Vec<&str> = reports.iter().map(|report| report.path.as_str()).collect();
    assert!(paths.contains(&"keep.rs"));
    assert!(!paths.contains(&"ignored.rs"));
    assert!(!paths.contains(&"private.rs"));
    assert!(!paths.contains(&"binary.dat"));
    assert!(!paths.contains(&".git/config"));
}

#[test]
fn scan_applies_include_exclude_patterns_and_size_limit() {
    let directory = tempfile::tempdir().expect("temporary directory");
    fs::write(directory.path().join("a.rs"), "fn a() {}").expect("write rust");
    fs::write(directory.path().join("b.md"), "docs").expect("write markdown");
    let reports = scan_directory_with_options(
        directory.path(),
        &ScanOptions {
            include: vec!["*.rs".to_owned()],
            exclude: vec!["b.*".to_owned()],
            max_file_size: 100,
        },
    )
    .expect("scan with options");
    assert_eq!(
        reports
            .iter()
            .map(|report| report.path.as_str())
            .collect::<Vec<_>>(),
        ["a.rs"]
    );
}

#[test]
fn pack_outputs_are_sorted_and_valid_for_each_format() {
    let directory = tempfile::tempdir().expect("temporary directory");
    fs::write(directory.path().join("z.rs"), "fn z() {}\n").expect("write z");
    fs::write(directory.path().join("a.rs"), "fn a() {}\n").expect("write a");
    let reports = vec![
        FileReport {
            path: "z.rs".to_owned(),
            tokens: 5,
            bytes: 10,
        },
        FileReport {
            path: "a.rs".to_owned(),
            tokens: 5,
            bytes: 10,
        },
    ];

    let xml = pack_context(
        directory.path(),
        &reports,
        &PackOptions {
            format: OutputFormat::Xml,
            ..PackOptions::default()
        },
    )
    .expect("pack xml");
    assert!(xml.find("a.rs").expect("a path") < xml.find("z.rs").expect("z path"));

    let markdown = pack_context(
        directory.path(),
        &reports,
        &PackOptions {
            format: OutputFormat::Markdown,
            ..PackOptions::default()
        },
    )
    .expect("pack markdown");
    assert!(markdown.find("a.rs").expect("a path") < markdown.find("z.rs").expect("z path"));
    assert!(markdown.contains("```rust"));

    let json = pack_context(
        directory.path(),
        &reports,
        &PackOptions {
            format: OutputFormat::Json,
            ..PackOptions::default()
        },
    )
    .expect("pack json");
    let value: serde_json::Value = serde_json::from_str(&json).expect("parse json");
    assert_eq!(value["files"][0]["path"], "a.rs");
    assert_eq!(value["files"][1]["path"], "z.rs");
}

#[test]
fn check_returns_exit_code_one_when_budget_is_exceeded() {
    let directory = tempfile::tempdir().expect("temporary directory");
    fs::write(
        directory.path().join("source.rs"),
        "fn main() { println!(\"hello\"); }\n",
    )
    .expect("write source");
    let output = Command::new(env!("CARGO_BIN_EXE_tokcut"))
        .args([
            "check",
            directory.path().to_str().expect("utf-8 path"),
            "--max-tokens",
            "1",
        ])
        .output()
        .expect("run tokcut check");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Token budget exceeded"));
}

#[test]
fn stats_json_returns_top_files_ranked_by_estimated_tokens() {
    let directory = tempfile::tempdir().expect("temporary directory");
    fs::write(directory.path().join("small.rs"), "a").expect("write small source");
    fs::write(
        directory.path().join("large.rs"),
        "this is a much longer source file with many more words",
    )
    .expect("write large source");

    let output = Command::new(env!("CARGO_BIN_EXE_tokcut"))
        .args([
            "stats",
            directory.path().to_str().expect("utf-8 path"),
            "--top",
            "1",
            "--json",
        ])
        .output()
        .expect("run tokcut stats");
    assert!(output.status.success());
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("parse stats json");
    assert!(value["total_tokens"].as_u64().expect("total") > 0);
    assert_eq!(value["files"].as_array().expect("files").len(), 1);
    assert_eq!(value["files"][0]["path"], "large.rs");
}
