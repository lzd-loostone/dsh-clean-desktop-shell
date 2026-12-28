import { homedir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

export const PKG_ROOT = dirname(dirname(fileURLToPath(import.meta.url)))

export function dshHome() {
  return process.env.DSH_HOME || join(homedir(), '.dsh')
}

export function runtimeRoot() {
  return join(dshHome(), 'desktop-shell-runtime')
}

export function launchLogPath() {
  return join(dshHome(), 'desktop-shell-launch.log')
}

export function stateFilePath() {
  return join(dshHome(), 'desktop-shell-state.json')
}
