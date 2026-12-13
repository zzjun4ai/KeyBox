import { expect, test, type Page } from '@playwright/test'

for (const password of ['123456', '一二三四五六']) {
  test(`creation accepts six characters and rejects five: ${password}`, async ({ page }) => {
    await page.addInitScript(() => {
      Object.assign(window, {
        __TAURI_INTERNALS__: { invoke: async (command: string) => {
          if (command === 'vault_exists') return false
          if (command === 'open_vault') return []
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
    const list = () => entries.map(({ fields, notes, updatedAt, ...summary }) => ({ ...summary, subtitle: 'fixture-user' }))
    const controls = { calls: [] as string[], releaseLock: () => {}, failLock: () => {} }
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
            case 'dav_config': return null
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
