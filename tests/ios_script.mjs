// 在 iPhone 上登录账号的脚本（cli/src/cmd/login/ios_script.js：cca 经 swipt 操控手机时跑的那一份）在 Node 里对着一台假手机跑。
// tests/ios_kit.rs 的 login_script 起它，也可以自己跑：node tests/ios_script.mjs [脚本]。这里不判断对错：每种情形走完，把脚本报的结果、
// 手机最后的样子（有没有锁屏、剪贴板里剩了什么）、打开了几次 App、读了几次屏幕、点错滑错了几次、用了几秒交回去（一段 JSON）。
// - 页面、菜单照真的写：2026-12-23 在一台 iPhone SE、iOS 27 上从登录页走到填完信里的验证码、看到审核的那一页，会让脚本走错的地方都在。
//   授权页、「Sign in again」、落到屏幕下面的「Continue with email」照 Swipt 的说明（cca-login 那个 skill），没有亲眼见过；
//   OpenAI 的页面、Gmail 只有登录要走的那几样
// - 打开 App、读屏幕没成时照 swipt 的样子（它的 internal/device/phone_act.go、ax.go）：打开最多等 3.5 秒，手机还没答复、或者 App 还没到
//   前台，都报没打开；读屏幕没有答复就报错，再读是脚本的事。时间是假的：脚本说等多久，表就走多久；读一次屏幕、点一下、打开 App 各花
//   多久照那台 SE 上量到的
import { readFileSync } from 'node:fs';

const script = readFileSync(process.argv[2] ?? new URL('../cli/src/cmd/login/ios_script.js', import.meta.url), 'utf8');
const AsyncFunction = (async () => {}).constructor;
const never = Infinity;
const LIMIT = 3500;
const READ = 700;
const TAP = 150;
const MINUTE = 60000;
const HOME = 'com.apple.springboard';
const SAFARI = 'com.apple.mobilesafari';
const MAIL = 'com.apple.mobilemail';
const MAGIC = 'https://claude.ai/magic-link#';

const noAnswer = (app) => `apps: launch ${app}: com.apple.coredevice.feature.launchapplication: context deadline exceeded`;
const nothing = { takes: 1000, error: 'accessibility: the device answered nothing: snapshot the application' };

// 登录：open 是 Safari 停在哪一页，first 是打开登录网址先看到哪一页，then 是填对了验证码以后哪一页，as 是授权页上写着登录的是谁，
// mail 是「邮件」停在哪一页，mailed 是要的那封信几时已经到了，blank 是信打开几次正文都没出来，code 是信里给的（要另开标签页看到的）
// 那 6 位数字
const claude = {
  tool: 'claude',
  email: 'alice@icloud.com',
  url: 'https://claude.ai/oauth/authorize?state=st',
  back: 'http://localhost:54545/callback?code=good&state=st',
  first: 'consent',
  then: 'consent',
  as: 'alice@icloud.com',
  code: '123456',
};
const codex = {
  tool: 'codex',
  email: 'alice@icloud.com',
  url: 'https://auth.openai.com/oauth/authorize?state=st',
  back: 'http://localhost:1455/auth/callback?code=good&state=st',
  first: 'email',
  then: 'allow',
  code: '123456',
};
// 要收验证码的三种。Claude 的信里是一个链接，另开一个标签页打开它才看得到那 6 位数字
const byMail = {
  claude_mail: { ...claude, first: 'again', mail: 'letter' },
  codex_mail: { ...codex, mail: 'mailboxes', blank: 1 },
  codex_gmail: { ...codex, email: 'alice@example.com' },
};

// 每次打开 App 手机怎么反应：几毫秒以后到前台、几毫秒以后答复（次数用完了照最后一次）
const fast = { front: 900, answer: 1200 };
const lost = { front: never, answer: never };

// swipt 等一个 App 连着 10 秒不答复、再问一次还是不答复，才重启手机上那个服务，之后就读得到了
function silent() {
  let since, restarted;
  return (n, now) => {
    if (restarted) return null;
    restarted = now - (since ??= now) >= 10000;
    return nothing;
  };
}

