#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Isolated native presentation prototype. All values are illustrative; no network/audio/profile IO.
#[path = "../atelier_mockup/app.rs"]
mod app;

fn main() -> eframe::Result {
    let small = std::env::var_os("TAVERNE_MOCKUP_SMALL").is_some();
    eframe::run_native(
        "La Taverne — Atelier et marché · Maquette",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size(if small { [1366., 768.] } else { [1560., 940.] })
                .with_min_inner_size([1180., 740.]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(app::Mockup::new(cc)))),
    )
}
