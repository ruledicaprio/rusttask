//! Layout and decoding of the `SystemProcessInformation` buffer.
//!
//! The structure is transcribed from phnt (`phnt/include/ntexapi.h` in winsiderss/systeminformer,
//! MIT; see `NOTICE`). The version published by `windows-sys` hides the creation and CPU times in
//! reserved bytes.
//!
//! The buffer is a chain of variable-length entries (a header, then per-thread records) linked by
//! `NextEntryOffset`. Nothing here assumes an entry's size.

use std::mem::{offset_of, size_of};

use windows_sys::Win32::Foundation::UNICODE_STRING;
use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

/// Fixed header of one entry. Every field is an integer or a raw pointer, so any bytes are a valid
/// value.
#[repr(C)]
#[allow(dead_code)] // The full layout is kept so that later fields stay at their true offsets.
pub(super) struct ProcessHeader {
    pub next_entry_offset: u32,
    pub number_of_threads: u32,
    pub working_set_private_size: u64,
    pub hard_fault_count: u32,
    pub number_of_threads_high_watermark: u32,
    pub cycle_time: u64,
    pub create_time: u64,
    pub user_time: u64,
    pub kernel_time: u64,
    pub image_name: UNICODE_STRING,
    pub base_priority: i32,
    pub unique_process_id: usize,
    pub inherited_from_unique_process_id: usize,
    pub handle_count: u32,
    pub session_id: u32,
    pub unique_process_key: usize,
    pub peak_virtual_size: usize,
    pub virtual_size: usize,
    pub page_fault_count: u32,
    pub peak_working_set_size: usize,
    pub working_set_size: usize,
    pub quota_peak_paged_pool_usage: usize,
    pub quota_paged_pool_usage: usize,
    pub quota_peak_non_paged_pool_usage: usize,
    pub quota_non_paged_pool_usage: usize,
    pub pagefile_usage: usize,
    pub peak_pagefile_usage: usize,
    pub private_page_count: usize,
    pub read_operation_count: u64,
    pub write_operation_count: u64,
    pub other_operation_count: u64,
    pub read_transfer_count: u64,
    pub write_transfer_count: u64,
    pub other_transfer_count: u64,
}

// The transcription is checked against every field `windows-sys` does name.
const _: () = {
    type Sdk = SYSTEM_PROCESS_INFORMATION;
    type Ours = ProcessHeader;
    assert!(size_of::<Ours>() == 256);
    assert!(offset_of!(Ours, create_time) == 32);
    assert!(offset_of!(Ours, user_time) == 40);
    assert!(offset_of!(Ours, kernel_time) == 48);
    assert!(offset_of!(Ours, image_name) == offset_of!(Sdk, ImageName));
    assert!(offset_of!(Ours, unique_process_id) == offset_of!(Sdk, UniqueProcessId));
    assert!(offset_of!(Ours, handle_count) == offset_of!(Sdk, HandleCount));
    assert!(offset_of!(Ours, session_id) == offset_of!(Sdk, SessionId));
    assert!(offset_of!(Ours, working_set_size) == offset_of!(Sdk, WorkingSetSize));
    assert!(offset_of!(Ours, private_page_count) == offset_of!(Sdk, PrivatePageCount));
};

/// A validated, borrowed view of one entry.
pub(super) struct Entry<'a> {
    pub header: &'a ProcessHeader,
    /// Image name inside the buffer; empty for the idle process.
    pub name: &'a [u16],
    /// Start of `name`, in code units from the start of the buffer.
    pub name_offset: usize,
}

/// Walks the entry chain of a filled buffer. Stops after the first malformed entry.
pub(super) fn walk(bytes: &[u8]) -> Walk<'_> {
    Walk {
        bytes,
        next: Some(0),
    }
}

pub(super) struct Walk<'a> {
    bytes: &'a [u8],
    next: Option<usize>,
}

impl<'a> Iterator for Walk<'a> {
    type Item = Result<Entry<'a>, &'static str>;

    fn next(&mut self) -> Option<Self::Item> {
        let offset = self.next.take()?;
        let entry = self.decode(offset);
        if entry.is_err() {
            self.next = None;
        }
        Some(entry)
    }
}

impl<'a> Walk<'a> {
    fn decode(&mut self, offset: usize) -> Result<Entry<'a>, &'static str> {
        const HEADER: usize = size_of::<ProcessHeader>();

        let bytes: &'a [u8] = self.bytes;
        let tail = bytes
            .get(offset..)
            .filter(|tail| tail.len() >= HEADER)
            .ok_or("entry header out of bounds")?;
        let pointer = tail.as_ptr().cast::<ProcessHeader>();
        if !pointer.is_aligned() {
            return Err("misaligned entry");
        }
        // SAFETY: `tail` holds at least `HEADER` bytes, the pointer is aligned, every bit pattern
        // is a valid `ProcessHeader`, and the reference cannot outlive `bytes`.
        let header = unsafe { &*pointer };

        let advance = header.next_entry_offset as usize;
        if advance != 0 {
            if advance < HEADER {
                return Err("entries overlap");
            }
            self.next = Some(offset.checked_add(advance).ok_or("entry offset overflow")?);
        }

        let (name, name_offset) = name_in(bytes, &header.image_name)?;
        Ok(Entry {
            header,
            name,
            name_offset,
        })
    }
}

