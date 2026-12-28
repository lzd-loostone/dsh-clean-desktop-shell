import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import test from 'node:test'

const root = new URL('../../', import.meta.url)
const pkg = JSON.parse(readFileSync(new URL('package.json', root)))

test('the Windows plugin distributes one native executable and no runtime dependencies', () => {
  assert.deepEqual(pkg.os, ['win32'])
  assert.deepEqual(pkg.cpu, ['x64'])
  assert.deepEqual(pkg.dependencies ?? {}, {})
  assert.deepEqual(pkg.files.filter(f => f.startsWith('bin/')), ['bin/dsh-shell.exe'])
  assert.doesNotMatch(JSON.stringify(pkg), /electron|koffi|rcedit/i)
})

test('the published host has no alternate desktop engine or runtime installer', () => {
  const lib = new URL('lib/', root)
  for (const name of readdirSync(lib).filter(name => name.endsWith('.js'))) {
    assert.doesNotMatch(readFileSync(new URL(name, lib), 'utf8'), /electron|koffi|rcedit|DSH_SHELL_ENGINE/i, name)
  }
})
