//! Performance budget targets from `docs/ARCHITECTURE.md`.
//!
//! These constants are used by benchmark harnesses and CI regression tests.

/// Named performance budget metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BudgetMetric {
    /// Cold start to first pixel, 24 MP JPEG (ms, p95).
    ColdStartFirstPixelMs,
    /// Warm open to first pixel, 24 MP JPEG (ms, p95).
    WarmOpenMs,
    /// Next photo when prefetched (ms, p95).
    NextPhotoPrefetchedMs,
    /// Max frame time while scrolling 100k grid items (ms).
    GridScroll100kFrameMs,
    /// Slider response on 24 MP preview (ms, p95).
    SliderResponseMs,
    /// Brush stroke latency (ms, p95).
    BrushLatencyMs,
    /// Export 24 MP JPEG with 10 adjustments (ms, p95).
    Export24MpJpegMs,
    /// Viewer idle RAM footprint (MB).
    ViewerIdleRamMb,
    /// Base installer size without AI models (MB).
    InstallerWithoutModelsMb,
}

/// A single measurable budget target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformanceBudget {
    /// Metric identifier.
    pub metric: BudgetMetric,
    /// Target upper bound in the metric's natural unit.
    pub p95_target: u64,
    /// Unit label (`"ms"` or `"MB"`).
    pub unit: &'static str,
}

/// Authoritative reference budgets (6-core CPU, integrated GPU, 16 GB RAM, `NVMe`).
pub const PERFORMANCE_BUDGETS: &[PerformanceBudget] = &[
    PerformanceBudget {
        metric: BudgetMetric::ColdStartFirstPixelMs,
        p95_target: 200,
        unit: "ms",
    },
    PerformanceBudget {
        metric: BudgetMetric::WarmOpenMs,
        p95_target: 80,
        unit: "ms",
    },
    PerformanceBudget {
        metric: BudgetMetric::NextPhotoPrefetchedMs,
        p95_target: 16,
        unit: "ms",
    },
    PerformanceBudget {
        metric: BudgetMetric::GridScroll100kFrameMs,
        p95_target: 16,
        unit: "ms",
    },
    PerformanceBudget {
        metric: BudgetMetric::SliderResponseMs,
        p95_target: 33,
        unit: "ms",
    },
    PerformanceBudget {
        metric: BudgetMetric::BrushLatencyMs,
        p95_target: 16,
        unit: "ms",
    },
    PerformanceBudget {
        metric: BudgetMetric::Export24MpJpegMs,
        p95_target: 1_000,
        unit: "ms",
    },
    PerformanceBudget {
        metric: BudgetMetric::ViewerIdleRamMb,
        p95_target: 120,
        unit: "MB",
    },
    PerformanceBudget {
        metric: BudgetMetric::InstallerWithoutModelsMb,
        p95_target: 60,
        unit: "MB",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_match_architecture_doc() {
        assert_eq!(PERFORMANCE_BUDGETS.len(), 9);
        assert!(PERFORMANCE_BUDGETS.iter().all(|b| b.p95_target > 0));
    }
}
