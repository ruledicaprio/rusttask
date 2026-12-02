//! After warm-up, a tick must not allocate on the Rust heap.
//!
//! This cannot see allocations Windows makes itself; `GetIfTable2` allocates its table on every
//! call.

#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use rusttask_platform::{SystemCollector, WindowsCollector};

thread_local! {
    /// Per thread, so the test runner's own threads do not count.
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

fn count() {
    ALLOCATIONS.with(|n| n.set(n.get() + 1));
}

// SAFETY: every method forwards to `System` unchanged. The counter is a const-initialised thread
// local without a destructor, so touching it never allocates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller upholds `alloc`'s contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller upholds `dealloc`'s contract.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        // SAFETY: the caller upholds `realloc`'s contract.
        unsafe { System.realloc(pointer, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn ticks_do_not_allocate_once_warm() {
    let mut collector = WindowsCollector::new();
    let mut tick = || {
        collector.refresh_processes().unwrap();
        collector.refresh_cores().unwrap();
        collector.memory().unwrap();
        collector.refresh_network().unwrap();
        collector.refresh_disks().unwrap();
    };
    for _ in 0..5 {
        tick();
    }

    let before = ALLOCATIONS.get();
    for _ in 0..50 {
        tick();
    }
    assert_eq!(ALLOCATIONS.get() - before, 0);
}
