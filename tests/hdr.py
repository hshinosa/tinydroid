# hdr.py make name out.yuv: a scene in light as it is in the world, in the colours of BT.2020, as 4:2:0 with 10 bits
# hdr.py compare name in.yuv(10 bits) shown.yuv(8 bits): is what Tinydroid shows what core/src/light.rs promises? Worked out here a second time, in double precision and without a grid.
# name: pq, hlg, plain (only the colours are those of BT.2020)
import sys
import numpy as np
W, H, N = 640, 360, 3
KR, KB = 0.2627, 0.0593
KG = 1 - KR - KB
def pq(l): p = np.clip(l / 1e4, 0, None) ** (1305 / 8192); return ((107 / 128 + 2413 / 128 * p) / (1 + 2392 / 128 * p)) ** (2523 / 32)
def light(v): p = np.clip(v, 0, None) ** (32 / 2523); return 1e4 * (np.clip(p - 107 / 128, 0, None) / (2413 / 128 - 2392 / 128 * p)) ** (8192 / 1305)
A, B, C = 0.17883277, 0.28466892, 0.55991073
def hlg(e): return np.where(e <= 1 / 12, np.sqrt(3 * e), A * np.log(np.maximum(12 * e - B, 1e-9)) + C)
def scene(v): return np.where(v <= .5, v * v / 3, (np.exp((v - C) / A) + B) / 12)
def grey(c): return KR * c[..., 0] + KG * c[..., 1] + KB * c[..., 2]
def primaries(p):
    m = np.array([[x / y, 1, (1 - x - y) / y] for x, y in p[:3]]).T; x, y = p[3]
    return m * np.linalg.solve(m, [x / y, 1, (1 - x - y) / y])
D65 = (.3127, .329)
P2020 = primaries([(.708, .292), (.17, .797), (.131, .046), D65]); P709 = primaries([(.64, .33), (.3, .6), (.15, .06), D65])
def picture(k):
    """Candela per square metre: a sky with a sun, a field, bars of colours in five steps of brightness, grey from black to 1000"""
    y, x = np.mgrid[0:H, 0:W] / [[[H]], [[W]]]
    d = np.hypot((x - .72 + k * .02) * W / H, y - .22)
    sky = np.stack([40 + 160 * y, 90 + 200 * y, 330 - 80 * y], -1) + (900 * np.exp(-(d / .06) ** 4) + 250 * np.exp(-d * 5))[..., None] * [1, .93, .72]
    rough = 1 + .5 * np.sin(x * 90 + 7 * np.sin(y * 31)) * np.sin(y * 70 + 5 * np.sin(x * 23))
    field = np.stack([22 + 10 * x, 50 - 12 * x, 9 + 0 * x], -1) * (rough * (1.4 - y))[..., None]
    c = np.where((y < .5 + .03 * np.sin(x * 9))[..., None], sky, field)
    to = np.linalg.inv(P2020) @ P709
    bars = np.array([[1, 1, 1], [1, .05, .03], [.05, 1, .05], [.04, .08, 1], [1, 1, .05], [.05, 1, 1], [1, .05, 1], [.75, .45, .33]]) @ to.T
    for i in range(8):
        for j in range(5): c[int(H * (.62 + j * .05)):int(H * (.665 + j * .05)), int(W * (.05 + i * .055)):int(W * (.1 + i * .055))] = bars[i] * [5, 25, 100, 203, 600][j]
    c[int(H * .9):] = (1000 ** (x[int(H * .9):] * 1.3 - .3))[..., None]
    return np.clip(c, 0, 1000)
def write(name, path):
    with open(path, 'wb') as f:
        for k in range(N):
            c = picture(k)
            if name == 'pq': c = pq(c)
            elif name == 'hlg': s = c / 1000; c = hlg(np.clip(s * np.maximum(grey(s), 1e-9)[..., None] ** (-1 / 6), 0, 1))
            else: c = np.clip(c / 203, 0, 1) ** (1 / 2.2)
            y = grey(c); u = (c[..., 2] - y) / 2 / (1 - KB); v = (c[..., 0] - y) / 2 / (1 - KR)
            half = lambda p: p.reshape(H // 2, 2, W // 2, 2).mean((1, 3))
            for p, a, b in (y, 64, 876), (half(u), 512, 896), (half(v), 512, 896): f.write(np.round(a + b * p).astype('<u2').tobytes())
def bend(l, top):
    """BT.2390, 5.4.1, between `top` and white at 203"""
    m, t = pq(203.), pq(float(top)); e = np.minimum(pq(l) / t, 1); k = 1.5 * m / t - .5
    t2 = (e - k) / (1 - k)
    p = (2 * t2 ** 3 - 3 * t2 ** 2 + 1) * k + (t2 ** 3 - 2 * t2 ** 2 + t2) * (1 - k) + (3 * t2 ** 2 - 2 * t2 ** 3) * m / t
    return np.where(e < k, l, light(p * t))
def shown(name, y, u, v, top):
    r = y + 2 * (1 - KR) * v; b = y + 2 * (1 - KB) * u
    c = np.clip(np.stack([r, (y - KR * r - KB * b) / KG, b], -1), 0, 1)
    if name == 'plain': c = c ** 2.2
    else:
        c = light(c) if name == 'pq' else scene(c)
        if name == 'hlg': c = 1000 * c * grey(c)[..., None] ** .2
        most = np.maximum(c.max(-1), 1e-9)
        c = c * (bend(most, top) / most / 203)[..., None]
    c = np.clip(c @ (np.linalg.inv(P709) @ P2020).T, 0, 1) ** (1 / 2.2)
    y = c @ [.2126, .7152, .0722]
    return 16 + 219 * y, 128 + 224 * (c[..., 2] - y) / 1.8556, 128 + 224 * (c[..., 0] - y) / 1.5748
def compare(name, a, b, top):
    a = np.fromfile(a, '<u2').reshape(-1, W * H * 3 // 2) / 4; b = np.fromfile(b, 'u1').reshape(-1, W * H * 3 // 2) * 1.
    assert len(a) == len(b) > 0, 'other pictures: %d and %d' % (len(a), len(b))
    n = W * H; e = [[], [], []]
    for p, q in zip(a, b):
        y = (p[:n].reshape(H, W) - 16) / 219; u, v = ((p[n + i * n // 4:][:n // 4].reshape(H // 2, W // 2) - 128) / 224 for i in (0, 1))
        big = lambda p: p.repeat(2, 0).repeat(2, 1)
        e[0].append(shown(name, y, big(u), big(v), top)[0].ravel() - q[:n])
        small = np.floor(p[:n].reshape(H // 2, 2, W // 2, 2).sum((1, 3)) * 4 / 4 + .5) / 4 # (rounded as the decoder does)
        _, cu, cv = shown(name, (small - 16) / 219, u, v, top)
        e[1].append(cu.ravel() - q[n:n * 5 // 4]); e[2].append(cv.ravel() - q[n * 5 // 4:])
    e = [np.abs(np.concatenate(x)) for x in e]
    mean = [np.sqrt((x ** 2).mean()) for x in e]; far = [np.quantile(x, .999) for x in e]
    print('off by %.2f %.2f %.2f on average (rounding alone: 0.29), 99.9 %% of all below %.1f %.1f %.1f, at most %.1f %.1f %.1f' % (*mean, *far, *(x.max() for x in e)))
    sys.exit(int(max(mean) > 1.2 or max(far) > 10))
if __name__ == '__main__':
    if sys.argv[1] == 'make': write(*sys.argv[2:])
    else: compare(*sys.argv[2:5], int(sys.argv[5]) if len(sys.argv) > 5 else 1000)
