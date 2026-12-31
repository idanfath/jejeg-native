# Development

    cargo build --release --workspace   # without --workspace: everything but the window
    cargo test --release --workspace

To release: raise `version` in `Cargo.toml`, then push a tag like `v0.1.1`. GitHub builds and publishes it.

## Files

- `src/net.rs`: BlazeFace (MediaPipe's small face detector, Apache 2.0), hand-written, no ML library
- `src/face.rs`: frame to face points, zooming in on the last known face
- `src/mesh.rs`: MediaPipe's face landmark model (Apache 2.0), hand-written, for `--blink`
- `src/blink.rs`: blink counting
- `src/posture.rs`: slouch and tilt rules from JejegApp, face only
- `src/settings.rs`: the settings as rows of choices, for the screen and the window
- `src/tui.rs`: the terminal screen (keys and mouse), hand-written, no library
- `src/link.rs`: the local socket between the screen and the background process, and starting it
- `src/text.rs`: everything the screen, tray and notifications say, in English and Indonesian
- `src/view.rs`: the outline picture of `jejeg --picture` (needs 48x26), for testing
- `src/tray.rs`: background mode, tray icon, notifications, screen lock
- `src/remind.rs`, `src/stats.rs`, `src/config.rs`: reminder rules, daily totals, settings and webcams
- `app/`: the window (`jejeg window`, the tray or the app menu open it), a program of its own; `cargo build --release --workspace`. Made with Slint
  (GPLv3, or free of charge because the About page shows its badge); font: Archivo (OFL)
- `src/sound.rs`: the four reminder chimes of JejegApp, calculated; played by pw-play, paplay or aplay
- `src/install.rs`: `jejeg install` and `jejeg uninstall`
- `src/watcher.rs`: camera + detection + pace, shared by the background process and the testing views
- `src/record.rs`: record and replay
- `src/camera.rs`: V4L2 webcam

## Did an optimization break something?

    ./target/release/jejeg record           # 3 minutes of normal use, lossless (needs ffmpeg)
    ./target/release/jejeg replay FILE.mkv  # first run saves the answers, later runs compare with them

Recordings stay in `~/.local/share/jejeg/recordings`, outside this folder. This shows whether answers *changed*,
not whether they were right.

## Notes

- `tools/`: weight export and reference test data (Python, only needed when changing the model)
