# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Concept

`co-gitsune` is a CLI tool that mines Git commit history to detect **logical coupling** — files that frequently change together — revealing hidden dependencies not visible in static analysis. Read `co-gitsune-concept.md` for the full background.

The primary use case is **refactoring prioritization**: identify which file pairs are most tightly coupled to find hidden design problems.

## Build & Run

```bash
cargo build
cargo test
cargo run -- analyze
cargo run -- display --top 20
```

## CLI Usage

```bash
# Analyze current repo, save to co-change-data.gitsune.json
co-gitsune analyze

# Incremental update from last recorded commit
co-gitsune analyze --update

# Reset and reanalyze
co-gitsune analyze --reset

# Limit scope
co-gitsune analyze --since "6 months ago" --max-commits 500

# Display results
co-gitsune display --top 20
co-gitsune display --filter src/foo.ts
co-gitsune display --markdown
```

## Architecture Notes

### Data Flow
```
git log (subprocess) → CoChangeAnalyzer → co-change-data.gitsune.json → filter_pairs() → Formatter → stdout
```

### Ignore Patterns
`.gitsuneignore` in the repo root uses fnmatch-style glob patterns to exclude files from analysis (e.g. lock files, generated files). Loaded automatically by `analyze` if the file exists.

### JSON Format
`counts` is stored internally as `HashMap<u32, HashMap<u32, u32>>` but serialized with **string keys** for JSON compatibility.

