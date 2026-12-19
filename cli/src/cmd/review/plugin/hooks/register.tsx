// 并行评审（docs/dev/review.md）：每做完一轮，通知这台机器上 cca 的接收进程（经 Unix socket）旁路读取会话落盘 `.jsonl`
// （含子代理）和工作区真实 Diff；读不到落盘记录时回退交 `rows`。评审回来了在对话里显示出来（`finding` 带给 Claude，`notice`
// 仅提醒用户留意）；用户提交下一句时，若上一轮还在评审则短暂等待，若刚出了未读的确凿问题则弹一次确认护栏，防抢跑。
import type { Register } from 'claude-code'

// 旁路读不到 `.jsonl` 时回退 `rows` 的截断上限：正文、副作用工具参数、只读工具参数、工具结果
const SAID = 24000
const INPUT_WRITE = 16000
const INPUT_READ = 4000
const RESULT = 3000
// 回退 `rows` 一次最多交这么多
const ALL = 400000
// 提交下一句时，上一轮还在评审的话最多等这么久（毫秒）
const GATE_WAIT_MS = 15000

const READ_TOOLS = new Set(['Read', 'Glob', 'Grep', 'LS', 'ToolSearch', 'TodoRead', 'TodoWrite', 'TaskList', 'TaskGet'])

type FindingItem = { kind: 'finding'; title: string; text: string; note: string; isShown?: boolean }
type NoticeItem = { kind: 'notice'; title: string; text: string; isShown?: boolean }
type Item = FindingItem | NoticeItem | { kind: 'say'; text: string }
type Next = { busy?: boolean; say?: string; needRows?: boolean; items?: Item[] }

let sock = ''
// 回退读到哪一行了（行的 uuid）
let cursor: string | undefined
// 一件一件来：先收的先交
let line: Promise<unknown> = Promise.resolve()
let isPolling = false
let isAgain = false
let isServerBusy = false
// 等上一轮评审结束或出结果的回调
let waiters: Array<() => void> = []
// 还没写进对话的意见或待核实提示
let held: Array<FindingItem | NoticeItem> = []
let delivering: Promise<unknown> | undefined
// 有新的确凿问题还没经用户在下一次提交时确认过（首次提交以 drop 拦下并保留输入框原文，再提交或改后提交即放行）
let isGateArmed = false
// 输入框上面的那一行（正在评审）
let band = ''

function queue(fn: () => Promise<unknown>): Promise<unknown> {
  line = line.then(fn).catch(() => undefined)
  return line
}

function wakeWaiters() {
  if (waiters.length === 0) return
  const list = waiters
  waiters = []
  for (const fn of list) fn()
}

// 等 p，最多等 ms 毫秒（到时候还没好就不等了：它自己接着做完）
function within($: any, p: Promise<unknown>, ms: number): Promise<unknown> {
  return Promise.race([p.catch(() => undefined), new Promise((ok) => $.clock.after(ms, () => ok(undefined)))])
}

// 等上一轮正在跑的评审出结果（闲下来，或者已经抓出了确凿问题）
function waitReviewSettled($: any, ms: number): Promise<unknown> {
  if (!isServerBusy || isGateArmed) return Promise.resolve()
  const settled = new Promise<void>((ok) => {
    waiters.push(ok)
  })
  return within($, settled, ms)
}

// 太长的去掉中间，留三分之二的开头、三分之一的结尾，并显式提醒评审直接读磁盘原文件核实全文
function cut(s: unknown, max: number): string {
  const t = typeof s === 'string' ? s : ''
  if (t.length <= max) return t
  let a = Math.floor((max * 2) / 3)
  let b = t.length - (max - a)
  if (t.charCodeAt(a - 1) >= 0xd800 && t.charCodeAt(a - 1) <= 0xdbff) a -= 1
  if (t.charCodeAt(b) >= 0xdc00 && t.charCodeAt(b) <= 0xdfff) b += 1
  return (
    t.slice(0, a) +
    '\n…（已省略中间 ' +
    (b - a) +
    ' 个字符；评审时若涉及此处，请直接读取磁盘原文件核实全文）…\n' +
    t.slice(b)
  )
}

function pack(r: any) {
  return {
    u: r.uuid,
    r: r.role,
    t: cut(r.text, SAID),
    use: (r.toolUses ?? []).map((x: any) => {
      const lim = READ_TOOLS.has(String(x.tool ?? '')) ? INPUT_READ : INPUT_WRITE
      return {
        id: x.tool_use_id,
        n: x.tool,
        i: Object.entries(x.input ?? {}).map(([k, v]) => [k, cut(typeof v === 'string' ? v : JSON.stringify(v), lim)]),
      }
    }),
    res: (r.toolResults ?? []).map((x: any) => ({ id: x.tool_use_id, t: cut(x.text, RESULT), e: x.isError === true })),
  }
}

async function transcriptOf($: any): Promise<string> {
  try {
    const info = await $.session.info()
    return typeof info?.transcriptPath === 'string' ? info.transcriptPath : ''
  } catch {
    return ''
  }
}

