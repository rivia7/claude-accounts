// 并行评审（docs/dev/review.md）：每做完一轮，把这一轮新增的对话交给这台机器上 cca 的接收进程（经 Unix socket），评审回来了
// 在对话里显示出来，再随下一次请求带给 Claude。只看不拦：每个钩子都照常 next(e)，这里出了错就当没有它。
import type { Register } from 'claude-code'

// 一段文字最多多少个字符：你和 Claude 说的话、交给工具的一项参数、工具的结果（评审自己能打开文件看全的）
const SAID = 20000
const INPUT = 3000
const RESULT = 1500
// 一次最多交这么多（中途接着的会话头一次要交的可能很长，旧的不要）
const ALL = 400000

type Item = { kind: 'finding'; title: string; text: string; note: string; isShown?: boolean } | { kind: 'say'; text: string }
type Next = { busy?: boolean; say?: string; items?: Item[] }

let sock = ''
// 读到哪一行了（行的 uuid）
let cursor: string | undefined
// 一件一件来：先收的先交
let line: Promise<unknown> = Promise.resolve()
let isPolling = false
let isAgain = false
// 还没交给 Claude 的意见
let held: Extract<Item, { kind: 'finding' }>[] = []
// 输入框上面的那一行（正在评审）
let band = ''

function queue(fn: () => Promise<unknown>): Promise<unknown> {
  line = line.then(fn).catch(() => undefined)
  return line
}

// 等 p，最多等 ms 毫秒（到时候还没好就不等了：它自己接着做完）
function within($: any, p: Promise<unknown>, ms: number): Promise<unknown> {
  return Promise.race([p.catch(() => undefined), new Promise((ok) => $.clock.after(ms, () => ok(undefined)))])
}

// 太长的去掉中间，留三分之二的开头、三分之一的结尾（报错多半在结尾）。不从一个字的两半中间切
function cut(s: unknown, max: number): string {
  const t = typeof s === 'string' ? s : ''
  if (t.length <= max) return t
  let a = Math.floor((max * 2) / 3)
  let b = t.length - (max - a)
  if (t.charCodeAt(a - 1) >= 0xd800 && t.charCodeAt(a - 1) <= 0xdbff) a -= 1
  if (t.charCodeAt(b) >= 0xdc00 && t.charCodeAt(b) <= 0xdfff) b += 1
  return t.slice(0, a) + '\n…（省略 ' + (b - a) + ' 个字符）…\n' + t.slice(b)
}

function pack(r: any) {
  return {
    u: r.uuid,
    r: r.role,
    t: cut(r.text, SAID),
    use: (r.toolUses ?? []).map((x: any) => ({
      id: x.tool_use_id,
      n: x.tool,
      i: Object.entries(x.input ?? {}).map(([k, v]) => [k, cut(typeof v === 'string' ? v : JSON.stringify(v), INPUT)]),
    })),
    res: (r.toolResults ?? []).map((x: any) => ({ id: x.tool_use_id, t: cut(x.text, RESULT), e: x.isError === true })),
  }
}

// 上次读到的那一行以后新加的。那一行不在了（压缩、退回、清空过）就从头读：收过的行接收进程照 uuid 认得，不会重复算
async function fresh($: any) {
  const out: any[] = []
  for (;;) {
    let rows: any = cursor === undefined ? undefined : await $.session.messages({ after: cursor })
    const isAll = !Array.isArray(rows)
    if (isAll) rows = await $.session.messages({ last: 4096 })
    if (!Array.isArray(rows) || rows.length === 0) break
    cursor = rows[rows.length - 1].uuid ?? cursor
    out.push(...rows.map(pack))
    if (isAll || rows.length < 4096) break
  }
  let size = 0
  let from = out.length
  while (from > 0 && size < ALL) {
    from -= 1
    size += JSON.stringify(out[from]).length
  }
  return out.slice(from)
}

async function post($: any, body: Record<string, unknown>): Promise<any> {
  const r = await $.http.fetch('http://localhost/ev', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ v: 1, ...body }),
    socketPath: sock,
  })
  return JSON.parse(r.text || '{}')
}

// 正在评审的写在输入框上面，淡的一行；没评成的经引擎钉在下面（它在前面加 ⚠ 和 mod 的名字）
function tell($: any, d: { busy?: boolean; say?: string }) {
  const now = d.busy === true ? d.say || '' : ''
  if (now !== band) {
    band = now
    $.ui.invalidate('ui.render')
  }
  $.ui.status(d.busy === true ? undefined : d.say || undefined)
}

