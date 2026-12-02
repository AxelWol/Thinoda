use winit::keyboard::{Key, NamedKey};
#[cfg(target_os = "ios")]
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::ActiveEventLoop,
    window::WindowId,
};

fn normalize_return(key: &mut Key, text: Option<&str>) {
    let is_return = |text: &str| matches!(text, "\n" | "\r");
    let needs_enter = match key {
        Key::Character(character) => is_return(character),
        Key::Unidentified(_) => text.is_some_and(is_return),
        _ => false,
    };
    if needs_enter {
        *key = Key::Named(NamedKey::Enter);
    }
}

#[cfg(target_os = "ios")]
pub(crate) struct IosInput<'a>(pub(crate) eframe::EframeWinitApplication<'a>);

#[cfg(target_os = "ios")]
impl ApplicationHandler<eframe::UserEvent> for IosInput<'_> {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.0.new_events(event_loop, cause);
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.0.resumed(event_loop);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        mut event: WindowEvent,
    ) {
        if let WindowEvent::KeyboardInput { event, .. } = &mut event {
            // UIKit sends Return as character text, which egui-winit filters out.
            // Remove once winit emits NamedKey::Enter; retain the existing press/release pair.
            normalize_return(&mut event.logical_key, event.text.as_deref());
        }
        self.0.window_event(event_loop, window_id, event);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: eframe::UserEvent) {
        self.0.user_event(event_loop, event);
    }

    fn device_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        device_id: DeviceId,
        event: DeviceEvent,
    ) {
        self.0.device_event(event_loop, device_id, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.0.about_to_wait(event_loop);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.0.suspended(event_loop);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.0.exiting(event_loop);
    }

    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.0.memory_warning(event_loop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::NativeKey;

    #[test]
    fn uikit_return_characters_become_named_enter() {
        for character in ["\n", "\r"] {
            let mut key = Key::Character(character.into());
            normalize_return(&mut key, Some(character));
            assert_eq!(key, Key::Named(NamedKey::Enter));
        }
    }

    #[test]
    fn text_only_return_is_recognized_without_reinterpreting_other_keys() {
        let mut key = Key::Unidentified(NativeKey::Unidentified);
        normalize_return(&mut key, Some("\n"));
        assert_eq!(key, Key::Named(NamedKey::Enter));

        for mut key in [
            Key::Named(NamedKey::Enter),
            Key::Named(NamedKey::Tab),
            Key::Character("x".into()),
            Key::Dead(Some('\u{00b4}')),
        ] {
            let original = key.clone();
            normalize_return(&mut key, Some("\n"));
            assert_eq!(key, original);
        }
    }

    #[test]
    fn ordinary_text_and_multiline_commits_are_not_submitted() {
        for text in [
            "hello",
            "\u{65e5}\u{672c}\u{8a9e}",
            "line one\nline two",
            "hello\n",
            "\t",
            "",
        ] {
            let mut key = Key::Character(text.into());
            normalize_return(&mut key, Some(text));
            assert_eq!(key, Key::Character(text.into()));
        }
    }
}
