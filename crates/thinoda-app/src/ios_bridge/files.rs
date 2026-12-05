use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

#[cfg(target_os = "ios")]
mod platform {
    use std::{
        cell::RefCell,
        sync::{
            Mutex, MutexGuard, OnceLock, PoisonError,
            atomic::{AtomicBool, Ordering},
        },
    };

    use crate::files::{Picked, Purpose, Target};

    use super::*;

    thread_local! {
        static PICKS: RefCell<Vec<Picked>> = const { RefCell::new(Vec::new()) };
        static CONTEXT: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
    }

    /// The app's iCloud Drive `Documents` folder, once the host resolved it.
    static ICLOUD: Mutex<Option<PathBuf>> = Mutex::new(None);
    static PREFER_ICLOUD: AtomicBool = AtomicBool::new(true);
    static DOWNLOADS: Mutex<Downloads> = Mutex::new(Downloads {
        pending: Vec::new(),
        done: Vec::new(),
    });
    /// Repaints from the host's background threads.
    static SHARED_CONTEXT: OnceLock<egui::Context> = OnceLock::new();

    struct Downloads {
        pending: Vec<PathBuf>,
        done: Vec<(PathBuf, Result<(), String>)>,
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn documents() -> io::Result<PathBuf> {
        let home = std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "app container is unavailable"))?;
        Ok(PathBuf::from(home).join("Documents"))
    }

    fn exports() -> PathBuf {
        std::env::temp_dir().join("ThinodaExports")
    }

    pub(crate) fn set_context(ctx: &egui::Context) {
        CONTEXT.with(|slot| slot.replace(Some(ctx.clone())));
        let _ = SHARED_CONTEXT.set(ctx.clone());
    }

    pub(crate) fn take_picked() -> Vec<Picked> {
        let done = std::mem::take(&mut lock(&DOWNLOADS).done);
        for (path, result) in done {
            match result {
                Ok(()) => queue_picked(Purpose::Open, vec![path], Vec::new()),
                Err(error) => queue_picked(
                    Purpose::Open,
                    Vec::new(),
                    vec![format!("{}: {error}", path.display())],
                ),
            }
        }
        PICKS.with(RefCell::take)
    }

    /// Called by the host, from any thread, once it knows whether iCloud Drive
    /// is available (`None` without an iCloud account or entitlement).
    pub(crate) fn set_icloud_documents(dir: Option<PathBuf>) {
        if let Some(dir) = &dir {
            log::info!("iCloud Drive documents: {}", dir.display());
        }
        *lock(&ICLOUD) = dir;
        restore_known();
        repaint_shared();
    }

    pub(crate) fn icloud_documents() -> Option<PathBuf> {
        lock(&ICLOUD).clone()
    }

    pub(crate) fn set_prefer_icloud(prefer: bool) {
        PREFER_ICLOUD.store(prefer, Ordering::Relaxed);
    }

    /// Called by the host, from any thread, when the download it started for
    /// `path` has finished. The file then opens like a picked file.
    pub(crate) fn download_finished(path: PathBuf, result: Result<(), String>) {
        {
            let mut downloads = lock(&DOWNLOADS);
            downloads.pending.retain(|pending| *pending != path);
            downloads.done.push((path, result));
        }
        repaint_shared();
    }

    fn repaint_shared() {
        if let Some(ctx) = SHARED_CONTEXT.get() {
            ctx.request_repaint();
        }
    }

    /// Starts downloading an evicted iCloud file once; it opens when done.
    fn download(path: &Path) {
        {
            let mut downloads = lock(&DOWNLOADS);
            if downloads.pending.iter().any(|pending| pending == path) {
                return;
            }
            downloads.pending.push(path.to_path_buf());
        }
        if let Err(error) = crate::ios_bridge::with_host(|host| host.start_download(path)) {
            download_finished(path.to_path_buf(), Err(error));
        }
    }

    pub(crate) fn finish_pick(purpose: Purpose, paths: Vec<PathBuf>, mut errors: Vec<String>) {
        let mut ready = Vec::new();
        for path in paths {
            if matches!(purpose, Purpose::Open | Purpose::Import) {
                match documents().and_then(|dir| import_copy(&dir, &path)) {
                    Ok(path) => ready.push(path),
                    Err(error) => errors.push(format!("{}: {error}", path.display())),
                }
            } else {
                ready.push(path);
            }
        }
        queue_picked(purpose, ready, errors);
    }

    /// Files outside the app container are edited where they are: their saves
    /// are coordinated and their bookmarks restore access from recent files.
    /// Without a bookmark the file is copied into Documents as before.
    pub(crate) fn finish_open_in_place(
        picks: Vec<(PathBuf, Option<Vec<u8>>)>,
        mut errors: Vec<String>,
    ) {
        let documents = documents().ok();
        let container = documents.as_deref().map(canonical);
        let mut ready = Vec::new();
        for (path, bookmark) in picks {
            if container
                .as_deref()
                .is_some_and(|dir| canonical(&path).starts_with(dir))
            {
                ready.push(path);
                continue;
            }
            match bookmark {
                Some(bookmark) if thinoda_platform::fs::external::register(&path) => {
                    if let Err(error) =
                        store_dir().and_then(|dir| remember_bookmark(&dir, None, &path, &bookmark))
                    {
                        log::warn!(
                            "Could not keep access to {} for recent files: {error}",
                            path.display()
                        );
                    }
                    ready.push(path);
                }
                _ => {
                    log::warn!(
                        "Copying {} into Documents: Files did not grant lasting access",
                        path.display()
                    );
                    match documents
                        .as_deref()
                        .ok_or_else(|| {
                            io::Error::new(ErrorKind::NotFound, "app container is unavailable")
                        })
                        .and_then(|dir| import_copy(dir, &path))
                    {
                        Ok(path) => ready.push(path),
                        Err(error) => errors.push(format!("{}: {error}", path.display())),
                    }
                }
            }
        }
        queue_picked(Purpose::Open, ready, errors);
    }

    /// Restores access to a file opened in place in an earlier session and
    /// returns its current path, which differs if the file was moved. Returns
    /// `None` while an evicted iCloud file downloads; it opens when done.
    pub(crate) fn prepare_open(path: &Path) -> Option<PathBuf> {
        if let Some(dir) = icloud_documents()
            && is_within(path, &dir)
        {
            if !path.exists() && placeholder_for(path).is_some_and(|stub| stub.exists()) {
                download(path);
                return None;
            }
            thinoda_platform::fs::external::register(path);
            return Some(path.to_path_buf());
        }
        if thinoda_platform::fs::external::is_registered(path) {
            return Some(path.to_path_buf());
        }
        let Ok(dir) = store_dir() else {
            return Some(path.to_path_buf());
        };
        let Some(bookmark) = bookmark_for(&dir, path) else {
            return Some(path.to_path_buf());
        };
        match crate::ios_bridge::with_host(|host| host.resolve_bookmark(&bookmark)) {
            Ok((resolved, refreshed)) => {
                thinoda_platform::fs::external::register(&resolved);
                if resolved != path || refreshed.is_some() {
                    let bookmark = refreshed.unwrap_or(bookmark);
                    if let Err(error) = remember_bookmark(&dir, Some(path), &resolved, &bookmark) {
                        log::warn!(
                            "Could not refresh access to {}: {error}",
                            resolved.display()
                        );
                    }
                }
                Some(resolved)
            }
            Err(error) => {
                log::warn!("Could not restore access to {}: {error}", path.display());
                Some(path.to_path_buf())
            }
        }
    }

    /// Keeps files opened in place in earlier sessions, and iCloud files
    /// evicted from this device, in the recent list although they are hidden
    /// until their bookmark is resolved or they are downloaded again.
    pub(crate) fn restore_known() {
        let mut paths = store_dir()
            .map(|dir| bookmarked_paths(&dir))
            .unwrap_or_default();
        if let Some(dir) = icloud_documents() {
            paths.extend(evicted(&dir, EVICTED_LIMIT));
        }
        thinoda_platform::fs::external::set_restorable(paths);
    }

    fn store_dir() -> io::Result<PathBuf> {
        Ok(thinoda_platform::Paths::new()?.data_dir)
    }

    fn canonical(path: &Path) -> PathBuf {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    }

    fn queue_picked(purpose: Purpose, ready: Vec<PathBuf>, errors: Vec<String>) {
        if ready.is_empty() && errors.is_empty() {
            return;
        }
        PICKS.with(|picks| {
            picks.borrow_mut().push(Picked {
                purpose,
                paths: ready,
                errors,
                image_owner: None,
                image_upload: None,
                dropped_uploads: Vec::new(),
            });
        });
        request_repaint();
    }

    pub(crate) fn request_repaint() {
        CONTEXT.with(|ctx| {
            if let Some(ctx) = ctx.borrow().as_ref() {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn save_target(name: &str, target: Target) -> io::Result<PathBuf> {
        let dir = match target {
            Target::Document => {
                if PREFER_ICLOUD.load(Ordering::Relaxed)
                    && let Some(dir) = icloud_documents()
                {
                    match reserve_target(&dir, name) {
                        Ok(path) => {
                            // Writes to iCloud Drive must be coordinated.
                            thinoda_platform::fs::external::register(&path);
                            return Ok(path);
                        }
                        Err(error) => log::warn!(
                            "Saving on this device: iCloud Drive refused {name}: {error}"
                        ),
                    }
                }
                documents()?
            }
            Target::Download => exports(),
        };
        reserve_target(&dir, name)
    }

    pub(crate) fn deliver(path: &Path) -> Result<(), String> {
        if path.parent().is_some_and(|parent| parent == exports())
            && let Err(error) = crate::ios_bridge::with_host(|host| host.export(path))
        {
            if let Err(cleanup) = fs::remove_file(path) {
                log::warn!(
                    "Could not remove scratch export {}: {cleanup}",
                    path.display()
                );
            }
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(target_os = "ios")]
pub(crate) use platform::*;

fn names_exhausted() -> io::Error {
    io::Error::new(ErrorKind::AlreadyExists, "too many files with this name")
}

/// Evicted iCloud files listed as recent files; a larger folder is not scanned
/// further.
const EVICTED_LIMIT: usize = 512;
/// Folder depth scanned for evicted iCloud files.
const EVICTED_DEPTH: usize = 8;

fn is_within(path: &Path, dir: &Path) -> bool {
    path.starts_with(dir)
        || fs::canonicalize(dir).is_ok_and(|dir| {
            path.starts_with(&dir)
                || path
                    .parent()
                    .and_then(|parent| fs::canonicalize(parent).ok())
                    .is_some_and(|parent| parent.starts_with(&dir))
        })
}

/// The placeholder iCloud leaves in place of an evicted file: `.Name.icloud`.
fn placeholder_for(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    Some(path.with_file_name(format!(".{name}.icloud")))
}

/// The file an iCloud placeholder stands for.
fn placeholder_target(stub: &Path) -> Option<PathBuf> {
    let name = stub.file_name()?.to_str()?;
    let name = name.strip_prefix('.')?.strip_suffix(".icloud")?;
    (!name.is_empty()).then(|| stub.with_file_name(name))
}

/// Files evicted from this device below `dir`, found by their placeholders.
fn evicted(dir: &Path, limit: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![(dir.to_path_buf(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < EVICTED_DEPTH {
                    folders.push((path, depth + 1));
                }
            } else if let Some(target) = placeholder_target(&path) {
                found.push(target);
                if found.len() >= limit {
                    found.sort();
                    return found;
                }
            }
        }
    }
    found.sort();
    found
}

const BOOKMARKS: &str = "in-place-bookmarks.json";
/// Older files opened in place must be picked in Files again.
const BOOKMARK_LIMIT: usize = 64;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Bookmarks {
    files: Vec<Bookmark>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Bookmark {
    path: PathBuf,
    /// Hexadecimal bookmark data.
    data: String,
}

fn load_bookmarks(dir: &Path) -> Bookmarks {
    let path = dir.join(BOOKMARKS);
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            log::warn!("Ignoring unreadable {}: {error}", path.display());
            Bookmarks::default()
        }),
        Err(error) => {
            if error.kind() != ErrorKind::NotFound {
                log::warn!("Could not read {}: {error}", path.display());
            }
            Bookmarks::default()
        }
    }
}

fn bookmarked_paths(dir: &Path) -> Vec<PathBuf> {
    load_bookmarks(dir)
        .files
        .into_iter()
        .map(|entry| entry.path)
        .collect()
}

fn bookmark_for(dir: &Path, path: &Path) -> Option<Vec<u8>> {
    let bookmarks = load_bookmarks(dir);
    let data = &bookmarks
        .files
        .iter()
        .find(|entry| entry.path == path)?
        .data;
    if data.len() % 2 != 0 {
        return None;
    }
    (0..data.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(data.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Stores the newest bookmark for `path`, replacing the entry of `previous`
/// when a moved file was resolved, and drops the oldest entries over the limit.
fn remember_bookmark(
    dir: &Path,
    previous: Option<&Path>,
    path: &Path,
    bookmark: &[u8],
) -> io::Result<()> {
    let mut bookmarks = load_bookmarks(dir);
    bookmarks
        .files
        .retain(|entry| entry.path != path && Some(entry.path.as_path()) != previous);
    bookmarks.files.push(Bookmark {
        path: path.to_path_buf(),
        data: bookmark.iter().map(|byte| format!("{byte:02x}")).collect(),
    });
    let excess = bookmarks.files.len().saturating_sub(BOOKMARK_LIMIT);
    bookmarks.files.drain(..excess);
    let bytes = serde_json::to_vec(&bookmarks).map_err(io::Error::other)?;
    fs::create_dir_all(dir)?;
    thinoda_platform::fs::atomic_write(dir.join(BOOKMARKS), &bytes, false)
}

fn reserve_target(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let names = candidates(name)?;
    fs::create_dir_all(dir)?;
    for name in names {
        let path = dir.join(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(names_exhausted())
}

fn candidates(name: &str) -> io::Result<impl Iterator<Item = String>> {
    let name = thinoda_platform::web::sanitize_file_name(name, "")
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "invalid file name"))?;
    let split = if name.to_ascii_lowercase().ends_with(".drawio.png") {
        name.len() - ".drawio.png".len()
    } else {
        name.rfind('.').filter(|&i| i > 0).unwrap_or(name.len())
    };
    Ok((1..1000).map(move |n| {
        if n == 1 {
            name.clone()
        } else {
            let (stem, extension) = name.split_at(split);
            format!("{stem} ({n}){extension}")
        }
    }))
}

fn import_copy(dir: &Path, path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "invalid file name"))?;
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    thinoda_io::validate_import_size(path, metadata.len())
        .map_err(|error| io::Error::new(ErrorKind::InvalidData, error))?;
    fs::create_dir_all(dir)?;
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    io::copy(&mut fs::File::open(path)?, &mut staged)?;
    for name in candidates(name)? {
        let target = dir.join(name);
        match staged.persist_noclobber(&target) {
            Ok(_) => return Ok(target),
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => staged = error.file,
            Err(error) => return Err(error.error),
        }
    }
    Err(names_exhausted())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_destinations_are_reserved_before_async_writes() {
        let documents = tempfile::tempdir().unwrap();
        let original = documents.path().join("Plan.thinoda");
        fs::write(&original, b"original").unwrap();
        let first = reserve_target(documents.path(), "Plan.thinoda").unwrap();
        let second = reserve_target(documents.path(), "Plan.thinoda").unwrap();
        assert_eq!(first, documents.path().join("Plan (2).thinoda"));
        assert_eq!(second, documents.path().join("Plan (3).thinoda"));
        fs::write(first, b"first").unwrap();
        fs::write(second, b"second").unwrap();
        assert_eq!(fs::read(original).unwrap(), b"original");
        assert!(reserve_target(documents.path(), "").is_err());
    }

    #[test]
    fn files_import_preserves_other_copies_and_compound_extension() {
        let provider = tempfile::tempdir().unwrap();
        let documents = tempfile::tempdir().unwrap();
        let source = provider.path().join("Flow.drawio.png");
        let existing = documents.path().join("Flow.drawio.png");
        fs::write(&source, b"new").unwrap();
        fs::write(&existing, b"old").unwrap();

        let imported = import_copy(documents.path(), &source).unwrap();
        assert_eq!(imported, documents.path().join("Flow (2).drawio.png"));
        assert_eq!(fs::read(imported).unwrap(), b"new");
        assert_eq!(fs::read(existing).unwrap(), b"old");
        assert_eq!(fs::read(source).unwrap(), b"new");
        assert!(import_copy(documents.path(), provider.path()).is_err());
    }

    #[test]
    fn evicted_icloud_files_are_found_by_their_placeholders() {
        let drive = tempfile::tempdir().unwrap();
        let nested = drive.path().join("Projects");
        fs::create_dir(&nested).unwrap();
        fs::write(drive.path().join(".Plan.thinoda.icloud"), b"").unwrap();
        fs::write(nested.join(".Flow.drawio.png.icloud"), b"").unwrap();
        fs::write(drive.path().join("Local.thinoda"), b"").unwrap();
        fs::write(drive.path().join(".icloud"), b"").unwrap();
        fs::write(drive.path().join("..icloud"), b"").unwrap();

        let found = evicted(drive.path(), EVICTED_LIMIT);
        assert_eq!(
            found,
            [
                drive.path().join("Plan.thinoda"),
                nested.join("Flow.drawio.png"),
            ]
        );
        assert_eq!(evicted(drive.path(), 1).len(), 1);

        let plan = drive.path().join("Plan.thinoda");
        let stub = placeholder_for(&plan).unwrap();
        assert!(stub.exists());
        assert_eq!(placeholder_target(&stub), Some(plan.clone()));
        assert!(is_within(&plan, drive.path()));
        assert!(!is_within(
            Path::new("/elsewhere/Plan.thinoda"),
            drive.path()
        ));
    }

    #[test]
    fn in_place_bookmarks_follow_moves_and_stay_bounded() {
        let store = tempfile::tempdir().unwrap();
        let dir = store.path().join("data");
        let plan = Path::new("/provider/Plan.thinoda");
        let moved = Path::new("/provider/Archive/Plan.thinoda");
        assert_eq!(bookmark_for(&dir, plan), None);

        remember_bookmark(&dir, None, plan, &[0, 0xab, 0xff]).unwrap();
        assert_eq!(bookmark_for(&dir, plan), Some(vec![0, 0xab, 0xff]));

        remember_bookmark(&dir, Some(plan), moved, &[1]).unwrap();
        assert_eq!(bookmark_for(&dir, plan), None);
        assert_eq!(bookmark_for(&dir, moved), Some(vec![1]));

        for n in 0..BOOKMARK_LIMIT {
            let other = PathBuf::from(format!("/provider/{n}.thinoda"));
            remember_bookmark(&dir, None, &other, &[2]).unwrap();
        }
        assert_eq!(bookmark_for(&dir, moved), None);
        assert_eq!(load_bookmarks(&dir).files.len(), BOOKMARK_LIMIT);

        fs::write(dir.join(BOOKMARKS), b"not json").unwrap();
        assert_eq!(bookmark_for(&dir, moved), None);
        remember_bookmark(&dir, None, plan, &[3]).unwrap();
        assert_eq!(bookmark_for(&dir, plan), Some(vec![3]));
        assert!(bookmarked_paths(&dir).contains(&plan.to_path_buf()));
    }
}
