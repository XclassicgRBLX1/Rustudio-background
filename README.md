# Rustudio-background

[rustudio](https://github.com/rustudio-org/rustudio) with a **custom window background**: a picture or a looping video behind the whole window, with translucent panels so it shows through (like a themed launcher).

This repository does not copy rustudio. It holds a patch and a GitHub Actions workflow that fetches upstream at a pinned commit, applies the patch and builds the Android APK.

## What the patch adds

- **Background…** opens a small settings window. It is the button at the bottom of **Studio Settings** (the gear on the start page, so it works before a place is open), **View > Background…** on desktop, and **Background image / video…** in the mobile menu's Controls tab.
- **Image:** PNG or JPEG. **Video:** WebM (VP8/VP9), looped. Pick a file with *Choose file…*, paste a path, or drop a file on the window while the settings window is open.
- **Dim** darkens the picture. **Panel opacity** sets how see-through the panels are (menus and popups stay solid).
- The chosen file is copied into rustudio's config folder (`.../rustudio/background/`) and the settings go to `.../rustudio/background.json`, so moving the original does not matter. Remove it from the same window.
- Tests, benches and screenshot runs ignore it and keep the solid theme.

Changed files: `src/background.rs` (new), `crates/rustudio-engine/src/theme.rs` (panel opacity), and one-line hooks in `src/app.rs`, `src/lib.rs`, `src/studio_ui.rs`, `src/studio_actions.rs`, `src/studio_settings.rs`, `src/mobile_ui.rs`.

## Building the APK

1. Open the **Actions** tab, choose **Android APK (custom background)** and **Run workflow** (pick the ABI: `arm64-v8a` suits most phones).
2. When it finishes, download `rustudio-android-<abi>` from the run's **Artifacts**.
3. Sideload the APK. The workflow also runs on pull requests and pushes to `main` that touch `patches/`, `UPSTREAM_SHA` or the workflow.

`UPSTREAM_SHA` pins the rustudio commit the patch was written against (0.11.0). The *upstream_ref* input tries another commit; if the patch no longer applies, the *Apply the patches* step fails and the patch needs updating.

## Known limits

- **Compiles and packages in CI, but has not been run on a device.** How it looks (panel opacity, readability, the mobile menu button) is unchecked. Tune *Dim* and *Panel opacity* in the settings window.
- **Video on Android:** rustudio decodes video through the system's libvpx, and the Android build does not bundle it. On a phone without it the window says so and an image works. Video works on desktop builds with libvpx installed.
- No blur (only dim), no MP4/GIF/WebP. Convert a video with `ffmpeg -i in.mp4 -c:v libvpx-vp9 -an out.webm`.
- The 3D viewport is drawn by the engine as before; the background shows around it, behind the panels and the start page.

## License

rustudio is GPL-3.0-only. This patch is a derivative work and is under the same license.
