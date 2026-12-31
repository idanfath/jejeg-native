# jejeg-native (prototype)

Watches your posture through the webcam, from the terminal. Linux only for now. Nothing is sent anywhere, and nothing is
recorded unless you run `jejeg record`.

    cargo build --release
    ./target/release/jejeg              # the screen: live posture, summary, settings
    ./target/release/jejeg window       # the same in a window, and the webcam picture (build with --workspace)
    ./target/release/jejeg run          # background only: an icon in the top bar, reminders as notifications
    ./target/release/jejeg stop         # stop it completely
    ./target/release/jejeg install      # for this user: the `jejeg` command and an app menu entry; again to update
    ./target/release/jejeg help         # everything else

One background process owns the webcam. `jejeg` starts it if needed and shows what it sees; closing the screen leaves
it running in the tray, unless "Run in tray" is off. There are two themes, Jejeg (a spirit level) and Minimalist,
and two languages, English and Indonesian (at first the language of your computer).

In the background it reminds you to sit up after 30 seconds of slouching or tilting (again every 5 minutes), to rest
your eyes every 20 minutes, and, if blink counting is on, to blink more. The webcam is off while paused or while the
screen is locked. Do Not Disturb hides the reminders, unless "In Do Not Disturb" is on. `jejeg autostart on` starts it at login.

Files: settings and calibration (one per webcam) in `~/.config/jejeg`, daily statistics in `~/.local/share/jejeg/days`
(today by the minute in `today`).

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
