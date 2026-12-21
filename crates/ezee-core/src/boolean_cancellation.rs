//! Shared cooperative-cancellation checkpoints for the bounded Boolean APIs.
//!
//! A checkpoint is deliberately small and side-effect free: callers retain
//! ownership of disposable work and return an error before publishing a
//! result. The optional test hook makes mid-loop cancellation deterministic in
//! unit tests without adding a callback or synchronization requirement to the
//! production API.

use crate::{EzeeError, Result};
use serde::Serialize;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

/// Deterministic upper bound for owned checkpoint work.
///
/// This is a work-unit budget, not a timer and not an allocator/RSS meter.
/// Callers opt into it at a phase boundary and charge one unit before each
/// checkpoint they own.  The bound is useful for proving that a bounded
/// phase cannot execute an unbounded number of cooperative slices while still
/// leaving third-party calls and deallocation outside the responsiveness
/// contract.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CheckpointBudget {
    limit: usize,
    used: usize,
}

// The budget is deliberately opt-in: current public entry points use their
// existing geometry limits and cancellation token, while qualified callers
// can opt into this stricter owned-work cap at a phase boundary.
#[allow(dead_code)]
impl CheckpointBudget {
    pub(crate) fn new(limit: usize) -> Self {
        Self { limit, used: 0 }
    }

    pub(crate) fn used(self) -> usize {
        self.used
    }

    pub(crate) fn remaining(self) -> usize {
        self.limit.saturating_sub(self.used)
    }

    /// Charge one owned work unit and then observe cancellation.
    pub(crate) fn checkpoint(
        &mut self,
        token: Option<&AtomicBool>,
        stage: &'static str,
    ) -> Result<()> {
        if self.used >= self.limit {
            return Err(EzeeError::InvalidArgument(format!(
                "general Boolean checkpoint budget exceeded during {stage}: {}",
                self.limit
            )));
        }
        self.used += 1;
        checkpoint(token, stage)
    }
}

#[inline]
pub(crate) fn checkpoint(token: Option<&AtomicBool>, stage: &'static str) -> Result<()> {
    #[cfg(test)]
    {
        record_test_checkpoint(stage);
        test_hook(token, stage);
    }

    if token.is_some_and(|token| token.load(Ordering::Acquire)) {
        return Err(EzeeError::InvalidArgument(format!(
            "general Boolean cancelled during {stage}"
        )));
    }
    Ok(())
}

