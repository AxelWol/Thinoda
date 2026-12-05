_Last updated: 2026-12-04 12:02:09 UTC (non-binding repository metadata)._ <!-- docs-stamp -->

# Local Mac: build and run the iOS P1 spike

This is the unsigned `Thinoda P1` simulator app, not an App Store or
TestFlight release. Run the build on an Apple Silicon Mac, not on the
Windows machine used to connect to it. No Apple Developer login, signing
certificate, or provisioning profile is needed for the simulator.

## Mac setup

The local test Mac reports an Apple M2 (`Mac14,2`, ARM64) with 8 GiB RAM,
macOS 27.2.1 (26B131), Xcode 27.2 (27B52), and the iOS and iOS Simulator 27.2
SDKs. At the initial smoke test, the available runtimes were iOS 27.0 and
27.2 (including a separate iPhone Duo runtime); iOS 26.x was not installed
then. The resumed inventory on 2026-12-02 also includes iOS **26.5** (23F73
and 23F77) and 27.1. Use the actual runtime/build from each result bundle
rather than assuming an OS from the simulator's display name. The host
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

Use an existing authorized SSH key or agent for unattended runs; never put
passwords, key contents or profiles in commands, logs or Git. A changed LAN
address is not permission to bypass host-key checking. The P2a runs use an
isolated worktree so the owner's development-signing edits and Xcode GUI
checkout are not overwritten.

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

### P2 simulator bridge checks

G1 was accepted on 2026-12-03 after the owner's physical-device run. The
simulator probes below remain unsigned; device installs keep using the
command-line team override and commit no signing settings.

The XCTest target has `testP2PasteboardRepresentations`,
`testP2FilesPickerCancellation`, `testP2ExportPickerCancellation`,
`testP2ExportPickerCompletes`, `testP2LocalDocumentOpensDirectly` and
`testP2OpenInPlaceSave`. The open-in-place test expects
`On My iPhone/iPad › Thinoda In Place › P2 in place.thinoda` (a saved mind
map) in the simulator's Files local storage before it runs.
Run them with the same unsigned simulator destination/result-bundle
commands as the interaction tests below. Each keeps screenshots.
The export-cancellation gesture is a phone sheet drag; it is not an iPad
popover-dismissal check. System Files labels follow the simulator's language,
independently of Thinoda's English test profile.

`testP4cMoveDocumentToNewWindow` (iPad only; skipped on iPhone) moves the
open document to a second scene and keeps a `p4c-new-window` screenshot.
The save tests expect a fresh name: remove leftover `P2 local save*` and
`P2 command save*` files from `$DATA/Documents` before rerunning them,
otherwise Thinoda saves `… (2)` and the reopen check fails. The physical-iPad
multi-window checklist is in `APPLE-PLATFORMS-ISSUES-178-179.md` §22.

Before copy-in, install the app and seed the repository's non-sensitive
fixture into this **simulator** container:

```sh
DATA=$(xcrun simctl get_app_container "$SIM" io.github.axelwol.thinoda data)
mkdir -p "$DATA/Documents"
test -e "$DATA/Documents/affinity-diagram.thinoda" ||
  cp crates/thinoda-web/tests/fixtures/affinity-diagram.thinoda "$DATA/Documents/"
```

Afterward, compare the original and the newly imported, suffixed copy with
the fixture. A successful export must contain `P2 export fixture` followed by
a newline in Documents, with no remaining `tmp/Thinoda P2 export.txt`.
Remove only that known fixture output before repeating the export-completion
test, or explicitly handle Files' overwrite confirmation.

An unsigned runner was observed executing an old test body even after
Xcode logged compilation of the new source. If activities contradict the
checked-in test, remove **only the simulator test runner**, use fresh derived
data, and rerun. Do not count the stale run as application evidence:

```sh
xcrun simctl uninstall "$SIM" io.github.axelwol.thinoda.uitests.xctrunner
```

Use `clean test` for a final unsigned run and retain its new result bundle.
Reacquire `simctl get_app_container` after the run before checking files:
Xcode's reinstall can change the container UUID.

