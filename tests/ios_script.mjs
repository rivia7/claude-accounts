// 在 iPhone 上登录账号的脚本（cli/src/cmd/login/ 的 ios_script.js、ios_flow.js、ios_step.js：cca 经 swipt 操控手机时跑的）在 Node 里对着一台
// 假手机跑。tests/ios_kit.rs 的 login_script 起它，也可以自己跑：node tests/ios_script.mjs [脚本的目录]。这里不判断对错：每种情形走完，把脚本报的结果、
// 手机最后的样子（有没有锁屏、剪贴板里剩了什么、Safari 的菜单有没有关上）、请求打开了几次 App、读了几次屏幕、点错滑错了几次（读完
// 屏幕马上锁屏、按 Home 键、打开 App、换标签页，多要了一封信也算）、用了几秒交回去（一段 JSON）。
// - 页面、菜单照真的写：2026-12-23 在四台 iPhone SE、iOS 27 上从登录页走到授权、拿回授权码，看到审核的、没有套餐的那一页，会让脚本走错的
//   地方都在（claude_mail 照头一次走完的那样）。「Sign in again」照 Swipt 的说明（cca-login 那个 skill），没有亲眼见过；OpenAI、Google 的
//   页面只有登录要走的那几样，要点的按钮放在屏幕下面。2026-12-24 看清的：Google 问「是不是从 Google 下载的」那一页（native，真的手机上读到的）；
//   Antigravity 登录完的那一页（back、gone；同一天在真的手机上登录成了一次：过四五秒才写出授权码，网址里没有，重新载入就没有了）；Chrome 里网页还没来的
//   那几秒（空的，地址栏已经写着哪个网站）；密码页上 Google 写的字；点了、交上去以后原来那一页还要留几秒，Google 的滚回最上面、写着在载入；用 Apple
//   注册的 ChatGPT 账号，打开登录网址就转给 Apple：地址栏先写着 appleid.apple.com，几秒以后 iOS 盖上自己的一页，前台成了主屏幕、照平常的读法什么
//   都没有。照 Swipt 的说明写的（chatgpt-setup、google-setup 那几个 skill）：转到 Apple 的授权页、要设密码注册的那一页；填密码的时候、交上去以后 iOS
//   盖在 Safari 上问的那两句。别的没有见过
// - Chrome、Gmail 照 2026-12-24 在一台 iPhone SE（iOS 27.3，375×667）上走完的那一次：Chrome 的新标签页、地址栏（没点开是按钮，点开是 textView，
//   直接往里设文字不行，要粘贴）、下面那一排、一直垫在网页底下的标签页列表；粘贴时 iOS 先问一句，过一会儿才出来，答应了才放进去；Gmail 是认图片
//   上的字，信里的按钮长按才有「Copy Link」，放进剪贴板的是网址、不是文字（swipt 读出来是空的），信里写的时间是手机当地的
// - 有的 App（blind）打开了 swipt 也认不出来，一直说前台是主屏幕：Chrome 在两台 iPhone SE 上都是这样
// - Safari 的工具栏浮在网页上，它上面 16 点以内点下去也归它，网页收不到（模拟器里 iOS 27.2 上量的：SE 上 568 点得到，572 没反应）；
//   网页滑过以后它缩成一小条，只剩网站的名字，点一下才展开。网页在屏幕外的那些，读屏幕时根本没有，不像「邮件」里还标着 offScreen，
//   被键盘盖住的也没有
// - 打开 App、读屏幕没成时照 swipt 的样子（它的 internal/device/phone_act.go、ax.go）：打开最多等 3.5 秒，手机还没答复、或者 App 还没到
//   前台，都报没打开；读屏幕没有答复就报错，再读是脚本的事。时间是假的：脚本说等多久，表就走多久；读一次屏幕、点一下、打开 App、
//   打开网址各花多久照那台 SE 上量到的
import { readFileSync } from 'node:fs';

// 和 cca 交给 swipt 的一样：照阶段带上要的那一份，不带只有注释的行、空行、每行开头的缩进（ios.rs 的 swipt_script）
const dir = process.argv[2] ? `${process.argv[2]}/` : new URL('../cli/src/cmd/login/', import.meta.url).pathname;
const asSent = (js) => js.replace(/^\s+/gm, '').replace(/^\/\/.*\n/gm, '');
const [shared, flow, step] = ['script', 'flow', 'step'].map((n) => asSent(readFileSync(`${dir}ios_${n}.js`, 'utf8')));
const scripts = { start: flow + shared, collect: flow + shared, step: step + shared };
const AsyncFunction = (async () => {}).constructor;
const never = Infinity;
const LIMIT = 3500;
const READ = 700;
const TAP = 150;
const LOAD = 6000;
const SLOW = 3000;
const MINUTE = 60000;
const HOME = 'com.apple.springboard';
const SAFARI = 'com.apple.mobilesafari';
const MAIL = 'com.apple.mobilemail';
const CHROME = 'com.google.chrome.ios';
const GMAIL = 'com.google.Gmail';
const NOTES = 'com.apple.mobilenotes';
const START = Date.UTC(2026, 11, 22, 23, 10, 5); // 开始的时候手机上是 23:10，时区是英国的
const MAGIC = 'https://claude.ai/magic-link#';
const MARK = String.fromCodePoint(0x200e); // Safari 写在网站名字前面的，看不见
const NBSP = String.fromCodePoint(0xa0); // 不换行的空格

const noAnswer = (app) => `apps: launch ${app}: com.apple.coredevice.feature.launchapplication: context deadline exceeded`;
const nothing = { takes: 1000, error: 'accessibility: the device answered nothing: snapshot the application' };

// 登录：open 是 Safari 停在哪一页，first 是打开登录网址先看到哪一页，then 是填对了验证码以后哪一页，as 是授权页上写着登录的是谁，
// mail 是「邮件」停在哪一页，mailed 是要的那封信几时已经到了，blank 是信打开几次正文都没出来，code 是信里给的（要另开标签页看到的）
// 那 6 位数字。cookies 是有一条问 cookie 的盖在网页上，banner 是网页来了多久以后 Safari 在最上面加一条「Claude App」、把网页往下推，
// direct 是填验证码的那一格直接在「Check your email」上（不然要先点一个按钮），empty 是邮箱没有替人填好，sending 是点了「Continue with
// email」转多久，deaf 是哪几个按钮头一下点了没反应（icon 是主屏幕上 Safari 的图标，letter 是列表里的信），bare 是主屏幕上没有那个图标，height 是
// 屏幕多高（不写就是 SE 的 667）。via 是 Google 的（OpenAI 填了邮箱以后的）还要走哪几页，走完就授权了；password 是 cca 知道的密码（只该填在那家自己的
// 网站上），one_time 是 OpenAI 的密码页上还能要一封信，absent 是 Google 列出来的账号很多、没有要登录的那一个，split 是网页上的授权码折成两行、读出来是两截，头一行几个字。
// chrome 是用 Chrome 登录，写着原来开着哪几页（现在看着的是头一页）；blind 是 swipt 认不出来的哪几个，promo 是 Chrome 自己先要说的
// 那几句，question 是打开它以后系统先问一句（QUESTIONS）；recent 是要信以前、同一分钟里还来过一封登录用的，chatty 是要的那一封来以前先来一封说别的。
// no_url 是 swipt 不会带着网址打开 App，paste 是粘贴怎么不顺（数字是头几次按了没反应，'never' 是设置里不许它粘贴，'slow' 是过 1.6 秒才问；Safari 的菜单里也没有「Paste and Go」），blank_first 是头几次打开网址都没打开，
// wrapped 是「Copy Link」给的是文字、外面包着一层 Google 的网址，uncopied 是它什么都没给，one_tab 是没有「New tab」，zone 是手机的时区（UTC 加几小时）。
// at 是一开始前台是哪个 App（不写是主屏幕），sheet 是登录页来了以后浏览器自己问的一句，asks 是一开始就盖着的系统的一句（都写在 QUESTIONS 里），plain 是
// 问密码的那两句照平常的读法就读得到（'hidden' 是它的按钮没有位置，'shown' 是有）。slow 是交上去、点了以后过多久下一页才来（不写是 SLOW），soon 是一开始正在来的那一页，scrolled 是一开始那一页
// 已经滑下去多少；long 是同意的按钮在多下面，passkey、not_now 是 Google 问要不要通行密钥的那两个按钮在哪；refuses 是 OpenAI 不认信里的那个验证码，
// trait 是同意的那个按钮读出来是「other」，只在 traits 里写着它是按钮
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
  back: 'https://antigravity.google/oauth-callback',
  first: 'accounts',
  via: ['native'],
};
const CODE = `4/0${'AbCdEfGhIjKlMnOpQrStUvWxYz_0123456789-'.repeat(2).slice(0, 65)}-good`; // Google 给的授权码是这个样子，73 个字
const OLD_CODE = `4/0${'ZyXwVuTsRqPoNmLkJiHgFeDcBa-9876543210_'.repeat(2).slice(0, 66)}-old`;
const GOOGLE = ['accounts', 'chooser', 'identifier', 'secret', 'passkey', 'native', 'grant', 'share', 'verify'];
// 要收验证码的四种。Claude 的信里是一个链接，另开一个标签页打开它才看得到那 6 位数字。不是 iCloud 的邮箱用 Chrome 和 Gmail
const byGmail = { email: 'alice@example.com', chrome: ['start'], blind: [CHROME, GMAIL], zone: -8 };
const byMail = {
  claude_mail: { ...claude, first: 'again', mail: 'letter', cookies: true, banner: 7000, direct: true, recent: true },
  claude_gmail: { ...claude, ...byGmail, as: 'alice@example.com', first: 'signin', chrome: ['back', 'back'], mail: 'letter', recent: true, chatty: true },
  codex_mail: { ...codex, mail: 'mailboxes', blank: 1 },
  codex_gmail: { ...codex, ...byGmail, blind: [CHROME], mail: 'middle' },
};
const inChrome = { ...claude, chrome: ['start'], blind: [CHROME] };
const agyChrome = { ...agy, first: 'chooser', chrome: ['start'], blind: [CHROME] };
// ChatGPT 账号是用 Google 注册的：填了邮箱，OpenAI 交给 Google
const byGoogle = { ...codex, email: 'alice@example.com', via: ['chooser', 'share'] };
const PASSWORD = 'only-for-tests';

