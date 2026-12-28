#!/usr/bin/env python3
# pdf.py make <folder>: PDF files by hand and with reportlab, for what programs write rarely (tests/pdf.sh makes the others)
# pdf.py compare <ours.ppm> <theirs.ppm> <far> [<both.png>]: how far apart two pictures of a page are. Fails if more than <far> per cent of the places look different, seen from a little further away: letters of two programs never lie on the same pixels.
import sys, zlib, struct, math, io
from PIL import Image, ImageDraw
def make(o):
    def pdf(name, objs, content, res='', extra='', box='0 0 400 400'):
        objs = dict(objs); objs[1] = b'<</Type/Catalog/Pages 2 0 R%s>>' % extra.encode(); objs[2] = b'<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[%s]>>' % box.encode()
        objs[3] = b'<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<<%s>>>>' % res.encode(); objs[4] = st('', content.encode())
        d = b'%PDF-1.7\n%\xe2\xe3\xcf\xd3\n'; at = {}
        for i in sorted(objs): at[i] = len(d); d += b'%d 0 obj\n' % i + (objs[i] if isinstance(objs[i], bytes) else objs[i].encode()) + b'\nendobj\n'
        x = len(d); n = max(objs) + 1; d += b'xref\n0 %d\n0000000000 65535 f \n' % n + b''.join(b'%010d 00000 n \n' % at[i] if i in at else b'0000000000 00000 f \n' for i in range(1, n))
        open(f'{o}/{name}.pdf', 'wb').write(d + b'trailer\n<</Size %d/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n' % (n, x))
    def st(d, b): return b'<<%s/Length %d>>stream\n' % (d.encode(), len(b)) + b + b'\nendstream'
    F = '<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>'
    S = '<</FunctionType 3/Domain[0 1]/Bounds[.3 .7]/Encode[0 1 1 0 0 1]/Functions[%s <</FunctionType 2/Domain[0 1]/C0[1 1 0]/C1[0 1 0]/N 2>> %s]>>' % (F, F)
    p4 = '{ 2 copy mul 3 1 roll add 2 div dup 360 mul sin abs exch }'
    def mesh4():
        b = b''
        for f, x, y, c in [(0, 0, 0, (255, 0, 0)), (0, 1, 0, (0, 255, 0)), (0, .5, 1, (0, 0, 255)), (1, 1, 1, (255, 255, 0))]: b += struct.pack('>BHH3B', f, int(x * 65535), int(y * 65535), *c)
        return b
    def mesh5(): return b''.join(struct.pack('>HH3B', int(x / 3 * 65535), int((y / 3 * .8 + .1 + .1 * math.sin(x * 2)) * 65535), x * 80, y * 80, 128) for y in range(4) for x in range(4))
    P6 = [(0, 0), (.1, .3), (-.1 + .1, .7), (0, 1), (.3, .8), (.7, 1), (1, 1), (.8, .7), (1, .3), (1, 0), (.7, .2), (.3, 0)]
    def mesh(k): return struct.pack('>B', 0) + b''.join(struct.pack('>HH', int(x * 65535), int(y * 65535)) for x, y in P6 + ([(.4, .4), (.3, .7), (.7, .6), (.6, .3)] if k == 7 else [])) + bytes([255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0])
    M = '/ColorSpace/DeviceRGB/BitsPerCoordinate 16/BitsPerComponent 8/BitsPerFlag 8/Decode[0 100 0 100 0 1 0 1 0 1]'
    pdf('shadings', {10: '<</ShadingType 2/ColorSpace/DeviceRGB/Coords[20 0 80 0]/Function %s/Extend[true false]>>' % S, 11: '<</ShadingType 3/ColorSpace/DeviceRGB/Coords[30 50 10 70 50 40]/Function %s/Extend[true true]>>' % F, 12: '<</ShadingType 3/ColorSpace/DeviceRGB/Coords[20 50 20 80 50 5]/Function %s/Extend[false true]>>' % F,
      13: '<</ShadingType 1/ColorSpace/DeviceRGB/Domain[0 1 0 1]/Matrix[100 0 0 100 0 0]/Function 20 0 R>>', 20: st('/FunctionType 4/Domain[0 1 0 1]/Range[0 1 0 1 0 1]', b'{ 2 copy mul 3 1 roll 2 copy add 2 div 3 1 roll pop 360 mul sin abs }'),
      14: st('/ShadingType 4' + M, mesh4()), 15: st('/ShadingType 5/VerticesPerRow 4' + M, mesh5()), 16: st('/ShadingType 6' + M, mesh(6)), 17: st('/ShadingType 7' + M, mesh(7)),
      18: '<</PatternType 2/Shading 10 0 R/Matrix[1 0 0 1 10 10]>>', 19: '<</ShadingType 2/ColorSpace/DeviceCMYK/Coords[0 0 100 100]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0 0]/C1[0 0 1 0]/N 1>>>>'},
      ''.join('q 1 0 0 1 %d %d cm 0 0 100 100 re W n /S%d sh Q\n' % (20 + 125 * (i % 3), 270 - 125 * (i // 3), i) for i in range(9)) + '/Pattern cs /P scn 10 5 380 12 re f',
      '/Shading<<' + ''.join('/S%d %d 0 R' % (i, [10, 11, 12, 13, 14, 15, 16, 17, 19][i]) for i in range(9)) + '>>/Pattern<</P 18 0 R>>')
    modes = 'Normal Multiply Screen Overlay Darken Lighten ColorDodge ColorBurn HardLight SoftLight Difference Exclusion Hue Saturation Color Luminosity'.split()
    pdf('blend', {10: '<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 90 0]/Function %s>>' % S, 11: '<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 0 90]/Function<</FunctionType 2/Domain[0 1]/C0[.1 .9 .3]/C1[.9 .5 .1]/N 1>>>>'},
      ''.join('q 1 0 0 1 %d %d cm 0 0 90 90 re W n /A sh /G%d gs 10 10 70 70 re W n /B sh Q\n' % (5 + 100 * (i % 4), 305 - 100 * (i // 4), i) for i in range(16)), '/Shading<</A 10 0 R/B 11 0 R>>/ExtGState<<' + ''.join('/G%d<</BM/%s>>' % (i, m) for i, m in enumerate(modes)) + '>>')
    G = '/Type/XObject/Subtype/Form/Group<</S/Transparency/CS/DeviceRGB>>'
    pdf('groups', {10: st(G + '/BBox[0 0 200 200]', b'1 0 0 rg 20 20 100 100 re f 0 0 1 rg 60 60 100 100 re f'), 11: st(G + '/BBox[0 0 400 400]/Resources<</Shading<</S 12 0 R>>>>', b'/S sh'), 12: '<</ShadingType 2/ColorSpace/DeviceGray/Coords[200 0 400 0]/Function<</FunctionType 2/Domain[0 1]/C0[0]/C1[1]/N 1>>/Extend[true true]>>',
      13: st(G + '/BBox[0 0 200 200]', b'0 g 100 100 m 180 100 l 100 180 l f .5 g 20 20 60 60 re f'),
      14: st('/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 10 10]/XStep 12/YStep 12/Resources<<>>/Matrix[1 .2 0 1 0 0]', b'0 .5 0 rg 0 0 5 5 re f 1 0 0 RG 5 5 m 10 10 l S'), 15: st('/PatternType 1/PaintType 2/TilingType 1/BBox[0 0 30 30]/XStep 30/YStep 30/Resources<<>>', b'15 15 m 25 15 l 15 25 l f 2 w 0 0 m 30 30 l S')},
      '.9 g 0 0 400 400 re f q /A gs /F Do Q q 1 0 0 1 200 0 cm /F Do Q q /M gs 0 .6 0 rg 200 200 200 200 re f Q q 1 0 0 1 0 200 cm /L gs 1 0 1 rg 0 0 200 200 re f Q /Pattern cs /P scn 20 240 60 100 re f /PC cs 1 0 0 /Q scn 100 240 80 150 re f',
      '/XObject<</F 10 0 R>>/ExtGState<</A<</ca .5>>/M<</SMask<</S/Luminosity/G 11 0 R>>>>/L<</SMask<</S/Alpha/G 13 0 R>>>>>>/Pattern<</P 14 0 R/Q 15 0 R>>/ColorSpace<</PC[/Pattern/DeviceRGB]>>')
    def fax():
        im = Image.new('1', (400, 300), 1); d = ImageDraw.Draw(im); d.ellipse((50, 50, 200, 250), fill=0); d.text((220, 100), 'A fax of a page\nwith small words', fill=0)
        for x in range(0, 400, 7): d.line((x, 270, x + 20, 299), fill=0)
        r = []
        for c in 'group4', 'group3':
            b = io.BytesIO(); im.save(b, 'TIFF', compression=c); t = Image.open(io.BytesIO(b.getvalue())); g = t.tag_v2; r.append((b.getvalue(), g[273], g[279], g.get(278), g.get(292, 0), g.get(266, 1)))
        return r
    g4, g3 = fax()
    cut = lambda r: b''.join(r[0][a:a + n] for a, n in zip(r[1], r[2]))
    assert len(g4[1]) == 1
    def tile(n, w, k, f): return bytes(f(x, y, c) & 255 for y in range(n) for x in range(w) for c in range(k))
    def bits(b, vals):
        r = 0; out = bytearray(); k = 0
        for v in vals: r = r << b | v; k += b; 
        while k % 8: r <<= 1; k += 1
        return r.to_bytes(k // 8, 'big')
    I = '/Type/XObject/Subtype/Image'
    pdf('images', {10: st(I + '/Width 400/Height 300/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/CCITTFaxDecode/DecodeParms<</K -1/Columns 400/Rows 300/BlackIs1 false>>', cut(g4)),
      11: st(I + '/Width 16/Height 16/BitsPerComponent 4/ColorSpace[/Indexed/DeviceRGB 15<%s>]' % ''.join('%02x%02x%02x' % (i * 17, 255 - i * 17, i * 40 % 256) for i in range(16)), b''.join(bits(4, [(x ^ y) & 15 for x in range(16)]) for y in range(16))),
      12: st(I + '/Width 8/Height 8/ImageMask true/BitsPerComponent 1', bytes([0xaa, 0x55] * 4)), 13: st(I + '/Width 20/Height 20/BitsPerComponent 8/ColorSpace/DeviceCMYK', tile(20, 20, 4, lambda x, y, c: [x * 12, y * 12, 0, (x + y) * 3][c])),
      14: st(I + '/Width 20/Height 20/BitsPerComponent 8/ColorSpace/DeviceRGB/Mask[0 100 0 255 0 255]', tile(20, 20, 3, lambda x, y, c: [x * 12, y * 12, 200][c])), 15: st(I + '/Width 20/Height 20/BitsPerComponent 8/ColorSpace/DeviceRGB/SMask 16 0 R', tile(20, 20, 3, lambda x, y, c: [x * 12, y * 12, 0][c])),
      16: st(I + '/Width 100/Height 100/BitsPerComponent 8/ColorSpace/DeviceGray', tile(100, 100, 1, lambda x, y, c: 255 if (x - 50) ** 2 + (y - 50) ** 2 < 2000 else 40)), 17: st(I + '/Width 20/Height 20/BitsPerComponent 16/ColorSpace[/CalRGB<</WhitePoint[.95 1 1.09]/Gamma[2.2 2.2 2.2]>>]', b''.join(struct.pack('>3H', x * 3000, y * 3000, 30000) for y in range(20) for x in range(20))),
      18: st(I + '/Width 30/Height 30/BitsPerComponent 2/ColorSpace[/Separation/Spot/DeviceCMYK<</FunctionType 2/Domain[0 1]/C0[0 0 0 0]/C1[0 .8 1 0]/N 1>>]', b''.join(bits(2, [(x // 4 + y // 4) & 3 for x in range(30)]) + b'' for y in range(30))),
      19: st(I + '/Width 30/Height 30/BitsPerComponent 8/ColorSpace[/Lab<</WhitePoint[.9642 1 .8249]/Range[-100 100 -100 100]>>]', tile(30, 30, 3, lambda x, y, c: [180, x * 8, y * 8][c])), 20: st(I + '/Width 1000/Height 1000/BitsPerComponent 8/ColorSpace/DeviceGray/Filter/FlateDecode/DecodeParms<</Predictor 15/Columns 1000>>', zlib.compress(b''.join(b'\2' + bytes((1 if (x // 50 + y // 50) % 2 else 2) for x in range(1000)) for y in range(1000))))},
      'q 180 0 0 135 10 260 cm /I10 Do Q ' + ''.join('q %s cm /I%d Do Q ' % (m, i) for i, m in [(11, '90 0 0 90 200 300'), (13, '90 0 0 90 300 300'), (14, '90 0 0 90 10 160'), (15, '90 0 0 90 110 160'), (17, '80 0 0 80 210 200'), (18, '80 0 0 80 300 200'), (19, '80 0 0 80 10 60'), (20, '80 20 -20 80 130 60')]) + '1 0 0 rg q 60 0 0 60 220 120 cm /I12 Do Q q 40 30 -30 40 340 110 cm /I12 Do Q q 80 0 0 40 220 60 cm BI /W 4/H 2/CS/RGB/BPC 8/F/AHx ID ff000000ff000000ffffff00 00ffffff00ff808080000000> EI Q 0 0 1 rg 300 60 20 20 re f',
      '/XObject<<' + ''.join('/I%d %d 0 R' % (i, i) for i in range(10, 21)) + '>>')
    T3 = {10: '<</Type/Font/Subtype/Type3/FontBBox[0 0 750 750]/FontMatrix[.001 0 0 .001 0 0]/CharProcs<</sq 11 0 R/tr 12 0 R>>/Encoding<</Differences[97/sq/tr]>>/FirstChar 97/LastChar 98/Widths[1000 1000]/Resources<<>>>>', 11: st('', b'1000 0 0 0 750 750 d1 0 0 750 750 re f'), 12: st('', b'1000 0 d0 1 0 0 rg 0 0 m 375 750 l 750 0 l f'),
      13: '<</Type/Font/Subtype/Type1/BaseFont/Helvetica-Bold>>', 14: '<</Type/Font/Subtype/Type1/BaseFont/Times-Roman/Encoding/WinAnsiEncoding>>', 15: '<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 400 0]/Function %s>>' % F}
    pdf('text', T3, 'BT /T 40 Tf 0 .5 0 rg 20 340 Td (ababba) Tj ET BT /H 60 Tf 7 Tr 20 250 Td (Clipped) Tj ET /S sh', '/Font<</T 10 0 R/H 13 0 R/R 14 0 R>>/Shading<</S 15 0 R>>')
    pdf('text2', T3, 'BT /R 20 Tf 20 350 Td 3 Tc (spaced letters) Tj 0 Tc 10 Tw 0 -30 Td (wide spaces here) Tj 0 Tw 150 Tz 0 -30 Td (stretched) Tj 100 Tz 5 Ts (raised) Tj 0 Ts 24 TL T* [(K)120(e)-300(rn)]TJ (next) \' 1 0 .3 1 20 180 Tm (slanted) Tj .7 .7 -.7 .7 200 100 Tm /H 30 Tf (turned) Tj ET 5 w 1 J 1 j [0 12] 0 d 20 50 m 380 50 l S 0 J 0 j [20 10] 5 d 20 80 m 180 130 l 100 30 l s [] 0 d 0 w 10 10 380 380 re S', '/Font<</T 10 0 R/H 13 0 R/R 14 0 R>>')
    # with the 14 fonts that everybody has, and pictures
    from reportlab.pdfgen import canvas
    from reportlab.lib.utils import ImageReader
    from reportlab.lib.colors import red, yellow, green, orange
    c = canvas.Canvas(o + '/reportlab.pdf', pagesize=(500, 700)); y = 670
    for f in 'Helvetica Helvetica-Bold Helvetica-Oblique Helvetica-BoldOblique Times-Roman Times-Bold Times-Italic Times-BoldItalic Courier Courier-Bold Courier-Oblique Courier-BoldOblique Symbol ZapfDingbats'.split():
        c.setFont(f, 14); c.drawString(20, y, f + ' ABC abc 0123 The quick brown fox äöüß'); y -= 20
    c.setFillColorCMYK(.8, .1, 0, .1); c.rect(20, 300, 60, 60, fill=1); c.setFillColorCMYK(0, .9, .9, 0); c.circle(130, 330, 30, fill=1)
    c.linearGradient(200, 300, 300, 360, (red, yellow, green), extend=False); 
    im = Image.new('RGB', (120, 80)); im.putdata([(x * 2, y * 3, (x * y) % 256) for y in range(80) for x in range(120)])
    c.drawImage(ImageReader(im), 20, 200, 120, 80); c.saveState(); c.translate(200, 200); c.rotate(20); c.drawImage(ImageReader(im), 0, 0, 90, 60); c.restoreState()
    b = io.BytesIO(); im.save(b, 'JPEG', quality=90); b.seek(0); c.drawImage(ImageReader(b), 320, 200, 120, 80)
    b = io.BytesIO(); im.convert('CMYK').save(b, 'JPEG', quality=90); b.seek(0); c.drawImage(ImageReader(b), 320, 100, 120, 80)
    im.putalpha(Image.linear_gradient('L').resize((120, 80))); c.drawImage(ImageReader(im), 20, 100, 120, 80, mask='auto')
    c.drawImage(ImageReader(im.convert('L').convert('1')), 170, 100, 120, 80); 
    t = c.beginText(20, 60); t.setFont('Helvetica', 30); t.setTextRenderMode(1); t.textOut('Outline '); t.setTextRenderMode(2); t.setFillColor(orange); t.textOut('Both'); c.drawText(t)
    c.showPage(); c.setPageRotation(90); c.drawString(50, 50, 'turned page'); c.rect(100, 100, 50, 200); c.showPage(); c.save()
def compare(a, b, far, png=None):
    import numpy as np
    x, y = Image.open(a).convert('RGB'), Image.open(b).convert('RGB')
    if max(abs(x.width - y.width), abs(x.height - y.height)) > 1: sys.exit(f'{x.size} instead of {y.size}')
    y = y.crop((0, 0, *x.size)); p, q = np.asarray(x).astype(int), np.asarray(y).astype(int)
    soft = lambda v: v[:v.shape[0] // 4 * 4, :v.shape[1] // 4 * 4].reshape(v.shape[0] // 4, 4, v.shape[1] // 4, 4, 3).mean((1, 3))
    d = abs(soft(p) - soft(q)).max(2)
    if png: w = Image.new('RGB', (x.width * 2 + 4, x.height)); w.paste(x, (0, 0)); w.paste(y, (x.width + 4, 0)); w.save(png)
    print(f'mean {abs(p - q).mean():.2f} of 255, {(d > 32).mean() * 100:.2f} % of the places differ')
    if (d > 32).mean() * 100 > float(far): sys.exit(1)
make(sys.argv[2]) if sys.argv[1] == 'make' else compare(*sys.argv[2:])
