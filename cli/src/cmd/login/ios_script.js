// Swipt REPL script for cca iOS remote OAuth login. `cca-core` (swipt_script in ios.rs) sends it on stdin with
// `const CFG = {...};` in front (no secrets in argv/env/files) and, before this file, the part that CFG.phase needs:
// ios_flow.js for the login itself ("start", "collect"), ios_step.js for one step of the helper, a model that goes on where
// the login got stuck ("step"); "probe" and "lock" need neither. What all of them use is here, and what runs is at the end.
// tests/ios_script.mjs runs them against a fake phone (login_script in tests/ios_kit.rs).
// What Claude's pages, Mail and Safari's menus look like was read off iPhone SEs with iOS 27 (2026-12-23), from the
// login page to the callback; "Sign in again" is as Swipt's cca-login skill has it. Chrome and Gmail are from a login on
// one of them (iOS 27.3, 2026-12-24), and so is the page on which Google asks whether the app is its own.

const SAFARI = "com.apple.mobilesafari";
const CHROME = "com.google.chrome.ios";
const MAIL = "com.apple.mobilemail";
const GMAIL = "com.google.Gmail";
const HOME_SCREEN = "com.apple.springboard"; // iOS's own questions belong to it, too

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const browserId = () => (CFG.browser === "safari" ? SAFARI : CHROME);

// Whose page may be typed in, by tool.
const PAGES = {
  claude: /(^|\.)(claude\.ai|claude\.com|anthropic\.com)$/,
  codex: /(^|\.)(openai\.com|chatgpt\.com)$/,
  agy: /(^|\.)google\.com$/,
};

// Where else a login leads: to those who sign somebody in for the tool, and to the page with Antigravity's code.
const ON_THE_WAY =
  /(^|\.)(google\.com|youtube\.com|apple\.com|icloud\.com|live\.com|microsoft\.com|microsoftonline\.com|okta\.com|github\.com|antigravity\.google)$/;

// Trying again is no use, for the script or for the helper: the phone is gone, the app is not installed, the phone does not
// unlock, or swipt does not know the call.
function hopeless(err) {
  const gone = /the device is (not connected|unavailable)|no app with the bundle ID|解锁没有成功|屏幕没有点亮/i;
  return err?.name === "TypeError" || gone.test(String(err?.message || err));
}

function emit(payload) {
  console.log("CCA_IOS_RESULT " + JSON.stringify(payload));
}

async function clearPasteboard() {
  try {
    await device.setPasteboard("");
  } catch (_) {}
}

function visible(el) {
  return Boolean(el && el.point && !el.offScreen && !el.disabled);
}

function walkElements(root, out = [], hidden = () => false) {
  if (!root || hidden(root)) return out;
  out.push(root);
  if (Array.isArray(root.children)) {
    for (const child of root.children) walkElements(child, out, hidden);
  }
  return out;
}

// The app without what iOS shows around it. Chrome's list of tabs is in there at all times, behind the page: what the
// other tabs are called ("localhost", "Check your email") says nothing about this one.
function appElements(snap) {
  const hidden = (e) => e.inert || /^(k?TabGrid|GridCell)/.test(e.identifier || "");
  return walkElements(snap?.root, [], snap?.app === CHROME ? hidden : undefined);
}

function allElements(snap) {
  return walkElements(snap?.system, appElements(snap));
}

function textOf(el) {
  return [el?.label, el?.value, el?.placeholder, el?.identifier]
    .filter((x) => typeof x === "string" && x.length > 0)
    .join(" ");
}

// A button by all the words on it: "Continue" is also in "Continue with Google".
function isButton(el, words) {
  return (
    (el.role === "button" || el.traits?.includes("button")) &&
    !el.disabled &&
    words.test((el.label || "").trim())
  );
}

function findButton(snap, words) {
  return allElements(snap).find((e) => visible(e) && isButton(e, words));
}

const findPassword = (snap) => appElements(snap).find((e) => visible(e) && e.role === "textField" && e.secure);

const CANCEL = /^(Cancel|Close|取消|关闭)$/i; // leaves a browser's address bar as it was

// "Done" in the bar on top of the keyboard. Chrome's list of tabs has one too, at the bottom of the screen.
let screenHeight = 667;
function findDone(snap) {
  const words = /^(Done|Hide keyboard|Close keyboard|完成|隐藏键盘|收起键盘)$/i;
  return allElements(snap).find((e) => visible(e) && isButton(e, words) && e.point[1] < screenHeight * 0.9);
}

// What is in view, and where: the same after a swipe when the page does not move any more.
const places = (snap) =>
  appElements(snap)
    .filter((e) => visible(e) && e.label)
    .map((e) => `${e.label} ${e.value ?? ""} ${e.point}`)
    .join("\n");

// How far down the page is, in percent, and how many screens long: its scroll bar has that.
function scrolled(snap) {
  const bar = appElements(snap).find((e) => e.role === "slider" && /^(Vertical|垂直)/i.test(e.label || ""));
  return { at: parseInt(bar?.value) || 0, pages: Number(bar?.label.match(/\d+/)?.[0]) || 1 };
}

// Bring something on a browser's page to where a tap reaches it. What is off the screen or under the keyboard is not in
// the snapshot at all (Mail has it there, with offScreen), and Safari takes the taps on the 16 points above its toolbar
// for itself (from 0.85 of the height on an iPhone SE, further down on a taller phone). So put the keyboard away and go
// down the page until `find` has it clear of that (`above`) or the page does not move any more. Gives back the last
// snapshot too: what was found in an earlier one has moved. All of them go into `seen`.
async function scrollTo(snap, find, screenInfo, { above = 0.82, most = 5, seen = [] } = {}) {
  for (let i = 0; ; i++) {
    const hit = find(snap);
    if (i === most || (hit && hit.point[1] < screenInfo.height * above)) return { snap, hit };
    const before = findDone(snap) ? null : places(snap);
    if (before && scrolled(snap).at === 100) return { snap, hit };
    snap = await movePage(snap, 0.72, 0.3, screenInfo);
    seen.push(snap);
    if (places(snap) === before) return { snap, hit: find(snap) };
  }
}

// One swipe on a browser's page, along the right edge, where there is nothing to tap. With the keyboard open that can
// type: then put it away instead ("Done" is in the bar on top of it).
async function movePage(snap, from, to, { width, height }) {
  const done = findDone(snap);
  if (done) await tapPoint(done.point, 0);
  else await input.swipe([width * 0.92, height * from], [width * 0.92, height * to], { durationMs: 420 });
  await pause(900);
  return readScreen();
}

// The way to a button that says yes, or puts something off, from the top of the page: whose yes it is can stand further
// up, off the screen by now. `seen` has all of the page as far as the button, for mailsOn. A long swipe at the top
// would load the page again: so near it they are short. Two buttons that belong together can stand one below the other:
// what is under the hit has to be in view, too.
async function seeFromTop(snap, find, screenInfo) {
  const seen = [snap];
  for (let i = 0; i < 15 && scrolled(snap).at > 0; i++) {
    const { at, pages } = scrolled(snap);
    const before = places(snap);
    snap = await movePage(snap, 0.33, at > 30 && pages > 2 ? 0.75 : 0.45, screenInfo);
    seen.push(snap);
    if (places(snap) === before) break;
  }
  return { ...(await scrollTo(snap, find, screenInfo, { above: 0.64, most: 15, seen })), seen };
}

