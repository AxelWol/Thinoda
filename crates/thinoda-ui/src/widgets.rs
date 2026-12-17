//! Reusable widgets.

use crate::{
    paint,
    tokens::{Design, Palette, Tokens, ink_on},
};
use craft_theme::{Emphasis, Mix, variant::Tone};
use craft_ui::{
    layout::{ShrinkOrder, ShrinkUnit, shrink_widths},
    style::{Corners, SurfaceEdge, UiTokens, Variant, rgba_color},
};
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, Response, Role, Sense, Stroke,
    StrokeKind, TextStyle, Ui, Vec2, WidgetInfo, emath::GuiRounding as _, pos2, vec2,
};

/// Reject click activation through canceled/multitouch sequences and their pointer release.
/// Call each frame, including when the guarded controls are hidden.
pub fn touch_activation_allowed(ctx: &egui::Context) -> bool {
    let (multi_touch, touching, primary_down, canceled) = ctx.input(|input| {
        (
            input.multi_touch().is_some(),
            input.any_touches(),
            input.pointer.primary_down(),
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Touch {
                        phase: egui::TouchPhase::Cancel,
                        ..
                    }
                )
            }),
        )
    });
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| {
        let id = egui::Id::unique("touch_activation_guard");
        let previous = data.get_temp::<(u64, bool, bool)>(id);
        if let Some((previous_frame, _, allowed)) = previous
            && previous_frame == frame
        {
            return allowed;
        }
        let suppressed =
            previous.is_some_and(|(_, suppressed, _)| suppressed) || multi_touch || canceled;
        // Backends can deliver the synthesized pointer release after the final touch.
        data.insert_temp(
            id,
            (frame, suppressed && (touching || primary_down), !suppressed),
        );
        !suppressed
    })
}

/// Selectable preview with a wrapped caption, accessible name and keyboard activation.
pub fn preview_card(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    width: f32,
    preview_height: f32,
    draw: impl FnOnce(&Ui, egui::Rect),
) -> (Response, bool) {
    let touch_allowed = touch_activation_allowed(ui.ctx());
    let galley = ui.painter().layout(
        label.to_string(),
        TextStyle::Small.resolve(ui.style()),
        Color32::PLACEHOLDER,
        (width - 10.0).max(1.0),
    );
    let (rect, response) = ui.allocate_exact_size(
        vec2(
            width,
            (preview_height + 8.0 + galley.size().y).max(preview_height + 36.0),
        ),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), selected, label));
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, selected);
        let design = Design::of(ui.ctx());
        let radius = UiTokens::corner(design.tokens.shape.radius.control);
        let edge = if selected {
            ui.visuals().selection.stroke
        } else {
            visuals.bg_stroke
        };
        paint::surface(
            ui,
            rect,
            radius,
            Corners::All,
            visuals.bg_fill,
            SurfaceEdge::Border(edge),
        );
        if response.enabled() && response.has_focus() {
            design.focus_ring(ui, rect, radius);
        }
        draw(
            ui,
            egui::Rect::from_min_size(rect.min, vec2(width, preview_height)).shrink(2.0),
        );
        ui.painter().galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.top() + preview_height + 4.0,
            ),
            galley,
            visuals.text_color(),
        );
    }
    let keyboard = ui.is_enabled()
        && response.has_focus()
        && ui.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::Space)
        });
    let activated = ui.is_enabled() && ((touch_allowed && response.clicked()) || keyboard);
    (response.on_hover_text(label), activated)
}

/// Paint a shared tool or tab background under app-specific content without re-registering input.
pub fn tool_face(ui: &Ui, rect: egui::Rect, response: &Response, selected: bool) -> Color32 {
    Design::of(ui.ctx()).tool_face(ui, rect, response, selected)
}

/// A square, frameless icon button with a tooltip. `selected` draws an accent background.
pub fn icon_button(ui: &mut Ui, icon: &str, tooltip: &str, selected: bool) -> Response {
    let has_icon = crate::fonts::ensure_icon_symbol(ui.ctx(), icon);
    let size = Vec2::splat(Tokens::ICON_BUTTON);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), selected, tooltip));
    if ui.is_rect_visible(rect) {
        let color = tool_face(ui, rect, &resp, selected);
        if has_icon {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                icon,
                FontId::proportional(crate::icons::SIZE_TOOLBAR),
                color,
            );
        }
    }
    resp.on_hover_text(tooltip)
}

