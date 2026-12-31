#!/usr/bin/env python3
"""The hub page's buttons and console in a headless browser, against a stand-in hub with three alts, in a browser that
blocks popups (a tester, 2026-12-31: after one alt every button was dead).
    python3 test/page.py [BROWSER]        any Chrome, Chromium or Edge; exit 0 when all holds"""
import http.server, json, pathlib, shutil, subprocess, sys, tempfile, threading

ROOT = pathlib.Path(__file__).resolve().parents[1]
PAGE = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT/'source/bss-macro/crates/hub/src/page.html'
LINK = 'https://www.roblox.com/share?code=' + '0' * 32 + '&type=Server'

TEST = r'''<script>
// a browser that blocks popups: nothing shows, prompt gives null and confirm false
let popups = 0; window.prompt = () => (popups++, null); window.confirm = () => (popups++, false); window.alert = () => { popups++; };
const LINK = '%LINK%', posts = [], results = [], realFetch = window.fetch;
window.fetch = (url, o) => { if (o && o.method === 'POST') posts.push(url + ' ' + (o.body || '')); return realFetch(url, o); };
const wait = ms => new Promise(r => setTimeout(r, ms));
const until = async f => { for (let k = 0; k < 100; k++) { if (f()) return true; await wait(10); } return false; };
const check = (name, ok, more) => results.push((ok ? 'ok   ' : 'FAIL ') + name + (ok ? '' : ': ' + JSON.stringify(more === undefined ? posts : more)));
const box = document.getElementById('pop');
const answer = async (button, text) => {   // answers the open question; its text, or null when none came
  if (!box || !await until(() => box.open)) return null;
  const said = document.getElementById('pop-text').textContent;
  if (text !== undefined) document.getElementById('pop-in').value = text;
  [...box.querySelectorAll('button')].find(b => b.textContent === button).click();
  await until(() => !box.open); await wait(20); return said;
};
const quiet = async () => { await wait(60); while (box && box.open) await answer('OK'); };
const button = (n, name) => [...cards.get(n).el.querySelectorAll('button')].find(b => b.textContent.startsWith(name));
const command = async line => { document.getElementById('cmd').value = line; document.querySelector('#cmd-form button').click(); await wait(60); };
const printed = () => document.getElementById('out').textContent;
(async () => {
  await until(() => cards.size === 3 && !button(1, 'Restart Aurex').hidden);
  for (const n of [1, 2, 3]) {
    posts.length = 0; button(n, 'Server link').click();
    const asked = await answer('OK', LINK), told = await answer('OK');
    check(`Server link on alt ${n}`, asked && asked.includes('Alt ' + n) && posts.join() === `/api/instances/${n}/server-link ` + JSON.stringify({link: LINK}) && told, [asked, told, posts]);
  }
  for (const [name, url, text, body] of [['Rejoin', 'join'], ['Close', 'stop'], ['Restart Aurex', 'revo'], ['Server link', 'server-link', '', {link: ''}],
      ['Graphics', 'graphics', '3', {level: '3'}], ['FPS limit', 'fps', '20', {fps: '20'}], ['Rename', 'label', 'Bob', {label: 'Bob'}]]) {
    posts.length = 0; button(2, name).click();
    const asked = await answer('Cancel', text); await quiet();
    check(`${name}: Cancel does nothing`, asked && !posts.length, [asked, posts]);
    button(2, name).click(); await answer('OK', text); await quiet();
    check(`${name}: OK does it once`, posts.join() === `/api/instances/2/${url} ` + JSON.stringify(body || {}));
  }
  latest = '99.0.0'; await updateCheck();
  posts.length = 0; document.getElementById('update').click(); await answer('Cancel'); await quiet(); check('Update now: Cancel does nothing', !posts.length);
  document.getElementById('update').click(); await answer('OK'); await quiet(); check('Update now: OK does it', posts.join() === '/api/admin/update {}');
  // two at once: the second question waits for the first
  posts.length = 0; button(1, 'Rejoin').click(); button(3, 'Close').click();
  const first = await answer('OK'), rest = []; for (let k = 0; k < 3; k++) rest.push(await answer('OK'));
  check('two buttons at once are asked one after the other', first && rest.every(Boolean) && posts.length === 2, [first, rest, posts]);

  posts.length = 0; await command(`/alt2 /setlink ${LINK}`);
  check('/alt2 /setlink LINK', posts.join() === '/api/instances/2/server-link ' + JSON.stringify({link: LINK}));
  posts.length = 0; await command(`/all /setlink ${LINK}`);
  check('/all /setlink LINK', posts.length === 3 && [1, 2, 3].every(n => posts[n - 1] === `/api/instances/${n}/server-link ` + JSON.stringify({link: LINK})));
  check('the link is neither on the screen nor in the history', !printed().includes('code=0') && !JSON.stringify(localStorage).includes('code=0'), printed());
  posts.length = 0; await command('/alt1 /setlink'); await answer('Cancel'); check('/setlink alone asks', !posts.length && printed().endsWith('cancelled'), printed());
  await command('/alt1 /setlink'); await answer('OK', LINK); await quiet(); check('/setlink alone, answered', posts.length === 1);
  for (const [line, word, url] of [['/alt3 /reinstallroblox', 'alt3', '/api/instances/3/roblox-reinstall'], ['/alt3 /removemacro', 'alt3', '/api/instances/3/macro-remove'],
      ['/alt3 /remove', 'alt3', '/api/instances/3/account-remove'], ['/uninstall', 'REMOVE', '/api/admin/uninstall']]) {
    posts.length = 0;
    await command(line); await answer('Cancel', word); await quiet(); await command(line); await answer('OK', 'no'); await quiet();
    check(`${line}: Cancel or a wrong word does nothing`, !posts.length);
    await command(line); await answer('OK', word);
    if (word === 'REMOVE') { check('/uninstall asks twice', !posts.length); await answer('OK', word); }
    await quiet(); check(`${line}: the right word does it`, posts.join() === `${url} {}`);
  }
  posts.length = 0; document.getElementById('close-hub').click(); await answer('Cancel'); await quiet(); check('Close hub: Cancel does nothing', !posts.length);
  document.getElementById('close-hub').click(); await answer('OK'); await wait(100);
  check('Close hub: OK shows the start command', posts.join() === '/api/admin/close {}' && document.getElementById('closed'));
  check('no popup of the browser', popups === 0, popups);
})().catch(e => results.push('FAIL ' + e.stack)).then(() => realFetch('/result', {method: 'POST', body: results.join('\n')}));
</script></body>'''.replace('%LINK%', LINK)

