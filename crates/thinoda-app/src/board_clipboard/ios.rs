use super::{PreparedCopy, Snapshot, verify_cut_snapshot};
use crate::ios_bridge::Host;

pub(super) fn write(host: &dyn Host, prepared: &PreparedCopy) -> Result<(), String> {
    host.write_pasteboard(&prepared.text, Some(&prepared.html))?;
    // Both Copy and Cut report a failed write if UIKit lost either representation.
    verify_cut_snapshot(prepared, &read(host)?)
}

pub(super) fn read(host: &dyn Host) -> Result<Snapshot, String> {
    let (text, html) = host.read_pasteboard()?;
    Ok(Snapshot { text, html })
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, path::Path};

    use super::*;
    use crate::{
        board_clipboard::{RichClipboard, make_html},
        files::Purpose,
    };

    #[derive(Default)]
    struct Fake {
        item: RefCell<(String, Option<String>)>,
        discard_html: bool,
    }

    impl Host for Fake {
        fn write_pasteboard(&self, text: &str, html: Option<&str>) -> Result<(), String> {
            *self.item.borrow_mut() = (
                text.to_owned(),
                html.filter(|_| !self.discard_html).map(str::to_owned),
            );
            Ok(())
        }

        fn read_pasteboard(&self) -> Result<(String, Option<String>), String> {
            Ok(self.item.borrow().clone())
        }

        fn open(&self, _: Purpose, _: &[&str], _: bool) -> Result<(), String> {
            unreachable!()
        }

        fn export(&self, _: &Path) -> Result<(), String> {
            unreachable!()
        }

        fn resolve_bookmark(
            &self,
            _: &[u8],
        ) -> Result<(std::path::PathBuf, Option<Vec<u8>>), String> {
            unreachable!()
        }
    }

    #[test]
    fn portable_clipboard_requires_matching_text_and_html() {
        let text = "a\tb";
        let rich = RichClipboard::SmartTable(text.into());
        let copy = PreparedCopy {
            text: text.into(),
            html: make_html(text, &rich).unwrap(),
            rich,
            cut: None,
            started: web_time::Instant::now(),
        };
        let host = Fake::default();
        write(&host, &copy).unwrap();
        assert_eq!(
            read(&host).unwrap().html.as_deref(),
            Some(copy.html.as_str())
        );

        let text_only = Fake {
            discard_html: true,
            ..Fake::default()
        };
        assert!(write(&text_only, &copy).is_err());
    }
}
