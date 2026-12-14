use dnevnik_helper::App;
use eframe::egui;

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([960.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native("Dnevnik Helper", opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
