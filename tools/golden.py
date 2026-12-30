import sys, numpy as np
from PIL import Image, ImageOps
from ai_edge_litert.interpreter import Interpreter
x = np.asarray(ImageOps.pad(Image.open(sys.argv[2]).convert('RGB'), (128, 128)))
x.tofile(sys.argv[3] + '/face128.rgb')
i = Interpreter(sys.argv[1]); i.allocate_tensors()
i.set_tensor(i.get_input_details()[0]['index'], (x.astype('f4') / 127.5 - 1)[None]); i.invoke()
o = {tuple(d['shape']): i.get_tensor(d['index']) for d in i.get_output_details()}
np.concatenate([o[1, 896, 1].ravel(), o[1, 896, 16].ravel()]).astype('<f4').tofile(sys.argv[3] + '/face128.out')
print('best score (logit)', o[1, 896, 1].max())
