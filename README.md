# jejeg-native (prototype)

Watches your posture through the webcam, from the terminal. Linux only for now. Nothing is recorded or sent.

    cargo build --release
    ./target/release/jejeg              # calibrates the first time, then watches
    ./target/release/jejeg calibrate    # redo the calibration
    ./target/release/jejeg --line       # one line of numbers, lightest
    ./target/release/jejeg bench        # speed and memory, no camera

Calibration is saved in `~/.config/jejeg/calibration`.

- `src/net.rs`: BlazeFace (MediaPipe's small face detector, Apache 2.0), hand-written, no ML library
- `src/face.rs`: frame to face points, zooming in on the last known face
- `src/posture.rs`: slouch and tilt rules from JejegApp, face only
- `src/view.rs`: the terminal picture (needs 48x25)
- `src/camera.rs`: V4L2 webcam
- `tools/`: weight export and reference test data (Python, only needed when changing the model)
