import { readFileSync } from 'node:fs'

const exe = readFileSync('bin/dsh-shell.exe')
const pe = exe.readUInt32LE(0x3c)
if (exe.toString('ascii', 0, 2) !== 'MZ' || exe.readUInt32LE(pe) !== 0x4550 || exe.readUInt16LE(pe + 4) !== 0x8664) {
  throw new Error('Run npm run build:native to stage the Windows x64 shell before packing')
}
