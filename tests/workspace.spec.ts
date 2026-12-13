import { expect, test, type Page } from '@playwright/test'

for (const password of ['123456', '一二三四五六']) {
  test(`creation accepts six characters and rejects five: ${password}`, async ({ page }) => {
    await page.addInitScript(() => {
      Object.assign(window, {
        __TAURI_INTERNALS__: { invoke: async (command: string) => {
          if (command === 'vault_exists') return false
          if (command === 'open_vault') return []
          if (command === 'auto_sync_dav') return null
          throw new Error(command)
        } },
      })
    })
    await page.goto('/')
    await page.getByLabel('主密码', { exact: true }).fill(Array.from(password).slice(0, 5).join(''))
    await page.getByLabel('确认主密码', { exact: true }).fill(Array.from(password).slice(0, 5).join(''))
    await page.getByRole('button', { name: '创建保险库', exact: true }).click()
    await expect(page.getByRole('alert')).toContainText('主密码至少需要 6 个字符')
    await page.getByLabel('主密码', { exact: true }).fill(password)
    await page.getByLabel('确认主密码', { exact: true }).fill(password)
    await page.getByRole('button', { name: '创建保险库', exact: true }).click()
    await expect(page.getByRole('heading', { name: '你的保险库已就绪', exact: true })).toBeVisible()
  })
}

