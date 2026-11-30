//! `Date.now()`, with a test override so time-based code (playtime) can be checked against
//! the Node original step by step.

use std::sync::atomic::{AtomicU64, Ordering};

/// 0 = real time; anything else is the fixed test time in ms (stored as f64 bits).
static TEST_NOW: AtomicU64 = AtomicU64::new(0);

pub fn now_ms() -> f64 {
    match TEST_NOW.load(Ordering::SeqCst) {
        0 => std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_millis() as f64),
        bits => f64::from_bits(bits),
    }
}

/// Whether a test clock is set.
pub fn is_test() -> bool {
    TEST_NOW.load(Ordering::SeqCst) != 0
}

pub fn set_test_now(ms: Option<f64>) {
    TEST_NOW.store(ms.map_or(0, f64::to_bits), Ordering::SeqCst);
}
