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
