// For --shot of Tinydroid.app (docs/building.md, macOS): a notification as an app would have it, what macOS makes of it, an update, and its end. window.log in the data folder has what macOS says.
(() => {
  const tell = m => webkit.messageHandlers.tiny.postMessage('note ' + m), c = document.createElement('canvas'), g = c.getContext('2d');
  c.width = c.height = 128; g.fillStyle = '#c20'; g.fillRect(0, 0, 128, 128); g.fillStyle = '#fff'; g.fillRect(40, 40, 48, 48);
  const post = (text, again) => tell('post ' + JSON.stringify({ k: 'check-1', thread: 'check', app: 'An app', title: 'Tinydroid', text, acts: [{ n: 0, t: 'Read', open: false }, { n: 1, t: 'Reply', open: false, r: 'Write something' }], hide: { text: 'New notification' }, again, level: 2, heads: true, front: false, pic: c.toDataURL() }));
  // (not at once: the device first says which ones there are, and this is none of them)
  setTimeout(() => post('The first one, with a red picture', false), 9000);
  [() => tell('look'), () => post('Changed without a sound', true), () => tell('look'), () => tell('gone check-1'), () => tell('look')].forEach((f, i) => setTimeout(f, 27000 + i * 3000));
})();
