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
        let col1_width = pairs
            .iter()
            .map(|p| format!("{} ({} changes)", p.entry1.path, p.entry1.changes).len())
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
        let mut lines = vec![header, sep];
        for (i, p) in pairs.iter().enumerate() {
            let f1 = format!("{} ({} changes)", p.entry1.path, p.entry1.changes);
            let f2 = format!("{} ({} changes)", p.entry2.path, p.entry2.changes);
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