The final phone bundle `~/Thinoda-p2-phone26-uti-data.xcresult` passes the
five bridge tests above plus `testCompactInspectorRail`. All eight retained
import copies match the original fixture, and export bytes/scratch cleanup
were checked against the current container. This is not local edit/save or
physical-device acceptance. Exploratory Control-S and Command-S Save probes
both left a dirty tab; their failed bundles are retained as
`Thinoda-p2-phone26-data.xcresult` and
`Thinoda-p2-phone26-save-command.xcresult`. File popup rows also render
without appearing in the native AX tree. Do not treat either keyboard probe
or failed menu-label lookup as proof of the filesystem's behavior.

Both blockers are now resolved on the simulators; see section 20 of
`APPLE-PLATFORMS-ISSUES-178-179.md`. On iOS, menus open detached from
their anchor and drill into submenus (`File` > commands, with `Back`),
so their rows appear in native accessibility. The winit fork delivers
hardware keys and modifiers. `testP2LocalSaveThroughMenu` and
`testP2LocalSaveWithCommandS` both save, relaunch and reopen through
File > Open Recent. They pass on the phone and iPad 26.5 simulators:

```bash
for c in testP2LocalSaveThroughMenu testP2LocalSaveWithCommandS; do
  bash ~/Thinoda-p2-evidence/single-native-ui-test.sh "$SIM" "$c" "tag-$c"
done
```

The helper then lists the saved `P2 * save*.thinoda` files in the app
container's Documents, with sizes and SHA-256 hashes. The earlier failed
bundles listed above are retained as history.

The owner classified the iPad 27.2 failure below as an Apple simulator
defect. Simulator investigation has stopped; recheck it on the real iPad
once development signing works.

On both the original and a new isolated iPad 27.2 simulator, local-folder
entry still fails in the copy-in probe. Native cell activation, bounded
cell/image coordinate taps, reboot and a fresh runner did not establish
folder entry. `~/Thinoda-p2-ipad27-uti-data.xcresult` has **four passes and
one failure**, not a skip. Its original fixture is unchanged and no import
copy was created. The earlier failed `-accepted`, `-coordinate`,
`-icon-copy`, `-verified-v2`, and `-fresh` result bundles remain under
`$HOME`; the older `-bounded` skip is historical, not final coverage.
The SDK-correct dynamic-UTI fallback does not resolve this failure. Tablet
copy-in needs the picker to return a document and original/copy bytes to
match before acceptance.

A plain UIKit control without Rust/winit/AccessKit reproduced the 27.2
folder-entry failure before its delegate callback. Provider logs record
the correct folder tap followed by a missing location source. List view
and a preferred-Documents-directory experiment also failed; the ineffective
code change was reverted. The actual Thinoda test passed on **iPad 26.5**
with byte-identical original/imported fixtures. Its historical result name,
`Thinoda-p2-ipad27-ipad26-control.xcresult`, must not be reported as a 27.2
pass. Neither that pass nor the native control accepts 27.2 or iCloud.

For Duo resize probes, do not accept a live PID or the requested PNG size
as rendering evidence. A follow-up capture was correctly sized at
2400x1800 yet entirely black. A plain UIKit control also began with an
oversized black capture and later rendered without another size request.
Use bounded geometry **and application-content** readiness checks; preserve
blank intermediates and actual elapsed times. Two longer Thinoda probes
failed with CoreDevice error 24001, `Resizing is not available on this
device right now`; first-resize acceptance remains open. See section 19
of the Apple-platform contract for the control results and limits.

The four tablet passes cover delegate-observed export completion, open
cancellation, pasteboard and rotation. An export's hidden navigation bar
is insufficient: Files can still display **Replace / Keep Both / Stop**.
The test chooses **Keep Both**, never Replace, and requires the actual
completion report. Tablet destination bytes are not independently verified;
do not equate that with the phone's stronger check. This candidate remains
blocked rather than ready for an all-green integration.

Debug simulator builds also accept `THINODA_IOS_SIM_PROBE` in their launch
environment: `clipboard`, `open`, `export`, `geometry`, or `scene`. These
diagnostics are absent from device/release builds. They log
`THINODA_P2_PROBE` and, for geometry/scene investigations,
`THINODA_P2_GEOMETRY` or `THINODA_P2_SCENES`. With `THINODA_HOME` set to a
test profile, the one-shot bridge result is written to `p2-probe.txt` there.
Open/export completion or cancellation writes `p2-picker.txt` from the real
delegate callback; UI tests wait for it before terminating the app.
The clipboard probe replaces the simulator's shared clipboard with a
non-sensitive fixture. It verifies native text/HTML representations, not
cross-app physical-device acceptance.

