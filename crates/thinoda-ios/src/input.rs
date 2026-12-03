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
pub(crate) struct IosInput<'a> {
    pub(crate) eframe: eframe::EframeWinitApplication<'a>,
    /// Set by the app creator once eframe builds the app on the first `resumed`.
    pub(crate) app: std::rc::Rc<std::cell::OnceCell<crate::safe_area::SharedApp>>,
}

#[cfg(target_os = "ios")]
impl ApplicationHandler<eframe::UserEvent> for IosInput<'_> {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.eframe.new_events(event_loop, cause);
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe.resumed(event_loop);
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
        self.eframe.window_event(event_loop, window_id, event);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: eframe::UserEvent) {
        self.eframe.user_event(event_loop, event);
    }

    fn device_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        device_id: DeviceId,
        event: DeviceEvent,
    ) {
        self.eframe.device_event(event_loop, device_id, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe.about_to_wait(event_loop);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        // winit maps UIApplicationWillResignActive here. iOS may later kill the
        // backgrounded process without `on_exit`, so persist recovery data now.
        if let Some(app) = self.app.get() {
            match app.try_borrow_mut() {
                Ok(mut app) => app.persist_for_background(),
                Err(_) => eprintln!("Thinoda: recovery not persisted, app busy during suspend"),
            }
        }
        self.eframe.suspended(event_loop);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe.exiting(event_loop);
    }

    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.eframe.memory_warning(event_loop);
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