const cases = {
  in_time: {},
  late_answer: { launch: [{ front: 1000, answer: never }] }, // App 开了，答复没来
  slow_start: { launch: [{ front: 5000, answer: 100 }] }, // 冷启动慢，过了 3.5 秒才到前台
  lost_once: { launch: [lost, fast] },
  fell_asleep: { launch: [{ ...lost, sleeps: true }, fast] }, // 没打开，手机还自己锁了屏
  never: { launch: [lost] },
  missing: { launch: [{ error: `no app with the bundle ID "${SAFARI}" is listed: ${noAnswer(SAFARI)}` }] },
  gone: { launch: [{ error: 'the device is not connected' }] },
  // 读屏幕：第几次读、几时读的读不到，等了多久、说什么
  still_starting: { read: (n, now) => now < 8000 && nothing },
  restarted: {
    read: (n) =>
      n === 1 && {
        takes: 8000,
        name: 'UnavailableError',
        error: "the device's accessibility service stopped answering: no answer to deviceAPIVersion within 7s; it was restarted, and the elements read before are gone; read the screen again",
      },
  },
  silent: { read: silent() },
  unreadable: { read: () => nothing },
  unplugged: { read: () => ({ takes: 10000, name: 'UnavailableError', error: 'the device is not connected: the connection dropped during accessibility.snapshot' }) },
  old_swipt: { read: () => ({ takes: 0, name: 'TypeError', error: 'scope must be frontApp or fullScreen' }) },
  // 人在手机上过了那一关，回来接着走：已经授权完了；信 5 分钟前就到了
  collect: { phase: 'collect', login: { ...claude, open: 'back' }, launch: [{ front: 1000, answer: never }] },
  collect_mail: { phase: 'collect', login: { ...claude, open: 'sent', mailed: -5 * MINUTE } },
  // 走到哪一页
  slow_phone: { login: byMail.claude_mail, launch: [{ front: 14000, answer: never }] }, // 那台 SE 切回 Safari 就要 14 秒，这里每次都这样
  other_words: { login: { ...claude, first: 'signin', words: ['Email me a link', 'Check the code'] } }, // 要点的两个按钮换了说法
  no_link: { login: { ...claude, first: 'signin', code: undefined } }, // 信里没有链接
  half_written: { login: { ...claude, first: 'signin', mail: 'draft' } }, // 「邮件」停在写了一半的信上，退不回列表
  held: { login: { ...claude, first: 'signin', then: 'held' } }, // 账号在审核
  other_account: { login: { ...claude, as: 'bob@example.com' } },
  strange_page: { login: { ...claude, first: 'google' } },
};

