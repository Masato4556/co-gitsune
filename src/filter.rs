use std::collections::HashMap;

use crate::ignore::fnmatch;
use crate::scorer::Scorer;
use crate::types::{AnalysisData, FilePair, FileId, RepoPath};

fn jaccard_similarity(co_change: u32, count_a: u32, count_b: u32) -> f64 {
    let union = count_a.saturating_add(count_b).saturating_sub(co_change);
    if union > 0 { co_change as f64 / union as f64 } else { 0.0 }
}

/// Returns true if `path` matches `pattern`.
/// - Patterns containing `*` or `?` are matched as fnmatch-style globs.
/// - Otherwise, matches exactly or as a directory prefix
///   (`src/foo` matches `src/foo` and `src/foo/bar.ts`).
fn matches_filter(path: &str, pattern: &str) -> bool {
    if pattern.contains('*') || pattern.contains('?') {
        return fnmatch(path, pattern);
    }
    let prefix = pattern.trim_end_matches('/');
    path == prefix || path.starts_with(&format!("{prefix}/"))
}

fn collect_pairs(
    counts: &HashMap<FileId, HashMap<FileId, u32>>,
    id_to_file: &[RepoPath],
    file_change_counts: &HashMap<FileId, u32>,
    top_n: Option<usize>,
    filters: &[String],
    scorer: &dyn Scorer,
    min_count: Option<u32>,
) -> Vec<FilePair> {
    let mut pairs: Vec<FilePair> = Vec::new();
    for (&id1, inner) in counts {
        for (&id2, &count) in inner {
            if min_count.is_some_and(|min| count < min) {
                continue;
            }
            let file1 = id_to_file.get(id1.as_usize()).cloned().unwrap_or_default();
            let file2 = id_to_file.get(id2.as_usize()).cloned().unwrap_or_default();
            // AND condition: every filter must be matched by at least one file in the pair.
            if !filters.iter().all(|f| {
                matches_filter(file1.as_str(), f) || matches_filter(file2.as_str(), f)
            }) {
                continue;
            }
            let count_a = file_change_counts.get(&id1).copied().unwrap_or(0);
            let count_b = file_change_counts.get(&id2).copied().unwrap_or(0);
            let score = scorer.score(count, count_a, count_b);
            let jaccard = jaccard_similarity(count, count_a, count_b);
            pairs.push(FilePair { count, jaccard, score, file1, file2 });
        }
    }
    pairs.sort_unstable_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    if let Some(n) = top_n {
        pairs.truncate(n);
    }
    pairs
}

struct ResolvedData {
    counts: HashMap<FileId, HashMap<FileId, u32>>,
    id_to_file: Vec<RepoPath>,
    file_change_counts: HashMap<FileId, u32>,
}

fn resolve_ids(data: &AnalysisData) -> ResolvedData {
    let counts = data
        .counts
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
    let file_change_counts = data.file_change_counts
        .iter()
        .filter_map(|(k, v)| Some((FileId(k.parse::<u32>().ok()?), *v)))
        .collect();
    let id_to_file = data.id_to_file.iter().map(|s| RepoPath::new(s)).collect();
    ResolvedData { counts, id_to_file, file_change_counts }
}

pub fn filter_pairs(data: &AnalysisData, top_n: Option<usize>, filters: &[String], scorer: &dyn Scorer, min_count: Option<u32>) -> Vec<FilePair> {
    let resolved = resolve_ids(data);
    collect_pairs(&resolved.counts, &resolved.id_to_file, &resolved.file_change_counts, top_n, filters, scorer, min_count)
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::scorer::CountScorer;
    use crate::types::AnalysisData;
    use std::collections::HashMap;

    fn make_data() -> AnalysisData {
        // id_to_file: [a.py, b.py, c.py, d.py]
        // counts: a-b=10, a-c=5, b-c=8, b-d=2, c-d=4
        let id_to_file = vec![
            "a.py".to_string(),
            "b.py".to_string(),
            "c.py".to_string(),
            "d.py".to_string(),
        ];
        let file_to_id = id_to_file
            .iter()
            .enumerate()
            .map(|(i, f)| (f.clone(), i as u32))
            .collect();
        let counts: HashMap<String, HashMap<String, u32>> = [
            ("0", vec![("1", 10u32), ("2", 5)]),
            ("1", vec![("2", 8), ("3", 2)]),
            ("2", vec![("3", 4)]),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.into_iter().map(|(k2, v2)| (k2.to_string(), v2)).collect()))
        .collect();
        AnalysisData { last_hash: None, file_to_id, id_to_file, counts, file_change_counts: HashMap::new() }
    }

    fn filters(patterns: &[&str]) -> Vec<String> {
        patterns.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn returns_all_pairs_sorted_by_count_descending() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, &[], &CountScorer, None);
        assert_eq!(pairs.len(), 5);
        assert_eq!(pairs[0].count, 10);
        assert_eq!(pairs[0].file1.as_str(), "a.py");
        assert_eq!(pairs[0].file2.as_str(), "b.py");
    }

    #[test]
    fn filters_by_exact_filename() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, &filters(&["b.py"]), &CountScorer, None);
        assert_eq!(pairs.len(), 3);
        for p in &pairs {
            assert!(p.file1.as_str() == "b.py" || p.file2.as_str() == "b.py");
        }
    }

    #[test]
    fn limits_to_top_n() {
        let data = make_data();
        let pairs = filter_pairs(&data, Some(3), &[], &CountScorer, None);
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].count, 10);
        assert_eq!(pairs[1].count, 8);
        assert_eq!(pairs[2].count, 5);
    }

    #[test]
    fn returns_empty_for_unknown_filter_file() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, &filters(&["unknown.py"]), &CountScorer, None);
        assert!(pairs.is_empty());
    }

    #[test]
    fn min_count_filters_low_count_pairs() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, &[], &CountScorer, Some(5));
        assert!(pairs.iter().all(|p| p.count >= 5));
        assert_eq!(pairs.len(), 3); // counts: 10, 8, 5
    }

    #[test]
    fn matches_filter_exact_and_prefix() {
        assert!(matches_filter("src/foo/bar.ts", "src/foo"));
        assert!(matches_filter("src/foo/bar.ts", "src/foo/"));
        assert!(matches_filter("src/foo.ts", "src/foo.ts"));
        assert!(!matches_filter("src/foobar.ts", "src/foo"));
    }

    #[test]
    fn matches_filter_glob() {
        assert!(matches_filter("src/foo.test.ts", "**/*.test.ts"));
        assert!(matches_filter("a/b/c.test.ts", "**/*.test.ts"));
        assert!(!matches_filter("src/foo.ts", "**/*.test.ts"));
    }

    #[test]
    fn and_filter_requires_both_patterns_matched() {
        let data = make_data();
        // Only pairs where one file matches "a*" AND one matches "b*"
        let pairs = filter_pairs(&data, None, &filters(&["a*", "b*"]), &CountScorer, None);
        assert_eq!(pairs.len(), 1); // only a.py ↔ b.py
        assert!(
            (pairs[0].file1.as_str() == "a.py" && pairs[0].file2.as_str() == "b.py")
                || (pairs[0].file1.as_str() == "b.py" && pairs[0].file2.as_str() == "a.py")
        );
    }
}
