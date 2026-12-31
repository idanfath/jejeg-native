import numpy as np
import tflite

OPERATORS = tflite.BuiltinOperator
CONVOLUTIONS = (OPERATORS.CONV_2D, OPERATORS.DEPTHWISE_CONV_2D)


class Weights:
    def __init__(self, path):
        with open(path, "rb") as file:
            self.model = tflite.Model.GetRootAsModel(file.read(), 0)
        self.graph = self.model.Subgraphs(0)
        self.stored_in = {}

    def operators(self):
        for i in range(self.graph.OperatorsLength()):
            operator = self.graph.Operators(i)
            code = self.model.OperatorCodes(operator.OpcodeIndex())
            kind = max(code.BuiltinCode(), code.DeprecatedBuiltinCode())
            inputs = operator.InputsAsNumpy()
            if kind == OPERATORS.DEQUANTIZE:
                self.stored_in[int(operator.Outputs(0))] = int(inputs[0])
            yield kind, operator, inputs

    def read(self, tensor):
        stored = self.graph.Tensors(self.stored_in[int(tensor)])
        assert stored.Type() == tflite.TensorType.FLOAT16
        data = self.model.Buffers(stored.Buffer()).DataAsNumpy().tobytes()
        return np.frombuffer(data, "<f2").reshape(self.shape(tensor))

    def shape(self, tensor):
        return self.graph.Tensors(int(tensor)).ShapeAsNumpy()


def save(arrays, path):
    joined = np.concatenate([array.ravel() for array in arrays])
    joined.tofile(path)
    print(joined.size, "weights in", path)
