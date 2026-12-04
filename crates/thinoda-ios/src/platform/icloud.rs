//! iCloud Drive documents. The app's ubiquity container is resolved off the
//! main thread, as Apple requires, and evicted files are downloaded through a
//! coordinated read before they open.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    ptr::NonNull,
};

use block2::StackBlock;
use objc2::AnyThread;
use objc2_foundation::{
    NSFileCoordinator, NSFileCoordinatorReadingOptions, NSFileManager, NSString, NSURL,
};

/// Must match the entitlements and `NSUbiquitousContainers` in Info.plist.
const CONTAINER: &str = "iCloud.io.github.axelwol.thinoda";

pub(crate) fn install() {
    let spawned = std::thread::Builder::new()
        .name("thinoda-icloud".into())
        .spawn(|| thinoda_app::ios_bridge::set_icloud_documents(resolve()));
    if let Err(error) = spawned {
        log::warn!("Could not look up iCloud Drive: {error}");
    }
}

/// The container's `Documents` folder, which Files shows as iCloud Drive ›
/// Thinoda. `None` without an iCloud account or the iCloud entitlement, for
/// example in unsigned simulator builds.
fn resolve() -> Option<PathBuf> {
    let manager = NSFileManager::defaultManager();
    if manager.ubiquityIdentityToken().is_none() {
        log::info!("iCloud Drive is unavailable: no iCloud account");
        return None;
    }
    let container = NSString::from_str(CONTAINER);
    let Some(url) = manager.URLForUbiquityContainerIdentifier(Some(&container)) else {
        log::warn!("iCloud Drive is unavailable: no container {CONTAINER}");
        return None;
    };
    let documents = url.to_file_path()?.join("Documents");
    match std::fs::create_dir_all(&documents) {
        Ok(()) => Some(documents),
        Err(error) => {
            log::warn!(
                "iCloud Drive is unavailable: {}: {error}",
                documents.display()
            );
            None
        }
    }
}

pub(crate) fn start_download(path: &Path) -> Result<(), String> {
    let path = path.to_path_buf();
    std::thread::Builder::new()
        .name("thinoda-icloud-download".into())
        .spawn(move || {
            let result = download(&path);
            thinoda_app::ios_bridge::icloud_download_finished(path, result);
        })
        .map(drop)
        .map_err(|error| error.to_string())
}

/// A coordinated read waits until iCloud has downloaded the file.
fn download(path: &Path) -> Result<(), String> {
    let url = NSURL::from_file_path(path).ok_or("invalid file path")?;
    let coordinator = NSFileCoordinator::initWithFilePresenter(NSFileCoordinator::alloc(), None);
    let present = Cell::new(false);
    let accessor = StackBlock::new(|granted: NonNull<NSURL>| {
        // SAFETY: the coordinator passes a valid URL for the accessor's duration.
        let granted = unsafe { granted.as_ref() };
        present.set(granted.to_file_path().is_some_and(|path| path.is_file()));
    });
    let mut error = None;
    coordinator.coordinateReadingItemAtURL_options_error_byAccessor(
        &url,
        NSFileCoordinatorReadingOptions::empty(),
        Some(&mut error),
        &accessor,
    );
    if let Some(error) = error {
        return Err(error.localizedDescription().to_string());
    }
    if present.get() {
        Ok(())
    } else {
        Err("iCloud Drive did not download the file".into())
    }
}
