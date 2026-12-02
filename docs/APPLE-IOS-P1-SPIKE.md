_Last updated: 2026-12-01 13:24:16 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Apple iOS P1 feasibility spike

P1 is **in progress**. This is native iOS compile scaffolding, not a developer
release or a support claim.

## Implemented

- `crates/thinoda-ios` exports `start_thinoda_ios` and invokes Thinoda through
  eframe's iOS `run_native` path without desktop window assumptions.
- `apple/ThinodaP1.xcodeproj` is a minimal Objective-C host that links the Rust
  static library for both iPhone and iPad at the agreed 26.0 deployment floor.
- iOS excludes `rfd` and `arboard`; file picking/saving and cross-app clipboard
  return explicit unavailable errors until their UIKit bridges are implemented.
- `thinoda-platform` selects an iOS print stub rather than the desktop FFI and
  enables keyring's `apple-native` backend.
- `.github/workflows/ios-p1.yml` checks device and simulator Rust targets,
  clippy, and unsigned Xcode host links on macOS for every PR. It uses no
  signing credentials.

## Validation and remaining gate

[GitHub Actions](https://github.com/AxelWol/Thinoda/actions/runs/46743125407)
passed Rust checks and Clippy on both ARM64 iOS targets and built the unsigned
Xcode hosts for simulator and device.

The [local Mac smoke test](local-apple-usage.md) built and installed the iOS
27.2 simulator app, but UIKit rejected launch before rendering because the
app does not adopt the `UIScene` lifecycle. This is a runtime blocker that
the unsigned CI builds do not detect. G1 remains open until scene-aware
launch, rendering, touch, keyboard and safe-area checks in the contract pass
on the simulator and a physical device.

DP0 remains a later deliverable: it still needs the sample map, mobile
interaction/layout work, local Files integration, recovery validation, signing
and TestFlight upload. P1 does not implement those features.
