import assert from 'node:assert/strict'
import { spawn, execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, writeFileSync, readdirSync, unlinkSync, rmdirSync } from 'node:fs'
import { createServer } from 'node:net'
import { resolve, join } from 'node:path'
import { chromium, expect } from '@playwright/test'

// A separate application identifier keeps all test data away from the real vault.
const root = resolve(import.meta.dirname, '..')
const runId = randomUUID().replaceAll('-', '')
const packaged = process.argv.includes('--installer')
const identifier = packaged ? 'zzjun4ai.keybox.desktop' : `zzjun4ai.keybox.acceptance${runId}`
const output = join(root, 'src-tauri', 'target', 'acceptance', runId)
mkdirSync(output, { recursive: true })
const config = join(output, 'tauri.json')
writeFileSync(config, JSON.stringify({ identifier, productName: 'KeyBox Acceptance' }))
process.env.NO_PROXY = [process.env.NO_PROXY, '127.0.0.1', 'localhost'].filter(Boolean).join(',')
const results = []
const password = packaged ? 'KeyBox-native-acceptance-password' : 'Aa1!b2'
const currentDataDir = join(process.env.APPDATA, identifier)
const legacyDataDir = join(process.env.APPDATA, 'com.keybox.desktop')
let dataDir = packaged ? legacyDataDir : currentDataDir
assert(!existsSync(currentDataDir), 'the acceptance data directory must be new')
assert(!packaged || !existsSync(legacyDataDir), 'installer acceptance must not replace a legacy vault')
let migrationBytes
const installDir = join(output, 'installed')
const version = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).version
const registryExists = () => execFileSync('powershell.exe', ['-NoProfile', '-Command', "Test-Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KeyBox'"], { encoding: 'utf8', windowsHide: true }).trim() === 'True'

function run(command, args, options = {}) {
  return new Promise((resolveRun, reject) => {
    const child = spawn(command, args, { cwd: root, windowsHide: true, stdio: 'inherit', ...options })
    child.once('error', reject)
    child.once('exit', code => code === 0 ? resolveRun() : reject(new Error(`${command} exited ${code}`)))
  })
}
const delay = ms => new Promise(resolveDelay => setTimeout(resolveDelay, ms))
const clipboard = () => execFileSync('powershell.exe', ['-NoProfile', '-Command', 'Get-Clipboard -Raw'], { encoding: 'utf8', windowsHide: true }).replace(/\r?\n$/, '')
const setClipboard = value => execFileSync('powershell.exe', ['-NoProfile', '-Command', '$value = [Console]::In.ReadToEnd(); Set-Clipboard -Value $value'], { input: value, windowsHide: true })

if (packaged) {
  const previousSettings = execFileSync('powershell.exe', ['-NoProfile', '-Command', "(Test-Path 'HKCU:\\Software\\keybox\\KeyBox') -or ((Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run' -ErrorAction SilentlyContinue).PSObject.Properties.Name -contains 'KeyBox')"], { encoding: 'utf8', windowsHide: true }).trim()
  assert(!registryExists() && previousSettings !== 'True', 'installer acceptance must not replace an existing installation or settings')
  await run(join(root, 'src-tauri', 'target', 'release', 'bundle', 'nsis', 'KeyBox_0.1.2_x64-setup.exe'), ['/S', '/NS', `/D=${installDir}`])
  assert(registryExists())
  mkdirSync(dataDir)
  writeFileSync(join(dataDir, 'acceptance-owned.json'), runId)
  results.push('fresh installation of previous 0.1.2 package')
} else {
  await run(process.execPath, [join(root, 'node_modules', '@tauri-apps', 'cli', 'tauri.js'),
    'build', '--debug', '--no-bundle', '--ci', '--config', config])
  results.push('isolated native acceptance build')
}
const exe = packaged ? join(installDir, 'keybox.exe') : join(root, 'src-tauri', 'target', 'debug', 'keybox.exe')
let app
let browser
let page
const ipc = (command, args = {}) => page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })

