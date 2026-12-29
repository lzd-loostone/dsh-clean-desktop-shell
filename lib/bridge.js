/**
 * Browser loop-back channel for the task overlay.
 *
 * The native overlay sends decisions through the browser bridge, so
 * the decision has to reach whichever page has the session open. Three routes
 * ride on the web server dsh already listens on, which makes them same-origin
 * for that page and needs no extra port:
 *
 *   GET  /dsh-clean-desktop-shell/events   SSE stream (page → host)
 *   POST /dsh-clean-desktop-shell/decide   token-gated delivery (overlay → host)
 *   POST /dsh-clean-desktop-shell/ack      one-time focused navigation receipt (page → host)
 *
 * The page half (src/client/client.js) answers with the official pending-*
 * APIs; this module only moves frames. Local only by design: the token lives
 * in $DSH_HOME next to the state file, and /decide carries it in a header.
 */
import { randomBytes } from 'node:crypto'
import { mkdirSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { dshHome } from './common.js'

export const EVENTS_PATH = '/dsh-clean-desktop-shell/events'
export const DECIDE_PATH = '/dsh-clean-desktop-shell/decide'
const ACK_PATH = '/dsh-clean-desktop-shell/ack'

const TOKEN_HEADER = 'x-shell-token'
const MAX_BODY = 8 * 1024
// Proxies and half-open sockets drop a silent stream; a comment line every
// 15s keeps it alive without waking the page.
const HEARTBEAT_MS = 15000
// reload is the one frame with no session: it means "this page is stale,
// re-mount against the backend that just came back".
const TYPES = new Set(['goto', 'approve', 'answer', 'reload'])

/** Where the token handshake file lives (read by the native shell). */
export function bridgeFilePath(home = dshHome()) {
  return join(home, 'desktop-shell-bridge.json')
}

function writeTokenFile(file, data) {
  mkdirSync(dirname(file), { recursive: true })
  const tmp = file + '.tmp'
  writeFileSync(tmp, JSON.stringify(data, null, 2), 'utf8')
  try {
    renameSync(tmp, file)
  } catch {
    // Windows rename can lose the race with AV scanners — drop and retry,
    // then fall back to a plain write.
    try {
      rmSync(file, { force: true })
      renameSync(tmp, file)
    } catch {
      writeFileSync(file, JSON.stringify(data, null, 2), 'utf8')
    }
  }
}

function readBody(req) {
  return new Promise((resolve) => {
    const chunks = []
    let size = 0
    req.on('data', (c) => {
      const buf = Buffer.isBuffer(c) ? c : Buffer.from(String(c))
      size += buf.length
      if (size > MAX_BODY) {
        req.destroy?.()
        resolve(null)
        return
      }
      chunks.push(buf)
    })
    req.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')))
    req.on('error', () => resolve(null))
  })
}

function json(res, status, payload) {
  const body = JSON.stringify(payload)
  res.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', 'Content-Length': Buffer.byteLength(body) })
  res.end(body)
}

/**
 * Register the two routes on the running web server.
 *
 * @param {{ register: Function, getOrigin?: () => string }} webServer
 * @param {{ home?: string }} [options] — home override for tests
 * @returns {() => void} unregister + drop clients + delete the token file
 */
export function startBridge(webServer, { home } = {}) {
  const token = randomBytes(16).toString('hex')
  const file = bridgeFilePath(home)
  const clients = new Set()
  const pending = new Map()

  const events = (req, res) => {
    res.writeHead(200, {
      'Content-Type': 'text/event-stream; charset=utf-8',
      'Cache-Control': 'no-cache, no-transform',
      Connection: 'keep-alive',
      'X-Accel-Buffering': 'no',
    })
    res.write(': connected\n\n')
    res.focusAck = new URL(req.url || EVENTS_PATH, 'http://localhost').searchParams.get('focusAck') === '1'
    clients.add(res)
    // ServerResponse 'close' is the reliable disconnect signal for a
    // completed request; req 'close' would fight the SSE semantics.
    const drop = () => clients.delete(res)
    res.on('close', drop)
    res.on('error', drop)
  }

  const decide = async (req, res) => {
    if (req.method !== 'POST') return json(res, 405, { error: 'POST only' })
    if (req.headers[TOKEN_HEADER] !== token) return json(res, 403, { error: 'bad token' })
    const raw = await readBody(req)
    let msg = null
    try {
      msg = raw && JSON.parse(raw)
    } catch {
      msg = null
    }
    const needsSession = msg && msg.type !== 'reload'
    const hasSession = msg && typeof msg.sessionId === 'string' && !!msg.sessionId
    if (!msg || !TYPES.has(msg.type) || (needsSession && !hasSession)) {
      return json(res, 400, { error: 'bad payload' })
    }
    const focused = msg.type === 'goto' && msg.focusedOnly === true
    let acknowledgement
    if (focused) {
      msg.ackId = randomBytes(16).toString('hex')
      acknowledgement = new Promise((resolve) => {
        const timer = setTimeout(() => { pending.delete(msg.ackId); resolve(0) }, 400)
        pending.set(msg.ackId, (delivered = 1) => { clearTimeout(timer); pending.delete(msg.ackId); resolve(delivered) })
      })
    }
    const frame = `data: ${JSON.stringify(msg)}\n\n`
    let delivered = 0
    for (const client of clients) {
      if (focused && !client.focusAck) continue
      try {
        client.write(frame)
        delivered++
      } catch {
        clients.delete(client)
      }
    }
    if (focused && !delivered) pending.get(msg.ackId)?.(0)
    json(res, 200, { delivered: focused ? await acknowledgement : delivered })
  }

  const ack = async (req, res) => {
    if (req.method !== 'POST') return json(res, 405, { error: 'POST only' })
    const raw = await readBody(req)
    let id
    try { id = JSON.parse(raw).ackId } catch {}
    const resolve = pending.get(id)
    if (resolve) resolve()
    json(res, 200, { accepted: !!resolve })
  }

  const heartbeat = setInterval(() => {
    for (const client of clients) {
      try {
        client.write(': ping\n\n')
      } catch {
        clients.delete(client)
      }
    }
  }, HEARTBEAT_MS)
  heartbeat.unref?.()

  writeTokenFile(file, { url: webServer.getOrigin?.() ?? null, token })

  // DSH 0.3 gates every named route with the WebServer's auth policy, and the
  // default is 'required' — a live Browser Peer. Neither half of this channel
  // has one: the native shell is a separate process with no DSH credential,
  // and the page's EventSource only carries its own cookie. 'anonymous' still
  // passes the Connection Host/Origin fence (loopback only); decide stays
  // gated by the handshake token written above, and events carries no more
  // than the frames the overlay already shows on screen.
  const route = (path, handler) => ({ kind: 'exact', path, handler, auth: 'anonymous' })
  const offEvents = webServer.register(route(EVENTS_PATH, events))
  const offDecide = webServer.register(route(DECIDE_PATH, decide))
  const offAck = webServer.register(route(ACK_PATH, ack))

  return () => {
    clearInterval(heartbeat)
    try {
      offEvents()
      offDecide()
      offAck()
    } catch {
      // already gone
    }
    for (const client of clients) {
      try {
        client.end()
      } catch {
        // already gone
      }
    }
    clients.clear()
    for (const resolve of pending.values()) resolve(0)
    try {
      rmSync(file, { force: true })
    } catch {
      // best effort: a stale token file is replaced on the next start
    }
  }
}
