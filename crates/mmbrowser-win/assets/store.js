// Runs before every page. On the Chrome Web Store it adds an install button, because the store's own
// one needs a function only Chrome has. The store changes pages without a reload, so look again.
if (location.hostname === 'chromewebstore.google.com') {
  const b = document.createElement('button');
  const ready = () => { b.textContent = 'Add to mmbrowser'; b.disabled = false; };
  b.type = 'button';
  b.style.cssText = 'position:fixed;right:24px;bottom:24px;z-index:2147483647;height:48px;padding:0 24px;border:0;border-radius:4px;background:#d98e5f;color:#1a1714;font:600 16px system-ui;cursor:pointer';
  b.onclick = () => {
    b.textContent = 'Downloading…';
    b.disabled = true;
    setTimeout(ready, 8000);
    location.href = 'https://mmb-install.invalid/';
  };
  ready();
  setInterval(() => {
    const on = /^\/detail\/([^/]+\/)?[a-p]{32}(\/|$)/.test(location.pathname);
    if (on && !b.isConnected) document.body?.append(b);
    if (!on) b.remove();
  }, 500);
}
