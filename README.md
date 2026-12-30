# jejeg-native (prototype)

Watches your posture through the webcam, from the terminal. Linux only for now. Nothing is sent anywhere, and nothing is
recorded unless you run `jejeg record`.

    cargo build --release
    ./target/release/jejeg run          # in the background: a dot in the top bar, reminders as notifications
    ./target/release/jejeg              # live picture in the terminal (add --blink to count blinks)
    ./target/release/jejeg help         # everything else

In the background it reminds you to sit up after 30 seconds of slouching or tilting (again every 5 minutes), to rest
your eyes every 20 minutes, and, if blink counting is on, to blink more. The webcam is off while paused or while the
screen is locked. `jejeg autostart on` starts it at login.

Files: settings and calibration (one per webcam) in `~/.config/jejeg`, daily statistics in `~/.local/share/jejeg/days`.

- `src/net.rs`: BlazeFace (MediaPipe's small face detector, Apache 2.0), hand-written, no ML library
- `src/face.rs`: frame to face points, zooming in on the last known face
- `src/mesh.rs`: MediaPipe's face landmark model (Apache 2.0), hand-written, for `--blink`
- `src/blink.rs`: blink counting
- `src/posture.rs`: slouch and tilt rules from JejegApp, face only
- `src/view.rs`: the terminal picture (needs 48x26)
- `src/tray.rs`: background mode, tray icon, notifications, screen lock
- `src/remind.rs`, `src/stats.rs`, `src/config.rs`: reminder rules, daily totals, settings and webcams
- `src/watcher.rs`: camera + detection + pace, shared by the terminal and the tray
- `src/record.rs`: record and replay
- `src/camera.rs`: V4L2 webcam
## Did an optimization break something?

    ./target/release/jejeg record           # 3 minutes of normal use, lossless (needs ffmpeg)
    ./target/release/jejeg replay FILE.mkv  # first run saves the answers, later runs compare with them

Recordings stay in `~/.local/share/jejeg/recordings`, outside this folder. This shows whether answers *changed*,
not whether they were right.

## Notes

- `tools/`: weight export and reference test data (Python, only needed when changing the model)
