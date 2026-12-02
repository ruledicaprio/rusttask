//! Disk counters from `IOCTL_DISK_PERFORMANCE` on `\\.\PhysicalDriveN` handles kept open.
//!
//! The handles request no access rights, which is enough for this control code without elevation.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};

use super::CollectError;
use crate::DiskRow;

/// Drive numbers probed at start-up.
const PROBE: u32 = 32;

#[derive(Clone, Copy)]
struct Counters {
    read: u64,
    written: u64,
    idle: u64,
    queried_at: u64,
}

struct Drive {
    id: u32,
    handle: OwnedHandle,
    previous: Option<Counters>,
}

impl Drive {
    fn open(id: u32) -> Option<Self> {
        let path: Vec<u16> = format!(r"\\.\PhysicalDrive{id}")
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: `path` is NUL-terminated and outlives the call; the null pointers are the
        // documented "no security attributes" and "no template".
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: `handle` was just opened, is valid, and nothing else owns it.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        Some(Self {
            id,
            handle,
            previous: None,
        })
    }

    fn query(&self) -> io::Result<Counters> {
        let mut performance = DISK_PERFORMANCE::default();
        let mut returned = 0u32;
        // SAFETY: the handle is open, there is no input buffer, `performance` is valid for writes
        // of the size passed, and a null OVERLAPPED selects synchronous operation.
        let ok = unsafe {
            DeviceIoControl(
                self.handle.as_raw_handle(),
                IOCTL_DISK_PERFORMANCE,
                null(),
                0,
                (&raw mut performance).cast(),
                size_of::<DISK_PERFORMANCE>() as u32,
                &mut returned,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Counters {
            read: performance.BytesRead as u64,
            written: performance.BytesWritten as u64,
            idle: performance.IdleTime as u64,
            queried_at: performance.QueryTime as u64,
        })
    }
}

pub(super) struct Disks {
    drives: Vec<Drive>,
    rows: Vec<DiskRow>,
}

impl Disks {
    pub(super) fn open() -> Self {
        let drives: Vec<Drive> = (0..PROBE).filter_map(Drive::open).collect();
        let rows = Vec::with_capacity(drives.len());
        Self { drives, rows }
    }

    pub(super) fn rows(&self) -> &[DiskRow] {
        &self.rows
    }

    /// A drive that does not answer is left out. It is an error only if none answers.
    pub(super) fn refresh(&mut self) -> Result<(), CollectError> {
        self.rows.clear();
        let mut failure = None;
        for drive in &mut self.drives {
            let now = match drive.query() {
                Ok(now) => now,
                Err(error) => {
                    failure = Some(error);
                    continue;
                }
            };
            let old = drive.previous.replace(now);
            let delta = |value: fn(&Counters) -> u64| {
                old.map_or(0, |old| value(&now).saturating_sub(value(&old)))
            };
            let total_delta = delta(|c| c.queried_at);
            self.rows.push(DiskRow {
                id: drive.id,
                read: now.read,
                written: now.written,
                read_delta: delta(|c| c.read),
                written_delta: delta(|c| c.written),
                busy_delta: total_delta.saturating_sub(delta(|c| c.idle)),
                total_delta,
            });
        }
        match failure {
            Some(source) if self.rows.is_empty() => Err(CollectError::Win32 {
                call: "DeviceIoControl(IOCTL_DISK_PERFORMANCE)",
                source,
            }),
            _ => Ok(()),
        }
    }
}
