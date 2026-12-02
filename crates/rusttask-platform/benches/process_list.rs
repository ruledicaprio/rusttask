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
//! Without `--bench` (as under `cargo test`) it only does a short smoke run.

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

    fn measure(variant: &mut dyn Variant) -> Sample {
        std::thread::sleep(PAUSE);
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

    pub(super) fn run() {
        let plan = if std::env::args().any(|arg| arg == "--bench") {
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
        println!(
            "| run | variant | samples | processes: median (min-max) | with memory data | min us | p50 us | p99 us | max us | p50 Mcycles |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|");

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
}
