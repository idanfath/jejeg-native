import sys

import numpy as np
from PIL import Image

import runner
import weights
from weights import CONVOLUTIONS, OPERATORS, Weights

POINTS = [33, 133, 160, 144, 159, 145, 158, 153, 362, 263, 385, 380, 386, 374, 387, 373, 10, 152, 234, 454]
ALL_COORDINATES = 478 * 3
UNUSED_OUTPUT = 471


def export_weights(model, output):
    source = Weights(model)
    arrays = []
    for kind, operator, inputs in source.operators():
        if kind == OPERATORS.PRELU:
            arrays.append(source.read(inputs[1]))
        if kind in CONVOLUTIONS and operator.Outputs(0) != UNUSED_OUTPUT:
            kernel, bias = source.read(inputs[1]), source.read(inputs[2])
            if kernel.shape[0] == ALL_COORDINATES:
                kept = [point * 3 + axis for point in POINTS for axis in (0, 1)]
                kernel, bias = kernel[kept], bias[kept]
            arrays += [kernel, bias]
    weights.save(arrays, output)


def export_example(model, photo, square, folder):
    face = Image.open(photo).convert("RGB").crop(square).resize((256, 256), Image.BILINEAR)
    pixels = np.asarray(face)
    outputs = runner.run(model, pixels.astype("f4") / 255)
    presence = outputs["Identity_1"]
    points = outputs["Identity"].reshape(478, 3)[POINTS, :2]
    pixels.tofile(f"{folder}/face256.rgb")
    runner.save([presence, points], f"{folder}/face256.out")
    print("face presence", presence.ravel(), "eye corners", points[:2].tolist())


def main(model, photo, *square):
    export_weights(model, "model/facemesh.f16")
    export_example(model, photo, [int(side) for side in square], "tests/data")


main(*sys.argv[1:])
