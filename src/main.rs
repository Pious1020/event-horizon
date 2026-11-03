mod app;
mod renderer;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Event Horizon · Schwarzschild Observatory")
            .with_inner_size([1440.0, 920.0])
            .with_min_inner_size([980.0, 680.0]),
        renderer: eframe::Renderer::Glow,
        multisampling: 0,
        vsync: true,
        ..Default::default()
    };
    eframe::run_native(
        "Event Horizon",
        options,
        Box::new(|cc| Ok(Box::new(app::Observatory::new(cc)?))),
    )
}
