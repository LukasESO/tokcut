# tokcut

[![CI](https://github.com/LukasESO/tokcut/actions/workflows/ci.yml/badge.svg)](https://github.com/LukasESO/tokcut/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

`tokcut` is an offline-first Rust library and CLI for estimating repository token budgets and packaging source files into clean context for LLM prompts.

> **Token accuracy:** The built-in counter is a deterministic heuristic, not an exact `cl100k_base`, `o200k_base`, Claude, or other model tokenizer. It requires no model downloads or network access. Treat results as estimates; inject a model-specific implementation through the `TokenCounter` trait when exact counts are required.

## Install

```sh
cargo install --git https://github.com/LukasESO/tokcut --branch main
```

The binary does not download models, call external services, or access the network at runtime.

## Usage

```sh
# Largest files and total estimated token count
tokcut stats . --top 15

# Machine-readable statistics
tokcut stats . --json

# Package source files as XML, Markdown, or JSON
tokcut pack . --format xml --out context.xml --max-tokens 100000
tokcut pack . --format markdown --include '**/*.rs' --exclude 'target/**'

# Enforce a budget (exit status 1 when the budget is exceeded)
tokcut check . --max-tokens 120000
```

`.gitignore` and `.tokcutignore` are both respected. The walker skips files containing null bytes and files larger than 1 MiB by default; change the size limit with `--max-file-size`. `--include` and `--exclude` accept glob patterns and can be repeated.

`pack` sorts files by normalized relative path (`/`) to make output reproducible, escapes XML and JSON content, and selects Markdown code fences that do not collide with file content. `--strip-blank-lines` collapses consecutive blank lines. The pack token budget accounts for estimated source-file tokens, not serialization overhead.

## GitHub Actions

```yaml
name: Token budget
on: [pull_request]
jobs:
  check-context:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo install --git https://github.com/LukasESO/tokcut --branch main
      - run: tokcut check . --max-tokens 120000
```

`tokcut check` prints the measured estimate and exits with status `1` when the total exceeds the budget. Operational errors use a nonzero error status and diagnostic.

## Library

```rust
use tokcut::{estimate_tokens, pack_context, scan_directory, OutputFormat, PackOptions};

let estimate = estimate_tokens("fn main() {}");
let files = scan_directory(".")?;
let context = pack_context(
    ".",
    &files,
    &PackOptions {
        format: OutputFormat::Xml,
        ..PackOptions::default()
    },
)?;
# Ok::<(), tokcut::TokcutError>(())
```

Implement `tokcut::TokenCounter` to supply a different counter. `scan_directory_with_options` accepts include/exclude glob patterns and a per-file size limit.

## Performance

Traversal and file analysis are parallelized using `ignore` and Rayon. Runtime depends on storage, repository shape, file sizes, and CPU; no benchmark figures are published yet. Files are sorted after parallel processing to guarantee deterministic output.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidelines.
