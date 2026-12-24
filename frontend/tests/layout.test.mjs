import assert from 'node:assert/strict'
import { after, before, test } from 'node:test'
import { chromium } from 'playwright-core'
import { preview } from 'vite'

let server
let browser

before(async () => {
  server = await preview({ configFile: false, preview: { host: '127.0.0.1', port: 0 } })
  browser = await chromium.launch()
})

after(async () => {
  await browser?.close()
  await server?.close()
})

const ok = (payload) => ({ json: { code: 200, msg: null, payload } })

async function openPage(t) {
  const page = await browser.newPage({ baseURL: server.resolvedUrls.local[0] })
  t.after(() => page.close())
  await page.route('**/api/system/user/current', (route) =>
    route.fulfill(ok({ id: 1, username: 'admin' })),
  )
  return page
}

test('page headings stay aligned and their actions fit on desktop and narrow screens', async (t) => {
  const page = await openPage(t)
  for (const endpoint of ['system/user', 'system/token', 'webhook', 'http_route', 'dns_route']) {
    await page.route('**/api/' + endpoint, (route) => route.fulfill(ok([])))
  }
  for (const endpoint of ['http_log', 'dns_log', 'system/logs']) {
    await page.route('**/api/' + endpoint + '?*', (route) =>
      route.fulfill(ok({ data: [], total: 0 })),
    )
  }
  for (const width of [1280, 320]) {
    await page.setViewportSize({ width, height: 900 })
    const positions = []
    for (const [path, title, readyText] of [
      ['/', 'HTTP 日志', '暂无日志数据'],
      ['/http-routes', 'HTTP 路由', '暂无路由数据'],
      ['/dns-log', 'DNS 日志', '暂无 DNS 日志'],
      ['/dns-routes', 'DNS 路由', '暂无路由数据'],
      ['/webhooks', 'Webhook', '暂无有效的 Webhook'],
      ['/system/users', '系统管理', '暂无用户数据'],
      ['/system/tokens', '系统管理', '暂无 token'],
      ['/system/logs', '系统管理', '暂无系统日志'],
      ['/system/skill', '系统管理', '让 AI 助手使用 XSS Receiver'],
    ]) {
      await page.goto('#' + path)
      await page.getByText(readyText, { exact: true }).waitFor()
      const header = page.locator('main .v-card-title').filter({ hasText: title })
      await header.waitFor()
      await page.evaluate(() => document.fonts.ready)
      const position = await header.evaluate((header, title) => {
        const bounds = header.getBoundingClientRect()
        const style = getComputedStyle(header)
        const nodes = document.createTreeWalker(header, NodeFilter.SHOW_TEXT)
        let node
        let textTop
        while ((node = nodes.nextNode())) {
          if (node.textContent.trim() === title) {
            const range = document.createRange()
            range.selectNodeContents(node)
            textTop = range.getBoundingClientRect().top
            break
          }
        }
        const buttonsFit = [...header.querySelectorAll('.v-btn')].every((button) => {
          const rect = button.getBoundingClientRect()
          return (
            rect.left >= bounds.left + parseFloat(style.paddingLeft) - 1 &&
            rect.right <= bounds.right - parseFloat(style.paddingRight) + 1 &&
            rect.top >= bounds.top + parseFloat(style.paddingTop) - 1 &&
            rect.bottom <= bounds.bottom - parseFloat(style.paddingBottom) + 1
          )
        })
        return {
          height: bounds.height,
          textTop,
          iconTop: header.querySelector('.v-icon').getBoundingClientRect().top,
          buttonsFit,
        }
      }, title)
      assert.ok(position.buttonsFit, `${path} actions should fit at ${width}px`)
      assert.ok(Number.isFinite(position.textTop))
      positions.push(position)
    }
    assert.equal(new Set(positions.map((position) => position.textTop)).size, 1)
    assert.equal(new Set(positions.map((position) => position.iconTop)).size, 1)
    if (width === 1280) assert.equal(new Set(positions.map((position) => position.height)).size, 1)
  }
})

test('switching file tabs does not shift their text or icons', async (t) => {
  const page = await openPage(t)
  const files = ['first.txt', 'second.txt'].map((name) => ({
    name,
    kind: 'file',
    size: 4,
    modified_time: 0,
  }))
  await page.route('**/api/file/list', (route) => route.fulfill(ok({ entries: files })))
  await page.route('**/api/file/stat?*', (route) => route.fulfill(ok(files[0])))
  await page.route('**/api/file/download?*', (route) =>
    route.fulfill({ contentType: 'text/plain', body: 'text' }),
  )
  await page.goto('#/files')
  for (const file of files) {
    await page.locator('.explorer-pane').getByText(file.name, { exact: true }).dblclick()
    await page.locator('.tab.active').getByText(file.name, { exact: true }).waitFor()
  }
  await page.evaluate(() => document.fonts.ready)
  const positions = []
  for (const file of files) {
    await page.locator('.tab').getByText(file.name, { exact: true }).click()
    positions.push(
      await page.locator('.tab-strip').evaluate((strip) => ({
        height: strip.getBoundingClientRect().height,
        tabs: [...strip.querySelectorAll('.tab')].map((tab) => ({
          textTop: tab.querySelector('.tab-name').getBoundingClientRect().top,
          iconTop: tab.querySelector('.v-icon').getBoundingClientRect().top,
        })),
      })),
    )
  }
  assert.deepEqual(positions[0], positions[1])
})