// Tap it there. False: the page does not have it.
async function pressInPage(snap, find, screenInfo) {
  const { hit } = await scrollTo(snap, find, screenInfo);
  if (hit) await tapPoint(hit.point, 1800);
  return Boolean(hit);
}

// Send off what was typed: with the page's button (typing has moved it), or with the return key when there is none or
// the keyboard lies over it. The bar on top of Safari's keyboard has a "Next" of its own, left of "Done": that one only
// goes to the next field.
async function submit(words, screenInfo) {
  const find = (s) => {
    const bar = findDone(s)?.point[1];
    return allElements(s).find((e) => visible(e) && isButton(e, words) && !(Math.abs(e.point[1] - bar) < 20));
  };
  const snap = await readScreen();
  if (find(snap)) return pressInPage(snap, find, screenInfo);
  await input.pressKey("return");
  await pause(1800);
}

async function tapPoint(pt, settleMs = 700) {
  await input.tap(pt);
  if (settleMs > 0) await pause(settleMs);
}

async function longPressPoint(pt, durationMs = 900, settleMs = 650) {
  const [x, y] = pt;
  await input.touch([[[x, y, 0], [x, y, durationMs]]]);
  if (settleMs > 0) await pause(settleMs);
}

// True when it had to unlock the phone.
async function ensureUnlocked() {
  let unlocked = false;
  if (await device.locked.get()) {
    await device.unlock();
    unlocked = true;
    if (await device.locked.get()) {
      throw new Error("iOS 设备自动解锁没有成功");
    }
  }
  if ((await device.displayState.get()) === "off") {
    await input.pressHome();
    await pause(700);
    if (await device.locked.get()) {
      await device.unlock();
      unlocked = true;
      if (await device.locked.get()) {
        throw new Error("iOS 设备唤醒后解锁没有成功");
      }
    }
    if ((await device.displayState.get()) === "off") {
      throw new Error("iOS 设备屏幕没有点亮");
    }
  }
  return unlocked;
}

// swipt keeps its connection for reading the screen open for a second after a read or an unlock. Locking the phone,
// pressing Home or opening an app before it closes can keep the screen from being read and the phone from being
// unlocked from then on (iOS 27.3). Going to another tab, too: "New tab" in Chrome, 0.2 s after a read, was followed by
// no more answers until the phone's accessibility service was restarted.
const waitAxIdle = () => pause(1800);

// Taps what brings another tab to the front, or the list of them.
async function switchTab(point) {
  await waitAxIdle();
  await tapPoint(point, 1200);
}

// The Home button, then Safari's icon. False when the home screen could not be read or does not show the icon.
async function tapSafariIcon() {
  try {
    await input.pressHome();
    await pause(700);
    // Read once only: launching Safari instead is quicker than to go on reading.
    const icon = allElements(await accessibility.snapshot({ scope: "screen" })).find(
      (e) => visible(e) && e.role === "icon" && /^Safari( ?浏览器)?$/.test((e.label || "").trim()),
    );
    if (!icon) return false;
    await waitAxIdle();
    await tapPoint(icon.point, 0);
    return true;
  } catch (_) {
    return false;
  }
}

// Every app launch goes through here. swipt gives the phone 3.5 s; on iOS 27 the answer often comes later
// although the app did open ("context deadline exceeded"), and a cold start can take longer than that too
// ("... is still in front after 3.5s"). So after a timeout go by the app that is in front, and launch again
// only if it is another one, and not too soon: when a launch had come to nothing, another one 4.9 s after the
// timeout did nothing either, 5.5 s after it did. An app that is in front already is not launched at all: that
// takes the whole 3.5 s too.
// From Mail to Safari the first launch of a run always comes to nothing, 16 s in all. Its icon takes 8 s, so from
// another app launch Safari only if that did not work.
// swipt does not know every app that is in front: with Chrome open on the screen it goes on saying "com.apple.springboard"
// (on two iPhone SEs, 2026-12, also after swipt itself was started again), and every launch ends in "still in front". So
// ask the screen as well (onScreen). `unseen` has the apps that only the screen knew, `shown` the app that was on it at
// the last read.
// `url`: what the app is to open; it is launched for that even if it is in front.
const unseen = new Set();
let shown = "";

async function launchApp(bundleId, { restart = false, url } = {}) {
  const front = async () => {
    try {
      return await device.foregroundApplication.get();
    } catch (_) {
      return "";
    }
  };
  const comes = async (ms) => {
    const until = Date.now() + ms;
    while ((await front()) !== bundleId) {
      if (Date.now() >= until) return false;
      await pause(500);
    }
    return true;
  };
  // One more read after a question from iOS is out of the way: what it lay on is only now to be seen.
  let asks = "";
  const onScreen = async () => {
    for (let i = 0; i < 3; i++) {
      const app = await appOnScreen();
      if (app === bundleId) {
        unseen.add(bundleId);
        return true;
      }
      if (app !== HOME_SCREEN) return false;
      const question = await refuseQuestion();
      asks = question.refused ? "" : question.asks;
      if (!question.refused) return false;
    }
    return false;
  };
  const before = await front();
  if (!restart && !url && (before === bundleId || (unseen.has(bundleId) && shown === bundleId))) return;
  await waitAxIdle();
  if (bundleId === SAFARI && before !== HOME_SCREEN) {
    if ((await tapSafariIcon()) && (await comes(3000))) return;
    await waitAxIdle();
  }
  for (let attempt = 1; ; attempt++) {
    shown = "";
    try {
      await device.launchApplication(bundleId, url ? { url } : restart ? { restart } : undefined);
      return;
    } catch (err) {
      const msg = String(err?.message || err);
      // Not installed, locked, disconnected: launching again would not help.
      if (
        /no app with the bundle ID/i.test(msg) ||
        !/context deadline exceeded|still in front/i.test(msg)
      ) {
        throw err;
      }
      // The next try has to be 5.5 s away: one that comes sooner is lost as well. Apple's own apps are always on the list:
      // for them the screen can only show a question that lies over them.
      const ask = attempt > 1 || !bundleId.startsWith("com.apple.");
      for (const ms of ask ? [2600, 2600] : [5500]) {
        if (ask && (await onScreen())) return;
        if (await comes(ms)) return;
      }
      if (attempt === 3) {
        const why = asks ? `手机上有一个系统的提问挡着：「${asks}」` : msg;
        throw Object.assign(new Error(`打开 App 试了 3 次都没成：${why}`), { asks });
      }
      if (await ensureUnlocked()) await waitAxIdle();
    }
  }
}

// The app on the screen, by the screen itself. Only the top of it is read: all of Gmail's can fail on iOS 27
// ("unsupported value: -Inf"). An older swipt does not know `depth`.
async function appOnScreen() {
  for (const options of [{ scope: "frontApp", depth: 1 }, { scope: "frontApp" }]) {
    try {
      shown = (await accessibility.snapshot(options)).app;
      return shown;
    } catch (err) {
      if (err?.name !== "TypeError") return "";
    }
  }
  return "";
}

