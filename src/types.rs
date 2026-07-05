use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Newtype wrapper for file IDs used in internal maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(pub u32);

impl FileId {
    pub fn as_usize(self) -> usize {
        self.0 as usize
    }
}

impl From<u32> for FileId {
    fn from(v: u32) -> Self {
        FileId(v)
    }
}

/// Newtype wrapper for a git commit SHA stored as the analysis checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitHash(String);

impl CommitHash {
    pub fn new(s: impl Into<String>) -> Self {
        CommitHash(s.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for CommitHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A git repository-relative file path (e.g. `"src/main.rs"`).
/// Always uses forward slashes; not an OS path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct RepoPath(String);

impl RepoPath {
    pub fn new(s: impl Into<String>) -> Self {
        RepoPath(s.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RepoPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::borrow::Borrow<str> for RepoPath {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// JSON-compatible representation of the analysis data.
/// `co_change_counts` uses String keys for JSON compatibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisData {
    pub last_hash: Option<String>,
    pub path_to_id: HashMap<String, u32>,
    pub id_to_path: Vec<String>,
    #[serde(rename = "counts")]
    pub co_change_counts: HashMap<String, HashMap<String, u32>>,
    /// Number of commits each file appeared in.
    #[serde(default, rename = "fileChangeCounts")]
    pub change_counts: HashMap<String, u32>,
}

impl AnalysisData {
    pub fn from_file(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        Ok(serde_json::from_str(&content)?)
    }
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: RepoPath,
    pub changes: u32,
}

#[derive(Debug, Clone)]
pub struct FilePair {
    pub entry1: FileEntry,
    pub entry2: FileEntry,
    pub count: u32,
    pub jaccard: f64,
    pub score: f64,
}
