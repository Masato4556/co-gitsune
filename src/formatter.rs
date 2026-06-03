use crate::types::FilePair;

pub trait Formatter {
    fn format(&self, pairs: &[FilePair]) -> String;
}

pub struct CliFormatter;

impl Formatter for CliFormatter {
    fn format(&self, pairs: &[FilePair]) -> String {
        if pairs.is_empty() {
            return "No pairs found.".to_string();
        }
        let max_f1 = pairs.iter().map(|p| p.file1.as_str().len()).max().unwrap_or(6);
        let header = format!(
            "{:>4} | {:>5} | {:>7} | {:<width$} | File 2",
            "Rank",
            "Count",
            "Jaccard",
            "File 1",
            width = max_f1
        );
        let sep = "-".repeat(header.len());
        let mut lines = vec![header, sep];
        for (i, p) in pairs.iter().enumerate() {
            lines.push(format!(
                "{:>4} | {:>5} | {:>7.4} | {:<width$} | {}",
                i + 1,
                p.count,
                p.jaccard,
                p.file1,
                p.file2,
                width = max_f1
            ));
        }
        lines.join("\n")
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
                "| {} | {} | {:.4} | `{}` | `{}` |",
                i + 1,
                p.count,
                p.jaccard,
                p.file1,
                p.file2
            ));
        }
        lines.join("\n")
    }
}
