#!/usr/bin/env python3
"""icon.py <icon.svg as a PNG of 1024x1024> <out.icns>: the icon of Tinydroid.app; needs Pillow. Such a PNG comes out of any browser, without a background."""
import io, struct, sys
from PIL import Image
i = Image.open(sys.argv[1]).convert('RGBA')
def png(n):
    b = io.BytesIO(); i.resize((n, n), Image.LANCZOS).quantize(256, method=Image.Quantize.FASTOCTREE).save(b, 'PNG', optimize=True); return b.getvalue()
# 16, 32, 128 and 256 points on a Retina screen, and 128, 256 and 512 on others
out = b''.join(struct.pack('>4sI', k, len(d) + 8) + d for k, d in [(k, png(n)) for k, n in [(b'ic11', 32), (b'ic12', 64), (b'ic07', 128), (b'ic13', 256), (b'ic08', 256), (b'ic14', 512), (b'ic09', 512)]])
open(sys.argv[2], 'wb').write(struct.pack('>4sI', b'icns', len(out) + 8) + out)
