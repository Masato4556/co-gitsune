/// Strategy for computing a score from co-change statistics.
pub trait Scorer {
    fn score(&self, co_change: u32, count_a: u32, count_b: u32) -> f64;
}

/// Sorts by raw co-change count.
pub struct CountScorer;

impl Scorer for CountScorer {
    fn score(&self, co_change: u32, _count_a: u32, _count_b: u32) -> f64 {
        co_change as f64
    }
}

/// Jaccard similarity: co_change / (count_a + count_b - co_change).
pub struct JaccardScorer;

impl Scorer for JaccardScorer {
    fn score(&self, co_change: u32, count_a: u32, count_b: u32) -> f64 {
        let union = count_a.saturating_add(count_b).saturating_sub(co_change);
        if union > 0 { co_change as f64 / union as f64 } else { 0.0 }
    }
}
