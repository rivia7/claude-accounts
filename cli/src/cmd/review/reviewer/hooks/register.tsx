// 并行评审里当评审的 Claude Code（docs/dev/review.md「Claude Code 当评审」）：接收进程里评审的那条线程（review/claude.rs）经
// CCA_REVIEW_JOB 这个 Unix socket 一句一句交给它（`/job`，长轮询），它当成用户说的话开一轮（`$.prompt.submit`），这一轮说完了把
// 回话交回去（`/done`）；用工具时说一声在干什么（`/doing`）。打开网页（WebFetch）只许接收进程给的几个文档网站上不带参数的
// https 地址、一次最多几页，核对出了错也不许
import type { Register } from 'claude-code'

// 一句话：编号、要说的；hosts、pages 是这一句里许打开的网站、最多几页；stop：不用再领了
type Job = { n?: number; text?: string; hosts?: string[]; pages?: number; stop?: boolean }

// 长轮询最多等这么久（毫秒，比接收进程那头的 `HOLD` 长）
const POLL_MS = 330000
const URL_MAX = 300

let sock = ''
// 正在做的那一句（0：没有）、它许打开的网站和页数、已经开了几页
let running = 0
let hosts: string[] = []
let most = 0
let pages = 0
// 这个会话的窗口（token，0：还没问出来）：一个进程只用一个模型（换模型时接收进程带着 --resume 重新起），问出来一次就记着
let ctxWindow = 0

// 它压缩时照的那个窗口：模型的，设了更小的压缩窗口时是那个（`rawMaxTokens`）；旧版没有 $.session.usage 的问不出来，是 0。
// 最多问 3 秒（问不出来下一轮再问）：卡在这里的话回话交不回去，接收进程要白等到超时
async function windowOf($: any): Promise<number> {
  if (ctxWindow > 0) return ctxWindow
  try {
    const u = await Promise.race([$.session.usage({ breakdown: 'summary' }), nap($, 3000).then(() => null)])
    const c = u?.context ?? {}
    const model = typeof c.window === 'number' && c.window > 0 ? c.window : 0
    const raw = typeof c.breakdown?.rawMaxTokens === 'number' && c.breakdown.rawMaxTokens > 0 ? c.breakdown.rawMaxTokens : 0
    ctxWindow = Math.floor(model && raw ? Math.min(model, raw) : model || raw)
  } catch {
    ctxWindow = 0
  }
  return ctxWindow
}

async function post($: any, path: string, body: Record<string, unknown>, timeoutMs = 10000): Promise<any> {
  const r = await $.http.fetch('http://localhost' + path, {
    method: 'POST',
    socketPath: sock,
    timeoutMs,
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
  })
  if (!r.ok) throw new Error(`HTTP ${r.status}`)
  return r.text ? JSON.parse(r.text) : {}
}

function tell($: any, path: string, body: Record<string, unknown>) {
  void post($, path, body).catch(() => undefined)
}

function nap($: any, ms: number): Promise<void> {
  return new Promise((ok) => $.clock.after(ms, () => ok()))
}

async function loop($: any) {
  for (;;) {
    let j: Job
    try {
      const session = await $.session.id()
      const info = await $.session.info().catch(() => ({}))
      j = await post($, '/job', { session, transcript: info?.transcriptPath ?? '', busy: running > 0 }, POLL_MS)
    } catch {
      await nap($, 1000)
      continue
    }
    if (j.stop) return
    if (!j.n || typeof j.text !== 'string' || !j.text) continue
    running = j.n
    hosts = Array.isArray(j.hosts) ? j.hosts.map((h) => String(h).toLowerCase()) : []
    most = typeof j.pages === 'number' ? j.pages : 0
    pages = 0
    try {
      await $.prompt.submit({ text: j.text, asUser: true })
    } catch (err) {
      const n = running
      running = 0
      tell($, '/done', { n, reason: 'error', error: String(err), text: '' })
    }
  }
}

// 用工具时给人看的一句：跑的命令、读的文件、查的网页
function what(e: any): string {
  for (const k of ['command', 'file_path', 'url', 'query', 'pattern', 'path']) {
    if (typeof e[k] === 'string' && e[k]) return e[k]
  }
  return ''
}

// 许不许打开：https、给的网站之一（整个名字，子域名不算）、不带参数和别的记号、不长
function webOk(url: string): boolean {
  if (!url.startsWith('https://') || url.length > URL_MAX) return false
  if (/[?#@\\%\s]/.test(url) || /[\u0000-\u001f\u007f]/.test(url)) return false
  const host = (url.slice('https://'.length).split('/')[0] ?? '').toLowerCase()
  return hosts.includes(host)
}

export const register: Register = (on) => {
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    sock = (await $.env.get('CCA_REVIEW_JOB')) ?? ''
    if (sock) void loop($)
    return r
  })

  on('tool.call', { tool: 'WebFetch' }, async ($, e, next) => {
    if (!sock || !running) return { deny: '现在不许打开网页' }
    if (!webOk(String((e as any).url ?? ''))) return { deny: '这个网址不许打开：只许几个文档网站上不带参数的 https 地址' }
    pages += 1
    if (pages > most) return { deny: `这一次最多打开 ${most} 个网页` }
    return next(e)
  }).catch(() => ({ deny: '没能核对这个网址' }))

  on('tool.call', async ($, e, next) => {
    if (sock && running && e.agentId === undefined) tell($, '/doing', { n: running, tool: e.tool, what: what(e) })
    return next(e)
  })

  on('turn.complete', async ($, e, next) => {
    const r = await next(e)
    if (sock && running && e.agentId === undefined) {
      const n = running
      running = 0
      const text = typeof e.answer === 'string' && e.answer ? e.answer : (r?.text ?? '')
      tell($, '/done', { n, reason: e.reason, text, usage: e.usage ?? null, window: await windowOf($) })
    }
    return r
  })
}
