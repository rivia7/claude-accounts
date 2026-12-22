// Swipt REPL script for cca iOS remote OAuth login.
// Expects `const CFG = {...};` prepended on stdin by `cca-core` (no secrets in argv/env/files).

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
  await device.launchApplication(bundleId);
  await pause(1400);

  try {
    await device.setPasteboard(url);
    let snap = await accessibility.snapshot({ scope: "screen" });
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
          snap = await accessibility.snapshot({ scope: "screen" });
        }
      }
    }

    let bar = isSafari ? findAddressBar(snap, true) : findChromeAddressBar(snap);
    if (bar?.collapsed) {
      await tapPoint(bar.el.point, 600);
      snap = await accessibility.snapshot({ scope: "screen" });
      bar = isSafari ? findAddressBar(snap, true) : findChromeAddressBar(snap);
    }

    const barPoint =
      bar?.el?.point ||
      (isSafari
        ? [screenInfo.width * 0.5, screenInfo.height * 0.93]
        : [screenInfo.width * 0.5, screenInfo.height * 0.1]);

    await longPressPoint(barPoint, 900, 650);
    await dismissPasteAlertIfPresent();
    snap = await accessibility.snapshot({ scope: "screen" });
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
    snap = await accessibility.snapshot({ scope: "screen" });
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
    const focused = await accessibility.snapshot({ scope: "screen" });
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
  const after = await accessibility.snapshot({ scope: "screen" });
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
    const snap = await accessibility.snapshot({ scope: "frontApp" });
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

async function snapshotTopMailLabels() {
  const snap = await accessibility.snapshot({ scope: "frontApp" });
  return allElements(snap)
    .filter((e) => e.role === "cell" && typeof e.label === "string")
    .slice(0, 3)
    .map((e) => e.label);
}

