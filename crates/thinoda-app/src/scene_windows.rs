//! iPadOS document windows. Each document window is an egui viewport whose
//! UIWindow lives in its own UIKit window scene.
//!
//! winit attaches a new UIWindow to a connected scene that has no window yet.
//! Several such scenes can exist at once (state restoration), so a viewport
//! is bound to whichever scene its window actually landed in. Only one
//! viewport waits for its window at a time, which keeps that binding exact.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
};

use egui::{Context, ViewportId};
use thinoda_core::templates;

use super::ThinodaApp;
use crate::ios_bridge::{Host, Restore, SceneEvent, SceneWindow};

#[derive(Default)]
pub(crate) struct SceneWindows {
    /// Documents moved to a window that UIKit has not connected yet.
    pending: VecDeque<String>,
    /// Connected scenes without a document window. The restore is `None`
    /// once it has been handed to the waiting viewport.
    unbound: Vec<(String, Option<Restore>)>,
    waiting: Option<ViewportId>,
    bound: HashMap<String, Bound>,
    next_viewport: u64,
}

struct Bound {
    viewport: ViewportId,
    /// The document path last recorded for restoration; `None` until recorded.
    recorded: Option<Option<PathBuf>>,
}

impl SceneWindows {
    pub(crate) fn scene_of(&self, viewport: ViewportId) -> Option<&str> {
        self.bound
            .iter()
            .find(|(_, bound)| bound.viewport == viewport)
            .map(|(scene, _)| scene.as_str())
    }
}

impl ThinodaApp {
    /// Moves the active document into a new iPadOS window.
    pub(crate) fn request_scene_window(&mut self, host: &dyn Host) -> Result<(), String> {
        let Some(key) = self.doc().map(|doc| doc.key.clone()) else {
            return Ok(());
        };
        if self.document_windows.contains_key(&key) || self.scene_windows.pending.contains(&key) {
            return Ok(());
        }
        host.request_window()?;
        self.scene_windows.pending.push_back(key);
        Ok(())
    }

    pub(crate) fn update_scene_windows(
        &mut self,
        ctx: &Context,
        host: &dyn Host,
        events: Vec<SceneEvent>,
    ) {
        for event in events {
            match event {
                SceneEvent::Connected { scene, restore } => {
                    let windows = &mut self.scene_windows;
                    if !windows.bound.contains_key(&scene)
                        && !windows.unbound.iter().any(|(known, _)| *known == scene)
                    {
                        windows.unbound.push((scene, Some(restore)));
                    }
                }
                SceneEvent::Disconnected { scene } => {
                    self.scene_windows
                        .unbound
                        .retain(|(known, _)| *known != scene);
                    if let Some(bound) = self.scene_windows.bound.remove(&scene) {
                        self.release_document_window(ctx, bound.viewport);
                    }
                }
            }
        }
        self.scene_windows
            .unbound
            .retain(|(scene, _)| host.scene_window(scene) != SceneWindow::Missing);
        if let Some(viewport) = self.scene_windows.waiting {
            self.bind_waiting_window(host, viewport);
        }
        if self.scene_windows.waiting.is_none() {
            self.start_scene_window(ctx, host);
        }
        self.record_scene_windows(host);
    }

    fn bind_waiting_window(&mut self, host: &dyn Host, viewport: ViewportId) {
        let windows = &mut self.scene_windows;
        if let Some(index) = windows
            .unbound
            .iter()
            .position(|(scene, _)| host.scene_window(scene) == SceneWindow::Attached)
        {
            let (scene, restore) = windows.unbound.remove(index);
            // The window landed in another unbound scene than the one whose
            // restore it shows; that scene inherits the unused restore.
            if let Some(restore) = restore
                && let Some(slot) = windows.unbound.iter_mut().find(|(_, slot)| slot.is_none())
            {
                slot.1 = Some(restore);
            }
            windows.waiting = None;
            windows.bound.insert(
                scene,
                Bound {
                    viewport,
                    recorded: None,
                },
            );
        } else if windows.unbound.is_empty() {
            // Every candidate scene disconnected before the window attached.
            windows.waiting = None;
            self.return_document_window_to_root(viewport);
        }
    }

