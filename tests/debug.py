"""debug.py <tinydroid binary> <image> [part...]: debugging Java with the protocol that every debugger speaks (JDWP), by a small one that lives here, and with the JDK's own jdb. The app
is tests/debug, built as Android Studio builds one that is under development, and once more as people get it. ADB=<client>, PORT"""
import os, re, socket, struct, subprocess, sys, time
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import adb
from adb import HERE, HOME, Device

APP, REL = 'id.tinydroid.debug', 'id.tinydroid.debugrel'
P = 'Lid/tinydroid/debug/'
SRC = open(f'{HERE}/tests/debug/src/id/tinydroid/debug/Main.java').read().split('\n')
def line(mark): return next(i + 1 for i, l in enumerate(SRC) if l.endswith(f'// {mark}'))
STEP, BREAK, THROWN, BORN, DIED, LOADED, READ, WRITTEN, ENTRY, EXIT, RETURNS, START, END = 1, 2, 4, 6, 7, 8, 20, 21, 40, 41, 42, 90, 99
INTO, OVER, OUT = 0, 1, 2

class No(Exception): pass
class Bytes:
    def __init__(self, d): self.d, self.o = d, 0
    def get(self, f): r = struct.unpack_from('>' + f, self.d, self.o); self.o += struct.calcsize('>' + f); return r[0] if len(r) == 1 else r
    def text(self): n = self.get('I'); self.o += n; return self.d[self.o - n:self.o].decode()
    def value(self, t=None):
        """A primitive value as Python has it, an object as its type and number"""
        t = t or chr(self.get('B'))
        if t == 'V': return None
        return self.get({'Z': '?', 'B': 'b', 'S': 'h', 'C': 'H', 'I': 'i', 'F': 'f', 'J': 'q', 'D': 'd'}[t]) if t in 'ZBSCIFJD' else (t, self.get('Q'))
    def place(self): t, c, m, i = self.get('BQQQ'); return c, m, i
def text(s): b = s.encode(); return struct.pack('>I', len(b)) + b
def value(t, v): return t.encode() + (struct.pack('>' + {'Z': '?', 'B': 'b', 'S': 'h', 'C': 'H', 'I': 'i', 'F': 'f', 'J': 'q', 'D': 'd'}[t], v) if t in 'ZBSCIFJD' else struct.pack('>Q', v))

