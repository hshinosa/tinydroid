// The page of --serve in the window of Tinydroid.app (window.rs): this runs before anything else in there, and only there. The device fills the window, what stands around it in a browser is in
// the menus and the title of the window, and what WebKit does not lend to pages comes from the program.
(() => {
  const tell = m => webkit.messageHandlers.tiny.postMessage(m), $ = i => document.getElementById(i);
  const tiny = window.tiny = {};
  // ---- what the device and the page tell each other ----
  let heard = 0;
  const Socket = window.WebSocket;
  window.WebSocket = class extends Socket {
    constructor(u) {
      super(u);
      // (sound begins without a click here)
      this.addEventListener('open', () => setTimeout(() => { listen(); tell('up'); }));
      this.addEventListener('close', () => tell('down'));
      this.addEventListener('message', e => {
        if (typeof e.data === 'string') { if (/^(pick|reveal|language|fps)\b/.test(e.data)) tell(e.data); return; }
        if (new Uint16Array(e.data, 0, 1)[0]) return;
        heard = performance.now(); if (ac && ac.state === 'suspended') ac.resume();
      });
    }
  };
  // a Mac does not go to sleep while somebody could make sounds
  setInterval(() => { if (typeof ac !== 'undefined' && ac && ac.state === 'running' && performance.now() - heard > 10000) ac.suspend(); }, 5000);
  addEventListener('DOMContentLoaded', () => {
    const s = document.createElement('style'), c = $('c');
    s.textContent = `html,body{height:100%;overflow:hidden;background:#000}body{display:block!important}#p{position:static!important;padding:0!important;border-radius:0!important;background:none!important;box-shadow:none!important}
      #k,#s{display:none!important}canvas,canvas.lie{position:fixed;inset:0;width:100vw!important;height:100vh!important;border-radius:0!important;background:#0b2a6f}
      #tilt{position:fixed!important;right:12px!important;bottom:12px!important;opacity:.94}`;
    document.head.append(s);
    // (what is seen first is what the window is made for)
    new MutationObserver(() => tell(`shape ${c.width} ${c.height}`)).observe(c, { attributes: true, attributeFilter: ['height'] });
    new MutationObserver(() => tell('mem ' + $('m').textContent)).observe($('m'), { childList: true, characterData: true, subtree: true });
    if ($('tb')) tell('tilt');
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
  tiny.lost = code => { for (const w of [...seen.values()]) if (w.no) w.no({ code, message: '' }); };
  Object.defineProperty(Navigator.prototype, 'geolocation', { get: () => place, configurable: true });
  // ---- for tests: what this WebKit has ----
  tiny.check = () => tell('check ' + JSON.stringify({ agent: navigator.userAgent, secure: isSecureContext, media: !!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia), worklet: typeof AudioWorkletNode !== 'undefined',
    sound: typeof ac !== 'undefined' && ac ? ac.state + ' ' + ac.sampleRate : 'none', dpr: devicePixelRatio, inner: [innerWidth, innerHeight], canvas: [$('c').width, $('c').height, JSON.stringify($('c').getBoundingClientRect())], socket: ws && ws.readyState, status: $('m').textContent, focus: document.activeElement && document.activeElement.id, visible: document.visibilityState }));
})();
