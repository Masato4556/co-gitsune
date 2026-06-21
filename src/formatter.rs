use crate::types::FilePair;

pub trait Formatter {
    fn format(&self, pairs: &[FilePair]) -> String;
}

fn common_path_prefix(pairs: &[FilePair]) -> Option<String> {
    if pairs.is_empty() {
        return None;
    }

    let dir_components: Vec<Vec<&str>> = pairs
        .iter()
        .flat_map(|p| [p.entry1.path.as_str(), p.entry2.path.as_str()])
        .map(|path| {
            let parts: Vec<&str> = path.split('/').collect();
            if parts.len() > 1 {
                parts[..parts.len() - 1].to_vec()
            } else {
                vec![]
            }
        })
        .collect();

    if dir_components.iter().any(|c| c.is_empty()) {
        return None;
    }

    let first = &dir_components[0];
    let mut common_len = first.len();
    for comp in &dir_components[1..] {
        common_len = common_len
            .min(first.iter().zip(comp.iter()).take_while(|(a, b)| a == b).count());
    }

    if common_len == 0 {
        return None;
    }

    Some(first[..common_len].join("/") + "/")
}

pub struct CliFormatter {
    pub full_path: bool,
}

impl Formatter for CliFormatter {
    fn format(&self, pairs: &[FilePair]) -> String {
        if pairs.is_empty() {
            return "No pairs found.".to_string();
        }

        let prefix = if self.full_path {
            None
        } else {
            common_path_prefix(pairs)
        };

        let strip = |path: &str| -> String {
            match &prefix {
                Some(p) => path.strip_prefix(p.as_str()).unwrap_or(path).to_string(),
                None => path.to_string(),
            }
        };

        let col1_width = pairs
            .iter()
            .map(|p| format!("{} ({} changes)", strip(p.entry1.path.as_str()), p.entry1.changes).len())
            .max()
            .unwrap_or(6);
        let header = format!(
            "{:>4} | {:>5} | {:>7} | {:<width$} | File 2",
            "Rank",
            "Count",
            "Jaccard",
            "File 1",
            width = col1_width
        );
        let sep = "-".repeat(header.len());
        let mut lines = Vec::new();
        if let Some(ref p) = prefix {
            lines.push(format!("(common prefix omitted: {p})"));
        }
        lines.extend([header, sep]);
        for (i, p) in pairs.iter().enumerate() {
            let f1 = format!("{} ({} changes)", strip(p.entry1.path.as_str()), p.entry1.changes);
            let f2 = format!("{} ({} changes)", strip(p.entry2.path.as_str()), p.entry2.changes);
            lines.push(format!(
                "{:>4} | {:>5} | {:>7.4} | {:<width$} | {}",
                i + 1,
                p.count,
                p.jaccard,
                f1,
                f2,
                width = col1_width
            ));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{FileEntry, RepoPath};

    fn make_pair(p1: &str, p2: &str) -> FilePair {
        FilePair {
            entry1: FileEntry { path: RepoPath::new(p1), changes: 1 },
            entry2: FileEntry { path: RepoPath::new(p2), changes: 1 },
            count: 1,
            jaccard: 0.5,
            score: 1.0,
        }
    }

    #[test]
    fn common_prefix_shared_dir() {
        let pairs = vec![
            make_pair("src/auth/login.rs", "src/auth/session.rs"),
            make_pair("src/auth/token.rs", "src/auth/middleware.rs"),
        ];
        assert_eq!(common_path_prefix(&pairs), Some("src/auth/".to_string()));
    }

    #[test]
    fn common_prefix_partial_dir() {
        let pairs = vec![
            make_pair("src/foo/a.rs", "src/bar/b.rs"),
        ];
        assert_eq!(common_path_prefix(&pairs), Some("src/".to_string()));
    }

    #[test]
    fn common_prefix_none_when_root_file() {
        let pairs = vec![
            make_pair("src/foo/a.rs", "README.md"),
        ];
        assert_eq!(common_path_prefix(&pairs), None);
    }

    #[test]
    fn common_prefix_none_when_no_shared_dir() {
        let pairs = vec![
            make_pair("src/a.rs", "tests/b.rs"),
        ];
        assert_eq!(common_path_prefix(&pairs), None);
    }

    #[test]
    fn cli_formatter_strips_prefix_by_default() {
        let pairs = vec![make_pair("src/auth/login.rs", "src/auth/session.rs")];
        let output = CliFormatter { full_path: false }.format(&pairs);
        assert!(output.contains("(common prefix omitted: src/auth/)"));
        assert!(output.contains("login.rs"));
        assert!(!output.contains("src/auth/login.rs"));
    }

    #[test]
    fn cli_formatter_full_path_skips_strip() {
        let pairs = vec![make_pair("src/auth/login.rs", "src/auth/session.rs")];
        let output = CliFormatter { full_path: true }.format(&pairs);
        assert!(!output.contains("common prefix"));
        assert!(output.contains("src/auth/login.rs"));
    }
}

pub struct MarkdownFormatter;

impl Formatter for MarkdownFormatter {
    fn format(&self, pairs: &[FilePair]) -> String {
        if pairs.is_empty() {
            return "No pairs found.".to_string();
        }
        let mut lines = vec![
            "| Rank | Count | Jaccard | File 1 | File 2 |".to_string(),
            "|------|-------|---------|--------|--------|".to_string(),
        ];
        for (i, p) in pairs.iter().enumerate() {
            lines.push(format!(
                "| {} | {} | {:.4} | `{}` ({} changes) | `{}` ({} changes) |",
                i + 1,
                p.count,
                p.jaccard,
                p.entry1.path,
                p.entry1.changes,
                p.entry2.path,
                p.entry2.changes,
            ));
        }
        lines.join("\n")
    }
}