/// A toolbar button with an icon above a small caption (like XMind's top toolbar).
pub fn toolbar_button(ui: &mut Ui, icon: &str, label: &str, enabled: bool) -> Response {
    crate::fonts::ensure_icon_font(ui.ctx());
    let enabled = enabled && ui.is_enabled();
    let design = Design::of(ui.ctx());
    let p = design.palette;
    let font = TextStyle::Small.resolve(ui.style());
    let label_w = ui.fonts_mut(|f| {
        f.layout_no_wrap(label.to_owned(), font.clone(), p.text)
            .size()
            .x
    });
    let size = vec2((label_w + 12.0).max(44.0), 40.0);
    let (rect, resp) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let c = if enabled {
            design.tool_face(ui, rect, &resp, false)
        } else {
            rgba_color(design.tokens.color.text.disabled)
        };
        ui.painter().text(
            pos2(rect.center().x, rect.top() + 13.0),
            Align2::CENTER_CENTER,
            icon,
            FontId::proportional(crate::icons::SIZE_TOOLBAR),
            c,
        );
        ui.painter().text(
            pos2(rect.center().x, rect.bottom() - 9.0),
            Align2::CENTER_CENTER,
            label,
            font,
            if enabled { p.text_muted } else { c },
        );
    }
    resp
}

/// Segmented control (e.g. Format panel tabs "Style | Map"). Returns true when changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let touch_allowed = touch_activation_allowed(ui.ctx());
    let design = Design::of(ui.ctx());
    let p = design.palette;
    let t = &design.tokens;
    let mut changed = false;
    let height = t.size.control.md + t.space.gap.row;
    let width = ui.available_width().max(4.0);
    let font = TextStyle::Body.resolve(ui.style());
    let widths: Vec<_> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), p.text)
                .size()
                .x
                .ceil()
                + 2.0 * t.space.gap.inline
        })
        .collect();
    let needed = widths.iter().sum::<f32>();
    let count = widths.len().max(1);
    // Share spare room instead of forcing every tab to be as wide as the longest label.
    let columns = if needed <= width - 4.0 {
        count
    } else {
        count.div_ceil(2)
    };
    let rows = options.len().div_ceil(columns).max(1);
    let (outer, outer_resp) =
        ui.allocate_exact_size(vec2(width, height * rows as f32), Sense::hover());
    ui.painter()
        .rect_filled(outer, CornerRadius::same(Tokens::RADIUS_M), p.surface_alt);
    let room = width - 4.0;
    let mut left = outer.left() + 2.0;
    let segment_widths = widths.chunks(columns).flat_map(|row| {
        let least = (room / row.len() as f32).min(Tokens::ICON_BUTTON);
        let units: Vec<_> = row
            .iter()
            .map(|&ideal| ShrinkUnit {
                ideal: ideal.max(least),
                least,
            })
            .collect();
        let widths = shrink_widths(&units, 0.0, room, ShrinkOrder::Even);
        let extra = (room - widths.iter().sum::<f32>()).max(0.0) / row.len() as f32;
        widths.into_iter().map(move |width| width + extra)
    });
    for (i, ((opt, label), seg_w)) in options.iter().zip(segment_widths).enumerate() {
        let row = i / columns;
        if i % columns == 0 {
            left = outer.left() + 2.0;
        }
        let r = egui::Rect::from_min_size(
            pos2(left, outer.top() + 2.0 + row as f32 * height),
            vec2(seg_w, height - 4.0),
        );
        left = r.right();
        let r = r.round_to_pixels(ui.pixels_per_point());
        let resp = ui.interact(r, outer_resp.id.with(("seg", i)), Sense::click());
        let selected = *value == *opt;
        resp.widget_info(|| WidgetInfo::selected(Role::Tab, ui.is_enabled(), selected, *label));
        let ink = design.tool_face(ui, r, &resp, selected);
        let color = if selected || !resp.enabled() {
            ink
        } else {
            p.text_muted
        };
        let text = egui::WidgetText::from(egui::RichText::new(*label).font(font.clone()))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                (r.width() - 8.0).max(0.0),
                egui::TextStyle::Button,
            );
        if text.elided {
            resp.clone().on_hover_text(*label);
        }
        ui.painter()
            .with_clip_rect(ui.clip_rect().intersect(r))
            .galley(r.center() - text.size() / 2.0, text, color);
        if touch_allowed && resp.clicked() && !selected {
            *value = *opt;
            changed = true;
        }
    }
    changed
}

