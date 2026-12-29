// The page of --serve in the window of Tinydroid.app (window.rs): this runs before anything else in there, and only there. The device fills the window, what stands around it in a browser is in
// the menus and the title of the window, and what WebKit does not lend to pages comes from the program.
(() => {
  const tell = m => webkit.messageHandlers.tiny.postMessage(m), $ = i => document.getElementById(i);
  const tiny = window.tiny = {};
  // pictures of the graphics card lie behind the page (glass.rs), which hears the mouse as always
  tiny.glass = on => document.documentElement.classList.toggle('glass', on);
  // ---- what the device and the page tell each other ----
  // can the window be seen at all? The device hears it now, and whenever another process of it has taken over the socket (it asks for "sense" then).
  let insight = true, wire = null;
  const sight = () => { if (wire && wire.readyState === 1) wire.send('seen ' + +insight); };
  tiny.seen = yes => { insight = !!yes; sight(); };
  const Socket = window.WebSocket;
  window.WebSocket = class extends Socket {
    constructor(u) {
      super(u);
      wire = this;
      this.addEventListener('open', sight);
      this.addEventListener('message', e => { if (e.data === 'sense') sight(); });
      // (sound begins without a click here)
      this.addEventListener('open', () => setTimeout(() => { listen(); if (!ac.onstatechange) { last = performance.now(); ac.onstatechange = () => state('changes'); } tell('up'); }));
      this.addEventListener('close', () => tell('down'));
      this.addEventListener('message', e => {
        if (typeof e.data === 'string') { if (/^(pick|reveal|language|fps)\b/.test(e.data)) tell(e.data); return; }
        if (new Uint16Array(e.data, 0, 1)[0]) return;
        sounds(e.data);
      });
    }
  };
  // A Mac does not go to sleep while somebody could make sounds, so without any for a while there is nobody who could. WebKit also stops the sound by itself, when a microphone begins or another
  // program wants it ("interrupted"). In both cases the next sound brings it back, and what comes until then waits: a short one would be over before that.
  let last = 0, wait = [], woken = 0;
  const awake = () => typeof ac !== 'undefined' && ac && ac.state === 'running';
  const late = () => { const l = wait; wait = []; for (const p of l) hear(p); };
  const sounds = d => {
    last = performance.now();
    if (!ac) return;
    if (awake()) return late();
    wait.push(new Int16Array(d, 4)); if (wait.length > 40) wait.shift();
    if (performance.now() - woken < 1000) return;
    woken = performance.now();
    ac.resume().then(() => { woken = 0; late(); }, () => { woken = 0; });
  };
  const state = why => tell(`sound ${why}: ${typeof ac !== 'undefined' && ac ? ac.state : 'none'}`);
  setInterval(() => { if (awake() && performance.now() - last > 10000) { ac.suspend(); state('is not needed'); } }, 5000);
  addEventListener('DOMContentLoaded', () => {
    const s = document.createElement('style'), c = $('c');
    s.textContent = `html,body{height:100%;overflow:hidden;background:#000}body{display:block!important}#p{position:static!important;padding:0!important;border-radius:0!important;background:none!important;box-shadow:none!important}
      #k,#s{display:none!important}canvas,canvas.lie{position:fixed;inset:0;width:100vw!important;height:100vh!important;border-radius:0!important;background:#0b2a6f}
      html.glass,.glass body{background:transparent}.glass canvas{opacity:0}
      #tilt{position:fixed!important;right:12px!important;bottom:12px!important;opacity:.94}
      .near ul{margin:0 0 10px;padding:0;list-style:none;max-height:44vh;overflow:auto}.near li button{display:flex;justify-content:space-between;gap:8px;width:100%;margin:0 0 6px!important;text-align:start}.near small{opacity:.6;white-space:nowrap}`;
    document.head.append(s);
    // (what is seen first is what the window is made for)
    new MutationObserver(() => tell(`shape ${c.width} ${c.height}`)).observe(c, { attributes: true, attributeFilter: ['height'] });
    new MutationObserver(() => tell('mem ' + $('m').textContent)).observe($('m'), { childList: true, characterData: true, subtree: true });
    if ($('tb')) tell('tilt');
    // (nothing is held back here: a service that is missing is one that the device does not have)
    if (S.ear) { const f = S.ear; S.ear = async a => { state('before the microphone is ' + a[0]); await f(a); state('after the microphone is ' + a[0]); }; }
    if (S.gatt) { const f = S.gatt; S.gatt = a => { if (a[1] === 'miss') say(`sense gatt ${a[0]} ok 0`); else return f(a); }; S.gatt.off = f.off; }
    // (note.rs; without a word from the device another app is there now)
    S.note = a => tell('note ' + a.join(' ')); S.note.off = () => say('sense desk yes');
    S.screen = () => tell('screen'); S.screen.off = () => {};
    addEventListener('contextmenu', e => e.preventDefault());
    c.focus();
  });
  // ---- where this Mac is (place.rs). WebKit asks its program for that in a way that is not open to others ----
  const seen = new Map();
  let number = 0, fix;
  const place = {
    watchPosition(ok, no, how) { seen.set(++number, { ok, no, fine: !!(how && how.enableHighAccuracy) }); again(); if (fix) { const n = number; setTimeout(() => { if (seen.has(n) && fix) ok(fix); }); } return number; },
    clearWatch(n) { if (seen.delete(n)) again(); },
    getCurrentPosition(ok, no, how) { const n = place.watchPosition(p => { place.clearWatch(n); ok(p); }, e => { place.clearWatch(n); if (no) no(e); }, how); },
  };
  const again = () => { if (!seen.size) fix = null; tell('place ' + (seen.size ? [...seen.values()].some(w => w.fine) ? 'fine' : 'on' : 'off')); };
  tiny.place = (latitude, longitude, accuracy, altitude, altitudeAccuracy, speed, heading, timestamp) => { fix = { coords: { latitude, longitude, accuracy, altitude, altitudeAccuracy, speed, heading }, timestamp }; for (const w of [...seen.values()]) w.ok(fix); };
  // (once for each reason is enough: whoever closes it knows)
  const refused = new Set();
  const refuse = (key, text, page) => {
    if (refused.has(key)) return; refused.add(key);
    const d = document.createElement('div'), p = document.createElement('p'), b = (t, f, c) => { const x = document.createElement('button'); x.textContent = t; x.className = c; x.onclick = () => { d.remove(); f(); $('c').focus(); }; d.append(x); };
    p.textContent = text; d.className = page || key; d.append(p); if (page) b(`[[Open System Settings]]`, () => tell('settings ' + page), 'go'); b(`[[Close]]`, () => { }, ''); $('b').append(d);
  };
  tiny.refused = on => refuse(on, on ? `[[macOS does not let Tinydroid know the location. That can be changed in System Settings, Privacy and Security, Location Services.]]` : `[[Location Services are turned off on this Mac, so apps get no location. They can be turned on in System Settings, Privacy and Security, Location Services.]]`, 'place');
  // (note.rs: `state`. Only what the user has decided stands in the settings of macOS)
  tiny.unheard = why => refuse('note ' + why, why === 'no' ? `[[macOS does not let Tinydroid show the notifications of apps. That can be changed in System Settings, Notifications.]]`
    : why === 'sign' ? `[[macOS refuses the notifications of apps, because Tinydroid.app is not signed as a whole. This command in Terminal does that: codesign --force -s - Tinydroid.app. Until then the icon in the Dock counts them.]]`
    : `[[macOS refuses the notifications of apps and does not say why. It does so while Tinydroid.app is in a folder for temporary files: move it to Applications. The icon in the Dock counts them instead.]]`, why === 'no' && 'note');
  tiny.lost = code => { for (const w of [...seen.values()]) if (w.no) w.no({ code, message: '' }); };
  Object.defineProperty(Navigator.prototype, 'geolocation', { get: () => place, configurable: true });
  // ---- Bluetooth: `navigator.bluetooth` as the page knows it from Chrome, made of what CoreBluetooth says (blue.rs). The list to choose from is our own, and every service can be used ----
  const asked = new Map(), devs = new Map();
  let question = 0, choice;
  const blue = (...a) => new Promise((ok, no) => { asked.set(++question, [ok, no]); tell(`blue ${question} ${a.join(' ')}`); });
  tiny.blue = (n, right, v, code) => { const a = asked.get(n); asked.delete(n); if (!a) return; if (right) a[0](v); else a[1](new DOMException(v, code === 13 ? 'InvalidModificationError' : code ? 'NotSupportedError' : 'NetworkError')); };
  const long = u => { u = u.toLowerCase(); return u.length === 36 ? u : u.padStart(8, '0') + '-0000-1000-8000-00805f9b34fb'; }, same = u => typeof u === 'number' ? long(u.toString(16)) : long(u);
  const bytes = h => new DataView(Uint8Array.from(h.match(/../g) || [], x => parseInt(x, 16)).buffer), hex = v => { const a = ArrayBuffer.isView(v) ? new Uint8Array(v.buffer, v.byteOffset, v.byteLength) : new Uint8Array(v); return Array.from(a, x => x.toString(16).padStart(2, '0')).join(''); };
  // keyboards and keys to sign in with: a phone does not open these to apps either
  const SHUT = ['1812', 'fffd'].map(long);
  const device = (id, name) => {
    if (devs.has(id)) { const d = devs.get(id); d.name = name || d.name; return d; }
    const d = new EventTarget(); let on = false, table, parts = [];
    // (an answer that is late belongs to nobody any more)
    const need = () => { if (!on) throw new DOMException('not connected', 'NetworkError'); };
    const part = (kind, i, uuid, bits) => {
      const o = { uuid, value: null, readValue: async () => { need(); return o.value = bytes(await blue('read', id, i)); }, writeValue: async v => { need(); await blue('write', id, i, 1, hex(v)); } };
      if (kind === 'c') Object.assign(o, {
        properties: Object.fromEntries(['broadcast', 'read', 'writeWithoutResponse', 'write', 'notify', 'indicate', 'authenticatedSignedWrites'].map((k, n) => [k, !!(bits >> n & 1)])), oncharacteristicvaluechanged: null, under: [],
        writeValueWithResponse: o.writeValue, writeValueWithoutResponse: async v => { need(); await blue('write', id, i, 0, hex(v)); }, getDescriptors: async () => o.under,
        startNotifications: async () => { need(); await blue('tell', id, i, 1); return o; }, stopNotifications: async () => { need(); await blue('tell', id, i, 0); return o; },
      });
      if (kind === 's') Object.assign(o, { under: [], getCharacteristics: async () => o.under });
      return o;
    };
    const look = async () => {
      need(); parts = []; const top = []; let s, c;
      for (const [i, w] of (await blue('list', id)).split(' ').filter(x => x).entries()) { const [k, u, bits] = w.split(':'), o = part(k, i, long(u), +bits); parts.push(o); if (k === 's') { s = o; if (!SHUT.includes(o.uuid)) top.push(s); } else if (k === 'c') s.under.push(c = o); else c.under.push(o); }
      return top;
    };
    Object.assign(d, { id, name, gatt: { device: d, get connected() { return on; }, maxWriteWithoutResponseSize: 0,
      connect: async () => { if (!on) { d.gatt.maxWriteWithoutResponseSize = +await blue('open', id); on = true; } return d.gatt; }, disconnect: () => { on = false; table = null; blue('close', id).catch(() => { }); },
      getPrimaryServices: () => table = table || look() },
      gone: () => { const was = on; on = false; table = null; if (was) d.dispatchEvent(new Event('gattserverdisconnected')); }, other: () => { table = null; },
      changed: (i, v) => { const o = parts[i]; if (o) { o.value = bytes(v); if (o.oncharacteristicvaluechanged) o.oncharacteristicvaluechanged({ target: o }); } } });
    devs.set(id, d); return d;
  };
  tiny.gone = id => { if (devs.has(id)) devs.get(id).gone(); };
  tiny.other = id => { if (devs.has(id)) devs.get(id).other(); };
  tiny.value = (id, i, v) => { if (devs.has(id)) devs.get(id).changed(i, v); };
  tiny.radio = state => { if (choice) choice.radio(state); if (typeof aired !== 'undefined' && aired !== undefined) radio(); };
  tiny.near = (...a) => { if (choice) choice.near(...a); };
  const fits = (f, name, services, maker) => (!f.name || f.name === name) && (!f.namePrefix || (name || '').startsWith(f.namePrefix)) && (f.services || []).every(s => services.includes(same(s)))
    && (f.manufacturerData || []).every(m => { const id = maker.slice(2, 4) + maker.slice(0, 2), d = new Uint8Array(bytes(maker.slice(4)).buffer); return maker.length >= 4 && parseInt(id, 16) === m.companyIdentifier && [...m.dataPrefix || []].every((b, i) => i < d.length && !((d[i] ^ b) & (m.mask ? m.mask[i] : 255))); });
  const adapter = {
    getAvailability: async () => !!await blue('there'),
    requestDevice: how => new Promise((ok, no) => {
      if (choice) choice.end();
      const p = document.createElement('div'), h = document.createElement('p'), l = document.createElement('ul'), x = document.createElement('button'), rows = new Map();
      p.className = 'near'; h.textContent = `[[Looking for Bluetooth devices]]`; x.textContent = `[[Cancel]]`; p.append(h, l, x); $('b').prepend(p);
      const end = () => { blue('scan', 'off').catch(() => { }); p.remove(); choice = null; $('c').focus(); };
      x.onclick = () => { choice.end(); };
      choice = {
        end: () => { end(); no(new DOMException('nothing was chosen', 'NotFoundError')); },
        radio: s => { h.textContent = s === 3 ? `[[macOS does not let Tinydroid use Bluetooth. That can be changed in System Settings, Privacy and Security, Bluetooth.]]` : s === 2 || s === 4 ? `[[Bluetooth is turned off, or this computer has none.]]` : `[[Looking for Bluetooth devices]]`; },
        near: (id, name, rssi, services, maker) => {
          let r = rows.get(id);
          // what one of them says about itself comes in pieces
          if (!r) { r = { name: '', services: [], maker: '' }; rows.set(id, r); }
          r.name = name || r.name; r.services = [...new Set([...r.services, ...services.map(long)])]; r.maker = maker || r.maker;
          if (!how.acceptAllDevices && !how.filters.some(f => fits(f, r.name, r.services, r.maker))) return;
          if (!r.row) { r.row = document.createElement('li'); r.b = document.createElement('button'); r.b.append(document.createElement('span'), document.createElement('small')); r.row.append(r.b); r.b.onclick = () => { end(); ok(device(id, r.name || undefined)); }; }
          r.b.firstChild.textContent = r.name || `[[Without a name]] ` + id.slice(0, 8); r.b.lastChild.textContent = rssi < 0 ? rssi + ' dBm' : '';
          // those with a name come first, and nothing moves under somebody's finger
          if (!r.row.isConnected || r.name && !r.first) { r.first = !!r.name; const o = [...l.children].find(q => !q.named); r.row.named = !!r.name; if (r.name && o) l.insertBefore(r.row, o); else l.append(r.row); }
        },
      };
      blue('scan', 'on').then(s => choice && choice.radio(+s));
    }),
  };
  Object.defineProperty(Navigator.prototype, 'bluetooth', { get: () => adapter, configurable: true });
  // ---- for tests: what this WebKit has ----
  tiny.check = () => tell('check ' + JSON.stringify({ agent: navigator.userAgent, secure: isSecureContext, media: !!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia), worklet: typeof AudioWorkletNode !== 'undefined',
    sound: typeof ac !== 'undefined' && ac ? ac.state + ' ' + ac.sampleRate : 'none', dpr: devicePixelRatio, inner: [innerWidth, innerHeight], canvas: [$('c').width, $('c').height, JSON.stringify($('c').getBoundingClientRect())], socket: ws && ws.readyState, status: $('m').textContent, focus: document.activeElement && document.activeElement.id, visible: document.visibilityState }));
})();
