use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use tokcut::{
    pack_context, scan_directory_with_options, FileReport, OutputFormat, PackOptions, ScanOptions,
};

#[derive(Debug, Parser)]
#[command(
    name = "tokcut",
    version,
    about = "Estimate token budgets and pack repository context"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show total token estimates and the largest files.
    Stats(StatsArgs),
    /// Pack scanned files into XML, Markdown, or JSON.
    Pack(PackArgs),
    /// Fail when the estimated total exceeds a token budget.
    Check(CheckArgs),
}

#[derive(Debug, Args)]
struct ScanArgs {
    /// Directory to scan.
    #[arg(default_value = ".")]
    path: PathBuf,
    /// File globs to include (repeatable).
    #[arg(long)]
    include: Vec<String>,
    /// File globs to exclude (repeatable).
    #[arg(long)]
    exclude: Vec<String>,
    /// Skip files larger than this many bytes.
    #[arg(long, default_value_t = 1_048_576)]
    max_file_size: u64,
}

#[derive(Debug, Args)]
struct StatsArgs {
    #[command(flatten)]
    scan: ScanArgs,
    /// Number of largest files to display.
    #[arg(long, default_value_t = 15)]
    top: usize,
    /// Emit JSON instead of human-readable output.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FormatArg {
    Xml,
    Markdown,
    Json,
}

impl From<FormatArg> for OutputFormat {
    fn from(value: FormatArg) -> Self {
        match value {
            FormatArg::Xml => Self::Xml,
            FormatArg::Markdown => Self::Markdown,
            FormatArg::Json => Self::Json,
        }
    }
}

#[derive(Debug, Args)]
struct PackArgs {
    #[command(flatten)]
    scan: ScanArgs,
    /// Serialization format.
    #[arg(long, value_enum, default_value_t = FormatArg::Xml)]
    format: FormatArg,
    /// Output file (stdout when omitted).
    #[arg(long)]
    out: Option<PathBuf>,
    /// Maximum estimated source-file tokens to include.
    #[arg(long)]
    max_tokens: Option<usize>,
    /// Collapse repeated blank lines.
    #[arg(long)]
    strip_blank_lines: bool,
}

#[derive(Debug, Args)]
struct CheckArgs {
    #[command(flatten)]
    scan: ScanArgs,
    /// Maximum allowed estimated token count.
    #[arg(long)]
    max_tokens: usize,
}

#[derive(serde::Serialize)]
struct StatsOutput<'a> {
    total_tokens: usize,
    files: &'a [FileReport],
}

fn main() {
    let cli = Cli::parse();
    if let Err(error) = run(cli) {
        eprintln!("tokcut: {error}");
        std::process::exit(2);
    }
}

fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.command {
        Command::Stats(args) => stats(args),
        Command::Pack(args) => pack(args),
        Command::Check(args) => check(args),
    }
}

fn scan(args: &ScanArgs) -> Result<Vec<FileReport>, tokcut::TokcutError> {
    scan_directory_with_options(
        &args.path,
        &ScanOptions {
            include: args.include.clone(),
            exclude: args.exclude.clone(),
            max_file_size: args.max_file_size,
        },
    )
}

fn stats(args: StatsArgs) -> Result<(), Box<dyn std::error::Error>> {
    let mut reports = scan(&args.scan)?;
    let total_tokens = total_tokens(&reports);
    reports.sort_by(|left, right| {
        right
            .tokens
            .cmp(&left.tokens)
            .then_with(|| left.path.cmp(&right.path))
    });
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&StatsOutput {
                total_tokens,
                files: &reports[..reports.len().min(args.top)]
            })?
        );
    } else {
        println!(
            "Total: {total_tokens} estimated tokens in {} files",
            reports.len()
        );
        for report in reports.iter().take(args.top) {
            println!("{:>8}  {}", report.tokens, report.path);
        }
    }
    Ok(())
}

fn pack(args: PackArgs) -> Result<(), Box<dyn std::error::Error>> {
    let reports = scan(&args.scan)?;
    let output = pack_context(
        &args.scan.path,
        &reports,
        &PackOptions {
            format: args.format.into(),
            max_tokens: args.max_tokens,
            strip_blank_lines: args.strip_blank_lines,
        },
    )?;
    if let Some(path) = args.out {
        std::fs::write(path, output)?;
    } else {
        print!("{output}");
    }
    Ok(())
}

fn check(args: CheckArgs) -> Result<(), Box<dyn std::error::Error>> {
    let reports = scan(&args.scan)?;
    let total_tokens = total_tokens(&reports);
    if total_tokens > args.max_tokens {
        eprintln!(
            "Token budget exceeded: {total_tokens} estimated tokens > {} maximum",
            args.max_tokens
        );
        std::process::exit(1);
    }
    println!(
        "Token budget OK: {total_tokens} estimated tokens <= {} maximum",
        args.max_tokens
    );
    Ok(())
}

fn total_tokens(reports: &[FileReport]) -> usize {
    reports
        .iter()
        .fold(0usize, |total, report| total.saturating_add(report.tokens))
}
