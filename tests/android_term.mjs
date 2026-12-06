// Android App 终端那一页（android/app/src/main/assets/term/）在真的浏览器里（无界面的 Chrome）：照 ui/TermView.kt 的消息一条条交给页面，
// 读回屏幕上的字，看回放的几段（P）是不是照各自的大小解析、之后说的大小（s）是不是排在那几段后面。xterm.js 的 write 排着队、过一会儿
// 才解析：马上改大小的话几段都照最后的大小解析（docs/dev/android.md「终端」）。tests/android_kit.rs 的 term_page 跑它；
// 也可以自己跑：node tests/android_term.mjs 页面目录（CCA_CHROME 换 Chrome 的路径）。结果是一段 JSON：ok、每个记号在它那一行的第几列（从 0 数）、页面报的错
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [dir] = process.argv.slice(2);
function fail(error) {
  console.log(JSON.stringify({ ok: false, error }));
  process.exit(1);
}
process.on('uncaughtException', (e) => fail('exception: ' + String(e && e.message)));
process.on('unhandledRejection', (e) => fail('rejection: ' + String(e && e.message)));
setTimeout(() => fail('一分钟没走完'), 60000).unref();

// 页面目录里的那几个文件，照 TermView 给的样子（只认 名字.html|js|css）
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css' };
const server = createServer((req, res) => {
  const name = new URL(req.url, 'http://x').pathname.slice(1) || 'index.html';
  let body = null;
  if (/^[a-z]+\.(html|js|css)$/.test(name)) {
    try {
      body = readFileSync(join(dir, name));
    } catch { /* 没有这个文件 */ }
  }
  if (!body) {
    res.writeHead(404);
    res.end();
    return;
  }
  res.writeHead(200, { 'content-type': types[name.split('.').pop()] });
  res.end(body);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));

const profile = mkdtempSync(join(tmpdir(), 'cca-term-'));
const chrome = spawn(process.env.CCA_CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', ['--headless=new', '--remote-debugging-port=0',
  '--user-data-dir=' + profile, '--no-first-run', '--no-default-browser-check', '--disable-gpu', '--no-proxy-server', '--window-size=800,600', 'about:blank'],
  { stdio: ['ignore', 'ignore', 'pipe'] });
// 出什么事都把 Chrome 停掉、它的临时资料目录删掉（这个脚本被叫停时也是）
let cleaned = false;
function cleanup() {
  if (cleaned) return;
  cleaned = true;
  try {
    chrome.kill('SIGKILL');
  } catch { /* 已经没了 */ }
  try {
    rmSync(profile, { recursive: true, force: true });
  } catch { /* 删不掉就算了 */ }
}
process.on('exit', cleanup);
for (const sig of ['SIGTERM', 'SIGINT', 'SIGHUP']) process.on(sig, () => process.exit(130));

const wsUrl = await new Promise((resolve, reject) => {
  let buf = '';
  chrome.stderr.on('data', (d) => {
    buf += d;
    const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf);
    if (m) resolve(m[1]);
  });
  setTimeout(() => reject(new Error('Chrome 没起来：' + buf.slice(-500))), 20000);
});
const ws = new WebSocket(wsUrl);
await new Promise((r) => { ws.onopen = r; });
let seq = 0;
const waiting = new Map();
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.id && waiting.has(m.id)) {
    const { resolve, reject } = waiting.get(m.id);
    waiting.delete(m.id);
    m.error ? reject(new Error(JSON.stringify(m.error))) : resolve(m.result);
  }
};
function send(method, params = {}, sessionId) {
  const id = ++seq;
  ws.send(JSON.stringify({ id, method, params, sessionId }));
  return new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const { targetId } = await send('Target.createTarget', { url: 'http://127.0.0.1:' + server.address().port + '/index.html?fs=12' });
const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
async function page(expression) {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, sessionId);
  if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails));
  return r.result.value;
}
let loaded = false;
for (let i = 0; i < 200 && !loaded; i++) {
  loaded = await page('document.readyState === "complete" && typeof Terminal === "function"');
  if (!loaded) await sleep(50);
}
if (!loaded) fail('页面没打开');
// 像 TermView 那样交一个端口给页面（页面只认头一个），页面说的都记下来
await page('window.said = []; window.ch = new MessageChannel(); window.ch.port1.onmessage = (m) => window.said.push(String(m.data)); ' +
  'window.postMessage("cca", "*", [window.ch.port2]); true');
for (let i = 0; i < 100 && !(await page('window.said.some((s) => s.startsWith("ready "))')); i++) await sleep(50);

// TermView 交给页面的先后，一下子都交过去（页面那边还没解析）：接入时会话的大小（s），回放以前就有的输出，回放的几段（P 和那一段的
// 输出），攒着的交完以后再说一次现在的大小（s），之后的输出。每段输出是把光标挪到最右边（CHA 999）写一个记号：记号在第几列就是
// 解析它时终端有几列（减一）
const mark = (c) => 'o' + Buffer.from('\x1b[999G' + c + '\r\n', 'binary').toString('base64');
const msgs = ['s 80 24', mark('W'), 'P 100 24', mark('X'), 'P 60 24', mark('Y'), 's 70 24', mark('Z')];
await page('(' + JSON.stringify(msgs) + ').forEach((s) => window.ch.port1.postMessage(s)); true');
await sleep(600);
await page('window.ch.port1.postMessage("t"); true');
let text = null;
for (let i = 0; i < 100 && text === null; i++) {
  const got = await page('window.said.find((s) => s.startsWith("x")) || null');
  if (got !== null) text = got.slice(1);
  else await sleep(50);
}
if (text === null) fail('页面没回屏幕上的字');
const lines = text.split('\n');
const at = {};
for (const c of ['W', 'X', 'Y', 'Z']) {
  const line = lines.find((l) => l.includes(c));
  at[c] = line === undefined ? -1 : line.indexOf(c);
}
const errors = (await page('window.said')).filter((s) => s.startsWith('e')).map((s) => s.slice(1));
console.log(JSON.stringify({ ok: true, at, errors, lines }));
process.exit(0);
