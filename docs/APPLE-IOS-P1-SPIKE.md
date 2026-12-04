_Last updated: 2026-12-02 13:50:35 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Apple iOS P1 feasibility spike

P1 is **in progress**. The native host launches and renders in local iPhone
and iPad simulators. This is not a developer release or a support claim.

## Implemented

- `crates/thinoda-ios` exports `start_thinoda_ios` and invokes Thinoda through
  eframe's supported `create_native` application handler and the iOS winit
  event loop, with a crate-local software-keyboard Return adapter.
- `crates/thinoda-ios/apple/ThinodaP1.xcodeproj` links the Rust static library
  for iPhone and iPad at the agreed 26.0 deployment floor. It declares a
  single `UIWindowScene` and uses a pinned winit 0.30.13 backport to attach the
  window. The host's Objective-C `main` only calls the Rust entry point;
  native bridge code belongs in `thinoda-ios` and uses Rust `objc2` bindings.
- Simulator builds cap the requested inter-stage shader variables at the
  Metal adapter's limit. Device builds keep eframe's defaults.
- The iOS app shell refreshes UIKit safe-area insets each frame and lays out
  its main content inside the safe rectangle, accounting for egui UI zoom.
  Floating overlays still need the adaptive-layout work described below.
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
The resumed unsigned baseline XCTest probes passed on **iPhone 17 Pro** and
**iPad Pro 11-inch (M5)** with iOS **26.5 (23F77)**, and **iPhone 18 Pro** and
**iPad Pro 11-inch (M5)** with iOS **27.2 (24B8117)**: three tests per simulator,
covering rotation, Home/foreground, the installed Home Screen icon, sample-map
creation, ASCII software-keyboard text, commit by tapping outside the editor,
and restoration of an idle recovery snapshot after termination. Screenshots
were inspected, including the edited map in landscape and after restoration.
The tests use isolated profiles with inspectors hidden; this is not the
production compact layout. Commands and retained result locations are in the
[local Mac runbook](local-apple-usage.md).

The owner-selected app workaround normalizes UIKit's character Return before
egui-winit filters control text; no fork/cache mutation or swizzling is used.
The final clean XCTest matrix passes **3/3 tests on each of those four
simulators (12/12 total)** with actual Return commit, not blur fallback.
It covers rotation, Home/foreground, committed-title snapshot restoration,
and explicitly selected Any/Dark/Tinted Home Screen icons. Screenshots of
the selected icon modes and edited/restored maps were inspected.

G1 remains open. IME/composition, autocorrect, hardware keyboards, immediate
suspension flush and bounded abrupt-loss recovery are not accepted. Duo resize, a second iPad
scene, physical icon-mode checks and physical-device acceptance remain
open. Some floating phone controls overflow the available canvas; the default
desktop inspector and keyboard avoidance still need the adaptive shell.
The Duo simulator renders after foreground activation and reflows at two
generic resizable geometries, but its right-side camera/status capsule
overlaps the chooser and the initial resize capture was black. Those are
retained failures, not Duo safe-area/fold acceptance.

DP0 remains a later deliverable: the simulator can edit the sample map, but
mobile interaction/layout, local Files integration, full lifecycle/recovery
acceptance and physical-device runs are still missing. The owner selected
development signing through the coordinator. The first automatic development
build failed with "User interaction is not allowed" and no matching iOS App
Development profile; local Xcode/account/Keychain interaction is needed.
Both paired devices report Developer Mode enabled and no passcode currently
required. No signed app has been installed by this attempt.
Distribution remains unapproved.