/// A Craft switch with Thinoda's touch-cancellation guard.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let touch_allowed = touch_activation_allowed(ui.ctx());
    let design = Design::of(ui.ctx());
    let p = design.palette;
    let t = &design.tokens;
    let height = t.size.icon.md;
    let width = 2.0 * height;
    let (target, mut resp) = ui.allocate_exact_size(vec2(width, t.size.control.md), Sense::click());
    let rect = egui::Rect::from_center_size(target.center(), vec2(width, height));
    if touch_allowed && resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let value = *on;
    resp.widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), value, label));
    if ui.is_rect_visible(rect) {
        let at = ui.ctx().animate_bool_with_time(
            resp.id,
            *on,
            ui.style()
                .animation_time
                .min(t.motion.hover.millis as f32 / 1000.0),
        );
        let edge = p.control_border.mix(p.selection_edge(), at);
        let radius = UiTokens::corner(t.shape.radius.pill);
        paint::surface(
            ui,
            rect,
            radius,
            Corners::All,
            p.surface_alt.mix(p.selection_edge(), at),
            SurfaceEdge::Border(Stroke::new(t.stroke.thin, edge)),
        );
        let r = height * 0.5;
        let x = egui::lerp((rect.left() + r)..=(rect.right() - r), at);
        ui.painter().circle_filled(
            pos2(x, rect.center().y),
            r - t.space.gap.tight,
            p.text_muted.mix(p.surface, at),
        );
        if resp.has_focus() && ui.is_enabled() {
            design.focus_ring(ui, target, radius);
        }
    }
    resp
}

fn property<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> (egui::Id, R) {
    let p = Palette::of_ui(ui);
    let caption = egui::RichText::new(label).color(p.text_muted);
    let label_width = ui
        .painter()
        .layout_no_wrap(
            label.to_owned(),
            egui::TextStyle::Body.resolve(ui.style()),
            p.text,
        )
        .size()
        .x;
    let control = |ui: &mut Ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add)
            .inner
    };
    if label_width + ui.spacing().item_spacing.x + 130.0 > ui.available_width() {
        let id = ui.add(egui::Label::new(caption).wrap()).id;
        (id, ui.horizontal(control).inner)
    } else {
        ui.horizontal(|ui| (ui.label(caption).id, control(ui)))
            .inner
    }
}

/// A labelled row, stacking the caption above the control when space runs out.
pub fn property_row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    property(ui, label, add).1
}

/// Like [`property_row`] for a single input control: the label becomes the control's
/// accessible name (screen readers, UI tests).
pub fn property_field(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let (id, field) = property(ui, label, add);
    field.labelled_by(id)
}

/// A collapsible section with a heading (used in side panels).
pub fn section<R>(
    ui: &mut Ui,
    title: &str,
    default_open: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let p = Palette::of_ui(ui);
    egui::CollapsingHeader::new(egui::RichText::new(title).strong().size(14.0).color(p.text))
        .default_open(default_open)
        .show(ui, add)
        .body_returned
}

/// A titled, always-expanded settings page section (no disclosure toggle).
pub fn page_section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    section_heading(ui, title);
    ui.vertical(add).inner
}

/// A local heading and a trailing rule, without another enclosing panel.
pub fn section_heading(ui: &mut Ui, title: &str) {
    let design = Design::of(ui.ctx());
    ui.add_space(design.tokens.space.gap.row);
    ui.horizontal(|ui| {
        let title = ui.add(egui::Label::new(egui::RichText::new(title).strong().heading()).wrap());
        if ui.available_width() > Tokens::SPACE_L {
            let y = title.rect.center().y;
            design.divider(
                ui,
                pos2(ui.cursor().left(), y),
                pos2(ui.max_rect().right(), y),
            );
        }
    });
}

/// Keep panel dismissal outside the scrollable controls, even for long titles.
pub fn panel_header(ui: &mut Ui, title: &str, close: &str) -> bool {
    let width = (ui.available_width() - Tokens::ICON_BUTTON - ui.spacing().item_spacing.x).max(1.0);
    ui.horizontal(|ui| {
        ui.add_sized(
            vec2(width, Tokens::ICON_BUTTON),
            egui::Label::new(egui::RichText::new(title).heading().strong())
                .truncate()
                .halign(egui::Align::Min),
        )
        .on_hover_text(title);
        icon_button(ui, crate::icons::CLOSE, close, false).clicked()
            && touch_activation_allowed(ui.ctx())
    })
    .inner
}