async function fixture(page: Page) {
  await page.addInitScript(() => {
    const entry = {
      id: '29eabce9-5d1e-440a-b1e2-51cb9fbd2068', kind: 'login', title: 'Acceptance login',
      fields: [{ label: '用户名', value: 'fixture-user', secret: false },
        { label: '密码', value: 'Fixture-secret-only', secret: true }],
      tags: ['fixture'], notes: '', favorite: false, updatedAt: 1,
    }
    let entries = [entry]
    let config: any = null
    const list = () => entries.map(({ fields, notes, updatedAt, ...summary }) => ({ ...summary, subtitle: 'fixture-user' }))
    const controls = { calls: [] as string[], releaseLock: () => {}, failLock: () => {}, uploads: 0, failNextAuto: false, autoConflict: false, pauseNextAuto: false, releaseAuto: () => {} }
    Object.assign(window, {
      acceptance: controls,
      __TAURI_INTERNALS__: {
        invoke: async (cmd: string, args: Record<string, any>) => {
          controls.calls.push(cmd)
          switch (cmd) {
            case 'vault_exists': return true
            case 'open_vault': return list()
            case 'entry': return entries.find(entry => entry.id === args.id)
            case 'save_entry': {
              entries = [...entries.filter(entry => entry.id !== args.value.id), args.value]
              return list()
            }
            case 'remove_entry': entries = entries.filter(entry => entry.id !== args.id); return list()
            case 'lock_vault': return new Promise<void>((resolve, reject) => {
              controls.releaseLock = resolve
              controls.failLock = () => reject('Acceptance lock failure')
            })
            case 'dav_config': return config
            case 'save_dav_config':
              config = { url: args.dav.url, username: args.dav.username, folder: args.dav.folder, hasPassword: true, autoSync: args.autoSync }
              return
            case 'auto_sync_dav':
              if (!config?.autoSync) return null
              if (controls.pauseNextAuto) return new Promise(resolve => { controls.releaseAuto = () => resolve({ message: 'stale response', entries: [{ ...list()[0], title: 'Stale remote title' }], conflict: null, canPull: false }) })
              if (controls.failNextAuto) { controls.failNextAuto = false; throw 'fixture offline' }
              if (controls.autoConflict) return { message: 'conflict', entries: null, conflict: 'fixture-token', canPull: true }
              controls.uploads++
              return { message: '本地版本已上传', entries: null, conflict: null, canPull: false }
            case 'sync_dav': return { message: '保险库已是最新版本', entries: null, conflict: null, canPull: false }
            case 'test_dav': return '连接成功，远端文件尚未建立'
            case 'connect_remote':
              if (!args.confirmed || args.password !== 'remote-master') throw 'wrong remote password'
              entries = [{ ...entry, title: 'Connected remote entry' }]
              config = { url: args.dav.url, username: args.dav.username, folder: args.dav.folder, hasPassword: true, autoSync: args.autoSync }
              return { message: '已连接远端保险库，原本地保险库已加密备份', entries: list(), conflict: null, canPull: false }
            case 'generate_password': return 'Fixture-generated-password!'
            case 'copy_value': return
            default: throw new Error(`Unexpected IPC command: ${cmd}`)
          }
        },
      },
    })
  })
  await page.goto('/')
  await page.getByLabel('主密码', { exact: true }).fill('Fixture-master-password')
  await page.getByRole('button', { name: '解锁保险库', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Acceptance login', exact: true })).toBeVisible()
}

test('manual lock hides secrets before backend completion and blocks premature unlock', async ({ page }) => {
  await fixture(page)
  await page.getByRole('button', { name: '显示密码', exact: true }).click()
  await expect(page.getByText('Fixture-secret-only', { exact: true })).toBeVisible()
  await page.keyboard.press('Control+l')
  await expect(page.getByText('Fixture-secret-only', { exact: true })).toHaveCount(0)
  await expect(page.getByRole('button', { name: '解锁保险库', exact: true })).toHaveCount(0)
  await page.evaluate(() => (window as any).acceptance.releaseLock())
  await expect(page.getByRole('button', { name: '解锁保险库', exact: true })).toBeVisible()
})

test('auto lock hides the workspace after five idle minutes', async ({ page }) => {
  await page.clock.install()
  await fixture(page)
  await page.clock.fastForward(5 * 60_000 + 1000)
  await expect(page.getByRole('heading', { name: 'Acceptance login', exact: true })).toHaveCount(0)
  await page.evaluate(() => (window as any).acceptance.releaseLock())
  await expect(page.getByRole('button', { name: '解锁保险库', exact: true })).toBeVisible()
})

test('lock failure keeps the workspace hidden and offers retry', async ({ page }) => {
  await fixture(page)
  await page.keyboard.press('Control+l')
  await page.evaluate(() => (window as any).acceptance.failLock())
  await expect(page.getByRole('alert')).toContainText('Acceptance lock failure')
  await expect(page.getByRole('heading', { name: 'Acceptance login', exact: true })).toHaveCount(0)
  await expect(page.getByRole('button', { name: '解锁保险库', exact: true })).toHaveCount(0)
  await page.getByRole('button', { name: '重试锁定', exact: true }).click()
  await page.evaluate(() => (window as any).acceptance.releaseLock())
  await expect(page.getByRole('button', { name: '解锁保险库', exact: true })).toBeVisible()
})

test('entry edit, masking, search and delete work through the UI', async ({ page }) => {
  await fixture(page)
  await expect(page.getByText('Fixture-secret-only', { exact: true })).toHaveCount(0)
  await page.getByRole('button', { name: '编辑', exact: true }).click()
  await page.getByLabel('名称', { exact: true }).fill('Edited fixture')
  await page.getByRole('button', { name: '保存条目', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Edited fixture', exact: true })).toBeVisible()
  await page.getByRole('textbox', { name: '搜索保险库', exact: true }).fill('missing-entry')
  await expect(page.getByRole('heading', { name: '未找到条目', exact: true })).toBeVisible()
  await page.getByRole('textbox', { name: '搜索保险库', exact: true }).fill('')
  await page.getByRole('button', { name: '删除条目', exact: true }).click()
  await page.getByRole('button', { name: '删除', exact: true }).click()
  await expect(page.getByRole('heading', { name: '你的保险库已就绪', exact: true })).toBeVisible()
})

async function configureAuto(page: Page, enabled = true) {
  await page.getByRole('button', { name: 'WebDAV 同步', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'WebDAV 同步', exact: true })
  await dialog.getByLabel('WebDAV 文件夹地址', { exact: true }).fill('https://example.com/dav/KeyBox/')
  await dialog.getByLabel('用户名', { exact: true }).fill('fixture-user')
  await dialog.getByLabel('WebDAV 密码', { exact: true }).fill('fixture-password')
  await dialog.getByLabel('自动同步（本地保存后上传，离线后自动重试）', { exact: true }).setChecked(enabled)
  await dialog.getByRole('button', { name: '保存设置', exact: true }).click()
  await expect(dialog.getByText('同步设置已加密保存', { exact: true })).toBeVisible()
  await dialog.getByRole('button', { name: '关闭', exact: true }).click()
}

async function editTitle(page: Page, title: string) {
  await page.getByRole('button', { name: '编辑', exact: true }).click()
  await page.getByLabel('名称', { exact: true }).fill(title)
  await page.getByRole('button', { name: '保存条目', exact: true }).click()
  await expect(page.getByRole('heading', { name: title, exact: true })).toBeVisible()
}

test('folder settings persist and automatic upload follows local saves; manual mode stays local', async ({ page }) => {
  await page.clock.install()
  await fixture(page)
  await configureAuto(page)
  await page.clock.fastForward(1500)
  await expect.poll(() => page.evaluate(() => (window as any).acceptance.uploads)).toBe(1)
  await editTitle(page, 'Saved automatically')
  await page.clock.fastForward(1500)
  await expect.poll(() => page.evaluate(() => (window as any).acceptance.uploads)).toBe(2)
  await configureAuto(page, false)
  await editTitle(page, 'Manual only')
  await page.clock.fastForward(31_000)
  expect(await page.evaluate(() => (window as any).acceptance.uploads)).toBe(2)
})

test('offline automatic upload preserves local edits and retries without duplicate save', async ({ page }) => {
  await page.clock.install()
  await fixture(page)
  await configureAuto(page)
  await page.clock.fastForward(1500)
  await expect.poll(() => page.evaluate(() => (window as any).acceptance.uploads)).toBe(1)
  await page.evaluate(() => { (window as any).acceptance.failNextAuto = true })
  await editTitle(page, 'Saved offline')
  await page.clock.fastForward(1500)
  await expect(page.getByText('本地已保存，自动同步未完成：fixture offline', { exact: true })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Saved offline', exact: true })).toBeVisible()
  await page.clock.fastForward(30_000)
  await expect.poll(() => page.evaluate(() => (window as any).acceptance.uploads)).toBe(2)
  await expect(page.getByText('本地版本已上传', { exact: true })).toBeVisible()
})

test('automatic conflicts pause retries and late replies cannot repopulate a locked workspace', async ({ page }) => {
  await page.clock.install()
  await fixture(page)
  await configureAuto(page)
  await page.evaluate(() => { (window as any).acceptance.autoConflict = true })
  await page.clock.fastForward(1500)
  await expect(page.getByText('自动同步已暂停：请打开 WebDAV 同步处理版本冲突', { exact: true })).toBeVisible()
  const calls = await page.evaluate(() => (window as any).acceptance.calls.filter((cmd: string) => cmd === 'auto_sync_dav').length)
  await page.clock.fastForward(60_000)
  expect(await page.evaluate(() => (window as any).acceptance.calls.filter((cmd: string) => cmd === 'auto_sync_dav').length)).toBe(calls)
  await page.evaluate(() => { (window as any).acceptance.autoConflict = false; (window as any).acceptance.pauseNextAuto = true })
  await page.getByRole('button', { name: '重试自动同步', exact: true }).click()
  await page.keyboard.press('Control+l')
  await page.evaluate(() => (window as any).acceptance.releaseLock())
  await expect(page.getByRole('button', { name: '解锁保险库', exact: true })).toBeVisible()
  await page.evaluate(() => { (window as any).acceptance.pauseNextAuto = false })
  await page.getByLabel('主密码', { exact: true }).fill('Fixture-master-password')
  await page.getByRole('button', { name: '解锁保险库', exact: true }).click()
  await page.evaluate(() => (window as any).acceptance.releaseAuto())
  await expect(page.getByRole('heading', { name: 'Acceptance login', exact: true })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Stale remote title', exact: true })).toHaveCount(0)
})

test('connecting an existing vault requires confirmation and its password', async ({ page }) => {
  await fixture(page)
  await page.getByRole('button', { name: 'WebDAV 同步', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'WebDAV 同步', exact: true })
  await dialog.getByLabel('WebDAV 文件夹地址', { exact: true }).fill('https://example.com/dav/KeyBox/')
  await dialog.getByRole('button', { name: '连接已有保险库', exact: true }).click()
  await expect(dialog.getByRole('button', { name: '备份并连接', exact: true })).toBeDisabled()
  await dialog.getByLabel('远端主密码', { exact: true }).fill('remote-master')
  await dialog.getByLabel('远端主密码', { exact: true }).press('Enter')
  await expect(dialog.getByRole('button', { name: '立即同步', exact: true })).toBeDisabled()
  await expect(dialog.getByRole('button', { name: '备份并连接', exact: true })).toBeDisabled()
  await dialog.getByLabel('我确认先备份本地，再连接远端保险库', { exact: true }).check()
  await dialog.getByRole('button', { name: '备份并连接', exact: true }).click()
  await expect(dialog.getByText('已连接远端保险库，原本地保险库已加密备份', { exact: true })).toBeVisible()
  await dialog.getByRole('button', { name: '关闭', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Connected remote entry', exact: true })).toBeVisible()
})
