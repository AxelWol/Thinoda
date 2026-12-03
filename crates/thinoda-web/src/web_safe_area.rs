use egui::{SafeAreaInsets, Ui, UiBuilder, epaint::MarginF32};

#[cfg(target_arch = "wasm32")]
pub(crate) fn browser_insets() -> Option<MarginF32> {
    let window = web_sys::window()?;
    let document = window.document()?;
    let root = document.document_element()?;
    let style = window.get_computed_style(&root).ok()??;

    Some(MarginF32 {
        top: css_pixels(&style.get_property_value("--thinoda-safe-area-top").ok()?)?,
        right: css_pixels(&style.get_property_value("--thinoda-safe-area-right").ok()?)?,
        bottom: css_pixels(
            &style
                .get_property_value("--thinoda-safe-area-bottom")
                .ok()?,
        )?,
        left: css_pixels(&style.get_property_value("--thinoda-safe-area-left").ok()?)?,
    })
}

fn css_pixels(value: &str) -> Option<f32> {
    let pixels = value
        .trim()
        .strip_suffix("px")?
        .trim()
        .parse::<f32>()
        .ok()?;
    (pixels.is_finite() && pixels >= 0.0).then_some(pixels)
}

pub(crate) fn egui_insets(insets: MarginF32, zoom_factor: f32) -> SafeAreaInsets {
    SafeAreaInsets(insets / zoom_factor)
}

pub(crate) fn show_safe_content(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let rect = ui.ctx().content_rect();
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(rect));
        contents(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_insets_parse_only_finite_nonnegative_pixel_lengths() {
        assert_eq!(css_pixels("0px"), Some(0.0));
        assert_eq!(css_pixels("  23.5px "), Some(23.5));
        assert_eq!(css_pixels("-1px"), None);
        assert_eq!(css_pixels("NaNpx"), None);
        assert_eq!(css_pixels("12%"), None);
    }

    #[test]
    fn safe_content_excludes_all_system_regions_at_each_ui_zoom() {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 800.0));
        let native_insets = MarginF32 {
            top: 62.0,
            right: 12.0,
            bottom: 34.0,
            left: 18.0,
        };
        for zoom in [1.0, 1.5, 2.0] {
            for insets in [MarginF32::ZERO, native_insets] {
                let ctx = egui::Context::default();
                let input = egui::RawInput {
                    screen_rect: Some(viewport),
                    safe_area_insets: Some(egui_insets(insets, zoom)),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let content = ui.ctx().content_rect();
                    assert!((content.top() - insets.top / zoom).abs() < 0.1);
                    assert!((content.right() - (400.0 - insets.right / zoom)).abs() < 0.1);
                    assert!((content.bottom() - (800.0 - insets.bottom / zoom)).abs() < 0.1);
                    assert!((content.left() - insets.left / zoom).abs() < 0.1);

                    show_safe_content(ui, |ui| {
                        assert_eq!(ui.max_rect(), content);
                        assert!(content.contains_rect(ui.clip_rect()));
                        egui::Panel::top("main-menu").show(ui, |ui| {
                            let menu = ui.button("Main Menu");
                            assert!(menu.rect.top() >= content.top());
                            assert!(menu.rect.left() >= content.left());
                        });
                    });
                });
                output.textures_delta.clear();
            }
        }
    }
}
