//! Physical memory from `GlobalMemoryStatusEx`; commit charge and cache from
//! `K32GetPerformanceInfo`.

use std::io;

use windows_sys::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::CollectError;
use crate::Memory;

pub(super) fn read() -> Result<Memory, CollectError> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a valid `MEMORYSTATUSEX` with `dwLength` set as the call requires.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return Err(last_error("GlobalMemoryStatusEx"));
    }

    let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
    let mut info = PERFORMANCE_INFORMATION {
        cb: size,
        ..Default::default()
    };
    // SAFETY: `info` is valid for writes of `size` bytes.
    if unsafe { K32GetPerformanceInfo(&mut info, size) } == 0 {
        return Err(last_error("K32GetPerformanceInfo"));
    }

    let bytes = |pages: usize| pages as u64 * info.PageSize as u64;
    Ok(Memory {
        total_physical: status.ullTotalPhys,
        available_physical: status.ullAvailPhys,
        committed: bytes(info.CommitTotal),
        commit_limit: bytes(info.CommitLimit),
        cached: bytes(info.SystemCache),
    })
}

fn last_error(call: &'static str) -> CollectError {
    CollectError::Win32 {
        call,
        source: io::Error::last_os_error(),
    }
}
