//! Runs a target so that only a panic that gets out of our code counts as a crash.
use std::panic::{catch_unwind, set_hook, AssertUnwindSafe};
use std::sync::Once;

/// libFuzzer's hook aborts on any panic, even one the code catches on purpose (the readers guard
/// against a panic in the geometry library). Replace it with one that only prints, and abort on a
/// panic that gets out of `target`.
pub fn run(target: impl FnOnce()) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| set_hook(Box::new(|info| eprintln!("panic: {info}"))));
    if catch_unwind(AssertUnwindSafe(target)).is_err() {
        std::process::abort();
    }
}
