import sys, tflite, numpy as np
m = tflite.Model.GetRootAsModel(open(sys.argv[1], 'rb').read(), 0); g = m.Subgraphs(0)
B = tflite.BuiltinOperator
src, out, shape = {}, [], []
for i in range(g.OperatorsLength()):
    op = g.Operators(i); c = m.OperatorCodes(op.OpcodeIndex())
    code = max(c.BuiltinCode(), c.DeprecatedBuiltinCode()); ins = op.InputsAsNumpy()
    if code == B.DEQUANTIZE:
        src[int(op.Outputs(0))] = int(ins[0])
    if code in (B.CONV_2D, B.DEPTHWISE_CONV_2D):
        o = tflite.Conv2DOptions() if code == B.CONV_2D else tflite.DepthwiseConv2DOptions()
        o.Init(op.BuiltinOptions().Bytes, op.BuiltinOptions().Pos)
        assert o.DilationHFactor() == 1
        for j in ins[1:]:
            t = g.Tensors(src[int(j)]); assert t.Type() == tflite.TensorType.FLOAT16
            out.append(np.frombuffer(m.Buffers(t.Buffer()).DataAsNumpy().tobytes(), '<f2'))
        w = g.Tensors(int(ins[1])).ShapeAsNumpy().tolist()
        assert o.FusedActivationFunction() == 0 and (o.Padding() == 0 or w[1:3] == [1, 1])
        shape.append(('conv' if code == B.CONV_2D else 'dw', w, 'stride', o.StrideH(), 'pad', o.Padding(), 'act', o.FusedActivationFunction()))
a = np.concatenate(out); a.tofile(sys.argv[2]); print(a.size, 'params'); [print(*s) for s in shape]