    fn start_scene_window(&mut self, ctx: &Context, host: &dyn Host) {
        // A scene that already shows a window belongs to the main window.
        self.scene_windows
            .unbound
            .retain(|(scene, _)| host.scene_window(scene) != SceneWindow::Attached);
        while let Some(index) = self
            .scene_windows
            .unbound
            .iter()
            .position(|(_, restore)| restore.is_some())
        {
            let scene = self.scene_windows.unbound[index].0.clone();
            let restore = self.scene_windows.unbound[index].1.take();
            let key = match restore {
                Some(Restore::Fresh) => Some(self.fresh_scene_document()),
                Some(Restore::Path(path)) => self.restored_scene_document(&path),
                Some(Restore::Empty) | None => None,
            };
            let Some(key) = key else {
                self.scene_windows.unbound.remove(index);
                host.close_window(&scene);
                continue;
            };
            let windows = &mut self.scene_windows;
            let viewport =
                ViewportId::from_hash_of(("thinoda-scene-window", windows.next_viewport));
            windows.next_viewport += 1;
            windows.waiting = Some(viewport);
            self.assign_document_window(&key, viewport);
            self.activate_document_window(ViewportId::ROOT);
            ctx.request_repaint();
            return;
        }
    }

    fn fresh_scene_document(&mut self) -> String {
        while let Some(key) = self.scene_windows.pending.pop_front() {
            if self.docs.iter().any(|doc| doc.key == key)
                && !self.document_windows.contains_key(&key)
            {
                return key;
            }
        }
        let viewport = std::mem::replace(&mut self.current_viewport, ViewportId::ROOT);
        self.new_doc(templates::instantiate("mind-map"));
        self.current_viewport = viewport;
        self.docs[self.active].key.clone()
    }

    fn restored_scene_document(&mut self, path: &std::path::Path) -> Option<String> {
        #[cfg(target_os = "ios")]
        let path = &crate::ios_bridge::files::prepare_open(path)?;
        let viewport = std::mem::replace(&mut self.current_viewport, ViewportId::ROOT);
        self.open_path(path);
        self.current_viewport = viewport;
        self.docs
            .iter()
            .find(|doc| doc.path.as_deref() == Some(path))
            .map(|doc| doc.key.clone())
    }

    fn record_scene_windows(&mut self, host: &dyn Host) {
        let mut closed = Vec::new();
        for (scene, bound) in &mut self.scene_windows.bound {
            let docs: Vec<_> = self
                .docs
                .iter()
                .filter(|doc| self.document_windows.get(&doc.key) == Some(&bound.viewport))
                .collect();
            if docs.is_empty() {
                closed.push(scene.clone());
                continue;
            }
            let active = self
                .window_active_documents
                .get(&bound.viewport)
                .and_then(|key| docs.iter().find(|doc| &doc.key == key))
                .unwrap_or(&docs[0]);
            if bound.recorded.as_ref() != Some(&active.path) {
                host.set_window_document(scene, active.path.as_deref());
                bound.recorded = Some(active.path.clone());
            }
        }
        for scene in closed {
            self.scene_windows.bound.remove(&scene);
            host.close_window(&scene);
        }
    }

    /// Returns a document window whose scene UIKit disconnected. Unlike a
    /// close request this cannot be cancelled.
    fn release_document_window(&mut self, ctx: &Context, viewport: ViewportId) {
        for doc in &mut self.docs {
            if self.document_windows.get(&doc.key) == Some(&viewport) {
                if let Err(error) = doc.flush_inspector_edit(ctx) {
                    log::warn!("inspector commit before window scene disconnect: {error}");
                    self.toasts.error(error);
                }
                doc.view.commit_edit(&mut doc.doc);
            }
        }
        self.return_window_viewports(viewport);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        collections::{HashMap, HashSet},
        path::{Path, PathBuf},
    };

