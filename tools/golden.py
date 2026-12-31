import sys

import numpy as np
from PIL import Image, ImageOps

import runner


def main(model, photo, folder):
    pixels = np.asarray(ImageOps.pad(Image.open(photo).convert("RGB"), (128, 128)))
    outputs = {output.shape: output for output in runner.run(model, pixels.astype("f4") / 127.5 - 1).values()}
    scores, boxes = outputs[1, 896, 1], outputs[1, 896, 16]
    pixels.tofile(f"{folder}/face128.rgb")
    runner.save([scores, boxes], f"{folder}/face128.out")
    print("best score (logit)", scores.max())


main(*sys.argv[1:])
