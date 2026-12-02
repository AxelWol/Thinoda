/// Shared with the lifecycle handler, which runs on the same UIKit main thread
/// between frames and persists recovery data when the app leaves the foreground.
#[cfg(target_os = "ios")]
pub(crate) type SharedApp = std::rc::Rc<std::cell::RefCell<thinoda_app::ThinodaApp>>;

#[cfg(target_os = "ios")]
pub(crate) struct IosApp(pub(crate) SharedApp);

#[cfg(target_os = "ios")]
impl eframe::App for IosApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        // winit's initial resize/focus events can precede UIKit's safe-area layout.
        // Read it each frame so scene activation and rotation cannot leave stale insets.
        if let Some(insets) = window_insets() {
            input.safe_area_insets = Some(egui_insets(insets, ctx.zoom_factor()));
        }
        self.0.borrow_mut().raw_input_hook(ctx, input);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        show_safe_content(ui, |ui| self.0.borrow_mut().ui(ui, frame));
    }

    fn on_exit(&mut self) {
        self.0.borrow_mut().on_exit();
    }
}

#[cfg(target_os = "ios")]
fn window_insets() -> Option<egui::epaint::MarginF32> {
    use objc2::{ClassType, rc::Retained};
    use objc2_foundation::{MainThreadMarker, NSObjectProtocol};
    use objc2_ui_kit::{UIApplication, UISceneActivationState, UIWindowScene};

    let mtm = MainThreadMarker::new()?;
    let app = UIApplication::sharedApplication(mtm);
    // SAFETY: UIKit is accessed on the main thread; scene class is checked before casting.
    unsafe {
        for scene in app.connectedScenes() {
            if scene.isKindOfClass(UIWindowScene::class())
                && matches!(
                    scene.activationState(),
                    UISceneActivationState::ForegroundActive
                        | UISceneActivationState::ForegroundInactive
                )
            {
                let scene = Retained::cast_unchecked::<UIWindowScene>(scene.clone());
                if let Some(window) = scene.keyWindow() {
                    let insets = window.safeAreaInsets();
                    return Some(egui::epaint::MarginF32 {
                        top: insets.top as f32,
                        bottom: insets.bottom as f32,
                        left: insets.left as f32,
                        right: insets.right as f32,
                    });
                }
            }
        }
    }
    None
}

#[cfg(any(target_os = "ios", test))]
fn egui_insets(insets: egui::epaint::MarginF32, zoom_factor: f32) -> egui::SafeAreaInsets {
    egui::SafeAreaInsets(insets / zoom_factor)
}

#[cfg(any(target_os = "ios", test))]
fn show_safe_content(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    // egui 0.37's root Ui covers the viewport, not its safe content rectangle.
    let rect = ui.ctx().content_rect();
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(rect));
        contents(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_content_excludes_system_regions_at_each_ui_zoom() {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 800.0));
        for zoom in [1.0, 1.5, 2.0] {
            let ctx = egui::Context::default();
            for native_insets in [
                egui::epaint::MarginF32 {
                    top: 62.0,
                    bottom: 34.0,
                    left: 0.0,
                    right: 0.0,
                },
                egui::epaint::MarginF32 {
                    top: 0.0,
                    bottom: 21.0,
                    left: 62.0,
                    right: 62.0,
                },
            ] {
                let input = egui::RawInput {
                    screen_rect: Some(viewport),
                    safe_area_insets: Some(egui_insets(native_insets, zoom)),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let content = ui.ctx().input(|input| input.content_rect());
                    assert_eq!(content.top(), native_insets.top / zoom);
                    assert_eq!(content.bottom(), 800.0 - native_insets.bottom / zoom);
                    assert_eq!(content.left(), native_insets.left / zoom);
                    assert_eq!(content.right(), 400.0 - native_insets.right / zoom);
                    show_safe_content(ui, |ui| {
                        assert_eq!(ui.max_rect(), ui.ctx().content_rect());
                        assert!(ui.ctx().content_rect().contains_rect(ui.clip_rect()));
                        egui::Panel::top("main-menu").show(ui, |ui| {
                            let menu = ui.button("Main Menu");
                            assert!(menu.rect.top() >= ui.ctx().content_rect().top());
                            assert!(menu.rect.left() >= ui.ctx().content_rect().left());
                        });
                    });
                });
                output.textures_delta.clear();
            }
        }
    }
}
