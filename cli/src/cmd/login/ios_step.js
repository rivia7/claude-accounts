// One step for the helper, for ios_script.js: a model that sees the phone and goes on where the login got stuck.
// ios_agent.rs starts it and sends here what it calls for, one run of swipt each: CFG.step says what to do, and "seen"
// gives back what there is to see after that. What it may do is decided here, by what is on the screen at that moment, and
// not left to what it was told: it can be wrong, and a page or a mail could talk it into something. It never gets to see
// the callback, the password or the digits behind the link in a mail.

// No login needs these: they delete or cost something, or log in some other way than with the mail that is asked for.
const NEVER =
  /\b(delete|remove|erase|sign ?out|log ?out|sign ?up|switch account|forgot|reset|buy|purchase|subscribe|upgrade|pay|payment|see plans|check ?out|free trial|show password|close all|try another way|passkey)\b|^(share|decline)\b|\bcreate (an |your )?account\b|删除|移除|退出|注销|登出|注册|创建.{0,3}[账帐]|切换[账帐]|忘记|重置|购买|订阅|升级|付款|支付|试用|显示密码|(关闭|关掉)(全部|所有)|全部关闭|^共享|^分享|尝试其他方式|通行密钥/i;
const OTHER_WAY =
  /\bwith (a |your )?(google|apple|microsoft|facebook|github|sso|phone|work|device)\b|(使用|通过|用) ?(Google|谷歌|Apple|苹果|Microsoft|微软|手机|电话|SSO)/i;

// In a mail app: only to find a mail and to open it.
const NOT_IN_MAIL =
  /\b(delete|trash|bin|archive|junk|spam|move|reply|forward|send|compose|new message|flag|mark|edit|select|unsubscribe|block|print|share|remove|manage|add another)\b|删除|废纸篓|归档|垃圾|移动|移到|回复|转发|发送|撰写|写邮件|新邮件|旗标|标记|编辑|选择|退订|屏蔽|打印|共享|移除|管理|添加/i;

const CONTROL = /^(button|link|cell|icon|textField|searchField|textView|checkBox|switch|menuItem|tab|slider)$/;

const short = (text, most) => {
  const line = String(text || "").replace(/\p{Cf}/gu, "").replace(/\s+/g, " ").trim(); // Safari puts an invisible mark before a host
  return line.length > most ? `${line.slice(0, most)}…` : line;
};