// 系统的提问：说什么，哪几个按钮（true 是点它就不问了，false 是不该替人点的）
const QUESTIONS = {
  notify: ['“Chrome” Would Like to Send You Notifications', { Allow: false, 'Don’t Allow': true }],
  battery: ['Low Battery', { Close: true }],
  location: ['“Maps” has been using your location in the background', { 'Change to Only While Using': false, 'Always Allow': false }],
  camera: ['“claude.ai” Would Like to Access the Camera', { Allow: false, 'Don’t Allow': true }],
  passcode: ['Sign in to ChatGPT using your Apple Account.', { close: false, 'Alice Example': false, 'Sign In': false, 'Use a different Apple Account': false }, 'remote'],
  enter: ['Enter iPhone Passcode', { Cancel: false }], // 点了「Sign In」以后（没设触控 ID 的手机）
  wallet: ['Would you like Wallet to remember this credit card?', { 'Add Card': false, 'Not Now': false }, 'remote'],
};
const MAY_PASTE = ['“Chrome” would like to paste from “dtpasteboardd”', { 'Allow Paste': true, 'Don’t Allow Paste': false }];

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
  collect_silent: { phase: 'collect', login: { ...claude, open: 'back' }, read: silent() }, // 手机停在主屏幕，十几秒读不到屏幕
  // 走到哪一页
  // 打开 Safari 头一次请求没用，再来一次才打开；「Claude App」那一条等点过了「Continue with email」才来，把填验证码的那一格推到屏幕外
  slow_phone: { login: { ...byMail.claude_mail, banner: 12000 }, launch: [lost, late, fast] },
  // 上一次没登录成，Safari 还停在那时的页面上：没有套餐的那一页；填验证码的那一页，键盘开着
  old_plan: { login: { ...claude, open: 'plan' } },
  old_code: { login: { ...claude, open: 'code' } },
  agy: { login: { ...agy, via: ['grant'] } },
  agy_typed: { login: { ...agy, first: 'identifier', via: ['grant'] } },
  agy_password: { login: { ...agy, via: ['secret', 'passkey', 'native'], password: PASSWORD } },
  agy_slow: { login: { ...agy, via: ['secret', 'native'], password: PASSWORD, slow: 14000 } }, // 交上去过了 14 秒下一页才来，一直写着「Loading」
  codex_slow: { login: { ...codex, via: ['password'], password: PASSWORD, slow: 8000 } }, // OpenAI 的看不出在转
  agy_no_password: { login: { ...agy, via: ['secret', 'native'] } },
  // 通行密钥那一页的两个按钮在屏幕下面、正好被 Safari 的工具栏挡着，或者「Not now」在「Continue」下面
  agy_passkey_bar: { login: { ...agy, via: ['passkey', 'native'], not_now: [100, 572], passkey: [280, 572] } },
  agy_passkey_under: { login: { ...agy, via: ['passkey', 'native'], not_now: [188, 620], passkey: [188, 540] } },
  // 同意的按钮头一下点了没反应；在很下面；人回来接着走的时候，那一页已经滑下去了
  agy_long: { login: { ...agy, via: ['grant'], long: 2050 } },
  codex_google_deaf: { login: { ...byGoogle, deaf: ['share'] } },
  codex_google_other: { phase: 'collect', login: { ...byGoogle, open: 'share', scrolled: 231, as: 'bob@example.com' } }, // 是给谁的已经滑到上面去了
  agy_verify: { login: { ...agy, via: ['verify'] } },
  agy_unverified: { phase: 'collect', login: { ...agy, open: 'verify' } }, // 人说好了，其实还没有
  agy_other: { login: { ...agy, first: 'native', as: 'bob@example.com' } }, // 浏览器里登录的是别人
  agy_another: { login: { ...agy, first: 'chooser', absent: true } },
  agy_split: { login: { ...agy, split: 40 } },
  agy_reloaded: { phase: 'collect', login: { ...agy, open: 'gone' } }, // 人过了那一关，那一页却重新载入过，授权码没有了
  agy_stale: { login: { ...agy, open: 'back', blank_first: 1 } }, // 还停在上一次登录完的那一页，新的没打开
  agy_stale_split: { login: { ...agy, open: 'back', blank_first: 1, split: 12 } }, // 那一页上的授权码折成了两行
  codex_password: { login: { ...codex, via: ['password'], password: PASSWORD } },
  codex_once: { login: { ...codex, via: ['password'], one_time: true, mail: 'mailboxes' } },
  // 账号是用 Apple 注册的：转到 Apple 的网页，或者 iOS 自己问
  codex_apple: { login: { ...codex, via: ['apple'] } },
  codex_passcode: { login: { ...codex, via: ['passcode'] } },
  codex_apple_once: { login: { ...codex, open: 'elsewhere', first: 'passcode' } }, // 打开登录网址就转过去了
  codex_apple_picture: { login: { ...codex, via: ['passcode'] }, read: (n, now, app, what, scope) => scope === 'frontApp' && nothing }, // 那一页怎么读都读不出来
  codex_apple_host: { login: { ...codex, open: 'elsewhere', first: 'passcode' }, read: (n, now, app, what, scope) => (what === 'picture' || scope === 'frontApp') && nothing }, // 那一页怎么都认不出来，地址栏写过是 Apple 的
  codex_apple_words: { login: { ...codex, via: ['passcode'] }, read: (n, now, app, what) => what === 'picture' && nothing }, // 图认不出字，读得到元素
  codex_apple_there: { phase: 'collect', login: { ...codex, at: SAFARI, open: 'elsewhere', asks: 'passcode' } }, // 人还没确认就接着走了
  codex_apple_half: { phase: 'collect', login: { ...codex, at: SAFARI, open: 'elsewhere', asks: 'enter' } }, // 锁屏密码还没输完就接着走了
  codex_apple_blind: { phase: 'collect', login: { ...codex, at: SAFARI, open: 'elsewhere', asks: 'passcode' }, read: (n, now, app, what, scope) => scope === 'frontApp' && nothing }, // 那时在前台的是什么也读不出来
  codex_apple_closing: { phase: 'collect', login: { ...codex, at: SAFARI, open: 'apple', soon: 'allow', asks: 'passcode', asks_until: 4000 } }, // 刚确认完，那一页过几秒才收起来
  codex_apple_going: { phase: 'collect', login: { ...codex, open: 'apple', soon: 'allow' } }, // 刚确认过，Safari 还停在 Apple 的那一页，正在往回走
  codex_apple_away: { phase: 'collect', login: { ...codex, open: 'elsewhere', first: 'allow' } }, // 那一页没有了，Safari 回到登录以前的那一页
  codex_claude: { phase: 'collect', login: { ...codex, open: 'signin', first: 'allow' } }, // 停在 Claude 的登录页上，那一页也要填邮箱
  codex_asked: { login: { ...codex, via: ['location'] } }, // 系统问了一句要人自己答的
  codex_long: { phase: 'collect', login: { ...codex, open: 'allow', long: 1100, scrolled: 300 } }, // 标题滑到上面去了，按钮还在下面
  codex_covered: { login: { ...codex, via: ['wallet'] } }, // 盖着的不是 Apple 登录的那一页，也不是问密码的
  codex_covered_there: { phase: 'collect', login: { ...codex, at: SAFARI, open: 'elsewhere', asks: 'wallet' } }, // 人说好了，它还盖着
  codex_save: { login: { ...codex, via: ['password'], password: PASSWORD, plain: 'hidden' } }, // 问密码的那两句，照平常的读法就读得到
  codex_save_code: { login: { ...codex, via: ['password', 'code'], mail: 'mailboxes', password: PASSWORD, plain: 'shown' } }, // 它盖着的那一页要信里的验证码
  codex_wrong_code: { login: { ...codex, mail: 'mailboxes', refuses: true } }, // OpenAI 不认那封信里的验证码
  codex_sso: { login: { ...codex, via: ['sso'], password: PASSWORD } },
  codex_sign_up: { login: { ...codex, via: ['sign_up'], password: PASSWORD } }, // OpenAI 没有这个账号
  codex_other: { login: { ...codex, first: 'allow', as: 'bob@example.com' } },
  codex_google: { login: byGoogle },
  codex_google_password: { login: { ...byGoogle, via: ['secret'], password: PASSWORD } }, // Google 要的是它自己的密码
  blank: { login: { ...claude, blank_first: 1 } }, // Safari 是空白的一页，头一次打开网址没有用
  typed: { login: { ...claude, paste: 0 } }, // 长按地址栏的菜单里没有「Paste and Go」：点开地址栏粘贴
  no_paste: { login: { ...claude, paste: 'never' } },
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
  // 在 Chrome 里
  chrome: { login: inChrome },
  chrome_known: { login: { ...inChrome, blind: [] } },
  chrome_tabs: { login: { ...inChrome, chrome: ['back', 'code', 'start'] } },
  chrome_front_new: { login: { ...inChrome, chrome: ['start', 'code'] } }, // 停在新标签页，它不是最后一页
  chrome_scrolled: { login: { ...inChrome, chrome: ['plan', 'start'], scrolled: 60 } },
  chrome_typing: { login: { ...inChrome, chrome: ['code', 'start'] } },
  chrome_promo: { login: { ...inChrome, promo: ['Set Chrome as your default browser', 'Customise new tab page'] } },
  chrome_asks: { login: { ...inChrome, question: 'notify' } },
  chrome_tells: { login: { ...inChrome, question: 'battery' } },
  chrome_stuck: { login: { ...inChrome, question: 'location' } }, // 系统问的这一句要人自己答
  chrome_old_swipt: { login: { ...inChrome, shallow: true, no_url: true } }, // 旧版 swipt 不能只读最上面一层，也不能带着网址打开 App
  chrome_collect: { phase: 'collect', login: { ...inChrome, chrome: ['back'] } },
  chrome_closed: { phase: 'collect', login: { ...inChrome, chrome: ['start', 'back'] } }, // 人在手机上把那一页关了，停在新标签页
  chrome_elsewhere: { phase: 'collect', login: { ...agyChrome, chrome: ['elsewhere', 'start'] } }, // 人换到了别的一页：那一页留着，另开一页
  chrome_url_lost: { login: { ...inChrome, chrome: ['code', 'start'] }, launch: [fast, lost, fast] }, // 带着网址打开它的那一次没有用，还是上次的那一页
  chrome_paste_lost: { login: { ...inChrome, no_url: true, paste: 1 } },
  chrome_paste_slow: { login: { ...inChrome, no_url: true, paste: 'slow' } },
  chrome_no_paste: { login: { ...inChrome, no_url: true, paste: 'never' } },
  chrome_blank: { login: { ...inChrome, blank_first: 2 } },
  chrome_nothing: { login: { ...inChrome, blank_first: never } },
  gmail_text: { login: { ...claude, ...byGmail, as: 'alice@example.com', first: 'signin', wrapped: true, zone: 5.5 } },
  gmail_uncopied: { login: { ...claude, ...byGmail, as: 'alice@example.com', first: 'signin', uncopied: true } }, // 点了「Copy Link」，什么都没复制
  gmail_front_new: { login: { ...claude, ...byGmail, as: 'alice@example.com', first: 'signin', chrome: ['start', 'code'] } },
  gmail_deaf: { login: { ...claude, ...byGmail, as: 'alice@example.com', first: 'signin', deaf: ['letter'] } }, // 信刚到，点它头一下没有打开
  mail_deaf: { login: { ...claude, first: 'signin', deaf: ['letter'] } },
  gmail_one_tab: { login: { ...claude, ...byGmail, as: 'alice@example.com', first: 'signin', one_tab: true } }, // 开不了第二个标签页
  chrome_agy: { login: agyChrome },
  chrome_agy_password: { login: { ...agyChrome, via: ['secret', 'native'], password: PASSWORD } },
  chrome_codex_google: { login: { ...byGoogle, chrome: ['start'], blind: [CHROME] } },
  no_gmail: { login: { ...claude, ...byGmail, as: 'alice@example.com', first: 'signin', without: GMAIL } }, // 没装 Gmail，这个邮箱在「邮件」里
};

