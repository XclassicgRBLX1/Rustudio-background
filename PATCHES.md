# Custom window background (patch)

[rustudio](https://github.com/rustudio-org/rustudio) with a **custom window background**: a picture or a looping video behind the whole window, with translucent panels so it shows through (like a themed launcher).

This repository does not copy rustudio code into this branch. It holds a patch and a GitHub Actions workflow that fetches upstream at a pinned commit, applies the patch and builds the Android APK. See [PATCHES.md](PATCHES.md) for the details.

## What the patch adds

- **Background…** opens a small settings window. Where to find it:
  - **Start page, top right:** the picture button next to the gear (phone and desktop layouts).
  - **Mobile menu:** *Background Image / Video* in the Place tab, and *Background image / video…* in the Controls tab.
  - **Studio Settings:** the *Background…* button at the bottom of the dialog.
  - **Desktop editor:** View > Background…
- **Image:** PNG or JPEG. **Video:** on Android, MP4 / MOV / MKV / WebM / 3GP, whatever the phone's own decoder plays (H.264, H.265, VP9…), looped. On desktop, WebM (VP8/VP9) through libvpx. Pick a file with *Choose file…*, paste a path, or drop a file on the window while the settings window is open.
- **Dim** darkens the picture. **Panel opacity** sets how see-through the panels are (menus and popups stay solid).
- The chosen file is copied into rustudio's config folder (`.../rustudio/background/`) and the settings go to `.../rustudio/background.json`, so moving the original does not matter. Remove it from the same window.
- Tests, benches and screenshot runs ignore it and keep the solid theme.

Changed files: `src/background.rs` (new), `src/background_android.rs` (new, Android video decoder over `libmediandk`), `crates/rustudio-engine/src/theme.rs` (panel opacity), and small hooks in `src/app.rs`, `src/lib.rs`, `src/studio_ui.rs`, `src/studio_actions.rs`, `src/studio_settings.rs`, `src/mobile_ui.rs`, `src/start_page.rs`, `src/start_page/mobile.rs`.

## Building the APK

1. Open the **Actions** tab, choose **Android APK (custom background)** and **Run workflow** (pick the ABI: `arm64-v8a` suits most phones).
2. When it finishes, download `rustudio-android-<abi>` from the run's **Artifacts**.
3. Sideload the APK. The workflow also runs on pull requests and pushes to `main` that touch `patches/`, `UPSTREAM_SHA` or the workflow.

`UPSTREAM_SHA` pins the rustudio commit the patch was written against (0.11.0). The *upstream_ref* input tries another commit; if the patch no longer applies, the *Apply the patches* step fails and the patch needs updating.

## Known limits

- **Compiles and packages in CI, but has not been run on a device.** How it looks (panel opacity, readability, the mobile menu button) is unchecked. Tune *Dim* and *Panel opacity* in the settings window.
- **Android video is new and unverified on hardware.** It uses MediaCodec into an `AImageReader`, converts each frame to RGBA on the CPU at up to 960 px a side (about 30 fps) and rotates by the file's rotation tag. Expect some battery use; a short 720p/1080p H.264 MP4 is the safest choice. If a file fails, the settings window shows why.
- No blur (only dim), no GIF/WebP. A video with sound plays silently.
- The 3D viewport is drawn by the engine as before; the background shows around it, behind the panels and the start page.

## License

rustudio is GPL-3.0-only. This patch is a derivative work and is under the same license.
