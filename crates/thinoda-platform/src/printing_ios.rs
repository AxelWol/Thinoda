use raw_window_handle::WindowHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintOutcome {
    Cancelled,
    Submitted,
}

pub struct PrintPage;

impl PrintPage {
    pub fn from_rgb(
        _rgb: &[u8],
        _width: u32,
        _height: u32,
        _size_mm: [f64; 2],
        _dpi: u32,
    ) -> Result<Self, String> {
        Err("Printing is not available on iOS yet".into())
    }
}

pub fn print(
    _owner: WindowHandle<'_>,
    _page: &PrintPage,
    _title: &str,
) -> Result<PrintOutcome, String> {
    Err("Printing is not available on iOS yet".into())
}
