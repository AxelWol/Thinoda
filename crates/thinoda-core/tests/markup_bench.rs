//! Markup parse/layout timing probe for #183 (§9.3). Ignored by default; run in
//! release: `cargo test --release -p thinoda-core --test markup_bench -- --ignored --nocapture`.

use std::time::{Duration, Instant};
use thinoda_core::{
    Sheet,
    layout::{ApproxMeasure, layout_sheet},
    markup::{MarkupProfile, MarkupSyntax, parse},
};

fn percentile(samples: &mut [Duration], p: f64) -> Duration {
    samples.sort();
    let index = ((samples.len() - 1) as f64 * p).round() as usize;
    samples[index]
}

fn one_kib_field() -> String {
    let unit = "Some **bold** and *italic* text with `code`, ~~gone~~ and $a+b$. ";
    let mut text = String::new();
    while text.len() + unit.len() <= 1024 {
        text.push_str(unit);
    }
    text
}

#[test]
#[ignore = "timing probe; run in release with --ignored --nocapture"]
fn markup_parse_layout_budgets() {
    let field = one_kib_field();
    let mut samples = Vec::new();
    for _ in 0..500 {
        let start = Instant::now();
        let doc = parse(&field, MarkupProfile::Inline);
        let layout = doc.shape(&ApproxMeasure, 14.0, 240.0);
        std::hint::black_box(layout);
        samples.push(start.elapsed());
    }
    let median = percentile(&mut samples, 0.5);
    println!(
        "1 KiB inline field ({} bytes): parse+shape median {:?}, p99 {:?}",
        field.len(),
        median,
        percentile(&mut samples, 0.99)
    );

    let mut sheet = Sheet::new("Bench", "Root **markup**");
    sheet.topic_mut(sheet.root).unwrap().title_syntax =
        Some(MarkupSyntax::gfm(MarkupProfile::Inline));
    for index in 0..499 {
        let title = format!("Topic **{index}** with *style* and $a+{index}$");
        let child = sheet.add_child(sheet.root, None, &title);
        sheet.topic_mut(child).unwrap().title_syntax =
            Some(MarkupSyntax::gfm(MarkupProfile::Inline));
    }
    let cold = Instant::now();
    std::hint::black_box(layout_sheet(&sheet, &ApproxMeasure, false));
    let cold = cold.elapsed();
    let mut warm = Vec::new();
    for _ in 0..100 {
        let start = Instant::now();
        std::hint::black_box(layout_sheet(&sheet, &ApproxMeasure, false));
        warm.push(start.elapsed());
    }
    println!(
        "500 markup topics layout_sheet: first {:?}, warm median {:?}, warm p99 {:?}",
        cold,
        percentile(&mut warm, 0.5),
        percentile(&mut warm, 0.99)
    );
}
