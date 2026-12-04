//! Main-thread hooks implemented by the UIKit host.

use std::path::Path;
#[cfg(target_os = "ios")]
use std::path::PathBuf;

use crate::files::Purpose;

pub trait Host {
    fn write_pasteboard(&self, text: &str, html: Option<&str>) -> Result<(), String>;
    fn read_pasteboard(&self) -> Result<(String, Option<String>), String>;
    fn open(&self, purpose: Purpose, extensions: &[&str], multiple: bool) -> Result<(), String>;
    fn export(&self, path: &Path) -> Result<(), String>;
    /// Resolves a Files bookmark and starts access to its file. Returns the
    /// file's current path and, when the bookmark was stale, a fresh one.
    fn resolve_bookmark(
        &self,
        bookmark: &[u8],
    ) -> Result<(std::path::PathBuf, Option<Vec<u8>>), String>;

    /// True where UIKit can show several windows of the app (iPadOS).
    fn supports_multiple_windows(&self) -> bool {
        false
    }
    /// Asks UIKit for a new window scene, reported later by `scene_connected`.
    fn request_window(&self) -> Result<(), String> {
        Err("multiple windows are unavailable".into())
    }
    fn scene_window(&self, _scene: &str) -> SceneWindow {
        SceneWindow::Missing
    }
    /// Records the document a scene shows so iPadOS can restore the window.
    fn set_window_document(&self, _scene: &str, _path: Option<&Path>) {}
    /// Dismisses a scene whose document window is gone.
    fn close_window(&self, _scene: &str) {}
    /// Safe-area insets of the scene's window, in UIKit points.
    fn window_insets(&self, _scene: &str) -> Option<egui::epaint::MarginF32> {
        None
    }
    /// Starts downloading an evicted iCloud file in the background and reports
    /// the result through `icloud_download_finished`.
    fn start_download(&self, _path: &Path) -> Result<(), String> {
        Err("iCloud Drive is unavailable".into())
    }
}

/// Whether a connected scene already shows a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneWindow {
    Missing,
    Empty,
    Attached,
}

/// What a newly connected scene should show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Restore {
    /// A new scene: the next requested document, or a new mind map.
    Fresh,
    /// A restored document window.
    Path(std::path::PathBuf),
    /// A restored window whose document was never saved; recovery owns it.
    Empty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneEvent {
    Connected { scene: String, restore: Restore },
    Disconnected { scene: String },
}

#[cfg(target_os = "ios")]
thread_local! {
    static SCENE_EVENTS: std::cell::RefCell<Vec<SceneEvent>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Queues a UIKit scene connection for the app's next frame.
#[cfg(target_os = "ios")]
pub fn scene_connected(scene: String, restore: Restore) {
    push_scene_event(SceneEvent::Connected { scene, restore });
}

#[cfg(target_os = "ios")]
pub fn scene_disconnected(scene: String) {
    push_scene_event(SceneEvent::Disconnected { scene });
}

#[cfg(target_os = "ios")]
fn push_scene_event(event: SceneEvent) {
    SCENE_EVENTS.with(|events| events.borrow_mut().push(event));
    files::request_repaint();
}

#[cfg(target_os = "ios")]
pub(crate) fn take_scene_events() -> Vec<SceneEvent> {
    SCENE_EVENTS.with(std::cell::RefCell::take)
}

#[cfg(any(target_os = "ios", test))]
pub(crate) mod files;

#[cfg(target_os = "ios")]
thread_local! {
    static HOST: std::cell::OnceCell<Box<dyn Host>> = const { std::cell::OnceCell::new() };
}

#[cfg(target_os = "ios")]
pub fn install(host: Box<dyn Host>) -> Result<(), &'static str> {
    HOST.with(|slot| slot.set(host).map_err(|_| "iOS host is already installed"))
}

#[cfg(target_os = "ios")]
pub(crate) fn with_host<T>(f: impl FnOnce(&dyn Host) -> Result<T, String>) -> Result<T, String> {
    HOST.with(|slot| f(slot.get().ok_or("iOS host is not installed")?.as_ref()))
}

#[cfg(target_os = "ios")]
pub fn finish_pick(purpose: Purpose, paths: Vec<PathBuf>, errors: Vec<String>) {
    files::finish_pick(purpose, paths, errors);
}

/// Delivers files picked for opening in place, each with the bookmark that
/// restores access after relaunch (`None` when Files refused one).
#[cfg(target_os = "ios")]
pub fn finish_open_in_place(picks: Vec<(PathBuf, Option<Vec<u8>>)>, errors: Vec<String>) {
    files::finish_open_in_place(picks, errors);
}

/// Call after the in-place coordinator is installed, before recents are shown.
#[cfg(target_os = "ios")]
pub fn restore_known_files() {
    files::restore_known();
}

/// The app's iCloud Drive `Documents` folder, or `None` when iCloud is
/// unavailable. May be called from any thread.
#[cfg(target_os = "ios")]
pub fn set_icloud_documents(dir: Option<PathBuf>) {
    files::set_icloud_documents(dir);
}

/// Reports a download started by `Host::start_download`. May be called from
/// any thread.
#[cfg(target_os = "ios")]
pub fn icloud_download_finished(path: PathBuf, result: Result<(), String>) {
    files::download_finished(path, result);
}
