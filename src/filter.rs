use std::collections::HashMap;

use crate::ignore::fnmatch;
use crate::scorer::Scorer;
use crate::types::{AnalysisData, FileEntry, FilePair, FileId, RepoPath};

pub struct PatternRule {
    pub pattern: String,
    pub exclude: bool,
}

impl PatternRule {
    pub fn include(pattern: impl Into<String>) -> Self {
        Self { pattern: pattern.into(), exclude: false }
    }

    pub fn exclude(pattern: impl Into<String>) -> Self {
        Self { pattern: pattern.into(), exclude: true }
    }

    fn matches_pair(&self, path1: &str, path2: &str) -> bool {
        let pair_matches = matches_pattern(path1, &self.pattern) || matches_pattern(path2, &self.pattern);
        if self.exclude { !pair_matches } else { pair_matches }
    }
}

fn jaccard_similarity(co_change: u32, count_a: u32, count_b: u32) -> f64 {
    let union = count_a.saturating_add(count_b).saturating_sub(co_change);
    if union > 0 { co_change as f64 / union as f64 } else { 0.0 }
}

/// Returns true if `path` matches `pattern`.
/// - Patterns containing `*` or `?` are matched as fnmatch-style globs.
/// - Otherwise, matches exactly or as a directory prefix
///   (`src/foo` matches `src/foo` and `src/foo/bar.ts`).
fn matches_pattern(path: &str, pattern: &str) -> bool {
    if pattern.contains('*') || pattern.contains('?') {
        return fnmatch(path, pattern);
    }
    let prefix = pattern.trim_end_matches('/');
    path == prefix || path.starts_with(&format!("{prefix}/"))
}

fn collect_pairs(
    co_change_counts: &HashMap<FileId, HashMap<FileId, u32>>,
    id_to_path: &[RepoPath],
    change_counts: &HashMap<FileId, u32>,
    rules: &[PatternRule],
    scorer: &dyn Scorer,
    min_count: Option<u32>,
) -> Vec<FilePair> {
    let mut pairs: Vec<FilePair> = Vec::new();
    for (&id1, inner) in co_change_counts {
        for (&id2, &count) in inner {
            if min_count.is_some_and(|min| count < min) {
                continue;
            }
            let path1 = id_to_path.get(id1.as_usize()).cloned().unwrap_or_default();
            let path2 = id_to_path.get(id2.as_usize()).cloned().unwrap_or_default();
            if !rules.iter().all(|r| r.matches_pair(path1.as_str(), path2.as_str())) {
                continue;
            }
            let changes_a = change_counts.get(&id1).copied().unwrap_or(0);
            let changes_b = change_counts.get(&id2).copied().unwrap_or(0);
            let score = scorer.score(count, changes_a, changes_b);
            let jaccard = jaccard_similarity(count, changes_a, changes_b);
            pairs.push(FilePair {
                entry1: FileEntry { path: path1, changes: changes_a },
                entry2: FileEntry { path: path2, changes: changes_b },
                count,
                jaccard,
                score,
            });
        }
    }
    pairs.sort_unstable_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    pairs
}

struct ResolvedData {
    co_change_counts: HashMap<FileId, HashMap<FileId, u32>>,
    id_to_path: Vec<RepoPath>,
    change_counts: HashMap<FileId, u32>,
}

fn resolve_ids(data: &AnalysisData) -> ResolvedData {
    let co_change_counts = data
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
    let change_counts = data.change_counts
        .iter()
        .filter_map(|(k, v)| Some((FileId(k.parse::<u32>().ok()?), *v)))
        .collect();
    let id_to_path = data.id_to_path.iter().map(|s| RepoPath::new(s)).collect();
    ResolvedData { co_change_counts, id_to_path, change_counts }
}

