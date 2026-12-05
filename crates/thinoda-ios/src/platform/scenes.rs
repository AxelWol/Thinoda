//! UIKit window scenes for iPadOS document windows. The app decides what each
//! scene shows; this module reports scenes, persists their document for state
//! restoration and keeps the main window attached to a scene.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    ptr::NonNull,
};

use block2::RcBlock;
use objc2::{
    rc::{Retained, Weak},
    runtime::{AnyObject, ProtocolObject},
};
use objc2_foundation::{
    MainThreadMarker, NSDictionary, NSError, NSNotification, NSNotificationCenter,
    NSObjectProtocol, NSOperationQueue, NSString, ns_string,
};
use objc2_ui_kit::{
    UIApplication, UISceneDidDisconnectNotification, UISceneSession,
    UISceneSessionActivationRequest, UISceneWillConnectNotification, UIView, UIWindow,
    UIWindowScene,
};
use thinoda_app::ios_bridge::{Restore, SceneWindow};

thread_local! {
    static ROOT: RefCell<Option<Weak<UIWindow>>> = const { RefCell::new(None) };
    static OBSERVERS: RefCell<Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>> =
        const { RefCell::new(Vec::new()) };
}

pub(crate) fn install() {
    let center = NSNotificationCenter::defaultCenter();
    let queue = NSOperationQueue::mainQueue();
    let connected = RcBlock::new(|note: NonNull<NSNotification>| {
        if let Some(scene) = window_scene(unsafe { note.as_ref() }) {
            scene_connected(&scene);
        }
    });
    let disconnected = RcBlock::new(|note: NonNull<NSNotification>| {
        if let Some(scene) = window_scene(unsafe { note.as_ref() }) {
            thinoda_app::ios_bridge::scene_disconnected(identifier(&scene.session()));
        }
    });
    // SAFETY: The observers run on the main queue, where every Thinoda UIKit
    // call and the app's thread-local scene queue live.
    let observers = unsafe {
        [
            center.addObserverForName_object_queue_usingBlock(
                Some(UISceneWillConnectNotification),
                None,
                Some(&queue),
                &connected,
            ),
            center.addObserverForName_object_queue_usingBlock(
                Some(UISceneDidDisconnectNotification),
                None,
                Some(&queue),
                &disconnected,
            ),
        ]
    };
    OBSERVERS.with(|slot| slot.borrow_mut().extend(observers));
}

fn window_scene(note: &NSNotification) -> Option<Retained<UIWindowScene>> {
    note.object()?.downcast::<UIWindowScene>().ok()
}

fn identifier(session: &UISceneSession) -> String {
    session.persistentIdentifier().to_string()
}

fn scene_connected(scene: &UIWindowScene) {
    // The user can close the main window's scene while document windows stay
    // open. The next scene then shows the main window again.
    if let Some(root) = root_window()
        && root.windowScene().is_none()
    {
        root.setWindowScene(Some(scene));
        root.makeKeyAndVisible();
        return;
    }
    let session = scene.session();
    thinoda_app::ios_bridge::scene_connected(identifier(&session), restore(&session));
}

/// Records the main window from eframe's root viewport handle.
pub(crate) fn note_root(frame: &eframe::Frame) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    if root_window().is_some() {
        return;
    }
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::UiKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: winit's UiKit handle points at the root viewport's live UIView.
    let view: &UIView = unsafe { handle.ui_view.cast().as_ref() };
    if let Some(window) = view.window() {
        ROOT.with(|slot| slot.replace(Some(Weak::from_retained(&window))));
    }
}

pub(crate) fn root_window() -> Option<Retained<UIWindow>> {
    ROOT.with(|slot| slot.borrow().as_ref().and_then(Weak::load))
}

fn connected_scene(mtm: MainThreadMarker, id: &str) -> Option<Retained<UIWindowScene>> {
    UIApplication::sharedApplication(mtm)
        .connectedScenes()
        .into_iter()
        .filter_map(|scene| scene.downcast::<UIWindowScene>().ok())
        .find(|scene| identifier(&scene.session()) == id)
}

fn open_session(mtm: MainThreadMarker, id: &str) -> Option<Retained<UISceneSession>> {
    UIApplication::sharedApplication(mtm)
        .openSessions()
        .into_iter()
        .find(|session| identifier(session) == id)
}

pub(crate) fn supports_multiple(mtm: MainThreadMarker) -> bool {
    UIApplication::sharedApplication(mtm).supportsMultipleScenes()
}

pub(crate) fn request(mtm: MainThreadMarker) -> Result<(), String> {
    if !supports_multiple(mtm) {
        return Err("multiple windows are unavailable".into());
    }
    let error = RcBlock::new(|error: NonNull<NSError>| {
        log::warn!("window scene request failed: {}", unsafe { error.as_ref() });
    });
    UIApplication::sharedApplication(mtm).activateSceneSessionForRequest_errorHandler(
        &UISceneSessionActivationRequest::request(),
        Some(&error),
    );
    Ok(())
}

pub(crate) fn window_state(mtm: MainThreadMarker, id: &str) -> SceneWindow {
    match connected_scene(mtm, id) {
        None => SceneWindow::Missing,
        Some(scene) if scene.windows().is_empty() => SceneWindow::Empty,
        Some(_) => SceneWindow::Attached,
    }
}

pub(crate) fn window(mtm: MainThreadMarker, id: &str) -> Option<Retained<UIWindow>> {
    connected_scene(mtm, id)?.windows().firstObject()
}

pub(crate) fn close(mtm: MainThreadMarker, id: &str) {
    if let Some(session) = open_session(mtm, id) {
        UIApplication::sharedApplication(mtm)
            .requestSceneSessionDestruction_options_errorHandler(&session, None, None);
    }
}

fn window_key() -> &'static NSString {
    ns_string!("thinoda.window")
}

fn path_key() -> &'static NSString {
    ns_string!("thinoda.path")
}

pub(crate) fn set_document(mtm: MainThreadMarker, id: &str, path: Option<&Path>) {
    let Some(session) = open_session(mtm, id) else {
        return;
    };
    let marker = NSString::from_str("1");
    let stored = path.map(|path| NSString::from_str(&encode(path, home().as_deref())));
    let mut keys = vec![window_key()];
    let mut values: Vec<&AnyObject> = vec![&marker];
    if let Some(stored) = &stored {
        keys.push(path_key());
        values.push(stored);
    }
    let info = NSDictionary::from_slices(&keys, &values);
    // SAFETY: The dictionary holds only property-list strings.
    unsafe { session.setUserInfo(Some(&info)) };
}

fn restore(session: &UISceneSession) -> Restore {
    let Some(info) = session.userInfo() else {
        return Restore::Fresh;
    };
    if info.objectForKey(window_key()).is_none() {
        return Restore::Fresh;
    }
    let path = info
        .objectForKey(path_key())
        .and_then(|value| value.downcast::<NSString>().ok())
        .map(|value| decode(&value.to_string(), home().as_deref()));
    path.map_or(Restore::Empty, Restore::Path)
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// App updates can move the container, so its files are stored relative to it.
fn encode(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(relative) => format!("~/{}", relative.display()),
        None => path.display().to_string(),
    }
}

fn decode(stored: &str, home: Option<&Path>) -> PathBuf {
    match (stored.strip_prefix("~/"), home) {
        (Some(relative), Some(home)) => home.join(relative),
        _ => PathBuf::from(stored),
    }
}
