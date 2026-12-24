// The login itself, for ios_script.js: from the login page to the callback, by way of the mail with the code or the link.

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
    if (snap.app === MAIL) {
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
function justArrived(times, clocks, askedAt) {
  const clock = timeIn(clocks);
  if (clock === null) return true;
  const came = timeIn(times);
  if (came === null) return false; // "Yesterday", "Monday", a date
  const age = ((clock - came + 721) % 720) - 1;
  return age <= (askedAt ? Math.ceil((Date.now() - askedAt) / 60000) : 10);
}

async function fetchVerificationFromAppleMail(vendorPattern, wantLink, askedAt, deadline, screenInfo) {
  await launchApp(MAIL);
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
    const clocks = walkElements(snap.system).map((e) => e.label);
    const row = allElements(snap).find(
      (e) =>
        visible(e) &&
        e.role === "cell" &&
        vendorPattern.test(e.label || "") &&
        !opened.has(nameOf(e)) &&
        justArrived(e.label.split(/[,，]/), clocks, askedAt) &&
        !ofEarlierAttempt(e.label, askedAt),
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

// Gmail is read off a picture: its elements can fail to come over on iOS 27 ("unsupported value: -Inf"). A mail takes
// three lines of the list: who sent it and, at the right, when; what it is about; how it begins.
async function fetchVerificationFromGmail(vendorPattern, wantLink, askedAt, deadline, screenInfo) {
  const { width, height } = screenInfo;
  await launchApp(GMAIL, { restart: true }); // that brings it to the top of the inbox
  await pause(2600);
  const began = Date.now();
  const until = Math.min(began + 75000, deadline);
  const opened = [];
  let lost = 0;
  while (Date.now() < until) {
    const lines = (await readText()).filter((l) => l.center && l.text);
    const words = (re) => lines.find((l) => re.test(l.text.trim()));
    if (!words(GMAIL_LIST)) {
      // Something that Gmail wants to tell first, or a mail that is open.
      const no = words(GMAIL_NO);
      await tapPoint(no ? no.center : [32, 54], 1800);
      continue;
    }
    const clocks = lines.filter((l) => l.center[1] < 24).map((l) => l.text);
    const rows = lines
      .filter((l) => l.center[1] > 110 && l.center[1] < height * 0.93 && vendorPattern.test(l.text))
      .sort((a, b) => a.center[1] - b.center[1])
      .filter((l, i, all) => !i || l.center[1] - all[i - 1].center[1] > 30) // one line of each
      .map((l) => {
        const near = lines.filter((o) => Math.abs(o.center[1] - l.center[1]) < 27);
        const times = near.filter((o) => o.center[0] > width * 0.7).map((o) => o.text);
        const sure = near.some((o) => /\b(link|code|sign ?in|log ?in)\b|登录|验证码/i.test(o.text));
        return { point: l.center, times, sure, name: near.map((o) => o.text.replace(/\W/g, "")).join() };
      })
      .sort((a, b) => b.sure - a.sure);
    // Two mails of the same minute look the same here: a new one is above those that were opened.
    const times = (all, name) => all.filter((other) => other === name).length;
    const names = rows.map((r) => r.name);
    const row = rows.find(
      (r) =>
        (r.sure || Date.now() - began > 25000) && // does not sound like it: only when no other comes
        times(names, r.name) > times(opened, r.name) &&
        (!r.times.length || justArrived(r.times, clocks, askedAt)),
    );
    if (row) {
      await tapPoint(row.point, 1800);
      const found = await readGmailMessage(wantLink, askedAt, screenInfo);
      // Right after a mail came in, a tap on it can do nothing. So tap again; the back button is not there in the list.
      if (found?.list && ++lost < 5) continue;
      opened.push(row.name);
      if (found?.list) continue;
      if (found) return found;
      await tapPoint([32, 54], 1500);
      continue;
    }
    // Pull to refresh.
    await input.swipe([width * 0.5, height * 0.33], [width * 0.5, height * 0.76], { durationMs: 400 });
    await pause(3200);
  }
  return null;
}

// The code or the link that they sent to CFG.email. Phones without the Gmail app have such an address in Mail.
async function fetchVerification(vendorPattern, wantLink, askedAt, deadline, screenInfo) {
  if (!/@(icloud|me|mac)\.com$/i.test(CFG.email || "")) {
    try {
      return await fetchVerificationFromGmail(vendorPattern, wantLink, askedAt, deadline, screenInfo);
    } catch (err) {
      if (!/no app with the bundle ID/i.test(String(err?.message || err))) throw err;
    }
  }
  return fetchVerificationFromAppleMail(vendorPattern, wantLink, askedAt, deadline, screenInfo);
}

// `stuck` in what it gives back: somebody who sees the screen may get on from here. Without it nobody can, or only the
// person whose account it is.
async function runOAuthFlow(screenInfo) {
  const bundleId = browserId();

  let old = null;
  if (CFG.phase === "start") {
    old = await openLoginPage(screenInfo);
  } else {
    await launchApp(bundleId);
    await pause(1000);
  }

  const deadline = Date.now() + (CFG.timeoutMs || 180000);
  let filledEmail = false;
  let filledPassword = false;
  let authorizeTappedAt = 0;
  let reloadedAfterStuckAuthorize = false;
  let handledEmailOtp = false;
  let cookieTaps = 0;
  let reopened = 0;
  let asked = 0; // how often this run made them send a mail, and when it last did
  let askedAt = 0;
  let snap;

  while (Date.now() < deadline) {
    snap = await readScreen();
    const allowPaste = findButton(snap, ALLOW_PASTE);
    if (allowPaste) {
      await tapPoint(allowPaste.point, 700);
      continue;
    }
    if (snap.app === HOME_SCREEN && (await refuseQuestion()).refused) continue;
    if (old && oldPageStays(snap, old)) {
      await pause(1000);
      continue;
    }
    old = null;
    // The address came to nothing, or whoever had the phone in between has closed the page.
    if (onNewTab(snap)) {
      if (reopened++ === 2) break;
      old = await openUrlInBrowser(bundleId, CFG.url, screenInfo);
      continue;
    }

    // 1. Check if callback URL or authorization code is already ready.
    const callback = await extractCallback(snap);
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

    // 3. A question about cookies lies over the page and takes the taps meant for it: say no. Not "Decline": that one is
    // next to "Authorize".
    const rejectBtn = /cookie/i.test(joined) && findButton(snap, /^(Reject\b|拒绝|拒絕|全部拒绝|全部拒絕)/i);
    if (rejectBtn && cookieTaps < 3) {
      cookieTaps++;
      await tapPoint(rejectBtn.point, 900);
      continue;
    }

    // 4. Provider-specific login & consent progression.
    if (CFG.tool === "claude") {
      let authorizeBtn = findAuthorize(snap);
      let account = signedInAs(snap);
      if (!authorizeTappedAt && (authorizeBtn || /would like to connect to your Claude/i.test(joined))) {
        ({ button: authorizeBtn, account } = await seeConsent(snap, screenInfo));
      }
      const stop = await accountStop(snap, account, screenInfo);
      if (stop) return stop;

      // "Sign in again to continue": the browser is signed in, but it was too long ago.
      const findAgain = (s) => findButton(s, /^Sign in again$/i);
      if (findAgain(snap)) {
        await pressInPage(snap, findAgain, screenInfo);
        continue;
      }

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
          old = await openUrlInBrowser(bundleId, CFG.url, screenInfo);
          continue;
        }
      }

      // Claude Check your email -> 2-tab in-place 6-digit verification code flow. The field for the code is on this page,
      // or behind a button.
      const findCodeButton = (s) =>
        allElements(s).find(
          (e) =>
            visible(e) &&
            (e.role === "button" || e.role === "link") &&
            /Enter verification code|输入验证码/i.test(e.label || ""),
        );
      if (
        !handledEmailOtp &&
        /Check your email|We sent a temporary login|Enter verification code/i.test(
          joined,
        )
      ) {
        if (findCodeButton(snap)) await pressInPage(snap, findCodeButton, screenInfo);
        handledEmailOtp = true;
        let mailRes = await fetchVerification(/Anthropic|Claude/i, true, askedAt, deadline, screenInfo);
        if (mailRes?.magicLink || mailRes?.copied) {
          const tab2 = await extractClaudeSixDigitViaSecondTab(
            bundleId,
            mailRes.magicLink || null,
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
          // The button is still there when the first tap on it was lost.
          const entry = await scrollTo(await readScreen(), (s) => findCodeField(s) || findCodeButton(s), screenInfo);
          let codeField = entry.hit;
          if (codeField && codeField.role !== "textField") {
            await tapPoint(codeField.point, 1800);
            codeField = (await scrollTo(await readScreen(), findCodeField, screenInfo)).hit;
          }
          if (codeField) {
            await fillTextField(codeField, mailRes.code);
            await submit(/^(Verify email address|Verify|Continue|验证|继续)$/i, screenInfo);
            continue;
          }
        }
        return {
          status: "need_human",
          reason: "mail",
          stuck: true,
          detail: "请在手机上完成 Claude 邮箱验证码输入并点授权，完成后继续",
        };
      }

      // Claude email entry screen. A tap can get lost, when Safari has just put its banner for the Claude app on top of the
      // page and everything has moved down, say: tap again if the page is still there 10 s later. Not while it says that
      // it is loading: every tap sends another mail, and only the link in the last one is any good.
      const findEmail = (s) =>
        allElements(s).find(
          (e) =>
            visible(e) &&
            e.role === "textField" &&
            !e.secure &&
            /email|邮箱/i.test(`${e.label || ""} ${e.placeholder || ""} ${e.identifier || ""}`),
        );
      const emailField = CFG.email && findEmail(snap);
      if (emailField && asked < 3 && Date.now() - askedAt >= 10000 && !isLoading(snap)) {
        // As a rule it is there already: the address of the page brings it along.
        if ((emailField.value || "").trim().toLowerCase() !== CFG.email.toLowerCase()) {
          await fillTextField(emailField, CFG.email);
        }
        const down = await scrollTo(
          await readScreen(),
          (s) => findButton(s, /^(Continue with email|Continue|继续)$/i),
          screenInfo,
        );
        if (isLoading(down.snap)) continue; // the keyboard lay over that
        const target = down.hit || findEmail(down.snap); // without such a button the return key will do
        if (target) {
          asked++;
          askedAt = Date.now();
          await tapPoint(target.point, down.hit ? 1800 : 500);
          if (!down.hit) {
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
        const mailRes = await fetchVerification(/OpenAI|ChatGPT/i, false, askedAt, deadline, screenInfo);
        await launchApp(bundleId);
        await pause(1000);
        if (mailRes?.code) {
          const { hit: codeField } = await scrollTo(await readScreen(), findCodeField, screenInfo);
          if (codeField) {
            await fillTextField(codeField, mailRes.code);
            await input.pressKey("return");
            await pause(1800);
            continue;
          }
        }
        return {
          status: "need_human",
          reason: "mail",
          stuck: true,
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

      // Consent / Continue button; on a small phone it may be below the edge of the screen.
      const findConsent = (s) => findButton(s, /^(Continue|Authorize|Allow|Accept|Sign in|继续|授权|允许)$/i);
      if (
        (findConsent(snap) || /Sign in to Codex/i.test(joined)) &&
        (await pressInPage(snap, findConsent, screenInfo))
      ) {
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
          await submit(/^(Next|下一步|繼續|Continue)$/i, screenInfo);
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
          await submit(/^(Next|下一步|繼續|Continue)$/i, screenInfo);
          continue;
        }
      }

      // Google OAuth consent Continue / Allow / Sign in button; on a small phone it is below the edge of the screen.
      const findAllow = (s) => findButton(s, /^(Continue|Allow|Sign in|继续|允许|登录|授權)$/i);
      if (
        (findAllow(snap) ||
          /Sign in to Antigravity|wants to access your Google Account|想要访问您的 Google 账号/i.test(joined)) &&
        (await pressInPage(snap, findAllow, screenInfo))
      ) {
        continue;
      }
    }

    await pause(1500);
  }

  const title = pageTitle(snap);
  const waited = reopened > 2 ? "登录页一直没有打开" : "等待手机浏览器完成登录超时";
  return {
    status: "need_human",
    reason: "timeout",
    stuck: true,
    detail: `${waited}${title && `，停在「${title}」这一页`}，已保持手机亮屏以便手动确认`,
  };
}
