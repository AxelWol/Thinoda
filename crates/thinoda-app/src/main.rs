#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "ios")))]
mod native_main;

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "ios")))]
fn main() -> anyhow::Result<()> {
    native_main::main()
}

/// The browser build starts from the `thinoda-web` crate instead.
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
fn main() {}
