//! One process-list refresh, three ways. Hand-written harness: `cargo bench -p rusttask-platform`.
//!
//! * `nt`: the project's collector. One `NtQuerySystemInformation` call, decode, CPU deltas.
//! * `sysinfo`: one reused `System`, refreshing process CPU and memory only.
//! * `toolhelp`: a ToolHelp32 snapshot, then `GetProcessTimes` and `K32GetProcessMemoryInfo` per
//!   process. Handles are opened once per PID and **reused**; a refused open is not retried while
//!   the PID stays listed. sysinfo handles its processes the same way.
//!
//! Variants are interleaved, and their order rotates each round. Every sample is preceded by a
//! short sleep so that counters move and no variant runs straight after another. The first rounds
//! of each run are discarded.
//!
//! `-- --1hz` selects the second mode, which measures at the real tick rate:
//! `cargo bench -p rusttask-platform --bench process_list -- --1hz`. Each round lasts one second
//! and holds four slots 250 ms apart: the three variants above and `full-tick`, a second
//! `WindowsCollector` doing everything a tick does (processes, cores, memory, network, disks), with
//! the cost of each also reported. The order rotates each round, so the gap between one variant's
//! ticks is 0.75 s three times, then 1.75 s. No timer resolution is changed.
//!
//! Without `--bench` (as under `cargo test`) either mode only does a short smoke run.

#![deny(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    harness::run();
}

#[cfg(windows)]
mod harness {
    use std::collections::HashMap;
    use std::hint::black_box;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::time::{Duration, Instant};

    use rusttask_platform::{SystemCollector, WindowsCollector};
    use sysinfo::{CpuRefreshKind, ProcessRefreshKind, ProcessesToUpdate, System};
    use windows_sys::Win32::Foundation::{FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;

    const PAUSE: Duration = Duration::from_millis(10);

    struct Plan {
        runs: usize,
        samples: usize,
        warmup: usize,
    }

    trait Variant {
        fn name(&self) -> &'static str;
        /// The timed work: bring the process list up to date.
        fn tick(&mut self);
        /// Processes in the list after the last tick.
        fn listed(&self) -> usize;
        /// Of those, how many have memory figures.
        fn with_data(&self) -> usize;
        /// For `full-tick`: what each collector cost in the last tick.
        fn parts(&self) -> Option<&[Cost; PARTS.len()]> {
            None
        }
    }

    #[derive(Clone, Copy, Default)]
    struct Cost {
        wall: Duration,
        cycles: u64,
    }

    fn cost_of(work: impl FnOnce()) -> Cost {
        let cycles = thread_cycles();
        let start = Instant::now();
        work();
        let wall = start.elapsed();
        Cost {
            wall,
            cycles: thread_cycles() - cycles,
        }
    }

    // --- full-tick --------------------------------------------------------------------------

    const PARTS: [&str; 5] = ["processes", "cores", "memory", "network", "disks"];

    struct FullTick {
        collector: WindowsCollector,
        parts: [Cost; PARTS.len()],
    }

    impl Variant for FullTick {
        fn name(&self) -> &'static str {
            "full-tick"
        }

        fn tick(&mut self) {
            let collector = &mut self.collector;
            self.parts = [
                cost_of(|| collector.refresh_processes().expect("process refresh")),
                cost_of(|| collector.refresh_cores().expect("core refresh")),
                cost_of(|| {
                    black_box(collector.memory().expect("memory"));
                }),
                cost_of(|| collector.refresh_network().expect("network refresh")),
                cost_of(|| collector.refresh_disks().expect("disk refresh")),
            ];
            black_box((
                collector.processes(),
                collector.cores(),
                collector.interfaces(),
                collector.disks(),
            ));
        }

        fn listed(&self) -> usize {
            self.collector.processes().len()
        }

        fn with_data(&self) -> usize {
            self.collector
                .processes()
                .iter()
                .filter(|row| row.working_set > 0)
                .count()
        }

        fn parts(&self) -> Option<&[Cost; PARTS.len()]> {
            Some(&self.parts)
        }
    }

    // --- nt ---------------------------------------------------------------------------------

    struct Nt(WindowsCollector);

    impl Variant for Nt {
        fn name(&self) -> &'static str {
            "nt"
        }

        fn tick(&mut self) {
            self.0.refresh_processes().expect("process refresh");
            black_box(self.0.processes());
        }