function phoneFor({ login = claude, phase = 'start', launch = [fast], read = () => null }) {
  let now = 0;
  let [locked, lit] = [true, false];
  let front = login.at ?? HOME;
  let coming = null; // 正在打开的：{ app, at }
  let [opened, reads, missed, looked, asked, deaf] = [0, 0, 0, 0, 0, 0]; // looked：上一次读屏幕、解锁是几时；asked：要过几封信；deaf：到几时为止请求打开 App 没用
  let clipboard = '';
  const said = [];
  const isClaude = login.tool === 'claude';
  const browser = login.chrome ? CHROME : SAFARI;
  let [promo, question, sheet] = [login.promo ?? [], QUESTIONS[login.asks], QUESTIONS[login.sheet]];

  const inFront = () => {
    if (coming && now >= coming.at) {
      const url = coming.url?.replace(/^googlechrome/, 'http'); // 带着网址打开 Chrome：在新的一页里打开它，停在新标签页的就用那一页
      if (coming.app === CHROME && front !== CHROME) question ??= QUESTIONS[login.question];
      [front, coming] = [coming.app, null];
      if (front === browser) typing = isClaude && tab().page === 'code';
      else fetched = now;
      if (url) {
        if (tab().page !== 'start') addTab();
        [menu, typing] = ['', false];
        visit(url);
      }
    }
    if (front === browser) settle();
    if (now > login.asks_until) question = null;
    return front;
  };
  let [pasting, pastes] = [null, 0]; // 几时问能不能粘贴；按过几次
  const asksPaste = () => pasting !== null && now >= pasting;
  const onTop = () => (inFront(), question?.length || asksPaste() ? HOME : front); // 系统的提问也算它的
  const known = () => (login.blind?.includes(onTop()) ? HOME : onTop()); // swipt 说前台是哪个
  const sleep = () => ([locked, lit] = [true, false]);

  // 信，新的在上面，at 是几时到的，打开、下拉的时候才收下来（fetched）。昨天、2 分钟前各有一封登录用的；要来的过 20 秒才到，后面还跟着
  // 一封说别的
  const stamp = (at) => new Date(START + at + (login.zone ?? 0) * 60 * MINUTE).toISOString().slice(0, 19).replace('T', ' ');
  const clock = (at) => stamp(at).slice(11, 16);
  const about = isClaude
    ? 'Anthropic, Your secure link to Claude is here | SENT, TIME, Updates, Sign in to Claude Click the button below'
    : 'OpenAI, Your temporary ChatGPT login code, TIME, Enter this temporary verification code to continue';
  const letters = login.mailed
    ? []
    : [
        ...(login.recent ? [{ at: -4000, code: '333333', about }] : []),
        { at: -2 * MINUTE, code: '111111', about },
        { at: -1500 * MINUTE, code: '222222', about: about.replace('TIME', 'Yesterday') },
      ];
  const other = `${isClaude ? 'Anthropic' : 'OpenAI'}, About your account, TIME, Updates, Hello`;
  const ask = (at) => letters.unshift({ at: at + 1000, about: other }, { at, code: login.code, about });
  if (login.mailed) ask(login.mailed);
  let fetched = 0;
  const arrived = () => letters.filter((l) => l.at <= fetched);
  let mail = login.mail === 'letter' ? letters[0] : (login.mail ?? 'list');

  // 浏览器：标签页（scroll 是滚下去多少，folded 是工具栏缩起来了，since 是这一页几时来的），cur 是看着的那一页；开着的菜单（Safari 地址栏上长按
  // 出来的 bar、「Tabs」上的 tabs，Chrome 的标签页列表 grid，Gmail 里长按出来的 link；点开地址栏是 address，omnibox 是 Chrome 那一格里的字）、
  // 键盘开没开（开着就看不到下面那一排）、cookie 那一条还在不在
  const newTab = (page = 'start') => ({ page, typed: '', scroll: 0, folded: false, since: now });
  const tabs = (login.chrome ?? [login.open]).map(newTab);
  let [cur, omnibox] = [0, ''];
  const tab = () => tabs[cur];
  if (login.scrolled) Object.assign(tab(), { folded: true, scroll: login.scrolled });
  if (login.soon) tab().next = { ...newTab(login.soon), at: 8000, since: 8000 };
  const addTab = () => (cur = tabs.push(newTab()) - 1);
  const goTo = (does) => (hurry(), does(), (menu = '')); // 换到另一个标签页
  const closeTab = (i) => (tabs.splice(i, 1), (cur = Math.max(0, cur - (i <= cur))));
  let [menu, typing, cookies, first, visits] = ['', false, login.cookies, login.first, 0];
  const tapped = new Set();
  const heard = (button) => !login.deaf?.includes(button) || tapped.has(button) || !tapped.add(button);
  const turn = (page) => {
    tabs[cur] = newTab(page);
    typing = isClaude && page === 'code';
  };
  // 同一页里换了内容：滚到哪、工具栏的样子都不变
  const swap = (page) => {
    Object.assign(tab(), { page, typed: '', sending: undefined });
    typing = isClaude && page === 'code';
  };
  // 打开网址：新的一页要等一会儿才来，这以前屏幕上还是原来那一页
  const visit = (url) => {
    if (visits++ < (login.blank_first ?? 0)) return;
    const mine = letters.find((l) => l.code && url === MAGIC + l.code);
    const page = url === login.url ? first : mine ? 'link' : 'start';
    const at = now + LOAD + (page === 'passcode' ? 3000 : 0);
    tab().next = { ...newTab(page), code: mine?.code, at, since: at };
  };
  const send = () => {
    if (!heard('email')) return;
    missed += asked++ > 0 || (!!login.empty && tab().typed !== login.email);
    if (login.chatty) letters.unshift({ at: now + 5000, about: other });
    ask(now + 20000);
    tab().sending = now + (login.sending ?? 5000);
    typing &&= isClaude;
  };
  // 交上去了（填的、点的同意）：键盘收起来，过一会儿下一页才来，这以前还是原来那一页。Google 的自己滚回最上面、写着「Loading」，OpenAI 的看不出
  // 在转。再交一次、再点一次都不该
  const hand = (to) => {
    if (tab().sent) return void missed++;
    const kept = typing && ['password', 'secret'].includes(to); // 填完邮箱，光标跟着到了填密码的那一格：键盘又开了
    tab().sent = { to, kept, at: now + (isClaude ? 0 : (login.slow ?? SLOW)) };
    typing = false;
    if (GOOGLE.includes(tab().page)) tab().scroll = 0;
  };
  const arrive = ({ to, kept }) => {
    if (QUESTIONS[to]) [question, tab().sent] = [QUESTIONS[to], undefined];
    else turn(to);
    typing ||= kept;
    if (to === 'back') tab().code = CODE;
    if (to === 'code') ask(now + 20000);
  };
  const mailIt = () => tab().typed === login.email && (login.via ? onward() : tab().sending ? missed++ : send());
  // 验证码对了，浏览器就登录好了，再打开登录网址也是那一页。不对（refuses）还是这一页：再试一次可以，再多就不该了
  let tries = 0;
  const verify = () => tab().typed === login.code && (login.refuses ? (missed += ++tries > 2) : hand((first = login.then)));
  const route = [...(login.via ?? [])];
  const onward = () => hand(tab().sent ? '' : (route.shift() ?? (login.tool === 'agy' ? 'back' : login.then)));
  const enter = () => tab().typed === PASSWORD && (onward(), asksPassword('Save Password?', 'Not Now', 2500));

  // iOS 问密码，盖在 Safari 的下半边：填的时候过 1 秒问要不要用它存着的那一个，交上去以后问要不要存。底下的网页照平常的读法还是原来的样子
  // ，点、滑、按键却都到不了网页；只读前台那个 App 才有它的按钮，没有位置（plain 是照平常的读法，在系统的那些东西里）
  const covers = [];
  const asksPassword = (says, no, after) => browser === SAFARI && covers.push({ says, no, at: now + after, plain: login.plain });
  const covered = () => (front === SAFARI && covers.find((c) => c.at <= now)) || null;
  const uncover = (c) => covers.splice(covers.indexOf(c), 1);

  // 网页上的东西，连同点它、长按它会怎样。位置是没往下滑、上面没有「Claude App」那一条时的
  const el = (label, at, tap, more) => {
    const [x, y] = [].concat(at).length === 1 ? [188, at] : at;
    return { role: 'button', label, point: [x, y], frame: [x - 50, y - 18, 100, 36], tap, ...more };
  };
  const head = (label, y = 165) => el(label, y, null, { role: 'heading' });
  const text = (label, y) => el(label, y, null, { role: 'text' });
  const field = (label, y, value) => el(label, y, focus, { role: 'textField', value, focused: typing });
  // 键盘一开，正在填的那一格要是被盖住了，自己滚到上面来：填邮箱的时候，下面的按钮还盖着。keys 是键盘上面那一条（「Done」）的上沿
  const keys = 351;
  const focus = () => {
    typing = true;
    const { point: [, at], secure } = pages[tab().page]().find((e) => e.role === 'textField');
    const y = at + shift();
    if (secure) asksPassword('Fill Password', 'Close', 1000);
    if (y - tab().scroll > keys) tab().scroll = y - (tab().page === 'signin' ? 294 : 172);
  };
  const [emailButton, codeButton] = login.words ?? ['Continue with email', 'Verify email address'];
  const trait = login.trait && { role: 'other', traits: ['button'] };
  // Google 的每一页都有的：标签页的名字、最下面那几个，一半的字都是一样的
  const framed = (page) => {
    const end = Math.max(530, ...page.map((e) => e.point[1] + 40));
    const link = (label, x) => el(`${label} (external, opens in a new window)`, [x, end + 40], null, { role: 'link' });
    const more = ['Sign in - Google Accounts', 'content information'].map((label, i) => el(label, [187.5, 333.5 + 311 * i], null, { role: 'other' }));
    return [...page, ...more, el('Change language English (United States)', [101, end], null, { role: 'other' }), link('Open Google Account Help Center', 37), link('Privacy Policy', 102), link('Google Terms of Service', 170)];
  };
  const content = () => (GOOGLE.includes(tab().page) ? framed : (page) => page)(pages[tab().page]());
  const pages = {
    start: () => [],
    back: () => {
      if (login.tool !== 'agy') return [text('Can’t Open Page', 120), text(`Safari can’t open the page because it couldn’t connect to the${NBSP}server.`, 165)];
      const code = tab().code ?? OLD_CODE;
      const lines = login.split ? [code.slice(0, login.split), code.slice(login.split)] : [code];
      const links = (y) => [el('Docs', [154, y], null, { role: 'link' }), el('Twitter', [215, y], null, { role: 'link' })];
      const age = now - tab().since;
      if (age < 4000) return age < 2000 ? [] : links(404);
      return [
        text('Paste this code into your application to complete authentication:', 265),
        ...lines.map((s, i) => text(s, 356 + 22 * i)),
        el('Copy to clipboard', 465, () => (clipboard = code)),
        ...links(540),
      ];
    },
    gone: () => [text('No authorization code found. Please try authenticating again.', 300), el('Docs', [160, 350], null, { role: 'link' })],
    again: () => [head('Sign in again to continue'), el('Sign in again', 300, () => turn('signin'))],
    signin: () => [
      head('Sign in'),
      el('Continue with Google', 319, () => turn('google')),
      el('Continue with Apple', 372, () => turn('google')),
      field('Email', 439, login.empty ? tab().typed : login.email),
      tab().sending ? text('Loading…', 512) : el(emailButton, 512, send),
      text('By continuing, you acknowledge Anthropic’s Privacy Policy.', 570),
      ...(login.links ?? []).map(([label, to, y]) => el(label, y, () => turn(to), { role: 'link' })),
    ],
    google: () => [head('Choose an account'), el('Use another account', 400), el('bob@example.com', 340), el('Remove an account', 460)],
    // 只给「看一眼、做一步」的：人机验证只画在图上、读不出来；点了链接到了别人的网站；要填密码
    robot: () => [head('One more step'), { ...text('Verify you are human', 300), drawn: true }],
    puzzle: () => [head('Protecting your account'), text('Let’s confirm you’re a real person', 240), el('Start', 300)],
    elsewhere: () => [head('Newsletter'), field('Your email', 300, tab().typed)],
    // 公司自己的登录页；OpenAI 顺路问要不要通行密钥，两个按钮都在下面
    sso: () => [head('Example Ltd'), { ...field('Password', 300, '•'.repeat(tab().typed.length)), secure: true }, el('Continue', 420)],
    offer: () => [head('Log in faster next time'), text('Use a passkey the next time you log in to OpenAI', 240), el('Continue', 600), el('Not now', 655, onward)],
    password: () => [
      head('Enter your password'),
      { ...field('Password', 300, '•'.repeat(tab().typed.length)), secure: true },
      el('Show password', 360),
      el('Continue', 420, enter),
      ...(login.one_time ? [el('Log in with a one-time code', 640, send)] : []),
    ],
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
      el('Authorize', 645, () => heard('authorize') && turn('back'), trait),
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
    email: () => [head('Welcome back'), field('Email address', 300, tab().typed), el('Continue', 372, mailIt), el('Continue with Google', 440), el('Continue with Apple', 492)],
    code: () =>
      isClaude
        ? [el('Try sending again', [210, 31]), field('Enter verification code', 161, tab().typed), el(codeButton, 234, verify)]
        : [head('Check your inbox'), field('Verification code', 300, tab().typed), el('Continue', 372, verify), el('Resend email', 430)],
    allow: () => [head('Sign in to Codex'), text(login.as ?? login.email, 240), el('Continue', login.long ?? 645, login.as ? null : () => hand('back'))],
    apple: () => [text('Sign in to ChatGPT using your Apple Account.', 300), el('Continue with Passcode', 420), el('Cancel', 480)],
    sign_up: () => [
      head('Create your account'),
      text('Set your password for OpenAI to continue', 205),
      { ...field('Password', 300, '•'.repeat(tab().typed.length)), secure: true },
      el('Continue', 446),
    ],
    // Google 的。它自己的应用，最后一页问的是「是不是从 Google 下载的」；用中文的手机：一页很长，每一行都很短
    native: () => [
      head('Make sure that you downloaded this app from Google', 230),
      text(login.as ?? login.email, 318),
      text('Don\'t sign in to', 372),
      el('Google Antigravity', [186, 372]),
      text('unless you\'re sure you downloaded this app from Google.', 392),
      text('If you\'re not sure whether you downloaded', 496),
      el('Google Antigravity', [88, 516]),
      text('from Google, you should delete this app.', 526),
      el('Cancel', [103, 620]),
      el('Sign in', [272, 620], login.as ? null : onward),
      el('Privacy Policy (external, opens in a new window)', [102, 736], null, { role: 'link' }),
    ],
    accounts: () => [head('选择账号'), el(`Alice ${login.email}`, 300, onward)],
    // 一行里的名字、邮箱各是各的
    chooser: () => {
      const names = login.absent ? ['Bob', 'Carol', 'Dave', 'Erin', 'Frank', 'Grace'] : ['Bob', 'Alice'];
      const row = (name, i) => [name, `${name.toLowerCase()}@example.com`].map((s, j) => el(s, 290 + 70 * i + 20 * j, name === 'Alice' && onward, { role: 'text' }));
      return [
        text('Sign in with Google', 90),
        head('Choose an account'),
        ...names.flatMap(row),
        el('Use another account', 300 + 70 * names.length, login.absent && (() => turn('identifier')), { role: 'link' }),
      ];
    },
    identifier: () => [head('登录'), field('电子邮件地址或电话号码', 300, tab().typed), el('下一步', 420, () => tab().typed === login.email && onward())],
    grant: () => [
      head('“Antigravity”想要访问您的 Google 账号'),
      ...['邮件', '日历', '通讯录', '云端硬盘', '相册', '任务', '备忘录', '云项目'].map((s, i) => text(`查看您的${s}`, 335 + 100 * i)),
      el('允许', login.long ?? 1250, () => heard('grant') && onward()),
    ],
    secret: () => [
      head('Hi Alice'),
      text(login.email, 205),
      text('To continue, first verify it\'s you', 245),
      { ...field('Enter your password', 300, '•'.repeat(tab().typed.length)), secure: true },
      el('Show password', [100, 350]),
      el('Forgot password?', [90, 430]),
      el('Next', [320, 430], enter),
    ],
    passkey: () => [head('Simplify your sign-in'), text('With passkeys you can use your face to verify it’s really you', 240), el('Not now', login.not_now ?? [100, 420], onward), el('Continue', login.passkey ?? [280, 420])],
    verify: () => [head('Verify that it’s you'), text('Open the Google app on Apple iPhone SE (3rd generation)', 240), el('Continue', 420)],
    share: () => [text('Sign in with Google', 90), head('Sign in to OpenAI'), el(`${login.as ?? login.email} selected. Switch account`, 240), text('Google will allow OpenAI to access this info about you', 335), el('Cancel', [100, 760]), el('Continue', [280, 760], login.as ? null : () => heard('share') && onward(), trait)],
  };
  const shift = () => (now - tab().since >= login.banner ? 68 : 0);
  const taller = (login.height ?? 667) - 667;
  const most = () => Math.max(0, Math.max(0, ...content().map((e) => e.point[1])) + shift() + 40 - 569 - taller);
  // 网页露在屏幕上的那些；太靠近工具栏的点了没反应
  const onScreen = () => {
    const bar = (tab().folded ? 621 : 585) + taller;
    const top = browser === CHROME && !tab().folded ? 64 : 20;
    const page = content().map((e) => ({ ...e, point: [e.point[0], e.point[1] + shift() - tab().scroll] }));
    const seen = page.filter((e) => e.point[1] > top && e.point[1] - 20 < bar).map((e) => (e.point[1] < bar - 16 ? e : { ...e, tap: null }));
    if (tab().sent && GOOGLE.includes(tab().page)) seen.push(el('Loading', [188, 70], null, { role: 'progressIndicator' }));
    // 滚动条也读得到：有几页、滑到了百分之几
    const bars = [
      el(`Vertical scroll bar, ${most() ? Math.ceil((most() + 569) / 569) : 1} page${most() ? 's' : ''}`, [371, 574], null, { role: 'slider', value: `${Math.round((100 * tab().scroll) / (most() || 1))}%` }),
      el('Horizontal scroll bar, 1 page', [369, 663], null, { role: 'slider', value: '0%' }),
    ];
    if (!cookies || !['signin', 'consent'].includes(tab().page)) return [...seen, ...bars];
    return [head('Cookie settings', 380), el('Customize', 420), el('Reject', 466, () => (cookies = false)), el('Accept', 512), ...seen, ...bars];
  };
  // 答应了粘贴才放进去，放的是那时候剪贴板里的
  const clip = () => clipboard.url ?? clipboard;
  const paste = () => {
    pasting = null;
    if (menu === 'address') omnibox = clip();
    else tab().typed = clip();
  };
  const settle = () => {
    if (tab().next?.at <= now) {
      if (QUESTIONS[tab().next.page]) [question, tab().next] = [QUESTIONS[tab().next.page], undefined];
      else [tabs[cur], typing] = [tab().next, false];
    }
    if (tab().sent?.at <= now) arrive(tab().sent);
    if (tab().sending <= now) swap(isClaude ? 'sent' : 'code');
  };
  const done = () => ((typing = false), (tab().scroll = Math.min(tab().scroll, most())));
  const inSafari = () => {
    const page = onScreen();
    if (typing) return [...['Previous', 'Next'].map((label, i) => el(label, [32 + 44 * i, keys + 22])), ...page.filter((e) => e.point[1] < keys), el('Done', [334, keys + 22], done)];
    // 地址栏平时只写着哪个网站，点开了才是整个地址，不带 http://
    const url = address();
    if (menu === 'address') {
      const says = tab().page === 'start' ? '' : url.href.slice(url.origin.indexOf(url.host));
      const typed = { role: 'textField', identifier: 'URL', value: omnibox || says, focused: true };
      return [...page, el('Address', [143, 402], null, typed), el('Close', [343, 402], () => (menu = ''), { identifier: 'CancelBarItemButton' })];
    }
    const none = tab().page === 'start' && !tab().next; // 空白的一页：地址栏里没有字
    const site = { role: 'textField', value: none ? '' : MARK + url.hostname, identifier: 'TabBarItemTitle', hold: () => (menu = 'bar') };
    if (tab().folded) return [...page, el('Address', 637 + taller, () => (tab().folded = false), { ...site, role: 'other', hold: null })];
    const y = 609 + taller;
    const bar = [
      el('Back', [58, y], () => turn('start'), { identifier: 'BackButton' }),
      el(none ? 'Search or enter website name' : 'Address', y, () => ([menu, omnibox] = ['address', '']), site),
      tab().next ? el('Close', [263, y], null, { identifier: 'StopButton' }) : el('refresh', [263, y], null, { identifier: 'ReloadButton' }),
      el('Tabs', [317, y], null, { identifier: 'TabOverviewButton', hold: () => (menu = 'tabs') }),
    ];
    const item = (label, y, does) => el(label, y, () => (does(), (menu = '')));
    const closeAll = item('Close All 38 Tabs', 300, () => (cur = tabs.splice(0, tabs.length, newTab()) && 0));
    const close = (label) => item(label, 340, () => closeTab(cur));
    const go = login.paste === undefined ? [item('Paste and Go', 260, () => visit(clip()))] : [];
    if (menu === 'bar') return [...bar, ...go, closeAll, close('Close Tab')];
    const open = item('New Tab', 420, () => goTo(addTab));
    const leave = item('Close This Tab', 340, () => goTo(() => closeTab(cur)));
    if (menu === 'tabs') return [...bar, closeAll, leave, el('New Private Tab', 380), open];
    return [...page, ...bar];
  };
  // Chrome：「New tab」「All tabs」在最下面，网页的地址栏在最上面；标签页的列表一直垫在底下，看不看得到、点不点得到都在读出来的东西里。
  // 它自己先要说几句的时候，别的都是 inert
  const blank = () => tab().page === 'start' && tab().next; // 新开的一页里网页还没来：空的，地址栏已经写着是哪个网站
  // 打开了网址，地址栏马上写着新的那个网站，网页还是原来的。OpenAI 转到 Apple 的先写着 OpenAI，过几秒才换
  const address = () => {
    const { next } = tab();
    const apple = 'https://appleid.apple.com/auth/authorize';
    const on = next && now < next.at - 5000 ? 'email' : (next?.page ?? tab().page);
    const theirs = isClaude ? undefined : 'https://claude.ai/login';
    const at = { back: login.back, gone: login.back, elsewhere: 'https://news.example.com/?ref=1', sso: 'https://login.example.com/', signin: theirs, apple, passcode: apple }[on];
    return new URL(at ?? (GOOGLE.includes(on) ? 'https://accounts.google.com/v3/signin' : login.url));
  };
  const inChrome = () => {
    const button = (label, at, tap, identifier, more) => el(label, at, tap, { identifier, ...more });
    const live = menu === 'grid';
    const tile = (t, i) => {
      const [x, y] = [i % 2 ? 277 : 98, 209 + 226 * (i >> 1)];
      const close = button(undefined, [x + 66, y - 93], live && (() => (hurry(), closeTab(i))), 'GridCellCloseButtonIdentifier');
      const name = { back: 'localhost', start: 'New tab', code: 'Check your email' }[t.page] ?? 'Claude';
      return el(name, [x, y], live && (() => goTo(() => (cur = i))), { role: 'cell', identifier: `GridCellIdentifierPrefix${i}`, children: [close] });
    };
    const list = [
      el(undefined, [187, 333], null, { role: 'scrollView', identifier: 'kTabGridScrollViewIdentifier', children: tabs.map(tile) }),
      el('Toolbar', [187, 52], null, { role: 'toolbar', identifier: 'Toolbar', children: [button('Currently open tabs and tab groups', [187, 58], null, 'TabGridRegularTabsPageButtonIdentifier')] }),
    ];
    const bottom = [
      button('Back', [42, 621], null, 'kAppBarBackButtonIdentifier'),
      ...(login.one_tab ? [] : [button('New tab', [187, 621], () => goTo(addTab), 'kAppBarNewTabButtonIdentifier')]),
      button('All tabs', [260, 621], () => (hurry(), (menu = 'grid')), 'kAppBarTabGridButtonIdentifier', { value: String(tabs.length) }),
      button('Ask Gemini', [333, 621], null, 'kAppBarAssistantButtonId'),
    ];
    if (live) return [...bottom, ...list];
    const edit = () => ([menu, typing, omnibox] = ['address', false, tab().page === 'start' ? '' : address().href]);
    const start = [
      button('Search Google or type URL', [187, 172], edit, 'kNTPFakeOmniboxAccessibilityButton'),
      button('Signed in as Alice. alice@example.com. Open account menu.', [343, 51], null, 'kNTPFeedHeaderIdentityDisc'),
      el('Chrome Tips', [177, 490], null, { role: 'heading' }),
    ];
    const site = text(address().hostname, 42 - 11 * tab().folded);
    const bar = [button('Share…', [29, 43], null, 'kToolbarShareButtonIdentifier'), el('Address and search bar', [144, 43], edit, { value: `${address().hostname} Secure` }), site];
    if (menu === 'address') {
      const typed = el('Address and search bar', [63, 47], null, { role: 'textView', value: omnibox || 'Search Google or type URL', focused: true });
      return [typed, el('Clear text', [250, 47], () => (omnibox = '')), el('Close', [343, 47], () => (menu = '')), ...list];
    }
    const page = onScreen();
    if (promo.length) {
      const says = [head(promo[0], 200), el(promo[0].startsWith('Set') ? 'No thanks' : 'close', 560, () => promo.shift())];
      return [...says, ...[...start, ...bottom, ...list].map((e) => ({ ...e, inert: true, tap: null }))];
    }
    if (typing) return [...bar, ...page.filter((e) => e.point[1] < keys), el('Hide keyboard', [334, keys + 22], done), ...list];
    if (tab().folded) return [el('Collapsed primary toolbar button', [187, 30], () => (tab().folded = false)), site, ...page, ...list];
    const progress = tab().next || (tab().sent && GOOGLE.includes(tab().page)) ? [el('Progress', [188, 73], null, { role: 'progressIndicator', value: 'Page load progress bar, 10% loaded.' })] : [];
    return [...(tab().page === 'start' && !blank() ? start : [...bar, ...progress, ...page]), ...bottom, ...list];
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
        const label = (l.read ? '' : 'Unread, ') + l.about.replace('TIME', clock(l.at)).replace('SENT', stamp(l.at));
        return cell(label, 368 + 101 * i, () => heard('letter') && ((mail = l), (l.read = (l.read ?? 0) + 1), (l.loaded = now + 3000)));
      });
      return [list('Mail.messageList'), bar, back('Back', 'mailboxes'), cell(undefined, 236), ...rows];
    }
    const page = [cell(undefined, 328, null, 'Mail.conversationView.Message'), bar, back('Inbox iCloud, 2 unread messages', 'list')];
    if (!mail.code || now < mail.loaded || mail.read <= login.blank) return page;
    const button = { role: 'link', label: 'Sign in', url: MAGIC + mail.code, ...(taller ? { point: [188, 700], frame: [100, 680, 176, 40] } : { offScreen: true }) };
    const tools = [el('Trash', [40, 640 + taller]), el('Reply', [330, 640 + taller]), { ...text('View it in your browser', 480), drawn: true }];
    return [...page, ...tools, isClaude ? button : text(`Enter this code: ${mail.code}`, 569)];
  };
  // Gmail 是认截图上的字：一封三行，没读过的在时间后面有一个点；信的题目折成两行，按钮在屏幕下面，字认出来不一定有空格
  const inGmail = () => {
    const line = (words, at, tap, more) => el(words, at, tap, { role: 'text', ...more });
    const top = line(clock(now), [187, 10]);
    if (mail === 'middle') return [top, line('Apple', [103, 60]), line('Dec 18', [318, 60]), line('Your receipt...', [150, 80])]; // 列表停在中间，最上面那几样看不到
    if (mail === 'list') {
      const rows = arrived().flatMap((l, i) => {
        const [from, about, , , begin] = l.about.replace(/ \| [^,]+/, '').split(', ');
        const [y, open] = [168 + 84 * i, () => heard('letter') && ([mail, l.scroll, l.read] = [l, 0, 1])];
        const when = l.at < -1000 * MINUTE ? 'Dec 21' : clock(l.at);
        const words = begin ?? 'Enter this temporary verification code to';
        return [line(from, [119, y], open), line(when + (l.read ? '' : '●'), [320, y], open), line(`${about}...`, [197, y + 20], open), line(`${words}...`, [200, y + 42], open), line('★', [341, y + 42])];
      });
      return [top, line('Search in mail', [150, 62]), line('Primary', [49, 119]), ...rows.filter((e) => e.point[1] < 560), line('Compose', [295, 579])];
    }
    if (menu === 'link') {
      const url = MAGIC + mail.code;
      const copy = () => ([clipboard, menu] = [login.uncopied ? '' : login.wrapped ? `https://www.google.com/url?q=${encodeURIComponent(url)}&source=gmail` : { url }, '']);
      return [top, line('Open Link', [163, 574]), line('• Copy Link', [148, 616], copy), line(undefined, [187.5, 40], () => (menu = ''))];
    }
    const body = !mail.code
      ? [line('Hello', [120, 300])]
      : isClaude
        ? [line(`here|${stamp(mail.at)}`, [150, 127]), line('Sian in to Claude', [187, 597]), line('Signin', [188, 757], null, { hold: () => (menu = 'link') })]
        : [line(`Enter this code: ${mail.code}`, [187, 420])];
    const shifted = [line('Inbox', [43, 160]), line(`Anthropic ${clock(mail.at)}`, [134, 224]), ...body].map((e) => ({ ...e, point: [e.point[0], e.point[1] - mail.scroll] }));
    return [top, line(undefined, [32, 54], () => (mail = 'list')), ...shifted.filter((e) => e.point[1] > 80 && e.point[1] < 640)];
  };
  const asking = ([says, buttons], answered) => {
    const answers = Object.entries(buttons).map(([label, no], i) => el(label, 380 + 44 * i, no && answered));
    return el(says, 300, null, { role: 'sheet', children: answers });
  };
  const icon = () => (hurry(), heard('icon') && (coming = { app: SAFARI, at: now + 200 }));
  const atHome = () => [
    ...(login.icons ?? []).map((label, i) => el(label, [60 + 80 * i, 120], null, { role: 'icon' })),
    ...(login.bare ? [] : [el('Safari', [144, 621 + taller], icon, { role: 'icon' })]),
  ];
  const inNotes = () => [head('Notes'), el('Continue', 300)];
  const screens = { [HOME]: atHome, [SAFARI]: inSafari, [CHROME]: inChrome, [MAIL]: inMail, [GMAIL]: inGmail, [NOTES]: inNotes };
  const shown = () => {
    if (locked) return [];
    if (onTop() === HOME && question?.length) return [asking(question, () => (question = []))];
    if (asksPaste()) return [asking(MAY_PASTE, paste)];
    let all = screens[front]();
    const cover = covered();
    if (cover) {
      const over = asking([cover.says, { [cover.no]: true }], () => uncover(cover));
      all = [{ ...over, drawn: true }, ...all.map((e) => (e.point[1] < 280 ? e : { ...e, tap: null }))];
    }
    if (!sheet || front !== browser || tab().page !== 'signin') return all;
    return [asking(sheet, () => (sheet = null)), ...all.map((e) => ({ ...e, tap: null }))]; // 底下的点不到
  };
  const flat = (els) => els.flatMap((e) => [e, ...flat(e.children ?? [])]);
  const at = ([x, y]) => flat(shown()).find((e) => e.point?.[0] === x && e.point[1] === y);
  const look = (takes = READ, what = 'elements', scope = '') => {
    now += takes;
    const fault = read(++reads, now, inFront(), what, scope);
    if (!fault) return shown().filter((e) => what === 'picture' || !e.drawn);
    now += fault.takes;
    throw Object.assign(new Error(fault.error), { name: fault.name ?? 'Error' });
  };
  const press = (does) => ((now += TAP), does ? does() : missed++);
  const hurry = () => void (missed += now - looked < 1500);
  const leave = () => question?.[2] && ((question = null), missed++); // 系统弹的那一页等着人确认，打开 App、回主屏幕就把它弄没了

  const phone = {
    device: {
      info: async () => ({ name: 'iPhone-1', model: 'iPhone14,6', os: '27.3', screen: { width: 375, height: 667 + taller } }),
      locked: { get: async () => locked },
      displayState: { get: async () => (lit ? 'on' : 'off') },
      foregroundApplication: { get: async () => known() },
      unlock: async () => void ([locked, lit, looked] = [false, true, now]),
      pasteboard: async () => (typeof clipboard === 'string' && clipboard) || null,
      setPasteboard: async (text) => void (clipboard = text),
      launchApplication: async (app, { restart, url } = {}) => {
        if (url && login.no_url) throw new TypeError('unknown option url');
        const given = launch[Math.min(opened++, launch.length - 1)];
        if (locked) throw new Error('the device is locked: unlock it first');
        hurry();
        leave();
        if (given.error) throw new Error(given.error);
        if (app === login.without) throw new Error(`no app with the bundle ID "${app}" is listed: ${noAnswer(app)}`);
        // 有一次没用，紧接着的也没用：真的手机上，报超时以后隔 4.9 秒再请求还是没用，隔 5.5 秒的成了
        const plan = now < deaf ? lost : given;
        if (now >= deaf && plan.front === never) deaf = now + LIMIT + 5500;
        const [asked, there] = [now, now + plan.front];
        if (coming?.app !== app || there < coming.at) coming = { app, at: there, url }; // 还没生效的，再说一遍也不会更晚
        now = asked + Math.min(plan.answer, LIMIT);
        if (plan.sleeps) sleep();
        if (plan.answer > LIMIT) throw new Error(noAnswer(app));
        if (restart && app === GMAIL) [mail, menu] = ['list', ''];
        now = Math.max(now, Math.min(there, asked + LIMIT));
        if (known() === app) return;
        now = asked + LIMIT;
        throw new Error(`check the result: ${app} launched, but ${known()} is still in front after 3.5s`);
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
          leave();
          [front, coming] = [HOME, null];
          now += 2100;
        }
        lit = true;
      },
      pressKey: async (key) => {
        if (inFront() !== browser || asksPaste()) return;
        if (covered()) return void missed++;
        if (key === 'cmd+v' && clip() && (menu === 'address' || typing)) {
          const deaf = login.paste === 'never' ? never : Number(login.paste) || 0;
          if (++pastes > deaf) pasting = now + (login.paste === 'slow' ? 1600 : 700);
        }
        if (key !== 'return') return;
        missed += tab().page === 'puzzle'; // 人机验证那一页上什么都不该按
        if (menu === 'address') {
          missed += !omnibox; // 空着按回车，什么都打不开
          if (omnibox) visit(omnibox);
          [omnibox, menu] = ['', ''];
        } else if (tab().page === 'email') mailIt();
        else if (tab().page === 'signin' && typing && login.words && tab().typed === login.email) send(); // 有那个按钮的，要滑下去点它
        else if (tab().page === 'code') verify();
        else if (tab().page === 'identifier' && tab().typed === login.email) onward();
        else if (['password', 'secret'].includes(tab().page)) enter();
      },
      // 网页要沿着右边往上滑（别处会点着东西；键盘、菜单开着时滑的是它们），到底了再滑，工具栏又展开。信的列表往下拉是去收信
      swipe: async ([x, from], [, to], { durationMs }) => {
        now += durationMs;
        if (covered() && from > 280) missed++;
        else if (inFront() === browser && x > 330 && from > to && !typing && !menu) {
          const y = Math.min(tab().scroll + from - to, most());
          Object.assign(tab(), { folded: y > tab().scroll, scroll: y });
        } else if (front === browser && x > 330 && !typing && !menu) {
          missed += to - from - tab().scroll > 150; // 到顶了还往下拉一大截，整页重新载入
          Object.assign(tab(), { folded: false, scroll: Math.max(0, tab().scroll + from - to) });
        } else if (front !== browser && mail === 'list' && from < to) fetched = now;
        else if (front === GMAIL && from > to && !menu) mail.scroll += from - to;
        else missed++;
      },
    },
    accessibility: {
      // 别的进程画的那一页，照整个屏幕读的时候只剩一个空壳（2026-12-24 真的手机上，Apple 的那一页就是），只读前台那个 App 才有，没有位置
      snapshot: async ({ scope, depth, full, ...more }) => {
        if ((depth && login.shallow) || Object.keys(more).length) throw new TypeError(`unknown option ${Object.keys(more)[0] ?? 'depth'}`);
        if (inFront() === GMAIL && !depth) throw new Error('json: unsupported value: -Inf');
        let children = look(depth ? 300 : READ, 'elements', scope);
        looked = now;
        const status = ['Return to Mail', `Location tracking in progress, ${clock(now)}`, clock(now), '100%'].map((label) => ({ label }));
        const over = onTop() === HOME && question?.[2] ? children : covered() ? shown().slice(0, 1) : null;
        if (over) {
          const theirs = flat(over).map(({ role, label, tap }) => ({ role: role === 'sheet' ? 'text' : role, label, remote: true, press: tap }));
          const safari = { role: 'other', label: 'Safari', children: screens[front]() };
          const plain = covered()?.plain;
          if (plain) scope === 'screen' && status.push(plain === 'shown' ? over[0] : { role: 'sheet', label: theirs[0].label, children: theirs.slice(1) });
          else if (full && scope !== 'screen') children = [safari, { role: 'other', children: theirs }];
          else if (question?.length) children = [{ role: 'other', label: 'Safari' }];
        }
        return { app: onTop(), root: { children: depth ? [] : children }, ...(scope === 'screen' && { system: { children: status } }) };
      },
      perform: async (e, action) => {
        if (action !== 'press' || !(e.press ?? e.tap)) throw new Error(`${e.label} does not take ${action}`);
        press(e.press ?? e.tap);
      },
      setText: async (field, text) => {
        if (field.role === 'textView') {
          now += 2000;
          const over = 'a tap at [63, 46.8] would reach the element with the identifier "OmniboxPopupTableViewAccessibilityIdentifier" of com.google.chrome.ios';
          throw Object.assign(new Error(over), { name: 'TimeoutError' });
        }
        if (field.role !== 'textField') throw new Error(`${field.role} is not a text entry`);
        const [theirs, google] = [['sign_up', 'sso', 'elsewhere', ...(isClaude ? [] : ['signin'])], GOOGLE.includes(tab().page)];
        missed += theirs.includes(tab().page) || (!!field.secure && google !== (login.tool === 'agy')); // 填到了别家的网站上，密码拿去注册了
        focus();
        now += 800; // 先点一下那一格，再写
        tab().typed = text;
      },
    },
    screen: {
      find: async () => ((now += READ), null),
      screenshot: async () => ({
        recognizeText: async () => flat(look(READ, 'picture')).flatMap((e) => (e.label && e.point && e.role !== 'slider' ? [{ text: e.label, center: e.point }] : [])),
        // 压成多大照内容：login.photo 是一段照片（[从哪里, 到哪里]），一行 100 字节，别的一行 20；压出来的头上写着是哪一段
        resize: ({ width }) => ({
          crop: ([x, top, w, tall]) => ({
            encode: async (format) => {
              const [from, to] = login.photo ?? [0, 0];
              const rows = Math.max(0, Math.min(to, top + tall) - Math.max(from, top));
              const bytes = new Uint8Array(rows * 100 + (tall - rows) * 20);
              bytes.set([...`${format} ${width} ${x},${w} ${top}-${top + tall} `].map((c) => c.charCodeAt(0)));
              return bytes;
            },
          }),
        }),
      }),
    },
    console: { log: (line) => said.push(line) },
    setTimeout: (done, ms) => {
      now += ms;
      setImmediate(done);
    },
    Date: { now: () => START + now, UTC: Date.UTC },
  };
  const { tool, email, url } = login;
  // swipt 跑一次脚本。真的是 180 秒（ios.rs 的 LOGIN_WAIT）：这里紧一些，脚本变慢了看得出来
  const go = async (more) => {
    const { password } = login;
    const cfg = { phase, tool, email, url, password, state: 'st', browser: login.chrome ? 'chrome' : 'safari', timeoutMs: 120000, lockOnDone: true, ...more };
    await new AsyncFunction(...Object.keys(phone), `const CFG = ${JSON.stringify(cfg)};\n${scripts[cfg.phase]}`)(...Object.values(phone));
    return JSON.parse(said.at(-1).replace('CCA_IOS_RESULT ', ''));
  };
  // 两步之间手机上变了：系统问了一句（QUESTIONS），或者网页换成了别的
  const comes = (what) => void (QUESTIONS[what] ? (question = QUESTIONS[what]) : swap(what));
  const state = () => ({ locked, clipboard, menu, opened, reads, missed, tabs: tabs.map((t) => t.page).join(), secs: now / 1000 });
  return { go, state, comes, later: (ms) => (now += ms) };
}

