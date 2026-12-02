//! The collector against the live system, checked against documented APIs where one exists.
//! Run non-elevated with `cargo test -p rusttask-platform -- --nocapture`.

#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::time::{Duration, Instant};

use rusttask_platform::{ProcessName, ProcessRow, SystemCollector, WindowsCollector, percent};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

fn own(collector: &WindowsCollector) -> &ProcessRow {
    collector
        .processes()
        .iter()
        .find(|row| row.pid == std::process::id())
        .expect("own process is listed")
}

fn creation_time() -> u64 {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the current-process pseudo-handle is always valid and the four out-pointers are
    // distinct, valid `FILETIME`s.
    let ok = unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) };
    assert!(ok != 0);
    u64::from(times[0].dwHighDateTime) << 32 | u64::from(times[0].dwLowDateTime)
}

fn private_usage() -> u64 {
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: `counters` is valid for writes of `size` bytes and the pseudo-handle is valid.
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
    };
    assert!(ok != 0);
    counters.PrivateUsage as u64
}

#[test]
fn own_process_matches_documented_apis() {
    let mut collector = WindowsCollector::new();
    collector.refresh_processes().unwrap();
    let row = own(&collector);

    let mut name = String::new();
    collector.process_name(row).write_to(&mut name);
    let exe = std::env::current_exe().unwrap();
    assert_eq!(name, exe.file_name().unwrap().to_str().unwrap());

    assert_eq!(row.start_time, creation_time());
    assert!(row.private_bytes.abs_diff(private_usage()) < 8 << 20);
    assert!(row.private_working_set > 0 && row.private_working_set <= row.working_set);
    assert!(row.threads >= 1 && row.handles >= 1);
    assert_eq!(row.cpu_delta, 0, "first refresh has no deltas");
}

#[test]
fn cpu_delta_follows_work_done() {
    let mut collector = WindowsCollector::new();
    collector.refresh_processes().unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(300) {
        std::hint::black_box(start);
    }
    collector.refresh_processes().unwrap();

    // 100 ns units: this thread alone spun for 300 ms, less whatever it was preempted.
    let delta = own(&collector).cpu_delta;
    assert!(delta > 500_000, "delta {delta}");
}

#[test]
fn rows_are_ordered_and_unique() {
    let mut collector = WindowsCollector::new();
    collector.refresh_processes().unwrap();
    assert!(collector.processes().len() > 10);
    assert!(
        collector
            .processes()
            .windows(2)
            .all(|pair| pair[0].key() < pair[1].key())
    );
}

#[test]
fn cores_memory_network_and_disks_without_elevation() {
    let mut collector = WindowsCollector::new();
    collector.refresh_cores().unwrap();
    collector.refresh_network().unwrap();
    collector.refresh_disks().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    collector.refresh_cores().unwrap();
    collector.refresh_network().unwrap();
    collector.refresh_disks().unwrap();

    let cores = collector.cores();
    assert_eq!(
        cores.len(),
        std::thread::available_parallelism().unwrap().get()
    );
    for core in cores {
        assert!(core.total > 0 && core.busy <= core.total, "{core:?}");
        println!("core busy {:.1} %", percent(core.busy, core.total));
    }

    let memory = collector.memory().unwrap();
    assert!(memory.available_physical > 0);
    assert!(memory.available_physical <= memory.total_physical);
    assert!(memory.committed > 0 && memory.committed <= memory.commit_limit);
    println!("{memory:?}");

    assert!(!collector.interfaces().is_empty(), "no hardware interface");
    for interface in collector.interfaces() {
        println!(
            "interface up={} rx={} tx={}",
            interface.up, interface.received, interface.sent
        );
    }

    assert!(!collector.disks().is_empty(), "no physical drive answered");
    for disk in collector.disks() {
        assert!(disk.total_delta > 0 && disk.busy_delta <= disk.total_delta);
        println!(
            "disk {} read={} written={} busy {:.1} % over {} x100ns",
            disk.id,
            disk.read,
            disk.written,
            percent(disk.busy_delta, disk.total_delta),
            disk.total_delta
        );
    }
}