async function turn($: any) {
  const rows = await fresh($)
  if (rows.length === 0) return
  const a = await post($, { op: 'turn', rows })
  tell($, a)
  if (a.busy === true) void poll($)
}

// 等评审的结果，等到没有在评审的为止
async function poll($: any) {
  isAgain = true
  if (isPolling) return
  isPolling = true
  try {
    while (isAgain) {
      isAgain = false
      for (;;) {
        const r = await $.http.fetch('http://localhost/next', { socketPath: sock, timeoutMs: 600000 })
        const d: Next = JSON.parse(r.text || '{}')
        await show($, d)
        if (d.busy !== true) break
      }
    }
  } catch {
    tell($, {})
  } finally {
    isPolling = false
  }
}

async function show($: any, d: Next) {
  for (const x of d.items ?? []) {
    if (x.kind === 'finding') held.push(x)
    else $.ui.toast(x.text, { timeoutMs: 10000 })
  }
  tell($, d)
  await deliver($)
}

// 一条意见写两行：给你看的（马上显示，Claude 不读），给 Claude 的（随它的下一次请求带去，屏幕上不再写一遍）。
// 你打断了一轮以后，引擎到你的下一句话之前不收新的：留着，到时候再交
async function deliver($: any) {
  for (let x = held[0]; x; x = held[0]) {
    if (!x.isShown) {
      const a = await $.session.append({
        message: { type: 'system', name: 'cca-review.report', content: [{ type: 'text', text: x.title + '\n' + x.text }] },
      })
      if (a && 'deny' in a) return
      x.isShown = true
    }
    const b = await $.session.append({
      message: { type: 'user', name: 'cca-review.finding', content: [{ type: 'text', text: x.note + '\n\n' + x.text }] },
    })
    if (b && 'deny' in b) return
    held.shift()
  }
}

export const register: Register = (on) => {
  on('session.start', async ($, e, next) => {
    try {
      sock = e.isInteractive ? ((await $.env.get('CCA_REVIEW_SOCK')) ?? '') : ''
      if (sock) await within($, queue(() => post($, { op: 'hello' })), 1000)
    } catch {}
    return next(e)
  }).catch(($, e, next) => next(e))

  on('prompt.submit', async ($, e, next) => {
    try {
      if (sock && held.length > 0) await within($, deliver($), 1000)
    } catch {}
    return next(e)
  }).catch(($, e, next) => next(e))

  // 压缩会把旧的行去掉：先把还没交的收走
  on('session.compact', async ($, e, next) => {
    try {
      if (sock && e.agentId === undefined && e.trigger !== 'precompute') {
        await within(
          $,
          queue(async () => {
            const rows = await fresh($)
            if (rows.length > 0) await post($, { op: 'rows', rows })
          }),
          3000,
        )
      }
    } catch {}
    return next(e)
  }).catch(($, e, next) => next(e))

  on('turn.complete', async ($, e, next) => {
    const r = await next(e)
    if (sock && e.agentId === undefined && e.reason === 'answer') void queue(() => turn($))
    return r
  }).catch(($, e, next) => next(e))

  on('session.end', async ($, e, next) => {
    try {
      // /clear、换到别的对话：进程接着在新的对话里
      if (sock && (e.reason === 'clear' || e.reason === 'resume')) {
        cursor = undefined
        held = []
        tell($, {})
        await within($, queue(() => post($, { op: 'clear' })), 1000)
      }
    } catch {}
    return next(e)
  }).catch(($, e, next) => next(e))

  on('ui.render', { component: 'AbovePrompt' }, ($, e, next) => {
    if (!band || e.props.hasSurvey) return next(e)
    const { Box, Text } = $.ui.resolve(e)
    return (
      <Box>
        <Text dimColor>{band}</Text>
      </Box>
    )
  }).catch(($, e, next) => next(e))

  on('ui.render', { plugin: 'cca-review', component: 'report' }, ($, e) => {
    const { Box, Text } = $.ui.resolve(e)
    const [title, ...rest] = String(e.props.text ?? '').split('\n')
    return (
      <Box flexDirection="column">
        <Text bold>{title}</Text>
        <Text>{rest.join('\n')}</Text>
      </Box>
    )
  })

  on('ui.render', { plugin: 'cca-review', component: 'finding' }, ($, e) => {
    const { Box } = $.ui.resolve(e)
    return <Box />
  })
}
