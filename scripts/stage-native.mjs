import { copyFileSync, mkdirSync, readFileSync } from "node:fs"

if (process.platform !== "win32" || process.arch !== "x64") throw new Error("Requires Windows x64")
const { version } = JSON.parse(readFileSync("package.json", "utf8"))
if (!readFileSync("native/Cargo.toml", "utf8").includes(`version = "${version}"`)) {
  throw new Error("Native and plugin versions must match")
}
mkdirSync("bin", { recursive: true })
copyFileSync("native/target/release/dsh-shell.exe", "bin/dsh-shell.exe")
