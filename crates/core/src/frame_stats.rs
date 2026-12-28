//! Summary of how long the frames of a run took.

/// Frame times in milliseconds, from the shortest to the longest.
#[derive(Clone, Debug)]
pub struct FrameStats {
    pub p50: f32,
    pub p99: f32,
    sorted: Vec<f32>,
}

impl FrameStats {
    /// Returns `None` without frames.
    pub fn new(ms: &[f32]) -> Option<Self> {
        let mut sorted = ms.to_vec();
        sorted.sort_by(f32::total_cmp);
        let last = sorted.len().checked_sub(1)?;
        let percentile = |share: f32| sorted[(last as f32 * share).round() as usize];
        Some(Self {
            p50: percentile(0.5),
            p99: percentile(0.99),
            sorted,
        })
    }

    /// Share of the frames that took at most `budget_ms`, from 0 to 1.
    pub fn share_within(&self, budget_ms: f32) -> f32 {
        let within = self.sorted.partition_point(|ms| *ms <= budget_ms);
        within as f32 / self.sorted.len() as f32
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_a_run() {
        let mut ms = vec![10.0; 99];
        ms.insert(50, 40.0);
        let stats = FrameStats::new(&ms).unwrap();
        assert_eq!(stats.p50, 10.0);
        assert_eq!(stats.share_within(16.6), 0.99);
    }

    #[test]
    fn needs_a_frame() {
        assert!(FrameStats::new(&[]).is_none());
    }
}
