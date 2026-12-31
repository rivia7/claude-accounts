// 并行评审（docs/dev/review.md）：每做完一轮，通知这台机器上 cca 的接收进程（经 Unix socket）旁路读取会话落盘 `.jsonl`
// （含子代理）和工作区真实 Diff；读不到落盘记录时回退交 `rows`。一轮做到一半时它自己接着读记录、到了时候也评，所以开着评审的会话里一直
// 等着它的 `/next`（`watch`）。评审回来了在对话里显示出来（`finding` 交不交给 Claude 由用户定：输入框上面两个按钮，按了交给的马上写进
// 对话，没按的在用户提交下一句话时问一句；`notice` 仅提醒用户留意）。
// 状态栏里多一段：用的模型、账号和上次的结果。`/reviewer` 打开一个窗口，接着评审的那个对话问它；`/reviewer --model …` 换它用的模型。
import type { Register } from 'claude-code'

// 旁路读不到 `.jsonl` 时回退 `rows` 的截断上限：正文、副作用工具参数、只读工具参数、工具结果
const SAID = 24000
const INPUT_WRITE = 16000
const INPUT_READ = 4000
const RESULT = 3000
// 回退 `rows` 一次最多交这么多
const ALL = 400000
// /reviewer 的窗口，和里面最多留几行对话
const PANE = 'cca-review'
const CHAT = 80
// 交不交给 Claude 的两个选项（输入框上面的按钮、提交下一句话时问的）
const SEND = '交给 Claude'
const SKIP = '不交'
// 一句话开头写了它：等着的意见不问就交（记号不带给 Claude；Codex、agy 的会话里只认它，review.rs 的 MARK）
const MARK = '+评审'
// 中文输入法打出来的全角「＋」也认（review.rs 的 `marked` 一样认）；两种写法一样长
const MARKS = [MARK, '＋评审']
// 一句话开头写了它：评审从头开始，和 /reviewer --new 一样（review.rs 的 ANEW_MARK、`anew_marked`）。记号不带给 Claude，只写了它的不发
const ANEW = '+重开评审'
const ANEWS = [ANEW, '＋重开评审']

const READ_TOOLS = new Set(['Read', 'Glob', 'Grep', 'LS', 'ToolSearch', 'TodoRead', 'TodoWrite', 'TaskList', 'TaskGet'])

// id：第几次评的（`give` 要交给 Claude 的一段、`pass` 告诉接收进程交没交）。claude：这一次的交给 Claude 的整段（说明加上包在
// <cca-review> 里的意见），`give` 没回话时用；旧的接收进程没有，照 note、text 拼
type FindingItem = { kind: 'finding'; id?: number; title: string; text: string; note: string; claude?: string; isShown?: boolean }
type NoticeItem = { kind: 'notice'; title: string; text: string; isShown?: boolean }
type Item = FindingItem | NoticeItem | { kind: 'say'; text: string }
// 窗口里的一行：你问的、它答的、它评审的意见、别的
type Line = { w: 'you' | 'it' | 'review' | 'note'; t: string; live?: boolean; doing?: string }
type Chat = { v: number; from: number; lines: Line[] }
type Next = {
  busy?: boolean
  talking?: boolean
  // 开着评审：一轮做到一半时也会评，接着等
  watch?: boolean
  say?: string
  bar?: string
  last?: string
  warn?: boolean
  needRows?: boolean
  items?: Item[]
  chat?: Chat
  // set（/reviewer --model …）回给用户的一句
  text?: string
  // give 回的：这几次的意见合成交给 Claude 的一段（不认得的是空的）
  claude?: string
}