async function launch() {
  // Each restart gets a new endpoint, so it cannot attach to a shutting-down WebView.
  const portServer = createServer()
  await new Promise(resolveListen => portServer.listen(0, '127.0.0.1', resolveListen))
  const port = portServer.address().port
  await new Promise(resolveClose => portServer.close(resolveClose))
  app = spawn(exe, [], { cwd: root, windowsHide: true, stdio: 'ignore', env: {
    ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`,
    WEBVIEW2_USER_DATA_FOLDER: join(output, 'webview'),
  } })
  writeFileSync(join(output, 'process.json'), JSON.stringify({ pid: app.pid, identifier, dataDir }))
  let endpoint
  for (let attempt = 0; attempt < 150; attempt++) {
    if (app.exitCode !== null) throw new Error(`acceptance app exited ${app.exitCode}`)
    try {
      endpoint = await fetch(`http://127.0.0.1:${port}/json/version`).then(response => response.json())
      break
    } catch { await delay(200) }
  }
  assert(endpoint?.webSocketDebuggerUrl, 'WebView2 debugger was not available')
  browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`)
  for (let attempt = 0; attempt < 50; attempt++) {
    page = browser.contexts().flatMap(context => context.pages()).find(candidate => !candidate.url().startsWith('devtools:'))
    if (page) break
    await delay(100)
  }
  assert(page, 'the native WebView2 page was not available')
}

async function stop() {
  if (app && app.exitCode === null) {
    const exited = new Promise(resolveExit => app.once('exit', resolveExit))
    // Exercise the real close permission and normal application shutdown.
    if (page) await ipc('plugin:window|close', { label: 'main' }).catch(() => {})
    await Promise.race([exited, delay(5000)])
    if (app.exitCode === null) app.kill()
    await exited
  }
  await browser?.close().catch(() => {})
  browser = undefined
}

let originalClipboard
let changedClipboard = false
let remoteCollection
function remoteDirectory(method) {
  return Number(execFileSync('python', ['-c', `
import os,sys,base64,urllib.request,urllib.error
class NoRedirect(urllib.request.HTTPRedirectHandler):
 def redirect_request(self,*args,**kwargs): return None
auth=base64.b64encode((os.environ['KEYBOX_ACCEPTANCE_DAV_USER']+':'+os.environ['KEYBOX_ACCEPTANCE_DAV_PASSWORD']).encode()).decode()
req=urllib.request.Request(sys.argv[2],headers={'Authorization':'Basic '+auth},method=sys.argv[1])
try:r=urllib.request.build_opener(NoRedirect).open(req,timeout=20)
except urllib.error.HTTPError as e:r=e
print(r.status)
`, method, remoteCollection], { encoding: 'utf8', windowsHide: true }).trim())
}
try {
  await launch()
  await page.getByLabel('主密码', { exact: true }).fill(password)
  await page.getByLabel('确认主密码', { exact: true }).fill(password)
  await page.getByRole('button', { name: '创建保险库', exact: true }).click()
  await expect(page.getByRole('heading', { name: '你的保险库已就绪', exact: true })).toBeVisible()
  results.push('create vault through native UI and real IPC')
  await page.getByRole('button', { name: '新建条目', exact: true }).first().click()
  await page.getByLabel('名称', { exact: true }).fill('Native acceptance login')
  await page.getByLabel('用户名', { exact: true }).fill('native-fixture-user')
  await page.getByLabel('密码', { exact: true }).fill('Native-fixture-secret!')
  await page.getByRole('button', { name: '保存条目', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Native acceptance login', exact: true })).toBeVisible()
  await expect(page.getByText('Native-fixture-secret!', { exact: true })).toHaveCount(0)
  await page.screenshot({ path: join(output, 'workspace.png') })
  await page.getByRole('button', { name: '显示密码', exact: true }).click()
  await expect(page.getByText('Native-fixture-secret!', { exact: true })).toBeVisible()
  results.push('native entry creation, persistence, masking and reveal')
  await page.keyboard.press('Control+l')
  await expect(page.getByRole('button', { name: '解锁保险库', exact: true })).toBeVisible()
  await assert.rejects(ipc('generate_password', { length: 24, symbols: true }))
  results.push('manual lock blocks backend secret commands')
  await stop()
  if (packaged) {
    const before = readFileSync(join(dataDir, 'vault.keybox'))
    migrationBytes = before
    await run(join(root, 'src-tauri', 'target', 'release', 'bundle', 'nsis', `KeyBox_${version}_x64-setup.exe`), ['/S', '/NS', '/UPDATE', `/D=${installDir}`])
    assert.deepEqual(readFileSync(join(dataDir, 'vault.keybox')), before)
    const expected = readFileSync(join(root, 'src-tauri', 'target', 'release', 'keybox.exe'))
    // Tauri changes this one fixed marker when embedding the executable in NSIS.
    const marker = Buffer.from('__TAURI_BUNDLE_TYPE_VAR_UNK')
    const markerOffset = expected.indexOf(marker)
    assert(markerOffset >= 0 && expected.indexOf(marker, markerOffset + 1) === -1)
    Buffer.from('__TAURI_BUNDLE_TYPE_VAR_NSS').copy(expected, markerOffset)
    assert.deepEqual(readFileSync(exe), expected)
    results.push(`upgrade from 0.1.2 to ${version} preserves the encrypted vault and installs the exact release binary`)
  }
  await launch()
  if (packaged) {
    dataDir = currentDataDir
    await expect.poll(() => existsSync(join(dataDir, 'vault.keybox'))).toBe(true)
    assert.deepEqual(readFileSync(join(dataDir, 'vault.keybox')), migrationBytes)
    assert.deepEqual(readFileSync(join(legacyDataDir, 'vault.keybox')), migrationBytes)
    writeFileSync(join(dataDir, 'acceptance-owned.json'), runId)
    results.push('legacy vault migrates to zzjun4ai.keybox.desktop without changing its encrypted bytes or deleting the original')
  }
  await page.getByLabel('主密码', { exact: true }).fill('wrong password')
  await page.getByRole('button', { name: '解锁保险库', exact: true }).click()
  await expect(page.getByRole('alert')).toBeVisible()
  await page.getByLabel('主密码', { exact: true }).fill(password)
  await page.getByRole('button', { name: '解锁保险库', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Native acceptance login', exact: true })).toBeVisible()
  results.push('native restart, wrong-password rejection and data retention')
  const generated = await ipc('generate_password', { length: 32, symbols: true })
  assert.equal(generated.length, 32)
  for (const group of [/[a-z]/, /[A-Z]/, /[2-9]/, /[!@#$%^&*_=+?\-]/]) assert(group.test(generated))
  await assert.rejects(ipc('generate_password', { length: 11, symbols: true }))
  await assert.rejects(ipc('generate_password', { length: 129, symbols: true }))
  results.push('native password generator and length validation')
  const otpId = randomUUID()
  await ipc('save_entry', { value: { id: otpId, kind: 'totp', title: 'Native OTP', fields: [
    { label: 'TOTP 密钥', value: 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ', secret: true },
  ], notes: '', tags: [], favorite: false, updatedAt: 0 } })
  assert.match(await ipc('totp', { id: otpId }), /^\d{6}$/)
  await ipc('remove_entry', { id: otpId })
  await assert.rejects(ipc('entry', { id: otpId }))
  results.push('native TOTP and entry deletion')
  const bytes = readFileSync(join(dataDir, 'vault.keybox'))
  assert.equal(bytes.subarray(0, 8).toString(), 'KEYBOX01')
  assert(!bytes.includes(Buffer.from('Native-fixture-secret!')))
  results.push('on-disk vault contains encrypted data')
  if (process.env.KEYBOX_ACCEPTANCE_DAV_URL) {
    assert(process.env.KEYBOX_ACCEPTANCE_DAV_USER && process.env.KEYBOX_ACCEPTANCE_DAV_PASSWORD)
    assert(process.env.KEYBOX_ACCEPTANCE_DAV_URL.startsWith('https://'))
    remoteCollection = `${process.env.KEYBOX_ACCEPTANCE_DAV_URL.replace(/\/$/, '')}/keybox-acceptance-native-${runId}/`
    assert.equal(remoteDirectory('MKCOL'), 201)
    const dav = { folder: true, url: `${remoteCollection}keybox/nested/`, username: process.env.KEYBOX_ACCEPTANCE_DAV_USER, password: process.env.KEYBOX_ACCEPTANCE_DAV_PASSWORD }
    await ipc('save_dav_config', { dav, keepPassword: false, autoSync: false })
    await ipc('test_dav', { dav, keepPassword: false })
    const synced = await ipc('sync_dav', { dav, keepPassword: false, resolution: null })
    assert.equal(synced.conflict, null)
    assert(synced.message.includes('已上传'))
    const same = await ipc('sync_dav', { dav: { ...dav, password: '' }, keepPassword: true, resolution: null })
    assert(same.message.includes('最新版本'))
    await ipc('save_dav_config', { dav: { ...dav, password: '' }, keepPassword: true, autoSync: true })
    const saved = await ipc('dav_config')
    assert(saved.folder && saved.autoSync && saved.hasPassword)
    await ipc('auto_sync_dav')
    await ipc('save_dav_config', { dav: { ...dav, password: '' }, keepPassword: true, autoSync: false })
    assert.equal(await ipc('auto_sync_dav'), null)
    const settings = readFileSync(join(dataDir, 'webdav.keybox'))
    assert.equal(settings.subarray(0, 8).toString(), 'KEYSET01')
    assert(!settings.includes(Buffer.from(dav.password)))
    assert.equal(remoteDirectory('DELETE'), 204)
    remoteCollection = undefined
    results.push('native HTTPS folder sync creates nested directories, uses write locks and encrypted credentials, persists the auto-upload option and cleans remote test data')
  }

  originalClipboard = clipboard()
  changedClipboard = true
  await ipc('copy_value', { value: 'KeyBox acceptance clipboard secret', secret: true })
  assert.equal(clipboard(), 'KeyBox acceptance clipboard secret')
  await delay(31_000)
  assert.equal(clipboard(), '')
  results.push('native clipboard copy and 30-second clearing')
  await ipc('copy_value', { value: 'KeyBox acceptance clipboard secret two', secret: true })
  setClipboard('KeyBox unrelated acceptance clipboard')
  await delay(31_000)
  assert.equal(clipboard(), 'KeyBox unrelated acceptance clipboard')
  results.push('clipboard cleanup preserves a newer unrelated copy')
  await page.clock.install()
  await page.clock.fastForward(5 * 60_000 + 1000)
  await expect(page.getByRole('button', { name: '解锁保险库', exact: true })).toBeVisible()
  await assert.rejects(ipc('generate_password', { length: 24, symbols: true }))
  results.push('native automatic lock also closes the backend session')
  await page.screenshot({ path: join(output, 'locked.png') })
  await stop()
  if (packaged) {
    const before = readFileSync(join(dataDir, 'vault.keybox'))
    await run(join(installDir, 'uninstall.exe'), ['/S'])
    for (let attempt = 0; attempt < 100 && (existsSync(exe) || registryExists()); attempt++) await delay(100)
    assert(!existsSync(exe) && !registryExists())
    assert.deepEqual(readFileSync(join(dataDir, 'vault.keybox')), before)
    results.push('silent uninstall removes the application and retains the vault by default')
  }
  writeFileSync(join(output, 'report.json'), JSON.stringify({ version, packaged, passed: results, identifier, dataDir }, null, 2))
  console.log(JSON.stringify({ passed: results, report: join(output, 'report.json') }, null, 2))
} catch (error) {
  await page?.screenshot({ path: join(output, 'failure.png') }).catch(() => {})
  writeFileSync(join(output, 'report.json'), JSON.stringify({ passed: results, error: String(error), identifier, dataDir }, null, 2))
  throw error
} finally {
  await stop().catch(() => {})
  if (remoteCollection) {
    try { assert.equal(remoteDirectory('DELETE'), 204) }
    catch { console.error(`Could not clean up own remote acceptance directory: ${remoteCollection}`) }
  }
  if (packaged && existsSync(join(installDir, 'uninstall.exe'))) {
    await run(join(installDir, 'uninstall.exe'), ['/S']).catch(() => {})
    for (let attempt = 0; attempt < 100 && (existsSync(exe) || registryExists()); attempt++) await delay(100)
  }
  if (changedClipboard) {
    const current = clipboard()
    if (!current || current.startsWith('KeyBox acceptance clipboard') || current === 'KeyBox unrelated acceptance clipboard') {
      setClipboard(originalClipboard)
    }
  }
  for (const cleanupDir of packaged ? [currentDataDir, legacyDataDir] : []) {
    if (existsSync(join(cleanupDir, 'acceptance-owned.json')) && readFileSync(join(cleanupDir, 'acceptance-owned.json'), 'utf8') === runId) {
      // Remove only the known fixture files, never recursively delete a vault directory.
      for (const name of ['vault.keybox', 'webdav.keybox', 'instance.lock', 'acceptance-owned.json']) {
        if (existsSync(join(cleanupDir, name))) unlinkSync(join(cleanupDir, name))
      }
      if (readdirSync(cleanupDir).length === 0) rmdirSync(cleanupDir)
    }
  }
  if (packaged && !registryExists()) {
    execFileSync('powershell.exe', ['-NoProfile', '-Command', "if (Test-Path -LiteralPath 'HKCU:\\Software\\keybox\\KeyBox') { Remove-Item -LiteralPath 'HKCU:\\Software\\keybox\\KeyBox' -Force }"], { windowsHide: true })
  }
}