class Wire:
    def __init__(self, port):
        self.s = socket.create_connection(('127.0.0.1', port), 20); self.n = 0; self.events = []; self.chunks = []; self.names = {}
        self.s.sendall(b'JDWP-Handshake')
        if self.exact(14) != b'JDWP-Handshake': raise EOFError
    def exact(self, n):
        d = b''
        while len(d) < n:
            x = self.s.recv(n - len(d))
            if not x: raise EOFError
            d += x
        return d
    def packet(self):
        n, i, f = struct.unpack('>IIB', self.exact(9)); k = self.exact(2); d = self.exact(n - 11)
        if f & 0x80: return i, struct.unpack('>H', k)[0], d
        if tuple(k) == (199, 1): self.chunks.append((d[:4].decode(), d[8:])); return None
        assert tuple(k) == (64, 100), k
        b = Bytes(d); halts, m = b.get('BI')
        for _ in range(m):
            kind, r = b.get('BI'); e = {'kind': kind, 'id': r, 'halts': halts, 'with': m}
            if kind != END: e['thread'] = b.get('Q')
            if kind in (STEP, BREAK, THROWN, READ, WRITTEN, ENTRY, EXIT, RETURNS): e['at'] = b.place()
            if kind == THROWN: e['what'] = b.value(); e['to'] = b.place()
            if kind == RETURNS: e['value'] = b.value()
            if kind == LOADED: e['tag'], e['class'] = b.get('BQ'); e['name'] = b.text(); b.get('I')
            if kind in (READ, WRITTEN): b.get('B'); e['class'], e['field'] = b.get('QQ'); e['of'] = b.value()
            if kind == WRITTEN: e['value'] = b.value()
            self.events.append(e)
        assert b.o == len(d), e
    def send(self, a, b, f='', *v): self.n += 1; d = struct.pack('>' + f, *v) if f != 'raw' else v[0]; self.s.sendall(struct.pack('>IIBBB', 11 + len(d), self.n, 0, a, b) + d); return self.n
    def answer(self, n):
        while True:
            r = self.packet()
            if r and r[0] == n:
                if r[1]: raise No(r[1])
                return Bytes(r[2])
    def ask(self, *a): return self.answer(self.send(*a))
    def wait(self, *kinds, t=15):
        """The next event of one of these kinds; those before it are forgotten"""
        self.s.settimeout(t)
        try:
            while True:
                while self.events:
                    e = self.events.pop(0)
                    if e['kind'] in kinds: return e
                self.packet()
        except socket.timeout: return None
        finally: self.s.settimeout(20)
    def quiet(self, *kinds, t=.7): return self.wait(*kinds, t=t) is None
    # ---- names ----
    def classes(self, sig): b = self.ask(1, 2, 'raw', text(sig)); return [b.get('BQI')[1] for _ in range(b.get('I'))]
    def cls(self, sig): return self.classes(sig)[0]
    def methods(self, c): b = self.ask(2, 15, 'Q', c); r = {}; return [(b.get('Q'), b.text(), b.text(), b.text(), b.get('I')) for _ in range(b.get('I'))]
    def method(self, c, name, sig=None): return next(m[0] for m in self.methods(c) if m[1] == name and sig in (None, m[2]))
    def fields(self, c): b = self.ask(2, 14, 'Q', c); return {n: (i, s) for i, n, s, _, _ in [(b.get('Q'), b.text(), b.text(), b.text(), b.get('I')) for _ in range(b.get('I'))]}
    def lines(self, c, m): b = self.ask(6, 1, 'QQ', c, m); b.get('QQ'); return [b.get('QI') for _ in range(b.get('I'))]
    def line(self, at):
        c, m, i = at
        if (c, m) not in self.names: self.names[c, m] = (next(x[1] for x in self.methods(c) if x[0] == m), sorted(self.lines(c, m)))
        n, l = self.names[c, m]; return n, max((x for x in l if x[0] <= i), default=(0, 0))[1]
    def variables(self, c, m):
        b = self.ask(6, 5, 'QQ', c, m); b.get('I'); return [(b.get('Q'), b.text(), b.text(), b.text(), b.get('I'), b.get('I')) for _ in range(b.get('I'))]
    def threads(self): b = self.ask(1, 4); return [b.get('Q') for _ in range(b.get('I'))]
    def thread(self, name): return next((t for t in self.threads() if self.ask(11, 1, 'Q', t).text() == name), None)
    def string(self, o): return self.ask(10, 1, 'Q', o[1]).text() if o[1] else None
    def new(self, s): return self.ask(1, 11, 'raw', text(s)).get('Q')
    # ---- threads that stand ----
    def frames(self, t): b = self.ask(11, 6, 'QiI', t, 0, 0xffffffff); return [(b.get('Q'), b.place()) for _ in range(b.get('I'))]
    def locals(self, t, k=0):
        """What the variables of a frame have in them"""
        f, (c, m, i) = self.frames(t)[k]; v = [x for x in self.variables(c, m) if x[0] <= i < x[0] + x[4]]
        b = self.ask(16, 1, 'raw', struct.pack('>QQI', t, f, len(v)) + b''.join(struct.pack('>Ic', x[5], x[2][:1].encode()) for x in v))
        b.get('I'); return {x[1]: b.value() for x in v}
    def let(self, t, name, ty, val, k=0):
        f, (c, m, i) = self.frames(t)[k]; x = next(x for x in self.variables(c, m) if x[1] == name and x[0] <= i < x[0] + x[4])
        self.ask(16, 2, 'raw', struct.pack('>QQII', t, f, 1, x[5]) + value(ty, val))
    def call(self, t, c, m, args=(), of=None, how=0, new=False):
        a = struct.pack('>I', len(args)) + b''.join(value(*x) for x in args) + struct.pack('>I', how)
        n = self.send(9, 6, 'raw', struct.pack('>QQQQ', of, t, c, m) + a) if of else self.send(3, 4 if new else 3, 'raw', struct.pack('>QQQ', c, t, m) + a)
        b = self.answer(n); return b.value(), b.value()
    def on(self, kind, *mods, halts=2):
        d = b''.join(struct.pack('>B' + f, k, *v) if f != 'raw' else struct.pack('>B', k) + v[0] for k, f, *v in mods)
        return self.ask(15, 1, 'raw', struct.pack('>BBI', kind, halts, len(mods)) + d).get('I')
    def off(self, kind, r): self.ask(15, 2, 'BI', kind, r)
    def stop(self, c, m, n, *mods, halts=2): return self.on(BREAK, (7, 'BQQQ', 1, c, m, next(i for i, l in self.lines(c, m) if l == n)), *mods, halts=halts)
    def go(self): self.ask(1, 9)
    def step(self, t, deep, size=1, *mods):
        r = self.on(STEP, (10, 'QII', t, size, deep), *mods); self.go(); e = self.wait(STEP); self.off(STEP, r); return e and self.line(e['at'])
    def end(self):
        try: self.ask(1, 6)
        except EOFError: pass
        self.s.close()