let sock = ''
// 回退读到哪一行了（行的 uuid）
let cursor: string | undefined
// 一件一件来：先收的先交
let line: Promise<unknown> = Promise.resolve()
let isPolling = false
let isAgain = false
let isServerBusy = false
// 还没写进对话的意见或待核实提示
let held: Array<FindingItem | NoticeItem> = []
let delivering: Promise<unknown> | undefined
// 等用户定交不交给 Claude 的确凿问题（输入框上面的按钮，没按的提交下一句话时问）；问了没答（关掉了问题）的次数；按了交给、还在往对话里写的
let pending: FindingItem[] = []
let unanswered = 0
let handing: Promise<unknown> | undefined
// 第几个对话（/clear、换到别的对话加一）：按的时候的那个对话已经不在了的，不往新的里写
let era = 0
// 输入框上面的那一行（正在评审）
let band = ''
// 状态栏里的那一段，和上次的结果（isWarning：有问题、没评成）
let bar = ''
let last = ''
let isWarning = false
// 窗口里的对话；它在答你；输入框换到第几个了（问完一句换一个空的）
let chat: Chat = { v: 0, from: 0, lines: [] }
let isTalking = false
let asked = 0
// 带修饰的方向键还要多翻几行（往下是正）：ui.key 记下，紧接着的 ui.scroll 用掉
let extra = 0
// /clear、换到别的对话以后，还没告诉接收进程现在的记录在哪
let needHello = false

function queue(fn: () => Promise<unknown>): Promise<unknown> {
  line = line.then(fn).catch(() => undefined)
  return line
}

// 等 p，最多等 ms 毫秒（到时候还没好就不等了：它自己接着做完）
function within($: any, p: Promise<unknown>, ms: number): Promise<unknown> {
  return Promise.race([p.catch(() => undefined), new Promise((ok) => $.clock.after(ms, () => ok(undefined)))])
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

// 正在评审的写在输入框上面，淡的一行；没评成的经引擎钉在下面（它在前面加 ⚠ 和 mod 的名字）；模型、账号、结果写进状态栏
function tell($: any, d: Next) {
  isServerBusy = d.busy === true
  const was = [band, bar, last, isWarning, isTalking].join('\n')
  isTalking = d.talking === true
  band = isServerBusy ? d.say || '' : ''
  if (d.bar !== undefined) {
    bar = d.bar
    last = d.last ?? ''
    isWarning = d.warn === true
  }
  if ([band, bar, last, isWarning, isTalking].join('\n') !== was) $.ui.invalidate('ui.render')
  $.ui.status(isServerBusy ? undefined : d.say || undefined)
}

// 告诉接收进程现在的记录在哪：文件里已经有的是以前的
async function hello($: any) {
  const a = await post($, { op: 'hello', transcript: await transcriptOf($) })
  tell($, a)
  listen($, a)
}

// /clear、换到别的对话以后还没说过的：交别的以前先说
async function greet($: any) {
  if (!needHello) return
  needHello = false
  await hello($)
}

async function turn($: any) {
  await greet($)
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
  listen($, a)
}

// `/reviewer` 后面写的是改设置（像 cca reviewer 那样写的）还是要问评审的话：- 开头的；codex、agy、off（可以带 :账号）后面没别的、跟着 - 开头的
function isSetting(args: string): boolean {
  const [first = '', second] = args.split(/\s+/)
  return first.startsWith('-') || (/^(codex|agy|off)(:|$)/i.test(first) && (second === undefined || second.startsWith('-')))
}

// 有要等的（评着、答着，或者开着评审：一轮做到一半时评出来的也从这里来）就等着
function listen($: any, d: Next) {
  if (d.busy === true || d.talking === true || d.watch === true) void poll($)
}

// 等评审的结果、它答你的话，等到没有要等的了为止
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
        if (d.busy !== true && d.talking !== true && d.watch !== true) break
      }
    }
  } catch {
    // 接收进程不在了：状态栏里的也不留
    tell($, { bar: '' })
  } finally {
    isPolling = false
  }
}