        fn listed(&self) -> usize {
            self.0.processes().len()
        }

        fn with_data(&self) -> usize {
            self.0
                .processes()
                .iter()
                .filter(|row| row.working_set > 0)
                .count()
        }
    }

    // --- sysinfo ----------------------------------------------------------------------------

    struct Sysinfo(System);

    impl Sysinfo {
        fn new() -> Self {
            let mut system = System::new().expect("sysinfo System");
            // Once, at setup: without a CPU list sysinfo reports every process at 0 % CPU.
            system.refresh_cpu_list(CpuRefreshKind::nothing());
            Self(system)
        }
    }

    impl Variant for Sysinfo {
        fn name(&self) -> &'static str {
            "sysinfo"
        }

        fn tick(&mut self) {
            let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
            self.0
                .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
            black_box(self.0.processes());
        }

        fn listed(&self) -> usize {
            self.0.processes().len()
        }

        fn with_data(&self) -> usize {
            self.0
                .processes()
                .values()
                .filter(|process| process.memory() > 0)
                .count()
        }
    }

    // --- toolhelp ---------------------------------------------------------------------------

    #[allow(dead_code)] // Stored so the variant does the same bookkeeping as the others.
    struct Tracked {
        handle: Option<OwnedHandle>,
        name: Vec<u16>,
        cpu_time: u64,
        cpu_delta: u64,
        working_set: u64,
        private_bytes: u64,
        seen: u64,
    }

    #[derive(Default)]
    struct ToolHelp {
        processes: HashMap<u32, Tracked>,
        tick: u64,
    }

    impl Variant for ToolHelp {
        fn name(&self) -> &'static str {
            "toolhelp"
        }

        fn tick(&mut self) {
            self.tick += 1;
            // SAFETY: no pointers are involved; the result is checked below.
            let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
            assert!(raw != INVALID_HANDLE_VALUE, "CreateToolhelp32Snapshot");
            // SAFETY: a fresh, valid handle that nothing else owns.
            let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };

            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            // SAFETY: the snapshot is open and `entry` has `dwSize` set.
            let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) } != 0;
            while more {
                let pid = entry.th32ProcessID;
                let tracked = self.processes.entry(pid).or_insert_with(|| {
                    let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                    Tracked {
                        handle: open(pid),
                        name: entry.szExeFile[..len].to_vec(),
                        cpu_time: 0,
                        cpu_delta: 0,
                        working_set: 0,
                        private_bytes: 0,
                        seen: 0,
                    }
                });
                if let Some(handle) = &tracked.handle {
                    if let Some(cpu_time) = cpu_time(handle) {
                        tracked.cpu_delta = if tracked.seen == 0 {
                            0
                        } else {
                            cpu_time.saturating_sub(tracked.cpu_time)
                        };
                        tracked.cpu_time = cpu_time;
                    }
                    if let Some((working_set, private_bytes)) = memory(handle) {
                        tracked.working_set = working_set;
                        tracked.private_bytes = private_bytes;
                    }
                }
                tracked.seen = self.tick;
                // SAFETY: as for `Process32FirstW`.
                more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) } != 0;
            }
            // An open handle stops its PID from being reused, so dropping the vanished is enough.
            let tick = self.tick;
            self.processes.retain(|_, tracked| tracked.seen == tick);
            black_box(&self.processes);
        }

        fn listed(&self) -> usize {
            self.processes.len()
        }

        fn with_data(&self) -> usize {
            self.processes
                .values()
                .filter(|tracked| tracked.working_set > 0)
                .count()
        }
    }

    fn open(pid: u32) -> Option<OwnedHandle> {
        if pid == 0 {
            return None;
        }
        // SAFETY: no pointers are involved; a null result is handled.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        // SAFETY: when non-null the handle is fresh, valid and unowned.
        (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    fn cpu_time(process: &OwnedHandle) -> Option<u64> {
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        // SAFETY: the handle is open and all four out-pointers are distinct, valid `FILETIME`s.
        let ok = unsafe { GetProcessTimes(process.as_raw_handle(), created, exited, kernel, user) };
        let ticks = |t: &FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        (ok != 0).then(|| ticks(&times[2]) + ticks(&times[3]))
    }

    /// Working set and private bytes.
    fn memory(process: &OwnedHandle) -> Option<(u64, u64)> {
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        // SAFETY: `counters` is valid for writes of `size` bytes; the EX structure starts with the
        // plain one and `size` tells the call which was passed.
        let ok = unsafe {
            K32GetProcessMemoryInfo(
                process.as_raw_handle(),
                (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                size,
            )
        };
        (ok != 0).then_some((counters.WorkingSetSize as u64, counters.PrivateUsage as u64))
    }

    // --- measurement ------------------------------------------------------------------------

    struct Sample {
        wall: Duration,
        cycles: u64,
        listed: usize,
    }

    fn thread_cycles() -> u64 {
        let mut cycles = 0;
        // SAFETY: the pseudo-handle of the current thread is always valid and `cycles` is a valid
        // out-pointer.
        let ok = unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) };
        assert!(ok != 0, "QueryThreadCycleTime");
        cycles
    }

    /// Times one tick. The caller decides how long to wait first.
    fn measure(variant: &mut dyn Variant) -> Sample {
        let cycles = thread_cycles();
        let start = Instant::now();
        variant.tick();
        let wall = start.elapsed();
        let cycles = thread_cycles() - cycles;
        Sample {
            wall,
            cycles,
            listed: variant.listed(),
        }
    }

    /// Nearest-rank percentile of a sorted, non-empty slice.
    fn percentile<T: Copy>(sorted: &[T], percent: usize) -> T {
        sorted[(sorted.len() * percent).div_ceil(100).max(1) - 1]
    }

    fn report(run: usize, variant: &dyn Variant, samples: &[Sample]) {
        let mut wall: Vec<Duration> = samples.iter().map(|s| s.wall).collect();
        let mut cycles: Vec<u64> = samples.iter().map(|s| s.cycles).collect();
        let mut listed: Vec<usize> = samples.iter().map(|s| s.listed).collect();
        wall.sort_unstable();
        cycles.sort_unstable();
        listed.sort_unstable();
        let micros = |d: Duration| d.as_secs_f64() * 1e6;
        println!(
            "| {run} | {} | {} | {} ({}-{}) | {} | {:.0} | {:.0} | {:.0} | {:.0} | {:.2} |",
            variant.name(),
            samples.len(),
            percentile(&listed, 50),
            listed[0],
            listed[listed.len() - 1],
            variant.with_data(),
            micros(wall[0]),
            micros(percentile(&wall, 50)),
            micros(percentile(&wall, 99)),
            micros(wall[wall.len() - 1]),
            percentile(&cycles, 50) as f64 / 1e6,
        );
    }

    fn table_header() {
        println!(
            "| run | variant | samples | processes: median (min-max) | with memory data | min us | p50 us | p99 us | max us | p50 Mcycles |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|");
    }

    pub(super) fn run() {
        let full = std::env::args().any(|arg| arg == "--bench");
        if std::env::args().any(|arg| arg == "--1hz") {
            one_hertz(full);
        } else {
            back_to_back(full);
        }
    }

    fn back_to_back(full: bool) {
        let plan = if full {
            Plan {
                runs: 3,
                samples: 2000,
                warmup: 200,
            }
        } else {
            Plan {
                runs: 1,
                samples: 3,
                warmup: 1,
            }
        };

        println!(
            "samples per variant per run: {}, warm-up rounds discarded: {}, pause: {} ms\n",
            plan.samples,
            plan.warmup,
            PAUSE.as_millis()
        );
        table_header();

        for run in 1..=plan.runs {
            // Fresh state for each run, so a run never depends on the one before it.
            let mut variants: [Box<dyn Variant>; 3] = [
                Box::new(Nt(WindowsCollector::new())),
                Box::new(Sysinfo::new()),
                Box::new(ToolHelp::default()),
            ];
            let mut samples: [Vec<Sample>; 3] =
                std::array::from_fn(|_| Vec::with_capacity(plan.samples));

            for round in 0..plan.warmup + plan.samples {
                for step in 0..variants.len() {
                    let index = (round + step) % variants.len();
                    std::thread::sleep(PAUSE);
                    let sample = measure(variants[index].as_mut());
                    if round >= plan.warmup {
                        samples[index].push(sample);
                    }
                }
            }
            for (variant, samples) in variants.iter().zip(&samples) {
                report(run, variant.as_ref(), samples);
            }
        }
    }

    // --- 1 Hz mode --------------------------------------------------------------------------

    const SLOT: Duration = Duration::from_millis(250);

    /// Rate of `QueryThreadCycleTime`, from the least disturbed of many short busy spins.
    fn cycles_per_second() -> f64 {
        (0..50)
            .map(|_| {
                let start = Instant::now();
                let cycles = thread_cycles();
                while start.elapsed() < Duration::from_millis(10) {
                    std::hint::spin_loop();
                }
                let cycles = thread_cycles() - cycles;
                cycles as f64 / start.elapsed().as_secs_f64()
            })
            .fold(0.0, f64::max)
    }

    fn report_part(name: &str, costs: &[Cost]) {
        let mut wall: Vec<Duration> = costs.iter().map(|c| c.wall).collect();
        let mut cycles: Vec<u64> = costs.iter().map(|c| c.cycles).collect();
        wall.sort_unstable();
        cycles.sort_unstable();
        let micros = |d: Duration| d.as_secs_f64() * 1e6;
        println!(
            "| {name} | {} | {:.0} | {:.0} | {:.0} | {:.0} | {:.3} |",
            costs.len(),
            micros(wall[0]),
            micros(percentile(&wall, 50)),
            micros(percentile(&wall, 99)),
            micros(wall[wall.len() - 1]),
            percentile(&cycles, 50) as f64 / 1e6,
        );
    }

    fn one_hertz(full: bool) {
        let (warmup, rounds) = if full { (30, 600) } else { (1, 3) };
        let rate = cycles_per_second();

        let mut variants: [Box<dyn Variant>; 4] = [
            Box::new(Nt(WindowsCollector::new())),
            Box::new(Sysinfo::new()),
            Box::new(ToolHelp::default()),
            Box::new(FullTick {
                collector: WindowsCollector::new(),
                parts: Default::default(),
            }),
        ];
        let mut samples: [Vec<Sample>; 4] = std::array::from_fn(|_| Vec::with_capacity(rounds));
        let mut split: [Vec<Cost>; PARTS.len()] =
            std::array::from_fn(|_| Vec::with_capacity(rounds));
        let mut late_slots = 0;

        // Absolute deadlines, so a slow tick does not shift the schedule.
        let origin = Instant::now() + SLOT;
        for round in 0..warmup + rounds {
            for slot in 0..variants.len() {
                let due = origin + SLOT * (round * variants.len() + slot) as u32;
                match due.checked_duration_since(Instant::now()) {
                    Some(wait) => std::thread::sleep(wait),
                    None => late_slots += usize::from(round >= warmup),
                }
                let index = (round + slot) % variants.len();
                let sample = measure(variants[index].as_mut());
                if round >= warmup {
                    samples[index].push(sample);
                    if let Some(parts) = variants[index].parts() {
                        for (all, part) in split.iter_mut().zip(parts) {
                            all.push(*part);
                        }
                    }
                }
            }
        }

        println!(
            "mode: 1 Hz, measured rounds: {rounds}, warm-up rounds discarded: {warmup}, slot: {} ms, late slots: {late_slots}\n",
            SLOT.as_millis()
        );
        table_header();
        for (variant, samples) in variants.iter().zip(&samples) {
            report(1, variant.as_ref(), samples);
        }

        println!(
            "\n| full-tick collector | samples | min us | p50 us | p99 us | max us | p50 Mcycles |"
        );
        println!("|---|---|---|---|---|---|---|");
        for (name, costs) in PARTS.iter().zip(&split) {
            report_part(name, costs);
        }

        let mut cycles: Vec<u64> = samples[3].iter().map(|s| s.cycles).collect();
        cycles.sort_unstable();
        let median = percentile(&cycles, 50) as f64;
        let mean = cycles.iter().sum::<u64>() as f64 / cycles.len() as f64;
        // One tick per second, so cycles per tick over cycles per second is the share of one core.
        println!("\ncycle rate: {:.3} GHz", rate / 1e9);
        println!(
            "full-tick CPU time per tick: p50 {:.0} us = {:.3} % of one core at 1 Hz; mean {:.0} us = {:.3} %",
            median / rate * 1e6,
            median / rate * 100.0,
            mean / rate * 1e6,
            mean / rate * 100.0,
        );
    }
}