    use super::*;
    use crate::files::Purpose;

    #[derive(Default)]
    struct FakeHost {
        attached: RefCell<HashSet<String>>,
        connected: RefCell<HashSet<String>>,
        requests: RefCell<usize>,
        closed: RefCell<Vec<String>>,
        recorded: RefCell<HashMap<String, Option<PathBuf>>>,
    }

    impl FakeHost {
        fn connect(&self, scene: &str) {
            self.connected.borrow_mut().insert(scene.into());
        }
        fn attach(&self, scene: &str) {
            self.attached.borrow_mut().insert(scene.into());
        }
    }

    impl Host for FakeHost {
        fn write_pasteboard(&self, _: &str, _: Option<&str>) -> Result<(), String> {
            Ok(())
        }
        fn read_pasteboard(&self) -> Result<(String, Option<String>), String> {
            Ok((String::new(), None))
        }
        fn open(&self, _: Purpose, _: &[&str], _: bool) -> Result<(), String> {
            Ok(())
        }
        fn export(&self, _: &Path) -> Result<(), String> {
            Ok(())
        }
        fn resolve_bookmark(&self, _: &[u8]) -> Result<(PathBuf, Option<Vec<u8>>), String> {
            Err("unused".into())
        }
        fn supports_multiple_windows(&self) -> bool {
            true
        }
        fn request_window(&self) -> Result<(), String> {
            *self.requests.borrow_mut() += 1;
            Ok(())
        }
        fn scene_window(&self, scene: &str) -> SceneWindow {
            if self.attached.borrow().contains(scene) {
                SceneWindow::Attached
            } else if self.connected.borrow().contains(scene) {
                SceneWindow::Empty
            } else {
                SceneWindow::Missing
            }
        }
        fn set_window_document(&self, scene: &str, path: Option<&Path>) {
            self.recorded
                .borrow_mut()
                .insert(scene.into(), path.map(Path::to_path_buf));
        }
        fn close_window(&self, scene: &str) {
            self.closed.borrow_mut().push(scene.into());
            self.connected.borrow_mut().remove(scene);
            self.attached.borrow_mut().remove(scene);
        }
    }

    fn connected(scene: &str, restore: Restore) -> SceneEvent {
        SceneEvent::Connected {
            scene: scene.into(),
            restore,
        }
    }

    #[test]
    fn the_main_window_scene_is_never_given_a_document() {
        let ctx = Context::default();
        let host = FakeHost::default();
        let mut app = ThinodaApp::headless();
        host.connect("main");
        host.attach("main");
        app.update_scene_windows(&ctx, &host, vec![connected("main", Restore::Fresh)]);
        assert!(app.document_windows.is_empty());
        assert!(app.scene_windows.waiting.is_none());
        assert!(host.closed.borrow().is_empty());
    }

    #[test]
    fn a_requested_window_shows_the_moved_document_and_closes_with_it() {
        let ctx = Context::default();
        let host = FakeHost::default();
        let mut app = ThinodaApp::headless();
        let key = app.doc().unwrap().key.clone();
        app.request_scene_window(&host).unwrap();
        assert_eq!(*host.requests.borrow(), 1);
        app.request_scene_window(&host).unwrap();
        assert_eq!(*host.requests.borrow(), 1, "one request per document");

        host.connect("second");
        app.update_scene_windows(&ctx, &host, vec![connected("second", Restore::Fresh)]);
        let viewport = app.document_windows[&key];
        assert_eq!(app.scene_windows.waiting, Some(viewport));
        assert_eq!(app.docs.len(), 1, "the moved document is not duplicated");

        host.attach("second");
        app.update_scene_windows(&ctx, &host, Vec::new());
        assert_eq!(app.scene_windows.scene_of(viewport), Some("second"));
        assert_eq!(host.recorded.borrow().get("second"), Some(&None));

        app.return_document_window_to_root(viewport);
        app.update_scene_windows(&ctx, &host, Vec::new());
        assert_eq!(*host.closed.borrow(), vec!["second".to_owned()]);
        assert!(app.scene_windows.bound.is_empty());
    }

