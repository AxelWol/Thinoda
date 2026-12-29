//! A click or tap that arrives complete in one frame must reach the canvas, also
//! right after a dialog closed. egui routes a press to the previous pass's widgets.

use egui::{
    Event, Key, Modifiers, PointerButton, Pos2, TouchDeviceId, TouchId, TouchPhase, pos2, vec2,
};
use egui_kittest::Harness;
use thinoda_app::app::{Cmd, Services, ThinodaApp};
use thinoda_platform::settings::{Language, Settings};

/// Empty canvas right of the tool strip and above the new map's topics.
const SPOT: Pos2 = pos2(650.0, 150.0);

fn harness() -> Harness<'static, ThinodaApp> {
    let settings = Settings {
        language: Language::English,
        ..Settings::default()
    };
    let mut app = ThinodaApp::new(settings, Services::default(), &[]);
    app.new_doc(thinoda_core::Workbook::default());
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut ThinodaApp| app.draw(ui), app);
    h.run_steps(4);
    h
}

/// Delivers all events in one frame; `Harness::event` would use a frame for each.
fn frame(h: &mut Harness<'_, ThinodaApp>, events: impl IntoIterator<Item = Event>) {
    h.input_mut().events.extend(events);
    h.run_steps(1);
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn button(pressed: bool) -> Event {
    Event::PointerButton {
        pos: SPOT,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn touch(phase: TouchPhase) -> Event {
    Event::Touch {
        device_id: TouchDeviceId(0),
        id: TouchId(1),
        phase,
        pos: SPOT,
        force: None,
    }
}

fn mouse_click() -> Vec<Event> {
    vec![Event::PointerMoved(SPOT), button(true), button(false)]
}

/// The event order of eframe's `touchstart` and `touchend` handlers.
fn touch_tap() -> Vec<Event> {
    vec![
        button(true),
        touch(TouchPhase::Start),
        button(false),
        Event::PointerGone,
        touch(TouchPhase::End),
    ]
}

/// Chooses "Shape tool" like a user; the palette closes in the last frame.
fn choose_shape_tool(h: &mut Harness<'_, ThinodaApp>) {
    frame(h, [key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT)]);
    h.run_steps(2);
    assert!(h.state().palette.open);
    frame(h, [Event::Text("Shape tool".into())]);
    h.run_steps(2);
    frame(h, [key(Key::Enter, Modifiers::NONE)]);
    assert!(!h.state().palette.open);
}

fn shape_count(h: &Harness<'_, ThinodaApp>) -> usize {
    h.state().doc().unwrap().doc.sheet().canvas.objects.len()
}

#[test]
fn single_frame_click_and_tap_after_the_command_palette_create_a_shape() {
    for (input, events) in [("mouse", mouse_click()), ("touch", touch_tap())] {
        for idle_frames in 0..4 {
            let mut h = harness();
            choose_shape_tool(&mut h);
            h.run_steps(idle_frames);
            frame(&mut h, events.clone());
            h.run_steps(3);
            let case = format!("{input}, {idle_frames} frames after the palette closed");
            assert_eq!(shape_count(&h), 1, "{case}");
            // A new shape is selected.
            let doc = h.state_mut().doc_mut().unwrap();
            let rect = doc.view.selected_board_rect(&doc.doc).expect(&case);
            assert!(rect.contains(SPOT), "{case}: {rect:?}");
        }
    }
}

#[test]
fn press_and_release_in_consecutive_frames_after_the_command_palette_create_a_shape() {
    // The browser runs a frame inside `pointerdown` and another inside `pointerup`.
    for (input, events) in [("mouse", mouse_click()), ("touch", touch_tap())] {
        for idle_frames in 0..4 {
            let mut h = harness();
            choose_shape_tool(&mut h);
            h.run_steps(idle_frames);
            frame(&mut h, events[..2].iter().cloned());
            frame(&mut h, events[2..].iter().cloned());
            h.run_steps(3);
            assert_eq!(
                shape_count(&h),
                1,
                "{input}, {idle_frames} frames after the palette closed"
            );
        }
    }
}

#[test]
fn single_frame_click_and_tap_after_a_dialog_reach_the_canvas() {
    for (input, events) in [("mouse", mouse_click()), ("touch", touch_tap())] {
        for idle_frames in 0..4 {
            let mut h = harness();
            choose_shape_tool(&mut h);
            h.run_steps(4);
            h.state_mut().dialogs.guide.open = true;
            h.run_steps(4);
            frame(&mut h, [key(Key::Escape, Modifiers::NONE)]);
            let case = format!("{input}, {idle_frames} frames after the dialog closed");
            assert!(!h.state().dialogs.guide.open, "{case}");
            h.run_steps(idle_frames);
            frame(&mut h, events.clone());
            h.run_steps(3);
            assert_eq!(shape_count(&h), 1, "{case}");
        }
    }
}

/// Escape closes this dialog at the start of the frame, before the canvas is drawn.
#[test]
fn single_frame_click_and_tap_after_canceling_rename_sheet_reach_the_canvas() {
    for (input, events) in [("mouse", mouse_click()), ("touch", touch_tap())] {
        for idle_frames in 0..4 {
            let mut h = harness();
            choose_shape_tool(&mut h);
            h.run_steps(4);
            let ctx = h.ctx.clone();
            h.state_mut().exec(&ctx, Cmd::RenameSheet);
            h.run_steps(4);
            assert!(h.state().dialogs.rename_sheet.is_some());
            frame(&mut h, [key(Key::Escape, Modifiers::NONE)]);
            let case = format!("{input}, {idle_frames} frames after the dialog closed");
            assert!(h.state().dialogs.rename_sheet.is_none(), "{case}");
            h.run_steps(idle_frames);
            frame(&mut h, events.clone());
            h.run_steps(3);
            assert_eq!(shape_count(&h), 1, "{case}");
        }
    }
}

#[test]
fn single_frame_click_and_tap_do_not_pass_through_an_open_dialog() {
    for (input, events) in [("mouse", mouse_click()), ("touch", touch_tap())] {
        let mut h = harness();
        choose_shape_tool(&mut h);
        h.run_steps(4);
        h.state_mut().dialogs.guide.open = true;
        h.run_steps(4);
        frame(&mut h, events);
        h.run_steps(3);
        assert_eq!(shape_count(&h), 0, "{input}");
    }
}