async function show($: any, d: Next) {
  for (const x of d.items ?? []) {
    if (x.kind === 'finding') {
      held.push(x)
      pending.push(x)
      $.ui.invalidate('ui.render')
    } else if (x.kind === 'notice') {
      held.push(x)
    } else {
      $.ui.toast(x.text, { timeoutMs: 10000 })
    }
  }
  const hasAnswered = isTalking && d.talking !== true
  tell($, d)
  await hear($, d.chat)
  if (hasAnswered && !(await isOpen($))) $.ui.toast('评审答完了：/reviewer 打开看', { timeoutMs: 10000 })
  await deliver($)
}

// 评审回来的在对话里写一行给你看的（马上显示，Claude 读不到）；`finding` 交不交给 Claude 由你定（输入框上面的按钮 press，没按的
// 提交下一句话时问 decide），`notice`（【待核实】）只给你看。打断了一轮以后，引擎到下一句话之前不收新的：留着，到时候再写
async function deliver($: any) {
  if (delivering) return delivering
  delivering = (async () => {
    for (let x = held[0]; x; x = held[0]) {
      const a = await $.session.append({
        message: { type: 'system', name: 'cca-review.report', content: [{ type: 'text', text: x.title + '\n' + x.text }] },
      })
      if (a && 'deny' in a) return
      x.isShown = true
      held.shift()
    }
  })().finally(() => {
    delivering = undefined
  })
  return delivering
}

function idsOf(these: FindingItem[]): number[] {
  return these.flatMap((x) => (typeof x.id === 'number' ? [x.id] : []))
}

// 交给 Claude 的一段：接收进程照评的先后合成一段（说评的是哪几轮、用户那时说的、那以后又做完了几轮）；它不在了、答得太慢的照各自带的拼
async function letter($: any, these: FindingItem[]): Promise<string> {
  const ids = idsOf(these)
  if (ids.length === these.length) {
    const d = (await within($, queue(() => post($, { op: 'give', ids })), 3000)) as Next | undefined
    if (typeof d?.claude === 'string' && d.claude !== '') return d.claude
  }
  return these.map((x) => x.claude ?? x.note + '\n\n' + x.text).join('\n\n')
}

// 写进对话，不显示：Claude 正在做一轮的时候进这一轮的下一次请求，闲着的时候随下一句话带去。写不进（打断了一轮以后引擎不收）的是 false
async function toClaude($: any, text: string): Promise<boolean> {
  const a = await $.session
    .append({ message: { type: 'user', name: 'cca-review.finding', content: [{ type: 'text', text }] } })
    .catch(() => ({ deny: '' }))
  return !(a && 'deny' in a)
}

// 告诉接收进程用户定了：交了的下一轮评审请它复核，没交的告诉它一声
function decided($: any, these: FindingItem[], send: boolean) {
  const ids = idsOf(these)
  if (ids.length > 0) void queue(async () => tell($, await post($, { op: 'pass', ids, send })))
}

// Claude 这时在不在做一轮（等你答它的问题也算）
async function isBusy($: any): Promise<boolean> {
  try {
    const status = (await $.session.info())?.state?.status
    return status === 'busy' || status === 'waiting'
  } catch {
    return false
  }
}

// 输入框上面按的：1 交给 Claude、2 不交（给你看过的那几条）。交的马上写进对话；写不进的还等着，发下一句话时再问
async function press($: any, send: boolean) {
  if (handing) return
  const these = pending.filter((x) => x.isShown)
  if (these.length === 0) return
  pending = pending.filter((x) => !these.includes(x))
  $.ui.invalidate('ui.render')
  const at = era
  handing = (async () => {
    if (!send) {
      decided($, these, false)
      $.ui.log('评审的意见没交给 Claude')
      return
    }
    const text = await letter($, these)
    if (at !== era) return
    const busy = await isBusy($)
    if (!(await toClaude($, text))) {
      if (at === era) pending = [...these, ...pending]
      $.ui.invalidate('ui.render')
      $.ui.log('评审的意见现在交不进去：发下一句话时会再问你')
      return
    }
    decided($, these, true)
    $.ui.log(busy ? '评审的意见交给了 Claude：它在这一轮里接着就会看到' : '评审的意见交给了 Claude：随你的下一句话带去')
  })()
    .catch(() => undefined)
    .finally(() => {
      handing = undefined
      $.ui.invalidate('ui.render')
    })
  await handing
}

