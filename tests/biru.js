// biru.js <port> <log of the device> <folder for pictures>: opens the page of --serve in Chromium and plays a device with Bluetooth for it. Nothing in the page is replaced: the radio is the
// one that Chromium has for tests (BluetoothEmulation in the DevTools protocol, which belongs to the browser and not to a page), and its list of devices is answered through DeviceAccess.
const { chromium } = require('playwright'), fs = require('fs');
const [port, log, out] = process.argv.slice(2), sig = n => `0000${n}-0000-1000-8000-00805f9b34fb`, at = '00:00:00:00:00:01';
let good = 0, bad = 0;
const ok = (name, is, more) => { if (is) good++; else { bad++; console.log(`FAILED: ${name}${more === undefined ? '' : ': ' + more}`); } };
const wait = async (f, ms = 15000) => { for (const end = Date.now() + ms; Date.now() < end;) { const v = await f(); if (v) return v; await new Promise(r => setTimeout(r, 50)); } return null; };
const said = (s, n = 1) => wait(() => fs.readFileSync(log, 'utf8').split('\n').filter(l => l.includes('Biru: ' + s)).length >= n);
(async () => {
  // (on Linux Web Bluetooth is behind a flag; on macOS and Windows it is not)
  const b = await chromium.launch({ executablePath: chromium.executablePath(), headless: false, args: ['--headless=new', '--enable-features=WebBluetooth'] });
  const r = await b.newBrowserCDPSession(), blue = (m, p) => r.send('BluetoothEmulation.' + m, p);
  const on = async () => { await blue('enable', { state: 'powered-on', leSupported: true }); await blue('simulatePreconnectedPeripheral', { address: at, name: 'Heart', manufacturerData: [], knownServiceUuids: [sig('180d')] }); };
  await on();
  const chars = {}, wrote = [];
  const service = async (uuid, l) => { const { serviceId } = await blue('addService', { address: at, serviceUuid: uuid }); for (const [u, properties] of l) { const { characteristicId } = await blue('addCharacteristic', { serviceId, characteristicUuid: u, properties }); chars[characteristicId] = u.slice(4, 8); if (properties.notify) await blue('addDescriptor', { characteristicId, descriptorUuid: sig('2902') }); } };
  const table = async () => {
    await service(sig('180d'), [[sig('2a37'), { read: true, notify: true }], [sig('2a38'), { read: true }], [sig('2a39'), { write: true }]]);
    await service('c0de0009-7e57-4a11-9d2b-1f1e1d1c1b1a', [[sig('2a00'), { read: true }]]);
  };
  await table();
  // (a device that goes out of reach loses its services here)
  let empty = false;
  r.on('BluetoothEmulation.gattOperationReceived', async e => { if (empty) { empty = false; await table(); } blue('simulateGATTOperationResponse', { address: e.address, type: e.type, code: 0 }); });
  let beat = 70;
  r.on('BluetoothEmulation.characteristicOperationReceived', e => { const c = chars[e.characteristicId]; if (e.type === 'write') wrote.push(c + ' ' + Buffer.from(e.data, 'base64').toString('hex')); blue('simulateCharacteristicOperationResponse', { characteristicId: e.characteristicId, type: e.type, code: 0, ...(e.type === 'read' ? { data: Buffer.from(c === '2a37' ? [0, beat++] : [1]).toString('base64') } : {}) }); });
  const p = await b.newPage({ viewport: { width: 1100, height: 760 } }), errors = []; p.on('pageerror', e => errors.push(e.message));
  const s = await p.context().newCDPSession(p); let lists = 0, deny = false; const seen = new Set();
  await s.send('DeviceAccess.enable');
  s.on('DeviceAccess.deviceRequestPrompted', e => { if (seen.has(e.id) || !deny && !e.devices.length) return; seen.add(e.id); lists++; s.send(deny ? 'DeviceAccess.cancelPrompt' : 'DeviceAccess.selectPrompt', deny ? { id: e.id } : { id: e.id, deviceId: e.devices[0].id }); });
  await p.goto(`http://localhost:${port}/`);
  ok('the adapter comes with the page', await said('adapter 12 feature true'));
  const card = t => wait(() => p.evaluate(t => [...document.querySelectorAll('#b p')].map(x => x.textContent).find(x => x.includes(t)), t));
  ok('the panel', await card('Biru is looking for Bluetooth devices.')); await p.screenshot({ path: out + '/panel.png' });
  // somebody closes the list of the browser: the panel stays
  deny = true; await p.click('#b .go'); await wait(() => lists === 1); await p.waitForTimeout(300); ok('it stays when nothing is chosen', await card('Biru is looking')); deny = false;
  await p.click('#b .go');
  ok('the device', await said(`found Heart [${sig('180d')}]`)); ok('the connection', await said('state 0 2'));
  ok('its services', await said('services 0 2a37:18:1 2a38:2:0 2a39:8:0 late false'), fs.readFileSync(log, 'utf8').match(/Biru: services.*/));
  ok('a service that was not named', await card('c0de0009-7e57-4a11-9d2b-1f1e1d1c1b1a')); await p.screenshot({ path: out + '/service.png' });
  await p.click('#b .go');
  // the page ends the connection, and the app looks for the device again: it is remembered, so nobody has to choose
  ok('the app hears that it is gone', await said('state 8 0')); ok('found again', await said('found Heart', 2)); ok('all services', await wait(() => /services 0 (?=.*2a37:18:1)(?=.*2a38:2:0)(?=.*2a39:8:0)(?=.*2a00:2:0).* late true/.test(fs.readFileSync(log, 'utf8')))); ok('lists of the browser', lists === 3, lists);
  ok('reading', await said('read 0 [1]')); ok('writing', await said('write 0') && wrote.join() === '2a39 01', wrote.join()); ok('notifications', await said('notifications 0'));
  // the radio for tests cannot send a notification. But Chromium reports whatever is read in the same way, so somebody else on the page reads
  await p.evaluate(() => { const x = [...bd.values()][0]; return x.h.find(o => o && o.uuid && o.uuid.startsWith('00002a37')).readValue(); }); ok('what comes by itself', await said('beat [0, 70]'));
  empty = true; await blue('simulateGATTDisconnection', { address: at }); ok('it goes out of reach', await said('state 8 0', 2)); ok('and comes back', await said('notifications 0', 2));
  // a page that is opened anew knows no device: the browser forgets as well
  // (the radio for tests ends with the page that used it)
  await p.goto('about:blank'); await blue('disable'); await on(); await p.goto(`http://localhost:${port}/`); ok('the adapter goes and comes', await said('adapter 10') && await said('adapter 12', 2)); ok('it asks again', await card('Biru')); await p.waitForTimeout(300); await p.screenshot({ path: out + '/again.png' });
  // no Bluetooth any more, and an app that looks for a few seconds only
  await p.evaluate(() => { sense(['bt', 'scan', 'x', 'Biru', '-', '-', '*']); sense(['bt', 'off']); }); ok('it has stopped', await card('Biru has stopped looking'));
  await blue('setSimulatedCentralState', { state: 'absent' }); await p.evaluate(() => window.dispatchEvent(new Event('focus'))); ok('turned off', await said('adapter 10', 2)); await p.evaluate(() => sense(['bt', 'none', 'Biru'])); ok('there is none', await card('this computer has none, or it is turned off'));
  ok('errors in the page', !errors.length, errors.join('; ')); await b.close(); console.log(`${good} ok, ${bad} failed`); process.exit(+(bad > 0));
})().catch(e => { console.log('FAILED: ' + e.stack + `\n${good} ok, ${bad + 1} failed`); process.exit(1); });