def attach(d, wait=None):
    """A wire to the app in front, through adb"""
    d.a('forward', 'tcp:0', 'jdwp:4321'); p = int(re.search(r'tcp:(\d+) jdwp:4321', d.a('forward', '--list')[1])[1]); d.a('forward', '--remove', f'tcp:{p}')
    d.a('forward', f'tcp:{p}', 'jdwp:4321')
    try: return Wire(p)
    except (EOFError, ConnectionError): return None
def said(d, rx, t=8):
    """What the app says from now on"""
    d.out('logcat -c'); return d.until(lambda: re.search(rx, d.out('logcat -d -v raw -s Debug'), re.M), t)
def opened(d):
    if d.out(f'pidof {APP}') == '4321': d.out(f'am force-stop {APP}'); d.front(HOME)
    d.out(f'am start -n {APP}/.Main'); d.ok('the app opens', d.front(APP)); d.ok('it works', said(d, r'^round \d\d+'))

def lists(d):
    """Who may be debugged, as adb says it"""
    def jdwp():
        try: return d.raw('jdwp', t=2).stdout.decode()
        except subprocess.TimeoutExpired as e: return (e.stdout or b'').decode()
    d.eq('nobody on the home screen', jdwp().strip(), '')
    t = socket.create_connection(('127.0.0.1', int(d.env['ANDROID_ADB_SERVER_PORT'])), 20)
    for m in (b'host:transport:' + d.name.encode(), b'track-jdwp'): t.sendall(b'%04x' % len(m) + m); t.recv(4)
    def tracked(t_=8):
        t.settimeout(t_)
        try: n = t.recv(4); return t.recv(int(n, 16)).decode().strip() if n != b'0000' else ''
        except socket.timeout: return None
    d.eq('track-jdwp: nobody', tracked(), ''); opened(d); d.eq('track-jdwp: the app', tracked(), '4321'); d.eq('adb jdwp', jdwp().strip(), '4321')
    d.out(f'am force-stop {APP}'); d.front(HOME); d.eq('track-jdwp: it is gone', tracked(), '')
    d.out(f'am start -n {REL}/{APP}.Main'); d.ok('the released one opens', d.front(REL)); d.eq('a released app is on no list', (jdwp().strip(), tracked(2)), ('', None))
    d.ok('nobody gets at a released app', attach(d) is None); d.says('nor does it wait for a debugger', 255, f'Process not debuggable: {REL}', 'shell', f'am start -D -n {REL}/{APP}.Main'); d.ok('and it goes on', d.out(f'pidof {REL}') == '4321')
    d.out(f'am set-debug-app -w {REL}; am start -S -n {REL}/{APP}.Main'); d.ok('whoever is told to wait for one does not, if it is released', d.front(REL)); d.out('am clear-debug-app'); t.close()

