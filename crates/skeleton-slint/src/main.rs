#![windows_subsystem = "windows"]

use std::time::Duration;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rusttask_platform::window;

slint::slint! {
    #[edition = "1.19"]
    export component App inherits Window {
        title: "skeleton-slint";
        always-on-top: true;
        preferred-width: 480px;
        preferred-height: 640px;
        default-font-family: "Segoe UI";
        default-font-size: 13px;
        Text { text: "skeleton-slint: Segoe UI 0123456789 %"; }
    }
}

/// The native window exists only once the event loop is running, so this retries until it does.
fn attach(app: slint::Weak<App>) {
    slint::Timer::single_shot(Duration::from_millis(20), move || {
        let Some(strong) = app.upgrade() else { return };
        let hwnd = match strong
            .window()
            .window_handle()
            .window_handle()
            .map(|h| h.as_raw())
        {
            Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            _ => return attach(app),
        };
        window::attach(hwnd, |_| {}).expect("subclass the window");
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let app = App::new()?;
    app.show()?;
    attach(app.as_weak());
    slint::run_event_loop()
}
