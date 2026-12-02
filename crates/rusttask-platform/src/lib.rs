//! Platform layer for rusttask: the [`SystemCollector`] trait and its Windows implementation.
//!
//! All FFI in the project lives in this crate.
//!
//! Counters are integers all the way through. Rows carry totals and the change since the previous
//! refresh; [`percent`] converts at the edge.

#![deny(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use crate::windows::{CollectError, WindowsCollector, window};

/// One process as of the latest refresh. CPU times are in 100 ns units.
///
/// Deliberately not `Clone`: the name lives in the collector's buffer, so a row is only meaningful
/// until the next refresh, and the borrow checker enforces that.
#[derive(Debug)]
pub struct ProcessRow {
    pub pid: u32,
    /// Creation time. With `pid` it identifies a process even when the PID is reused.
    pub start_time: u64,
    /// Kernel plus user time since the process started.
    pub cpu_time: u64,
    /// Kernel plus user time since the previous refresh; 0 for a process not seen before.
    pub cpu_delta: u64,
    pub working_set: u64,
    pub private_working_set: u64,
    pub private_bytes: u64,
    pub handles: u32,
    pub threads: u32,
    pub(crate) name: NameSpan,
}

impl ProcessRow {
    /// Identity of the process across refreshes.
    pub fn key(&self) -> (u32, u64) {
        (self.pid, self.start_time)
    }
}

/// Position of a process name inside the collector's buffer, in code units.
#[derive(Debug)]
pub(crate) struct NameSpan {
    pub(crate) offset: u32,
    pub(crate) len: u16,
}

/// A process name as the platform stores it. Converted to text only when drawn.
pub trait ProcessName: Ord {
    /// Appends the name to `out`.
    fn write_to(&self, out: &mut String);
}

impl ProcessName for [u16] {
    fn write_to(&self, out: &mut String) {
        out.extend(
            char::decode_utf16(self.iter().copied())
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER)),
        );
    }
}

/// Time one logical processor spent between the two latest refreshes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoreRow {
    pub busy: u64,
    pub total: u64,
}

/// Physical memory and commit charge, in bytes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory {
    pub total_physical: u64,
    pub available_physical: u64,
    pub committed: u64,
    pub commit_limit: u64,
    pub cached: u64,
}

/// One hardware network interface. Counters are in bytes.
#[derive(Debug)]
pub struct InterfaceRow {
    pub id: u64,
    pub up: bool,
    pub received: u64,
    pub sent: u64,
    pub received_delta: u64,
    pub sent_delta: u64,
}

/// One physical drive. Byte counters, plus busy and elapsed time since the previous refresh.
#[derive(Debug)]
pub struct DiskRow {
    pub id: u32,
    pub read: u64,
    pub written: u64,
    pub read_delta: u64,
    pub written_delta: u64,
    pub busy_delta: u64,
    pub total_delta: u64,
}

/// `part` as a percentage of `whole`; 0 when `whole` is 0.
pub fn percent(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 * 100.0 / whole as f64) as f32
    }
}

/// System counters, refreshed one group at a time so a caller samples only what it shows.
pub trait SystemCollector {
    type Name: ?Sized + ProcessName;
    type Error: std::error::Error;

    fn refresh_processes(&mut self) -> Result<(), Self::Error>;
    /// Rows from the latest refresh, ordered by [`ProcessRow::key`].
    fn processes(&self) -> &[ProcessRow];
    fn process_name(&self, row: &ProcessRow) -> &Self::Name;

    fn refresh_cores(&mut self) -> Result<(), Self::Error>;
    fn cores(&self) -> &[CoreRow];

    fn memory(&self) -> Result<Memory, Self::Error>;

    fn refresh_network(&mut self) -> Result<(), Self::Error>;
    fn interfaces(&self) -> &[InterfaceRow];

    fn refresh_disks(&mut self) -> Result<(), Self::Error>;
    fn disks(&self) -> &[DiskRow];
}