def looks(d):
    """Breakpoints, frames, variables, steps"""
    opened(d); w = attach(d)
    if not d.ok('a wire to the app', w): return
    b = w.ask(1, 1); d.eq('it says what it is', (b.text(), b.get('II'), b.text(), b.text()), ('Tinydroid', (1, 8), '2.1.0', 'Dalvik')); d.ok('and that it has begun', w.wait(START))
    M = w.cls(P + 'Main;'); W, IN, ONE = (w.method(M, n) for n in ('work', 'inner', 'one')); t = w.thread('worker'); first = line('first')
    d.ok('Debug.isDebuggerConnected', said(d, r'^round \d+ extra 100 true'))
    # (it has gone round so often by now that all of this is translated)
    r = w.stop(M, W, line('call')); e = w.wait(BREAK); d.ok('a breakpoint in a method that was translated', e and e['id'] == r and e['thread'] == t and w.line(e['at']) == ('work', line('call')), e)
    f = [w.line(p) for _, p in w.frames(t)]; d.eq('frames', [x[0] for x in f][:3], ['work', 'turns', 'run'] if f[2][0] == 'run' else ['work', 'turns', f[2][0]]); d.eq('the line of the caller', f[1][1], next(i + 1 for i, l in enumerate(SRC) if 'work(i);' in l))
    v = w.locals(t); n = v['n']; mix = lambda a, b: (lambda x: x ^ x >> 3)(a * 31 + b)
    d.eq('variables', (v['sum'], v['big'], v['half'], w.string(v['text']), v['all'][0], v['this'][0]), (sum(mix(i, n) for i in range(300)), n * 10**10, n / 2, f'n{n}', 'L', 'L'))
    u = w.locals(t, 1); d.eq('those of the caller', (u['i'], u['this']), (n, v['this'])); d.eq('a variable that is not there yet', 'part' in v or 'row' in v, False)
    d.eq('over a call', w.step(t, OVER), ('work', line('row'))); d.eq('its result', w.locals(t)['part'], n * 5 + 2); d.eq('over', w.step(t, OVER), ('work', line('last')))
    a = w.locals(t)['row']; b = w.ask(13, 2, 'QII', a[1], 0, w.ask(13, 1, 'Q', a[1]).get('I')); d.eq('an array', (a[0], b.get('BI'), [b.get('i') for _ in range(3)]), ('[', (ord('I'), 3), [n, n * 5 + 2, 3]))
    w.ask(13, 3, 'QIIi', a[1], 2, 1, 1000); w.let(t, 'part', 'I', 7); d.eq('a changed variable', w.locals(t)['part'], 7); w.step(t, OVER)
    F = w.fields(M); g = lambda *f: (lambda b: [b.value() for _ in range(b.get('I'))])(w.ask(2, 6, 'QI' + 'Q' * len(f), M, len(f), *(F[x][0] for x in f)))
    d.eq('what it has done with them', g('last', 'extra'), [1107, 100]); w.ask(3, 2, 'QIQi', M, 1, F['extra'][0], 200)
    d.eq('out of it', w.step(t, OUT)[0], 'turns'); w.off(BREAK, r); d.eq('round again', w.stop(M, W, line('call')) > r, True); w.go(); e = w.wait(BREAK); d.eq('the next round', w.locals(t)['n'], n + 1)
    d.eq('into a call', w.step(t, INTO), ('inner', line('in'))); d.eq('its arguments', w.locals(t), {'a': n + 1, 'b': 5}); d.eq('on', w.step(t, OVER), ('inner', line('one')))
    d.eq('into a method that is hardly one', w.step(t, INTO), ('one', line('getter'))); d.eq('and out', w.step(t, OUT), ('inner', line('one'))); d.eq('on', w.step(t, OVER), ('inner', line('out')))
    d.eq('one instruction', w.step(t, INTO, 0)[0], 'inner'); d.eq('out', w.step(t, OUT), ('work', line('call')))
    o = v['this'][1]; w.ask(9, 3, 'QIQi', o, 1, F['field'][0], 9); w.ask(15, 3); r = w.stop(M, W, line('row')); w.go(); w.wait(BREAK); w.go(); w.wait(BREAK); d.eq('a changed field', w.locals(t)['part'], (n + 2) * 9 + 2)
    b = w.ask(9, 2, 'QIQQ', o, 2, F['field'][0], F['word'][0]); b.get('I'); d.eq('fields of an object', (b.value(), w.string(b.value())), (9, 'nol'))
    w.ask(15, 3); r = w.stop(M, ONE, line('getter')); w.go(); d.ok('a breakpoint in a method that lies inside of others', w.wait(BREAK)); d.eq('called by', [w.line(p)[0] for _, p in w.frames(t)][:3], ['one', 'inner', 'work'])
    w.off(BREAK, r); r = w.stop(M, W, line('end'), (1, 'I', 5)); k = w.locals(t, 2)['n']; w.go(); e = w.wait(BREAK); d.eq('the fifth time', w.locals(t)['n'], k + 4); w.go(); d.ok('and only then', w.quiet(BREAK))
    # one who waits, and one who is halted by himself
    x = w.thread('waiter'); w.ask(1, 8); d.eq('all halted', [w.ask(11, 4, 'Q', q).get('II') for q in (t, x)], [w.ask(11, 4, 'Q', t).get('II'), (4, 1)]); d.ok('they say nothing', w.quiet(BREAK) and not said(d, 'round', 1.5))
    L = g('LOCK')[0]; b = w.ask(9, 5, 'Q', L[1]); d.eq('who waits for an object', (b.get('QII'), b.get('Q')), ((0, 0, 1), x)); b = w.ask(11, 9, 'Q', x); d.eq('what it waits for', b.value(), L)
    d.eq('where', [w.line(p)[0] for _, p in w.frames(x)][0], 'wait'); d.says('the shell knows that nobody answers', 1, f'{APP} is halted by a debugger', 'shell', 'pm list packages')
    w.ask(1, 9); w.ask(11, 2, 'Q', t); d.ok('one halted, the others go on', not said(d, 'round', 1.5) and d.out('pm path ' + APP).startswith('package:')); w.ask(11, 3, 'Q', t); d.ok('and it goes on, too', said(d, 'round'))
    w.stop(M, W, line('last')); w.wait(BREAK); w.end(); d.ok('the debugger goes, and the app goes on', said(d, r'^round \d+ extra 200 false'))
    # another one comes, and goes without a word
    w = attach(d); w.stop(M, W, line('last')); d.ok('another debugger', w.wait(BREAK)); d.ok('there is one at a time', attach(d) is None); w.s.close(); d.ok('one that goes without a word', said(d, r'^round \d+ extra 200 false'))

