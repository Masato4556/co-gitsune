use std::collections::HashMap;

#[cfg(feature = "mcp")]
use crate::analyzer::CoChangeAnalyzer;
use crate::types::{AnalysisData, FilePair, FileId, RepoPath};

/// Filter pairs from JSON-loaded `AnalysisData`. String keys are parsed to u32 once
/// before iterating, avoiding repeated parsing per pair.
pub fn filter_pairs(data: &AnalysisData, top_n: Option<usize>, filter_file: Option<&str>) -> Vec<FilePair> {
    let filter_id = filter_file.and_then(|f| data.file_to_id.get(f).copied().map(FileId));
    if filter_file.is_some() && filter_id.is_none() {
        return Vec::new();
    }

    // Parse String→FileId keys once up-front.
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

    let id_to_file: Vec<RepoPath> = data.id_to_file.iter().map(|s| RepoPath::new(s)).collect();
    collect_pairs(&counts, &id_to_file, top_n, filter_id)
}

/// Filter pairs directly from the analyzer's internal u32 maps, avoiding all string parsing.
#[cfg(feature = "mcp")]
pub(crate) fn filter_pairs_from_analyzer(
    analyzer: &CoChangeAnalyzer,
    top_n: Option<usize>,
    filter_file: Option<&str>,
) -> Vec<FilePair> {
    let filter_id = filter_file.and_then(|f| analyzer.file_to_id.get(f).copied());
    if filter_file.is_some() && filter_id.is_none() {
        return Vec::new();
    }
    collect_pairs(&analyzer.counts, &analyzer.id_to_file, top_n, filter_id)

}

#[cfg(test)]
mod tests {
    use super::*;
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
        AnalysisData { last_hash: None, file_to_id, id_to_file, counts }
    }

    #[test]
    fn returns_all_pairs_sorted_by_count_descending() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, None);
        assert_eq!(pairs.len(), 5);
        assert_eq!(pairs[0].count, 10);
        assert_eq!(pairs[0].file1.as_str(), "a.py");
        assert_eq!(pairs[0].file2.as_str(), "b.py");
    }

    #[test]
    fn filters_by_filename() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, Some("b.py"));
        assert_eq!(pairs.len(), 3);
        for p in &pairs {
            assert!(p.file1.as_str() == "b.py" || p.file2.as_str() == "b.py");
        }
    }

    #[test]
    fn limits_to_top_n() {
        let data = make_data();
        let pairs = filter_pairs(&data, Some(3), None);
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].count, 10);
        assert_eq!(pairs[1].count, 8);
        assert_eq!(pairs[2].count, 5);
    }

    #[test]
    fn returns_empty_for_unknown_filter_file() {
        let data = make_data();
        let pairs = filter_pairs(&data, None, Some("unknown.py"));
        assert!(pairs.is_empty());
    }
}

fn collect_pairs(
    counts: &HashMap<FileId, HashMap<FileId, u32>>,
    id_to_file: &[RepoPath],
    top_n: Option<usize>,
    filter_id: Option<FileId>,
) -> Vec<FilePair> {
    let mut pairs: Vec<FilePair> = Vec::new();
    for (&id1, inner) in counts {
        for (&id2, &count) in inner {
            if let Some(fid) = filter_id {
                if id1 != fid && id2 != fid {
                    continue;
                }
            }
            let file1 = id_to_file.get(id1.as_usize()).cloned().unwrap_or_default();
            let file2 = id_to_file.get(id2.as_usize()).cloned().unwrap_or_default();
            pairs.push(FilePair { count, file1, file2 });
        }
    }
    pairs.sort_unstable_by(|a, b| b.count.cmp(&a.count));
    if let Some(n) = top_n {
        pairs.truncate(n);
    }
    pairs
}
