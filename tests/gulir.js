// Somebody scrolls in Settings, for a screen of 900x1600: this runs in the page of the device, as `do.js` of `--shot` in the window of a Mac (tests/gulir.sh) or in Chromium. What came of it is in
// the log, a line for each movement ("moved for ..", core/src/fw/ledger.rs), if TINYDROID_JANK is set. It takes twenty seconds.
(async () => {
  const pause = t => new Promise(r => setTimeout(r, t));
  say('t 0 345 870'); await pause(60); say('t 1 345 870'); await pause(2500);
  // two fingers on a trackpad: a small step for each picture of the monitor, down and up
  for (const d of [-1, 1]) { const t = performance.now(); while (performance.now() - t < 3000) { await new Promise(requestAnimationFrame); say(`w 450 800 0 ${d * 14} 0`); } await pause(3000); }
  // a finger that lets go. (The wheel goes on for a while after its last step, and a finger would end that)
  for (const d of [-1, 1]) { const y = 800 - d * 500; say(`t 0 450 ${y}`); for (let k = 1; k <= 10; k++) { await pause(12); say(`t 2 450 ${y + d * k * 80}`); } say(`t 1 450 ${y + d * 800}`); await pause(2600); }
})();