pub(crate) fn slice_eq<T: PartialEq>(
    left: &[T],
    right: &[T],
    token: Option<&AtomicBool>,
    stage: &'static str,
) -> Result<bool> {
    checkpoint(token, stage)?;
    if left.len() != right.len() {
        return Ok(false);
    }
    for (left, right) in left.chunks(64).zip(right.chunks(64)) {
        checkpoint(token, stage)?;
        if left != right {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Stream exactly the same JSON bytes as `serde_json::to_vec` into BLAKE3.
/// Long serializer writes are hashed in 4 KiB chunks with token checks.
pub(crate) fn json_digest<T: Serialize + ?Sized>(
    value: &T,
    token: Option<&AtomicBool>,
    stage: &'static str,
) -> Result<String> {
    struct DigestWriter<'a> {
        hasher: blake3::Hasher,
        token: Option<&'a AtomicBool>,
        stage: &'static str,
    }
    impl Write for DigestWriter<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            for chunk in bytes.chunks(4096) {
                checkpoint(self.token, self.stage).map_err(std::io::Error::other)?;
                self.hasher.update(chunk);
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    checkpoint(token, stage)?;
    let mut writer = DigestWriter {
        hasher: blake3::Hasher::new(),
        token,
        stage,
    };
    let serialized = serde_json::to_writer(&mut writer, value);
    // Preserve cancellation as the existing invalid_argument diagnostic;
    // serde wraps writer errors, so inspect the token before the JSON error.
    checkpoint(token, stage)?;
    serialized?;
    Ok(writer.hasher.finalize().to_hex().to_string())
}

#[cfg(test)]
thread_local! {
    static CANCEL_AFTER_CHECKPOINTS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static CANCEL_STAGE: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    static CHECKPOINT_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static CHECKPOINT_STAGE_COUNTS: std::cell::RefCell<std::collections::BTreeMap<&'static str, usize>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// Reset deterministic test-only checkpoint accounting. The counters are
/// thread-local so parallel tests cannot contaminate one another; production
/// builds do not retain this instrumentation or add synchronization to the
/// cancellation path.
#[cfg(test)]
pub(crate) fn reset_test_checkpoint_metrics() {
    CHECKPOINT_COUNT.with(|count| count.set(0));
    CHECKPOINT_STAGE_COUNTS.with(|counts| counts.borrow_mut().clear());
}

#[cfg(test)]
pub(crate) fn test_checkpoint_count() -> usize {
    CHECKPOINT_COUNT.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(crate) fn test_checkpoint_stage_count(stage: &'static str) -> usize {
    CHECKPOINT_STAGE_COUNTS.with(|counts| counts.borrow().get(stage).copied().unwrap_or(0))
}

#[cfg(test)]
fn record_test_checkpoint(stage: &'static str) {
    CHECKPOINT_COUNT.with(|count| count.set(count.get().saturating_add(1)));
    CHECKPOINT_STAGE_COUNTS.with(|counts| {
        let mut counts = counts.borrow_mut();
        let entry = counts.entry(stage).or_insert(0);
        *entry = entry.saturating_add(1);
    });
}

#[cfg(test)]
fn test_hook(token: Option<&AtomicBool>, stage: &'static str) {
    let Some(token) = token else {
        return;
    };
    if CANCEL_STAGE.with(|selected| selected.get().is_some_and(|selected| selected != stage)) {
        return;
    }
    CANCEL_AFTER_CHECKPOINTS.with(|remaining| {
        let Some(count) = remaining.get() else {
            return;
        };
        if count == 0 {
            token.store(true, Ordering::Release);
            remaining.set(None);
        } else {
            remaining.set(Some(count - 1));
        }
    });
}

#[cfg(test)]
pub(crate) fn set_test_cancel_after(checkpoints: Option<usize>) {
    CANCEL_STAGE.with(|stage| stage.set(None));
    CANCEL_AFTER_CHECKPOINTS.with(|remaining| remaining.set(checkpoints));
}

#[cfg(test)]
pub(crate) fn set_test_cancel_in_stage(stage: &'static str, checkpoints: usize) {
    CANCEL_STAGE.with(|selected| selected.set(Some(stage)));
    CANCEL_AFTER_CHECKPOINTS.with(|remaining| remaining.set(Some(checkpoints)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_cancels_after_requested_number_of_checkpoints() {
        let token = AtomicBool::new(false);
        reset_test_checkpoint_metrics();
        set_test_cancel_after(Some(1));
        checkpoint(Some(&token), "first").expect("first checkpoint should pass");
        assert!(!token.load(Ordering::Acquire));
        let error = checkpoint(Some(&token), "second").expect_err("second checkpoint cancels");
        assert!(error.to_string().contains("during second"));
        assert_eq!(test_checkpoint_count(), 2);
        assert_eq!(test_checkpoint_stage_count("first"), 1);
        assert_eq!(test_checkpoint_stage_count("second"), 1);
        set_test_cancel_after(None);
    }

    #[test]
    fn pre_cancel_is_immediate() {
        let token = AtomicBool::new(true);
        reset_test_checkpoint_metrics();
        let error = checkpoint(Some(&token), "entry").expect_err("pre-cancel must fail");
        assert!(error.to_string().contains("during entry"));
        assert_eq!(test_checkpoint_count(), 1);
        assert_eq!(test_checkpoint_stage_count("entry"), 1);
    }

    #[test]
    fn streaming_digest_preserves_json_bytes_and_cancels_within_long_write() {
        let value = ("quoted\" unicode λ\n".repeat(8192), -0.0_f64, vec![1, 2, 3]);
        let expected = blake3::hash(&serde_json::to_vec(&value).unwrap())
            .to_hex()
            .to_string();
        let token = AtomicBool::new(false);
        reset_test_checkpoint_metrics();
        assert_eq!(
            json_digest(&value, Some(&token), "digest").unwrap(),
            expected
        );
        let first_count = test_checkpoint_count();
        assert!(first_count > 2);
        assert_eq!(test_checkpoint_stage_count("digest"), first_count);
        reset_test_checkpoint_metrics();
        assert_eq!(
            json_digest(&value, Some(&token), "digest").unwrap(),
            expected
        );
        assert_eq!(test_checkpoint_count(), first_count);
        set_test_cancel_in_stage("digest", 2);
        let error = json_digest(&value, Some(&token), "digest").unwrap_err();
        assert!(error.to_string().contains("during digest"));
        set_test_cancel_after(None);
    }

    #[test]
    fn checkpoint_metrics_are_deterministic_and_stage_scoped() {
        let token = AtomicBool::new(false);
        reset_test_checkpoint_metrics();
        for _ in 0..3 {
            checkpoint(Some(&token), "budget.source").unwrap();
        }
        for _ in 0..2 {
            checkpoint(Some(&token), "budget.output").unwrap();
        }
        assert_eq!(test_checkpoint_count(), 5);
        assert_eq!(test_checkpoint_stage_count("budget.source"), 3);
        assert_eq!(test_checkpoint_stage_count("budget.output"), 2);
        assert_eq!(test_checkpoint_stage_count("budget.other"), 0);
    }

    #[test]
    fn owned_checkpoint_budget_is_hard_and_deterministic() {
        let token = AtomicBool::new(false);
        reset_test_checkpoint_metrics();
        let mut budget = CheckpointBudget::new(3);
        for stage in ["budget.source", "budget.pairs", "budget.output"] {
            budget
                .checkpoint(Some(&token), stage)
                .expect("the declared work budget should admit three slices");
        }
        assert_eq!(budget.used(), 3);
        assert_eq!(budget.remaining(), 0);
        let error = budget
            .checkpoint(Some(&token), "budget.publish")
            .expect_err("a fourth owned slice must exceed the hard budget");
        assert!(error
            .to_string()
            .contains("checkpoint budget exceeded during budget.publish"));
        assert_eq!(budget.used(), 3);
        assert_eq!(test_checkpoint_count(), 3);
        assert_eq!(test_checkpoint_stage_count("budget.publish"), 0);
    }

    #[test]
    fn owned_checkpoint_budget_preserves_cancellation_and_charges_once() {
        let token = AtomicBool::new(true);
        reset_test_checkpoint_metrics();
        let mut budget = CheckpointBudget::new(1);
        let error = budget
            .checkpoint(Some(&token), "budget.cancel")
            .expect_err("pre-cancellation must still win within the budget");
        assert!(error.to_string().contains("cancelled during budget.cancel"));
        assert_eq!(budget.used(), 1);
        assert_eq!(budget.remaining(), 0);
        assert_eq!(test_checkpoint_count(), 1);
        let error = budget
            .checkpoint(Some(&token), "budget.after_cancel")
            .expect_err("the exhausted budget must reject a second slice");
        assert!(error
            .to_string()
            .contains("checkpoint budget exceeded during budget.after_cancel"));
        assert_eq!(test_checkpoint_count(), 1);
    }
}
