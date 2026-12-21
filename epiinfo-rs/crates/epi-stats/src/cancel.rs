//! Cooperative cancellation for statistics run by an Analysis session.

use std::cell::RefCell;
use std::sync::{
	atomic::{AtomicBool, Ordering},
	Arc,
};

thread_local! {
	static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Use this run's flag on the worker thread, restoring any enclosing scope on exit.
pub fn with_stop<T>(flag: Arc<AtomicBool>, run: impl FnOnce() -> T) -> T {
	struct Restore(Option<Arc<AtomicBool>>);

	impl Drop for Restore {
		fn drop(&mut self) {
			STOP.replace(self.0.take());
		}
	}

	let _restore = Restore(STOP.replace(Some(flag)));
	run()
}

pub fn requested() -> bool {
	STOP.with_borrow(|flag| flag.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)))
}

/// Check once per 1,024 units of work in tight loops.
#[inline]
pub fn checkpoint(iteration: usize) -> bool {
	iteration & 1023 == 0 && requested()
}
