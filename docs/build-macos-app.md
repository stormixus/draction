# Building the macOS .app (draction-native)

`scripts/build_macos_app.sh` builds the release binary and assembles an
**unsigned** macOS bundle at `target/bundle/Draction.app`. Plain shell plus the
macOS system tools only (`cargo`, `sips`, `iconutil`, `plutil`): no new global
tools, no signing, no notarisation, no install into `/Applications`, no login
items, no `launchctl`.

## Running it

```sh
scripts/build_macos_app.sh                                  # release build + bundle
scripts/build_macos_app.sh --skip-build --binary target/debug/draction-native
```

`--skip-build` skips cargo; `--binary PATH` bundles the given binary instead of
`target/release/draction-native` (the test suite uses it to bundle the fast
debug build). The script checks the bundle id against the Tauri app's, lints
the plist with `plutil -lint` and verifies the executable and the icns magic.

## Bundle layout

```
Draction.app/Contents/
  Info.plist
  MacOS/Draction            the binary, renamed
  Resources/Draction.icns   the app icon
```

## Info.plist decisions

- **Bundle id** `com.draction.native` — its own id, different from the Tauri
  app's `com.draction.app`; the script reads the Tauri id from `tauri.conf.json`
  and fails on a collision. The launch-at-login LaunchAgent label is
  `com.draction.native` too (step-5 spec); launchd agent labels and bundle ids
  are separate namespaces, so the shared string is intentional.
- **Version** — `CFBundleShortVersionString` and `CFBundleVersion` come from the
  `[package]` section of `apps/draction-native/Cargo.toml`.
- **LSMinimumSystemVersion** `13.0` — the product's stated minimum, matching the
  Tauri app's `minimumSystemVersion`. The native stack itself (winit 0.30 /
  iced 0.14) has a lower floor, but the product minimum decides.
- **NSHighResolutionCapable** `true`.
- **LSUIElement is not set.** The app is a regular windowed app: the main window
  opens at `SettingsLoaded`, the Dock icon has a reopen handler
  (`src/platform/dock.rs`) and the macOS app menu is installed (`src/tray.rs`).
  `LSUIElement` would hide the Dock icon and the menu bar and break all three;
  the tray icon is an addition, not the primary UI.
- **No usage-description strings.** The app touches no TCC-protected resource
  (no camera, microphone, photos, contacts, calendars, location or
  AppleEvents); it only writes under `~/Draction` (or `DRACTION_BASE_DIR`),
  which needs no prompt.

## Icon

`assets/draky_head.png` (the 261 px Draky head cropped for the sidebar brand) is
upscaled into the ten iconset sizes with `sips` and packed with
`iconutil -c icns`. The head is 261 px, so the 512 and 1024 sizes are upscaled
and read a little soft at those sizes; the Dock and Finder sizes (16–256) are
sharp.

## Assets

The 64 sprite frames, the Lottie file (`draky-lottie/draky.json`), the head and
the tray icon are embedded in the binary with `include_bytes!`, so the bundle
carries no copies. The script checks the two embedding sites
(`overlay/sprite.rs`, `overlay/lottie/mod.rs`) and copies the asset directories
into `Resources` only if an embedding ever disappears.

## Working directory and `open`

The app never reads its working directory: the runtime resolves `~/Draction` or
`DRACTION_BASE_DIR`. `open` launches apps with cwd `/`, and the bundle works
there (verified: the process boots, creates the base dir and stays alive).

## Starting it

```sh
open target/bundle/Draction.app
# with a throwaway runtime state:
open --env DRACTION_BASE_DIR=/tmp/draction-test target/bundle/Draction.app
```

Single instance per base dir: a second start hands over to the first and exits
0. The API server walks upward from port 9400 if it is taken.

## First start of an unsigned app — what the user sees

- **Built on this Mac:** the bundle has no quarantine attribute, so it launches
  straight away — no Gatekeeper dialog.
- **Copied or downloaded from elsewhere:** macOS sets the quarantine attribute
  and refuses the first start: "Draction.app can't be opened because the
  developer cannot be verified" (or, on newer macOS, "Apple could not verify
  Draction is free of malware"). The user right-clicks (Control-click) the app
  and chooses **Open**, then **Open** in the dialog — or goes to System
  Settings → Privacy & Security and clicks **Open Anyway**. After that it
  starts normally.
- **No signature:** the script never signs, so `codesign -dv` reports no
  signature and the app is not notarised. It still runs locally; only the
  quarantine path above is affected.
- **First run creates the runtime state** (`~/Draction` or `DRACTION_BASE_DIR`):
  `draction.db`, `config.json`, `rules.json`, `workflows.json`,
  `settings.json`, `state.json`.
- The app shows a Dock icon, the menu bar and a tray icon; the main window
  opens once the settings load, and the Draky overlay opens with it when
  `show_draky_on_launch` and `draky_overlay_visible` are on.

## Notes

- The bundle is named `Draction.app`, like the Tauri product. Installing both
  into `/Applications` would collide on disk; the script never installs.
- The test `apps/draction-native/tests/macos_bundle_test.rs` runs the script
  with `--skip-build --binary <debug>` and validates the plist (lint + keys),
  the executable and the icns.