const SHEET = /^(sheet|alert|dialog)$/;
const SAY_NO =
  /^(Don['’]t (Allow|Use)|Not Now|Later|Ask App Not to Track|Cancel|不允许|不使用|以后|稍后|以后再说|要求 ?App ?不跟踪|取消)$/i;

// Apple's part of a login, for an account that was made with Apple: a page of theirs, or a sheet of the system, and then
// the one that wants the passcode of the phone.
const BY_APPLE =
  /\b(appleid|account)\.apple\.com\b|using\s+your\s+Apple\s+(Account|ID)|Continue\s+with\s+Passcode|Enter\s+((your|iPhone)\s+)?Passcode|Passcode\s+field|使用(你|您)的\s*Apple\s*(账户|帐户|ID)|使用密码继续|输入\s*iPhone\s*的?密码/i;
const APPLE = {
  reason: "apple",
  detail:
    "这个账号是用 Apple 登录的，要人确认：在手机停着的那一页上点「Sign In」或「Continue」，再按触控 ID 或者输锁屏密码",
};

// A button on something of iOS's own, which can have no place on the screen. False: it did not take it.
async function pressTheirs(el) {
  try {
    if (visible(el)) {
      await tapPoint(el.point, 900);
    } else {
      await accessibility.perform(el, "press");
      await pause(900);
    }
    return true;
  } catch (_) {
    return false;
  }
}

// iOS asks about a password, over Safari's page: whether to fill one in, 1 to 2 s after the field got the focus, and
// whether to keep the one that was sent off. The page below reads as before, but the taps and the keys do not reach it.
// Say no: with the button of its own sheet, or one that another process has drawn. The page can have a "Not now", too,
// and Safari has a "Close", while a page is loading.
const OF_PASSWORDS = /^(Fill|Save|Update) Password\b|^Would you like to save this password|(填充|存储|保存|更新).{0,8}密码/i;
async function refusePasswords(els) {
  const asks = (e) => OF_PASSWORDS.test((e.label || "").trim());
  if (!els.some(asks)) return false;
  const sheets = els.filter((e) => SHEET.test(e.role)).map((e) => walkElements(e));
  const theirs = els.filter((e) => !e.offScreen && (e.remote || !e.point));
  const no = [...sheets.filter((all) => all.some(asks)).flat(), ...theirs].find((e) =>
    isButton(e, /^(Not Now|Close|Cancel|以后|关闭|取消)$/i),
  );
  return Boolean(no) && pressTheirs(no);
}

// The same for all that `snap` has, and, once a password was `typed`, for what a read of the screen does not have (see
// sheetOver). True: there was such a question, and it is out of the way.
async function refusedPassword(snap, typed) {
  if (await refusePasswords(allElements(snap))) return true;
  return typed && snap.app === SAFARI && Boolean((await sheetOver({ quick: true })).refused);
}

// Another process has put something over the browser: Apple's part of a login (`apple`), or a question about a
// password, which is told no (`refused`). A read of the whole screen has an empty shell for it, if anything ("Safari",
// 2026-12-24, iOS 27.3): swipt goes into it only when it reads the app in front, and `full`. Where that fails there is
// the picture, but for a `quick` look. One try each: the next look comes soon.
async function sheetOver({ quick = false } = {}) {
  try {
    const { root } = await readAgain(() => accessibility.snapshot({ scope: "frontApp", full: true }), 0);
    const els = walkElements(root);
    if (BY_APPLE.test(els.map(textOf).join("\n"))) return { apple: true };
    if (await refusePasswords(els)) return { refused: true };
  } catch (_) {}
  if (quick) return {};
  try {
    return { apple: BY_APPLE.test((await readText(0)).map((l) => l.text).join("\n")) };
  } catch (_) {
    return {};
  }
}

// iOS asks something of its own ("“Chrome” Would Like to Send You Notifications", "Turn on iMessage?"): that lies over
// every app and takes the taps. Say no, or put it away when it only tells something (one button). Anything else is for a
// person to answer, and so is Apple's part of a login (`apple`).
async function refuseQuestion() {
  let els = [];
  try {
    els = allElements(await accessibility.snapshot({ scope: "screen" }));
  } catch (_) {}
  const sheet = els.find((e) => SHEET.test(e.role) && e.label);
  if (!sheet) return { asks: "", refused: false, icons: els.some((e) => e.role === "icon") };
  const buttons = walkElements(sheet).filter((e) => isButton(e, /./));
  const apple = BY_APPLE.test(walkElements(sheet).map(textOf).join("\n"));
  const no = !apple && (buttons.find((e) => SAY_NO.test(e.label.trim())) || (buttons.length === 1 && buttons[0]));
  return { asks: sheet.label.trim().slice(0, 80), refused: Boolean(no) && (await pressTheirs(no)), apple };
}

// What lies over the browser when `app`, the one in front, is springboard: a question (see refuseQuestion), something
// that sheetOver knows, or something else (`unknown`). Nothing, when it is the home screen with its icons.
async function coveredBy(app) {
  if (app !== HOME_SCREEN) return {};
  const question = await refuseQuestion();
  if (question.asks || question.icons) return question;
  const over = await sheetOver();
  return over.apple || over.refused ? over : { unknown: true };
}

// Every read of the screen goes through here, except in tapSafariIcon, dismissPasteAlertIfPresent, appOnScreen and
// refuseQuestion. Now and then a phone that is fine does not answer one: the app has only just opened, or the
// accessibility service was busy or has just been restarted, and swipt leaves it to the caller to read again. Keep at it
// for 20 s: swipt restarts that service only once an app has answered nothing for 10 s. No use when the phone is gone
// (swipt has already reconnected and read again) or swipt does not know the call (TypeError).
async function readAgain(read, ms = 20000) {
  let until = 0;
  for (let attempt = 1; ; attempt++) {
    try {
      return await read();
    } catch (err) {
      if (hopeless(err)) throw err;
      if (attempt === 1) until = Date.now() + ms;
      if (Date.now() >= until) {
        throw new Error(`手机屏幕上的内容读了 ${attempt} 次都没读到：${String(err?.message || err)}`);
      }
      await pause(2000);
    }
  }
}

async function readScreen(scope = "screen", ms = undefined) {
  const snap = await readAgain(() => accessibility.snapshot({ scope }), ms);
  shown = snap.app;
  return snap;
}

function readText(ms = undefined) {
  return readAgain(async () => (await screen.screenshot()).recognizeText(), ms);
}

async function lockDevice() {
  await clearPasteboard();
  await waitAxIdle();
  let locked = await device.locked.get();
  let display = await device.displayState.get();
  if (!locked && display === "off") {
    await input.pressHome();
    await pause(700);
    locked = await device.locked.get();
    display = await device.displayState.get();
  }
  if (!locked || display !== "off") {
    await input.pressPower();
    await pause(1500);
  }
  locked = await device.locked.get();
  display = await device.displayState.get();
  if (!locked || display !== "off") {
    await pause(900);
    locked = await device.locked.get();
    display = await device.displayState.get();
    if (!locked || display !== "off") {
      await input.pressPower();
      await pause(1600);
      locked = await device.locked.get();
      display = await device.displayState.get();
    }
  }
  return { locked, display };
}

const ALLOW_PASTE = /^(Allow Paste|允许粘贴|允許貼上)$/i;

async function dismissPasteAlertIfPresent() {
  try {
    // Read once only: this alert can be the very reason why the read fails, and the text search below finds it too.
    const snap = await accessibility.snapshot({ scope: "screen" });
    const allowBtn = findButton(snap, ALLOW_PASTE);
    if (allowBtn) {
      await tapPoint(allowBtn.point, 700);
      return true;
    }
  } catch (_) {}
  try {
    const match = await screen.find(ALLOW_PASTE);
    if (match?.center) {
      await tapPoint(match.center, 700);
      return true;
    }
  } catch (_) {}
  return false;
}

// Pastes what is on the clipboard over what the field that has the focus says. iOS asks first whether the app may ("Allow
// Paste"), up to a second later. Until that is answered nothing is in the field, and the clipboard has to stay as it is.
// So look at the field: `there` says whether what is in it is that text. False: it did not get there.
async function pasteOver(there) {
  const isField = (e) => e.focused && /^(textField|textView|searchField)$/.test(e.role);
  for (let attempt = 0; attempt < 3; attempt++) {
    await input.pressKey("cmd+a");
    await pause(150);
    await input.pressKey("cmd+v");
    for (let i = 0; i < 4; i++) {
      await pause(400);
      const snap = await readScreen();
      const allow = findButton(snap, ALLOW_PASTE);
      if (allow) await tapPoint(allow.point, 500);
      else if (allElements(snap).some((e) => isField(e) && there(e.value || ""))) return true;
    }
  }
  return false;
}

// `collapsed`: it takes a tap first.
function findAddressBar(snap) {
  const els = allElements(snap).filter(visible);
  if (snap.app === CHROME) return findChromeAddressBar(els);
  // A page can have a field with "address" in its identifier, too.
  const fields = els.filter((e) => e.role === "textField" || e.role === "searchField");
  const tf =
    fields.find((e) => /^(Address|地址|網址|Search or enter website name)$/i.test((e.label || "").trim())) ||
    fields.find((e) => /UnifiedTabBar|URL|Address/i.test(e.identifier || ""));
  if (tf) return { el: tf, collapsed: false };
  const collapsed = els.find(
    (e) =>
      e.role !== "textField" &&
      (/^(Address|地址|網址)$/i.test((e.label || "").trim()) ||
        /CapsuleNavigationBar|UnifiedTabBar/i.test(e.identifier || "")),
  );
  return collapsed ? { el: collapsed, collapsed: true } : null;
}

// In Chrome it is a field ("textView") only while one types in it. Before that it is a button: the site's name at the top
// of a page, a big one in the middle of a new tab ("Search Google or type URL"), a small one once the page was scrolled.
function findChromeAddressBar(els) {
  const named = (e) =>
    /Address and search bar|Search (Google )?or type (URL|web address)|搜索或输入网址|地址和搜索栏|地址栏|網址列/i.test(
      `${e.label || ""} ${e.placeholder || ""}`,
    ) || /omnibox|location_bar/i.test(e.identifier || "");
  const field = els.find((e) => /^(textView|textField|searchField)$/.test(e.role) && named(e));
  if (field) return { el: field, collapsed: false };
  const button =
    els.find((e) => /^(button|other)$/.test(e.role) && named(e)) ||
    els.find((e) => e.role === "button" && /^Collapsed primary toolbar/i.test(e.label || ""));
  return button ? { el: button, collapsed: true } : null;
}

// Whose page this is, by the address bar; "" when that is not to be seen.
function hostOf(snap) {
  const words = ((snap && findAddressBar(snap)?.el.value) || "").replace(/[^\x21-\x7e]+/g, " ").trim();
  return words.match(/^(?:https?:\/\/)?((?:[a-z0-9-]+\.)+[a-z]{2,})(?=[:/\s]|$)/i)?.[1].toLowerCase() || "";
}

// The same with the address bar brought back first: the keyboard hides Safari's, and Chrome's folds up after a scroll.
async function seeHost(snap) {
  for (let i = 0; i < 2 && !hostOf(snap); i++) {
    const bar = findAddressBar(snap);
    const next = findDone(snap) || (bar?.collapsed && bar.el);
    if (!next) break;
    await tapPoint(next.point, 900);
    snap = await readScreen();
  }
  return { snap, host: hostOf(snap) };
}

// What a page says, without the browser's own buttons (their names are short, but for two of Chrome's), the scroll bars
// and the status bar.
function pageWords(snap) {
  const own = /^(Address and search bar|Collapsed primary toolbar)/i;
  const words = appElements(snap).map((e) => (e.role === "slider" ? "" : (e.label || "").trim()));
  return new Set(words.filter((w) => w.length > 12 && !own.test(w)));
}

// Whether the page has come: in Chrome it is empty for the first seconds, while the address bar has its name already.
// One that somebody has scrolled is there, too, whatever is in view.
const hasCome = (snap) =>
  scrolled(snap).at > 0 ||
  appElements(snap).some(
    (e) =>
      visible(e) &&
      e.label &&
      /^(text|heading|link|button|textField)$/.test(e.role) &&
      e.point[1] > 60 &&
      e.point[1] < screenHeight * 0.9, // between the bars
  );

const titlesOn = (snap) =>
  allElements(snap)
    .filter((e) => visible(e) && e.role === "heading" && e.label)
    .map((e) => e.label.trim());

// The page that is to go now (`old`, for oldPageStays): what it says, in all the views of it, and whose it is.
const leaving = (...snaps) => ({
  words: new Set(snaps.flatMap((s) => [...pageWords(s)])),
  titles: new Set(snaps.flatMap(titlesOn)),
  host: snaps.map(hostOf).find(Boolean) || "",
  code: snaps.map(codeOn).find(Boolean) || "",
  at: Date.now(),
});

// Safari offers to stop loading (its button is called "Close", but so are others), Chrome has a bar for it, and Google's
// pages one of their own.
const isComing = (snap) =>
  isLoading(snap) ||
  allElements(snap).some((e) => e.identifier === "StopButton" || (visible(e) && e.role === "progressIndicator"));

// A browser goes on showing the page before until the new one arrives, 3 to 7 seconds on a real phone. A login that
// failed left its last page there: that page says nothing about this login, and a tap on it would be lost. And after a
// tap or a password it is not a new page that asks again. Go by the headings: Google's pages have half of their words
// in common. Without any, by the words, and by the view that has less of them: the keyboard hides some, and so does a
// scroll. A view with none at all is no new page yet.
function oldPageStays(snap, old) {
  const titles = titlesOn(snap);
  const words = pageWords(snap);
  const kept = [...words].filter((w) => old.words.has(w)).length;
  const byTitle = titles.length > 0 && old.titles.size > 0;
  const few = words.size > 0 && kept <= Math.min(words.size, old.words.size) / 2;
  if (byTitle ? titles.some((t) => !old.titles.has(t)) : few) return false;
  // The new page may say the same. By now it is there, unless the browser is still loading.
  return Date.now() - old.at < (isComing(snap) ? 30000 : 10000);
}

// A page that no login leads to, or none: Safari's address bar is there, with no address in it.
function isElsewhere(snap) {
  const host = hostOf(snap);
  if (host) return !PAGES[CFG.tool].test(host) && !ON_THE_WAY.test(host);
  const bar = snap.app === SAFARI && findAddressBar(snap);
  return Boolean(bar) && !bar.collapsed && !/localhost|\w[.:]\w/.test(bar.el.value || "");
}

// Gives back what the page before said, for oldPageStays.
async function openUrlInBrowser(bundleId, url, screenInfo) {
  await launchApp(bundleId);
  await pause(1400);
  if (bundleId === CHROME) return openUrlInChrome(url);

  try {
    if (url) await device.setPasteboard(url);
    let snap = await readScreen();
    const before = [snap];

    // What hides the address bar: the keyboard, still open on the page before.
    const done = !findAddressBar(snap) && findDone(snap);
    if (done) {
      await tapPoint(done.point, 900);
      snap = await readScreen();
      before.push(snap);
    }

    let bar = findAddressBar(snap);
    if (bar?.collapsed) {
      await tapPoint(bar.el.point, 600);
      snap = await readScreen();
      bar = findAddressBar(snap);
    }

    const barPoint = bar?.el?.point || [screenInfo.width * 0.5, screenInfo.height * 0.93];

    await longPressPoint(barPoint, 900, 650);
    await dismissPasteAlertIfPresent();
    snap = await readScreen();
    const pasteAndGo = allElements(snap).find(
      (e) =>
        visible(e) &&
        /^(Paste and Go|粘贴并前往|貼上並前往|Paste and Search)$/i.test((e.label || "").trim()),
    );
    if (pasteAndGo) {
      await tapPoint(pasteAndGo.point, 1200);
      await dismissPasteAlertIfPresent();
      return leaving(...before);
    }

    // Fallback: focus address textField, paste URL, and press return.
    await tapPoint(barPoint, 550);
    await openTyped(url);
    return leaving(...before);
  } finally {
    await clearPasteboard();
  }
}

// What Chrome shows of its own over a page or a new tab: to be made the default browser, to try its new toolbar, to choose
// what is on a new tab, the keyboard of the page before.
async function clearChrome(snap) {
  for (let i = 0; i < 5 && !findAddressBar(snap); i++) {
    const no =
      snap.app === CHROME &&
      (findButton(
        snap,
        /^(No,? thanks|Not now|Skip|Close|Got it|Maybe later|Don['’]t sign in|Stay signed out|Use without an account|不用了|暂不登录|跳过|关闭|知道了|以后再说)$/i,
      ) ||
        findDone(snap));
    if (no) await tapPoint(no.point, 1200);
    else if (snap.app === CHROME || !(await refuseQuestion()).refused) break;
    snap = await readScreen();
  }
  return snap;
}

// The address bar has been tapped: puts the address in and opens it. Not with accessibility.setText: that wants to tap the
// field first, and Chrome lays its suggestions over it ("would reach the element with the identifier
// OmniboxPopupTableViewAccessibilityIdentifier"). And no return key before the address is there (Safari may leave out how
// it begins): an empty field opens nothing, and Chrome goes back to the new tab.
async function openTyped(url) {
  if (url) await device.setPasteboard(url);
  const there = (says) => (url ? says.trim().endsWith(url.replace(/^https?:\/\//, "")) : Boolean(magicLinkIn(says)));
  if (!(await pasteOver(there))) {
    await leaveAddressBar();
    throw new Error("网址粘贴不进浏览器的地址栏");
  }
  await input.pressKey("return");
  await pause(1200);
}

async function openUrlInChrome(url) {
  let snap = await clearChrome(await readScreen());
  const before = leaving(snap);
  let bar = findAddressBar(snap);
  for (let i = 0; i < 3 && bar?.collapsed; i++) {
    await tapPoint(bar.el.point, 900);
    snap = await readScreen();
    bar = findAddressBar(snap);
  }
  if (!bar || bar.collapsed) {
    const title = pageTitle(snap);
    throw new Error(`Chrome 里找不到地址栏${title && `，停在「${title}」`}`);
  }
  try {
    await openTyped(url);
  } finally {
    await clearPasteboard();
  }
  return { ...before, at: Date.now() };
}

// The login page, in Chrome in a tab of its own. Gives back what the page before said, for oldPageStays.
function openLoginPage(screenInfo) {
  const bundleId = browserId();
  const open = bundleId === CHROME ? openInNewTab : openUrlInBrowser;
  return open(bundleId, CFG.url, screenInfo, { first: true });
}

// The address in a tab of its own. Gives back what openUrlInBrowser does; null: there is no new tab.
// `url` null: it is on the clipboard. `first`: for the login itself, where the only tab there is will do.
async function openInNewTab(bundleId, url, screenInfo, { first = false } = {}) {
  await launchApp(bundleId);
  await pause(1400);
  if (bundleId === CHROME && url && (await startChromeWith(url))) return leaving();
  if (!(await newTab(bundleId, { first })) && !first) return null;
  return openUrlInBrowser(bundleId, url, screenInfo);
}

// Chrome opens the address that it is started with in a tab of its own, at the end of the list, or in the one in front when
// that is a new tab. That spares the address bar and the question about pasting. False: swipt is too old for it, or nothing
// came of it.
async function startChromeWith(url) {
  const { snap, tabs, add } = await chromeButtons();
  if (!tabs) return false;
  const fresh = onNewTab(snap);
  if (fresh && tabs.value !== "1") {
    // It can be anywhere in the list, and closeTab wants the login's tab at the end.
    if (!add) return false;
    await switchTab(add.point);
  }
  try {
    await launchApp(CHROME, { url: url.replace(/^http/, "googlechrome") });
  } catch (err) {
    if (err?.name === "TypeError") return false;
    throw err;
  }
  for (let i = 0; i < 4; i++) {
    const now = await chromeButtons();
    if (now.tabs && !onNewTab(now.snap) && (fresh || Number(now.tabs.value) > Number(tabs.value))) return true;
    await pause(1200);
  }
  return false;
}

// "New tab" and "All tabs" are at the bottom of the screen in Chrome. They are not there while the keyboard is open, for
// the page or for the address, or when the toolbar has folded up after a scroll (a tap on what is left brings it back).
async function chromeButtons() {
  for (let i = 0; i < 4; i++) {
    const snap = await clearChrome(await readScreen());
    const tabs = findButton(snap, /^(All tabs|Show tabs|所有标签页|显示标签页)$/i);
    const add = findButton(snap, /^(New tab|Create new tab|新标签页|新建标签页|打开新的标签页)$/i);
    if (tabs || add) return { snap, tabs, add };
    const bar = findAddressBar(snap);
    const leave = bar && !bar.collapsed && findButton(snap, CANCEL);
    const next = findDone(snap) || leave || bar?.el;
    if (next) await tapPoint(next.point, 900);
    else await pause(900);
  }
  return {};
}

async function newTab(bundleId, { first = false } = {}) {
  if (bundleId !== CHROME) return pickFromTabsMenu(/^(New Tab|新建标签页|新增分頁)$/i);
  const { tabs, add } = await chromeButtons();
  if (first && tabs?.value === "1") return true;
  if (add) await switchTab(add.point);
  return Boolean(add);
}

// Close this tab, back to the one that was open before it. In Chrome that is the one before it in the list of tabs, where
// a new one goes to the end: so the login has a tab of its own there (newTab), and the link in the mail the next one.
async function closeTab(bundleId) {
  if (bundleId !== CHROME) return pickFromTabsMenu(/^(Close This Tab|Close Tab|关闭此标签页|關閉此分頁)$/i);
  const place = (e) => Number((e.identifier || "").match(/^GridCellIdentifierPrefix(\d+)$/)?.[1] ?? -1);
  let closed = false;
  for (let i = 0; i < 6; i++) {
    const snap = await readScreen();
    if (findAddressBar(snap)) {
      if (closed) return true;
      const { tabs } = await chromeButtons();
      if (tabs) await switchTab(tabs.point);
      continue;
    }
    // No address bar: this is the list now, not a page over it.
    const [last, before] = walkElements(snap.root)
      .filter((e) => visible(e) && place(e) >= 0)
      .sort((a, b) => place(b) - place(a));
    const close =
      !closed && last && walkElements(last).find((e) => visible(e) && e.identifier === "GridCellCloseButtonIdentifier");
    if (close) await switchTab(close.point);
    else if (last) await switchTab((closed ? last : before || last).point);
    else await pause(900);
    closed = Boolean(closed || close || last);
  }
  return false;
}

function matchCallbackString(raw) {
  const s = typeof raw === "string" ? raw.trim() : "";
  // Safari leaves "http://" out of the address, on the screen and in what is copied from there.
  const url = s.match(
    /(https?:\/\/)?(localhost:\d+|127\.0\.0\.1:\d+|antigravity\.google)\/[^\s"'<>]*[?&](?:code|error)=[^\s"'<>]+/i,
  );
  if (url) return url[1] ? url[0] : `${/^a/i.test(url[2]) ? "https" : "http"}://${url[0]}`;
  if (/^[A-Za-z0-9._~-]{16,}#[A-Za-z0-9._~-]{16,}$/.test(s)) {
    if (!CFG.state || s.endsWith("#" + CFG.state)) return s;
  }
  // A whole one of Google's has 73 characters. On a phone that is two lines, and a page can give them one by one.
  if (CFG.tool === "agy" && /^4\/[\w.~-]{58,}$/.test(s)) {
    return s;
  }
  return null;
}

function callbackOnScreen(snap) {
  for (const el of allElements(snap)) {
    for (const candidate of [el.value, el.url, el.label]) {
      const hit = matchCallbackString(candidate);
      if (hit) return hit;
    }
  }
  return null;
}

// Puts the address bar back as it was before the tap on it.
async function leaveAddressBar() {
  const leave = allElements(await readScreen()).find(
    (e) => visible(e) && (e.identifier === "CancelBarItemButton" || isButton(e, CANCEL)),
  );
  if (leave) await tapPoint(leave.point, 300);
}

// The address bar shows the host only. Tapped, it has the whole address.
async function readFocusedAddressUrl(snap) {
  const bar = findAddressBar(snap);
  if (!bar?.el?.point) return null;
  await tapPoint(bar.el.point, 550);
  let hit = null;
  try {
    hit = callbackOnScreen(await readScreen());
    if (!hit) {
      // Copy focused URL via cmd+a / cmd+c and immediately scrub pasteboard.
      try {
        await clearPasteboard();
        await input.pressKey("cmd+a");
        await pause(150);
        await input.pressKey("cmd+c");
        await pause(300);
        hit = matchCallbackString(await device.pasteboard());
      } finally {
        await clearPasteboard();
      }
    }
    await leaveAddressBar(); // this run may go on here, and the next login on this phone starts here
  } catch (_) {}
  return hit;
}

async function extractCallback(snap) {
  const shown = callbackOnScreen(snap);
  if (shown) return shown;

  const els = allElements(snap);
  const joined = els.map(textOf).join("\n");
  const looksLikeLocalhostRefused =
    /(can|couldn)[’']t connect to the\sserver|cannot connect to server|this site can[’']t be reached|ERR_CONNECTION_REFUSED|无法连接服务器|打不开网页|localhost|127\.0\.0\.1/i.test(
      joined,
    );
  const looksLikeAgyCallback =
    CFG.tool === "agy" && /antigravity\.google|paste this code|将此代码粘贴|將此程式碼貼上/i.test(joined);
  const looksLikeClaudeCodePage =
    CFG.tool === "claude" &&
    /Authentication Code|Paste this into Claude Code|oauth\/code\/callback/i.test(joined);

  if (looksLikeAgyCallback || looksLikeClaudeCodePage) {
    const copyBtn = els.find(
      (e) =>
        visible(e) &&
        isButton(
          e,
          /^(Copy|Copy code|Copy Authentication Code|Copy to clipboard|复制|复制代码|复制授权码|复制到剪贴板|複製到剪貼簿)$/i,
        ),
    );
    if (copyBtn) {
      try {
        await clearPasteboard();
        await tapPoint(copyBtn.point, 500);
        const pb = ((await device.pasteboard()) || "").trim();
        const hit = matchCallbackString(pb);
        if (hit) return hit;
        if (
          CFG.tool === "agy" &&
          pb.length >= 12 &&
          /^[\x21-\x7e]+$/.test(pb) &&
          !/^https?:\/\//i.test(pb)
        ) {
          return pb;
        }
      } finally {
        await clearPasteboard();
      }
    }
  }

  return looksLikeLocalhostRefused ? readFocusedAddressUrl(snap) : null;
}

// Antigravity's page takes the code out of its address at once, and writes it on the page. Loaded again (the phone was
// locked for long, say) it has none.
const codeGone = (snap) =>
  CFG.tool === "agy" &&
  allElements(snap).some((e) => /^(No authorization code found|未找到授权码|未找到授權碼)/i.test(e.label || ""));

// The code that it writes there, put together again when it takes more than one line; "" when there is none.
function codeOn(snap) {
  const says = appElements(snap).map((e) => (e.label || "").trim());
  const code = says.filter(Boolean).join("\n").match(/^4\/[\w.~-]*(\n[\w.~-]+)*$/m);
  return code ? code[0].replace(/\n/g, "") : "";
}

// The page as an earlier login has left it: the code on it was there `before`. "Copy to clipboard" would hand out that
// old one.
const codeOfBefore = (snap, before) => CFG.tool === "agy" && Boolean(before.code) && codeOn(snap) === before.code;

function detectHumanChallenge(snap) {
  return challengeIn(allElements(snap).map(textOf).join("\n"), Boolean(findPassword(snap)));
}

// Checks that only a person may pass. `password`: the page has a field for one. Google writes "To continue, first
// verify it's you" over that, too. OpenAI hands an account that was made with Apple over to Apple, and sends it no code
// by mail.
function challengeIn(joined, password) {
  if (
    /\byou(['’]| a)re (a )?(human|real person|not a robot)\b|\bI(['’]| a)m (a )?(human|not a robot)\b|\btype the (text|characters) you|hCaptcha|reCAPTCHA|Cloudflare|Turnstile|人机(身份)?验证|(确认|证明)(你|您)(是|不是)(真人|机器人)|安全验证/i.test(
      joined,
    )
  ) {
    return {
      reason: "captcha",
      detail: "登录页出现了人机验证，已保持手机亮屏停在该页面，未做任何点击",
    };
  }
  if (
    /2-Step Verification|两步验证|Check your Google Pixel|Check your iPhone|Tap Yes on (your|the prompt)|Open the (Gmail|Google) app/i.test(
      joined,
    ) ||
    (!password && /Verify (that )?it['’]s you|验证您的身份/i.test(joined))
  ) {
    return {
      reason: "verify",
      detail: "登录页要求在手机上完成两步验证，已保持手机亮屏停在该页面",
    };
  }
  return BY_APPLE.test(joined) ? APPLE : null;
}

// OpenAI does not know this address and wants to make an account, with a password that is still to be chosen.
const wantsSignUp = (snap) =>
  Boolean(findPassword(snap)) &&
  appElements(snap).some((e) =>
    /^(Create your account|Set your password|创建(你|您)的[账帐][户号]|设置(你|您)的密码)/i.test((e.label || "").trim()),
  );

// The button on the last page of Google's or OpenAI's that says yes to the login, and the one that puts off something
// that they want on the way (a passkey, a phone number to get back in with): next to that one "Continue" is a yes to
// something else.
const SAY_YES = /^(Continue|Authorize|Allow|Accept|Sign in|继续|授权|允许|登录|繼續|授權|允許|登入)$/i;
const PUT_OFF = /^(Not now|No,? thanks|Skip|Later|Maybe later|Remind me later|Do this later|以后再说|暂不|跳过|不用了)$/i;

// The addresses on the page, as far as `snaps` show it: is CFG.email there, and whose are they if it is not? Google
// takes no notice of dots, nor of what follows a plus.
const mailsOn = (...snaps) => mailsIn(snaps.flatMap(appElements).flatMap((e) => [e.label || "", e.value || ""]));

function mailsIn(words) {
  const plain = (mail) => {
    const [name, at] = mail.toLowerCase().split("@");
    return /^g(oogle)?mail\.com$/.test(at) ? `${name.replace(/\+.*|\./g, "")}@gmail.com` : `${name}@${at}`;
  };
  const all = words.flatMap((w) => w.match(/[\w.%+-]+@[\w-]+(\.[\w-]+)+/g) || []);
  const ours = !CFG.email || all.some((mail) => plain(mail) === plain(CFG.email));
  return { ours, others: ours ? [] : all };
}

// The link in Claude's mail; Gmail may hand it out wrapped in one of Google's own.
function magicLinkIn(text) {
  let s = text || "";
  try {
    s += " " + decodeURIComponent(s.match(/google\.[a-z.]+\/url\?(?:[^\s"']*&)?q=([^&\s"']+)/i)?.[1] || "");
  } catch (_) {}
  return s.match(/https:\/\/claude\.ai\/magic-link#[^\s"'<>]+/i)?.[0] || null;
}

// Is this Claude's mail to an earlier attempt? In the subject it says to the second when it was sent ("… is here | 2026-12-23
// 16:42:13"), by the clock of the place where the phone is; the text read off a picture may lack the blank. Time zones are
// whole quarters of an hour apart, and the list has told already that the mail is a few minutes old at most: so the rest of
// a quarter is enough. askedAt as in justArrived.
function ofEarlierAttempt(text, askedAt) {
  const sent = (text || "").match(/(20\d\d)-(\d\d)-(\d\d)\s*(\d\d):(\d\d):(\d\d)/)?.slice(1).map(Number);
  if (!sent) return false;
  const [quarter, slack] = [900000, 60000]; // the clocks may differ a little
  const since = Date.now() - Date.UTC(sent[0], sent[1] - 1, sent[2], sent[3], sent[4], sent[5]) + slack;
  const age = (((since % quarter) + quarter) % quarter) - slack;
  return age > (askedAt ? Date.now() - askedAt + 20000 : 600000);
}

// What an opened message has for us. The button in Claude's mail says no more than "Sign in": the address is in the
// element's url, and on a small phone the button is below the edge of the screen.
async function readMessage(wantLink) {
  for (let i = 0; i < 4; i++) {
    const els = allElements(await readScreen());
    if (els.some((e) => e.identifier === "Mail.messageList")) return null; // did not open
    for (const el of els) {
      const magicLink = wantLink && magicLinkIn(`${el.url || ""} ${textOf(el)}`);
      if (magicLink) return { magicLink };
      const code = !wantLink && textOf(el).match(/\b\d{6}\b/)?.[0];
      if (code) return { code };
    }
    await pause(1200); // the text can come a little later
  }
  if (!wantLink) {
    // Also try OCR, in case the code is rendered inside a web view.
    try {
      const m = (await readText()).map((l) => l.text).join("\n").match(/\b\d{6}\b/);
      if (m) return { code: m[0] };
    } catch (_) {}
  }
  return null;
}

// Gmail by the words in the picture: one of these is there when it shows a list of mails, and this puts away what it wants
// to tell first.
const GMAIL_LIST = /^(Primary|Search in mail|Compose|主要|在邮件中搜索|写邮件)$/i;
const GMAIL_NO = /^(Got it|Skip|Not now|No,? thanks|知道了|跳过|以后再说|不用了)$/i;

// The button in Claude's mail is below the edge of the screen, and only a long press gives away where it leads. "Copy Link"
// puts an address on the clipboard, not a text, and swipt reads only text: then it is `copied`, for the browser to paste.
async function readGmailMessage(wantLink, askedAt, screenInfo) {
  const { width, height } = screenInfo;
  for (let i = 0; i < 4; i++) {
    const lines = (await readText()).filter((l) => l.center && l.text);
    // The tap on the mail came to nothing: the list is still there, and must not be taken for the mail.
    if (lines.some((l) => GMAIL_LIST.test(l.text.trim()))) return { list: true };
    const text = lines.map((l) => l.text).join("\n");
    if (ofEarlierAttempt(text, askedAt)) return null;
    if (!wantLink) {
      const code = text.match(/\b\d{6}\b/)?.[0];
      if (code) return { code };
      await pause(1200);
      continue;
    }
    const button = lines.find(
      (l) => /^Sign\s*in$/i.test(l.text.trim()) && l.center[1] > 110 && l.center[1] < height * 0.82,
    );
    if (!button) {
      await input.swipe([width * 0.5, height * 0.72], [width * 0.5, height * 0.38], { durationMs: 450 });
      await pause(1500);
      continue;
    }
    let copied = false;
    try {
      await clearPasteboard();
      await longPressPoint(button.center, 950, 1300);
      const copy = (await readText()).find((l) => /Copy\s*Link|拷贝链接|复制链接/i.test(l.text || ""));
      if (copy) {
        await tapPoint(copy.center, 800);
        const says = await device.pasteboard();
        const magicLink = magicLinkIn(says);
        if (magicLink) return { magicLink };
        copied = !says;
        if (copied) return { copied };
      } else {
        await tapPoint([width * 0.5, 40], 900); // away with whatever that was
      }
    } finally {
      if (!copied) await clearPasteboard();
    }
  }
  return null;
}

// Pick an item of the menu under Safari's Tabs button (a long press). The button is not there while the keyboard is open
// (the page that asks for the code), or when the toolbar has folded up after a scroll (a tap on what is left of it brings
// it back). "Close This Tab" is right under "Close All 38 Tabs".
async function pickFromTabsMenu(words) {
  const tabsWords = /^(Tabs|标签页|分頁|\d+\s+tabs?)/i;
  for (let i = 0; i < 3; i++) {
    let snap = await readScreen();
    if (!findButton(snap, tabsWords)) {
      const bar = findAddressBar(snap);
      const inTheWay = findDone(snap) || (bar?.collapsed && bar.el);
      if (inTheWay) {
        await tapPoint(inTheWay.point, 900);
        snap = await readScreen();
      }
    }
    const tabs = findButton(snap, tabsWords);
    if (tabs) {
      await longPressPoint(tabs.point, 900, 900);
      const item = allElements(await readScreen()).find(
        (e) => visible(e) && words.test((e.label || "").trim()),
      );
      if (item) {
        await switchTab(item.point);
        return true;
      }
    }
    await pause(800);
  }
  return false;
}

// The link in Claude's mail shows six digits, to be typed where the login started. So open it in a second tab and
// close that one again. "Sign in here instead" on that page is not for us: it signs in the browser only, and the
// login then asks to sign in again.
// `magicLink` null: it is on the clipboard.
async function extractClaudeSixDigitViaSecondTab(bundleId, magicLink, screenInfo) {
  let opens = false;
  try {
    opens = Boolean(await openInNewTab(bundleId, magicLink, screenInfo));
    if (!opens) return null;
  } catch (err) {
    if (hopeless(err) || err?.asks) throw err;
  } finally {
    await clearPasteboard();
  }
  let sixDigit = null;
  const deadline = Date.now() + 20000;
  while (opens && !sixDigit && Date.now() < deadline) {
    await pause(1200);
    const snap = await readScreen();
    const challenge = detectHumanChallenge(snap);
    if (challenge) return { challenge };
    for (const el of allElements(snap)) {
      const m = (el.label || el.value || "").trim().match(/^(\d{6})$/);
      if (m) sixDigit = m[1];
    }
  }

  await closeTab(bundleId);
  return sixDigit ? { code: sixDigit } : null;
}

// The password, without what iOS lays over Safari's page then (see refusePasswords): the return key has to reach the
// page.
async function fillPassword(el) {
  const there = await fillTextField(el, CFG.password);
  if (there && browserId() === SAFARI) {
    await pause(1500);
    await refusedPassword(await readScreen(), true);
  }
  return there;
}

// A field of a page. False: the text did not get there.
async function fillTextField(el, text) {
  try {
    await accessibility.setText(el, text);
    await pause(400);
    return true;
  } catch (_) {}
  try {
    await tapPoint(el.point, 450);
    await device.setPasteboard(text);
    // A field for a password shows a dot for each character.
    return await pasteOver((says) => (el.secure ? says.length === text.length : says === text));
  } finally {
    await clearPasteboard();
  }
}

// Where a page wants the code from the mail; the browser's own address field is not it.
function findCodeField(snap) {
  return allElements(snap).find(
    (e) =>
      visible(e) &&
      e.role === "textField" &&
      !/Address|Search/i.test(`${e.label || ""} ${e.identifier || ""}`),
  );
}

// A new tab of Chrome's: no page is open in it.
const onNewTab = (snap) =>
  snap.app === CHROME && allElements(snap).some((e) => e.identifier === "kNTPFakeOmniboxAccessibilityButton");

// What the page calls itself, for the person who reads why it stopped here.
function pageTitle(snap) {
  if (onNewTab(snap)) return "新标签页"; // its headings are Chrome's own ("Chrome Tips")
  return (titlesOn(snap)[0] || "").slice(0, 60);
}

const isLoading = (snap) => allElements(snap).some((e) => visible(e) && /\bLoading\b/i.test(textOf(e)));

const AUTHORIZE = /^(Authorize|Allow|授权|允许)$/i;
const findAuthorize = (snap) => findButton(snap, AUTHORIZE);

function signedInAs(snap) {
  const words = allElements(snap).map(textOf).join("\n");
  return words.match(/Signed in as\W*([\w.%+-]+@[\w.-]+\.[a-z]{2,})/i)?.[1];
}

// Claude's consent page is longer than the screen of a small phone: the button is below the edge, and the account that
// it is for is below the button. See both before the tap: the browser may be signed in as somebody else.
async function seeConsent(snap, screenInfo) {
  let account = signedInAs(snap);
  const down = await scrollTo(
    snap,
    (s) => {
      account = account || signedInAs(s);
      return account && findAuthorize(s);
    },
    screenInfo,
  );
  return { button: down.hit || findAuthorize(down.snap), account };
}

// Why this page of Claude's cannot log the account in; null when nothing speaks against it. Either the browser is signed
// in as somebody else (`account`, as far as it is known), or nobody can log this account in now: it is on hold or under
// review, or it has no plan that includes Claude Code (that page wants somebody to pay first). Then pass on what the page
// says. Whose account that is stands further down on it, as on the consent page.
async function accountStop(snap, account, screenInfo) {
  const stop = [
    [
      /\bwe(['’]re| are)? review(ing)? your account|\byour account (is|was|has been) (put )?(on hold|disabled|suspended|banned)/i,
      "在审核，或者被停用了，现在登录不了",
    ],
    [/\bClaude Code is included in\b/i, "没有能用 Claude Code 的套餐，买了套餐再登录"],
  ]
    .map(([words, why]) => ({ why, line: allElements(snap).find((e) => words.test(e.label || "")) }))
    .find(({ line }) => line);
  if (stop && !account) {
    const findLine = (s) => allElements(s).find((e) => visible(e) && /Signed in as/i.test(textOf(e)));
    account = signedInAs((await scrollTo(snap, findLine, screenInfo)).snap);
  }
  if (CFG.email && account && account.toLowerCase() !== CFG.email.toLowerCase()) {
    await clearPasteboard();
    return { status: "error", error: `手机浏览器当前登录的是 ${account}，不是 ${CFG.email}` };
  }
  if (!stop) return null;
  const says = [...new Set([pageTitle(snap), stop.line.label.trim()])].filter(Boolean).join(". ");
  return { status: "error", error: `这个 Claude 账号${stop.why}。手机上写着：「${says.slice(0, 300)}」` };
}

// `stuck`: the login had got going, and somebody who sees the screen may get past what stopped it.
let going = false;
try {
  const info = await device.info();
  if (CFG.expectedName && info.name !== CFG.expectedName) {
    throw new Error(
      `连上的设备是 ${info.name}，不是预期的 ${CFG.expectedName}`,
    );
  }

  if (CFG.phase === "probe") {
    const locked = await device.locked.get();
    const display = await device.displayState.get();
    const frontApp = await device.foregroundApplication.get();
    emit({
      status: "ok",
      device: info.name,
      model: info.model,
      os: info.os,
      locked,
      display,
      frontApp,
    });
  } else if (CFG.phase === "lock") {
    const state = await lockDevice();
    emit({ status: "ok", device: info.name, ...state });
  } else {
    await ensureUnlocked();
    screenHeight = info.screen.height;
    going = true;
    const res = await (CFG.phase === "step" ? runStep(info.screen) : runOAuthFlow(info.screen));
    emit({ device: info.name, ...res });
  }
} catch (err) {
  await clearPasteboard();
  if (err?.asks) {
    const detail = `手机上有一个系统的提问挡着：「${err.asks}」，请在手机上回答它`;
    emit({ status: "need_human", reason: "question", detail });
  } else {
    emit({ status: "error", error: String(err?.message || err), stuck: going && !hopeless(err) });
  }
}