async function fetchVerificationFromAppleMail(vendorPattern, wantLink, baselineCells, screenInfo) {
  await device.launchApplication("com.apple.mobilemail");
  await pause(1600);

  // Back out to Inbox list if currently inside a message detail view.
  for (let i = 0; i < 2; i++) {
    const snap = await accessibility.snapshot({ scope: "frontApp" });
    const hasCells = allElements(snap).some((e) => e.role === "cell");
    if (hasCells) break;
    const back = allElements(snap).find(
      (e) =>
        visible(e) &&
        e.role === "button" &&
        /Inbox|收件箱|All Inboxes|所有收件箱|Back|返回|iCloud/i.test(e.label || ""),
    );
    if (back) await tapPoint(back.point, 800);
  }

  await scrollMailInboxToTop(screenInfo);

  const deadline = Date.now() + 55000;
  while (Date.now() < deadline) {
    // Pull to refresh inbox.
    await input.swipe(
      [screenInfo.width * 0.5, screenInfo.height * 0.3],
      [screenInfo.width * 0.5, screenInfo.height * 0.78],
      { durationMs: 380 },
    );
    await pause(2200);

    const snap = await accessibility.snapshot({ scope: "frontApp" });
    const cells = allElements(snap).filter(
      (e) => visible(e) && e.role === "cell" && typeof e.label === "string",
    );
    const hit = cells.find(
      (c) =>
        vendorPattern.test(c.label) &&
        (!baselineCells || !baselineCells.includes(c.label)),
    );
    if (hit) {
      await tapPoint(hit.point, 1400);
      const detail = await accessibility.snapshot({ scope: "frontApp" });
      const els = allElements(detail);
      for (const el of els) {
        const txt = textOf(el);
        if (wantLink) {
          const m = txt.match(/https:\/\/claude\.ai\/magic-link#[^\s"'<>]+/i);
          if (m) return { magicLink: m[0] };
        }
        const codeMatch = txt.match(/\b(\d{6})\b/);
        if (codeMatch && !wantLink) return { code: codeMatch[1] };
      }
      if (wantLink) {
        const linkEl = els.find(
          (e) =>
            visible(e) &&
            (e.role === "link" || e.traits?.includes("link")) &&
            /Sign in to Claude|Log in to Claude|登录 Claude/i.test(textOf(e)),
        );
        if (linkEl) {
          try {
            await clearPasteboard();
            await longPressPoint(linkEl.point, 900, 700);
            const menu = await accessibility.snapshot({ scope: "screen" });
            const copyLink = allElements(menu).find(
              (e) =>
                visible(e) &&
                /^(Copy Link|拷贝链接|复制链接|Copy)$/i.test((e.label || "").trim()),
            );
            if (copyLink) {
              await tapPoint(copyLink.point, 500);
              const pb = ((await device.pasteboard()) || "").trim();
              if (/^https:\/\/claude\.ai\/magic-link#/i.test(pb)) {
                return { magicLink: pb };
              }
            }
          } finally {
            await clearPasteboard();
          }
        }
      }
      // Also inspect OCR on the open email in case code/text is rendered inside web view.
      try {
        const lines = await (await screen.screenshot()).recognizeText();
        const full = lines.map((l) => l.text).join("\n");
        const mCode = full.match(/\b(\d{6})\b/);
        if (mCode && !wantLink) return { code: mCode[1] };
      } catch (_) {}
    }
    await pause(2500);
  }
  return null;
}

async function fetchCodeFromGmailOcr(vendorWords, screenInfo) {
  // Note: Gmail on iOS 27 can crash AX snapshot with -Inf frame, so use OCR only.
  await device.launchApplication("com.google.Gmail");
  await pause(2200);
  const deadline = Date.now() + 50000;
  while (Date.now() < deadline) {
    await input.swipe(
      [screenInfo.width * 0.5, screenInfo.height * 0.28],
      [screenInfo.width * 0.5, screenInfo.height * 0.76],
      { durationMs: 380 },
    );
    await pause(2400);
    const img = await screen.screenshot();
    const lines = await img.recognizeText();
    const row = lines.find(
      (l) => vendorWords.test(l.text || "") && l.center && l.center[1] > 110,
    );
    if (row) {
      await tapPoint(row.center, 1600);
      const detailLines = await (await screen.screenshot()).recognizeText();
      for (const l of detailLines) {
        const m = (l.text || "").match(/\b(\d{6})\b/);
        if (m) return { code: m[1] };
      }
    }
    await pause(2500);
  }
  return null;
}

async function extractClaudeSixDigitViaSecondTab(bundleId, magicLink, screenInfo) {
  const isSafari = bundleId === "com.apple.mobilesafari";
  await device.launchApplication(bundleId);
  await pause(1000);

  let snap = await accessibility.snapshot({ scope: "screen" });
  const tabsBtn = allElements(snap).find(
    (e) =>
      visible(e) &&
      e.role === "button" &&
      /^(Tabs|标签页|分頁|Switch tabs|\d+\s+tabs?)/i.test((e.label || "").trim()),
  );
  if (!tabsBtn) return null;
  await tapPoint(tabsBtn.point, 900);

  snap = await accessibility.snapshot({ scope: "screen" });
  const newTabBtn = allElements(snap).find(
    (e) =>
      visible(e) &&
      e.role === "button" &&
      /^(New Tab|新建标签页|新增分頁)$/i.test((e.label || "").trim()),
  );
  if (!newTabBtn) return null;
  await tapPoint(newTabBtn.point, 900);

  await openUrlInBrowser(bundleId, magicLink, screenInfo);
  let sixDigit = null;
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    await pause(1200);
    snap = await accessibility.snapshot({ scope: "screen" });
    const challenge = detectHumanChallenge(snap);
    if (challenge) return { challenge };
    for (const el of allElements(snap)) {
      const m = (el.label || el.value || "").trim().match(/^(\d{6})$/);
      if (m) {
        sixDigit = m[1];
        break;
      }
    }
    if (sixDigit) break;
  }

  // Close temporary Tab 2 and return to Tab 1.
  if (isSafari) {
    snap = await accessibility.snapshot({ scope: "screen" });
    const bar = findAddressBar(snap, true);
    if (bar?.el?.point) {
      await longPressPoint(bar.el.point, 900, 650);
      const menu = await accessibility.snapshot({ scope: "screen" });
      const closeThis = allElements(menu).find(
        (e) =>
          visible(e) &&
          /^(Close This Tab|关闭此标签页|關閉此分頁)$/i.test((e.label || "").trim()),
      );
      if (closeThis) await tapPoint(closeThis.point, 900);
    }
  }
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

async function runOAuthFlow(screenInfo) {
  const bundleId =
    CFG.browser === "safari" ? "com.apple.mobilesafari" : "com.google.chrome.ios";

  if (CFG.phase === "start") {
    await openUrlInBrowser(bundleId, CFG.url, screenInfo);
  } else {
    await device.launchApplication(bundleId);
    await pause(1000);
  }

  const deadline = Date.now() + (CFG.timeoutMs || 120000);
  let filledEmail = false;
  let filledPassword = false;
  let authorizeTappedAt = 0;
  let reloadedAfterStuckAuthorize = false;
  let handledEmailOtp = false;

  while (Date.now() < deadline) {
    await dismissPasteAlertIfPresent();
    const snap = await accessibility.snapshot({ scope: "screen" });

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
      // Check if signed in as a different email on Claude consent screen.
      if (CFG.email) {
        const signedInMatch = joined.match(/Signed in as\s+([^\s\n]+@[^\s\n]+)/i);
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

      const authorizeBtn = els.find(
        (e) =>
          (e.role === "button" || e.traits?.includes("button")) &&
          /^(Authorize|Allow|授权|允许)$/i.test((e.label || "").trim()),
      );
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
            null,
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
        await device.launchApplication(bundleId);
        await pause(1000);
        if (mailRes?.code) {
          const afterMail = await accessibility.snapshot({ scope: "screen" });
          const codeField = allElements(afterMail).find(
            (e) =>
              visible(e) &&
              e.role === "textField" &&
              !/Address|Search/i.test(`${e.label || ""} ${e.identifier || ""}`),
          );
          if (codeField) {
            await fillTextField(codeField, mailRes.code);
            const afterFill = await accessibility.snapshot({ scope: "screen" });
            const verifyBtn = allElements(afterFill).find(
              (e) =>
                visible(e) &&
                e.role === "button" &&
                /Verify email address|Verify|Continue|验证|继续/i.test(
                  e.label || "",
                ),
            );
            if (verifyBtn) await tapPoint(verifyBtn.point, 1800);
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
          await fillTextField(emailField, CFG.email);
          filledEmail = true;
          const afterFill = await accessibility.snapshot({ scope: "screen" });
          const contBtn = allElements(afterFill).find(
            (e) =>
              visible(e) &&
              e.role === "button" &&
              /Continue with email|Continue|继续/i.test(e.label || ""),
          );
          if (contBtn) {
            await tapPoint(contBtn.point, 1800);
          } else {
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
              null,
              screenInfo,
            )
          : await fetchCodeFromGmailOcr(/OpenAI|ChatGPT/i, screenInfo);
        await device.launchApplication(bundleId);
        await pause(1000);
        if (mailRes?.code) {
          const afterMail = await accessibility.snapshot({ scope: "screen" });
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

  return {
    status: "need_human",
    reason: "timeout",
    detail: "等待手机浏览器完成登录超时，已保持手机亮屏以便手动确认",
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
