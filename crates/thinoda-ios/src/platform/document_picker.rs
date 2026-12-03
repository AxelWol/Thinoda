use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use objc2::{
    DefinedClass, MainThreadOnly, Message, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{UIDocumentPickerDelegate, UIDocumentPickerViewController};
use objc2_uniform_type_identifiers::{UTType, UTTypeData};
use thinoda_app::files::Purpose;

enum Request {
    Open(Purpose),
    Export(PathBuf),
}

struct Ivars {
    request: RefCell<Option<Request>>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UIDocumentPickerDelegate for Delegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            let Some(request) = self.ivars().request.borrow_mut().take() else {
                return;
            };
            match request {
                Request::Open(Purpose::Open) => {
                    let mut picks = Vec::new();
                    let mut errors = Vec::new();
                    for url in urls {
                        let Some(path) = url.to_file_path() else {
                            errors.push("Files returned a non-file URL".into());
                            continue;
                        };
                        let bookmark = super::in_place::grant(&url)
                            .inspect_err(|error| {
                                log::warn!("No lasting access to {}: {error}", path.display());
                            })
                            .ok();
                        picks.push((path, bookmark));
                    }
                    thinoda_app::ios_bridge::finish_open_in_place(picks, errors);
                    #[cfg(all(target_abi = "sim", debug_assertions))]
                    crate::probe::picker_finished("open: completed");
                }
                Request::Open(purpose) => {
                    let mut paths = Vec::new();
                    let mut errors = Vec::new();
                    for url in urls {
                        match url.to_file_path() {
                            Some(path) => paths.push(path),
                            None => errors.push("Files returned a non-file URL".into()),
                        }
                    }
                    thinoda_app::ios_bridge::finish_pick(purpose, paths, errors);
                    #[cfg(all(target_abi = "sim", debug_assertions))]
                    crate::probe::picker_finished("open: completed");
                }
                Request::Export(path) => {
                    remove_export(&path);
                    #[cfg(all(target_abi = "sim", debug_assertions))]
                    crate::probe::picker_finished("export: completed");
                }
            }
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _: &UIDocumentPickerViewController) {
            match self.ivars().request.borrow_mut().take() {
                Some(Request::Export(path)) => {
                    remove_export(&path);
                    #[cfg(all(target_abi = "sim", debug_assertions))]
                    crate::probe::picker_finished("export: cancelled");
                }
                Some(Request::Open(_)) => {
                    #[cfg(all(target_abi = "sim", debug_assertions))]
                    crate::probe::picker_finished("open: cancelled");
                }
                None => {}
            }
        }
    }
);

thread_local! {
    // UIKit's delegate property is weak. Keep its owner until the picker
    // finishes; the next presentation replaces the now-inactive delegate.
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
}

fn remove_export(path: &Path) {
    if let Err(error) = std::fs::remove_file(path) {
        log::warn!(
            "Could not remove scratch export {}: {error}",
            path.display()
        );
    }
}

pub(super) fn open(
    mtm: MainThreadMarker,
    purpose: Purpose,
    extensions: &[&str],
    multiple: bool,
) -> Result<(), String> {
    let mut types = Vec::new();
    for extension in extensions {
        let extension = extension.rsplit('.').next().unwrap_or(extension);
        if extension == "*" {
            types.clear();
            break;
        }
        if let Some(kind) = UTType::typeWithFilenameExtension(&NSString::from_str(extension))
            && !kind.isDynamic()
        {
            types.push(kind);
        }
    }
    if types.is_empty() || types.len() != extensions.len() {
        // Unknown extensions can produce dynamic UTIs rather than nil. Use
        // file data so provider-assigned types do not hide those projects.
        types.clear();
        // SAFETY: UTTypeData is the SDK's immutable file-data type. Unlike
        // UTTypeItem, it does not offer folders that the importer rejects.
        types.push(unsafe { UTTypeData }.retain());
    }
    // Projects open in place so saves reach the original file; imported
    // content is copied because the app keeps no link to its source.
    let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(
        UIDocumentPickerViewController::alloc(mtm),
        &NSArray::from_retained_slice(&types),
        purpose != Purpose::Open,
    );
    picker.setAllowsMultipleSelection(multiple);
    present(mtm, picker, Request::Open(purpose))
}

pub(super) fn export(mtm: MainThreadMarker, path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("scratch export is not a regular file".into());
    }
    let url = NSURL::from_file_path(path).ok_or("invalid export path")?;
    let picker = UIDocumentPickerViewController::initForExportingURLs_asCopy(
        UIDocumentPickerViewController::alloc(mtm),
        &NSArray::from_slice(&[&*url]),
        true,
    );
    present(mtm, picker, Request::Export(path.to_path_buf()))
}

fn present(
    mtm: MainThreadMarker,
    picker: Retained<UIDocumentPickerViewController>,
    request: Request,
) -> Result<(), String> {
    let window = super::key_window(mtm, true).ok_or("no active application window")?;
    let root = window
        .rootViewController()
        .ok_or("no application view controller")?;
    if root.presentedViewController().is_some() {
        return Err("another system dialog is already open".into());
    }
    let busy = DELEGATE.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|delegate| delegate.ivars().request.borrow().is_some())
    });
    if busy {
        return Err("a Files picker is already open".into());
    }
    let allocated = Delegate::alloc(mtm).set_ivars(Ivars {
        request: RefCell::new(Some(request)),
    });
    // SAFETY: NSObject's initializer has no additional preconditions.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(allocated), init] };
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.with(|slot| slot.replace(Some(delegate)));
    root.presentViewController_animated_completion(&picker, true, None);
    Ok(())
}
