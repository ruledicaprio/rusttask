//! Stage 2 skeleton on egui and OpenGL (glow). `--frames` prints paint counts, and on stderr what
//! asked for each frame.

#![windows_subsystem = "windows"]

#[path = "../../skeleton-shared/shared.rs"]
mod shared;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, pos2, vec2};
use rusttask_platform::window::{self, WindowEvent, WindowState};
use shared::{COLUMNS, History, Model, TICK};

const SPARK_HEIGHT: f32 = 40.0;
const FONT_SIZE: f32 = 13.0;
/// PID, CPU % and Memory; the name takes the rest.
const NUMBER_WIDTHS: [f32; 3] = [70.0, 80.0, 100.0];
const BAR: Color32 = Color32::from_rgb(0x4c, 0xc2, 0xff);
const BACKGROUND: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
/// Row, header and cell padding of Slint's table, so both draw the same number of rows.
const ROW_HEIGHT: f32 = 36.0;
const HEADER_HEIGHT: f32 = 42.0;
const CELL_PADDING: f32 = 12.0;
/// Shading of every other table row, as Slint's table has.
const STRIPE: Color32 = Color32::from_rgb(0x29, 0x29, 0x29);
/// egui wakes a little before the requested time; a tick this close to due is taken then.
const EARLY: Duration = Duration::from_millis(50);

struct App {
    model: Model,
    next_tick: Instant,
    window: Option<Arc<WindowState>>,
    frames: Arc<AtomicU64>,
    text: String,
    trace: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frames
            .store(ui.ctx().cumulative_frame_nr() + 1, Ordering::Relaxed);
        if self.trace {
            for cause in ui.ctx().repaint_causes() {
                eprintln!("repaint cause: {cause}");
            }
        }
        if self.window.is_none()
            && let Some(hwnd) = shared::hwnd(frame)
        {
            let context = ui.ctx().clone();
            let state = window::attach(hwnd, move |event| {
                if event == WindowEvent::Restored {
                    context.request_repaint();
                }
            })
            .expect("subclass the window");
            shared::report_frames(
                Arc::clone(&state),
                Arc::clone(&self.model.ticks),
                Some(Arc::clone(&self.frames)),
            );
            self.window = Some(state);
        }

        // Minimized: no sample, and no wake-up is scheduled until the window is restored.
        if !self.window.as_ref().is_some_and(|w| w.is_minimized()) {
            let now = Instant::now();
            if now + EARLY >= self.next_tick {
                self.model.tick();
                self.next_tick += TICK;
                if self.next_tick <= now + EARLY {
                    self.next_tick = now + TICK;
                }
            }
            ui.ctx().request_repaint_after(self.next_tick - now);
        }

        egui::CentralPanel::default().show(ui, |ui| self.draw(ui));
    }
}

impl App {
    fn draw(&mut self, ui: &mut egui::Ui) {
        ui.label(self.model.cpu_label());
        sparkline(ui, &self.model.cpu);
        ui.label(self.model.ram_label());
        sparkline(ui, &self.model.ram);

        let color = ui.visuals().text_color();
        let font = FontId::proportional(FONT_SIZE);
        let text_at = |cell: Rect| cell.left_center() + vec2(CELL_PADDING, 0.0);

        let (header, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
        for (column, (title, cell)) in COLUMNS.iter().zip(columns(header)).enumerate() {
            let sorted = column == self.model.sort_column;
            let arrow = match (sorted, self.model.descending) {
                (false, _) => "",
                (true, false) => " \u{2191}",
                (true, true) => " \u{2193}",
            };
            ui.painter().with_clip_rect(cell).text(
                text_at(cell),
                Align2::LEFT_CENTER,
                format!("{title}{arrow}"),
                font.clone(),
                color,
            );
            let click = ui.interact(cell, ui.scope_id().with(column), Sense::click());
            if click.clicked() {
                // As Slint's table does: ascending first, then the other way.
                let descending = sorted && !self.model.descending;
                self.model.set_sort(column, descending);
            }
        }

        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            ROW_HEIGHT,
            self.model.row_count(),
            |ui, visible| {
                for row in visible {
                    let (area, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), ROW_HEIGHT),
                        Sense::hover(),
                    );
                    if row % 2 == 0 {
                        ui.painter()
                            .rect_filled(area.shrink2(vec2(0.0, 1.0)), 4.0, STRIPE);
                    }
                    for (column, cell) in columns(area).into_iter().enumerate() {
                        self.text.clear();
                        self.model.cell(row, column, &mut self.text);
                        ui.painter().with_clip_rect(cell).text(
                            text_at(cell),
                            Align2::LEFT_CENTER,
                            &self.text,
                            font.clone(),
                            color,
                        );
                    }
                }
            },
        );
    }
}

/// Splits one row into the four column cells.
fn columns(row: Rect) -> [Rect; 4] {
    let mut left = row.right() - NUMBER_WIDTHS.iter().sum::<f32>();
    let name = Rect::from_min_max(row.min, pos2(left, row.bottom()));
    let [pid, cpu, memory] = NUMBER_WIDTHS.map(|width| {
        let cell = Rect::from_min_size(pos2(left, row.top()), vec2(width, row.height()));
        left += width;
        cell
    });
    [name, pid, cpu, memory]
}

/// One bar per sample.
fn sparkline(ui: &mut egui::Ui, history: &History) {
    let (area, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), SPARK_HEIGHT), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(area, 0.0, BACKGROUND);
    let step = area.width() / shared::SAMPLES as f32;
    for (i, value) in history.iter().enumerate() {
        let left = area.left() + i as f32 * step;
        let top = area.bottom() - area.height() * value / 100.0;
        let bar = Rect::from_min_max(pos2(left, top), pos2(left + step - 1.0, area.bottom()));
        painter.rect_filled(bar, 0.0, BAR);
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
            cc.egui_ctx.all_styles_mut(|style| {
                for font in style.text_styles.values_mut() {
                    font.size = FONT_SIZE;
                }
            });
            Ok(Box::new(App {
                model: Model::new(),
                next_tick: Instant::now(),
                window: None,
                frames: Arc::default(),
                text: String::new(),
                trace: std::env::args().any(|argument| argument == "--frames"),
            }))
        }),
    )
}
