#![windows_subsystem = "windows"]

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rusttask_platform::window;

struct App {
    attached: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if !self.attached
            && let Ok(RawWindowHandle::Win32(handle)) = frame.window_handle().map(|h| h.as_raw())
        {
            window::attach(handle.hwnd.get(), |_| {}).expect("subclass the window");
            self.attached = true;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.label("skeleton-egui: Segoe UI 0123456789 %");
        });
    }
}

/// Segoe UI from the Windows font folder; no font is embedded in the binary.
fn fonts() -> std::io::Result<egui::FontDefinitions> {
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    let bytes = std::fs::read(std::path::Path::new(&windows).join(r"Fonts\segoeui.ttf"))?;
    let mut fonts = egui::FontDefinitions::empty();
    fonts
        .font_data
        .insert("segoe".into(), egui::FontData::from_owned(bytes).into());
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.insert(family, vec!["segoe".into()]);
    }
    Ok(fonts)
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("skeleton-egui")
            .with_inner_size([480.0, 640.0])
            .with_always_on_top(),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let fonts = fonts().expect("read Segoe UI");
    eframe::run_native(
        "skeleton-egui",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            Ok(Box::new(App { attached: false }))
        }),
    )
}
