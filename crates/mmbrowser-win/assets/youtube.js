// Runs before every page and frame while the ad blocker is on. YouTube serves its ads from the same
// hosts as the videos, so no filter list can stop them: this takes them out of the answers the player
// reads, hides the ones between the videos, and jumps to the end of any that still plays.
if (/(^|\.)youtube(-nocookie)?\.com$/.test(location.hostname)) (() => {
  const clean = answer => {
    for (const part of Array.isArray(answer) ? answer : [answer])
      for (const r of [part, part?.playerResponse])
        if (r && typeof r === 'object') for (const key of ['adPlacements', 'adSlots', 'playerAds']) delete r[key];
    return answer;
  };
  // The first video is written into the page, the next ones are fetched.
  let first;
  Object.defineProperty(window, 'ytInitialPlayerResponse', {configurable: true, get: () => first, set: r => { first = clean(r); }});
  JSON.parse = new Proxy(JSON.parse, {apply: (parse, self, args) => clean(Reflect.apply(parse, self, args))});
  Response.prototype.json = new Proxy(Response.prototype.json, {apply: (json, self, args) => Reflect.apply(json, self, args).then(clean)});

  const hide = new CSSStyleSheet();
  hide.replaceSync(`ytd-ad-slot-renderer, ytd-rich-item-renderer:has(ytd-ad-slot-renderer), ytd-in-feed-ad-layout-renderer,
    ytd-promoted-sparkles-web-renderer, ytd-player-legacy-desktop-watch-ads-renderer, #masthead-ad, #player-ads { display: none !important; }`);
  document.adoptedStyleSheets.push(hide);

  // Media events do not bubble, but they can be caught on the way down.
  document.addEventListener('timeupdate', e => {
    const v = e.target;
    if (!v.closest?.('.ad-showing')) return;
    if (v.duration > 0 && v.duration < Infinity) v.currentTime = v.duration;
    document.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button')?.click();
  }, true);
})();
