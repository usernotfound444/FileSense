// Exercise the running desktop UI with an isolated, synthetic workspace.
import { spawn } from 'node:child_process'
import { createServer } from 'node:net'
import { mkdir } from 'node:fs/promises'
import { resolve, relative, isAbsolute, join } from 'node:path'
import { randomUUID } from 'node:crypto'
import { setTimeout } from 'node:timers'
import process from 'node:process'

const root = resolve(import.meta.dirname, '..')
const exe = resolve(root, process.argv[2] || '')
if (!process.argv[2] || relative(root, exe).startsWith('..') || isAbsolute(relative(root, exe))) {
  throw Error('Provide a project-local executable')
}
const data = join(root, '.tools', 'workspace-smoke-' + randomUUID())
await mkdir(data, { recursive: true })
const server = createServer()
await new Promise((ok, fail) => server.once('error', fail).listen(0, '127.0.0.1', ok))
const port = server.address().port
await new Promise(ok => server.close(ok))
const child = spawn(exe, ['--filesense-demo'], {
  env: { ...process.env, FILESENSE_DEMO_DIR: data,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-address=127.0.0.1 --remote-debugging-port=' + port,
    TEMP: join(root, '.tools', 'tmp'), TMP: join(root, '.tools', 'tmp') }, stdio: 'ignore',
})
let ws
const sleep = ms => new Promise(ok => setTimeout(ok, ms))
try {
  let target
  for (let i = 0; i < 120 && !target; i++) {
    if (child.exitCode !== null) throw Error('Desktop application exited')
    try { target = (await (await globalThis.fetch('http://127.0.0.1:' + port + '/json/list')).json()).find(t => t.type === 'page' && t.webSocketDebuggerUrl) }
    catch { /* Wait for WebView2. */ }
    if (!target) await sleep(500)
  }
  if (!target) throw Error('WebView2 debugging endpoint unavailable')
  ws = new globalThis.WebSocket(target.webSocketDebuggerUrl)
  await new Promise((ok, fail) => { ws.onopen = ok; ws.onerror = fail })
  let id = 0
  const pending = new Map()
  ws.onmessage = e => {
    const message = JSON.parse(e.data)
    if (!message.id || !pending.has(message.id)) return
    const [ok, fail] = pending.get(message.id)
    pending.delete(message.id)
    if (message.error) fail(Error(message.error.message)); else ok(message.result)
  }
  const call = (method, params) => new Promise((ok, fail) => {
    const n = ++id
    pending.set(n, [ok, fail])
    ws.send(JSON.stringify({ id: n, method, params }))
  })
  const evaluate = async expression => {
    const result = await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
    if (result.exceptionDetails) throw Error(result.exceptionDetails.text)
    return result.result?.value
  }
  const until = async (expression, label) => {
    for (let i = 0; i < 120; i++) {
      try { if (await evaluate(expression)) return } catch { /* Wait for the page. */ }
      await sleep(250)
    }
    throw Error('Timed out: ' + label)
  }
  const click = async selector => {
    if (!await evaluate('(() => { const el = document.querySelector(' + JSON.stringify(selector) + '); if (!el || el.disabled) return false; el.click(); return true })()')) {
      throw Error('Unavailable control: ' + selector)
    }
  }
  const button = async label => {
    if (!await evaluate('(() => { const el = [...document.querySelectorAll("button")].find(b => b.textContent.trim() === ' + JSON.stringify(label) + '); if (!el || el.disabled) return false; el.click(); return true })()')) {
      throw Error('Unavailable button: ' + label)
    }
  }
  await until("document.documentElement.dataset.demo === 'true'", 'demo initialization')
  const pages = ['Overview', 'Storage Analyzer', 'Duplicate Finder', 'File Search', 'Smart Organizer',
    'Cleanup Center', 'Automation', 'Recovery Center', 'Activity History', 'Settings']
  for (const page of pages) {
    await click('button.nav-item[title="' + page + '"]')
    await until('document.querySelector("main h1")?.textContent === ' + JSON.stringify(page), page)
    if (await evaluate('Boolean(document.querySelector("main .error"))')) throw Error('Page error: ' + page)
  }
  await button('Check and checkpoint')
  await until('![...document.querySelectorAll("main button")].find(b => b.textContent.trim() === "Check and checkpoint")?.disabled', 'index checkpoint')
  await click('button.nav-item[title="Automation"]')
  await until('document.querySelector("main h1")?.textContent === "Automation"', 'automation')
  await button('New rule')
  await until('document.body.textContent.includes("Save preview rule")', 'preview rule form')
  await click('button.nav-item[title="Duplicate Finder"]')
  await until('document.querySelector("main h1")?.textContent === "Duplicate Finder"', 'duplicates')
  await button('Find duplicates')
  await until('!document.querySelector("main .progress-panel")', 'duplicate task')
  globalThis.console.log('Desktop UI smoke passed: 10 pages, settings checkpoint, automation form and duplicate task started.')
} finally {
  ws?.close()
  child.kill()
}
