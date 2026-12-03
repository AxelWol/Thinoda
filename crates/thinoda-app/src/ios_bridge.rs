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
