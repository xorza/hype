//! How many programs the tests have at work at once.

use std::sync::{Condvar, LazyLock, Mutex};
use std::thread;

/// A program for each processor: each test asks for as many, and all of these at once only wait for one another.
static SLOTS: LazyLock<Slots> = LazyLock::new(|| {
    let count = thread::available_parallelism().map_or(1, usize::from);
    Slots::new(count)
});

struct Slots {
    free: Mutex<usize>,
    given_back: Condvar,
}

/// The right to have one program at work, until it is dropped.
pub(crate) struct Slot {
    of: &'static Slots,
}

impl Slots {
    const fn new(count: usize) -> Self {
        Self {
            free: Mutex::new(count),
            given_back: Condvar::new(),
        }
    }

    fn take(&'static self) -> Slot {
        let free = self.free.lock().unwrap();
        let mut free = self.given_back.wait_while(free, |free| *free == 0).unwrap();
        *free -= 1;
        Slot { of: self }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        *self.of.free.lock().unwrap() += 1;
        self.of.given_back.notify_one();
    }
}

/// Waits for one. Who has one waits for no program that another test starts.
pub(crate) fn take() -> Slot {
    SLOTS.take()
}

#[test]
fn no_more_are_at_work_than_there_are_slots() {
    static TWO: Slots = Slots::new(2);
    static AT_WORK: Mutex<(usize, usize)> = Mutex::new((0, 0));
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let slot = TWO.take();
                {
                    let (now, most) = &mut *AT_WORK.lock().unwrap();
                    *now += 1;
                    *most = (*most).max(*now);
                }
                thread::sleep(std::time::Duration::from_millis(2));
                AT_WORK.lock().unwrap().0 -= 1;
                drop(slot);
            });
        }
    });
    assert_eq!(*AT_WORK.lock().unwrap(), (0, 2));
    assert_eq!(*TWO.free.lock().unwrap(), 2);
}