/// A row of color swatches, including the current color if it is not a preset.
/// Returns the clicked color.
pub fn color_swatches(
    ui: &mut Ui,
    colors: &[Color32],
    selected: Option<Color32>,
) -> Option<Color32> {
    let design = Design::of(ui.ctx());
    let p = design.palette;
    let mut picked = None;
    ui.vertical(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let custom = selected.filter(|c| !colors.contains(c));
            for c in custom.into_iter().chain(colors.iter().copied()) {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                let resp = ui.interact(
                    rect,
                    ui.unique_id().with(("color-swatch", c)),
                    Sense::click(),
                );
                let is_sel = selected == Some(c);
                let label = format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
                resp.widget_info(|| {
                    WidgetInfo::selected(Role::ColorWell, ui.is_enabled(), is_sel, &label)
                });
                let radius = UiTokens::corner(design.tokens.shape.radius.sm);
                let stroke = if is_sel {
                    Stroke::new(design.tokens.stroke.thick, p.selection_edge())
                } else if resp.hovered() {
                    Stroke::new(design.tokens.stroke.thin, p.text_muted)
                } else {
                    Stroke::new(design.tokens.stroke.thin, p.border)
                };
                ui.painter().rect_filled(rect.shrink(2.0), radius, c);
                ui.painter()
                    .rect_stroke(rect.shrink(1.0), radius, stroke, StrokeKind::Inside);
                if resp.has_focus() && ui.is_enabled() {
                    design.focus_ring(ui, rect, radius);
                }
                if is_sel {
                    let contrast = ink_on(c);
                    ui.painter().line_segment(
                        [rect.min + vec2(5.0, 10.0), rect.min + vec2(9.0, 14.0)],
                        Stroke::new(2.0, contrast),
                    );
                    ui.painter().line_segment(
                        [rect.min + vec2(9.0, 14.0), rect.min + vec2(15.0, 6.0)],
                        Stroke::new(2.0, contrast),
                    );
                }
                if touch_activation_allowed(ui.ctx()) && resp.on_hover_text(label).clicked() {
                    picked = Some(c);
                }
            }
        });
        if let Some(c) = selected {
            let hex = if c.a() == 255 {
                format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
            } else {
                format!("#{:02X}{:02X}{:02X}{:02X}", c.r(), c.g(), c.b(), c.a())
            };
            ui.label(egui::RichText::new(hex).small().color(p.text_muted));
        }
    });
    picked
}

/// A small pill/chip for labels and tags.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let design = Design::of(ui.ctx());
    let ink = ink_on(color);
    let font = TextStyle::Small.resolve(ui.style());
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font, ink));
    let size = galley.size() + vec2(2.0, 1.0) * design.tokens.space.pad.chip;
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, resp.enabled(), text));
    let radius = UiTokens::corner(design.tokens.shape.radius.pill);
    paint::surface(ui, rect, radius, Corners::All, color, SurfaceEdge::None);
    if resp.enabled() && resp.has_focus() {
        design.focus_ring(ui, rect, radius);
    }
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, ink);
    resp
}

/// A rounded search field with a leading magnifier glyph.
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let has_icon = crate::fonts::ensure_icon_symbol(ui.ctx(), crate::icons::SEARCH);
    let design = Design::of(ui.ctx());
    let p = design.palette;
    let radius = UiTokens::corner(design.tokens.shape.radius.control);
    let field = Frame::new()
        .fill(p.surface_alt)
        .corner_radius(radius)
        .inner_margin(ui.spacing().button_padding)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if has_icon {
                    ui.label(
                        egui::RichText::new(crate::icons::SEARCH)
                            .font(FontId::proportional(crate::icons::SIZE_SMALL))
                            .color(p.text_muted),
                    );
                }
                ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text(hint)
                        .align(Align2::LEFT_CENTER)
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY),
                )
                .accessible_name(hint)
            })
            .inner
        });
    if field.inner.has_focus() {
        design.focus_ring(ui, field.response.rect, radius);
    } else {
        ui.painter().rect_stroke(
            field.response.rect,
            radius,
            Stroke::new(design.tokens.stroke.thin, p.control_border),
            StrokeKind::Inside,
        );
    }
    field.inner
}

/// A raised card frame (floating toolbars, popovers).
pub fn card(ui: &Ui) -> Frame {
    let design = Design::of(ui.ctx());
    let p = design.palette;
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(design.tokens.stroke.thin, p.border))
        .corner_radius(UiTokens::corner(design.tokens.shape.radius.surface))
        .inner_margin(Margin::symmetric(
            design.tokens.space.gap.inline as i8,
            Tokens::SPACE_S as i8,
        ))
        .shadow(ui.visuals().popup_shadow)
}

/// Muted caption text.
pub fn caption(ui: &mut Ui, text: impl Into<String>) -> Response {
    let p = Palette::of_ui(ui);
    ui.label(egui::RichText::new(text.into()).small().color(p.text_muted))
}

/// A thin vertical divider for toolbars.
pub fn vdivider(ui: &mut Ui) {
    let design = Design::of(ui.ctx());
    let (rect, _) =
        ui.allocate_exact_size(vec2(9.0, design.tokens.size.control.sm), Sense::hover());
    design.divider(ui, rect.center_top(), rect.center_bottom());
}

