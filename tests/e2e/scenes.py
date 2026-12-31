import pathlib

import numpy as np
from PIL import Image

DATA = pathlib.Path(__file__).parent.parent / "data"
WIDTH, HEIGHT = 640, 480
WALL = (120, 125, 130)
CENTRE = (320, 190)


def face():
    pixels = np.fromfile(DATA / "face256.rgb", dtype=np.uint8).reshape(256, 256, 3)
    return Image.fromarray(pixels)


def frame(picture=None, down=0, across=0, angle=0, scale=1.0):
    canvas = Image.new("RGB", (WIDTH, HEIGHT), WALL)
    if picture:
        size = round(256 * scale)
        mask = Image.new("L", picture.size, 255)
        turned = picture.resize((size, size)).rotate(angle, expand=True)
        mask = mask.resize((size, size)).rotate(angle, expand=True)
        corner = (CENTRE[0] + across - turned.width // 2, CENTRE[1] + down - turned.height // 2)
        canvas.paste(turned, corner, mask)
    return yuyv(canvas)


def yuyv(picture):
    r, g, b = np.moveaxis(np.asarray(picture, dtype=np.float32), 2, 0)
    y = 16 + 0.257 * r + 0.504 * g + 0.098 * b
    u = 128 - 0.148 * r - 0.291 * g + 0.439 * b
    v = 128 + 0.439 * r - 0.368 * g - 0.071 * b
    out = np.empty((HEIGHT, WIDTH, 2), dtype=np.uint8)
    out[..., 0] = y.round()
    out[:, 0::2, 1] = ((u[:, 0::2] + u[:, 1::2]) / 2).round()
    out[:, 1::2, 1] = ((v[:, 0::2] + v[:, 1::2]) / 2).round()
    return out.tobytes()


def write(folder):
    person = face()
    frames = {
        "upright": frame(person),
        "slouch": frame(person, down=100),
        "close": frame(person, down=20, scale=1.45),
        "left": frame(person, angle=20),
        "right": frame(person, angle=-20),
        "away": frame(),
    }
    folder.mkdir(parents=True, exist_ok=True)
    for name, data in frames.items():
        (folder / name).write_bytes(data)