ALTS = {'version': '0.0.1', 'host': {'mem_avail_mb': 9000, 'mem_total_mb': 32000, 'load1': 1.0, 'gpu': ''}, 'instances': [
    {'n': n, 'label': f'Alt {n}', 'session_up': True, 'client_running': True, 'client_mem_mb': 2000, 'screen': {'in_bss': True},
     'revo': True, 'macro': 'Aurex', 'revo_running': True} for n in (1, 2, 3)]}

class Hub(http.server.BaseHTTPRequestHandler):
    def answer(self, body, kind='text/plain; charset=utf-8'):
        self.send_response(200); self.send_header('Content-Type', kind); self.end_headers(); self.wfile.write(body.encode())
    def do_GET(self):
        if self.path == '/':
            self.answer(PAGE.read_text(encoding='utf8').replace('</body>', TEST), 'text/html; charset=utf-8')
        elif self.path == '/api/instances':
            self.answer(json.dumps(ALTS))
        elif self.path == '/api/macro':
            self.answer(json.dumps({'macro': 'aurex'}))
        else:
            self.answer('its own link (share link)')
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get('Content-Length') or 0)).decode()
        if self.path == '/result':
            result.append(body); finished.set()
        self.answer('done: ' + self.path + ('\n  systemctl start bss-hub' if self.path.endswith('/close') else ''))
    def log_message(self, *a): pass

result, finished = [], threading.Event()
browser = sys.argv[1] if len(sys.argv) > 1 else next(filter(None, map(shutil.which, ('google-chrome', 'chromium', 'chromium-browser', 'microsoft-edge'))), None)
assert browser, 'give the path of a Chrome, Chromium or Edge'
hub = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Hub)
threading.Thread(target=hub.serve_forever, daemon=True).start()
with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
    run = subprocess.Popen([browser, '--headless=new', '--disable-gpu', '--no-first-run', f'--user-data-dir={profile}', f'http://127.0.0.1:{hub.server_port}/'],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    finished.wait(90)
    run.terminate(); run.wait(10)
text = result[0] if result else 'FAIL no result in 90 s'
print(text)
sys.exit('FAIL' in text)
