import test from 'node:test'
import assert from 'node:assert/strict'
import { EventEmitter } from 'node:events'
import { PassThrough } from 'node:stream'
import { launchPreferred, defaultLaunchOptions, classifyShellProcess, nativeShellRunning } from './launch.js'
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'

function child(outcome) {
  const c = new EventEmitter()
  c.stdout = new PassThrough()
  c.unref = () => { c.unreferenced = true }
  c.stdout.unref = () => { c.stdout.unreferenced = true }
  c.kill = () => { c.killed = true; queueMicrotask(() => c.emit('exit', null)); return true }
  queueMicrotask(() => outcome(c))
  return c
}
function options(overrides = {}) {
  return { platform: 'win32', arch: 'x64', packageRoot: 'pkg', runtimeRoot: 'runtime', version: '0.6.0', exists: () => true, copy: () => 'runtime/rust-v0.6.0/dsh-shell.exe', rustRunning: async () => false, spawn: () => child(c => c.stdout.write('DSH_SHELL_READY\n')), timeout: 20, ...overrides }
}

test('native launch passes package path and releases handles after READY', async () => {
  let args, c
  assert.equal(await launchPreferred(options({ spawn: (...a) => { args = a; return (c = child(c => c.stdout.write('DSH_SHELL_READY\n'))) } })), 'rust')
  assert.equal(args[2].env.DSH_SHELL_PLUGIN_DIR, 'pkg')
  assert.equal(c.unreferenced, true)
  assert.equal(c.stdout.unreferenced, true)
  assert.equal(c.stdout.listenerCount('data'), 0)
})
test('existing and concurrent native instances are reused', async () => {
  assert.equal(await launchPreferred(options({ rustRunning: async () => true })), 'existing')
  assert.equal(await launchPreferred(options({ rescanRust: async () => true, spawn: () => child(c => c.emit('exit', 0)) })), 'existing')
})
test('missing native binary reports an error without fallback', async () => {
  await assert.rejects(launchPreferred(options({ exists: () => false })), /missing/i)
})
test('unsupported platform and architecture report errors', async () => {
  for (const override of [{ platform: 'linux' }, { arch: 'arm64' }]) await assert.rejects(launchPreferred(options(override)), /Windows x64/)
})
test('scan failures and exits before READY remain visible', async () => {
  await assert.rejects(launchPreferred(options({ rustRunning: async () => { throw new Error('CIM unavailable') } })), /CIM unavailable/)
  await assert.rejects(launchPreferred(options({ spawn: () => child(c => c.emit('exit', 1)) })), /exited before READY/)
  await assert.rejects(launchPreferred(options({ spawn: () => child(c => c.emit('exit', 1)), rescanRust: async () => { throw new Error('rescan unavailable') } })), /rescan unavailable/)
})
test('timeout stops native process and reports error', async () => {
  let c
  await assert.rejects(launchPreferred(options({ spawn: () => (c = child(() => {})) })), /timeout/)
  assert.equal(c.killed, true)
})
test('failed timeout termination cannot be mistaken for an existing instance', async () => {
  let scans = 0
  const spawn = () => { const c = child(() => {}); c.kill = () => false; return c }
  await assert.rejects(launchPreferred(options({ spawn, rescanRust: async () => { scans++; return true } })), /could not be stopped/)
  assert.equal(scans, 0)
})
test('classifies only native cached shell and rejects unreadable identity', () => {
  const root = 'C:/runtime'
  assert.equal(classifyShellProcess({ Name: 'dsh-shell.exe', ExecutablePath: root + '/rust-v0.6.0-123/dsh-shell.exe' }, root), 'rust')
  assert.equal(classifyShellProcess({ Name: 'dsh-shell.exe', ExecutablePath: 'C:/other/dsh-shell.exe' }, root), null)
  assert.throws(() => classifyShellProcess({ Name: 'dsh-shell.exe' }, root), /identity/)
})
test('process scan preserves split UTF-8 paths', async () => {
  const root = 'C:/桌面/runtime'
  const scan = () => child(c => {
    const row = Buffer.from(JSON.stringify({ Name: 'dsh-shell.exe', ExecutablePath: root + '/rust-v1/dsh-shell.exe' }))
    const split = row.indexOf('桌') + 1
    c.stdout.write(row.subarray(0, split))
    c.stdout.end(row.subarray(split))
    c.emit('close', 0)
  })
  assert.equal(await nativeShellRunning(root, scan), true)
})
test('process detection times out', async () => {
  await assert.rejects(nativeShellRunning('runtime', () => child(() => {}), 10), /timeout/i)
})
test('corrupt cached executable is never returned', () => {
  mkdirSync('.dsh-tmp', { recursive: true })
  const dir = mkdtempSync(join('.dsh-tmp', 'shell-launch-test-'))
  try {
    const source = join(dir, 'source.exe'); writeFileSync(source, 'correct')
    const opts = defaultLaunchOptions({ packageRoot: dir, runtimeRoot: join(dir, 'runtime'), version: '0.6.0' })
    const exe = opts.copy(source, opts.runtimeRoot, '0.6.0')
    writeFileSync(exe, 'corrupt')
    assert.throws(() => opts.copy(source, opts.runtimeRoot, '0.6.0'), /mismatch/i)
  } finally { rmSync(dir, { recursive: true, force: true }) }
})
