use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::ignore::{is_ignored, GlobPattern};
use crate::types::{AnalysisData, CommitHash, FileId, RepoPath};

pub struct CoChangeAnalyzer {
    data_path: PathBuf,
    pub(crate) last_hash: Option<CommitHash>,
    pub(crate) id_to_path: Vec<RepoPath>,
    pub(crate) path_to_id: HashMap<RepoPath, FileId>,
    /// Internal co-change counts use FileId keys for type safety; converted to/from String keys for JSON.
    pub(crate) co_change_counts: HashMap<FileId, HashMap<FileId, u32>>,
    /// Number of commits each file appeared in.
    pub(crate) change_counts: HashMap<FileId, u32>,
    pub(crate) ignore_patterns: Vec<GlobPattern>,
}

impl CoChangeAnalyzer {
    pub fn new(data_path: impl Into<PathBuf>) -> Self {
        Self {
            data_path: data_path.into(),
            last_hash: None,
            id_to_path: Vec::new(),
            path_to_id: HashMap::new(),
            co_change_counts: HashMap::new(),
            change_counts: HashMap::new(),
            ignore_patterns: Vec::new(),
        }
    }

    pub fn load_ignore_patterns(&mut self, ignore_file: &Path) {
        let Ok(content) = std::fs::read_to_string(ignore_file) else {
            return;
        };
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                self.ignore_patterns.push(GlobPattern::new(trimmed));
            }
        }
    }

    pub fn is_ignored(&self, filename: &str) -> bool {
        is_ignored(filename, &self.ignore_patterns)
    }

    pub fn get_id(&mut self, filename: &str) -> FileId {
        if let Some(&id) = self.path_to_id.get(filename) {
            return id;
        }
        let id = FileId(self.id_to_path.len() as u32);
        self.path_to_id.insert(RepoPath::new(filename), id);
        self.id_to_path.push(RepoPath::new(filename));
        id
    }

    pub fn update_counts(&mut self, files: &[String]) {
        let mut ids: Vec<FileId> = files.iter().map(|f| self.get_id(f)).collect();
        ids.sort_unstable();
        ids.dedup();
        for &id in &ids {
            *self.change_counts.entry(id).or_default() += 1;
        }
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                let id1 = ids[i];
                let id2 = ids[j];
                *self.co_change_counts.entry(id1).or_default().entry(id2).or_default() += 1;
            }
        }
    }

    pub fn handle_rename(&mut self, old_file: &str, new_file: &str) {
        if let Some(old_id) = self.path_to_id.remove(old_file) {
            self.path_to_id.insert(RepoPath::new(new_file), old_id);
            self.id_to_path[old_id.as_usize()] = RepoPath::new(new_file);
        } else {
            self.get_id(new_file);
        }
    }

    pub fn parse_name_status(&mut self, output: &str) -> Vec<String> {
        let mut changed = std::collections::HashSet::new();
        for line in output.lines() {
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(3, '\t');
            let Some(status) = parts.next() else { continue };
            if status.starts_with('R') {
                let (Some(old_name), Some(new_name)) = (parts.next(), parts.next()) else {
                    continue;
                };
                if !self.is_ignored(new_name) {
                    self.handle_rename(old_name, new_name);
                    changed.insert(new_name.to_string());
                }
            } else if matches!(status, "M" | "A" | "D") {
                let Some(filename) = parts.next() else { continue };
                if !self.is_ignored(filename) {
                    changed.insert(filename.to_string());
                }
            }
        }
        changed.into_iter().collect()
    }

    /// Run `git log` and update internal counts.
    ///
    /// `workdir` sets the working directory for the git command. Pass `None` to
    /// use the current process directory. Prefer this over `std::env::set_current_dir`
    /// to avoid mutating process-global state (important in async contexts).
    pub fn update_with_git(
        &mut self,
        since: Option<&str>,
        max_commits: Option<u32>,
        workdir: Option<&Path>,
    ) -> Result<()> {
        let range_spec = if let Some(h) = &self.last_hash {
            if since.is_none() && max_commits.is_none() {
                format!("{h}..HEAD")
            } else {
                "HEAD".to_string()
            }
        } else {
            "HEAD".to_string()
        };


        let mut cmd = Command::new("git");
        if let Some(dir) = workdir {
            cmd.current_dir(dir);
        }
        cmd.args(["log", "--pretty=format:COMMIT:%H", "--name-status", "-M"]);
        if let Some(s) = since {
            cmd.arg(format!("--since={s}"));
        }
        if let Some(n) = max_commits {
            cmd.args(["-n", &n.to_string()]);
        }
        cmd.arg(&range_spec);

        let output = cmd.output().context("failed to run git")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("git log failed: {stderr}");
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut newest_hash: Option<CommitHash> = None;

        for block in stdout.split("COMMIT:") {
            let block = block.trim();
            if block.is_empty() {
                continue;
            }
            let mut lines = block.splitn(2, '\n');
            let commit_hash = lines.next().unwrap_or("").trim().to_string();
            let rest = lines.next().unwrap_or("");
            if newest_hash.is_none() {
                newest_hash = Some(CommitHash::new(commit_hash));
            }
            let files = self.parse_name_status(rest);
            if !files.is_empty() {
                self.update_counts(&files);
            }
        }

        if let Some(h) = newest_hash {
            self.last_hash = Some(h);
        }
        Ok(())
    }

    pub fn save_data(&self) -> Result<()> {
        let data = self.to_analysis_data();
        let json = serde_json::to_string_pretty(&data)?;
        std::fs::write(&self.data_path, json)
            .with_context(|| format!("failed to write {}", self.data_path.display()))?;
        Ok(())
    }

    pub fn load_data(&mut self) -> Result<()> {
        if !self.data_path.exists() {
            return Ok(());
        }
        let data = AnalysisData::from_file(&self.data_path)?;
        self.from_analysis_data(data);
        Ok(())
    }

    fn to_analysis_data(&self) -> AnalysisData {
        let co_change_counts = self
            .co_change_counts
            .iter()
            .map(|(k1, inner)| {
                let inner_str = inner
                    .iter()
                    .map(|(k2, v)| (k2.0.to_string(), *v))
                    .collect();
                (k1.0.to_string(), inner_str)
            })
            .collect();
        let change_counts = self.change_counts
            .iter()
            .map(|(k, v)| (k.0.to_string(), *v))
            .collect();
        AnalysisData {
            last_hash: self.last_hash.as_ref().map(|h| h.as_str().to_string()),
            path_to_id: self.path_to_id.iter().map(|(k, v)| (k.as_str().to_string(), v.0)).collect(),
            id_to_path: self.id_to_path.iter().map(|p| p.as_str().to_string()).collect(),
            co_change_counts,
            change_counts,
        }
    }

    fn from_analysis_data(&mut self, data: AnalysisData) {
        self.last_hash = data.last_hash.map(CommitHash::new);
        self.path_to_id = data.path_to_id.into_iter().map(|(k, v)| (RepoPath::new(k), FileId(v))).collect();
        self.id_to_path = data.id_to_path.into_iter().map(RepoPath::new).collect();
        self.co_change_counts = data
            .co_change_counts
            .iter()
            .filter_map(|(k1, inner)| {
                let id1 = FileId(k1.parse::<u32>().ok()?);
                let inner_map = inner
                    .iter()
                    .filter_map(|(k2, v)| Some((FileId(k2.parse::<u32>().ok()?), *v)))
                    .collect();
                Some((id1, inner_map))
            })
            .collect();
        self.change_counts = data.change_counts
            .iter()
            .filter_map(|(k, v)| Some((FileId(k.parse::<u32>().ok()?), *v)))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ignore::GlobPattern;
    use crate::types::{CommitHash, FileId};
    use tempfile::TempDir;

    fn setup() -> (TempDir, CoChangeAnalyzer) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        let analyzer = CoChangeAnalyzer::new(&path);
        (dir, analyzer)
    }

    #[test]
    fn get_id_assigns_sequential_ids() {
        let (_dir, mut a) = setup();
        let id1 = a.get_id("app/root.tsx");
        let id2 = a.get_id("package.json");
        let id3 = a.get_id("app/root.tsx");
        assert_eq!(id1, FileId(0));
        assert_eq!(id2, FileId(1));
        assert_eq!(id1, id3);
        assert_eq!(a.id_to_path[0].as_str(), "app/root.tsx");
    }

    #[test]
    fn update_counts_increments_pairs() {
        let (_dir, mut a) = setup();
        a.update_counts(&["a.py".to_string(), "b.py".to_string(), "c.py".to_string()]);
        let id_a = *a.path_to_id.get("a.py").unwrap();
        let id_b = *a.path_to_id.get("b.py").unwrap();
        let id_c = *a.path_to_id.get("c.py").unwrap();
        assert_eq!(a.co_change_counts[&id_a][&id_b], 1);
        assert_eq!(a.co_change_counts[&id_a][&id_c], 1);
        assert_eq!(a.co_change_counts[&id_b][&id_c], 1);

        a.update_counts(&["a.py".to_string(), "b.py".to_string()]);
        assert_eq!(a.co_change_counts[&id_a][&id_b], 2);
    }

    #[test]
    fn single_file_commit_increments_file_change_count_but_no_pairs() {
        let (_dir, mut a) = setup();
        a.update_counts(&["a.py".to_string()]);
        let id_a = *a.path_to_id.get("a.py").unwrap();
        assert_eq!(a.change_counts[&id_a], 1);
        assert!(a.co_change_counts.get(&id_a).map_or(true, |m| m.is_empty()));
    }

    #[test]
    fn save_load_round_trip() {
        let (_dir, mut a) = setup();
        a.get_id("a.py");
        a.update_counts(&["a.py".to_string(), "b.py".to_string()]);
        a.last_hash = Some(CommitHash::new("abcdef"));
        a.save_data().unwrap();

        let mut a2 = CoChangeAnalyzer::new(a.data_path.clone());
        a2.load_data().unwrap();
        assert_eq!(a2.last_hash.as_ref().map(CommitHash::as_str), Some("abcdef"));
        assert_eq!(a2.path_to_id["a.py"], FileId(0));
        assert_eq!(a2.co_change_counts[&FileId(0)][&FileId(1)], 1);
    }

    #[test]
    fn handle_rename_transfers_id() {
        let (_dir, mut a) = setup();
        let id_a = a.get_id("a.py");
        a.get_id("c.py");
        a.handle_rename("a.py", "b.py");
        assert_eq!(a.path_to_id["b.py"], id_a);
        assert!(!a.path_to_id.contains_key("a.py"));
    }

    #[test]
    fn parse_name_status_handles_renames_and_changes() {
        let (_dir, mut a) = setup();
        let id_a = a.get_id("a.py");
        let output = "R100\ta.py\tb.py\nM\tc.py\n\nA\td.py\n";
        let files = a.parse_name_status(output);
        assert_eq!(a.path_to_id["b.py"], id_a);
        assert!(files.contains(&"b.py".to_string()));
        assert!(files.contains(&"c.py".to_string()));
        assert!(files.contains(&"d.py".to_string()));
        assert!(!files.contains(&"a.py".to_string()));
    }

    #[test]
    fn parse_name_status_excludes_ignored() {
        let (_dir, mut a) = setup();
        a.ignore_patterns = vec![GlobPattern::new("package-lock.json")];
        let output = "M\tpackage.json\nM\tpackage-lock.json\nM\tapp/root.tsx\n";
        let files = a.parse_name_status(output);
        assert!(files.contains(&"package.json".to_string()));
        assert!(files.contains(&"app/root.tsx".to_string()));
        assert!(!files.contains(&"package-lock.json".to_string()));
    }
}