/// Resolves a name pointer, which must point inside `bytes`.
fn name_in<'a>(bytes: &'a [u8], name: &UNICODE_STRING) -> Result<(&'a [u16], usize), &'static str> {
    let len = usize::from(name.Length);
    if len == 0 || name.Buffer.is_null() {
        return Ok((&[], 0));
    }
    let start = (name.Buffer as usize)
        .checked_sub(bytes.as_ptr() as usize)
        .ok_or("name before buffer")?;
    let raw = start
        .checked_add(len)
        .and_then(|end| bytes.get(start..end))
        .ok_or("name out of bounds")?;
    let units = raw.as_ptr().cast::<u16>();
    if !units.is_aligned() || start % 2 != 0 || len % 2 != 0 {
        return Err("misaligned name");
    }
    // SAFETY: `raw` is `len` initialised bytes inside `bytes`, `units` is aligned for `u16`, and
    // `len` is even, so `len / 2` code units are in bounds for the lifetime of `bytes`.
    let name = unsafe { std::slice::from_raw_parts(units, len / 2) };
    Ok((name, start / 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: usize = size_of::<ProcessHeader>();

    /// An 8-byte aligned buffer with entries written at the given byte offsets.
    struct Fake(Vec<u64>);

    impl Fake {
        fn new(len: usize) -> Self {
            Self(vec![0; len / 8])
        }

        fn base(&mut self) -> *mut u8 {
            self.0.as_mut_ptr().cast()
        }

        fn put_u16(&mut self, at: usize, value: u16) {
            assert!(at + 2 <= self.0.len() * 8);
            // SAFETY: the assertion keeps the write inside the buffer; offsets used are even.
            unsafe { self.base().add(at).cast::<u16>().write(value) }
        }

        fn put_u32(&mut self, at: usize, value: u32) {
            assert!(at + 4 <= self.0.len() * 8);
            // SAFETY: as above; offsets used are multiples of four.
            unsafe { self.base().add(at).cast::<u32>().write(value) }
        }

        fn put_name(&mut self, entry: usize, at: usize, text: &str) {
            let units: Vec<u16> = text.encode_utf16().collect();
            for (i, unit) in units.iter().enumerate() {
                self.put_u16(at + i * 2, *unit);
            }
            let field = entry + offset_of!(ProcessHeader, image_name);
            self.put_u16(field, (units.len() * 2) as u16);
            let target = self.base().wrapping_add(at).cast::<u16>();
            let pointer = field + offset_of!(UNICODE_STRING, Buffer);
            assert!(pointer + size_of::<usize>() <= self.0.len() * 8);
            // SAFETY: the assertion keeps the write inside the buffer, and the field is 8-aligned.
            unsafe { self.base().add(pointer).cast::<*mut u16>().write(target) }
        }

        fn bytes(&self) -> &[u8] {
            // SAFETY: a `u64` slice is valid to view as bytes of the same total length.
            unsafe { std::slice::from_raw_parts(self.0.as_ptr().cast(), self.0.len() * 8) }
        }
    }

    #[test]
    fn follows_the_chain_with_variable_entry_sizes() {
        let mut fake = Fake::new(1024);
        fake.put_u32(0, 400);
        fake.put_name(0, HEADER, "first.exe");
        fake.put_u32(400, 0);
        fake.put_name(400, 400 + HEADER, "second.exe");

        let names: Vec<String> = walk(fake.bytes())
            .map(|entry| String::from_utf16(entry.unwrap().name).unwrap())
            .collect();
        assert_eq!(names, ["first.exe", "second.exe"]);
    }

    #[test]
    fn rejects_malformed_buffers() {
        let first_error = |bytes: &[u8]| walk(bytes).find_map(Result::err);

        assert_eq!(first_error(&[]), Some("entry header out of bounds"));

        let mut overlapping = Fake::new(1024);
        overlapping.put_u32(0, 8);
        assert_eq!(first_error(overlapping.bytes()), Some("entries overlap"));

        let mut runaway = Fake::new(1024);
        runaway.put_u32(0, 4096);
        assert_eq!(
            first_error(runaway.bytes()),
            Some("entry header out of bounds")
        );

        let mut long_name = Fake::new(512);
        long_name.put_name(0, HEADER, "a.exe");
        long_name.put_u16(offset_of!(ProcessHeader, image_name), 0x4000);
        assert_eq!(first_error(long_name.bytes()), Some("name out of bounds"));
    }

    #[test]
    fn idle_process_has_an_empty_name() {
        let fake = Fake::new(HEADER);
        let entry = walk(fake.bytes()).next().unwrap().unwrap();
        assert!(entry.name.is_empty());
    }
}
