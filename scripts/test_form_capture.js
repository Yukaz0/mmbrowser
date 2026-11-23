// Real-DOM test of FORM_CAPTURE_JS / form_restore_script (ROADMAP 5.3 review).
// Extracts the JS from crates/mmbrowser/src/capture.rs and runs it in jsdom.
// Usage: NODE_PATH=<dir with node_modules/jsdom> node scripts/test_form_capture.js
const fs = require('fs');
const path = require('path');
const assert = require('assert');
const { JSDOM } = require('jsdom');

const src = fs.readFileSync(path.join(__dirname, '../crates/mmbrowser/src/capture.rs'), 'utf8');
// Rust literal -> JS: drop `\`+newline continuations (and next-line indent), unescape \".
const lit = (m) => m.replace(/\\\n\s*/g, '').replace(/\\"/g, '"');
const capture = lit(src.match(/FORM_CAPTURE_JS: &str = "([\s\S]*?)";/)[1]);
const restoreFmt = lit(src.match(/format!\(\s*"([\s\S]*?)",\s*json/)[1]).replace(/\{\{/g, '{').replace(/\}\}/g, '}');
const restore = (json) => restoreFmt.replace('({})', `(${json})`);

const html = `<form>
  <input id=user name=user value=alice>
  <input id=pw name=pw type=password value=hunter2>
  <input id=pw2 name=pw2 type=text value=shown-password-toggle>
  <input id=cc name=cardnum value=4111111111111111>
  <input id=cvv2 value=123>
  <input id=otp name=code autocomplete=one-time-code value=424242>
  <input id=off name=nick autocomplete=off value=secret-nick>
  <input id=ccn name=ccNumber value=4111>
  <input id=pinc name=pinCode value=1234>
  <input id=otpc name=otpCode value=999>
  <input id=cc3 name=cc value=4111>
  <input id=h name=h type=hidden value=csrf>
  <input id=file name=file type=file>
  <input id=cb name=cb type=checkbox checked>
  <input name='we"ird]' value=quoted>
  <textarea id=note name=note>hello</textarea>
</form>`;

const run = (dom, js) => dom.window.eval(js);
const dom = new JSDOM(html, { runScripts: 'outside-only' });
dom.window.CSS = { escape: (s) => s.replace(/(["\]\\])/g, '\\$1') };
const got = JSON.parse(run(dom, capture));
const ids = got.map((x) => x.id || x.n).sort();
assert.deepStrictEqual(ids, ['cb', 'note', 'user', 'we"ird]'].sort(), `captured: ${ids}`);

// Restore: sensitive/file targets untouched, bad selector does not abort the rest.
const dom2 = new JSDOM(html.replace(/value=[^ >]+/g, 'value=""').replace('checked', ''), { runScripts: 'outside-only' });
dom2.window.CSS = dom.window.CSS;
const payload = got.concat([{ id: 'pw', n: 'pw', v: 'x', t: 'input' }, { id: 'file', n: 'file', v: 'x', t: 'input' }]);
run(dom2, restore(JSON.stringify(payload)));
const d = dom2.window.document;
assert.strictEqual(d.getElementById('user').value, 'alice');
assert.strictEqual(d.getElementById('note').value, 'hello');
assert.strictEqual(d.getElementById('cb').checked, true);
assert.strictEqual(d.querySelector('[name="we\\"ird\\]"]').value, 'quoted');
assert.strictEqual(d.getElementById('pw').value, '');
console.log('form capture/restore: PASS', ids);
