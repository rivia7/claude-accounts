// Swipt REPL script for cca iOS remote OAuth login.
// Expects `const CFG = {...};` prepended on stdin by `cca-core` (no secrets in argv/env/files).
// tests/ios_script.mjs runs this file against a fake phone (login_script in tests/ios_kit.rs).
// What Claude's pages, Mail and Safari's menus look like was read off an iPhone SE with iOS 27 (2026-12-23), up
// to the page after the mail code; the consent page and "Sign in again" are as Swipt's cca-login skill has them.

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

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

function walkElements(root, out = []) {
  if (!root) return out;
  out.push(root);
  if (Array.isArray(root.children)) {
    for (const child of root.children) walkElements(child, out);
  }
  return out;
}

function allElements(snap) {
  const out = [];
  if (snap?.root) walkElements(snap.root, out);
  if (snap?.system) walkElements(snap.system, out);
  return out;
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

// The same on a page longer than the screen: scroll until it shows, along the right edge, where there is nothing
// to tap.
async function scrollToButton(snap, words, screenInfo) {
  for (let i = 0; i < 3; i++) {
    const below = allElements(snap).some((e) => e.offScreen && isButton(e, words));
    if (!below || findButton(snap, words)) break;
    await input.swipe(
      [screenInfo.width * 0.92, screenInfo.height * 0.72],
      [screenInfo.width * 0.92, screenInfo.height * 0.3],
      { durationMs: 420 },
    );
    await pause(900);
    snap = await readScreen();
  }
  return findButton(snap, words);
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

async function ensureUnlocked() {
  if (await device.locked.get()) {
    await device.unlock();
    if (await device.locked.get()) {
      throw new Error("iOS 设备自动解锁没有成功");
    }
  }
  if ((await device.displayState.get()) === "off") {
    await input.pressHome();
    await pause(700);
    if (await device.locked.get()) {
      await device.unlock();
      if (await device.locked.get()) {
        throw new Error("iOS 设备唤醒后解锁没有成功");
      }
    }
    if ((await device.displayState.get()) === "off") {
      throw new Error("iOS 设备屏幕没有点亮");
    }
  }
}

// Every app launch goes through here. swipt gives the phone 3.5 s; on iOS 27 the answer now and then
// comes later although the app did open ("context deadline exceeded"), and a cold start can take longer
// than that too ("... is still in front after 3.5s"). So after a timeout go by the app that is in front,
// and launch again only if it is another one. An app that is in front already is not launched at all: such
// a phone takes the whole 3.5 s for that as well.
async function launchApp(bundleId) {
  const inFront = async () => {
    try {
      return (await device.foregroundApplication.get()) === bundleId;
    } catch (_) {
      return false;
    }
  };
  if (await inFront()) return;
  for (let attempt = 1; ; attempt++) {
    try {
      await device.launchApplication(bundleId);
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
      const until = Date.now() + 5000;
      while (Date.now() < until) {
        if (await inFront()) return;
        await pause(500);
      }
      if (attempt === 3) throw new Error(`打开 App 试了 3 次都没成：${msg}`);
      await ensureUnlocked();
    }
  }
}

// Every read of the screen goes through here, except the one in dismissPasteAlertIfPresent. Now and then a
// phone that is fine does not answer one: the app has only just opened, or the accessibility service was busy
// or has just been restarted, and swipt leaves it to the caller to read again. Keep at it for 20 s: swipt
// restarts that service only once an app has answered nothing for 10 s. No use when the phone is gone (swipt
// has already reconnected and read again) or swipt does not know the call (TypeError).
async function readAgain(read) {
  let until = 0;
  for (let attempt = 1; ; attempt++) {
    try {
      return await read();
    } catch (err) {
      const msg = String(err?.message || err);
      if (
        err?.name === "TypeError" ||
        /the device is (not connected|unavailable)/i.test(msg)
      ) {
        throw err;
      }
      if (attempt === 1) until = Date.now() + 20000;
      if (Date.now() >= until) {
        throw new Error(`手机屏幕上的内容读了 ${attempt} 次都没读到：${msg}`);
      }
      await pause(2000);
    }
  }
}

function readScreen(scope = "screen") {
  return readAgain(() => accessibility.snapshot({ scope }));
}

function readText() {
  return readAgain(async () => (await screen.screenshot()).recognizeText());
}

async function lockDevice() {
  await clearPasteboard();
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

async function dismissPasteAlertIfPresent() {
  try {
    // Read once only: this alert can be the very reason why the read fails, and the text search below finds it too.
    const snap = await accessibility.snapshot({ scope: "screen" });
    const allowBtn = allElements(snap).find(
      (e) =>
        visible(e) &&
        e.role === "button" &&
        /^(Allow Paste|允许粘贴|允許貼上)$/i.test((e.label || "").trim()),
    );
    if (allowBtn) {
      await tapPoint(allowBtn.point, 700);
      return true;
    }
  } catch (_) {}
  try {
    const match = await screen.find(/^(Allow Paste|允许粘贴|允許貼上)$/i);
    if (match?.center) {
      await tapPoint(match.center, 700);
      return true;
    }
  } catch (_) {}
  return false;
}

function findAddressBar(snap, isSafari) {
  const els = allElements(snap).filter(visible);
  if (isSafari) {
    const tf = els.find(
      (e) =>
        (e.role === "textField" || e.role === "searchField") &&
        (/^(Address|地址|網址|Search or enter website name)$/i.test((e.label || "").trim()) ||
          /UnifiedTabBar|URL|Address/i.test(e.identifier || "")),
    );
    if (tf) return { el: tf, collapsed: false };
    const collapsed = els.find(
      (e) =>
        e.role !== "textField" &&
        (/^(Address|地址|網址)$/i.test((e.label || "").trim()) ||
          /CapsuleNavigationBar|UnifiedTabBar/i.test(e.identifier || "")),
    );
    if (collapsed) return { el: collapsed, collapsed: true };
  } else {
    const tf = els.find(
      (e) =>
        (e.role === "textField" || e.role === "searchField" || e.role === "button") &&
        (/Address and search bar|Search or type URL|搜索或输入网址|地址栏/i.test(
          `${e.label || ""} ${e.placeholder || ""}`,
        ) ||
          /omnibox|location_bar|address/i.test(e.identifier || "")),
    );
    if (tf) return { el: tf, collapsed: e.role === "button" };
  }
  return null;
}

function findChromeAddressBar(snap) {
  const els = allElements(snap).filter(visible);
  const tf = els.find(
    (e) =>
      (e.role === "textField" || e.role === "searchField" || e.role === "button" || e.role === "other") &&
      (/Address and search bar|Search or type URL|搜索或输入网址|地址和搜索栏|地址栏/i.test(
        `${e.label || ""} ${e.placeholder || ""}`,
      ) ||
        /omnibox|location_bar|Toolbar/i.test(e.identifier || "")),
  );
  if (!tf) return null;
  return { el: tf, collapsed: tf.role !== "textField" && tf.role !== "searchField" };
}

async function openUrlInBrowser(bundleId, url, screenInfo) {
  const isSafari = bundleId === "com.apple.mobilesafari";
  await launchApp(bundleId);
  await pause(1400);

  try {
    await device.setPasteboard(url);
    let snap = await readScreen();
    if (!isSafari) {
      // Dismiss Chrome first-run or sign-in promo only if omnibox isn't visible yet.
      const bar0 = findChromeAddressBar(snap);
      if (!bar0) {
        const skip = allElements(snap).find(
          (e) =>
            visible(e) &&
            e.role === "button" &&
            /^(Don't Sign In|No thanks|暂不登录|不用了|跳过)$/i.test((e.label || "").trim()),
        );
        if (skip) {
          await tapPoint(skip.point, 900);
          snap = await readScreen();
        }
      }
    }

    let bar = isSafari ? findAddressBar(snap, true) : findChromeAddressBar(snap);
    if (bar?.collapsed) {
      await tapPoint(bar.el.point, 600);
      snap = await readScreen();
      bar = isSafari ? findAddressBar(snap, true) : findChromeAddressBar(snap);
    }

    const barPoint =
      bar?.el?.point ||
      (isSafari
        ? [screenInfo.width * 0.5, screenInfo.height * 0.93]
        : [screenInfo.width * 0.5, screenInfo.height * 0.1]);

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
      return;
    }

    // Fallback: focus address textField, paste URL, and press return.
    await tapPoint(barPoint, 550);
    snap = await readScreen();
    if (!isSafari) {
      const copiedRow = allElements(snap).find(
        (e) =>
          visible(e) &&
          /^(Link You Copied|Text You Copied|你复制的链接|复制的链接)/i.test((e.label || "").trim()),
      );
      if (copiedRow) {
        await tapPoint(copiedRow.point, 1200);
        await dismissPasteAlertIfPresent();
        return;
      }
    }
    const clearBtn = allElements(snap).find(
      (e) =>
        visible(e) &&
        e.role === "button" &&
        /^(Clear text|清除文本|清除文字)$/i.test((e.label || "").trim()),
    );
    if (clearBtn) {
      await tapPoint(clearBtn.point, 300);
    } else {
      await input.pressKey("cmd+a");
      await pause(150);
    }
    await input.pressKey("cmd+v");
    await pause(500);
    await dismissPasteAlertIfPresent();
    await input.pressKey("return");
    await pause(1200);
  } finally {
    await clearPasteboard();
  }
}

function matchCallbackString(raw) {
  if (typeof raw !== "string") return null;
  const s = raw.trim();
  if (!s) return null;
  if (
    /^http:\/\/(localhost|127\.0\.0\.1):\d+\/\S*[?&](code|error)=/i.test(s) ||
    /^https:\/\/antigravity\.google\/oauth-callback\?\S*(code|error)=/i.test(s)
  ) {
    return s;
  }
  const mUrl = s.match(
    /(https?:\/\/(?:localhost:\d+|127\.0\.0\.1:\d+|antigravity\.google)\/[^\s"'<>]*[?&](?:code|error)=[^\s"'<>]+)/i,
  );
  if (mUrl) return mUrl[1];
  if (/^[A-Za-z0-9._~-]{16,}#[A-Za-z0-9._~-]{16,}$/.test(s)) {
    if (!CFG.state || s.endsWith("#" + CFG.state)) return s;
  }
  if (CFG.tool === "agy" && /^4\/[0-9A-Za-z_-]{20,}$/.test(s)) {
    return s;
  }
  return null;
}

async function readFocusedAddressUrl(bundleId, snap, screenInfo) {
  const isSafari = bundleId === "com.apple.mobilesafari";
  let bar = isSafari ? findAddressBar(snap, true) : findChromeAddressBar(snap);
  if (!bar?.el?.point) return null;
  await tapPoint(bar.el.point, 550);
  try {
    const focused = await readScreen();
    for (const el of allElements(focused)) {
      for (const candidate of [el.value, el.url, el.label]) {
        const hit = matchCallbackString(candidate);
        if (hit) {
          await input.pressKey("escape");
          await pause(200);
          return hit;
        }
      }
    }
    // Copy focused URL via cmd+a / cmd+c and immediately scrub pasteboard.
    try {
      await clearPasteboard();
      await input.pressKey("cmd+a");
      await pause(150);
      await input.pressKey("cmd+c");
      await pause(300);
      const pb = await device.pasteboard();
      const hit = matchCallbackString(pb || "");
      if (hit) {
        await input.pressKey("escape");
        await pause(200);
        return hit;
      }
    } finally {
      await clearPasteboard();
    }
  } catch (_) {}
  // Tap safe top/cancel area if address bar opened overlay.
  const after = await readScreen();
  const cancelBtn = allElements(after).find(
    (e) =>
      visible(e) &&
      e.role === "button" &&
      /^(Cancel|取消)$/i.test((e.label || "").trim()),
  );
  if (cancelBtn) await tapPoint(cancelBtn.point, 300);
  return null;
}

async function extractCallback(bundleId, snap, screenInfo) {
  const els = allElements(snap);
  for (const el of els) {
    for (const candidate of [el.value, el.url, el.label]) {
      const hit = matchCallbackString(candidate);
      if (hit) return hit;
    }
  }

  const joined = els.map(textOf).join("\n");
  const looksLikeLocalhostRefused =
    /can[’']t connect to the server|cannot connect to server|this site can[’']t be reached|ERR_CONNECTION_REFUSED|无法连接服务器|打不开网页|localhost/i.test(
      joined,
    );
  const looksLikeAgyCallback =
    CFG.tool === "agy" &&
    (/antigravity\.google/i.test(joined) ||
      /authorization code|paste this code|return to your|已获授权|授权码/i.test(joined));
  const looksLikeClaudeCodePage =
    CFG.tool === "claude" &&
    /Authentication Code|Paste this into Claude Code|oauth\/code\/callback/i.test(joined);

  if (looksLikeLocalhostRefused || looksLikeAgyCallback) {
    const url = await readFocusedAddressUrl(bundleId, snap, screenInfo);
    if (url) return url;
  }

  if (looksLikeAgyCallback || looksLikeClaudeCodePage) {
    const copyBtn = els.find(
      (e) =>
        visible(e) &&
        (e.role === "button" || e.traits?.includes("button")) &&
        /^(Copy|Copy code|Copy Authentication Code|复制|复制代码|复制授权码)$/i.test(
          (e.label || "").trim(),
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

  return null;
}

function detectHumanChallenge(snap) {
  const joined = allElements(snap).map(textOf).join("\n");
  if (
    /Verify you are human|Confirm you['’]re not a robot|hCaptcha|reCAPTCHA|Cloudflare|Turnstile|进行人机身份验证|确认您是真人|安全验证/i.test(
      joined,
    )
  ) {
    return {
      reason: "captcha",
      detail: "登录页出现了人机验证，已保持手机亮屏停在该页面，未做任何点击",
    };
  }
  if (
    /2-Step Verification|两步验证|Check your Google Pixel|Check your iPhone|Tap Yes on your|Open the Gmail app|Verify it['’]s you|验证您的身份/i.test(
      joined,
    )
  ) {
    return {
      reason: "verify",
      detail: "登录页要求在手机上完成两步验证，已保持手机亮屏停在该页面",
    };
  }
  return null;
}

function isIcloudEmail(email) {
  return /@(icloud|me|mac)\.com$/i.test(email || "");
}

async function scrollMailInboxToTop(screenInfo) {
  for (let i = 0; i < 6; i++) {
    const snap = await readScreen("frontApp");
    const bar = allElements(snap).find((e) =>
      /Vertical scroll bar/i.test(`${e.label || ""} ${e.identifier || ""}`),
    );
    if (bar && /^0\s*%/.test((bar.value || "").trim())) return;
    await input.swipe(
      [screenInfo.width * 0.5, screenInfo.height * 0.28],
      [screenInfo.width * 0.5, screenInfo.height * 0.82],
      { durationMs: 320 },
    );
    await pause(600);
  }
}

// Mail opens wherever it was left: in a message (that page has a cell too, one without words) or at the mailboxes.
// Go to the list of messages; null when there is no getting there (a half-written mail, say).
async function openMailList() {
  for (let i = 0; i < 8; i++) {
    const snap = await readScreen();
    // While one app takes the place of another, swipt can take either for the one in front. Safari's back button
    // has the same identifier, and where it is Mail has "Delete".
    if (snap.app === "com.apple.mobilemail") {
      const els = allElements(snap).filter(visible);
      const mailboxes = els.some((e) => /^Mail\.mailboxList/.test(e.identifier || ""));
      if (
        !mailboxes &&
        els.some((e) => e.identifier === "Mail.messageList" || (e.role === "cell" && e.label))
      ) {
        return snap;
      }
      const next = els.find((e) =>
        mailboxes
          ? e.role === "cell" &&
            /^(All Inboxes|Inbox|所有收件箱|收件箱|所有收件匣|收件匣)/i.test((e.label || "").trim())
          : e.role === "button" && e.identifier === "BackButton",
      );
      if (next) await tapPoint(next.point, 0);
    }
    await pause(900);
  }
  return null;
}

// The first of these texts that is a time and nothing else ("23:15", "11:15 PM"), as minutes of a 12-hour day:
// the clock in the status bar never says AM or PM.
function timeIn(texts) {
  for (const text of texts) {
    const m = (text || "").trim().match(/^\D{0,6}(\d{1,2}):(\d\d)\D{0,6}$/);
    if (m) return (Number(m[1]) % 12) * 60 + Number(m[2]);
  }
  return null;
}

// Did this mail come in after the login asked for it? The one of an earlier attempt is at the top until the new one
// arrives, and its link or code is no good any more. Go by the time in the row and the phone's own clock, which may
// be a little behind. askedAt is 0 when a person had the phone in between: then take what is still valid.
function justArrived(row, snap, askedAt) {
  const clock = timeIn(walkElements(snap.system).map((e) => e.label));
  if (clock === null) return true;
  const came = timeIn(row.label.split(/[,，]/));
  if (came === null) return false; // "Yesterday", "Monday", a date
  const age = ((clock - came + 721) % 720) - 1;
  return age <= (askedAt ? Math.ceil((Date.now() - askedAt) / 60000) : 10);
}

// What an opened message has for us. The button in Claude's mail says no more than "Sign in": the address is in the
// element's url, and on a small phone the button is below the edge of the screen.
async function readMessage(wantLink) {
  for (let i = 0; i < 4; i++) {
    const els = allElements(await readScreen());
    if (els.some((e) => e.identifier === "Mail.messageList")) return null; // did not open
    for (const el of els) {
      const m = wantLink
        ? `${el.url || ""} ${textOf(el)}`.match(/https:\/\/claude\.ai\/magic-link#[^\s"'<>]+/i)
        : textOf(el).match(/\b\d{6}\b/);
      if (m) return wantLink ? { magicLink: m[0] } : { code: m[0] };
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

async function fetchVerificationFromAppleMail(vendorPattern, wantLink, askedAt, deadline, screenInfo) {
  await launchApp("com.apple.mobilemail");
  await pause(1600);

  // Not every mail from them is the one with the link: open the new ones in turn. When none of them had it, refresh and
  // begin again (the text of one can be slow to load).
  const until = Math.min(Date.now() + 60000, deadline);
  const nameOf = (row) => row.label.slice(row.label.search(vendorPattern)); // "Unread" in front goes once it was opened
  const opened = new Set();
  let atTop = false;
  while (Date.now() < until) {
    const snap = await openMailList();
    if (!snap) return null;
    if (!atTop) {
      await scrollMailInboxToTop(screenInfo);
      atTop = true;
      continue;
    }
    const row = allElements(snap).find(
      (e) =>
        visible(e) &&
        e.role === "cell" &&
        vendorPattern.test(e.label || "") &&
        !opened.has(nameOf(e)) &&
        justArrived(e, snap, askedAt),
    );
    if (row) {
      opened.add(nameOf(row));
      await tapPoint(row.point, 1400);
      const found = await readMessage(wantLink);
      if (found) return found;
      continue;
    }
    opened.clear();
    // Pull to refresh inbox.
    await input.swipe(
      [screenInfo.width * 0.5, screenInfo.height * 0.3],
      [screenInfo.width * 0.5, screenInfo.height * 0.78],
      { durationMs: 380 },
    );
    await pause(2200);
  }
  return null;
}

async function fetchCodeFromGmailOcr(vendorWords, screenInfo) {
  // Note: Gmail on iOS 27 can crash AX snapshot with -Inf frame, so use OCR only.
  await launchApp("com.google.Gmail");
  await pause(2200);
  const deadline = Date.now() + 50000;
  while (Date.now() < deadline) {
    await input.swipe(
      [screenInfo.width * 0.5, screenInfo.height * 0.28],
      [screenInfo.width * 0.5, screenInfo.height * 0.76],
      { durationMs: 380 },
    );
    await pause(2400);
    const lines = await readText();
    const row = lines.find(
      (l) => vendorWords.test(l.text || "") && l.center && l.center[1] > 110,
    );
    if (row) {
      await tapPoint(row.center, 1600);
      const detailLines = await readText();
      for (const l of detailLines) {
        const m = (l.text || "").match(/\b(\d{6})\b/);
        if (m) return { code: m[1] };
      }
    }
    await pause(2500);
  }
  return null;
}

// Pick an item of the menu under the browser's Tabs button (a long press). The page that asks for the code has the
// keyboard open, and that hides the whole bar: put it away first. "Close This Tab" is right under "Close All 38 Tabs".
async function pickFromTabsMenu(words) {
  const tabsWords = /^(Tabs|标签页|分頁|Switch tabs|\d+\s+tabs?)/i;
  for (let i = 0; i < 3; i++) {
    let snap = await readScreen();
    const done = findButton(snap, /^(Done|完成)$/i);
    if (done && !findButton(snap, tabsWords)) {
      await tapPoint(done.point, 900);
      snap = await readScreen();
    }
    const tabs = findButton(snap, tabsWords);
    if (tabs) {
      await longPressPoint(tabs.point, 900, 900);
      const item = allElements(await readScreen()).find(
        (e) => visible(e) && words.test((e.label || "").trim()),
      );
      if (item) {
        await tapPoint(item.point, 1200);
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
async function extractClaudeSixDigitViaSecondTab(bundleId, magicLink, screenInfo) {
  await launchApp(bundleId);
  await pause(1000);
  if (!(await pickFromTabsMenu(/^(New Tab|新建标签页|新增分頁)$/i))) return null;

  await openUrlInBrowser(bundleId, magicLink, screenInfo);
  let sixDigit = null;
  const deadline = Date.now() + 20000;
  while (!sixDigit && Date.now() < deadline) {
    await pause(1200);
    const snap = await readScreen();
    const challenge = detectHumanChallenge(snap);
    if (challenge) return { challenge };
    for (const el of allElements(snap)) {
      const m = (el.label || el.value || "").trim().match(/^(\d{6})$/);
      if (m) sixDigit = m[1];
    }
  }

  await pickFromTabsMenu(/^(Close This Tab|Close Tab|关闭此标签页|關閉此分頁)$/i);
  return sixDigit ? { code: sixDigit } : null;
}

async function fillTextField(el, text) {
  try {
    await accessibility.setText(el, text);
    await pause(400);
    return true;
  } catch (_) {}
  try {
    await tapPoint(el.point, 450);
    await device.setPasteboard(text);
    await input.pressKey("cmd+a");
    await pause(120);
    await input.pressKey("cmd+v");
    await pause(400);
    await dismissPasteAlertIfPresent();
    return true;
  } finally {
    await clearPasteboard();
  }
}

// What the page calls itself, for the person who reads why it stopped here.
function pageTitle(snap) {
  const heading = allElements(snap).find((e) => visible(e) && e.role === "heading" && e.label);
  return heading ? heading.label.trim().slice(0, 60) : "";
}

async function runOAuthFlow(screenInfo) {
  const bundleId =
    CFG.browser === "safari" ? "com.apple.mobilesafari" : "com.google.chrome.ios";

  if (CFG.phase === "start") {
    await openUrlInBrowser(bundleId, CFG.url, screenInfo);
  } else {
    await launchApp(bundleId);
    await pause(1000);
  }

  const deadline = Date.now() + (CFG.timeoutMs || 120000);
  let filledEmail = false;
  let filledPassword = false;
  let authorizeTappedAt = 0;
  let reloadedAfterStuckAuthorize = false;
  let handledEmailOtp = false;
  let askedAt = 0; // when this run made them send a mail
  let snap;

  while (Date.now() < deadline) {
    await dismissPasteAlertIfPresent();
    snap = await readScreen();

    // 1. Check if callback URL or authorization code is already ready.
    const callback = await extractCallback(bundleId, snap, screenInfo);
    if (callback) {
      if (CFG.lockOnDone !== false) await lockDevice();
      return { status: "ok", code: callback };
    }

    // 2. Hard boundary: never click or bypass CAPTCHAs / anti-bot / push 2FA challenges.
    const challenge = detectHumanChallenge(snap);
    if (challenge) {
      await clearPasteboard();
      return {
        status: "need_human",
        reason: challenge.reason,
        detail: challenge.detail,
      };
    }

    const els = allElements(snap).filter(visible);
    const joined = els.map(textOf).join("\n");

    // 3. Provider-specific login & consent progression.
    if (CFG.tool === "claude") {
      // On hold or under review: nobody can log this account in now, so stop and pass on what the page says.
      const held = allElements(snap).find((e) =>
        /\bwe(['’]re| are)? review(ing)? your account|\byour account (is|was|has been) (put )?(on hold|disabled|suspended|banned)/i.test(
          e.label || "",
        ),
      );
      if (held) {
        const says = [...new Set([pageTitle(snap), held.label.trim()])].filter(Boolean).join(". ");
        return {
          status: "error",
          error: `这个 Claude 账号在审核，或者被停用了，现在登录不了。手机上写着：「${says.slice(0, 300)}」`,
        };
      }

      // Check if signed in as a different email on Claude consent screen. On a small phone that line is below the
      // edge of the screen, like the button.
      if (CFG.email) {
        const signedInMatch = allElements(snap)
          .map(textOf)
          .join("\n")
          .match(/Signed in as\W*([\w.%+-]+@[\w.-]+\.[a-z]{2,})/i);
        if (
          signedInMatch &&
          signedInMatch[1].toLowerCase() !== CFG.email.toLowerCase()
        ) {
          await clearPasteboard();
          return {
            status: "error",
            error: `手机浏览器当前登录的是 ${signedInMatch[1]}，不是 ${CFG.email}`,
          };
        }
      }

      // "Sign in again to continue": the browser is signed in, but it was too long ago.
      const againBtn = findButton(snap, /^Sign in again$/i);
      if (againBtn) {
        await tapPoint(againBtn.point, 1800);
        continue;
      }

      const authorizeBtn = await scrollToButton(snap, /^(Authorize|Allow|授权|允许)$/i, screenInfo);
      if (authorizeBtn) {
        if (!authorizeTappedAt) {
          authorizeTappedAt = Date.now();
          await tapPoint(authorizeBtn.point, 1800);
          continue;
        }
        if (
          Date.now() - authorizeTappedAt > 12000 &&
          !reloadedAfterStuckAuthorize
        ) {
          reloadedAfterStuckAuthorize = true;
          authorizeTappedAt = 0;
          await openUrlInBrowser(bundleId, CFG.url, screenInfo);
          continue;
        }
      }

      // Claude Check your email -> 2-tab in-place 6-digit verification code flow.
      if (
        !handledEmailOtp &&
        /Check your email|We sent a temporary login|Enter verification code/i.test(
          joined,
        )
      ) {
        const enterCodeBtn = els.find(
          (e) =>
            (e.role === "button" || e.role === "link") &&
            /Enter verification code|输入验证码/i.test(e.label || ""),
        );
        if (enterCodeBtn) {
          await tapPoint(enterCodeBtn.point, 900);
        }
        handledEmailOtp = true;
        let mailRes = null;
        if (isIcloudEmail(CFG.email)) {
          mailRes = await fetchVerificationFromAppleMail(
            /Anthropic|Claude|Sign in to Claude/i,
            true,
            askedAt,
            deadline,
            screenInfo,
          );
        } else {
          mailRes = await fetchCodeFromGmailOcr(/Anthropic|Claude/i, screenInfo);
        }
        if (mailRes?.magicLink) {
          const tab2 = await extractClaudeSixDigitViaSecondTab(
            bundleId,
            mailRes.magicLink,
            screenInfo,
          );
          if (tab2?.challenge) {
            await clearPasteboard();
            return {
              status: "need_human",
              reason: tab2.challenge.reason,
              detail: tab2.challenge.detail,
            };
          }
          if (tab2?.code) mailRes = { code: tab2.code };
        }
        await launchApp(bundleId);
        await pause(1000);
        if (mailRes?.code) {
          const afterMail = await readScreen();
          const codeField = allElements(afterMail).find(
            (e) =>
              visible(e) &&
              e.role === "textField" &&
              !/Address|Search/i.test(`${e.label || ""} ${e.identifier || ""}`),
          );
          if (codeField) {
            await fillTextField(codeField, mailRes.code);
            const afterFill = await readScreen();
            const verifyBtn = findButton(
              afterFill,
              /^(Verify email address|Verify|Continue|验证|继续)$/i,
            );
            if (verifyBtn) {
              await tapPoint(verifyBtn.point, 1800);
            } else {
              await input.pressKey("return");
              await pause(1800);
            }
            continue;
          }
        }
        return {
          status: "need_human",
          reason: "verify",
          detail: "请在手机上完成 Claude 邮箱验证码输入并点授权，完成后继续",
        };
      }

      // Claude email entry screen.
      if (!filledEmail && CFG.email) {
        const emailField = els.find(
          (e) =>
            e.role === "textField" &&
            !e.secure &&
            /email|邮箱/i.test(
              `${e.label || ""} ${e.placeholder || ""} ${e.identifier || ""}`,
            ),
        );
        if (emailField) {
          // As a rule it is there already: the address of the page brings it along.
          if ((emailField.value || "").trim().toLowerCase() !== CFG.email.toLowerCase()) {
            await fillTextField(emailField, CFG.email);
          }
          filledEmail = true;
          const contBtn = await scrollToButton(
            await readScreen(),
            /^(Continue with email|Continue|继续)$/i,
            screenInfo,
          );
          askedAt = Date.now();
          if (contBtn) {
            await tapPoint(contBtn.point, 1800);
          } else {
            await tapPoint(emailField.point, 500);
            await input.pressKey("return");
            await pause(1800);
          }
          continue;
        }
      }
    } else if (CFG.tool === "codex") {
      // Account chooser row matching CFG.email.
      if (CFG.email) {
        const acctBtn = els.find(
          (e) =>
            (e.role === "button" || e.role === "link" || e.role === "cell") &&
            textOf(e).toLowerCase().includes(CFG.email.toLowerCase()),
        );
        if (acctBtn && /Choose an account|Select an account|选择账号/i.test(joined)) {
          await tapPoint(acctBtn.point, 1600);
          continue;
        }
      }

      // OpenAI 6-digit email verification code step.
      if (
        !handledEmailOtp &&
        /Check your inbox|Enter the verification code|Enter code|输入验证码/i.test(
          joined,
        )
      ) {
        handledEmailOtp = true;
        const mailRes = isIcloudEmail(CFG.email)
          ? await fetchVerificationFromAppleMail(
              /OpenAI|ChatGPT/i,
              false,
              askedAt,
              deadline,
              screenInfo,
            )
          : await fetchCodeFromGmailOcr(/OpenAI|ChatGPT/i, screenInfo);
        await launchApp(bundleId);
        await pause(1000);
        if (mailRes?.code) {
          const afterMail = await readScreen();
          const codeField = allElements(afterMail).find(
            (e) =>
              visible(e) &&
              e.role === "textField" &&
              !/Address|Search/i.test(`${e.label || ""} ${e.identifier || ""}`),
          );
          if (codeField) {
            await fillTextField(codeField, mailRes.code);
            await input.pressKey("return");
            await pause(1800);
            continue;
          }
        }
        return {
          status: "need_human",
          reason: "verify",
          detail: "请在手机浏览器上输入 OpenAI 登录验证码并继续授权",
        };
      }

      // Password field on auth.openai.com.
      const pwField = els.find((e) => e.role === "textField" && e.secure);
      if (pwField) {
        if (!filledPassword && CFG.password) {
          await fillTextField(pwField, CFG.password);
          filledPassword = true;
          await input.pressKey("return");
          await pause(1800);
          continue;
        }
        return {
          status: "need_human",
          reason: "password",
          detail: "登录页需要输入 ChatGPT 密码或完成登录验证，已保持手机亮屏",
        };
      }

      // Email field on auth.openai.com.
      if (!filledEmail && CFG.email) {
        const emailField = els.find(
          (e) =>
            e.role === "textField" &&
            !e.secure &&
            /email|邮箱/i.test(
              `${e.label || ""} ${e.placeholder || ""} ${e.identifier || ""}`,
            ),
        );
        if (emailField) {
          await fillTextField(emailField, CFG.email);
          filledEmail = true;
          askedAt = Date.now();
          await input.pressKey("return");
          await pause(1800);
          continue;
        }
      }

      // Consent / Continue button.
      const consentBtn = els.find(
        (e) =>
          (e.role === "button" || e.traits?.includes("button")) &&
          /^(Continue|Authorize|Allow|Accept|Sign in|继续|授权|允许)$/i.test(
            (e.label || "").trim(),
          ),
      );
      if (consentBtn) {
        await tapPoint(consentBtn.point, 1800);
        continue;
      }
    } else if (CFG.tool === "agy") {
      // Google Account chooser row matching CFG.email.
      if (CFG.email) {
        const acctRow = els.find(
          (e) =>
            (e.role === "button" || e.role === "link" || e.role === "other") &&
            textOf(e).toLowerCase().includes(CFG.email.toLowerCase()) &&
            !/Address|omnibox/i.test(e.identifier || ""),
        );
        if (
          acctRow &&
          /Choose an account|选择账号|選擇帳戶|Sign in with Google/i.test(joined)
        ) {
          await tapPoint(acctRow.point, 1800);
          continue;
        }
      }

      // Google password step.
      const pwField = els.find((e) => e.role === "textField" && e.secure);
      if (pwField) {
        if (!filledPassword && CFG.password) {
          await fillTextField(pwField, CFG.password);
          filledPassword = true;
          const nextBtn = els.find(
            (e) =>
              e.role === "button" &&
              /^(Next|下一步|繼續|Continue)$/i.test((e.label || "").trim()),
          );
          if (nextBtn) {
            await tapPoint(nextBtn.point, 1800);
          } else {
            await input.pressKey("return");
            await pause(1800);
          }
          continue;
        }
        return {
          status: "need_human",
          reason: "password",
          detail: "Google 登录页需要输入密码或验证身份，已保持手机亮屏",
        };
      }

      // Google email identifier step.
      if (!filledEmail && CFG.email) {
        const emailField = els.find(
          (e) =>
            e.role === "textField" &&
            !e.secure &&
            (/identifierId/i.test(e.identifier || "") ||
              /Email or phone|电子邮件地址或电话号码|邮箱/i.test(
                `${e.label || ""} ${e.placeholder || ""}`,
              )),
        );
        if (emailField) {
          const cur = (emailField.value || "").trim().toLowerCase();
          if (cur !== CFG.email.toLowerCase()) {
            await fillTextField(emailField, CFG.email);
          }
          filledEmail = true;
          const nextBtn = els.find(
            (e) =>
              e.role === "button" &&
              /^(Next|下一步|繼續|Continue)$/i.test((e.label || "").trim()),
          );
          if (nextBtn) {
            await tapPoint(nextBtn.point, 1800);
          } else {
            await input.pressKey("return");
            await pause(1800);
          }
          continue;
        }
      }

      // Google OAuth consent Continue / Allow / Sign in button.
      const allowBtn = els.find(
        (e) =>
          (e.role === "button" || e.traits?.includes("button")) &&
          /^(Continue|Allow|Sign in|继续|允许|登录|授權)$/i.test(
            (e.label || "").trim(),
          ),
      );
      if (allowBtn) {
        await tapPoint(allowBtn.point, 1800);
        continue;
      }
      if (/Sign in to Antigravity|wants to access your Google Account|想要访问您的 Google 账号/i.test(joined)) {
        await input.swipe(
          [screenInfo.width * 0.5, screenInfo.height * 0.78],
          [screenInfo.width * 0.5, screenInfo.height * 0.32],
          { durationMs: 350 },
        );
        await pause(900);
        continue;
      }
    }

    await pause(1500);
  }

  const title = pageTitle(snap);
  return {
    status: "need_human",
    reason: "timeout",
    detail: `等待手机浏览器完成登录超时${title && `，停在「${title}」这一页`}，已保持手机亮屏以便手动确认`,
  };
}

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
    const res = await runOAuthFlow(info.screen);
    emit({ device: info.name, ...res });
  }
} catch (err) {
  await clearPasteboard();
  emit({
    status: "error",
    error: String(err?.message || err),
  });
}
