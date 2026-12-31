import sys

import tflite

from weights import CONVOLUTIONS, OPERATORS, Weights, save

SAME_PADDING = 0


def check_supported(kind, operator, kernel_shape):
    options = tflite.Conv2DOptions() if kind == OPERATORS.CONV_2D else tflite.DepthwiseConv2DOptions()
    options.Init(operator.BuiltinOptions().Bytes, operator.BuiltinOptions().Pos)
    assert options.DilationHFactor() == 1
    assert options.FusedActivationFunction() == 0
    assert options.Padding() == SAME_PADDING or list(kernel_shape[1:3]) == [1, 1]


def main(model, output):
    weights = Weights(model)
    arrays = []
    for kind, operator, inputs in weights.operators():
        if kind in CONVOLUTIONS:
            check_supported(kind, operator, weights.shape(inputs[1]))
            arrays += [weights.read(tensor) for tensor in inputs[1:]]
    save(arrays, output)


main(*sys.argv[1:])
