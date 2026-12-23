// 在 iPhone 上登录账号的脚本（cli/src/cmd/login/ios_script.js：cca 经 swipt 操控手机时跑的那一份）在 Node 里对着一台假手机跑。
// tests/ios_kit.rs 的 login_script 起它，也可以自己跑：node tests/ios_script.mjs [脚本]。这里不判断对错：每种情形走完，把脚本报的结果、
// 手机最后的样子（有没有锁屏、剪贴板里剩了什么、Safari 的菜单有没有关上）、请求打开了几次 App、读了几次屏幕、点错滑错了几次（读完
// 屏幕马上锁屏、按 Home 键、打开 App，多要了一封信也算）、用了几秒交回去（一段 JSON）。
// - 页面、菜单照真的写：2026-12-23 在四台 iPhone SE、iOS 27 上从登录页走到授权、拿回授权码，看到审核的、没有套餐的那一页，会让脚本走错的
//   地方都在（claude_mail 照头一次走完的那样）。「Sign in again」照 Swipt 的说明（cca-login 那个 skill），没有亲眼见过；OpenAI、Google 的
//   页面、Gmail 只有登录要走的那几样，也没有见过，要点的按钮放在屏幕下面
// - Safari 的工具栏浮在网页上，它上面 16 点以内点下去也归它，网页收不到（模拟器里 iOS 27.2 上量的：SE 上 568 点得到，572 没反应）；
//   网页滑过以后它缩成一小条，只剩网站的名字，点一下才展开。网页在屏幕外的那些，读屏幕时根本没有，不像「邮件」里还标着 offScreen，
//   被键盘盖住的也没有
// - 打开 App、读屏幕没成时照 swipt 的样子（它的 internal/device/phone_act.go、ax.go）：打开最多等 3.5 秒，手机还没答复、或者 App 还没到
//   前台，都报没打开；读屏幕没有答复就报错，再读是脚本的事。时间是假的：脚本说等多久，表就走多久；读一次屏幕、点一下、打开 App、
//   打开网址各花多久照那台 SE 上量到的
import { readFileSync } from 'node:fs';

const script = readFileSync(process.argv[2] ?? new URL('../cli/src/cmd/login/ios_script.js', import.meta.url), 'utf8');
const AsyncFunction = (async () => {}).constructor;
const never = Infinity;
const LIMIT = 3500;
const READ = 700;
const TAP = 150;
const LOAD = 6000;
const MINUTE = 60000;
const HOME = 'com.apple.springboard';
const SAFARI = 'com.apple.mobilesafari';
const MAIL = 'com.apple.mobilemail';
const MAGIC = 'https://claude.ai/magic-link#';
const MARK = String.fromCodePoint(0x200e); // Safari 写在网站名字前面的，看不见
const NBSP = String.fromCodePoint(0xa0); // 不换行的空格

const noAnswer = (app) => `apps: launch ${app}: com.apple.coredevice.feature.launchapplication: context deadline exceeded`;
const nothing = { takes: 1000, error: 'accessibility: the device answered nothing: snapshot the application' };

// 登录：open 是 Safari 停在哪一页，first 是打开登录网址先看到哪一页，then 是填对了验证码以后哪一页，as 是授权页上写着登录的是谁，
// mail 是「邮件」停在哪一页，mailed 是要的那封信几时已经到了，blank 是信打开几次正文都没出来，code 是信里给的（要另开标签页看到的）
// 那 6 位数字。cookies 是有一条问 cookie 的盖在网页上，banner 是网页来了多久以后 Safari 在最上面加一条「Claude App」、把网页往下推，
// direct 是填验证码的那一格直接在「Check your email」上（不然要先点一个按钮），empty 是邮箱没有替人填好，sending 是点了「Continue with
// email」转多久，deaf 是哪几个按钮头一下点了没反应（icon 是主屏幕上 Safari 的图标），bare 是主屏幕上没有那个图标，height 是屏幕多高（不写
// 就是 SE 的 667）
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
const agy = {
  tool: 'agy',
  email: 'alice@example.com',
  url: 'https://accounts.google.com/o/oauth2/auth?state=st',
  back: 'https://antigravity.google/oauth-callback?code=good&state=st',
  first: 'accounts',
};
// 要收验证码的三种。Claude 的信里是一个链接，另开一个标签页打开它才看得到那 6 位数字
const byMail = {
  claude_mail: { ...claude, first: 'again', mail: 'letter', cookies: true, banner: 7000, direct: true },
  codex_mail: { ...codex, mail: 'mailboxes', blank: 1 },
  codex_gmail: { ...codex, email: 'alice@example.com' },
};