def events(d):
    """Exceptions, classes, methods, fields, threads; and what the debugger calls itself"""
    opened(d); w = attach(d); w.ask(1, 1); M = w.cls(P + 'Main;'); t = w.thread('worker'); F = w.fields(M); W = w.method(M, 'work')
    d.until(lambda: w.classes('Ljava/lang/IllegalStateException;')); ISE = w.cls('Ljava/lang/IllegalStateException;')
    r = w.on(THROWN, (8, 'Q??', ISE, False, True)); d.ok('an exception that somebody catches is not one that nobody does', w.quiet(THROWN, t=1.5)); w.off(THROWN, r)
    r = w.on(THROWN, (8, 'Q??', ISE, True, False)); e = w.wait(THROWN); d.eq('an exception', e and (w.line(e['at']), w.line(e['to'])[0], e['thread']), (('odd', line('throws')), 'turns', t))
    d.eq('its variables', w.locals(t)['i'] % 100, 99); m = w.fields(w.cls('Ljava/lang/Throwable;'))['detailMessage'][0]; b = w.ask(9, 2, 'QIQ', e['what'][1], 1, m); b.get('I'); d.like('what it says', r'^odd \d*99$', w.string(b.value())); w.off(THROWN, r)
    d.eq('over it, to who catches it', w.step(t, OVER), ('turns', line('caught')))
    # calls
    o = w.locals(t)['this'][1]; s = w.new('Ä €'); d.eq('a method with arguments', (lambda v: (w.string(v[0]), v[1]))(w.call(t, M, w.method(M, 'say'), [('L', s), ('I', -3), ('J', 1 << 40)], of=o)), (f'Ä €/-3/{1 << 40}/nol', ('L', 0)))
    d.eq('a static one, that calls much', w.call(t, M, w.method(M, 'slow'))[0], sum((lambda x: x ^ x >> 3)(i * 31 + 1) for i in range(1000)))
    v, x = w.call(t, M, w.method(M, 'fails'), [('I', 4)], how=1); d.eq('one that throws', (v, w.ask(9, 1, 'Q', x[1]).get('BQ')), (0, (1, w.cls('Ljava/lang/IllegalArgumentException;'))))
    S = w.cls('Ljava/lang/String;'); O = w.cls('Ljava/lang/Object;')
    q = w.call(t, S, w.method(S, '<init>', '(Ljava/lang/String;)V'), [('L', s)], new=True)[0]; d.eq('a new string', w.string(q), 'Ä €')
    q = w.call(t, w.cls('Ljava/util/ArrayList;'), w.method(w.cls('Ljava/util/ArrayList;'), '<init>', '()V'), new=True)[0]; d.eq('a new object, and a method of its class', w.string(w.call(t, O, w.method(O, 'toString'), of=q[1])[0]), '[]')
    d.eq('it is where it was', w.line(w.frames(t)[0][1]), ('turns', line('caught')))
    for bad, no in ((lambda: w.call(t, M, w.method(M, 'fails'), [('L', s)]), 34), (lambda: w.ask(2, 1, 'Q', 1 << 30), 21), (lambda: w.ask(6, 1, 'QQ', M, 1 << 40), 23), (lambda: w.ask(9, 1, 'Q', 1 << 50), 20), (lambda: w.ask(16, 3, 'QQ', t, 12345), 30), (lambda: w.ask(1, 99), 99), (lambda: w.ask(9, 2, 'QIQ', o, 1, 77), 25)):
        try: bad(); d.ok(f'error {no}', False)
        except No as x: d.eq(f'error {no}', x.args[0], no)
    # a class that is not there yet
    d.eq('it is not there', w.classes(P + 'Main$Late;'), []); r = w.on(LOADED, (5, 'raw', text('id.tinydroid.debug.Main$La*'))); w.ask(3, 2, 'QIQ?', M, 1, F['late'][0], True); w.go(); e = w.wait(LOADED)
    d.ok('a class is loaded', e and e['name'] == P + 'Main$Late;' and 'turns' in [w.line(p)[0] for _, p in w.frames(e['thread'])], e); L = e['class']; k = w.stop(L, w.method(L, 'hello'), line('late')); w.go(); d.ok('a breakpoint in it before it runs', w.wait(BREAK)); w.off(BREAK, k); w.off(LOADED, r)
    # methods and fields
    r = w.on(RETURNS, (4, 'Q', M), (3, 'Q', t), (1, 'I', 1)); w.go(); e = w.wait(RETURNS); n = w.locals(t); f = w.line(e['at'])[0]; d.ok('what a method returns', e['value'] == {'one': lambda: 1, 'inner': lambda: n['a'] * n['b'] + 2, 'mix': lambda: (lambda x: x ^ x >> 3)(n['a'] * 31 + n['b']), 'work': lambda: n['sum'] + n['big'] % 7 + int(n['half']) + 1}[f](), (f, e['value'], n))
    r = w.on(ENTRY, (4, 'Q', M), (3, 'Q', t)); w.go(); l = []
    for _ in range(3): e = w.wait(ENTRY); l.append(w.line(e['at'])[0]); w.go()
    w.off(ENTRY, r); w.ask(1, 9); d.ok('methods that begin', set(l) <= {'work', 'mix', 'inner', 'one', 'odd'}, l)
    r = w.on(WRITTEN, (9, 'QQ', M, F['last'][0])); e = w.wait(WRITTEN); d.ok('a field is written', e and (w.line(e['at']) == ('work', line('last')) and type(e['value']) is int), e); w.off(WRITTEN, r)
    r = w.on(READ, (9, 'QQ', M, F['word'][0]), halts=0); d.ok('nobody reads this one', w.quiet(READ, t=1)); w.off(READ, r); w.go()
    # threads
    for k in (BORN, DIED): w.on(k, halts=0)
    d.out('am broadcast -a nobody.hears'); w.ask(11, 11, 'Q', w.thread('waiter')); d.ok('a thread is interrupted', d.until(lambda: 'interrupted' in d.out('logcat -d -v raw -s Debug')))
    # two that halt at the same place are told at once
    a, b = w.stop(M, W, line('last')), w.stop(M, W, line('last'), halts=1); e = w.wait(BREAK); d.eq('two at once', (e['with'], e['halts']), (2, 2)); w.events.clear(); w.ask(1, 15); w.go(); d.ok('nothing is told', w.quiet(BREAK)); w.ask(1, 16); d.ok('until it may be', w.wait(BREAK)); w.ask(15, 3); w.go()
    # an object that nobody has is not kept for the debugger, unless it wants that
    k = [w.new('one'), w.new('two')]; w.ask(9, 7, 'Q', k[1]); w.ask(1, 8); w.go()
    d.until(lambda: (d.out('am send-trim-memory x RUNNING_LOW'), w.ask(9, 9, 'Q', k[0]).get('?'))[1], 6); d.eq('objects', [w.ask(9, 9, 'Q', x).get('?') for x in k][1], False); w.end()
    d.ok('the app goes on', said(d, 'round'))

