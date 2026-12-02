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

On the current Windows host, formatting, `cargo check -p thinoda-ios
-p thinoda-app -p thinoda-platform`, and `cargo clippy -p thinoda-ios
--all-targets -- -D warnings` pass. Workflow YAML parses.

The Apple target check is blocked locally: `ring` needs `clang` and the Apple
SDK, which are not available in this environment. No `xcodebuild`, simulator,
or physical-device launch has been run. The new GitHub workflow must pass on
macOS before interpreting compile/link feasibility; G1 remains open until the
simulator and physical-device launch, rendering, touch, keyboard, scene and
safe-area checks in the contract are recorded.

DP0 remains a later deliverable: it still needs the sample map, mobile
interaction/layout work, local Files integration, recovery validation, signing
and TestFlight upload. P1 does not implement those features.
