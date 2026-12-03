//! Stage 2 skeleton on Slint's software renderer. `--frames` prints paint counts.

#![windows_subsystem = "windows"]

#[path = "../../skeleton-shared/shared.rs"]
mod shared;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use rusttask_platform::window::{self, WindowEvent};
use shared::{History, Model, TICK};
use slint::{ComponentHandle, ModelRc, SharedString, StandardListViewItem, TimerMode, VecModel};

slint::slint! {
    #[edition = "1.19"]
    import { StandardTableView } from "std-widgets.slint";

    // One bar per sample, each 0 to 100.
    component Sparkline inherits Rectangle {
        in property <[float]> values;
        height: 40px;
        background: #2b2b2b;
        for value[i] in root.values: Rectangle {
            x: i * root.width / 60;
            width: root.width / 60 - 1px;
            y: root.height - self.height;
            height: root.height * value / 100;
            background: #4cc2ff;
        }
    }

    export component App inherits Window {
        title: "skeleton-slint";
        always-on-top: true;
        preferred-width: 480px;
        preferred-height: 640px;
        default-font-family: "Segoe UI";
        default-font-size: 13px;

        in property <string> cpu-label;
        in property <string> ram-label;
        in property <[float]> cpu;
        in property <[float]> ram;
        in property <[[StandardListViewItem]]> rows;
        callback sort(int, bool);

        VerticalLayout {
            padding: 8px;
            spacing: 3px;
            Text { text: root.cpu-label; }
            Sparkline { values: root.cpu; }
            Text { text: root.ram-label; }
            Sparkline { values: root.ram; }
            StandardTableView {
                vertical-stretch: 1;
                columns: [
                    { title: "Name", horizontal-stretch: 1 },
                    { title: "PID", width: 70px },
                    { title: "CPU %", width: 80px, sort-order: SortOrder.descending },
                    { title: "Memory", width: 100px },
                ];
                rows: root.rows;
                sort-ascending(column) => { root.sort(column, false); }
                sort-descending(column) => { root.sort(column, true); }
            }
        }
    }
}

/// The table's rows, built as text only when Slint asks, which it does for visible rows.
struct Rows {
    model: Rc<RefCell<Model>>,
    notify: slint::ModelNotify,
}

impl slint::Model for Rows {
    type Data = ModelRc<StandardListViewItem>;

    fn row_count(&self) -> usize {
        self.model.borrow().row_count()
    }

    fn row_data(&self, row: usize) -> Option<Self::Data> {
        let model = self.model.borrow();
        (row < model.row_count()).then(|| {
            let mut text = String::new();
            let cells: Vec<StandardListViewItem> = (0..shared::COLUMNS.len())
                .map(|column| {
                    text.clear();
                    model.cell(row, column, &mut text);
                    StandardListViewItem::from(SharedString::from(text.as_str()))
                })
                .collect();
            ModelRc::new(VecModel::from(cells))
        })
    }

    fn model_tracker(&self) -> &dyn slint::ModelTracker {
        &self.notify
    }
}

struct Ui {
    app: slint::Weak<App>,
    model: Rc<RefCell<Model>>,
    rows: Rc<Rows>,
    cpu: Rc<VecModel<f32>>,
    ram: Rc<VecModel<f32>>,
}

impl Ui {
    fn tick(&self) {
        let known = slint::Model::row_count(&*self.rows);
        self.model.borrow_mut().tick();
        self.show(known);
    }

    /// Pushes the model to the window. `known` is the row count the table last saw.
    fn show(&self, known: usize) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        {
            let model = self.model.borrow();
            let copy = |from: &History, to: &VecModel<f32>| {
                for (i, value) in from.iter().enumerate() {
                    slint::Model::set_row_data(to, i, value);
                }
            };
            copy(&model.cpu, &self.cpu);
            copy(&model.ram, &self.ram);
            app.set_cpu_label(model.cpu_label().into());
            app.set_ram_label(model.ram_label().into());
        }
        let count = slint::Model::row_count(&*self.rows);
        if count == known {
            for row in 0..count {
                self.rows.notify.row_changed(row);
            }
        } else {
            self.rows.notify.reset();
        }
    }
}

/// Adds the native behaviour and starts ticking. The native window exists only once the event loop
/// is running, so this retries until it does.
fn start(ui: Rc<Ui>, timer: Rc<slint::Timer>) {
    slint::Timer::single_shot(Duration::from_millis(20), move || {
        let Some(app) = ui.app.upgrade() else { return };
        let Some(hwnd) = shared::hwnd(&app.window().window_handle()) else {
            return start(ui, timer);
        };

        let state = window::attach(hwnd, {
            let (ui, timer) = (Rc::clone(&ui), Rc::clone(&timer));
            let minimized = Rc::new(Cell::new(false));
            // Minimized: no sample and no wake-up until the window is restored.
            move |event| match event {
                WindowEvent::Minimized => {
                    minimized.set(true);
                    timer.stop();
                }
                // This runs inside the window procedure, so the tick is left to the event loop.
                WindowEvent::Restored => {
                    minimized.set(false);
                    let (ui, timer) = (Rc::clone(&ui), Rc::clone(&timer));
                    let minimized = Rc::clone(&minimized);
                    slint::Timer::single_shot(Duration::ZERO, move || {
                        // It may have been minimized again by now.
                        if !minimized.get() {
                            ui.tick();
                            timer.restart();
                        }
                    });
                }
            }
        })
        .expect("subclass the window");
        shared::report_frames(state, Arc::clone(&ui.model.borrow().ticks), None);

        ui.tick();
        let ticking = Rc::clone(&ui);
        timer.start(TimerMode::Repeated, TICK, move || ticking.tick());
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let app = App::new()?;
    let model = Rc::new(RefCell::new(Model::new()));
    let rows = Rc::new(Rows {
        model: Rc::clone(&model),
        notify: Default::default(),
    });
    let zeros = || Rc::new(VecModel::from(vec![0.0f32; shared::SAMPLES]));
    let ui = Rc::new(Ui {
        app: app.as_weak(),
        model,
        rows: Rc::clone(&rows),
        cpu: zeros(),
        ram: zeros(),
    });
    app.set_rows(ModelRc::from(rows as Rc<dyn slint::Model<Data = _>>));
    app.set_cpu(ModelRc::from(Rc::clone(&ui.cpu)));
    app.set_ram(ModelRc::from(Rc::clone(&ui.ram)));
    app.on_sort({
        let ui = Rc::clone(&ui);
        move |column, descending| {
            let known = slint::Model::row_count(&*ui.rows);
            ui.model.borrow_mut().set_sort(column as usize, descending);
            ui.show(known);
        }
    });

    app.show()?;
    start(ui, Rc::new(slint::Timer::default()));
    slint::run_event_loop()
}