async function run(given) {
  const phone = phoneFor(given);
  return { ...(await phone.go()), ...phone.state() };
}

const results = {};
for (const [name, given] of Object.entries(cases)) results[name] = await run(given);

// 脚本没走完，另一个模型接着做（ios_step.js）：一次一步，每一步 swipt 跑一次脚本，看见的交回去，下一步照它定。这里替模型拿主意的是写好的
// 几步：t 是点写着这几个字的（照上一次看见的那一个），p 是点一个位置；want 是等到看见它（最多等 6 回）；comes 是这时候手机上变了（phone.comes）。
// 没做的那一步怎么说的记在 said 里
async function helped(login, steps, { more, ...given } = {}) {
  const phone = phoneFor({ login, ...given });
  let [seen, code] = [null, undefined];
  const said = [];
  const go = async (step) => {
    phone.later(4000); // 模型想一想，再起一次 swipt
    seen = await phone.go({ phase: 'step', step, ...more });
    code = seen.code ?? code;
    return seen.status === 'seen';
  };
  const labels = () => (seen.items ?? []).map((i) => [i.label, i.value].filter(Boolean).join(' = '));
  for (const s of steps) {
    if (s.want) {
      for (let i = 0; i < 6 && !labels().some((l) => l.includes(s.want)); i++) if (!(await go(s.by ?? { do: 'wait', seconds: 5 }))) break;
      if (seen.status !== 'seen') break;
      if (!labels().some((l) => l.includes(s.want))) throw new Error(`没等到「${s.want}」：${JSON.stringify(seen).slice(0, 2000)}`);
      continue;
    }
    if (s.comes) {
      phone.comes(s.comes);
      continue;
    }
    let step = s;
    if (s.t) {
      const item = seen.items.find((i) => i.label === s.t) ?? seen.items.find((i) => i.label.includes(s.t));
      if (!item) throw new Error(`屏幕上没有「${s.t}」：${labels().join(' / ')}`);
      step = { do: 'tap', item };
    } else if (s.p) step = { do: 'tap', at: s.p };
    else if (s.do === 'type' && s.what === 'code' && !s.code) step = { ...s, code };
    const on = await go(step);
    said.push(seen.said ?? '');
    if (!on) break;
  }
  const { items, image, ...last } = seen;
  // 每一张是哪一段、多大，和压出来的头上写的
  const cut = image?.map(({ top, bottom, data }) => [`${top}-${bottom}`, atob(data).length, atob(data).split(' ', 4).join(' ')]);
  return { ...last, items: labels(), image: cut, said, ...phone.state() };
}
const look = { do: 'look' };
const page = { do: 'open', what: 'login' };
const web = { do: 'open', what: 'browser' };
const mail = { do: 'open', what: 'mail' };
const gmail = { do: 'open', what: 'gmail' };
const typed = (what, enter) => ({ do: 'type', what, enter });
const pull = { do: 'scroll', up: true };
const signin = { ...claude, first: 'signin', empty: true };
const inGmail = { ...signin, ...byGmail, as: 'alice@example.com', chatty: true, recent: true };
const asked = [page, typed('email'), { t: 'Continue with email' }, { want: 'Enter verification code' }, { t: 'Enter verification code' }];

