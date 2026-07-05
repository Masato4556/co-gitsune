mod analyzer;
mod filter;
mod formatter;
mod ignore;
mod scorer;
mod types;

use std::path::PathBuf;
use std::process;

use anyhow::Result;
use clap::{Parser, Subcommand};

use analyzer::CoChangeAnalyzer;
use filter::{filter_pairs, PatternRule};
use formatter::{CliFormatter, Formatter, MarkdownFormatter};
use scorer::{CountScorer, JaccardScorer, Scorer};
use types::AnalysisData;

#[derive(clap::ValueEnum, Clone)]
enum SortMode {
    /// Sort by raw co-change count (default).
    Count,
    /// Sort by Jaccard similarity: co_change / (count_a + count_b - co_change).
    Jaccard,
}

#[derive(Parser)]
#[command(name = "co-gitsune", about = "Git co-change coupling analyzer")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Analyze the git repository and save co-change data.
    Analyze {
        /// Path to the output data file.
        #[arg(long, default_value = "co-change-data.gitsune.json")]
        data: PathBuf,
        /// Delete existing data and start fresh.
        #[arg(long)]
        reset: bool,
        /// Incrementally update existing data from last recorded commit.
        #[arg(long, short = 'u')]
        update: bool,
        /// Only analyze commits since this date (e.g. "6 months ago").
        #[arg(long)]
        since: Option<String>,
        /// Limit the number of commits to analyze.
        #[arg(long)]
        max_commits: Option<u32>,
    },
    /// Display co-change analysis results.
    Display {
        /// Path to the data file.
        #[arg(long, default_value = "co-change-data.gitsune.json")]
        data: PathBuf,
        /// Number of top pairs to show.
        #[arg(long, default_value_t = 20)]
        top: usize,
        /// Filter pairs to those involving a file matching this pattern.
        /// Can be specified multiple times for AND conditions.
        /// Supports exact match, directory prefix (e.g. `src/foo`), and globs (e.g. `**/*.test.ts`).
        #[arg(long)]
        filter: Vec<String>,
        /// Exclude pairs involving a file matching this pattern.
        /// Can be specified multiple times; a pair is excluded if either file matches any pattern.
        /// Supports the same syntax as --filter.
        #[arg(long)]
        exclude: Vec<String>,
        /// Output in Markdown table format.
        #[arg(long)]
        markdown: bool,
        /// Show full paths from repository root (default: auto-strip common prefix).
        #[arg(long)]
        full_path: bool,
        /// Sort order.
        #[arg(long, default_value = "count", value_enum)]
        sort: SortMode,
        /// Exclude pairs with fewer than N co-changes.
        #[arg(long)]
        min_count: Option<u32>,
    },
}

fn run_analyze(
    data: PathBuf,
    reset: bool,
    update: bool,
    since: Option<String>,
    max_commits: Option<u32>,
) -> Result<()> {
    if update && (since.is_some() || max_commits.is_some()) {
        eprintln!("Error: --since and --max-commits cannot be used with --update");
        process::exit(1);
    }

    if reset && data.exists() {
        std::fs::remove_file(&data)?;
    }

    let mut analyzer = CoChangeAnalyzer::new(&data);

    if update {
        if data.exists() {
            println!(
                "Loading existing data from {} for incremental update...",
                data.display()
            );
            analyzer.load_data()?;
        } else {
            println!(
                "Warning: {} not found. Starting fresh analysis...",
                data.display()
            );
        }
    } else {
        println!(
            "Starting fresh analysis (will overwrite {})...",
            data.display()
        );
    }

    let ignore_file = PathBuf::from(".gitsuneignore");
    if ignore_file.exists() {
        println!("Loading ignore patterns from .gitsuneignore...");
        analyzer.load_ignore_patterns(&ignore_file);
    }

    let cwd = std::env::current_dir()?;
    println!("Analyzing repository at {}...", cwd.display());
    if let Some(ref s) = since {
        println!("Filtering commits since: {s}");
    }
    if let Some(n) = max_commits {
        println!("Limiting to max commits: {n}");
    }

    analyzer.update_with_git(since.as_deref(), max_commits, None)?;
    analyzer.save_data()?;

    println!("\nAnalysis complete. Data saved to {}", data.display());
    println!("\nRun `co-gitsune display` to view results.");
    Ok(())
}

fn run_display(
    data: PathBuf,
    top: usize,
    filters: Vec<String>,
    excludes: Vec<String>,
    markdown: bool,
    full_path: bool,
    sort: SortMode,
    min_count: Option<u32>,
) -> Result<()> {
    if !data.exists() {
        eprintln!("Error: {} not found.", data.display());
        process::exit(1);
    }

    let scorer: Box<dyn Scorer> = match sort {
        SortMode::Count => Box::new(CountScorer),
        SortMode::Jaccard => Box::new(JaccardScorer),
    };
    let rules: Vec<PatternRule> = filters
        .iter()
        .map(|f| PatternRule::include(f))
        .chain(excludes.iter().map(|e| PatternRule::exclude(e)))
        .collect();
    let analysis = AnalysisData::from_file(&data)?;
    let mut pairs = filter_pairs(&analysis, &rules, scorer.as_ref(), min_count);
    let total = pairs.len();
    pairs.truncate(top);

    println!(
        "\nCo-change Analysis Results (Showing {} of {} pairs)",
        pairs.len(),
        total
    );
    for f in &filters {
        println!("Filtered by: {f}");
    }
    for e in &excludes {
        println!("Excluded: {e}");
    }
    if let Some(min) = min_count {
        println!("Min count: {min}");
    }
    println!("{}", "-".repeat(40));

    let output = if markdown {
        MarkdownFormatter.format(&pairs)
    } else {
        CliFormatter { full_path }.format(&pairs)
    };
    println!("{output}");
    Ok(())
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        Commands::Analyze {
            data,
            reset,
            update,
            since,
            max_commits,
        } => run_analyze(data, reset, update, since, max_commits),
        Commands::Display {
            data,
            top,
            filter,
            exclude,
            markdown,
            full_path,
            sort,
            min_count,
        } => run_display(
            data, top, filter, exclude, markdown, full_path, sort, min_count,
        ),
    };

    if let Err(e) = result {
        eprintln!("Error: {e}");
        process::exit(1);
    }
}