Files uses **import a copy**, not edit in place. Opened documents are copied
into the app's local Documents folder without overwriting existing names;
Save/Autosave affect that copy. The folder is exposed under On My
iPhone/iPad in Files. One-off exports use UIKit's destination picker.
New save names are reserved before asynchronous writes so two requests
cannot choose and overwrite the same previously absent file. A failed write
can leave an empty reserved destination; the write error must still be
resolved before treating that file as saved.
An iCloud Drive provider may appear in that picker if the simulator is
configured for it, but this does not implement Thinoda's iCloud ubiquity
container, conflict handling or persistent security-scoped reopening.
Do not delete or overwrite a provider's original while checking copy-in.

For the second-scene investigation, copy the app plist to an evidence
directory, enable `UIApplicationSceneManifest:UIApplicationSupportsMultipleScenes`
**only in that copy**, and build the simulator app with its path as the
`INFOPLIST_FILE` override. Launch with the `scene` probe and retain the log,
screenshots and process outcome. Keep the committed plist single-scene.
A second connected UIKit scene alone is not independent document routing,
usable rendering or #179 multi-window acceptance.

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
The workspace now pins `AxelWol/winit` rev `93261ec4` (branch
`thinoda-ios-keyboard`). That fork is the same backport plus a commit that
reports the full view from `inner_size`/`inner_position` (`2f65e97b`) and
one that delivers UIKit hardware keys and modifiers. Without it, physical-device taps land offset
from their targets; see the contract's physical-device findings.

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
Those initial captures are not G1 acceptance. iOS 26.x, touch and keyboard input,
background/resume, actual rotation, Duo resizing, iPad multi-window, and
physical devices were not validated in that initial run. The resumed
interaction checks below supersede only the explicitly measured items.

The [iOS P1 workflow](../.github/workflows/ios-p1.yml) can also collect
unsigned startup screenshots and logs on the Apple runner. Enable
`simulator_smoke` on manual dispatch, or include `[ios-p1-smoke]` in the
head commit message of a push. Normal PR and push builds do not run the
simulator smoke check. Inspect the `ios-p1-smoke` artifact to confirm the
app UI rendered; a surviving process alone is not sufficient.

## Local XCTest interaction probes

The shared `ThinodaP1` scheme includes a simulator-only `ThinodaP1UITests`
target. Build the Rust archive first, as above. Then run one simulator at
a time, selecting an available UDID:

```sh
SIM='<simulator-udid>'
RESULT="$ROOT/interaction-$(date +%Y%m%d-%H%M%S).xcresult"
xcodebuild -project crates/thinoda-ios/apple/ThinodaP1.xcodeproj \
  -scheme ThinodaP1 -configuration Debug \
  -destination "platform=iOS Simulator,id=$SIM" \
  -derivedDataPath "$ROOT/xcode" -resultBundlePath "$RESULT" \
  -parallel-testing-enabled NO ARCHS=arm64 \
  CARGO_TARGET_SUBDIR=aarch64-apple-ios-sim/debug CODE_SIGNING_ALLOWED=NO \
  clean test > "$ROOT/interaction.log" 2>&1
```

Use a unique `.xcresult` path on each run. After changing test sources, use
`clean test`: an earlier incremental iteration executed old probe behavior
despite compiling the new source. The cause was not established; a clean
runner rebuild executed the new selectors and attachments.

On the local test Mac, the resumed checkout is
`$HOME/Thinoda-ios-resume-20261202`, based on `develop` at `1d85ffc5`.
It leaves the older, dirty spike checkout untouched and reuses its Cargo
cache. For that setup, pass
`LIBRARY_SEARCH_PATHS="$HOME/Thinoda-ios-p1.DGWEq8GK/source/target/aarch64-apple-ios-sim/debug"`
and use `-derivedDataPath "$HOME/Thinoda-ios-resume-xcode"`.
Do not reset the older checkout or copy its uncommitted source over this one.