// 每次打开 App 手机怎么反应：几毫秒以后到前台、几毫秒以后答复（次数用完了照最后一次）
const fast = { front: 900, answer: 1200 };
const late = { front: 1000, answer: never }; // App 开了，答复没来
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
  late_answer: { launch: [late] },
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
  collect: { phase: 'collect', login: { ...claude, open: 'back' }, launch: [late] },
  collect_mail: { phase: 'collect', login: { ...claude, open: 'sent', mailed: -5 * MINUTE, banner: 0 } },
  // 走到哪一页
  // 打开 Safari 头一次请求没用，再来一次才打开；「Claude App」那一条等点过了「Continue with email」才来，把填验证码的那一格推到屏幕外
  slow_phone: { login: { ...byMail.claude_mail, banner: 12000 }, launch: [lost, late, fast] },
  // 上一次没登录成，Safari 还停在那时的页面上：没有套餐的那一页；填验证码的那一页，键盘开着
  old_plan: { login: { ...claude, open: 'plan' } },
  old_code: { login: { ...claude, open: 'code' } },
  agy: { login: agy },
  agy_typed: { login: { ...agy, first: 'identifier' } },
  deaf: { login: { ...claude, first: 'signin', empty: true, deaf: ['email', 'code'] } },
  loopback: { login: { ...claude, back: 'http://127.0.0.1:54545/callback?code=good&state=st', deaf: ['authorize'] } },
  // 要点的两个按钮换了说法；转得久，还在转就又点一次的话，会再发一封信，前一封的链接不能用了
  other_words: { login: { ...claude, first: 'signin', empty: true, words: ['Email me a link', 'Check the code'], sending: 20000 } },
  no_link: { login: { ...claude, first: 'signin', code: undefined } }, // 信里没有链接
  half_written: { login: { ...claude, first: 'signin', mail: 'draft' } }, // 「邮件」停在写了一半的信上，退不回列表
  held: { login: { ...claude, first: 'signin', then: 'held' } }, // 账号在审核
  no_plan: { login: { ...claude, first: 'signin', then: 'plan' } }, // 没有带 Claude Code 的套餐
  other_account: { login: { ...claude, as: 'bob@example.com', banner: 0, height: 874 } }, // 授权的按钮看得到，写着登录的是谁的那一行还在屏幕外
  other_no_plan: { login: { ...claude, first: 'plan', as: 'bob@example.com', banner: 0 } }, // 写着登录的是谁的那一行也被推到了屏幕外
  strange_page: { login: { ...claude, first: 'google' } },
};