async function run({ login = claude, phase = 'start', launch = [fast], read = () => null }) {
  let now = 0;
  let [locked, lit] = [true, false];
  let front = HOME;
  let coming = null; // 正在打开的：{ app, at }
  let [opened, reads, missed] = [0, 0, 0];
  let clipboard = '';
  const said = [];
  const isClaude = login.tool === 'claude';

  const inFront = () => {
    if (coming && now >= coming.at) {
      [front, coming] = [coming.app, null];
      if (front === SAFARI) typing = isClaude && tab().page === 'code';
      else fetched = now;
    }
    return front;
  };
  const sleep = () => ([locked, lit] = [true, false]);

  // 信，新的在上面，at 是几时到的，打开、下拉的时候才收下来（fetched）。昨天、2 分钟前各有一封登录用的；要来的过 20 秒才到，后面还跟着
  // 一封说别的
  const clock = (at) => {
    const minutes = 23 * 60 + 10 + Math.floor(at / MINUTE);
    return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
  };
  const about = isClaude
    ? 'Anthropic, Your secure link to Claude is here | 2026-12-22 23:15:19, TIME, Updates, Sign in to Claude Click the button below'
    : 'OpenAI, Your temporary ChatGPT login code, TIME, Enter this temporary verification code to continue';
  const letters = login.mailed
    ? []
    : [
        { at: -2 * MINUTE, code: '111111', about },
        { at: -1500 * MINUTE, code: '222222', about: about.replace('TIME', 'Yesterday') },
      ];
  const other = `${isClaude ? 'Anthropic' : 'OpenAI'}, About your account, TIME, Updates, Hello`;
  const ask = (at) => letters.unshift({ at: at + 1000, about: other }, { at, code: login.code, about });
  if (login.mailed) ask(login.mailed);
  let fetched = 0;
  const arrived = () => letters.filter((l) => l.at <= fetched);
  let mail = login.mail === 'letter' ? letters[0] : (login.mail ?? 'list');

  // Safari：标签页、开着的菜单（地址栏上长按出来的 bar、「Tabs」上的 tabs）、键盘开没开（开着就看不到下面那一排）
  const newTab = (page = 'start') => ({ page, typed: '', scrolled: false });
  const tabs = [newTab(login.open)];
  const tab = () => tabs.at(-1);
  let [menu, typing] = ['', false];
  const turn = (page) => {
    tabs[tabs.length - 1] = newTab(page);
    typing = isClaude && page === 'code';
  };
  const visit = (url) => {
    const mine = letters.find((l) => l.code && url === MAGIC + l.code);
    turn(url === login.url ? login.first : mine ? 'link' : 'start');
    tab().code = mine?.code;
  };
  const send = () => (ask(now + 20000), turn(isClaude ? 'sent' : 'code'));
  const verify = () => tab().typed === login.code && turn(login.then);

  // 屏幕上的东西，连同点它、长按它会怎样。below：在屏幕下面，往下滑才看得到
  const el = (label, at, tap, more) => ({ role: 'button', label, point: [].concat(at).length === 1 ? [188, at] : at, tap, ...more });
  const head = (label) => el(label, 165, null, { role: 'heading' });
  const text = (label, y) => el(label, y, null, { role: 'text' });
  const field = (label, y, value) => el(label, y, () => (typing = true), { role: 'textField', value });
  const below = (e) => (tab().scrolled ? e : { ...e, point: undefined, offScreen: true });
  const [emailButton, codeButton] = login.words ?? ['Continue with email', 'Verify email address'];
  const pages = {
    start: () => [],
    back: () => [],
    again: () => [head('Sign in again to continue'), el('Sign in again', 300, () => turn('signin'))],
    signin: () => [
      head('Sign in'),
      el('Continue with Google', 319, () => turn('google')),
      el('Continue with Apple', 372, () => turn('google')),
      field('Email', 439, login.email),
      below(el(emailButton, 512, send)),
    ],
    google: () => [head('Choose an account'), el('Use another account', 400)],
    sent: () => [head('Check your email'), el('Enter verification code', 300, () => turn('code')), el('Resend email', 350)],
    link: () => [
      head('Use verification code to continue'),
      text(tab().code, 442),
      el('Copy code', [96, 547]),
      el('Sign in here instead', [260, 547], () => turn('again'), { role: 'link' }),
    ],
    consent: () => [
      head('Claude Code would like to connect to your Claude chat account'),
      below(el('Authorize', 400, () => turn('back'))),
      below(text(`Signed in as ${login.as}`, 480)),
    ],
    held: () => [
      head('We got your request'),
      text('We’ll email you after we review your account. Until then, you won’t be able to use Claude.', 302),
      text('We’re reviewing your account', 447),
    ],
    email: () => [head('Welcome back'), field('Email address', 300, tab().typed)],
    code: () =>
      isClaude
        ? [el('Try sending again', [210, 31]), field('Enter verification code', 161, tab().typed), el(codeButton, 234, verify)]
        : [head('Check your inbox'), field('Verification code', 300, tab().typed)],
    allow: () => [head('Sign in to Codex'), el('Continue', 400, () => turn('back'))],
  };
  const inSafari = () => {
    const page = pages[tab().page]();
    if (typing) return [...page, el('Done', [334, 398], () => (typing = false))];
    const address = tab().page === 'back' ? login.back : 'claude.ai';
    const bar = [
      el('Back', [58, 609], () => turn('start'), { identifier: 'BackButton' }),
      el('Address', [188, 609], null, { role: 'textField', value: address, hold: () => (menu = 'bar') }),
      el('Tabs', [317, 609], null, { identifier: 'TabOverviewButton', hold: () => (menu = 'tabs') }),
    ];
    const item = (label, y, does) => el(label, y, () => (does(), (menu = '')));
    const closeAll = item('Close All 38 Tabs', 300, () => tabs.splice(0, tabs.length, newTab()));
    const close = (label) => item(label, 340, () => tabs.pop());
    if (menu === 'bar') return [...bar, item('Paste and Go', 260, () => visit(clipboard)), closeAll, close('Close Tab')];
    const open = item('New Tab', 420, () => tabs.push(newTab()));
    if (menu === 'tabs') return [...bar, closeAll, close('Close This Tab'), el('New Private Tab', 380), open];
    return [...page, ...bar];
  };
  const inMail = () => {
    const list = (identifier) => el(undefined, 334, null, { role: 'collectionView', identifier });
    const cell = (label, y, tap, identifier) => el(label, y, tap, { role: 'cell', identifier });
    const back = (label, page) => el(label, [38, 42], () => (mail = page), { identifier: 'BackButton' });
    const bar = el('Vertical scroll bar', 135, null, { role: 'slider', value: '0%' });
    if (mail === 'draft') return [head('New Message'), el('Cancel', [38, 42])];
    if (mail === 'mailboxes') return [list('Mail.mailboxList'), head('Mailboxes'), cell('Inbox', 236, () => (mail = 'list'))];
    if (mail === 'list') {
      const rows = arrived().map((l, i) => {
        const label = (l.read ? '' : 'Unread, ') + l.about.replace('TIME', clock(l.at));
        return cell(label, 368 + 101 * i, () => ((mail = l), (l.read = (l.read ?? 0) + 1), (l.loaded = now + 3000)));
      });
      return [list('Mail.messageList'), bar, back('Back', 'mailboxes'), cell(undefined, 236), ...rows];
    }
    const page = [cell(undefined, 328, null, 'Mail.conversationView.Message'), bar, back('Inbox iCloud, 2 unread messages', 'list')];
    if (!mail.code || now < mail.loaded || mail.read <= login.blank) return page;
    const button = { role: 'link', label: 'Sign in', url: MAGIC + mail.code, offScreen: true };
    return [...page, isClaude ? button : text(`Enter this code: ${mail.code}`, 569)];
  };
  // Gmail 是认截图上的字。只放要来的那一封：旧的、别的信，脚本在这里还不管
  const inGmail = () => {
    if (mail !== 'list') return [text(`Enter this code: ${mail.code}`, 300)];
    return arrived()
      .filter((l) => l.at > 0 && l.code)
      .map((l) => el(l.about, 200, () => (mail = l)));
  };
  const screens = { [HOME]: () => [], [SAFARI]: inSafari, [MAIL]: inMail };
  const shown = () => (locked ? [] : (screens[inFront()] ?? inGmail)());
  const at = ([x, y]) => shown().find((e) => e.point?.[0] === x && e.point[1] === y);
  const look = () => {
    now += READ;
    const fault = read(++reads, now);
    if (!fault) return shown();
    now += fault.takes;
    throw Object.assign(new Error(fault.error), { name: fault.name ?? 'Error' });
  };
  const press = (does) => ((now += TAP), does ? does() : missed++);

  const phone = {
    device: {
      info: async () => ({ name: 'iPhone-1', model: 'iPhone14,6', os: '27.3', screen: { width: 375, height: 667 } }),
      locked: { get: async () => locked },
      displayState: { get: async () => (lit ? 'on' : 'off') },
      foregroundApplication: { get: async () => inFront() },
      unlock: async () => void ([locked, lit] = [false, true]),
      pasteboard: async () => clipboard,
      setPasteboard: async (text) => void (clipboard = text),
      launchApplication: async (app) => {
        const plan = launch[Math.min(opened++, launch.length - 1)];
        if (locked) throw new Error('the device is locked: unlock it first');
        if (plan.error) throw new Error(plan.error);
        const [asked, there] = [now, now + plan.front];
        if (coming?.app !== app || there < coming.at) coming = { app, at: there }; // 还没生效的，再说一遍也不会更晚
        now = asked + Math.min(plan.answer, LIMIT);
        if (plan.sleeps) sleep();
        if (plan.answer > LIMIT) throw new Error(noAnswer(app));
        now = Math.max(now, Math.min(there, asked + LIMIT));
        if (inFront() !== app) throw new Error(`check the result: ${app} launched, but ${front} is still in front after 3.5s`);
      },
    },
    input: {
      tap: async (point) => void press(at(point)?.tap),
      touch: async ([[point]]) => void press(at(point)?.hold),
      pressPower: async () => void sleep(),
      pressHome: async () => void (lit = true),
      pressKey: async (key) => {
        if (key !== 'return' || inFront() !== SAFARI) return;
        if (tab().page === 'email' && tab().typed === login.email) send();
        else if (tab().page === 'signin' && typing && login.words) send(); // 有那个按钮的，要滑下去点它
        else if (tab().page === 'code') verify();
      },
      // 网页要沿着右边往上滑（别处会点着东西），信的列表往下拉是去收信
      swipe: async ([x, from], [, to]) => {
        if (inFront() === SAFARI && x > 330 && from > to) tab().scrolled = true;
        else if (inFront() !== SAFARI && mail === 'list' && from < to) fetched = now;
        else missed++;
      },
    },
    accessibility: {
      snapshot: async ({ scope }) => {
        const children = look();
        const status = ['Return to Mail', `Location tracking in progress, ${clock(now)}`, clock(now), '100%'].map((label) => ({ label }));
        return { app: front, root: { children }, ...(scope === 'screen' && { system: { children: status } }) };
      },
      setText: async (field, text) => void (tab().typed = text),
    },
    screen: {
      find: async () => null,
      screenshot: async () => ({
        recognizeText: async () => look().flatMap((e) => (e.label && e.point ? [{ text: e.label, center: e.point }] : [])),
      }),
    },
    console: { log: (line) => said.push(line) },
    setTimeout: (done, ms) => {
      now += ms;
      setImmediate(done);
    },
    Date: { now: () => now },
  };
  const { tool, email, url } = login;
  const cfg = { phase, tool, email, url, state: 'st', browser: 'safari', timeoutMs: 120000, lockOnDone: true };
  await new AsyncFunction(...Object.keys(phone), `const CFG = ${JSON.stringify(cfg)};\n${script}`)(...Object.values(phone));
  return { ...JSON.parse(said.at(-1).replace('CCA_IOS_RESULT ', '')), locked, clipboard, opened, reads, missed, secs: now / 1000 };
}

const results = {};
for (const [name, given] of Object.entries(cases)) results[name] = await run(given);

// 要验证码的，一路上打开好几次 App、读几十次屏幕：挨个让其中一次没成，记下没登录成的（stuck）
for (const [name, login] of Object.entries(byMail)) {
  const clean = await run({ login });
  const stuck = [];
  const breakOne = async (what, given) => {
    const r = await run({ login, ...given });
    if (r.status !== 'ok') stuck.push(`${what}：${r.error ?? r.detail}`);
  };
  for (let k = 1; k <= clean.opened; k++) await breakOne(`第 ${k} 次打开 App`, { launch: [...Array(k - 1).fill(fast), lost, fast] });
  for (let k = 1; k <= clean.reads; k++) await breakOne(`第 ${k} 次读屏幕`, { read: (n) => n === k && nothing });
  results[name] = { ...clean, stuck };
}
console.log(JSON.stringify(results));