// 用户在终端里提交下一句话时，还有没定的确凿问题（没按输入框上面的按钮）：问一句交不交给 Claude（这句话开头写了 +评审 的不问，交）。
// 交的随这句话带去（在它前面写进对话，不显示；写不进的放进这句话的 context），不交的告诉接收进程（下一轮评审知道用户没交）。关掉了
// 问题：这一句先不发（还在输入框里），再提交再问；连着关掉两次的照发，意见接着等
async function decide($: any, isMarked: boolean): Promise<{ drop: string } | { context: string[] }> {
  // 问着的时候按钮不留：同一份不交两次
  const these = pending
  pending = []
  $.ui.invalidate('ui.render')
  for (const x of these) {
    // 还没写进对话的（打断了一轮以后引擎不收）：先给用户看一眼再问
    if (x.isShown) continue
    $.ui.log(x.title + '\n' + x.text)
    x.isShown = true
    held = held.filter((h) => h !== x)
  }
  let answer: string | undefined = isMarked ? SEND : undefined
  if (!isMarked) {
    try {
      answer = await $.ui.ask('并行评审说的问题（见上方）要随这句话交给 Claude 吗？', { options: [SEND, SKIP], header: '并行评审' })
    } catch {}
  }
  if (answer !== SEND && answer !== SKIP) {
    pending = [...these, ...pending]
    $.ui.invalidate('ui.render')
    unanswered += 1
    if (unanswered < 2) return { drop: '这一句还没发（还在输入框里）：先定评审的意见交不交给 Claude，再按一次回车会再问你' }
    unanswered = 0
    $.ui.log('评审的意见这一次没交给 Claude，下一句话前再问你')
    return { context: [] }
  }
  unanswered = 0
  const send = answer === SEND
  const context: string[] = []
  if (send) {
    const text = await letter($, these)
    if (!(await toClaude($, text))) context.push(text)
  }
  decided($, these, send)
  $.ui.log(send ? '评审的意见随这句话交给了 Claude' : '评审的意见没交给 Claude')
  return { context }
}

// 对话里变了的：从第 from 行起换成新的。旧的不要；中间缺了几行的要一份整个的
async function hear($: any, c: Chat | undefined) {
  if (c && c.from > chat.from + chat.lines.length) c = (await post($, { op: 'chat' })).chat
  if (!c || c.v < chat.v) return
  const skip = Math.max(0, c.from - chat.from)
  const lines = [...chat.lines.slice(0, skip), ...c.lines]
  const extra = Math.max(0, lines.length - CHAT)
  chat = { v: c.v, from: c.from - skip + extra, lines: lines.slice(extra) }
  $.ui.invalidate('ui.render')
}

async function isOpen($: any): Promise<boolean> {
  try {
    return (await $.ui.panes()).some((p: any) => p.id === PANE && p.isPlaced === true)
  } catch {
    return false
  }
}

function toEnd($: any) {
  void $.ui.scroll({ in: PANE, to: 'end' }).catch(() => undefined)
}

// 问它一句：接着评审的那个对话。会话里新说的先交过去，它还什么都没看过时要用
async function ask($: any, text: string) {
  if (!text.trim()) return
  asked += 1
  $.ui.invalidate('ui.render')
  try {
    await greet($)
    const transcript = await transcriptOf($)
    const a = await post($, { op: 'ask', text, ...(transcript ? { transcript } : { rows: await fresh($) }) })
    tell($, a)
    await hear($, a.chat)
    listen($, a)
  } catch {
    chat = { ...chat, lines: [...chat.lines, { w: 'note', t: '没问成：评审的接收进程不在了，重新打开这个会话就有了' }] }
    tell($, { bar: '' })
    $.ui.invalidate('ui.render')
  }
  toEnd($)
}

