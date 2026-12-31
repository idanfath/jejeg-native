# Development

```sh
cargo build --release --workspace   # without --workspace: everything but the window
cargo test --release --workspace
```

To release, raise `version` in `Cargo.toml` and push a tag like `v0.1.1`. GitHub builds and publishes it.

## Structure

- `src/`: the `jejeg` command, with the background process and the terminal screen. One background process owns the
  webcam. The terminal screen and the window connect to it through a local socket
- `app/`: the window, a separate program
- `model/`: weights of the face models
- `tools/`: Python scripts that create `model/` and `tests/data/`, only needed when a model changes
- `packaging/`: the `.deb` and `.tar.gz`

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
