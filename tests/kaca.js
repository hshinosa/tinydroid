// kaca.js <tinydroid> <image> <an apk> <folder>: pictures that go straight into the window of a Mac (host/src/unix/glass.rs), without a Mac: files stand in for the memory that both can see, this
// plays the window that shows them, and Chromium shows the page. What comes one way has to be what comes the other way.
const { chromium } = require('playwright'), fs = require('fs'), net = require('net'), { spawn } = require('child_process');
const [bin, image, apk, out] = process.argv.slice(2), data = out + '/kaca', folder = out + '/mem', W = 600, H = 1066;
let good = 0, bad = 0;
const ok = (name, is, more) => { if (is) good++; else { bad++; console.log(`FAILED: ${name}${more === undefined ? '' : ': ' + more}`); } };
const pause = ms => new Promise(r => setTimeout(r, ms)), wait = async (f, ms = 8000) => { for (const end = Date.now() + ms; Date.now() < end;) { const v = await f(); if (v) return v; await pause(20); } return null; };
(async () => {
  fs.mkdirSync(folder); fs.mkdirSync(data + '/data/app', { recursive: true }); fs.mkdirSync(data + '/data/system', { recursive: true });
  const b = await chromium.launch(), errors = [];
  const start = async () => {
    const door = net.createServer(); await new Promise(r => door.listen(0, '127.0.0.1', r)); const port = door.address().port, f = fs.openSync(out + '/kaca.log', 'a');
    const dev = spawn(bin, ['--sys', image, '--data', data, '--size', `${W}x${H}`, '--dpi', '266', '--locale', 'en-US', '--serve', String(port), '--under', `3,${process.pid}`], { stdio: ['ignore', f, f, door._handle.fd, 'pipe'], env: { ...process.env, TINYDROID_GLASS: '4:' + folder, TINYDROID_JANK: '1' } });
    const over = new Promise(r => dev.on('exit', r)), t = { came: [], on: false, last: null, ack: true, owed: 0, cannot: false }, line = dev.stdio[4]; door.close(); line.on('error', () => { });
    let rest = Buffer.alloc(0);
    t.pay = () => { if (t.owed) line.write('k'.repeat(t.owed)); t.owed = 0; };
    line.on('data', d => { rest = Buffer.concat([rest, d]); for (; rest.length >= 16; rest = rest.subarray(16)) {
      const [how, id, w, h] = [0, 4, 8, 12].map(i => rest.readUInt32LE(i)); t.came.push({ how, id, w, h });
      if (how && t.cannot) { line.write('n'); t.on = false; continue; }
      t.on = how > 0; /* (before the answer: nobody writes there until then) */ if (how) t.last = { id, w, h, f: fs.readFileSync(`${folder}/${id}`) };
      if (t.ack || !how) line.write('k'); else t.owed++;
    } });
    const p = await b.newPage({ viewport: { width: 300, height: 533 } }); p.on('pageerror', e => errors.push(e.message));
    await p.addInitScript('window.webkit = { messageHandlers: { tiny: { postMessage() { } } } };' + fs.readFileSync('host/src/unix/mac/window.js', 'utf8').replace(/\[\[(.*?)\]\]/g, '$1'));
    // how many pictures the page gets
    await p.addInitScript('window.pages = 0; { const S = WebSocket; WebSocket = class extends S { send(m) { if (m === "ok") pages++; super.send(m); } }; }');
    await p.goto(`http://127.0.0.1:${port}/`); t.p = p; t.js = c => p.evaluate(c); t.pics = () => t.came.filter(m => m.how).length; await wait(() => t.js('pages > 0'));
    // (what is on the page, and in the memory, as red, green, blue)
    t.page = async () => Buffer.from(await t.js('(() => { const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let s = ""; for (let i = 0; i < d.length; i += 4) s += String.fromCharCode(d[i], d[i + 1], d[i + 2]); return btoa(s); })()'), 'base64');
    t.mem = () => { const { w, h, f } = t.last, n = f.length / h, o = Buffer.alloc(w * h * 3); for (let y = 0, i = 0; y < h; y++) for (let x = 0; x < w; x++) { const q = y * n + x * 4; o[i++] = f[q + 2]; o[i++] = f[q + 1]; o[i++] = f[q]; } return o; };
    t.settings = async () => { await t.js('say("t 0 230 580")'); await pause(60); await t.js('say("t 1 230 580")'); await pause(1200); };
    t.scroll = (d, n) => t.js(`(async () => { for (let i = 0; i < ${n}; i++) { await new Promise(requestAnimationFrame); say('w 300 400 0 ${d} 0'); } })()`);
    t.off = () => wait(() => !t.on && t.came.length > 0 && t.came[t.came.length - 1].how === 0, 6000);
    t.end = async () => { await p.close(); dev.kill('SIGTERM'); await Promise.race([over, pause(6000)]); dev.kill('SIGKILL'); };
    return t;
  };
  // below the clock and the memory: how many bytes are different
  const differ = (a, b, to = H, w = W, from = 60) => { if (a.length !== b.length) return `${a.length} and ${b.length} bytes`; let n = 0; for (let i = w * from * 3; i < Math.min(a.length, w * to * 3); i++) if (a[i] !== b[i]) n++; return n; };
  let t = await start();
  await t.settings(); await t.off(); await pause(300);
  // a movement goes into the window, and the page has nothing to do
  await t.p.screenshot({ path: out + '/mulai.png' });
  let pages = await t.js('pages'), n = t.pics(), at = t.came.length; await t.scroll(-14, 90); const first = t.came[at];
  ok('they come', t.pics() - n > 40, t.pics() - n); ok('the first line on top, and new memory first', first && first.how === 7 && first.w === W && first.h === H, JSON.stringify(first)); ok('the page gets none', await t.js('pages') - pages < 4, await t.js('pages') - pages);
  ok('few pieces of memory in turn', new Set(t.came.slice(at).map(m => m.id)).size <= 4 && t.came.slice(at).filter(m => m.how & 2).length <= 4, JSON.stringify(t.came.slice(at).filter(m => m.how & 2)));
  // nothing moves: the page has the same picture, and the memory is given back
  ok('it is over', await t.off()); await pause(300); const seen = t.mem(); ok('the page has what was there', differ(seen, await t.page()) === 0, differ(seen, await t.page())); ok('the memory is gone', await wait(() => !fs.readdirSync(folder).length), fs.readdirSync(folder).join());
  // the same, painted anew from nothing
  await t.js('say("turn")'); await wait(() => t.js('c.width === 1066')); await t.off(); await t.js('say("turn")'); await wait(() => t.js('c.width === 600')); await t.off(); await pause(500);
  // (turning may move the list: go to its end both times. How much has been written to the disk stands in the last lines)
  await t.scroll(-120, 60); await t.off(); const end = t.mem(); await t.p.screenshot({ path: out + '/kaca.png' });
  await t.js('say("turn")'); await wait(() => t.js('c.width === 1066')); await pause(300); await t.js('say("turn")'); await wait(() => t.js('c.width === 600')); await t.scroll(-120, 60); await t.off(); await pause(300); await t.p.screenshot({ path: out + '/akhir.png' });
  ok('a list at its end is the same, however it got there', differ(end, await t.page(), 960) === 0, differ(end, await t.page(), 960));
  // turned while something moves: the page says how big the window is, so it is asked first
  n = t.came.length; const run = t.scroll(14, 60); await pause(300); await t.js('say("turn")'); await run; await wait(() => t.js('c.width === 1066')); await t.scroll(-14, 30); ok('in the other shape', t.last.w === H && t.last.h === W && t.on, `${t.last.w} ${t.last.h} ${t.on}`); await t.off(); await t.js('say("turn")'); await wait(() => t.js('c.width === 600')); await t.off(); await pause(500);
  // nobody sees the window: nothing is drawn for it, until somebody does
  await t.scroll(120, 40); await t.off(); t.ack = false; n = t.pics(); await t.scroll(-14, 60); ok('nothing for a window that nobody sees', t.pics() - n === 2, t.pics() - n); pages = await t.js('pages'); await pause(2500); ok('and nothing for its page', await t.js('pages') === pages); t.ack = true; t.pay(); ok('it goes on', await wait(() => t.pics() - n > 2)); ok('and ends', await t.off());
  // the device starts itself again, for another app
  fs.copyFileSync(apk, data + '/data/app/lain.apk'); await t.js('say("open lain.apk")'); ok('another app', await wait(() => fs.existsSync(data + '/data/user/0/id.tinydroid.hello'), 15000)); await pause(1500); await t.js('say("k 0 3 0"); say("k 1 3 0")'); fs.unlinkSync(data + '/data/app/lain.apk'); await pause(2500); await t.p.screenshot({ path: out + '/home.png' }); await t.settings(); await t.off(); n = t.pics(); await t.scroll(-14, 40); ok('they come after that, too', t.pics() - n > 15, t.pics() - n); await t.off();
  // the window cannot show them: everything is on the page
  t.cannot = true; await t.scroll(-14, 20); await pause(700); pages = await t.js('pages'); n = t.pics(); await t.scroll(-14, 40); ok('through the page instead', await t.js('pages') - pages > 10 && t.pics() === n, `${await t.js('pages') - pages}, ${t.pics() - n}`);
  await pause(800); const page = await t.page(); await t.js('say("turn")'); await wait(() => t.js('c.width === 1066')); await t.js('say("turn")'); await wait(() => t.js('c.width === 600')); await pause(800); ok('and nothing is missing there', page.some((v, i) => i > W * 180 && v !== page[W * 180]));
  await t.end();
  // turned off in Settings
  fs.writeFileSync(data + '/data/system/prefs', 'straight=0\n'); t = await start(); await t.settings(); await t.scroll(-14, 40); ok('turned off', t.pics() === 0, t.pics()); await t.end();
  const log = fs.readFileSync(out + '/kaca.log', 'utf8'); ok('the log says so', /moved for .* pictures straight into the window/.test(log)); ok('nothing broke', !/panick|crash/.test(log), log.match(/.*(panick|crash).*/));
  ok('errors in the page', !errors.length, errors.join('; ')); await b.close(); console.log(`${good} ok, ${bad} failed`); process.exit(+(bad > 0));
})().catch(e => { console.log('FAILED: ' + e.stack + `\n${good} ok, ${bad + 1} failed`); process.exit(1); });
