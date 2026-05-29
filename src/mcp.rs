#![cfg(feature = "mcp")]

use std::path::PathBuf;

use anyhow::Result;
use rmcp::{ServerHandler, model::*, schemars, tool};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::analyzer::CoChangeAnalyzer;
use crate::filter::{filter_pairs, filter_pairs_from_analyzer};
use crate::formatter::{CliFormatter, Formatter};
use crate::types::AnalysisData;

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct AnalyzeCouplingParams {
    /// Path to the git repository to analyze (defaults to current directory).
    #[serde(default)]
    pub repo_path: Option<String>,
    /// Only include commits since this date (e.g. "6 months ago").
    #[serde(default)]
    pub since: Option<String>,
    /// Minimum co-change count to include a pair.
    #[serde(default)]
    pub min_count: Option<u32>,
    /// Maximum number of pairs to return (default: 20).
    #[serde(default)]
    pub top_n: Option<usize>,
    /// Path to the co-change data JSON file.
    #[serde(default)]
    pub data_path: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct GetCouplingDetailParams {
    /// First file path.
    pub file_a: String,
    /// Second file path.
    pub file_b: String,
    /// Path to the co-change data JSON file.
    #[serde(default)]
    pub data_path: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct SuggestRefactoringParams {
    /// Maximum number of suggestions (default: 10).
    #[serde(default)]
    pub top_n: Option<usize>,
    /// Path to the co-change data JSON file.
    #[serde(default)]
    pub data_path: Option<String>,
}

#[derive(Clone)]
pub struct CoGitsuneServer {
    default_data_path: PathBuf,
}

impl CoGitsuneServer {
    pub fn new(default_data_path: PathBuf) -> Self {
        Self { default_data_path }
    }

    fn resolve_data_path(&self, data_path: Option<&str>) -> PathBuf {
        data_path
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_data_path.clone())
    }

    fn load_data(&self, data_path: &std::path::Path) -> Result<AnalysisData> {
        AnalysisData::from_file(data_path)
    }
}

#[tool(tool_box)]
impl CoGitsuneServer {
    /// Analyze co-change coupling in a git repository and return the top file pairs.
    #[tool(description = "Analyze co-change coupling in a git repository. Returns the file pairs that most frequently change together, indicating hidden coupling or shared responsibilities.")]
    async fn analyze_coupling(&self, #[tool(aggr)] params: AnalyzeCouplingParams) -> String {
        let data_path = self.resolve_data_path(params.data_path.as_deref());
        // Pass repo_path as Command::current_dir instead of set_current_dir to avoid
        // mutating process-global state (safe for concurrent async requests).
        let workdir = params.repo_path.as_deref().map(std::path::Path::new);

        let mut analyzer = CoChangeAnalyzer::new(&data_path);
        if let Err(e) = analyzer.update_with_git(params.since.as_deref(), None, workdir) {
            return format!("Error running git analysis: {e}");
        }
        if let Err(e) = analyzer.save_data() {
            return format!("Error saving data: {e}");
        }

        // Use the in-memory analyzer data directly — no need to reload from disk.
        let top_n = params.top_n.unwrap_or(20);
        let mut pairs = filter_pairs_from_analyzer(&analyzer, Some(top_n), None);
        if let Some(min) = params.min_count {
            pairs.retain(|p| p.count >= min);
        }

        if pairs.is_empty() {
            return "No co-change pairs found.".to_string();
        }

        format!(
            "Co-change Analysis (top {top_n} pairs):\n\n{}",
            CliFormatter.format(&pairs)
        )
    }

    /// Get co-change details for a specific pair of files.
    #[tool(description = "Get the co-change count and ranking details for a specific pair of files. Useful to investigate whether two files are tightly coupled.")]
    async fn get_coupling_detail(&self, #[tool(aggr)] params: GetCouplingDetailParams) -> String {
        let data_path = self.resolve_data_path(params.data_path.as_deref());
        let data = match self.load_data(&data_path) {
            Ok(d) => d,
            Err(e) => return format!("Error: {e}"),
        };

        // Use file_to_id HashMap for O(1) lookup instead of linear scan over id_to_file.
        let id_a = data.file_to_id.get(&params.file_a).copied();
        let id_b = data.file_to_id.get(&params.file_b).copied();

        match (id_a, id_b) {
            (Some(a), Some(b)) => {
                let (low, high) = if a < b { (a, b) } else { (b, a) };
                let count = data
                    .counts
                    .get(&low.to_string())
                    .and_then(|inner| inner.get(&high.to_string()))
                    .copied()
                    .unwrap_or(0);
                if count == 0 {
                    format!(
                        "`{}` and `{}` have never changed together.",
                        params.file_a, params.file_b
                    )
                } else {
                    format!(
                        "`{}` and `{}` changed together {} time(s).",
                        params.file_a, params.file_b, count
                    )
                }
            }
            (None, _) => format!("File not found in analysis data: {}", params.file_a),
            (_, None) => format!("File not found in analysis data: {}", params.file_b),
        }
    }

    /// Suggest the top refactoring candidates ranked by co-change count.
    #[tool(description = "Suggest refactoring targets based on co-change frequency. Files that change together often may need to be merged, split, or have their interface redesigned.")]
    async fn suggest_refactoring_targets(
        &self,
        #[tool(aggr)] params: SuggestRefactoringParams,
    ) -> String {
        let data_path = self.resolve_data_path(params.data_path.as_deref());
        let data = match self.load_data(&data_path) {
            Ok(d) => d,
            Err(e) => return format!("Error: {e}"),
        };

        let top_n = params.top_n.unwrap_or(10);
        let pairs = filter_pairs(&data, Some(top_n), None);

        if pairs.is_empty() {
            return "No co-change data available. Run analyze_coupling first.".to_string();
        }

        let mut lines = vec![format!(
            "Top {} refactoring candidates (by co-change frequency):\n",
            top_n
        )];
        for (i, p) in pairs.iter().enumerate() {
            lines.push(format!(
                "{}. `{}` <-> `{}` ({} co-changes)\n   Consider: Are these two files part of the same logical unit?",
                i + 1,
                p.file1,
                p.file2,
                p.count,
            ));
        }
        lines.join("\n")
    }
}

#[tool(tool_box)]
impl ServerHandler for CoGitsuneServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            protocol_version: ProtocolVersion::V_2024_11_05,
            capabilities: ServerCapabilities::builder()
                .enable_tools()
                .build(),
            server_info: Implementation::from_build_env(),
            instructions: Some(
                "co-gitsune: analyze git commit history to find hidden coupling between files. \
                 Use analyze_coupling to get started, then get_coupling_detail for specifics, \
                 or suggest_refactoring_targets for a prioritized list."
                    .to_string(),
            ),
        }
    }
}

pub async fn run_mcp_server(data_path: PathBuf) -> Result<()> {
    use rmcp::transport::io::stdio;

    let server = CoGitsuneServer::new(data_path);
    rmcp::serve_server(server, stdio()).await?;
    Ok(())
}