Inspect the exit status and `TEST SUCCEEDED`/`TEST FAILED` summary. Export
the screenshots and retain their manifest:

```sh
xcrun xcresulttool export attachments --path "$RESULT" \
  --output-path "$ROOT/interaction-evidence"
```

The probes launch with a unique, temporary `THINODA_HOME`, terminate the app,
and remove only their own temporary profile. They do not discard existing
user recovery data. English labels and hidden format/topic inspectors are
**test fixtures**, not a production mobile layout. The production phone
shell still needs adaptive inspector/toolbars and keyboard avoidance.
The extra blank Home Screen icon named `ThinodaP1UITes...` is the XCTest
runner, not the `Thinoda P1` app icon.

AccessKit controls can expose a usable frame while XCTest's normal tap
computes `(-1, -1)`. These probes locate semantic labels and tap the center
of that element's current frame. Some menu popup items are absent from the
accessibility tree. This workaround is not VoiceOver/accessibility
acceptance. Captures wait for UIKit transitions to settle; exported
landscape images may retain portrait pixel dimensions with rotated content.

### Keyboard and lifecycle limitations

ASCII software-keyboard entry reaches the topic editor. The pinned winit
UIKit `handle_insert_text` emits Return as a character key for `\n`, whereas
egui-winit discards control text and expects a named Enter key. An egui raw
input hook is too late to recover it.

The owner chose a crate-local app workaround, not a new winit fork.
`thinoda-ios/src/input.rs` wraps the supported `eframe::create_native`
application handler and normalizes exact newline/carriage-return keys before
eframe receives them. It forwards the existing events, including their
pressed/released state, without synthesizing another pair. Already-named
Enter, ordinary text, dead keys and multiline composition text are unchanged.
Focused unit tests cover those boundaries. Remove this adapter once the
pinned backend emits `NamedKey::Enter`. Do not mutate Cargo caches or swizzle
UIKit. The existing UIScene backport is still required.

The final clean matrix passed all three probes on each target (12/12):

| Target/runtime | Retained result bundle under `$HOME` |
|---|---|
| iPhone 17 Pro / iOS 26.5 (23F77) | `Thinoda-ios-26-phone-background.xcresult` |
| iPad Pro 11-inch (M5) / iOS 26.5 (23F77) | `Thinoda-ios-26-ipad-background.xcresult` |
| iPhone 18 Pro / iOS 27.2 (24B8117) | `Thinoda-ios-27-phone-background.xcresult` |
| iPad Pro 11-inch (M5) / iOS 27.2 (24B8117) | `Thinoda-ios-27-ipad-background.xcresult` |

Matching `.log` files and `-evidence` directories retain the console output,
attachment manifests, summary JSON and screenshots. Return/recovery verifies
the editor value, presses software-keyboard Return, requires the editor to
close and checks the committed title and restored snapshot. The icon probe
explicitly selects Any, Dark and Tinted, then restores the original mode.
Earlier four-simulator baseline runs used blur commit, so they are not
evidence of the Return fix.

Retain `Thinoda-ios-26-return-icons.xcresult` (runner termination before
typing) and `Thinoda-ios-27-phone-final.xcresult` (exact background-state wait
failed) as failed attempts, not passes. The latter's eventual state was not
recorded; its cause is unproven. The final helper accepts and logs both
background and background-suspended, but every final Home transition actually
observed background (state 3). The tests do not demonstrate suspension.

An idle snapshot followed by termination and restoration is distinct from
the contract's R1 suspension-flush and R2 abrupt-loss tests. Do not infer
an immediate background flush, a proven edit-loss bound, physical-device
suspension behavior, IME/composition, autocorrect or hardware-keyboard
acceptance from these simulator probes.

### R1/R2 recovery probes

`testR1BackgroundFlushRecoversImmediateEdit` and
`testR2ForegroundKillLosesAtMostFiveSeconds` cover the contract's R1/R2.
On the test Mac, `$HOME/Thinoda-r1r2/run.sh <udid> <name> [test ...]` wraps
the `xcodebuild` command above. Pass bare test method names; the script adds
the `ThinodaP1UITests/ThinodaP1UITests/` prefix. A full prefixed argument
silently runs **0 tests** and still exits 0.

