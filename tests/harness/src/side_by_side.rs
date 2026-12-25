use std::sync::atomic::{AtomicUsize, Ordering};
use std::{panic, thread};

/// What `work` gives for the position of each item and the item, in the order of the items. A
/// thread for each core takes the next item not begun, so a slow one holds up no other, and
/// the longest test is not the sum of its cases. An item that panics is the test's own panic.
pub fn side_by_side<T: Sync, R: Send>(items: &[T], work: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let mut results: Vec<(usize, R)> = thread::scope(|scope| {
        let take_items = || {
            let mut results = Vec::new();
            loop {
                let nth = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(nth) else {
                    return results;
                };
                results.push((nth, work(nth, item)));
            }
        };
        #[expect(
            clippy::needless_collect,
            reason = "every thread is started before the first is waited for"
        )]
        let running: Vec<_> = (0..threads.min(items.len()))
            .map(|_| scope.spawn(take_items))
            .collect();
        running
            .into_iter()
            .flat_map(|thread| {
                let ended = thread.join();
                ended.unwrap_or_else(|panicked| panic::resume_unwind(panicked))
            })
            .collect()
    });
    results.sort_unstable_by_key(|&(nth, _)| nth);
    results.into_iter().map(|(_, result)| result).collect()
}
