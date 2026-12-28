use std::any::Any;
use std::fmt::{Debug, Write};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// What `work` gives for the position of each item and the item, in the order of the items. A
/// thread for each core takes the next item not begun, so a slow one holds up no other, and
/// the longest test is not the sum of its cases. Each has the name of the thread that asks, which is the test's. An item that panics stops no other: once all have run, one panic names each that
/// did, with what it said.
pub fn side_by_side<T: Sync + Debug, R: Send>(
    items: &[T],
    work: impl Fn(usize, &T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let mut results: Vec<(usize, thread::Result<R>)> = thread::scope(|scope| {
        let take_items = || {
            let mut results = Vec::new();
            loop {
                let nth = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(nth) else {
                    return results;
                };
                let result = panic::catch_unwind(AssertUnwindSafe(|| work(nth, item)));
                results.push((nth, result));
            }
        };
        #[expect(
            clippy::needless_collect,
            reason = "every thread is started before the first is waited for"
        )]
        let running: Vec<_> = (0..threads.min(items.len()))
            .map(|_| {
                let mut thread = thread::Builder::new();
                if let Some(name) = thread::current().name() {
                    thread = thread.name(String::from(name));
                }
                thread.spawn_scoped(scope, take_items).unwrap()
            })
            .collect();
        running
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
            .collect()
    });
    results.sort_unstable_by_key(|&(nth, _)| nth);

    let mut given = Vec::with_capacity(items.len());
    let mut told = String::new();
    let mut count = 0;
    for ((nth, result), item) in results.into_iter().zip(items) {
        match result {
            Ok(result) => given.push(result),
            Err(panicked) => {
                count += 1;
                let item: String = format!("{item:?}").chars().take(200).collect();
                writeln!(told, "{nth}: {item}\n{}", message(&*panicked)).unwrap();
            }
        }
    }
    assert!(count == 0, "{count} of {} panicked:\n{told}", items.len());
    given
}

fn message(panicked: &(dyn Any + Send)) -> &str {
    if let Some(text) = panicked.downcast_ref::<String>() {
        text
    } else {
        panicked.downcast_ref::<&str>().unwrap_or(&"no text")
    }
}
