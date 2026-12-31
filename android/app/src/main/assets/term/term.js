// 终端的页面（android/app/src/main/assets/term/）：xterm.js 只管画。App（ui/TermView.kt）经 WebMessagePort 和它一来一回，
// 一条消息是一段字，头一个字说是哪一种（格式见 TermView.kt 开头的说明）。页面由 App 自己给（shouldInterceptRequest），CSP 不让连
// 任何地方；键盘、手势都在 App 那边：页面不拿焦点、不弹输入法（从不调 term.focus）
(function () {
  'use strict';

  var port = null;
  var early = [];

  function post(s) {
    if (port) port.postMessage(s);
    else early.push(s);
  }

  window.onerror = function (m) {
    post('e' + m);
  };

  var fs = /[?&]fs=(\d+)/.exec(location.search);

  // 和 iPhone 的 SwiftTerm 一样：Terminal.app 的 16 色、黑底、浅灰的字，回滚 5000 行（和 iPhone 一样：普通屏幕的会话输出都留在回滚里，
  // 手指往回拖看的就是它；Mac App 是 10000 行），光标不闪
  var term = new Terminal({
    fontFamily: 'monospace',
    fontSize: fs ? Number(fs[1]) : 12,
    scrollback: 5000,
    cursorBlink: false,
    // 页面从不拿焦点：光标照常画实心的块，不画成没聚焦时的空心框
    cursorInactiveStyle: 'block',
    theme: {
      background: '#000000',
      foreground: '#e0e0e6',
      cursor: '#e0e0e6',
      cursorAccent: '#000000',
      selectionBackground: 'rgba(255, 255, 255, 0.3)',
      black: '#000000',
      red: '#c23621',
      green: '#25bc24',
      yellow: '#adad27',
      blue: '#492ee1',
      magenta: '#d338d3',
      cyan: '#33bbc8',
      white: '#cbcccd',
      brightBlack: '#818383',
      brightRed: '#fc391f',
      brightGreen: '#31e722',
      brightYellow: '#eaec23',
      brightBlue: '#5833ff',
      brightMagenta: '#f935f8',
      brightCyan: '#14f0f0',
      brightWhite: '#e9ebeb',
    },
  });
  var box = document.getElementById('term');
  term.open(box);
  // xterm.js 头一次拿到焦点（或者进出备用屏）以前不画光标，页面又从不拿焦点：一打开就算它可以画了（藏不藏照会话的 DECTCEM）
  term._core.coreService.isCursorInitialized = true;

  // 终端自己回答的查询（光标在哪、颜色……）、滚轮、粘贴：App 发给会话。几格滚轮攒在一起一次交过去（wheel）
  var gathered = null;
  var gatheredB = null;
  term.onData(function (d) {
    if (gathered !== null) gathered += d;
    else post('d' + d);
  });
  term.onBinary(function (d) {
    if (gatheredB !== null) gatheredB += d;
    else post('B' + btoa(d));
  });

  function num(v, d) {
    if (Array.isArray(v)) v = v[0];
    return typeof v === 'number' && v > 0 ? v : d;
  }

  // kitty 键盘协议的标志（照 SwiftTerm：主屏、备用屏各一份，各有一个栈，最多 16 层；RIS 两份都清掉）。xterm.js 自己不认这个协议，
  // 这里只记着标志、回答查询：按键是 App 照标志编的（KeyEncoder）
  var KNOWN = 31;
  var DEPTH = 16;
  var kitty;
  // 滚轮换成方向键（DECSET 1007，备用屏上没开鼠标上报时）：SwiftTerm 默认开着，RIS 以后也开着
  var altScroll;

  function fresh() {
    kitty = { normal: { flags: 0, stack: [] }, alternate: { flags: 0, stack: [] } };
    altScroll = true;
  }
  fresh();

  function kk() {
    return term.buffer.active.type === 'alternate' ? kitty.alternate : kitty.normal;
  }

  var parser = term.parser;
  parser.registerCsiHandler({ prefix: '?', final: 'u' }, function () {
    term.input('\x1b[?' + kk().flags + 'u', false);
    return true;
  });
  parser.registerCsiHandler({ prefix: '=', final: 'u' }, function (params) {
    var f = num(params[0], 0) & KNOWN;
    var mode = num(params[1], 1);
    var k = kk();
    if (mode === 1) k.flags = f;
    else if (mode === 2) k.flags |= f;
    else if (mode === 3) k.flags &= ~f;
    return true;
  });
  parser.registerCsiHandler({ prefix: '>', final: 'u' }, function (params) {
    var k = kk();
    if (k.stack.length >= DEPTH) k.stack.shift();
    k.stack.push(k.flags);
    k.flags = num(params[0], 0) & KNOWN;
    return true;
  });
  parser.registerCsiHandler({ prefix: '<', final: 'u' }, function (params) {
    var k = kk();
    var n = num(params[0], 1);
    if (n > k.stack.length) {
      k.stack = [];
      k.flags = 0;
    } else {
      for (var i = 0; i < n; i++) k.flags = k.stack.pop();
    }
    return true;
  });

  function decset(on) {
    return function (params) {
      for (var i = 0; i < params.length; i++) if (num(params[i], 0) === 1007) altScroll = on;
      return false;
    };
  }
  parser.registerCsiHandler({ prefix: '?', final: 'h' }, decset(true));
  parser.registerCsiHandler({ prefix: '?', final: 'l' }, decset(false));
  parser.registerEscHandler({ final: 'c' }, function () {
    fresh();
    return false;
  });

  // OSC 52：会话里的程序要往剪贴板里放字（App 看它在前台、终端接着键盘才放）。读剪贴板的不答
  parser.registerOscHandler(52, function (data) {
    var i = data.indexOf(';');
    if (i < 0) return true;
    var body = data.slice(i + 1);
    if (body !== '?' && body !== '') post('c' + body);
    return true;
  });

  // 会话里的程序自己写的通知（和 iPhone 的 TerminalSurface 认的一样）：OSC 777 是 notify;标题;正文，OSC 9 只有正文（后面是数字的是
  // ConEmu 的进度条这类，不是通知）。交给 App 弹（清理、限长度、几秒最多一条在 App 里）
  parser.registerOscHandler(777, function (data) {
    var p = data.split(';');
    if (p.length >= 3 && p[0] === 'notify') post('n' + JSON.stringify([p[1], p.slice(2).join(';')]));
    return true;
  });
  parser.registerOscHandler(9, function (data) {
    if (data !== '' && !/^[0-9]/.test(data)) post('n' + JSON.stringify(['', data]));
    return true;
  });

  // 写完一段看一眼模式：鼠标上报、备用屏、滚轮换方向键、方向键的写法（DECCKM）、kitty 的标志。App 照它们决定手指拖动、按键怎么发
  var shown = '';
  function modes() {
    var m = term.modes;
    return [
      m.mouseTrackingMode !== 'none' ? 1 : 0,
      term.buffer.active.type === 'alternate' ? 1 : 0,
      altScroll ? 1 : 0,
      m.applicationCursorKeysMode ? 1 : 0,
      kk().flags,
    ].join(' ');
  }
  function check() {
    var now = modes();
    if (now === shown) return;
    shown = now;
    post('m ' + now);
  }

  function bytes(b64) {
    var s = atob(b64);
    var a = new Uint8Array(s.length);
    for (var i = 0; i < s.length; i++) a[i] = s.charCodeAt(i);
    return a;
  }

  // 手指拖动是滚轮（会话开了鼠标上报时）：n 格，负的往上（往回看）。col、row 是手指下面那一格（从 0 数）。几格攒在一起一次交给 App：
  // 一格一条的话，到了 Claude Code 那里可能算成隔得很近的几下、加速（iPhone 的 sendWheel 也攒着）
  function wheel(n, col, row) {
    var mouse = term._core.coreMouseService;
    var cell = term._core._renderService.dimensions.css.cell;
    gathered = '';
    gatheredB = '';
    try {
      for (var i = 0; i < Math.abs(n); i++) {
        mouse.triggerMouseEvent({
          col: col,
          row: row,
          x: Math.round(col * cell.width),
          y: Math.round(row * cell.height),
          button: 4,
          action: n < 0 ? 0 : 1,
          ctrl: false,
          alt: false,
          shift: false,
        });
      }
    } finally {
      var d = gathered;
      var b = gatheredB;
      gathered = null;
      gatheredB = null;
      if (d) post('d' + d);
      if (b) post('B' + btoa(b));
    }
  }

  // 屏幕上看得到的那几行（「选择文字」）：折过来的行接回去，行尾的空格去掉
  function screen() {
    var b = term.buffer.active;
    var out = '';
    for (var y = 0; y < term.rows; y++) {
      var line = b.getLine(b.viewportY + y);
      if (!line) break;
      var next = b.getLine(b.viewportY + y + 1);
      var wrapped = y + 1 < term.rows && next && next.isWrapped;
      out += line.translateToString(!wrapped) + (wrapped ? '' : '\n');
    }
    return out.replace(/\s+$/, '');
  }

  // 点了这一格：它在一个网址里的话回这个网址（折过来的行连起来找；中文的标点、全角的字、句末的标点不算网址里的）
  var URL_RE = /https?:\/\/[^\s"'<>\x60\u{3000}-\u{303f}\u{ff01}-\u{ff5e}]+/gu;
  function linkAt(col, row) {
    var b = term.buffer.active;
    var y = b.viewportY + row;
    var first = y;
    while (first > 0) {
      var l = b.getLine(first);
      if (!l || !l.isWrapped) break;
      first--;
    }
    var text = '';
    var at = -1;
    var cell;
    for (var j = first; ; j++) {
      var line = b.getLine(j);
      if (!line || (j > first && !line.isWrapped)) break;
      for (var x = 0; x < term.cols; x++) {
        cell = line.getCell(x, cell);
        if (!cell) break;
        var here = j === y && x === col;
        if (cell.getWidth() === 0) {
          if (here) at = Math.max(0, text.length - 1);
          continue;
        }
        if (here) at = text.length;
        text += cell.getChars() || ' ';
      }
    }
    if (at < 0) return '';
    URL_RE.lastIndex = 0;
    var m;
    while ((m = URL_RE.exec(text))) {
      if (at >= m.index && at < m.index + m[0].length) return trim(m[0]);
    }
    return '';
  }

  function trim(u) {
    u = u.replace(/[.,;:!?'"]+$/, '');
    var pairs = { ')': '(', ']': '[', '}': '{' };
    while (/[)\]}]$/.test(u)) {
      var close = u.slice(-1);
      if (u.split(pairs[close]).length >= u.split(close).length) break;
      u = u.slice(0, -1);
    }
    return u;
  }

  // ---- 手指拖着、会话里的程序自己翻页（Claude Code 的全屏界面收滚轮，less、man 收方向键）时盖在会挪的那几行上的一层：iPhone 的
  // ScrollVeil.swift（docs/dev/ios.md「滚动」、android.md「终端」）。拼哪几行、摆在哪是 App 定的（ui/TermRoll.kt、ui/ScrollVeil.kt，
  // 照 :kit 的 Scroll.kt），这里只管拷、拼、挪。App 说开始（r 第几次拖动）以后，xterm.js 每画好一帧（DOM 的画法：屏幕上一行一个 div），
  // 每一行拷一份留着（最近 KEEP 帧，和上一次拼进来的那一帧），连同每一行的字交给 App（R第几次 编号 毫秒 最新 竖线 几行\n第 0 行的字\n
  // 第 1 行…；毫秒是拷这一帧花的，最新：停在最新那一屏是 1，竖线、几行见 dock；带着第几次，上一次拖动拷的晚到了 App 认得出来）；App 认出
  // 整块挪了几行，说哪一帧的哪几行（只占一边的窗口：哪几列）拼进来（g；还没盖上时先说留着哪一帧，f：头一次盖上从它拷），每一帧说摆在哪
  // （y 行）；一帧里说的几句攒成一条（z），一起办完再画，不会先照旧的位置画一帧。拷的是 xterm.js 自己画好的行，字体、颜色、字距照它的
  // 样式（拼出来的那一条也叫 xterm-rows，行容器上的内联样式照抄），停在整行上时和底下画的一个像素都不差：撤掉（u）时看不出换过。
  // r0：到此为止，不再拷。
  // 会话不收滚轮、方向键时翻的是 xterm.js 自己的回滚（r 第几次 1；Mac 的「本地的回滚」）：屏幕整个盖上，App 让翻到哪一行（j 第几行
  // 第几次：P，开始那一刻是 0，往回是正）就翻过去重画一遍，拷下来交过去时带着这一帧翻到了第几行、能翻到哪（最新那一屏、最早那一屏）、
  // 画到了 App 让翻的第几次（R第几次 编号 毫秒 P 最新 最早 第几次，不带字）。开始时在回滚里放一个记号（清屏、擦行、滚动区域里插行删行
  // 只动屏幕上的那几行，碰不到它）：缓冲区满了挤掉最早的几行时它跟着往上挪，开始时屏幕最上面那一行一直认得出来；它跟着挤掉的行没了
  // （清了回滚）就说 X第几次。到此为止（e 第几行）翻到那一行，等那一帧画好了再撤掉盖着的（同一帧里换过去，看不出换过；不带第几行的
  // 不翻：打了字、粘贴，停在最新那一屏的跟着 b 滚到最下面）。
  // 普通屏幕上手指按着的也许是会话里的程序自己滚的一块（/btw、评审的窗口、Codex 翻着看的几屏），照屏幕上的字才认得出：App 先说 r 第几次 2，
  // 照自己的回滚开始，每一帧连同字一起交过去；App 说 j 就是翻自己的（往后不带字），说 i 就是它，往后和程序自己翻页的一样
  var screenBox = box.querySelector('.xterm-screen');
  var rowsBox = box.querySelector('.xterm-rows');
  // 拷下的只留最近 KEEP 帧和钉住的那一帧（还没盖上时是 App 认过的上一帧，盖上以后是上一次拼进来的那一帧）；TermRollTest 的假页面照它
  var KEEP = 12;
  var rolling = 0;
  var seq = 0;
  var snaps = {};
  var pinned = 0;
  var veil = null;
  var strip = null;
  var pieces = {};
  var region = [0, 0];
  var place = 0;
  var lineH = 0;
  var zoom = 1;
  // 自己的回滚：开始时的记号、它离屏幕最上面那一行几行（没有记号时是那时屏幕最上面那一行）、画到了 App 让翻的第几次；
  // 到此为止以后等下一帧画好了再撤掉盖着的
  var local = null;
  var ending = false;
  var endTimer = 0;

  // asks：还没定翻的是不是自己的回滚（r 第几次 2）
  function startLocal(asks) {
    var b = term.buffer.active;
    // 记号放在回滚里：开始时屏幕最上面那一行在回滚里就放在它上，在最下面时放在回滚的最后一行（屏幕上的行会被程序擦掉、插行时往后挪）；
    // 还没有回滚时放在第 0 行（没什么可翻的，它没了就到此为止）
    var at = Math.max(0, Math.min(b.viewportY, b.baseY - 1));
    var mark = null;
    try {
      mark = term.registerMarker(at - b.baseY - b.cursorY);
    } catch (e) {
      mark = null;
    }
    var l = { epoch: rolling, mark: mark, off: mark ? mark.line - b.viewportY : b.viewportY, filled: 0, asks: asks };
    local = l;
    if (mark) {
      mark.onDispose(function () {
        if (local === l) post('X' + l.epoch);
      });
    }
  }

  function dropLocal() {
    var l = local;
    local = null;
    if (l && l.mark) l.mark.dispose();
  }

  // 开始时屏幕最上面那一行现在在缓冲区里是第几行（认不出来了是 null）
  function localTop() {
    if (!local) return null;
    if (!local.mark) return local.off;
    return local.mark.isDisposed ? null : local.mark.line - local.off;
  }

  function finishEnd() {
    ending = false;
    clearTimeout(endTimer);
    uncover();
  }

  // 停靠在右边的窗口和它左边那一半的界线（:kit 的 ScreenPanel.Bar.find）：最右边那条从第 0 行起连着往下 8 行以上的竖线，[第几列, 几行]，
  // 没有是 [0, 0]。第 0 行最右边是窗口的 ✕ 才找（wantsBar）
  function dock() {
    var b = term.buffer.active;
    function at(y, x) {
      var line = b.getLine(b.viewportY + y);
      var cell = line && line.getCell(x);
      return cell ? cell.getChars() : '';
    }
    var first = b.getLine(b.viewportY);
    if (!first || !/✕$/.test(first.translateToString(true))) return [0, 0];
    for (var x = term.cols - 2; x > 0; x--) {
      var n = 0;
      while (n < term.rows && at(n, x) === '│') n++;
      if (n >= 8) return [x, n];
    }
    return [0, 0];
  }

  // 屏幕上每一行的字（行尾的空白去掉）；bar 是那条竖线在第几列时，每一行在那一列前面隔一个制表符（屏幕上的字里没有它）
  function texts(bar) {
    var b = term.buffer.active;
    var out = [];
    for (var y = 0; y < term.rows; y++) {
      var line = b.getLine(b.viewportY + y);
      if (!line) out.push('');
      else if (bar > 0) out.push(line.translateToString(false, 0, bar) + '\t' + line.translateToString(true, bar));
      else out.push(line.translateToString(true));
    }
    return out.join('\n');
  }

  function snapshot() {
    if (!rowsBox) return;
    var top = localTop();
    if (local && top === null) return;
    var t0 = performance.now();
    var kids = rowsBox.children;
    var copy = [];
    for (var i = 0; i < kids.length; i++) copy.push(kids[i].cloneNode(true));
    var id = ++seq;
    snaps[id] = copy;
    for (var k in snaps) if (+k <= id - KEEP && +k !== pinned) delete snaps[k];
    var b = term.buffer.active;
    var at;
    var rows = '';
    if (local) {
      at = [top - b.viewportY, top - b.baseY, top, local.filled];
      if (local.asks) rows = texts(0);
    } else {
      var bar = dock();
      at = [b.viewportY === b.baseY ? 1 : 0].concat(bar);
      rows = texts(bar[0]);
    }
    post('R' + rolling + ' ' + id + ' ' + (performance.now() - t0).toFixed(1) + ' ' + at.join(' ') + '\n' + rows);
  }
  term.onRender(function () {
    if (ending) finishEnd();
    if (rolling) snapshot();
  });

  // 一行在页面里占多高：xterm.js 给每一行定的高是小数，布局里取到 1/64 像素、一行一行摞起来；拼出来的几截照摞起来的位置摆
  // （照定的高乘行数，往下几十行会差出去零点几个像素）。量的是缩放以前的（v 说的缩放）
  function rowHeight() {
    var h = term._core._renderService.dimensions.css.cell.height;
    var kids = rowsBox.children;
    if (kids.length < 2) return h;
    var span = kids[kids.length - 1].getBoundingClientRect().top - kids[0].getBoundingClientRect().top;
    var per = Math.round((span / (kids.length - 1) / zoom) * 64) / 64;
    return Math.abs(per - h) < 0.5 ? per : h;
  }

  // 拼进来：o.r 屏幕上在挪的那几行（[头, 尾)），o.c 只盖这几列（[头, 尾)，没有是整个宽），o.d 不要了的几截，o.p 新的几截 [编号, 哪一帧,
  // 头一行, 尾, 那一帧那头翻到了第几行]：那一帧屏幕上的第「头一行 + 翻到的」行起，摆在第「头一行」行上（行号照 ScrollTape：开始时屏幕上的
  // 第 r 行是 r）
  function land(o) {
    if (!screenBox || !rowsBox) return;
    if (!veil) {
      lineH = rowHeight();
      veil = document.createElement('div');
      veil.style.cssText = 'position:absolute;left:0;right:0;overflow:hidden;background:' + term.options.theme.background;
      strip = document.createElement('div');
      strip.className = 'xterm-rows';
      strip.style.cssText = 'position:absolute;left:0;right:0;top:0';
      veil.appendChild(strip);
      screenBox.appendChild(veil);
    }
    // xterm.js 给行容器的字距（字宽和量的 W 差的那一点）、行高是内联的：拷的行挪进来照样要
    strip.style.letterSpacing = rowsBox.style.letterSpacing;
    strip.style.lineHeight = rowsBox.style.lineHeight;
    if (o.c) {
      // 只盖几列：行是整行拷的，往左挪过去，露出来的只有那几列
      var w = term._core._renderService.dimensions.css.cell.width;
      veil.style.left = o.c[0] * w + 'px';
      veil.style.right = 'auto';
      veil.style.width = (o.c[1] - o.c[0]) * w + 'px';
      strip.style.left = -o.c[0] * w + 'px';
    }
    region = o.r;
    veil.style.top = rowsBox.offsetTop + region[0] * lineH + 'px';
    veil.style.height = (region[1] - region[0]) * lineH + 'px';
    o.d.forEach(function (id) {
      if (pieces[id]) pieces[id].remove();
      delete pieces[id];
    });
    o.p.forEach(function (p) {
      var rows = snaps[p[1]];
      if (!rows) return;
      var piece = document.createElement('div');
      piece.style.cssText = 'position:absolute;left:0;right:0;top:' + p[2] * lineH + 'px';
      for (var r = p[2] + p[4]; r < p[3] + p[4]; r++) if (rows[r]) piece.appendChild(rows[r].cloneNode(true));
      strip.appendChild(piece);
      pieces[p[0]] = piece;
    });
    // 下一次留下的几截从这一帧里拷，新的一截从更新的帧里拷：早的不要了
    var cur = o.p[o.p.length - 1];
    if (cur) {
      pinned = cur[1];
      for (var k in snaps) if (+k < pinned) delete snaps[k];
    }
    show();
  }

  // 摆在 place（行）：屏幕上的第 r 行（region 里的）露出的是第 r - place 行。挪着的时候对齐到屏幕像素（字不虚）、交给合成器挪
  // （will-change）；停在整行上时照摞起来的位置摆，和底下的行画在一起
  function show() {
    if (!strip) return;
    var whole = Math.abs(place - Math.round(place)) < 1e-3;
    var d = window.devicePixelRatio || 1;
    var y = whole ? Math.round(place) * lineH : Math.round(place * lineH * d) / d;
    strip.style.transform = 'translateY(' + (y - region[0] * lineH) + 'px)';
    strip.style.willChange = whole ? 'auto' : 'transform';
  }

  function uncover() {
    if (veil) veil.remove();
    veil = null;
    strip = null;
    pieces = {};
  }

  // 一格多大（CSS 像素）、一个 CSS 像素是几个屏幕像素：App 照它算会话排几列几行、怎么缩放
  function measure() {
    var cell = term._core._renderService.dimensions.css.cell;
    if (!(cell.width > 0 && cell.height > 0)) {
      requestAnimationFrame(measure);
      return;
    }
    post('ready ' + cell.width + ' ' + cell.height + ' ' + (window.devicePixelRatio || 1));
    check();
  }

  // 排在 xterm.js 的写队列里还没轮到的改大小（回放的几段的 P，和这时来的 s）
  var resizing = 0;

  // 终端排成几列几行（s、P）
  function sized(c, r) {
    if (c !== term.cols || r !== term.rows) term.resize(c, r);
  }

  // 排进写的队列改大小（空的 write 的回调）：xterm.js 的 write 排着队、过一会儿才解析，这样在前面写的那些解析完以后、后面的以前
  function sizedInTurn(c, r, then) {
    resizing++;
    term.write('', function () {
      resizing--;
      sized(c, r);
      if (then) then();
    });
  }

  function handle(s) {
    var kind = s.charAt(0);
    var rest = s.slice(1);
    if (kind === 'o') {
      term.write(bytes(rest), check);
      return;
    }
    if (kind === 'p') {
      term.paste(rest);
      return;
    }
    if (kind === 'g') {
      land(JSON.parse(rest));
      return;
    }
    if (kind === 'z') {
      rest.split('\n').forEach(handle);
      return;
    }
    var a = rest.trim().split(' ').map(Number);
    switch (kind) {
      case 's':
        // 还有排着的改大小（回放的几段）：这一次也排进去，照先后，不然先改了的被后面那几段改回去
        if (resizing > 0) {
          sizedInTurn(a[0], a[1], check);
        } else {
          sized(a[0], a[1]);
          check();
        }
        break;
      case 'P':
        // 回放的一段是会话照这么大时写的（宿主的 PAST，TermView 的 sinkFn）：只改终端的行列，这一层的大小、缩放不动；在前面那几段
        // 写完以后、这一段以前改。最后一段是会话现在的大小（和 s 说的一样）
        sizedInTurn(a[0], a[1]);
        break;
      case 'v':
        zoom = a[0] > 0 ? a[0] : 1;
        box.style.transform = 'translate(' + a[1] + 'px, ' + a[2] + 'px) scale(' + a[0] + ')';
        break;
      case 'l':
        term.scrollLines(a[0]);
        break;
      case 'b':
        term.scrollToBottom();
        break;
      case 'w':
        wheel(a[0], a[1], a[2]);
        break;
      case 't':
        post('x' + screen());
        break;
      case 'k':
        post('L' + linkAt(a[0], a[1]));
        break;
      case 'r':
        rolling = a[0] > 0 ? a[0] : 0;
        snaps = {};
        pinned = 0;
        place = 0;
        dropLocal();
        if (rolling && a[1] > 0) startLocal(a[1] === 2);
        // 开始：马上重画一遍，拿到现在屏幕上的这一帧
        if (rolling) term.refresh(0, term.rows - 1);
        else uncover();
        break;
      case 'j':
        // 自己的回滚：翻到第 P 行（xterm.js 照能翻到的收住），重画一遍（没翻也画：App 等着这一帧）
        if (local) {
          var top = localTop();
          if (top !== null) term.scrollToLine(top - a[0]);
          if (a[1] > local.filled) local.filled = a[1];
          local.asks = false;
          term.refresh(0, term.rows - 1);
        }
        break;
      case 'i':
        // 拖的是屏幕上自己滚的一块：不是自己的回滚了（记号不要了，程序重画屏幕时它会没了）
        dropLocal();
        break;
      case 'e':
        // 自己的回滚到此为止：翻到第 P 行（不带的不翻），这一帧画好了再撤掉盖着的（页面不画的话过一会儿也撤）
        var end = localTop();
        if (rest.trim() !== '' && end !== null) term.scrollToLine(end - a[0]);
        rolling = 0;
        dropLocal();
        if (veil) {
          ending = true;
          term.refresh(0, term.rows - 1);
          clearTimeout(endTimer);
          endTimer = setTimeout(function () {
            if (ending) finishEnd();
          }, 250);
        }
        break;
      case 'f':
        // 还没盖上：头一次盖上要从这一帧（App 认过的上一帧）拷，留着它
        if (snaps[a[0]]) pinned = a[0];
        break;
      case 'y':
        place = a[0];
        show();
        break;
      case 'u':
        uncover();
        break;
    }
  }

  // App 在页面加载完以后交来一个端口（只认头一个）
  window.addEventListener('message', function (e) {
    if (port || e.data !== 'cca' || !e.ports || e.ports.length !== 1) return;
    port = e.ports[0];
    port.onmessage = function (m) {
      handle(String(m.data));
    };
    var q = early;
    early = [];
    q.forEach(post);
  });

  measure();
})();