const down = { do: 'scroll' };
const login_as = (login) => `Alice ${login.email}`;
const told = ['https://claude.ai/oauth/authorize?code=true&x=1', 'Bad request: state-for-tests', 'only-for-tests is wrong'];
const shows = { ...signin, open: 'signin', links: told.map((label, i) => [label, 'elsewhere', 60 + 30 * i]) };
const secrets = { more: { state: 'state-for-tests', password: 'only-for-tests' } };
const linked = [{ do: 'mail_link' }, typed('code', true), { want: 'Authorize', by: down }, { t: 'Authorize' }];

const blind = { read: (n, now, app, what) => what === 'elements' && nothing }; // 元素都读不出来，只有图

const steps = {
  // 从头到尾：Safari 和「邮件」，Chrome 和 Gmail，信里直接写着验证码的 Codex（不是 iCloud 的邮箱、Safari 也走一遍），选账号的 Google
  step_mail: [signin, [look, ...asked, mail, { want: 'Unread, Anthropic, Your secure link', by: pull }, { t: 'Unread, Anthropic, Your secure link' }, ...linked]],
  step_gmail: [inGmail, [look, ...asked, gmail, { want: '15:11●', by: pull }, { t: 'Your secure link' }, ...linked]],
  step_codex: [
    { ...codex, mail: 'mailboxes' },
    [page, typed('email', true), { want: 'Verification code' }, mail, { t: 'Inbox' }, { want: 'Unread, OpenAI, Your temporary', by: pull }, { t: 'Unread, OpenAI, Your temporary' }, { want: '123456' }, web, { ...typed('code', true), code: '123456' }, { want: 'Sign in to Codex' }, down, { t: 'Continue' }, { do: 'wait', seconds: 3 }],
  ],
  step_agy: [agy, [page, { t: login_as(agy) }, { want: 'Make sure' }, down, { t: 'Sign in' }, { do: 'wait', seconds: 3 }]],
  // 填了邮箱，OpenAI 转到 Google：那里还能填邮箱
  step_google: [
    { ...byGoogle, via: ['identifier', 'share'] },
    [page, typed('email', true), { want: '电子邮件地址' }, typed('email', true), { want: 'Sign in to OpenAI' }, down, { t: 'Continue' }, { want: 'Sign in to Codex' }, down, { t: 'Continue' }, { do: 'wait', seconds: 3 }],
  ],
  // 打开 App 一直没有答复：换成回主屏幕、点它的图标
  step_icon: [signin, [page, { do: 'open', what: 'home' }, { t: 'Safari' }, { do: 'wait', seconds: 2 }], { launch: [lost] }],
  // 太靠下的，先滑上来再点
  step_low: [{ ...signin, links: [['Need help?', 'elsewhere', 575]] }, [page, { t: 'Need help?' }]],
  // 点位置：照那儿有什么
  step_point: [{ ...signin, empty: false }, [page, { p: [170, 520] }, { want: 'Enter verification code' }]],
  step_password: [{ ...codex, first: 'password', photo: [60, 360] }, [page, typed('password')], { more: { password: 'only-for-tests' } }],
  step_save: [{ ...codex, first: 'password' }, [page, typed('password', true), { want: 'Sign in to Codex' }, down, { t: 'Continue' }, { do: 'wait', seconds: 3 }], { more: { password: PASSWORD } }], // 密码交上去了，iOS 过一会儿才问要不要存
  // 屏幕上写着登录网址、state、密码：读出来的、照图认出来的都换掉
  step_hides: [shows, [web], secrets],
  step_hides_words: [shows, [web], { ...secrets, read: (n, now, app, what) => what === 'elements' && nothing }],

  // 不许做的，手机上什么都没点、没填
  no_other_way: [signin, [page, { t: 'Continue with Google' }, { t: 'Continue with Apple' }, { p: [180, 325] }]],
  no_decline: [{ ...claude, height: 874 }, [page, { t: 'Decline' }]],
  no_cookies: [{ ...claude, cookies: true }, [page, { t: 'Accept' }, { t: 'Reject' }]],
  no_others: [{ ...claude, first: 'google' }, [page, { t: 'bob@example.com' }, { t: 'Remove an account' }]],
  no_elsewhere: [{ ...signin, links: [['Newsletter', 'elsewhere', 240]] }, [page, { t: 'Newsletter' }, typed('email'), { do: 'enter' }]],
  no_password: [{ ...codex, first: 'password' }, [page, typed('password'), { t: 'Show password' }]],
  no_mail: [{ ...signin, mailed: -MINUTE, height: 874 }, [mail, { t: 'Anthropic, Your secure link' }, { t: 'Sign in' }, { p: [188, 700] }, { p: [188, 480] }, { t: 'Trash' }, { t: 'Reply' }, typed('email'), { do: 'enter' }]],
  no_gmail_bar: [{ ...inGmail, mailed: -MINUTE }, [gmail, { t: 'Compose' }, { p: [341, 210] }, { t: 'Your secure link' }, { p: [300, 54] }, { do: 'scroll' }, { p: [188, 477] }]],
  no_other_app: [{ ...signin, at: NOTES }, [look, { t: 'Continue' }, typed('email'), { do: 'enter' }, down, web]],
  no_yes: [{ ...signin, sheet: 'camera' }, [page, { t: 'Allow' }, { t: 'Don’t Allow' }]],
  no_consent: [{ ...agy, first: 'native', as: 'bob@example.com' }, [page, down, { t: 'Sign in' }]], // Google 的那一页是给别人的
  no_consent_above: [{ ...byGoogle, first: 'share', as: 'bob@example.com' }, [page, down, { t: 'Continue' }, { do: 'wait', seconds: 3 }]], // 写着是给谁的那一行已经滑上去了
  no_consent_edge: [{ ...byGoogle, open: 'share', scrolled: 140, as: 'bob@example.com' }, [web, { t: 'Continue' }]], // 按钮挨着工具栏
  no_consent_trait: [{ ...byGoogle, open: 'share', trait: true, scrolled: 140, as: 'bob@example.com' }, [web, { t: 'Continue' }]],
  no_consent_drawn: [{ ...codex, open: 'allow', long: 420, as: 'bob@example.com' }, [web, { t: 'Continue' }], blind], // 只有图，图上写的是别人
  over_apple_sheet: [{ ...codex, open: 'elsewhere', first: 'passcode' }, [page, { do: 'wait', seconds: 8 }, look]],
  no_google_password: [{ ...codex, first: 'secret' }, [page, typed('password')], { more: { password: PASSWORD } }],
  no_sign_up: [{ ...codex, first: 'sign_up' }, [page, typed('password')], { more: { password: PASSWORD } }],
  no_home: [{ ...signin, icons: ['Photos'] }, [{ do: 'open', what: 'home' }, { t: 'Photos' }]],
  no_app: [{ ...signin, ...byGmail, without: GMAIL }, [gmail]],

  // 到此为止：要人来、登录不了、手机不在了
  over_robot: [{ ...claude, first: 'robot' }, [page, look]],
  over_question: [{ ...inChrome, question: 'location' }, [page, look]],
  // 上一步以后才来的：不照原来打算的点下去、填下去
  over_drawn_came: [{ ...signin, empty: false }, [page, { comes: 'robot' }, { p: [188, 300] }]],
  over_puzzle_came: [{ ...signin, empty: false }, [page, { comes: 'puzzle' }, { p: [188, 300] }]],
  over_puzzle_enter: [signin, [page, { comes: 'puzzle' }, { do: 'enter' }]],
  over_question_came: [signin, [page, { comes: 'location' }, look]],
  over_account: [{ ...claude, as: 'bob@example.com' }, [page, { want: 'Authorize', by: down }, { t: 'Authorize' }, look]], // 写着登录的是谁的那一行还在屏幕外
  over_seen: [{ ...claude, as: 'bob@example.com', height: 874 }, [page, { t: 'Authorize' }]],
  over_tapped: [{ ...claude, as: 'bob@example.com', height: 767 }, [page, { t: 'Authorize' }]], // 按钮看得到，登录的是谁的那一行看不到：点以前先滑下去看
  over_tapped_trait: [{ ...claude, as: 'bob@example.com', height: 767, trait: true }, [page, { t: 'Authorize' }]],
  over_apple: [{ ...codex, first: 'apple' }, [page, look]],
  over_plan: [{ ...claude, first: 'plan' }, [page, look]],
  over_gone: [signin, [page, look], { launch: [{ error: 'the device is not connected' }] }],
  // 读不出屏幕上的东西，图上的字还认得出来
  step_close: [{ ...inChrome, promo: ['Customise new tab page'] }, [web, look]], // 上面有个「close」，不是还在加载
  step_picture: [signin, [web, look], blind],
  step_drawn: [{ ...codex, open: 'allow', long: 420 }, [web, { t: 'Continue' }], blind], // 图上写的就是要登录的账号
};
for (const [name, [login, does, given]] of Object.entries(steps)) results[name] = await helped(login, does, given).catch((e) => ({ status: 'broken', error: e.stack }));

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