The script writes `<name>.log`, `<name>.xcresult` and the exported
`<name>-att/` (with `manifest.json`), then shuts the simulator down:

```sh
~/Thinoda-r1r2/run.sh '<udid>' ipad-ios27 testR1BackgroundFlushRecoversImmediateEdit
grep THINODA_R1 ~/Thinoda-r1r2/ipad-ios27.log
```

The remote shell is zsh: an unquoted `$VAR` holding several words does not
split. Pass test names as separate arguments, or use `set -- ${=VAR}`.

R1 logs `THINODA_R1_SNAPSHOT_BEFORE_HOME`, `HOME_AT`, `SNAPSHOT_AT` and
`HOME_TO_SNAPSHOT` (seconds since the Return commit). In the simulator, the
idle timer also saves the edit while the app runs in the background. A pass
alone therefore does not prove the Suspended hook; the timing does.

**Negative control.** Temporarily replace the `persist_for_background()` call
in `crates/thinoda-ios/src/input.rs` on the Mac checkout, rebuild the Rust
archive and run R1. Then restore the file and rebuild.

- Expect R1 to still pass, but with `HOME_TO_SNAPSHOT` of about 0.35–0.9 s.
- With the hook, it is 0.00–0.02 s.
- Confirm the restored source before any further evidence run.

Slow simulators can drop coordinate taps. Template, canvas, keyboard and
restore taps therefore use a bounded retry (3×10 s), and map creation waits
up to 30 s for the committed tab. A failure after those bounds is a real
failure and must be retained, not rerun into a pass silently.

### Pre-P2 Duo and advertised generic resizing