test('a narrow file editor keeps its close and save actions visible with a long filename', async (t) => {
  const page = await openPage(t)
  const name = 'healthcheck-response-handler-for-staging-environment.hjs'
  await page.setViewportSize({ width: 320, height: 760 })
  await page.route('**/api/http_route', (route) =>
    route.fulfill(
      ok([
        {
          id: 1,
          pattern_kind: 'PLAIN',
          pattern: '/status',
          handler_kind: 'SCRIPT',
          handler: name,
          catalog: '',
          write_log: true,
          timeout: 0,
          create_time: '2026-12-24T09:00:00Z',
        },
      ]),
    ),
  )
  await page.route('**/api/file/stat?*', (route) =>
    route.fulfill(ok({ name, kind: 'file', size: 4, modified_time: 0 })),
  )
  await page.route('**/api/file/download?*', (route) =>
    route.fulfill({ contentType: 'text/plain', body: 'text' }),
  )
  await page.goto('#/http-routes')
  await page.getByRole('button', { name: '编辑 Handler 文件', exact: true }).click()
  const dialog = page.getByRole('dialog')
  await dialog.locator('.monaco-editor').waitFor()
  await dialog.getByRole('button', { name: '关闭编辑器', exact: true }).click({ trial: true })
  const bounds = await dialog.locator('.v-card').boundingBox()
  assert.ok(bounds.width >= 320 - 64)
  for (const name of ['关闭编辑器', '取消', '保存', '保存并关闭']) {
    const button = await dialog.getByRole('button', { name, exact: true }).boundingBox()
    assert.ok(button.x >= bounds.x && button.x + button.width <= bounds.x + bounds.width + 1)
  }
  await dialog.getByRole('button', { name: '关闭编辑器', exact: true }).click()
  await dialog.waitFor({ state: 'hidden' })
})

test('resizing the file workspace preserves room for the editor and its tab close button', async (t) => {
  const page = await openPage(t)
  const name = 'healthcheck-response-handler-for-staging-environment.txt'
  const file = { name, kind: 'file', size: 4, modified_time: 0 }
  await page.addInitScript(() => localStorage.setItem('file-view-explorer-width', '1000'))
  await page.route('**/api/file/list', (route) => route.fulfill(ok({ entries: [file] })))
  await page.route('**/api/file/stat?*', (route) => route.fulfill(ok(file)))
  await page.route('**/api/file/download?*', (route) =>
    route.fulfill({ contentType: 'text/plain', body: 'text' }),
  )
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('#/files')
  await page.locator('.explorer-pane').getByText(name, { exact: true }).dblclick()
  await page.locator('.editor-area .monaco-editor').waitFor()
  await page.setViewportSize({ width: 390, height: 844 })
  await page.waitForFunction(() => {
    const editor = document.querySelector('.editor-pane').getBoundingClientRect()
    return (
      editor.width >= 200 &&
      document.documentElement.scrollWidth <= innerWidth &&
      document.documentElement.scrollHeight <= innerHeight + 1
    )
  })
  const viewport = await page.locator('.tab-strip').boundingBox()
  const close = page.locator('.tab.active .tab-close')
  const button = await close.boundingBox()
  assert.ok(button.x >= viewport.x && button.x + button.width <= viewport.x + viewport.width + 1)
  assert.equal(await page.evaluate(() => localStorage.getItem('file-view-explorer-width')), '1000')
  await close.click()
  await page.getByText('从左侧选择文件打开', { exact: true }).waitFor()
})

test('a narrow file editor keeps completion labels visible and clickable', async (t) => {
  const page = await openPage(t)
  const name = 'example.js'
  const body = 'const example = { value: 1 };\nexample.'
  const file = { name, kind: 'file', size: body.length, modified_time: 0 }
  await page.setViewportSize({ width: 390, height: 844 })
  await page.route('**/api/file/list', (route) => route.fulfill(ok({ entries: [file] })))
  await page.route('**/api/file/stat?*', (route) => route.fulfill(ok(file)))
  await page.route('**/api/file/download?*', (route) =>
    route.fulfill({ contentType: 'text/plain', body }),
  )
  await page.goto('#/files')
  await page.locator('.explorer-pane').getByText(name, { exact: true }).dblclick()
  await page.locator('.editor-area .monaco-editor').getByRole('textbox').focus()
  await page.keyboard.press('Control+End')
  await page.keyboard.press('Control+Space')
  const completion = page
    .locator('.suggest-widget.visible .label-name')
    .filter({ hasText: /^value$/ })
  await completion.waitFor()
  assert.ok(
    await completion.evaluate((label) => {
      const bounds = label.getBoundingClientRect()
      return label.contains(
        document.elementFromPoint(bounds.left + 5, bounds.top + bounds.height / 2),
      )
    }),
  )
})
