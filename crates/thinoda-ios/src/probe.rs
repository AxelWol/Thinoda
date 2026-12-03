//! Opt-in simulator diagnostics. Not compiled into device or release builds.

use objc2_foundation::MainThreadMarker;
use objc2_ui_kit::{UIApplication, UISceneSessionActivationRequest, UIWindowScene};
use std::{
    cell::RefCell,
    path::PathBuf,
    time::{Duration, Instant},
};
use thinoda_app::{files::Purpose, ios_bridge::Host as _};

struct Probe {
    mode: String,
    started: Instant,
    ran: bool,
    inventory: String,
}

thread_local! {
    static PROBE: RefCell<Option<Probe>> = RefCell::new(
        std::env::var("THINODA_IOS_SIM_PROBE").ok().map(|mode| Probe {
            mode, started: Instant::now(), ran: false, inventory: String::new(),
        })
    );
}

pub(crate) fn picker_finished(result: &str) {
    if !matches!(
        std::env::var("THINODA_IOS_SIM_PROBE").as_deref(),
        Ok("open" | "export")
    ) {
        return;
    }
    if let Some(home) = std::env::var_os("THINODA_HOME") {
        let path = PathBuf::from(home).join("p2-picker.txt");
        if let Err(error) = std::fs::write(&path, format!("{result}\n")) {
            eprintln!("Could not write {}: {error}", path.display());
        }
    }
}

pub(crate) fn frame(ctx: &egui::Context) {
    PROBE.with(|probe| {
        let mut probe = probe.borrow_mut();
        let Some(probe) = probe.as_mut() else { return };
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let app = UIApplication::sharedApplication(mtm);
        if probe.mode == "geometry" {
            let geometry = ctx.input(|input| {
                format!(
                    "viewport={:?} safe={:?} content={:?}",
                    input.viewport_rect(),
                    input.safe_area_insets(),
                    input.content_rect()
                )
            });
            if geometry != probe.inventory {
                eprintln!("THINODA_P2_GEOMETRY {geometry}");
                probe.inventory = geometry;
            }
        }
        if probe.mode == "scene" {
            let mut rows: Vec<_> = app
                .connectedScenes()
                .into_iter()
                .filter_map(|scene| scene.downcast::<UIWindowScene>().ok())
                .map(|scene| {
                    format!(
                        "{} state={:?} windows={}",
                        scene.session().persistentIdentifier(),
                        scene.activationState(),
                        scene.windows().len()
                    )
                })
                .collect();
            rows.sort();
            let inventory = rows.join("\n");
            if inventory != probe.inventory {
                eprintln!("THINODA_P2_SCENES\n{inventory}");
                probe.inventory = inventory;
            }
        }
        if !probe.ran && probe.started.elapsed() >= Duration::from_secs(3) {
            probe.ran = true;
            let host = crate::platform::Host;
            let result = match probe.mode.as_str() {
                "geometry" => Ok(()),
                "clipboard" => host
                    .write_pasteboard("P2 clipboard", Some("<b>P2 clipboard</b>"))
                    .and_then(|()| host.read_pasteboard())
                    .and_then(|item| {
                        if item == ("P2 clipboard".into(), Some("<b>P2 clipboard</b>".into())) {
                            Ok(())
                        } else {
                            Err("pasteboard round-trip mismatch".into())
                        }
                    }),
                "open" => host.open(Purpose::Open, &["thinoda", "xmind"], true),
                "export" => {
                    let path = std::env::temp_dir().join("Thinoda P2 export.txt");
                    std::fs::write(&path, "P2 export fixture\n")
                        .map_err(|error| error.to_string())
                        .and_then(|()| host.export(&path))
                }
                "scene" => {
                    if !app.supportsMultipleScenes() {
                        Err("temporary multi-scene probe plist is not enabled".into())
                    } else {
                        let error = block2::RcBlock::new(
                            |error: std::ptr::NonNull<objc2_foundation::NSError>| {
                                // SAFETY: UIKit supplies this non-null NSError during the block call.
                                eprintln!("THINODA_P2_SCENE_ERROR: {}", unsafe { error.as_ref() });
                            },
                        );
                        app.activateSceneSessionForRequest_errorHandler(
                            &UISceneSessionActivationRequest::request(),
                            Some(&error),
                        );
                        Ok(())
                    }
                }
                _ => Err("unknown simulator probe".into()),
            };
            let report = format!("{}: {result:?}\n", probe.mode);
            eprintln!("THINODA_P2_PROBE {report}");
            if let Some(home) = std::env::var_os("THINODA_HOME") {
                let path = PathBuf::from(home).join("p2-probe.txt");
                if let Err(error) = std::fs::write(&path, report) {
                    eprintln!("Could not write {}: {error}", path.display());
                }
            }
        }
        if probe.started.elapsed() < Duration::from_secs(15) {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    });
}
