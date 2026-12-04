_Last updated: 2026-12-01 20:18:48 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Markup parse/layout benchmark (#183, §9.3)

Recorded 2026-11 at commit `18d0e6ca` (branch `axelwol-markup-concept-183`).

- Machine: AMD Ryzen 7 PRO 9755 (8 cores), 61 GiB RAM, Windows; `rustc 1.99.1`.
- Command: `cargo test --release -p thinoda-core --test markup_bench -- --ignored --nocapture`
  (probe: `crates/thinoda-core/tests/markup_bench.rs`).
- Measure: core `ApproxMeasure` (deterministic width model used by headless
  layout/export), not egui glyph shaping; GPU paint is not included.

| Case | Budget (§9.3) | Result |
| --- | --- | --- |
| 1 KiB inline field (975 bytes; emphasis, code, strikethrough, `$a+b$`), parse + shape | ≤ 1 ms median | 136.8 µs median, 251.5 µs p99 (500 runs) |
| 500 markup topics, `layout_sheet` | ≤ 16 ms p99 first paint | first run 4.52 ms; warm median 3.23 ms, warm p99 4.75 ms (100 runs) |

Core layout has no markup cache, so "cold" is the first run in a fresh process
and "warm" only reflects allocator/CPU cache warm-up. The canvas painter adds egui
galley construction per visible run, which this probe does not measure; a
first-paint measurement through `egui_kittest` on the reference machine was not
recorded (gap). The cache byte budget of §9.3 is not implemented because no
per-document markup layout cache was introduced (layout is recomputed and stays
within budget).
