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
a logged-in GUI session during this run; use it for manual interaction in
Simulator.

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

The commands use an isolated checkout and write logs beside it. They pin the
revision used for the local test; use a different commit explicitly to test
newer code. Keep `IPHONEOS_DEPLOYMENT_TARGET=26.0` set during Cargo builds so
native dependencies use the same OS floor as the Xcode host.

```sh
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
export IPHONEOS_DEPLOYMENT_TARGET=26.0
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0

ROOT=$(mktemp -d "$HOME/Thinoda-ios-p1.XXXXXXXX")
git clone --single-branch --branch axelwol-apple-platforms-concept \
  https://github.com/AxelWol/Thinoda.git "$ROOT/source"
cd "$ROOT/source"
git checkout --detach 084ded638de4a7b4a0b664364abe7597ea58f661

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
xcodebuild -project apple/ThinodaP1.xcodeproj -scheme ThinodaP1 \
  -configuration Debug -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath "$ROOT/xcode" ARCHS=arm64 \
  CARGO_TARGET_SUBDIR=aarch64-apple-ios-sim/debug CODE_SIGNING_ALLOWED=NO \
  build > "$ROOT/xcode.log" 2>&1
```

Check `"$ROOT/xcode.log"` for `BUILD SUCCEEDED`. `ARCHS=arm64` keeps
Xcode from asking for an Intel slice that the Rust archive does not contain.

## Install and launch in Simulator

Use the UDID from `xcrun simctl list devices available` to select the desired
model and runtime. Boot one simulator at a time: running two on this 8 GiB
Mac caused heavy swapping and stalled simulator commands. First boot can
take several minutes while the runtime migrates its data. In the same shell
where `ROOT` is set:

```sh
SIM='<simulator-udid>'
APP="$ROOT/xcode/Build/Products/Debug-iphonesimulator/ThinodaP1.app"
BUNDLE=io.github.axelwol.thinoda

file "$APP/ThinodaP1"
xcrun vtool -show-build "$APP/ThinodaP1"
xcrun simctl bootstatus "$SIM" -b
xcrun simctl install "$SIM" "$APP"
launch=$(xcrun simctl launch "$SIM" "$BUNDLE") || exit 1
printf '%s\n' "$launch"
sleep 8
xcrun simctl io "$SIM" screenshot "$ROOT/ThinodaP1-$SIM.png"
ps -p "${launch##* }" -o pid=,etime=,comm=
```

Use `open -a Simulator` from the Mac's graphical session to interact with
the booted simulator. For repeat runs, use `simctl launch` again; add
`--terminate-running-process` before the UDID if you specifically want a
fresh process. To diagnose a launch failure or a blank screen, inspect the
screenshot and the app's recent simulator log:

```sh
xcrun simctl spawn "$SIM" log show --last 5m --style compact \
  --predicate 'process == "ThinodaP1"'
/usr/libexec/PlistBuddy -c 'Print :UIApplicationSceneManifest' "$APP/Info.plist"
```

`simctl launch` returning a PID is not a pass by itself. Verify the process
is still running and the screenshot shows Thinoda, not the Home Screen.

When finished, `xcrun simctl shutdown "$SIM"` stops the selected simulator
without erasing it. No simulator data reset is required.

## Results on the local Mac (2026-12-02)

Cargo and Xcode built `084ded63` successfully. `file` identified an ARM64
Mach-O executable and `vtool` reported `IOSSIMULATOR`, minimum OS 26.0, SDK
27.2. The isolated workspace used about 2 GiB and the `.app` was about 121 MiB.
The build and local evidence are in `$HOME/Thinoda-ios-p1.DGWEq8GK` on the Mac.

The app installed on both the iPhone 18 Pro and iPad Pro 11-inch (M5)
simulators on 27.2. On each, `simctl launch` returned a PID, but the process
exited before rendering and the screenshot showed the Home Screen. Both
`iphone-app.log` and `ipad-app.log` captured the same UIKit error:

> Application failed to launch: UIScene life cycle is required for apps built with this SDK.

The built `Info.plist` has no `UIApplicationSceneManifest`. Adopt the scene
lifecycle and verify that winit attaches its window to a `UIWindowScene`
before retesting launch and rendering. The iOS 26 runtime, touch and
keyboard, safe-area measurements, iPhone Duo resizing, iPad multi-window,
and physical devices were not validated. Both test simulators were shut down
without erasing the installed app.