// /reviewer 的窗口。对话自己滚（isSplit：overflowY），上面那一行、下面问它的那一格留在原处；不分的是整个窗口一起滚。远程会话里手指按着
// 对话拖的就是它，照窗口的边框、开头的「↑↓ 翻看」（ScreenPanel.ours）、「↑ 45 more」那一行认的（docs/dev/ios.md「滚动」）
function pane($: any, e: any, isSplit: boolean) {
  const { Box, Text, Markdown, Input } = $.ui.resolve(e)
  const said = chat.lines.map((l, i) => (
    <Box key={'line-' + (chat.from + i)} flexDirection="column" marginTop={isSplit && i === 0 ? 0 : 1}>
      {l.w === 'you' && <Text color="suggestion">{'› ' + l.t}</Text>}
      {l.w === 'review' && <Text bold>评审的意见</Text>}
      {(l.w === 'review' || l.w === 'it') && l.t !== '' && <Markdown text={l.t} />}
      {l.w === 'note' && <Text dimColor>{l.t}</Text>}
      {l.live === true && <Text dimColor>{(l.doing || '正在想') + '…'}</Text>}
    </Box>
  ))
  return (
    <Box flexDirection="column">
      <Text dimColor wrap="truncate-end">
        {(isSplit ? '↑↓ 翻看 · ' : '') + 'Esc 关上；你问的、它答的不带给 Claude · ' + (bar || '评审')}
      </Text>
      {isSplit ? (
        <Box key="said" flexDirection="column" overflowY="scroll">
          {said}
        </Box>
      ) : (
        said
      )}
      <Box marginTop={1}>
        <Input
          key={'ask-' + asked}
          label="问评审"
          placeholder="它看得到项目，也能在副本里跑"
          submitLabel="问"
          autoFocus
          onSubmit={(text: string) => ask($, text)}
        />
      </Box>
    </Box>
  )
}

// /reviewer。注册不了（用户自己有一个同名的）时照样评审，只是没有这个命令
async function registerCommand($: any) {
  try {
    await $.command.register({
      name: 'reviewer',
      description: '接着问并行评审，或者换它用的模型（cca）',
      argumentHint: '[要问的 | --model 模型 --effort 强度 --fast on|off]',
      immediate: true,
    })
  } catch {}
}

// 占几格：颜色、链接的转义不算，中文算两格
function cells(s: string): number {
  let n = 0
  for (const c of s.replace(/\x1b\[[0-9;:]*m|\x1b\]8;[^\x07\x1b]*(?:\x07|\x1b\\)/g, '')) {
    const u = c.codePointAt(0) ?? 0
    n += (u >= 0x1100 && u <= 0x115f) || (u >= 0x2e80 && u <= 0xd7a3) || (u >= 0xf900 && u <= 0xff60) || u >= 0x1f300 ? 2 : 1
  }
  return n
}

// 状态栏：接在原来的后面，放不下的另起一行；一行都不多了就把结果写在最前面
function withBar(p: { text: string | null; maxRows: number; columns: number }): string {
  const result = isWarning ? '\x1b[33m' + last + '\x1b[39m' : last
  const mine = last ? bar + ' · ' + result : bar
  if (!p.text) return mine
  const end = p.text.slice(p.text.lastIndexOf('\n') + 1)
  if (cells(end) + cells(mine) + 3 <= p.columns - 4) return p.text + ' · ' + mine
  if (p.text.split('\n').length < p.maxRows) return p.text + '\n' + mine
  return last ? '评审：' + result + ' · ' + p.text : p.text
}