    #[test]
    fn a_new_scene_without_a_request_opens_a_new_map() {
        let ctx = Context::default();
        let host = FakeHost::default();
        let mut app = ThinodaApp::headless();
        let original = app.doc().unwrap().key.clone();
        host.connect("new");
        app.update_scene_windows(&ctx, &host, vec![connected("new", Restore::Fresh)]);
        assert_eq!(app.docs.len(), 2);
        assert!(!app.document_windows.contains_key(&original));
        assert_eq!(app.visible_document_indices(ViewportId::ROOT).len(), 1);
    }

    #[test]
    fn restored_windows_bind_to_the_scene_their_window_attached_to() {
        let ctx = Context::default();
        let host = FakeHost::default();
        let mut app = ThinodaApp::headless();
        host.connect("a");
        host.connect("b");
        host.connect("unsaved");
        app.update_scene_windows(
            &ctx,
            &host,
            vec![
                connected("unsaved", Restore::Empty),
                connected("a", Restore::Fresh),
                connected("b", Restore::Fresh),
            ],
        );
        assert_eq!(*host.closed.borrow(), vec!["unsaved".to_owned()]);
        let first = app.scene_windows.waiting.unwrap();

        // UIKit picked "b" although the window was created for "a".
        host.attach("b");
        app.update_scene_windows(&ctx, &host, Vec::new());
        assert_eq!(app.scene_windows.scene_of(first), Some("b"));
        let second = app.scene_windows.waiting.unwrap();
        assert_ne!(first, second);

        host.attach("a");
        app.update_scene_windows(&ctx, &host, Vec::new());
        assert_eq!(app.scene_windows.scene_of(second), Some("a"));
        assert!(app.scene_windows.unbound.is_empty());
        assert_eq!(app.docs.len(), 3);
    }

    #[test]
    fn a_disconnected_scene_returns_its_documents_to_the_main_window() {
        let ctx = Context::default();
        let host = FakeHost::default();
        let mut app = ThinodaApp::headless();
        let key = app.doc().unwrap().key.clone();
        app.request_scene_window(&host).unwrap();
        host.connect("second");
        app.update_scene_windows(&ctx, &host, vec![connected("second", Restore::Fresh)]);
        host.attach("second");
        app.update_scene_windows(&ctx, &host, Vec::new());

        app.update_scene_windows(
            &ctx,
            &host,
            vec![SceneEvent::Disconnected {
                scene: "second".into(),
            }],
        );
        assert!(!app.document_windows.contains_key(&key));
        assert_eq!(app.visible_document_indices(ViewportId::ROOT), vec![0]);
        assert!(host.closed.borrow().is_empty(), "UIKit already closed it");
    }

    #[test]
    fn a_window_whose_scenes_vanish_before_attaching_returns_to_the_main_window() {
        let ctx = Context::default();
        let host = FakeHost::default();
        let mut app = ThinodaApp::headless();
        let key = app.doc().unwrap().key.clone();
        app.request_scene_window(&host).unwrap();
        host.connect("second");
        app.update_scene_windows(&ctx, &host, vec![connected("second", Restore::Fresh)]);
        assert!(app.document_windows.contains_key(&key));

        host.connected.borrow_mut().clear();
        app.update_scene_windows(&ctx, &host, Vec::new());
        assert!(!app.document_windows.contains_key(&key));
        assert!(app.scene_windows.waiting.is_none());
    }
}
