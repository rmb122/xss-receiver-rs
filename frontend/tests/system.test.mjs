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

async function openPage(t, user) {
  const page = await browser.newPage({ baseURL: server.resolvedUrls.local[0] })
  t.after(() => page.close())
  const ok = (payload) => ({ json: { code: 200, msg: null, payload } })
  await page.route('**/api/system/user/current', (route) => route.fulfill(ok(user)))
  await page.route('**/api/system/user', (route) => route.fulfill(ok([])))
  await page.route('**/api/system/token', (route) => route.fulfill(ok([])))
  await page.route('**/api/webhook', (route) => route.fulfill(ok([])))
  await page.route('**/api/http_log?*', (route) => route.fulfill(ok({ data: [], total: 0 })))
  await page.route('**/api/system/logs?*', (route) => route.fulfill(ok({ data: [], total: 0 })))
  return page
}

test('the admin can reach system management tabs and download the skill at 880px', async (t) => {
  const page = await openPage(t, { id: 1, username: 'admin' })
  await page.setViewportSize({ width: 880, height: 720 })
  await page.goto('#/webhooks')
  await page.getByRole('button', { name: '导航菜单' }).click()
  await page.getByText('系统管理', { exact: true }).click()
  await page.waitForURL('**/#/system/users')
  await page.getByText('暂无用户数据').waitFor()
  await page.getByRole('tab', { name: 'Token 管理' }).click()
  await page.getByText('暂无 token').waitFor()
  await page.getByRole('tab', { name: '系统日志' }).click()
  await page.getByText('暂无系统日志').waitFor()
  assert.equal(await page.getByRole('link', { name: '下载 Skill' }).count(), 0)
  await page.getByRole('tab', { name: 'AI Skill' }).click()
  await page.waitForURL('**/#/system/skill')
  await page.route('**/api/system/skill', (route) =>
    route.fulfill({
      contentType: 'application/zip',
      headers: { 'Content-Disposition': 'attachment; filename="xss-receiver-skill.zip"' },
      body: 'archive fixture',
    }),
  )
  const downloaded = page.waitForEvent('download')
  await page.getByRole('link', { name: '下载 Skill' }).click()
  const archive = await downloaded
  assert.equal(archive.suggestedFilename(), 'xss-receiver-skill.zip')
  assert.equal(await archive.failure(), null)
})

test('regular users can access system management but cannot open system logs', async (t) => {
  const page = await openPage(t, { id: 2, username: 'regular-user' })
  let logRequests = 0
  page.on('request', (request) => {
    if (new URL(request.url()).pathname.endsWith('/api/system/logs')) logRequests++
  })
  await page.goto('#/system/users')
  await page.getByRole('cell', { name: 'regular-user', exact: true }).waitFor()
  assert.equal(await page.getByRole('tab', { name: '系统日志' }).count(), 0)
  await page.getByRole('tab', { name: 'AI Skill' }).click()
  await page.getByRole('link', { name: '下载 Skill' }).waitFor()
  await page.locator('main').getByRole('link', { name: 'Token 管理', exact: true }).click()
  await page.waitForURL('**/#/system/tokens')
  await page.getByText('暂无 token').waitFor()
  await page.goto('#/system/logs')
  await page.waitForURL('**/#/')
  assert.equal(logRequests, 0)
})

test('switching system tabs does not animate the indicator back through the first tab', async (t) => {
  const page = await openPage(t, { id: 1, username: 'admin' })
  await page.goto('#/system/tokens')
  const selectedTab = page.locator('[role="tab"][aria-selected="true"]')
  await selectedTab.filter({ hasText: 'Token 管理' }).waitFor()
  await page.evaluate(() =>
    Promise.all(
      document
        .querySelector('[role="tablist"]')
        .getAnimations({ subtree: true })
        .map((animation) => animation.finished),
    ),
  )
  const start = await selectedTab.locator('.v-tab__slider').boundingBox()
  await page.evaluate(() => {
    window.tabIndicatorFrames = []
    const sample = () => {
      const slider = document.querySelector('[role="tab"][aria-selected="true"] .v-tab__slider')
      if (slider && location.hash === '#/system/skill') {
        window.tabIndicatorFrames.push(slider.getBoundingClientRect().left)
      }
      window.tabIndicatorFrame = requestAnimationFrame(sample)
    }
    sample()
  })
  await page.getByRole('tab', { name: 'AI Skill' }).click()
  await selectedTab.filter({ hasText: 'AI Skill' }).waitFor()
  const positions = await page.evaluate(async () => {
    await Promise.all(
      document
        .querySelector('[role="tablist"]')
        .getAnimations({ subtree: true })
        .map((animation) => animation.finished),
    )
    await new Promise(requestAnimationFrame)
    cancelAnimationFrame(window.tabIndicatorFrame)
    return window.tabIndicatorFrames
  })
  assert.ok(positions.length > 0)
  assert.ok(positions.every((left) => left >= start.x - 1))
})

test('the token form shows validation errors before submitting', async (t) => {
  const page = await openPage(t, { id: 1, username: 'admin' })
  let submissions = 0
  await page.route('**/api/system/token', (route) => {
    if (route.request().method() === 'POST') submissions++
    return route.fulfill({ json: { code: 200, msg: null, payload: [] } })
  })
  await page.goto('#/system/tokens')
  await page.getByRole('button', { name: '签发 token', exact: true }).click()
  await page.getByRole('dialog').getByRole('button', { name: '签发', exact: true }).click()
  await page.getByText('请输入名称', { exact: true }).waitFor()
  assert.equal(submissions, 0)
})
