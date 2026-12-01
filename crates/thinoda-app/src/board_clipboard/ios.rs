use super::{PreparedCopy, PreparedSheet, SheetWrite, Snapshot};

#[derive(Default)]
pub(super) struct Transport;

impl Transport {
    pub(super) fn write(&mut self, _prepared: &PreparedCopy) -> Result<(), String> {
        Err("native clipboard is not available on iOS yet".into())
    }

    pub(super) fn write_text(&mut self, _text: &str) -> Result<(), String> {
        Err("native clipboard is not available on iOS yet".into())
    }

    pub(super) fn write_sheet(
        &mut self,
        _prepared: &PreparedSheet,
        _owner: Option<raw_window_handle::WindowHandle<'_>>,
    ) -> Result<SheetWrite, String> {
        Err("sheet clipboard is not available on iOS yet".into())
    }

    pub(super) fn read(&mut self, _event_text: Option<&str>) -> Result<Snapshot, String> {
        Err("native clipboard is not available on iOS yet".into())
    }

    pub(super) fn headless() -> Self {
        Self
    }

    pub(super) fn uses_fake(&self) -> bool {
        false
    }
}
