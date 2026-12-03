use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::{MainThreadMarker, NSArray, NSData, NSDictionary, NSString};
use objc2_ui_kit::UIPasteboard;

const TEXT: &str = "public.utf8-plain-text";
const HTML: &str = "public.html";

pub(super) fn write(_: MainThreadMarker, text: &str, html: Option<&str>) {
    let text_key = NSString::from_str(TEXT);
    let text = NSString::from_str(text);
    let item: Retained<NSDictionary<NSString, AnyObject>> = if let Some(html) = html {
        let html_key = NSString::from_str(HTML);
        let html = NSData::with_bytes(html.as_bytes());
        NSDictionary::from_slices(&[&*text_key, &*html_key], &[&*text, &*html])
    } else {
        NSDictionary::from_slices(&[&*text_key], &[&*text])
    };
    // SAFETY: UIKit is on the main thread, and the dictionary contains only
    // pasteboard property-list values with a UTI as each key.
    unsafe { UIPasteboard::generalPasteboard().setItems(&NSArray::from_slice(&[&*item])) };
}

pub(super) fn read(_: MainThreadMarker) -> Result<(String, Option<String>), String> {
    let board = UIPasteboard::generalPasteboard();
    let text_keys = [TEXT, "public.utf16-plain-text", "public.plain-text"].map(NSString::from_str);
    let html_key = NSString::from_str(HTML);
    // SAFETY: UIKit is on the main thread. All item values are class-checked
    // before decoding because the general pasteboard is shared with other apps.
    let (generation, items) = unsafe { (board.changeCount(), board.items()) };
    for item in items {
        let text = text_keys
            .iter()
            .enumerate()
            .find_map(|(i, key)| decode(item.objectForKey(key)?, i == 1));
        let html = item
            .objectForKey(&html_key)
            .and_then(|value| decode(value, false));
        if text.is_some() || html.is_some() {
            if unsafe { board.changeCount() } != generation {
                return Err("pasteboard changed while reading".into());
            }
            return Ok((text.unwrap_or_default(), html));
        }
    }
    // Let UIKit convert other registered plain-text types, but never attach
    // HTML from a different item or clipboard generation to that fallback.
    let text = unsafe { board.string() };
    if unsafe { board.changeCount() } != generation {
        return Err("pasteboard changed while reading".into());
    }
    text.map(|value| (value.to_string(), None))
        .ok_or_else(|| "pasteboard has no readable text or HTML".into())
}

fn decode(value: Retained<AnyObject>, utf16: bool) -> Option<String> {
    let value = match value.downcast::<NSString>() {
        Ok(text) => return Some(text.to_string()),
        Err(value) => value,
    };
    let bytes = value.downcast::<NSData>().ok()?.to_vec();
    if !utf16 {
        return String::from_utf8(bytes).ok();
    }
    let (bytes, little_endian) = match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => (rest, true),
        [0xFE, 0xFF, rest @ ..] => (rest, false),
        _ => (bytes.as_slice(), false),
    };
    let (pairs, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    let units: Vec<_> = pairs
        .iter()
        .copied()
        .map(if little_endian {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        })
        .collect();
    String::from_utf16(&units).ok()
}
