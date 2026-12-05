_Last updated: 2026-12-03 13:53:37 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Apple platforms feasibility contract — issues #178 (iOS) and #179 (iPadOS)

Status: **P1 implementation in progress.** The native app has a Rust static
library entry point and minimal Xcode host, and has launched in local iPhone
and iPad simulators. [CI run 46863186177](https://github.com/AxelWol/Thinoda/actions/runs/46863186177)
successfully built the Xcode host for simulator and device targets; its
simulator startup smoke steps were skipped. No claim here means Thinoda
currently ships or supports a native iOS/iPadOS app. Native Apple mobile
targets stay **unsupported** until the acceptance gates in §12 pass on physical
devices.

Snapshot: Thinoda 0.32.0, `main` at `93b4de29`. Evidence was gathered in
November 2026.

## 1. Scope, sources and evidence rules

| Issue | Request (paraphrased) |
|---|---|
| #178 | A modern, mobile-first iOS app redesigned for iPhone 18 / 18 Pro, including iPhone Duo support. Adds tests and coverage, docs/README/help updates, and redesigns or strips desktop features that do not fit. GitHub Actions builds. Requires a concept, a plan and a full rubber-duck review. |
| #179 | The same for iPadOS, plus full touch gestures and Apple Pencil ink. |

Evidence rules used here:

1. **Repository claims** cite `path:line` against the snapshot above.
2. **Platform and device claims** cite primary sources: Apple Newsroom, Apple
   Developer documentation, App Review Guidelines, the Rust platform-support
   book, docs.rs for the locked crate versions, and the
   `actions/runner-images` readmes. Where only a secondary source exists, the
   claim is marked **unverified**.
3. **Device facts are not design inputs.** Layout is driven by available size,
   size class, safe area and reserved regions, never by model name. This
   follows Apple's own iPhone Duo guidance (§3).
4. Anything unmeasured is labelled *unverified*. Simulator results are never
   reported as device results (§11).

## 2. Web-on-iOS is not a native iOS app

Thinoda already has a browser/PWA build (`crates/thinoda-web`, wasm32, Trunk)
that Safari on iPhone/iPad can load and "Add to Home Screen" can install
(`docs/WEB.md:826-829`). The project's own acceptance table states that
real-device iPhone/iPad Safari/PWA behavior is still open, and that "No native
iOS/Android package is implied" (`docs/WEB.md:804-810`). The plan says the same
(`docs/PLAN.md:3859-3889`, `docs/BACKLOG.md:583-589`).

A successful WASM build is **not** evidence for a native iOS app. A native app
differs in its target triple (`aarch64-apple-ios`), windowing (winit UIKit
backend), file access (document picker and security-scoped URLs), credentials
(Keychain), OAuth (ASWebAuthenticationSession), lifecycle (suspension and
SIGKILL), packaging (Xcode host app, provisioning, signing), and distribution
(TestFlight/App Store review).

Both paths are kept, in this order:

- **Track W — web-on-iOS (cheap, already exists):** run the existing
  `docs/WEB.md` real-device matrix on iPhone and iPad Safari/PWA first. It
  shares the touch/compact UX work in P3–P4 and gives early, real-device signal
  without any signing.
- **Track N — native app:** phases P0–P8 below. The issues as written ask for
  Track N. P0 records whether the owner accepts Track W as an interim
  deliverable.

## 3. Verified platform facts (and what they do *not* say)

| Fact | Evidence | Design consequence |
|---|---|---|
| iPhone Duo exists. It is Apple's first foldable iPhone, with a 7.6″ inner and a 5.4″ outer display of the same aspect ratio, runs iOS 27, and gets Apple Pencil (USB-C) support "later this year". | Apple Newsroom, 2026-09-09, <https://www.apple.com/newsroom/2026/09/apple-unveils-iphone-duo/> | A requirement, not speculation. Pencil on the phone is a *future* capability: design for it, but do not gate the phone release on it. |
| Fit depends on the SDK version. With the iOS 26 SDK the app is centered and letterboxed. With the iOS 27 SDK it fills most of the display but avoids the status bar. With the iOS 27.1 SDK it is full display. Avoid `UIScreen.main`, re-read size on every change, and do not lay out by idiom or orientation. Any size-class combination can occur on iPhone. | <https://developer.apple.com/iphone-duo/prepare/>, <https://developer.apple.com/documentation/technologyoverviews/preparing-your-app-for-iphone-duo> | Build with the Xcode 27.1+ SDK. Never infer "tablet" from regular width. |
| The fold ("division") and cameras ("occlusions") are exposed as **reserved regions** via `UIView.reservedRegions(kind:options:)`. Divisions matter when partially folded. The outer camera always occludes. The inner camera occludes when active. Apple's guidance assumes scene-based window creation. | Same Apple pages | egui knows nothing about reserved regions. A native bridge must read them, refresh them on region changes and not only on resize, and feed them into layout (§5.3). |
| Released winit 0.30.13 creates its `UIWindow` with `initWithFrame:` without attaching it to a scene. egui-winit only reads safe areas from connected window scenes. | `winit-0.30.13/src/platform_impl/ios/window.rs:76-85`; `egui-winit-0.37.0/src/safe_area.rs:29-57`; [local SDK 27.2 smoke results](local-apple-usage.md) | The host declares a single `UIWindowScene` and pins the [0.30.13 backport](https://github.com/molenick/winit/commit/94d6a23c425023810a0879aa7a03abb2e4f1decc) to attach the window. The 27.2 simulators render the startup UI; safe-area handling and Duo resizing remain open for G1. |
| eframe 0.37 has an iOS path: `run_wgpu` skips `run_and_return` on iOS and uses `run_and_exit`. Both eframe 0.37 and egui 0.37 declare `rust-version = "1.95"`. | `eframe-0.37.0/src/native/run.rs:497-518`; `eframe-0.37.0/Cargo.toml:14`; `egui-0.37.0/Cargo.toml:14` | A custom runner is *not* required up front. The effective toolchain floor is 1.95, above the workspace's declared 1.89. |
| Apple Pencil (USB-C) has **no pressure sensitivity** and no double-tap or squeeze. | <https://www.apple.com/apple-pencil/> (comparison) | Ink acceptance must be capability-specific (§11). |
| Rust `aarch64-apple-ios`, `aarch64-apple-ios-sim` and `x86_64-apple-ios` are Tier 2 targets without host tools. They need the Xcode SDK. `IPHONEOS_DEPLOYMENT_TARGET` sets the minimum OS. Tests need a simulator or device. | <https://doc.rust-lang.org/rustc/platform-support/apple-ios.html> | iOS builds only on macOS. Compile checks are cheap; tests need a simulator runner. |
| winit 0.30.13 on iOS: the app is linked as a static library into an Xcode host. Windows are created in `resumed`. Lifecycle maps as didBecomeActive→Resumed, willResignActive→Suspended, willTerminate→LoopExiting. The app can be killed without LoopExiting. winit does not install an app delegate. | <https://docs.rs/winit/0.30.13/winit/platform/ios/> | Persist recovery state on **Suspended**. Delegate-only callbacks (open URL, scene, Pencil interaction) need native glue. |
| winit pen pressure is `Force::Calibrated { force, max_possible_force, altitude_angle }`. There is no azimuth, pointer type, hover, coalesced/predicted touch, or Pencil double-tap/squeeze. | <https://docs.rs/winit/0.30.13/winit/event/enum.Force.html> | Full Pencil fidelity needs a UIKit bridge (§6.3). |
| egui 0.37 `Event::Touch` carries only `force: Option<f32>`, so altitude is dropped. egui-winit supports iOS safe-area insets, pulls in objc2/objc2-ui-kit on iOS, and does not use arboard on iOS. | Local registry source: `egui-0.37.0/src/data/input/event.rs:147-165`; `egui-winit-0.37.0/src/safe_area.rs`, `src/clipboard.rs:9`, `Cargo.toml:152-163` | Safe area is available today. Pencil tilt is not available without a bridge. The Thinoda clipboard path (arboard) needs an iOS gate. |
| UIKit `UITouch` exposes force, altitude, azimuth, coalesced/predicted touches and estimated-property updates. Pencil samples at up to 240 Hz, coalesced into display-rate events. | <https://developer.apple.com/documentation/uikit/handling-input-from-apple-pencil> | Ink acceptance needs a physical Pencil (§11). |
| App Review 2.5.2: apps must be self-contained and may not "download, install, or execute code which introduces or changes features". 2.5.15: file pickers should include Files and iCloud documents. | <https://developer.apple.com/app-store/review/guidelines/> | Remove the external AI CLI harness. Exclude the release-notification checker as a product decision (§4). Use `UIDocumentPickerViewController`. |
| GitHub-hosted image `xcode-27-arm64` runs macOS 27.0.1 with Xcode 27.0/27.1 (default)/27.2. It ships iOS 27.x simulators for iPhone 17/18 Pro/18 Pro Max/Air, several iPads, and a separate **iPhone Duo** simulator (iOS 27.1/27.2). Image version 20261123. | `actions/runner-images` `images/macos/xcode-27-arm64-Readme.md` | A simulator CI job is feasible. The exact `runs-on` label must be confirmed when the job is written (gate G6). |

**Not verified and not used as design inputs:** exact iPhone 18 / 18 Pro point
sizes, refresh rates, and Dynamic Island geometry. We read safe-area and
reserved regions at runtime instead of hard-coding them.

## 4. Repository readiness (what blocks a native iOS build today)

The P1 spike adds initial `target_os = "ios"` handling, but most existing
platform gates still classify iOS as "desktop native". The following rows
distinguish implemented compile scaffolding from runtime support, which remains
unverified.

| Area | Evidence | iOS status | Required change |
|---|---|---|---|
| Native print/menu build script | `crates/thinoda-platform/build.rs` now returns for iOS; `printing_ios.rs` provides an explicit unsupported result rather than unresolved desktop FFI | Unsigned simulator and device links passed CI | Printing moves to the share/print sheet later. |
| File dialogs | `rfd` is excluded from iOS dependencies. `files.rs` currently returns no selection/save target on iOS; no document picker exists yet | Compile scaffolding only; opening and saving files is not implemented | P2: UIKit document picker plus security-scoped URL bookmarks. |
| Clipboard | `arboard` is excluded from iOS dependencies. The iOS transport currently returns an explicit unavailable error | Compile scaffolding only; cross-app clipboard is not implemented | P2: plain-text UIPasteboard integration. Rich board/topic HTML payload follows later. |
| Credentials | `keyring` now enables the `apple-native` backend for iOS (`crates/thinoda-platform/Cargo.toml`). Runtime behavior is not tested | Compile configuration added; Keychain use unverified | Verify on device before relying on credential storage. |
| Paths | `directories` crate (`crates/thinoda-platform/src/paths.rs:1-14,52-56`). directories 6 supports `target_os="ios"` (`directories-6.0.0/src/lib.rs:24-40`) | Compiles, but resolves to the app sandbox container | Verify Documents/Application Support/Caches mapping on device. Expose Documents to Files via `UIFileSharingEnabled`/`LSSupportsOpeningDocumentsInPlace` (decided at G3: local device and iCloud, §8). |
| OAuth | Loopback `tokio::net::TcpListener` on `127.0.0.1` (`crates/thinoda-platform/src/cloud_auth.rs:911-918`) | Not viable on iOS | Use ASWebAuthenticationSession with a custom scheme or universal-link redirect. This needs re-registration with each cloud provider (G4). |
| Open URL / reveal file | Spawns `open`/`xdg-open`/`explorer` (`crates/thinoda-platform/src/system.rs:38-92`) | Not viable | Use `UIApplication.open(_:)`. "Reveal in Finder" is removed. |
| Local AI CLI harness | Spawns processes (`crates/thinoda-ai/src/harness.rs:275`). libc on unix (`crates/thinoda-ai/Cargo.toml:18-29`) | Not viable. App Review 2.5.2 | Hide CLI providers. HTTP-API providers may stay, subject to G5. |
| Release-notification check | Reads GitHub release *metadata* only and downloads no binary (`crates/thinoda-app/src/updates.rs:1,54-81`) | Not prohibited by 2.5.2 as such, but App Store/TestFlight builds are updated by the store, and pointing users to desktop downloads is misleading | Product decision: exclude it from iOS builds by target cfg. |
| Multi-viewport windows | `crates/thinoda-app/src/app.rs:318,693-731` | iOS has one window per scene | Use sheets/navigation on iPhone. iPad multi-window through scenes is in scope (§6.4, P4c). |
| Native menu, single instance, printing | `crates/thinoda-platform/src/lib.rs:53-74` | Not applicable | Menu becomes the iPadOS menu bar/`UIKeyCommand` via the bridge (P4). Single instance is dropped. Printing later moves to the share/print sheet. |
| Crash/recovery | Panic hook writes recovery and logs (`crates/thinoda-platform/src/crash.rs:7-43`) | Simulator restoration of an idle snapshot passed (§17); kills need no panic hook | Add/verify Suspended flushing and the R1/R2 loss bounds on devices. |
| Startup | Desktop startup uses `eframe::run_native`, min size 720×480, single-instance forward and a per-OS icon (`crates/thinoda-app/src/native_main.rs:90-131`) | The crate-local host calls `start_thinoda_ios` without desktop minimum size or single-instance forwarding. Scene-aware simulator launch/render passed; the app icon is packaged by Xcode (§15). | Complete G1 input, lifecycle, resize and physical-device acceptance. |
| Toolchain | Workspace declares `rust-version = "1.89"` (`Cargo.toml:27`), while locked eframe/egui need 1.95 | Declared MSRV is not the effective floor | P1 and iOS CI use Rust ≥ 1.95 (stable). Fixing the declared MSRV is a separate, workspace-wide decision. |

## 5. Shared Apple foundation and phone (#178) concept

### 5.1 Architecture

```mermaid
flowchart LR
  subgraph host["Xcode host app (thin glue)"]
    A[App/Scene delegate] --> B[Info.plist, entitlements, assets]
    A --> C[Bridge callbacks: open URL, document picker, ASWebAuth, pasteboard, safe area + reservedRegions, UIPencilInteraction]
  end
  subgraph rust["Rust static library"]
    D[thinoda-ios entry: start_thinoda_ios] --> E[eframe/egui-winit + wgpu Metal]
    E --> F[thinoda-app shell: compact / regular]
    F --> G[thinoda-core, canvas, io: unchanged]
    D --> H[thinoda-platform ios module]
  end
  C <--> H
```

- **One universal binary** for iPhone and iPad (`TARGETED_DEVICE_FAMILY=1,2`).
  The two issues share P0–P2, P6 and P7 and differ only in P3/P4/P5.
- **A new `thinoda-ios` crate** of type staticlib that exports the entry point.
  The **Xcode host project** lives under `crates/thinoda-ios/apple/` (G2).
  Native bridge code stays in the Rust crate and uses `objc2`/`objc2-ui-kit`,
  which egui-winit already pulls in on iOS. The Objective-C `main` only
  forwards to the Rust entry point; no Swift bridge is needed.
- `thinoda-platform` gains `cfg(target_os = "ios")` modules for files,
  credentials, OAuth, system, and lifecycle hooks. All existing desktop/wasm
  modules keep their APIs, so the core crates stay platform-free.
- Rendering is wgpu on Metal, which wgpu supports on iOS. egui itself
  describes its iOS support as limited. That is why P1 is a spike with a
  kill/continue gate (G1), not a commitment.

### 5.2 Phone UX (compact width)

Thinoda today is desktop-first, with partial compact handling in
`crates/thinoda-app/src/board_ui.rs:1464-1499,1577-1584,8236-8305` and a touch
guard in `crates/thinoda-ui/src/widgets.rs:9-42`. The phone needs a dedicated
**compact shell**, not a shrunken desktop:

- **Documents home:** recents, Files picker, new map/board, and templates.
  There is no menu bar.
- **Editor:** full-bleed canvas with a bottom toolbar. It has a primary action
  (add child/sibling), a mode switch (map/board/ink) and an overflow sheet.
  Inspectors become bottom sheets with detents. The command palette and search
  become full-screen sheets.
- **Gestures:** one-finger pan on empty canvas, pinch zoom, tap to select,
  double-tap to edit, long-press for the context menu, and drag to move.
  Gesture conflicts follow the existing PLAN gesture workstream
  (`docs/PLAN.md:3859-3889`).
- **Text entry:** the soft keyboard must not cover the edited topic. Scroll it
  into view using IME/keyboard insets. egui IME on iOS is *unverified* and is
  part of gate G1.
- Touch targets are at least 44×44 pt (Apple HIG) and safe-area aware.

### 5.3 iPhone Duo and fold awareness

- Build with the iOS 27.1+ SDK so the app gets full-display fit (§3).
- On every resize **and** on every reserved-region/trait change (fold posture,
  camera activation), read `safe area` and `reservedRegions` (both through the
  bridge, because egui-winit's safe area is zero without a window scene, §3).
  Then expose a `LayoutEnvironment { width_class, height_class, safe_insets,
  divisions: Vec<Rect>, occlusions: Vec<Rect> }` to the shell.
- Layout rule: never place a control, text caret or selection handle across a
  *division* or under an *occlusion*. On the large inner display in regular width, the shell may use a
  two-pane layout (outline | canvas) split at the division. On the outer
  display it uses the compact shell. Unfolding mid-edit must keep selection,
  scroll position and an open text edit, which is tested in the iPhone Duo
  simulator.
- Avoid size-class-to-device mapping. Per Apple, regular width on iPhone is
  possible.

### 5.4 Lifecycle, persistence and recovery

- **On Suspended:** flush autosave plus a recovery snapshot synchronously
  (bounded by a time budget) and release GPU surfaces as winit requires.
- **On Resumed:** recreate surfaces and validate the security-scoped bookmarks
  for open documents.
- Treat every background transition as a potential kill (§3). The desktop
  crash path (`crash.rs`) stays for panics.
- **Implemented (§17, R1/R2):** the `thinoda-ios` application handler forwards
  `Suspended` (UIKit `willResignActive`) to `ThinodaApp::persist_for_background`.
  That writes a recovery snapshot for every open document, ignoring the idle
  interval, then flushes the recovery store. The recovery lock is kept, not
  released: it is an OS lock that dies with the process, and releasing it
  would break the background flusher. File autosave on Suspended and
  security-scoped revalidation remain P2 bridge work.
- Documents edited in place via Files need `NSFileCoordinator` and
  security-scoped access. This is bridge work.

## 6. iPad (#179) concept: tablet, keyboard, pointer, Pencil

### 6.1 Regular-width shell

The regular-width shell uses a sidebar (documents/outline), the canvas, and
inspector panes that resemble desktop but are touch-sized. It must work under
Split View and Stage Manager resizing. The same size-class rules as §5.3 apply,
so a narrow Slide Over/Split View window falls back to the compact shell.

### 6.2 Keyboard and pointer

- Existing desktop shortcuts (`crates/thinoda-platform/src/keymaps.rs`) map to
  hardware keyboard input through winit. Discoverability (the ⌘-hold overlay
  and iPadOS menu bar) needs `UIKeyCommand`/`UIMenuBuilder` via the bridge.
  This is P4b and can follow plain shortcut support.
- Trackpad/mouse covers hover, right-click context menu, and scroll/pinch.
  Behavior through winit on iPadOS is *unverified* and is measured on device.

### 6.3 Apple Pencil ink — fidelity tiers

Current ink stores optional pressure, but pressure does not yet change width.
Tilt, eraser end, hover, palm rejection and pen-only mode are unsupported
(`docs/FREEFORM.md:231-239,627-640`; `crates/thinoda-canvas/src/ink_input.rs:39-44,208-241`).

| Tier | Source | Delivers | Gate |
|---|---|---|---|
| T0 | egui `Touch.force` (exists) | Drawing with a finger or Pencil, pressure stored | Must work on the simulator and device |
| T1 | Pressure→width in the ink renderer (cross-platform core change) | Variable width on every pressure source | Golden tests on recorded samples |
| T2 | UIKit bridge reading `UITouch.type`, coalesced/predicted touches, altitude/azimuth, estimated updates | Pencil-only mode with palm rejection, smooth 240 Hz strokes, tilt shading, low-latency prediction | Physical iPad and Pencil (§11) |
| T3 | `UIPencilInteraction` (double-tap/squeeze), hover (`UIHoverGestureRecognizer`) | Tool switch, hover preview | Pencil model that supports it |

The ink model must store the extra channels (azimuth, altitude, timestamps,
predicted flag not persisted) **version-gated** in the native format. Older
files must load unchanged. This file-format change needs its own review in P5.

### 6.4 iPad multi-window (owner decision G7: **in scope**)

iPad multi-window is part of #179 acceptance (decision recorded 2026-12-01).
It covers one document per scene, opening a document in a new window, Stage
Manager and Split View with two Thinoda windows, and state restoration for
each scene. It is delivered as **P4c**, after the single-window regular shell
works.

- **Feasibility risk:** the P1 backport attaches to the first connected window
  scene (§3). eframe's multi-viewport support on iOS is *unverified*.
  Multi-scene will need `UISceneDelegate`/`requestSceneSessionActivation` glue
  and explicit selection of the destination scene for each window. Probe a
  second attachment separately as part of G1.
- **Per-scene state:** each scene owns its own document session, undo stack
  and recovery snapshot. Two scenes on the same document either share one
  model or the second opens read-only. This is decided in P4c design, with
  write conflicts handled through `NSFileCoordinator`.
- **Still deferred:** drag and drop between apps and external-display-specific
  layouts. These move to follow-up issues.
- **Status (2026-12-04):** implemented for simulator QA; see §22.

## 7. Feature redesign / defer matrix (both issues)

| Desktop feature | iPhone | iPad | Reason |
|---|---|---|---|
| Native menu bar | Overflow sheet + command palette | iPadOS menu bar via UIMenuBuilder (P4b) | No AppKit menu |
| Multi-viewport windows | Sheets/navigation | Sheets inside a window. **Multi-window via scenes (P4c, §6.4)** | One window per scene |
| File open/save dialogs | Document picker + recents | Same | rfd has no iOS backend. Guideline 2.5.15 |
| Reveal in file manager / open external | `UIApplication.open` only | Same | No process spawning |
| Local AI CLI providers | **Removed** | **Removed** | Guideline 2.5.2, no subprocesses |
| HTTP AI/cloud providers | Keep if G5 passes | Same | Privacy labels, Keychain, ASWebAuth |
| Release-notification checker | **Excluded** | **Excluded** | The store updates the app. Product decision, not a 2.5.2 violation |
| Printing / PDF export | Share sheet export first, print sheet later | Same | No native print module on iOS |
| Single-instance forwarding | Dropped | Dropped. "Open in new window" uses scenes (P4c) | OS-managed |
| Rich clipboard (board/topic HTML payloads) | Plain text first, UIPasteboard rich later | Same | arboard unavailable |
| Plugins/stencil downloads | Built-in definitions only, data-only imports | Same | 2.5.2. JSON stencils are data, but review the wording at G5 |
| Office/draw.io/XMind import/export | Keep (pure Rust) | Keep | Core compatibility goal |
| Ink | T0/T1, phone Pencil later | T0–T3 | Hardware |

## 8. Packaging, signing, toolchain and device gates

- **Toolchain:** stable Rust ≥ 1.95. The workspace declares 1.89
  (`Cargo.toml:27`), but locked eframe/egui 0.37 require 1.95. Targets are
  `aarch64-apple-ios` (device) and `aarch64-apple-ios-sim` (Apple-silicon
  simulator). `x86_64-apple-ios` is not needed for arm64 runners. Use
  `cfg(target_env = "sim")` (Rust ≥ 1.91) or `target_abi` for simulator-only
  code. Xcode 27.1+ is required for iPhone Duo fit.
- **Minimum OS (owner decision, 2026-12-01):** support the **last two major
  iOS/iPadOS versions**.
  - Today that is iOS/iPadOS 26 and 27, so `IPHONEOS_DEPLOYMENT_TARGET=26.0`.
  - The floor rolls forward by one major version each time Apple ships a new
    major release, and the change is recorded in release notes.
  - Simulator CI covers both majors.
  - Device QA needs at least one device on each supported major, or the
    untested major is listed in the acceptance record as unverified.
  - P1 confirms that egui, wgpu and objc2 build against the 26.0 SDK floor.
- **Storage (owner decision G3, 2026-12-01):** documents can live **on the
  device and in iCloud**.
  - *Local:* the app's Documents folder is exposed in Files ("On My
    iPhone/iPad › Thinoda") via `UIFileSharingEnabled` and
    `LSSupportsOpeningDocumentsInPlace`.
  - *iCloud:* an iCloud Documents ubiquity container (`iCloud.io.github.axelwol.thinoda`)
    holds Thinoda's own iCloud Drive folder. In-place editing of files
    anywhere in iCloud Drive or Files works through the document picker with
    security-scoped bookmarks.
  - Writes use `NSFileCoordinator`. Download state, eviction and version
    conflicts (`NSFileVersion`) are surfaced in the UI. Conflicts are never
    resolved silently.
  - Requirements: the iCloud entitlement on the App ID and provisioning
    profile, and a signed-in iCloud test account on the QA devices. Simulator
    iCloud tests are *partial*; acceptance needs a device.
- **Signing:** this needs an Apple Developer Program team, an App ID
  (`io.github.axelwol.thinoda`, decided, §12.1), Apple Distribution certificate,
  provisioning profiles and an App Store Connect API key. The existing macOS
  secrets (`MACOS_CERT_P12`, `APPLE_API_KEY_P8`, …, used by
  `.github/scripts/package_macos.py`) cover Developer ID, not iOS distribution.
  New, separately named secrets are required. `CODE_SIGNING_POLICY.md:10-16`
  manual approval applies unchanged.
- **GitHub environment (owner decision G8, created 2026-12-01):**
  `apple-ios-release`.
  - Protection: requires approval by @AxelWol, and deployments are limited to
    the `main` branch and `v*` tags.
  - The existing macOS settings are *repository-level* secrets and stay
    unchanged.
  - The owner adds these values (names only here, never values):
    - Environment variables: `APPLE_TEAM_ID`, `IOS_BUNDLE_ID`.
    - Environment secrets: `IOS_DIST_CERT_P12`, `IOS_DIST_CERT_PASSWORD`,
      `IOS_PROVISIONING_PROFILE_B64` (an App Store profile that includes the
      iCloud entitlement), `IOS_KEYCHAIN_PASSWORD`.
  - The repository-level App Store Connect API key (`APPLE_API_KEY_P8`,
    `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`) can be reused for TestFlight upload
    if its role allows App Store Connect uploads (App Manager or higher).
    Otherwise, environment-level secrets with the same names override it.
  - Only the P7 `ios-archive` job uses this environment. PR CI jobs need no
    secrets.
- **Privacy:** `PrivacyInfo.xcprivacy` privacy manifest, App Store privacy
  "nutrition" labels, and an export-compliance answer. These must match
  `PRIVACY.md`. No telemetry. Optional AI/cloud traffic is disclosed.
- **Assets:** the existing 152/167/180 touch icons are web icons. Native
  1024-pixel asset-catalog icon generation is now implemented (§15).
  Launch/release asset acceptance remains part of P7.

## 9. GitHub Actions plan (preserves every existing job)

Existing jobs in `ci.yml` (docs, docs-refresh, notices, the 6-entry test
matrix, office, web, pages, fuzz-smoke) and `release.yml`/`package-target.yml`
(signed macOS/Windows/Linux packages) are **not modified**. Additions are new,
separately named jobs, added in this order:

1. **P1 `ios-check`** (CI, every PR): implemented as the separate workflow
   `.github/workflows/ios-p1.yml`, on `xcode-27` (arm64). It installs stable Rust
   with `aarch64-apple-ios` and `aarch64-apple-ios-sim`, runs `cargo check` and
   clippy (`-D warnings`) for both, then links the minimal Xcode host for the
   simulator and device with signing disabled. `cargo check` alone does not
   link the executable, so the Xcode builds also cover entry-point, framework
   and bundle errors. The job needs no secrets. Its unsigned builds passed
   [run 46863186177](https://github.com/AxelWol/Thinoda/actions/runs/46863186177);
   that run skipped startup smoke. Make it required only after the agreed
   green period and G6 budget decision.
2. **P2 `ios-sim-test`**: `cargo test` for the platform-free crates on
   `aarch64-apple-ios-sim` via `cargo-dinghy` or an `xcodebuild test` host,
   plus an `xcodebuild` UI smoke test on an iPhone, iPad and **iPhone Duo**
   simulator from the `xcode-27-arm64` image (label confirmed at G6).
   Screenshots are uploaded as artifacts.
   The simulator matrix covers both supported iOS majors (currently 26 and 27,
   §8) where the runner image provides both runtimes.
3. **P7 `ios-archive`** (release workflow, `environment: apple-ios-release`,
   with required reviewer approval): runs `xcodebuild archive` and
   `exportArchive`, then uploads to TestFlight. It is **never** wired into
   release-please auto-publish until the G8 distribution channel is decided.

Coverage: the current workflows run tests but have **no coverage-reporting
job**. To meet the issues' coverage request, P2 adds a non-blocking
`cargo llvm-cov` report on a host runner for the target-independent code that
iOS adds or changes (the layout environment, iOS shell state machines,
platform-module logic behind traits). The report is uploaded as an artifact,
and a baseline is recorded. P7 decides the regression policy. Bridge/objc2
code and device-only paths are explicitly excluded from the percentage. They
are covered by simulator UI tests and the recorded device runs in §11.

## 10. Phased implementation plan and dependencies

```mermaid
flowchart TD
  P0[P0 remaining owner decisions G2 G6 G8] --> P1[P1 compile + run spike]
  W[Track W: web-on-iOS device matrix] -.informs.-> P3
  P1 -->|G1 continue| P2[P2 bridge, lifecycle, files, pasteboard, OAuth, keyring iOS]
  P2 --> P3[P3 phone compact shell + Duo]
  P2 --> P4[P4 iPad regular shell, keyboard, pointer]
  P3 --> P6[P6 accessibility + localization]
  P4 --> P5[P5 Pencil ink T1-T3]
  P4 --> P4c[P4c iPad multi-window scenes]
  P4 --> P6
  P4c --> P7
  P5 --> P7[P7 packaging, signing, TestFlight]
  P6 --> P7
  P7 --> A178[A178 iPhone acceptance]
  P7 --> A179[A179 iPad + ink acceptance]
  A178 --> P8[P8 docs, README, help, release]
  A179 --> P8
```

*Authorization* gates (owner decisions, §12) are separate from *evidence*
gates (measured exit checks). A phase's exit checks cover only what that phase
builds. Full device matrices are checked once, in the per-issue acceptance
gates A178/A179.

| Phase | Needs (authorization) | Deliverable | Exit checks (evidence) |
|---|---|---|---|
| P0 | — | G2, G3, G7 and G9 decisions are recorded (§12). Still open: G6 recurring simulator cadence/budget and G8 device access/final distribution scope. | Answers recorded. G1 stays open until P1 ends |
| P1 | G2, G8 (a device and a team exist) | iOS arms in `build.rs`. rfd/arboard/print/menu/update/harness gated. Keyring `apple-native` enabled for iOS. Staticlib, single-scene Xcode host (deployment target 26.0), and `.github/workflows/ios-p1.yml`. See the [P1 status](APPLE-IOS-P1-SPIKE.md) for compile and runtime evidence. | On the simulator **and** one physical iPhone: launch, render a sample map, accept touch and soft-keyboard text. The window is attached to a scene with **nonzero safe areas**, and the iPhone Duo simulator resizes the window. A second-scene attach probe on the iPad simulator (input to P4c). The result decides **G1** |
| P2a | Explicit simulator-only exception recorded in §12.1; **does not accept G1** | UIDocumentPicker copy-in/export, local Documents exposed in Files, text/HTML UIPasteboard, active reserved-region occlusions, and the second-scene investigation. No signing or distribution | Unsigned simulator build; local file open/edit/save/export/cancel; rich copy/paste; older-major API fallback; Duo geometry/edge-hit screenshots; second-scene result recorded, including failures |
| P2 remainder | G1 = continue (**accepted 2026-12-03**, §12.1 item 11); G4 for OAuth | Security-scoped edit-in-place/bookmarks (simulator-verified, §21), iCloud Documents ubiquity container with `NSFileCoordinator` and conflict UI (implemented except the conflict-version UI, §23), ASWebAuthenticationSession, external URLs, and the coverage report (§9) | Open/edit/save on device storage, in Thinoda's iCloud container and elsewhere in iCloud Drive. Conflicts surfaced. Physical-device clipboard and R1/R2 evidence. Sign in to one provider only after G4 authorization |
| P3 | — | Compact shell, bottom sheets, gestures, keyboard avoidance, fold- and occlusion-aware layout | Simulator UI tests for compact and Duo inner/outer/partially folded states. Gesture checks on one physical iPhone |
| P4 | — | Regular shell, Split View/Stage Manager, shortcuts, pointer, then the menu bar (P4b) | Simulator UI tests for iPad sizes. Keyboard and pointer checks on one physical iPad |
| P4c | G1 scene probe passed | iPad multi-window: scene delegate glue, one document session per scene, "Open in New Window", per-scene state restoration (§6.4). **Implemented for simulator QA (§22)**; physical Split View/Stage Manager checks pending | Two windows side by side in Split View and Stage Manager on simulator and one physical iPad. Independent undo per window. The same document in two windows follows the P4c rule without data loss |
| P5 | — | Ink T1 (cross-platform), then T2/T3 bridge and a version-gated ink format | Capability-specific ink checks (§11) and old-file round-trip tests |
| P6 | — | VoiceOver through AccessKit's iOS adapter (*unverified* in eframe today, see `ACCESSIBILITY.md:75-105`), Dynamic Type mapping, Reduce Motion, all locales | VoiceOver can open a document, navigate topics and edit text on device, or a gap list is published |
| P7 | G5, G8 | Asset catalog, privacy manifest, entitlements, signing, the `ios-archive` job | Signing acceptance (§11) |
| **A178** | P2, P3, P6, P7 | iPhone acceptance | The full §11 phone matrix on device, recorded |
| **A179** | P2, P4, P4c, P5, P6, P7 | iPad acceptance, including multi-window | The full §11 iPad, multi-window and ink matrix on device, recorded |
| P8 | A178 and/or A179 | README/help/docs/WEB.md/PLAN/BACKLOG updates stating exactly what is verified | Claims match the acceptance records. No claim without evidence |

The iPhone (#178) and iPad (#179) work runs in parallel after P2. **#178 can
be accepted and released without #179's ink or multi-window work**, because
A178 does not depend on P4, P4c or P5. Track W (web-on-iOS device acceptance)
is an approved interim deliverable (G9) and can be recorded independently. Phone Pencil waits for iPhone Duo Pencil availability and
is not part of A178.

## 11. Quality assurance: simulator vs physical device

| Check | Simulator (CI) | Physical device (manual, recorded) |
|---|---|---|
| Compile, unit, bridge tests | ✔ required | — |
| Launch, layout, size classes, safe area, rotation | ✔ iPhone 18 Pro, 18 Pro Max, iPad Air 11/13, iPad Pro 13 | ✔ at least one current iPhone and one iPad |
| iPhone Duo fold/unfold, reserved regions | ✔ Xcode 27.1+ iPhone Duo simulator | Device required before claiming "iPhone Duo supported" |
| Multi-touch gestures, pinch, long-press | Partial (mouse emulation only) | ✔ required |
| Soft keyboard/IME, CJK input | Partial | ✔ required (en, de, ja at minimum) |
| Files/iCloud Drive, security-scoped reopen | Partial | ✔ required |
| Local Documents visible in Files ("On My iPhone/iPad") | ✔ | ✔ required |
| iCloud container: sync between two devices, offline edit, evicted-file download, version conflict surfaced | ✗ not meaningful (no reliable iCloud sync) | ✔ required, two devices on the same test Apple Account |
| Both supported iOS majors (currently 26 and 27) | ✔ both runtimes where available | ✔ at least one device per major, or the gap is recorded as unverified |
| iPad multi-window: two scenes, Split View, Stage Manager, per-scene restore | ✔ UI tests | ✔ required on one physical iPad |
| R1: edit → background (Suspended flush) → kill → relaunch | ✔ (press Home or `simctl` to background, then `simctl terminate`) | ✔ required |
| R2: edit → abrupt kill in foreground → relaunch | ✔ (`simctl terminate`) | ✔ required |
| Cross-app plain-text copy/paste | ✔ | ✔ required |
| GPU memory and thermals, 120 Hz ProMotion | ✗ not meaningful | ✔ required |
| Apple Pencil pressure/tilt/latency/palm rejection | ✗ the simulator has no Pencil hardware | ✔ **only** valid evidence |
| VoiceOver, Dynamic Type | Partial (Accessibility Inspector) | ✔ required |
| Signed TestFlight install | ✗ | ✔ required |

**Recovery pass criteria (R1/R2):**

- The test makes a distinctive edit immediately before the transition.
- R1 must recover that edit exactly.
- R2 may lose at most the documented autosave interval, which P2 fixes; the
  proposal is ≤ 5 s.
- The recovered *content* is compared to the expected content, not just a
  successful relaunch.

**Ink acceptance (P5).** Capability-specific; record the exact Pencil model.

- **Simulator:** only injected/recorded touch samples. These prove the
  pipeline (T1 width curve, format round-trip), never hardware behavior.
- **Pressure-capable Pencil** (Apple Pencil Pro, 2nd gen, or 1st gen on a
  compatible iPad), physical iPad:
  - Strokes follow pressure monotonically.
  - Tilt changes the shading only with T2.
  - With pen-only mode on, a resting palm creates no marks.
  - Perceived latency is no worse than Apple Notes side by side, recorded on
    video at 240 fps if possible.
- **Apple Pencil (USB-C):** produces constant-width strokes with no pressure
  dependence, tilt per T2, and palm rejection. Pressure checks are not
  applicable.
- **T3:** double-tap is tested on 2nd gen/Pro, and squeeze/hover on the
  models that support them. Unsupported models are recorded as N/A, not as
  passes.
- **All:** strokes round-trip through save/reload and export without loss,
  and old files still open unchanged.

**Release-signing acceptance (P7):**

- The archive is signed by the protected workflow with manual approval.
- The TestFlight build installs on a device that was not used for development.
- The privacy manifest validates in App Store Connect.
- The update checker and CLI harness are excluded by **target cfg at module
  and call-site level**. This is verified by:
  - a `cargo tree`/feature check for the iOS target;
  - a compile-time test that those modules are absent on `target_os="ios"`.
- Release builds use thin LTO and strip symbols (`Cargo.toml:77-79`), so an
  `nm` check alone proves nothing. An unstripped link map is supplementary
  evidence only.

Each manual run is recorded as a dated entry in a device-acceptance table in
`docs/WEB.md`-style format under P8. Unrecorded runs do not count.

## 12. Decision gates (owner sign-off required)

| Gate | Question | Recommendation |
|---|---|---|
| G1 | *Evidence gate, decided at the end of P1.* Does eframe/egui-winit on iOS meet the P1 bar on device: launch, render, IME, touch, lifecycle, **scene attachment with nonzero safe areas, Duo resize**? If not, choose between a winit patch/upgrade, a custom winit+egui-wgpu runner, or stopping Track N. | **Accepted 2026-12-03** by the owner on the paired iPhone and iPad (§12.1 item 11). The winit fork and crate-local workarounds are the accepted path |
| G2 | Bundle ID, minimum iOS version, bridge language, and Xcode project location | **Decided:** last two major OS versions, `io.github.axelwol.thinoda`, Rust `objc2` UIKit bindings, and the bridge and host project inside `crates/thinoda-ios` (§12.1). |
| G3 | Document model: app container plus Files exposure, or edit in place only | **Decided:** local device storage and iCloud (§8) |
| G4 | Cloud OAuth redirect: custom scheme or universal link. Provider re-registration | Universal link where providers allow it |
| G5 | Which AI/cloud/stencil features ship in an App Store build, plus privacy labels | HTTP providers opt-in. No CLI. Data-only stencils |
| G6 | CI runner label and minutes budget for macOS jobs | `ios-check` on every PR. Simulator tests nightly + PR label |
| G7 | Is iPad multi-scene part of #179 acceptance? | **Decided: yes** (§6.4, P4c) |
| G8 | Distribution: TestFlight only, App Store, or both. Apple Developer account owner | **Partly decided:** owner account, environment `apple-ios-release` created (§8). Open: channel (TestFlight first recommended), test devices |
| G9 | Is Track W (web-on-iOS device acceptance) an acceptable interim deliverable? | **Decided: yes** |

### 12.1 Recorded owner decisions (2026-12-01, @AxelWol)

1. Support the last two major iOS/iPadOS versions (currently 26 and 27).
2. Support storage on the local device and in iCloud.
3. iPad supports multi-window (part of #179 acceptance).
4. Create GitHub environment settings for the Apple developer account. Done:
   `apple-ios-release` (required reviewer, `main` and `v*` only). The owner
   adds the secret and variable values listed in §8.
5. Track W counts as an interim deliverable.
6. Bundle ID: `io.github.axelwol.thinoda`. This is the same identifier the
   macOS app uses (`crates/thinoda-app/Cargo.toml:86`,
   `.github/scripts/verify_macos_packages.py:164`).
   - It is registered as an explicit iOS App ID with the iCloud capability.
   - The iCloud container is `iCloud.io.github.axelwol.thinoda`.
   - `IOS_BUNDLE_ID` in `apple-ios-release` holds this value.
7. On 2026-12-02, the owner chose Rust `objc2` UIKit bindings and located
   both the native bridge and the Xcode host inside `crates/thinoda-ios`.
8. The owner subsequently selected automatic development signing for the
   paired iPhone and iPad, and the crate-local Return-key workaround rather
   than a new winit fork. Keep signing credentials/profiles out of Git and
   use a command-line/local team override. Real mobile-browser/PWA safe-area
   runs are owner-run using the runbook checklist. These decisions do not
   authorize TestFlight/App Store distribution or close G1.
9. On 2026-12-03 the owner clarified: **G1 is not accepted.** Physical-device
   results are required before advancing work that depends on that gate.
   The owner separately authorized simulator-only UIDocumentPicker/Files,
   UIPasteboard, reserved-region safe areas and the second-scene probe
   (P2a). This exception permits those bridges, not all of P2.
10. G4 is **design/planning only**: no live accounts, credentials, client
    registrations or OAuth implementation. P2a permits no signing changes
    or distribution. Earlier development-install authorization is not
    reused to broaden this simulator-only slice.
11. Later on 2026-12-03 the owner reported that **G1 works on physical
    devices** and asked to continue. G1 is accepted, which unlocks the P2
    remainder except OAuth (still G4) and any Apple portal, entitlement or
    distribution change (still owner-gated). Development builds keep using
    the command-line team override; nothing signing-related is committed.

Still open: G4 callback/provider decisions and implementation
authorization, G5, G6, and G8 final distribution scope.
Paired development devices exist; device access is not release acceptance.

### 12.2 G4 iOS OAuth concept (planning only)

The desktop `NativeLogin::bind` in
`crates/thinoda-platform/src/cloud_auth.rs` binds a loopback TCP listener
and creates `http://127.0.0.1:PORT/callback`. The current `OAuthTarget::Native`
also selects desktop registrations and requires loopback redirects for
OneDrive/Dropbox. Neither contract is an iOS login transport. Do not select
it simply because iOS is a non-WASM target: an authentication sheet can
background the app, and a suspended app cannot reliably service that
listener. RFC 8252 §7.3 describes loopback as primarily a desktop option,
not an iOS app-lifecycle guarantee.

**Proposed transport.** Add a distinct iOS target/registration contract,
and keep UIKit/AuthenticationServices in `thinoda-ios`. An explicit
user action creates an `ASWebAuthenticationSession`, anchored to the
initiating scene's window via its presentation-context provider. Retain the
session until completion, surface cancellation/start failure separately
from provider errors, and complete the existing one-use PKCE transaction
only after exact redirect and state validation. Use the system
authentication session, never an app-owned `WKWebView` password form.
Keep the verifier/state only in memory, reject stale or duplicate
callbacks, and require a fresh sign-in after process termination.

**Callback decision.** Prefer a claimed HTTPS/universal-link callback when
the provider accepts it for a public iOS client. This requires an
owner-controlled HTTPS domain, its `apple-app-site-association` deployment,
an Associated Domains entitlement, and a provider-registered exact callback.
No domain or entitlement is assumed available. Otherwise, evaluate a
reverse-domain custom scheme supported by that provider, register its exact
callback in the iOS app and provider portal, and retain PKCE/state checks.
Do not silently substitute a desktop loopback or browser SPA client.
Confirm the applicable `ASWebAuthenticationSession.Callback` API and
provider behavior on both supported iOS majors before choosing either
path. A universal link must route only to the pending initiating scene,
not every connected scene.

**Provider and storage gates.** Inventory OneDrive, Dropbox and Google Drive
separately: public iOS/native client type, bundle ID, allowed redirect,
PKCE/token endpoint behavior and minimal scopes. Box stays disabled until
its currently unsupported protocol has a separately approved design.
Public client IDs are build configuration, not secrets; no client secret
belongs in an installed app. No provider portal is changed in this task.
Reuse the platform credential-store abstraction with iOS Keychain only
after verifying its accessibility/lifecycle settings: no token fallback to
settings files, logs or clipboard; no iCloud Keychain synchronization by
default; explicit disconnect removes local credentials and handles remote
revocation failures visibly. Reuse refresh/provider-binding and
cancellation protections rather than creating a second token manager.

**Later QA, not performed here.** Unit tests must cover redirect mismatch,
state replay, cancellation, timeout, provider/client mismatch and Keychain
failure. Simulator transport tests use a controlled callback fixture, not
production accounts. After G1/G4 approval, run each authorized provider on
physical iPhone and iPad: background/foreground, cancelled sheet, offline
token exchange, refresh expiry/revocation, app restart, and competing
scene requests. Never capture authorization codes or tokens in evidence.
G5 privacy/ship scope and G8 distribution approval remain separate gates.

Sources: [Apple ASWebAuthenticationSession](https://developer.apple.com/documentation/authenticationservices/aswebauthenticationsession),
[Apple associated domains](https://developer.apple.com/documentation/xcode/supporting-associated-domains),
and [RFC 8252 §§7–8](https://www.rfc-editor.org/rfc/rfc8252.html#section-7).

## 13. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| egui iOS support is limited (IME, accessibility, keyboard avoidance) | Track N blocked | P1 spike with explicit kill gate G1. Track W fallback |
| Pencil fidelity needs bridge code outside winit/egui | P5 slips | Tiered T0→T3. T1 helps every platform |
| No Apple hardware/accounts available to the project | No device QA, no signing | G8. Without devices, nothing beyond "builds in simulator" is claimed |
| App Review rejection (2.5.2, 4.2 minimum functionality) | Distribution blocked | Matrix §7. TestFlight first |
| winit/eframe on iOS assume a single, scene-less window | iPad multi-window (G7) slips | P1 second-scene probe. A winit patch/upgrade or custom runner. P4c is sequenced after the single-window shell so #179 single-window work is not blocked |
| iCloud sync conflicts and evicted files | Data loss or a stalled UI | `NSFileCoordinator`, `NSFileVersion` conflict UI, two-device QA (§11) |
| Rolling two-major OS window | APIs newer than the floor break older-major users | CI on both runtimes. `@available`-style guards. Floor bumped only at a new major |
| macOS CI minutes | Cost | Path-filtered jobs. Nightly simulator runs |
| Native format change for ink channels | Compatibility | Version-gated, with round-trip tests. The draw.io/XMind import is unaffected |

## 14. Rubber-duck critique (retained)

There were two rounds of critique.

- **Author self-review (RD1–RD10):** applied while drafting.
- **Independent rubber-duck review (RD11–RD22):** a separate reviewer agent
  checked the draft against the code at `93b4de29` and the locked crate
  sources. It did source review only, not an iOS build or hardware test. Every
  finding was re-verified against the cited source before it was corrected.

All findings are retained as an audit trail.

| # | Finding | Correction |
|---|---|---|
| RD1 | The draft implied `cargo check --target aarch64-apple-ios` "would show the next errors" from a Windows host. The probe actually failed in cc before reaching the `build.rs` panic, so it proves nothing beyond "needs macOS". | §4 now states exactly what the Windows probe showed. The `build.rs:51` panic is cited from source, not from a run. P1 must reproduce on macOS |
| RD2 | Size classes were used as a device proxy ("regular width = iPad shell"), which contradicts Apple's iPhone Duo guidance. | §5.3/§6.1 select the shell by size class *and* available size only, with no idiom checks. The iPhone Duo inner display may get two-pane |
| RD3 | Claiming VoiceOver works "because AccessKit is enabled" is unsupported. `ACCESSIBILITY.md` marks touch devices "Not evaluated". | P6 marked *unverified*. The exit criterion allows publishing a gap list instead of claiming support |
| RD4 | Simulator results could be read as Pencil/gesture/performance evidence. | §11 table: rows where the simulator is ✗ or partial require device evidence. Unrecorded runs do not count |
| RD5 | The plan touched existing CI jobs (adding the iOS target to the test matrix). | §9: only new jobs. The existing matrix and release workflows are untouched. The archive job is gated and kept out of release-please |
| RD6 | Reusing the macOS Developer ID secrets for iOS distribution is wrong. | §8 requires new, separately named secrets under the existing manual-approval policy |
| RD7 | The ink format extension risked breaking old files and exporters. | §6.3 version gate plus round-trip and old-file acceptance in §11 |
| RD8 | The interim web-on-iOS path was missing, so all value depended on Track N succeeding. | §2 Track W and gate G9 |
| RD9 | The iPhone 18 point sizes and Duo Pencil timing were stated as facts. | §3: only Newsroom/developer facts are stated. Unverified specs are excluded from design inputs, and phone Pencil is deferred |
| RD10 | eframe was assumed as the iOS entry point, but `run_native` does not export the static-library start function winit needs. | §4/§5.1 add the separate `thinoda-ios` staticlib entry. G1 covers the custom-runner fallback |
| RD11 (blocking) | winit creates its window with `initWithFrame:`, but egui-winit's safe area requires a window scene, and Apple's Duo guidance assumes scenes. The plan assumed scene-aware sizing just works. | §3 row added. Scene attachment, nonzero safe areas and Duo resize are P1 exit checks and part of G1. Safe area is read through the bridge. A winit patch/upgrade is budgeted |
| RD12 (blocking) | Phase cycles: P0 required G1, which P1 decides. Phase exits required full device matrices before P6/P7 existed. | §10 separates authorization and evidence gates and gives phases scoped exits. Per-issue gates A178/A179 were added. #178 can ship without ink |
| RD13 (blocking) | MSRV was stated as 1.89, but locked eframe/egui need 1.95. | §4 toolchain row and §8 require Rust ≥ 1.95. Declared MSRV is left as a separate decision |
| RD14 (blocking) | Ink acceptance allowed a USB-C Pencil, which has no pressure. | §3 row added. §11 ink acceptance is now capability-specific, with simulator samples marked pipeline-only |
| RD15 | Occlusion was tied to folding, and regions were refreshed only on resize. | §3/§5.3: the outer camera always occludes. Regions refresh on region and trait changes. Controls avoid occlusions as well as divisions |
| RD16 | `ios-check` used only `cargo check`, which never links the app. | §9 adds an unsigned simulator `xcodebuild build` and a device build without signing |
| RD17 | Coverage was implied to exist already. | §9: there is no coverage job today. A `cargo llvm-cov` artifact, scope, baseline and policy were added. Device-only code is excluded |
| RD18 | Credentials were wrongly called a compile blocker. Keyring already has an iOS Keychain backend. | §4: classified as missing functionality. Enable keyring `apple-native` for iOS first |
| RD19 | "egui text clipboard" is app-local on iOS. | §4/P2: plain-text UIPasteboard moves into P2, with a cross-app copy/paste check in §11 |
| RD20 | The recovery test did not exercise the Suspended flush. | §11 R1 (background→kill) and R2 (abrupt kill), with content comparison and an allowed loss window |
| RD21 | The `nm` exclusion check is meaningless with LTO and strip. | §11: target-cfg exclusion verified by dependency/feature graph and compile-time tests |
| RD22 | The update checker was mislabelled a self-updater that violates 2.5.2. It only reads metadata. | §4/§7: corrected. Exclusion is a product decision |

**Owner-decision update (2026-12-01).** §12.1 changed the scope. The
document was then re-checked for consistency:

- **D1:** multi-window turns the "single window" assumption from a
  simplification into a risk. Handled by the P1 second-scene probe, P4c
  sequencing and the §13 risk row.
- **D2:** the rolling two-major OS floor makes the simulator matrix
  two-dimensional (§9, §11).
- **D3:** iCloud acceptance cannot be proven on the simulator. It needs two
  devices on the same test account (§11).
- **D4:** the environment holds names only. No secret values are in the
  repository or the issues.

## 15. Native iOS app icons

Owner request (2026-12-02): the installed app has no Home Screen icon.
The crate-local Xcode host now uses a generated asset catalog sourced from
Thinoda's existing logo artwork. `cargo xtask icons` regenerates the normal,
dark and grayscale tinted 1024x1024 variants without changing desktop or PWA
artwork. Xcode generates the platform-specific rendered sizes from those
single-size assets; iOS/iPadOS do not need separate legacy scale slots.

The Xcode target compiles the catalog as an app icon. Apple's
[asset-catalog guidance](https://developer.apple.com/documentation/xcode/configuring-your-app-icon/)
allows Xcode to generate current iOS/iPadOS icon sizes from a single 1024-pixel
image. The Any appearance is
an opaque full-bleed icon, the Dark image supplies transparent foreground
artwork, and the Tinted image is grayscale for system recoloring. Apple's
current guidance does not require layered/Icon Composer assets for this
iOS/iPadOS target. CI run 46863186177 successfully compiled the Xcode host for
simulator and device targets; the simulator startup smoke steps were skipped.
The resumed baseline XCTest runs show the installed Home Screen icon on phone
and tablet across iOS 26.5 and 27.2. Explicit Any/Dark/Tinted selection and
inspected screenshots on iPhone 17 Pro/26.5 show the colored Any, black Dark
and system-recolored Tinted icons. The complete runtime/physical-device matrix
remains open; a default Home Screen capture is not all-appearance acceptance.
The owner selected development signing, but no physical run has occurred.
App Store/TestFlight distribution remains unapproved.

## 16. Mobile web/WASM safe areas

Owner request (2026-12-02): the Rust WASM web app also overlaps the system
status area on iOS and Android. The web shell now opts into `viewport-fit=cover`,
uses CSS `env(safe-area-inset-*)` values on all four edges, and passes those
insets to egui in zoom-adjusted coordinates. The app root is constrained and
clipped to egui's safe content rectangle while the canvas stays full viewport,
preserving pointer coordinates. `100dvh` is used where supported so changing
browser viewport height is reflected without fixed device-specific padding.

Automated tests cover CSS inset metadata, pixel-length parsing, all-edge layout
and zoom conversion, and the zero-inset desktop path. The browser reads computed
insets on each frame to follow orientation and viewport/display-mode changes.
Visual and hit-test confirmation on iOS Safari and installed iOS web-app mode,
plus Android Chrome and installed PWA mode in portrait and landscape, remains
pending; do not treat desktop Chromium or simulator screenshots as that device
acceptance.

## 17. Resumed unsigned interaction evidence (2026-12-02)

The Apple branch fast-forwarded to `develop` at `1d85ffc5` before resuming.
The current static library and Xcode host were built in an isolated Mac
worktree without changing the old spike checkout. A simulator-only XCTest
target and shared scheme now make the interaction probes repeatable; no
recurring CI budget, signing setting or distribution workflow was enabled.

| Simulator | Runtime | Measured result |
|---|---|---|
| iPhone 17 Pro | iOS 26.5, 23F77 | 3/3 tests passed |
| iPad Pro 11-inch (M5) | iOS 26.5, 23F77 | 3/3 tests passed |
| iPhone 18 Pro | iOS 27.2, 24B8117 | 3/3 tests passed |
| iPad Pro 11-inch (M5) | iOS 27.2, 24B8117 | 3/3 tests passed |

The final clean matrix is **12/12 passing test executions**. These are
**simulator** results: portrait/landscape transitions, Home/foreground,
explicitly selected Any/Dark/Tinted Home Screen icons, sample-map creation,
ASCII software-keyboard entry, actual Return commit and content restoration
from an already-written recovery snapshot. Earlier baseline runs used blur
commit and remain distinct evidence. The root title was checked through the
editor value, committed document tab and restored document; screenshots show
the edited map and keyboard. The fixture hides desktop inspectors, so it
does not establish a usable default phone shell.

The [local Mac runbook](local-apple-usage.md) records commands, result bundles,
evidence export and the physical/browser acceptance checklist. G1 is not
closed, and P2+ is not silently advanced past G1/G4:

- The pinned UIKit backend emits Return as character text, which egui-winit
  drops. The owner-selected workaround uses eframe's supported external
  application handler API to normalize exact Return events before filtering.
  It forwards the existing press/release pair and leaves named Enter and
  composition text alone. Focused unit tests and Return/snapshot-restoration
  probes on all four simulators pass. Remove the adapter when upstream emits
  `NamedKey::Enter`; retain the existing UIScene backport meanwhile.
  IME/autocorrect and real hardware-keyboard evidence remain missing.
- Restoration after an idle snapshot does **not** prove R1's immediate
  background flush or R2's abrupt edit-loss bound. Dedicated R1/R2 probes
  are recorded below. Simulator process backgrounding is not physical-device
  suspension acceptance.
- Duo resizing, per-document second-scene routing, default compact layout,
  keyboard avoidance, accessibility and physical icon appearance checks
  remain open. Floating phone controls can overflow the available canvas.
- Both physical devices are paired: iPhone 12 Pro and iPad Pro 12.9-inch
  (5th generation), on 27.2.1/24B156. The initial iPhone Developer Mode and
  iPad lock blockers have been cleared: both now report Developer Mode
  enabled and no passcode currently required. The owner's direct install
  request authorizes development-signed installs. A later host inventory
  reports four valid signing identities, superseding the earlier empty
  inventory. The authorized automatic development-signing attempt failed
  with "User interaction is not allowed" and no matching iOS App Development
  profile. The output remains unsigned and was not installed. The owner
  must resolve genuine Xcode/account/Keychain interaction locally; no
  password or key export is requested. Team selection was command-line
  only. TestFlight/App Store are not authorized.
- Browser/PWA checks are owner-run. The published Pages HTML is currently
  older than the safe-area implementation. The owner selected a temporary
  Mac-hosted HTTPS Quick Tunnel, with no account or credential, serving only
  a clean release `dist` from exactly `1d85ffc5`. The release finished at
  2026-12-02 13:25:32 UTC with content identity
  `0.32.0:602a2efacdd8c74f`; the source checkout remained clean.
  External HTTPS returned the exact built HTML, including the safe-area
  markers. The loopback-only server and account-free tunnel are supervised
  with both wall-clock and monotonic 24-hour limits and stop on owner
  results. Desktop rendering was not confirmed because browser access was
  not approved; actual device/PWA startup and interaction remain owner-run.
  No production Pages or `main` publication is authorized.

Self-critique: earlier probes hit invalid accessibility hit points, captured
transitions or asserted the tab title before committing the editor. They are
retained as failed/provisional evidence, not counted as passes. Current probes
use semantic-element frame coordinates, settled captures and actual editor/
committed/restored values. This still does not make the application's
accessibility tree complete or its desktop controls mobile-adaptive.

The first combined Return/icon suite had two passing tests and one runner
termination (`signal term`) before typing; a focused Return rerun passed.
Retain the failed result rather than relabeling it an infrastructure pass.
The icon probe now also restores Clear mode if initially selected and exits
Home Screen editing explicitly. A subsequent iPhone 27 suite passed the icon
and Return probes but failed an exact `RunningBackground` wait after Home;
its eventual application state was not recorded, so the cause is unproven.
The helper now accepts and logs either background or background-suspended
state, rejecting foreground/not-running states. All four clean final suites
passed; every logged Home transition observed `RunningBackground` (state 3).
These reruns do not establish suspended-state acceptance. The runbook retains
the failed attempts separately from the four final passing result bundles.
`create_native` retains eframe's renderer/lifecycle implementation but uses
its external-loop wrapper; close/error behavior is not identical to the
previous `run_native` process-exit wrapper and needs continued lifecycle QA.

### Duo simulator: launch and partial resize evidence

The local iOS 27.2 Duo simulator launches and renders the template chooser
after explicit foreground activation. The initial launch PID and Home Screen
capture alone did not prove rendering. Its advertised integrated displays
were 1398x2034 and 2007x2853 pixels; only the primary display rendered the app
in this probe, while the other capture was black. These are simulator
observations, not verified physical-device specifications or fold behavior.

The advertised `Resizable` display supports `devicectl device appResize`.
The session reported an 800x600 initial scene, but the first capture remained
a black 7680x4320 framebuffer: **initial resize is not accepted**. Subsequent
500x800 and 1000x700 requests produced rendered 1500x2400 and 3000x2100
captures with visibly reflowed template grids. The same app process survived
the session and rendered again after it ended. Process survival and two
working geometries do not turn the initial blank frame into a pass.

The primary Duo capture also exposes a **reserved-region failure**: the
right-side camera/status capsule overlaps chooser content. Do not claim Duo
safe-area acceptance from the normal-phone inset tests or add model-specific
padding. P2's reserved-region bridge/layout work and fold/display-transition
QA remain necessary. Root causes of the blank initial resize and reserved
overlap are not established by these screenshots. Fixtures still hide desktop
inspectors; input, edge hit-testing and multi-window are not accepted here.

### R1/R2 recovery probes (simulator)

The branch was synced to `develop` `8d419f85` first. Two XCTest probes
implement the §11 recovery criteria against the Suspended flush (§5.4):

- **R1** creates a map and waits for its first snapshot. It retypes the root
  as `R1 flushed on Home` and commits with Return, then presses Home
  immediately. It polls the recovery store, kills the app, relaunches and
  restores. It must find the edited title in the restored tab.
- **R2** commits a title and waits 5 s in the foreground. It asserts that
  a snapshot exists, then kills, relaunches and restores.

| Simulator | Runtime | R1 | R2 | Home→snapshot |
|---|---|---|---|---|
| iPhone 17 Pro | iOS 26.5 | pass | pass | 0.00 s; 0.02 s in the full-suite run |
| iPad Pro 11-inch (M5) | iOS 26.5 | pass | pass | 0.00 s |
| iPhone 18 Pro | iOS 27.2 | pass | pass | 0.00 s |
| iPad Pro 11-inch (M5) | iOS 27.2 | failed once, then pass on rerun | pass | 0.00 s |

The full five-test suite then passed on iPhone 17 Pro (iOS 26.5). This
regression-checks the shared retry helper. Screenshots show the
recovery dialog and the restored `R1 flushed on Home` and
`R2 foreground kill` maps.

**What this does and does not prove.** The simulator does not suspend a
backgrounded app under XCTest, so the ordinary 2 s idle snapshot *also* saves
the edit. A negative control with the hook disabled still passed R1, with the
snapshot appearing 0.35–0.89 s after Home. With the hook, the snapshot appears
together with the Home press (0.00–0.02 s on every run). R1 therefore asserts
that no snapshot existed before Home and that the edit is recovered, and logs
the timing. The timing, not the pass/fail result, is what identifies the
flush. Physical-device R1/R2 under real suspension remains required for G1.

**Retained failures.**

- Slow simulators dropped coordinate taps. One example: the "Restore All" tap
  on iPad 27.2, where the dialog had correctly offered `R1 flushed on Home`.
- Another run reported the canvas as missing.
- Taps that open the template, canvas or keyboard now use a bounded 3×10 s
  retry; so does the tap that restores a tab.
- The final iPad 27.2 R1 failure was a 10 s wait for the new map tab during
  a 140 s run with accessibility-server timeouts. That wait is now 30 s. The
  focused rerun passed; the failure remains recorded, not relabeled.

### Physical-device findings: touch offset and phone inspector (2026-12-03)

The owner ran development-signed builds on the iPhone 12 Pro and iPad Pro
(iPadOS/iOS 27.2.1) and reported two defects.

1. **Vertical touch/pointer offset** on both devices. Taps and trackpad or
   Bluetooth mouse clicks hit a nearby toolbar control instead of the
   intended one. The cause was not Thinoda's top safe-area spacing. The
   pinned winit backend returned the *safe-area* rectangle from
   `inner_size`/`inner_position`, so eframe sized the wgpu surface to the
   safe area. UIKit then stretched that surface over the full view, while
   touches are reported in full-view coordinates. The offset grew with the
   inset.
   - **Fix:** `AxelWol/winit` rev `2f65e97b` adds one commit on top of the
     `molenick/winit@94d6a23` UIScene backport. `inner_size` and
     `inner_position` now report the full view, and egui keeps applying
     safe-area insets itself.
   - This supersedes the decision 8 note "no new winit fork" for this
     defect only. The Return-key workaround stays crate-local. Remove the
     patch once a winit release includes both UIScene support and
     full-view sizing.
   - Simulator check: the R1, rotation and software-keyboard probes pass
     on iPhone 17 Pro. The rail probe below taps rail icons by their
     accessibility frames and opens the intended pane.
   - **Still open:** an owner rerun on both physical devices with finger,
     trackpad and mouse taps on small toolbar targets.
2. **The phone inspector could not be closed.** At widths below 600 pt the
   header Format/Symbols toggles are hidden, and the right pane covered the
   canvas with no close control.
   - Compact widths now draw a right-side rail that mirrors the left
     toolbox. It holds Style, Data, Map, Stencils, and FIM when the sheet has
     FIM.
   - The open pane shows only the active tab's name and a close (×)
     button. Tapping the active rail icon again also closes it.
   - The pane is exactly `(width − 128).clamp(200, 320)` pt wide, so the
     toolbox and rail stay visible. Wider layouts (iPhone landscape, iPad)
     keep the desktop header toggles.
   - The first simulator run exposed a Style-tab overflow. The Text
     toggle row (7 icons and a divider, about 261 pt) exceeded the 242 pt
     content width. egui then right-anchored the pane, clipped its left
     edge and shifted the rail. That row now wraps.
   - `compact_inspector_tabs_fit_the_phone_width` (390×800, all four tabs)
     guards against regressions. The XCTest `testCompactInspectorRail`
     passes on iPhone 17 Pro and is skipped on iPad Pro 13 (wide layout).
     Screenshots were reviewed for the closed, Data, Style and closed-again
     states.

## 18. P2a bridge implementation and bounded simulator QA (2026-12-03)

This is the explicit non-gated exception in §12.1, based on `develop`
`2b4315e8`. **G1 is not accepted.** No physical installation, signing
configuration, cloud account, registration or distribution change is part
of this slice. The existing GUI/signing checkout was not modified; the
simulator library and host were built in an isolated Mac worktree.

### Implemented contract

- A main-thread-only host interface connects Thinoda's board/topic clipboard
  and asynchronous Files completion queue to UIKit. Native text and HTML
  occupy the same pasteboard item; reads reject generation changes and
  invalid representations. Cut still verifies the written snapshot before
  removing content. Sheet copy explicitly reports its text-only limitation.
- UIDocumentPicker uses copy-in, not edit-in-place. Document imports are
  size-checked and staged into local Documents with non-overwriting names,
  including compound `.drawio.png` suffixes. Save/Autosave target the local
  copy. New save paths are reserved atomically before asynchronous writes;
  failed writes can leave an empty reservation and are not saved documents.
  Custom extensions without registered UTIs fall back to the file-data type
  rather than becoming impossible to select. Folders are not valid import
  selections. Existing format validation remains responsible for rejecting
  unsupported content.
- One-off exports use a scratch file and a native destination picker.
  Completion/cancellation releases the request and removes its scratch
  file. Local Documents is visible in Files. Picking an iCloud provider is
  not Thinoda ubiquity-container, coordinated edit-in-place, conflict,
  security-scoped-bookmark or offline-reopen support.
- iOS 27.1+ active occlusion regions augment ordinary safe-area insets.
  The installed UIKit headers establish that each frame is in the queried
  view's coordinates and already includes margins. The rectangular app
  layout projects the region to its closest viewport edge, including the
  gap to a floating capsule, and takes the maximum rather than adding the
  inset twice. Dynamic selector/class checks keep iOS 26 on its ordinary
  inset path. No model-specific camera padding or inferred hinge behavior
  is introduced.
- Opt-in diagnostics compile only in debug simulator builds. The committed
  scene manifest stays single-scene; the second-scene investigation uses
  an evidence-only plist override. G4's OAuth concept is §12.2, not an
  implementation or an approval to use desktop loopback OAuth on iOS.

Ordinary egui text-widget and hardware Cmd+V clipboard paths still use the
backend's existing behavior; native board/topic commands do not establish
universal text-widget or cross-app device acceptance.

### QA discipline and retained failures

The app regression suite passes **1152 tests, with 2 ignored** using the
serialized locale setting. The iOS crate's five portable tests pass.
Windows library clippy, Mac simulator-target clippy with `-D warnings`,
and the simulator static-library build pass. The WASM check also passes;
desktop and web platform routing remains separate.

Earlier picker tests selected Thinoda's underlying chooser Cancel instead
of UIKit's control. On the phone, export's initial accessibility Cancel
became a stale element over the loaded provider's overflow button; the
visible export sheet is cancelled by dragging it down. Native Open/Save
labels also follow the system locale, not the app test profile. Preserve
these failed bundles rather than attributing selector failures to the app.

An unsigned XCTest runner additionally executed an old test body after
Xcode logged compilation of a changed source. A fresh derived-data build
and removal of only that simulator test runner produced the expected
picker activities and a passing copy-in probe. The exploratory Main Menu/
Save failures from that runner are not reliable application evidence and
do not establish local edit/save acceptance. The runbook records the
fixture setup and runner-refresh procedure.

A subsequent fresh iPad capture shows the File popup visibly open while its
rows are absent from the native accessibility tree. That is an accessibility
gap, not evidence that the menu failed to open or that safe-area padding
offset the tap. Menu-driven I/O cannot be accepted from those failed label
lookups. Fresh phone probes with both Control-S and Command-S also left
the tab dirty. Their cause is unproven: do not infer a successful Save or a
failed filesystem write from either shortcut. The exploratory Save test
was removed rather than committed as a passing or silently skipped check.
Local create/edit/save acceptance and menu accessibility remain open;
the reserved-name unit test is not a substitute for that acceptance.

Latest completed native evidence, with the copy-in case active on both
targets:

| Target | Result | Retained bundle under `$HOME` |
|---|---|---|
| iPhone 17 Pro / iOS 26.5 | 6 passed | `Thinoda-p2-phone26-uti-data.xcresult` |
| Clean iPad Pro 11-inch (M5) / iOS 27.2 | 4 passed, copy-in failed | `Thinoda-p2-ipad27-uti-data.xcresult` |

Phone coverage includes compact inspector, native open cancellation,
copy-in, export completion, export sheet cancellation and paired text/HTML
pasteboard round-trip. Its eight retained import files match the original
repository fixture byte-for-byte, the completed export contains exactly
`P2 export fixture\n`, and its temporary source is absent. This does not
isolate cancellation cleanup from the later completion test. Reacquire
the app container with `simctl get_app_container` before inspecting files:
the first helper check used a stale UUID; the corrected check passed.

**iPad copy-in remains blocked, not accepted.** On both the original and a
new isolated iPad 27.2 simulator, the native Files picker displays the local
app folder but does not enter it during the automated probe. Native cell
activation, bounded cell/image coordinate taps, runner replacement and
reboot did not establish folder entry. The clean simulator reproduces the
failure with one unchanged original fixture and no imported copy. This
does not establish the failure's cause, implicate the earlier second-scene
probe, or show that the copy-in storage code ran and failed.

SDK inspection also found that `typeWithFilenameExtension:` can return a
dynamic UTI for an unregistered extension instead of `nil`. The bridge now
checks `isDynamic` before choosing its file-data fallback. The simulator
build and clippy pass with that correction, but it does **not** resolve the
iPad folder-entry failure. The active failing test is retained, not skipped
or counted as tablet acceptance.

The tablet's four passes cover actual export completion, native open
cancellation, paired pasteboard representations, and rotation/foreground.
Export completion is delegate-callback evidence, not independent
verification of bytes at the returned tablet destination. Do not equate
it with the phone's stronger byte check.

Preserve the following earlier evidence:

- `Thinoda-p2-phone26-data.xcresult` and
  `Thinoda-p2-phone26-save-command.xcresult`: Control-S and Command-S Save
  failures described above.
- `Thinoda-p2-ipad27-accepted.xcresult`, `-coordinate.xcresult`,
  `-icon-copy.xcresult`, `-verified-v2.xcresult`, and `-fresh.xcresult`:
  failed tablet copy-in attempts, including the first clean-simulator run.
- The `phone26-bounded` and `ipad27-bounded` bundles: a historical
  **10-pass, 1-explicit-skip** matrix, not 11 acceptances. The tablet export
  assertion at that point was UI-only; that skip was subsequently removed.
- `Thinoda-p2-ipad27-export-final.xcresult`: navigation-bar absence passed
  while the scratch file remained. A screenshot exposed the localized
  **Replace / Keep Both / Stop** confirmation still open. The test now
  chooses **Keep Both**, never Replace, and waits for the real delegate
  callback. The temporary `asCopy = false` experiment did not bypass the
  confirmation and was reverted; production exports retain `asCopy = true`.

Debug simulator diagnostics write `p2-picker.txt` only from an actual
pick/cancel delegate callback. The tests require that report before
teardown; device/release builds omit it. The confirmation fix is a test-flow
correction, not evidence of a UIKit callback or filesystem defect.

### Duo reserved-region result and remaining resize failure

The iOS 27.2 Duo simulator now renders its chooser clear of the right-side
camera/status capsule. The geometry trace reports a 466×678 pt viewport,
an 84 pt right exclusion and 34 pt bottom inset; the top inset updates as
system UI settles. The reviewed primary screenshot shows the capsule
outside the application's clipped content, rather than over its controls.
These are observed simulator bounds, not physical hardware specifications.

The same process survived 800×600, 500×800 and 1000×700 resize requests
and return to the primary display. The first 800×600 capture is **still a
black 7680×4320 framebuffer**. The later requests render reflowed chooser
grids at 1500×2400 and 3000×2100 pixels. This confirms a visual reserved-
region improvement and two rendered resizes, not initial-resize or
fold/hinge acceptance. Edge hit-testing at each resized geometry remains
open. The boot monitor also reported `Data Migration Failed` before the
subsequent successful launch; retain that warning rather than calling
this a clean runtime/environment pass.

### Second-scene result: UIKit session creation is not multi-window support

> **Update 2026-12-04:** the blocker below is resolved for simulator QA by
> the P4c implementation in §22 (winit windowless-scene attach plus
> per-scene document routing).

On iPad Pro 11-inch (M5), iOS 27.2, the evidence-only multi-scene manifest
allowed the activation request to succeed. The process survived the 25 s
capture interval. UIKit reported two distinct connected scene sessions:
the initial session retained two windows, while the newly activated session
had **zero windows**, including when foreground-active. The initial window
count is not a count of document editors.

This establishes the P4c blocker, not #179 acceptance: the current
single-event-loop/renderer host does not create an editor for a second
session. P4c needs explicit per-scene window/renderer and document routing,
scene-anchored modal presentation, independent focus/selection/undo, and
defined same-document save/conflict behavior. A successful activation
callback is insufficient. The normal simulator app was reinstalled and its
manifest verified `UIApplicationSupportsMultipleScenes = false` afterward.
The temporary plist and screenshot/logs remain outside Git.

### P2a critique and integration boundary

A separate bounded, read-only implementation review found no blocking
defect in the main-thread host, retained picker delegate, copy-in naming,
paired clipboard representations or guarded inset bridge. This is not
proof of release readiness. The review retained three residual risks:
UIKit import copies rely on system temporary-directory reclamation;
failed/abandoned saves can leave owned empty reservations; and a missing
picker delegate callback could leave the busy request latched (not
reproduced). Future cleanup must track ownership, not sweep arbitrary
zero-byte documents or delete provider originals.

The installed SDK headers were separately checked for the reserved-region
selectors and their queried-view coordinate contract; missing generated
bindings alone are not evidence of a private API. Device/runtime behavior
still needs the stated acceptance. All 19 changed native build-input files
were hash-compared with the Mac worktree used for the final simulator run
and matched exactly.

This is a blocked simulator foundation candidate, not an all-green
integration or completion of #178, #179, P2, iCloud, multi-window or G1.
Tablet copy-in, local edit/save UX, menu accessibility,
cross-app clipboard, provider/offline/conflict cases, physical finger and
pointer hit-testing, hardware keyboard, Pencil, first Duo resize, and
per-scene rendering remain acceptance work. OAuth remains design only.

## 19. P2a blocker localization follow-up (2026-12-03)

This continues the held candidate rather than accepting it. G1 is still
unaccepted; all new execution is unsigned and simulator-only. No signing,
physical-device installation, distribution, or OAuth implementation is
included.

### iPad Files: failure precedes Thinoda's import callback

A plain Objective-C UIKit control, without Rust, winit, or AccessKit,
reproduced the iPad 27.2 local-folder failure using the same bundle identity,
file-sharing configuration, and copy-based `UIDocumentPickerViewController`.
The original Thinoda executable was restored afterward and its hash checked
against the backup. List view also failed, so this is not just grid-cell
geometry. Initializing the picker's `directoryURL` to Documents did not
resolve it; that ineffective production-code experiment was reverted.

DocumentManager/FileProvider logs establish that the tapped object was the
Thinoda folder and that folder navigation was attempted. The next diagnostics
include `Cannot find source for location` for
`FILocalAppContainerNode<Thinoda P1>`, followed by
`Bar layout invariants violated: pickerCancel claimed by 2 slots:
fixedTrailing, trailing`. No successful selection callback reached either
control's delegate or Thinoda's importer.

The actual Thinoda copy-in test **passed on iPad 26.5**. Its original fixture
and imported copy both matched the repository fixture's SHA-256
`d0651e58d5b2eeff85209e9bc3440afdc12e5673f2cdfa4ab607d05eb7170f61`.
The result bundle is named
`Thinoda-p2-ipad27-ipad26-control.xcresult`; despite that historical helper
prefix, the destination really was runtime **26.5**, not 27.2.

The retained 27.2 failures are
`Thinoda-p2-native-control-ipad27.xcresult`,
`Thinoda-p2-ipad27-list-mode.xcresult`, and
`Thinoda-p2-ipad27-preferred-directory.xcresult`; the provider log is
`Thinoda-p2-evidence/ipad27-provider-list-mode.json`. These controls localize
the observed failure to native provider/source navigation before import.
They do **not** establish a universal iPadOS defect, physical-device behavior,
or working iCloud import. The 27.2 copy-in acceptance check remains failed.

### Save: separate keyboard delivery and menu accessibility blockers

The failed Control-S/Command-S attempts do not establish a filesystem error.
The pinned winit revision
`2f65e97b1ae6a8d186858d22792c914a817e8520` implements UIKit
`UIKeyInput.insertText`/`deleteBackward` in
`src/platform_impl/ios/view.rs` (lines 334-356, 542-575), but its iOS backend
has no `ModifiersChanged`, `pressesBegan`, `UIKeyCommand`, `keyCommands`, or
`UIKeyModifier` implementation. egui-winit 0.37 derives its command modifiers
from `ModifiersChanged` (`src/lib.rs`, lines 548-568). Thinoda's Return
normalization forwards other events; it is not consuming Save. A proper
backend hardware-key/modifier path is needed, preserving soft-keyboard,
Return, repeat, key-up, and composition behavior rather than adding a
Save-specific text-input hack.

The new active `testP2LocalSaveThroughMenu` independently tries the actual
menu command. Its first exploratory run used the wrong capitalization;
the selector was corrected to `Main Menu`. Subsequent runs open a visibly
rendered menu but fail finding its File row in native accessibility,
**before Save dispatch**. A retained screenshot shows the popup while the
same run's AX tree contains the Main Menu button but no popup rows.
`Thinoda-p2-phone26-menu-save-v3.xcresult` retains this failure. No successful
save or output bytes are claimed.

There is a concrete source-level mechanism for the missing descendants:

- Thinoda's compact menu uses `MenuButton` in `guarded_menu_button`
  (`crates/thinoda-app/src/ui.rs`), with Main Menu as the clickable anchor.
- egui 0.37 `Popup::anchor_widget` explicitly nests the popup under that
  anchor in the accessibility tree (`src/containers/popup.rs`, lines
  367-373, 642-644).
- accesskit_ios 0.2.1 `filter_for_is_accessibility_element` treats a node with
  a non-scroll action as a leaf **before** checking interactive descendants
  (`src/filters.rs`, lines 27-52).
- Its `accessibilityElements` implementation returns no children for such
  leaves (`src/node.rs`, lines 393-410).

Thus a correctly labeled egui menu can lose its popup descendants at the
native adapter boundary. `Button::atom_ui` already supplies widget metadata;
adding it again does not address this. An adapter/tree correction must
expose actionable popup descendants **and preserve the anchor's own action**
and ordinary static-label collapsing. No registry-cache patch, global
Objective-C swizzle, or unreviewed vendored dependency was substituted for
that work. Native regression checks must cover opening/navigating/dismissing
the menu, Save clearing the dirty tab, and independently verified saved
content; simulator modifier delivery alone cannot accept physical keyboards.

### First Duo resize: capture readiness is not process liveness

A new staged trace retained actual elapsed times, viewport logs, display
ports, PNG dimensions, and full-RGB black-frame checks. In the successful
Thinoda resize session, initial captures completed at 6.91 and 17.98 seconds
were entirely black 7680x4320 images. At 26.59 seconds the image had become
2400x1800 and egui reported an 800x600 viewport, **but every RGB pixel was
still zero**. After a same-size request, the 52.58-second capture showed the
real Thinoda template gallery; subsequent 500x800 and return-to-800x600
captures also rendered. That sequence alone cannot establish whether the
second request was necessary or merely allowed more startup time.

A separate green-background, plain UIKit control removes Rust, winit,
AccessKit, and Thinoda's Metal rendering from the experiment. Its initial
capture was also entirely black at 7680x4320. Without any second resize
request, it subsequently rendered the green control at 2400x1800: the first
nonblack capture completed at 38.32 seconds. Its view, window, and scene
bounds all reported 800x600 at scale 3. This establishes that the initial
oversized black display is reproducible outside Thinoda; it is not evidence
by itself of a Thinoda safe-area or renderer defect.

Two attempts to observe Thinoda for longer without an intervening size
request could not complete that comparison. Both resize sessions exited
with `com.apple.dt.CoreDeviceError` **24001 (0x5DC1)**:
`Resizing is not available on this device right now.` Their initial captures
remain failures, not acceptance. Cold boots also reported
`Data Migration Failed`; these runtime/service conditions and variable host
latency limit generalization. A Thinoda-specific persistent rendering
failure has **not** been excluded by the UIKit control.

The retained evidence directories under `Thinoda-p2-evidence` are
`p2-duo-initial-root`, `p2-duo-initial-long`,
`p2-duo-uikit-long`, and `p2-duo-initial-long-v2`; each has a session log,
capture metadata, and the captures obtained before exit. Pixel summaries
for the completed Thinoda and UIKit traces are retained with the session
artifacts. Stage names such as `start-8s` describe the intended schedule;
use `results.json`'s elapsed seconds, not the filename, for actual timing.
The control's compilation emitted one diagnostic for the deprecated UIKit
`coordinateSpace` accessor; it was an isolated diagnostic executable, not
a production dependency or an all-clean build claim.

Future first-resize QA must use bounded readiness checks for both expected
geometry **and rendered application content**, preserving intermediate blank
frames and reporting latency/timeouts. A PID, an egui viewport log, or PNG
dimensions alone is not a render pass. No fixed latency guarantee, physical
fold/hinge behavior, first-frame acceptance, or P4c per-scene rendering is
established here. The real Thinoda binary was restored, its SHA-256 remained
`7bb6967c52c70fea9d94c16b1f57fa6a0bb8542b76783314a29b950178c2310c`,
and the owned simulator was shut down.

### Follow-up critique and handoff boundary

The controls replace speculative coordinate and filesystem explanations
with narrower boundaries, but they do not repair the upstream keyboard or
accessibility paths, accept the 27.2 provider, or make the first resize green.
In particular, a native control reproducing one symptom cannot exonerate
every application path, and a passing 26.5 import cannot substitute for the
27.2 failure. No ineffective picker workaround was retained, and no
per-command input hack or global accessibility hook was introduced.

The only new application-tree file change in this follow-up is the active
Save-through-menu XCTest; production Rust and dependency pins are unchanged.
All 19 candidate native build-input files, including that test, were
hash-compared with the Mac sources and matched. Its retained failure is a
deliberate acceptance blocker, not a passing regression suite. The original
candidate's passing phone checks are not rerun or relabeled as new evidence.
Keep the integration hold until the provider, keyboard/menu, and resize
acceptance gaps are resolved; G1 and all physical-device gates remain open.

## 20. Save input and menu accessibility resolution (2026-12-03)

Owner decisions applied here: extend the `AxelWol/winit` fork with UIKit
hardware-key and modifier delivery; reshape Thinoda's menu without an
AccessKit fork, swizzle, or command-specific hack; record the iPad 27.2
Files failure as an Apple simulator defect; keep the Duo first-resize
issue open at low priority. G1 remains unaccepted. Everything below is
unsigned simulator evidence; no physical install, signing, distribution,
or OAuth work was done.

### Keyboard: UIKit presses in the winit fork

`AxelWol/winit` branch `thinoda-ios-keyboard`, rev
`93261ec47f5acfec19ba5804b25495a27c001fa9`, sits on top of `2f65e97b`.
It handles `pressesBegan`/`pressesEnded`/`pressesCancelled` (iOS 13.4+
`UIPress.key`) on the winit window. It maps HID usages to physical and
logical keys, and `UIKeyModifierFlags` to `ModifiersChanged`. While a
text field is active, presses that would produce text continue along the
responder chain to `UIKeyInput.insertText`, so nothing is typed twice.
Command/Control shortcuts, modifiers and non-text keys (arrows, Escape,
function keys) are always delivered. Each delivered press also delivers
its release, and focus loss resets held keys and modifiers. egui-winit treats iOS like macOS, so Command is
the command modifier. The workspace `[patch.crates-io]` entry and
`Cargo.lock` now pin that rev. The change is kept small for upstreaming.
Its clippy check runs with `-D warnings` for `aarch64-apple-ios-sim`.

### Menu: detached drill-down popups on iOS

egui's `Popup::from_response` always sets the popup's accessibility
parent to the anchor. accesskit_ios 0.2.1 makes actionable nodes leaves,
so the rows of an open popup never reached UIKit (section 19). On iOS,
`guarded_menu_button` now builds the popup **without an anchor widget**.
Its rows become siblings of the Main Menu button in the AX tree, and the
anchor keeps its own action. Nested submenus can't hang off their row,
so inside this popup submenus render as **drill-down rows**: tapping
`File` replaces the list with File's commands under a `Back` row and a
heading. The popup closes on an outside click, on Escape, or when a
command calls `ui.close()`. Desktop and web keep egui's ordinary nested
menus.
One trade-off is accepted: without an anchor widget, egui can't move
arrow-key focus from the anchor into the popup. Arrow navigation inside
the open popup still works. The kittest
`detached_menus_keep_items_outside_the_anchor_accessibility_subtree`
forces the iOS mode on the desktop harness. It checks that no File-row
ancestor is the anchor, and it covers drill into File, Back and Escape.

### Acceptance evidence: save, relaunch and reopen

The XCTests are `testP2LocalSaveThroughMenu` (Main Menu > File > Save)
and `testP2LocalSaveWithCommandS` (`typeKey:"s"` with Command). Each one:

1. creates a map;
2. requires the tab's dirty marker `• `;
3. saves;
4. waits for the marker to clear;
5. terminates and relaunches the app;
6. requires that the tab is gone;
7. reopens the document via **File > Open Recent**, which needs a clean
   tab.

Both XCTests passed on the iPhone 26.5 and iPad 26.5 simulators. The host
checked the app container's Documents. `P2 local save.thinoda` (702
bytes, SHA-256 `960cdef9…c7493ed9`) and `P2 command save.thinoda` (703
bytes, `e0a2ee5b…7c4535fa`) each contain `manifest.json` and
`content.json`, and each content file includes its map title. The
existing `testSoftwareKeyboardReturnAndSnapshotRecovery` still passes on
the phone. These runs show that a simulated hardware keyboard reaches the
bridge. They do not accept physical keyboards, Smart Keyboard/Magic
Keyboard layouts, IME composition, or VoiceOver user testing on a device.

### Reclassifications

- **iPad 27.2 Files import:** classified as an Apple simulator defect,
  based on the plain-UIKit control in section 19. Simulator investigation
  has stopped. Recheck on the real iPad once development signing works.
  26.5 copy-in stays the simulator coverage.
- **Duo first resize:** still open at low priority, with no new
  evidence. P4c stays the lowest priority.
## 21. G1 accepted; P2 open-in-place (2026-12-03)

The owner reported that G1 works on the paired physical iPhone and iPad
(§12.1 item 11). P2 continues with the remainder in this order: Files
open-in-place (this section), P4c iPad multi-window, iCloud Documents,
external URLs and the coverage report. OAuth stays behind G4. The iCloud
container entitlement is an Apple portal/signing change and needs the
owner's approval before it is added.

### Contract

- **Open** in the Files picker now uses `asCopy = false`; imports and
  other purposes still copy. A file inside the app's own Documents folder
  is delivered directly, so reopening it no longer creates `name (2)`
  duplicates.
- A file outside the container gets security-scoped access and an iOS
  bookmark (`NSURL` bookmark data, which carries an implicit scope on iOS).
  Bookmarks are kept in `in-place-bookmarks.json` in Thinoda's data
  directory, keyed by path, bounded to 64 entries and rewritten atomically.
  If no bookmark can be made, the file falls back to a copy in Documents.
- Before Open Recent, session restore or any other open, the stored
  bookmark is resolved without UI; access starts again and a stale
  bookmark is refreshed.
- `thinoda-platform` keeps a registry of external files. Saves to a
  registered file run inside `NSFileCoordinator` writing (`ForReplacing`).
  Inside the coordinator, Thinoda first tries the usual temp sibling plus
  atomic replace. If the provider folder refuses a sibling
  (`PermissionDenied`), it overwrites the granted file in place. Before
  that overwrite the previous bytes are always copied to the app's
  `in-place-backups` folder (named by a hash of the path), never beside
  the user's file, even when the backup-on-save setting is off; in that
  case the copy is deleted after the new bytes are synced. A `.pending`
  marker stays if the overwrite is interrupted, and the next save then
  keeps the good copy instead of backing up the partial file.
- At launch, paths with stored bookmarks stay in Open Recent although the
  sandbox hides them until the bookmark is resolved on open.
- Desktop, web and in-container iOS saves keep the existing atomic
  write; the refactor is covered by the platform tests.

### Evidence (simulator only)

| Check | iPhone 26.5 sim | iPad 26.5 sim |
|---|---|---|
| `cargo clippy -p thinoda-ios -D warnings` (`aarch64-apple-ios-sim` and `aarch64-apple-ios`) | clean | clean |
| `testP2OpenInPlaceSave`: pick `On My iPhone/iPad › Thinoda In Place › P2 in place.thinoda` in Files' local storage (`group.com.apple.FileProvider.LocalStorage`, outside the app container), edit the root, Command-S, relaunch, Open Recent | passed (58 s) | passed (59 s) |
| Original file SHA-256 before → after | `960cdef9…` → `9aef4754…`, contains `Edited in place` | same |
| Files beside the original after save | only the document (no temp, no `.bak`) | same |
| Copy in the app's Documents | none | none |
| `testP2LocalDocumentOpensDirectly` (renamed from `…CopyIn`) | — | passed; no new `(2)` copy |

The tab title is the original file name, and the reopened tab is clean.
Reopening therefore went through the stored bookmark, not a copy.

### Limits and owner physical-device checks

The simulator does not enforce the app sandbox or security scopes, so
these runs prove the wiring, not the permissions. On the paired devices,
please check:

1. **On My iPhone/iPad:** open a `.thinoda` file from a folder outside
   Thinoda, edit, save, force-quit, reopen from Open Recent and save again.
2. **iCloud Drive (outside Thinoda's folder):** the same steps. Note
   whether the file shows a download or conflict state in Files.
3. **A third-party provider** (for example OneDrive or Dropbox, if
   installed): the same steps. Providers that refuse sibling files take
   the in-place overwrite path.
4. Reboot the device and reopen from Open Recent (bookmark resolution
   after restart).

Known limits:

- Reads are not yet coordinated, and there is no file presenter or
  conflict UI. Both are part of the iCloud phase.
- Access scopes are held until the app exits.
- The in-place overwrite fallback is not atomic; its guard copy lives in
  app storage and is covered only by a platform unit test, because the
  simulator's local provider allows the atomic sibling path.
- Only the 64 most recent external files are remembered.
- An unreachable bookmark falls back to the plain path, and the open
  error is reported as before.

## 22. P4c iPad multi-window (2026-12-04)

G7 put iPad multi-window in scope (§6.4). This section records the
implementation and its simulator evidence. iPhone stays single-window.

### Contract

- `Info.plist` sets `UIApplicationSupportsMultipleScenes`. The scene
  manifest still uses the one winit-backed scene configuration.
- **File › Move to New Window** on iPad asks UIKit for a new scene session
  (`activateSceneSessionForRequest`). The item is disabled when
  `supportsMultipleScenes` is false (iPhone); the failure and unsupported
  messages are translated.
- The AxelWol/winit fork commit `b2151b09` ("attach new windows to a
  windowless scene") makes a new winit window adopt the first connected
  scene that has no window yet, instead of the first scene.
- The host observes `UISceneWillConnectNotification` and
  `UISceneDidDisconnectNotification` and forwards scene ids to the app.
  The app keeps at most one waiting document viewport; it binds to the
  first unbound scene whose window is attached.
- eframe embeds every viewport on mobile. Document windows switch embedding
  off only for their own `show_viewport_immediate` call, so the window gets
  its own UIWindow and wgpu surface. Popups and other viewports inside it
  stay embedded.
- Each window is a normal Thinoda document window, so each document keeps
  its own undo stack and recovery snapshot. A document lives in exactly one
  window; moving it does not duplicate it, so the "same document in two
  windows" case cannot occur.
- Safe areas are applied per scene: egui-winit reports the key window's
  insets to every viewport, so each document window clips to its own
  scene's insets.
- **Closing:** closing a window's last tab destroys its scene session. When
  UIKit disconnects a scene (app switcher, Stage Manager close), pending
  inspector edits are committed and the documents return to the main
  window.
- **Restoration:** each secondary scene stores a marker and, once saved,
  the document path (relative to `$HOME`, because the container path can
  change) in its session `userInfo`. On relaunch a scene with a path reopens
  that document; a scene whose document was never saved is closed. The
  unsaved content is expected to come back through the normal recovery
  snapshot; that path is not yet covered by a test.

### Evidence (simulator only)

| Check | Result |
|---|---|
| `cargo clippy -p thinoda-ios --lib -D warnings` (`aarch64-apple-ios-sim`, `aarch64-apple-ios`) | clean |
| Windows: workspace clippy `-D warnings`, `thinoda-app` lib tests (`--test-threads=1`, 1160 passed, including 6 scene routing tests), `thinoda-platform` tests (279), wasm check, notices check | green |
| `testP4cMoveDocumentToNewWindow`, iPad 26.5 sim (first attempt) | **failed**: SIGABRT in egui `WidgetRects::insert`. The document window was embedded into the root viewport and its widget ids collided. Fixed by the embedding switch above |
| Same test after the fix, run twice | passed both times (28 s, 32 s). Windows 2 → 3, the tab left the main window, and the screenshot shows the moved map full-screen in the new scene. The window count before the move stayed at 2, so restored scenes do not accumulate across runs |
| Same test, iPhone 26.5 sim | skipped (single window) |
| Regressions: `testP2LocalSaveWithCommandS` (iPad), `testP2LocalSaveThroughMenu` and `testCompactInspectorRail` (iPhone) | passed. Earlier save runs on these simulators had failed only because leftover `P2 … save.thinoda` files made the new save `name (2)`; the files were removed before the rerun |
| New crash reports after the fix | none |

### Limits

- **Accessibility:** eframe 0.37 creates an AccessKit adapter only for the
  root window (`init_run_state`); `initialize_window` for other viewports
  does not. VoiceOver therefore sees an empty tree in secondary windows. This
  is an upstream limitation that also affects desktop document windows, so
  the XCTest checks the window count and the main window and keeps a
  screenshot instead of reading the new window's tree. Fixing it needs an
  eframe change, which needs an owner decision.
- Drag and drop of tabs between windows, "Open in New Window" from Files
  and external-display layouts are deferred.
- The main scene ignores restore markers; it always restores the normal
  session.
- The simulator presents a new scene full-screen. Split View and Stage
  Manager layouts are not covered by XCTest.

### Owner physical-iPad checks

1. Open a map, choose **File › Move to New Window**, then place the two
   windows side by side (Split View) and in Stage Manager. Edit and undo in
   each; undo must stay per window.
2. Save the moved document, force-quit Thinoda and relaunch: the second
   window should reopen with the saved document.
3. Repeat with an unsaved new map: the second window should close and the
   content should come back through recovery.
4. Close the second window from the app switcher or Stage Manager: its
   documents must reappear as tabs in the main window without data loss.
5. Close the main window while the second one stays open, then reopen
   Thinoda from the dock.
6. With a hardware keyboard, check that Command-S saves the document in the
   window that has focus.

## 23. iCloud Documents (2026-12-04)

The owner approved iCloud Documents (G3; container
`iCloud.io.github.axelwol.thinoda`). Xcode automatic signing on the Mac
creates the capability and container; no manual portal edits and no
distribution. This section records the implementation and what was
verified.

### Contract

- **Entitlements:** `ThinodaP1/ThinodaP1.entitlements` lists the container
  under `com.apple.developer.icloud-container-identifiers` and
  `ubiquity-container-identifiers`, with `icloud-services = CloudDocuments`.
  Both app build configurations set `CODE_SIGN_ENTITLEMENTS`. No team or
  signing identity is committed.
- **Files visibility:** `Info.plist` declares `NSUbiquitousContainers` with a
  public document scope named "Thinoda", so the folder appears in
  Files › iCloud Drive › Thinoda.
- **Resolution:** at launch a background thread checks
  `ubiquityIdentityToken`, calls `URLForUbiquityContainerIdentifier` and uses
  its `Documents` folder. Without the entitlement, signed-in account or
  network, the result is "unavailable" and nothing else changes.
- **New documents:** Settings › Files › "Save new files to iCloud Drive" is
  on by default (iOS only). When iCloud is available, the first save of a new
  document goes to the iCloud folder. Otherwise, or if reserving the name
  fails, it falls back to the local Documents folder; Settings then shows
  "iCloud Drive is unavailable. New files are saved on this device."
  Existing local documents are not moved.
- **Coordinated writes:** files in the iCloud folder are registered with the
  existing `NSFileCoordinator` write path (§21), like files opened in place,
  so their backups stay in app storage.
- **Evicted files:** opening a document whose content is evicted (only the
  `.Name.icloud` placeholder exists) starts a coordinated read, which
  downloads it, and opens it when the download finishes. Errors appear as
  normal open errors. Recent files keep evicted iCloud documents listed
  (bounded scan: 512 files, 8 folder levels).
- **Conflicts:** saving still runs Thinoda's external-change check, so a
  file changed by another device is not silently overwritten.

### Evidence

| Check | Result |
|---|---|
| Windows: workspace clippy `-D warnings`, `thinoda-platform` tests, `thinoda-app` lib tests (`--test-threads=1`, including the new placeholder scan test), wasm check, notices check | green |
| `cargo clippy -p thinoda-ios --lib -D warnings` (`aarch64-apple-ios-sim`, `aarch64-apple-ios`) | clean |
| Unsigned simulator build: `NSUbiquitousContainers` is in the built `Info.plist`; the app has no entitlements, so iCloud resolves as unavailable and saves stay local | confirmed |
| `testP2LocalSaveThroughMenu`, `testP2LocalSaveWithCommandS` on iPhone and iPad 26.5 sims, `testP2OpenInPlaceSave` (iPhone), `testP4cMoveDocumentToNewWindow` (iPad) | all passed (unsigned, so they exercise the local fallback) |

The first save-test runs failed with "Save did not clear the dirty tab",
both with and without this change: leftover `P2 … save` files from earlier
runs made the new save `name (2)`. After removing them the tests were rerun.

**Not verified:** iCloud itself. Unsigned simulator builds cannot carry the
entitlement, and simulator iCloud sync is not reliable (§11). Everything
iCloud-specific needs the signed device checks below.

### Limits (deferred)

- No in-app iCloud browser (`NSMetadataQuery`); use Files or Recent files.
- No UI for `NSFileVersion` conflict versions; no move of existing local
  documents to iCloud; no reaction to iCloud account changes while running.
- The empty file that reserves a new name is created without coordination.
- A restored secondary window (§22) whose document is evicted closes; the
  document opens in the current window once downloaded.
- A free personal team cannot use the iCloud capability.

### Owner signed-device checks

1. In Xcode select the team for the ThinodaP1 target and let automatic
   signing add the iCloud capability and container. Build and run on the
   iPhone and the iPad, both signed in to the same Apple Account with
   iCloud Drive on.
2. Create a map and save it: it must appear in Files › iCloud Drive ›
   Thinoda, and on the other device.
3. Edit it on one device, save, then open it on the other: the change must
   arrive. Edit on both devices without reopening, then save: Thinoda must
   report the external change instead of overwriting.
4. In Files choose "Remove Download" for the map, then open it from Recent
   files in Thinoda: it must download and open.
5. Turn iCloud Drive off for Thinoda (or use airplane mode before first
   launch) and save a new map: it must be saved on the device, and Settings
   must show the unavailable note.
6. Turn the setting off: new maps must be saved on the device.
## 24. Text input follows selection (2026-12-05)

Owner report from physical devices on release 0.34.0: selecting an object
that can hold text must activate text input. On the iPhone, and on an iPad
without a keyboard, the software keyboard must appear. With a hardware
keyboard, the first printable key starts editing the object. Enter commits;
Shift-Enter inserts a new line.

### Behavior

- When exactly one text-capable object is selected, the canvas asks for text
  input. Text-capable means an unlocked topic that is not an anchor, or a
  board object (card, shape, connector) whose label can be edited. Ink and
  locked objects don't count. A mixed selection (a topic plus board objects)
  or a multi-selection does not raise the software keyboard.
- With a hardware keyboard, typing on a mixed selection keeps the shared
  desktop routing: if exactly one topic is selected, the key starts editing
  that topic even when board objects are also selected. This path was not
  changed for iOS.
- The first typed character starts editing that object, seeded with the
  character. This uses the same type-to-edit path as desktop: topics through
  `begin_edit_with`, board objects through the seeded board-label edit. No
  iOS-only editing code was added.
- Enter commits the edit. Shift-Enter inserts a new line. This was already
  the desktop behavior and is unchanged.
- Escape cancels the edit, as on desktop.
- Clearing the selection (tapping empty canvas), or opening a popup or menu,
  releases the text input, and the software keyboard goes away.

### Mechanism

- `MapView::keyboard_follows_selection` is set only when
  `cfg!(target_os = "ios")`. Desktop and web keep the flag off and behave as
  before.
- While the flag is on and the selection accepts text (or an edit is
  active), the canvas sets egui's `IMEOutput`. egui-winit then calls
  `set_ime_allowed(true)`. The winit fork makes the view the first responder,
  which shows the software keyboard; iOS hides it when a hardware keyboard is
  attached. Typed text arrives through `insertText`, and a software Return is
  normalized to Enter (§20). Shift state comes from the hardware modifiers.
- While text input is active, the fork's window `pressesBegan` hands
  printable presses to UIKit so they come back through `insertText`. Before
  this change, Return was handled the same way. That relied on UIKit turning
  a hardware Return into `insertText "\n"`, and nothing guarantees it does,
  so Shift-Return would also lose its Shift. The AxelWol/winit fork commit
  `0262e1ce` (branch `thinoda-ios-hardware-return`, on top of `b2151b09`)
  treats Return and keypad Enter like other non-text keys: they arrive as
  `NamedKey::Enter` with the current modifiers. This is the only backend
  change; it is iOS-only and upstreamable, and Thinoda pins it in
  `Cargo.toml`. Like Escape, the arrow keys and shortcuts, a delivered
  Return press is not passed on to UIKit's responder chain. egui then
  handles Enter and Shift-Enter exactly as on desktop.
- Evidence limit: the simulator can't confirm this change. With the
  software keyboard visible and no Simulator.app session (Xcode 27 on the
  test Mac doesn't install it), XCTest's hardware `typeKey` delivers
  characters, Tab and Shift. Return, Escape and Delete never reach any app
  responder. An instrumented winit build showed this: those keys produced
  no window or view `pressesBegan`, no `insertText`, no `deleteBackward`,
  and no priority `UIKeyCommand`. Hardware Return, Shift-Return, Escape and
  Backspace therefore need the owner's physical-device check.

### Known limits

- The software keyboard has no Shift-Return, so Return always commits there.
  Multi-line text needs a hardware keyboard.
- Without an active edit, software- and hardware-keyboard keys act like
  desktop keys on the selection. Backspace deletes the selected object
  (undoable), and Return on a selected topic inserts a sibling.
- The input rectangle is the whole canvas. There is no keyboard avoidance,
  so the keyboard can cover the selected object.
- In a multi-selection of one topic plus board objects, typing edits the
  topic, as on desktop.

### QA evidence

| Check | Result |
| --- | --- |
| kittest `touch_keyboard_follows_a_single_text_capable_selection`: flag off → no request; card, shape → request; empty selection → none | passed |
| kittest `touch_keyboard_stays_up_while_typing_seeds_and_enter_commits`: seeded shape label, Shift-Enter newline, Enter commit; seeded topic title | passed |
| rustfmt, `cargo clippy --workspace --all-targets -D warnings`, `cargo test -p thinoda-canvas`, `cargo test -p thinoda-app --lib -- --test-threads=1`, wasm check of `thinoda-web` | all green on Windows |
| XCTest `testTextInputFollowsSelection`, iPhone 17 Pro (iOS 26.5) and iPad simulators: the software keyboard appears on selection; software typing seeds the edit and Return commits; hardware characters "Hw" seed the editor; deselect hides the keyboard | passed on both |
| Hardware Return, Shift-Return, Escape and Backspace in the simulator | **not testable**: XCTest's special keys never reach the app (see Mechanism) |
| Full UI-test regression on the iPhone and iPad simulators | iPhone: 15/15 passed. iPad: 15/16 passed; `testP2ExportPickerCancellation` (swipe-to-dismiss of the export sheet) fails 3 of 3 runs, and also fails on the develop base `b632be48` without this change, so it is a pre-existing iPad failure. |

### Owner device checks

1. iPhone: select a topic, then a shape and a card. The software keyboard
   must appear each time. Type a word and press Return: the object must show
   the word and the edit must end.
2. iPad without a keyboard: the same as step 1.
3. iPad with a Magic Keyboard or other hardware keyboard: no software
   keyboard. Select an object and type: editing starts with the first key.
   Shift-Return inserts a new line; Return commits; Escape cancels;
   Backspace deletes the last character while editing. These hardware keys
   are verified only on the device (see Mechanism).
4. Tap empty canvas: the keyboard goes away.
5. Cmd-S and other shortcuts still work while an object is selected.
