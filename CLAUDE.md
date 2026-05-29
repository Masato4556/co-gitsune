# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Concept

`co-gitsune` is a CLI tool that mines Git commit history to detect **logical coupling** — files that frequently change together — revealing hidden dependencies not visible in static analysis. Read `co-gitsune-concept.md` for the full background.

The tool targets two primary workflows:
1. **Refactoring prioritization**: identify which file pairs are most tightly coupled
2. **AI-assisted analysis**: expose coupling data to AI via MCP for actionable design improvement suggestions

## Build & Run

```bash
# Build
cargo build

# Build with MCP server support
cargo build --features mcp

# Run tests
cargo test

# Run directly
cargo run -- analyze
cargo run -- display --top 20
cargo run --features mcp -- mcp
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

### MCP Server (`--features mcp`)
Uses the `rmcp = "0.1"` crate. `CoGitsuneServer` must `#[derive(Clone)]` as required by `rmcp`'s `ServerHandler` trait. The MCP subcommand reads from a pre-existing `co-change-data.gitsune.json` file and exposes it as MCP tools for Claude Desktop / Cursor.