def waits(d):
    """An app that waits for its debugger"""
    d.out('logcat -c'); d.says('am start -D', 0, '^Starting: ', 'shell', f'am start -D -n {APP}/.Main'); d.ok('it waits', d.until(lambda: re.search('waiting for the debugger', d.out('logcat -d')) and d.out(f'pidof {APP}') == '4321')); time.sleep(1)
    d.ok('and does not begin', 'the app begins' not in d.out('logcat -d')); d.says('others hear that', 1, f'{APP} waits for a debugger', 'shell', 'settings list system')
    w = attach(d); w.ask(199, 1, 'raw', b'HELO\0\0\0\x04\0\0\0\x01'); d.eq('Android Studio hears it, too', [c[0] for c in w.chunks], []) if not w.chunks else None; w.ask(199, 1, 'raw', b'FEAT\0\0\0\0'); d.eq('it is told that the app waits', [c for c in w.chunks if c[0] == 'WAIT'], [('WAIT', b'\0')])
    d.ok('that alone is no debugger', 'the app begins' not in d.out('logcat -d')); w.ask(1, 1)
    r = w.on(LOADED, (5, 'raw', text(APP + '.App'))); e = w.wait(LOADED); d.ok('the first class of the app', e, w.events); A = e['class']; w.off(LOADED, r); w.on(BREAK, (7, 'BQQQ', 1, A, w.method(A, 'onCreate'), 0)); w.go(); e = w.wait(BREAK)
    d.eq('a breakpoint in Application.onCreate', e and w.line(e['at'])[0], 'onCreate'); d.eq('who calls it', w.line(w.frames(e['thread'])[1][1])[0], 'callApplicationOnCreate'); w.end(); d.ok('it goes on', d.front(APP) and 'the app begins, debugger' in d.out('logcat -d'))
    d.out(f'am set-debug-app -w {APP}; am start -S -n {APP}/.Main'); time.sleep(2); d.ok('am set-debug-app -w', 'waits for a debugger' in d.out('settings list system')); d.says('it can be ended', 0, '^$', 'shell', f'am force-stop {APP}'); d.ok('back home', d.front(HOME)); d.out(f'am start -n {APP}/.Main'); d.ok('it waits once', d.front(APP))

