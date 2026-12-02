//! Windows 11 implementation of [`SystemCollector`].

mod cores;
mod disks;
mod layout;
mod memory;
mod network;
mod processes;
pub mod window;

use std::{fmt, io};

use crate::{CoreRow, DiskRow, InterfaceRow, Memory, ProcessRow, SystemCollector};

/// Why a refresh failed.
#[derive(Debug)]
pub enum CollectError {
    /// A native call returned a failure `NTSTATUS`.
    Nt { call: &'static str, status: i32 },
    /// A Win32 call failed.
    Win32 {
        call: &'static str,
        source: io::Error,
    },
    /// The kernel returned data that does not decode.
    Malformed(&'static str),
}

impl fmt::Display for CollectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nt { call, status } => write!(f, "{call} failed: NTSTATUS {status:#010x}"),
            Self::Win32 { call, source } => write!(f, "{call} failed: {source}"),
            Self::Malformed(what) => write!(f, "malformed kernel data: {what}"),
        }
    }
}

impl std::error::Error for CollectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Win32 { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Reads system counters from the Windows kernel. Needs no elevation.
pub struct WindowsCollector {
    processes: processes::Processes,
    cores: cores::Cores,
    network: network::Network,
    disks: disks::Disks,
}

impl WindowsCollector {
    /// Allocates the reused buffers and opens the physical drives. Drives added later are not seen.
    pub fn new() -> Self {
        Self {
            processes: processes::Processes::new(),
            cores: cores::Cores::new(),
            network: network::Network::new(),
            disks: disks::Disks::open(),
        }
    }
}

impl Default for WindowsCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemCollector for WindowsCollector {
    type Name = [u16];
    type Error = CollectError;

    fn refresh_processes(&mut self) -> Result<(), CollectError> {
        self.processes.refresh()
    }

    fn processes(&self) -> &[ProcessRow] {
        self.processes.rows()
    }

    fn process_name(&self, row: &ProcessRow) -> &[u16] {
        self.processes.name(row)
    }

    fn refresh_cores(&mut self) -> Result<(), CollectError> {
        self.cores.refresh()
    }

    fn cores(&self) -> &[CoreRow] {
        self.cores.rows()
    }

    fn memory(&self) -> Result<Memory, CollectError> {
        memory::read()
    }

    fn refresh_network(&mut self) -> Result<(), CollectError> {
        self.network.refresh()
    }

    fn interfaces(&self) -> &[InterfaceRow] {
        self.network.rows()
    }

    fn refresh_disks(&mut self) -> Result<(), CollectError> {
        self.disks.refresh()
    }

    fn disks(&self) -> &[DiskRow] {
        self.disks.rows()
    }
}
