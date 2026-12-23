// 登录时手机画面的本机网页（cli/src/cmd/login/ios_viewer.html）的脚本在 Node 里跑：浏览器是假的（几个元素、WebSocket、VideoDecoder、表）。
// tests/ios_view.rs 起它，也可以自己跑：node tests/ios_viewer.mjs [网页]。这里不判断对错：每种情形一步步走，把每一步以后页面上是什么样
// 交回去（一段 JSON）：[盖着的那一层写着什么（空的是收起来了，看得到画面）, 建过几个解码器, 画过几帧, 向手机要过几次完整的画面]。
// 假的解码器照 WebCodecs 的规范：出了错就是 closed，再也不能用；刚 configure 完的第一帧要是完整的。真的解码在真的浏览器里看
// （docs/dev/ios-login.md「测试」）
import { readFileSync } from 'node:fs';

const html = readFileSync(process.argv[2] ?? new URL('../cli/src/cmd/login/ios_viewer.html', import.meta.url), 'utf8');
const script = html.split('<script>')[1].split('</script>')[0];

// 一帧画面拆成的几个 NAL：完整的（带着参数集，每次都一样）、接着上一帧变的
const VPS = [0x40, 1, 12, 1, 0xff, 0xff];
const SPS = [0x42, 1, 1, 1, 0x60, 0, 0, 3, 0, 0xb0, 0, 0, 3, 0, 0, 3, 0, 0x78, 0xa0, 3, 0xc0, 0x80, 0x10, 0xe5];
const PPS = [0x44, 1, 0xc1, 0x73];
const KEY = [VPS, SPS, PPS, [0x26, 1, 0xaf, 9]];
const DELTA = [[2, 1, 0xd0, 9]];

class Page {
  sockets = [];
  decoders = [];
  drawn = 0;
  now = 1_000_000;
  timers = [];
  parts = new Map();
  seq = 0;
  frames = 0;

  constructor({ supported = true, api = true } = {}) {
    const page = this;
    class VideoDecoder {
      state = 'unconfigured';
      fresh = true;
      constructor(init) {
        this.init = init;
        page.decoders.push(this);
      }
      static async isConfigSupported(config) {
        return { supported: supported && config.codec.startsWith('hvc1.'), config };
      }
      configure() {
        if (this.state === 'closed') throw new Error('InvalidStateError');
        this.state = 'configured';
      }
      decode(chunk) {
        if (this.state !== 'configured' || (this.fresh && chunk.type !== 'key')) throw new Error('InvalidStateError');
        this.fresh = false;
        this.init.output({ displayWidth: 750, displayHeight: 1334, close() {} });
      }
      close() {
        this.state = 'closed';
      }
    }
    class WebSocket {
      static OPEN = 1;
      readyState = 1;
      sent = [];
      constructor() {
        page.sockets.push(this);
      }
      send(text) {
        this.sent.push(text);
      }
      close() {
        this.readyState = 3;
      }
    }
    const document = { getElementById: (id) => this.part(id), querySelectorAll: () => [], activeElement: null };
    const given = {
      document,
      WebSocket,
      VideoDecoder: api ? VideoDecoder : undefined,
      EncodedVideoChunk: function (init) { Object.assign(this, init); },
      window: { addEventListener() {} },
      location: { hash: '#0123456789abcdef0123456789abcdef', protocol: 'http:', host: '127.0.0.1:9' },
      fetch: async () => ({ ok: true, json: async () => ({ hands: false }) }),
      Date: { now: () => this.now },
      setTimeout: (run, ms) => this.timers.push({ run, at: this.now + ms }) && this.timers.at(-1),
      clearTimeout: (timer) => { this.timers = this.timers.filter((t) => t !== timer); },
      requestAnimationFrame: () => 0,
      cancelAnimationFrame() {},
    };
    new Function(...Object.keys(given), script)(...Object.values(given));
  }

  part(id) {
    if (!this.parts.has(id)) {
      const classes = new Set(id === 'reconnectBtn' ? ['hidden'] : []), heard = {};
      this.parts.set(id, {
        style: {},
        classList: {
          add: (c) => classes.add(c),
          remove: (c) => classes.delete(c),
          contains: (c) => classes.has(c),
          toggle: (c, on = !classes.has(c)) => (on ? classes.add(c) : classes.delete(c), on),
        },
        addEventListener: (type, run) => { (heard[type] ??= []).push(run); },
        fire: (type) => heard[type]?.forEach((run) => run({})),
        getBoundingClientRect: () => ({ left: 0, top: 0, width: 300, height: 600 }),
        getContext: () => ({ save() {}, translate() {}, rotate() {}, restore() {}, drawImage: () => { this.drawn += 1; } }),
      });
    }
    return this.parts.get(id);
  }

