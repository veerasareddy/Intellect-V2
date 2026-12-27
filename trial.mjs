// TRIAL ONLY: a computer without Node and Rust sets itself up and starts the app.
import { execFileSync, spawnSync } from 'node:child_process'
import { mkdtempSync, mkdirSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
const win = process.platform === 'win32'
const home = mkdtempSync(path.join(win ? process.env.RUNNER_TEMP : tmpdir(), 'fresh-'))
const bash = win ? 'C:\\Program Files\\Git\\bin\\bash.exe' : '/bin/bash'
const env = win ? { ...process.env } : { PATH: '/usr/bin:/bin:/usr/sbin:/sbin', LANG: 'C.UTF-8', USER: process.env.USER }
if (win) {
  for (const k of Object.keys(env)) if (/^path$/i.test(k)) delete env[k]
  env.PATH = 'C:\\Program Files\\Git\\bin;C:\\Program Files\\Git\\usr\\bin;C:\\Windows\\System32;C:\\Windows;' + process.env.LOCALAPPDATA + '\\Microsoft\\WindowsApps'
  for (const k of ['CARGO_HOME', 'RUSTUP_HOME', 'RUSTUP_TOOLCHAIN']) delete env[k]
  env.USERPROFILE = home
}
env.HOME = home
const root = path.resolve('..')
const run = (line) => { console.log('\n$ ' + line); const r = spawnSync(bash, ['-c', line], { cwd: root, env, stdio: 'inherit' }); if (r.status !== 0) { console.log('FAILED with ' + r.status); process.exit(1) } }
run('command -v node cargo rustup; echo "fresh: nothing above"')
execFileSync(process.execPath, ['-e', "require('fs').rmSync('node_modules',{recursive:true,force:true})"])
run('time ./scripts/setup.sh')
run('time ./scripts/setup.sh')
mkdirSync(path.join(home, 'out'))
const show = process.platform === 'linux' ? 'xvfb-run -a ' : ''
run(`time ${show}./scripts/app.sh --self-check first "$HOME/out/first.json"`)
const said = readFileSync(path.join(home, 'out', 'first.json'), 'utf8')
console.log(said.slice(0, 1500)); if (/"held":false/.test(said)) process.exit(1)
console.log('TRIAL HELD on ' + process.platform)