const ACTION_HEIGHT: f32 = 32.0;

fn action_min_size(ui: &Ui) -> Vec2 {
    // Leave room for a pair of short actions even at high display scale.
    // Measure the whole row, not the space left after the first button.
    let pair_width = ui.max_rect().width() - ui.spacing().item_spacing.x;
    vec2((pair_width * 0.5).clamp(0.0, 80.0), ACTION_HEIGHT)
}

fn action(ui: &Ui, text: egui::RichText, variant: Variant) -> egui::Button<'static> {
    let design = Design::of(ui.ctx());
    let look = variant.resolve(&design.tokens);
    let mut button = egui::Button::new(text.color(rgba_color(look.text.rest)))
        .corner_radius(UiTokens::corner(design.tokens.shape.radius.button))
        .min_size(action_min_size(ui))
        .wrap();
    if let Some(edge) = look.edge {
        button = button.stroke(Stroke::new(
            design.tokens.stroke.thin,
            rgba_color(edge.rest),
        ));
    } else {
        button = button.fill(rgba_color(look.fill.rest));
    }
    button
}

/// The same primary action is used by dialogs and the Projects screen.
pub fn primary(ui: &Ui, text: impl Into<egui::RichText>) -> egui::Button<'static> {
    action(ui, text.into().strong(), Variant::PRIMARY)
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(primary(ui, text))
}

/// Destructive actions should not compete with the safe primary action.
pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(action(
        ui,
        text.into(),
        Variant::look(Emphasis::Outline, Tone::Bad),
    ))
}

/// Secondary button.
pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(action(ui, text.into(), Variant::SECONDARY))
}

/// Reserve actual translated button widths before drawing a scrollable form.
pub fn action_row_height(ui: &Ui, labels: &[&str]) -> f32 {
    let width = ui.available_width().max(1.0);
    let spacing = ui.spacing().item_spacing;
    let padding = ui.spacing().button_padding * 2.0;
    let mut height = 0.0;
    let mut row_width = 0.0;
    let mut row_height = 0.0_f32;
    for &label in labels {
        let text = egui::WidgetText::from(label).into_galley(
            ui,
            Some(egui::TextWrapMode::Wrap),
            (width - padding.x).max(1.0),
            egui::TextStyle::Button,
        );
        let size = (text.size() + padding)
            .max(ui.spacing().interact_size)
            .max(action_min_size(ui));
        if row_width > 0.0 && row_width + spacing.x + size.x > width {
            height += row_height + spacing.y;
            row_width = 0.0;
            row_height = 0.0;
        }
        if row_width > 0.0 {
            row_width += spacing.x;
        }
        row_width += size.x;
        row_height = row_height.max(size.y);
    }
    height + row_height
}

