import numpy as np
from ai_edge_litert.interpreter import Interpreter


def run(model, picture):
    interpreter = Interpreter(model)
    interpreter.allocate_tensors()
    interpreter.set_tensor(interpreter.get_input_details()[0]["index"], picture[None])
    interpreter.invoke()
    return {output["name"]: interpreter.get_tensor(output["index"]).copy() for output in interpreter.get_output_details()}


def save(arrays, path):
    np.concatenate([array.ravel() for array in arrays]).astype("<f4").tofile(path)