async function run({ login = claude, phase = 'start', launch = [fast], read = () => null }) {
  let now = 0;
  let [locked, lit] = [true, false];
  let front = HOME;
  let coming = null; // 正在打开的：{ app, at }
  let [opened, reads, missed, looked, asked, deaf] = [0, 0, 0, 0, 0, 0]; // looked：上一次读屏幕、解锁是几时；asked：要过几封信；deaf：到几时为止请求打开 App 没用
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

  // Safari：标签页（scroll 是滚下去多少，folded 是工具栏缩起来了，since 是这一页几时来的）、开着的菜单（地址栏上长按出来的 bar、「Tabs」上的
  // tabs；点开地址栏是 address）、键盘开没开（开着就看不到下面那一排）、cookie 那一条还在不在
  const newTab = (page = 'start') => ({ page, typed: '', scroll: 0, folded: false, since: now });
  const tabs = [newTab(login.open)];
  const tab = () => tabs.at(-1);
  let [menu, typing, cookies, first] = ['', false, login.cookies, login.first];
  const tapped = new Set();
  const heard = (button) => !login.deaf?.includes(button) || tapped.has(button) || !tapped.add(button);
  const turn = (page) => {
    tabs[tabs.length - 1] = newTab(page);
    typing = isClaude && page === 'code';
  };
  // 同一页里换了内容：滚到哪、工具栏的样子都不变
  const swap = (page) => {
    Object.assign(tab(), { page, typed: '', sending: undefined });
    typing = isClaude && page === 'code';
  };
  // 打开网址：新的一页要等一会儿才来，这以前屏幕上还是原来那一页
  const visit = (url) => {
    const mine = letters.find((l) => l.code && url === MAGIC + l.code);
    const page = url === login.url ? first : mine ? 'link' : 'start';
    tab().next = { ...newTab(page), code: mine?.code, at: now + LOAD, since: now + LOAD };
  };
  const send = () => {
    if (!heard('email')) return;
    missed += asked++ > 0 || (!!login.empty && tab().typed !== login.email);
    ask(now + 20000);
    tab().sending = now + (login.sending ?? 5000);
  };
  const verify = () => tab().typed === login.code && turn((first = login.then)); // 浏览器登录好了，再打开登录网址就是这一页

  // 网页上的东西，连同点它、长按它会怎样。位置是没往下滑、上面没有「Claude App」那一条时的
  const el = (label, at, tap, more) => ({ role: 'button', label, point: [].concat(at).length === 1 ? [188, at] : at, tap, ...more });
  const head = (label, y = 165) => el(label, y, null, { role: 'heading' });
  const text = (label, y) => el(label, y, null, { role: 'text' });
  const field = (label, y, value) => el(label, y, focus, { role: 'textField', value });
  // 键盘一开，正在填的那一格要是被盖住了，自己滚到上面来：填邮箱的时候，下面的按钮还盖着。keys 是键盘上面那一条（「Done」）的上沿
  const keys = 351;
  const focus = () => {
    typing = true;
    const y = pages[tab().page]().find((e) => e.role === 'textField').point[1] + shift();
    if (y - tab().scroll > keys) tab().scroll = y - (tab().page === 'signin' ? 294 : 172);
  };
  const [emailButton, codeButton] = login.words ?? ['Continue with email', 'Verify email address'];
  const pages = {
    start: () => [],
    back: () => (login.tool === 'agy' ? [head('Return to your terminal')] : [text('Can’t Open Page', 120), text(`Safari can’t open the page because it couldn’t connect to the${NBSP}server.`, 165)]),
    again: () => [head('Sign in again to continue'), el('Sign in again', 300, () => turn('signin'))],
    signin: () => [
      head('Sign in'),
      el('Continue with Google', 319, () => turn('google')),
      el('Continue with Apple', 372, () => turn('google')),
      field('Email', 439, login.empty ? tab().typed : login.email),
      tab().sending ? text('Loading…', 512) : el(emailButton, 512, send),
      text('By continuing, you acknowledge Anthropic’s Privacy Policy.', 570),
    ],
    google: () => [head('Choose an account'), el('Use another account', 400)],
    sent: () =>
      login.direct
        ? [head('Check your email', 313), el('Try sending again', [210, 424]), field('Enter verification code', 560, tab().typed), el(codeButton, 632, verify)]
        : [head('Check your email'), el('Enter verification code', 514, () => heard('code') && swap('code')), el('Resend email', 566)],
    link: () => [
      head('Use verification code to continue'),
      text(tab().code, 442),
      el('Copy code', [96, 547]),
      el('Sign in here instead', [260, 547], () => turn('again'), { role: 'link' }),
    ],
    consent: () => [
      head('Claude Code would like to connect to your Claude chat account', 95),
      ...['Access your Claude Code sessions', 'Use and manage your connectors', 'Upload files on your behalf'].map((s, i) => text(s, 335 + 36 * i)),
      el('Authorize', 645, () => heard('authorize') && turn('back')),
      el('Decline', 693, () => turn('start')),
      text(`Signed in as ${login.as}`, 780),
    ],
    held: () => [
      head('We got your request'),
      text('We’ll email you after we review your account. Until then, you won’t be able to use Claude.', 302),
      text('We’re reviewing your account', 447),
    ],
    plan: () => [
      head('Choose a plan to use Claude Code'),
      text('Claude Code is included in Pro, Max, and Ultra. After you pay, you’ll come back to this page to finish signing in.', 286),
      el('See plans', 376, null, { role: 'link' }),
      text(`Signed in as ${login.as}`, 551),
      el('Switch account', 575, null, { role: 'link' }),
    ],
    email: () => [head('Welcome back'), field('Email address', 300, tab().typed)],
    code: () =>
      isClaude
        ? [el('Try sending again', [210, 31]), field('Enter verification code', 161, tab().typed), el(codeButton, 234, verify)]
        : [head('Check your inbox'), field('Verification code', 300, tab().typed)],
    allow: () => [head('Sign in to Codex'), el('Continue', 645, () => turn('back'))],
    // Google 的，用中文的手机：一页很长，每一行都很短
    accounts: () => [head('选择账号'), el(`Alice ${login.email}`, 300, () => turn('grant'))],
    identifier: () => [head('登录'), field('电子邮件地址或电话号码', 300, tab().typed), el('下一步', 420, () => tab().typed === login.email && turn('grant'))],
    grant: () => [
      head('“Antigravity”想要访问您的 Google 账号'),
      ...['邮件', '日历', '通讯录', '云端硬盘', '相册', '任务', '备忘录', '云项目'].map((s, i) => text(`查看您的${s}`, 335 + 100 * i)),
      el('允许', 1250, () => turn('back')),
    ],
  };
  const shift = () => (now - tab().since >= login.banner ? 68 : 0);
  const taller = (login.height ?? 667) - 667;
  const most = () => Math.max(0, Math.max(0, ...pages[tab().page]().map((e) => e.point[1])) + shift() + 40 - 569 - taller);
  // 网页露在屏幕上的那些；太靠近工具栏的点了没反应
  const onScreen = () => {
    const bar = (tab().folded ? 621 : 585) + taller;
    const page = pages[tab().page]().map((e) => ({ ...e, point: [e.point[0], e.point[1] + shift() - tab().scroll] }));
    const seen = page.filter((e) => e.point[1] > 20 && e.point[1] - 20 < bar).map((e) => (e.point[1] < bar - 16 ? e : { ...e, tap: null }));
    if (!cookies || !['signin', 'consent'].includes(tab().page)) return seen;
    return [head('Cookie settings', 380), el('Customize', 420), el('Reject', 466, () => (cookies = false)), el('Accept', 512), ...seen];
  };
  const inSafari = () => {
    if (tab().next?.at <= now) [tabs[tabs.length - 1], typing] = [tab().next, false];
    if (tab().sending <= now) swap(isClaude ? 'sent' : 'code');
    const page = onScreen();
    const done = () => ((typing = false), (tab().scroll = Math.min(tab().scroll, most())));
    if (typing) return [...page.filter((e) => e.point[1] < keys), el('Done', [334, keys + 22], done)];
    // 地址栏平时只写着哪个网站，点开了才是整个地址，不带 http://
    const url = new URL(tab().page === 'back' ? login.back : login.url);
    if (menu === 'address') {
      const typed = { role: 'textField', identifier: 'URL', value: url.href.slice(url.origin.indexOf(url.host)) };
      return [...page, el('Address', [143, 402], null, typed), el('Close', [343, 402], () => (menu = ''), { identifier: 'CancelBarItemButton' })];
    }
    const site = { role: 'textField', value: MARK + url.hostname, identifier: 'TabBarItemTitle', hold: () => (menu = 'bar') };
    if (tab().folded) return [...page, el('Address', 637 + taller, () => (tab().folded = false), { ...site, role: 'other', hold: null })];
    const y = 609 + taller;
    const bar = [
      el('Back', [58, y], () => turn('start'), { identifier: 'BackButton' }),
      el('Address', y, () => (menu = 'address'), site),
      tab().next ? el('Close', [263, y], null, { identifier: 'StopButton' }) : el('refresh', [263, y], null, { identifier: 'ReloadButton' }),
      el('Tabs', [317, y], null, { identifier: 'TabOverviewButton', hold: () => (menu = 'tabs') }),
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
  const icon = () => (hurry(), heard('icon') && (coming = { app: SAFARI, at: now + 200 }));
  const atHome = () => (login.bare ? [] : [el('Safari', [144, 621 + taller], icon, { role: 'icon' })]);
  const screens = { [HOME]: atHome, [SAFARI]: inSafari, [MAIL]: inMail };
  const shown = () => (locked ? [] : (screens[inFront()] ?? inGmail)());
  const at = ([x, y]) => shown().find((e) => e.point?.[0] === x && e.point[1] === y);
  const look = () => {
    now += READ;
    const fault = read(++reads, now, inFront());
    if (!fault) return shown();
    now += fault.takes;
    throw Object.assign(new Error(fault.error), { name: fault.name ?? 'Error' });
  };
  const press = (does) => ((now += TAP), does ? does() : missed++);
  const hurry = () => void (missed += now - looked < 1500);

  const phone = {
    device: {
      info: async () => ({ name: 'iPhone-1', model: 'iPhone14,6', os: '27.3', screen: { width: 375, height: 667 + taller } }),
      locked: { get: async () => locked },
      displayState: { get: async () => (lit ? 'on' : 'off') },
      foregroundApplication: { get: async () => inFront() },
      unlock: async () => void ([locked, lit, looked] = [false, true, now]),
      pasteboard: async () => clipboard,
      setPasteboard: async (text) => void (clipboard = text),
      launchApplication: async (app) => {
        const given = launch[Math.min(opened++, launch.length - 1)];
        if (locked) throw new Error('the device is locked: unlock it first');
        hurry();
        if (given.error) throw new Error(given.error);
        // 有一次没用，紧接着的也没用：真的手机上，报超时以后隔 4.9 秒再请求还是没用，隔 5.5 秒的成了
        const plan = now < deaf ? lost : given;
        if (now >= deaf && plan.front === never) deaf = now + LIMIT + 5500;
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
      pressPower: async () => (hurry(), sleep()),
      // 屏幕关着时按只点亮它，亮着时回到主屏幕
      pressHome: async () => {
        if (lit) {
          hurry();
          [front, coming] = [HOME, null];
          now += 2100;
        }
        lit = true;
      },
      pressKey: async (key) => {
        if (key !== 'return' || inFront() !== SAFARI) return;
        if (tab().page === 'email' && tab().typed === login.email) send();
        else if (tab().page === 'signin' && typing && login.words && tab().typed === login.email) send(); // 有那个按钮的，要滑下去点它
        else if (tab().page === 'code') verify();
        else if (tab().page === 'identifier' && tab().typed === login.email) turn('grant');
      },
      // 网页要沿着右边往上滑（别处会点着东西；键盘、菜单开着时滑的是它们），到底了再滑，工具栏又展开。信的列表往下拉是去收信
      swipe: async ([x, from], [, to], { durationMs }) => {
        now += durationMs;
        if (inFront() === SAFARI && x > 330 && from > to && !typing && !menu) {
          const y = Math.min(tab().scroll + from - to, most());
          Object.assign(tab(), { folded: y > tab().scroll, scroll: y });
        } else if (inFront() !== SAFARI && mail === 'list' && from < to) fetched = now;
        else missed++;
      },
    },
    accessibility: {
      snapshot: async ({ scope }) => {
        const children = look();
        looked = now;
        const status = ['Return to Mail', `Location tracking in progress, ${clock(now)}`, clock(now), '100%'].map((label) => ({ label }));
        return { app: front, root: { children }, ...(scope === 'screen' && { system: { children: status } }) };
      },
      setText: async (field, text) => (focus(), void (tab().typed = text)),
    },
    screen: {
      find: async () => ((now += READ), null),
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
  // 真的是 180 秒（ios.rs 的 LOGIN_WAIT）：这里紧一些，脚本变慢了看得出来
  const cfg = { phase, tool, email, url, state: 'st', browser: 'safari', timeoutMs: 120000, lockOnDone: true };
  await new AsyncFunction(...Object.keys(phone), `const CFG = ${JSON.stringify(cfg)};\n${script}`)(...Object.values(phone));
  return { ...JSON.parse(said.at(-1).replace('CCA_IOS_RESULT ', '')), locked, clipboard, menu, opened, reads, missed, secs: now / 1000 };
}

const results = {};
for (const [name, given] of Object.entries(cases)) results[name] = await run(given);

// 要验证码的，一路上打开好几次 App、读几十次屏幕：挨个让其中一次没成，记下没登录成的、点错了的（stuck）。从「邮件」回 Safari 是按 Home 键、
// 点它的图标：主屏幕读不出来、没有那个图标、点了没反应，也要回得去
for (const [name, login] of Object.entries(byMail)) {
  const clean = await run({ login });
  const stuck = [];
  const breakOne = async (what, given) => {
    const r = await run({ login, ...given });
    if (r.status !== 'ok' || r.missed) stuck.push(`${what}：${r.error ?? r.detail ?? `点错 ${r.missed} 次`}`);
  };
  for (let k = 1; k <= clean.opened; k++) await breakOne(`第 ${k} 次打开 App`, { launch: [...Array(k - 1).fill(fast), lost, fast] });
  for (let k = 1; k <= clean.reads; k++) await breakOne(`第 ${k} 次读屏幕`, { read: (n) => n === k && nothing });
  await breakOne('读主屏幕', { read: (n, now, app) => app === HOME && nothing });
  await breakOne('主屏幕上没有图标', { login: { ...login, bare: true } });
  await breakOne('点图标', { login: { ...login, deaf: ['icon'] } });
  results[name] = { ...clean, stuck };
}
console.log(JSON.stringify(results));