pub fn action_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ACTION_HEIGHT),
        egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
        add,
    )
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Tab {
        Style,
        Map,
    }

    #[test]
    fn preview_card_exposes_selection_and_consumes_keyboard_activation() {
        use egui_kittest::kittest::NodeT;
        for key in [egui::Key::Enter, egui::Key::Space] {
            let mut h = Harness::new_ui_state(
                move |ui, state: &mut (bool, bool, bool)| {
                    ui.add_enabled_ui(state.0, |ui| {
                        let (_, activated) = preview_card(
                            ui,
                            "Example preview",
                            state.1,
                            120.0,
                            72.0,
                            |ui, rect| {
                                ui.painter().rect_filled(rect, 4, Color32::BLUE);
                            },
                        );
                        if activated {
                            state.1 = true;
                        }
                    });
                    if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key)) {
                        state.2 = true;
                    }
                },
                (true, false, false),
            );
            h.get_by_role_and_label(Role::Button, "Example preview")
                .focus();
            h.run_steps(2);
            h.key_press(key);
            h.run_steps(3);
            assert!(h.state().1);
            assert!(!h.state().2);
            assert_eq!(
                h.get_by_role_and_label(Role::Button, "Example preview")
                    .accesskit_node()
                    .toggled(),
                Some(egui::accesskit::Toggled::True)
            );
            h.state_mut().0 = false;
            h.state_mut().1 = false;
            h.run_steps(2);
            h.key_press(key);
            h.run_steps(2);
            assert!(!h.state().1);
        }
    }

    #[test]
    fn segmented_switches_tab() {
        let mut tab = Tab::Style;
        let mut harness = Harness::new_ui_state(
            |ui, tab: &mut Tab| {
                segmented(ui, tab, &[(Tab::Style, "Style"), (Tab::Map, "Map")]);
            },
            tab,
        );
        harness.get_by_label("Map").click();
        harness.run();
        tab = *harness.state();
        assert_eq!(tab, Tab::Map);
    }

    #[test]
    fn wrapped_segments_give_longer_labels_more_room_without_moving_the_click_target() {
        let mut h = Harness::builder()
            .with_size(vec2(194.0, 120.0))
            .build_ui_state(
                |ui, selected: &mut u8| {
                    segmented(
                        ui,
                        selected,
                        &[(0, "A"), (1, "Document properties"), (2, "Map settings")],
                    );
                },
                0,
            );
        h.run_steps(3);
        let short = h.get_by_role_and_label(Role::Tab, "A").rect();
        let long = h
            .get_by_role_and_label(Role::Tab, "Document properties")
            .rect();
        let next = h.get_by_role_and_label(Role::Tab, "Map settings").rect();
        assert!(short.right() <= long.left() && short.width() < long.width());
        assert!(long.bottom() <= next.top());
        assert_eq!(next.x_range(), short.union(long).x_range());
        h.get_by_role_and_label(Role::Tab, "Document properties")
            .click();
        h.run_steps(2);
        assert_eq!(*h.state(), 1);
        assert_eq!(
            h.get_by_role_and_label(Role::Tab, "Document properties")
                .rect(),
            long
        );
    }

    #[test]
    fn toggle_flips() {
        let mut harness = Harness::new_ui_state(
            |ui, on: &mut bool| {
                toggle(ui, on, "Rainbow");
            },
            false,
        );
        harness.get_by_label("Rainbow").click();
        harness.run();
        assert!(*harness.state());
    }

    #[test]
    fn settings_controls_expose_focus_and_disabled_state() {
        use egui_kittest::kittest::NodeT;
        for switch in [false, true] {
            for dark in [false, true] {
                for key in [egui::Key::Enter, egui::Key::Space] {
                    let mut h = Harness::new_ui_state(
                        move |ui, state: &mut (bool, bool, Tab, usize)| {
                            ui.ctx().set_visuals(if dark {
                                egui::Visuals::dark()
                            } else {
                                egui::Visuals::light()
                            });
                            ui.add_enabled_ui(state.0, |ui| {
                                let changed = if switch {
                                    toggle(ui, &mut state.1, "Rainbow").changed()
                                } else {
                                    segmented(
                                        ui,
                                        &mut state.2,
                                        &[(Tab::Style, "Style"), (Tab::Map, "Map")],
                                    )
                                };
                                state.3 += usize::from(changed);
                            });
                        },
                        (true, false, Tab::Style, 0),
                    );
                    h.run_steps(2);
                    let (role, label) = if switch {
                        (Role::Switch, "Rainbow")
                    } else {
                        (Role::Tab, "Map")
                    };
                    h.get_by_role_and_label(role, label).focus();
                    h.run_steps(2);
                    let node = h.get_by_role_and_label(role, label);
                    assert!(node.is_focused());
                    let rect = node.rect();
                    assert!(
                        h.output().shapes.iter().any(|shape| {
                            matches!(&shape.shape, egui::Shape::Rect(shape)
                            if shape.rect == rect && shape.stroke.width >= 2.0
                                && shape.stroke.color != Color32::TRANSPARENT)
                        }),
                        "Settings controls need a visible focus indicator"
                    );
                    h.key_press(key);
                    h.run_steps(3);
                    assert_eq!(h.state().3, 1);
                    if switch {
                        assert!(h.state().1);
                    } else {
                        assert_eq!(h.state().2, Tab::Map);
                    }
                    h.state_mut().0 = false;
                    h.run_steps(2);
                    assert!(
                        h.get_by_role_and_label(role, label)
                            .accesskit_node()
                            .is_disabled()
                    );
                    h.key_press(key);
                    h.run_steps(2);
                    assert_eq!(h.state().3, 1);
                }
            }
        }
    }

    #[test]
    fn swatch_pick() {
        let mut harness = Harness::new_ui_state(
            |ui, c: &mut Option<Color32>| {
                if let Some(x) = color_swatches(ui, &[Color32::RED, Color32::BLUE], *c) {
                    *c = Some(x);
                }
            },
            None,
        );
        harness.get_by_label("#0000FF").click();
        harness.run();
        assert_eq!(*harness.state(), Some(Color32::BLUE));
    }

    #[test]
    fn adjacent_swatch_rows_edit_only_their_own_color() {
        for dark in [false, true] {
            let mut h = Harness::new_ui_state(
                move |ui, colors: &mut [Option<Color32>; 2]| {
                    ui.ctx().set_visuals(if dark {
                        egui::Visuals::dark()
                    } else {
                        egui::Visuals::light()
                    });
                    for (label, color) in ["Fill", "Border"].into_iter().zip(colors) {
                        property_row(ui, label, |ui| {
                            if let Some(picked) =
                                color_swatches(ui, &[Color32::RED, Color32::BLUE], *color)
                            {
                                *color = Some(picked);
                            }
                        });
                    }
                },
                [Some(Color32::RED), Some(Color32::RED)],
            );
            h.run_steps(3);
            assert_eq!(
                h.query_all_by_role_and_label(Role::ColorWell, "#0000FF")
                    .count(),
                2,
                "Fill and Border must expose separate swatches"
            );
            h.query_all_by_role_and_label(Role::ColorWell, "#0000FF")
                .next()
                .unwrap()
                .click();
            h.run_steps(3);
            assert_eq!(*h.state(), [Some(Color32::BLUE), Some(Color32::RED)]);
            h.query_all_by_role_and_label(Role::ColorWell, "#0000FF")
                .nth(1)
                .unwrap()
                .click();
            h.run_steps(3);
            assert_eq!(*h.state(), [Some(Color32::BLUE), Some(Color32::BLUE)]);
        }
    }

    #[test]
    fn swatches_keep_visible_keyboard_focus_when_custom_color_disappears() {
        use egui_kittest::kittest::NodeT;
        for dark in [false, true] {
            for key in [egui::Key::Enter, egui::Key::Space] {
                let custom = Color32::from_rgb(0x12, 0x34, 0x56);
                let mut h = Harness::new_ui_state(
                    move |ui, state: &mut (bool, Option<Color32>, usize)| {
                        ui.ctx().set_visuals(if dark {
                            egui::Visuals::dark()
                        } else {
                            egui::Visuals::light()
                        });
                        ui.add_enabled_ui(state.0, |ui| {
                            if let Some(color) =
                                color_swatches(ui, &[Color32::RED, Color32::BLUE], state.1)
                            {
                                state.1 = Some(color);
                                state.2 += 1;
                            }
                        });
                    },
                    (true, Some(custom), 0),
                );
                h.run_steps(2);
                for label in ["#123456", "#FF0000", "#0000FF"] {
                    h.key_press(egui::Key::Tab);
                    h.run_steps(2);
                    let node = h.get_by_role_and_label(Role::ColorWell, label);
                    assert!(node.is_focused(), "Tab should reach {label}");
                    let rect = node.rect();
                    assert!(
                        h.output().shapes.iter().any(|shape| {
                            matches!(&shape.shape, egui::Shape::Rect(shape)
                            if shape.rect == rect && shape.stroke.width >= 2.0
                                && shape.stroke.color != Color32::TRANSPARENT)
                        }),
                        "Color swatches need a distinct keyboard-focus outline"
                    );
                }
                h.key_press(key);
                h.run_steps(3);
                assert_eq!(h.state().1, Some(Color32::BLUE));
                assert_eq!(h.state().2, 1);
                assert!(
                    h.query_by_role_and_label(Role::ColorWell, "#123456")
                        .is_none()
                );
                assert!(
                    h.get_by_role_and_label(Role::ColorWell, "#0000FF")
                        .is_focused(),
                    "Removing the custom swatch must not move focus off the chosen preset"
                );
                h.state_mut().0 = false;
                h.run_steps(2);
                assert!(
                    h.get_by_role_and_label(Role::ColorWell, "#0000FF")
                        .accesskit_node()
                        .is_disabled()
                );
                h.key_press(key);
                h.run_steps(2);
                assert_eq!(h.state().2, 1);
            }
        }
    }

    #[test]
    fn swatches_show_and_refresh_colors_outside_the_palette() {
        use egui_kittest::kittest::NodeT;
        let mut h = Harness::new_ui_state(
            |ui, c: &mut Option<Color32>| {
                color_swatches(ui, &[Color32::RED, Color32::BLUE], *c);
            },
            Some(Color32::from_rgb(0xFF, 0xA3, 0x66)),
        );
        assert_eq!(
            h.get_by_role_and_label(Role::ColorWell, "#FFA366")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        h.get_by_role_and_label(Role::Label, "#FFA366");
        *h.state_mut() = Some(Color32::from_rgb(0x12, 0x34, 0x56));
        h.run_steps(3);
        assert!(
            h.query_by_role_and_label(Role::ColorWell, "#FFA366")
                .is_none()
        );
        assert_eq!(
            h.get_by_role_and_label(Role::ColorWell, "#123456")
                .accesskit_node()
                .toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        *h.state_mut() = Some(Color32::BLUE);
        h.run_steps(3);
        assert_eq!(
            h.query_all_by_role_and_label(Role::ColorWell, "#0000FF")
                .count(),
            1
        );
        *h.state_mut() = None;
        h.run_steps(3);
        assert!(
            h.query_by_role_and_label(Role::ColorWell, "#123456")
                .is_none()
        );
    }

    #[test]
    fn icon_button_clicks() {
        let mut harness = Harness::new_ui_state(
            |ui, n: &mut u32| {
                if icon_button(ui, crate::icons::UNDO, "Undo", false).clicked() {
                    *n += 1;
                }
            },
            0,
        );
        harness.get_by_label("Undo").click();
        harness.run();
        assert_eq!(*harness.state(), 1);
    }

    #[test]
    fn toolbar_controls_show_focus_and_activate_once_from_the_keyboard() {
        use egui_kittest::kittest::NodeT;
        for captioned in [false, true] {
            for dark in [false, true] {
                for selected in [false, true] {
                    for key in [egui::Key::Enter, egui::Key::Space] {
                        let mut h = Harness::new_ui_state(
                            move |ui, state: &mut (bool, u32)| {
                                ui.ctx().set_visuals(if dark {
                                    egui::Visuals::dark()
                                } else {
                                    egui::Visuals::light()
                                });
                                ui.add_enabled_ui(state.0, |ui| {
                                    let response = if captioned {
                                        toolbar_button(ui, crate::icons::UNDO, "Undo", true)
                                    } else {
                                        icon_button(ui, crate::icons::UNDO, "Undo", selected)
                                    };
                                    if response.clicked() {
                                        state.1 += 1;
                                    }
                                });
                            },
                            (true, 0),
                        );
                        h.run_steps(2);
                        h.key_press(egui::Key::Tab);
                        h.run_steps(2);
                        let node = h.get_by_role_and_label(Role::Button, "Undo");
                        assert!(node.is_focused());
                        let rect = node.rect();
                        assert!(
                            h.output().shapes.iter().any(|shape| {
                                matches!(&shape.shape, egui::Shape::Rect(shape)
                                if shape.rect == rect && shape.stroke.width >= 2.0
                                    && shape.stroke.color != Color32::TRANSPARENT)
                            }),
                            "Focused toolbar control needs a visible outline"
                        );
                        h.key_press(key);
                        h.run_steps(3);
                        assert_eq!(h.state().1, 1);
                        h.state_mut().0 = false;
                        h.run_steps(2);
                        assert!(h.get_by_label("Undo").accesskit_node().is_disabled());
                        h.key_press(key);
                        h.run_steps(3);
                        assert_eq!(h.state().1, 1, "Disabled control must not activate");
                    }
                }
            }
        }
    }

    #[test]
    fn search_field_has_a_resolvable_accessible_name() {
        let mut harness = Harness::new_ui_state(
            |ui, query: &mut String| {
                search_field(ui, query, "Search topics");
            },
            String::new(),
        );
        harness.get_by_label("Search topics").click();
        harness.run();
        harness.get_by_label("Search topics").type_text("roadmap");
        harness.run();
        assert_eq!(harness.state(), "roadmap");
    }

    #[test]
    fn search_icon_and_hint_or_query_share_a_vertical_center() {
        fn text_rect(shapes: &[egui::epaint::ClippedShape], text: &str) -> egui::Rect {
            fn find(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
                match shape {
                    egui::Shape::Text(shape) if shape.galley.text() == text => {
                        Some(egui::Rect::from_min_size(shape.pos, shape.galley.size()))
                    }
                    egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, text)),
                    _ => None,
                }
            }
            shapes
                .iter()
                .find_map(|shape| find(&shape.shape, text))
                .unwrap()
        }

        for dark in [false, true] {
            for height in [26.0, 40.0] {
                for hint in ["Search", "Suchen", "Rechercher"] {
                    for query in ["", "roadmap"] {
                        let mut h = Harness::new_ui_state(
                            |ui, query: &mut String| {
                                ui.ctx().set_visuals(if dark {
                                    egui::Visuals::dark()
                                } else {
                                    egui::Visuals::light()
                                });
                                ui.spacing_mut().interact_size.y = height;
                                search_field(ui, query, hint);
                            },
                            query.to_owned(),
                        );
                        h.run_steps(3);
                        let icon = text_rect(&h.output().shapes, crate::icons::SEARCH);
                        let text = text_rect(
                            &h.output().shapes,
                            if query.is_empty() { hint } else { query },
                        );
                        assert!(
                            (icon.center().y - text.center().y).abs() <= 1.0,
                            "dark={dark}, height={height}, hint={hint}, query={query}: {icon:?} vs {text:?}"
                        );
                    }
                }
            }
        }
    }
}
