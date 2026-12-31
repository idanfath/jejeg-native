# Development

```sh
cargo build --release --workspace   # without --workspace: everything but the window
cargo test --release --workspace
```

To release, raise `version` in `Cargo.toml` and push a tag like `v0.1.1`. GitHub builds and publishes it.

## Structure

- `src/`: the `jejeg` command. One background process owns the webcam. The terminal screen and the window connect to it
  through a local socket
  - `camera/`: webcam, recordings
  - `vision/`: face models
  - `posture/`: slouching, tilting, blinks
  - `background/`: the background process, with tray icon, reminders and sounds
  - `terminal/`: the terminal screen, one file per page
  - `settings/`, `stats/`, `text/`: settings, statistics, English and Indonesian
  - `link/`: the socket
  - `cli/`: the other commands
- `app/`: the window, a separate program
- `model/`: weights of the face models
- `tools/`: Python scripts that create `model/` and `tests/data/`, only needed when a model changes
- `tests/`: tests of the finished programs
- `packaging/`: the `.deb` and `.tar.gz`

## Tests

```sh
tests/run.sh                  # everything Jejeg should do
tests/run.sh compare v0.1.0   # same detection, look, sounds and speed as v0.1.0
```

They run the real programs with a fake webcam on a hidden screen, so your webcam, desktop and settings are left alone.
Needs `uv`, `gcc`, `ffmpeg`, `dbus-daemon`, `Xvfb`, `xdotool`, `xprop` and ImageMagick.

## Comparing detection between versions

```sh
jejeg record            # 3 minutes from the webcam, lossless, needs ffmpeg
jejeg replay FILE.mkv   # the first run saves the answers, later runs compare with them
```

Recordings stay on your computer, in `~/.local/share/jejeg/recordings`.

## Changing a model

```sh
pip install tflite ai-edge-litert numpy pillow
python tools/export_model.py face_detector.tflite model/blazeface.f16
python tools/golden.py face_detector.tflite photo.jpg tests/data
python tools/export_mesh.py face_landmarks_detector.tflite photo.jpg X0 Y0 X1 Y1
```

`X0 Y0 X1 Y1` is a square around the face, 1.5 times its size.
