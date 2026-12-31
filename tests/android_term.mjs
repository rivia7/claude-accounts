// Android App 终端那一页（android/app/src/main/assets/term/）在真的浏览器里（无界面的 Chrome）：照 ui/TermView.kt 的消息一条条交给页面，
// 读回屏幕上的字，看回放的几段（P）是不是照各自的大小解析、之后说的大小（s）是不是排在那几段后面。xterm.js 的 write 排着队、过一会儿
// 才解析：马上改大小的话几段都照最后的大小解析（docs/dev/android.md「终端」）。再照 ui/TermRoll.kt 拖动时的几种消息来，看页面拷下的每一帧
// 交来什么、只盖几列的那一层摆得和底下对不对得齐。tests/android_kit.rs 的 term_page 跑它；也可以自己跑：node tests/android_term.mjs 页面目录
// （CCA_CHROME 换 Chrome 的路径）。结果是一段 JSON：ok、每个记号在它那一行的第几列（从 0 数）、拖动那几项里对不上的（wrong）、页面报的错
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

// ---- 拖动（TermRoll 说的 r、i、j、e、g、y、u，页面交来的 R）
const wrong = [];
function same(name, got, want) {
  const [g, w] = [JSON.stringify(got), JSON.stringify(want)];
  if (g !== w) wrong.push(name + '：' + g + '，该是 ' + w);
}
const tell = (...m) => page('(' + JSON.stringify(m) + ').forEach((s) => window.ch.port1.postMessage(s)); true');
const out = (s) => 'o' + Buffer.from(s, 'utf8').toString('base64');
// 第 epoch 次拖动里头一个合要求的一帧：头一行的几个数（去掉第几次、编号、毫秒：n，编号：id）、每一行的字
async function frame(epoch, ok = () => true) {
  for (let i = 0; i < 100; i++) {
    for (const s of (await page('window.said')).filter((x) => x.startsWith('R' + epoch + ' '))) {
      const nl = s.indexOf('\n');
      const h = s.slice(1, nl).split(' ').map(Number);
      const f = { n: h.slice(3), id: h[1], rows: nl + 1 < s.length ? s.slice(nl + 1).split('\n') : [] };
      if (ok(f)) return f;
    }
    await sleep(50);
  }
  fail('没等到第 ' + epoch + ' 次拖动的那一帧');
  return null;
}
// 普通屏幕，写了 30 行、露着 8 行。还没定拖的是什么（r 第几次 2）：翻到第几行、最新、最早、第几次，连同字
await tell('s 40 8', out('\x1bc' + Array.from({ length: 30 }, (_, i) => 'line ' + i).join('\r\n')));
await sleep(200);
await tell('r 1 2');
let f = await frame(1);
same('还没定的一帧', [f.n, f.rows.length, f.rows[0], f.rows[7]], [[0, 0, 22, 0], 8, 'line 22', 'line 29']);
// 定了是屏幕上自己滚的一块（i）：往后和程序自己翻页的一样；程序擦掉重画整个屏幕也照样交来
await tell('i', out('\x1b[H\x1b[2Jagain'));
f = await frame(1, (x) => x.n.length === 3 && x.rows[0] === 'again');
same('屏幕上自己滚的一块', f.n, [1, 0, 0]);
// 定了是自己的回滚（j）：翻过去，往后不带字；到此为止
await tell('r0', out('\x1b[H' + Array.from({ length: 30 }, (_, i) => 'more ' + i).join('\r\n')));
await sleep(200);
await tell('r 2 2');
const newest = (await frame(2)).n;
await tell('j 3 1');
f = await frame(2, (x) => x.n[3] === 1);
same('翻自己的回滚', [f.n, f.rows], [[3, 0, newest[2], 1], []]);
await tell('e', 'b');
// 全屏界面里停靠在右边的窗口：竖线在第 40 列、10 行（左边的回答里有顶到第 0 行的表格，窗口里也有几行短的竖线，都不是），每一行在竖线前面隔
// 一个制表符；列照格子数（汉字占两格）
const docked = Array.from({ length: 10 }, (_, r) => '\x1b[' + (r + 1) + ';1H│ t │ 对话 ' + r +
  '\x1b[' + (r + 1) + ';41H│' + (r === 0 ? '\x1b[1;60H✕' : 'finding ' + r) + (r < 3 ? '\x1b[' + (r + 1) + ';53H│' : '')).join('');
await tell('s 60 12', out('\x1b[?1049h\x1b[?1000h\x1b[?1006h\x1b[2J' + docked));
await sleep(200);
await tell('r 3');
f = await frame(3, (x) => x.n[1] > 0);
same('停靠着的窗口', [f.n, f.rows[0], f.rows[5], f.rows[11]],
  [[1, 40, 10], '│ t │ 对话 0' + ' '.repeat(28) + '\t│' + ' '.repeat(11) + '│' + ' '.repeat(6) + '✕',
    '│ t │ 对话 5' + ' '.repeat(28) + '\t│finding 5', ' '.repeat(40) + '\t']);
// 只盖窗口那几列（第 41 列起）的第 1..<9 行：框照那几列、那几行，里面拷的行和底下的对齐；挪两行就低两行；撤掉就没了
const where = () => page(`(() => {
  const at = (e) => { const b = e.getBoundingClientRect(); return [b.left, b.top].map((v) => Math.round(v * 8) / 8); };
  const screen = document.querySelector('.xterm-screen');
  const real = screen.querySelector('.xterm-rows').children;
  const veil = screen.lastElementChild;
  const strip = veil.querySelector('.xterm-rows');
  if (!strip) return null;
  const b = veil.getBoundingClientRect(), s = screen.getBoundingClientRect(), w = s.width / 60;
  const copy = strip.firstElementChild.children;
  return { cols: [(b.left - s.left) / w, (b.right - s.left) / w].map((v) => Math.round(v * 100) / 100),
    top: at(veil)[1] === at(real[1])[1], tall: Math.round(b.height - (at(real[9])[1] - at(real[1])[1])), text: copy[3].textContent.trimEnd(),
    row: [0, 1, 2].map((d) => JSON.stringify(at(copy[0])) === JSON.stringify(at(real[1 + d]))) };
})()`);
await tell('g{"r":[1,9],"c":[41,60],"d":[],"p":[[0,' + f.id + ',1,9,0]]}', 'y 0');
await sleep(100);
same('只盖几列的那一层', await where(), { cols: [41, 60], top: true, tall: 0, text: '│ t │ 对话 4' + ' '.repeat(28) + '│finding 4', row: [true, false, false] });
await tell('y 2');
await sleep(100);
same('挪了两行', (await where()).row, [false, false, true]);
await tell('u', 'r0');
await sleep(100);
same('撤掉了', await where(), null);

const errors = (await page('window.said')).filter((s) => s.startsWith('e')).map((s) => s.slice(1));
console.log(JSON.stringify({ ok: true, at, wrong, errors, lines }));
process.exit(0);
