<div align="center">

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.svg"><img src="docs/logo-light.svg" alt="Jejeg" height="72"></picture>

A spirit level for your back, on Linux

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/monitor-dark.png"><img src="docs/monitor-light.png" alt="The Jejeg window: a round spirit level with the bubble near the centre, and the word Upright" width="780"></picture>

</div>

*Jejeg* is Javanese for standing straight. It watches your head through the webcam: slump and the bubble slides
down, tilt and it drifts sideways. Stay there too long and you get a reminder.

- Reminds you to sit up, and to rest your eyes every 20 minutes. Counting blinks is optional
- Runs in the tray, with a window and a terminal screen
- The picture never leaves your computer. The webcam is off while paused or locked
- English and Indonesian, light and dark

Seen from the side, tilt is not judged and blinks are not counted.

| Slouching | Summary |
| --- | --- |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/slouch-dark.png"><img src="docs/slouch-light.png" alt="The word Slouching in red, the bubble past the dotted ring"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/summary-dark.png"><img src="docs/summary-light.png" alt="Today by the minute and the last seven days"></picture> |
| **Minimalist theme** | **Terminal** |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/minimalist-dark.png"><img src="docs/minimalist-light.png" alt="The same page in grey, without the spirit level"></picture> | <img src="docs/terminal.png" alt="The same live view in a terminal"> |

## Install

**Ubuntu, Debian:** download [jejeg_amd64.deb](https://github.com/idanfath/jejeg-native/releases/latest/download/jejeg_amd64.deb) and open it.

**Any distribution:**

```sh
curl -fsSL https://raw.githubusercontent.com/idanfath/jejeg-native/main/install.sh | sh
```

**From source,** with [Rust](https://rustup.rs):

```sh
git clone https://github.com/idanfath/jejeg-native
cd jejeg-native
cargo build --release --workspace
./target/release/jejeg install
```

Needs an Intel or AMD processor from about 2015 or later, and glibc 2.35 (Ubuntu 22.04, Debian 12).

Open Jejeg from the app menu, or:

```sh
jejeg            # terminal screen
jejeg window     # window
jejeg stop       # stop it completely
jejeg help       # everything else
```

## Performance

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/performance-dark.svg"><img src="docs/performance-light.svg" alt="Memory and CPU: paused 7.7 MB and 0%, in the background 9.4 MB and 0.6%, with the terminal screen 13.5 MB and 1.9%, with the window 29.9 MB and 3.0%, with the webcam picture 30.7 MB and 6.5%, counting blinks 13.2 MB and 12.0%" width="860"></picture>

<sub>Core i5-12450H, with a recorded video in place of the webcam.</sub>

## More

- [Development](docs/development.md): build, structure, tests
- [JejegApp](https://jejeg.zidanbox.com): the version for the browser
- Made with [Slint](https://slint.dev). Face models from MediaPipe (Apache 2.0), font Archivo (OFL)
- [MIT](LICENSE)