The separate probe retains `Thinoda-duo-resize-20261202` under `$HOME`
(mirrored into this session's `ios-duo-resize` evidence). It is not part of
the four-target, 12/12 XCTest result above.

Use `simctl io <device> enumerate` to discover actual display names/IDs before
capturing. This runtime advertised two integrated displays and a `Resizable`
display. `simctl io <device> screenConfig --help` is not a valid help command;
the resulting exit 117 was command usage, not an app crash.

After confirming Thinoda is foreground, `xcrun devicectl device appResize
start --device <device> --preferred-size 800x600` starts a session that must
remain alive while another command runs `device appResize set --device
<device> --preferred-size <width>x<height>`. Interrupt only that owned session
to restore the original display. Capture the advertised resizable display
explicitly and compare actual PNG dimensions, not just the requested size.
This tests generic scene resizing, not a physical fold/hinge transition.

The initial 800x600 session reported success but captured black at 7680x4320;
retain it as a failure. Later requests rendered at 1500x2400 (500x800 request)
and 3000x2100 (1000x700 request), and the same app survived returning to its
primary display. Primary-screen screenshots visibly show the right-side
camera/status capsule overlapping chooser content. Reserved-region
acceptance therefore fails despite successful launch and partial resizing.
Do not count black captures, surviving PIDs or successful CLI requests as
rendering passes. See the contract's Duo findings for limits and remaining
bridge/layout work.

The subsequent P2 reserved-region bridge supersedes only that overlap
finding: reviewed primary captures now keep the capsule outside app
content, with an observed 84 pt right exclusion in a 466×678 pt viewport.
The first resize still captures black; later 500×800 and 1000×700 requests
render, and the same process returns to the primary display. A runtime
`Data Migration Failed` warning and missing resized edge-hit checks remain
open. See contract §18; this is not physical fold/hinge acceptance.

## Physical-device and real-browser acceptance

The owner selected Xcode automatic **development** signing through the fleet
coordinator, using an Apple Development identity and a development profile
for the paired devices. Keep the approved team as a command-line or local
untracked override; do not commit private keys, profiles or account secrets.
No signing asset or setting was changed during the unsigned simulator probes.
The owner's subsequent direct request authorizes development-signed installs
on the connected iPhone and iPad. Execution still needs an available
development identity/profile. TestFlight and App Store remain unapproved.

Latest physical readiness inventory:

| Device | OS/build | Blocking prerequisite |
|---|---|---|
| iPhone 12 Pro | iOS 27.2.1 / 24B156 | Developer Mode now enabled; wired connection; unlocked at the latest check |
| iPad Pro 12.9-inch (5th generation) | iPadOS 27.2.1 / 24B156 | Developer Mode enabled; network connection; unlocked at the latest check |

The host has a usable, compatible iOS developer disk image (27B52).
`xcrun devicectl device info ddiServices --device <device-id> --auto-mount-ddis`
initially failed on the iPad with CoreDeviceError 12040/10003 because it was
locked. A later lock-state check reports both devices unlocked since boot
with no passcode currently required. The initial empty signing-identity
inventory is stale: the host subsequently reports four valid signing
identities.

The authorized automatic development build, with the team passed only on the
command line, failed with **"User interaction is not allowed"** and **no
matching iOS App Development provisioning profile**. Its output is unsigned
and was not installed. The full log remains private on the Mac at
`$HOME/Thinoda-ios-development-signing.log`. This does not establish which
account/Keychain interaction failed.

The owner must check Xcode > Settings > Accounts locally, then run the
development build from a Terminal in the Mac GUI session and approve genuine
Xcode/codesign prompts for the intended account and Apple Development
identity. Keep `CODE_SIGN_STYLE=Automatic`, `CODE_SIGN_IDENTITY='Apple Development'`,
`-allowProvisioningUpdates` and the team as a command-line override; select
each connected device with `-destination "platform=iOS,id=<device-udid>"`.
Keep the existing Rust archive search path shown above. Never send account
passwords, unlock/export keys remotely, or install an unsigned fallback.
The app target references `ThinodaP1/ThinodaP1.entitlements` (iCloud
Documents, container `iCloud.io.github.axelwol.thinoda`). Automatic signing
adds the capability and container to the App ID and profile the first time
a signed build runs; a free personal team cannot use it. Unsigned simulator
builds ignore the file and save locally. See contract §23 for the iCloud
device checks.
SSH sessions cannot use the login Keychain for `codesign`
(`errSecInternalComponent`). Build the library over SSH with
`cargo build -p thinoda-ios --target aarch64-apple-ios`, then press Run in
the Xcode GUI to sign and install it.
After a signed build succeeds, `xcrun devicectl device install app` updates
the app without uninstalling it; `device process launch` starts it.
Device lock, trust and Developer Mode confirmations are owner actions, not
checks to bypass. A connected device or successful install is not rendering
or interaction acceptance.

For each owner-assisted run, record the Thinoda revision/URL, device model,
OS/browser version, display mode, orientation and screenshot, plus the
actual interaction result:

| Target | Required checks |
|---|---|
| Native iPhone/iPad | Launch, portrait/landscape editing, keyboard opening/closing, Return, IME/composition and autocorrect. On iPad also use a real hardware keyboard. Verify background/resume and the R1/R2 recovery cases with content comparison. |
| Home Screen icons | Select Any, Dark and Tinted appearances explicitly. Capture the installed native app icon in each mode on simulators and physical devices; system light/dark appearance alone does not establish the selected Home Screen icon mode. |
| iOS Safari | Portrait/landscape with browser bars expanded and collapsed. Tap app controls next to every safe edge and confirm the intended control receives the tap. |
| iOS standalone web app | Install from Safari, launch from Home Screen, then repeat orientation and edge-hit checks. Record standalone mode separately from a Safari tab. |
| Android Chrome / installed PWA | Repeat both display modes and orientations on an actual Android device, including gesture-navigation edges and changing browser bars. |

Use a throwaway document and capture before/after edge interactions.
Desktop Chromium, responsive emulation and native simulator screenshots
cannot substitute for these real mobile-browser checks.

### Owner-run browser/PWA evidence checklist

The published URL is <https://axelwol.github.io/Thinoda/>. **Do not use
its current deployment for this acceptance:** the fetched HTML still lacks
`viewport-fit=cover` and uses the old unbounded canvas CSS. The coordinator
selected a **temporary Mac-hosted HTTPS preview**, built from an unmodified
checkout of exactly `1d85ffc5105e9588e0280c5ecc3a3a8872e879ee`. Do not publish
this test build to Pages or `main`. Use the live URL, build time/identity and
expiry from the coordinator handoff, not a stale URL copied from a prior run.

1. Record the approved URL, source revision, device model, OS/browser versions
   and loaded build identity. With Web Inspector/devtools, read
   `document.querySelector('meta[name="thinoda-build"]')?.content`
   (`<version>:<16-hex content revision>`). This identifies loaded assets,
   not the active service worker. If absent or stale, stop and obtain the
   intended deployment; do not clear site data to force an update.
2. Save/download any important documents before changing display/storage
   contexts. Create a throwaway map with a distinctive title. Test **four
   separate contexts**: iOS Safari tab; iOS Home Screen standalone app added
   from Safari; Android Chrome tab; installed Android PWA. Confirm standalone
   mode separately; an ordinary browser shortcut is not a PWA-mode pass.
3. In each context, capture portrait and landscape with the full screen
   visible, including status/notch/camera, browser bars and home/gesture area.
   In browser tabs repeat with bars expanded and collapsed; in installed
   apps record that browser bars are absent.
4. At each orientation/bar state, tap the nearest app control or canvas target
   beside **each of the four safe edges**. Capture before/after and record the
   expected action and actual result (for example opening and closing a menu,
   selecting a tab, or selecting the edge-adjacent test topic). Also edit text
   near an edge with the keyboard open, close it, and repeat the tap.
5. **Pass:** controls, text and overlays stay inside the usable safe rectangle;
   the intended target receives each tap with no shifted coordinates, clipping,
   unreachable control or system-area overlap after rotation, bar changes and
   keyboard dismissal. Otherwise record **fail** with the exact context,
   orientation, action and screenshots. An unexercised edge/context is
   **not tested**, not pass. Return the evidence with the loaded build identity.

### Temporary web preview operations

The owner approved installing Trunk, the `wasm32-unknown-unknown` Rust target
and cloudflared on the Mac. The installed tools report Trunk 0.21.14 and
cloudflared 2026.10.0. No tunnel account, login or secret is required.

The pinned release completed on **2026-12-02 at 13:25:32 UTC** with generated
content identity **`0.32.0:602a2efacdd8c74f`**. The clean source checkout stayed
unmodified. External HTTPS returned status 200 and the exact built HTML
(SHA-256 `e9efaa9304679d4c7b8faf88701c5c9e68f0ebb7dbd4b71a0aaf209a1310c68c`),
including `viewport-fit=cover` and `100dvh`. Initial tunnel DNS propagation
required retries before verification succeeded.

The temporary URL and expiry are in the private owner handoff, not a
production publication. Its supervisor enforces both wall-clock and monotonic
24-hour deadlines, checking wall-clock expiry after sleep as well as elapsed
runtime. The Mac must stay awake and connected for
the URL to remain reachable. Desktop app rendering was not confirmed because
browser access was not approved; the owner must first verify actual startup
and then perform the real-device checklist above. HTTP success and a matching
build marker alone are not mobile runtime acceptance.
Homebrew automatic updates and unrelated dependent upgrades were disabled
for this scoped tool installation; existing projects were not reset.

The clean checkout is `$HOME/Thinoda-web-safearea-1d85ffc5`. Confirm the full
revision above and an empty `git status --porcelain`, then run:

```sh
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=1
cd "$HOME/Thinoda-web-safearea-1d85ffc5/crates/thinoda-web"
trunk build --release --locked
```

Do not run this memory-intensive build concurrently with the simulator
matrix on the 8-GiB Mac. Retain the build log, UTC build time and generated
`thinoda-build` identity; verify the checkout stayed unmodified. Keep at
least 4 GiB free during the build and stop/report if the budget is unsafe.

Serve **only the generated `dist`**, with a Python static server bound to
`127.0.0.1`, never the checkout, home directory or app profile. Reject symlinks
and directory listing. Expose that loopback URL using an account-free
[Cloudflare Quick Tunnel](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/);
anyone with its random HTTPS URL can fetch the public test app.
Use an empty tunnel config rather than modifying an existing account config.

Verify the external HTTPS HTML is byte-for-byte identical to `dist/index.html`,
contains `viewport-fit=cover` and `100dvh`, and has the expected generated build
identity before handing it to the owner. Record the supervisor/tunnel PIDs
and exact expiry privately. The supervisor must close its HTTP listener and
terminate its own tunnel on stop or after **24 hours**, whichever comes first;
stop earlier when the owner reports results. Do not stop unrelated processes.
Export throwaway test documents before the temporary origin disappears.
