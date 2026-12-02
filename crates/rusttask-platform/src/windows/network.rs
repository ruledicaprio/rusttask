//! Interface byte counters from `GetIfTable2`.
//!
//! The call allocates its table on the process heap every time; that is part of the API.

use std::io;

use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;

use super::CollectError;
use crate::InterfaceRow;

/// Bits of `InterfaceAndOperStatusFlags`.
const HARDWARE_INTERFACE: u8 = 1 << 0;
const FILTER_INTERFACE: u8 = 1 << 1;

pub(super) struct Network {
    rows: Vec<InterfaceRow>,
    previous: Vec<InterfaceRow>,
}

/// Owns the table returned by `GetIfTable2`.
struct Table(*mut MIB_IF_TABLE2);

impl Table {
    fn read() -> Result<Self, CollectError> {
        let mut table = std::ptr::null_mut();
        // SAFETY: `table` is a valid out-pointer; on success it receives an allocation that `Drop`
        // releases.
        let status = unsafe { GetIfTable2(&mut table) };
        if status != 0 {
            return Err(CollectError::Win32 {
                call: "GetIfTable2",
                source: io::Error::from_raw_os_error(status as i32),
            });
        }
        Ok(Self(table))
    }

    fn rows(&self) -> &[MIB_IF_ROW2] {
        // SAFETY: a successful `GetIfTable2` returns a table with `NumEntries` rows starting at
        // `Table`, valid until freed. The raw borrow keeps the pointer's provenance over all rows.
        unsafe {
            let first = (&raw const (*self.0).Table).cast::<MIB_IF_ROW2>();
            std::slice::from_raw_parts(first, (*self.0).NumEntries as usize)
        }
    }
}

impl Drop for Table {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `GetIfTable2` and is freed exactly once.
        unsafe { FreeMibTable(self.0.cast()) }
    }
}

impl Network {
    pub(super) fn new() -> Self {
        Self {
            rows: Vec::with_capacity(8),
            previous: Vec::with_capacity(8),
        }
    }

    pub(super) fn rows(&self) -> &[InterfaceRow] {
        &self.rows
    }

    pub(super) fn refresh(&mut self) -> Result<(), CollectError> {
        let table = Table::read()?;
        std::mem::swap(&mut self.rows, &mut self.previous);
        self.rows.clear();
        for row in table.rows() {
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            // Filter drivers appear as extra interfaces that repeat the adapter's counters.
            if flags & HARDWARE_INTERFACE == 0 || flags & FILTER_INTERFACE != 0 {
                continue;
            }
            // SAFETY: every view of `NET_LUID_LH` is plain 64-bit data.
            let id = unsafe { row.InterfaceLuid.Value };
            let old = self.previous.iter().find(|old| old.id == id);
            self.rows.push(InterfaceRow {
                id,
                up: row.OperStatus == IfOperStatusUp,
                received: row.InOctets,
                sent: row.OutOctets,
                received_delta: old.map_or(0, |old| row.InOctets.saturating_sub(old.received)),
                sent_delta: old.map_or(0, |old| row.OutOctets.saturating_sub(old.sent)),
            });
        }
        Ok(())
    }
}
