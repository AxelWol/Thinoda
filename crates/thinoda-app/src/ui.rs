//! All app chrome: top bar, format panel, sheet tabs, status bar, outliner, home screen, dialogs.

use egui::{
    Align, Color32, Context, CornerRadius, Key, Layout, Margin, Modifiers, RichText, Sense,
    TextEdit, Ui, vec2,
};
use thinoda_canvas::{
    Action, BoardTool, CardTitleFormat, CardTitleStyle, MapCanvas, MapView, ObjectSelection,
    format_menu::{self, Section as ContextSection},
};
use thinoda_core::numbering::{NumberFormat, Numbering};
use thinoda_core::{
    CardKind, Color, LineShape, Structure, TextAlign, TopicId, TopicShape, TopicStyle, markers,
    templates, theme::Theme,
};
use thinoda_platform::settings::{Language, ThemeMode as SettingsTheme};
use thinoda_ui::{
    Dialog, DialogButton, Palette, Tokens, confirm_dialog_with_labels as confirm_dialog, icons,
    widgets,
};

use crate::{
    app::{
        CenterMode, CloseIntent, Cmd, EXPORT_MENU, FocusField, FormatTab, SettingsTab,
        SidebarFamily, ThinodaApp,
    },
    context_menus::CtxEntry,
    i18n::{self, t},
    quick_styles::{StyleColor, StyleTargets},
};

mod outliner;
mod studio;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) use outliner::outliner_ribbon_height;
pub(crate) use studio::StudioHome;

type StyleChange = (&'static str, Box<dyn Fn(&mut TopicStyle)>);
type StyleToggle = fn(&mut TopicStyle, bool);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CardTextTarget {
    document: String,
    instance: u64,
    sheet: usize,
    root: TopicId,
    topic: TopicId,
    revision: u64,
}

#[derive(Clone, Copy)]
struct CardTitleRestore {
    instance: u64,
    sheet: usize,
    root: TopicId,
    topic: TopicId,
    serial: u64,
    frame: u64,
}

#[derive(Clone)]
struct CardTextFocusAfterEditor {
    target: CardTextTarget,
    serial: u64,
    control: egui::Id,
    frame: u64,
}

#[derive(Clone)]
struct DeferredCardTextCommand {
    instance: u64,
    sheet: usize,
    root: TopicId,
    command: CapturedCardTextCommand,
}

#[derive(Clone)]
enum CapturedCardTextCommand {
    Command(Cmd),
    CloseTab(Option<(u64, egui::ViewportId)>),
}

#[derive(Clone)]
struct DeferredCardTextOperation {
    origin: egui::ViewportId,
    not_before_root_frame: u64,
    action: DeferredCardTextAction,
}

// A command is already ordered in the current input batch; an asynchronous
// result must wait for input queued before it arrived.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardOpenOrder {
    CurrentInput,
    AfterQueuedInput,
}

#[derive(Clone)]
enum DeferredCardTextAction {
    Open {
        path: std::path::PathBuf,
        target_instance: Option<u64>,
        order: CardOpenOrder,
    },
    SaveAll,
    Command {
        instance: u64,
        sheet: usize,
        root: TopicId,
        command: CapturedCardTextCommand,
    },
}

#[derive(Clone, Default)]
struct DeferredCardTextInput {
    events: Vec<egui::Event>,
    close_after_frame: Option<u64>,
}

pub(crate) struct CardTextInputPlugin;

impl egui::Plugin for CardTextInputPlugin {
    fn debug_name(&self) -> &'static str {
        "card text input ordering"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        prepare_card_text_input(ctx, input);
    }
}

enum CardTextChange {
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Strikethrough(bool),
    Align(TextAlign),
    Family(Option<String>),
    Size(f32),
    Color(Option<Color>),
}

impl CardTextChange {
    fn label(&self) -> &'static str {
        match self {
            Self::Bold(_) | Self::Italic(_) | Self::Underline(_) | Self::Strikethrough(_) => {
                "Text Style"
            }
            Self::Align(_) => "Align",
            Self::Family(_) => "Font Family",
            Self::Size(_) => "Font Size",
            Self::Color(_) => "Text Color",
        }
    }

    fn apply(&self, style: &mut TopicStyle) {
        match self {
            Self::Bold(value) => style.bold = Some(*value),
            Self::Italic(value) => style.italic = Some(*value),
            Self::Underline(value) => style.underline = Some(*value),
            Self::Strikethrough(value) => style.strikethrough = Some(*value),
            Self::Align(value) => style.align = Some(*value),
            Self::Family(value) => style.font_family = value.clone(),
            Self::Size(value) => style.font_size = Some(*value),
            Self::Color(value) => style.text_color = *value,
        }
    }

    fn clear_override(&self, style: &mut thinoda_core::InlineTextStyle) {
        match self {
            Self::Bold(_) => style.bold = None,
            Self::Italic(_) => style.italic = None,
            Self::Underline(_) => style.underline = None,
            Self::Strikethrough(_) => style.strikethrough = None,
            Self::Family(_) => style.font_family = None,
            Self::Size(_) => style.font_size = None,
            Self::Color(_) => style.color = None,
            Self::Align(_) => {}
        }
    }
}

fn card_text_slot(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("thinoda_card_text_target", viewport))
}

fn card_text_input_is_action(event: &egui::Event) -> bool {
    !matches!(
        event,
        egui::Event::ModifiersChanged(_)
            | egui::Event::PointerMoved(_)
            | egui::Event::Key { pressed: false, .. }
            | egui::Event::Key {
                key: Key::AltLeft
                    | Key::AltRight
                    | Key::ControlLeft
                    | Key::ControlRight
                    | Key::ShiftLeft
                    | Key::ShiftRight
                    | Key::SuperLeft
                    | Key::SuperRight,
                ..
            }
    )
}

fn card_text_input_is_keyboard_action(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Text(_)
            | egui::Event::Paste(_)
            | egui::Event::Cut
            | egui::Event::Copy
            | egui::Event::Ime(_)
            | egui::Event::Key { pressed: true, .. }
    ) && card_text_input_is_action(event)
}

fn card_text_pointer_packet(events: &[egui::Event], index: usize) -> (usize, usize) {
    let companion = |event: &egui::Event| {
        matches!(
            event,
            egui::Event::Touch { .. }
                | egui::Event::PointerMoved(_)
                | egui::Event::PointerGone
                | egui::Event::MouseMoved(_)
        )
    };
    let mut start = index;
    while start > 0 && companion(&events[start - 1]) {
        start -= 1;
    }
    let mut end = index + 1;
    while end < events.len() && companion(&events[end]) {
        end += 1;
    }
    (start, end)
}

fn card_text_shortcut_start(events: &[egui::Event], index: usize, modifiers: Modifiers) -> usize {
    let mut start = index;
    while start > 0 {
        let part_of_chord = match &events[start - 1] {
            egui::Event::ModifiersChanged(current) => current.matches_exact(modifiers),
            egui::Event::Key {
                key, pressed: true, ..
            } => match key {
                Key::AltLeft | Key::AltRight => modifiers.alt,
                Key::ControlLeft | Key::ControlRight => modifiers.ctrl,
                Key::ShiftLeft | Key::ShiftRight => modifiers.shift,
                Key::SuperLeft | Key::SuperRight => modifiers.mac_cmd || modifiers.command,
                _ => false,
            },
            _ => false,
        };
        if !part_of_chord {
            break;
        }
        start -= 1;
    }
    start
}

fn card_text_input_split(events: &[egui::Event]) -> Option<usize> {
    for (index, event) in events.iter().enumerate() {
        let formatting_shortcut = matches!(
            event,
            egui::Event::Key {
                key: Key::F10,
                pressed: true,
                modifiers,
                ..
            } if modifiers.matches_logically(Modifiers::ALT)
        );
        let command_shortcut = matches!(
            event,
            egui::Event::Key {
                pressed: true,
                modifiers,
                ..
            } if (modifiers.command || modifiers.ctrl || modifiers.mac_cmd)
                && card_text_input_is_action(event)
        );
        let keyboard_transition = formatting_shortcut
            || command_shortcut
            || matches!(
                event,
                egui::Event::Key {
                    key: Key::Tab,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.matches_exact(Modifiers::NONE)
                    || modifiers.matches_exact(Modifiers::SHIFT)
            )
            || matches!(
                event,
                egui::Event::Key {
                    key: Key::Enter | Key::Escape,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.matches_exact(Modifiers::NONE)
            );
        let pointer_transition = matches!(event, egui::Event::PointerButton { .. });
        if keyboard_transition {
            if events[..index].iter().any(card_text_input_is_action) {
                let start = if let egui::Event::Key { modifiers, .. } = event
                    && (formatting_shortcut || command_shortcut)
                {
                    card_text_shortcut_start(events, index, *modifiers)
                } else {
                    index
                };
                return Some(start);
            }
            if events[index + 1..].iter().any(card_text_input_is_action) {
                return Some(index + 1);
            }
        } else if pointer_transition {
            let (start, end) = card_text_pointer_packet(events, index);
            if events[..start]
                .iter()
                .any(card_text_input_is_keyboard_action)
            {
                return Some(start);
            }
            if events[end..].iter().any(card_text_input_is_keyboard_action) {
                return Some(end);
            }
        }
    }
    None
}

fn card_text_input_needs_repaint(ctx: &Context, viewport: egui::ViewportId) -> bool {
    ctx.data(|data| {
        data.get_temp::<DeferredCardTextInput>(card_text_slot(viewport).with("deferred_input"))
            .is_some()
    })
}

fn card_text_input_in_scope(ctx: &Context, viewport: egui::ViewportId) -> bool {
    ctx.data(|data| {
        data.get_temp::<bool>(card_text_slot(viewport).with("input_scope"))
            .unwrap_or(false)
    })
}

pub(crate) fn card_text_input_has_pending_events(
    ctx: &Context,
    viewport: egui::ViewportId,
) -> bool {
    ctx.data(|data| {
        data.get_temp::<DeferredCardTextInput>(card_text_slot(viewport).with("deferred_input"))
            .is_some_and(|input| !input.events.is_empty())
    })
}

fn request_card_text_input_repaint(ctx: &Context, viewport: egui::ViewportId) {
    ctx.request_repaint_of(viewport);
    #[cfg(not(target_arch = "wasm32"))]
    {
        ctx.request_repaint_of(egui::ViewportId::ROOT);
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::RequestPaintWhileHidden,
        );
    }
}

pub(crate) fn take_synthetic_card_close(ctx: &Context) -> bool {
    let slot = card_text_slot(egui::ViewportId::ROOT).with("synthetic_close");
    ctx.data_mut(|data| {
        let synthetic = data.get_temp::<bool>(slot).unwrap_or(false);
        data.remove::<bool>(slot);
        synthetic
    })
}

pub(crate) fn authorize_synthetic_card_close(ctx: &Context) {
    ctx.data_mut(|data| {
        data.insert_temp(
            card_text_slot(egui::ViewportId::ROOT).with("authorized_close"),
            true,
        );
    });
}

fn prepare_card_text_input(ctx: &Context, input: &mut egui::RawInput) {
    let viewport = input.viewport_id;
    let slot = card_text_slot(viewport);
    if ctx.viewport_for(viewport, |state| state.output.num_completed_passes) == 0 {
        ctx.data_mut(|data| data.remove::<u64>(slot.with("after_editor")));
    }
    let eligible = card_text_input_in_scope(ctx, viewport);
    let pending =
        ctx.data(|data| data.get_temp::<DeferredCardTextInput>(slot.with("deferred_input")));
    if !eligible && pending.is_none() {
        return;
    }

    if ctx.viewport_for(viewport, |state| state.output.num_completed_passes) > 0 {
        return;
    }
    let frame = ctx.cumulative_frame_nr_for(viewport);
    let mut deferred = pending.unwrap_or_default();
    ctx.data_mut(|data| data.remove::<DeferredCardTextInput>(slot.with("deferred_input")));
    if !deferred.events.is_empty() {
        deferred.events.append(&mut input.events);
        input.events = std::mem::take(&mut deferred.events);
    }

    if eligible && let Some(split) = card_text_input_split(&input.events) {
        deferred.events = input.events.split_off(split);
    }

    let has_actions = input.events.iter().any(card_text_input_is_action);
    let close = input.viewport().close_requested();
    if close
        && (eligible || !deferred.events.is_empty() || deferred.close_after_frame.is_some())
        && (has_actions || !deferred.events.is_empty())
    {
        deferred.close_after_frame.get_or_insert(frame + 1);
        if let Some(viewport) = input.viewports.get_mut(&viewport) {
            viewport
                .events
                .retain(|event| *event != egui::ViewportEvent::Close);
        }
    }
    let child_has_pending_input = viewport == egui::ViewportId::ROOT
        && ctx.data(|data| {
            data.get_temp::<Vec<egui::ViewportId>>(slot.with("document_viewports"))
                .unwrap_or_default()
                .iter()
                .any(|child| {
                    data.get_temp::<DeferredCardTextInput>(
                        card_text_slot(*child).with("deferred_input"),
                    )
                    .is_some()
                })
        });
    let operations_pending = ctx.data(|data| {
        data.get_temp::<Vec<DeferredCardTextOperation>>(
            card_text_slot(egui::ViewportId::ROOT).with("deferred_operations"),
        )
        .is_some_and(|operations| {
            operations
                .iter()
                .any(|operation| viewport == egui::ViewportId::ROOT || operation.origin == viewport)
        })
    });
    if deferred
        .close_after_frame
        .is_some_and(|earliest| frame >= earliest)
        && !has_actions
        && deferred.events.is_empty()
        && !child_has_pending_input
        && !operations_pending
    {
        if let Some(viewport) = input.viewports.get_mut(&viewport)
            && !viewport.close_requested()
        {
            viewport.events.push(egui::ViewportEvent::Close);
        }
        deferred.close_after_frame = None;
        if viewport == egui::ViewportId::ROOT {
            ctx.data_mut(|data| data.insert_temp(slot.with("synthetic_close"), true));
        }
    }
    if !deferred.events.is_empty() || deferred.close_after_frame.is_some() {
        ctx.data_mut(|data| data.insert_temp(slot.with("deferred_input"), deferred));
        request_card_text_input_repaint(ctx, viewport);
    }
}

fn card_text_label() -> &'static str {
    t("Text formatting")
}

fn card_text_owned_icon(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    selected: bool,
    focus: bool,
    owned: &mut Vec<egui::Id>,
) -> bool {
    let (activated, id) = card_text_icon_response(ui, icon, label, selected, focus);
    owned.push(id);
    activated
}

fn card_text_icon_response(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    selected: bool,
    focus: bool,
) -> (bool, egui::Id) {
    let response = widgets::icon_button(ui, icon, label, selected);
    if focus {
        response.request_focus();
    }
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let keyboard = ui.is_enabled()
        && response.has_focus()
        && ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Enter)
                || input.consume_key(Modifiers::NONE, Key::Space)
        });
    (
        ui.is_enabled()
            && ((widgets::touch_activation_allowed(ui.ctx()) && response.clicked()) || keyboard),
        response.id,
    )
}

fn card_text_swatch(
    ui: &mut Ui,
    color: Color,
    selected: bool,
    label: &str,
    owned: &mut Vec<egui::Id>,
) -> bool {
    let value = from_color(color);
    let hex = if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color.r, color.g, color.b, color.a
        )
    };
    let label = format!("{label} {hex}");
    let palette = Palette::of_ui(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    owned.push(response.id);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::ColorWell, ui.is_enabled(), selected, &label)
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if ui.is_rect_visible(rect) {
        let swatch = egui::Rect::from_center_size(rect.center(), vec2(18.0, 18.0));
        ui.painter()
            .rect_filled(swatch.shrink(2.0), Tokens::RADIUS_S, value);
        ui.painter().rect_stroke(
            swatch,
            Tokens::RADIUS_S,
            egui::Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected {
                    palette.accent
                } else {
                    palette.border
                },
            ),
            egui::StrokeKind::Inside,
        );
        if response.has_focus() && ui.is_enabled() {
            ui.painter().rect_stroke(
                rect,
                Tokens::RADIUS_S,
                egui::Stroke::new(2.0, palette.text),
                egui::StrokeKind::Inside,
            );
        }
    }
    let keyboard = ui.is_enabled()
        && response.has_focus()
        && ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Enter)
                || input.consume_key(Modifiers::NONE, Key::Space)
        });
    let activated = ui.is_enabled()
        && ((widgets::touch_activation_allowed(ui.ctx()) && response.clicked()) || keyboard);
    response.on_hover_text(label);
    activated
}

fn card_text_color_menu(
    ui: &mut Ui,
    target: &CardTextTarget,
    current: Option<Option<Color>>,
    inherited: Color,
    owned: &mut Vec<egui::Id>,
) -> (egui::Response, Option<Option<Color>>) {
    let mut picked = None;
    let (response, _) = egui::containers::menu::MenuButton::new(t("Text Color"))
        .config(
            egui::containers::menu::MenuConfig::new()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        )
        .ui(ui, |ui| {
            scroll_menu(ui, |ui| {
                ui.set_width(232.0);
                let auto = ui
                    .selectable_label(current == Some(None), t("Auto"))
                    .accessible_name(format!("{} · {}", t("Text Color"), t("Auto")));
                owned.push(auto.id);
                if auto.clicked() && widgets::touch_activation_allowed(ui.ctx()) {
                    picked = Some(None);
                    ui.close();
                }
                ui.horizontal_wrapped(|ui| {
                    let custom = current
                        .flatten()
                        .filter(|color| !SWATCHES.contains(&from_color(*color)));
                    for color in custom
                        .into_iter()
                        .chain(SWATCHES.iter().copied().map(to_color))
                    {
                        if card_text_swatch(
                            ui,
                            color,
                            current == Some(Some(color)),
                            t("Text Color"),
                            owned,
                        ) {
                            picked = Some(Some(color));
                            ui.close();
                        }
                    }
                });
                let custom = ui.collapsing(t("Custom color"), |ui| {
                    ui.spacing_mut().slider_width = ui.available_width().min(260.0);
                    if let Some(color) = crate::board_ui::custom_color_picker(
                        ui,
                        "card-text-color",
                        target,
                        current.flatten().unwrap_or(inherited),
                    ) {
                        picked = Some(Some(color));
                    }
                });
                if custom.header_response.clicked() && custom.body_response.is_some() {
                    custom.header_response.scroll_to_me(Some(egui::Align::Min));
                }
                if let Some(focus) = ui.memory(|memory| memory.focused())
                    && ui
                        .ctx()
                        .read_response(focus)
                        .is_some_and(|response| response_is_within(ui, &response))
                {
                    owned.push(focus);
                }
            });
        });
    owned.push(response.id);
    (response, picked)
}

fn fim_hierarchy_shortcut(action: &Action) -> bool {
    matches!(
        action,
        Action::MoveUp
            | Action::MoveDown
            | Action::Indent
            | Action::Outdent
            | Action::SortAscending
            | Action::SortDescending
    )
}

fn fim_canvas_owns_keyboard(ctx: &Context, view: &MapView) -> bool {
    let Some(focused) = ctx.memory(|memory| memory.focused()) else {
        return true;
    };
    let canvas = MapCanvas::id();
    if focused == canvas {
        return true;
    }

    // Board items and handles are separate focusable canvas children. Match
    // their IDs so FIM routing also applies when an accessible child owns
    // focus, while leaving unrelated controls and text editors alone.
    let mut items = view
        .selection
        .iter()
        .copied()
        .map(thinoda_core::SceneId::Topic)
        .chain(
            view.board_selection
                .iter()
                .copied()
                .map(thinoda_core::SceneId::Object),
        )
        .chain(match view.selected_object {
            Some(ObjectSelection::Zone(id)) => Some(thinoda_core::SceneId::Zone(id)),
            _ => None,
        });
    items.any(|item| {
        focused == canvas.with(("board-item", item))
            || (0..=3).any(|part| focused == canvas.with(("board-control", item, part)))
    })
}

fn data_divider(ui: &mut Ui) {
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);
}

/// An always-visible data group whose heading also labels its editor.
fn data_section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui, egui::Id) -> R) -> R {
    data_divider(ui);
    let heading = ui.strong(title);
    ui.add_space(4.0);
    ui.vertical(|ui| add(ui, heading.id)).inner
}

#[derive(Clone, Copy)]
struct NumericDrag {
    owner: Option<egui::Id>,
    value: f32,
    frame: u64,
    canceled: bool,
}

pub(crate) fn touch_numeric_value(
    ui: &mut Ui,
    value: &mut f32,
    salt: &'static str,
    owner: Option<egui::Id>,
    add: impl FnOnce(&mut Ui, &mut f32) -> egui::Response,
) -> (egui::Response, bool) {
    let id = ui.make_persistent_id(("touch_slider_value", salt));
    let frame = ui.ctx().cumulative_frame_nr();
    let pending = ui.ctx().data(|data| data.get_temp::<NumericDrag>(id));
    let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
    let canceled = owner.is_none()
        || !ui.is_enabled()
        || !touch_allowed
        || pending.is_some_and(|draft| {
            draft.canceled || draft.owner != owner || frame > draft.frame.saturating_add(1)
        });
    if let Some(draft) = pending.filter(|_| !canceled) {
        *value = draft.value;
    }
    let response = add(ui, value);
    let pointer_down = ui.input(|input| input.pointer.primary_down());

    if canceled {
        ui.ctx().data_mut(|data| {
            if pointer_down {
                data.insert_temp(
                    id,
                    NumericDrag {
                        owner,
                        value: *value,
                        frame,
                        canceled: true,
                    },
                );
            } else {
                data.remove::<NumericDrag>(id);
            }
        });
        return (response, false);
    }
    if pointer_down {
        if response.changed() || pending.is_some() {
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    id,
                    NumericDrag {
                        owner,
                        value: *value,
                        frame,
                        canceled: false,
                    },
                );
            });
        }
        return (response, false);
    }
    if response.changed() || pending.is_some() {
        ui.ctx().data_mut(|data| data.remove::<NumericDrag>(id));
        return (response, true);
    }
    (response, false)
}

fn card_inline_size_control(
    ui: &mut Ui,
    slot: egui::Id,
    owner: egui::Id,
    mut size: f32,
    owned: &mut Vec<egui::Id>,
) -> (Option<f32>, bool) {
    let ctx = ui.ctx().clone();
    let was_editing = ctx
        .data(|data| data.get_temp::<bool>(slot.with("inline_size_editing")))
        .unwrap_or(false);
    let rect = ctx.data(|data| data.get_temp::<egui::Rect>(slot.with("inline_size_rect")));
    let focus = ctx.data(|data| data.get_temp::<egui::Id>(slot.with("inline_size_focus")));
    let pending = was_editing
        && ctx.input(|input| {
            (input.pointer.any_pressed() || input.pointer.any_released())
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|position| rect.is_some_and(|rect| !rect.contains(position)))
                && input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Text(_) | egui::Event::Paste(_)))
        });
    let previous_focus = ctx.memory(|memory| memory.focused());
    if pending
        && let Some(id) = focus
        && previous_focus != Some(id)
    {
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
    let (response, commit) = touch_numeric_value(
        ui,
        &mut size,
        "inline-card-text-size",
        Some(owner),
        |ui, value| {
            let pointer =
                pending.then(|| ctx.input_mut(|input| std::mem::take(&mut input.pointer)));
            let response = ui
                .add_sized(
                    vec2(62.0, Tokens::ICON_BUTTON),
                    egui::DragValue::new(value)
                        .range(
                            thinoda_core::rich_text::MIN_INLINE_FONT_SIZE
                                ..=thinoda_core::rich_text::MAX_INLINE_FONT_SIZE,
                        )
                        .speed(0.5),
                )
                .accessible_name(t("Font Size"));
            if let Some(pointer) = pointer {
                ctx.input_mut(|input| input.pointer = pointer);
            }
            response
        },
    );
    if pending
        && let Some(id) = focus
        && previous_focus != Some(id)
    {
        ctx.memory_mut(|memory| {
            if let Some(previous) = previous_focus {
                memory.request_focus(previous);
            } else {
                memory.surrender_focus(id);
            }
        });
    }
    owned.push(response.id);
    let editing = response.has_focus() && ctx.text_edit_focused();
    let focused = ctx.memory(|memory| memory.focused());
    ctx.data_mut(|data| {
        data.insert_temp(slot.with("inline_size_editing"), editing);
        data.insert_temp(slot.with("inline_size_rect"), response.rect);
        if editing {
            if let Some(focused) = focused {
                data.insert_temp(slot.with("inline_size_focus"), focused);
            }
        } else {
            data.remove::<egui::Id>(slot.with("inline_size_focus"));
        }
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if response.lost_focus() && ui.is_enabled() {
        ctx.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Enter);
            input.consume_key(Modifiers::NONE, Key::Escape);
        });
    }
    (commit.then_some(size), editing)
}

pub(crate) fn scroll_menu(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let margin = egui::Frame::menu(ui.style()).total_margin().sum();
    let bounds = (ui.ctx().content_rect().size() - margin).max(egui::Vec2::ZERO);
    let sizing = ui.is_sizing_pass();
    // A popup's initial sizing height must not become the permanent scroll limit.
    ui.set_max_height(bounds.y);
    egui::ScrollArea::vertical()
        .id_salt("menu_scroll")
        // Once measured, keep the popup width. Repeatedly shrinking to the
        // pixel-snapped content can shave a pixel off each frame at 150%.
        .auto_shrink([sizing, true])
        .max_width(bounds.x)
        .max_height(bounds.y)
        .min_scrolled_height(0.0)
        .show(ui, |ui| {
            content(ui);
            if sizing {
                // Allow for snapping the two content edges to physical pixels.
                ui.set_min_width(
                    (ui.min_size().x + 1.0 / ui.pixels_per_point()).min(ui.available_width()),
                );
            }
            reveal_changed_focus(ui);
        });
}

/// Explicit Cancel is a decision. Closing a dirty editor via its caption or
/// Escape is not: keep the draft in its owner until the user decides.
pub(crate) fn dismiss_draft(
    ctx: &Context,
    title: &str,
    confirming: &mut bool,
    requested: bool,
    changed: impl FnOnce() -> bool,
) -> bool {
    if requested && !*confirming {
        if !changed() {
            return true;
        }
        *confirming = true;
    }
    if !*confirming {
        return false;
    }
    let Some(choice) = confirm_dialog(
        ctx,
        ("discard_draft", title),
        t("Unsaved changes"),
        &format!("{title}\n\n{}", t("Discard your unapplied changes?")),
        &[
            (t("Keep editing"), DialogButton::Primary),
            (t("Discard draft"), DialogButton::Danger),
        ],
        &i18n::dialog_labels(),
    ) else {
        return false;
    };
    *confirming = false;
    ctx.request_repaint();
    choice == 1
}

pub(crate) fn reveal_changed_focus(ui: &mut Ui) {
    let focus = ui.memory(|memory| memory.focused());
    let focus_key = ui.scope_id().with("scroll_focus");
    let previous = ui.data_mut(|data| {
        let previous = data.get_temp::<Option<egui::Id>>(focus_key);
        data.insert_temp(focus_key, focus);
        previous
    });
    if previous != Some(focus)
        && let Some(focused) = focus
        && let Some(response) = ui.ctx().read_response(focused)
        && response.layer_id == ui.layer_id()
        && response_is_within(ui, &response)
    {
        ui.scroll_to_rect(response.rect, None);
    }
}

pub(crate) fn response_is_within(ui: &Ui, response: &egui::Response) -> bool {
    let mut current = response.clone();
    // Bound the walk in case conflicting widget IDs form a cycle.
    for _ in 0..1000 {
        let parent = current.parent_id();
        if parent == ui.unique_id() {
            return true;
        }
        if parent == current.id {
            return false;
        }
        let Some(response) = ui.ctx().read_response(parent) else {
            return false;
        };
        current = response;
    }
    false
}

#[derive(Clone, Copy)]
struct ToolbarSweepEvent {
    x: f32,
    start: usize,
    end: usize,
    delta: i32,
}

// Range-add/min tree over candidate y coordinates. A zero is an uncovered
// coordinate; range updates and nearest-zero queries are logarithmic.
struct ToolbarCoverage {
    len: usize,
    minimum: Vec<i32>,
    lazy: Vec<i32>,
}

impl ToolbarCoverage {
    fn new(len: usize) -> Self {
        Self {
            len,
            minimum: vec![0; len * 4],
            lazy: vec![0; len * 4],
        }
    }

    fn add(&mut self, start: usize, end: usize, delta: i32) {
        self.add_in(1, 0..self.len, start..end, delta);
    }

    fn add_in(
        &mut self,
        node: usize,
        span: std::ops::Range<usize>,
        update: std::ops::Range<usize>,
        delta: i32,
    ) {
        if update.start <= span.start && span.end <= update.end {
            self.minimum[node] += delta;
            self.lazy[node] += delta;
            return;
        }
        let middle = (span.start + span.end) / 2;
        if update.start < middle {
            self.add_in(node * 2, span.start..middle, update.clone(), delta);
        }
        if middle < update.end {
            self.add_in(node * 2 + 1, middle..span.end, update, delta);
        }
        self.minimum[node] =
            self.lazy[node] + self.minimum[node * 2].min(self.minimum[node * 2 + 1]);
    }

    fn first_clear(&self, start: usize) -> Option<usize> {
        self.first_clear_in(1, 0..self.len, start, 0)
    }

    fn first_clear_in(
        &self,
        node: usize,
        span: std::ops::Range<usize>,
        start: usize,
        inherited: i32,
    ) -> Option<usize> {
        if span.end <= start || inherited + self.minimum[node] > 0 {
            return None;
        }
        if span.end - span.start == 1 {
            return Some(span.start);
        }
        let middle = (span.start + span.end) / 2;
        let inherited = inherited + self.lazy[node];
        self.first_clear_in(node * 2, span.start..middle, start, inherited)
            .or_else(|| self.first_clear_in(node * 2 + 1, middle..span.end, start, inherited))
    }

    fn last_clear(&self, end: usize) -> Option<usize> {
        self.last_clear_in(1, 0..self.len, end, 0)
    }

    fn last_clear_in(
        &self,
        node: usize,
        span: std::ops::Range<usize>,
        end: usize,
        inherited: i32,
    ) -> Option<usize> {
        if end <= span.start || inherited + self.minimum[node] > 0 {
            return None;
        }
        if span.end - span.start == 1 {
            return Some(span.start);
        }
        let middle = (span.start + span.end) / 2;
        let inherited = inherited + self.lazy[node];
        self.last_clear_in(node * 2 + 1, middle..span.end, end, inherited)
            .or_else(|| self.last_clear_in(node * 2, span.start..middle, end, inherited))
    }
}

pub(crate) fn nearest_clear_toolbar_rect(
    desired: egui::Rect,
    available: egui::Rect,
    obstacles: &[egui::Rect],
    clearance: f32,
) -> Option<egui::Rect> {
    let size = desired.size();
    if !available.is_positive()
        || size.x <= 0.0
        || size.y <= 0.0
        || size.x > available.width()
        || size.y > available.height()
    {
        return None;
    }
    let min = available.min;
    let max = available.max - size;
    let target = egui::pos2(
        desired.left().clamp(min.x, max.x),
        desired.top().clamp(min.y, max.y),
    );
    let at_target = egui::Rect::from_min_size(target, size);
    if obstacles
        .iter()
        .all(|obstacle| !at_target.intersects(obstacle.expand(clearance)))
    {
        return Some(at_target);
    }

    // In toolbar-top-left coordinates, each obstacle expands by the toolbar
    // size. Points on the expanded boundary retain `clearance` from the real
    // obstacle, including after egui rounds the Area position to pixels.
    let domain = egui::Rect::from_min_max(min, max);
    let blocked: Vec<_> = obstacles
        .iter()
        .filter(|obstacle| obstacle.is_positive())
        .map(|obstacle| {
            egui::Rect::from_min_max(
                obstacle.min - size - vec2(clearance, clearance),
                obstacle.max + vec2(clearance, clearance),
            )
        })
        .filter(|rect| rect.intersects(domain))
        .collect();
    let mut xs = vec![min.x, max.x, target.x];
    let mut ys = vec![min.y, max.y, target.y];
    for rect in &blocked {
        for x in [rect.left(), rect.right()] {
            if min.x <= x && x <= max.x {
                xs.push(x);
            }
        }
        for y in [rect.top(), rect.bottom()] {
            if min.y <= y && y <= max.y {
                ys.push(y);
            }
        }
    }
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| *a == *b);
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| *a == *b);

    let mut events = Vec::with_capacity(blocked.len() * 2);
    for rect in blocked {
        // Edges of the expanded obstacles are safe, so only cover candidate
        // coordinates strictly inside each interval.
        let start = ys.partition_point(|y| *y <= rect.top());
        let end = ys.partition_point(|y| *y < rect.bottom());
        if start < end {
            events.push(ToolbarSweepEvent {
                x: rect.left(),
                start,
                end,
                delta: 1,
            });
            events.push(ToolbarSweepEvent {
                x: rect.right(),
                start,
                end,
                delta: -1,
            });
        }
    }
    events.sort_by(|a, b| a.x.total_cmp(&b.x));
    let target_y = ys.partition_point(|y| *y < target.y);
    let mut coverage = ToolbarCoverage::new(ys.len());
    let mut cursor = 0;
    let mut best: Option<(f32, egui::Rect)> = None;
    for x in xs {
        while cursor < events.len() && events[cursor].x < x {
            let event = events[cursor];
            coverage.add(event.start, event.end, event.delta);
            cursor += 1;
        }
        let first = cursor;
        while cursor < events.len() && events[cursor].x == x {
            cursor += 1;
        }
        for event in events[first..cursor].iter().filter(|event| event.delta < 0) {
            coverage.add(event.start, event.end, event.delta);
        }
        for index in [
            coverage.last_clear(target_y + 1),
            coverage.first_clear(target_y),
        ]
        .into_iter()
        .flatten()
        {
            let top_left = egui::pos2(x, ys[index]);
            let distance = (top_left - target).length_sq();
            if best.is_none_or(|(best_distance, _)| distance < best_distance) {
                best = Some((distance, egui::Rect::from_min_size(top_left, size)));
            }
        }
        for event in events[first..cursor].iter().filter(|event| event.delta > 0) {
            coverage.add(event.start, event.end, event.delta);
        }
    }
    best.map(|(_, rect)| rect)
}

pub(crate) fn selection_menu_placement(
    canvas: egui::Rect,
    anchor: egui::Rect,
    size: egui::Vec2,
    avoid: &[egui::Rect],
    controls: &[egui::Rect],
) -> Option<egui::Rect> {
    let mut obstacles = avoid.to_vec();
    obstacles.extend_from_slice(controls);
    let preferred = format_menu::place(canvas, anchor, size, avoid);
    if controls.is_empty() {
        return Some(preferred);
    }
    let mut all = obstacles.clone();
    all.push(anchor);
    let available = canvas.shrink(6.0);
    nearest_clear_toolbar_rect(preferred, available, &all, 3.0)
        .or_else(|| nearest_clear_toolbar_rect(preferred, available, &obstacles, 3.0))
        .or_else(|| nearest_clear_toolbar_rect(preferred, available, controls, 3.0))
}

pub(crate) fn selection_menu_layout(
    canvas: egui::Rect,
    anchor: egui::Rect,
    size: egui::Vec2,
    avoid: &[egui::Rect],
    controls: &[egui::Rect],
    sizing_pass: bool,
    compact_open: bool,
) -> Option<(egui::Rect, bool)> {
    let compact = || {
        selection_menu_placement(canvas, anchor, vec2(48.0, 48.0), avoid, controls)
            .map(|rect| (rect, true))
    };
    if compact_open {
        return compact();
    }
    selection_menu_placement(canvas, anchor, size, avoid, controls)
        .map(|rect| (rect, false))
        .or_else(|| sizing_pass.then(|| (format_menu::place(canvas, anchor, size, avoid), false)))
        .or_else(compact)
}

/// Below this width the inspector pane opens from a right-edge rail one tab at a time.
const COMPACT_INSPECTOR_WIDTH: f32 = 600.0;

pub(crate) fn compact_inspector_layout(width: f32) -> bool {
    width < COMPACT_INSPECTOR_WIDTH
}

pub(crate) fn compact_selection_menu_open(ctx: &Context) -> bool {
    format_menu::compact_open(ctx)
}

pub(crate) fn compact_selection_menu(
    ui: &mut Ui,
    request_focus: bool,
    content: impl FnOnce(&mut Ui),
) -> (egui::Id, egui::Id) {
    let response = widgets::icon_button(ui, icons::FORMAT, t("Format"), false);
    if request_focus {
        response.request_focus();
    }
    let mut open = format_menu::compact_open(ui.ctx()) || request_focus;
    let slot = format_menu::area_id(ui.ctx()).with("compact_popup");
    let popup_id = ui.ctx().data(|data| data.get_temp::<egui::Id>(slot));
    if open && ui.input(|input| input.pointer.secondary_pressed()) {
        open = false;
    }
    if open
        && let Some(pos) = ui.input(|input| {
            input
                .pointer
                .any_pressed()
                .then(|| input.pointer.interact_pos())
                .flatten()
        })
        && !response.rect.contains(pos)
    {
        let inside_popup = ui.ctx().memory(|memory| {
            memory
                .areas()
                .visible_layer_ids()
                .iter()
                .filter(|layer| {
                    layer.order == egui::Order::Foreground || Some(layer.id) == popup_id
                })
                .filter_map(|layer| memory.area_rect(layer.id))
                .any(|rect| rect.contains(pos))
        });
        if !inside_popup {
            open = false;
        }
    }
    if response.clicked() && widgets::touch_activation_allowed(ui.ctx()) {
        open = !open;
    }
    let popup = egui::Popup::menu(&response)
        .accessible_name(t("Format"))
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks);
    let id = popup.get_id();
    ui.ctx().data_mut(|data| {
        data.insert_temp(slot, id);
        data.insert_temp(slot.with("button"), response.id);
    });
    popup.show(content);
    format_menu::set_compact_open(ui.ctx(), open);
    if request_focus {
        ui.ctx().request_repaint();
    }
    (id, response.id)
}

fn board_screen_rect(rect: thinoda_core::Rect, origin: egui::Pos2, zoom: f32) -> egui::Rect {
    let max = rect.max();
    egui::Rect::from_min_max(
        origin + vec2(rect.min.x, rect.min.y) * zoom,
        origin + vec2(max.x, max.y) * zoom,
    )
}

pub(crate) fn board_card_obstacles(
    sheet: &thinoda_core::Sheet,
    layout: &thinoda_core::Layout,
    origin: egui::Pos2,
    zoom: f32,
    canvas: egui::Rect,
) -> Vec<egui::Rect> {
    // Cards are floating roots. Build the first clipping frame for each root
    // once instead of looking through every frame for every card.
    let mut clips = std::collections::HashMap::new();
    for zone in sheet.zones.iter().filter(|zone| zone.clip) {
        for id in &zone.roots {
            clips.entry(*id).or_insert(zone.frame);
        }
    }
    layout
        .order
        .iter()
        .filter_map(|id| {
            let card = sheet.topic(*id)?.card?;
            let rect = layout.topics.get(id)?.rect;
            let rect = thinoda_core::board::rotated_bounds(rect, card.rotation);
            let mut visible = board_screen_rect(rect, origin, zoom);
            if let Some(clip) = clips.get(id) {
                visible = visible.intersect(board_screen_rect(*clip, origin, zoom));
            }
            visible = visible.intersect(canvas);
            visible.is_positive().then_some(visible)
        })
        .collect()
}

#[derive(Clone, PartialEq)]
struct TopicToolbarMeasureKey {
    document: String,
    ai_enabled: bool,
    has_link: bool,
    todo: bool,
    card_text: bool,
    language: i18n::Lang,
    available_size: [u32; 2],
    pixels_per_point: u32,
    style: std::sync::Arc<egui::Style>,
    font_key: u64,
}

impl TopicToolbarMeasureKey {
    /// Whether only a selected topic's own buttons changed (for example after
    /// toggling its to-do or link). Such a change keeps the menu visible at the
    /// previous size and relies on the same-frame size correction, instead of
    /// an invisible sizing pass that would make the menu flicker after the action.
    fn differs_only_in_content(&self, other: &Self) -> bool {
        let mut aligned = other.clone();
        aligned.todo = self.todo;
        aligned.has_link = self.has_link;
        self != other && *self == aligned
    }
}

fn topic_toolbar_measure_key(
    ctx: &Context,
    available: egui::Rect,
    document: &str,
    ai_enabled: bool,
    has_link: bool,
    todo: bool,
    card_text: bool,
) -> TopicToolbarMeasureKey {
    use std::hash::{Hash, Hasher};

    let font_key = ctx.fonts(|fonts| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let defs = fonts.definitions();
        defs.families.hash(&mut hasher);
        for (name, data) in &defs.font_data {
            name.hash(&mut hasher);
            std::sync::Arc::as_ptr(data).hash(&mut hasher);
        }
        for font in fonts.discovered_fonts() {
            font.name.hash(&mut hasher);
            font.data.index.hash(&mut hasher);
            (std::sync::Arc::as_ptr(&font.data.font) as *const ()).hash(&mut hasher);
            for family in &font.families {
                family.family.hash(&mut hasher);
                family.priority.hash(&mut hasher);
            }
        }
        hasher.finish()
    });
    TopicToolbarMeasureKey {
        document: document.to_owned(),
        ai_enabled,
        has_link,
        todo,
        card_text,
        language: i18n::lang(),
        available_size: [available.width().to_bits(), available.height().to_bits()],
        pixels_per_point: ctx.pixels_per_point().to_bits(),
        style: ctx.global_style(),
        font_key,
    }
}

pub(crate) fn menu_button(
    ui: &mut Ui,
    label: impl Into<egui::WidgetText>,
    content: impl FnOnce(&mut Ui),
) -> egui::InnerResponse<Option<()>> {
    use egui::containers::menu::{MenuState, SubMenu, SubMenuButton};

    if !egui::containers::menu::is_in_menu(ui) {
        return ui.menu_button(label, |ui| scroll_menu(ui, content));
    }

    let button = SubMenuButton::new(label.into());
    let submenu_id = SubMenu::id_from_widget_id(ui.next_auto_id());
    let open = MenuState::from_ui(ui, |state, _| state.open_item == Some(submenu_id));
    let inactive = ui.style().visuals.widgets.inactive;
    if open {
        ui.style_mut().visuals.widgets.inactive = ui.style().visuals.widgets.open;
    }
    let response = ui.add(button.button.truncate());
    ui.style_mut().visuals.widgets.inactive = inactive;
    let mut clipped = response.clone();
    // SubMenu uses rect for hover; a scrolled-out row must not cover visible items.
    clipped.rect = response.interact_rect;
    if !clipped.rect.is_positive() {
        MenuState::from_ui(ui, |state, _| {
            if state.open_item == Some(submenu_id) {
                state.open_item = None;
            }
        });
    } else if let Some(child) = ui.ctx().memory(|memory| memory.area_rect(submenu_id)) {
        // A viewport-tall submenu fits neither above nor below a middle row.
        // egui then defaults to the right even at the right edge, covering the
        // parent. Slide only its popup anchor up; hover stays on the actual row.
        let bounds = ui.ctx().content_rect();
        let margin = egui::Frame::menu(ui.style()).total_margin().sum().y * 0.5;
        let top = clipped.rect.top() - margin;
        let max_top = (bounds.bottom() - child.height()).max(bounds.top());
        clipped.interact_rect.min.y = top.clamp(bounds.top(), max_top) + margin;
    }
    let inner = button
        .sub_menu
        .show(ui, &clipped, |ui| scroll_menu(ui, content))
        .map(|inner| inner.inner);
    egui::InnerResponse::new(inner, response)
}

fn scroll_row(ui: &mut Ui, salt: &'static str, width: f32, content: impl FnOnce(&mut Ui)) {
    scroll_row_offset(ui, salt, width, ui.spacing().interact_size.y, None, content);
}

fn board_label_edit_status(ui: &mut Ui, view: &MapView, width: f32) {
    let labels = &view.board_labels;
    let armed = matches!(view.board_tool, BoardTool::Shape(_));
    let hint = if armed {
        format!(
            "{}\n{}",
            labels.label_edit_hint, labels.label_edit_armed_hint
        )
    } else {
        labels.label_edit_hint.clone()
    };
    let summary = if armed {
        t("Empty click/tap adds a shape")
    } else {
        t("Enter: finish · Esc: cancel")
    };
    ui.add_sized(
        vec2(width.max(0.0), ui.spacing().interact_size.y),
        egui::Label::new(RichText::new(format!("{} · {summary}", labels.label_editing)).small())
            .truncate(),
    )
    .accessible_name(format!("{}: {hint}", labels.label_editing))
    .on_hover_text(hint);
}

fn status_menu_button(
    ui: &mut Ui,
    label: impl Into<egui::WidgetText>,
    content: impl FnOnce(&mut Ui),
) -> egui::InnerResponse<Option<()>> {
    guarded_menu_button(ui, label, content)
}

pub(crate) fn guarded_menu_button(
    ui: &mut Ui,
    label: impl Into<egui::WidgetText>,
    content: impl FnOnce(&mut Ui),
) -> egui::InnerResponse<Option<()>> {
    let mut menu = egui::containers::menu::MenuButton::new(label.into());
    if !widgets::touch_activation_allowed(ui.ctx()) {
        menu.button = menu.button.sense(Sense::hover());
    }
    if single_level_menus(ui.ctx()) {
        return detached_menu(ui, menu.button, content);
    }
    let (response, inner) = menu.ui(ui, |ui| scroll_menu(ui, content));
    egui::InnerResponse::new(inner.map(|inner| inner.inner), response)
}

fn single_level_menus(ctx: &Context) -> bool {
    detached_menus(ctx) || ctx.content_rect().width() < 560.0
}

/// Whether menus render as detached drill-down popups.
///
/// egui parents a menu popup under its anchor button, and accesskit_ios exposes actionable
/// nodes as leaves, so VoiceOver would never reach anchored menu items.
pub(crate) fn detached_menus(ctx: &egui::Context) -> bool {
    cfg!(target_os = "ios") || ctx.data(|data| data.get_temp(detached_menus_id())) == Some(true)
}

fn detached_menus_id() -> egui::Id {
    egui::Id::unique("thinoda_detached_menus")
}

#[cfg(test)]
pub(crate) fn force_detached_menus(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(detached_menus_id(), true));
}

/// A menu popup positioned at its button but kept out of the button's accessibility subtree.
fn detached_menu(
    ui: &mut Ui,
    button: egui::Button<'_>,
    content: impl FnOnce(&mut Ui),
) -> egui::InnerResponse<Option<()>> {
    use egui::containers::menu::MenuConfig;

    let response = ui.add(button);
    let popup_id = egui::Popup::default_response_id(&response);
    let drill_path = popup_id.with("drill_path");
    if response.clicked() || !egui::Popup::is_id_open(ui.ctx(), popup_id) {
        ui.data_mut(|data| data.remove_temp::<Vec<usize>>(drill_path));
    }
    // Drill-down rows navigate inside the popup, so only outside clicks and commands close it.
    let config = MenuConfig::find(ui).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let inner = egui::Popup::new(popup_id, ui.ctx().clone(), &response, response.layer_id)
        .open_memory(
            response
                .clicked()
                .then_some(egui::containers::SetOpenCommand::Toggle),
        )
        .kind(egui::PopupKind::Menu)
        .layout(Layout::top_down_justified(Align::Min))
        .gap(0.0)
        .close_behavior(config.close_behavior)
        .style(config.style.clone())
        .info(
            egui::UiStackInfo::new(egui::UiKind::Menu)
                .with_tag_value(MenuConfig::MENU_CONFIG_TAG, config),
        )
        .show(|ui| {
            ui.data_mut(|data| data.insert_temp(drill_path_key(), drill_path));
            scroll_menu(ui, content);
            ui.data_mut(|data| data.remove::<egui::Id>(drill_path_key()));
        });
    egui::InnerResponse::new(inner.map(|inner| inner.inner), response)
}

/// Temp-data slot naming the drill-down path of the detached menu being drawn.
fn drill_path_key() -> egui::Id {
    egui::Id::unique("thinoda_detached_menu_drill_path")
}

fn at_menu_root(ui: &Ui) -> bool {
    ui.data(|data| {
        data.get_temp::<egui::Id>(drill_path_key())
            .and_then(|key| data.get_temp::<Vec<usize>>(key))
            .is_none_or(|path| path.is_empty())
    })
}

fn scroll_row_offset(
    ui: &mut Ui,
    salt: &'static str,
    width: f32,
    row_height: f32,
    offset: Option<f32>,
    content: impl FnOnce(&mut Ui),
) -> egui::scroll_area::ScrollAreaOutput<()> {
    ui.allocate_ui_with_layout(
        vec2(width, row_height),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
            ui.style_mut().always_scroll_the_only_direction = true;
            let mut scroll = egui::ScrollArea::horizontal()
                .id_salt(salt)
                .scroll_source(egui::scroll_area::ScrollSource::ALL)
                .max_width(width)
                .min_scrolled_height(row_height)
                .max_height(row_height)
                .auto_shrink([false, false])
                .min_scrolled_width(0.0)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if let Some(offset) = offset {
                scroll = scroll.horizontal_scroll_offset(offset);
            }
            scroll.show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(Tokens::SPACE_XS);
                    content(ui);
                    ui.add_space(Tokens::SPACE_XS);
                });
            })
        },
    )
    .inner
}

fn sheet_scroll_row(ui: &mut Ui, width: f32, arrows: bool, content: impl FnOnce(&mut Ui, f32)) {
    if !arrows {
        scroll_row(ui, "single_sheet", width, |ui| content(ui, width));
        return;
    }
    let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
    let state_id = ui.make_persistent_id("sheet_scroll_buttons");
    let (position, max_offset) =
        ui.data(|data| data.get_temp::<(f32, f32)>(state_id).unwrap_or_default());
    let button_width = ui.spacing().interact_size.y;
    let names_width = (width - 2.0 * (button_width + ui.spacing().item_spacing.x)).max(0.0);
    let step = (names_width * 0.8).max(1.0);
    let mut offset = None;
    for (glyph, label, enabled, target) in [
        (
            "<",
            t("Scroll sheets left"),
            position > 0.5,
            (position - step).max(0.0),
        ),
        (
            ">",
            t("Scroll sheets right"),
            position < max_offset - 0.5,
            (position + step).min(max_offset),
        ),
    ] {
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(glyph).min_size(vec2(button_width, button_width)),
            )
            .accessible_name(label)
            .on_hover_text(label)
            .clicked()
            && touch_allowed
        {
            offset = Some(target);
        }
    }
    let output = scroll_row_offset(
        ui,
        "sheet_tabs",
        names_width,
        ui.spacing().interact_size.y,
        offset,
        |ui| content(ui, names_width),
    );
    ui.data_mut(|data| {
        data.insert_temp(
            state_id,
            (
                output.state.clamped_offset().x,
                (output.content_size.x - output.inner_rect.width()).max(0.0),
            ),
        );
    });
}

fn document_tabs(
    ui: &mut Ui,
    width: f32,
    docs: &[crate::doc::OpenDoc],
    visible_indices: &[usize],
    viewport: egui::ViewportId,
    active: usize,
) -> (Option<usize>, bool, Option<usize>) {
    let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
    let state_id = ui.make_persistent_id(("document_scroll_buttons", viewport));
    let (position, max_offset, previous_active) = ui.data(|data| {
        data.get_temp::<(f32, f32, String)>(state_id)
            .unwrap_or_default()
    });
    let active_key = visible_indices
        .contains(&active)
        .then(|| docs.get(active))
        .flatten()
        .map_or_else(String::new, |doc| doc.key.clone());
    let active_changed = previous_active != active_key;
    let button_width = ui.spacing().interact_size.y;
    let arrow_slot = button_width + ui.spacing().item_spacing.x;
    let add_slot = Tokens::ICON_BUTTON + ui.spacing().item_spacing.x;
    let available_names_width = (width - 2.0 * arrow_slot - add_slot).max(0.0);
    let max_label_width =
        (available_names_width - Tokens::ICON_BUTTON - 12.0 - 2.0 * Tokens::SPACE_XS).max(28.0);
    let palette = Palette::of_ui(ui);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let tabs: Vec<_> = visible_indices
        .iter()
        .filter_map(|&index| {
            let doc = docs.get(index)?;
            let label = format!("{}{}", if doc.is_dirty() { "• " } else { "" }, doc.title());
            let text_width = ui
                .fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(label.clone(), font.clone(), palette.text)
                        .size()
                        .x
                        .ceil()
                })
                .min(max_label_width);
            Some((index, label, text_width))
        })
        .collect();
    let content_width = tabs
        .iter()
        .map(|(_, _, text_width)| text_width + Tokens::ICON_BUTTON + 12.0)
        .sum::<f32>()
        + tabs.len().saturating_sub(1) as f32 * ui.spacing().item_spacing.x
        + 2.0 * Tokens::SPACE_XS;
    let names_width = available_names_width.min(content_width);
    let step = (names_width * 0.8).max(1.0);
    let mut offset = (position > max_offset + 0.5).then_some(max_offset);
    let mut selected = None;
    let mut close_tab = None;
    let mut tab_center_y = None;
    let mut last_tab_right = None;
    for (glyph, label, enabled, target) in [
        (
            "<",
            t("Scroll documents left"),
            position > 0.5,
            (position - step).max(0.0),
        ),
        (
            ">",
            t("Scroll documents right"),
            position < max_offset - 0.5,
            (position + step).min(max_offset),
        ),
    ] {
        if ui
            .add_enabled(
                enabled,
                egui::Button::new(glyph).min_size(vec2(button_width, button_width)),
            )
            .accessible_name(label)
            .on_hover_text(label)
            .clicked()
            && touch_allowed
        {
            offset = Some(target);
        }
    }
    let row_height = ui.spacing().interact_size.y.max(Tokens::ICON_BUTTON) + Tokens::SPACE_S;
    let output = scroll_row_offset(ui, "document_tabs", names_width, row_height, offset, |ui| {
        for (index, label, text_width) in &tabs {
            let doc = &docs[*index];
            let (response, close) = ui
                .push_id(&doc.key, |ui| {
                    let palette = Palette::of_ui(ui);
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(text_width + Tokens::ICON_BUTTON + 12.0, Tokens::ICON_BUTTON),
                        Sense::hover(),
                    );
                    tab_center_y = Some(rect.center().y);
                    last_tab_right = Some(rect.right());
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(Tokens::RADIUS_M),
                        if *index == active {
                            palette.accent_soft
                        } else {
                            palette.surface_alt
                        },
                        egui::Stroke::new(
                            1.0,
                            if *index == active {
                                palette.selection_edge()
                            } else {
                                palette.border
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let label_rect = egui::Rect::from_min_size(
                        rect.min + vec2(6.0, 0.0),
                        vec2(*text_width, rect.height()),
                    );
                    let close_rect = egui::Rect::from_min_size(
                        label_rect.right_top(),
                        vec2(Tokens::ICON_BUTTON, rect.height()),
                    );
                    let response = ui.place(
                        label_rect,
                        egui::Button::new(RichText::new(label).color(if *index == active {
                            palette.accent_on_soft
                        } else {
                            palette.text
                        }))
                        .frame(false)
                        .truncate(),
                    );
                    let close_label = format!("{}: {}", t("Close Tab"), doc.title());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            ui.is_enabled(),
                            *index == active,
                            label,
                        )
                    });
                    let close = ui
                        .place(
                            close_rect,
                            egui::Button::new(RichText::new(icons::CLOSE).size(16.0)).frame(false),
                        )
                        .accessible_name(&close_label)
                        .on_hover_text(close_label);
                    (response, close)
                })
                .inner;
            let response = response.on_hover_text(
                doc.path
                    .as_ref()
                    .map_or_else(|| label.clone(), |p| p.display().to_string()),
            );
            if (*index == active && active_changed)
                || response.gained_focus()
                || close.gained_focus()
            {
                ui.scroll_to_rect(response.rect.union(close.rect), None);
            }
            if response.clicked() && touch_allowed {
                selected = Some(*index);
            }
            if (response.middle_clicked() || close.clicked() || close.middle_clicked())
                && touch_allowed
            {
                close_tab = Some(*index);
            }
        }
    });
    let (add_slot_rect, _) =
        ui.allocate_exact_size(vec2(Tokens::ICON_BUTTON, row_height), Sense::hover());
    let add_rect = egui::Rect::from_center_size(
        egui::pos2(
            add_slot_rect.center().x,
            tab_center_y.unwrap_or(add_slot_rect.center().y),
        ),
        vec2(Tokens::ICON_BUTTON, Tokens::ICON_BUTTON),
    );
    let mut add_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("new_document")
            .max_rect(add_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let new_tab = widgets::icon_button(&mut add_ui, icons::ADD, t("New Tab"), false).clicked()
        && touch_allowed;
    let position = output.state.clamped_offset().x;
    let max_offset = last_tab_right.map_or(0.0, |right| {
        (right + Tokens::SPACE_XS - output.inner_rect.right() + position).max(0.0)
    });
    ui.data_mut(|data| {
        data.insert_temp(state_id, (position, max_offset, active_key));
    });
    (selected, new_tab, close_tab)
}

pub(crate) const WORKSPACE_HEADING_HEIGHT: f32 = 40.0;

/// Full-width caption for working views, not a second modal dialog.
pub(crate) fn workspace_heading(
    ui: &mut Ui,
    icon: &str,
    title: &str,
    detail: &str,
    toggle: Option<(&str, &str)>,
) -> bool {
    let p = Palette::of_ui(ui);
    let width = ui.available_width().max(0.0);
    let height = WORKSPACE_HEADING_HEIGHT.min(ui.available_height().max(0.0));
    let rect = egui::Rect::from_min_size(ui.cursor().min, vec2(width, height));
    ui.painter().rect_filled(rect, 0, p.surface);
    ui.allocate_ui_with_layout(rect.size(), Layout::left_to_right(Align::Center), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(rect));
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(if width < 340.0 { 6.0 } else { 14.0 });
        let clicked = toggle.is_some_and(|(glyph, label)| {
            ui.add(egui::Button::new(glyph).min_size(vec2(28.0, 28.0)))
                .accessible_name(label)
                .on_hover_text(label)
                .clicked()
                && widgets::touch_activation_allowed(ui.ctx())
        });
        if width >= 180.0 && thinoda_ui::fonts::ensure_icon_symbol(ui.ctx(), icon) {
            let (icon_rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            ui.painter().text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                icon,
                egui::FontId::proportional(20.0),
                p.selection_edge(),
            );
        }
        ui.add(egui::Label::new(RichText::new(title).heading().strong().color(p.text)).truncate());
        if ui.available_width() > 70.0 && !detail.is_empty() {
            widgets::vdivider(ui);
            ui.add(
                egui::Label::new(RichText::new(detail).size(14.0).color(p.text_muted)).truncate(),
            )
            .on_hover_text(detail);
        }
        clicked
    })
    .inner
}

pub(crate) enum WorkspaceRow {
    Heading,
    Item,
    Choice,
}

pub(crate) fn workspace_topic_title(topic: &thinoda_core::Topic) -> std::borrow::Cow<'_, str> {
    let title = topic.display_title();
    if title.trim().is_empty() {
        t("Untitled").into()
    } else {
        title
    }
}

/// One target for a full row label, with an optional date line in the chart.
/// The accessible name and hover text retain the complete, untruncated title.
pub(crate) fn workspace_label(
    ui: &mut Ui,
    size: egui::Vec2,
    title: &str,
    detail: Option<&str>,
    selected: bool,
    kind: WorkspaceRow,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, title)
    });
    if let Some(detail) = detail {
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(detail));
    }
    if ui.is_rect_visible(rect) {
        let p = Palette::of_ui(ui);
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        let ink = widgets::tool_face(ui, rect, &response, selected);
        let mut text_width = rect.width() - 16.0;
        if matches!(kind, WorkspaceRow::Choice)
            && thinoda_ui::fonts::ensure_icon_symbol(ui.ctx(), icons::CHEVRON_RIGHT)
        {
            text_width -= 20.0;
            painter.text(
                rect.right_center() - vec2(14.0, 0.0),
                egui::Align2::CENTER_CENTER,
                icons::CHEVRON_RIGHT,
                egui::FontId::proportional(16.0),
                p.text_muted,
            );
        }
        let paint = |text: &str, y: f32, size: f32, color| {
            let label = egui::WidgetText::from(RichText::new(text).size(size).color(color))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    text_width.max(1.0),
                    egui::TextStyle::Body,
                );
            painter.galley(
                egui::pos2(rect.left() + 8.0, y - label.size().y * 0.5),
                label,
                color,
            );
        };
        let y = rect.center().y;
        paint(
            title,
            if detail.is_some() { y - 8.0 } else { y },
            if matches!(kind, WorkspaceRow::Heading) {
                18.0
            } else {
                14.0
            },
            ink,
        );
        if let Some(detail) = detail {
            paint(
                detail,
                y + 9.0,
                egui::TextStyle::Small.resolve(ui.style()).size,
                p.text_muted,
            );
        }
    }
    response.on_hover_ui(|ui| {
        ui.label(title);
        if let Some(detail) = detail {
            ui.label(detail);
        }
    })
}

pub(crate) fn font_selector(
    ui: &mut Ui,
    fonts: &mut thinoda_ui::fonts::SystemFonts,
    value: &mut Option<String>,
    default_label: &str,
) -> egui::Response {
    font_choice(ui, fonts, value, default_label, true, None)
}

pub(crate) fn font_selector_mixed(
    ui: &mut Ui,
    fonts: &mut thinoda_ui::fonts::SystemFonts,
    value: &mut Option<String>,
    mixed: bool,
) -> (egui::Response, bool) {
    font_choice_with_mixed(
        ui,
        fonts,
        value,
        t("Default"),
        true,
        None,
        FontChoiceMode {
            mixed,
            searchable: false,
        },
    )
}

fn sheet_font_families(sheet: &thinoda_core::Sheet) -> impl Iterator<Item = &String> {
    sheet
        .theme
        .fonts()
        .chain(
            sheet
                .topics
                .values()
                .filter_map(|topic| topic.style.font_family.as_ref()),
        )
        .chain(sheet.topics.values().flat_map(|topic| {
            topic
                .inline_text
                .runs
                .iter()
                .filter_map(|run| run.style.font_family.as_ref())
        }))
        .chain(sheet.canvas.objects.iter().filter_map(|object| {
            object
                .label_style
                .as_deref()
                .and_then(|style| style.font_family.as_ref())
        }))
        .chain(sheet.canvas.objects.iter().flat_map(|object| {
            object
                .label_rich_text
                .iter()
                .flat_map(|rich| rich.runs.iter())
                .filter_map(|run| run.style.font_family.as_ref())
        }))
        .chain(sheet.canvas.objects.iter().flat_map(|object| {
            let labels = match &object.kind {
                thinoda_core::board::CanvasObjectKind::Connector(connector) => {
                    connector.extra_labels.as_slice()
                }
                _ => &[],
            };
            labels
                .iter()
                .flat_map(|label| label.rich_text.iter())
                .flat_map(|rich| rich.runs.iter())
                .filter_map(|run| run.style.font_family.as_ref())
        }))
}

fn font_choice(
    ui: &mut Ui,
    fonts: &mut thinoda_ui::fonts::SystemFonts,
    value: &mut Option<String>,
    default_label: &str,
    generic_monospace: bool,
    owned: Option<&mut Vec<egui::Id>>,
) -> egui::Response {
    font_choice_with_mixed(
        ui,
        fonts,
        value,
        default_label,
        generic_monospace,
        owned,
        FontChoiceMode {
            mixed: false,
            searchable: false,
        },
    )
    .0
}

struct FontChoiceMode {
    mixed: bool,
    searchable: bool,
}

fn font_choice_with_mixed(
    ui: &mut Ui,
    fonts: &mut thinoda_ui::fonts::SystemFonts,
    value: &mut Option<String>,
    default_label: &str,
    generic_monospace: bool,
    mut owned: Option<&mut Vec<egui::Id>>,
    mode: FontChoiceMode,
) -> (egui::Response, bool) {
    let mixed = mode.mixed;
    let search_id = ui.make_persistent_id("font_family_search");
    let composing_id = search_id.with("composing");
    let open_id = search_id.with("open");
    if mode.searchable
        && !ui
            .ctx()
            .data(|data| data.get_temp::<bool>(open_id))
            .unwrap_or(false)
    {
        ui.ctx().data_mut(|data| data.remove::<String>(search_id));
    }
    let mut composing = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(composing_id))
        .unwrap_or(false);
    if mode.searchable && ui.memory(|memory| memory.has_focus(search_id)) {
        thinoda_canvas::protect_ime_candidate_keys(ui.ctx(), search_id, &mut composing);
    } else {
        composing = false;
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(composing_id, composing));
    let dismiss = mode.searchable
        && !composing
        && ui.memory(|memory| memory.has_focus(search_id))
        && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    let mut chosen = false;
    let response = egui::ComboBox::from_id_salt("font_family")
        .close_behavior(if mode.searchable {
            egui::PopupCloseBehavior::CloseOnClickOutside
        } else {
            egui::PopupCloseBehavior::CloseOnClick
        })
        .selected_text(match (mixed, value.as_deref()) {
            (true, _) => t("Mixed"),
            (false, None) => default_label,
            (false, Some("monospace")) => t("Monospace"),
            (false, Some(name)) => name,
        })
        .width(ui.available_width())
        .truncate()
        .show_ui(ui, |ui| {
            let mut query = ui
                .ctx()
                .data(|data| data.get_temp::<String>(search_id))
                .unwrap_or_default();
            if mode.searchable {
                let response = ui
                    .add(
                        egui::TextEdit::singleline(&mut query)
                            .id(search_id)
                            .char_limit(thinoda_core::rich_text::MAX_INLINE_FONT_FAMILY_BYTES)
                            .hint_text(t("Search")),
                    )
                    .accessible_name(t("Search fonts"));
                if let Some(owned) = owned.as_deref_mut() {
                    owned.push(response.id);
                }
                ui.ctx()
                    .data_mut(|data| data.insert_temp(search_id, query.clone()));
            }
            let query = query.trim().to_lowercase();
            let matches = |name: &str| query.is_empty() || name.to_lowercase().contains(&query);
            ui.add_enabled_ui(!composing, |ui| {
                if matches(default_label) {
                    let response = ui.selectable_label(!mixed && value.is_none(), default_label);
                    if response.clicked() {
                        *value = None;
                        chosen = true;
                    }
                    if let Some(owned) = owned.as_deref_mut() {
                        owned.push(response.id);
                    }
                }
                if generic_monospace && matches(t("Monospace")) {
                    let response = ui.selectable_label(
                        !mixed && value.as_deref() == Some("monospace"),
                        t("Monospace"),
                    );
                    if response.clicked() {
                        *value = Some("monospace".into());
                        chosen = true;
                    }
                    if let Some(owned) = owned.as_deref_mut() {
                        owned.push(response.id);
                    }
                }
                for name in fonts.names().iter().filter(|name| matches(name)) {
                    let response =
                        ui.selectable_label(!mixed && value.as_ref() == Some(name), name);
                    if response.clicked() {
                        *value = Some(name.clone());
                        chosen = true;
                    }
                    if let Some(owned) = owned.as_deref_mut() {
                        owned.push(response.id);
                    }
                }
            });
            if (chosen || dismiss) && mode.searchable {
                ui.ctx().data_mut(|data| data.remove::<String>(search_id));
                ui.close();
            }
        })
        .response;
    if mode.searchable {
        let open = egui::ComboBox::is_open(ui.ctx(), response.id);
        ui.ctx().data_mut(|data| data.insert_temp(open_id, open));
    }
    if let Some(owned) = owned {
        owned.push(response.id);
    }
    (response, chosen)
}

pub use thinoda_canvas::FORMAT_SWATCHES as SWATCHES;

pub fn to_color(c: Color32) -> Color {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color::rgba(r, g, b, a)
}

pub fn from_color(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn style_color_row(
    ui: &mut Ui,
    label: &'static str,
    selected: Option<Color>,
    show_none: bool,
) -> Option<Color> {
    widgets::property_row(ui, t(label), |ui| {
        if show_none {
            ui.label(t("None"));
        }
        widgets::color_swatches(ui, &SWATCHES, selected.map(from_color)).map(to_color)
    })
}

pub(crate) fn structure_label(s: Structure) -> &'static str {
    match s {
        Structure::MapClockwise => "Mind Map",
        Structure::MapAnticlockwise => "Mind Map (anticlockwise)",
        Structure::MapUnbalanced => "Mind Map (one side)",
        Structure::LogicRight => "Logic Chart (right)",
        Structure::LogicLeft => "Logic Chart (left)",
        Structure::BraceRight => "Brace Map (right)",
        Structure::BraceLeft => "Brace Map (left)",
        Structure::OrgDown => "Org Chart (down)",
        Structure::OrgUp => "Org Chart (up)",
        Structure::TreeRight => "Tree Chart (right)",
        Structure::TreeLeft => "Tree Chart (left)",
        Structure::TimelineHorizontal => "Timeline (horizontal)",
        Structure::TimelineVertical => "Timeline (vertical)",
        Structure::FishboneRight => "Fishbone (right)",
        Structure::FishboneLeft => "Fishbone (left)",
        Structure::Matrix => "Matrix",
        Structure::TreeTable => "Tree Table",
    }
}

impl ThinodaApp {
    fn capture_card_text_command(&self, command: &Cmd) -> CapturedCardTextCommand {
        match command {
            Cmd::CloseTab(index) => {
                CapturedCardTextCommand::CloseTab(self.docs.get(*index).map(|doc| {
                    let owner = self
                        .document_windows
                        .get(&doc.key)
                        .copied()
                        .unwrap_or(egui::ViewportId::ROOT);
                    (doc.doc.instance_id(), owner)
                }))
            }
            command => CapturedCardTextCommand::Command(command.clone()),
        }
    }

    fn resolve_card_text_command(&self, command: CapturedCardTextCommand) -> Option<Cmd> {
        match command {
            CapturedCardTextCommand::Command(command) => Some(command),
            CapturedCardTextCommand::CloseTab(Some((instance, owner))) => self
                .docs
                .iter()
                .position(|doc| {
                    doc.doc.instance_id() == instance
                        && self
                            .document_windows
                            .get(&doc.key)
                            .copied()
                            .unwrap_or(egui::ViewportId::ROOT)
                            == owner
                })
                .map(Cmd::CloseTab),
            CapturedCardTextCommand::CloseTab(None) => None,
        }
    }

    pub(crate) fn request_open_from_ui(
        &mut self,
        ctx: &Context,
        path: &std::path::Path,
        order: CardOpenOrder,
    ) {
        let target = self
            .docs
            .iter()
            .find(|doc| doc.path.as_deref() == Some(path));
        let target_viewport = target
            .and_then(|doc| self.document_windows.get(&doc.key).copied())
            .unwrap_or(egui::ViewportId::ROOT);
        let force = target.is_some()
            && target_viewport != self.current_viewport
            && card_text_input_in_scope(ctx, target_viewport);
        let operation = DeferredCardTextOperation {
            origin: self.current_viewport,
            not_before_root_frame: ctx
                .cumulative_frame_nr_for(egui::ViewportId::ROOT)
                .saturating_add(1),
            action: DeferredCardTextAction::Open {
                path: path.to_owned(),
                target_instance: target.map(|doc| doc.doc.instance_id()),
                order,
            },
        };
        if !self.queue_card_text_operation(ctx, operation, force) {
            self.perform_card_text_open(ctx, path);
        }
    }

    fn queue_card_text_operation(
        &self,
        ctx: &Context,
        operation: DeferredCardTextOperation,
        force: bool,
    ) -> bool {
        let slot = card_text_slot(egui::ViewportId::ROOT).with("deferred_operations");
        let already_waiting = ctx.data(|data| {
            data.get_temp::<Vec<DeferredCardTextOperation>>(slot)
                .is_some_and(|operations| {
                    operations
                        .iter()
                        .any(|item| item.origin == operation.origin)
                })
        });
        if force || already_waiting || self.card_text_operation_blocked(ctx, &operation) {
            ctx.data_mut(|data| {
                let mut operations = data
                    .get_temp::<Vec<DeferredCardTextOperation>>(slot)
                    .unwrap_or_default();
                operations.push(operation);
                data.insert_temp(slot, operations);
            });
            request_card_text_input_repaint(ctx, self.current_viewport);
            true
        } else {
            false
        }
    }

    fn card_text_operation_blocked(
        &self,
        ctx: &Context,
        operation: &DeferredCardTextOperation,
    ) -> bool {
        match &operation.action {
            DeferredCardTextAction::Open { path, order, .. } => {
                if *order == CardOpenOrder::AfterQueuedInput
                    && card_text_input_has_pending_events(ctx, operation.origin)
                {
                    return true;
                }
                self.docs
                    .iter()
                    .find(|doc| doc.path.as_deref() == Some(path.as_path()))
                    .is_some_and(|doc| {
                        let owner = self
                            .document_windows
                            .get(&doc.key)
                            .copied()
                            .unwrap_or(egui::ViewportId::ROOT);
                        owner != operation.origin && card_text_input_has_pending_events(ctx, owner)
                    })
            }
            DeferredCardTextAction::SaveAll => std::iter::once(egui::ViewportId::ROOT)
                .chain(self.document_windows.values().copied())
                .any(|viewport| {
                    viewport != operation.origin
                        && card_text_input_has_pending_events(ctx, viewport)
                }),
            DeferredCardTextAction::Command { command, .. } => {
                card_text_input_has_pending_events(ctx, operation.origin)
                    || (matches!(command, CapturedCardTextCommand::Command(Cmd::SaveAll))
                        && std::iter::once(egui::ViewportId::ROOT)
                            .chain(self.document_windows.values().copied())
                            .any(|viewport| {
                                viewport != operation.origin
                                    && card_text_input_has_pending_events(ctx, viewport)
                            }))
            }
        }
    }

    fn perform_card_text_open(&mut self, ctx: &Context, path: &std::path::Path) {
        let previous = self
            .docs
            .iter()
            .find(|doc| doc.path.as_deref() == Some(path))
            .and_then(|doc| self.document_windows.get(&doc.key).copied());
        self.request_open(path);
        if let Some(viewport) = previous
            && !self
                .document_windows
                .values()
                .any(|owner| *owner == viewport)
        {
            let slot = card_text_slot(viewport).with("deferred_input");
            ctx.data_mut(|data| {
                if data
                    .get_temp::<DeferredCardTextInput>(slot)
                    .is_some_and(|pending| pending.events.is_empty())
                {
                    data.remove::<DeferredCardTextInput>(slot);
                }
            });
        }
    }

    fn finish_deferred_card_text_operations(&mut self, ctx: &Context) {
        let slot = card_text_slot(egui::ViewportId::ROOT).with("deferred_operations");
        let operations = ctx.data_mut(|data| {
            let operations = data
                .get_temp::<Vec<DeferredCardTextOperation>>(slot)
                .unwrap_or_default();
            data.remove::<Vec<DeferredCardTextOperation>>(slot);
            operations
        });
        let mut remaining = Vec::new();
        let mut origin_blocked = false;
        for operation in operations {
            if self.current_viewport == egui::ViewportId::ROOT
                && operation.origin != egui::ViewportId::ROOT
                && !self
                    .document_windows
                    .values()
                    .any(|owner| *owner == operation.origin)
            {
                match &operation.action {
                    DeferredCardTextAction::Open { path, .. } => {
                        self.toasts
                            .warning(format!("{}: {}", t("Could not open"), path.display()))
                    }
                    DeferredCardTextAction::SaveAll | DeferredCardTextAction::Command { .. } => {
                        self.toasts.warning(t("Not possible here"))
                    }
                };
                continue;
            }
            if operation.origin != self.current_viewport {
                remaining.push(operation);
                continue;
            }
            if origin_blocked
                || ctx.cumulative_frame_nr_for(egui::ViewportId::ROOT)
                    < operation.not_before_root_frame
                || self.card_text_operation_blocked(ctx, &operation)
            {
                origin_blocked = true;
                remaining.push(operation);
            } else {
                match operation.action {
                    DeferredCardTextAction::Open {
                        path,
                        target_instance,
                        ..
                    } => {
                        let target_changed = target_instance.is_some_and(|instance| {
                            !self.docs.iter().any(|doc| {
                                doc.path.as_deref() == Some(path.as_path())
                                    && doc.doc.instance_id() == instance
                            })
                        });
                        if target_changed {
                            self.toasts.warning(format!(
                                "{}: {}",
                                t("Could not open"),
                                path.display()
                            ));
                        } else {
                            self.perform_card_text_open(ctx, &path);
                        }
                    }
                    DeferredCardTextAction::SaveAll => {
                        let executing = slot.with("executing");
                        ctx.data_mut(|data| data.insert_temp(executing, true));
                        self.exec(ctx, Cmd::SaveAll);
                        ctx.data_mut(|data| data.remove::<bool>(executing));
                    }
                    DeferredCardTextAction::Command {
                        instance,
                        sheet,
                        root,
                        command,
                    } => {
                        if self.doc().is_some_and(|doc| {
                            doc.doc.instance_id() == instance
                                && doc.doc.active_index() == sheet
                                && doc.doc.sheet().root == root
                        }) && let Some(command) = self.resolve_card_text_command(command)
                        {
                            let executing = slot.with("executing");
                            ctx.data_mut(|data| data.insert_temp(executing, true));
                            self.exec(ctx, command);
                            ctx.data_mut(|data| data.remove::<bool>(executing));
                        } else {
                            self.toasts.warning(t("Not possible here"));
                        }
                    }
                }
                let added = ctx.data_mut(|data| {
                    let added = data
                        .get_temp::<Vec<DeferredCardTextOperation>>(slot)
                        .unwrap_or_default();
                    data.remove::<Vec<DeferredCardTextOperation>>(slot);
                    added
                });
                origin_blocked |= added
                    .iter()
                    .any(|item| item.origin == self.current_viewport);
                remaining.extend(added);
                ctx.request_repaint();
            }
        }
        if !remaining.is_empty() {
            ctx.data_mut(|data| data.insert_temp(slot, remaining));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }

    pub(crate) fn prepare_card_text_input(&self, ctx: &Context, input: &mut egui::RawInput) {
        let viewport = input.viewport_id;
        self.mark_card_text_input_scope(ctx, viewport);
        if viewport != egui::ViewportId::ROOT {
            return;
        }
        let slot = card_text_slot(viewport);
        let mut children: Vec<_> = self.document_windows.values().copied().collect();
        children.sort_unstable();
        children.dedup();
        for &child in &children {
            self.mark_card_text_input_scope(ctx, child);
        }
        ctx.data_mut(|data| data.insert_temp(slot.with("document_viewports"), children.clone()));
        if !input.viewport().close_requested() {
            return;
        }
        let authorized = ctx.data_mut(|data| {
            let authorized = data
                .get_temp::<bool>(slot.with("authorized_close"))
                .unwrap_or(false);
            data.remove::<bool>(slot.with("authorized_close"));
            authorized
        });
        if authorized {
            return;
        }
        let scoped_or_pending = std::iter::once(viewport).chain(children).any(|id| {
            let slot = card_text_slot(id);
            ctx.data(|data| {
                data.get_temp::<bool>(slot.with("input_scope"))
                    .unwrap_or(false)
                    || data
                        .get_temp::<DeferredCardTextInput>(slot.with("deferred_input"))
                        .is_some()
            })
        });
        if scoped_or_pending {
            ctx.input_for(viewport, |_| ());
            let frame = ctx.cumulative_frame_nr_for(viewport);
            ctx.data_mut(|data| {
                let mut deferred = data
                    .get_temp::<DeferredCardTextInput>(slot.with("deferred_input"))
                    .unwrap_or_default();
                deferred.close_after_frame.get_or_insert(frame + 1);
                data.insert_temp(slot.with("deferred_input"), deferred);
            });
            if let Some(info) = input.viewports.get_mut(&viewport) {
                info.events
                    .retain(|event| *event != egui::ViewportEvent::Close);
            }
            request_card_text_input_repaint(ctx, viewport);
        }
    }

    fn mark_card_text_input_scope(&self, ctx: &Context, viewport: egui::ViewportId) {
        let visible = self.visible_document_indices(viewport);
        let active = self
            .window_active_documents
            .get(&viewport)
            .and_then(|key| self.docs.iter().position(|doc| &doc.key == key))
            .filter(|index| visible.contains(index))
            .or_else(|| visible.contains(&self.active).then_some(self.active))
            .or_else(|| visible.first().copied());
        let eligible = active
            .and_then(|index| self.docs.get(index))
            .is_some_and(|doc| {
                let topic = doc.view.editing_topic().or_else(|| {
                    (doc.view.selection.len() == 1
                        && doc.view.board_selection.is_empty()
                        && doc.view.selected_object.is_none()
                        && doc.view.relationship_from.is_none())
                    .then(|| doc.view.primary())
                    .flatten()
                });
                topic.is_some_and(|id| {
                    doc.doc
                        .sheet()
                        .topic(id)
                        .and_then(|topic| topic.card)
                        .is_some_and(|card| matches!(card.kind, CardKind::Sticky | CardKind::Text))
                })
            });
        ctx.data_mut(|data| {
            data.insert_temp(card_text_slot(viewport).with("input_scope"), eligible)
        });
    }

    pub(crate) fn ribbon_active(&self) -> bool {
        if self.studio_enabled() {
            return false;
        }
        #[cfg(target_os = "windows")]
        return self.desktop_ribbon;
        #[cfg(target_os = "macos")]
        return self.native_menu_active();
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        false
    }

    pub(crate) fn inspector_visible(&self, ctx: &Context) -> bool {
        if self.studio_enabled() && compact_inspector_layout(ctx.content_rect().width()) {
            self.doc().is_some_and(|doc| doc.compact_inspector)
        } else {
            self.settings.show_format_panel
        }
    }

    pub(crate) fn set_inspector_visible(&mut self, ctx: &Context, visible: bool) {
        if self.studio_enabled() && compact_inspector_layout(ctx.content_rect().width()) {
            if let Some(doc) = self.doc_mut() {
                doc.compact_inspector = visible;
            }
        } else {
            self.settings.show_format_panel = visible;
        }
    }

    /// Picker completions arrive without the initiating viewport's egui context.
    pub(crate) fn reveal_inspector(&mut self) {
        self.settings.show_format_panel = true;
        if let Some(doc) = self.doc_mut() {
            doc.compact_inspector = true;
        }
    }

    /// Draws one frame of the whole application.
    pub fn draw(&mut self, ui: &mut Ui) {
        thinoda_ui::fonts::ensure_icon_font(ui.ctx());
        widgets::touch_activation_allowed(ui.ctx());
        if !self.launch_frame(ui) {
            return;
        }
        self.poll_clipboard(ui.ctx());
        let ctx = ui.ctx().clone();
        let viewport = if self.drawing_document_window {
            self.current_viewport
        } else {
            ctx.viewport_id()
        };
        let previous_active = self.active;
        let previous_viewport = self.current_viewport;
        self.current_viewport = viewport;
        self.activate_document_window(viewport);
        // Before any handler below can close a dialog.
        let canvas_was_blocked = self.canvas_blocked();
        if self.mode == CenterMode::Map
            && !self.task_table_visible()
            && self
                .visible_document_indices(viewport)
                .contains(&self.active)
            && let Some(error) = self.doc_mut().and_then(|document| {
                MapCanvas::finish_board_label_before_pointer_press(
                    ui,
                    &mut document.doc,
                    &mut document.view,
                )
            })
        {
            self.toasts.warning(format!(
                "{}: {}",
                t("Not possible here"),
                i18n::localize_model_error(&error.to_string())
            ));
        }
        self.mark_card_text_input_scope(&ctx, viewport);
        let frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|data| {
            data.insert_temp(card_text_slot(viewport).with("before_editor"), frame);
        });
        let visible_doc_before_chrome = self.doc().map(|doc| doc.key.clone());
        self.guard_table_draft(&ctx);
        self.prepare_keymap(&ctx);
        // Menus can dismiss an open popup before its own input field is drawn.
        self.protect_labels_ime(&ctx);
        self.protect_ai_prompt_input(&ctx);
        self.protect_drawio_link_ime(&ctx);
        if self.palette.open {
            let id = egui::Id::unique("thinoda_command_palette_input");
            if self.dialogs.palette_composing || ctx.memory(|memory| memory.has_focus(id)) {
                thinoda_canvas::protect_ime_candidate_keys(
                    &ctx,
                    id,
                    &mut self.dialogs.palette_composing,
                );
            }
        } else {
            self.dialogs.palette_composing = false;
        }
        if let Some(draft) = &mut self.dialogs.rename_sheet {
            thinoda_canvas::protect_ime_candidate_keys(
                &ctx,
                egui::Id::unique("thinoda_rename_input"),
                &mut draft.ime_composing,
            );
            if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
                self.dialogs.rename_sheet = None;
            }
        }
        if self.doc().is_some_and(|doc| {
            doc.view.editing_board_object().is_some() && doc.view.label_font_families.is_none()
        }) {
            let names = self.label_font_families.get_or_insert_with(|| {
                self.fonts
                    .names()
                    .iter()
                    .filter(|name| {
                        !name.trim().is_empty()
                            && name.len() <= thinoda_core::rich_text::MAX_INLINE_FONT_FAMILY_BYTES
                            && !name.chars().any(char::is_control)
                            && !matches!(name.as_str(), "sans-serif" | "monospace")
                    })
                    .cloned()
                    .collect()
            });
            let names = names.clone();
            if let Some(doc) = self.doc_mut() {
                doc.view.label_font_families = Some(names);
            }
        }
        let font_source = self.doc().map(|doc| (doc.key.clone(), doc.doc.state_id()));
        let draft_font_source: std::collections::BTreeSet<_> = self
            .doc()
            .into_iter()
            .flat_map(|doc| {
                doc.view
                    .board_label_draft_font_families()
                    .chain(doc.view.title_draft_font_families())
            })
            .map(str::to_owned)
            .collect();
        let preferred_fallback = (!crate::files::is_web())
            .then_some(self.settings.default_cjk_font.as_deref())
            .flatten();
        if font_source != self.font_source
            || draft_font_source != self.draft_font_source
            || self.fonts.preferred_fallback() != preferred_fallback
        {
            let families: std::collections::BTreeSet<_> =
                self.doc()
                    .into_iter()
                    .flat_map(|doc| doc.doc.workbook().sheets.iter())
                    .flat_map(sheet_font_families)
                    .chain(
                        self.settings
                            .quick_styles
                            .iter()
                            .filter_map(|style| style.style.font_family.as_ref()),
                    )
                    .chain(
                        self.settings.custom_themes.iter().flat_map(|custom| {
                            custom.font_family.iter().chain(custom.roles.fonts())
                        }),
                    )
                    .chain(draft_font_source.iter())
                    .cloned()
                    .collect();
            for name in self.fonts.ensure(&ctx, families, preferred_fallback) {
                log::warn!("Font unavailable: {name}");
                self.toasts.warning(format!(
                    "{}: {name}. {}",
                    t("Font unavailable"),
                    t("Using the default font; the requested name is preserved.")
                ));
            }
            self.font_source = font_source;
            self.draft_font_source = draft_font_source;
        }
        self.apply_appearance(&ctx);
        if viewport == egui::ViewportId::ROOT {
            self.updates.show(ui);
        }
        self.handle_close_request(&ctx);
        self.handle_sheet_paste(&ctx);
        self.poll_map_shot(&ctx);
        let popup_was_open = egui::Popup::is_any_open(&ctx) || compact_selection_menu_open(&ctx);
        let card_popup_open = ctx
            .data(|data| data.get_temp::<bool>(card_text_slot(viewport).with("font_popup")))
            .unwrap_or(false);
        if popup_was_open
            && card_popup_open
            && self.doc().is_some_and(|doc| {
                doc.view.editing_topic().is_some() && !doc.view.title_ime_active(&ctx)
            })
            && ctx.memory(|memory| memory.has_focus(MapCanvas::title_editor_id()))
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            // The canvas runs before the companion popup; dismiss it before
            // the title editor can interpret Escape as canceling the draft.
            egui::Popup::close_all(&ctx);
        }
        let compact_slot = format_menu::area_id(&ctx).with("compact_popup");
        if compact_selection_menu_open(&ctx)
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            let nested_popup = egui::Popup::is_any_open(&ctx);
            egui::Popup::close_all(&ctx);
            if !nested_popup {
                format_menu::set_compact_open(&ctx, false);
                let dismiss_card = self.card_text_target().is_some_and(|_| {
                    self.doc()
                        .is_some_and(|doc| doc.view.editing_topic().is_none())
                });
                let focus = if dismiss_card {
                    if let Some(doc) = self.doc() {
                        let owner = format_menu::owner(&doc.doc, &doc.view);
                        let slot = card_text_slot(viewport);
                        ctx.data_mut(|data| {
                            data.remove::<CardTextTarget>(slot);
                            data.insert_temp(slot.with("dismissed"), owner);
                        });
                    }
                    Some(MapCanvas::id())
                } else {
                    ctx.data(|data| data.get_temp::<egui::Id>(compact_slot.with("button")))
                };
                if let Some(focus) = focus {
                    ctx.memory_mut(|memory| memory.request_focus(focus));
                }
            }
        }
        if !self.workspace_blocked()
            && !popup_was_open
            && ctx.memory(|m| m.top_modal_layer().is_none())
        {
            self.global_shortcuts(&ctx);
            self.insert_shortcuts(&ctx);
        }

        let visible_documents = self.visible_document_indices(viewport);
        let show_doc = visible_documents.contains(&self.active);
        let show_zen_label_status = self.zen
            && show_doc
            && self.mode == CenterMode::Map
            && !self.task_table_visible()
            && self
                .doc()
                .is_some_and(|doc| doc.view.editing_board_object().is_some());
        if !self.zen {
            egui::Panel::top("thinoda_topbar")
                .exact_size(if self.studio_enabled() {
                    studio::HEADER_HEIGHT
                } else if self.ribbon_active() {
                    56.0
                } else {
                    Tokens::TOOLBAR_HEIGHT
                })
                .frame(
                    egui::Frame::new()
                        .fill(Palette::of(&ctx).surface)
                        .inner_margin(Margin::symmetric(8, 6)),
                )
                .show(ui, |ui| {
                    if self.workspace_blocked() {
                        ui.disable();
                    }
                    if self.studio_enabled() {
                        self.studio_header(ui, show_doc);
                    } else {
                        self.top_bar(ui);
                    }
                });
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            if self.ribbon_active() {
                if show_doc && self.mode == CenterMode::Outliner {
                    self.show_outliner_ribbon(ui);
                } else {
                    self.show_ribbon(ui);
                }
            }
            if show_doc {
                egui::Panel::bottom("thinoda_statusbar")
                    .exact_size(30.0)
                    .frame(
                        egui::Frame::new()
                            .fill(Palette::of(&ctx).surface)
                            .inner_margin(Margin::symmetric(8, 3)),
                    )
                    .show(ui, |ui| {
                        if self.workspace_blocked() {
                            ui.disable();
                        }
                        self.bottom_bar(ui);
                    });
                if self.ai.chat.open {
                    let panel = if compact_inspector_layout(ctx.content_rect().width()) {
                        egui::Panel::bottom("thinoda_compact_chat")
                            .exact_size(ui.available_height() * 0.62)
                    } else {
                        egui::Panel::right("thinoda_ai_chat")
                            .default_size(344.0)
                            .size_range(240.0..=480.0)
                    };
                    panel
                        .frame(
                            egui::Frame::new()
                                .fill(Palette::of(&ctx).surface)
                                .inner_margin(Margin::same(10)),
                        )
                        .show(ui, |ui| {
                            if self.workspace_blocked() {
                                ui.disable();
                            }
                            self.ai_chat_panel(ui);
                        });
                } else if self.inspector_visible(&ctx) {
                    let width = ctx.content_rect().width();
                    let panel = if self.studio_enabled() && compact_inspector_layout(width) {
                        egui::Panel::bottom("thinoda_studio_inspector")
                            .exact_size(ui.available_height() * 0.56)
                    } else if compact_inspector_layout(width) {
                        // Leave room for the left toolbox and the right inspector rail, but never
                        // drop below the content's 240pt minimum (long locales overflow narrower).
                        egui::Panel::right("thinoda_format")
                            .exact_size((width - 128.0).clamp(240.0, 320.0))
                    } else {
                        egui::Panel::right("thinoda_format")
                            .default_size(280.0)
                            .size_range(240.0..=420.0)
                    };
                    panel
                        .frame(
                            egui::Frame::new()
                                .fill(Palette::of(&ctx).surface)
                                .inner_margin(Margin::same(10)),
                        )
                        .show(ui, |ui| {
                            if self.workspace_blocked() {
                                ui.disable();
                            }
                            self.sidebar(ui);
                        });
                }
            }
        } else if show_zen_label_status {
            egui::Panel::bottom("thinoda_label_edit_status")
                .exact_size(30.0)
                .frame(
                    egui::Frame::new()
                        .fill(Palette::of(&ctx).surface)
                        .inner_margin(Margin::symmetric(8, 3)),
                )
                .show(ui, |ui| {
                    if let Some(doc) = self.doc() {
                        board_label_edit_status(ui, &doc.view, ui.available_width());
                    }
                });
        }

        if popup_was_open && !egui::Popup::is_any_open(&ctx) {
            ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        }
        if self.search.open
            && !self.palette.open
            && !self.any_modal_open()
            && !self.dialogs.settings
            && !popup_was_open
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.search.open = false;
            self.apply_search_filter();
        }
        if visible_doc_before_chrome.as_ref() != self.doc().map(|doc| &doc.key)
            && let Some(previous) = visible_doc_before_chrome
            && let Some(doc) = self.docs.iter_mut().find(|doc| doc.key == previous)
        {
            doc.suspend_ink(&ctx);
        }
        if show_doc
            && (self.mode != CenterMode::Map || self.task_table_visible())
            && let Some(doc) = self.doc_mut()
        {
            doc.suspend_ink(&ctx);
        }
        for &index in &visible_documents {
            if index != self.active
                && let Some(doc) = self.docs.get_mut(index)
            {
                doc.suspend_ink(&ctx);
            }
        }

        let show_board_controls = show_doc
            && self.mode == CenterMode::Map
            && !self.task_table_visible()
            && !self.zen
            && !self.any_modal_open()
            && !self.dialogs.settings;
        let show_ink_options = show_board_controls
            && self
                .doc()
                .is_some_and(|doc| crate::board_ui::has_ink_options(doc.view.board_tool));
        let show_object_options = show_board_controls && self.has_board_object_options();
        let card_text_open = if show_doc
            && self.mode == CenterMode::Map
            && !self.task_table_visible()
            && !self.search.open
            && !self.palette.open
            && !self.any_modal_open()
            && !self.dialogs.settings
            && !self.dialogs.about
        {
            self.card_text_toolbar(ui, show_ink_options || show_object_options)
        } else {
            ctx.data_mut(|data| {
                data.remove::<CardTextTarget>(card_text_slot(self.current_viewport));
            });
            false
        };

        let center = egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                // Map Shot captures this pass; never tint the photo as disabled.
                if self.workspace_blocked() && !self.map_shot.requested && !self.map_shot.capturing
                {
                    ui.disable();
                }
                if !show_doc {
                    self.home(ui);
                } else if self.mode == CenterMode::Outliner {
                    self.outliner(ui, false);
                } else if self.task_table_visible() {
                    self.tree_table_ui(ui);
                } else {
                    if self
                        .doc()
                        .is_some_and(|doc| doc.doc.sheet().structure == Structure::TreeTable)
                        && ui.button(t("Tree Table")).clicked()
                        && widgets::touch_activation_allowed(&ctx)
                    {
                        self.tree_table.map_preview = false;
                    }
                    self.preserve_zen_label_status_center(ui, show_zen_label_status);
                    self.map(ui);
                }
            });
        self.finish_card_text_focus_handoff(&ctx);
        self.finish_deferred_card_text_commands(&ctx);
        self.finish_card_context_section(&ctx);

        let (board_toolbar, editing_toolbar, options_toolbar) = if show_board_controls {
            let ink_toolbar = if show_ink_options && !card_text_open && !show_object_options {
                self.ink_options_toolbar(&ctx, center.response.rect, card_text_open)
            } else {
                Self::close_ink_option_popups(&ctx, self.current_viewport);
                None
            };
            let object_toolbar = if show_object_options {
                self.board_object_options_toolbar(&ctx, center.response.rect, card_text_open)
            } else {
                Self::close_connector_popups(&ctx, self.current_viewport);
                None
            };
            if show_object_options != self.has_board_object_options() {
                ctx.request_repaint();
            }
            let options_toolbar = ink_toolbar.or(object_toolbar);
            let editing_toolbar = None;
            let board_toolbar = if (card_text_open || options_toolbar.is_some())
                && !crate::board_ui::board_toolbar_fits_below_context(center.response.rect)
            {
                None
            } else {
                let selection_menu = if card_text_open
                    || self
                        .doc()
                        .is_some_and(|doc| doc.view.editing_board_object().is_some())
                {
                    ctx.memory(|memory| memory.area_rect(format_menu::area_id(&ctx)))
                } else {
                    options_toolbar
                };
                self.board_toolbar(
                    &ctx,
                    center.response.rect,
                    editing_toolbar.or(selection_menu),
                )
            };
            self.board_layers_panel(&ctx, center.response.rect);
            self.armed_shape_hint(&ctx, center.response.rect);
            (board_toolbar, editing_toolbar, options_toolbar)
        } else {
            Self::close_connector_popups(&ctx, self.current_viewport);
            Self::close_ink_option_popups(&ctx, self.current_viewport);
            (None, None, None)
        };
        if show_doc
            && compact_inspector_layout(ctx.content_rect().width())
            && !self.studio_enabled()
            && !self.zen
            && !self.ai.chat.open
            && !self.any_modal_open()
            && !self.dialogs.settings
        {
            self.compact_inspector_rail(&ctx, center.response.rect);
        }

        if show_doc
            && self.mode == CenterMode::Map
            && !self.task_table_visible()
            && !self.search.open
            && !self.palette.open
            && !self.any_modal_open()
            && !self.dialogs.settings
            && !card_text_open
            && options_toolbar.is_none()
            && !self.has_board_object_options()
            && !self.other_selection_menu(&ctx, center.response.rect)
        {
            self.topic_toolbar(&ctx, board_toolbar, editing_toolbar, None);
        }
        if compact_selection_menu_open(&ctx) && !format_menu::claimed(&ctx) {
            format_menu::set_compact_open(&ctx, false);
        }

        if show_doc && self.search.open && !self.map_shot.active() && !self.printing.active() {
            self.search_bar(&ctx);
        }
        if show_doc && !self.any_modal_open() && !self.dialogs.settings {
            self.ink_recovery_ui(&ctx);
        }
        self.update_search();

        // Command palette.
        let mut cmds = self.command_catalog(&ctx);
        self.add_quick_style_commands(&mut cmds);
        self.add_custom_theme_commands(&mut cmds);
        let list: Vec<thinoda_ui::Command> = cmds
            .iter()
            .filter(|(cmd, _)| self.command_available(cmd))
            .map(|(_, c)| c.clone())
            .collect();
        if let Some(id) =
            self.palette
                .show_localized(&ctx, &list, t("Type a command…"), t("No results"))
            && let Some((cmd, _)) = cmds.iter().find(|(_, c)| c.id == id)
        {
            self.exec(&ctx, cmd.clone());
        }

        self.labels_popup(&ctx);
        self.quick_style_dialog(&ctx);
        self.theme_editor_dialog(&ctx);
        self.guide_dialog(&ctx);
        self.shortcuts_dialog(&ctx);
        let board_modal_was_open = self.dialogs.board_export.is_some();
        if !self.map_shot.active() {
            self.dialogs_ui(&ctx);
            self.ai_prompt_dialog(&ctx);
            self.ai_busy_overlay(&ctx);
            self.file_busy_overlay(&ctx);
            self.ai_review_window(&ctx);
            self.saved_prompt_dialog(&ctx);
        }
        self.map_shot_dialog(&ctx);
        if !board_modal_was_open && self.dialogs.board_export.is_none() {
            self.print_dialog(&ctx);
        }
        self.planning_dialog(&ctx);
        self.zones_window(&ctx);
        self.zone_dialog(&ctx);
        if !board_modal_was_open && self.dialogs.board_export.is_none() {
            self.presentation_dialog(&ctx);
        }
        self.legal_dialog(&ctx);
        if !self.map_shot.requested && !self.map_shot.capturing {
            let modal_open = self.workspace_blocked();
            let strip =
                if !modal_open && (self.dialogs.settings || !self.file_activity().is_empty()) {
                    self.toasts.bottom_strip(&ctx)
                } else {
                    None
                };
            self.toasts
                .show_localized(&ctx, modal_open, strip, t("Dismiss"));
        }
        if let Some(d) = self.doc() {
            self.capture_map_shot(&ctx, d.view.canvas_rect());
        }
        self.housekeeping(&ctx);
        if viewport == egui::ViewportId::ROOT && !self.drawing_document_window {
            self.draw_document_windows(&ctx);
            self.gantt_window(&ctx);
            #[cfg(not(target_arch = "wasm32"))]
            self.pitch_window(&ctx);
            #[cfg(target_arch = "wasm32")]
            if !board_modal_was_open && self.dialogs.board_export.is_none() {
                self.pitch_window(&ctx);
            }
        } else {
            let returned_home = viewport != egui::ViewportId::ROOT
                && self.active == self.docs.len()
                && !self
                    .document_windows
                    .values()
                    .any(|owner| *owner == viewport);
            if self.active < self.docs.len()
                && self
                    .visible_document_indices(viewport)
                    .contains(&self.active)
                && let Some(doc) = self.docs.get(self.active)
            {
                self.window_active_documents
                    .insert(viewport, doc.key.clone());
            }
            if !returned_home {
                self.active = previous_active;
            }
        }
        self.finish_deferred_card_text_operations(&ctx);
        if canvas_was_blocked && !self.canvas_blocked() {
            self.redraw_after_modal(&ctx);
        }
        self.mark_card_text_input_scope(&ctx, viewport);
        if card_text_input_needs_repaint(&ctx, viewport) {
            request_card_text_input_repaint(&ctx, viewport);
        }
        self.current_viewport = previous_viewport;
    }

    fn draw_document_windows(&mut self, ctx: &egui::Context) {
        let mut seen = std::collections::HashSet::new();
        let windows: Vec<_> = self
            .document_windows
            .iter()
            .filter_map(|(key, viewport)| {
                if !seen.insert(*viewport) {
                    return None;
                }
                let active_key = self
                    .window_active_documents
                    .get(viewport)
                    .filter(|active| self.document_windows.get(*active) == Some(viewport))
                    .cloned()
                    .unwrap_or_else(|| key.clone());
                let title = self
                    .docs
                    .iter()
                    .find(|doc| doc.key == active_key)
                    .map(|doc| {
                        doc.path
                            .as_ref()
                            .and_then(|path| path.file_name())
                            .map_or_else(|| doc.title(), |name| name.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| t("Untitled").to_owned());
                Some((*viewport, active_key, title))
            })
            .collect();

        for (viewport, active_key, title) in windows {
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("{title} — Thinoda"))
                .with_inner_size([1280.0, 800.0])
                .with_min_inner_size([720.0, 480.0]);
            let previous_viewport = self.current_viewport;
            let previous_active = self.active;
            self.current_viewport = viewport;
            self.drawing_document_window = true;
            self.window_active_documents
                .insert(viewport, active_key.clone());
            self.mark_card_text_input_scope(ctx, viewport);
            // eframe embeds every viewport on mobile; iPadOS document windows
            // get their own UIWindow in the scene that requested them.
            #[cfg(target_os = "ios")]
            let embedded = ctx.embed_viewports();
            #[cfg(target_os = "ios")]
            ctx.set_embed_viewports(false);
            ctx.show_viewport_immediate(viewport, builder, |ui, _class| {
                #[cfg(target_os = "ios")]
                ui.ctx().set_embed_viewports(embedded);
                self.activate_document_window(viewport);
                #[cfg(target_os = "macos")]
                let native_menu_focused = ui
                    .ctx()
                    .input(|input| input.viewport().focused.unwrap_or(false));
                #[cfg(target_os = "macos")]
                if native_menu_focused {
                    self.poll_native_menus(ui.ctx());
                }
                #[cfg(target_os = "ios")]
                self.draw_scene_window(ui, viewport);
                #[cfg(not(target_os = "ios"))]
                self.draw(ui);
                #[cfg(target_os = "macos")]
                if native_menu_focused {
                    self.sync_native_menus(ui.ctx());
                }
            });
            #[cfg(target_os = "ios")]
            ctx.set_embed_viewports(embedded);
            self.drawing_document_window = false;
            self.current_viewport = previous_viewport;
            let returned_home = !self
                .document_windows
                .values()
                .any(|owner| *owner == viewport)
                && self.active == self.docs.len();
            if !returned_home {
                self.active = previous_active;
            }
        }
    }

    /// egui-winit reports the key window's safe area to every viewport, so a
    /// document window scopes itself to its own scene's insets instead.
    #[cfg(target_os = "ios")]
    fn draw_scene_window(&mut self, ui: &mut egui::Ui, viewport: egui::ViewportId) {
        let insets = self.scene_windows.scene_of(viewport).and_then(|scene| {
            crate::ios_bridge::with_host(|host| Ok(host.window_insets(scene)))
                .ok()
                .flatten()
        });
        let rect = ui.ctx().viewport_rect() - insets.unwrap_or_default() / ui.ctx().zoom_factor();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(rect));
            self.draw(ui);
        });
    }

    fn workspace_blocked(&self) -> bool {
        self.palette.open || self.any_modal_open()
    }

    /// Whether a dialog replaces the interactive canvas with a snapshot.
    fn canvas_blocked(&self) -> bool {
        self.workspace_blocked() || self.dialogs.settings || self.dialogs.about
    }

    /// Runs another pass right after a dialog closed. egui routes a press to the
    /// widgets of the previous pass, so without it a click that arrives before
    /// two more frames were drawn hits the closed dialog or no canvas at all.
    fn redraw_after_modal(&mut self, ctx: &Context) {
        ctx.request_discard("dialog closed");
        // Only a pass of this frame gets no input of its own.
        self.modal_closed_pass = ctx
            .will_discard()
            .then(|| (ctx.viewport_id(), ctx.cumulative_pass_nr()));
    }

    /// Whether egui still reports the modal layer of a dialog closed in the last pass.
    fn modal_just_closed(&self, ctx: &Context) -> bool {
        self.modal_closed_pass.is_some_and(|(viewport, pass)| {
            viewport == ctx.viewport_id() && pass + 1 == ctx.cumulative_pass_nr()
        })
    }

    pub(crate) fn any_modal_open(&self) -> bool {
        if self.dialogs.masked_copy
            || self.cloud_program.modal_open()
            || self.cloud_changes.modal_open()
            || self.fim_node_modal_open()
            || self.fim_hierarchy_review_open()
            || self.fim.consent.is_some()
            || self.planning.editing()
            || self.zones.editing()
            || self.pitch.blocks_map()
            || self.printing.active()
            || self.map_shot.active()
            || self.label_editor.is_some()
            || self.quick_style_dialog.is_some()
            || self.theme_dialog.is_some()
            || self.dialogs.guide.open
            || self.dialogs.shortcuts
            || self.dialogs.legal.open
            || self.dialogs.symbol_export.is_some()
            || self.dialogs.note_export.is_some()
            || self.dialogs.board_export.is_some()
            || self.dialogs.drawio_link.is_some()
        {
            return true;
        }
        let d = &self.dialogs;
        d.close.is_some()
            || d.mindmanager_save.is_some()
            || d.mindmanager_export
            || d.powerpoint_export
            || d.illustrated_export.is_some()
            || !d.imports.is_empty()
            || d.conflict.is_some()
            || d.rename_sheet.is_some()
            || d.delete_sheet.is_some()
            || !d.recovery.is_empty()
            || self.ai.prompt.is_some()
            || self.ai.prompt_editor.is_some()
            || self.ai.chat.confirming_history()
            || self.dialogs.confirm_smart_discard
    }

    // ----- top bar ----------------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut cmd: Option<Cmd> = None;
        let touch_allowed = widgets::touch_activation_allowed(&ctx);
        let visible_documents = self.visible_document_indices(self.current_viewport);
        let outline_category = if self.ribbon_active()
            && self.mode == CenterMode::Outliner
            && visible_documents.contains(&self.active)
            && !self.any_modal_open()
            && !self.dialogs.settings
            && !self.dialogs.about
            && !self.palette.open
            && self.launch.is_none()
            && !ctx.text_edit_focused()
        {
            crate::menus::MENU_ACCESS_KEYS
                .into_iter()
                .position(|key| ctx.input_mut(|input| input.consume_key(Modifiers::ALT, key)))
        } else {
            None
        };
        let category_request = egui::Id::unique(("outline_menu_category", self.current_viewport));
        if let Some(category) = outline_category {
            ctx.data_mut(|data| {
                data.insert_temp(category_request, category);
                data.insert_temp(category_request.with("reset_scroll"), true);
            });
        }
        let inline_menu_bar = !cfg!(target_arch = "wasm32")
            && ctx.os() == egui::os::OperatingSystem::Nix
            && ctx.content_rect().width() >= 1400.0 * self.settings.ui_scale.clamp(0.5, 3.0);
        ui.horizontal_centered(|ui| {
            if inline_menu_bar {
                self.main_menu_bar(ui, &mut cmd);
            } else if !cfg!(target_os = "windows")
                || !self.ribbon_active()
                || (self.mode == CenterMode::Outliner && visible_documents.contains(&self.active))
            {
                let menu = guarded_menu_button(
                    ui,
                    RichText::new(icons::MENU).size(icons::SIZE_TOOLBAR),
                    |ui| self.main_menu(ui, &mut cmd),
                );
                let response = menu
                    .response
                    .accessible_name(t("Main Menu"))
                    .on_hover_text(t("Main Menu"));
                let popup_id = egui::Popup::menu(&response).get_id();
                if outline_category.is_some() {
                    response.request_focus();
                    egui::Popup::open_id(&ctx, popup_id);
                    ctx.request_repaint();
                } else if response.clicked() || !egui::Popup::is_id_open(&ctx, popup_id) {
                    ctx.data_mut(|data| {
                        data.remove_temp::<usize>(category_request);
                        data.remove_temp::<bool>(category_request.with("reset_scroll"));
                    });
                }
            }
            let header_width = ctx.content_rect().width();
            let compact_header = header_width < 640.0;
            let very_compact_header = header_width < 480.0;
            let (can_undo, can_redo) = self.doc().map_or((false, false), |d| {
                let draft_changed = d.has_inspector_changes();
                (
                    d.doc.can_undo() || draft_changed,
                    d.doc.can_redo() && !draft_changed,
                )
            });
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            if self.ribbon_active() {
                self.quick_access_toolbar(ui);
            }
            if !self.ribbon_active() && !very_compact_header {
                if ui
                    .add_enabled_ui(can_undo, |ui| {
                        widgets::icon_button(ui, icons::UNDO, t("Undo"), false)
                    })
                    .inner
                    .clicked()
                {
                    cmd = Some(Cmd::Canvas(Action::Undo));
                }
                if ui
                    .add_enabled_ui(can_redo, |ui| {
                        widgets::icon_button(ui, icons::REDO, t("Redo"), false)
                    })
                    .inner
                    .clicked()
                {
                    cmd = Some(Cmd::Canvas(Action::Redo));
                }
            }
            widgets::vdivider(ui);
            let action_slot = Tokens::ICON_BUTTON + ui.spacing().item_spacing.x;
            let min_tabs_width =
                2.0 * (ui.spacing().interact_size.y + ui.spacing().item_spacing.x) + action_slot;
            let full_actions_width = 5.0 * action_slot
                + ui.spacing().interact_size.x.max(Tokens::ICON_BUTTON)
                + ui.spacing().item_spacing.x;
            let show_actions = !compact_inspector_layout(header_width)
                && ui.available_width() >= min_tabs_width + 3.0 * action_slot;
            let show_extra_actions = show_actions
                && !compact_header
                && ui.available_width() >= min_tabs_width + full_actions_width;
            let actions_width = if show_extra_actions {
                full_actions_width
            } else if show_actions {
                3.0 * action_slot
            } else {
                0.0
            };
            let tabs_width = (ui.available_width() - actions_width).max(0.0);
            let (selected, new_tab, close_tab) = document_tabs(
                ui,
                tabs_width,
                &self.docs,
                &visible_documents,
                self.current_viewport,
                self.active,
            );
            if touch_allowed {
                if let Some(index) = selected {
                    self.active = index;
                }
                if let Some(index) = close_tab {
                    cmd = Some(Cmd::CloseTab(index));
                }
                if new_tab {
                    cmd = Some(Cmd::Home);
                }
            }

            if show_actions {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let format = widgets::icon_button(
                        ui,
                        icons::FORMAT,
                        t("Format Panel"),
                        self.doc().is_some()
                            && self.settings.show_format_panel
                            && self.sidebar_family == SidebarFamily::Format,
                    );
                    if format.clicked() {
                        cmd = Some(Cmd::ToggleFormatPanel);
                    }
                    let symbols = widgets::icon_button(
                        ui,
                        icons::MARKER,
                        t("Symbols"),
                        self.doc().is_some()
                            && self.settings.show_format_panel
                            && self.sidebar_family == SidebarFamily::Symbols,
                    );
                    if symbols.clicked() {
                        cmd = Some(Cmd::ToggleSymbolsPanel);
                    }
                    if show_extra_actions {
                        ui.add_enabled_ui(
                            EXPORT_MENU
                                .iter()
                                .any(|f| self.command_available(&Cmd::Export(*f))),
                            |ui| {
                                guarded_menu_button(ui, RichText::new(icons::EXPORT), |ui| {
                                    self.render_menu_entries(
                                        ui,
                                        &crate::menus::file_exports(),
                                        &mut cmd,
                                    );
                                })
                                .response
                                .accessible_name(t("Export"))
                                .on_hover_text(t("Export"));
                            },
                        );
                        if widgets::icon_button(ui, icons::ZEN, t("Zen Mode"), self.zen).clicked() {
                            cmd = Some(Cmd::ToggleZen);
                        }
                    }
                    let outl = self.mode == CenterMode::Outliner;
                    // A toggle: the same Outliner icon as the command, highlighted while active.
                    let outliner = widgets::icon_button(ui, icons::OUTLINER, t("Outliner"), outl);
                    if outliner.clicked() {
                        cmd = Some(Cmd::ToggleOutliner);
                    }
                    if show_extra_actions
                        && widgets::icon_button(ui, icons::SEARCH, t("Find…"), self.search.open)
                            .clicked()
                    {
                        cmd = Some(Cmd::Find);
                    }
                });
            }
        });
        if touch_allowed && let Some(c) = cmd {
            self.exec(&ctx, c);
        }
    }

    fn main_menu(&mut self, ui: &mut Ui, cmd: &mut Option<Cmd>) {
        use crate::menus::MenuEntry;

        let request = egui::Id::unique(("outline_menu_category", self.current_viewport));
        let category = ui.data(|data| data.get_temp::<usize>(request));
        let entries = self.main_menu_entries();
        if let Some(MenuEntry::Submenu { label, entries }) =
            category.and_then(|category| entries.get(category))
        {
            let heading = ui.label(RichText::new(label).strong());
            if ui
                .data_mut(|data| data.remove_temp::<bool>(request.with("reset_scroll")))
                .unwrap_or(false)
            {
                heading.scroll_to_me(Some(Align::Min));
            }
            ui.separator();
            self.render_menu_entries(ui, entries, cmd);
        } else {
            self.render_menu_entries(ui, &entries, cmd);
        }
    }

    fn main_menu_bar(&mut self, ui: &mut Ui, cmd: &mut Option<Cmd>) {
        for entry in self.main_menu_entries() {
            if let crate::menus::MenuEntry::Submenu { label, entries } = entry {
                let enabled = self.menu_entries_available(&entries);
                ui.add_enabled_ui(enabled, |ui| {
                    menu_button(ui, label, |ui| self.render_menu_entries(ui, &entries, cmd));
                });
            }
        }
    }

    pub(crate) fn render_menu_entries(
        &mut self,
        ui: &mut Ui,
        entries: &[crate::menus::MenuEntry],
        cmd: &mut Option<Cmd>,
    ) {
        let width = (ui.ctx().content_rect().width() - 32.0).max(0.0);
        ui.set_min_width(width.min(220.0));
        if let Some(path_id) = ui.data(|data| data.get_temp::<egui::Id>(drill_path_key())) {
            self.render_drill_menu(
                ui,
                path_id,
                entries,
                |app, entry| match entry {
                    crate::menus::MenuEntry::Submenu { label, entries } => {
                        Some((label, entries, app.menu_entries_available(entries)))
                    }
                    _ => None,
                },
                |app, ui, entry| app.render_menu_entry(ui, entry, cmd),
            );
            return;
        }
        for entry in entries {
            self.render_menu_entry(ui, entry, cmd);
        }
    }

    /// Shows one submenu level at a time, with Back, so every item stays a popup sibling.
    fn render_drill_menu<'a, E>(
        &mut self,
        ui: &mut Ui,
        path_id: egui::Id,
        entries: &'a [E],
        submenu: impl Fn(&Self, &'a E) -> Option<(&'a str, &'a [E], bool)>,
        mut render: impl FnMut(&mut Self, &mut Ui, &'a E),
    ) {
        ui.set_width((ui.ctx().content_rect().width() - 32.0).clamp(1.0, 340.0));
        ui.spacing_mut().interact_size.y = 36.0;
        let chevron = if thinoda_ui::fonts::ensure_icon_symbol(ui.ctx(), icons::CHEVRON_RIGHT) {
            icons::CHEVRON_RIGHT
        } else {
            ">"
        };
        let mut path: Vec<usize> = ui.data(|data| data.get_temp(path_id)).unwrap_or_default();
        let mut level = entries;
        let mut heading = None;
        for (depth, index) in path.iter().enumerate() {
            match level.get(*index).and_then(|entry| submenu(self, entry)) {
                Some((label, entries, _)) => {
                    heading = Some(label);
                    level = entries;
                }
                _ => {
                    path.truncate(depth);
                    break;
                }
            }
        }
        let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
        let mut next = None;
        if let Some(heading) = heading {
            ui.horizontal(|ui| {
                if ui
                    .button(format!("{} {}", icons::ARROW_LEFT, t("Back")))
                    .accessible_name(t("Back"))
                    .clicked()
                    && touch_allowed
                {
                    next = Some(path[..path.len() - 1].to_vec());
                }
                ui.add(egui::Label::new(RichText::new(heading).strong()).truncate())
                    .on_hover_text(heading);
            });
            ui.separator();
        }
        for (index, entry) in level.iter().enumerate() {
            if let Some((label, _, enabled)) = submenu(self, entry) {
                let opened = ui
                    .add_enabled_ui(enabled, |ui| {
                        ui.add(egui::Button::new(label).right_text(chevron).truncate())
                            .accessible_name(label)
                    })
                    .inner
                    .clicked();
                if opened && touch_allowed {
                    next = Some(path.iter().copied().chain([index]).collect());
                }
            } else {
                render(self, ui, entry);
            }
        }
        if let Some(next) = next {
            ui.scroll_to_rect(egui::Rect::from_pos(ui.min_rect().min), Some(Align::Min));
            ui.data_mut(|data| data.insert_temp(path_id, next));
            ui.ctx().request_repaint();
        }
    }

    fn render_menu_entry(
        &mut self,
        ui: &mut Ui,
        entry: &crate::menus::MenuEntry,
        cmd: &mut Option<Cmd>,
    ) {
        use crate::menus::MenuEntry;
        match entry {
            MenuEntry::Command { label, command } => {
                let shortcut = Self::shortcut_hint_for_mode(ui.ctx(), command, self.mode);
                let response = ui
                    .add_enabled_ui(self.command_available(command), |ui| {
                        let mut glyph = crate::command_icons::command_glyph(command);
                        let checked = self.menu_checked(ui.ctx(), command);
                        if checked {
                            glyph.symbol = icons::CHECK;
                            glyph.badge = None;
                        }
                        let row = thinoda_ui::ribbon::menu_item(ui, Some(glyph), label, shortcut);
                        if checked {
                            row.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::Button,
                                    ui.is_enabled(),
                                    true,
                                    label,
                                )
                            });
                        }
                        row
                    })
                    .inner;
                let response = if let Cmd::OpenPath(path) = command {
                    response.on_hover_text(path.display().to_string())
                } else {
                    response
                };
                if response.clicked() && widgets::touch_activation_allowed(ui.ctx()) {
                    *cmd = Some(command.clone());
                    ui.close();
                }
            }
            MenuEntry::Submenu { label, entries } => {
                ui.add_enabled_ui(self.menu_entries_available(entries), |ui| {
                    menu_button(ui, label, |ui| self.render_menu_entries(ui, entries, cmd));
                });
            }
            MenuEntry::Separator => {
                ui.separator();
            }
            MenuEntry::Caption(text) => {
                widgets::caption(ui, text);
            }
            MenuEntry::ClearRecent => {
                if ui
                    .add(egui::Button::new(t("Clear Recent")).truncate())
                    .clicked()
                    && widgets::touch_activation_allowed(ui.ctx())
                {
                    self.settings.clear_recent();
                    self.save_settings();
                    ui.close();
                }
            }
        }
    }

    fn marker_menu(&mut self, ui: &mut Ui, cmd: &mut Option<Cmd>) {
        ui.set_max_width(320.0);
        self.symbol_insertion_color(ui);
        for g in markers::GROUPS {
            ui.label(RichText::new(t(g.name)).small().weak());
            ui.horizontal_wrapped(|ui| {
                for m in g.markers {
                    if self.symbol_button(ui, m, false) {
                        *cmd = Some(Cmd::Canvas(Action::ToggleMarkerColor(
                            m.id.to_string(),
                            self.symbol_color,
                        )));
                    }
                }
            });
        }
        self.placed_symbols(ui, cmd);
    }

    // ----- center -------------------------------------------------------------------------------

    fn preserve_zen_label_status_center(&mut self, ui: &Ui, visible: bool) {
        let slot = egui::Id::unique(("thinoda_zen_label_status_camera", self.current_viewport));
        let previous = ui.data(|data| data.get_temp::<(String, bool)>(slot));
        let Some(doc) = self.doc_mut() else { return };
        if previous
            .as_ref()
            .is_some_and(|(key, shown)| *key == doc.key && *shown != visible)
            && doc.view.canvas_rect().is_positive()
        {
            doc.view.offset +=
                doc.view.canvas_rect().center() - ui.available_rect_before_wrap().center();
        }
        ui.data_mut(|data| data.insert_temp(slot, (doc.key.clone(), visible)));
    }

    fn map(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.canvas_blocked()
            || (ctx.memory(|m| m.top_modal_layer().is_some()) && !self.modal_just_closed(&ctx))
        {
            if let Some(d) = self.docs.get_mut(self.active) {
                d.suspend_ink(&ctx);
                MapCanvas::show_snapshot(ui, &d.doc, &mut d.view);
            }
            return;
        }
        let shortcuts = self.active_canvas_bindings(ctx.os());
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        crate::board_ui::configure_board_labels(&ctx, &d.key, &mut d.view);
        d.view.add_control_labels.child = t("Add child topic").into();
        d.view.add_control_labels.sibling = t("Add sibling topic").into();
        d.view.image_resize_label = t("Resize image").into();
        d.view.relationship_handle_labels = [
            "Relationship start",
            "First curve control",
            "Second curve control",
            "Relationship end",
        ]
        .map(|label| t(label).to_string());
        d.view.show_add_controls = self.settings.show_topic_add_buttons;
        d.view.show_alignment_guides = self.settings.show_alignment_guides;
        d.view.host_handles_clipboard = true;
        d.view.keyboard_follows_selection = cfg!(target_os = "ios");
        let (out, preview, clipboard_requests, clipboard_text, deferred_shortcut) = {
            let fim = d.doc.sheet().fim.is_some();
            let canvas_focused = fim && fim_canvas_owns_keyboard(&ctx, &d.view);
            // Board and ink gestures remember the actual sheet allocation.
            // Passing a cloned preview on release would cancel the gesture
            // (or strand its ink samples as stale). Keep those interactions
            // on the live document; source-changing shortcuts are handed
            // back to the FIM-aware command path below.
            let board_context = fim
                && (d.view.board_tool != BoardTool::Select
                    || !d.view.board_selection.is_empty()
                    || d.view.selected_object.is_some()
                    || d.view.editing_board_object().is_some()
                    || d.has_unresolved_ink());
            let pending_board = d.has_unresolved_ink()
                || d.view.board_tool == BoardTool::Connector
                || ctx.input(|input| input.pointer.any_down() || input.any_touches());
            let guarded_shortcut = |action: &Action| {
                fim_hierarchy_shortcut(action)
                    || (pending_board && matches!(action, Action::Undo | Action::Redo))
            };
            // egui's logical shortcut matching ignores extra Alt/Shift. Do
            // not let a plain-arrow binding consume a guarded Alt+arrow
            // before the board controller or FIM command path sees it.
            let guarded_keys = if board_context {
                ctx.input(|input| {
                    input
                        .events
                        .iter()
                        .filter_map(|event| match event {
                            egui::Event::Key {
                                key,
                                modifiers,
                                pressed: true,
                                ..
                            } if shortcuts.iter().any(|(shortcut, action)| {
                                guarded_shortcut(action)
                                    && *key == shortcut.logical_key
                                    && modifiers.matches_logically(shortcut.modifiers)
                            }) =>
                            {
                                Some((*key, *modifiers))
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                })
            } else {
                Vec::new()
            };
            let board_shortcuts: Vec<_> = if board_context {
                shortcuts
                    .iter()
                    .filter(|(shortcut, action)| {
                        !guarded_shortcut(action)
                            && !guarded_keys.iter().any(|(key, modifiers)| {
                                *key == shortcut.logical_key
                                    && modifiers.matches_logically(shortcut.modifiers)
                            })
                    })
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            };
            let key_presses = if board_context {
                ctx.input(|input| {
                    input
                        .events
                        .iter()
                        .filter(|event| matches!(event, egui::Event::Key { pressed: true, .. }))
                        .count()
                })
            } else {
                0
            };
            // A mixed board/topic selection can still start a map-topic
            // drag. Route its release through FIM preview even though board
            // input normally needs the live sheet identity.
            let preview_input = fim
                && (!board_context || d.view.has_active_topic_drag())
                && ctx.input(|input| {
                    input.pointer.any_released()
                        || canvas_focused
                            && input.events.iter().any(|event| {
                                matches!(
                                    event,
                                    egui::Event::Key { pressed: true, .. }
                                        | egui::Event::Text(_)
                                        | egui::Event::Cut
                                        | egui::Event::Paste(_)
                                )
                            })
                });
            let mut preview = preview_input.then(|| d.doc.preview());
            let out = MapCanvas::show_with_shortcuts(
                ui,
                preview.as_mut().unwrap_or(&mut d.doc),
                &mut d.view,
                if board_context {
                    &board_shortcuts
                } else {
                    &shortcuts
                },
            );
            // Board shortcuts get first refusal (for example Alt+arrow
            // duplicates a selection). Forward only an unconsumed map
            // hierarchy shortcut, and reject it while a gesture is pending.
            let key_consumed = board_context
                && ctx.input(|input| {
                    input
                        .events
                        .iter()
                        .filter(|event| matches!(event, egui::Event::Key { pressed: true, .. }))
                        .count()
                        < key_presses
                });
            let deferred_shortcut = if board_context
                && !key_consumed
                && !out.minimap_blocks_keyboard
                && !egui::Popup::is_any_open(&ctx)
                && fim_canvas_owns_keyboard(&ctx, &d.view)
            {
                shortcuts
                    .iter()
                    .filter(|(_, action)| guarded_shortcut(action))
                    .find_map(|(shortcut, action)| {
                        ctx.input_mut(|input| input.consume_shortcut(shortcut))
                            .then(|| (action.clone(), pending_board))
                    })
            } else {
                None
            };
            d.record_ink_output(&out.ink_outcomes, &out.ink_errors);
            let clipboard_requests = out.clipboard_requests.clone();
            let clipboard_text = d.view.clipboard_out.take();
            (
                out,
                preview,
                clipboard_requests,
                clipboard_text,
                deferred_shortcut,
            )
        };
        for action in clipboard_requests {
            self.clipboard_action(&ctx, action);
        }
        if let Some(text) = clipboard_text {
            ctx.copy_text(text);
        }
        if let Some(link) = &out.open_link {
            self.open_link(link);
        }
        if let Some(error) = &out.error
            && !out
                .ink_errors
                .iter()
                .any(|ink| ink.to_string() == error.to_string())
        {
            let error = error.to_string();
            self.toasts.warning(format!(
                "{}: {}",
                t("Not possible here"),
                i18n::localize_model_error(&error)
            ));
        }
        if out.stencil_insert_simplified {
            self.toasts.warning(t(
                "Inserted; some draw.io content may have been omitted or simplified",
            ));
        }
        if let Some(preview) = preview {
            self.accept_fim_rendered_preview(&ctx, preview);
        }
        if let Some((action, pending_board)) = deferred_shortcut {
            if pending_board {
                self.toasts.warning(t("Not possible here"));
            } else {
                self.exec(&ctx, Cmd::Canvas(action));
            }
        }
        if let Some(action) = &out.authoring_action {
            self.exec(&ctx, Cmd::Canvas(action.clone()));
            if let Some(text) = &out.authoring_text {
                self.set_fim_node_name(text);
            }
        }
        if out.selection_menu_context_requested() {
            // A forwarded menu right-click targets the selection, not a stale marker.
            if let Some(doc) = self.doc_mut() {
                doc.view.context_marker = None;
            }
        }
        let mut cmd = None;
        let mut popup = out.context_menu_popup();
        let drill = single_level_menus(&ctx);
        let path = popup.get_id().with("context_drill_path");
        if drill {
            popup = popup.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            if !popup.is_open()
                || out.response.secondary_clicked()
                || out.selection_menu_context_requested()
            {
                ctx.data_mut(|data| data.remove::<Vec<usize>>(path));
            }
        }
        popup.show(|ui| {
            scroll_menu(ui, |ui| {
                if let Some((id, index)) = self.doc().and_then(|d| d.view.context_marker) {
                    if let Some(command) = self.symbol_instance(ui, id, index, true) {
                        cmd = Some(command);
                    }
                } else {
                    if drill {
                        ui.data_mut(|data| data.insert_temp(drill_path_key(), path));
                    }
                    self.context_menu(ui, &mut cmd);
                    if drill {
                        ui.data_mut(|data| data.remove::<egui::Id>(drill_path_key()));
                    }
                }
            });
        });
        if let Some(c) = cmd {
            self.exec(&ctx, c);
        }
    }

    pub(crate) fn has_card_text_target(&self) -> bool {
        self.card_text_target().is_some()
    }

    fn card_text_target(&self) -> Option<(CardTextTarget, bool)> {
        let doc = self.doc()?;
        let view = &doc.view;
        if view.selection.len() != 1
            || !view.board_selection.is_empty()
            || view.selected_object.is_some()
            || view.relationship_from.is_some()
            || view.editing_board_object().is_some()
        {
            return None;
        }
        let id = view.primary()?;
        if view.editing_topic().is_some_and(|editing| editing != id) {
            return None;
        }
        let sheet = doc.doc.sheet();
        let card = sheet.topic(id)?.card?;
        if !matches!(card.kind, CardKind::Sticky | CardKind::Text)
            || !sheet.is_visible(id)
            || sheet.board_member_for_topic(id).is_none()
        {
            return None;
        }
        let targets = StyleTargets::from_view(sheet, view)?;
        let enabled = !targets.locked
            && targets.topics == [id]
            && targets.shapes.is_empty()
            && !view.has_active_canvas_gesture()
            && !doc.has_inspector_changes()
            && doc.fim_edit.is_none()
            && view.title_draft().is_none_or(|(topic, original, _)| {
                sheet
                    .topic(topic)
                    .is_some_and(|item| item.title == original)
            })
            && doc.ensure_no_pending_ink().is_ok();
        Some((
            CardTextTarget {
                document: doc.key.clone(),
                instance: doc.doc.instance_id(),
                sheet: doc.doc.active_index(),
                root: sheet.root,
                topic: id,
                revision: doc.doc.state_id(),
            },
            enabled,
        ))
    }

    fn open_card_text_toolbar(ctx: &Context, viewport: egui::ViewportId, target: CardTextTarget) {
        let slot = card_text_slot(viewport);
        ctx.data_mut(|data| {
            data.insert_temp(slot, target);
            data.insert_temp(slot.with("focus"), true);
            data.insert_temp(slot.with("size_editing"), false);
            data.insert_temp(slot.with("inline_size_editing"), false);
            data.insert_temp(slot.with("text_requested"), true);
            data.remove::<egui::Id>(slot.with("dismissed"));
        });
        ctx.request_repaint();
    }

    fn apply_card_text_change(
        &mut self,
        target: &CardTextTarget,
        change: CardTextChange,
    ) -> Option<CardTextTarget> {
        if !self
            .card_text_target()
            .is_some_and(|(current, enabled)| enabled && current == *target)
        {
            return None;
        }
        let doc = self.doc_mut()?;
        let result = doc.doc.edit_sheet(change.label(), |sheet| {
            sheet.update_style(&[target.topic], |style| change.apply(style))?;
            if let Some(topic) = sheet.topic_mut(target.topic) {
                for run in &mut topic.inline_text.runs {
                    change.clear_override(&mut run.style);
                }
                topic.inline_text.runs.retain(|run| !run.style.is_empty());
            }
            Ok(())
        });
        match result {
            Ok(()) => Some(CardTextTarget {
                revision: doc.doc.state_id(),
                ..target.clone()
            }),
            Err(error) => {
                self.toasts.error(error.to_string());
                None
            }
        }
    }

    pub(crate) fn save_card_with_pending_input(&mut self, ctx: &Context, save_as: bool) -> bool {
        let viewport = self.current_viewport;
        let continuation = card_text_input_has_pending_events(ctx, viewport)
            .then(|| self.card_text_target())
            .flatten()
            .and_then(|(target, _)| {
                self.doc()
                    .and_then(|doc| doc.view.capture_title_edit_continuation())
                    .map(|edit| (target, edit))
            });
        let saved = self.save_active(save_as);
        if let Some((target, edit)) = continuation {
            let resumed = self.doc_mut().is_some_and(|doc| {
                doc.doc.instance_id() == target.instance
                    && doc.doc.active_index() == target.sheet
                    && doc.doc.sheet().root == target.root
                    && doc.view.resume_title_edit_after_commit(&doc.doc, edit)
            });
            if resumed && let Some((current, _)) = self.card_text_target() {
                let slot = card_text_slot(viewport);
                ctx.data_mut(|data| {
                    if data.get_temp::<CardTextTarget>(slot).as_ref() == Some(&target) {
                        data.insert_temp(slot, current);
                    }
                });
            }
        }
        saved
    }

    pub(crate) fn defer_card_text_command(&self, ctx: &Context, command: &Cmd) -> bool {
        let executing = card_text_slot(egui::ViewportId::ROOT)
            .with("deferred_operations")
            .with("executing");
        let is_executing = ctx
            .data(|data| data.get_temp::<bool>(executing))
            .unwrap_or(false);
        let slot = card_text_slot(self.current_viewport);
        let frame = ctx.cumulative_frame_nr();
        let before_editor = ctx.data(|data| data.get_temp::<u64>(slot.with("before_editor")));
        let after_editor = ctx.data(|data| data.get_temp::<u64>(slot.with("after_editor")));
        let in_first_pass = ctx.viewport_for(self.current_viewport, |state| {
            state.output.num_completed_passes == 0
        });
        if !is_executing
            && before_editor != Some(frame)
            && after_editor != Some(frame)
            && in_first_pass
            && (card_text_input_has_pending_events(ctx, self.current_viewport)
                || (card_text_input_in_scope(ctx, self.current_viewport)
                    && ctx.input(|input| input.events.iter().any(card_text_input_is_action))))
            && let Some(doc) = self.doc()
            && self.queue_card_text_operation(
                ctx,
                DeferredCardTextOperation {
                    origin: self.current_viewport,
                    not_before_root_frame: ctx
                        .cumulative_frame_nr_for(egui::ViewportId::ROOT)
                        .saturating_add(u64::from(matches!(command, Cmd::SaveAll))),
                    action: DeferredCardTextAction::Command {
                        instance: doc.doc.instance_id(),
                        sheet: doc.doc.active_index(),
                        root: doc.doc.sheet().root,
                        command: self.capture_card_text_command(command),
                    },
                },
                true,
            )
        {
            return true;
        }
        if matches!(command, Cmd::SaveAll)
            && !is_executing
            && self.queue_card_text_operation(
                ctx,
                DeferredCardTextOperation {
                    origin: self.current_viewport,
                    not_before_root_frame: ctx
                        .cumulative_frame_nr_for(egui::ViewportId::ROOT)
                        .saturating_add(1),
                    action: DeferredCardTextAction::SaveAll,
                },
                std::iter::once(egui::ViewportId::ROOT)
                    .chain(self.document_windows.values().copied())
                    .any(|viewport| {
                        viewport != self.current_viewport && card_text_input_in_scope(ctx, viewport)
                    }),
            )
        {
            return true;
        }
        if before_editor != Some(frame)
            || !ctx.text_edit_focused()
            || !ctx.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Text(_)
                            | egui::Event::Paste(_)
                            | egui::Event::Cut
                            | egui::Event::Ime(_)
                            | egui::Event::Key {
                                key: Key::Backspace | Key::Delete,
                                pressed: true,
                                ..
                            }
                    )
                })
            })
        {
            return false;
        }
        let Some((target, _)) = self.card_text_target() else {
            return false;
        };
        let focused = ctx.memory(|memory| memory.focused());
        let title_editing = self
            .doc()
            .is_some_and(|doc| doc.view.editing_topic() == Some(target.topic))
            && focused == Some(MapCanvas::title_editor_id());
        let size_editing = ctx.data(|data| {
            [
                ("size_editing", "size_focus"),
                ("inline_size_editing", "inline_size_focus"),
            ]
            .into_iter()
            .any(|(editing, focus)| {
                data.get_temp::<bool>(slot.with(editing)).unwrap_or(false)
                    && focused.is_some()
                    && data.get_temp::<egui::Id>(slot.with(focus)) == focused
            })
        });
        if !title_editing && !size_editing {
            return false;
        }
        ctx.data_mut(|data| {
            let mut pending = data
                .get_temp::<Vec<DeferredCardTextCommand>>(slot.with("deferred_commands"))
                .unwrap_or_default();
            pending.push(DeferredCardTextCommand {
                instance: target.instance,
                sheet: target.sheet,
                root: target.root,
                command: self.capture_card_text_command(command),
            });
            data.insert_temp(slot.with("deferred_commands"), pending);
        });
        true
    }

    fn finish_deferred_card_text_commands(&mut self, ctx: &Context) {
        let slot = card_text_slot(self.current_viewport);
        let frame = ctx.cumulative_frame_nr();
        let pending = ctx.data_mut(|data| {
            data.remove::<u64>(slot.with("before_editor"));
            data.insert_temp(slot.with("after_editor"), frame);
            let pending = data
                .get_temp::<Vec<DeferredCardTextCommand>>(slot.with("deferred_commands"))
                .unwrap_or_default();
            data.remove::<Vec<DeferredCardTextCommand>>(slot.with("deferred_commands"));
            pending
        });
        for deferred in pending {
            if self.doc().is_some_and(|doc| {
                doc.doc.instance_id() == deferred.instance
                    && doc.doc.active_index() == deferred.sheet
                    && doc.doc.sheet().root == deferred.root
            }) && let Some(command) = self.resolve_card_text_command(deferred.command)
            {
                self.exec(ctx, command);
            } else {
                self.toasts.warning(t("Not possible here"));
            }
        }
    }

    fn finish_card_text_focus_handoff(&mut self, ctx: &Context) {
        let slot = card_text_slot(self.current_viewport);
        let pending = ctx.data_mut(|data| {
            let pending =
                data.get_temp::<CardTextFocusAfterEditor>(slot.with("focus_after_editor"));
            data.remove::<CardTextFocusAfterEditor>(slot.with("focus_after_editor"));
            pending
        });
        let Some(pending) = pending else { return };
        let same_edit = self.doc().is_some_and(|doc| {
            doc.view.editing_topic() == Some(pending.target.topic)
                && doc.view.title_edit_serial() == Some(pending.serial)
                && !doc.view.title_ime_active(ctx)
        });
        if pending.frame == ctx.cumulative_frame_nr()
            && same_edit
            && self
                .card_text_target()
                .is_some_and(|(target, enabled)| enabled && target == pending.target)
            && ctx.memory(|memory| memory.has_focus(MapCanvas::title_editor_id()))
            && !ctx.input(|input| input.pointer.any_pressed() || input.pointer.any_released())
        {
            if let Some(doc) = self.doc_mut() {
                doc.view.retain_title_selection_for_companion(ctx);
            }
            ctx.memory_mut(|memory| memory.request_focus(pending.control));
            ctx.request_repaint();
        }
    }

    fn card_text_toolbar(&mut self, ui: &mut Ui, _options_open: bool) -> bool {
        let ctx = ui.ctx().clone();
        let viewport = self.current_viewport;
        let slot = card_text_slot(viewport);
        if let Some((target, true)) = self.card_text_target()
            && self
                .doc()
                .is_some_and(|doc| doc.view.editing_topic().is_none())
            && !ctx.text_edit_focused()
            && !egui::Popup::is_any_open(&ctx)
            && ctx.input_mut(|input| input.consume_key(Modifiers::ALT, Key::F10))
        {
            Self::open_card_text_toolbar(&ctx, viewport, target);
        }
        if let Some((current, _)) = self.card_text_target()
            && let Some(doc) = self.doc()
        {
            let owner = format_menu::owner(&doc.doc, &doc.view);
            if ctx.data(|data| data.get_temp::<egui::Id>(slot.with("dismissed"))) != Some(owner)
                && ctx
                    .data(|data| data.get_temp::<CardTextTarget>(slot))
                    .as_ref()
                    != Some(&current)
            {
                Self::open_card_text_toolbar(&ctx, viewport, current);
                ctx.data_mut(|data| {
                    data.insert_temp(slot.with("focus"), false);
                    data.remove::<bool>(slot.with("text_requested"));
                });
            }
        }
        if let Some(restore) =
            ctx.data(|data| data.get_temp::<CardTitleRestore>(slot.with("restore_title")))
            && restore.frame < ctx.cumulative_frame_nr()
        {
            ctx.data_mut(|data| data.remove::<CardTitleRestore>(slot.with("restore_title")));
            let same_edit = self.doc().is_some_and(|doc| {
                doc.doc.instance_id() == restore.instance
                    && doc.doc.active_index() == restore.sheet
                    && doc.doc.sheet().root == restore.root
                    && doc.view.editing_topic() == Some(restore.topic)
                    && doc.view.title_edit_serial() == Some(restore.serial)
            });
            let focus = ctx.memory(|memory| memory.focused());
            let pointer_event =
                ctx.input(|input| input.pointer.any_pressed() || input.pointer.any_released());
            if same_edit
                && restore.frame.saturating_add(1) == ctx.cumulative_frame_nr()
                && !pointer_event
                && focus.is_none_or(|id| id == MapCanvas::title_editor_id())
            {
                ctx.memory_mut(|memory| memory.request_focus(MapCanvas::title_editor_id()));
                if let Some(doc) = self.doc_mut() {
                    doc.view.retain_title_draft_this_frame(&ctx, true);
                }
            }
        }
        if let Some((current, true)) = self.card_text_target()
            && let Some(serial) = self.doc().and_then(|doc| doc.view.title_edit_serial())
        {
            let edit = (
                current.instance,
                current.sheet,
                current.root,
                current.topic,
                serial,
            );
            let seen = ctx.data(|data| {
                data.get_temp::<(u64, usize, TopicId, TopicId, u64)>(slot.with("title_edit"))
            });
            if seen != Some(edit) {
                ctx.data_mut(|data| data.insert_temp(slot.with("title_edit"), edit));
                if ctx.data(|data| data.get_temp::<CardTextTarget>(slot).is_none()) {
                    Self::open_card_text_toolbar(&ctx, viewport, current);
                    ctx.data_mut(|data| data.insert_temp(slot.with("focus"), false));
                }
            }
        }
        let owned_before = ctx
            .data(|data| data.get_temp::<Vec<egui::Id>>(slot.with("owned_focus")))
            .unwrap_or_default();
        let focus = ctx.memory(|memory| memory.focused());
        let editor_focused = focus == Some(MapCanvas::title_editor_id());
        let toolbar_focused = focus.is_some_and(|id| owned_before.contains(&id))
            || (focus.is_none()
                && ctx.memory(|memory| {
                    owned_before
                        .iter()
                        .any(|id| memory.had_focus_last_frame(*id))
                }));
        let mut focus_toolbar_after_editor = None;
        let mut focus_editor_after_toolbar = false;
        if let Some((current, true)) = self.card_text_target()
            && self.doc().is_some_and(|doc| {
                doc.view.editing_topic() == Some(current.topic) && !doc.view.title_ime_active(&ctx)
            })
            && !egui::Popup::is_any_open(&ctx)
            && (editor_focused
                || (toolbar_focused
                    && !ctx.text_edit_focused()
                    && ctx
                        .data(|data| data.get_temp::<CardTextTarget>(slot))
                        .as_ref()
                        == Some(&current)))
            && ctx.input_mut(|input| input.consume_key(Modifiers::ALT, Key::F10))
        {
            if editor_focused {
                focus_toolbar_after_editor =
                    self.doc().and_then(|doc| doc.view.title_edit_serial());
                Self::open_card_text_toolbar(&ctx, viewport, current);
                ctx.data_mut(|data| data.insert_temp(slot.with("focus"), false));
            } else {
                focus_editor_after_toolbar = true;
            }
        }
        let Some(target) = ctx.data(|data| data.get_temp::<CardTextTarget>(slot)) else {
            return false;
        };
        let Some((current, mut enabled)) = self.card_text_target() else {
            ctx.data_mut(|data| {
                data.remove::<CardTextTarget>(slot);
                if let Some(doc) = self.doc() {
                    data.insert_temp(
                        slot.with("dismissed"),
                        format_menu::owner(&doc.doc, &doc.view),
                    );
                }
            });
            return false;
        };
        if current != target {
            ctx.data_mut(|data| data.remove::<CardTextTarget>(slot));
            return false;
        }
        let doc = self.doc().unwrap();
        let context_owner = format_menu::owner(&doc.doc, &doc.view);
        format_menu::prepare(&ctx, context_owner);
        let title_active = doc.view.editing_topic() == Some(target.topic);
        let title_has_selection = title_active && doc.view.title_has_selected_range(&ctx);
        let inline_formats = [
            ("Bold", icons::BOLD, CardTitleFormat::Bold),
            ("Italic", icons::ITALIC, CardTitleFormat::Italic),
            ("Underline", icons::UNDERLINE, CardTitleFormat::Underline),
            (
                "Strikethrough",
                icons::STRIKE,
                CardTitleFormat::Strikethrough,
            ),
            ("Subscript", "x₂", CardTitleFormat::Subscript),
            ("Superscript", "x²", CardTitleFormat::Superscript),
            ("Bulleted list", "•", CardTitleFormat::Bulleted),
            ("Numbered list", "1.", CardTitleFormat::Numbered),
        ];
        let inline_format_active = if title_active {
            inline_formats.map(|(_, _, format)| {
                MapCanvas::title_format_is_active(&ctx, &doc.doc, &doc.view, format)
            })
        } else {
            [false; 8]
        };
        let inline_values = title_active
            .then(|| MapCanvas::title_inline_values(&ctx, &doc.doc, &doc.view))
            .flatten();
        let ime_active = title_active && doc.view.title_ime_active(&ctx);
        let touch_allowed = widgets::touch_activation_allowed(&ctx);
        enabled &= !ime_active && touch_allowed;
        let size_was_editing = ctx
            .data(|data| data.get_temp::<bool>(slot.with("size_editing")))
            .unwrap_or(false);
        let inline_size_was_editing = ctx
            .data(|data| data.get_temp::<bool>(slot.with("inline_size_editing")))
            .unwrap_or(false);
        let size_rect = ctx.data(|data| data.get_temp::<egui::Rect>(slot.with("size_rect")));
        let pending_size_input = size_was_editing
            && ctx.input(|input| {
                (input.pointer.any_pressed() || input.pointer.any_released())
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| size_rect.is_some_and(|rect| !rect.contains(pos)))
                    && input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::Text(_) | egui::Event::Paste(_)))
            });
        let size_focus = ctx.data(|data| data.get_temp::<egui::Id>(slot.with("size_focus")));
        if enabled
            && !egui::Popup::is_any_open(&ctx)
            && !ctx.text_edit_focused()
            && !size_was_editing
            && !inline_size_was_editing
            && (!title_active || toolbar_focused)
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            ctx.data_mut(|data| {
                data.remove::<CardTextTarget>(slot);
                data.insert_temp(slot.with("dismissed"), context_owner);
            });
            ctx.memory_mut(|memory| {
                memory.request_focus(if title_active {
                    MapCanvas::title_editor_id()
                } else {
                    MapCanvas::id()
                });
            });
            return false;
        }

        let sheet = doc.doc.sheet();
        let topic = sheet.topic(target.topic).unwrap();
        let style = topic.style.clone();
        let resolved = thinoda_core::theme::resolve_style(sheet, target.topic, doc.view.dark);
        let text_color = StyleTargets::from_view(sheet, &doc.view)
            .and_then(|targets| targets.common_color(sheet, doc.view.dark, StyleColor::Text))
            .unwrap_or(resolved.text_color);
        let numeric_owner = egui::Id::unique(("card_text_size", &target, doc.doc.state_id()));
        let request_focus = ctx.data_mut(|data| {
            let focus = data.get_temp::<bool>(slot.with("focus")).unwrap_or(false);
            data.remove::<bool>(slot.with("focus"));
            focus
        });
        let mut change = None;
        let mut inline_format_change = None;
        let mut inline_style_change = None;
        let mut inline_size_change = None;
        let mut size_change = None;
        let mut close = false;
        let mut command = None;
        let mut font_popups = Vec::new();
        let mut size_is_editing = false;
        let mut inline_size_is_editing = false;
        let mut owned_focus = Vec::new();
        let mut bold_control = None;
        let popup_was_open = ctx
            .data(|data| data.get_temp::<bool>(slot.with("font_popup")))
            .unwrap_or(false);
        let canvas = ui.available_rect_before_wrap();
        let anchor = doc.view.selected_topic_rect(&doc.doc).or_else(|| {
            ctx.data(|data| data.get_temp::<(egui::Id, egui::Rect)>(slot.with("anchor")))
                .filter(|(owner, _)| *owner == context_owner)
                .map(|(_, rect)| rect)
        });
        let Some(anchor) = anchor else { return false };
        if !anchor.intersects(canvas) || (!title_active && doc.view.has_active_canvas_gesture()) {
            return false;
        }
        ctx.data_mut(|data| data.insert_temp(slot.with("anchor"), (context_owner, anchor)));
        let text_requested = ctx.data_mut(|data| {
            let requested = data
                .get_temp::<bool>(slot.with("text_requested"))
                .unwrap_or(false);
            data.remove::<bool>(slot.with("text_requested"));
            requested
        });
        let mut section = format_menu::section(&ctx, context_owner, ContextSection::Actions);
        if title_active || text_requested && enabled {
            section = ContextSection::Text;
        }
        let mut sections = vec![(ContextSection::Actions, t("Actions"))];
        if enabled || title_active {
            sections.extend([
                (ContextSection::Text, t("Text")),
                (ContextSection::Style, t("Style")),
            ]);
        }
        if enabled && self.has_context_arrange_controls() {
            sections.push((ContextSection::Arrange, t("Arrange")));
        }
        if !sections.iter().any(|(value, _)| *value == section) {
            section = ContextSection::Actions;
        }
        format_menu::set_section(&ctx, context_owner, section);
        let size = format_menu::desired_size(&ctx, context_owner, section, canvas.width());
        let mut avoid = vec![egui::Rect::from_min_size(
            canvas.min,
            vec2(76.0, canvas.height()),
        )];
        let mut controls = Vec::new();
        let mut protected_title = anchor;
        let board_id = egui::Id::unique("thinoda_board_toolbar");
        if let Some(board) = ctx.memory(|memory| memory.area_rect(board_id)) {
            avoid[0] = board.expand(4.0);
        }
        if let Some(doc) = self.doc_mut() {
            controls = doc.view.selected_control_rects(&doc.doc);
            let origin = canvas.center() + doc.view.offset;
            let layout = doc.view.layout_for(&doc.doc);
            if let Some(topic) = layout.topics.get(&target.topic)
                && doc
                    .doc
                    .sheet()
                    .topic(target.topic)
                    .and_then(|topic| topic.card)
                    .is_some_and(|card| card.rotation == 0.0)
            {
                protected_title = board_screen_rect(topic.title_rect, origin, doc.view.zoom);
            }
            avoid.extend(board_card_obstacles(
                doc.doc.sheet(),
                &layout,
                origin,
                doc.view.zoom,
                canvas,
            ));
            for zone in &doc.doc.sheet().zones {
                if zone.name.is_empty() {
                    continue;
                }
                let frame = board_screen_rect(zone.frame, origin, doc.view.zoom);
                let height = ctx.fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(
                            zone.name.clone(),
                            egui::FontId::proportional(12.0),
                            Color32::WHITE,
                        )
                        .size()
                        .y
                });
                avoid.push(egui::Rect::from_min_size(
                    frame.min,
                    vec2(frame.width(), (height + 6.0).max(24.0)),
                ));
            }
        }
        avoid.extend_from_slice(&controls);
        let mut measure_owner = context_owner;
        let mut expected_height = size.y;
        let mut measured =
            format_menu::has_measurement(&ctx, measure_owner, section, canvas.width());
        let preferred = format_menu::place(canvas, anchor, size, &avoid);
        let mut clear = nearest_clear_toolbar_rect(preferred, canvas.shrink(4.0), &avoid, 3.0);
        let mut compact_actions = clear.is_none() && measured && section == ContextSection::Actions;
        if compact_actions {
            measure_owner = context_owner.with("compact_actions");
            measured = format_menu::has_measurement(&ctx, measure_owner, section, canvas.width());
            let height = if measured {
                format_menu::desired_size(&ctx, measure_owner, section, canvas.width()).y
            } else {
                40.0
            };
            expected_height = height;
            let preferred = format_menu::place(canvas, anchor, vec2(size.x, height), &avoid);
            let mut compact_avoid: Vec<_> = avoid
                .iter()
                .enumerate()
                .filter(|(index, obstacle)| {
                    *index == 0 || !anchor.expand(6.0).contains_rect(**obstacle)
                })
                .map(|(_, rect)| *rect)
                .collect();
            compact_avoid.extend_from_slice(&controls);
            clear = nearest_clear_toolbar_rect(preferred, canvas.shrink(4.0), &compact_avoid, 3.0);
        } else if clear.is_none() && section != ContextSection::Actions {
            let editor = title_active
                .then(|| ctx.read_response(MapCanvas::title_editor_id()))
                .flatten()
                .map(|response| response.rect)
                .filter(|rect| rect.intersects(anchor))
                .unwrap_or(protected_title);
            let preferred = format_menu::place(canvas, editor, size, &[avoid[0]]);
            let mut essential = vec![editor, avoid[0]];
            essential.extend_from_slice(&controls);
            clear = nearest_clear_toolbar_rect(preferred, canvas.shrink(4.0), &essential, 3.0)
                .or_else(|| {
                    nearest_clear_toolbar_rect(preferred, canvas.shrink(4.0), &controls, 3.0)
                });
        }
        let mut compact_surface = false;
        if !title_active
            && !controls.is_empty()
            && (compact_selection_menu_open(&ctx) || measured && clear.is_none())
        {
            let mut compact_avoid: Vec<_> = avoid
                .iter()
                .enumerate()
                .filter(|(index, obstacle)| {
                    *index == 0 || !anchor.expand(6.0).contains_rect(**obstacle)
                })
                .map(|(_, rect)| *rect)
                .collect();
            compact_avoid.extend_from_slice(&controls);
            let preferred = format_menu::place(canvas, anchor, vec2(48.0, 48.0), &[avoid[0]]);
            if let Some(position) =
                nearest_clear_toolbar_rect(preferred, canvas.shrink(4.0), &compact_avoid, 3.0)
            {
                clear = Some(position);
                compact_actions = false;
                compact_surface = true;
                measured = true;
            }
        }
        if measured && clear.is_none() {
            return false;
        }
        if request_focus && !measured {
            ctx.data_mut(|data| data.insert_temp(slot.with("focus"), true));
            ctx.request_repaint();
        }
        let strip = clear.unwrap_or(preferred);
        let mut requested_section = None;
        if !format_menu::claim(&ctx, format_menu::Producer::Card) {
            return false;
        }
        let panel = egui::Area::new(format_menu::area_id(&ctx))
            .order(format_menu::ORDER)
            .fixed_pos(strip.min)
            .constrain_to(canvas)
            .movable(false)
            .sizing_pass(!measured)
            .show(&ctx, |ui| {
                ui.set_max_width(strip.width());
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let mut content =
                        |ui: &mut Ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let width = if compact_surface {
                                size.x.min((canvas.width() - 12.0).max(1.0))
                            } else {
                                strip.width()
                            };
                            ui.set_width((width - 16.0).max(1.0));
                            ui.add_enabled_ui(
                                enabled || section == ContextSection::Actions,
                                |ui| {
                                    ui.push_id(
                                        (
                                            &target.document,
                                            target.instance,
                                            target.sheet,
                                            target.root,
                                            target.topic,
                                        ),
                                        |ui| {
                                            ui.horizontal(|ui| {
                                                close = card_text_owned_icon(
                                                    ui,
                                                    icons::CLOSE,
                                                    t("Close"),
                                                    false,
                                                    false,
                                                    &mut owned_focus,
                                                );
                                                let mut next = section;
                                                let sections: Vec<_> = sections
                                                    .iter()
                                                    .copied()
                                                    .filter(|(value, _)| {
                                                        !compact_actions
                                                            || *value != ContextSection::Actions
                                                    })
                                                    .collect();
                                                owned_focus.extend(
                                                    format_menu::tabs(
                                                        ui, &mut next, &sections, enabled,
                                                    )
                                                    .into_iter()
                                                    .map(|response| response.id),
                                                );
                                                if next != section {
                                                    if title_active {
                                                        requested_section = Some(next);
                                                    } else {
                                                        section = next;
                                                        format_menu::set_section(
                                                            &ctx,
                                                            context_owner,
                                                            next,
                                                        );
                                                    }
                                                }
                                                if compact_actions {
                                                    let actions =
                                                        ui.menu_button(t("Actions"), |ui| {
                                                            command =
                                                                self.selection_context_actions(ui)
                                                        });
                                                    owned_focus.push(actions.response.id);
                                                }
                                            });
                                            if compact_actions && section == ContextSection::Actions
                                            {
                                                return;
                                            }
                                            if section == ContextSection::Style {
                                                self.context_card_style_properties(ui);
                                            } else if section == ContextSection::Arrange {
                                                command = self.context_arrange_controls(ui);
                                            } else if section == ContextSection::Actions {
                                                command = self.selection_context_actions(ui);
                                            } else {
                                                ui.label(
                                                    RichText::new(t(if title_active {
                                                        if title_has_selection {
                                                            "Selected text"
                                                        } else {
                                                            "New text"
                                                        }
                                                    } else {
                                                        "Selected object"
                                                    }))
                                                    .small(),
                                                );
                                                ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if !title_active {
                                            for (icon, label, on, next, focus) in [
                                                (
                                                    icons::BOLD,
                                                    "Bold",
                                                    resolved.bold,
                                                    CardTextChange::Bold(!resolved.bold),
                                                    request_focus,
                                                ),
                                                (
                                                    icons::ITALIC,
                                                    "Italic",
                                                    resolved.italic,
                                                    CardTextChange::Italic(!resolved.italic),
                                                    false,
                                                ),
                                                (
                                                    icons::UNDERLINE,
                                                    "Underline",
                                                    resolved.underline,
                                                    CardTextChange::Underline(!resolved.underline),
                                                    false,
                                                ),
                                                (
                                                    icons::STRIKE,
                                                    "Strikethrough",
                                                    resolved.strikethrough,
                                                    CardTextChange::Strikethrough(
                                                        !resolved.strikethrough,
                                                    ),
                                                    false,
                                                ),
                                            ] {
                                                let activated = card_text_owned_icon(
                                                    ui,
                                                    icon,
                                                    t(label),
                                                    on,
                                                    focus,
                                                    &mut owned_focus,
                                                );
                                                if label == "Bold" {
                                                    bold_control = owned_focus.last().copied();
                                                }
                                                if activated {
                                                    change = Some(next);
                                                }
                                            }
                                            widgets::vdivider(ui);
                                            for (align, icon, label) in [
                                                (
                                                    TextAlign::Left,
                                                    icons::TEXT_ALIGN_LEFT,
                                                    "Align Left",
                                                ),
                                                (
                                                    TextAlign::Center,
                                                    icons::TEXT_ALIGN_CENTER,
                                                    "Align Center",
                                                ),
                                                (
                                                    TextAlign::Right,
                                                    icons::TEXT_ALIGN_RIGHT,
                                                    "Align Right",
                                                ),
                                            ] {
                                                if card_text_owned_icon(
                                                    ui,
                                                    icon,
                                                    t(label),
                                                    resolved.align == align,
                                                    false,
                                                    &mut owned_focus,
                                                ) && resolved.align != align
                                                {
                                                    change = Some(CardTextChange::Align(align));
                                                }
                                            }
                                            widgets::vdivider(ui);
                                            let mut family = style.font_family.clone();
                                            ui.allocate_ui_with_layout(
                                                vec2(120.0, Tokens::ICON_BUTTON),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.set_max_width(120.0);
                                                    let response = font_choice(
                                                        ui,
                                                        &mut self.fonts,
                                                        &mut family,
                                                        t("Auto"),
                                                        true,
                                                        Some(&mut owned_focus),
                                                    )
                                                    .accessible_name(t("Font Family"));
                                                    font_popups.push((
                                                        response.id,
                                                        egui::ComboBox::is_open(&ctx, response.id),
                                                    ));
                                                    if response.gained_focus() {
                                                        response.scroll_to_me(None);
                                                    }
                                                },
                                            );
                                            if family != style.font_family
                                                && widgets::touch_activation_allowed(&ctx)
                                            {
                                                change = Some(CardTextChange::Family(family));
                                            }
                                            let mut size = resolved.font_size;
                                            let previous_focus =
                                                ctx.memory(|memory| memory.focused());
                                            if pending_size_input
                                                && let Some(id) = size_focus
                                                && previous_focus != Some(id)
                                            {
                                                ctx.memory_mut(|memory| memory.request_focus(id));
                                            }
                                            let (response, commit) = touch_numeric_value(
                                                ui,
                                                &mut size,
                                                "card-text-size",
                                                Some(numeric_owner),
                                                |ui, value| {
                                                    let pointer = pending_size_input.then(|| {
                                                        ctx.input_mut(|input| {
                                                            std::mem::take(&mut input.pointer)
                                                        })
                                                    });
                                                    let response = ui
                                                        .add_sized(
                                                            vec2(62.0, Tokens::ICON_BUTTON),
                                                            egui::DragValue::new(value)
                                                                .range(6.0..=96.0)
                                                                .speed(0.5),
                                                        )
                                                        .accessible_name(t("Font Size"));
                                                    if let Some(pointer) = pointer {
                                                        ctx.input_mut(|input| {
                                                            input.pointer = pointer
                                                        });
                                                    }
                                                    response
                                                },
                                            );
                                            if pending_size_input
                                                && let Some(id) = size_focus
                                                && previous_focus != Some(id)
                                            {
                                                ctx.memory_mut(|memory| {
                                                    if let Some(previous) = previous_focus {
                                                        memory.request_focus(previous);
                                                    } else {
                                                        memory.surrender_focus(id);
                                                    }
                                                });
                                            }
                                            owned_focus.push(response.id);
                                            size_is_editing =
                                                response.has_focus() && ctx.text_edit_focused();
                                            let focused = ctx.memory(|memory| memory.focused());
                                            ctx.data_mut(|data| {
                                                data.insert_temp(
                                                    slot.with("size_editing"),
                                                    size_is_editing,
                                                );
                                                data.insert_temp(
                                                    slot.with("size_rect"),
                                                    response.rect,
                                                );
                                                if size_is_editing {
                                                    if let Some(focused) = focused {
                                                        data.insert_temp(
                                                            slot.with("size_focus"),
                                                            focused,
                                                        );
                                                    }
                                                } else {
                                                    data.remove::<egui::Id>(
                                                        slot.with("size_focus"),
                                                    );
                                                }
                                            });
                                            if response.gained_focus() {
                                                response.scroll_to_me(None);
                                            }
                                            if response.lost_focus() && enabled {
                                                // DragValue can surrender focus on commit/cancel before
                                                // the canvas handles its own keyboard shortcuts.
                                                ctx.input_mut(|input| {
                                                    input.consume_key(Modifiers::NONE, Key::Enter);
                                                    input.consume_key(Modifiers::NONE, Key::Escape);
                                                });
                                            }
                                            if commit
                                                && size != resolved.font_size
                                                && size.is_finite()
                                            {
                                                size_change = Some(CardTextChange::Size(size));
                                            }
                                            let (response, picked) = card_text_color_menu(
                                                ui,
                                                &target,
                                                Some(style.text_color),
                                                text_color,
                                                &mut owned_focus,
                                            );
                                            font_popups.push((
                                                response.id,
                                                egui::Popup::is_id_open(
                                                    &ctx,
                                                    egui::Popup::menu(&response).get_id(),
                                                ),
                                            ));
                                            if let Some(color) = picked {
                                                change = Some(CardTextChange::Color(color));
                                            }
                                        }
                                        if let Some(values) = &inline_values {
                                            for (index, (label, icon, format)) in
                                                inline_formats.into_iter().enumerate()
                                            {
                                                if card_text_owned_icon(
                                                    ui,
                                                    icon,
                                                    t(label),
                                                    inline_format_active[index],
                                                    request_focus && index == 0,
                                                    &mut owned_focus,
                                                ) {
                                                    inline_format_change = Some(format);
                                                }
                                                if index == 0 {
                                                    bold_control = owned_focus.last().copied();
                                                }
                                            }
                                            let mut family = values.font_family.clone().flatten();
                                            let mut family_chosen = false;
                                            let family_width =
                                                if canvas.width() < 400.0 { 96.0 } else { 120.0 };
                                            ui.allocate_ui_with_layout(
                                                vec2(family_width, Tokens::ICON_BUTTON),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.push_id("inline-card-font-family", |ui| {
                                                        ui.set_max_width(family_width);
                                                        let (response, chosen) =
                                                            font_choice_with_mixed(
                                                                ui,
                                                                &mut self.fonts,
                                                                &mut family,
                                                                t("Auto"),
                                                                true,
                                                                Some(&mut owned_focus),
                                                                FontChoiceMode {
                                                                    mixed: values
                                                                        .font_family
                                                                        .is_none(),
                                                                    searchable: true,
                                                                },
                                                            );
                                                        let response = response
                                                            .accessible_name(t("Font Family"));
                                                        family_chosen = chosen;
                                                        font_popups.push((
                                                            response.id,
                                                            egui::ComboBox::is_open(
                                                                &ctx,
                                                                response.id,
                                                            ),
                                                        ));
                                                        if response.gained_focus() {
                                                            response.scroll_to_me(None);
                                                        }
                                                    });
                                                },
                                            );
                                            if family_chosen
                                                && widgets::touch_activation_allowed(&ctx)
                                            {
                                                inline_style_change =
                                                    Some(CardTitleStyle::FontFamily(family));
                                            }
                                            let size = values
                                                .font_size
                                                .flatten()
                                                .unwrap_or(resolved.font_size);
                                            if values.font_size.is_none() {
                                                ui.label(t("Mixed"));
                                            }
                                            let (size, editing) = card_inline_size_control(
                                                ui,
                                                slot,
                                                numeric_owner.with("inline"),
                                                size,
                                                &mut owned_focus,
                                            );
                                            inline_size_is_editing = editing;
                                            if let Some(size) = size
                                                && (values.font_size.is_none()
                                                    || values.font_size.flatten() != Some(size))
                                                && size.is_finite()
                                            {
                                                inline_size_change =
                                                    Some(CardTitleStyle::FontSize(Some(size)));
                                            }
                                            let auto_size = widgets::icon_button(
                                                ui,
                                                icons::RESET,
                                                &format!("{} · {}", t("Font Size"), t("Auto")),
                                                false,
                                            );
                                            owned_focus.push(auto_size.id);
                                            if auto_size.clicked()
                                                && widgets::touch_activation_allowed(&ctx)
                                            {
                                                inline_style_change =
                                                    Some(CardTitleStyle::FontSize(None));
                                            }
                                            let (response, picked) = card_text_color_menu(
                                                ui,
                                                &target,
                                                values.color,
                                                text_color,
                                                &mut owned_focus,
                                            );
                                            font_popups.push((
                                                response.id,
                                                egui::Popup::is_id_open(
                                                    &ctx,
                                                    egui::Popup::menu(&response).get_id(),
                                                ),
                                            ));
                                            if let Some(color) = picked {
                                                inline_style_change =
                                                    Some(CardTitleStyle::Color(color));
                                            }
                                        }
                                    });
                                                reveal_changed_focus(ui);
                                            }
                                        },
                                    );
                                },
                            );
                        };
                    if compact_surface {
                        let (_, button) = compact_selection_menu(ui, request_focus, content);
                        owned_focus.push(button);
                    } else {
                        content(ui);
                    }
                });
            });
        if !compact_surface {
            format_menu::measured(
                &ctx,
                measure_owner,
                section,
                canvas.width(),
                expected_height,
                panel.response.rect,
            );
        }
        let popup_open = font_popups.iter().any(|(_, open)| *open);
        let popup_rects: Vec<_> = font_popups
            .iter()
            .filter_map(|(id, _)| ctx.memory(|memory| memory.area_rect(id.with("popup"))))
            .collect();
        ctx.data_mut(|data| data.insert_temp(slot.with("font_popup"), popup_open));
        let (pointer_event, pointer_released) = ctx.input(|input| {
            let released = input.pointer.any_released();
            (
                (input.pointer.any_pressed() || released)
                    .then(|| input.pointer.interact_pos())
                    .flatten(),
                released,
            )
        });
        let panel_rect = panel.response.rect;
        let pointer_in_companion = pointer_event.is_some_and(|pos| {
            panel_rect.contains(pos)
                || ((popup_open || popup_was_open)
                    && popup_rects.iter().any(|rect| rect.contains(pos)))
        });
        if title_active && ime_active && pointer_in_companion {
            ctx.memory_mut(|memory| memory.request_focus(MapCanvas::title_editor_id()));
        }
        ctx.data_mut(|data| data.insert_temp(slot.with("owned_focus"), owned_focus.clone()));
        let focus = ctx.memory(|memory| memory.focused());
        let focused_in_companion = focus.is_some_and(|id| owned_focus.contains(&id));
        let has_change = size_change.is_some()
            || change.is_some()
            || inline_format_change.is_some()
            || inline_size_change.is_some()
            || inline_style_change.is_some();
        let keyboard_finish = pointer_event.is_none()
            && ((popup_was_open && !popup_open)
                || ((size_was_editing && !size_is_editing
                    || inline_size_was_editing && !inline_size_is_editing)
                    && focus.is_none())
                || (has_change && focus.is_none()));
        let refocus = ime_active
            || keyboard_finish
            || (pointer_released
                && (!touch_allowed
                    || has_change
                    || close
                    || (!popup_open && !size_is_editing && !inline_size_is_editing)));
        if title_active
            && if pointer_event.is_some() {
                pointer_in_companion
            } else {
                focused_in_companion || (popup_open && focus.is_none()) || keyboard_finish
            }
            && let Some(doc) = self.doc_mut()
        {
            doc.view.retain_title_draft_this_frame(&ctx, refocus);
            if (pointer_released || keyboard_finish)
                && refocus
                && let Some(serial) = doc.view.title_edit_serial()
            {
                let frame = ctx.cumulative_frame_nr();
                ctx.data_mut(|data| {
                    data.insert_temp(
                        slot.with("restore_title"),
                        CardTitleRestore {
                            instance: target.instance,
                            sheet: target.sheet,
                            root: target.root,
                            topic: target.topic,
                            serial,
                            frame,
                        },
                    );
                });
                ctx.request_repaint();
            }
        }
        let mut updated_target = target.clone();
        let mut changed = false;
        let mut inline_format_error = None;
        if let Some(format) = inline_format_change
            && let Some(doc) = self.doc_mut()
        {
            match MapCanvas::format_title_selection(&ctx, &doc.doc, &mut doc.view, format) {
                Ok(applied) => changed |= applied,
                Err(error) => inline_format_error = Some(error),
            }
        }
        for style in inline_size_change.into_iter().chain(inline_style_change) {
            let Some(doc) = self.doc_mut() else { break };
            match MapCanvas::style_title_selection(&ctx, &doc.doc, &mut doc.view, style) {
                Ok(applied) => changed |= applied,
                Err(error) => inline_format_error = Some(error),
            }
        }
        for change in size_change.into_iter().chain(change) {
            let Some(updated) = self.apply_card_text_change(&updated_target, change) else {
                break;
            };
            updated_target = updated;
            changed = true;
        }
        if let Some(error) = inline_format_error {
            self.toasts.warning(error);
        }
        if close {
            ctx.data_mut(|data| {
                data.remove::<CardTextTarget>(slot);
                data.insert_temp(slot.with("dismissed"), context_owner);
            });
            ctx.memory_mut(|memory| {
                memory.request_focus(if title_active {
                    MapCanvas::title_editor_id()
                } else {
                    MapCanvas::id()
                });
            });
        } else if changed {
            ctx.data_mut(|data| data.insert_temp(slot, updated_target.clone()));
            if title_active && ctx.input(|input| input.pointer.any_released()) {
                ctx.memory_mut(|memory| memory.request_focus(MapCanvas::title_editor_id()));
            }
        }
        if focus_editor_after_toolbar && title_active && !close {
            ctx.memory_mut(|memory| memory.request_focus(MapCanvas::title_editor_id()));
            if let Some(doc) = self.doc_mut() {
                doc.view.retain_title_draft_this_frame(&ctx, true);
            }
        }
        if let Some(serial) = focus_toolbar_after_editor
            && let Some(control) = bold_control
            && !close
        {
            let frame = ctx.cumulative_frame_nr();
            ctx.data_mut(|data| {
                data.insert_temp(
                    slot.with("focus_after_editor"),
                    CardTextFocusAfterEditor {
                        target: updated_target,
                        serial,
                        control,
                        frame,
                    },
                );
            });
        }
        if let Some(command) = command {
            self.exec(&ctx, command);
        }
        if let Some(section) = requested_section {
            ctx.data_mut(|data| {
                data.insert_temp(slot.with("section_after_editor"), (context_owner, section))
            });
        }
        true
    }

    fn finish_card_context_section(&mut self, ctx: &Context) {
        let slot = card_text_slot(self.current_viewport);
        let request = ctx.data_mut(|data| {
            let request =
                data.get_temp::<(egui::Id, ContextSection)>(slot.with("section_after_editor"));
            data.remove::<(egui::Id, ContextSection)>(slot.with("section_after_editor"));
            request
        });
        let Some((owner, section)) = request else {
            return;
        };
        let Some(doc) = self.doc_mut() else { return };
        if format_menu::owner(&doc.doc, &doc.view) != owner || doc.view.title_ime_active(ctx) {
            return;
        }
        match doc.view.try_commit_edit(&mut doc.doc) {
            Ok(_) => {
                format_menu::set_section(ctx, owner, section);
                ctx.request_repaint();
            }
            Err(error) => {
                self.toasts.error(error.to_string());
            }
        }
    }

    pub(crate) fn context_arrange_controls(&mut self, ui: &mut Ui) -> Option<Cmd> {
        use thinoda_canvas::BoardAction;
        use thinoda_core::board::{Band, ZOrder};
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            for (label, action) in [
                ("Bring to front", BoardAction::ZOrder(ZOrder::Front)),
                ("Bring forward", BoardAction::ZOrder(ZOrder::Forward)),
                ("Send backward", BoardAction::ZOrder(ZOrder::Backward)),
                ("Send to back", BoardAction::ZOrder(ZOrder::Back)),
                ("Above map", BoardAction::SetBand(Band::Above)),
                ("Below map", BoardAction::SetBand(Band::Below)),
            ] {
                let command = Cmd::BoardAction(action);
                if self.command_available(&command)
                    && ui.button(t(label)).clicked()
                    && widgets::touch_activation_allowed(ui.ctx())
                {
                    picked = Some(command);
                }
            }
        });
        self.context_geometry_controls(ui);
        picked
    }

    fn context_geometry_target(
        &self,
    ) -> Option<(
        thinoda_core::board::BoardMember,
        thinoda_core::Rect,
        f32,
        bool,
        f64,
    )> {
        use thinoda_core::Rect;
        use thinoda_core::board::{BoardMember, MIN_CARD_SIZE};
        let doc = self.doc()?;
        let sheet = doc.doc.sheet();
        let (member, rect, rotation, rotatable, min_size) = match (
            doc.view.selection.as_slice(),
            doc.view.board_selection.as_slice(),
        ) {
            ([], [id]) => {
                let object = sheet.canvas.object(*id)?;
                if object.is_connector()
                    || (sheet.canvas.scene.contains(*id)
                        && thinoda_core::scene_hierarchy::SceneHierarchy::from_canvas(
                            &sheet.canvas,
                        )
                        .is_ok_and(|hierarchy| hierarchy.is_locked(*id)))
                {
                    return None;
                }
                (
                    BoardMember::Object(*id),
                    object.rect,
                    object.rotation,
                    !sheet.canvas.scene.containers.contains(id),
                    1.0,
                )
            }
            ([id], []) => {
                let topic = sheet.topic(*id)?;
                let (card, center) = (topic.card?, topic.position?);
                let weighted = sheet.canvas.objects.iter().any(|object| {
                    matches!(&object.kind, thinoda_core::CanvasObjectKind::Connector(connector)
                        if connector.sankey.is_some()
                            && [connector.from, connector.to].contains(&thinoda_core::Endpoint::Topic(*id)))
                });
                (
                    BoardMember::Card(*id),
                    Rect::from_center_size(center, card.size),
                    card.rotation,
                    !weighted,
                    f64::from(MIN_CARD_SIZE),
                )
            }
            _ => return None,
        };
        // A grouped member would drag its group along; connectors follow ends.
        if sheet.board_member_group(member).is_some() || sheet.is_board_member_locked(member) {
            return None;
        }
        Some((member, rect, rotation, rotatable, min_size))
    }

    /// Exact geometry for one ungrouped board item. Each edit is one undo step.
    fn context_geometry_controls(&mut self, ui: &mut Ui) {
        use thinoda_core::board::{BoardMember, MAX_BOARD_COORDINATE};
        use thinoda_core::{Rect, Vec2};
        let Some((member, rect, rotation, rotatable, min_size)) = self.context_geometry_target()
        else {
            return;
        };
        let Some(doc) = self.doc() else { return };
        // Object ids are per sheet, so drafts are scoped to this document sheet.
        let owner = egui::Id::unique((&doc.key, doc.doc.active_index()));
        let max = f64::from(MAX_BOARD_COORDINATE);
        let mut commits = Vec::new();
        let mut changed = None;
        ui.separator();
        egui::Grid::new(("geometry", member))
            .num_columns(4)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                let fields = [
                    ("Left", f64::from(rect.min.x), -max..=max),
                    ("Top", f64::from(rect.min.y), -max..=max),
                    ("Width", f64::from(rect.size.x), min_size..=max),
                    ("Height", f64::from(rect.size.y), min_size..=max),
                    ("Rotation", f64::from(rotation), 0.0..=359.9),
                ];
                for (index, (label, stored, range)) in fields.into_iter().enumerate() {
                    if index == 4 && !rotatable {
                        continue;
                    }
                    let label = ui.label(t(label));
                    let key = egui::Id::unique(("board-geometry", owner, member, index));
                    if let Some(value) = crate::sankey_ui::number_edit(
                        ui,
                        key,
                        label.id,
                        stored,
                        range,
                        1,
                        &mut commits,
                    ) {
                        changed = Some((index, value as f32));
                    }
                    if index % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        let mut error = None;
        if let Some((index, value)) = changed {
            let result = (|| {
                let doc = self
                    .doc_mut()
                    .ok_or_else(|| t("Not possible here").to_owned())?;
                doc.commit_canvas_drafts()?;
                doc.doc
                    .edit_sheet("Geometry", |sheet| {
                        let invalid = thinoda_core::EditError::Invalid;
                        match index {
                            0 | 1 => {
                                let target = if index == 0 {
                                    Vec2::new(value, rect.min.y)
                                } else {
                                    Vec2::new(rect.min.x, value)
                                };
                                sheet
                                    .move_board_members(&[member], target - rect.min)
                                    .map_err(invalid)
                            }
                            2 | 3 => {
                                let mut size = rect.size;
                                if index == 2 {
                                    size.x = value;
                                } else {
                                    size.y = value;
                                }
                                let resized = Rect::from_min_size(rect.min, size);
                                match member {
                                    BoardMember::Object(id) => {
                                        sheet.resize_canvas_object(id, resized).map_err(invalid)
                                    }
                                    BoardMember::Card(id) => {
                                        let mut card = sheet
                                            .topic(id)
                                            .and_then(|topic| topic.card)
                                            .ok_or(thinoda_core::EditError::NoSuchTopic(id))?;
                                        card.size = size;
                                        sheet.set_position(id, resized.center())?;
                                        sheet.set_topic_card(id, Some(card)).map_err(invalid)
                                    }
                                }
                            }
                            _ => match member {
                                BoardMember::Object(id) => {
                                    sheet.rotate_canvas_object(id, value).map_err(invalid)
                                }
                                BoardMember::Card(id) => {
                                    let mut card = sheet
                                        .topic(id)
                                        .and_then(|topic| topic.card)
                                        .ok_or(thinoda_core::EditError::NoSuchTopic(id))?;
                                    card.rotation = value;
                                    sheet.set_topic_card(id, Some(card)).map_err(invalid)
                                }
                            },
                        }
                    })
                    .map_err(|error| error.to_string())
            })();
            error = result.err();
        }
        crate::sankey_ui::settle_number_drafts(ui.ctx(), commits, error.as_deref());
        if let Some(error) = error {
            self.toasts.error(error);
        }
    }

    pub(crate) fn has_context_arrange_controls(&self) -> bool {
        use thinoda_canvas::BoardAction;
        use thinoda_core::{Band, ZOrder};
        self.context_geometry_target().is_some()
            || [
                BoardAction::ZOrder(ZOrder::Front),
                BoardAction::ZOrder(ZOrder::Forward),
                BoardAction::ZOrder(ZOrder::Backward),
                BoardAction::ZOrder(ZOrder::Back),
                BoardAction::SetBand(Band::Above),
                BoardAction::SetBand(Band::Below),
            ]
            .into_iter()
            .any(|action| self.command_available(&Cmd::BoardAction(action)))
    }

    pub(crate) fn selection_context_actions(&mut self, ui: &mut Ui) -> Option<Cmd> {
        fn applicable(app: &ThinodaApp, entries: Vec<CtxEntry>, topics: bool) -> Vec<CtxEntry> {
            entries
                .into_iter()
                .filter_map(|entry| match entry {
                    CtxEntry::Command { ref command, .. } => {
                        // The compact strip immediately above already exposes these commands.
                        let direct = if topics {
                            matches!(
                                command,
                                Cmd::Canvas(
                                    Action::InsertChild
                                        | Action::StartRelationship
                                        | Action::ToggleTodo
                                ) | Cmd::AddFimChild
                                    | Cmd::EditField(FocusField::Notes | FocusField::Hyperlink)
                                    | Cmd::Labels
                            ) || (app.settings.ai.enabled
                                && matches!(command, Cmd::Ai(crate::ai::AiCommand::Brainstorm)))
                        } else {
                            matches!(
                                command,
                                Cmd::Canvas(Action::Copy | Action::Duplicate | Action::Delete)
                                    | Cmd::EditSmartData
                            )
                        };
                        (!direct && app.command_available(command)).then_some(entry)
                    }
                    CtxEntry::Submenu {
                        label,
                        icon,
                        entries,
                    } => {
                        let entries = applicable(app, entries, topics);
                        (!entries.is_empty()).then_some(CtxEntry::Submenu {
                            label,
                            icon,
                            entries,
                        })
                    }
                    CtxEntry::Caption(_)
                    | CtxEntry::Separator
                    | CtxEntry::CardText
                    | CtxEntry::MarkupToggle { .. } => None,
                })
                .collect()
        }
        let (_, entries) = self.canvas_context_menu();
        let mut picked = None;
        let topics = self.doc().is_some_and(|doc| {
            !doc.view.selection.is_empty() && doc.view.board_selection.is_empty()
        });
        let entries = applicable(self, entries, topics);
        ui.horizontal_wrapped(|ui| {
            if topics {
                for (icon, label, command) in [
                    (
                        icons::SUBTOPIC,
                        "Add subtopic",
                        Cmd::Canvas(Action::InsertChild),
                    ),
                    (
                        icons::RELATIONSHIP,
                        "Connect topics",
                        Cmd::Canvas(Action::StartRelationship),
                    ),
                    (
                        icons::LINK,
                        "Edit hyperlink",
                        Cmd::EditField(FocusField::Hyperlink),
                    ),
                    (icons::NOTE, "Edit notes", Cmd::EditField(FocusField::Notes)),
                    (icons::LABEL, "Edit labels", Cmd::Labels),
                    (icons::TODO, "Toggle to-do", Cmd::Canvas(Action::ToggleTodo)),
                ] {
                    if self.command_available(&command)
                        && widgets::icon_button(ui, icon, t(label), false).clicked()
                    {
                        picked = Some(command);
                    }
                }
                let command = Cmd::Ai(crate::ai::AiCommand::Brainstorm);
                if self.settings.ai.enabled
                    && self.command_available(&command)
                    && ui.button(t("Expand ideas")).clicked()
                {
                    picked = Some(command);
                }
            }
            if !topics {
                if self.command_available(&Cmd::EditSmartData)
                    && ui.button(t("Edit data…")).clicked()
                {
                    picked = Some(Cmd::EditSmartData);
                }
                for (label, action) in [
                    ("Copy", Action::Copy),
                    ("Duplicate", Action::Duplicate),
                    ("Delete", Action::Delete),
                ] {
                    let command = Cmd::Canvas(action);
                    if self.command_available(&command) && ui.button(t(label)).clicked() {
                        picked = Some(command);
                    }
                }
            }
            if !entries.is_empty() {
                guarded_menu_button(ui, t("More actions"), |ui| {
                    let mut card_text = false;
                    if at_menu_root(ui)
                        && topics
                        && self.command_available(&Cmd::Canvas(Action::ToggleMarker(
                            "priority-1".into(),
                        )))
                    {
                        menu_button(ui, t("Marker"), |ui| self.marker_menu(ui, &mut picked));
                    }
                    if at_menu_root(ui)
                        && self.command_available(&Cmd::FindReplace)
                        && ui.button(t("Find and Replace…")).clicked()
                    {
                        picked = Some(Cmd::FindReplace);
                        ui.close();
                    }
                    let mut markup_action = None;
                    self.context_menu_level(
                        ui,
                        &entries,
                        &mut picked,
                        &mut card_text,
                        &mut markup_action,
                    );
                    self.apply_markup_menu_action(markup_action);
                });
            }
        });
        if !widgets::touch_activation_allowed(ui.ctx()) {
            return None;
        }
        picked
    }

    fn other_selection_menu(&mut self, ctx: &Context, canvas: egui::Rect) -> bool {
        let Some(doc) = self.doc() else { return false };
        if doc.view.board_selection.is_empty()
            && doc.view.selected_object.is_none()
            && doc.view.selection.len() <= 1
        {
            return false;
        }
        if doc.view.editing_board_object().is_some()
            || doc.view.editing_topic().is_some()
            || doc.view.has_active_canvas_gesture()
            || self.zen
            || self.search.open
            || self.any_modal_open()
            || self.palette.open
        {
            return true;
        }
        let owner = format_menu::owner(&doc.doc, &doc.view);
        format_menu::prepare(ctx, owner);
        let topics = !doc.view.selection.is_empty()
            && doc.view.board_selection.is_empty()
            && doc.view.selected_object.is_none();
        let editable = topics
            && StyleTargets::from_view(doc.doc.sheet(), &doc.view)
                .is_some_and(|targets| !targets.locked)
            && !doc.has_inspector_changes()
            && doc.fim_edit.is_none();
        let text = editable
            && doc.view.selection.iter().all(|id| {
                doc.doc.sheet().topic(*id).is_some_and(|topic| {
                    topic
                        .card
                        .is_none_or(|card| card.kind != thinoda_core::board::CardKind::Image)
                })
            });
        let style = editable
            && (doc.view.selection.iter().all(|id| {
                doc.doc
                    .sheet()
                    .topic(*id)
                    .is_some_and(|topic| topic.card.is_none())
            }) || doc.view.selection.iter().all(|id| {
                doc.doc
                    .sheet()
                    .topic(*id)
                    .is_some_and(|topic| topic.card.is_some())
            }));
        let cards = topics
            && doc.view.selection.iter().all(|id| {
                doc.doc
                    .sheet()
                    .topic(*id)
                    .is_some_and(|topic| topic.card.is_some())
            });
        let arrange = self.has_context_arrange_controls();
        let Some(doc) = self.doc_mut() else {
            return true;
        };
        let Some((anchor, controls)) = doc.view.selected_board_geometry(&doc.doc) else {
            return true;
        };
        if !anchor.intersects(canvas) {
            return true;
        }
        let mut sections = vec![(ContextSection::Actions, t("Actions"))];
        if text {
            sections.push((ContextSection::Text, t("Text")));
        }
        if style {
            sections.push((ContextSection::Style, t("Style")));
        }
        if arrange {
            sections.push((ContextSection::Arrange, t("Arrange")));
        }
        let mut section = format_menu::section(ctx, owner, ContextSection::Actions);
        if !sections.iter().any(|(value, _)| *value == section) {
            section = ContextSection::Actions;
        }
        let id = format_menu::area_id(ctx);
        let size = format_menu::desired_size(ctx, owner, section, canvas.width());
        let compact_open = compact_selection_menu_open(ctx);
        let sizing_pass =
            !compact_open && !format_menu::has_measurement(ctx, owner, section, canvas.width());
        let avoid = [egui::Rect::from_min_size(
            canvas.min,
            vec2(76.0, canvas.height()),
        )];
        let Some((rect, compact)) = selection_menu_layout(
            canvas,
            anchor,
            size,
            &avoid,
            &controls,
            sizing_pass,
            compact_open,
        ) else {
            return true;
        };
        let mut command = None;
        if !format_menu::claim(ctx, format_menu::Producer::Selection) {
            return true;
        }
        let menu = egui::Area::new(id)
            .order(format_menu::ORDER)
            .fixed_pos(rect.min)
            .constrain_to(canvas)
            .movable(false)
            .sizing_pass(sizing_pass)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let mut content = |ui: &mut Ui| {
                        let width = if compact {
                            size.x.min((canvas.width() - 12.0).max(1.0))
                        } else {
                            rect.width()
                        };
                        ui.set_width((width - 16.0).max(1.0));
                        let previous_section = section;
                        format_menu::tabs(ui, &mut section, &sections, true);
                        if section != previous_section {
                            format_menu::set_section(ctx, owner, section);
                            section = previous_section;
                            ctx.request_repaint();
                        }
                        match section {
                            ContextSection::Actions => command = self.selection_context_actions(ui),
                            ContextSection::Text => self.context_topic_text_properties(ui),
                            ContextSection::Style => {
                                if cards {
                                    self.context_card_style_properties(ui)
                                } else {
                                    self.context_topic_style_properties(ui)
                                }
                            }
                            ContextSection::Arrange => command = self.context_arrange_controls(ui),
                        }
                    };
                    if compact {
                        compact_selection_menu(ui, false, content);
                    } else {
                        content(ui);
                    }
                });
            });
        if !compact {
            format_menu::measured(
                ctx,
                owner,
                section,
                canvas.width(),
                size.y,
                menu.response.rect,
            );
        }
        if sizing_pass {
            ctx.request_repaint();
        }
        if let Some(command) = command {
            self.exec(ctx, command);
        }
        true
    }

    fn context_topic_text_properties(&mut self, ui: &mut Ui) {
        let Some(doc) = self.doc() else { return };
        let Some(id) = doc.view.primary() else { return };
        let Some(topic) = doc.doc.sheet().topic(id) else {
            return;
        };
        let ids = doc.view.selection.clone();
        let style = topic.style.clone();
        let mut resolved = thinoda_core::theme::resolve_style(doc.doc.sheet(), id, doc.view.dark);
        let styles: Vec<_> = ids
            .iter()
            .map(|id| thinoda_core::theme::resolve_style(doc.doc.sheet(), *id, doc.view.dark))
            .collect();
        let mixed = styles.iter().any(|style| *style != resolved);
        let family_mixed = styles
            .iter()
            .any(|style| style.font_family != resolved.font_family);
        resolved.bold = styles.iter().all(|style| style.bold);
        resolved.italic = styles.iter().all(|style| style.italic);
        resolved.underline = styles.iter().all(|style| style.underline);
        resolved.strikethrough = styles.iter().all(|style| style.strikethrough);
        let target = CardTextTarget {
            document: doc.key.clone(),
            instance: doc.doc.instance_id(),
            sheet: doc.doc.active_index(),
            root: doc.doc.sheet().root,
            topic: id,
            revision: doc.doc.state_id(),
        };
        let mut change = None;
        let mut owned = Vec::new();
        ui.label(
            RichText::new(if mixed {
                format!("{} · {}", t("Selected objects"), t("Mixed"))
            } else {
                t(if ids.len() > 1 {
                    "Selected objects"
                } else {
                    "Selected object"
                })
                .to_owned()
            })
            .small(),
        );
        ui.horizontal_wrapped(|ui| {
            for (icon, label, on, next) in [
                (
                    icons::BOLD,
                    "Bold",
                    resolved.bold,
                    CardTextChange::Bold(!resolved.bold),
                ),
                (
                    icons::ITALIC,
                    "Italic",
                    resolved.italic,
                    CardTextChange::Italic(!resolved.italic),
                ),
                (
                    icons::UNDERLINE,
                    "Underline",
                    resolved.underline,
                    CardTextChange::Underline(!resolved.underline),
                ),
                (
                    icons::STRIKE,
                    "Strikethrough",
                    resolved.strikethrough,
                    CardTextChange::Strikethrough(!resolved.strikethrough),
                ),
            ] {
                if card_text_owned_icon(ui, icon, t(label), on, false, &mut owned) {
                    change = Some(next);
                }
            }
            for (align, icon, label) in [
                (TextAlign::Left, icons::TEXT_ALIGN_LEFT, "Align Left"),
                (TextAlign::Center, icons::TEXT_ALIGN_CENTER, "Align Center"),
                (TextAlign::Right, icons::TEXT_ALIGN_RIGHT, "Align Right"),
            ] {
                if card_text_owned_icon(
                    ui,
                    icon,
                    t(label),
                    align == resolved.align,
                    false,
                    &mut owned,
                ) {
                    change = Some(CardTextChange::Align(align));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let mut family = style.font_family.clone();
            let picked = ui
                .allocate_ui(vec2(120.0, 22.0), |ui| {
                    let (response, picked) =
                        font_selector_mixed(ui, &mut self.fonts, &mut family, family_mixed);
                    response.accessible_name(t("Font Family"));
                    picked
                })
                .inner;
            if picked {
                change = Some(CardTextChange::Family(family));
            }
            let owner = Some(egui::Id::unique(&target));
            let mut size = resolved.font_size;
            let (_, commit) =
                touch_numeric_value(ui, &mut size, "context-topic-size", owner, |ui, value| {
                    ui.add(egui::DragValue::new(value).range(6.0..=96.0).speed(0.5))
                        .accessible_name(t("Font Size"))
                });
            if commit && size != resolved.font_size {
                change = Some(CardTextChange::Size(size));
            }
            if let (_, Some(color)) = card_text_color_menu(
                ui,
                &target,
                Some(style.text_color),
                resolved.text_color,
                &mut owned,
            ) {
                change = Some(CardTextChange::Color(color));
            }
        });
        if let Some(change) = change
            && let Some(doc) = self.doc_mut()
        {
            let result = doc.doc.edit_sheet(change.label(), |sheet| {
                sheet.update_style(&ids, |style| change.apply(style))?;
                for id in &ids {
                    if let Some(topic) = sheet.topic_mut(*id) {
                        for run in &mut topic.inline_text.runs {
                            change.clear_override(&mut run.style);
                        }
                        topic.inline_text.runs.retain(|run| !run.style.is_empty());
                    }
                }
                Ok(())
            });
            if let Err(error) = result {
                self.toasts.error(error.to_string());
            }
        }
    }

    fn context_card_style_properties(&mut self, ui: &mut Ui) {
        let Some(doc) = self.doc() else { return };
        let Some(targets) = StyleTargets::from_view(doc.doc.sheet(), &doc.view)
            .filter(|targets| !targets.locked && targets.shapes.is_empty())
        else {
            return;
        };
        let ids = targets.topics;
        let Some(cards) = ids
            .iter()
            .map(|id| doc.doc.sheet().topic(*id).and_then(|topic| topic.card))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let Some(card) = cards.first().copied() else {
            return;
        };
        let common = cards.iter().all(|value| value.color == card.color);
        let target =
            egui::Id::unique((format_menu::owner(&doc.doc, &doc.view), doc.doc.state_id()));
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            if !common {
                ui.label(t("Mixed"));
            }
            ui.menu_button(t("Fill"), |ui| {
                scroll_menu(ui, |ui| {
                    ui.set_width(232.0);
                    if ui
                        .selectable_label(common && card.color.is_none(), t("Auto"))
                        .clicked()
                    {
                        picked = Some(None);
                    }
                    if let Some(color) = widgets::color_swatches(
                        ui,
                        &SWATCHES,
                        card.color.filter(|_| common).map(from_color),
                    ) {
                        picked = Some(Some(to_color(color)));
                    }
                    ui.collapsing(t("Custom color"), |ui| {
                        if let Some(color) = crate::board_ui::custom_color_picker(
                            ui,
                            "card-fill",
                            &target,
                            card.color.unwrap_or(Color::WHITE),
                        ) {
                            picked = Some(Some(color));
                        }
                    });
                });
            });
            if ids.len() == 1 {
                menu_button(ui, t("More style options"), |ui| {
                    self.board_card_geometry_properties(ui)
                });
            }
        });
        if let Some(color) = picked
            && widgets::touch_activation_allowed(ui.ctx())
            && let Some(doc) = self.doc_mut()
        {
            let result = doc.doc.edit_sheet("Fill", |sheet| {
                for (id, mut card) in ids.into_iter().zip(cards) {
                    card.color = color;
                    sheet
                        .set_topic_card(id, Some(card))
                        .map_err(thinoda_core::EditError::Invalid)?;
                }
                Ok(())
            });
            if let Err(error) = result {
                self.toasts.error(error.to_string());
            }
        }
    }

    fn context_topic_style_properties(&mut self, ui: &mut Ui) {
        let Some(doc) = self.doc() else { return };
        let Some(id) = doc.view.primary() else { return };
        let resolved = thinoda_core::theme::resolve_style(doc.doc.sheet(), id, doc.view.dark);
        let ids = doc.view.selection.clone();
        let owner = egui::Id::unique((doc.doc.instance_id(), doc.doc.state_id(), &ids));
        let mut shape = resolved.shape;
        egui::ComboBox::from_id_salt("context-topic-shape")
            .selected_text(t(shape.label()))
            .show_ui(ui, |ui| {
                for value in TopicShape::ALL {
                    ui.selectable_value(&mut shape, value, t(value.label()));
                }
            })
            .response
            .accessible_name(t("Shape"));
        let mut width = resolved.border_width;
        let (_, commit) = touch_numeric_value(
            ui,
            &mut width,
            "context-border-width",
            Some(owner),
            |ui, value| {
                ui.add(egui::DragValue::new(value).range(0.0..=8.0).speed(0.5))
                    .accessible_name(t("Width"))
            },
        );
        let mut color = None;
        for (label, field, current) in [
            ("Fill", StyleColor::Fill, resolved.fill),
            ("Border", StyleColor::Border, resolved.border_color),
        ] {
            ui.menu_button(t(label), |ui| {
                if let Some(value) = widgets::color_swatches(ui, &SWATCHES, current.map(from_color))
                {
                    color = Some((field, to_color(value)));
                }
            });
        }
        if (shape != resolved.shape || commit && width != resolved.border_width)
            && let Some(doc) = self.doc_mut()
        {
            let result = doc.doc.edit_sheet("Shape", |sheet| {
                sheet.update_style(&ids, |style| {
                    if shape != resolved.shape {
                        style.shape = Some(shape);
                    }
                    if commit && width != resolved.border_width {
                        style.border_width = Some(width);
                    }
                })
            });
            if let Err(error) = result {
                self.toasts.error(error.to_string());
            }
        }
        if let Some((field, color)) = color {
            self.apply_style_color(field, color);
        }
    }

    fn topic_toolbar(
        &mut self,
        ctx: &Context,
        board_toolbar: Option<egui::Rect>,
        editing_toolbar: Option<egui::Rect>,
        context_strip: Option<egui::Rect>,
    ) {
        if !self.settings.show_topic_toolbar {
            return;
        }
        let text_target = self.card_text_target();
        if text_target.is_some() {
            return;
        }
        let Some(doc) = self.doc() else { return };
        // Title editing opens Text and remembers its section separately.
        let editing_title = doc.view.editing_topic().is_some();
        let owner = format_menu::owner(&doc.doc, &doc.view);
        // Entering title editing must not close unrelated popups via prepare.
        let section_owner = if editing_title {
            owner.with("title")
        } else {
            owner
        };
        format_menu::prepare(ctx, owner);
        if ctx.data(|data| {
            data.get_temp::<egui::Id>(card_text_slot(self.current_viewport).with("dismissed"))
        }) == Some(owner)
        {
            return;
        }
        let mut section = format_menu::section(
            ctx,
            section_owner,
            if editing_title {
                ContextSection::Text
            } else {
                ContextSection::Actions
            },
        );
        let enabled = StyleTargets::from_view(doc.doc.sheet(), &doc.view)
            .is_some_and(|targets| !targets.locked)
            && !doc.view.has_active_canvas_gesture()
            && !doc.has_inspector_changes();
        let can_arrange = self.has_context_arrange_controls();
        let ai_enabled = self.settings.ai.enabled;
        let compact_studio =
            self.studio_enabled() && compact_inspector_layout(ctx.content_rect().width());
        // On phones the header already opens Format. Leave the nearby
        // control to active text edits instead of covering adjacent topics.
        if compact_studio && !editing_title && !self.zen {
            return;
        }
        let Some(d) = self.doc_mut() else { return };
        if d.view.selection.len() != 1
            || !d.view.board_selection.is_empty()
            || d.view.editing_board_object().is_some()
            || d.view.relationship_from.is_some()
            || d.view.has_active_canvas_gesture()
        {
            return;
        }
        let Some(unrotated_rect) = d.view.selected_topic_rect(&d.doc) else {
            return;
        };
        let Some(selected) = d.view.primary() else {
            return;
        };
        let canvas = d.view.canvas_rect();
        let topic = d.doc.sheet().topic(selected);
        let has_link = topic.is_some_and(|topic| topic.hyperlink.is_some());
        let todo = topic.is_some_and(|topic| topic.todo.is_some());
        let card = topic.and_then(|topic| topic.card);
        let is_board = d.doc.sheet().uses_board_semantics();
        let origin = canvas.center() + d.view.offset;
        let zoom = d.view.zoom;
        let controls = d.view.selected_control_rects(&d.doc);
        let layout = is_board.then(|| d.view.layout_for(&d.doc));
        let rect = layout
            .as_ref()
            .and_then(|layout| layout.rect(selected))
            .map(|rect| {
                let rotation = card.map_or(0.0, |card| card.rotation);
                board_screen_rect(
                    thinoda_core::board::rotated_bounds(rect, rotation),
                    origin,
                    zoom,
                )
            })
            .unwrap_or(unrotated_rect);
        let below = rect.top() - 52.0 < canvas.top();
        let mut position = egui::pos2(
            rect.center().x,
            if below {
                rect.bottom() + 12.0
            } else {
                rect.top() - 12.0
            },
        );
        let toolbar_id = format_menu::area_id(ctx);
        let mut available = canvas.shrink(4.0);
        if let Some(strip) = context_strip {
            available.min.y = available.min.y.max(strip.bottom() + 4.0);
        }
        let mut safe_clip = None;
        if !available.is_positive() {
            return;
        }
        let measure_id = toolbar_id.with((
            "board_measure_key",
            ctx.viewport_id(),
            format!("{section:?}"),
        ));
        let compact_slot = toolbar_id.with("topic_compact");
        let size_slot = measure_id.with("expanded_size");
        let was_compact = ctx
            .data(|data| data.get_temp::<bool>(compact_slot))
            .unwrap_or(false);
        let previous_size = if was_compact {
            ctx.data(|data| data.get_temp::<egui::Vec2>(size_slot))
        } else {
            ctx.memory(|memory| memory.area_rect(toolbar_id))
                .map(|rect| rect.size())
        };
        let compact_open = compact_selection_menu_open(ctx);
        let measure_key = (is_board || !controls.is_empty()).then(|| {
            topic_toolbar_measure_key(
                ctx,
                available,
                &d.key,
                ai_enabled,
                has_link,
                todo,
                text_target.is_some(),
            )
        });
        if measure_key.is_none() {
            ctx.data_mut(|data| data.remove::<TopicToolbarMeasureKey>(measure_id));
        }
        let stored_key = ctx.data(|data| data.get_temp::<TopicToolbarMeasureKey>(measure_id));
        let sizing_pass = !compact_studio
            && measure_key.as_ref().is_some_and(|key| {
                !compact_open
                    && (previous_size.is_none()
                        || stored_key.as_ref().is_none_or(|stored| {
                            stored != key && !stored.differs_only_in_content(key)
                        }))
            });
        if !compact_studio && board_toolbar.is_some() && previous_size.is_none() {
            ctx.request_repaint();
        }
        let mut compact_surface = false;
        if compact_studio
            || (compact_open
                || (is_board
                    && !sizing_pass
                    && previous_size.is_some_and(|size| {
                        size.x > available.width() || size.y > available.height()
                    })))
                && !controls.is_empty()
        {
            let Some(clear) =
                selection_menu_placement(available, rect, vec2(48.0, 48.0), &[], &controls)
            else {
                return;
            };
            position = egui::pos2(
                clear.center().x,
                if below { clear.top() } else { clear.bottom() },
            );
            compact_surface = true;
        } else if is_board && !sizing_pass {
            let Some(size) = previous_size else { return };
            if size.x > available.width() || size.y > available.height() {
                return;
            }
            let left =
                (position.x - size.x * 0.5).clamp(available.left(), available.right() - size.x);
            let top = (if below {
                position.y
            } else {
                position.y - size.y
            })
            .clamp(available.top(), available.bottom() - size.y);
            let desired = egui::Rect::from_min_size(egui::pos2(left, top), size);
            let Some(layout) = layout.as_ref() else {
                return;
            };
            let sheet = d.doc.sheet();
            let mut obstacles = board_card_obstacles(sheet, layout, origin, zoom, canvas);
            obstacles.extend_from_slice(&controls);
            if card.is_none() {
                let mut visible = rect;
                if let Some(clip) = thinoda_core::scene::topic_clip_rect(sheet, selected) {
                    visible = visible.intersect(board_screen_rect(clip, origin, zoom));
                }
                visible = visible.intersect(canvas);
                if visible.is_positive() {
                    obstacles.push(visible);
                }
            }
            for zone in sheet.zones.iter().filter(|zone| !zone.name.is_empty()) {
                let frame = board_screen_rect(zone.frame, origin, zoom);
                if !frame.intersects(canvas) {
                    continue;
                }
                // Frame names may contain newlines. Match the fixed-size text
                // used by the canvas rather than assuming a single title row.
                let title_height = ctx.fonts_mut(|fonts| {
                    let galley = fonts.layout_no_wrap(
                        zone.name.clone(),
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                    );
                    galley.size().y.max(galley.mesh_bounds.bottom())
                });
                let title = egui::Rect::from_min_max(
                    frame.min,
                    egui::pos2(
                        frame.right(),
                        (frame.top() + (6.0 + title_height).max(24.0)).min(frame.bottom()),
                    ),
                )
                .intersect(canvas);
                if title.is_positive() {
                    obstacles.push(title);
                }
            }
            if let Some(board) = board_toolbar {
                obstacles.push(board.expand(6.0));
                if let Some(editing) = editing_toolbar {
                    obstacles.push(editing.expand(4.0));
                }
            }
            // Allow for card outlines as well as egui's Area rounding.
            let pixels_per_point = ctx.pixels_per_point();
            if !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
                return;
            }
            let clearance = 2.0 / pixels_per_point + 1.125;
            if !clearance.is_finite() {
                return;
            }
            let clear = nearest_clear_toolbar_rect(desired, available, &obstacles, clearance)
                .or_else(|| nearest_clear_toolbar_rect(desired, available, &controls, clearance));
            let clear = if let Some(clear) = clear {
                clear
            } else if !controls.is_empty() {
                let Some(clear) =
                    selection_menu_placement(available, rect, vec2(48.0, 48.0), &[], &controls)
                else {
                    return;
                };
                compact_surface = true;
                clear
            } else {
                format_menu::place(available, rect, size, &obstacles)
            };
            // Preserve the card frame's shadow where it fits; do not move the
            // toolbar farther away merely to make room for the shadow.
            let shadow_clip = clear.expand(8.0 + clearance * 0.5);
            // If egui unexpectedly changes the size this pass, neither its
            // paint nor its widgets may escape the last safe placement.
            safe_clip = Some(
                if obstacles
                    .iter()
                    .all(|obstacle| !shadow_clip.intersects(obstacle.expand(clearance * 0.5)))
                {
                    shadow_clip
                } else {
                    clear.expand(clearance * 0.5)
                },
            );
            position = egui::pos2(
                clear.center().x,
                if below { clear.top() } else { clear.bottom() },
            );
        } else if !is_board
            && !sizing_pass
            && !controls.is_empty()
            && let Some(size) = previous_size
        {
            let desired = egui::Rect::from_min_size(
                egui::pos2(
                    (position.x - size.x * 0.5).clamp(
                        available.left(),
                        (available.right() - size.x).max(available.left()),
                    ),
                    (if below {
                        position.y
                    } else {
                        position.y - size.y
                    })
                    .clamp(
                        available.top(),
                        (available.bottom() - size.y).max(available.top()),
                    ),
                ),
                size,
            );
            let clear = if let Some(clear) =
                nearest_clear_toolbar_rect(desired, available, &controls, 3.0)
            {
                clear
            } else {
                let Some(clear) =
                    selection_menu_placement(available, rect, vec2(48.0, 48.0), &[], &controls)
                else {
                    return;
                };
                compact_surface = true;
                clear
            };
            position = egui::pos2(
                clear.center().x,
                if below { clear.top() } else { clear.bottom() },
            );
        } else if !is_board && let (Some(board), Some(size)) = (board_toolbar, previous_size) {
            // Keep the existing non-board toolbar placement unchanged.
            let left = (position.x - size.x * 0.5).clamp(
                available.left(),
                (available.right() - size.x).max(available.left()),
            );
            let top = (if below {
                position.y
            } else {
                position.y - size.y
            })
            .clamp(
                available.top(),
                (available.bottom() - size.y).max(available.top()),
            );
            let desired = egui::Rect::from_min_size(egui::pos2(left, top), size);
            if board.expand(6.0).intersects(desired) {
                let left = board.right() + 8.0;
                if available.right() - left < size.x {
                    let clear = format_menu::place(available, rect, size, &[board]);
                    position = egui::pos2(
                        clear.center().x,
                        if below { clear.top() } else { clear.bottom() },
                    );
                } else {
                    available.min.x = left;
                }
            }
        }
        let mut cmd = None;
        if !format_menu::claim(ctx, format_menu::Producer::Selection) {
            return;
        }
        let shown = egui::Area::new(toolbar_id)
            .order(format_menu::ORDER)
            .pivot(if below {
                egui::Align2::CENTER_TOP
            } else {
                egui::Align2::CENTER_BOTTOM
            })
            .fixed_pos(position)
            .constrain_to(available)
            .movable(false)
            .sizing_pass(sizing_pass)
            .show(ctx, |ui| {
                if let Some(clip) = safe_clip {
                    ui.shrink_clip_rect(clip);
                }
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let mut content = |ui: &mut Ui| {
                        ui.set_width(308.0_f32.min(available.width() - 16.0).max(1.0));
                        let mut sections = vec![(ContextSection::Actions, t("Actions"))];
                        let image = card
                            .is_some_and(|card| card.kind == thinoda_core::board::CardKind::Image);
                        if !image && enabled {
                            sections.push((ContextSection::Text, t("Text")));
                        }
                        if enabled {
                            sections.push((ContextSection::Style, t("Style")));
                        }
                        if can_arrange {
                            sections.push((ContextSection::Arrange, t("Arrange")));
                        }
                        if !sections.iter().any(|(value, _)| *value == section) {
                            section = ContextSection::Actions;
                        }
                        let before = section;
                        format_menu::tabs(ui, &mut section, &sections, true);
                        if section != before {
                            format_menu::set_section(ctx, section_owner, section);
                        }
                        match section {
                            ContextSection::Actions => cmd = self.selection_context_actions(ui),
                            ContextSection::Text => {
                                ui.add_enabled_ui(enabled, |ui| {
                                    self.context_topic_text_properties(ui)
                                });
                            }
                            ContextSection::Style => {
                                ui.add_enabled_ui(enabled, |ui| {
                                    if card.is_some() {
                                        self.board_card_properties(ui);
                                        if image {
                                            self.image_properties(ui);
                                        }
                                    } else {
                                        self.context_topic_style_properties(ui);
                                    }
                                });
                            }
                            ContextSection::Arrange => cmd = self.context_arrange_controls(ui),
                        }
                    };
                    if compact_surface {
                        compact_selection_menu(ui, false, content);
                    } else {
                        content(ui);
                    }
                });
            });
        ctx.data_mut(|data| {
            data.insert_temp(compact_slot, compact_surface);
            if !compact_surface {
                data.insert_temp(size_slot, shown.response.rect.size());
            }
        });
        if let Some(measure_key) = measure_key.filter(|_| !compact_surface) {
            ctx.data_mut(|data| data.insert_temp(measure_id, measure_key));
            if !sizing_pass
                && previous_size.is_some_and(|size| {
                    let actual = shown.response.rect.size();
                    (actual.x - size.x).abs() > 0.125 || (actual.y - size.y).abs() > 0.125
                })
            {
                if let Some(mut state) = egui::containers::AreaState::load(ctx, toolbar_id) {
                    state.interactable = false;
                    ctx.memory_mut(|memory| {
                        memory
                            .areas_mut()
                            .set_state(egui::LayerId::new(format_menu::ORDER, toolbar_id), state);
                    });
                }
                ctx.request_discard("board topic toolbar size changed");
                ctx.request_repaint();
                return;
            }
        }
        if let Some(command) = cmd {
            self.exec(ctx, command);
        }
    }

    pub(crate) fn markup_toggle_available(&self) -> bool {
        let Some(doc) = self.doc() else {
            return false;
        };
        if !doc.view.board_selection.is_empty() {
            return doc.view.board_selection.iter().all(|id| {
                doc.doc.sheet().canvas.object(*id).is_some_and(|object| {
                    object.label_rich_text.is_none()
                        && !doc
                            .doc
                            .sheet()
                            .is_board_member_locked(thinoda_core::board::BoardMember::Object(*id))
                })
            });
        }
        !doc.view.selection.is_empty()
            && doc.view.selection.iter().all(|id| {
                doc.doc
                    .sheet()
                    .topic(*id)
                    .is_some_and(|topic| topic.inline_text.is_empty())
            })
    }

    pub(crate) fn selected_markup_enabled(&self) -> bool {
        let Some(doc) = self.doc() else {
            return false;
        };
        if !doc.view.board_selection.is_empty() {
            return doc.view.board_selection.iter().all(|id| {
                doc.doc
                    .sheet()
                    .canvas
                    .object(*id)
                    .is_some_and(|object| object.label_syntax.is_some())
            });
        }
        !doc.view.selection.is_empty()
            && doc.view.selection.iter().all(|id| {
                doc.doc
                    .sheet()
                    .topic(*id)
                    .is_some_and(|topic| topic.title_syntax.is_some())
            })
    }

    fn toggle_selected_markup(&mut self) {
        let Some(doc) = self.doc_mut() else {
            return;
        };
        let object_ids = doc.view.board_selection.clone();
        let topic_ids = doc.view.selection.clone();
        if object_ids.is_empty() && topic_ids.is_empty() {
            return;
        }
        let use_markup = if !object_ids.is_empty() {
            !object_ids.iter().all(|id| {
                doc.doc
                    .sheet()
                    .canvas
                    .object(*id)
                    .is_some_and(|object| object.label_syntax.is_some())
            })
        } else {
            !topic_ids.iter().all(|id| {
                doc.doc
                    .sheet()
                    .topic(*id)
                    .is_some_and(|topic| topic.title_syntax.is_some())
            })
        };
        doc.view.commit_edit(&mut doc.doc);
        let result = doc.doc.edit_sheet("Toggle markup syntax", |sheet| {
            if !object_ids.is_empty() {
                for id in object_ids {
                    sheet
                        .update_canvas_object(id, |object| {
                            object.label_syntax = use_markup.then(|| {
                                thinoda_core::markup::MarkupSyntax::gfm(
                                    thinoda_core::markup::MarkupProfile::Label,
                                )
                            });
                        })
                        .map_err(thinoda_core::EditError::Invalid)?;
                }
            } else {
                for id in topic_ids {
                    if let Some(topic) = sheet.topic_mut(id) {
                        let profile = if topic.card.is_some() {
                            thinoda_core::markup::MarkupProfile::Label
                        } else {
                            thinoda_core::markup::MarkupProfile::Inline
                        };
                        topic.title_syntax =
                            use_markup.then(|| thinoda_core::markup::MarkupSyntax::gfm(profile));
                    }
                }
            }
            Ok(())
        });
        if let Err(error) = result {
            self.toasts.warning(error.to_string());
        }
    }

    fn apply_markup_menu_action(&mut self, action: Option<crate::context_menus::MarkupMenuAction>) {
        match action {
            Some(crate::context_menus::MarkupMenuAction::Toggle) => self.toggle_selected_markup(),
            Some(crate::context_menus::MarkupMenuAction::ConvertFormatting) => {
                self.convert_selected_formatting_to_markup();
            }
            None => {}
        }
    }

    /// Whether every selected field carries rich formatting that the explicit
    /// "Convert formatting to Markdown" command can rewrite as GFM source.
    pub(crate) fn markup_conversion_available(&self) -> bool {
        let Some(doc) = self.doc() else {
            return false;
        };
        let sheet = doc.doc.sheet();
        if !doc.view.board_selection.is_empty() {
            return doc.view.board_selection.iter().all(|id| {
                sheet.canvas.object(*id).is_some_and(|object| {
                    object
                        .label_rich_text
                        .as_ref()
                        .is_some_and(|rich| !rich.is_empty())
                        && !sheet
                            .is_board_member_locked(thinoda_core::board::BoardMember::Object(*id))
                })
            });
        }
        !doc.view.selection.is_empty()
            && doc.view.selection.iter().all(|id| {
                sheet
                    .topic(*id)
                    .is_some_and(|topic| !topic.inline_text.is_empty())
            })
    }

    /// Rewrites rich bold/italic/strikethrough as GFM source, clears the rich
    /// runs and enables markup in one undoable edit. Unrepresentable styling is
    /// dropped only after the warning toast discloses it.
    fn convert_selected_formatting_to_markup(&mut self) {
        if !self.markup_conversion_available() {
            return;
        }
        let Some(doc) = self.doc_mut() else {
            return;
        };
        let object_ids = doc.view.board_selection.clone();
        let topic_ids = doc.view.selection.clone();
        doc.view.commit_edit(&mut doc.doc);
        let mut lossy = false;
        let result = doc
            .doc
            .edit_sheet("Convert formatting to Markdown", |sheet| {
                if !object_ids.is_empty() {
                    for id in object_ids {
                        let mut failure = None;
                        sheet
                            .update_canvas_object(id, |object| {
                                let Some(rich) = object.label_rich_text.clone() else {
                                    return;
                                };
                                let (source, loss) = thinoda_core::markup::convert_inline_text(
                                    object.label(),
                                    &rich,
                                );
                                lossy |= loss;
                                if let Err(error) = object.set_label_with_rich_text(&source, None) {
                                    failure = Some(error);
                                    return;
                                }
                                object.label_syntax =
                                    Some(thinoda_core::markup::MarkupSyntax::gfm(
                                        thinoda_core::markup::MarkupProfile::Label,
                                    ));
                            })
                            .map_err(thinoda_core::EditError::Invalid)?;
                        if let Some(error) = failure {
                            return Err(thinoda_core::EditError::Invalid(error));
                        }
                    }
                } else {
                    for id in topic_ids {
                        if let Some(topic) = sheet.topic_mut(id) {
                            let formatting = std::mem::take(&mut topic.inline_text);
                            let (source, loss) = thinoda_core::markup::convert_inline_text(
                                &topic.title,
                                &formatting,
                            );
                            lossy |= loss;
                            topic.title = source;
                            let profile = if topic.card.is_some() {
                                thinoda_core::markup::MarkupProfile::Label
                            } else {
                                thinoda_core::markup::MarkupProfile::Inline
                            };
                            topic.title_syntax =
                                Some(thinoda_core::markup::MarkupSyntax::gfm(profile));
                        }
                    }
                }
                Ok(())
            });
        match result {
            Err(error) => {
                self.toasts.warning(error.to_string());
            }
            Ok(_) if lossy => {
                self.toasts
                    .warning(t(crate::markup_text::CONVERT_LOSS).to_owned());
            }
            Ok(_) => {}
        }
    }

    /// Explicit per-note opt-in to `markdown-v2` inline math (D16). Undoable;
    /// the stored Markdown source is never rewritten.
    fn set_primary_note_math(&mut self, enabled: bool) {
        let Some(doc) = self.doc_mut() else {
            return;
        };
        let Some(id) = doc.view.primary() else {
            return;
        };
        let format = if enabled {
            thinoda_core::notes::NoteFormat::MarkdownV2
        } else {
            thinoda_core::notes::NoteFormat::MarkdownV1
        };
        let label = if enabled {
            "Enable note math"
        } else {
            "Disable note math"
        };
        if let Err(error) = doc
            .doc
            .edit_sheet(label, |sheet| sheet.set_note_format(id, format))
        {
            self.toasts.warning(error.to_string());
        }
    }

    fn context_menu(&mut self, ui: &mut Ui, cmd: &mut Option<Cmd>) {
        if at_menu_root(ui) {
            self.board_table_context_menu(ui);
        }
        let (context, entries) = self.canvas_context_menu();
        let mut card_text = false;
        let mut markup_action = None;
        self.context_menu_level(ui, &entries, cmd, &mut card_text, &mut markup_action);
        self.apply_markup_menu_action(markup_action);
        let key = if card_text {
            Some(crate::menu_usage::card_text_key(context))
        } else {
            cmd.as_ref()
                .and_then(|command| crate::menu_usage::key(context, command))
        };
        if let Some(key) = key {
            self.record_menu_usage(&key);
        }
    }

    fn context_menu_level(
        &mut self,
        ui: &mut Ui,
        entries: &[CtxEntry],
        cmd: &mut Option<Cmd>,
        card_text: &mut bool,
        markup: &mut Option<crate::context_menus::MarkupMenuAction>,
    ) {
        if let Some(path_id) = ui.data(|data| data.get_temp::<egui::Id>(drill_path_key())) {
            self.render_drill_menu(
                ui,
                path_id,
                entries,
                |_, entry| match entry {
                    CtxEntry::Submenu { label, entries, .. } => Some((t(label), entries, true)),
                    _ => None,
                },
                |app, ui, entry| {
                    app.context_entries(ui, std::slice::from_ref(entry), cmd, card_text, markup);
                },
            );
        } else {
            self.context_entries(ui, entries, cmd, card_text, markup);
        }
    }

    /// Renders context-menu rows; enablement always comes from `command_available`.
    fn context_entries(
        &self,
        ui: &mut Ui,
        entries: &[CtxEntry],
        cmd: &mut Option<Cmd>,
        card_text: &mut bool,
        toggle_markup: &mut Option<crate::context_menus::MarkupMenuAction>,
    ) {
        for entry in entries {
            match entry {
                CtxEntry::Separator => {
                    ui.separator();
                }
                CtxEntry::Caption(text) => {
                    widgets::caption(ui, t(text));
                }
                CtxEntry::Submenu {
                    label,
                    icon,
                    entries,
                } => {
                    let text = t(label);
                    let title = match icon {
                        Some(icon) => format!("{icon} {text}"),
                        None => text.to_owned(),
                    };
                    menu_button(ui, title, |ui| {
                        self.context_entries(ui, entries, cmd, card_text, toggle_markup);
                    })
                    .response
                    .accessible_name(text);
                }
                CtxEntry::Command {
                    label,
                    command,
                    checked,
                } => {
                    let label = t(label);
                    let enabled = self.command_available(command);
                    let clicked = if let Some(checked) = checked {
                        let mut value = *checked;
                        ui.add_enabled(enabled, egui::Checkbox::new(&mut value, label))
                            .clicked()
                    } else {
                        let shortcut = Self::shortcut_hint_for_mode(ui.ctx(), command, self.mode);
                        let icon = crate::command_icons::command_glyph(command);
                        ui.add_enabled_ui(enabled, |ui| {
                            thinoda_ui::ribbon::menu_item(ui, Some(icon), label, shortcut)
                        })
                        .inner
                        .accessible_name(label)
                        .clicked()
                    };
                    if clicked && widgets::touch_activation_allowed(ui.ctx()) {
                        *cmd = Some(command.clone());
                        ui.close();
                    }
                }
                CtxEntry::MarkupToggle {
                    enabled,
                    available,
                    convertible,
                } => {
                    let mut value = *enabled;
                    if ui
                        .add_enabled(*available, egui::Checkbox::new(&mut value, t("Markdown")))
                        .clicked()
                        && widgets::touch_activation_allowed(ui.ctx())
                    {
                        *toggle_markup = Some(crate::context_menus::MarkupMenuAction::Toggle);
                        ui.close();
                    }
                    if *convertible
                        && ui
                            .add(egui::Button::new(t(crate::markup_text::CONVERT)).truncate())
                            .on_hover_text(t(crate::markup_text::CONVERT_HINT))
                            .clicked()
                        && widgets::touch_activation_allowed(ui.ctx())
                    {
                        *toggle_markup =
                            Some(crate::context_menus::MarkupMenuAction::ConvertFormatting);
                        ui.close();
                    }
                }
                CtxEntry::CardText => {
                    let Some((target, enabled)) = self.card_text_target() else {
                        continue;
                    };
                    let label = card_text_label();
                    if ui
                        .add_enabled_ui(enabled, |ui| {
                            thinoda_ui::ribbon::menu_item(
                                ui,
                                Some(icons::BOARD_TEXT.into()),
                                label,
                                None,
                            )
                        })
                        .inner
                        .accessible_name(label)
                        .clicked()
                        && widgets::touch_activation_allowed(ui.ctx())
                    {
                        Self::open_card_text_toolbar(ui.ctx(), self.current_viewport, target);
                        *card_text = true;
                        ui.close();
                    }
                }
            }
        }
    }

    /// Counts one context-menu activation when the user opted in; never reorders menus.
    fn record_menu_usage(&mut self, key: &str) {
        if !self.settings.collect_menu_usage {
            return;
        }
        let Some(paths) = self.services.paths.as_ref() else {
            return;
        };
        if let Err(error) = crate::menu_usage::record(paths, key) {
            self.toasts.warning(format!(
                "{}: {error}",
                t("Could not update menu usage counts")
            ));
        }
    }

    /// Opt-in, local-only context-menu counts: toggle, review and clear.
    fn menu_usage_section(&mut self, ui: &mut Ui, activation_allowed: bool) {
        // Counts need a local config directory, which the web app does not have.
        let Some(paths) = self.services.paths.clone() else {
            return;
        };
        widgets::section(ui, t("Menu usage"), true, |ui| {
            widgets::property_field(ui, t("Count context-menu use"), |ui| {
                widgets::toggle(
                    ui,
                    &mut self.settings.collect_menu_usage,
                    t("Count context-menu use"),
                )
            });
            widgets::caption(
                ui,
                t(
                    "Optional. Counts stay on this device, are never uploaded and never reorder menus.",
                ),
            );
            let shown_id = egui::Id::unique("thinoda_menu_usage_counts");
            let confirm_id = egui::Id::unique("thinoda_menu_usage_confirm_clear");
            let mut shown = ui.data(|d| d.get_temp::<Vec<(String, u32)>>(shown_id));
            let mut confirm = ui.data(|d| d.get_temp::<bool>(confirm_id).unwrap_or(false));
            ui.horizontal_wrapped(|ui| {
                let toggle = if shown.is_some() {
                    t("Hide counts")
                } else {
                    t("Show counts")
                };
                if ui.button(toggle).clicked() && activation_allowed {
                    shown = if shown.is_some() {
                        None
                    } else {
                        match crate::menu_usage::load(&paths) {
                            Ok(counts) => Some(crate::menu_usage::ranked(&counts)),
                            Err(error) => {
                                self.toasts.warning(format!(
                                    "{}: {error}",
                                    t("Could not read menu usage counts")
                                ));
                                None
                            }
                        }
                    };
                }
                if !confirm {
                    if ui.button(t("Clear counts")).clicked() && activation_allowed {
                        confirm = true;
                    }
                } else {
                    ui.label(t("Clear all menu usage counts?"));
                    if ui.button(t("Clear")).clicked() && activation_allowed {
                        confirm = false;
                        match crate::menu_usage::clear(&paths) {
                            Ok(()) => {
                                if let Some(counts) = shown.as_mut() {
                                    counts.clear();
                                }
                            }
                            Err(error) => {
                                self.toasts.warning(format!(
                                    "{}: {error}",
                                    t("Could not clear menu usage counts")
                                ));
                            }
                        }
                    }
                    if ui.button(t("Cancel")).clicked() && activation_allowed {
                        confirm = false;
                    }
                }
            });
            if let Some(counts) = &shown {
                if counts.is_empty() {
                    widgets::caption(ui, t("No counts recorded yet."));
                } else {
                    egui::Grid::new("menu_usage_grid")
                        .striped(true)
                        .show(ui, |ui| {
                            for (key, count) in counts {
                                ui.label(key);
                                ui.label(count.to_string());
                                ui.end_row();
                            }
                        });
                }
            }
            ui.data_mut(|d| {
                match shown {
                    Some(counts) => {
                        d.insert_temp(shown_id, counts);
                    }
                    None => d.remove::<Vec<(String, u32)>>(shown_id),
                }
                d.insert_temp(confirm_id, confirm);
            });
        });
    }

    fn home(&mut self, ui: &mut Ui) {
        let studio = self.studio_enabled();
        if studio && !self.studio_home.gallery {
            self.studio_start(ui);
            return;
        }
        let mut cmd = None;
        let p = Palette::of_ui(ui);
        if !self.settings.enable_software_board_features
            && self.template_category == Some(templates::TemplateCategory::Software)
        {
            self.template_category = None;
            self.template_choice = None;
        }
        egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::same(if studio && ui.available_width() < 640.0 {
                12
            } else {
                32
            }))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                if studio {
                    ui.horizontal(|ui| {
                        if ui
                            .button(RichText::new(icons::ARROW_LEFT).size(20.0))
                            .accessible_name(t("Projects"))
                            .on_hover_text(t("Projects"))
                            .clicked()
                            && widgets::touch_activation_allowed(ui.ctx())
                        {
                            self.studio_home = StudioHome::default();
                            self.template_choice = None;
                        }
                        ui.heading(RichText::new(t("Templates")).size(22.0).strong());
                    });
                    let search = ui
                        .add(
                            TextEdit::singleline(&mut self.studio_home.query)
                                .hint_text(t("Search templates"))
                                .desired_width(ui.available_width().min(420.0)),
                        )
                        .accessible_name(t("Search templates"));
                    if search.changed() {
                        self.template_choice = None;
                    }
                } else {
                    ui.heading(RichText::new(t("Create a new map")).size(22.0).strong());
                }
                let previous = self.template_category;
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("template_category")
                        .selected_text(
                            self.template_category
                                .map_or(t("All"), |category| t(category.label())),
                        )
                        .width(ui.available_width().min(360.0))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.template_category, None, t("All"));
                            for category in templates::TemplateCategory::ALL {
                                if category == templates::TemplateCategory::Software
                                    && !self.settings.enable_software_board_features
                                {
                                    continue;
                                }
                                ui.selectable_value(
                                    &mut self.template_category,
                                    Some(category),
                                    t(category.label()),
                                );
                            }
                        })
                        .response
                        .accessible_name(t("Template Category"));
                    if self.template_category.is_some()
                        && ui.button(t("All templates")).clicked()
                        && widgets::touch_activation_allowed(ui.ctx())
                    {
                        self.template_category = None;
                    }
                });
                if previous != self.template_category {
                    self.template_choice = None;
                }
                ui.add_space(12.0);
                egui::Panel::bottom("template_actions")
                    .exact_size(64.0)
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        ui.separator();
                        let side = ui.spacing().interact_size.y;
                        egui::Panel::right("home_github_badge")
                            .exact_size(side)
                            .resizable(false)
                            .frame(egui::Frame::NONE)
                            .show(ui, |ui| {
                                crate::brand::github_badge(ui, side);
                            });
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    self.template_choice.is_some(),
                                    widgets::primary(ui, t("Create")),
                                )
                                .clicked()
                                && widgets::touch_activation_allowed(ui.ctx())
                            {
                                cmd = self.template_choice.map(Cmd::NewFromTemplate);
                            }
                            if widgets::secondary_button(ui, t("Cancel")).clicked()
                                && widgets::touch_activation_allowed(ui.ctx())
                            {
                                self.template_choice = None;
                                if studio {
                                    self.studio_home = StudioHome::default();
                                } else if let Some(index) =
                                    self.home_return_to.as_ref().and_then(|key| {
                                        self.docs.iter().position(|doc| &doc.key == key)
                                    })
                                {
                                    self.active = index;
                                }
                            }
                            if let Some(template) = self.template_choice.and_then(|id| {
                                templates::TEMPLATES
                                    .iter()
                                    .find(|template| template.id == id)
                            }) {
                                ui.label(t(template.name));
                            } else {
                                widgets::caption(ui, t("Select a template, then choose Create."));
                            }
                        });
                    });
                egui::ScrollArea::vertical()
                    .id_salt((
                        "home_templates",
                        self.template_category
                            .map_or("all", |category| category.label()),
                        studio && !self.studio_home.query.is_empty(),
                    ))
                    .show(ui, |ui| {
                        if studio && !self.studio_home.query.trim().is_empty() {
                            if let Some(id) = crate::template_gallery::search(
                                ui,
                                self.template_category,
                                &mut self.template_choice,
                                self.settings.enable_software_board_features,
                                &self.studio_home.query,
                            ) {
                                cmd = Some(Cmd::NewFromTemplate(id));
                            }
                            return;
                        }
                        if let Some(action) = crate::template_gallery::show(
                            ui,
                            self.template_category,
                            &mut self.template_choice,
                            &self.settings.recent_templates,
                            self.settings.enable_software_board_features,
                        ) {
                            match action {
                                crate::template_gallery::GalleryAction::Navigate(category) => {
                                    self.template_category = Some(category);
                                    self.template_choice = None;
                                }
                                crate::template_gallery::GalleryAction::Create(id) => {
                                    cmd = Some(Cmd::NewFromTemplate(id));
                                }
                            }
                        }
                        if studio {
                            return;
                        }
                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            ui.heading(RichText::new(t("Recent")).size(18.0).strong());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::secondary_button(ui, t("Open File…")).clicked() {
                                    cmd = Some(Cmd::Open);
                                }
                            });
                        });
                        ui.add_space(6.0);
                        let recent: Vec<_> = self
                            .settings
                            .existing_recent()
                            .into_iter()
                            .cloned()
                            .collect();
                        if recent.is_empty() {
                            widgets::caption(ui, t("No recent files"));
                        }
                        for r in recent.iter().take(20) {
                            ui.horizontal(|ui| {
                                let pin_label = if r.pinned { t("Unpin") } else { t("Pin") };
                                if ui
                                    .small_button(if r.pinned { icons::PIN } else { icons::UNPIN })
                                    .accessible_name(pin_label)
                                    .on_hover_text(pin_label)
                                    .clicked()
                                {
                                    self.settings.pin_recent(&r.path, !r.pinned);
                                    self.save_settings();
                                }
                                let name = r
                                    .path
                                    .file_name()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                if ui.link(name).clicked() {
                                    cmd = Some(Cmd::OpenPath(r.path.clone()));
                                }
                                let cloud = thinoda_platform::cloud::provider_for_path(
                                    &self.services.cloud,
                                    &r.path,
                                );
                                if let Some(c) = cloud {
                                    widgets::chip(
                                        ui,
                                        &format!("{} {}", icons::CLOUD, c.name),
                                        p.accent,
                                    );
                                }
                                widgets::caption(
                                    ui,
                                    r.path
                                        .parent()
                                        .map(|x| x.display().to_string())
                                        .unwrap_or_default(),
                                );
                            });
                        }
                    });
            });
        if let Some(c) = cmd {
            let ctx = ui.ctx().clone();
            self.exec(&ctx, c);
        }
    }

    pub(crate) fn outliner(&mut self, ui: &mut Ui, ribbon_only: bool) -> bool {
        let ctx = ui.ctx().clone();
        let touch_actions_allowed = widgets::touch_activation_allowed(&ctx);
        let shortcuts = self.active_canvas_bindings(ctx.os());
        let (mut action, toggle_ribbon) = if ribbon_only || self.zen || !self.ribbon_active() {
            self.outline_tools(ui, ribbon_only, &shortcuts)
        } else {
            (None, false)
        };
        if ribbon_only {
            if let Some(a) = action {
                self.canvas_action(&ctx, a);
            }
            return toggle_ribbon;
        }
        let mut fim_record = None;
        let mut fim_node_request = None;
        if let Some((record, can_insert)) = self.doc().and_then(|doc| {
            let source = doc.doc.sheet().fim.as_ref()?;
            let record = source.record_for_topic(doc.view.primary()?)?;
            Some((record, source.node_parent(record).is_some()))
        }) {
            scroll_row_offset(
                ui,
                "outline_fim_actions",
                ui.available_width(),
                32.0,
                None,
                |ui| {
                    for (label, position, enabled) in [
                        ("Edit FIM node", None, true),
                        ("Add FIM child", Some(crate::fim::FimInsertion::Child), true),
                        (
                            "Insert FIM node after",
                            Some(crate::fim::FimInsertion::After),
                            can_insert,
                        ),
                    ] {
                        let button = ui.add_enabled(enabled, egui::Button::new(t(label)));
                        if button.gained_focus() {
                            button.scroll_to_me(None);
                        }
                        if button.clicked() && touch_actions_allowed {
                            fim_node_request = Some((record, position));
                        }
                    }
                },
            );
        }
        let p = Palette::of_ui(ui);
        let Some(d) = self.docs.get_mut(self.active) else {
            return false;
        };
        let outline_id = egui::Id::unique((
            "outline_topics",
            &d.key,
            d.doc.workbook().active_sheet,
            d.doc.sheet().root,
        ));
        let focused = ctx.memory(|memory| memory.focused());
        let mut topic_focus = false;
        let frame = ctx.cumulative_frame_nr();
        let entering = ui.data_mut(|data| {
            let previous = data.get_temp::<u64>(outline_id.with("last_frame"));
            data.insert_temp(outline_id.with("last_frame"), frame);
            previous.is_none_or(|previous| previous.saturating_add(1) < frame)
        });
        let mut focus_topic = ui
            .data_mut(|data| data.remove_temp::<Option<TopicId>>(outline_id.with("focus_topic")))
            .flatten();
        if entering && !self.search.open {
            focus_topic = d.view.primary();
        }
        let primary = d.view.primary();
        let reveal_primary = ui.data_mut(|data| {
            let previous = data.get_temp::<Option<TopicId>>(outline_id.with("primary"));
            data.insert_temp(outline_id.with("primary"), primary);
            previous.is_some_and(|previous| previous != primary)
        });
        let mut finish_edit = false;
        let mut start_edit = None;
        let mut todo_change = None;
        let mut topic_command = None;
        let sheet = d.doc.sheet();
        let rows = outliner::rows(sheet);
        let margin = Margin::symmetric(
            (ui.available_width().max(0.0) * 0.025).min(32.0) as i8,
            (ui.available_height().max(0.0) * 0.04).min(18.0) as i8,
        );
        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(margin)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                let width = (ui.available_width() - 8.0).max(1.0);
                egui::ScrollArea::both()
                    .id_salt(outline_id)
                    .min_scrolled_width(0.0)
                    .min_scrolled_height(0.0)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.set_max_width(width);
                        if rows.is_empty() {
                            ui.vertical_centered(|ui| {
                                ui.heading(t("No topics on this sheet"));
                                if widgets::primary_button(ui, t("Floating Topic")).clicked()
                                    && touch_actions_allowed
                                {
                                    action = Some(Action::InsertFloating(thinoda_core::Vec2::ZERO));
                                }
                            });
                        }
                        let todo_progress = sheet.todo_progress();
                        let numbers = sheet.numbering_labels();
                        let mut following = Vec::new();
                        let compact_task = width < 460.0
                            || !thinoda_ui::fonts::ensure_icon_symbol(
                                ui.ctx(),
                                icons::TASK_PLANNING,
                            );
                        let task_width = if compact_task { 50.0 } else { 70.0 };
                        ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                        for &(id, depth) in &rows {
                            let Some(topic) = sheet.topic(id) else {
                                continue;
                            };
                            let display = workspace_topic_title(topic);
                            let title = display.as_ref();
                            let row_height = if depth == 0 { 40.0 } else { 34.0 };
                            ui.spacing_mut().interact_size.y = row_height;
                            let row = ui.horizontal(|ui| {
                                if d.view
                                    .filter
                                    .as_ref()
                                    .is_some_and(|keep| !keep.contains(&id))
                                {
                                    ui.multiply_opacity(0.3);
                                }
                                let right = ui.cursor().left() + width;
                                ui.add_space(depth as f32 * outliner::INDENT);
                                let has_kids = !sheet.children(id).is_empty();
                                if has_kids {
                                    let response = ui
                                        .push_id(("outline_disclosure", id), |ui| {
                                            outliner::disclosure(ui, topic.collapsed, title)
                                        })
                                        .inner;
                                    topic_focus |= focused == Some(response.id);
                                    if response.gained_focus() {
                                        response.scroll_to_me(None);
                                    }
                                    if touch_actions_allowed && response.clicked() {
                                        response.request_focus();
                                        d.view.select_only(id);
                                        action = Some(Action::ToggleCollapse);
                                    }
                                } else {
                                    let (dot, _) = ui.allocate_exact_size(
                                        vec2(Tokens::ICON_BUTTON, row_height),
                                        Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        dot.center(),
                                        if depth == 0 { 4.0 } else { 2.5 },
                                        p.text_muted,
                                    );
                                }
                                if let Some(number) = numbers.get(&id) {
                                    ui.label(RichText::new(number).color(p.text_muted));
                                }
                                if let Some(metadata) =
                                    sheet.fim.as_ref().and_then(|fim| fim.topic_metadata(id))
                                {
                                    let kind = match metadata.kind {
                                        thinoda_core::fim::FimKind::Field => "F",
                                        thinoda_core::fim::FimKind::Group => "G",
                                        thinoda_core::fim::FimKind::Choice => "G · X",
                                        thinoda_core::fim::FimKind::Rule => "R",
                                        thinoda_core::fim::FimKind::CodeList => "C",
                                        thinoda_core::fim::FimKind::Schema => "S",
                                        _ => "FIM",
                                    };
                                    ui.label(egui::RichText::new(kind).strong()).on_hover_text(
                                        format!(
                                            "{} · {}",
                                            metadata.identity.as_deref().unwrap_or_default(),
                                            metadata.version.as_deref().unwrap_or_default()
                                        ),
                                    );
                                    if let Some(cardinality) = &metadata.cardinality {
                                        ui.label(cardinality).on_hover_text(t("Cardinality"));
                                    }
                                    if metadata.usages > 1 {
                                        ui.label(format!("×{}", metadata.usages))
                                            .on_hover_text(t("Shared definition"));
                                    }
                                }
                                if let Some(todo) = topic.todo {
                                    let progress = todo_progress.get(&id);
                                    let mut done = progress.map_or(todo, |p| p.complete());
                                    let label = format!("{}: {title}", t("To-Do"));
                                    let checkbox = ui
                                        .push_id(("outline_todo", id), |ui| {
                                            ui.add(
                                                egui::Checkbox::without_text(&mut done)
                                                    .indeterminate(progress.is_some_and(|item| {
                                                        item.completed > 0 && !item.complete()
                                                    })),
                                            )
                                            .accessible_name(&label)
                                            .on_hover_text(&label)
                                        })
                                        .inner;
                                    if checkbox.gained_focus() {
                                        checkbox.scroll_to_me(None);
                                    }
                                    if checkbox.changed() && touch_actions_allowed {
                                        todo_change = Some((id, done));
                                    }
                                    if let Some(p) = progress.filter(|p| p.nested) {
                                        ui.label(
                                            RichText::new(format!("{}/{}", p.completed, p.total))
                                                .color(Palette::of_ui(ui).text_muted)
                                                .small(),
                                        );
                                    }
                                }
                                for (index, m) in topic.markers.iter().enumerate() {
                                    let mut text = RichText::new(markers::glyph(m));
                                    if let Some(color) = topic.marker_colors.get(&index) {
                                        text = text.color(thinoda_canvas::color32(*color));
                                    }
                                    ui.label(text);
                                }
                                let task = sheet.scheduling.tasks.get(&id);
                                let gap = ui.spacing().item_spacing.x;
                                let tail = if topic.notes.is_some() {
                                    Tokens::ICON_BUTTON + gap
                                } else {
                                    0.0
                                } + if topic.image.is_some() {
                                    48.0 + gap
                                } else {
                                    0.0
                                } + if task.is_some() {
                                    task_width + gap
                                } else {
                                    0.0
                                };
                                // Let ordinary rows fit beside their actions. Keep a readable
                                // minimum for deep branches, which scroll horizontally.
                                let min_title = if tail > 0.0 {
                                    (width * 0.3).min(120.0)
                                } else {
                                    (width * 0.55).min(180.0)
                                };
                                let title_width =
                                    (right - ui.cursor().left() - tail).max(min_title);
                                if ui.is_enabled() && d.view.editing_topic() == Some(id) {
                                    let mut text =
                                        d.view.editing_text().unwrap_or_default().to_string();
                                    let te_id = outline_id.with(("outliner_edit", id));
                                    d.view.protect_title_ime(ui.ctx(), te_id);
                                    let r = ui
                                        .add(
                                            TextEdit::singleline(&mut text)
                                                .id(te_id)
                                                .lock_focus(true)
                                                .hint_text(t("Topic title"))
                                                .desired_width(
                                                    (title_width
                                                        - ui.spacing().button_padding.x * 2.0)
                                                        .max(1.0),
                                                ),
                                        )
                                        .accessible_name(t("Topic title"));
                                    if !r.has_focus() && !r.lost_focus() {
                                        r.request_focus();
                                        r.scroll_to_me(None);
                                    } else if r.gained_focus() {
                                        r.scroll_to_me(None);
                                    }
                                    d.view.set_editing_text(&text);
                                    let (enter, tab, esc) = ui.input_mut(|i| {
                                        (
                                            i.consume_key(Modifiers::NONE, Key::Enter),
                                            i.consume_key(Modifiers::NONE, Key::Tab),
                                            i.consume_key(Modifiers::NONE, Key::Escape),
                                        )
                                    });
                                    if enter || tab || esc || r.lost_focus() {
                                        finish_edit = true;
                                        if esc {
                                            ui.data_mut(|data| {
                                                data.insert_temp(
                                                    outline_id.with("focus_topic"),
                                                    Some(id),
                                                );
                                            });
                                        }
                                        if enter {
                                            action = Some(Action::InsertSibling);
                                        } else if tab {
                                            action = Some(Action::InsertChild);
                                        }
                                    }
                                } else {
                                    let selected = d.view.selection.contains(&id);
                                    let r = ui
                                        .push_id(("outline_title", id), |ui| {
                                            let kind = if depth == 0 {
                                                WorkspaceRow::Heading
                                            } else {
                                                WorkspaceRow::Item
                                            };
                                            workspace_label(
                                                ui,
                                                vec2(title_width, row_height),
                                                title,
                                                None,
                                                selected,
                                                kind,
                                            )
                                        })
                                        .inner;
                                    if let Some(record) =
                                        sheet.fim.as_ref().and_then(|fim| fim.record_for_topic(id))
                                    {
                                        r.context_menu(|ui| {
                                            for (label, position) in [
                                                ("Edit FIM node", None),
                                                (
                                                    "Add FIM child",
                                                    Some(crate::fim::FimInsertion::Child),
                                                ),
                                                (
                                                    "Insert FIM node before",
                                                    Some(crate::fim::FimInsertion::Before),
                                                ),
                                                (
                                                    "Insert FIM node after",
                                                    Some(crate::fim::FimInsertion::After),
                                                ),
                                            ] {
                                                if ui.button(t(label)).clicked()
                                                    && touch_actions_allowed
                                                {
                                                    fim_node_request = Some((record, position));
                                                    ui.close();
                                                }
                                            }
                                        });
                                    }
                                    topic_focus |= focused == Some(r.id);
                                    if focus_topic == Some(id) {
                                        r.request_focus();
                                        topic_focus = true;
                                    }
                                    if (primary == Some(id) && reveal_primary) || r.gained_focus() {
                                        r.scroll_to_me(None);
                                    }
                                    if touch_actions_allowed && r.clicked() {
                                        r.request_focus();
                                        d.view.select_only(id);
                                    }
                                    if touch_actions_allowed && r.double_clicked() {
                                        d.view.select_only(id);
                                        if sheet.fim.is_some() {
                                            action = Some(Action::StartEdit);
                                        } else {
                                            start_edit = Some(id);
                                        }
                                    }
                                }
                                if let Some(task) = task {
                                    let percent = format!("{}%", task.progress_percent);
                                    let label =
                                        format!("{}: {title}, {percent}", t("Task Planning"));
                                    let caption = if compact_task {
                                        percent
                                    } else {
                                        format!("{} {percent}", icons::TASK_PLANNING)
                                    };
                                    let task_button = ui
                                        .add_sized(
                                            [task_width, row_height],
                                            egui::Button::new(caption).frame_when_inactive(false),
                                        )
                                        .accessible_name(&label)
                                        .on_hover_text(label);
                                    if task_button.gained_focus() {
                                        task_button.scroll_to_me(None);
                                    }
                                    if task_button.clicked() && touch_actions_allowed {
                                        topic_command = Some((id, Cmd::TaskPlanning));
                                    }
                                }
                                if topic.notes.is_some() {
                                    let notes = widgets::icon_button(
                                        ui,
                                        icons::NOTE,
                                        &format!("{}: {title}", t("Edit notes")),
                                        false,
                                    );
                                    if notes.gained_focus() {
                                        notes.scroll_to_me(None);
                                    }
                                    if notes.clicked() && touch_actions_allowed {
                                        topic_command =
                                            Some((id, Cmd::EditField(FocusField::Notes)));
                                    }
                                }
                                if let Some(texture) = topic
                                    .image
                                    .as_deref()
                                    .filter(|reference| sheet.resources.get(reference).is_ok())
                                    .and_then(|reference| {
                                        thinoda_canvas::resource_preview_texture(
                                            ui.ctx(),
                                            sheet,
                                            reference,
                                        )
                                    })
                                {
                                    let size = vec2(48.0, 32.0);
                                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                                    let source = texture.size_vec2();
                                    let scale =
                                        (rect.width() / source.x).min(rect.height() / source.y);
                                    let image_size = source * scale;
                                    let image_rect =
                                        egui::Rect::from_center_size(rect.center(), image_size);
                                    let tint = if d
                                        .view
                                        .filter
                                        .as_ref()
                                        .is_some_and(|keep| !keep.contains(&id))
                                    {
                                        Color32::WHITE.gamma_multiply(0.3)
                                    } else {
                                        Color32::WHITE
                                    };
                                    ui.put(
                                        image_rect,
                                        egui::Image::new((texture.id(), image_size))
                                            .fit_to_exact_size(image_size)
                                            .alt_text(format!(
                                                "{}: {}",
                                                t("Image preview"),
                                                topic.title
                                            ))
                                            .tint(tint),
                                    );
                                }
                            });
                            following.truncate(depth);
                            following.push(
                                topic.parent.is_some_and(|parent| {
                                    sheet.children(parent).last() != Some(&id)
                                }),
                            );
                            outliner::guides(
                                ui,
                                row.response.rect,
                                &following,
                                p.control_border.gamma_multiply(0.55),
                            );
                        }
                        if let Some(source) = &sheet.fim {
                            let associated: Vec<_> = source
                                .records()
                                .into_iter()
                                .filter(|record| {
                                    matches!(
                                        record.kind,
                                        thinoda_core::fim::FimKind::Rule
                                            | thinoda_core::fim::FimKind::CodeList
                                    ) && source.topic_for_record(record.record).is_none()
                                })
                                .collect();
                            if !associated.is_empty() {
                                ui.separator();
                                ui.strong(t("FIM data"));
                                for record in associated {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            if record.kind == thinoda_core::fim::FimKind::Rule {
                                                "R"
                                            } else {
                                                "C"
                                            },
                                        );
                                        let response =
                                            ui.add(egui::Button::new(&record.name).wrap());
                                        if response.clicked() && touch_actions_allowed {
                                            fim_record = Some(record.record);
                                        }
                                        response.context_menu(|ui| {
                                            if ui.button(t("Edit FIM node")).clicked()
                                                && touch_actions_allowed
                                            {
                                                fim_node_request = Some((record.record, None));
                                                ui.close();
                                            }
                                        });
                                    });
                                }
                            }
                        }
                    });
            });
        // Defer commits until the row projection has released its sheet borrow.
        if (finish_edit || start_edit.is_some())
            && let Err(error) = d.view.try_commit_edit(&mut d.doc)
        {
            self.toasts.error(error.to_string());
            return false;
        }
        if let Some(id) = start_edit {
            d.view.begin_edit(d.doc.sheet(), id, false);
        }
        if let Some((id, done)) = todo_change {
            self.set_subtree_todos(&ctx, id, done);
            return false;
        }
        if let Some((id, command)) = topic_command {
            if let Err(error) = d
                .flush_inspector_edit(&ctx)
                .and_then(|()| d.commit_canvas_drafts())
            {
                self.toasts.error(error);
            } else {
                d.view.select_only(id);
                if let Cmd::EditField(field) = command {
                    self.show_inspector_field(&ctx, field);
                } else {
                    self.exec(&ctx, command);
                }
            }
            return false;
        }
        // Keyboard in outliner when not editing.
        if ui.is_enabled()
            && !self.search.open
            && d.view.editing_topic().is_none()
            && d.view.editing_board_object().is_none()
            && !ctx.text_edit_focused()
            && !egui::Popup::is_any_open(&ctx)
        {
            let mut navigation = None;
            for (shortcut, a) in &shortcuts {
                if (topic_focus || matches!(a, Action::Undo | Action::Redo))
                    && action.is_none()
                    && ctx.input_mut(|i| i.consume_shortcut(shortcut))
                {
                    match a {
                        Action::Navigate(
                            direction @ (thinoda_core::navigation::Direction::Up
                            | thinoda_core::navigation::Direction::Down),
                        ) => navigation = Some(*direction),
                        _ => action = Some(a.clone()),
                    }
                    break;
                }
            }
            if topic_focus
                && action.is_none()
                && let Some(direction) = navigation
                && let Some(cur) = d.view.primary()
                && let Some(i) = rows.iter().position(|(id, _)| *id == cur)
            {
                let j = if direction == thinoda_core::navigation::Direction::Up {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(rows.len() - 1)
                };
                d.view.select_only(rows[j].0);
                ui.data_mut(|data| {
                    data.insert_temp(outline_id.with("focus_topic"), Some(rows[j].0));
                });
            }
            if topic_focus && action.is_none() {
                action = ctx.input(|input| {
                    input.events.iter().find_map(|event| match event {
                        egui::Event::Copy => Some(Action::Copy),
                        egui::Event::Cut => Some(Action::Cut),
                        egui::Event::Paste(text) => Some(Action::Paste(Some(text.clone()))),
                        _ => None,
                    })
                });
            }
        }
        if let Some(a) = action {
            self.canvas_action(&ctx, a);
            if topic_focus
                && let Some(doc) = self.doc()
                && doc.view.editing_topic().is_none()
            {
                ui.data_mut(|data| {
                    data.insert_temp(outline_id.with("focus_topic"), doc.view.primary());
                });
            }
            if let Some(text) = self.doc_mut().and_then(|doc| doc.view.clipboard_out.take()) {
                ctx.copy_text(text);
            }
        }
        if let Some(record) = fim_record {
            self.select_fim_record(&ctx, record);
        }
        if let Some((record, position)) = fim_node_request {
            self.begin_fim_node(&ctx, Some(record), position);
        }
        false
    }

    // ----- bottom bar ---------------------------------------------------------------------------

    fn bottom_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let touch_allowed = widgets::touch_activation_allowed(&ctx);
        let compact_studio =
            self.studio_enabled() && compact_inspector_layout(ctx.content_rect().width());
        let mut cmd = None;
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let has_destination = d.path.is_some() || self.cloud_program.has_source(&d.key);
        let status_id = egui::Id::unique(("thinoda_label_status", self.current_viewport));
        let editing_label = d.view.editing_board_object().is_some();
        let pointer_active = ctx.input(|input| {
            input.pointer.any_down() || input.pointer.any_released() || input.any_touches()
        });
        let was_visible = ctx.data(|data| {
            data.get_temp::<(String, bool)>(status_id)
                .is_some_and(|(key, visible)| key == d.key && visible)
        });
        // Do not move controls during a press that starts or finishes editing.
        let defer_status = editing_label && !was_visible && pointer_active;
        let hold_status = !editing_label && was_visible && pointer_active;
        let show_label_status = (editing_label && !defer_status) || hold_status;
        ctx.data_mut(|data| data.insert_temp(status_id, (d.key.clone(), show_label_status)));
        if (defer_status || hold_status) && ctx.input(|input| input.pointer.any_released()) {
            ctx.request_repaint();
        }
        ui.horizontal_centered(|ui| {
            let add_width = ui.spacing().interact_size.x;
            let height = ui.spacing().interact_size.y;
            let show_badge = ui.available_width() >= crate::brand::GITHUB_BADGE_MIN_BAR_WIDTH;
            let badge_width = if show_badge { height } else { 0.0 };
            let label_width = if show_label_status {
                (ui.available_width() * 0.65).min(550.0)
            } else {
                0.0
            };
            let gaps =
                1.0 + if self.settings.show_status_bar {
                    1.0
                } else {
                    0.0
                } + if show_badge { 1.0 } else { 0.0 }
                    + if show_label_status { 1.0 } else { 0.0 };
            let width = (ui.available_width()
                - add_width
                - badge_width
                - label_width
                - gaps * ui.spacing().item_spacing.x)
                .max(0.0);
            let tabs_width = if self.settings.show_status_bar {
                // Keep a whole truncated tab visible between the arrows and status controls.
                let min_tabs_width = 2.0 * (height + ui.spacing().item_spacing.x)
                    + ui.spacing().interact_size.x
                    + 2.0 * Tokens::SPACE_XS
                    + ui.spacing().item_spacing.x;
                (width * 0.4).max(min_tabs_width.min(width))
            } else {
                width
            };
            let arrows = !compact_studio || d.doc.workbook().sheets.len() > 1;
            sheet_scroll_row(ui, tabs_width, arrows, |ui, names_width| {
                // Sheet tabs.
                let n = d.doc.workbook().sheets.len();
                let active_index = d.doc.active_index();
                let active = egui::Id::unique((
                    &d.key,
                    active_index,
                    names_width.to_bits(),
                    d.doc
                        .workbook()
                        .sheets
                        .iter()
                        .map(|sheet| &sheet.title)
                        .collect::<Vec<_>>(),
                ));
                let active_key = ui.scope_id().with("active_sheet");
                let changed = ui.data_mut(|data| {
                    let previous = data.get_temp::<egui::Id>(active_key);
                    data.insert_temp(active_key, active);
                    previous != Some(active)
                });
                let max_width =
                    (names_width - 2.0 * Tokens::SPACE_XS - ui.spacing().item_spacing.x)
                        .clamp(0.0, 180.0);
                for i in 0..n {
                    let title = d.doc.workbook().sheets[i].title.clone();
                    let text = egui::WidgetText::from(title.clone()).into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::TextStyle::Button,
                    );
                    let tab_width =
                        (text.size().x + 2.0 * ui.spacing().button_padding.x).min(max_width);
                    let r = ui
                        .add_sized(
                            vec2(tab_width, height),
                            egui::Button::selectable(i == d.doc.active_index(), &title).truncate(),
                        )
                        .on_hover_text(&title);
                    if r.gained_focus() || (changed && i == active_index) {
                        r.scroll_to_me(None);
                    }
                    if touch_allowed && (r.clicked() || r.double_clicked()) {
                        match d.switch_sheet(i) {
                            Ok(_) if r.double_clicked() => cmd = Some(Cmd::RenameSheet),
                            Ok(_) => {}
                            Err(error) => {
                                self.toasts
                                    .error(format!("{}: {error}", t("Not possible here")));
                            }
                        }
                    }
                    let mut popup = egui::Popup::context_menu(&r);
                    if !touch_allowed {
                        popup = popup.open_memory(None);
                    }
                    popup.show(|ui| {
                        if touch_allowed && let Err(error) = d.switch_sheet(i) {
                            self.toasts
                                .error(format!("{}: {error}", t("Not possible here")));
                            ui.close();
                            return;
                        }
                        scroll_menu(ui, |ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            // Create, edit, clipboard, order, export, then the destructive row.
                            for group in [
                                &[("New Sheet", Cmd::NewSheet)][..],
                                &[
                                    ("Rename Sheet", Cmd::RenameSheet),
                                    ("Duplicate Sheet", Cmd::DuplicateSheet),
                                ],
                                &[
                                    ("Copy Sheet", Cmd::CopySheet),
                                    ("Paste Sheet", Cmd::PasteSheet),
                                ],
                            ] {
                                for (label, command) in group {
                                    if ui.button(t(label)).clicked() && touch_allowed {
                                        cmd = Some(command.clone());
                                    }
                                }
                                ui.separator();
                            }
                            if ui
                                .add_enabled(i > 0, egui::Button::new(t("Move Left")))
                                .clicked()
                                && touch_allowed
                            {
                                match d
                                    .commit_canvas_drafts()
                                    .and_then(|()| d.flush_inspector_edit(ui.ctx()))
                                    .and_then(|()| {
                                        d.doc
                                            .move_sheet(i, i - 1)
                                            .map_err(|error| error.to_string())
                                    }) {
                                    Ok(()) => {
                                        d.view.reset();
                                        ui.close();
                                    }
                                    Err(error) => {
                                        self.toasts
                                            .error(format!("{}: {error}", t("Not possible here")));
                                    }
                                }
                            }
                            if ui
                                .add_enabled(i + 1 < n, egui::Button::new(t("Move Right")))
                                .clicked()
                                && touch_allowed
                            {
                                match d
                                    .commit_canvas_drafts()
                                    .and_then(|()| d.flush_inspector_edit(ui.ctx()))
                                    .and_then(|()| {
                                        d.doc
                                            .move_sheet(i, i + 1)
                                            .map_err(|error| error.to_string())
                                    }) {
                                    Ok(()) => {
                                        d.view.reset();
                                        ui.close();
                                    }
                                    Err(error) => {
                                        self.toasts
                                            .error(format!("{}: {error}", t("Not possible here")));
                                    }
                                }
                            }
                            ui.separator();
                            if ui.button(t("Save Sheet As…")).clicked() && touch_allowed {
                                cmd = Some(Cmd::SaveSheetAs);
                            }
                            ui.separator();
                            if ui
                                .add_enabled(n > 1, egui::Button::new(t("Delete Sheet")))
                                .clicked()
                                && touch_allowed
                            {
                                cmd = Some(Cmd::DeleteSheet);
                            }
                        });
                    });
                }
            });
            ui.allocate_ui_with_layout(
                vec2(add_width, height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if ui
                        .small_button(icons::ADD)
                        .on_hover_text(t("New Sheet"))
                        .accessible_name(t("New Sheet"))
                        .clicked()
                        && touch_allowed
                    {
                        cmd = Some(Cmd::NewSheet);
                    }
                },
            );
            if self.settings.show_status_bar {
                scroll_row(ui, "bottom_controls", width - tabs_width, |ui| {
                    let (icon, current, next) = match self.mode {
                        CenterMode::Map => (icons::MAP, "Map", "Outliner"),
                        CenterMode::Outliner => (icons::OUTLINER, "Outliner", "Map"),
                    };
                    let label = format!("{icon} {}", t(current));
                    let text = egui::WidgetText::from(label.clone()).into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::TextStyle::Button,
                    );
                    let view_width = (text.size().x + 2.0 * ui.spacing().button_padding.x)
                        .min(width - tabs_width);
                    let view = ui
                        .add_sized(
                            vec2(view_width, height),
                            egui::Button::new(label).truncate(),
                        )
                        .accessible_name(format!("{}: {}", t("View"), t(current)))
                        .on_hover_text(format!(
                            "{} ({})",
                            t(next),
                            ctx.format_shortcut(&egui::KeyboardShortcut::new(
                                Modifiers::COMMAND.plus(Modifiers::SHIFT),
                                Key::O
                            ),)
                        ));
                    if view.gained_focus() {
                        view.scroll_to_me(None);
                    }
                    if view.clicked() && touch_allowed {
                        cmd = Some(Cmd::ToggleOutliner);
                    }
                    widgets::vdivider(ui);
                    if self.mode == CenterMode::Outliner {
                        for (icon, label, action) in [
                            (icons::EXPAND_ALL, "Expand All", Action::ExpandAll),
                            (icons::COLLAPSE_ALL, "Collapse All", Action::CollapseAll),
                        ] {
                            let button = ui
                                .small_button(icon)
                                .on_hover_text(t(label))
                                .accessible_name(t(label));
                            if button.gained_focus() {
                                button.scroll_to_me(None);
                            }
                            if button.clicked() && touch_allowed {
                                cmd = Some(Cmd::Canvas(action));
                            }
                        }
                    } else {
                        let minus = ui
                            .small_button(icons::ZOOM_OUT)
                            .on_hover_text(t("Zoom Out"))
                            .accessible_name(t("Zoom Out"));
                        if minus.gained_focus() {
                            minus.scroll_to_me(None);
                        }
                        if minus.clicked() && touch_allowed {
                            cmd = Some(Cmd::Canvas(Action::ZoomOut));
                        }
                        let current = d.view.zoom_percent();
                        let zoom = status_menu_button(ui, format!("{current}%"), |ui| {
                            let mut presets =
                                vec![500, 400, 300, 200, 150, 120, 100, 80, 50, 20, 10];
                            if !presets.contains(&current) {
                                presets.push(current);
                                presets.sort_unstable_by(|a, b| b.cmp(a));
                            }
                            for row in presets.chunks(3) {
                                ui.horizontal(|ui| {
                                    for &percent in row {
                                        if ui
                                            .add_sized(
                                                vec2(56.0, 30.0),
                                                egui::Button::selectable(
                                                    current == percent,
                                                    format!("{percent}%"),
                                                ),
                                            )
                                            .clicked()
                                            && touch_allowed
                                        {
                                            d.view.set_zoom(percent as f32 / 100.0);
                                            ui.close();
                                        }
                                    }
                                });
                            }
                            ui.separator();
                            if ui.button(t("Fit Map")).clicked() && touch_allowed {
                                cmd = Some(Cmd::Canvas(Action::Fit));
                                ui.close();
                            }
                        })
                        .response
                        .accessible_name(t("Zoom"));
                        if zoom.gained_focus() {
                            zoom.scroll_to_me(None);
                        }
                        let plus = ui
                            .small_button(icons::ZOOM_IN)
                            .on_hover_text(t("Zoom In"))
                            .accessible_name(t("Zoom In"));
                        if plus.gained_focus() {
                            plus.scroll_to_me(None);
                        }
                        if plus.clicked() && touch_allowed {
                            cmd = Some(Cmd::Canvas(Action::ZoomIn));
                        }
                        let fit = ui
                            .small_button(icons::FIT)
                            .on_hover_text(t("Fit Map"))
                            .accessible_name(t("Fit Map"));
                        if fit.gained_focus() {
                            fit.scroll_to_me(None);
                        }
                        if fit.clicked() && touch_allowed {
                            cmd = Some(Cmd::Canvas(Action::Fit));
                        }
                    }
                    widgets::vdivider(ui);
                    let sheet = d.doc.sheet();
                    widgets::caption(
                        ui,
                        format!(
                            "{}: {}",
                            t("Words"),
                            thinoda_core::search::word_count(sheet)
                        ),
                    );
                    let statistics = status_menu_button(
                    ui,
                    format!("{}: {}", t("Topics"), sheet.topic_count()),
                    |ui| {
                        ui.strong(t("Current sheet"));
                        for (label, value) in [
                            ("Topics", sheet.topic_count()),
                            ("Words", thinoda_core::search::word_count(sheet)),
                            (
                                "Characters",
                                sheet
                                    .content_topics()
                                    .map(|topic| topic.title.chars().count())
                                    .sum(),
                            ),
                        ] {
                            ui.label(format!("{}: {value}", t(label)));
                        }
                        ui.separator();
                        widgets::caption(
                            ui,
                            t("Topic titles only, including collapsed and floating topics."),
                        );
                        widgets::caption(
                            ui,
                            t("Words split at whitespace; characters count Unicode scalar values."),
                        );
                    },
                )
                .response
                .accessible_name(t("Statistics"));
                    if statistics.gained_focus() {
                        statistics.scroll_to_me(None);
                    }
                    widgets::vdivider(ui);
                    if let Some(c) = d.path.as_ref().and_then(|p| {
                        thinoda_platform::cloud::provider_for_path(&self.services.cloud, p)
                    }) {
                        widgets::caption(ui, format!("{} {}", icons::CLOUD, c.name));
                        #[cfg(not(target_arch = "wasm32"))]
                        if self.settings.cloud.show_cloud_badges
                            && let Some(path) = &d.path
                        {
                            let state = match thinoda_platform::fs::online_only(path) {
                                Ok(true) => t("Online-only"),
                                Ok(false) => t("Local copy; sync status unavailable"),
                                Err(_) => t("Sync status unavailable"),
                            };
                            widgets::caption(ui, state);
                        }
                    }
                    widgets::caption(
                        ui,
                        if d.is_dirty() {
                            t("Unsaved changes")
                        } else if !has_destination {
                            t("Not saved yet")
                        } else {
                            t("Saved")
                        },
                    );
                });
            }
            if show_label_status {
                board_label_edit_status(ui, &d.view, label_width);
            }
            if show_badge {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    crate::brand::github_badge(ui, badge_width);
                });
            }
        });
        if let Some(c) = cmd {
            self.exec(&ctx, c);
        }
    }

    // ----- format panel -------------------------------------------------------------------------

    fn sidebar(&mut self, ui: &mut Ui) {
        let compact = compact_inspector_layout(ui.ctx().content_rect().width());
        if compact || self.studio_enabled() {
            let title = match self.sidebar_family {
                SidebarFamily::Symbols => t("Symbols"),
                SidebarFamily::Format if !compact => t("Format"),
                SidebarFamily::Format => match self.format_tab {
                    FormatTab::Style => t("Style"),
                    FormatTab::Data => t("Data"),
                    FormatTab::Map => t("Map"),
                    FormatTab::Stencils => t("Stencils"),
                    FormatTab::Fim => "FIM",
                },
            };
            if widgets::panel_header(ui, title, t("Close panel")) {
                self.set_inspector_visible(ui.ctx(), false);
                self.save_settings();
            }
            ui.add_space(4.0);
        }
        match self.sidebar_family {
            SidebarFamily::Format => self.format_panel(ui),
            SidebarFamily::Symbols => {
                if !compact && !self.studio_enabled() {
                    ui.heading(t("Symbols"));
                    ui.add_space(8.0);
                }
                egui::ScrollArea::vertical()
                    .id_salt("symbols_scroll")
                    .show(ui, |ui| {
                        self.symbols_panel(ui);
                        reveal_changed_focus(ui);
                    });
            }
        }
    }

    fn symbols_panel(&mut self, ui: &mut Ui) {
        let selection = self
            .doc()
            .map(|d| d.view.selection.clone())
            .unwrap_or_default();
        if selection.is_empty() {
            widgets::caption(ui, t("Select a topic to add symbols."));
        } else {
            widgets::caption(ui, t("Click a symbol to add or remove it. One per group."));
        }
        let mut command = None;
        self.symbol_insertion_color(ui);
        for group in markers::GROUPS {
            widgets::section(ui, t(group.name), true, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for marker in group.markers {
                        let selected = !selection.is_empty()
                            && self.doc().is_some_and(|d| {
                                selection.iter().all(|id| {
                                    d.doc.sheet().topic(*id).is_some_and(|topic| {
                                        topic.markers.iter().any(|m| m == marker.id)
                                    })
                                })
                            });
                        if self.symbol_button(ui, marker, selected) {
                            command = Some(Cmd::Canvas(Action::ToggleMarkerColor(
                                marker.id.into(),
                                self.symbol_color,
                            )));
                        }
                    }
                });
            });
        }
        self.placed_symbols(ui, &mut command);
        if let Some(command) = command {
            let ctx = ui.ctx().clone();
            self.exec(&ctx, command);
        }
    }

    fn format_panel(&mut self, ui: &mut Ui) {
        let has_fim = self.doc().is_some_and(|doc| doc.doc.sheet().fim.is_some());
        if !has_fim && self.format_tab == FormatTab::Fim {
            self.format_tab = FormatTab::Style;
            self.save_settings();
        }
        let mut tab = self.format_tab;
        let tabs = [
            (FormatTab::Style, t("Style")),
            (FormatTab::Data, t("Data")),
            (FormatTab::Map, t("Map")),
            (FormatTab::Stencils, t("Stencils")),
            (FormatTab::Fim, "FIM"),
        ];
        if !compact_inspector_layout(ui.ctx().content_rect().width()) {
            widgets::segmented(ui, &mut tab, &tabs[..4 + usize::from(has_fim)]);
        } else if self.studio_enabled() {
            ui.horizontal_wrapped(|ui| {
                for &(value, label) in &tabs[..4 + usize::from(has_fim)] {
                    if ui
                        .add(
                            egui::Button::selectable(tab == value, label)
                                .min_size(vec2(44.0, 40.0)),
                        )
                        .clicked()
                        && widgets::touch_activation_allowed(ui.ctx())
                    {
                        tab = value;
                    }
                }
            });
        }
        if self.format_tab != tab {
            let result = self
                .doc_mut()
                .map_or(Ok(()), |doc| doc.flush_inspector_edit(ui.ctx()));
            match result {
                Ok(()) => {
                    self.format_tab = tab;
                    self.save_settings();
                }
                Err(error) => {
                    self.toasts.error(error);
                    tab = self.format_tab;
                }
            }
        }
        if self.studio_enabled()
            && let Some(doc) = self.doc()
        {
            let sheet = doc.doc.sheet();
            let selection = doc.view.selection.len() + doc.view.board_selection.len();
            let scope = if matches!(tab, FormatTab::Map | FormatTab::Fim) {
                Some(format!("{}: {}", t("Sheet"), sheet.title))
            } else if tab == FormatTab::Stencils || doc.view.selected_object.is_some() {
                None
            } else if selection > 1 {
                Some(format!("{}: {selection}", t("Selected")))
            } else {
                doc.view
                    .primary()
                    .and_then(|id| sheet.topic(id))
                    .map(|topic| format!("{}: {}", t("Topic"), topic.title))
            };
            if let Some(scope) = scope {
                ui.add(
                    egui::Label::new(RichText::new(&scope).color(Palette::of_ui(ui).text_muted))
                        .truncate(),
                )
                .on_hover_text(scope);
            }
        }
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .auto_shrink([tab != FormatTab::Fim, true])
            .id_salt(match tab {
                FormatTab::Style => "style_scroll",
                FormatTab::Data => "data_scroll",
                FormatTab::Map => "map_scroll",
                FormatTab::Stencils => "stencils_scroll",
                FormatTab::Fim => "fim_scroll",
            })
            .show(ui, |ui| {
                ui.push_id(
                    match tab {
                        FormatTab::Style => "style_content",
                        FormatTab::Data => "data_content",
                        FormatTab::Map => "map_content",
                        FormatTab::Stencils => "stencils_content",
                        FormatTab::Fim => "fim_content",
                    },
                    |ui| match tab {
                        FormatTab::Style => self.style_tab(ui),
                        FormatTab::Data => self.data_tab(ui),
                        FormatTab::Map => self.map_tab(ui),
                        FormatTab::Stencils => self.stencils_tab(ui),
                        FormatTab::Fim => self.fim_tab(ui),
                    },
                );
                reveal_changed_focus(ui);
            });
    }

    pub(crate) fn image_properties(&mut self, ui: &mut Ui) {
        let Some(doc) = self.doc() else { return };
        let Some(id) = doc.view.primary() else { return };
        let Some(topic) = doc.doc.sheet().topic(id).cloned() else {
            return;
        };
        let enabled = self.command_available(&Cmd::LocalImage) && !self.palette.open;
        let owner = enabled.then(|| {
            egui::Id::unique((
                "image-size",
                &doc.key,
                doc.doc.active_index(),
                id,
                doc.doc.state_id(),
            ))
        });
        let has_image = topic.image.is_some();
        let mut pick = false;
        let mut remove = false;
        let mut reset = false;
        let mut width = None;
        let mut below = topic.image_below;
        widgets::section(ui, t("Local Image"), true, |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                pick = ui
                    .button(if has_image {
                        t("Replace image")
                    } else {
                        t("Insert image")
                    })
                    .clicked();
                if has_image {
                    if let Some(resource) = topic
                        .image
                        .as_deref()
                        .and_then(|r| self.doc()?.doc.sheet().resources.get(r).ok())
                    {
                        ui.label(&resource.name);
                    }
                    let mut value = topic
                        .image_size
                        .unwrap_or(thinoda_core::layout::IMAGE_SIZE)
                        .x;
                    widgets::property_field(ui, t("Image width"), |ui| {
                        let (response, commit) = touch_numeric_value(
                            ui,
                            &mut value,
                            "image-width",
                            owner,
                            |ui, value| {
                                ui.add(
                                    egui::DragValue::new(value)
                                        .range(0.01..=1024.0)
                                        .fixed_decimals(2)
                                        .speed(1.0),
                                )
                            },
                        );
                        if commit
                            && value
                                != topic
                                    .image_size
                                    .unwrap_or(thinoda_core::layout::IMAGE_SIZE)
                                    .x
                        {
                            width = Some(value);
                        }
                        response
                    });
                    ui.checkbox(&mut below, t("Image below topic"));
                    reset = ui.button(t("Reset Size")).clicked();
                    remove = ui.button(t("Remove image")).clicked();
                }
                widgets::caption(ui, t("PNG/JPEG only. Resizing keeps the aspect ratio."));
            });
        });
        let activate = widgets::touch_activation_allowed(ui.ctx()) && enabled;
        if activate && pick {
            self.begin_image(ui.ctx());
        }
        if activate && (remove || reset || width.is_some() || below != topic.image_below) {
            let result = (|| -> Result<(), String> {
                let doc = self.doc_mut().ok_or("image document is closed")?;
                doc.flush_inspector_edit(ui.ctx())?;
                let size = if reset || width.is_some() {
                    let resource = doc
                        .doc
                        .sheet()
                        .resources
                        .get(topic.image.as_deref().ok_or("image is missing")?)?;
                    let decoded = thinoda_core::images::decode(resource.bytes())?;
                    let mut size =
                        thinoda_core::images::default_size(decoded.width, decoded.height);
                    if let Some(width) = width {
                        let ratio = decoded.height as f32 / decoded.width as f32;
                        let width = width.min(1024.0 / ratio).clamp(f32::MIN_POSITIVE, 1024.0);
                        size = thinoda_core::Vec2::new(width, width * ratio);
                    }
                    Some(size)
                } else {
                    topic.image_size
                };
                doc.doc
                    .edit_sheet("Local Image", |sheet| {
                        if remove {
                            thinoda_core::images::set_image(sheet, id, None)
                                .map_err(thinoda_core::edit::EditError::Invalid)?;
                        } else if let Some(t) = sheet.topics.get_mut(&id) {
                            t.image_size = size;
                            t.image_below = below;
                        }
                        Ok(())
                    })
                    .map_err(|e| e.to_string())?;
                Ok(())
            })();
            if let Err(error) = result {
                self.toasts.error(error);
            }
        }
    }

    fn board_style_controls(&mut self, ui: &mut Ui) {
        let Some(doc) = self.doc() else { return };
        let sheet = doc.doc.sheet();
        let Some(targets) = StyleTargets::from_view(sheet, &doc.view) else {
            return;
        };
        if !targets.styleable_board && targets.topics.is_empty() {
            return;
        }
        let fill = targets.common_color(sheet, doc.view.dark, StyleColor::Fill);
        let border = targets.common_color(sheet, doc.view.dark, StyleColor::Border);
        let text = targets.common_color(sheet, doc.view.dark, StyleColor::Text);
        let fill_enabled = targets.supports_color(sheet, StyleColor::Fill);
        let border_enabled = targets.supports_color(sheet, StyleColor::Border);
        let text_enabled = targets.supports_color(sheet, StyleColor::Text);
        let single = targets.topics.len() + targets.shapes.len() == 1;
        if targets.locked {
            widgets::caption(ui, t("Locked"));
        }
        let mut change = None;
        widgets::section(ui, t("Shape"), true, |ui| {
            ui.add_enabled_ui(fill_enabled, |ui| {
                if let Some(color) = style_color_row(ui, "Fill", fill, single && fill.is_none()) {
                    change = Some((StyleColor::Fill, color));
                }
            });
            ui.add_enabled_ui(border_enabled, |ui| {
                if let Some(color) =
                    style_color_row(ui, "Border", border, single && border.is_none())
                {
                    change = Some((StyleColor::Border, color));
                }
            });
        });
        widgets::section(ui, t("Text"), true, |ui| {
            ui.add_enabled_ui(text_enabled, |ui| {
                if let Some(color) = style_color_row(ui, "Text Color", text, false) {
                    change = Some((StyleColor::Text, color));
                }
            });
        });
        if let Some((field, color)) = change {
            self.apply_style_color(field, color);
        }
    }

    fn style_tab(&mut self, ui: &mut Ui) {
        if self
            .doc()
            .is_some_and(|doc| !doc.view.board_selection.is_empty())
        {
            self.quick_styles(ui);
            self.board_style_controls(ui);
            self.board_object_properties(ui);
            return;
        }
        if let Some(thinoda_canvas::ObjectSelection::Zone(id)) =
            self.doc().and_then(|doc| doc.view.selected_object)
        {
            self.zone_properties(ui, id);
            return;
        }
        let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
        let numeric_enabled = !self.any_modal_open()
            && !self.dialogs.settings
            && !self.dialogs.about
            && !self.palette.open;
        if let Some(thinoda_canvas::ObjectSelection::Relationship(id)) =
            self.doc().and_then(|d| d.view.selected_object)
        {
            self.relationship_style(ui, id, touch_allowed);
            return;
        }
        self.board_card_properties(ui);
        self.quick_styles(ui);
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let targets = StyleTargets::from_view(d.doc.sheet(), &d.view);
        let sel = targets
            .as_ref()
            .filter(|targets| targets.board)
            .map_or_else(
                || d.view.selection.clone(),
                |targets| targets.topics.clone(),
            );
        if targets.as_ref().is_some_and(|targets| targets.locked) {
            widgets::caption(ui, t("Locked"));
        }
        let Some(&primary) = sel.last() else {
            if !targets.as_ref().is_some_and(|targets| targets.locked) {
                widgets::caption(ui, t("Select a topic to edit its style."));
            }
            return;
        };
        let sheet = d.doc.sheet();
        let Some(topic) = sheet.topic(primary).cloned() else {
            return;
        };
        let resolved = thinoda_core::theme::resolve_style(sheet, primary, d.view.dark);
        let numeric_owner = numeric_enabled.then(|| {
            egui::Id::unique("style_numeric_owner").with((
                &d.key,
                d.doc.active_index(),
                sheet.root,
                &sel,
                d.doc.state_id(),
            ))
        });
        let can_set_branch_side = sel.iter().all(|id| sheet.parent(*id) == Some(sheet.root))
            && matches!(
                sheet.structure,
                Structure::MapClockwise | Structure::MapAnticlockwise | Structure::MapUnbalanced
            );
        let can_number = sel.iter().all(|id| sheet.parent(*id).is_some());
        let numbering = sheet.sibling_numbering(primary);
        let mut numbering_change: Option<Option<Numbering>> = None;
        let mut change: Option<StyleChange> = None;
        let mut color_change = None;
        let mut reset_style = false;
        let has_cards = sel
            .iter()
            .any(|id| sheet.topic(*id).is_some_and(|topic| topic.card.is_some()));
        let fill = targets
            .as_ref()
            .filter(|targets| targets.board)
            .map_or(resolved.fill, |targets| {
                targets.common_color(sheet, d.view.dark, StyleColor::Fill)
            });
        let text_color = targets
            .as_ref()
            .filter(|targets| targets.board)
            .map_or(Some(resolved.text_color), |targets| {
                targets.common_color(sheet, d.view.dark, StyleColor::Text)
            });
        let border_color = targets
            .as_ref()
            .filter(|targets| targets.board)
            .map_or(resolved.border_color, |targets| {
                targets.common_color(sheet, d.view.dark, StyleColor::Border)
            });
        let border_enabled = targets
            .as_ref()
            .filter(|targets| targets.board)
            .is_none_or(|targets| targets.supports_color(sheet, StyleColor::Border));
        ui.label(RichText::new(&topic.title).strong());
        if sel.len() > 1 {
            widgets::caption(
                ui,
                t("Showing the primary topic; edits apply to all selected topics."),
            );
        }

        widgets::section(ui, t("Structure"), true, |ui| {
            if can_set_branch_side {
                let mut side = topic.branch_side;
                widgets::property_field(ui, t("Branch side"), |ui| {
                    egui::ComboBox::from_id_salt(("branch_side", primary))
                        .selected_text(t(match side {
                            None => "Auto",
                            Some(thinoda_core::BranchSide::Left) => "Left",
                            Some(thinoda_core::BranchSide::Right) => "Right",
                        }))
                        .show_ui(ui, |ui| {
                            for (value, label) in [
                                (None, "Auto"),
                                (Some(thinoda_core::BranchSide::Left), "Left"),
                                (Some(thinoda_core::BranchSide::Right), "Right"),
                            ] {
                                ui.selectable_value(&mut side, value, t(label));
                            }
                        })
                        .response
                });
                if touch_allowed && side != topic.branch_side {
                    let result = d.doc.edit_sheet("Branch side", |s| {
                        for id in &sel {
                            s.set_branch_side(*id, side)?;
                        }
                        Ok(())
                    });
                    if let Err(error) = result {
                        self.toasts
                            .warning(format!("{}: {error}", t("Not possible here")));
                    }
                }
            }
            let cur = topic.structure;
            let mut chosen = None;
            widgets::property_field(ui, t("Structure"), |ui| {
                egui::ComboBox::from_id_salt("topic_structure")
                    .selected_text(cur.map_or(t("Auto"), |s| t(structure_label(s))))
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(cur.is_none(), t("Auto")).clicked() {
                            chosen = Some(None);
                        }
                        for s in Structure::ALL {
                            if ui
                                .selectable_label(cur == Some(s), t(structure_label(s)))
                                .clicked()
                            {
                                chosen = Some(Some(s));
                            }
                        }
                    })
                    .response
            });
            if touch_allowed && let Some(s) = chosen {
                let _ = d
                    .doc
                    .edit_sheet("Structure", |sh| sh.set_structure(Some(primary), s));
            }
        });

        widgets::section(ui, t("Shape"), true, |ui| {
            let mut shape = resolved.shape;
            ui.add_enabled_ui(!has_cards, |ui| {
                widgets::property_field(ui, t("Shape"), |ui| {
                    egui::ComboBox::from_id_salt("topic_shape")
                        .selected_text(t(shape.label()))
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for s in TopicShape::ALL {
                                ui.selectable_value(&mut shape, s, t(s.label()));
                            }
                        })
                        .response
                });
            });
            if touch_allowed && shape != resolved.shape {
                change = Some(("Shape", Box::new(move |st| st.shape = Some(shape))));
            }
            if let Some(color) =
                style_color_row(ui, "Fill", fill, !has_cards && resolved.fill.is_none())
            {
                color_change = Some((StyleColor::Fill, color));
            }
            ui.add_enabled_ui(border_enabled, |ui| {
                if let Some(color) =
                    style_color_row(ui, "Border", border_color, border_color.is_none())
                {
                    color_change = Some((StyleColor::Border, color));
                }
            });
            ui.add_enabled_ui(!has_cards, |ui| {
                let mut bw = resolved.border_width;
                widgets::property_field(ui, t("Width"), |ui| {
                    let (r, commit) = touch_numeric_value(
                        ui,
                        &mut bw,
                        "border-width",
                        numeric_owner,
                        |ui, value| ui.add(egui::Slider::new(value, 0.0..=8.0).step_by(0.5)),
                    );
                    if commit && (r.changed() || bw != resolved.border_width) {
                        change = Some(("Border", Box::new(move |st| st.border_width = Some(bw))));
                    }
                    r
                });
            });
        });

        widgets::section(ui, t("Text"), true, |ui| {
            let mut family = topic.style.font_family.clone();
            widgets::property_field(ui, t("Font Family"), |ui| {
                font_selector(ui, &mut self.fonts, &mut family, t("Auto"))
            });
            if touch_allowed && family != topic.style.font_family {
                change = Some((
                    "Font Family",
                    Box::new(move |st| st.font_family = family.clone()),
                ));
            }
            let mut size = resolved.font_size;
            widgets::property_field(ui, t("Font Size"), |ui| {
                let (r, commit) =
                    touch_numeric_value(ui, &mut size, "font-size", numeric_owner, |ui, value| {
                        ui.add(egui::DragValue::new(value).range(6.0..=96.0).speed(0.5))
                    });
                if commit && (r.changed() || size != resolved.font_size) {
                    change = Some(("Font Size", Box::new(move |st| st.font_size = Some(size))));
                }
                r
            });
            let text_toggles = |ui: &mut Ui| {
                let toggles: [(&str, &str, bool, StyleToggle); 4] = [
                    (icons::BOLD, "Bold", resolved.bold, |s, v| s.bold = Some(v)),
                    (icons::ITALIC, "Italic", resolved.italic, |s, v| {
                        s.italic = Some(v)
                    }),
                    (icons::UNDERLINE, "Underline", resolved.underline, |s, v| {
                        s.underline = Some(v)
                    }),
                    (
                        icons::STRIKE,
                        "Strikethrough",
                        resolved.strikethrough,
                        |s, v| s.strikethrough = Some(v),
                    ),
                ];
                for (icon, label, on, set) in toggles {
                    if widgets::icon_button(ui, icon, t(label), on).clicked() && touch_allowed {
                        change = Some(("Text Style", Box::new(move |st| set(st, !on))));
                    }
                }
                widgets::vdivider(ui);
                for (a, icon, label) in [
                    (TextAlign::Left, icons::TEXT_ALIGN_LEFT, "Align Left"),
                    (TextAlign::Center, icons::TEXT_ALIGN_CENTER, "Align Center"),
                    (TextAlign::Right, icons::TEXT_ALIGN_RIGHT, "Align Right"),
                ] {
                    if widgets::icon_button(ui, icon, t(label), resolved.align == a).clicked()
                        && touch_allowed
                    {
                        change = Some(("Align", Box::new(move |st| st.align = Some(a))));
                    }
                }
            };
            // Only the fixed-width compact pane wraps; the desktop row keeps sizing the panel.
            if compact_inspector_layout(ui.ctx().content_rect().width()) {
                ui.horizontal_wrapped(text_toggles);
            } else {
                ui.horizontal(text_toggles);
            }
            if let Some(color) = style_color_row(ui, "Text Color", text_color, false) {
                color_change = Some((StyleColor::Text, color));
            }
        });

        widgets::section(ui, t("Numbering"), true, |ui| {
            if !can_number {
                widgets::caption(
                    ui,
                    t("Select a subtopic to number it together with its siblings."),
                );
                return;
            }
            let mut next = numbering;
            widgets::property_field(ui, t("Numbering"), |ui| {
                egui::ComboBox::from_id_salt(("topic_numbering", primary))
                    .selected_text(numbering.map_or(t("None"), |n| n.format.sample()))
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut next, None, t("None"));
                        for format in NumberFormat::ALL {
                            let value = Some(Numbering {
                                format,
                                ..numbering.unwrap_or_default()
                            });
                            ui.selectable_value(&mut next, value, format.sample());
                        }
                    })
                    .response
            });
            if let Some(current) = numbering {
                let mut tiered = current.tiered;
                if ui.checkbox(&mut tiered, t("Tiered numbers")).changed() {
                    next = Some(Numbering { tiered, ..current });
                }
                let mut start = current.start as f32;
                widgets::property_field(ui, t("Start at"), |ui| {
                    let (r, commit) = touch_numeric_value(
                        ui,
                        &mut start,
                        "numbering-start",
                        numeric_owner,
                        |ui, value| {
                            ui.add(
                                egui::DragValue::new(value)
                                    .range(1.0..=thinoda_core::numbering::MAX_START as f32)
                                    .speed(0.2)
                                    .fixed_decimals(0),
                            )
                        },
                    );
                    let start = start.round() as u32;
                    if commit && start != current.start {
                        next = Some(Numbering { start, ..current });
                    }
                    r
                });
            }
            widgets::caption(
                ui,
                t("Applies to the selected topic and its siblings; numbers update as topics move."),
            );
            if touch_allowed && next != numbering {
                numbering_change = Some(next);
            }
        });

        widgets::section(ui, t("Branch"), true, |ui| {
            let mut ls = resolved.line_shape;
            widgets::property_field(ui, t("Line"), |ui| {
                egui::ComboBox::from_id_salt("line_shape")
                    .selected_text(t(ls.label()))
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for s in LineShape::ALL {
                            ui.selectable_value(&mut ls, s, t(s.label()));
                        }
                    })
                    .response
            });
            if touch_allowed && ls != resolved.line_shape {
                change = Some(("Line", Box::new(move |st| st.line_shape = Some(ls))));
            }
            widgets::property_row(ui, t("Line Color"), |ui| {
                if let Some(c) =
                    widgets::color_swatches(ui, &SWATCHES, Some(from_color(resolved.line_color)))
                {
                    change = Some((
                        "Line Color",
                        Box::new(move |st| st.line_color = Some(to_color(c))),
                    ));
                }
            });
            let mut lw = resolved.line_width;
            widgets::property_field(ui, t("Line Width"), |ui| {
                let (r, commit) =
                    touch_numeric_value(ui, &mut lw, "line-width", numeric_owner, |ui, value| {
                        ui.add(egui::Slider::new(value, 0.5..=8.0).step_by(0.5))
                    });
                if commit && (r.changed() || lw != resolved.line_width) {
                    change = Some(("Line Width", Box::new(move |st| st.line_width = Some(lw))));
                }
                r
            });
        });

        if (!topic.style.is_default() || topic.card.is_some_and(|card| card.color.is_some()))
            && ui.button(t("Reset Style")).clicked()
            && touch_allowed
        {
            reset_style = true;
        }

        let mut marker_action = None;
        if !topic.markers.is_empty() {
            ui.label(t("Markers"));
            ui.horizontal_wrapped(|ui| {
                for (index, m) in topic.markers.iter().enumerate() {
                    if ui.button(format!("{} ✖", markers::glyph(m))).clicked() && touch_allowed {
                        marker_action = Some(Cmd::Canvas(Action::RemoveMarker(primary, index)));
                    }
                }
            });
        }
        if let Some((label, f)) = change {
            let _ = d
                .doc
                .edit_sheet(label, |s| s.update_style(&sel, |st| f(st)));
        }
        if let Some(numbering) = numbering_change {
            let result = d.doc.edit_sheet("Numbering", |s| {
                for id in &sel {
                    s.set_sibling_numbering(*id, numbering)?;
                }
                Ok(())
            });
            if let Err(error) = result {
                self.toasts
                    .warning(format!("{}: {error}", t("Not possible here")));
            }
        }
        if let Some((field, color)) = color_change {
            self.apply_style_color(field, color);
        }
        if reset_style {
            self.reset_selection_style();
        }
        if let Some(command) = marker_action {
            self.exec(ui.ctx(), command);
        }
        self.todo_properties(ui);
    }

    fn data_tab(&mut self, ui: &mut Ui) {
        self.sankey_properties(ui);
        let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
        if self
            .doc()
            .is_some_and(|doc| !doc.view.board_selection.is_empty())
        {
            self.board_smart_properties(ui);
            self.board_semantic_properties(ui);
            return;
        }
        if self.doc().is_some_and(|d| d.view.selected_object.is_some()) {
            widgets::caption(ui, t("Select a topic to edit its data."));
            return;
        }
        self.image_properties(ui);
        if self.doc().is_some_and(|doc| {
            doc.view
                .primary()
                .and_then(|id| doc.doc.sheet().topic(id))
                .is_some_and(|topic| topic.attachment.is_some())
        }) {
            data_divider(ui);
        }
        self.attachment_properties(ui);
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let sel = d.view.selection.clone();
        let Some(&primary) = sel.last() else {
            widgets::caption(ui, t("Select a topic to edit its data."));
            return;
        };
        let Some(topic) = d.doc.sheet().topic(primary).cloned() else {
            return;
        };
        let focus = self.focus_field.take();
        let mut edit_labels = false;
        data_section(ui, t("Hyperlink"), |ui, heading| {
            let current = topic.hyperlink.clone().unwrap_or_default();
            let salt = (
                "hyperlink",
                &d.key,
                d.doc.active_index(),
                d.doc.sheet().root,
                primary,
            );
            restore_inspector_buffer(d, ui, salt, primary, &crate::doc::InspectorField::Hyperlink);
            let (r, done) = buffered_text(ui, salt, &current, 0, "https://…");
            if let Err(error) = track_inspector_edit(
                d,
                ui,
                &r,
                crate::doc::InspectorField::Hyperlink,
                topic.hyperlink.clone().map(Into::into),
                done,
                false,
            ) {
                log::warn!("hyperlink draft: {error}");
                self.toasts.error(error);
            }
            let r = r.labelled_by(heading);
            if focus == Some(FocusField::Hyperlink) {
                if !r.has_focus() || ui.is_sizing_pass() || !ui.is_enabled() {
                    self.focus_field = focus;
                }
                if ui.is_enabled() && !ui.is_sizing_pass() {
                    r.request_focus();
                    r.scroll_to_me(Some(egui::Align::Center));
                }
            }
        });
        data_section(ui, t("Labels"), |ui, _| {
            ui.horizontal_wrapped(|ui| {
                for label in &topic.labels {
                    ui.label(label);
                }
            });
            edit_labels = ui
                .add_enabled(sel.len() == 1, egui::Button::new(t("Edit labels")))
                .clicked()
                && touch_allowed;
        });
        let current = topic.notes.as_deref().unwrap_or_default().to_owned();
        let markdown = topic.notes.as_ref().is_some_and(|note| note.is_markdown());
        let (r, mut done, mut format_notes) = data_section(ui, t("Notes"), |ui, heading| {
            let salt = (
                "notes",
                &d.key,
                d.doc.active_index(),
                d.doc.sheet().root,
                primary,
            );
            restore_inspector_buffer(d, ui, salt, primary, &crate::doc::InspectorField::Notes);
            let (r, mut done) = ui
                .add_enabled_ui(
                    !crate::notes::enlarged_active(ui.ctx())
                        && !crate::equations::enlarged_active(ui.ctx()),
                    |ui| buffered_text(ui, salt, &current, 5, ""),
                )
                .inner;
            let format_notes =
                crate::notes::tools(ui, &r, &current, &mut done, markdown, d.doc.state_id());
            let r = r.labelled_by(heading);
            if focus == Some(FocusField::Notes) {
                if !r.has_focus() || ui.is_sizing_pass() || !ui.is_enabled() {
                    self.focus_field = focus;
                }
                if ui.is_enabled() && !ui.is_sizing_pass() {
                    r.request_focus();
                    r.scroll_to_me(Some(egui::Align::Center));
                }
            }
            (r, done, format_notes)
        });
        if !crate::notes::enlarged_active(ui.ctx()) {
            format_notes |= data_section(ui, t("Equation"), |ui, _| {
                crate::notes::equation_tools(
                    ui,
                    &r,
                    &current,
                    &mut done,
                    markdown || format_notes,
                    d.doc.state_id(),
                )
            });
        }
        let note_v2 = topic
            .notes
            .as_ref()
            .is_some_and(thinoda_core::notes::NoteContent::is_markdown_v2);
        let mut note_math = None;
        if markdown && !crate::notes::enlarged_active(ui.ctx()) {
            ui.horizontal_wrapped(|ui| {
                let (text, hint) = if note_v2 {
                    (
                        crate::markup_text::NOTE_MATH_DISABLE,
                        crate::markup_text::NOTE_MATH_DISABLE_HINT,
                    )
                } else {
                    (
                        crate::markup_text::NOTE_MATH_ENABLE,
                        crate::markup_text::NOTE_MATH_ENABLE_HINT,
                    )
                };
                if ui
                    .add_enabled(sel.len() == 1, egui::Button::new(t(text)))
                    .on_hover_text(t(hint))
                    .clicked()
                    && touch_allowed
                {
                    note_math = Some(!note_v2);
                }
            });
        }
        if let Err(error) = track_inspector_edit(
            d,
            ui,
            &r,
            crate::doc::InspectorField::Notes,
            topic.notes.clone(),
            done,
            format_notes,
        ) {
            log::warn!("notes draft: {error}");
            self.toasts.error(error);
        }
        if let Some(enabled) = note_math {
            self.set_primary_note_math(enabled);
        }

        if edit_labels {
            self.exec(ui.ctx(), Cmd::Labels);
        }
        data_divider(ui);
        self.task_properties(ui);
    }

    fn todo_properties(&mut self, ui: &mut Ui) {
        let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
        ui.separator();
        let todo = self.doc().and_then(|doc| {
            if doc.view.selection.len() != 1 {
                return None;
            }
            let id = doc.view.primary()?;
            doc.doc.sheet().topic(id)?.todo?;
            Some((id, *doc.doc.sheet().todo_progress().get(&id)?))
        });
        if let Some((id, progress)) = todo {
            ui.strong(t("To-Do"));
            ui.label(format!(
                "{}: {}/{}",
                t("Progress"),
                progress.completed,
                progress.total
            ));
            widgets::caption(
                ui,
                t("Counts deepest To-Dos only; scheduled Tasks stay unchanged."),
            );
            let mut change = None;
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !progress.complete(),
                        egui::Button::new(t("Complete subtree To-Dos")),
                    )
                    .clicked()
                    && touch_allowed
                {
                    change = Some(true);
                }
                if ui
                    .add_enabled(
                        progress.completed > 0,
                        egui::Button::new(t("Reopen subtree To-Dos")),
                    )
                    .clicked()
                    && touch_allowed
                {
                    change = Some(false);
                }
            });
            if let Some(done) = change {
                self.set_subtree_todos(ui.ctx(), id, done);
            }
        }
    }

    fn set_subtree_todos(&mut self, ctx: &Context, id: TopicId, done: bool) {
        let Some(doc) = self.doc_mut() else { return };
        let result = doc
            .flush_inspector_edit(ctx)
            .and_then(|()| doc.commit_canvas_drafts())
            .and_then(|()| {
                doc.doc
                    .edit_sheet("To-Do", |sheet| sheet.set_todo_subtree(id, done))
                    .map_err(|error| error.to_string())
            });
        if let Err(error) = result {
            log::warn!("To-Do subtree edit: {error}");
            self.toasts.error(error);
        }
    }

    fn task_properties(&mut self, ui: &mut Ui) {
        let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
        if let Some(doc) = self.doc()
            && let Some(topic) = doc.view.primary()
            && let Some(task) = doc.doc.sheet().scheduling.tasks.get(&topic)
        {
            ui.strong(t("Task Planning"));
            ui.label(format!("{}: {}%", t("Progress"), task.progress_percent));
            match doc.doc.sheet().compute_schedule() {
                Ok(schedule) => {
                    if let Some(computed) = schedule.get(&topic) {
                        for (label, date) in [
                            ("Start date", computed.start_date),
                            ("Due date", computed.finish_date),
                        ] {
                            if let Some(date) = date {
                                ui.label(format!("{}: {date}", t(label)));
                            }
                        }
                    }
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                }
            }
        }
        if ui.button(t("Task Planning")).clicked() && touch_allowed {
            self.exec(ui.ctx(), Cmd::TaskPlanning);
        }
    }

    fn relationship_style(
        &mut self,
        ui: &mut Ui,
        id: thinoda_core::RelationshipId,
        touch_allowed: bool,
    ) {
        let Some(d) = self.doc_mut() else { return };
        let Some(rel) = d
            .doc
            .sheet()
            .relationships
            .iter()
            .find(|r| r.id == id)
            .cloned()
        else {
            return;
        };
        ui.heading(t("Relationship"));
        ui.label(t(
            "Drag the round endpoints to reconnect. Drag square controls to reshape.",
        ));
        ui.label(t("Focused handles: arrows move controls by 1 map unit (Shift: 10); endpoint arrows cycle visible topics."));
        let salt = (d.key.clone(), d.doc.active_index(), id);
        let label = ui.label(t("Relationship title"));
        let (response, title) = buffered_text(ui, (&salt, "title"), &rel.title, 0, "");
        response.labelled_by(label.id);
        let mut use_markup = rel.title_syntax.is_some();
        let markup =
            (ui.checkbox(&mut use_markup, t("Markdown")).changed() && touch_allowed).then(|| {
                use_markup.then(|| {
                    thinoda_core::markup::MarkupSyntax::gfm(
                        thinoda_core::markup::MarkupProfile::Inline,
                    )
                })
            });
        let mut from = rel.from;
        let mut to = rel.to;
        for (name, value, other) in [
            ("From topic", &mut from, rel.to),
            ("To topic", &mut to, rel.from),
        ] {
            widgets::property_field(ui, t(name), |ui| {
                egui::ComboBox::from_id_salt((&salt, name))
                    .selected_text(
                        d.doc
                            .sheet()
                            .topic(*value)
                            .map(|topic| topic.title.as_str())
                            .unwrap_or(""),
                    )
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for topic in d
                            .doc
                            .sheet()
                            .topics
                            .values()
                            .filter(|topic| topic.id != other)
                        {
                            ui.selectable_value(
                                value,
                                topic.id,
                                format!("{} ({})", topic.title, topic.id),
                            );
                        }
                    })
                    .response
            });
        }
        let mut color = None;
        widgets::property_row(ui, t("Line Color"), |ui| {
            color = widgets::color_swatches(ui, &SWATCHES, rel.color.map(from_color))
                .map(|color| Some(to_color(color)));
        });
        if rel.color.is_some() && ui.button(t("Automatic line color")).clicked() && touch_allowed {
            color = Some(None);
        }
        let layout = d.view.layout_for(&d.doc);
        let points = rel.control_points.or_else(|| {
            let curve = layout.relationships.iter().find(|r| r.id == id)?;
            Some([
                curve.c1 - layout.topics[&rel.from].rect.center(),
                curve.c2 - layout.topics[&rel.to].rect.center(),
            ])
        });
        ui.label(t(
            "Curve coordinates are offsets from each endpoint topic center.",
        ));
        let mut changed_points = None;
        let mut parse_error = None;
        if let Some(mut points) = points {
            let mut edited = false;
            for (index, name) in [
                "First control X",
                "First control Y",
                "Second control X",
                "Second control Y",
            ]
            .into_iter()
            .enumerate()
            {
                let point = &mut points[index / 2];
                let value = if index % 2 == 0 {
                    &mut point.x
                } else {
                    &mut point.y
                };
                widgets::property_field(ui, t(name), |ui| {
                    let (response, done) =
                        buffered_text(ui, (&salt, index), &value.to_string(), 0, "");
                    if let Some(done) = done {
                        match done.trim().parse::<f32>() {
                            Ok(next) => {
                                *value = next;
                                edited = true;
                            }
                            Err(e) => parse_error = Some(e.to_string()),
                        }
                    }
                    response
                });
            }
            if edited {
                changed_points = Some(points);
            }
        } else {
            widgets::caption(
                ui,
                t("Expand both endpoints to edit automatic curve controls."),
            );
        }
        let reset = ui
            .add_enabled(
                rel.control_points.is_some(),
                egui::Button::new(t("Reset curve")),
            )
            .clicked()
            && touch_allowed;
        let reconnect = touch_allowed && (from != rel.from || to != rel.to);
        let changed = title.is_some()
            || markup.is_some()
            || color.is_some()
            || reset
            || changed_points.is_some()
            || reconnect;
        let result = if changed {
            d.doc.edit_sheet("Edit Relationship", |s| {
                if let Some(title) = title {
                    s.set_relationship_title(id, &title)?;
                }
                if let Some(markup) = markup {
                    s.set_relationship_title_syntax(id, markup)?;
                }
                if reconnect {
                    s.reconnect_relationship(id, from, to)?;
                }
                if let Some(color) = color {
                    s.set_relationship_color(id, color)?;
                }
                if reset {
                    s.set_relationship_control_points(id, None)?;
                } else if let Some(points) = changed_points {
                    s.set_relationship_control_points(id, Some(points))?;
                }
                Ok(())
            })
        } else {
            Ok(())
        };
        if let Err(e) = result {
            self.toasts
                .warning(format!("{}: {e}", t("Not possible here")));
        }
        if let Some(e) = parse_error {
            self.toasts
                .warning(format!("{}: {e}", t("Invalid curve coordinate")));
        }
    }

    fn map_tab(&mut self, ui: &mut Ui) {
        let touch_allowed = widgets::touch_activation_allowed(ui.ctx());
        widgets::caption(ui, t("Map settings apply to the entire sheet."));
        self.custom_theme_gallery(ui);
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let sheet = d.doc.sheet();
        let mut ts = sheet.theme.clone();
        let structure = sheet.structure;
        let before = ts.clone();
        widgets::section(ui, t("Structure"), true, |ui| {
            let (_, chosen) = crate::structure_picker::show(ui, structure);
            if touch_allowed && let Some(s) = chosen.filter(|&s| s != structure) {
                d.view.commit_edit(&mut d.doc);
                match d
                    .doc
                    .edit_sheet("Structure", |sh| sh.set_structure(None, Some(s)))
                {
                    Ok(()) => d.view.request_fit(),
                    Err(error) => {
                        self.toasts.error(error.to_string());
                    }
                }
            }
        });

        widgets::section(ui, t("Theme"), true, |ui| {
            widgets::property_field(ui, t("Global Font"), |ui| {
                font_selector(ui, &mut self.fonts, &mut ts.font_family, t("Default"))
            });
            let width = ui.available_width();
            let columns = ((width + 8.0) / 126.0).floor().max(1.0) as usize;
            let card_width =
                ((width - 8.0 * (columns - 1) as f32) / columns as f32).clamp(1.0, 118.0);
            egui::Grid::new("sheet_themes")
                .num_columns(columns)
                .spacing(vec2(8.0, 8.0))
                .show(ui, |ui| {
                    for (index, id) in Theme::IDS.into_iter().enumerate() {
                        let th = Theme::builtin(id);
                        let selected = ts.custom_theme.is_none() && ts.theme_id == id;
                        let (_, activated) = widgets::preview_card(
                            ui,
                            t(th.name),
                            selected,
                            card_width,
                            38.0,
                            |ui, rect| {
                                let painter = ui.painter();
                                painter.rect_filled(
                                    rect,
                                    CornerRadius::same(4),
                                    from_color(th.light_bg),
                                );
                                let c = rect.center();
                                painter.rect_filled(
                                    egui::Rect::from_center_size(c, vec2(30.0, 14.0)),
                                    CornerRadius::same(3),
                                    from_color(th.central_fill),
                                );
                                for (k, col) in th.palette.iter().take(4).enumerate() {
                                    let x = if k % 2 == 0 {
                                        rect.left() + 14.0
                                    } else {
                                        rect.right() - 14.0
                                    };
                                    let y = if k < 2 {
                                        rect.top() + 9.0
                                    } else {
                                        rect.bottom() - 9.0
                                    };
                                    painter.rect_filled(
                                        egui::Rect::from_center_size(
                                            egui::pos2(x, y),
                                            vec2(18.0, 7.0),
                                        ),
                                        CornerRadius::same(2),
                                        from_color(*col),
                                    );
                                }
                            },
                        );
                        if activated {
                            ts.theme_id = id.to_string();
                            ts.custom_theme = None;
                            ts.variant = 0;
                        }
                        if (index + 1) % columns == 0 {
                            ui.end_row();
                        }
                    }
                });
            let th = Theme::for_settings(&ts);
            widgets::property_field(ui, t("Color Variant"), |ui| {
                egui::ComboBox::from_id_salt("variant")
                    .selected_text(if ts.variant == 0 {
                        t("Multicolor").to_string()
                    } else {
                        format!("#{}", ts.variant)
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut ts.variant, 0, t("Multicolor"));
                        for v in 1..th.variant_count() {
                            ui.selectable_value(&mut ts.variant, v, format!("#{v}"));
                        }
                    })
                    .response
            });
            widgets::property_field(ui, t("Rainbow Branches"), |ui| {
                widgets::toggle(ui, &mut ts.rainbow, t("Rainbow Branches"))
            });
            widgets::property_field(ui, t("Tapered Lines"), |ui| {
                widgets::toggle(ui, &mut ts.tapered_lines, t("Tapered Lines"))
            });
            widgets::property_field(ui, t("Balanced Map"), |ui| {
                widgets::toggle(ui, &mut ts.balanced, t("Balanced Map"))
            });
        });

        widgets::section(ui, t("Branches"), true, |ui| {
            let mut automatic = ts.line_width.is_none();
            widgets::property_field(ui, t("Automatic branch width"), |ui| {
                widgets::toggle(ui, &mut automatic, t("Automatic branch width"))
            });
            if automatic {
                ts.line_width = None;
            } else {
                let width = ts.line_width.unwrap_or(1.5);
                ts.line_width = Some(width);
                widgets::property_field(ui, t("Branch Line Width"), |ui| {
                    let (response, done) = buffered_text(
                        ui,
                        (
                            &d.key,
                            d.doc.active_index(),
                            d.doc.state_id(),
                            "branch-width",
                        ),
                        &width.to_string(),
                        0,
                        "0.5-16",
                    );
                    if let Some(done) = done {
                        match done.trim().parse::<f32>() {
                            Ok(value) => ts.line_width = Some(value),
                            Err(error) => {
                                self.toasts
                                    .warning(format!("{}: {error}", t("Invalid branch width")));
                            }
                        }
                    }
                    response
                });
            }
        });

        widgets::section(ui, t("Advanced Layout"), true, |ui| {
            widgets::property_field(ui, t("Flexible Floating Topics"), |ui| {
                widgets::toggle(
                    ui,
                    &mut ts.flexible_floating_topics,
                    t("Flexible Floating Topics"),
                )
            });
            widgets::caption(
                ui,
                t(
                    "Place floating topics without attaching. Turn off to convert between attached and floating topics.",
                ),
            );
        });

        widgets::section(ui, t("Background"), true, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(ts.background.is_none(), t("Auto"))
                    .clicked()
                {
                    ts.background = None;
                }
            });
            let background = Theme::for_settings(&ts).background(&ts, d.view.dark);
            if let Some(c) = widgets::color_swatches(ui, &SWATCHES, Some(from_color(background))) {
                ts.background = Some(to_color(c));
            }
        });

        if touch_allowed && ts != before {
            let result = d.doc.edit_sheet(t("Theme"), |s| {
                ts.validate().map_err(thinoda_core::EditError::Invalid)?;
                s.theme = ts;
                Ok(())
            });
            if let Err(error) = result {
                self.toasts.error(error.to_string());
            }
        }
    }

    // ----- search bar ---------------------------------------------------------------------------

    fn search_bar(&mut self, ctx: &Context) {
        let touch_allowed = widgets::touch_activation_allowed(ctx);
        let captions = thinoda_ui::DialogLabels {
            close: t("Close search").into(),
            ..i18n::dialog_labels()
        };
        let response = Dialog::new(egui::Id::unique("thinoda_search"), t("Find and Replace…"))
            .icon(icons::SEARCH)
            .labels(&captions)
            .default_width(520.0)
            .default_height(420.0)
            .min_size(egui::vec2(280.0, 180.0))
            .fit_content_height(true)
            .show(ctx, |ui| {
                            let tool_width = 2.0 * (Tokens::ICON_BUTTON + ui.spacing().item_spacing.x);
                            let r = ui.horizontal(|ui| {
                                let r = ui.allocate_ui(vec2((ui.available_width() - tool_width).max(48.0), 34.0), |ui| {
                                    widgets::search_field(ui, &mut self.search.query, t("Search"))
                                }).inner;
                                for (icon, label, direction) in [
                                    (icons::ARROW_UP, "Previous result", -1),
                                    (icons::ARROW_DOWN, "Next result", 1),
                                ] {
                                    if widgets::icon_button(ui, icon, t(label), false).clicked() && touch_allowed {
                                        self.goto_hit(direction);
                                    }
                                }
                                r
                            }).inner;
                            if self.search.focus && ui.is_enabled() && !ui.is_sizing_pass() {
                                self.search.focus = !r.has_focus();
                                r.request_focus();
                            }
                            if r.lost_focus()
                                && ui.input(|i| i.key_pressed(Key::Enter))
                                && touch_allowed
                            {
                                let back = ui.input(|i| i.modifiers.shift);
                                self.goto_hit(if back { -1 } else { 1 });
                                r.request_focus();
                            }
                            let n = self.search.result_count();
                            if !self.search.query.is_empty() || self.search.facets.active() {
                                ui.strong(if n == 0 {
                                    t("No results").to_string()
                                } else {
                                    format!("{} / {} {}", self.search.current + 1, n, t("results"))
                                });
                            }
                            if self.search.all_sheets
                                && let Some(index) = self.search.current_sheet()
                                && let Some(sheet) = self
                                    .doc()
                                    .and_then(|d| d.doc.workbook().sheets.get(index))
                            {
                                let title = format!("{}: {}", t("Sheet"), sheet.title);
                                ui.add(egui::Label::new(&title).truncate())
                                    .on_hover_text(title);
                            }
                            let options = (
                                self.search.all_sheets,
                                self.search.opts.clone(),
                                self.search.dim,
                                self.search.show_replace,
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.checkbox(&mut self.search.all_sheets, t("All sheets"));
                                ui.checkbox(&mut self.search.opts.case_sensitive, t("Match case"));
                                ui.checkbox(&mut self.search.opts.whole_word, t("Whole word"));
                                ui.checkbox(&mut self.search.dim, t("Dim others"));
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.checkbox(
                                    &mut self.search.opts.include_notes,
                                    t("Include notes"),
                                );
                                ui.checkbox(
                                    &mut self.search.opts.include_labels,
                                    t("Include labels"),
                                );
                                ui.checkbox(&mut self.search.show_replace, t("Replace"));
                            });
                            if !touch_allowed {
                                (
                                    self.search.all_sheets,
                                    self.search.opts,
                                    self.search.dim,
                                    self.search.show_replace,
                                ) = options;
                            }
                            if self.search.opts.include_notes {
                                widgets::caption(
                                    ui,
                                    t("Notes search uses visible Markdown text; oversized notes search the original source."),
                                );
                            }
                            if self.search.show_replace {
                                widgets::section_heading(ui, t("Replace with"));
                                ui.add(
                                    TextEdit::singleline(&mut self.search.replace)
                                        .hint_text(t("Replace"))
                                        .desired_width(ui.available_width()),
                                )
                                .accessible_name(t("Replace with"));
                                widgets::caption(
                                    ui,
                                    t("Replaces topic titles and board labels, descriptions and property values; not notes, topic labels or tags."),
                                );
                                widgets::action_row(ui, |ui| {
                                    if ui
                                        .add_enabled(
                                            n > 0 && !self.search.facets.notes_only,
                                            widgets::primary(ui, t("Replace All")),
                                        )
                                        .clicked()
                                        && touch_allowed
                                    {
                                        self.replace_all();
                                    }
                                });
                            }
                            self.search_facets_ui(ui, touch_allowed);
                            reveal_changed_focus(ui);
            });
        if response.close_requested {
            self.search.open = false;
        }
        self.apply_search_filter();
    }

    // ----- dialogs ------------------------------------------------------------------------------

    fn dialogs_ui(&mut self, ctx: &Context) {
        if self.board_preflight_ui(ctx) {
            return;
        }
        if self.drawio_link_ui(ctx) {
            return;
        }
        self.cloud_change_dialogs(ctx);
        self.show_cloud_dialogs(ctx);
        if self.fim_dialogs(ctx) {
            return;
        }
        if self.dialogs.symbol_export.is_some()
            || self.dialogs.note_export.is_some()
            || self.dialogs.mindmanager_export
            || self.dialogs.powerpoint_export
            || self.dialogs.illustrated_export.is_some()
        {
            let valid = self.doc().is_some_and(|doc| {
                self.dialogs.export_owner.as_ref()
                    == Some(&(doc.key.clone(), doc.doc.active_index(), doc.doc.state_id()))
            });
            if !valid {
                self.dialogs.symbol_export = None;
                self.dialogs.note_export = None;
                self.dialogs.mindmanager_export = false;
                self.dialogs.powerpoint_export = false;
                self.dialogs.powerpoint_preview = Default::default();
                self.dialogs.illustrated_export = None;
                self.dialogs.mindmanager_symbol_color_loss = false;
                self.dialogs.export_owner = None;
                self.toasts.warning(t("Not possible here"));
                return;
            }
        }
        if let Some((format, allow_symbol_color_loss)) = self.dialogs.note_export {
            if let Some(choice) = confirm_dialog(
                ctx,
                "note_export",
                t("Export note source"),
                t(crate::notes::EXPORT_SOURCE_WARNING),
                &[
                    (t("Export"), DialogButton::Primary),
                    (t("Cancel"), DialogButton::Secondary),
                ],
                &i18n::dialog_labels(),
            ) {
                self.dialogs.note_export = None;
                self.dialogs.export_owner = None;
                if choice == 0 {
                    self.export_with_note_consent(format, allow_symbol_color_loss, true);
                }
            }
            return;
        }
        if let Some((_, format)) = self.dialogs.symbol_export {
            if let Some(choice) = confirm_dialog(
                ctx,
                "symbol_export",
                t("Symbol color"),
                t(crate::symbols::EXPORT_WARNING),
                &[
                    (t("Export"), DialogButton::Primary),
                    (t("Cancel"), DialogButton::Secondary),
                ],
                &i18n::dialog_labels(),
            ) {
                self.dialogs.symbol_export = None;
                self.dialogs.export_owner = None;
                if choice == 0 {
                    self.export(format, true);
                }
            }
            return;
        }
        if self.dialogs.mindmanager_save.is_some() {
            let message = format!(
                "{}\n\n{}",
                t(
                    "MindManager saves one sheet. Export the current sheet or save the complete workbook as .thinoda."
                ),
                t(
                    "Theme colors and appearance may differ. Use .thinoda to preserve all Thinoda data."
                )
            );
            if let Some(choice) = confirm_dialog(
                ctx,
                "mindmanager_save",
                t("Save As…"),
                &message,
                &[
                    (t("Save"), DialogButton::Primary),
                    (t("Cancel"), DialogButton::Secondary),
                ],
                &i18n::dialog_labels(),
            ) {
                let (key, path, sheet_only) = self.dialogs.mindmanager_save.take().unwrap();
                let deliver = std::mem::take(&mut self.dialogs.mindmanager_save_deliver);
                let index = self.docs.iter().position(|doc| doc.key == key);
                let saved = if choice == 0 {
                    if let Some(index) = index {
                        self.active = index;
                        self.request_save_preflight(
                            &path,
                            self.settings.backup_on_save,
                            deliver,
                            sheet_only,
                            true,
                        )
                    } else {
                        self.toasts.warning(t("Not possible here"));
                        false
                    }
                } else {
                    if let Some(index) = index {
                        self.docs[index].ignore_conflict = false;
                    }
                    false
                };
                if self.resolve_save_all(ctx, &key, saved) {
                    return;
                }
                if !sheet_only {
                    self.resolve_save_close_tab(&key, saved);
                }
            }
            return;
        }
        if self.dialogs.mindmanager_export {
            if let Some(choice) = confirm_dialog(
                ctx,
                "mindmanager_export",
                t("Export MindManager copy"),
                t(
                    "Only the current sheet is exported. Colors, assets, relationships, advanced layout and unsupported data may be omitted. The source workbook is unchanged.",
                ),
                &[
                    (t("Export"), DialogButton::Primary),
                    (t("Cancel"), DialogButton::Secondary),
                ],
                &i18n::dialog_labels(),
            ) {
                self.dialogs.mindmanager_export = false;
                self.dialogs.export_owner = None;
                let allow_symbol_color_loss =
                    std::mem::take(&mut self.dialogs.mindmanager_symbol_color_loss);
                if choice == 0 {
                    self.export_confirmed(thinoda_io::Format::MindManager, allow_symbol_color_loss);
                }
            }
            return;
        }
        if let Some((format, allow_symbol_color_loss)) = self.dialogs.illustrated_export {
            let mut export = false;
            let mut cancel = false;
            let response = Dialog::new(egui::Id::unique("illustrated_export"), t("Export"))
                .icon(icons::EXPORT)
                .labels(&i18n::dialog_labels())
                .modal(true)
                .close_on_backdrop(true)
                .default_width(540.0)
                .fit_content_height(true)
                .show_with_footer(ctx, &[t("Export"), t("Cancel")], |ui| {
                    ui.heading(t(format.label()));
                    ui.checkbox(&mut self.dialogs.include_sheet_visuals, t("Include full-sheet visuals"));
                    ui.label(t("Include a full-sheet SVG illustration with a PNG fallback. The outline remains editable; diagram data is not embedded."));
                }, |ui, ()| {
                    let touch = widgets::touch_activation_allowed(ui.ctx());
                    export = widgets::primary_button(ui, t("Export")).clicked() && touch;
                    cancel = widgets::secondary_button(ui, t("Cancel")).clicked() && touch;
                });
            if response.close_requested || cancel || export {
                self.dialogs.illustrated_export = None;
                self.dialogs.export_owner = None;
            }
            if export && !cancel && !response.close_requested {
                self.export_confirmed(format, allow_symbol_color_loss);
            }
            return;
        }
        if self.dialogs.powerpoint_export {
            let owner = self.dialogs.export_owner.clone().expect("validated owner");
            let mut export = false;
            let mut cancel = false;
            let mut edit_slides = false;
            let mut can_export = false;
            let ratio = &mut self.dialogs.powerpoint_aspect_ratio;
            let preview = &mut self.dialogs.powerpoint_preview;
            let include_sheet_visuals = &mut self.dialogs.include_sheet_visuals;
            let response = Dialog::new(
                egui::Id::unique("powerpoint_export"),
                t("Export to PowerPoint"),
            )
            .icon(icons::EDIT_PRESENTATION)
            .labels(&i18n::dialog_labels())
            .modal(true)
            .close_on_backdrop(true)
            .default_width(620.0)
            .default_height(540.0)
            .fit_content_height(true)
            .show_with_footer(ctx, &[t("Export"), t("Cancel")], |ui| {
                let previous = (*ratio, *include_sheet_visuals);
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(
                        ratio,
                        thinoda_io::PresentationAspectRatio::Widescreen16x9,
                        t("Widescreen (16:9)"),
                    );
                    ui.radio_value(
                        ratio,
                        thinoda_io::PresentationAspectRatio::Standard4x3,
                        t("Standard (4:3)"),
                    );
                });
                ui.add_space(8.0);
                ui.checkbox(include_sheet_visuals, t("Include full-sheet visuals"));
                if !widgets::touch_activation_allowed(ui.ctx()) {
                    (*ratio, *include_sheet_visuals) = previous;
                }
                ui.label(RichText::new(t(
                    "Branch and zone slides use editable objects. Viewport slides and photos are images. The frame expands to fit the selected ratio.",
                )).color(Palette::of_ui(ui).text_muted));
                if *include_sheet_visuals {
                    ui.label(t("The full-sheet overview includes all visible objects before the saved slides. Clipped overviews use SVG with a PNG fallback."));
                }
                ui.add_space(8.0);
                let source = self
                    .docs
                    .iter()
                    .find(|doc| doc.key == owner.0)
                    .filter(|doc| {
                        doc.doc.active_index() == owner.1 && doc.doc.state_id() == owner.2
                    });
                if let Some(document) = source {
                    let sheet = document.doc.sheet();
                    if sheet.presentation.slides.is_empty() && !*include_sheet_visuals {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            t("No slides yet. Generate branch and Zone slides, or add the selected branch."),
                        );
                        edit_slides = ui.button(t("Edit Presentation")).clicked()
                            && widgets::touch_activation_allowed(ui.ctx());
                    } else {
                        can_export = true;
                        let width = ui.available_width().min(560.0);
                        preview.show(
                            ui,
                            sheet,
                            &owner,
                            *ratio,
                            *include_sheet_visuals,
                            vec2(width, (width * 9.0 / 16.0).clamp(140.0, 315.0)),
                        );
                    }
                } else {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        t("The document changed. Try again."),
                    );
                }
                can_export
            }, |ui, enabled| {
                let touch = widgets::touch_activation_allowed(ui.ctx());
                export = ui.add_enabled(enabled, widgets::primary(ui, t("Export"))).clicked() && touch;
                cancel = widgets::secondary_button(ui, t("Cancel")).clicked() && touch;
            });
            if response.close_requested || cancel || edit_slides || export {
                self.dialogs.powerpoint_export = false;
                self.dialogs.powerpoint_preview = Default::default();
                self.dialogs.export_owner = None;
                if !response.close_requested && !cancel {
                    if edit_slides {
                        self.exec(ctx, Cmd::EditPresentation);
                    } else if export {
                        self.export_confirmed(thinoda_io::Format::PowerPoint, false);
                    }
                }
            }
            return;
        }
        if let Some((path, document, warnings, owner)) = self.dialogs.imports.front() {
            if owner.is_some_and(|owner| owner != self.current_viewport) {
                return;
            }
            let (source, notice) = match path {
                Some(path) => (
                    path.display().to_string(),
                    t("This import may omit unsupported content. The source file is preserved."),
                ),
                None => (
                    t(crate::drawio_link::LINK_LABEL).into(),
                    t(crate::drawio_link::SOURCE_NOTICE),
                ),
            };
            let palette = Palette::of(ctx);
            let mut message = egui::text::LayoutJob::default();
            let text =
                |size, color| egui::TextFormat::simple(egui::FontId::proportional(size), color);
            let heading = text(15.0, palette.text);
            let body = text(13.0, palette.text_muted);
            message.append(&source, 0.0, heading.clone());
            message.append(&format!("\n{notice}"), 0.0, body.clone());
            message.append(
                &format!("\n\n{}:", t("Conversion warnings")),
                0.0,
                text(15.0, palette.warning),
            );
            for warning in warnings {
                message.append(
                    &format!("\n- {}", t(i18n::import_warning_label(*warning))),
                    0.0,
                    text(13.0, palette.text),
                );
            }
            let sheet = document.doc.sheet();
            let preview_text = |text: &str| -> String {
                text.chars()
                    .map(|character| {
                        if character.is_control() {
                            ' '
                        } else {
                            character
                        }
                    })
                    .take(120)
                    .collect()
            };
            if sheet.topic_count() > 0 {
                message.append(
                    &format!(
                        "\n\n{} ({}; {}):",
                        t("Converted outline preview"),
                        sheet.topic_count(),
                        t("showing the first 8 topics")
                    ),
                    0.0,
                    heading.clone(),
                );
                let mut preview: Vec<_> = if sheet.is_anchor(sheet.root) {
                    sheet
                        .content_top_level_ids()
                        .into_iter()
                        .rev()
                        .map(|id| (id, 0usize))
                        .collect()
                } else {
                    vec![(sheet.root, 0usize)]
                };
                for _ in 0..8 {
                    let Some((id, depth)) = preview.pop() else {
                        break;
                    };
                    let topic = &sheet.topics[&id];
                    message.append(
                        &format!(
                            "\n{}- {}",
                            "  ".repeat(depth.min(12)),
                            preview_text(&topic.title)
                        ),
                        0.0,
                        body.clone(),
                    );
                    preview.extend(topic.children.iter().rev().map(|child| (*child, depth + 1)));
                }
            }
            let labels: Vec<_> = sheet
                .canvas
                .objects
                .iter()
                .map(|object| object.label())
                .filter(|label| !label.trim().is_empty())
                .take(8)
                .collect();
            if !labels.is_empty() {
                message.append(
                    &format!("\n\n{}:", t("Converted drawing labels (up to 8)")),
                    0.0,
                    heading.clone(),
                );
                for label in labels {
                    message.append(&format!("\n- {}", preview_text(label)), 0.0, body.clone());
                }
            }
            let math = thinoda_io::drawio_math_labels(document.doc.workbook(), 8);
            if !math.is_empty() {
                message.append(
                    &format!("\n\n{}:", t("draw.io math labels (up to 8)")),
                    0.0,
                    heading,
                );
                for (page, label) in math {
                    message.append(
                        &format!("\n- {}: {}", preview_text(&page), preview_text(&label)),
                        0.0,
                        body.clone(),
                    );
                }
            }
            let actions = [t("Import converted copy"), t("Cancel")];
            let review = Dialog::new(
                egui::Id::unique("document_import_confirmation"),
                t("Import requires confirmation"),
            )
            .labels(&i18n::dialog_labels())
            .icon(icons::IMPORT)
            .modal(true)
            .close_on_backdrop(true)
            .default_width(576.0)
            .default_height(460.0)
            .show_with_footer(
                ctx,
                &actions,
                |ui| {
                    ui.add(egui::Label::new(message).wrap());
                },
                |ui, ()| {
                    (
                        widgets::primary_button(ui, actions[0]).clicked(),
                        widgets::secondary_button(ui, actions[1]).clicked(),
                    )
                },
            );
            let (accept, cancel) = review.inner.unwrap_or_default();
            if (review.close_requested || accept || cancel)
                && widgets::touch_activation_allowed(ctx)
            {
                self.resolve_import(accept && !review.close_requested && !cancel);
            }
            return;
        }
        // Crash recovery.
        if !self.dialogs.recovery.is_empty() {
            enum RecoveryAction {
                Restore(Option<usize>),
                AskDiscard,
                Keep,
                #[cfg(target_arch = "wasm32")]
                Download(thinoda_platform::recovery::OrphanDoc),
            }
            let touch_allowed = widgets::touch_activation_allowed(ctx);
            let mut action = None;
            let labels = i18n::dialog_labels();
            if self.dialogs.confirm_recovery_discard && !self.recovery_discovery_incomplete {
                if let Some(choice) = confirm_dialog(
                    ctx,
                    "confirm_recovery_discard",
                    t("Discard All"),
                    t("Permanently delete all recovery copies? This cannot be undone."),
                    &[
                        (t("Confirm deletion"), DialogButton::Danger),
                        (t("Cancel"), DialogButton::Secondary),
                    ],
                    &labels,
                ) {
                    self.dialogs.confirm_recovery_discard = false;
                    if choice == 0 {
                        self.discard_orphans();
                    }
                }
                return;
            }
            let alternatives = if self.recovery_discovery_incomplete {
                t("Keep recovery data")
            } else {
                t("Discard All")
            };
            let recovery = thinoda_ui::Dialog::new(
                egui::Id::unique("thinoda_recovery"),
                t("Recover Unsaved Work"),
            )
            .icon(icons::RESTORE)
            .labels(&labels)
            .modal(true)
            .close_on_backdrop(true)
            .default_width(540.0)
            .default_height(500.0)
            .min_size(egui::vec2(340.0, 220.0))
            .show_with_footer(ctx, &[t("Restore All"), alternatives], |ui| {
                ui.label(t(if self.recovery_discovery_incomplete {
                    "Some recovery data could not be checked. Keep existing storage and save your work."
                } else {
                    "Thinoda was not closed properly. The following documents can be restored:"
                }));
                #[cfg(target_arch = "wasm32")]
                if self.recovery_discovery_incomplete {
                    ui.label(t("Raw downloads contain a browser storage record (UTF-16LE code units, no BOM), not a .thinoda document. The original stays in browser storage."));
                }
                ui.add_space(8.0);
                for (i, s) in self.dialogs.recovery.iter().enumerate() {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(format!("{}: {}", t("Documents"), s.docs.len()));
                        if widgets::secondary_button(ui, t("Restore")).clicked() && touch_allowed {
                            action = Some(RecoveryAction::Restore(Some(i)));
                        }
                    });
                    for doc in &s.docs {
                        ui.add(egui::Label::new(RichText::new(&doc.meta.title).strong().size(15.0)).wrap());
                        if let Some(p) = &doc.meta.original_path {
                            let path = p.display().to_string();
                            ui.add(egui::Label::new(RichText::new(&path).color(Palette::of_ui(ui).text_muted)).wrap()).on_hover_text(path);
                        }
                        #[cfg(target_arch = "wasm32")]
                        if self.recovery_discovery_incomplete
                            && ui.button(t("Download raw record")).clicked()
                            && touch_allowed
                        {
                            action = Some(RecoveryAction::Download(doc.clone()));
                        }
                    }
                }
                reveal_changed_focus(ui);
                action
            }, |ui, mut action| {
                    if widgets::primary_button(ui, t("Restore All")).clicked() && touch_allowed {
                        action = Some(RecoveryAction::Restore(None));
                    }
                    if self.recovery_discovery_incomplete {
                        if widgets::secondary_button(ui, t("Keep recovery data")).clicked()
                            && touch_allowed
                        {
                            action = Some(RecoveryAction::Keep);
                        }
                    } else if widgets::danger_button(ui, t("Discard All")).clicked()
                        && touch_allowed
                    {
                        action = Some(RecoveryAction::AskDiscard);
                    }
                    action
            });
            match if recovery.close_requested {
                Some(RecoveryAction::Keep)
            } else {
                recovery.inner.flatten()
            } {
                Some(RecoveryAction::Restore(which)) => self.restore_orphans(which),
                Some(RecoveryAction::AskDiscard) => self.dialogs.confirm_recovery_discard = true,
                Some(RecoveryAction::Keep) => self.dialogs.recovery.clear(),
                #[cfg(target_arch = "wasm32")]
                Some(RecoveryAction::Download(doc)) => self.download_raw_recovery(&doc),
                None => {}
            }
            #[cfg(target_arch = "wasm32")]
            if self.dialogs.recovery.is_empty() {
                crate::app::set_browser_recovery_announcement("thinoda-recovery-download", None);
            }
        }

        // Save changes?
        if let Some(intent) = self.dialogs.close.clone() {
            let names = self
                .docs
                .iter()
                .filter(|doc| match &intent {
                    CloseIntent::Tab(key) => doc.key == *key,
                    CloseIntent::Window | CloseIntent::Quit => doc.is_dirty(),
                })
                .map(|doc| doc.title())
                .collect::<Vec<_>>()
                .join("\n");
            let buttons = [
                (t("Save"), DialogButton::Primary),
                (t("Don't Save"), DialogButton::Danger),
                (t("Cancel"), DialogButton::Secondary),
            ];
            if let Some(b) = confirm_dialog(
                ctx,
                "thinoda_close",
                t("Save changes?"),
                &format!(
                    "{names}\n\n{}",
                    t(
                        "Do you want to save the changes you made? Your changes will be lost if you don't save them."
                    )
                ),
                &buttons,
                &i18n::dialog_labels(),
            ) {
                self.dialogs.close = None;
                match (intent, b) {
                    (CloseIntent::Tab(key), 0) => {
                        if let Some(index) = self.docs.iter().position(|doc| doc.key == key) {
                            self.active = index;
                            self.dialogs.save_close_tab = Some(key.clone());
                            let saved = self.save_active(false);
                            self.resolve_save_close_tab(&key, saved);
                        } else {
                            self.toasts.warning(t("Not possible here"));
                        }
                    }
                    (CloseIntent::Tab(key), 1) => {
                        if let Some(index) = self.docs.iter().position(|doc| doc.key == key) {
                            self.close_tab_now(index);
                        } else {
                            self.toasts.warning(t("Not possible here"));
                        }
                    }
                    (intent @ (CloseIntent::Window | CloseIntent::Quit), 0) => {
                        self.begin_save_all(ctx, Some(intent));
                    }
                    (intent @ (CloseIntent::Window | CloseIntent::Quit), 1) => {
                        if let Some(index) =
                            self.docs.iter().position(|doc| doc.has_unresolved_ink())
                        {
                            self.focus_pending_ink(ctx, index);
                        } else {
                            for d in &mut self.docs {
                                d.doc.mark_saved();
                            }
                            self.approved_close = Some(intent);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    _ => {}
                }
            }
        }

        // External modification conflict.
        if !self.cloud_changes.comparing()
            && let Some(key) = self.dialogs.conflict.clone()
        {
            let target = self
                .dialogs
                .conflict_save_target
                .as_ref()
                .filter(|(owner, _)| owner == &key)
                .map(|(_, path)| path)
                .or_else(|| self.docs.iter().find(|doc| doc.key == key)?.path.as_ref());
            let mut notice =
                t("Another application changed this file. Save a copy to keep both versions.")
                    .to_owned();
            if let Some(target) = target {
                notice = format!("{}\n\n{notice}", target.display());
            }
            let buttons = [
                (t("Overwrite"), DialogButton::Danger),
                (t("Save As Copy"), DialogButton::Primary),
                (t("Compare"), DialogButton::Secondary),
                (t("Cancel"), DialogButton::Secondary),
            ];
            if let Some(b) = confirm_dialog(
                ctx,
                "thinoda_conflict",
                t("File changed on disk"),
                &notice,
                &buttons,
                &i18n::dialog_labels(),
            ) {
                self.dialogs.conflict = None;
                let conflict_target = self
                    .dialogs
                    .conflict_save_target
                    .take()
                    .filter(|(owner, _)| *owner == key);
                let saved = if let Some(index) = self.docs.iter().position(|doc| doc.key == key) {
                    self.active = index;
                    match b {
                        0 => {
                            self.docs[index].ignore_conflict = true;
                            if let Some((_, target)) = conflict_target {
                                self.save_active_to(&target, self.settings.backup_on_save)
                            } else {
                                self.save_active(false)
                            }
                        }
                        1 => self.save_active(true),
                        2 => {
                            if let Some(path) = conflict_target
                                .as_ref()
                                .map(|(_, path)| path.clone())
                                .or_else(|| self.docs[index].path.clone())
                            {
                                self.compare_file(&key, &path);
                                self.dialogs.conflict = Some(key.clone());
                                self.dialogs.conflict_save_target = conflict_target;
                            }
                            false
                        }
                        _ => false,
                    }
                } else {
                    self.toasts.warning(t("Not possible here"));
                    false
                };
                if !self.resolve_save_all(ctx, &key, saved) {
                    self.resolve_save_close_tab(&key, saved);
                }
            }
        }

        if let Some(request) = &self.dialogs.delete_sheet
            && request.viewport == ctx.viewport_id()
        {
            let Some(doc) = self.doc().filter(|doc| {
                doc.doc.instance_id() == request.document
                    && doc.doc.state_id() == request.revision
                    && doc.doc.active_index() == request.index
                    && !doc.has_unresolved_ink()
            }) else {
                self.dialogs.delete_sheet = None;
                self.toasts.warning(t("The document changed. Try again."));
                return;
            };
            if let Some(choice) = confirm_dialog(
                ctx,
                "delete_sheet",
                t("Delete Sheet"),
                &format!("{}: {}", t("Sheet"), doc.doc.sheet().title),
                &[
                    (t("Cancel"), DialogButton::Secondary),
                    (t("Confirm deletion"), DialogButton::Danger),
                ],
                &i18n::dialog_labels(),
            ) {
                self.dialogs.delete_sheet = None;
                if choice == 1 {
                    self.delete_active_sheet();
                }
            }
            return;
        }

        // Rename sheet.
        if let Some(mut draft) = self.dialogs.rename_sheet.take() {
            let valid = self.doc().is_some_and(|doc| {
                doc.key == draft.document_key
                    && doc.doc.state_id() == draft.revision
                    && doc.doc.active_index() == draft.index
            });
            if !valid {
                self.toasts.warning(t("Not possible here"));
                return;
            }
            let touch_allowed = widgets::touch_activation_allowed(ctx);
            let mut done = None;
            let edit_id = egui::Id::unique("thinoda_rename_input");
            let enter = ctx.memory(|memory| memory.has_focus(edit_id))
                && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
            let labels = i18n::dialog_labels();
            let response =
                thinoda_ui::Dialog::new(egui::Id::unique("thinoda_rename"), t("Rename Sheet"))
                    .icon(icons::SHEET)
                    .labels(&labels)
                    .modal(true)
                    .close_on_backdrop(
                        self.doc()
                            .is_some_and(|doc| doc.doc.sheet().title == draft.name),
                    )
                    .default_width(360.0)
                    .default_height(150.0)
                    .min_size(egui::vec2(320.0, 120.0))
                    .resizable(false)
                    .show_with_footer(
                        ctx,
                        &[t("OK"), t("Cancel")],
                        |ui| {
                            let r = ui
                                .add(
                                    TextEdit::singleline(&mut draft.name)
                                        .id(edit_id)
                                        .lock_focus(draft.ime_composing)
                                        .desired_width(f32::INFINITY),
                                )
                                .accessible_name(t("Rename Sheet"));
                            if !draft.focus_requested {
                                r.request_focus();
                                draft.focus_requested = true;
                            }
                            if !r.has_focus() && !r.lost_focus() {
                                draft.ime_composing = false;
                            }
                            !draft.name.trim().is_empty() && !draft.ime_composing
                        },
                        |ui, valid| {
                            if (ui
                                .add_enabled(valid, widgets::primary(ui, t("OK")))
                                .clicked()
                                || (enter && valid))
                                && touch_allowed
                            {
                                done = Some(true);
                            }
                            if widgets::secondary_button(ui, t("Cancel")).clicked() && touch_allowed
                            {
                                done = Some(false);
                            }
                        },
                    );
            if response.close_requested && touch_allowed {
                done = Some(false);
            }
            match done {
                Some(true) => {
                    if let Some(d) = self.docs.get_mut(self.active) {
                        let prev = d.doc.active_index();
                        d.doc.set_active(draft.index);
                        let n = draft.name;
                        let result = d.doc.edit_sheet("Rename Sheet", |s| {
                            s.title = n;
                            Ok(())
                        });
                        d.doc.set_active(prev);
                        if let Err(error) = result {
                            self.toasts.error(error.to_string());
                        }
                    }
                }
                Some(false) => {}
                None => self.dialogs.rename_sheet = Some(draft),
            }
        }

        if self.dialogs.settings {
            self.settings_window(ctx);
        } else {
            self.dialogs.settings_gesture = None;
        }
        if self.dialogs.about {
            let touch_allowed = widgets::touch_activation_allowed(ctx);
            let labels = crate::i18n::dialog_labels();
            let response = Dialog::new(egui::Id::unique("thinoda_about"), t("About Thinoda"))
                .icon(icons::INFO)
                .labels(&labels)
                .default_width(420.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        crate::brand::logo(
                            ui,
                            if ui.available_width() > 340.0 {
                                68.0
                            } else {
                                48.0
                            },
                        );
                        ui.vertical(|ui| {
                            ui.heading(RichText::new("Thinoda").size(26.0).strong());
                            ui.label(
                                RichText::new(t(crate::brand::TAGLINE))
                                    .color(Palette::of_ui(ui).text_muted),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    let version = format!(
                        "{} {} · {} {}",
                        t("Version"),
                        thinoda_platform::system::app_version(),
                        thinoda_platform::system::os_name(),
                        thinoda_platform::system::arch()
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(&version);
                        if ui.button(t("Copy version info")).clicked() && touch_allowed {
                            ctx.copy_text(format!("Thinoda {version}"));
                        }
                    });
                    ui.separator();
                    ui.label(t("A fast, open mind mapping app."));
                    ui.label(format!("{} Axel Wolters", t("Written by")));
                    if ui
                        .link(format!("{}: {}", t("Contact"), crate::brand::CONTACT_EMAIL))
                        .on_hover_text(t("Write an email"))
                        .clicked()
                        && touch_allowed
                    {
                        ctx.open_url(egui::OpenUrl::new_tab(format!(
                            "mailto:{}",
                            crate::brand::CONTACT_EMAIL
                        )));
                    }
                    if ui
                        .link(crate::brand::PROJECT_URL)
                        .on_hover_text(t("Open in web browser"))
                        .clicked()
                        && touch_allowed
                    {
                        ctx.open_url(egui::OpenUrl::new_tab(crate::brand::PROJECT_URL));
                    }
                    ui.separator();
                    if ui.button(t("Legal documents")).clicked() && touch_allowed {
                        self.dialogs.legal.open = true;
                    }
                });
            self.dialogs.about = !response.close_requested || !touch_allowed;
        }
        if self.dialogs.masked_copy {
            let source = self
                .doc()
                .map(|d| (d.key.clone(), d.doc.active_index(), d.doc.state_id()));
            if source.is_none() || source != self.dialogs.masked_copy_owner {
                self.dialogs.masked_copy = false;
                self.dialogs.masked_copy_owner = None;
                self.toasts.warning(t("The document changed. Try again."));
                return;
            }
            let mut create = false;
            let mut cancel = false;
            let touch_allowed = widgets::touch_activation_allowed(ctx);
            let labels = crate::i18n::dialog_labels();
            let response = Dialog::new(egui::Id::unique("thinoda_masked_copy"), t("Create Masked Copy…"))
                .icon(icons::MASK)
                .labels(&labels)
                .modal(true)
                .default_width(496.0)
                .show_with_footer(ctx, &[t("Create Preview"), t("Cancel")], |ui| {
                    ui.strong(t("Creates a new unsaved document. The original is not changed."));
                    ui.label(t("Replaces all topic, sheet and relationship titles. Removes notes, labels, links, images, markers, custom font names, boundary titles and document metadata."));
                    ui.separator();
                    ui.colored_label(Palette::of_ui(ui).warning, t("Structure, colors and task states remain visible. This does not guarantee anonymity; inspect every sheet before sharing."));
                }, |ui, ()| {
                    create = widgets::primary_button(ui, t("Create Preview")).clicked() && touch_allowed;
                    cancel = widgets::secondary_button(ui, t("Cancel")).clicked() && touch_allowed;
                });
            self.dialogs.masked_copy = (!response.close_requested || !touch_allowed) && !cancel;
            if !self.dialogs.masked_copy {
                self.dialogs.masked_copy_owner = None;
            }
            if create && self.dialogs.masked_copy {
                self.create_masked_copy();
            }
        }
    }

    fn settings_window(&mut self, ctx: &Context) {
        let mut open = true;
        let before = self.settings.clone();
        let touch_allowed = widgets::touch_activation_allowed(ctx);
        let frame_number = ctx.cumulative_frame_nr();
        let (pointer_down, focused) = ctx.input(|input| {
            (
                input.pointer.primary_down(),
                input.focused
                    && !input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::WindowFocused(false))),
            )
        });
        if pointer_down && self.dialogs.settings_gesture.is_none() {
            self.dialogs.settings_gesture = Some(SettingsGesture {
                settings: before.clone(),
                accent: self.accent,
                staged: before.clone(),
                staged_accent: self.accent,
                frame: frame_number,
                canceled: false,
            });
        }
        if let Some(gesture) = &mut self.dialogs.settings_gesture {
            gesture.canceled |= !touch_allowed
                || !focused
                || frame_number > gesture.frame.saturating_add(1)
                || self.dialogs.shortcuts
                || self.settings != gesture.settings
                || self.accent != gesture.accent;
            gesture.frame = frame_number;
        }
        let mut activation_allowed = touch_allowed
            && focused
            && self
                .dialogs
                .settings_gesture
                .as_ref()
                .is_none_or(|gesture| !gesture.canceled);
        let before_accent = self.accent;
        let before_tab = self.dialogs.settings_tab;
        if let Some(gesture) = &self.dialogs.settings_gesture
            && activation_allowed
        {
            self.settings = gesture.staged.clone();
            self.accent = gesture.staged_accent;
        }
        let mut credentials_saved = false;
        let mut open_shortcuts = false;
        let mut open_calendar = false;
        let mut bounds = Dialog::bounds(ctx);
        if !self.any_modal_open()
            && let Some(strip) = self.toasts.bottom_strip(ctx)
        {
            bounds.max.y = bounds.max.y.min((strip.top() - 4.0).max(bounds.top()));
        }
        let labels = i18n::dialog_labels();
        let response = Dialog::new(egui::Id::unique("thinoda_settings"), t("Settings"))
            .icon(icons::SETTINGS)
            .labels(&labels)
            .enabled(!self.dialogs.shortcuts && !self.planning.editing())
            .min_size(egui::Vec2::ZERO)
            .default_width(728.0)
            .default_height(612.0)
            .constrain_to(bounds)
            .scroll(false)
            .show(ctx, |ui| {
                if !ui.is_enabled() {
                    activation_allowed = false;
                    if let Some(gesture) = &mut self.dialogs.settings_gesture {
                        gesture.canceled = true;
                    }
                }
                let rail = ui.available_width() >= 620.0 && ui.available_height() >= 340.0;
                let has_doc = self.doc().is_some();
                let mut navigation = |ui: &mut Ui, tab: &mut SettingsTab| {
                    let pages = [
                        (SettingsTab::General, icons::TUNE, t("General")),
                        (SettingsTab::Editor, icons::EDIT, t("Editor")),
                        (SettingsTab::Ai, icons::AI, t("AI Assistant")),
                        (SettingsTab::Cloud, icons::CLOUD, t("Cloud")),
                    ];
                    if rail {
                        thinoda_ui::dialog::tab_rail(ui, tab, &pages);
                        ui.separator();
                    } else {
                        thinoda_ui::tab_bar(ui, tab, &pages);
                    }
                    if !activation_allowed {
                        *tab = before_tab;
                    }
                    ui.horizontal_wrapped(|ui| {
                        let link = |label| egui::Button::new(format!("{}…", t(label)))
                            .right_text(icons::OPEN_LINK)
                            .frame_when_inactive(false)
                            .wrap();
                        open_shortcuts = ui.add(link("Keyboard Shortcuts"))
                            .accessible_name(t("Keyboard Shortcuts")).clicked() && activation_allowed;
                        open_calendar = ui.add_enabled(has_doc, link("Work Calendar"))
                            .accessible_name(t("Work Calendar"))
                            .on_disabled_hover_text(t("Open a map first.")).clicked() && activation_allowed;
                    });
                    if !rail {
                        ui.separator();
                    }
                };
                if rail {
                    egui::Panel::left("settings_navigation")
                        .resizable(false)
                        .exact_size(186.0)
                        .frame(egui::Frame::new().inner_margin(Margin {right: 12, ..Default::default()}))
                        .show(ui, |ui| navigation(ui, &mut self.dialogs.settings_tab));
                }
                egui::ScrollArea::vertical()
                    .id_salt(("settings_page", self.dialogs.settings_tab as u8))
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .show(ui, |ui| {
                if !rail {
                    navigation(ui, &mut self.dialogs.settings_tab);
                }
                ui.set_width(ui.available_width().max(1.0));
                if self.dialogs.settings_tab == SettingsTab::General {
                    #[cfg(target_arch = "wasm32")]
                    if ui.button(t("Install web app")).clicked()
                        && activation_allowed
                        && let Err(error) = thinoda_platform::web::install_app(
                            t("Install web app"),
                            t("Close"),
                            t("Install from your browser menu. On iPhone/iPad use Share > Add to Home Screen; on Mac Safari use Share > Add to Dock. On Windows/Linux use Chrome or Edge."),
                            t("Installation keeps browser storage limits. Download backups; clearing site data can delete maps. Offline use needs one complete online load."),
                            t("No install prompt is available. The app may already be installed, or your browser requires its menu. Use HTTPS or localhost."),
                            t("Offline setup failed. Check your connection and reload."),
                            t("Installation failed. Try the browser menu."),
                        )
                    {
                        log::error!("PWA install panel: {error}");
                        self.toasts.error(error);
                    }
                    widgets::page_section(ui, t("Appearance"), |ui| {
                        widgets::property_row(ui, t("Theme"), |ui| {
                            widgets::segmented(
                                ui,
                                &mut self.settings.theme,
                                &[
                                    (SettingsTheme::System, t("System")),
                                    (SettingsTheme::Light, t("Light")),
                                    (SettingsTheme::Dark, t("Dark")),
                                ],
                            );
                        });
                        widgets::property_row(ui, t("Accent Color"), |ui| {
                            if let Some(c) =
                                widgets::color_swatches(ui, &SWATCHES[..8], Some(self.accent))
                            {
                                self.accent = c;
                            }
                        });
                        widgets::property_row(ui, t("Language"), |ui| {
                            let mut l = self.settings.language;
                            egui::ComboBox::from_id_salt("settings_language")
                                .selected_text(if l == Language::Auto {
                                    t("Auto")
                                } else {
                                    l.native_name()
                                })
                                .show_ui(ui, |ui| {
                                    for language in Language::ALL {
                                        ui.selectable_value(
                                            &mut l,
                                            language,
                                            if language == Language::Auto {
                                                t("Auto")
                                            } else {
                                                language.native_name()
                                            },
                                        );
                                    }
                                })
                                .response
                                .accessible_name(t("Language"));
                            if l != self.settings.language {
                                self.settings.language = l;
                            }
                        });
                        widgets::property_field(ui, t("UI Scale"), |ui| {
                            ui.add(
                                egui::Slider::new(&mut self.settings.ui_scale, 0.75..=2.0)
                                    .step_by(0.05),
                            )
                        });
                    });
                    widgets::page_section(ui, t("Files"), |ui| {
                        widgets::property_field(ui, t("Autosave"), |ui| {
                            widgets::toggle(ui, &mut self.settings.autosave, t("Autosave"))
                        });
                        widgets::property_field(ui, t("Autosave interval (s)"), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.settings.autosave_interval_secs)
                                    .range(5..=3600),
                            )
                        });
                        widgets::property_field(ui, t("Keep backup on save"), |ui| {
                            widgets::toggle(
                                ui,
                                &mut self.settings.backup_on_save,
                                t("Keep backup on save"),
                            )
                        });
                        widgets::property_field(ui, t("Confirm sheet deletion"), |ui| {
                            widgets::toggle(
                                ui,
                                &mut self.settings.confirm_on_delete,
                                t("Confirm sheet deletion"),
                            )
                        });
                        #[cfg(target_os = "ios")]
                        {
                            widgets::property_field(ui, t("Save new files to iCloud Drive"), |ui| {
                                widgets::toggle(
                                    ui,
                                    &mut self.settings.icloud_documents,
                                    t("Save new files to iCloud Drive"),
                                )
                            });
                            if crate::ios_bridge::files::icloud_documents().is_none() {
                                ui.label(t(
                                    "iCloud Drive is unavailable. New files are saved on this device.",
                                ));
                            }
                        }
                        if let Some(p) = &self.services.paths
                            && !crate::files::is_web()
                            && ui.button(t("Open settings folder")).clicked()
                            && activation_allowed
                            && let Err(error) =
                                thinoda_platform::system::reveal_in_file_manager(&p.config_dir)
                        {
                            log::error!("open settings folder: {error}");
                            self.toasts.error(error.to_string());
                        }
                    });
                }
                if self.dialogs.settings_tab == SettingsTab::Editor {
                    widgets::page_section(ui, t("Editing"), |ui| {
                        let control_width = ui.available_width();
                        ui.push_id("alignment_guides", |ui| {
                            ui.set_width(control_width);
                            widgets::property_field(ui, t("Show alignment guides"), |ui| {
                                widgets::toggle(
                                    ui,
                                    &mut self.settings.show_alignment_guides,
                                    t("Show alignment guides"),
                                )
                            });
                            widgets::caption(
                                ui,
                                t("Visual guides while moving topics freely; positions do not snap."),
                            );
                        });
                        if !crate::files::is_web() {
                            ui.push_id("default_cjk_font", |ui| {
                                ui.set_width(control_width);
                                let label = ui.label(t("Default CJK font"));
                                let selected = self.settings.default_cjk_font.clone()
                                    .unwrap_or_else(|| t("Auto").to_owned());
                                font_choice(
                                    ui,
                                    &mut self.fonts,
                                    &mut self.settings.default_cjk_font,
                                    t("Auto"),
                                    false,
                                    None,
                                )
                                .labelled_by(label.id)
                                .on_hover_text(selected);
                            });
                            widgets::caption(
                                ui,
                                t("Fallback only; choose an installed font covering your script. Document fonts stay unchanged."),
                            );
                        }
                        widgets::section_heading(ui, t("Display"));
                        let mut studio = self.studio_enabled();
                        widgets::property_field(ui, t("Studio workspace"), |ui| {
                            widgets::toggle(ui, &mut studio, t("Studio workspace"))
                        });
                        if studio != self.studio_enabled() {
                            self.settings.studio_workspace = Some(studio);
                        }
                        if !studio {
                            widgets::property_field(ui, t("Compact Ribbon"), |ui| {
                                widgets::toggle(ui, &mut self.settings.compact_ribbon, t("Compact Ribbon"))
                            });
                        }
                        widgets::property_field(ui, t("Show topic toolbar"), |ui| {
                            widgets::toggle(
                                ui,
                                &mut self.settings.show_topic_toolbar,
                                t("Show topic toolbar"),
                            )
                        });
                        widgets::property_field(ui, t("Show topic add buttons"), |ui| {
                            widgets::toggle(
                                ui,
                                &mut self.settings.show_topic_add_buttons,
                                t("Show topic add buttons"),
                            )
                        });
                        widgets::section_heading(ui, t("Board"));
                        widgets::property_field(ui, t("Enable software board features"), |ui| {
                            widgets::toggle(
                                ui,
                                &mut self.settings.enable_software_board_features,
                                t("Enable software board features"),
                            )
                        });
                        widgets::caption(ui, t("Shows software templates and socio-technical attributes."));
                        widgets::property_field(ui, t("Markdown preview"), |ui| {
                            widgets::toggle(
                                ui,
                                &mut self.settings.markup_preview,
                                t("Markdown preview"),
                            )
                        });
                        widgets::section_heading(ui, t("New maps"));
                        widgets::property_field(ui, t("Initial canvas zoom"), |ui| {
                            ui.add(
                                egui::Slider::new(
                                    &mut self.settings.initial_canvas_zoom,
                                    0.1..=5.0,
                                )
                                .step_by(0.1)
                                .custom_formatter(|value, _| format!("{:.0}%", value * 100.0)),
                            )
                        });
                        widgets::caption(
                            ui,
                            t("Applies to new and newly opened maps, not current views."),
                        );
                        widgets::property_field(
                            ui,
                            t("Reuse last structure for new blank maps"),
                            |ui| {
                                widgets::toggle(
                                    ui,
                                    &mut self.settings.reuse_last_structure,
                                    t("Reuse last structure for new blank maps"),
                                )
                            },
                        );
                        widgets::property_field(
                            ui,
                            t("Reuse last theme for new blank maps"),
                            |ui| {
                                widgets::toggle(
                                    ui,
                                    &mut self.settings.reuse_last_theme,
                                    t("Reuse last theme for new blank maps"),
                                )
                            },
                        );
                    });
                    self.menu_usage_section(ui, activation_allowed);
                }
                if self.dialogs.settings_tab == SettingsTab::Ai {
                    credentials_saved =
                        self.ai_settings_section(ui, activation_allowed && !pointer_down);
                }
                if self.dialogs.settings_tab == SettingsTab::Cloud {
                    self.cloud_settings_section(ui, activation_allowed && !pointer_down);
                    widgets::page_section(ui, t("Detected cloud folders"), |ui| {
                        if self.services.cloud.is_empty() {
                            widgets::caption(ui, t("No cloud folders detected"));
                        }
                        for f in self.services.cloud.clone() {
                            ui.horizontal_wrapped(|ui| {
                                let sel =
                                    self.settings.cloud.preferred_folder.as_ref() == Some(&f.path);
                                ui.label(format!("{} {}", icons::CLOUD, f.name));
                                widgets::caption(ui, f.path.display().to_string());
                                if ui.add_enabled(!sel, egui::Button::new(t("Use"))).clicked() {
                                    self.settings.cloud.preferred_folder = Some(f.path.clone());
                                }
                            });
                        }
                        widgets::section_heading(ui, t("Default save folder"));
                        ui.vertical(|ui| {
                            let label = self
                                .settings
                                .cloud
                                .preferred_folder
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "—".into());
                            widgets::caption(ui, label);
                            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
                            if ui.button(t("Choose…")).clicked()
                                && activation_allowed
                                && let Some(dir) = rfd::FileDialog::new().pick_folder()
                            {
                                self.settings.cloud.preferred_folder = Some(dir);
                            }
                        });
                    });
                }
                reveal_changed_focus(ui);
                });
            });
        if response.close_requested {
            open = false;
        }
        if !activation_allowed {
            self.settings = before.clone();
            self.accent = before_accent;
            open = true;
        }
        if pointer_down && let Some(gesture) = &mut self.dialogs.settings_gesture {
            gesture.staged = self.settings.clone();
            gesture.staged_accent = self.accent;
            self.settings = before.clone();
            self.accent = before_accent;
        }
        if !pointer_down {
            self.dialogs.settings_gesture = None;
        }
        if self.settings.language != before.language && !pointer_down {
            i18n::set_lang(i18n::resolve(self.settings.language));
            let titles = crate::app::new_topic_titles();
            for d in &mut self.docs {
                d.view.titles = titles.clone();
            }
        }
        if self.settings != before && !credentials_saved && !pointer_down {
            self.save_settings();
        }
        self.dialogs.settings = open;
        if open_shortcuts {
            self.exec(ctx, Cmd::Shortcuts);
        }
        if open_calendar {
            self.exec(ctx, Cmd::WorkCalendar);
        }
    }
}

pub(crate) struct SettingsGesture {
    settings: thinoda_platform::settings::Settings,
    accent: Color32,
    staged: thinoda_platform::settings::Settings,
    staged_accent: Color32,
    frame: u64,
    canceled: bool,
}

/// Paints a colored dot (used for sheet tab status etc.).
pub fn dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, color);
}

/// A text field that edits a private buffer while focused and reports the new value once
/// focus is lost (so typing is not reset by the model value on every frame).
/// `rows == 0` renders a single-line field.
pub(crate) fn buffered_text(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    rows: usize,
    hint: &str,
) -> (egui::Response, Option<String>) {
    let id = ui.make_persistent_id(("thinoda_buffered_text", salt));
    let mut buf: String = ui
        .data(|d| d.get_temp(id))
        .unwrap_or_else(|| current.to_string());
    let source_id = id.with("model_value");
    if ui
        .data(|data| data.get_temp::<String>(source_id))
        .is_some_and(|previous| previous != current && buf == previous)
    {
        buf = current.to_owned();
    }
    ui.data_mut(|data| data.insert_temp(source_id, current.to_owned()));
    let edit = if rows == 0 {
        TextEdit::singleline(&mut buf)
    } else {
        TextEdit::multiline(&mut buf).desired_rows(rows)
    };
    let r = ui.add(edit.id(id).hint_text(hint).desired_width(f32::INFINITY));
    if rows == 0 && r.lost_focus() {
        let cancel = ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Enter);
            input.consume_key(Modifiers::NONE, Key::Escape)
        });
        if cancel {
            ui.data_mut(|data| data.remove::<String>(id));
            return (r, None);
        }
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, buf));
        (r, None)
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
        let done = (r.lost_focus() && buf != current).then_some(buf);
        (r, done)
    }
}

fn restore_inspector_buffer(
    doc: &crate::doc::OpenDoc,
    ui: &Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    topic: TopicId,
    field: &crate::doc::InspectorField,
) {
    if let Some(edit) = &doc.inspector_edit
        && edit.sheet_index == doc.doc.active_index()
        && edit.sheet_root == doc.doc.sheet().root
        && edit.topic == topic
        && &edit.field == field
    {
        let id = ui.make_persistent_id(("thinoda_buffered_text", salt));
        ui.data_mut(|data| {
            if data.get_temp::<String>(id).is_none() {
                data.insert_temp(id, edit.text.clone());
            }
        });
    }
}

fn track_inspector_edit(
    doc: &mut crate::doc::OpenDoc,
    ui: &Ui,
    response: &egui::Response,
    field: crate::doc::InspectorField,
    original: Option<thinoda_core::notes::NoteContent>,
    done: Option<String>,
    format_notes: bool,
) -> Result<(), String> {
    let sheet_root = doc.doc.sheet().root;
    let sheet_index = doc.doc.active_index();
    let topic = doc
        .view
        .primary()
        .expect("inspector requires a selected topic");
    let same_source = doc.inspector_edit.as_ref().is_some_and(|edit| {
        edit.field == field
            && edit.sheet_index == sheet_index
            && edit.sheet_root == sheet_root
            && edit.topic == topic
    });
    let text = if response.has_focus() {
        ui.data(|data| data.get_temp::<String>(response.id))
    } else {
        done.clone()
    };
    if let Some(text) = text {
        let (original, format_notes) = if same_source {
            let previous = doc.inspector_edit.as_ref().unwrap();
            (
                previous.original.clone(),
                previous.format_notes || format_notes,
            )
        } else {
            doc.flush_inspector_edit(ui.ctx())?;
            (original, format_notes)
        };
        doc.inspector_edit = (text != original.as_deref().unwrap_or_default() || format_notes)
            .then_some(crate::doc::InspectorEdit {
                buffer_id: Some(response.id),
                sheet_index,
                sheet_root,
                topic,
                field,
                original,
                format_notes,
                text,
            });
        if done.is_some() {
            doc.flush_inspector_edit(ui.ctx())?;
        }
    } else if response.lost_focus() && same_source {
        doc.inspector_edit = None;
    }
    Ok(())
}

#[cfg(test)]
#[path = "card_text_tests.rs"]
mod card_text_tests;

#[cfg(test)]
#[path = "selection_menu_tests.rs"]
mod selection_menu_tests;

#[cfg(test)]
mod markup_toggle_tests {
    use super::*;
    use thinoda_core::{
        CanvasObject, InlineText, MarkupProfile, Rect, ShapeKind, Sheet, Vec2, Workbook,
    };

    #[test]
    fn note_math_opt_in_is_explicit_undoable_and_plain_notes_refuse() {
        let mut app = ThinodaApp::headless();
        app.new_doc(Workbook::default());
        let root = app.doc().unwrap().doc.sheet().root;
        app.doc_mut().unwrap().view.selection = vec![root];
        app.doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Plain", |sheet| sheet.set_notes(root, Some("$x$".into())))
            .unwrap();
        app.set_primary_note_math(true);
        assert!(!app.doc().unwrap().doc.sheet().has_text_markup());
        assert!(!app.toasts.is_empty());

        app.doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Format", |sheet| {
                sheet.set_markdown_notes(root, Some("$x$".into()))
            })
            .unwrap();
        app.set_primary_note_math(true);
        assert!(app.doc().unwrap().doc.sheet().has_text_markup());
        app.set_primary_note_math(false);
        assert!(!app.doc().unwrap().doc.sheet().has_text_markup());
        assert!(app.doc_mut().unwrap().doc.undo());
        assert!(app.doc().unwrap().doc.sheet().has_text_markup());
    }

    #[test]
    fn topic_markup_toggle_is_opt_in_reversible_and_undoable() {
        let mut app = ThinodaApp::headless();
        app.new_doc(Workbook::default());
        let root = app.doc().unwrap().doc.sheet().root;
        app.doc_mut().unwrap().view.selection = vec![root];

        assert!(app.markup_toggle_available());
        assert!(!app.selected_markup_enabled());
        app.toggle_selected_markup();
        let topic = app.doc().unwrap().doc.sheet().topic(root).unwrap();
        assert_eq!(
            topic.title_syntax.as_ref().map(|syntax| syntax.profile),
            Some(MarkupProfile::Inline)
        );
        assert_eq!(topic.title, "Central Topic");
        assert!(app.doc().unwrap().doc.can_undo());

        assert!(app.doc_mut().unwrap().doc.undo());
        assert!(
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .topic(root)
                .unwrap()
                .title_syntax
                .is_none()
        );
        assert!(app.doc_mut().unwrap().doc.redo());
        assert_eq!(
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .topic(root)
                .unwrap()
                .title_syntax
                .as_ref()
                .map(|syntax| syntax.profile),
            Some(MarkupProfile::Inline)
        );

        app.toggle_selected_markup();
        assert!(
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .topic(root)
                .unwrap()
                .title_syntax
                .is_none()
        );
        assert!(app.doc_mut().unwrap().doc.undo());
        assert_eq!(
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .topic(root)
                .unwrap()
                .title_syntax
                .as_ref()
                .map(|syntax| syntax.profile),
            Some(MarkupProfile::Inline)
        );
        assert!(app.doc_mut().unwrap().doc.redo());
        assert!(
            app.doc()
                .unwrap()
                .doc
                .sheet()
                .topic(root)
                .unwrap()
                .title_syntax
                .is_none()
        );
    }

    #[test]
    fn board_label_markup_toggle_uses_label_profile_and_respects_rich_text_exclusivity() {
        let mut app = ThinodaApp::headless();
        let mut sheet = Sheet::new("Board", "");
        sheet.root_mode = thinoda_core::SheetRootMode::Hidden;
        let mut object = CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
        );
        object.set_label("A **label**").unwrap();
        let id = sheet.add_canvas_object(object).unwrap();
        app.new_doc(Workbook::new(sheet));
        app.doc_mut().unwrap().view.board_selection = vec![id];

        assert!(app.markup_toggle_available());
        app.toggle_selected_markup();
        let object = app.doc().unwrap().doc.sheet().canvas.object(id).unwrap();
        assert_eq!(
            object.label_syntax.as_ref().map(|syntax| syntax.profile),
            Some(MarkupProfile::Label)
        );

        app.toggle_selected_markup();
        let mut rich = InlineText::default();
        rich.update_range("A **label**", 0..11, |style| style.bold = Some(true))
            .unwrap();
        app.doc_mut()
            .unwrap()
            .doc
            .update_canvas_object("Add rich text", id, |object| {
                object.label_rich_text = Some(std::sync::Arc::new(rich));
            })
            .unwrap();
        assert!(!app.markup_toggle_available());
        assert!(app.markup_conversion_available());
        app.convert_selected_formatting_to_markup();
        let object = app.doc().unwrap().doc.sheet().canvas.object(id).unwrap();
        assert_eq!(object.label(), r"**A \*\*label\*\***");
        assert!(object.label_rich_text.is_none());
        assert_eq!(
            object.label_syntax.as_ref().map(|syntax| syntax.profile),
            Some(MarkupProfile::Label)
        );
        assert!(app.toasts.is_empty());
        assert!(app.doc_mut().unwrap().doc.undo());
        let object = app.doc().unwrap().doc.sheet().canvas.object(id).unwrap();
        assert_eq!(object.label(), "A **label**");
        assert!(object.label_rich_text.is_some());
        assert!(object.label_syntax.is_none());
    }

    #[test]
    fn topic_formatting_conversion_is_one_undo_step_and_discloses_loss() {
        let mut app = ThinodaApp::headless();
        app.new_doc(Workbook::default());
        let root = app.doc().unwrap().doc.sheet().root;
        let mut rich = InlineText::default();
        rich.update_range("Central Topic", 0..7, |style| style.italic = Some(true))
            .unwrap();
        rich.update_range("Central Topic", 8..13, |style| style.underline = Some(true))
            .unwrap();
        app.doc_mut()
            .unwrap()
            .doc
            .edit_sheet("Format", |sheet| {
                sheet.topic_mut(root).unwrap().inline_text = rich.clone();
                Ok(())
            })
            .unwrap();
        app.doc_mut().unwrap().view.selection = vec![root];
        assert!(!app.markup_toggle_available());
        assert!(app.markup_conversion_available());

        app.convert_selected_formatting_to_markup();
        let topic = app.doc().unwrap().doc.sheet().topic(root).unwrap();
        assert_eq!(topic.title, "*Central* Topic");
        assert!(topic.inline_text.is_empty());
        assert_eq!(
            topic.title_syntax.as_ref().map(|syntax| syntax.profile),
            Some(MarkupProfile::Inline)
        );
        assert!(!app.toasts.is_empty(), "underline loss must be disclosed");

        assert!(app.doc_mut().unwrap().doc.undo());
        let topic = app.doc().unwrap().doc.sheet().topic(root).unwrap();
        assert_eq!(topic.title, "Central Topic");
        assert_eq!(topic.inline_text, rich);
        assert!(topic.title_syntax.is_none());
        assert!(app.doc_mut().unwrap().doc.redo());
        assert_eq!(
            app.doc().unwrap().doc.sheet().topic(root).unwrap().title,
            "*Central* Topic"
        );
    }
}

#[cfg(test)]
mod font_family_tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    use std::{collections::BTreeSet, sync::Arc};
    use thinoda_core::{
        CanvasObject, CanvasObjectKind, Card, CardKind, InlineText, Rect, ShapeKind, Sheet,
        SheetRootMode, Vec2, Workbook, label_style::LabelStyle,
    };

    fn sheet_with_label_fonts(whole: &str, inline: &str) -> Sheet {
        let mut sheet = Sheet::new("Fonts", "");
        sheet.root_mode = SheetRootMode::Hidden;
        let mut object = CanvasObject::shape(
            ShapeKind::Rectangle,
            Rect::from_min_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
        );
        if let CanvasObjectKind::Shape { label, .. } = &mut object.kind {
            *label = "Font test".into();
        }
        object.label_style = Some(Arc::new(LabelStyle {
            font_family: Some(whole.into()),
            ..Default::default()
        }));
        let mut rich = InlineText::default();
        rich.update_range("Font test", 0..4, |style| {
            style.font_family = Some(inline.into())
        })
        .unwrap();
        object.label_rich_text = Some(Arc::new(rich));
        sheet.add_canvas_object(object).unwrap();
        sheet
    }

    fn paints_family(shape: &egui::Shape, text: &str, family: &str) -> bool {
        match shape {
            egui::Shape::Text(shape) => {
                shape.galley.job.text == text
                    && shape.galley.job.sections.iter().any(|section| {
                        section.format.font_id.family == egui::FontFamily::Name(family.into())
                    })
            }
            egui::Shape::Vec(shapes) => shapes
                .iter()
                .any(|shape| paints_family(shape, text, family)),
            _ => false,
        }
    }

    #[test]
    fn document_font_collection_includes_shape_and_inline_families() {
        use thinoda_core::Endpoint;
        use thinoda_core::board::{CanvasConnector, ConnectorLabel};
        let mut sheet = sheet_with_label_fonts("Whole family", "Inline family");
        let card = sheet
            .add_card(
                "Card",
                Vec2::new(200.0, 0.0),
                Card::new(CardKind::Sticky, Vec2::new(120.0, 80.0)),
            )
            .unwrap();
        sheet
            .topic_mut(card)
            .unwrap()
            .inline_text
            .update_range("Card", 0..4, |style| {
                style.font_family = Some("Card run family".into())
            })
            .unwrap();
        let mut connector = CanvasConnector::new(
            Endpoint::Point(Vec2::ZERO),
            Endpoint::Point(Vec2::new(100.0, 0.0)),
        );
        let mut extra_rich = InlineText::default();
        extra_rich
            .update_range("Extra", 0..5, |style| {
                style.font_family = Some("Extra label family".into())
            })
            .unwrap();
        connector.extra_labels.push(ConnectorLabel {
            text: "Extra".into(),
            rich_text: Some(Arc::new(extra_rich)),
            ..Default::default()
        });
        sheet
            .add_canvas_object(CanvasObject::connector(connector))
            .unwrap();
        let families: BTreeSet<_> = sheet_font_families(&sheet).map(String::as_str).collect();
        assert!(families.contains("Whole family"));
        assert!(families.contains("Inline family"));
        assert!(families.contains("Card run family"));
        assert!(families.contains("Extra label family"));
    }

    #[test]
    fn installed_shape_label_families_are_registered_for_canvas_rendering() {
        let mut app = ThinodaApp::headless();
        let names: Vec<_> = app.fonts.names().iter().take(2).cloned().collect();
        let Some(first) = names.first() else {
            return;
        };
        let second = names.get(1).unwrap_or(first);
        app.new_doc(Workbook::new(sheet_with_label_fonts(first, second)));
        let mut harness = Harness::new_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
        harness.run_steps(4);
        harness.ctx.fonts(|fonts| {
            for name in &names {
                assert!(
                    fonts
                        .definitions()
                        .families
                        .contains_key(&egui::FontFamily::Name(name.as_str().into())),
                    "shape label family {name:?} was not registered"
                );
            }
        });
        for (text, family) in [("Font", second.as_str()), (" test", first.as_str())] {
            assert!(
                harness.output().shapes.iter().any(|shape| paints_family(
                    &shape.shape,
                    text,
                    family
                )),
                "{text:?} was not painted with {family:?}"
            );
        }
    }

    #[test]
    fn newly_chosen_draft_families_load_before_the_document_changes() {
        for caret in [false, true] {
            let mut app = ThinodaApp::headless();
            let names = app.fonts.names().to_vec();
            let mut sheet = Sheet::new("Fonts", "");
            sheet.root_mode = SheetRootMode::Hidden;
            let mut object = CanvasObject::shape(
                ShapeKind::Rectangle,
                Rect::from_min_size(Vec2::ZERO, Vec2::new(120.0, 80.0)),
            );
            object.set_label("A").unwrap();
            let id = sheet.add_canvas_object(object).unwrap();
            app.new_doc(Workbook::new(sheet));
            let mut harness = Harness::new_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
            harness.run_steps(4);
            let Some(name) = names.into_iter().find(|name| {
                !name.trim().is_empty()
                    && name.len() <= thinoda_core::rich_text::MAX_INLINE_FONT_FAMILY_BYTES
                    && !name.chars().any(char::is_control)
                    && !harness.ctx.fonts(|fonts| {
                        fonts
                            .definitions()
                            .families
                            .contains_key(&egui::FontFamily::Name(name.as_str().into()))
                    })
            }) else {
                return;
            };
            let before = harness.state().doc().unwrap().doc.state_id();
            {
                let doc = harness.state_mut().doc_mut().unwrap();
                assert!(doc.view.begin_board_label(&doc.doc, id));
            }
            harness.run_steps(4);
            if caret {
                let editor_id = MapCanvas::board_label_editor_id();
                let mut editor = TextEdit::load_state(&harness.ctx, editor_id).unwrap();
                editor
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(1),
                    )));
                editor.store(&harness.ctx, editor_id);
                harness.run_steps(2);
            }
            assert!(
                harness
                    .query_by_role_and_label(egui::Role::Button, &format!("{} +", t("Font Size")))
                    .is_some(),
                "typography controls must be in the flat Text section"
            );
            harness
                .get_by_role_and_label(egui::Role::Button, t("Font Family"))
                .click();
            harness.run_steps(3);
            let search = format!("{} · {}", t("Font Family"), t("Search"));
            harness.get_by_label(&search).click();
            harness.run_steps(2);
            harness.event(egui::Event::Text(name.clone()));
            harness.run_steps(3);
            let choice = format!("{} · {name}", t("Font Family"));
            harness
                .get_by_role_and_label(egui::Role::Button, &choice)
                .click();
            harness.run_steps(6);
            let doc = harness.state().doc().unwrap();
            assert_eq!(doc.doc.state_id(), before);
            assert_eq!(doc.view.has_board_label_changes(), !caret);
            assert!(
                doc.view
                    .board_label_draft_font_families()
                    .any(|family| family == name)
            );
            assert!(
                harness.ctx.fonts(|fonts| fonts
                    .definitions()
                    .families
                    .contains_key(&egui::FontFamily::Name(name.as_str().into()))),
                "pending family was not registered"
            );
            if caret {
                harness.event(egui::Event::Text("x".into()));
                harness.run_steps(4);
            }
            let (_, text, rich) = harness
                .state()
                .doc()
                .unwrap()
                .view
                .validated_board_rich_label_draft(&harness.state().doc().unwrap().doc)
                .unwrap()
                .unwrap();
            let expected_text = if caret { "Ax" } else { "A" };
            assert_eq!(text, expected_text);
            assert_eq!(
                rich.unwrap().runs[0].style.font_family.as_deref(),
                Some(name.as_str())
            );
            assert!(
                harness.output().shapes.iter().any(|shape| paints_family(
                    &shape.shape,
                    expected_text,
                    &name
                )),
                "the editor did not preview the registered family"
            );
        }
    }
}