  // 等页面里的 async 都走完
  settle() {
    return new Promise((done) => { setImmediate(done); });
  }

  async wait(ms) {
    const till = this.now + ms;
    for (;;) {
      const next = this.timers.filter((t) => t.at <= till).sort((a, b) => a.at - b.at)[0];
      if (!next) break;
      this.timers = this.timers.filter((t) => t !== next);
      this.now = Math.max(this.now, next.at);
      next.run();
      await this.settle();
    }
    this.now = till;
  }

  // 桥那一头发来的一条
  say(data) {
    this.sockets.at(-1).onmessage({ data });
    return this.settle();
  }

  hello() {
    return this.say(JSON.stringify({ type: 'hello', name: 'iPhone SE3-1', video: { width: 750, height: 1334 } }));
  }

  // 一帧：一个 NAL 一个 RTP 包，最后一个带 marker（swipt-remote.1 的一条里能有好几个包，前面 13 个字节是时间、通道、长度）
  frame(nals) {
    this.frames += 1;
    const bytes = nals.flatMap((nal, i) => {
      this.seq += 1;
      const rtp = [0x80, (i === nals.length - 1 ? 0x80 : 0) | 96, 0, this.seq, 0, 0, 0, this.frames, 0, 0, 0, 1, ...nal];
      return [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, rtp.length, ...rtp];
    });
    return this.say(Uint8Array.from(bytes).buffer);
  }

  // 解码器出错（显卡进程重启、数据坏了）
  break() {
    const d = this.decoders.at(-1);
    d.state = 'closed';
    d.init.error(new Error('Decoder error.'));
    return this.settle();
  }

  click(id) {
    this.part(id).fire('click');
    return this.settle();
  }

  look() {
    const over = this.part('overlay').classList.contains('hidden') ? '' : this.part('overlayMsg').textContent;
    const asked = this.sockets.flatMap((s) => s.sent).filter((t) => JSON.parse(t).type === 'keyframe').length;
    return [over, this.decoders.length, this.drawn, asked];
  }
}

const cases = {
  // 解码器出错了：下一帧变动的没法画，完整的来了（参数集和原来一样）就又看得到
  async broken(p, see) {
    await p.hello(); await p.frame(KEY); await p.frame(DELTA); see();
    await p.break(); see();
    await p.frame(DELTA); see();
    await p.frame(KEY); await p.frame(DELTA); see();
  },
  // 一秒里坏了两次、手机的屏幕不动：第二次的那一帧到时候也要
  async twice(p, see) {
    await p.hello(); await p.frame(KEY);
    await p.break(); await p.frame(KEY); see();
    await p.break(); see();
    await p.wait(1000); see();
    await p.frame(KEY); see();
    await p.wait(5000); see();
  },
  // 画布上的那一帧没了（显卡进程重启），解码器没说出错
  async blank(p, see) {
    await p.hello(); await p.frame(KEY); see();
    p.part('screen').fire('contextrestored'); see();
    await p.frame(KEY); see();
  },
  // 点「重新连接」是从头来
  async again(p, see) {
    await p.hello(); await p.frame(KEY); see();
    await p.click('reconnectBtn'); see();
    await p.hello(); see();
    await p.frame(KEY); see();
  },
  // 浏览器解不了：断开、重新连上以后还是照实说，不说成在等手机
  async unsupported(p, see) {
    await p.hello(); await p.frame(KEY); see();
    p.sockets.at(-1).onclose({ reason: '' });
    await p.wait(2000); await p.hello(); await p.frame(KEY); see();
  },
  async no_api(p, see) {
    await p.hello(); await p.frame(KEY); see();
  },
};

const out = {};
for (const [name, run] of Object.entries(cases)) {
  const p = new Page({ supported: name !== 'unsupported', api: name !== 'no_api' }), steps = [];
  try {
    await run(p, () => steps.push(p.look()));
  } catch (e) {
    steps.push(String(e?.stack ?? e));
  }
  out[name] = steps;
}
console.log(JSON.stringify(out));
