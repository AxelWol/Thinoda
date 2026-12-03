use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

#[cfg(target_os = "ios")]
mod platform {
    use std::cell::RefCell;

    use crate::files::{Picked, Purpose, Target};

    use super::*;

    thread_local! {
        static PICKS: RefCell<Vec<Picked>> = const { RefCell::new(Vec::new()) };
        static CONTEXT: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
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
    }

    pub(crate) fn take_picked() -> Vec<Picked> {
        PICKS.with(RefCell::take)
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
        CONTEXT.with(|ctx| {
            if let Some(ctx) = ctx.borrow().as_ref() {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn save_target(name: &str, target: Target) -> io::Result<PathBuf> {
        let dir = match target {
            Target::Document => documents()?,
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
}