// What the model must not be shown: where an address leads (only whose it is), the login's state, the password.
function mask(text) {
  let s = String(text || "").replace(/(https?:\/\/)?((?:[\w-]+\.)+[a-z]{2,}|localhost|127\.0\.0\.1)(:\d+)?\/\S*[?#]\S*/gi, "$2/…");
  for (const secret of [CFG.state, CFG.password]) if (secret?.length > 7) s = s.split(secret).join("…");
  return s;
}

const wordsOf = (item) => [item?.label, item?.value].filter(Boolean).join(" ");
const away = (item, [x, y]) => Math.hypot(item.at[0] - x, item.at[1] - y);

// The elements on the screen, from top to bottom: what can be tapped, typed in or read.
function listed(snap) {
  const els = appElements(snap);
  const inSheet = new Map(); // in a question that lies over the app: is this the only button?
  for (const sheet of els.filter((e) => /^(sheet|alert)$/.test(e.role))) {
    const buttons = walkElements(sheet).filter((e) => isButton(e, /./));
    for (const b of buttons) inSheet.set(b, buttons.length === 1);
  }
  const out = [];
  for (const el of els) {
    if (!el.point || el.offScreen || el.traits?.includes("keyboardKey")) continue;
    const control = CONTROL.test(el.role) || Boolean(el.traits?.some((t) => t === "button" || t === "link"));
    const label = short(mask(el.label || el.placeholder), 140);
    const value = el.secure ? (el.value ? "•••" : "") : short(mask(el.value), 100);
    if (!label && !value && !control) continue;
    const item = { role: el.role, label, value, at: el.point.map(Math.round), control, el };
    if (!label && !value) item.id = short(el.identifier, 40);
    if (el.disabled) item.off = true;
    if (el.focused) item.on = true;
    if (el.secure) item.secure = true;
    if (inSheet.has(el)) item.sheet = inSheet.get(el) ? "only" : "one";
    // A link and the words in it are one thing on the screen.
    const twin = out.findIndex((o) => o.label === label && !o.value && away(o, item.at) < 8);
    if (twin < 0) out.push(item);
    else if (control && !out[twin].control) out[twin] = item;
  }
  return out.sort((a, b) => a.at[1] - b.at[1] || a.at[0] - b.at[0]);
}

// A picture of the screen, and the words in it.
function picture() {
  return readAgain(async () => {
    const raster = await screen.screenshot();
    const words = (await raster.recognizeText()).filter((l) => l.center && l.text.trim());
    return { raster, words };
  }, 8000);
}

// The picture as the model gets it, one pixel for each point, from top to bottom in as many pieces as it takes: agy shows it
// each picture in a tool's answer, but none that is over 10 KB (it only gets to know the name of a file, which it may not
// read). A piece begins a little above the end of the one before: a line of words is whole in one of them. The words can be
// read at this quality, and a screen of them takes 2 or 3 pieces.
const PIECE_MOST = 10000;
const PIECE_AGAIN = 20;

async function pieces(raster, width, top, bottom) {
  const bytes = await raster.crop([0, top, width, bottom - top]).encode("jpeg", { quality: 0.1 });
  if (bytes.length <= PIECE_MOST || bottom - top < 3 * PIECE_AGAIN) {
    let raw = "";
    for (let i = 0; i < bytes.length; i += 4096) raw += String.fromCharCode(...bytes.subarray(i, i + 4096));
    return [{ top, bottom, data: btoa(raw) }];
  }
  const n = Math.ceil(bytes.length / (PIECE_MOST * 0.9));
  const end = (i) => top + Math.round(((bottom - top) * i) / n);
  const out = [];
  for (let i = 0; i < n; i++) out.push(...(await pieces(raster, width, i ? end(i) - PIECE_AGAIN : top, end(i + 1))));
  return out;
}

const asItems = (words) =>
  words.map((l) => ({ role: "text", label: short(mask(l.text), 140), value: "", at: l.center.map(Math.round) }));

// The app that is on the screen, whether swipt knows it or not (see launchApp).
async function frontApp() {
  const known = await device.foregroundApplication.get().catch(() => "");
  const app = (await appOnScreen()) || known;
  if (app !== HOME_SCREEN && app !== known) unseen.add(app);
  return app;
}

// What is on the screen: by its elements, or by the words in a picture of it where they cannot be read (all of Gmail's can
// fail, and an app may not answer).
async function view() {
  const app = await frontApp();
  if (app !== GMAIL) {
    try {
      let snap = await readScreen("screen", 12000);
      if (await refusedPassword(snap, CFG.tool !== "claude")) snap = await readScreen("screen", 12000);
      return { app: snap.app, snap, items: listed(snap) };
    } catch (err) {
      if (hopeless(err)) throw err;
    }
  }
  const shot = await picture();
  return { app, shot, items: asItems(shot.words) };
}

// The same once it has come to rest: the page is there, and iOS has nothing to ask any more.
async function settled() {
  for (let i = 0; ; i++) {
    const seen = await view();
    if (i === 6) return seen;
    const paste = findButton(seen.snap, ALLOW_PASTE);
    if (paste) {
      await tapPoint(paste.point, 900);
    } else if (seen.app === HOME_SCREEN) {
      const { asks, refused, apple } = await refuseQuestion();
      if (asks && !refused && !apple) throw Object.assign(new Error(asks), { asks });
      if (!refused) return seen;
    } else if (seen.app === browserId() && isComing(seen.snap)) {
      await pause(1500);
    } else {
      return seen;
    }
  }
}

// Whether this is a page of the login. OpenAI hands an account that was made with Google over to Google.
const ofLogin = (host) => PAGES[CFG.tool].test(host) || (CFG.tool === "codex" && PAGES.agy.test(host));

// What the model means by something that it saw: the same thing on the screen as it is now.
function same(items, was) {
  const near = (all) => all.sort((a, b) => away(a, was.at) - away(b, was.at))[0];
  const alike = near(items.filter((i) => i.role === was.role && i.label === was.label));
  // The words in a picture do not come out the same every time.
  return alike || (was.role === "text" && near(items.filter((i) => i.role === "text" && away(i, was.at) < 12))) || null;
}

// What is at this place: the smallest control there; without one, the words in the picture.
async function under(seen, [x, y]) {
  const area = ({ el }) => el.frame[2] * el.frame[3];
  const holds = ({ el }) => {
    const [left, top, width, height] = el?.frame || [];
    return x >= left && x <= left + width && y >= top && y <= top + height;
  };
  const control = seen.items.filter((i) => i.control && holds(i)).sort((a, b) => area(a) - area(b))[0];
  if (control) return control;
  seen.shot ||= await picture();
  const close = asItems(seen.shot.words).filter((i) => Math.abs(i.at[1] - y) < 18 && Math.abs(i.at[0] - x) < 120);
  return close.sort((a, b) => away(a, [x, y]) - away(b, [x, y]))[0] || null;
}

// Why this may not be tapped; "" when it may. `item` is null where nothing is known to be.
function whyNot(seen, item, [x, y]) {
  const words = wordsOf(item);
  if (seen.app === HOME_SCREEN) {
    const ours = item?.role === "icon" && /^(Safari( ?浏览器)?|Chrome|Mail|邮件|Gmail)$/.test(item.label);
    return ours ? "" : "主屏幕上只能点浏览器、邮件的图标";
  }
  if (seen.app === MAIL) {
    if (!item?.control) return "这里点不出什么";
    if (item.role === "link" || item.el?.url) return "信里的链接不能直接点；登录的那封信打开以后用 mail_link";
    return item.role !== "cell" && NOT_IN_MAIL.test(words) ? "在邮件里只能找信、打开信、返回" : "";
  }
  if (seen.app === GMAIL) {
    if (NOT_IN_MAIL.test(words)) return "在邮件里只能找信、打开信、返回";
    if (seen.items.some((i) => GMAIL_LIST.test(i.label))) {
      return /[\p{L}\d]/u.test(words) || y < 100 ? "" : "这里没有字，看不出是什么"; // the star of a mail, say
    }
    const ours = CFG.email && words.toLowerCase().includes(CFG.email.toLowerCase());
    const fine = ours || (x < 64 && y < 100) || GMAIL_NO.test(words);
    return fine ? "" : "信打开着的时候只能点左上角返回；信里的链接用 mail_link";
  }
  if (seen.app !== browserId()) return "现在在前台的不是浏览器，也不是邮件：用 open 回去";
  const mine = (CFG.email || "").toLowerCase();
  const others = (words.match(/[\w.%+-]+@[\w-]+(\.[\w-]+)+/g) || []).filter((m) => m.toLowerCase() !== mine);
  if (others.length) return "那是别的账号，不是要登录的这一个";
  if (NEVER.test(words)) return "登录用不着它";
  if (CFG.tool !== "agy" && OTHER_WAY.test(words)) return "只用邮箱收验证码登录，不用别的方式";
  if (/^Accept( all)?( cookies)?$/i.test(words) && findButton(seen.snap, /^Reject\b/i)) return "问 cookie 的选 Reject";
  if (item?.sheet === "one" && !SAY_NO.test(words)) return "系统、浏览器问的，只能选不同意的那个";
  return "";
}

// A check that only a person may pass: by the elements of the page and by the words in the picture, once there is one.
// While Apple's own sheet lies over the browser springboard is in front, and only the picture has the words.
function challengeOn(seen) {
  const words = [...allElements(seen.snap).map(textOf), ...(seen.shot?.words || []).map((l) => l.text)].join("\n");
  const found =
    seen.app === browserId()
      ? challengeIn(words, Boolean(findPassword(seen.snap)))
      : seen.app === HOME_SCREEN && BY_APPLE.test(words) && APPLE;
  return found ? { status: "need_human", ...found } : null;
}

async function tapOn(step, seen, screenInfo) {
  const item = step.item ? same(seen.items, step.item) : await under(seen, step.at);
  if (step.item && !item) return "没有点：屏幕已经变了，要点的那个不在了";
  const challenge = challengeOn(seen); // now that `under` may have looked at the picture
  if (challenge) return challenge;
  let at = step.item || item?.control ? item.at : step.at;
  const inBrowser = seen.app === browserId();
  const no = whyNot(seen, item, at);
  if (no) return `没有点：${no}`;
  if (item?.off) return "没有点：它现在是灰的，点不了";
  const what = item ? `「${short(wordsOf(item) || item.id, 60)}」` : `（${at}）`;
  // Nobody says yes for somebody else (see mailsOn). With only the picture to go by, our address has to be in it.
  const drawnYes = inBrowser && item && !item.el && SAY_YES.test(item.label.trim());
  if (drawnYes && !mailsIn(seen.shot.words.map((l) => l.text)).ours) {
    return "没有点：这一页读不全，图上看不到是给哪个账号的，不能替人同意";
  }
  if (inBrowser && seen.snap && item) {
    // The account that the consent is for has to be seen before the tap. Go by the words alone: what a page has for a
    // button can come as anything.
    const says = item.el ? item.label.trim() : "";
    if (CFG.tool === "claude" && AUTHORIZE.test(says)) {
      const { button, account } = await seeConsent(seen.snap, screenInfo);
      const stop = await accountStop(seen.snap, account, screenInfo);
      if (stop) return stop;
      if (!button) return "没有点：授权的按钮不见了";
      at = button.point;
    } else if (CFG.tool !== "claude" && SAY_YES.test(says)) {
      const down = await seeFromTop(seen.snap, (s) => same(listed(s), item)?.el, screenInfo);
      const [other] = mailsOn(...down.seen).others;
      if (other) return `没有点：这一页是给 ${other} 的，不是要登录的账号`;
      if (!down.hit) return "没有点：滑了一下它就不见了";
      at = down.hit.point;
    } else if (at[1] > screenHeight * 0.82 && at[1] < screenHeight * 0.908) {
      // Down there Safari takes the taps for its toolbar (see scrollTo).
      const { hit } = await scrollTo(seen.snap, (s) => same(listed(s), item)?.el, screenInfo);
      if (!hit) return "没有点：滑了一下它就不见了";
      at = hit.point;
    }
  }
  if (seen.app === HOME_SCREEN) await waitAxIdle(); // an icon opens an app
  await tapPoint(at, 1800);
  return `点了${what}`;
}

async function scroll(step, seen, { width, height }) {
  const inBrowser = seen.app === browserId();
  if (!inBrowser && seen.app !== MAIL && seen.app !== GMAIL) return "没有滑：在前台的不是浏览器，也不是邮件";
  const done = inBrowser && findDone(seen.snap);
  if (done) await tapPoint(done.point, 900); // a swipe on the keyboard can type
  const x = width * (inBrowser ? 0.92 : 0.5);
  const [from, to] = step.up ? [0.33, 0.77] : [0.72, 0.3];
  await input.swipe([x, height * from], [x, height * to], { durationMs: 420 });
  // At the top of a list of mails that asks for new ones.
  await pause(step.up && !inBrowser ? 2800 : 900);
  return step.up ? "往上翻了" : "往下翻了";
}

async function typeIn(step, seen, screenInfo) {
  const text = { email: CFG.email, password: CFG.password, code: step.code }[step.what];
  if (!text) return "没有填：没有可以填的";
  if (seen.app !== browserId() || !seen.snap) return "没有填：只在浏览器里的登录页上填";
  const { snap, host } = await seeHost(seen.snap); // only on a page of theirs, and the password only on the tool's own
  if (!(step.what === "password" ? PAGES[CFG.tool].test(host) : ofLogin(host))) {
    return `没有填：${host ? `这一页是 ${host} 的` : "看不出这一页是谁的"}，只在登录页上填`;
  }
  if (step.what === "password" && wantsSignUp(snap)) return "没有填：这一页是要注册新账号，不是登录";
  const named = { email: /e-?mail|邮箱|电子邮件|identifierId/i, code: /code|verif|验证码/i, password: /./ }[step.what];
  const find = (s) => {
    const bar = findAddressBar(s)?.el;
    const fields = appElements(s).filter(
      (e) =>
        visible(e) &&
        e !== bar &&
        /^(textField|searchField|textView)$/.test(e.role) &&
        Boolean(e.secure) === (step.what === "password"),
    );
    const meant = step.item && same(listed(s).filter((i) => fields.includes(i.el)), step.item)?.el;
    return meant || fields.find((e) => named.test(textOf(e))) || (fields.length === 1 && fields[0]);
  };
  const { hit } = await scrollTo(snap, find, screenInfo);
  if (!hit) return "没有填：这一页上没有找到要填的那一格";
  if (!(await (step.what === "password" ? fillPassword(hit) : fillTextField(hit, text)))) return "没有填进去：那一格里还是原来的样子";
  if (step.enter) {
    await input.pressKey("return");
    await pause(1800);
    return "填好了，按了回车";
  }
  const done = findDone(await readScreen()); // the keyboard lies over the button that comes next
  if (done) await tapPoint(done.point, 900);
  return "填好了";
}

async function enter(step, seen) {
  const host = hostOf(seen.snap);
  const ours = seen.app === browserId() && seen.snap && (!host || ofLogin(host));
  if (!ours || findAddressBar(seen.snap)?.el.focused) return "没有按：只在登录页上按回车";
  await input.pressKey("return");
  await pause(1800);
  return "按了回车";
}

// The link in the mail that is open, and the six digits that it shows: those are kept back (`code`), to be typed with "type".
async function mailLink(step, seen, screenInfo) {
  if (CFG.tool !== "claude") return "这个账号的信里就是验证码：看着它，用 type 填";
  if (seen.app !== MAIL && seen.app !== GMAIL) return "先打开邮件，再打开登录的那一封";
  const found = seen.app === GMAIL ? await readGmailMessage(true, 0, screenInfo) : await readMessage(true);
  if (found?.list) return "没有信打开着，看到的是信的列表：先点开登录的那一封";
  if (!found) return "这一封里没有找到登录用的链接（不是登录的那封，或者是十分钟以前的）";
  const tab = await extractClaudeSixDigitViaSecondTab(browserId(), found.magicLink || null, screenInfo);
  if (tab?.challenge) return { status: "need_human", ...tab.challenge };
  if (!tab?.code) return "链接打开了，没有看到 6 位数字：多半是以前的信，找更新的那一封，或者回登录页再要一封";
  return { said: "拿到了链接里的 6 位数字，已经记下，回到浏览器了：用 type 填（what 是 code，不用写 code）", code: tab.code };
}

async function openFor(step, screenInfo) {
  const what = step.what;
  const browser = browserId();
  if (what === "home") {
    await waitAxIdle();
    await input.pressHome();
    await pause(900);
    return "回到主屏幕了";
  }
  if (what === "login") {
    await frontApp();
    const old = await openLoginPage(screenInfo);
    while (oldPageStays(await readScreen(), old)) await pause(1000);
    return "重新打开了登录页";
  }
  const app = { browser, mail: MAIL, gmail: GMAIL }[what];
  if (!app) return "不认识要打开的那一个";
  if ((await frontApp()) === app && app !== GMAIL) return "它已经在前台了";
  try {
    await launchApp(app, { restart: app === GMAIL });
  } catch (err) {
    if (app === browser || !/no app with the bundle ID/i.test(String(err?.message || err))) throw err;
    return "手机上没有装它";
  }
  await pause(1800);
  return "打开了";
}

async function act(step, screenInfo) {
  if (step.do === "look") return "";
  if (step.do === "wait") return pause(Math.min(Math.max(Number(step.seconds) || 3, 1), 15) * 1000);
  if (step.do === "open") return openFor(step, screenInfo);
  const does = { tap: tapOn, scroll, type: typeIn, enter, mail_link: mailLink }[step.do];
  if (!does) throw new Error(`不认识的动作：${step.do}`);
  const seen = await view();
  // The page may have turned into such a check since the last step.
  return challengeOn(seen) || does(step, seen, screenInfo);
}

async function runStep(screenInfo) {
  let done;
  try {
    done = await act(CFG.step, screenInfo);
    if (done?.status) return done;
  } catch (err) {
    if (hopeless(err) || err?.asks) throw err;
    done = `没有做成：${String(err?.message || err)}`;
  }
  const seen = await settled();
  const browser = seen.app === browserId();
  if (browser && seen.snap) {
    const callback = await extractCallback(seen.snap);
    if (callback) {
      if (CFG.lockOnDone !== false) await lockDevice();
      return { status: "ok", code: callback };
    }
  }
  const shot = (seen.shot ||= await picture());
  const challenge = challengeOn(seen);
  if (challenge) return challenge;
  if (browser && CFG.tool === "claude") {
    const stop = await accountStop(seen.snap, signedInAs(seen.snap), screenInfo);
    if (stop) return stop;
  }
  // A page that keeps its elements to itself: the words in the picture will do.
  const known = (w) => seen.items.some((i) => i.label === w.label && away(i, w.at) < 20);
  const items = seen.items.length > 3 ? seen.items : [...seen.items, ...asItems(shot.words).filter((w) => !known(w))];
  const names = { [browserId()]: "browser", [MAIL]: "mail", [GMAIL]: "gmail", [HOME_SCREEN]: "home" };
  const { width, height } = screenInfo;
  return {
    status: "seen",
    said: mask(done?.said ?? done ?? ""),
    code: done?.code,
    app: names[seen.app] || "other",
    host: hostOf(seen.snap),
    size: [width, height],
    items: items.slice(0, 90).map(({ el, control, sheet, ...item }) => item),
    image: await pieces(shot.raster.resize({ width }), width, 0, height),
  };
}
