import { appendFileSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { PKG_ROOT, dshHome, runtimeRoot, launchLogPath } from './common.js'
import { startSessionEvents } from './session-events.js'
import { startBridge } from './bridge.js'
import { defaultLaunchOptions, launchPreferred } from './launch.js'

export const name = 'dsh-clean-desktop-shell'
export const inject = ['sessions', 'sessionTitle']

const AUTO_LAUNCH = process.env.DSH_SHELL_AUTO_LAUNCH !== '0'
let launching = false

export function apply(ctx) {
  ctx.logger.info('[clean-desktop-shell] mounted (host half)')
  ctx.effect(() => startSessionEvents(ctx))
  ctx.inject(['webServer'], scope => startBridge(scope.webServer))
  if (!AUTO_LAUNCH) return
  ;(async () => {
    if (launching) return
    launching = true
    try {
      const version = JSON.parse(readFileSync(join(PKG_ROOT, 'package.json'), 'utf8')).version
      await launchPreferred(defaultLaunchOptions({ packageRoot: PKG_ROOT, runtimeRoot: runtimeRoot(), version }))
    } catch (err) {
      reportLaunchFailure(ctx, err)
    } finally {
      launching = false
    }
  })()
}

function reportLaunchFailure(ctx, err) {
  const message = err?.message ?? String(err)
  ctx.logger.warn(`[clean-desktop-shell] shell launch failed: ${message}`)
  const logPath = launchLogPath()
  const body = [
    `time:     ${new Date().toISOString()}`,
    `platform: ${process.platform} (${process.arch})`,
    `node:     ${process.version}`,
    `dsh home: ${dshHome()}`,
    `runtime:  ${runtimeRoot()}`,
    `binary:   ${join(PKG_ROOT, 'bin', 'dsh-shell.exe')}`,
    `error:    ${message}`,
    '',
  ].join('\n')
  try {
    appendFileSync(logPath, body + '\n')
    ctx.logger.warn(`[clean-desktop-shell] diagnostics written to ${logPath}`)
  } catch {
    // The warning above remains visible when the diagnostics file cannot be written.
  }
}
