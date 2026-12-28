#!/usr/bin/env node
// Generate the PNG and multi-resolution icon embedded in the native shell.
import sharp from 'sharp'
import pngToIco from 'png-to-ico'
import { mkdirSync, writeFileSync, rmSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = dirname(dirname(fileURLToPath(import.meta.url)))
const buildDir = join(root, 'build')
mkdirSync(buildDir, { recursive: true })

const SVG = join(buildDir, 'favicon-source.svg')

async function main() {
  await sharp(SVG, { density: 300 })
    .resize(512, 512, { fit: 'contain', background: { r: 0, g: 0, b: 0, alpha: 0 } })
    .png()
    .toFile(join(buildDir, 'icon.png'))

  const sizes = [16, 24, 32, 48, 64, 128, 256]
  const pngs = []
  for (const s of sizes) {
    const f = join(buildDir, `icon-${s}.png`)
    await sharp(SVG, { density: 300 })
      .resize(s, s, { fit: 'contain', background: { r: 0, g: 0, b: 0, alpha: 0 } })
      .png()
      .toFile(f)
    pngs.push(f)
  }
  const ico = await pngToIco(pngs)
  writeFileSync(join(buildDir, 'icon.ico'), ico)
  for (const f of pngs) rmSync(f)

  console.log('icons generated: build/icon.png and build/icon.ico')
}

main().catch((e) => {
  console.error(e)
  process.exit(1)
})
