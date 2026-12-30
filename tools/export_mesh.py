import sys, tflite, numpy as np
from PIL import Image
from ai_edge_litert.interpreter import Interpreter
KEEP = [33, 133, 160, 144, 159, 145, 158, 153, 362, 263, 385, 380, 386, 374, 387, 373, 10, 152, 234, 454]
m = tflite.Model.GetRootAsModel(open(sys.argv[1], 'rb').read(), 0); g = m.Subgraphs(0)
B = tflite.BuiltinOperator
src, out = {}, []
def take(j):
    t = g.Tensors(src[int(j)]); assert t.Type() == tflite.TensorType.FLOAT16
    return np.frombuffer(m.Buffers(t.Buffer()).DataAsNumpy().tobytes(), '<f2').reshape(g.Tensors(int(j)).ShapeAsNumpy())
for i in range(g.OperatorsLength()):
    op = g.Operators(i); c = m.OperatorCodes(op.OpcodeIndex())
    code = max(c.BuiltinCode(), c.DeprecatedBuiltinCode()); ins = op.InputsAsNumpy()
    if code == B.DEQUANTIZE: src[int(op.Outputs(0))] = int(ins[0])
    if code == B.PRELU: out.append(take(ins[1]))
    if code in (B.CONV_2D, B.DEPTHWISE_CONV_2D):
        w, b = take(ins[1]), take(ins[2])
        if op.Outputs(0) == 471: continue
        if w.shape[0] == 1434:
            rows = [k * 3 + a for k in KEEP for a in (0, 1)]
            w, b = w[rows], b[rows]
        out += [w, b]
a = np.concatenate([x.ravel() for x in out]); a.tofile('model/facemesh.f16'); print(a.size, 'params')

i = Interpreter(sys.argv[1]); i.allocate_tensors()
def run(im):
    x = np.asarray(im.resize((256, 256), Image.BILINEAR))
    i.set_tensor(i.get_input_details()[0]['index'], (x.astype('f4') / 255)[None]); i.invoke()
    o = {d['name']: i.get_tensor(d['index']).copy() for d in i.get_output_details()}
    return x, o, o['Identity'].reshape(478, 3)[:, :2]
im = Image.open(sys.argv[2]).convert('RGB').crop([int(v) for v in sys.argv[3:7]])
x, o, p = run(im); p = p[KEEP]
x.tofile('tests/data/face256.rgb')
np.concatenate([o['Identity_1'].ravel(), p.ravel()]).astype('<f4').tofile('tests/data/face256.out')
print('face presence', o['Identity_1'].ravel(), 'eye corners', p[:2].tolist())
