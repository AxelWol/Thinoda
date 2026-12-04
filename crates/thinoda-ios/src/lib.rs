//! Native iOS entry point. The Xcode host calls this function from `main`;
//! eframe/winit then owns `UIApplicationMain` and the UIKit event loop.

#[cfg(any(target_os = "ios", all(test, not(target_arch = "wasm32"))))]
mod input;
#[cfg(target_os = "ios")]
mod platform;
#[cfg(all(target_os = "ios", target_abi = "sim", debug_assertions))]
mod probe;
mod safe_area;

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
    thinoda_app::ios_bridge::install(Box::new(platform::Host)).map_err(anyhow::Error::msg)?;
    platform::in_place::install();
    platform::scenes::install();
    thinoda_app::ios_bridge::restore_known_files();
    platform::icloud::install();
    let paths = thinoda_platform::Paths::new()?;
    let startup = thinoda_app::start_services(paths, None);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Thinoda")
            .with_app_id("io.github.axelwol.thinoda"),
        renderer: eframe::Renderer::Wgpu,
        persist_window: false,
        #[cfg(target_abi = "sim")]
        wgpu_options: simulator_wgpu_options(),
        ..Default::default()
    };

    let event_loop =
        winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event().build()?;
    let shared = std::rc::Rc::new(std::cell::OnceCell::new());
    let creator_shared = shared.clone();
    let eframe = eframe::create_native(
        "Thinoda",
        options,
        Box::new(move |cc| {
            thinoda_app::install_context(&cc.egui_ctx);
            let app = std::rc::Rc::new(std::cell::RefCell::new(thinoda_app::ThinodaApp::launch(
                startup,
                &[],
            )));
            let _ = creator_shared.set(app.clone());
            Ok(Box::new(safe_area::IosApp(app)))
        }),
        &event_loop,
    );
    event_loop.run_app(&mut input::IosInput {
        eframe,
        app: shared,
    })?;
    Ok(())
}

#[cfg(all(target_os = "ios", target_abi = "sim"))]
fn simulator_wgpu_options() -> eframe::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
    use std::sync::Arc;

    let mut setup = WgpuSetupCreateNew::without_display_handle();
    let default_descriptor = setup.device_descriptor;
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut descriptor = default_descriptor(adapter);
        // Simulator Metal can expose only 15 shader varyings; egui requests 16 by default.
        let limit = &mut descriptor.required_limits.max_inter_stage_shader_variables;
        *limit = (*limit).min(adapter.limits().max_inter_stage_shader_variables);
        descriptor
    });

    eframe::WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

pub fn p1_status() -> &'static str {
    "The iOS launch entry point is implemented; Apple target compilation and device launch still require macOS/Xcode validation."
}
