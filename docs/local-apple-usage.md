# Local Mac: build and run the iOS P1 spike

This is the unsigned `Thinoda P1` simulator app, not an App Store or
TestFlight release. Run the build on an Apple Silicon Mac, not on the
Windows machine used to connect to it. No Apple Developer login, signing
certificate, or provisioning profile is needed for the simulator.

## Mac setup

The local test Mac reports an Apple M2 (`Mac14,2`, ARM64) with 8 GiB RAM,
macOS 27.2.1 (26B131), Xcode 27.2 (27B52), and the iOS and iOS Simulator 27.2
SDKs. The available simulator runtimes were iOS 27.0 and 27.2 (including a
separate iPhone Duo runtime); no iOS 26.x simulator was available. The host
app's deployment floor remains iOS 26.0. Apple Git 2.54.0 and Rust/Cargo
1.99.0 were installed, including `aarch64-apple-ios-sim` and
`aarch64-apple-ios`.

Connect from a terminal with `ssh <mac-user>@<mac-lan-address>` or use
Terminal on the Mac directly. Verify the SSH host key and enter any password
at the prompt. This run used Windows PowerShell with Paramiko for
noninteractive SSH and SFTP, with host-key verification against the existing
`known_hosts`. Keep LAN login details and credentials out of Git. The Mac had
a logged-in GUI session during this run; use **Device Hub** for manual
interaction with the iOS simulators. On this Mac the GUI tool is named
Device Hub, not Simulator. The Xcode CLI and runtime names still use
"Simulator".

On the Mac, check the selected tools and available simulators:

```sh
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
uname -m
sysctl hw.model hw.memsize machdep.cpu.brand_string
sw_vers
xcode-select -p
xcodebuild -version
xcodebuild -showsdks
rustc --version
rustup target list --installed
xcrun simctl list runtimes
xcrun simctl list devices available
df -h "$HOME"
```

`xcode-select -p` resolved to `/Applications/Xcode.app/Contents/Developer`.
If it points at Command Line Tools only, select the full Xcode for the shell
with `export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`.
If the simulator runtime is missing, install it from Xcode Settings.
If the Rust simulator target is missing, run
`rustup target add aarch64-apple-ios-sim`.

## Build the unsigned ARM64 simulator app

The commands use an isolated checkout and write logs beside it. Use a
revision that includes the `UIScene` manifest, the pinned winit backport,
and the simulator-specific wgpu limit adjustment.
Keep `IPHONEOS_DEPLOYMENT_TARGET=26.0` set during Cargo builds so native
dependencies use the same OS floor as the Xcode host.

```sh
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
export IPHONEOS_DEPLOYMENT_TARGET=26.0
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0

ROOT=$(mktemp -d "$HOME/Thinoda-ios-p1.XXXXXXXX")
git clone --single-branch --branch axelwol-apple-platforms-concept \
  https://github.com/AxelWol/Thinoda.git "$ROOT/source"
cd "$ROOT/source"
git rev-parse --short HEAD

unset CARGO_TARGET_DIR
cargo build --locked -p thinoda-ios --target aarch64-apple-ios-sim \
  > "$ROOT/cargo.log" 2>&1
```

Continue only after Cargo succeeds. On failure, see `"$ROOT/cargo.log"`.
Disabling Rust debug info and incremental compilation saved disk space on
the test Mac, which started with about 14 GiB free. Leave `CARGO_TARGET_DIR`
unset so the archive lands in the checkout's `target` directory, where the
Xcode project looks for it.

```sh
xcodebuild -project crates/thinoda-ios/apple/ThinodaP1.xcodeproj -scheme ThinodaP1 \
  -configuration Debug -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath "$ROOT/xcode" ARCHS=arm64 \
  CARGO_TARGET_SUBDIR=aarch64-apple-ios-sim/debug CODE_SIGNING_ALLOWED=NO \
  build > "$ROOT/xcode.log" 2>&1
```

Check `"$ROOT/xcode.log"` for `BUILD SUCCEEDED`. `ARCHS=arm64` keeps
Xcode from asking for an Intel slice that the Rust archive does not contain.

## Install and launch in Device Hub

Open **Device Hub** from Xcode on the Mac and select the iPhone 18 Pro or
iPad Pro 11-inch (M5) on iOS 27.2. Tap **Thinoda P1** on its Home Screen; it
is already installed from the smoke test. Use the Mac's Terminal (not a shell
on the Windows machine) for the `xcrun simctl` commands below.

Alternatively, use the UDID from `xcrun simctl list devices available` to
select the desired model and runtime. Boot one simulator at a time: running
two on this 8 GiB Mac caused heavy swapping and stalled simulator commands.
First boot can take several minutes while the runtime migrates its data. In
the same shell where `ROOT` is set:

```sh
SIM='<simulator-udid>'
APP="$ROOT/xcode/Build/Products/Debug-iphonesimulator/ThinodaP1.app"
BUNDLE=io.github.axelwol.thinoda

file "$APP/ThinodaP1"
xcrun vtool -show-build "$APP/ThinodaP1"
xcrun simctl bootstatus "$SIM" -b
xcrun simctl install "$SIM" "$APP"
launch=$(SIMCTL_CHILD_RUST_BACKTRACE=1 \
  SIMCTL_CHILD_RUST_LOG=eframe=debug,egui_wgpu=debug xcrun simctl launch \
  --terminate-running-process \
  --stdout="$ROOT/ThinodaP1-$SIM.stdout" \
  --stderr="$ROOT/ThinodaP1-$SIM.stderr" "$SIM" "$BUNDLE") || exit 1
printf '%s\n' "$launch"
sleep 45
xcrun simctl io "$SIM" screenshot "$ROOT/ThinodaP1-$SIM.png"
ps -p "${launch##* }" -o pid=,etime=,comm=
```

Use Device Hub to interact with the booted simulator. To diagnose a launch
failure or a blank screen, inspect the screenshot, stderr, and recent
simulator log:

```sh
tail -n 40 "$ROOT/ThinodaP1-$SIM.stderr"
xcrun simctl spawn "$SIM" log show --last 5m --style compact \
  --predicate 'process == "ThinodaP1"'
/usr/libexec/PlistBuddy -c 'Print :UIApplicationSceneManifest' "$APP/Info.plist"
```

`simctl launch` returning a PID is not a pass by itself. Verify the process
is still running and the screenshot shows Thinoda, not the Home Screen.
An earlier screenshot can be black while the app starts. If it stays blank,
`sample "${launch##* }" 2 -file "$ROOT/ThinodaP1-$SIM.sample"` can capture a
live stack, and `~/Library/Logs/DiagnosticReports` may contain a crash report
if the process exited.

When finished, `xcrun simctl shutdown "$SIM"` stops the selected simulator
without erasing it. No simulator data reset is required.

## Baseline before the scene fix (2026-12-02)

Cargo and Xcode built `084ded63` successfully. `file` identified an ARM64
Mach-O executable and `vtool` reported `IOSSIMULATOR`, minimum OS 26.0, SDK
27.2. The isolated workspace used about 2 GiB and the `.app` was about 121 MiB.
The build and local evidence are in `$HOME/Thinoda-ios-p1.DGWEq8GK` on the Mac.

The app installed on both the iPhone 18 Pro and iPad Pro 11-inch (M5)
simulators on 27.2. On each, `simctl launch` returned a PID, but the process
exited before rendering and the screenshot showed the Home Screen. Both
`iphone-app.log` and `ipad-app.log` captured the same UIKit error:

> Application failed to launch: UIScene life cycle is required for apps built with this SDK.

The baseline `Info.plist` did not have `UIApplicationSceneManifest`. The
fix declares a single `UIWindowScene` in the host and uses the pinned
[winit 0.30.13 backport](https://github.com/molenick/winit/commit/94d6a23c425023810a0879aa7a03abb2e4f1decc)
to attach the Rust window to that scene. Keep multiple scenes disabled
until the app can route each window to its own scene and document session.

## Startup after scene adoption

The scene-aware host got past the UIKit rejection but still exited.
Local iPhone stderr and the [hosted startup probe](https://github.com/AxelWol/Thinoda/actions/runs/46842389356)
both captured `Limit 'max_inter_stage_shader_variables' value 16 is better than allowed 15`.
The simulator now caps just that wgpu device request at the selected
adapter's limit. The device build keeps eframe's default renderer settings.

On 2026-12-02, the unsigned build with both fixes stayed alive and rendered
Thinoda's template chooser on the local **iPhone 18 Pro** and **iPad Pro
11-inch (M5)** simulators, both on 27.2. The 45-second screenshots and stderr
logs are under `render-confirmation/` in the Mac workspace above. An iPhone
relaunch without reinstalling also rendered. Both simulators were shut down
after the test; `Thinoda P1` remains installed on them.

Those initial screenshots showed the status bar overlapping the toolbar.
The native iOS shell now refreshes UIKit's safe-area insets each frame and
constrains its content to egui's safe rectangle, rather than the full-screen
root UI. Insets are converted from UIKit points to egui points at the
current UI zoom; no fixed device-specific status-bar height is used.

On 2026-12-02, the corrected build was installed on the same iPhone and iPad
27.2 simulators. Both processes stayed alive, and the retained portrait
screenshots show the system status bar above, not over, Thinoda's toolbar.
Evidence and build/Clippy logs are in `safe-area-confirmation/` in the Mac
workspace. The iPad already had an unsaved-work recovery dialog; its data
was not discarded. The rebuilt app remains installed.

Self-critique: setting input insets alone did not move the menu because
egui 0.37's root UI covers the full viewport. The iOS shell also constrains
the app's layout and clipping to the safe content rectangle. The focused
regression test checks actual menu placement, changing insets and UI zoom,
not only the reported inset values.

eframe still logged that it could not find a directory for its own UI state.
This is not G1 acceptance. iOS 26.x, touch and keyboard input,
background/resume, actual rotation, Duo resizing, iPad multi-window, and
physical devices were not validated.

The [iOS P1 workflow](../.github/workflows/ios-p1.yml) can also collect
unsigned startup screenshots and logs on the Apple runner. Enable
`simulator_smoke` on manual dispatch, or include `[ios-p1-smoke]` in the
head commit message of a push. Normal PR and push builds do not run the
simulator smoke check. Inspect the `ios-p1-smoke` artifact to confirm the
app UI rendered; a surviving process alone is not sufficient.
