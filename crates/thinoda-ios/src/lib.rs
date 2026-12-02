//! Native iOS entry point. The Xcode host calls this function from `main`;
//! eframe/winit then owns `UIApplicationMain` and the UIKit event loop.

#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
pub extern "C" fn start_thinoda_ios() -> i32 {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    match run() {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Thinoda iOS startup failed: {error:#}");
            1
        }
    }
}

#[cfg(not(target_os = "ios"))]
#[unsafe(no_mangle)]
pub extern "C" fn start_thinoda_ios() -> i32 {
    1
}

#[cfg(target_os = "ios")]
fn run() -> anyhow::Result<()> {
    let paths = thinoda_platform::Paths::new()?;
    let startup = thinoda_app::start_services(paths, None);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Thinoda")
            .with_app_id("io.github.axelwol.thinoda"),
        renderer: eframe::Renderer::Wgpu,
        persist_window: false,
        ..Default::default()
    };

    eframe::run_native(
        "Thinoda",
        options,
        Box::new(move |cc| {
            thinoda_app::install_context(&cc.egui_ctx);
            Ok(Box::new(thinoda_app::ThinodaApp::launch(startup, &[])))
        }),
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}

pub fn p1_status() -> &'static str {
    "The iOS launch entry point is implemented; Apple target compilation and device launch still require macOS/Xcode validation."
}
