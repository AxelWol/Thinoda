_Last updated: 2026-12-01 13:24:16 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Apple iOS P1 feasibility spike

P1 is **in progress**. The native host launches and renders in local iPhone
and iPad simulators. This is not a developer release or a support claim.

## Implemented

- `crates/thinoda-ios` exports `start_thinoda_ios` and invokes Thinoda through
  eframe's iOS `run_native` path without desktop window assumptions.
- `crates/thinoda-ios/apple/ThinodaP1.xcodeproj` links the Rust static library
  for iPhone and iPad at the agreed 26.0 deployment floor. It declares a
  single `UIWindowScene` and uses a pinned winit 0.30.13 backport to attach the
  window. The host's Objective-C `main` only calls the Rust entry point;
  native bridge code belongs in `thinoda-ios` and uses Rust `objc2` bindings.
- Simulator builds cap the requested inter-stage shader variables at the
  Metal adapter's limit. Device builds keep eframe's defaults.
- The iOS app shell refreshes UIKit safe-area insets each frame and lays out
  app content inside the safe rectangle, accounting for egui UI zoom. The
  system status area and home-indicator area are not used for app controls.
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

The [local Mac smoke test](local-apple-usage.md) confirmed that the unsigned
app rendered the template chooser and stayed alive on iPhone 18 Pro and iPad
Pro 11-inch (M5) simulators on 27.2. A subsequent safe-area correction was
rebuilt and installed on both: portrait screenshots now show the toolbar
below the system status bar. A regression test covers menu placement with
changing portrait/landscape-shaped insets at three UI zoom factors.
G1 remains open: the iOS 26 runtime, sample-map editing, input, lifecycle,
actual rotation, Duo resize, a second iPad scene, and physical-device
acceptance are unverified.

DP0 remains a later deliverable: it still needs the sample map, mobile
interaction/layout work, local Files integration, recovery validation, signing
and TestFlight upload. P1 does not implement those features.
