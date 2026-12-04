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

  // 和 iPhone 的 SwiftTerm 一样：Terminal.app 的 16 色、黑底、浅灰的字，回滚 500 行（SwiftTerm 的默认，Mac App 也是），光标不闪
  var term = new Terminal({
    fontFamily: 'monospace',
    fontSize: fs ? Number(fs[1]) : 12,
    scrollback: 500,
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

  // 终端自己回答的查询（光标在哪、颜色……）、滚轮、粘贴：App 发给会话
  term.onData(function (d) {
    post('d' + d);
  });
  term.onBinary(function (d) {
    post('B' + btoa(d));
  });
  term.onTitleChange(function (t) {
    post('T' + t);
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

  // 手指拖动是滚轮（会话开了鼠标上报时）：n 格，负的往上（往回看）。col、row 是手指下面那一格（从 0 数）
  function wheel(n, col, row) {
    var mouse = term._core.coreMouseService;
    var cell = term._core._renderService.dimensions.css.cell;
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
    var a = rest.trim().split(' ').map(Number);
    switch (kind) {
      case 's':
        if (a[0] !== term.cols || a[1] !== term.rows) term.resize(a[0], a[1]);
        check();
        break;
      case 'v':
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
