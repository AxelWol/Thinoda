#![no_main]

use libfuzzer_sys::fuzz_target;
use thinoda_core::{
    layout::ApproxMeasure,
    markup::{MarkupProfile, parse},
};

// #183: bounded markup parsing and every projection must never panic, and the
// HTML projection must never emit raw markup-controlled tags.
fuzz_target!(|data: &[u8]| {
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };
    for profile in [MarkupProfile::Inline, MarkupProfile::Label] {
        let doc = parse(source, profile);
        std::hint::black_box(doc.visible_text());
        let html = doc.html_projection();
        assert!(!html.contains("<script"));
        std::hint::black_box(doc.styled_projection());
        std::hint::black_box(doc.shape(&ApproxMeasure, 14.0, 200.0));
    }
});