export const register: Register = (on) => {
  on('session.start', async ($, e, next) => {
    try {
      sock = e.isInteractive ? ((await $.env.get('CCA_REVIEW_SOCK')) ?? '') : ''
      if (sock) {
        await registerCommand($)
        await within($, queue(() => hello($)), 1000)
      }
    } catch {}
    return next(e)
  }).catch(($, e, next) => next(e))

  on('command.run', { command: 'reviewer' }, async ($, e) => {
    if (!sock) return { text: '这个会话没有并行评审' }
    // --model、--effort、--fast：改这台电脑的设置（和 cca reviewer --model 一样），回一句，不开窗口；写了账号、off 的说一句去哪改
    const args = e.args.trim()
    if (isSetting(args)) {
      try {
        const a = await post($, { op: 'set', text: args })
        tell($, a)
        return { text: a.text || '没有改成', isTextDisplayOnly: true }
      } catch {
        return { text: '没有改成：评审的接收进程不在了，重新打开这个会话就有了', isTextDisplayOnly: true }
      }
    }
    const opened = await $.ui.open({ id: PANE, title: '评审', focus: true, closeOnEscape: true, rows: 24, columns: 72 })
    if (e.args.trim()) void ask($, e.args)
    else void post($, { op: 'chat' }).then((d) => hear($, d.chat), () => undefined).then(() => toEnd($))
    return opened.isPlaced ? { isTextDisplayOnly: true } : { text: '评审的窗口打不开：' + opened.reason, isTextDisplayOnly: true }
  })

  on('prompt.submit', async ($, e, next) => {
    try {
      if (!sock) return next(e)
      // /clear、换到别的对话以后的头一句（命令也算）：Claude Code 把它写进记录以前先说
      if (needHello) {
        needHello = false
        void queue(() => hello($))
      }
      if (e.command !== undefined || e.isMeta === true) return next(e)
      let said = typeof e.text === 'string' ? e.text.trimStart() : ''
      // 开头写了 +重开评审：评审从头开始（接收进程照 /reviewer --new 做），说一声；后面的话照常发，后面没写别的这一句不发
      if (ANEWS.some((m) => said.startsWith(m))) {
        const a = (await within($, post($, { op: 'set', text: '--new' }), 2000)) as Next | undefined
        if (a) tell($, a)
        const text = a?.text || '没有改成：评审的接收进程不在了，重新打开这个会话就有了'
        said = said.slice(ANEW.length).trimStart()
        if (!said) return { drop: text }
        $.ui.log(text)
        e = { ...e, text: said }
      }
      // 开头写了 +评审：等着的意见不问就交；记号不带给 Claude（只写了它的照原样发）
      const isMarked = MARKS.some((m) => said.startsWith(m))
      const rest = isMarked ? said.slice(MARK.length).trimStart() : ''
      if (isMarked && rest) e = { ...e, text: rest }
      await within($, line, 2000)
      // 刚按了交给 Claude、还在往对话里写的：写完了它随这句话带去。还在评的不等：评完了在下一轮里照样交得进去
      if (handing) await within($, handing, 3000)
      if (held.length > 0) await within($, deliver($), 1500)
      // 有确凿问题还没定交不交给 Claude：用户在终端里敲的这一句先问（drop 了的还在输入框里）；别处来的不问，意见接着等。开头写了
      // +评审 的不问，交
      if (pending.length > 0 && (e.origin.kind === 'composer' || isMarked)) {
        const r = await decide($, isMarked)
        if ('drop' in r) return { drop: r.drop }
        if (r.context.length > 0) return next({ ...e, context: [...(e.context ?? []), ...r.context] })
      } else if (isMarked) {
        $.ui.log(isServerBusy ? '还在评审：评完了按输入框上面的 1 交给 Claude' : '没有等着交的评审意见')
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
            await greet($)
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
    // 没做完就停了的（打断、出错）不评：告诉它这一轮不接着看了
    if (sock && e.agentId === undefined) void queue(async () => (e.reason === 'answer' ? turn($) : tell($, await post($, { op: 'stopped' }))))
    return r
  }).catch(($, e, next) => next(e))

  on('session.end', async ($, e, next) => {
    try {
      // /clear、换到别的对话：进程接着在新的对话里（Claude Code 不为它再来一次 session.start：下一句话以前 hello）
      if (sock && (e.reason === 'clear' || e.reason === 'resume')) {
        era += 1
        cursor = undefined
        held = []
        pending = []
        unanswered = 0
        needHello = true
        chat = { v: 0, from: 0, lines: [] }
        tell($, {})
        await within($, queue(async () => tell($, await post($, { op: 'clear' }))), 1000)
      }
    } catch {}
    return next(e)
  }).catch(($, e, next) => next(e))

  // 输入框上面：正在评审的（淡的）；给你看过、还没定交不交给 Claude 的意见（醒目的）和两个按钮（输入框空着时按 1、2 也行）；
  // 还没写进对话的（打断了一轮以后）提交下一句话时问
  on('ui.render', { component: 'AbovePrompt' }, ($, e, next) => {
    const ready = !handing && pending.some((x) => x.isShown)
    const wait = pending.length > 0 && !ready && !handing ? '评审的意见还没交给 Claude，发下一句话时会问你交不交' : ''
    if ((!band && !ready && !wait) || e.props.hasSurvey) return next(e)
    const { Box, Text, Button } = $.ui.resolve(e)
    return (
      <Box flexDirection="column">
        {band !== '' && <Text dimColor>{band}</Text>}
        {ready && (
          <Box flexDirection="row" gap={2}>
            <Text color="warning">评审的意见还没交给 Claude</Text>
            <Button plain hotkey="1" onPress={() => void press($, true)}>
              {SEND}
            </Button>
            <Button plain hotkey="2" onPress={() => void press($, false)}>
              {SKIP}
            </Button>
          </Box>
        )}
        {wait !== '' && <Text color="warning">{wait}</Text>}
      </Box>
    )
  }).catch(($, e, next) => next(e))

  on('ui.render', { component: 'StatusLine' }, ($, e, next) => {
    if (!bar || e.props.maxRows < 1) return next(e)
    return next({ ...e, props: { ...e.props, text: withBar(e.props) } })
  }).catch(($, e, next) => next(e))

  // 窗口里的 ↑、↓：翻一行（问它的那一格有焦点，引擎自己不翻）。远程会话里手指拖它的发的是带修饰的，一下翻几行写在修饰里：⇧ 1、⌥ 2、
  // ⌃ 4，换成 F7（往上）、F8 的再加 7（ScreenPanel.bytes）。Claude Code 几下一起读到的不交给这里，所以那边一次只发一下
  on('ui.key', { component: 'Pane', requestId: PANE, key: ['up', 'down', 'f7', 'f8'] }, ($, e, next) => {
    const isUp = e.key === 'up' || e.key === 'f7'
    const rows = (e.key.startsWith('f') ? 7 : 0) + (e.shift ? 1 : 0) + (e.meta ? 2 : 0) + (e.ctrl ? 4 : 0)
    extra = Math.max(0, rows - 1) * (isUp ? -1 : 1)
    return next({ ...e, action: isUp ? 'pane:scrollUp' : 'pane:scrollDown' })
  }).catch(($, e, next) => next(e))

  on('ui.scroll', { component: 'Pane', requestId: PANE }, ($, e, next) => {
    const more = extra
    extra = 0
    // 只管上面那几个键（一行、不是滚轮）：翻页键、滚轮、窗口自己滚的照引擎的
    if (more === 0 || e.origin.kind !== 'person' || e.pointer || Math.abs(e.by) !== 1) return next(e)
    return next({ ...e, offset: Math.max(0, Math.min(e.contentRows - e.bodyRows, e.offset + more)) })
  }).catch(($, e, next) => next(e))

  // 旧版 Claude Code 不认 overflowY（那棵树整个不收）：照以前的画
  on('ui.render', { component: 'Pane', requestId: PANE }, ($, e) => pane($, e, true)).catch(($, e) => pane($, e, false))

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
