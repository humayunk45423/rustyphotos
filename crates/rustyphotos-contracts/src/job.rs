//! Cancellation and progress reporting contracts for background jobs.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Cloneable cooperative cancellation flag required on every long-running job.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    /// Creates a new active cancellation token.
    pub fn new() -> Self {
        Self::default()
    }

    /// Signals cancellation to all clones of this token.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Returns `true` if cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

/// Progress snapshot emitted from worker threads to the UI thread.
#[derive(Debug, Clone, PartialEq)]
pub struct JobProgress {
    /// Completed work units.
    pub completed: u64,
    /// Total work units when known.
    pub total: Option<u64>,
    /// Short human-readable stage description.
    pub stage: String,
}

impl JobProgress {
    /// Returns progress fraction in `0.0..=1.0`, if `total` is known and non-zero.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.filter(|&t| t > 0)?;
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let ratio = (self.completed.min(total) as f64 / total as f64) as f32;
        Some(ratio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_token_propagates_to_clones() {
        let a = CancelToken::new();
        let b = a.clone();
        assert!(!b.is_cancelled());
        a.cancel();
        assert!(b.is_cancelled());
    }

    #[test]
    fn progress_fraction_clamps_to_unit_interval() {
        let p = JobProgress {
            completed: 15,
            total: Some(10),
            stage: "indexing".to_owned(),
        };
        assert_eq!(p.fraction(), Some(1.0));
    }
}
