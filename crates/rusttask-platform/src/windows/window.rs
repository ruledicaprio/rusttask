//! Native window behaviour the UI toolkits do not provide: snapping to the screen edge while the
//! window is dragged, minimize and restore events, and a count of paint requests.
//!
//! The window is subclassed. Toolkit code keeps receiving every message.

use std::cell::{Cell, RefCell};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowRect, SIZE_MINIMIZED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_MOVING,
    WM_NCDESTROY, WM_PAINT, WM_SIZE,
};

/// A visible edge this close to a work-area edge, in physical pixels, snaps to it.
const SNAP_DISTANCE: i32 = 16;
const SUBCLASS_ID: usize = 0x7275_7374;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEvent {
    Minimized,
    Restored,
}

/// Shared with other threads; updated on the window's thread.
#[derive(Debug, Default)]
pub struct WindowState {
    paints: AtomicU64,
    minimized: AtomicBool,
}

impl WindowState {
    /// `WM_PAINT` messages received since [`attach`].
    pub fn paints(&self) -> u64 {
        self.paints.load(Ordering::Relaxed)
    }

    pub fn is_minimized(&self) -> bool {
        self.minimized.load(Ordering::Relaxed)
    }
}

struct Subclass {
    state: Arc<WindowState>,
    on_event: RefCell<Box<dyn FnMut(WindowEvent)>>,
    /// Cursor position relative to the window's corner during a move.
    grab: Cell<Option<POINT>>,
}

/// Adds the behaviour to the window `hwnd`. Must be called on the thread that owns the window, and
/// once per window. `on_event` runs on that thread, from inside the window procedure.
pub fn attach(
    hwnd: isize,
    on_event: impl FnMut(WindowEvent) + 'static,
) -> io::Result<Arc<WindowState>> {
    let state = Arc::new(WindowState::default());
    let data = Box::into_raw(Box::new(Subclass {
        state: Arc::clone(&state),
        on_event: RefCell::new(Box::new(on_event)),
        grab: Cell::new(None),
    }));
    // SAFETY: `procedure` has the required signature and `data` stays valid until the procedure
    // frees it at `WM_NCDESTROY`. An invalid or foreign-thread window makes the call fail.
    let ok =
        unsafe { SetWindowSubclass(hwnd as HWND, Some(procedure), SUBCLASS_ID, data as usize) };
    if ok == 0 {
        // SAFETY: the subclass was not installed, so nothing else holds `data`.
        drop(unsafe { Box::from_raw(data) });
        return Err(io::Error::other("SetWindowSubclass failed"));
    }
    Ok(state)
}

/// # Safety
///
/// Only Windows may call this, for a window subclassed by [`attach`], with `data` as passed there.
unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: `data` is the box leaked by `attach`, alive until `WM_NCDESTROY` below. Only shared
    // references are made, so re-entrant messages are sound.
    let subclass = unsafe { &*(data as *const Subclass) };
    match message {
        WM_PAINT => {
            subclass.state.paints.fetch_add(1, Ordering::Relaxed);
        }
        WM_SIZE => {
            let minimized = wparam == SIZE_MINIMIZED as WPARAM;
            if subclass.state.minimized.swap(minimized, Ordering::Relaxed) != minimized
                && let Ok(mut on_event) = subclass.on_event.try_borrow_mut()
            {
                on_event(if minimized {
                    WindowEvent::Minimized
                } else {
                    WindowEvent::Restored
                });
            }
        }
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => subclass.grab.set(None),
        WM_MOVING => {
            // SAFETY: forwarding the message unchanged.
            unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
            // SAFETY: for `WM_MOVING`, `lparam` points to the proposed window rectangle, writable
            // for the duration of the message.
            let proposed = unsafe { &mut *(lparam as *mut RECT) };
            snap_move(hwnd, &subclass.grab, proposed);
            return 1;
        }
        WM_NCDESTROY => {
            // SAFETY: removing the subclass first means the procedure cannot run again with
            // `data`, which is then freed exactly once. `subclass` is not used afterwards.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID);
                drop(Box::from_raw(data as *mut Subclass));
            }
        }
        _ => {}
    }
    // SAFETY: forwarding the message unchanged.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Replaces `proposed` with the position the cursor asks for, snapped to the work area.
