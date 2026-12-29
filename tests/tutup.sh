#!/bin/bash
# tutup.sh [<tinydroid binary> <image>]: what an app gets while nobody can see the window (`seen 0`, as the window of a Mac says it): few beats and pictures, but its timers and
# sound as before, and everything again as soon as it is seen (tests/tutup). O=<folder>: keep the log there
B=$(realpath "${1:-target/${P:-quick}/tinydroid}"); I=$(realpath "${2:-image}"); cd "$(dirname "$0")/.."; T=$(mktemp -d)
bash tests/apk.sh tests/tutup $T/tutup.apk > $T/apk.log 2>&1 || { cat $T/apk.log; exit 1; }
# F1 is key 131. The processor time is that of the whole program, looked at whenever the app speaks (inside of it the clock of the processor is the one on the wall)
python3 -B - $B $I $T <<'P'; r=$?
import os, re, subprocess, sys
b, i, t = sys.argv[1:]; good = bad = 0; hz = os.sysconf('SC_CLK_TCK')
def ok(name, is_, more=''):
    global good, bad
    if is_: good += 1
    else: bad += 1; print(f'FAILED: {name}: {more}')
def run(name, script, seconds=120):
    "the lines of the app, each with the ms of processor time that the program has had by then"
    p = subprocess.Popen(['timeout', str(seconds), b, t + '/tutup.apk', '--sys', i, '--data', f'{t}/{name}', '--no-adb', '--log', '4', '--script', script], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, text=True, errors='replace')
    out = []
    with open(f'{t}/{name}.log', 'w') as f:
        for l in p.stdout:
            f.write(l)
            if ' Tutup: ' in l:
                try:
                    kid = open(f'/proc/{p.pid}/task/{p.pid}/children').read().split()[0]; s = open(f'/proc/{kid}/stat').read().rsplit(') ')[1].split(); cpu = (int(s[11]) + int(s[12])) * 1000 // hz
                except (OSError, IndexError): cpu = 0
                out.append((l.split(' Tutup: ')[1].strip(), cpu))
    p.wait(); return out
def keys(out): return [dict(zip(['at'] + l.split()[2::2] + ['cpu'], [int(l.split()[1])] + [int(x) for x in l.split()[3::2]] + [c])) for l, c in out if l.startswith('at ')]
v = keys(run('rate', 'wait 5000; key 131; wait 3000; key 131; seen 0; wait 1000; key 131; wait 4000; key 131; seen 1; key 131; wait 300; key 131; wait 2000; key 131'))
ok('the app says how far it is', len(v) == 7, len(v))
if len(v) == 7:
    def per(a, b): s = (v[b]['at'] - v[a]['at']) / 1000; return {k: (v[b][k] - v[a][k]) / s for k in v[a] if k != 'at'}
    s, u, back = per(0, 1), per(2, 3), per(5, 6)
    for n, x in (('seen', s), ('not seen', u), ('seen again', back)): print(f"  {n}: " + ', '.join(f'{k} {x[k]:.1f}' for k in ('beats', 'draws', 'paints', 'swaps', 'ticks', 'sound', 'cpu')) + ' (a second; sound in ms, cpu in ms)')
    for k in ('beats', 'draws', 'paints', 'swaps'):
        ok(k + ' while seen', s[k] > 15, s[k]); ok(k + ' while not seen', 1 <= u[k] <= 5.5, u[k]); ok(k + ' again', back[k] > 0.6 * s[k], back[k])
    ok('timers go on', u['ticks'] > 0.8 * s['ticks'], (s['ticks'], u['ticks']))
    ok('sound goes on', 900 < u['sound'] < 1100, u['sound'])
    ok('less work', u['cpu'] < 0.5 * s['cpu'], (s['cpu'], u['cpu']))
    # 300 ms after it is seen again: 18 beats at 60 a second, and a slow one would have come only after up to 250 ms
    ok('quick again at once', v[5]['beats'] - v[4]['beats'] >= 9, v[5]['beats'] - v[4]['beats'])
print(f'{good} ok, {bad} failed'); sys.exit(bad > 0)
P
[ -z "$O" ] || { mkdir -p $O; cp $T/*.log $O; }; rm -rf $T; exit $r
