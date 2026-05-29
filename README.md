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
| `--filter <file>` | Only show pairs involving this file |
| `--score <mode>` | Scoring strategy: `count` (default) or `jaccard` |
| `--markdown` | Output in Markdown table format |

`--score jaccard` sorts by Jaccard similarity (`co_change / (count_a + count_b - co_change)`), which normalizes for files that change frequently and reduces noise.

**Examples:**

```bash
# Show top 20 pairs
co-gitsune display

# Sort by Jaccard similarity to reduce high-frequency file noise
co-gitsune display --score jaccard

# Show top 50 pairs in Markdown
co-gitsune display --top 50 --markdown

# Show pairs involving a specific file
co-gitsune display --filter src/auth.rs
```

## .gitsuneignore

Place a `.gitsuneignore` file in your repository root to exclude files from analysis. It uses the same syntax as `.gitignore`.

```
# .gitsuneignore
*.lock
dist/
*.snap
```

## MCP Server

co-gitsune can run as an MCP server for use with Claude Desktop or Cursor, enabling AI-assisted refactoring analysis directly from co-change data.

```bash
# Build with MCP support
cargo build --release --features mcp

# Run as MCP server (reads from co-change-data.gitsune.json)
co-gitsune mcp
```

## License

MIT
