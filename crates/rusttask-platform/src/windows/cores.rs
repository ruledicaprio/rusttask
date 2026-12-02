//! Per-core CPU time: one `NtQuerySystemInformation(SystemProcessorPerformanceInformation)` call
//! per refresh.
//!
//! The call covers the calling thread's processor group, so at most 64 logical processors.

use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessorPerformanceInformation,
};
use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION as Info;

use super::CollectError;
use crate::CoreRow;

const GROUP: usize = 64;

#[derive(Clone, Copy, Default)]
struct Times {
    idle: u64,
    /// Includes idle time.
    kernel: u64,
    user: u64,
}

pub(super) struct Cores {
    raw: Box<[Info; GROUP]>,
    previous: [Times; GROUP],
    rows: Vec<CoreRow>,
}

impl Cores {
    pub(super) fn new() -> Self {
        Self {
            raw: Box::new([Info::default(); GROUP]),
            previous: [Times::default(); GROUP],
            rows: Vec::with_capacity(GROUP),
        }
    }

    pub(super) fn rows(&self) -> &[CoreRow] {
        &self.rows
    }

    pub(super) fn refresh(&mut self) -> Result<(), CollectError> {
        let mut written = 0u32;
        // SAFETY: `raw` is valid for writes of its own size, which is the length passed, and
        // `written` is a valid `u32` for the duration of the call.
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessorPerformanceInformation,
                self.raw.as_mut_ptr().cast(),
                size_of_val(&*self.raw) as u32,
                &mut written,
            )
        };
        if status < 0 {
            return Err(CollectError::Nt {
                call: "NtQuerySystemInformation(SystemProcessorPerformanceInformation)",
                status,
            });
        }

        let count = (written as usize / size_of::<Info>()).min(GROUP);
        // Rows from before the first refresh do not exist, so the first deltas are zero.
        let known = self.rows.len();
        self.rows.clear();
        for (index, (info, previous)) in
            self.raw[..count].iter().zip(&mut self.previous).enumerate()
        {
            let now = Times {
                idle: info.IdleTime as u64,
                kernel: info.KernelTime as u64,
                user: info.UserTime as u64,
            };
            let row = if index < known {
                let total = now.kernel.saturating_sub(previous.kernel)
                    + now.user.saturating_sub(previous.user);
                let idle = now.idle.saturating_sub(previous.idle);
                CoreRow {
                    busy: total.saturating_sub(idle),
                    total,
                }
            } else {
                CoreRow::default()
            };
            self.rows.push(row);
            *previous = now;
        }
        Ok(())
    }
}
