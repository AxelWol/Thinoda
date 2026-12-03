//! #183 fuzz smoke: deterministic pseudo-random markup inputs exercise the
//! bounded parser and every projection. The libFuzzer target lives in
//! `fuzz/fuzz_targets/markup.rs`; this runs the same body on every platform.

use thinoda_core::{
    layout::ApproxMeasure,
    markup::{MarkupProfile, parse},
};

const ALPHABET: &[&str] = &[
    "*",
    "**",
    "_",
    "`",
    "$",
    "$$",
    "\\(",
    "\\)",
    "\\frac",
    "{",
    "}",
    "^",
    "_",
    "[",
    "]",
    "(",
    ")",
    "<",
    ">",
    "&",
    "<script>",
    "<math>",
    "\\",
    "#",
    "-",
    "1.",
    "\n",
    " ",
    "a",
    "Z",
    "é",
    "\u{200d}",
    "👩‍💻",
    "\u{0301}",
    "http://x",
    "~~",
    "|",
    "\\sqrt",
    "\\alpha",
    "\t",
];

#[test]
fn pseudo_random_markup_never_panics_and_projects_safely() {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..20_000 {
        let len = (next() % 48) as usize;
        let source: String = (0..len)
            .map(|_| ALPHABET[(next() % ALPHABET.len() as u64) as usize])
            .collect();
        for profile in [MarkupProfile::Inline, MarkupProfile::Label] {
            let doc = parse(&source, profile);
            let _ = doc.visible_text();
            let html = doc.html_projection();
            assert!(!html.contains("<script"), "{source:?} -> {html}");
            std::hint::black_box(doc.styled_projection());
            std::hint::black_box(doc.shape(&ApproxMeasure, 14.0, 200.0));
        }
    }
}
