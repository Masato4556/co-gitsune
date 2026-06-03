use std::collections::HashMap;

use crate::scorer::Scorer;
use crate::types::{AnalysisData, FilePair, FileId, RepoPath};

pub fn filter_pairs(data: &AnalysisData, top_n: Option<usize>, filter_file: Option<&str>, scorer: &dyn Scorer, min_count: Option<u32>) -> Vec<FilePair> {
    let filter_id = filter_file.and_then(|f| data.file_to_id.get(f).copied().map(FileId));
    if filter_file.is_some() && filter_id.is_none() {
        return Vec::new();
    }

    let counts: HashMap<FileId, HashMap<FileId, u32>> = data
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
    let file_change_counts: HashMap<FileId, u32> = data.file_change_counts
        .iter()
        .filter_map(|(k, v)| Some((FileId(k.parse::<u32>().ok()?), *v)))
        .collect();

    let id_to_file: Vec<RepoPath> = data.id_to_file.iter().map(|s| RepoPath::new(s)).collect();
    collect_pairs(&counts, &id_to_file, &file_change_counts, top_n, filter_id, scorer, min_count)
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

    #[test]
    fn returns_all_pairs_sorted_by_count_descending() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, None, &CountScorer, None);
        assert_eq!(pairs.len(), 5);
        assert_eq!(pairs[0].count, 10);
        assert_eq!(pairs[0].file1.as_str(), "a.py");
        assert_eq!(pairs[0].file2.as_str(), "b.py");
    }

    #[test]
    fn filters_by_filename() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, Some("b.py"), &CountScorer, None);
        assert_eq!(pairs.len(), 3);
        for p in &pairs {
            assert!(p.file1.as_str() == "b.py" || p.file2.as_str() == "b.py");
        }
    }

    #[test]
    fn limits_to_top_n() {
        let data = make_data();
        let pairs = filter_pairs(&data, Some(3), None, &CountScorer, None);
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].count, 10);
        assert_eq!(pairs[1].count, 8);
        assert_eq!(pairs[2].count, 5);
    }

    #[test]
    fn returns_empty_for_unknown_filter_file() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, Some("unknown.py"), &CountScorer, None);
        assert!(pairs.is_empty());
    }

    #[test]
    fn min_count_filters_low_count_pairs() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, None, &CountScorer, Some(5));
        assert!(pairs.iter().all(|p| p.count >= 5));
        assert_eq!(pairs.len(), 3); // counts: 10, 8, 5
    }
}

fn collect_pairs(
    counts: &HashMap<FileId, HashMap<FileId, u32>>,
    id_to_file: &[RepoPath],
    file_change_counts: &HashMap<FileId, u32>,
    top_n: Option<usize>,
    filter_id: Option<FileId>,
    scorer: &dyn Scorer,
    min_count: Option<u32>,
) -> Vec<FilePair> {
    let mut pairs: Vec<FilePair> = Vec::new();
    for (&id1, inner) in counts {
        for (&id2, &count) in inner {
            if let Some(fid) = filter_id {
                if id1 != fid && id2 != fid {
                    continue;
                }
            }
            if min_count.is_some_and(|min| count < min) {
                continue;
            }
            let file1 = id_to_file.get(id1.as_usize()).cloned().unwrap_or_default();
            let file2 = id_to_file.get(id2.as_usize()).cloned().unwrap_or_default();
            let count_a = file_change_counts.get(&id1).copied().unwrap_or(0);
            let count_b = file_change_counts.get(&id2).copied().unwrap_or(0);
            let score = scorer.score(count, count_a, count_b);
            let union = count_a.saturating_add(count_b).saturating_sub(count);
            let jaccard = if union > 0 { count as f64 / union as f64 } else { 0.0 };
            pairs.push(FilePair { count, jaccard, score, file1, file2 });
        }
    }
    pairs.sort_unstable_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    if let Some(n) = top_n {
        pairs.truncate(n);
    }
    pairs
}
