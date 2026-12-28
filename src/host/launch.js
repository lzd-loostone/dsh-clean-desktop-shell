import { spawn as spawnProcess } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, readFileSync } from 'node:fs'
import { join, win32 } from 'node:path'

export function classifyShellProcess(process, root) {
  const name = (process.Name || '').toLowerCase()
  if (name !== 'dsh-shell.exe') return null
  if (!process.ExecutablePath) throw new Error('shell process identity unavailable: dsh-shell.exe')
  const exe = win32.normalize(process.ExecutablePath).toLowerCase()
  const base = win32.normalize(root).toLowerCase().replace(/\\+$/, '') + '\\'
  return exe.startsWith(base) && /\\rust-v[^\\]+\\dsh-shell\.exe$/.test(exe) ? 'rust' : null
}

export function nativeShellRunning(root, spawn = spawnProcess, timeout = 5000) {
  return new Promise((resolve, reject) => {
    const script = "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'dsh-shell.exe' } | Select-Object Name,ExecutablePath) | ConvertTo-Json -Compress"
    const child = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], { windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] })
    let output = ''
    const timer = setTimeout(() => { child.kill(); reject(new Error('shell process detection timeout')) }, timeout)
    child.stdout.setEncoding('utf8').on('data', chunk => { output += chunk })
    child.on('error', err => { clearTimeout(timer); reject(err) })
    child.on('close', code => {
      clearTimeout(timer)
      try {
        if (code !== 0) throw new Error('shell process detection failed')
        const rows = output.trim() ? JSON.parse(output) : []
        resolve((Array.isArray(rows) ? rows : [rows]).some(row => classifyShellProcess(row, root) === 'rust'))
      } catch (err) { reject(err) }
    })
  })
}

function startNative(exe, options) {
  return new Promise((resolve, reject) => {
    const child = options.spawn(exe, [], { cwd: options.packageRoot, env: { ...process.env, DSH_SHELL_PLUGIN_DIR: options.packageRoot }, stdio: ['ignore', 'pipe', 'ignore'], windowsHide: false })
    let settled = false
    let output = ''
    let timedOut = false
    const finish = error => {
      if (settled) return
      settled = true
      clearTimeout(timer)
      child.stdout.removeListener('data', onData)
      child.stdout.unref?.()
      child.unref?.()
      if (error) reject(error); else resolve()
    }
    const timer = setTimeout(() => {
      timedOut = true
      if (!child.kill()) {
        const error = new Error('Native shell could not be stopped after readiness timeout')
        error.noRescan = true
        finish(error)
      }
    }, options.timeout)
    const onData = chunk => {
      output = (output + chunk.toString()).slice(-4096)
      if (/(?:^|\r?\n)DSH_SHELL_READY\r?\n/.test(output)) finish()
    }
    child.stdout.on('data', onData)
    child.on('error', finish)
    child.on('exit', code => finish(new Error(timedOut ? 'Native shell readiness timeout' : `Native shell exited before READY (${code})`)))
  })
}

export async function launchPreferred(options) {
  const { platform, arch, packageRoot, runtimeRoot, version } = options
  if (platform !== 'win32' || arch !== 'x64') throw new Error('Native shell is only available on Windows x64')
  if (await options.rustRunning()) return 'existing'
  const source = join(packageRoot, 'bin', 'dsh-shell.exe')
  if (!options.exists(source)) throw new Error(`Native shell missing: ${source}`)
  const exe = options.copy(source, runtimeRoot, version)
  try {
    await startNative(exe, options)
    return 'rust'
  } catch (err) {
    if (!err.noRescan && options.rescanRust && await options.rescanRust()) return 'existing'
    throw err
  }
}

export function defaultLaunchOptions({ packageRoot, runtimeRoot, version }) {
  return {
    platform: process.platform, arch: process.arch, packageRoot, runtimeRoot, version, exists: existsSync,
    rustRunning: () => nativeShellRunning(runtimeRoot),
    rescanRust: () => nativeShellRunning(runtimeRoot), spawn: spawnProcess, timeout: 15000,
    copy(source, root, ver) {
      const hash = createHash('sha256').update(readFileSync(source))
      const dir = join(root, `rust-v${ver}-${hash.digest('hex').slice(0, 16)}`)
      mkdirSync(dir, { recursive: true })
      const target = join(dir, 'dsh-shell.exe')
      if (!existsSync(target)) copyFileSync(source, target)
      if (!readFileSync(target).equals(readFileSync(source))) throw new Error(`Native shell cache mismatch: ${target}`)
      return target
    },
  }
}