def jdb(d):
    """The debugger of the JDK"""
    opened(d); p = int(d.env['ANDROID_ADB_SERVER_PORT']) + 1; d.a('forward', f'tcp:{p}', 'jdwp:4321')
    j = subprocess.Popen(['jdb', '-attach', f'localhost:{p}', '-sourcepath', f'{HERE}/tests/debug/src'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env={k: v for k, v in os.environ.items() if k not in ('JAVA_TOOL_OPTIONS', '_JAVA_OPTIONS')}); os.set_blocking(j.stdout.fileno(), False)
    left = ['']
    def do(c, rx, t=20):
        """What it answers to a line, and what comes by itself: everything after what the last one waited for"""
        got = left; got[0] = '' if c else got[0]
        if c: j.stdin.write((c + '\n').encode()); j.stdin.flush()
        def look(): got[0] += (j.stdout.read() or b'').decode(); return re.search(rx, got[0], re.M)
        r = d.until(look, t); d.ok(f'jdb: {c or rx}', r, got[0]); got[0] = got[0][r.end():] if r else got[0]; return r
    do('', 'Initializing jdb'); L = f'{APP}.Main'; do(f'stop at {L}:{line("last")}', f'Set breakpoint {re.escape(L)}:{line("last")}')
    m = do('', r'Breakpoint hit: "thread=worker", id\.tinydroid\.debug\.Main\.work\(\), line=(\d+)'); do('where', r'\[1\] id\.tinydroid\.debug\.Main\.work \(Main\.java:\d+\)\s+\[2\] id\.tinydroid\.debug\.Main\.turns')
    do('locals', r'Method arguments:\s+n = \d+\s+Local variables:\s+sum = -?\d+'); do('print id.tinydroid.debug.Main.extra + id.tinydroid.debug.Main.inner(6, 7)', r'= 144$'); do('print this', 'id.tinydroid.debug.Main@'); do('dump row', r'(?s)row = \{\s+\d+, \d+, 3'); do('set part = 11', r'part = 11'); do('next', r'Step completed: .*work\(\), line=' + str(line('end'))); do('print id.tinydroid.debug.Main.last', r'= 114$')
    do('list', '=> +return sum'); do('threads', 'worker +(running )?at breakpoint|worker .*breakpoint|worker'); do(f'clear {L}:{line("last")}', 'Removed'); do(f'catch java.lang.IllegalStateException', 'Set|Deferring'); do('cont', r'Exception occurred: java\.lang\.IllegalStateException.*\.odd\(\)', 30); do('step up', r'Step completed'); do('ignore java.lang.IllegalStateException', 'Removed'); do('watch id.tinydroid.debug.Main.last', 'Set watch'); do('cont', r'Field \(id\.tinydroid\.debug\.Main\.last\) is .*will be'); do('unwatch id.tinydroid.debug.Main.last', 'Removed')
    j.stdin.write(b'quit\n'); j.stdin.flush(); d.ok('jdb ends', d.until(lambda: j.poll() is not None)); d.ok('and the app goes on', said(d, 'round')); j.kill()

PARTS = (lists, looks, events, waits, jdb)
def build():
    out = {}
    for n, env in ((APP, {'DEBUG': '1'}), (REL, {'RELEASE': '1'})):
        import shutil, tempfile
        t = tempfile.mkdtemp(); shutil.copytree(f'{HERE}/tests/debug', f'{t}/a'); m = f'{t}/a/AndroidManifest.xml'; s = open(m).read().replace(f'package="{APP}"', f'package="{n}"'); open(m, 'w').write(s)
        out[n] = f'{t}/{n}.apk'; r = subprocess.run(['bash', f'{HERE}/tests/apk.sh', f'{t}/a', out[n]], env=os.environ | env, capture_output=True, text=True)
        if r.returncode: sys.exit(f'{n}: not built\n{r.stdout}{r.stderr}')
    return out
if __name__ == '__main__':
    apks = build(); d = Device(os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), int(os.environ.get('PORT', 6400)), os.environ.get('ADB') or os.path.expanduser('~/tinydroid-alat/platform-tools/adb'))
    try:
        for a in apks.values(): d.says('install', 0, '^Success$', 'install', '-r', a)
        for f in PARTS:
            if sys.argv[3:] and f.__name__ not in sys.argv[3:]: continue
            t = time.time()
            try: f(d)
            except (No, EOFError, OSError, TypeError, KeyError, StopIteration, IndexError, AttributeError) as e: import traceback; d.ok(f'{f.__name__} to the end', False, ''.join(traceback.format_exception(e)[-4:]))
            print(f'{f.__name__}: {time.time() - t:.0f} s', flush=True)
    finally: d.end()
    print(f'debug: {d.n - d.bad} ok, {d.bad} failed'); sys.exit(d.bad > 0)
