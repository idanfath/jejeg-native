# jejeg-native (prototype)

Watches your posture through the webcam, from the terminal. Linux only for now. Nothing is sent anywhere, and nothing is
recorded unless you run `jejeg record`.

    cargo build --release
    ./target/release/jejeg              # calibrates the first time, then watches
    ./target/release/jejeg calibrate    # redo the calibration
    ./target/release/jejeg --line       # one line of numbers, lightest
    ./target/release/jejeg --blink      # also count blinks
    ./target/release/jejeg --sample 60/300   # count blinks 1 minute out of every 5, much lighter
    ./target/release/jejeg bench        # speed and memory, no camera

Calibration is saved in `~/.config/jejeg/calibration`.

- `src/net.rs`: BlazeFace (MediaPipe's small face detector, Apache 2.0), hand-written, no ML library
- `src/face.rs`: frame to face points, zooming in on the last known face
- `src/mesh.rs`: MediaPipe's face landmark model (Apache 2.0), hand-written, for `--blink`
- `src/blink.rs`: blink counting
- `src/posture.rs`: slouch and tilt rules from JejegApp, face only
- `src/view.rs`: the terminal picture (needs 48x26)
- `src/record.rs`: record and replay
- `src/camera.rs`: V4L2 webcam
## Did an optimization break something?

    ./target/release/jejeg record           # 3 minutes of normal use, lossless (needs ffmpeg)
    ./target/release/jejeg replay FILE.mkv  # first run saves the answers, later runs compare with them

Recordings stay in `~/.local/share/jejeg/recordings`, outside this folder. This shows whether answers *changed*,
not whether they were right.

## Notes

- `tools/`: weight export and reference test data (Python, only needed when changing the model)
