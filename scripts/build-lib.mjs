/**
 * Build core shared by `scripts/build.mjs` (CLI) and the package regression test.
 *
 * Zero-dependency and Windows-safe (`readFileSync`/`writeFileSync`, never
 * `cpSync`/`rmSync`: Windows copy fails to overwrite an existing file and the
 * sandbox's safe-delete shim intercepts removal).
 *
 * Job 1: copy the flat `src/host/*.js` entries to `lib/` — the published
 * package's `main` is `lib/index.js`, and every host module keeps the file
 * name it imports its neighbours by.
 * Job 2: copy the single client registration to `lib/client.js` verbatim.
 * The bundle is self-contained: no ESM import, no network call and no helper
 * module reaches the browser.
 */
import { createHash } from 'node:crypto'
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

/** Source of the single client registration. */
export const CLIENT_SOURCE = 'src/client/client.js'

/** Enumerate `src/host/*.js`, skipping tests, so no module can be forgotten. */
export const HOST_PAIRS = Object.freeze(
  readdirSync(new URL('../src/host/', import.meta.url))
    .filter((name) => name.endsWith('.js') && !name.endsWith('.test.js'))
    .sort()
    .map((name) => [`src/host/${name}`, `lib/${name}`]),
)

/** @param {string} text */
export function sha256(text) {
  return createHash('sha256').update(text).digest('hex')
}

/**
 * Write the whole build output below `root`.
 * @param {{ root: string }} options
 * @returns {{ files: string[], clientSha256: string }}
 */
export function buildLib({ root } = {}) {
  if (typeof root !== 'string' || root.length === 0) throw new TypeError('buildLib: root is required')
  mkdirSync(join(root, 'lib'), { recursive: true })
  for (const [source, dest] of HOST_PAIRS) {
    const target = join(root, dest)
    mkdirSync(dirname(target), { recursive: true })
    writeFileSync(target, readFileSync(join(root, source)))
  }
  const client = readFileSync(join(root, CLIENT_SOURCE), 'utf8')
  writeFileSync(join(root, 'lib/client.js'), client)
  return { files: [...HOST_PAIRS.map(([, dest]) => dest), 'lib/client.js'], clientSha256: sha256(client) }
}
