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
