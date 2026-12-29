// jendela.js <tinydroid> <image> <apk of tests/biru> <another apk> <that of tests/kabar> <folder>: what the window of a Mac does with the device (host/src/unix/mac), without a Mac. Chromium shows the page with
// window.js in it, and this plays the program of the window: it holds the door, starts the device and ends it, brings an app, and says what CoreBluetooth and CoreLocation would say.
const { chromium } = require('playwright'), fs = require('fs'), net = require('net'), { spawn } = require('child_process');
const [bin, image, apk, other, news, out] = process.argv.slice(2), sig = n => `0000${n}-0000-1000-8000-00805f9b34fb`, ID = 'A1B2C3D4-0000-4000-8000-0123456789AB', data = out + '/d';
let good = 0, bad = 0;
const ok = (name, is, more) => { if (is) good++; else { bad++; console.log(`FAILED: ${name}${more === undefined ? '' : ': ' + more}`); } };
const wait = async (f, ms = 15000) => { for (const end = Date.now() + ms; Date.now() < end;) { const v = await f(); if (v) return v; await new Promise(r => setTimeout(r, 30)); } return null; };
const log = () => fs.readFileSync(out + '/log', 'utf8'), said = (s, n = 1) => wait(() => log().split('\n').filter(l => l.includes('Biru: ' + s)).length >= n);
(async () => {
  const start = async (...a) => {
    const door = net.createServer(); await new Promise(r => door.listen(0, '127.0.0.1', r)); const port = door.address().port, f = fs.openSync(out + '/log', 'a');
    const dev = spawn(bin, [...a, '--sys', image, '--data', data, '--size', '600x1066', '--dpi', '266', '--serve', String(port), '--under', `3,${process.pid}`, '--log', '4'], { stdio: ['ignore', f, f, door._handle.fd], env: { ...process.env, TINYDROID_SAY: 'It has stopped.' } });
    const over = new Promise(r => dev.on('exit', (code, signal) => r([code, signal]))); door.close();
    return { port, end: async () => { const t = Date.now(); dev.kill('SIGTERM'); const r = await Promise.race([over, new Promise(r => setTimeout(r, 6000, 'it runs'))]); ok('it ends', r[0] === 0, `${r} after ${Date.now() - t} ms`); if (r === 'it runs') dev.kill('SIGKILL'); } };
  };
  let dev = await start(apk);
  const b = await chromium.launch({ headless: false, args: ['--headless=new', '--autoplay-policy=no-user-gesture-required', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream'] }), p = await b.newPage({ viewport: { width: 300, height: 533 } }), errors = [], told = [];
  // what the page says to the device
  const sent = []; p.on('websocket', w => w.on('framesent', f => sent.push(String(f.payload))));
  p.on('pageerror', e => errors.push(e.message));
  // (the page may be closed before it has heard an answer)
  const js = c => p.evaluate(c), later = c => js(c).catch(() => { }), wrote = [];
  let scans = 0, beats = 0;
  // blue.rs
  const table = [`s:180D`, `c:2A37:18`, `d:2902`, `c:2A38:2`, `c:2A39:8`, `s:C0DE0009-7E57-4A11-9D2B-1F1E1D1C1B1A`, `c:2A00:2`].join(' ');
  const blue = ([n, what, ...a]) => {
    const yes = v => later(`tiny.blue(${n}, true, ${JSON.stringify(v)})`);
    if (what === 'there') return yes('yes');
    if (what === 'scan') { yes('5'); if (a[0] === 'on') { scans++; later(`tiny.near('X', '', -80, ['180F'], '4c000215'); tiny.near('${ID}', 'Heart', -51, ['180D'], '')`); } return; }
    if (a[0] !== ID) return later(`tiny.blue(${n}, false, 'it is gone', 0)`);
    if (what === 'open') return yes('182'); if (what === 'close') return yes(''); if (what === 'list') return yes(table);
    if (what === 'read') return a[1] === '3' ? yes('01') : later(`tiny.blue(${n}, false, 'Reading is not permitted.', 2)`);
    if (what === 'write') { wrote.push(a.slice(1).join(' ')); return yes(''); }
    if (what === 'tell') { yes(''); if (a[2] === '1') later(`tiny.value('${ID}', 1, '00${(70 + beats++).toString(16)}')`); }
  };
  await p.exposeFunction('told', m => { told.push(m); const w = m.split(' '); if (w[0] === 'blue') blue(w.slice(1)); });
  await p.addInitScript('window.webkit = { messageHandlers: { tiny: { postMessage: m => told(m) } } };' + fs.readFileSync('host/src/unix/mac/window.js', 'utf8').replace(/\[\[(.*?)\]\]/g, '$1'));
  const heard = t => wait(() => told.find(m => m.startsWith(t)));
  await p.goto(`http://127.0.0.1:${dev.port}/`);
  ok('the page', await heard('up')); ok('the shape', await heard('shape 600 1066')); ok('the memory', await heard('mem '));
  ok('it fills the window', await js('JSON.stringify([c.getBoundingClientRect(), $("k").offsetHeight, $("s").offsetHeight, document.documentElement.scrollHeight])') === '[{"x":0,"y":0,"width":300,"height":533,"top":0,"right":300,"bottom":533,"left":0},0,0,533]');
  // the pictures of the graphics card lie behind it: it lets them through, and hears the mouse as before
  const seen = 'JSON.stringify([getComputedStyle(c).opacity, getComputedStyle(document.body).backgroundColor, document.elementFromPoint(150, 300) === c])';
  await js('tiny.glass(true)'); ok('it is clear', await js(seen) === '["0","rgba(0, 0, 0, 0)",true]', await js(seen)); await js('tiny.glass(false)'); ok('and is not any more', await js(seen) === '["1","rgb(0, 0, 0)",true]', await js(seen));
  ok('sound without a click', await wait(() => js('!!ac && ac.sampleRate === 48000')));
  // Bluetooth, from the app to the list of our own and back
  ok('the adapter', await said('adapter 12')); await p.click('#b .go'); const row = p.locator('.near li button'); await row.first().waitFor();
  ok('only what the app looks for', await row.count() === 1 && await row.first().textContent() === 'Heart-51 dBm', await row.allTextContents()); await p.screenshot({ path: out + '/list.png' });
  await row.first().click(); ok('the device', await said(`found Heart [${sig('180d')}]`)); ok('the list goes', !await p.locator('.near').count());
  ok('every service', await said('services 0 2a37:18:1 2a38:2:0 2a39:8:0 2a00:2:0 late true'), log().match(/Biru: services.*/)); ok('reading', await said('read 0 [1]')); ok('writing', await said('write 0') && wrote[0] === '4 1 01', wrote.join('; '));
  ok('notifications', await said('notifications 0')); ok('what comes by itself', await said('beat [0, 70]'));
  await js(`tiny.gone('${ID}')`); ok('it goes out of reach', await said('state 8 0')); ok('and is found again', await said('beat [0, 71]')); ok('without another list', scans === 1, scans);
  ok('what is not permitted', await js(`navigator.bluetooth && [...bd.values()][0].h.find(o => o && o.uuid && o.uuid.startsWith('00002a00')).readValue().then(() => 'read', e => e.name + ' ' + e.message)`) === 'NotSupportedError Reading is not permitted.');
  // where the computer is
  await js('window.seen = []; window.w = navigator.geolocation.watchPosition(p => seen.push(p.coords.latitude + " " + p.coords.altitude), e => seen.push("no " + e.code), { enableHighAccuracy: true })');
  ok('it asks for the place', await heard('place fine')); await js('tiny.place(-6.2, 106.8, 35, null, null, null, null, 1)'); await js('tiny.lost(1)'); await js('navigator.geolocation.clearWatch(w)'); ok('and stops', await heard('place off')); ok('the place', await js('seen.join()') === '-6.2 null,no 1', await js('seen.join()'));
  // Location Services turned off for the whole Mac: said once, with the way there, and whoever asks later is heard again
  const off = 'tiny.refused(false); tiny.lost(2)', place = 'navigator.geolocation.getCurrentPosition(p => seen.push(p.coords.latitude), e => seen.push(e.code))', asked = () => told.filter(m => m === 'place on').length;
  await js('seen = []; ' + place); await wait(() => asked() === 1); await js(off); const card = p.locator('#b .place'); ok('it says that the place is turned off', await card.count() === 1 && /turned off on this Mac/.test(await card.textContent())); await p.screenshot({ path: out + '/place.png' });
  await card.locator('.go').click(); ok("the way to the settings", await heard("settings place") && !await card.count());
  await js(place); ok('it can be asked again', await wait(() => asked() === 2)); await js(off); ok('said once', !await card.count());
  await js(place); await wait(() => asked() === 3); await js('tiny.place(-6.2, 106.8, 35, null, null, null, null, 1)'); ok('and it works when it is turned on', await js('seen.join()') === '2,2,-6.2', await js('seen.join()'));
  await js('tiny.refused(true)'); ok('a real no is another sentence', /does not let/.test(await card.textContent())); await card.locator('button').last().click();
  // whatever stops the sound, the next one brings it back and is not lost
  await js(`window.beeps = 0; { const f = AudioBufferSourceNode.prototype.start; AudioBufferSourceNode.prototype.start = function (...a) { beeps++; return f.apply(this, a); }; } window.beep = () => ws.dispatchEvent(new MessageEvent('message', { data: new ArrayBuffer(4 + 1920) }))`);
  await js('S.ear(["on"])'); ok('the sound when the microphone begins', await heard('sound before the microphone is on') && await heard('sound after the microphone is on')); await js('ac.suspend()'); ok('it says when it stops', await heard('sound changes: suspended'));
  const before = await js('beeps'); await js('beep(); beep(); beep()'); ok('sound while the microphone hears', await wait(() => js('ac.state === "running"')) && await wait(() => js('beeps >= ' + (before + 3))), await js('ac.state + " " + beeps') + ' from ' + before);
  await js('S.ear(["off"])'); ok('and when it ends', await heard('sound after the microphone is off')); await js('ac.suspend().then(() => beep())'); ok('sound after the microphone', await wait(() => js('ac.state === "running" && beeps >= ' + (before + 4))), await js('ac.state + " " + beeps'));
  const more = await js('beeps'); await js('beep()'); ok('each one once', await js('beeps') === more + 1, await js('beeps') + ' from ' + more);
  // turned, as from the menu
  await js('say("turn")'); ok('it is turned', await heard('shape 1066 600')); await js('say("turn")'); ok('and back', await wait(() => told.filter(m => m === 'shape 600 1066').length === 2));
  // an app that the window has brought; names that lead elsewhere are none
  fs.copyFileSync(other, data + '/data/app/lain.apk'); await js('say("open ../app/lain.apk"); say("open .x"); say("toast Copied")'); await js('say("open lain.apk")');
  ok('an app that was brought', await wait(() => fs.readdirSync(data + '/data/user/0').includes('id.tinydroid.hello')), fs.readdirSync(data + '/data/user/0').join()); ok('the page stays', told.filter(m => m === 'down').length === 0);
  await p.waitForTimeout(500); await p.screenshot({ path: out + '/app.png' });
  // notifications: what the program of the window hears of them, and what it says when somebody has done something with one (note.rs)
  const notes = () => told.filter(m => m.startsWith('note ')), last = t => notes().filter(m => m.startsWith('note post ')).map(m => JSON.parse(m.slice(10))).filter(m => m.title === t), kabar = s => wait(() => log().includes(' I Kabar: ' + s));
  const more_ = s => { fs.mkdirSync(data + '/data/user/0/id.tinydroid.kabar/files', { recursive: true }); fs.writeFileSync(data + '/data/user/0/id.tinydroid.kabar/files/lagi', s); }, one = async (t, n = 1) => { await wait(() => last(t).length >= n, 5000); return last(t)[n - 1] || {}; };
  fs.copyFileSync(news, data + '/data/app/kabar.apk'); await js('say("open kabar.apk")'); ok('the app with the news', await kabar('utama baru'));
  more_('rahasia unduh lunak obrolan surat'); const a = await one('Surat'), c = await one('Obrolan'), l = await one('Lunak');
  ok('a notification', a.app === 'Kabar' && a.text === 'Isi dari Surat' && a.thread === 'id.tinydroid.kabar' && a.level === 2 && a.front && !a.heads && !a.again && /^data:image\/jpeg;base64,/.test(a.pic) && a.hide.text === 'New notification' && !a.acts.length, JSON.stringify({ ...a, pic: 0 }));
  ok('its buttons', c.heads && JSON.stringify(c.acts) === '[{"n":0,"t":"Dibaca","open":false},{"n":1,"t":"Balas","open":false,"r":"Tulis"}]' && /^data:image\/png/.test(c.pic), JSON.stringify(c.acts)); ok('a quiet one that everybody may see', l.level === 1 && !l.hide, JSON.stringify({ ...l, pic: 0 }));
  ok('nothing secret, and nothing that only says how something is getting on', notes().filter(m => m.startsWith('note post ')).length === 3, notes().map(m => m.slice(0, 60)).join('; '));
  await p.waitForTimeout(1100); more_('ubah'); const u = await one('Surat', 2); ok('an update', u.k === a.k && u.text === 'Berubah' && !u.again, JSON.stringify({ ...u, pic: 0 })); more_('diam'); const q = await one('Surat', 3); ok('a quiet update', q.again && q.text === 'Diam-diam', JSON.stringify({ ...q, pic: 0 }));
  more_('tutup'); ok('taken away by the app', await wait(() => notes().includes('note gone ' + a.k))); await js(`say('sense note do ${c.k} 1 halo dunia')`); ok('an answer from the desktop', await kabar('tombol balas, isi balas, halo dunia')); const e = await one('Obrolan', 2); ok('what the app makes of it is no news', e.again && e.text === 'Kamu: halo dunia', JSON.stringify({ ...e, pic: 0 }));
  more_('surat'); await one('Surat', 4); await wait(() => fs.existsSync(data + '/data/system/notes/' + a.k)); const before_ = notes().length; await js('say("k 0 3 0"); say("k 1 3 0")');
  ok('at home all of them are still there', await wait(() => notes().slice(before_).some(m => m.startsWith('note all ') && [a.k, c.k, l.k].every(k => m.includes(k)))), notes().slice(before_).join('; ')); await js(`say('sense note drop ${l.k}')`); ok('swept away on the desktop', await wait(() => !fs.existsSync(data + '/data/system/notes/' + l.k)));
  // macOS may refuse them for other reasons than that its user does not want them, and then its settings are no help
  for (const [w, t] of [['no', /System Settings/], ['sign', /codesign --force -s - Tinydroid\.app/], ['never', /does not say why/]]) {
    await js(`tiny.unheard('${w}'); tiny.unheard('${w}')`); const c = p.locator('#b .note'), n = await c.locator('button').count();
    ok('refused: ' + w, await c.count() === 1 && t.test(await c.textContent()) && n === (w === 'no' ? 2 : 1), `${await c.count()} ${await c.textContent()} ${n}`); if (w === 'no') { await c.locator('button').first().click(); ok('and the way to change it', await heard('settings note')); } else await c.locator('button').last().click();
  }
  // the window is covered: the device hears of it through the page, and that it is seen again
  await js('tiny.seen(false)'); ok('the device hears that nobody sees the window', await wait(() => /window *: not seen/.test(log()), 5000) && sent.includes('seen 0'));
  await js('tiny.seen(true)'); ok('and that somebody does', await wait(() => /window *: seen/.test(log()), 5000) && sent.includes('seen 1'));
  // the end: the app may save, and the process is gone
  await dev.end();
  // and a click on one of them starts all of this: the program says so as soon as the page is there
  const ups = told.filter(m => m === 'up').length; dev = await start(); await p.goto(`http://127.0.0.1:${dev.port}/`); await wait(() => told.filter(m => m === 'up').length > ups); await js(`say('sense note tap ${a.k}')`);
  ok('a click that starts the program', await kabar('baca surat, isi surat')); ok('and it goes', await wait(() => !fs.existsSync(data + '/data/system/notes/' + a.k))); await dev.end();
  ok('errors in the page', !errors.length, errors.join('; ')); await b.close(); console.log(`${good} ok, ${bad} failed`); process.exit(+(bad > 0));
})().catch(e => { console.log('FAILED: ' + e.stack + `\n${good} ok, ${bad + 1} failed`); process.exit(1); });
