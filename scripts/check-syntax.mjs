import { spawnSync } from 'node:child_process'
import { readdirSync } from 'node:fs'

for (const name of readdirSync('lib').filter(name => name.endsWith('.js'))) {
  const result = spawnSync(process.execPath, ['--check', `lib/${name}`], { stdio: 'inherit' })
  if (result.status !== 0) process.exit(1)
}
