#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod capture;
mod management;
mod platform;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()?;
    let _runtime = runtime.enter();
    #[cfg(windows)]
    let _apartment = capture::UiApartment::enter()?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!(
                "../assets/horizon.png"
            ))?)
            .with_inner_size([960.0, 650.0])
            .with_min_inner_size([540.0, 410.0]),
        ..Default::default()
    };
    eframe::run_native(
        horizon::NAME,
        options,
        Box::new(|_| Ok(Box::new(app::Desktop::default()))),
    )?;
    Ok(())
}
