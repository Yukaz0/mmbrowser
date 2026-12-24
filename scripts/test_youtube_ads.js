// Checks crates/mmbrowser-win/assets/youtube.js without a browser: node scripts/test_youtube_ads.js
const assert = require('assert'), fs = require('fs'), path = require('path'), vm = require('vm');
const js = fs.readFileSync(path.join(__dirname, '../crates/mmbrowser-win/assets/youtube.js'), 'utf8');

function page(hostname) {
  const on = {}, clicks = [];
  const w = {
    location: {hostname}, URL,
    CSSStyleSheet: class { replaceSync(css) { this.css = css; } },
    Response: class { constructor(o) { this.o = o; } json() { return Promise.resolve(this.o); } },
    document: {
      adoptedStyleSheets: [],
      addEventListener: (type, f) => { on[type] = f; },
      querySelector: () => ({click: () => clicks.push(1)}),
    },
  };
  w.window = w;
  vm.createContext(w);
  vm.runInContext(js, w);
  return {w, on, clicks, run: code => vm.runInContext(code, w)};
}
const ANSWER = '{"adPlacements":[1],"adSlots":[1],"playerAds":[1],"videoDetails":{"title":"x"}}';

(async () => {
  const yt = page('www.youtube.com');
  // The page declares it with var, as YouTube does.
  yt.run(`var ytInitialPlayerResponse = ${ANSWER};`);
  assert.deepEqual(Object.keys(yt.run('ytInitialPlayerResponse')), ['videoDetails']);
  assert.deepEqual(Object.keys(yt.run(`JSON.parse('${ANSWER}')`)), ['videoDetails']);
  assert.deepEqual(Object.keys(yt.run(`JSON.parse('[{"playerResponse":${ANSWER}}]')[0].playerResponse`)), ['videoDetails']);
  assert.deepEqual(Object.keys(await yt.run(`new Response(${ANSWER}).json()`)), ['videoDetails']);
  for (const plain of ['null', '1', '"a"', '[null,1]']) assert.equal(yt.run(`JSON.stringify(JSON.parse('${plain}'))`), plain);
  assert.throws(() => yt.run('JSON.parse("{")'), /SyntaxError|JSON/);

  const video = (ad, duration) => ({duration, currentTime: 1, closest: () => ad});
  const ad = video({}, 15), film = video(null, 600), live = video({}, Infinity);
  for (const target of [ad, film, live]) yt.on.timeupdate({target});
  assert.deepEqual([ad.currentTime, film.currentTime, live.currentTime], [15, 1, 1]);
  assert.equal(yt.clicks.length, 2);

  assert.ok(page('www.youtube-nocookie.com').on.timeupdate && page('youtube.com').on.timeupdate);
  for (const other of ['notyoutube.com', 'youtube.com.evil.test', 'a.test']) {
    const p = page(other);
    assert.deepEqual(Object.keys(p.run(`JSON.parse('${ANSWER}')`)).length, 4, other);
    assert.ok(!p.on.timeupdate, other);
  }
  console.log('youtube.js: ok');
})();
