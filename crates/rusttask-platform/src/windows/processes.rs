//! Process list: one `NtQuerySystemInformation(SystemProcessInformation)` call per refresh into a
//! reused buffer. No process handle is ever opened.

use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use windows_sys::Win32::Foundation::STATUS_INFO_LENGTH_MISMATCH;

use super::{CollectError, layout};
use crate::{NameSpan, ProcessRow};

/// Starting buffer size. It grows to what the kernel asks for and is never shrunk.
const INITIAL_BYTES: usize = 256 * 1024;
const INITIAL_ROWS: usize = 512;

pub(super) struct Processes {
    /// `u64` storage gives the 8-byte alignment the entries need.
    buffer: Vec<u64>,
    rows: Vec<ProcessRow>,
    previous: Vec<ProcessRow>,
}

impl Processes {
    pub(super) fn new() -> Self {
        Self {
            buffer: vec![0; INITIAL_BYTES / 8],
            rows: Vec::with_capacity(INITIAL_ROWS),
            previous: Vec::with_capacity(INITIAL_ROWS),
        }
    }

    pub(super) fn rows(&self) -> &[ProcessRow] {
        &self.rows
    }

    pub(super) fn name(&self, row: &ProcessRow) -> &[u16] {
        let start = row.name.offset as usize;
        units(&self.buffer)
            .get(start..start + usize::from(row.name.len))
            .unwrap_or_default()
    }

    pub(super) fn refresh(&mut self) -> Result<(), CollectError> {
        let len = match self.query() {
            Ok(len) => len,
            Err(error) => {
                // The names of the old rows may have been overwritten.
                self.rows.clear();
                return Err(error);
            }
        };

        std::mem::swap(&mut self.rows, &mut self.previous);
        self.rows.clear();
        for entry in layout::walk(&bytes(&self.buffer)[..len]) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(what) => {
                    self.rows.clear();
                    return Err(CollectError::Malformed(what));
                }
            };
            let header = entry.header;
            self.rows.push(ProcessRow {
                pid: header.unique_process_id as u32,
                start_time: header.create_time,
                cpu_time: header.kernel_time.wrapping_add(header.user_time),
                cpu_delta: 0,
                working_set: header.working_set_size as u64,
                private_working_set: header.working_set_private_size,
                private_bytes: header.private_page_count as u64,
                handles: header.handle_count,
                threads: header.number_of_threads,
                name: NameSpan {
                    offset: entry.name_offset as u32,
                    len: entry.name.len() as u16,
                },
            });
        }
        // In place, no allocation. The order lets the next refresh match rows in one pass.
        self.rows.sort_unstable_by_key(ProcessRow::key);
        apply_cpu_deltas(&mut self.rows, &self.previous);
        Ok(())
    }

    /// Fills the buffer and returns the number of bytes written.
    fn query(&mut self) -> Result<usize, CollectError> {
        const CALL: &str = "NtQuerySystemInformation(SystemProcessInformation)";
        let mut status = STATUS_INFO_LENGTH_MISMATCH;
        // The list can grow between two calls, so retry a bounded number of times.
        for _ in 0..8 {
            let capacity = self.buffer.len() * 8;
            let mut needed = 0u32;
            // SAFETY: the buffer is valid for writes of `capacity` bytes and 8-byte aligned, and
            // `needed` is a valid `u32` for the duration of the call.
            status = unsafe {
                NtQuerySystemInformation(
                    SystemProcessInformation,
                    self.buffer.as_mut_ptr().cast(),
                    capacity as u32,
                    &mut needed,
                )
            };
            if status >= 0 {
                return Ok((needed as usize).min(capacity));
            }
            if status != STATUS_INFO_LENGTH_MISMATCH {
                break;
            }
            let wanted = (needed as usize).max(capacity);
            self.buffer.resize((wanted + wanted / 4).div_ceil(8), 0);
        }
        Err(CollectError::Nt { call: CALL, status })
    }
}

/// Both slices must be ordered by [`ProcessRow::key`].
fn apply_cpu_deltas(rows: &mut [ProcessRow], previous: &[ProcessRow]) {
    let mut older = previous.iter().peekable();
    for row in rows {
        let key = row.key();
        while older.next_if(|old| old.key() < key).is_some() {}
        row.cpu_delta = match older.peek() {
            Some(old) if old.key() == key => row.cpu_time.saturating_sub(old.cpu_time),
            _ => 0,
        };
    }
}

fn bytes(buffer: &[u64]) -> &[u8] {
    // SAFETY: any initialised `u64` slice is valid to read as bytes of the same total length.
    unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast(), size_of_val(buffer)) }
}

fn units(buffer: &[u64]) -> &[u16] {
    // SAFETY: as in `bytes`; `u16` has weaker alignment than `u64` and divides its size.
    unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast(), size_of_val(buffer) / 2) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, start_time: u64, cpu_time: u64) -> ProcessRow {
        ProcessRow {
            pid,
            start_time,
            cpu_time,
            cpu_delta: 0,
            working_set: 0,
            private_working_set: 0,
            private_bytes: 0,
            handles: 0,
            threads: 0,
            name: NameSpan { offset: 0, len: 0 },
        }
    }

    #[test]
    fn deltas_follow_identity_not_pid() {
        let previous = [row(4, 10, 100), row(8, 20, 500), row(12, 30, 7)];
        // PID 8 was reused, PID 6 is new, PID 12 is unchanged.
        let mut rows = [
            row(4, 10, 150),
            row(6, 40, 9),
            row(8, 90, 3),
            row(12, 30, 7),
        ];
        apply_cpu_deltas(&mut rows, &previous);
        let deltas: Vec<u64> = rows.iter().map(|r| r.cpu_delta).collect();
        assert_eq!(deltas, [50, 0, 0, 0]);
    }
}
