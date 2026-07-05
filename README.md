# co-gitsune

Analyze git commit history to find files that frequently change together.

## Installation

```bash
cargo install --path .
```

Or build manually:

```bash
cargo build --release
# Binary: target/release/co-gitsune
```

## CLI Usage

### Basic workflow

```bash
co-gitsune analyze   # scan git history and save results to co-change-data.gitsune.json
co-gitsune display   # view the results
```

### `co-gitsune analyze`

Scans the git history of the current repository and saves co-change data to a JSON file. Results are not displayed — run `co-gitsune display` to view them.

```bash
co-gitsune analyze [options]
```

| Option | Description |
|--------|-------------|
| `--data <path>` | Path to the output data file (default: `co-change-data.gitsune.json`) |
| `--since <date>` | Only analyze commits after this date (e.g. `2024-01-01`) |
| `--max-commits <n>` | Limit analysis to the most recent N commits |
| `--update`, `-u` | Incrementally update existing data with new commits |
| `--reset` | Delete existing data file before analyzing |

**Examples:**

```bash
# Analyze entire history
co-gitsune analyze

# Analyze only recent commits
co-gitsune analyze --since 2024-01-01
co-gitsune analyze --max-commits 500

# Incrementally update existing data
co-gitsune analyze --update
```

### `co-gitsune display`

Display the results from a previously generated data file.

```bash
co-gitsune display [options]
```

| Option | Description |
|--------|-------------|
| `--data <path>` | Path to the data file (default: `co-change-data.gitsune.json`) |
| `--top <n>` | Show top N pairs (default: `20`) |
| `--filter <pattern>` | Only show pairs matching this pattern (repeatable for AND conditions) |
| `--exclude <pattern>` | Exclude pairs involving a file matching this pattern (repeatable) |
| `--sort <mode>` | Sort order: `count` (default) or `jaccard` |
| `--min-count <n>` | Exclude pairs with fewer than N co-changes |
| `--markdown` | Output in Markdown table format |

Output always shows both **Count** and **Jaccard** columns regardless of `--score`. `--score` controls only the sort order. Jaccard similarity is `co_change / (count_a + count_b - co_change)` — values close to 1.0 with a low count indicate a spurious pair; use `--min-count` to filter these out.

**Examples:**

```bash
# Show top 20 pairs
co-gitsune display

# Sort by Jaccard similarity
co-gitsune display --sort jaccard

# Filter out low-count noise (recommended with --sort jaccard)
co-gitsune display --sort jaccard --min-count 5

# Show top 50 pairs in Markdown
co-gitsune display --top 50 --markdown

# Show pairs involving a specific file (exact match)
co-gitsune display --filter src/auth.rs

# Show pairs involving any file under a directory (prefix match)
co-gitsune display --filter src/vs/workbench

# Show pairs involving test files (glob)
co-gitsune display --filter "**/*.test.ts"

# Show pairs that cross two directories (AND condition)
co-gitsune display --filter src/editor --filter src/workbench

# Exclude pairs involving generated files
co-gitsune display --exclude "**/*.generated.ts"

# Exclude a specific file or directory
co-gitsune display --exclude src/legacy
co-gitsune display --exclude src/auth.rs

# Combine --filter and --exclude
co-gitsune display --filter src/core --exclude "**/*.test.ts"
```

## .gitsuneignore

Place a `.gitsuneignore` file in your repository root to exclude files from analysis. It uses the same syntax as `.gitignore`.

```
# .gitsuneignore
*.lock
dist/
*.snap
```

## License

MIT
