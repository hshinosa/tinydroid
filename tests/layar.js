// layar.js <tinydroid> <image> <adb> <folder>: another screen from Settings, as in the window of a Mac (host/src/unix/mac/window.rs), without a Mac. Chromium shows the page with window.js in it, adb
// finds the lines of Settings and taps them, and this plays the program of the window: when it hears "screen" it ends the device and starts it with what stands in the settings.
const { chromium } = require('playwright'), fs = require('fs'), net = require('net'), { spawn, execFileSync } = require('child_process');
const [bin, image, client, out] = process.argv.slice(2), data = out + '/d', port = 5700 + process.pid % 90, set = () => { try { return fs.readFileSync(data + '/data/system/prefs', 'utf8'); } catch (e) { return ''; } };
let good = 0, bad = 0;
const ok = (name, is, more) => { if (is) good++; else { bad++; console.log(`FAILED: ${name}${more === undefined ? '' : ': ' + more}`); } };
const wait = async (f, ms = 15000) => { for (const end = Date.now() + ms; Date.now() < end;) { const v = await f(); if (v) return v; await new Promise(r => setTimeout(r, 50)); } return null; };
const env = { ...process.env, ANDROID_ADB_SERVER_PORT: String(port + 100), ADB_VENDOR_KEYS: out }, adb = (...a) => { try { return execFileSync(client, a, { env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 15000 }); } catch (e) { return ''; } }, sh = c => adb('-s', 'localhost:' + port, 'shell', c);
(async () => {
  const start = async (w, h, d) => {
    const door = net.createServer(); await new Promise(r => door.listen(0, '127.0.0.1', r)); const at = door.address().port, f = fs.openSync(out + '/log', 'a');
    const dev = spawn(bin, ['--sys', image, '--data', data, '--size', `${w}x${h}`, '--dpi', String(d), '--adb', String(port), '--locale', 'en-US', '--serve', String(at), '--under', `3,${process.pid}`, '--log', '4'], { stdio: ['ignore', f, f, door._handle.fd] });
    const over = new Promise(r => dev.on('exit', r)); door.close();
    return { at, end: () => { dev.kill('SIGTERM'); return Promise.race([over, new Promise(r => setTimeout(r, 6000, 'it runs'))]); } };
  };
  const b = await chromium.launch({ headless: false, args: ['--headless=new'] }), p = await b.newPage({ viewport: { width: 450, height: 900 } }), told = [];
  await p.exposeFunction('told', m => told.push(m));
  await p.addInitScript('window.webkit = { messageHandlers: { tiny: { postMessage: m => told(m) } } };' + fs.readFileSync('host/src/unix/mac/window.js', 'utf8').replace(/\[\[(.*?)\]\]/g, '$1'));
  const show = async dev => { told.length = 0; await p.goto(`http://127.0.0.1:${dev.at}/`); await wait(() => told.includes('up')); adb('connect', 'localhost:' + port); return wait(() => sh('wm size').includes('Physical')); };
  const nodes = () => [...sh('uiautomator dump /data/local/tmp/u.xml > /dev/null; cat /data/local/tmp/u.xml').matchAll(/<node [^>]*>/g)].map(m => { const g = k => (m[0].match(new RegExp(` ${k}="([^"]*)"`)) || [])[1] || '', [x, y, X, Y] = g('bounds').match(/-?\d+/g) || []; return { text: g('text'), kind: g('class'), x: (+x + +X) / 2 | 0, y: (+y + +Y) / 2 | 0 }; });
  const find = t => nodes().find(n => n.text === t || n.text.toUpperCase() === t.toUpperCase());
  const tap = async t => { const n = await wait(() => find(t), 6000); if (n) sh(`input tap ${n.x} ${n.y}`); else ok('there is ' + t, false, nodes().map(n => n.text).filter(x => x).join(' | ').slice(0, 300)); return n; };
  const settings = async () => { sh('am start -n id.tinydroid.home/.Atur'); await wait(() => find('Settings')); for (let i = 0; i < 14 && !find('Another size'); i++) { sh('input swipe 300 900 300 350 200'); await new Promise(r => setTimeout(r, 250)); } };
  let dev = await start(900, 1600, 400); await show(dev); await settings();
  ok('all of them', ['720 x 1280', '1080 x 2316', 'Another size'].every(t => find(t)), nodes().map(n => n.text).join(' | ').slice(0, 400)); await p.screenshot({ path: out + '/list.png' });
  await tap('1080 x 2316'); ok('chosen', await wait(() => /^screen=1080x2316x450$/m.test(set())), set()); await tap('Restart'); ok('the window hears of it', await wait(() => told.includes('screen')), told.join('; ').slice(0, 300));
  ok('it ends', await dev.end() === 0); dev = await start(...set().match(/^screen=(.*)$/m)[1].split('x')); await show(dev); ok('the new screen', /1080x2316/.test(sh('wm size')) && /450/.test(sh('wm density')), sh('wm size; wm density'));
  await settings(); await tap('Another size');
  const fields = () => nodes().filter(n => n.kind.endsWith('EditText')), fill = async v => { for (let i = 0; i < 3; i++) { const f = await wait(() => fields()[i], 5000); sh(`input tap ${f.x} ${f.y}; input keyevent 123 67 67 67 67 67; input text ${v[i]}`); } };
  ok('what is there now', fields().map(n => n.text).join() === '1080,2316,450', fields().map(n => n.text).join());
  await fill([320, 640, 800]); await tap('OK'); await new Promise(r => setTimeout(r, 400)); ok('nothing would fit on that', fields().length === 3 && /^screen=1080x2316x450$/m.test(set()), set());
  await fill([2000, 1000, 400]); await tap('OK'); ok('any other, the short side first', await wait(() => /^screen=1000x2000x400$/m.test(set())), set()); await tap('Later');
  await wait(() => find('Automatic'), 5000); sh('input swipe 300 900 300 500 300');
  ok('it says which', await wait(() => find('1000 x 2000, 400 dpi'), 5000)); ok('no restart', !told.includes('screen')); await p.screenshot({ path: out + '/own.png' });
  for (let i = 0; i < 6 && !(find('Automatic') && find('720 x 1280')); i++) { sh('input swipe 300 900 300 1100 200'); await new Promise(r => setTimeout(r, 250)); }
  const a = nodes(), k = a.findIndex(n => n.text === '720 x 1280'), n = a.slice(0, k).reverse().find(n => n.text === 'Automatic'); if (n) sh(`input tap ${n.x} ${n.y}`);
  ok('and back', n && await wait(() => !/^screen=/m.test(set())), set()); ok('it ends again', await dev.end() === 0); adb('kill-server');
  await b.close(); console.log(`${good} ok, ${bad} failed`); process.exit(+(bad > 0));
})().catch(e => { adb('kill-server'); console.log('FAILED: ' + e.stack + `\n${good} ok, ${bad + 1} failed`); process.exit(1); });
