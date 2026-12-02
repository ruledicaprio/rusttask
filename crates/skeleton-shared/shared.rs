//! Everything the two skeletons must do identically: sampling, row padding, sorting, text and the
//! frame report. Both include this file with `#[path]`; it is shared source, not a third crate.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rusttask_platform::window::WindowState;
use rusttask_platform::{ProcessName, SystemCollector, WindowsCollector, percent};

/// The table always has this many rows: real processes are repeated if there are fewer.
pub const ROWS: usize = 300;
/// Points in each sparkline: one minute.
pub const SAMPLES: usize = 60;
pub const TICK: Duration = Duration::from_secs(1);

pub const COLUMNS: [&str; 4] = ["Name", "PID", "CPU %", "Memory"];
const NAME: usize = 0;
const PID: usize = 1;
pub const CPU: usize = 2;
const MEMORY: usize = 3;

/// Percentages, 0 to 100, oldest first.
pub struct History {
    values: [f32; SAMPLES],
    next: usize,
}

impl History {
    fn new() -> Self {
        Self {
            values: [0.0; SAMPLES],
            next: 0,
        }
    }

    fn push(&mut self, value: f32) {
        self.values[self.next] = value;
        self.next = (self.next + 1) % SAMPLES;
    }

    pub fn iter(&self) -> impl Iterator<Item = f32> + '_ {
        (0..SAMPLES).map(|i| self.values[(self.next + i) % SAMPLES])
    }
}

pub struct Model {
    collector: WindowsCollector,
    previous_tick: Option<Instant>,
    /// Indexed like the collector's rows.
    cpu_percent: Vec<f32>,
    /// Indices into the padded list, in display order.
    order: Vec<u32>,
    pub sort_column: usize,
    pub descending: bool,
    pub cpu: History,
    pub ram: History,
    cpu_now: f32,
    ram_now: f32,
    pub ticks: Arc<AtomicU64>,
}

impl Model {
    pub fn new() -> Self {
        Self {
            collector: WindowsCollector::new(),
            previous_tick: None,
            cpu_percent: Vec::with_capacity(512),
            order: Vec::with_capacity(512),
            sort_column: CPU,
            descending: true,
            cpu: History::new(),
            ram: History::new(),
            cpu_now: 0.0,
            ram_now: 0.0,
            ticks: Arc::default(),
        }
    }

    /// Takes one sample. CPU % of a process is its CPU-time delta over elapsed time times cores.
    pub fn tick(&mut self) {
        self.collector.refresh_processes().expect("processes");
        self.collector.refresh_cores().expect("cores");
        let memory = self.collector.memory().expect("memory");

        let now = Instant::now();
        let elapsed = self
            .previous_tick
            .replace(now)
            .map_or(Duration::ZERO, |previous| now - previous);
        // In the 100 ns units of `cpu_delta`.
        let available = (elapsed.as_nanos() / 100) as u64 * self.collector.cores().len() as u64;
        self.cpu_percent.clear();
        self.cpu_percent.extend(
            self.collector
                .processes()
                .iter()
                .map(|row| percent(row.cpu_delta, available)),
        );

        let (busy, total) = self
            .collector
            .cores()
            .iter()
            .fold((0, 0), |(busy, total), core| {
                (busy + core.busy, total + core.total)
            });
        self.cpu_now = percent(busy, total);
        self.ram_now = percent(
            memory.total_physical - memory.available_physical,
            memory.total_physical,
        );
        self.cpu.push(self.cpu_now);
        self.ram.push(self.ram_now);
        self.sort();
        self.ticks.fetch_add(1, Ordering::Relaxed);
    }

    pub fn set_sort(&mut self, column: usize, descending: bool) {
        (self.sort_column, self.descending) = (column, descending);
        self.sort();
    }

    /// Orders the padded list. Position `i` of that list is process `i % count`; `i` also breaks
    /// ties, so the order is the same on every run.
    fn sort(&mut self) {
        let rows = self.collector.processes();
        let count = rows.len();
        self.order.clear();
        if count == 0 {
            return;
        }
        self.order.extend(0..count.max(ROWS) as u32);
        let (collector, cpu) = (&self.collector, &self.cpu_percent);
        let (column, descending) = (self.sort_column, self.descending);
        self.order.sort_unstable_by(|&a, &b| {
            let (x, y) = (a as usize % count, b as usize % count);
            let order = match column {
                NAME => collector
                    .process_name(&rows[x])
                    .cmp(collector.process_name(&rows[y])),
                PID => rows[x].pid.cmp(&rows[y].pid),
                CPU => cpu[x].total_cmp(&cpu[y]),
                _ => rows[x]
                    .private_working_set
                    .cmp(&rows[y].private_working_set),
            };
            let order = if descending { order.reverse() } else { order };
            order.then(a.cmp(&b))
        });
        self.order.truncate(ROWS);
    }

    pub fn row_count(&self) -> usize {
        self.order.len()
    }

    /// Appends the text of one table cell. `row` must be below [`Model::row_count`].
    pub fn cell(&self, row: usize, column: usize, out: &mut String) {
        use std::fmt::Write;

        let rows = self.collector.processes();
        let index = self.order[row] as usize % rows.len();
        let process = &rows[index];
        let written = match column {
            NAME if process.pid == 0 => out.write_str("System Idle Process"),
            NAME => {
                self.collector.process_name(process).write_to(out);
                Ok(())
            }
            PID => write!(out, "{}", process.pid),
            CPU => write!(out, "{:.1}", self.cpu_percent[index]),
            MEMORY => write!(
                out,
                "{:.1} MB",
                process.private_working_set as f64 / 1_048_576.0
            ),
            _ => Ok(()),
        };
        written.expect("writing to a String cannot fail");
    }

    pub fn cpu_label(&self) -> String {
        format!("CPU {:.0} %", self.cpu_now)
    }

    pub fn ram_label(&self) -> String {
        format!("RAM {:.0} %", self.ram_now)
    }
}

/// The Win32 window handle behind a toolkit's window, once it exists.
pub fn hwnd(window: &impl HasWindowHandle) -> Option<isize> {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// With `--frames`, prints cumulative counts every ten seconds. Without it there is no extra
/// thread, so measurement runs are not disturbed.
pub fn report_frames(
    window: Arc<WindowState>,
    ticks: Arc<AtomicU64>,
    toolkit_frames: Option<Arc<AtomicU64>>,
) {
    if !std::env::args().any(|argument| argument == "--frames") {
        return;
    }
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut due = Duration::ZERO;
        loop {
            due += Duration::from_secs(10);
            std::thread::sleep(due.saturating_sub(start.elapsed()));
            let frames = toolkit_frames
                .as_ref()
                .map_or_else(|| "-".to_owned(), |n| n.load(Ordering::Relaxed).to_string());
            let mut out = std::io::stdout().lock();
            // Nobody may be reading; a failed write is not an error here.
            let _ = writeln!(
                out,
                "t={} paints={} toolkit_frames={frames} ticks={} minimized={}",
                due.as_secs(),
                window.paints(),
                ticks.load(Ordering::Relaxed),
                window.is_minimized(),
            );
            let _ = out.flush();
        }
    });
}
