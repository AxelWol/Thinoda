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
        if let Some(window) = main_window() {
            let insets = window_insets(&window);
            input.safe_area_insets = Some(egui_insets(insets, ctx.zoom_factor()));
        }
        self.0.borrow_mut().raw_input_hook(ctx, input);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        crate::platform::scenes::note_root(frame);
        show_safe_content(ui, |ui| self.0.borrow_mut().ui(ui, frame));
        #[cfg(all(target_abi = "sim", debug_assertions))]
        crate::probe::frame(ui.ctx());
    }

    fn on_exit(&mut self) {
        self.0.borrow_mut().on_exit();
    }
}

/// With several scenes the key window can belong to a document window, so the
/// root viewport prefers the window eframe created for it.
#[cfg(target_os = "ios")]
fn main_window() -> Option<objc2::rc::Retained<objc2_ui_kit::UIWindow>> {
    crate::platform::scenes::root_window()
        .or_else(|| crate::platform::key_window(objc2_foundation::MainThreadMarker::new()?, false))
}

#[cfg(target_os = "ios")]
pub(crate) fn window_insets(window: &objc2_ui_kit::UIWindow) -> egui::epaint::MarginF32 {
    use objc2::{
        msg_send,
        runtime::{AnyClass, AnyObject},
        sel,
    };
    use objc2_core_foundation::CGRect;
    use objc2_foundation::{NSArray, NSObjectProtocol};

    let native = window.safeAreaInsets();
    let mut insets = egui::epaint::MarginF32 {
        top: native.top as f32,
        bottom: native.bottom as f32,
        left: native.left as f32,
        right: native.right as f32,
    };
    // The pinned bindings predate iOS 27.1 reserved regions. Guard every
    // dynamically discovered API so iOS 26 keeps its ordinary safe areas.
    unsafe {
        if window.respondsToSelector(sel!(reservedRegionsOfKind:))
            && let Some(kind) = AnyClass::get(c"UIViewReservedRegionKind")
        {
            let supported: bool = msg_send![kind, respondsToSelector: sel!(occlusionRegionKind)];
            if supported {
                let kind: objc2::rc::Retained<AnyObject> = msg_send![kind, occlusionRegionKind];
                let regions: objc2::rc::Retained<NSArray<AnyObject>> =
                    msg_send![window, reservedRegionsOfKind: &*kind];
                let bounds = window.bounds();
                let viewport = egui::Rect::from_min_size(
                    egui::pos2(bounds.origin.x as f32, bounds.origin.y as f32),
                    egui::vec2(bounds.size.width as f32, bounds.size.height as f32),
                );
                for region in regions {
                    let active: bool = msg_send![&*region, isActive];
                    if active {
                        let frame: CGRect = msg_send![&*region, frame];
                        let rect = egui::Rect::from_min_size(
                            egui::pos2(frame.origin.x as f32, frame.origin.y as f32),
                            egui::vec2(frame.size.width as f32, frame.size.height as f32),
                        );
                        include_occlusion(&mut insets, viewport, rect);
                    }
                }
            }
        }
    }
    insets
}

#[cfg(any(target_os = "ios", test))]
fn include_occlusion(
    insets: &mut egui::epaint::MarginF32,
    viewport: egui::Rect,
    occlusion: egui::Rect,
) {
    if !viewport.is_finite() || !occlusion.is_finite() || !viewport.is_positive() {
        return;
    }
    let rect = viewport.intersect(occlusion);
    if !rect.is_positive() {
        return;
    }
    // The current app has a rectangular safe layout. Reserve a strip at the
    // closest edge, including the gap between a floating capsule and the edge.
    let candidates = [
        (
            rect.left() - viewport.left(),
            rect.right() - viewport.left(),
            0,
        ),
        (
            viewport.right() - rect.right(),
            viewport.right() - rect.left(),
            1,
        ),
        (
            rect.top() - viewport.top(),
            rect.bottom() - viewport.top(),
            2,
        ),
        (
            viewport.bottom() - rect.bottom(),
            viewport.bottom() - rect.top(),
            3,
        ),
    ];
    let mut closest = candidates[0];
    for candidate in &candidates[1..] {
        if candidate
            .0
            .total_cmp(&closest.0)
            .then_with(|| candidate.1.total_cmp(&closest.1))
            .is_lt()
        {
            closest = *candidate;
        }
    }
    let (_, depth, side) = closest;
    match side {
        0 => insets.left = insets.left.max(depth),
        1 => insets.right = insets.right.max(depth),
        2 => insets.top = insets.top.max(depth),
        _ => insets.bottom = insets.bottom.max(depth),
    }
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
    fn floating_camera_capsules_reserve_the_nearest_edge_without_double_padding() {
        let viewport = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(800.0, 600.0));
        let mut insets = egui::epaint::MarginF32 {
            top: 24.0,
            ..Default::default()
        };
        let right = egui::Rect::from_min_max(egui::pos2(746.0, 120.0), egui::pos2(788.0, 210.0));
        include_occlusion(&mut insets, viewport, right);
        include_occlusion(&mut insets, viewport, right);
        assert_eq!(insets.right, 54.0);
        assert_eq!(insets.top, 24.0);
        assert_eq!(insets.left, 0.0);
        let top = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(800.0, 30.0));
        include_occlusion(&mut insets, viewport, top);
        assert_eq!(insets.top, 30.0);
        assert_eq!(insets.left, 0.0);
        let before = insets;
        include_occlusion(
            &mut insets,
            viewport,
            right.translate(egui::vec2(800.0, 0.0)),
        );
        assert_eq!(insets, before);
    }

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
