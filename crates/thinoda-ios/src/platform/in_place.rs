//! Files opened in place: security-scoped access, bookmarks and coordinated
//! writes. Access is held until the process exits because the document stays
//! editable while its tab is open.

use std::{
    cell::RefCell,
    io,
    path::{Path, PathBuf},
    ptr::NonNull,
    sync::Arc,
};

use block2::StackBlock;
use objc2::{AnyThread, rc::Retained, runtime::Bool};
use objc2_foundation::{
    NSData, NSError, NSFileCoordinator, NSFileCoordinatorWritingOptions, NSURL,
    NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions,
};

pub(crate) fn install() {
    match thinoda_platform::Paths::new() {
        Ok(paths) => thinoda_platform::fs::external::install(
            Arc::new(coordinate_write),
            paths.data_dir.join("in-place-backups"),
        ),
        Err(error) => log::warn!("Files cannot be edited in place: {error}"),
    }
}

/// Starts access to a URL picked in Files and returns its bookmark.
pub(super) fn grant(url: &NSURL) -> Result<Vec<u8>, String> {
    start_access(url);
    url.bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
        NSURLBookmarkCreationOptions::empty(),
        None,
        None,
    )
    .map(|data| data.to_vec())
    .map_err(describe)
}

pub(super) fn resolve(bookmark: &[u8]) -> Result<(PathBuf, Option<Vec<u8>>), String> {
    let data = NSData::with_bytes(bookmark);
    let mut stale = Bool::NO;
    // SAFETY: `stale` is a valid out-pointer for the duration of the call.
    let url = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            &data,
            NSURLBookmarkResolutionOptions::WithoutUI,
            None,
            &mut stale,
        )
    }
    .map_err(describe)?;
    let path = url
        .to_file_path()
        .ok_or("the bookmark does not name a file")?;
    if !stale.as_bool() {
        start_access(&url);
        return Ok((path, None));
    }
    match grant(&url) {
        Ok(refreshed) => Ok((path, Some(refreshed))),
        Err(error) => {
            log::warn!(
                "Could not refresh the bookmark of {}: {error}",
                path.display()
            );
            Ok((path, None))
        }
    }
}

fn start_access(url: &NSURL) {
    // SAFETY: the matching stop is process exit (see the module comment).
    // URLs that need no scope, such as files in the app container, return false.
    unsafe { url.startAccessingSecurityScopedResource() };
}

fn coordinate_write(path: &Path, write: &mut dyn FnMut(&Path) -> io::Result<()>) -> io::Result<()> {
    let url = NSURL::from_file_path(path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid file path"))?;
    let coordinator = NSFileCoordinator::initWithFilePresenter(NSFileCoordinator::alloc(), None);
    let write = RefCell::new(write);
    let outcome = RefCell::new(None);
    let accessor = StackBlock::new(|granted: NonNull<NSURL>| {
        // SAFETY: the coordinator passes a valid URL for the accessor's duration.
        let granted = unsafe { granted.as_ref() };
        let result = match granted.to_file_path() {
            Some(target) => (*write.borrow_mut())(&target),
            None => Err(io::Error::other("file coordination granted a non-file URL")),
        };
        outcome.replace(Some(result));
    });
    let mut error = None;
    coordinator.coordinateWritingItemAtURL_options_error_byAccessor(
        &url,
        NSFileCoordinatorWritingOptions::ForReplacing,
        Some(&mut error),
        &accessor,
    );
    if let Some(error) = error {
        return Err(io::Error::other(describe(error)));
    }
    outcome
        .into_inner()
        .unwrap_or_else(|| Err(io::Error::other("file coordination did not run the writer")))
}

fn describe(error: Retained<NSError>) -> String {
    error.localizedDescription().to_string()
}