pub fn filter_pairs(data: &AnalysisData, rules: &[PatternRule], scorer: &dyn Scorer, min_count: Option<u32>) -> Vec<FilePair> {
    let resolved = resolve_ids(data);
    collect_pairs(&resolved.co_change_counts, &resolved.id_to_path, &resolved.change_counts, rules, scorer, min_count)
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::scorer::CountScorer;
    use crate::types::AnalysisData;
    use std::collections::HashMap;

    fn make_data() -> AnalysisData {
        let id_to_path = vec![
            "a.py".to_string(),
            "b.py".to_string(),
            "c.py".to_string(),
            "d.py".to_string(),
        ];
        let path_to_id = id_to_path
            .iter()
            .enumerate()
            .map(|(i, f)| (f.clone(), i as u32))
            .collect();
        let co_change_counts: HashMap<String, HashMap<String, u32>> = [
            ("0", vec![("1", 10u32), ("2", 5)]),
            ("1", vec![("2", 8), ("3", 2)]),
            ("2", vec![("3", 4)]),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.into_iter().map(|(k2, v2)| (k2.to_string(), v2)).collect()))
        .collect();
        AnalysisData { last_hash: None, path_to_id, id_to_path, co_change_counts, change_counts: HashMap::new() }
    }

    fn includes(patterns: &[&str]) -> Vec<PatternRule> {
        patterns.iter().map(|s| PatternRule::include(*s)).collect()
    }

    fn excludes(patterns: &[&str]) -> Vec<PatternRule> {
        patterns.iter().map(|s| PatternRule::exclude(*s)).collect()
    }

    #[test]
    fn returns_all_pairs_sorted_by_count_descending() {
        let data = make_data();
        let pairs = filter_pairs(&data, &[], &CountScorer, None);
        assert_eq!(pairs.len(), 5);
        assert_eq!(pairs[0].count, 10);
        assert_eq!(pairs[0].entry1.path.as_str(), "a.py");
        assert_eq!(pairs[0].entry2.path.as_str(), "b.py");
    }

    #[test]
    fn filters_by_exact_filename() {
        let data = make_data();
        let pairs = filter_pairs(&data, &includes(&["b.py"]), &CountScorer, None);
        assert_eq!(pairs.len(), 3);
        for p in &pairs {
            assert!(p.entry1.path.as_str() == "b.py" || p.entry2.path.as_str() == "b.py");
        }
    }

    #[test]
    fn caller_truncate_top_n() {
        let data = make_data();
        let mut pairs = filter_pairs(&data, &[], &CountScorer, None);
        pairs.truncate(3);
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].count, 10);
        assert_eq!(pairs[1].count, 8);
        assert_eq!(pairs[2].count, 5);
    }

    #[test]
    fn returns_empty_for_unknown_filter_file() {
        let data = make_data();
        let pairs = filter_pairs(&data, &includes(&["unknown.py"]), &CountScorer, None);
        assert!(pairs.is_empty());
    }

    #[test]
    fn min_count_filters_low_count_pairs() {
        let data = make_data();
        let pairs = filter_pairs(&data, &[], &CountScorer, Some(5));
        assert!(pairs.iter().all(|p| p.count >= 5));
        assert_eq!(pairs.len(), 3); // counts: 10, 8, 5
    }

    #[test]
    fn matches_pattern_exact_and_prefix() {
        assert!(matches_pattern("src/foo/bar.ts", "src/foo"));
        assert!(matches_pattern("src/foo/bar.ts", "src/foo/"));
        assert!(matches_pattern("src/foo.ts", "src/foo.ts"));
        assert!(!matches_pattern("src/foobar.ts", "src/foo"));
    }

    #[test]
    fn matches_pattern_glob() {
        assert!(matches_pattern("src/foo.test.ts", "**/*.test.ts"));
        assert!(matches_pattern("a/b/c.test.ts", "**/*.test.ts"));
        assert!(!matches_pattern("src/foo.ts", "**/*.test.ts"));
    }

    #[test]
    fn and_filter_requires_both_patterns_matched() {
        let data = make_data();
        // Only pairs where one file matches "a*" AND one matches "b*"
        let pairs = filter_pairs(&data, &includes(&["a*", "b*"]), &CountScorer, None);
        assert_eq!(pairs.len(), 1); // only a.py ↔ b.py
        assert!(
            (pairs[0].entry1.path.as_str() == "a.py" && pairs[0].entry2.path.as_str() == "b.py")
                || (pairs[0].entry1.path.as_str() == "b.py" && pairs[0].entry2.path.as_str() == "a.py")
        );
    }

    #[test]
    fn exclude_removes_pairs_involving_matched_file() {
        let data = make_data();
        let all = filter_pairs(&data, &[], &CountScorer, None);
        let without_a = filter_pairs(&data, &excludes(&["a.py"]), &CountScorer, None);
        // a.py appears in pairs: a↔b (10), a↔c (5) — so 2 pairs removed
        assert_eq!(without_a.len(), all.len() - 2);
        for p in &without_a {
            assert_ne!(p.entry1.path.as_str(), "a.py");
            assert_ne!(p.entry2.path.as_str(), "a.py");
        }
    }

    #[test]
    fn exclude_with_glob_pattern() {
        let data = make_data();
        let pairs = filter_pairs(&data, &excludes(&["*.py"]), &CountScorer, None);
        assert!(pairs.is_empty());
    }

    #[test]
    fn exclude_and_filter_can_be_combined() {
        let data = make_data();
        // Filter to pairs involving b.py, then exclude d.py
        let mut rules = includes(&["b.py"]);
        rules.extend(excludes(&["d.py"]));
        let pairs = filter_pairs(&data, &rules, &CountScorer, None);
        // b.py pairs: a↔b (10), b↔c (8), b↔d (2) — excluding d.py removes b↔d
        assert_eq!(pairs.len(), 2);
        for p in &pairs {
            assert_ne!(p.entry1.path.as_str(), "d.py");
            assert_ne!(p.entry2.path.as_str(), "d.py");
        }
    }
}