///
/// The position is derived from the cursor, not from `proposed`: Windows builds the next proposal on
/// the previous result, so a snapped window could otherwise never be dragged away.
fn snap_move(hwnd: HWND, grab: &Cell<Option<POINT>>, proposed: &mut RECT) {
    let mut cursor = POINT::default();
    let mut window = RECT::default();
    let mut visible = RECT::default();
    // SAFETY: each out-pointer is valid and of the size the call expects.
    let ok = unsafe {
        GetCursorPos(&mut cursor) != 0
            && GetWindowRect(hwnd, &mut window) != 0
            && DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&raw mut visible).cast(),
                size_of::<RECT>() as u32,
            ) >= 0
    };
    if !ok {
        return;
    }
    let offset = grab.get().unwrap_or(POINT {
        x: cursor.x - proposed.left,
        y: cursor.y - proposed.top,
    });
    grab.set(Some(offset));

    let (width, height) = (
        proposed.right - proposed.left,
        proposed.bottom - proposed.top,
    );
    let free = RECT {
        left: cursor.x - offset.x,
        top: cursor.y - offset.y,
        right: cursor.x - offset.x + width,
        bottom: cursor.y - offset.y + height,
    };
    // How far the visible frame sits inside the window rectangle on each side.
    let insets = RECT {
        left: visible.left - window.left,
        top: visible.top - window.top,
        right: window.right - visible.right,
        bottom: window.bottom - visible.bottom,
    };

    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `free` is a valid rectangle and `monitor` has `cbSize` set.
    let ok = unsafe {
        GetMonitorInfoW(
            MonitorFromRect(&free, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        ) != 0
    };
    *proposed = if ok {
        snapped(free, insets, monitor.rcWork, SNAP_DISTANCE)
    } else {
        free
    };
}

/// Moves `window` so that a visible edge within `distance` of the matching `work` edge touches it.
fn snapped(window: RECT, insets: RECT, work: RECT, distance: i32) -> RECT {
    // Gaps between each work-area edge and the visible edge; negative means beyond it.
    let shift = |low: i32, high: i32| {
        if low.abs() <= distance && low.abs() <= high.abs() {
            -low
        } else if high.abs() <= distance {
            high
        } else {
            0
        }
    };
    let dx = shift(
        window.left + insets.left - work.left,
        work.right - (window.right - insets.right),
    );
    let dy = shift(
        window.top + insets.top - work.top,
        work.bottom - (window.bottom - insets.bottom),
    );
    RECT {
        left: window.left + dx,
        top: window.top + dy,
        right: window.right + dx,
        bottom: window.bottom + dy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    const WORK: RECT = rect(0, 0, 1920, 1040);
    /// The usual invisible resize border of a Windows 11 window.
    const INSETS: RECT = rect(7, 0, 7, 7);

    fn at(left: i32, top: i32) -> (i32, i32) {
        let moved = snapped(rect(left, top, left + 500, top + 600), INSETS, WORK, 16);
        assert_eq!(
            (moved.right - moved.left, moved.bottom - moved.top),
            (500, 600)
        );
        (moved.left, moved.top)
    }

    #[test]
    fn visible_edges_touch_the_work_area() {
        // Visible left edge 10 px inside, top 12 px inside.
        assert_eq!(at(3, 12), (-7, 0));
        // Right and bottom: visible edges 5 px short of the work-area edges.
        assert_eq!(at(1920 - 5 - 500 + 7, 1040 - 5 - 600 + 7), (1427, 447));
        // Pushed slightly beyond the left edge.
        assert_eq!(at(-17, 300), (-7, 300));
    }

    #[test]
    fn distant_edges_are_left_alone() {
        assert_eq!(at(400, 300), (400, 300));
        assert_eq!(at(-7 + 17, 300), (10, 300));
    }
}