async function lastAssistantUuid($: any): Promise<string> {
  try {
    const rows = await $.session.messages({ last: 8 })
    if (!Array.isArray(rows)) return ''
    for (let i = rows.length - 1; i >= 0; i -= 1) {
      if (rows[i]?.role === 'assistant' && typeof rows[i]?.uuid === 'string') return rows[i].uuid
    }
  } catch {}
  return ''
}

// 上次读到的那一行以后新加的（旁路读不到落盘 `.jsonl` 时的回退）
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

async function post($: any, body: Record<string, unknown>): Promise<Next> {
  const r = await $.http.fetch('http://localhost/ev', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ v: 1, ...body }),
    socketPath: sock,
  })
  return JSON.parse(r.text || '{}')
}

// 正在评审的写在输入框上面，淡的一行；没评成的经引擎钉在下面（它在前面加 ⚠ 和 mod 的名字）
function tell($: any, d: { busy?: boolean; say?: string }, shouldWake = true) {
  isServerBusy = d.busy === true
  const now = isServerBusy ? d.say || '' : ''
  if (now !== band) {
    band = now
    $.ui.invalidate('ui.render')
  }
  $.ui.status(isServerBusy ? undefined : d.say || undefined)
  if (!isServerBusy && shouldWake) wakeWaiters()
}

async function turn($: any) {
  const transcript = await transcriptOf($)
  let a: Next
  if (transcript) {
    const lastUuid = await lastAssistantUuid($)
    a = await post($, { op: 'turn', transcript, lastUuid })
    if (a.needRows === true) {
      const rows = await fresh($)
      if (rows.length === 0) return
      a = await post($, { op: 'turn', rows })
    }
  } else {
    const rows = await fresh($)
    if (rows.length === 0) return
    a = await post($, { op: 'turn', rows })
  }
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
    wakeWaiters()
  }
}

async function show($: any, d: Next) {
  for (const x of d.items ?? []) {
    if (x.kind === 'finding') {
      held.push(x)
      isGateArmed = true
    } else if (x.kind === 'notice') {
      held.push(x)
    } else {
      $.ui.toast(x.text, { timeoutMs: 10000 })
    }
  }
  tell($, d, false)
  try {
    await deliver($)
  } finally {
    if (!isServerBusy || isGateArmed) wakeWaiters()
  }
}

// `finding` 写两行：给你看的（马上显示，Claude 不读），给 Claude 的（随下一次请求带去，屏幕上不再写一遍）；
// `notice`（【待核实】）只写给你看的那一行，不塞给 Claude。
// 打断了一轮以后，引擎到下一句话之前不收新的：留着，到时候再交
async function deliver($: any) {
  if (delivering) return delivering
  delivering = (async () => {
    for (let x = held[0]; x; x = held[0]) {
      if (!x.isShown) {
        const a = await $.session.append({
          message: { type: 'system', name: 'cca-review.report', content: [{ type: 'text', text: x.title + '\n' + x.text }] },
        })
        if (a && 'deny' in a) return
        x.isShown = true
      }
      if (x.kind === 'finding') {
        const b = await $.session.append({
          message: { type: 'user', name: 'cca-review.finding', content: [{ type: 'text', text: x.note + '\n\n' + x.text }] },
        })
        if (b && 'deny' in b) return
      }
      held.shift()
    }
  })().finally(() => {
    delivering = undefined
  })
  return delivering
}

export const register: Register = (on) => {
  on('session.start', async ($, e, next) => {
    try {
      sock = e.isInteractive ? ((await $.env.get('CCA_REVIEW_SOCK')) ?? '') : ''
      if (sock) {
        const transcript = await transcriptOf($)
        await within($, queue(() => post($, { op: 'hello', transcript })), 1000)
      }
    } catch {}
    return next(e)
  }).catch(($, e, next) => next(e))

  on('prompt.submit', async ($, e, next) => {
    try {
      if (!sock || e.command !== undefined || e.isMeta === true) return next(e)
      await within($, line, 2000)
      // 1. 上一轮还在评审中：先短暂等它出结果，防抢跑
      if (isServerBusy && !isGateArmed) {
        const prevBand = band
        band = '正在等上一轮并行评审做完…'
        $.ui.invalidate('ui.render')
        await waitReviewSettled($, GATE_WAIT_MS)
        if (isServerBusy && band === '正在等上一轮并行评审做完…') {
          band = prevBand
          $.ui.invalidate('ui.render')
        }
      }
      if (held.length > 0) await within($, deliver($), 1500)
      // 2. 有刚出炉的确凿问题尚未确认：拦截一次提醒（Claude Code 原生保留输入框里已敲好的字），再按回车或改好再发即放行
      if (isGateArmed) {
        isGateArmed = false
        return { drop: '上一轮并行评审刚发现问题（见上方）；确认照发请再按一次回车，或直接修改输入' }
      }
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
            const transcript = await transcriptOf($)
            if (transcript) {
              const lastUuid = await lastAssistantUuid($)
              const a = await post($, { op: 'rows', transcript, lastUuid })
              if (a.needRows !== true) return
            }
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
        isGateArmed = false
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
