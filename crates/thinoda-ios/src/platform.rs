use objc2::rc::Retained;
use objc2_foundation::MainThreadMarker;
use objc2_ui_kit::{UIApplication, UISceneActivationState, UIWindow, UIWindowScene};
use std::path::{Path, PathBuf};
use thinoda_app::{files::Purpose, ios_bridge::SceneWindow};

mod document_picker;
pub(crate) mod icloud;
pub(crate) mod in_place;
mod pasteboard;
pub(crate) mod scenes;

pub(crate) struct Host;

impl thinoda_app::ios_bridge::Host for Host {
    fn write_pasteboard(&self, text: &str, html: Option<&str>) -> Result<(), String> {
        pasteboard::write(main_thread()?, text, html);
        Ok(())
    }

    fn read_pasteboard(&self) -> Result<(String, Option<String>), String> {
        pasteboard::read(main_thread()?)
    }

    fn open(&self, purpose: Purpose, extensions: &[&str], multiple: bool) -> Result<(), String> {
        document_picker::open(main_thread()?, purpose, extensions, multiple)
    }

    fn export(&self, path: &Path) -> Result<(), String> {
        document_picker::export(main_thread()?, path)
    }

    fn resolve_bookmark(&self, bookmark: &[u8]) -> Result<(PathBuf, Option<Vec<u8>>), String> {
        in_place::resolve(bookmark)
    }

    fn supports_multiple_windows(&self) -> bool {
        main_thread().is_ok_and(scenes::supports_multiple)
    }

    fn request_window(&self) -> Result<(), String> {
        scenes::request(main_thread()?)
    }

    fn scene_window(&self, scene: &str) -> SceneWindow {
        main_thread().map_or(SceneWindow::Missing, |mtm| scenes::window_state(mtm, scene))
    }

    fn set_window_document(&self, scene: &str, path: Option<&Path>) {
        if let Ok(mtm) = main_thread() {
            scenes::set_document(mtm, scene, path);
        }
    }

    fn close_window(&self, scene: &str) {
        if let Ok(mtm) = main_thread() {
            scenes::close(mtm, scene);
        }
    }

    fn window_insets(&self, scene: &str) -> Option<egui::epaint::MarginF32> {
        let window = scenes::window(main_thread().ok()?, scene)?;
        Some(crate::safe_area::window_insets(&window))
    }

    fn start_download(&self, path: &Path) -> Result<(), String> {
        icloud::start_download(path)
    }
}

fn main_thread() -> Result<MainThreadMarker, String> {
    MainThreadMarker::new().ok_or_else(|| "UIKit requires the main thread".into())
}

pub(crate) fn key_window(mtm: MainThreadMarker, active_only: bool) -> Option<Retained<UIWindow>> {
    let app = UIApplication::sharedApplication(mtm);
    app.connectedScenes()
        .into_iter()
        .filter_map(|scene| scene.downcast::<UIWindowScene>().ok())
        .find_map(|scene| match scene.activationState() {
            UISceneActivationState::ForegroundActive => scene.keyWindow(),
            UISceneActivationState::ForegroundInactive if !active_only => scene.keyWindow(),
            _ => None,
        })
}
