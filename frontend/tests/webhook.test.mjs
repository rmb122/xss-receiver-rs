import assert from 'node:assert/strict'
import { after, before, test } from 'node:test'
import { chromium } from 'playwright-core'
import { preview } from 'vite'

const id = 1
const slug = '0123456789abcdef'
const hook = {
  id,
  protocol: 'HTTP',
  address: `https://example.com/${slug}`,
  handler_kind: 'STATIC',
}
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

function ok(payload) {
  return { json: { code: 200, msg: null, payload } }
}

async function openWebhooks(t, item = hook) {
  const page = await browser.newPage({ baseURL: server.resolvedUrls.local[0] })
  t.after(() => page.close())
  await page.route('**/api/user/current', (route) =>
    route.fulfill(ok({ id: 1, username: 'admin' })),
  )
  await page.route('**/api/webhook', (route) => route.fulfill(ok([item])))
  await page.goto('#/webhooks')
  return page
}

test('dragging across the address on a narrow screen selects only the dragged text', async (t) => {
  const page = await openWebhooks(t)
  await page.setViewportSize({ width: 390, height: 844 })
  const { x, y, width } = await page.getByText(hook.address).boundingBox()
  await page.mouse.move(x + 1, y + 8)
  await page.mouse.down()
  await page.mouse.move(x + width / 2, y + 8, { steps: 4 })
  await page.mouse.up()
  const selected = await page.evaluate(() => window.getSelection().toString())
  assert.ok(selected.startsWith('https://') && selected !== hook.address)
})

test('the request button fits inside the webhook header on a narrow screen', async (t) => {
  const page = await openWebhooks(t)
  await page.setViewportSize({ width: 320, height: 640 })
  const header = page.locator('main .v-card-title')
  const button = header.getByRole('button', { name: '申请地址' })
  const bounds = await header.boundingBox()
  const action = await button.boundingBox()
  assert.ok(action.x + action.width <= bounds.x + bounds.width)
})

test('the webhook request dialog aligns its actions to the right', async (t) => {
  const page = await openWebhooks(t)
  await page.getByRole('button', { name: '申请地址' }).click()
  const actions = page.getByRole('dialog').locator('.v-card-actions')
  const row = await actions.boundingBox()
  const cancel = await actions.getByRole('button', { name: '取消' }).boundingBox()
  assert.ok(cancel.x > row.x + row.width / 2)
})

test('an incomplete lifetime cannot be submitted as a blank default', async (t) => {
  const page = await openWebhooks(t)
  await page.getByRole('button', { name: '申请地址' }).click()
  const ttl = page.getByRole('spinbutton', { name: '有效期' })
  const submit = page.getByRole('button', { name: '申请', exact: true })
  await ttl.pressSequentially('1e')
  assert.ok(await submit.isDisabled())
  await ttl.press('Backspace')
  assert.equal(await ttl.inputValue(), '1')
  assert.ok(await submit.isEnabled())
})

test('the webhook form sends zero and omits a cleared lifetime', async (t) => {
  const page = await openWebhooks(t)
  await page.getByRole('button', { name: '申请地址' }).click()
  const ttl = page.getByRole('spinbutton', { name: '有效期' })
  const submit = page.getByRole('button', { name: '申请', exact: true })
  assert.equal(await ttl.inputValue(), '')
  await page.route('**/api/webhook', (route) => {
    if (route.request().postDataJSON().ttl === 0) {
      return route.fulfill({ json: { code: 500, msg: 'Invalid lifetime', payload: null } })
    }
    return route.fulfill(ok({ ...hook, id: 2, address: 'https://example.com/fedcba9876543210' }))
  })
  await ttl.fill('0')
  const zero = page.waitForRequest('**/api/webhook')
  await submit.click()
  assert.equal((await zero).postDataJSON().ttl, 0)
  await page.getByText('Invalid lifetime').waitFor()
  await ttl.clear()
  const request = page.waitForRequest('**/api/webhook')
  await submit.click()
  assert.deepEqual((await request).postDataJSON(), { protocol: 'HTTP' })
})

test('late list and detail responses cannot restore a released webhook', async (t) => {
  const page = await openWebhooks(t)
  await page.getByText(hook.address).waitFor()
  const pending = new Map()
  await page.route('**/api/webhook**', (route) => {
    if (route.request().method() === 'DELETE') return route.fulfill(ok(true))
    pending.set(new URL(route.request().url()).pathname, route)
  })
  await page.getByRole('button', { name: '刷新' }).click()
  await page.getByTitle('编辑 Handler').click()
  await page.getByTitle('释放地址').click()
  await page.getByRole('button', { name: '确认' }).click()
  await page.getByText('Webhook 已释放').waitFor()

  await pending.get(`/api/webhook/${id}`).fulfill(ok({ ...hook, handler: 'old' }))
  await pending.get('/api/webhook').fulfill(ok([hook]))
  await page.getByText('暂无有效的 Webhook').waitFor()
  assert.equal(await page.getByText('编辑 HTTP Handler').count(), 0)
})

test('nullable webhook filters suggest null only for equality comparisons', async (t) => {
  const page = await openWebhooks(t)
  await page.route('**/api/http_log?*', (route) => route.fulfill(ok({ data: [], total: 0 })))
  await page.getByTitle('查看日志').click()
  await page.getByText('暂无日志数据').waitFor()
  const editor = page.locator('.filter-editor .monaco-editor')
  const suggestions = page.locator('.suggest-widget.visible')
  for (const [expression, expectsNull] of [
    ['webhook_id > ', false],
    ['webhook_id = ', true],
    ['webhook_id != ', true],
  ]) {
    await page.keyboard.press('Escape')
    await suggestions.waitFor({ state: 'hidden' })
    await editor.click()
    await page.keyboard.press('ControlOrMeta+a')
    await page.keyboard.insertText(expression)
    await page.keyboard.press('Control+Space')
    await suggestions.getByText('整数', { exact: true }).waitFor()
    assert.equal(await suggestions.getByText('null', { exact: true }).count(), expectsNull ? 1 : 0)
  }
})

test('reloading after a manual filter change requests the new webhook', async (t) => {
  const page = await openWebhooks(t)
  const logs = '**/api/http_log?*'
  await page.route(logs, (route) => route.fulfill(ok({ data: [], total: 0 })))
  await page.getByTitle('查看日志').click()
  await page.getByText('暂无日志数据').waitFor()
  const next = 2
  await page.locator('.filter-editor .monaco-editor').click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.insertText(`webhook_id = ${next}`)
  await page.getByRole('button', { name: '应用' }).click()
  await page.waitForURL(`**/#/?webhook_id=${next}`)
  const request = page.waitForRequest(logs)
  await page.reload()
  assert.equal(new URL((await request).url()).searchParams.get('filter'), `webhook_id = ${next}`)
})

test('refresh uses the restored webhook while the Back request is pending', async (t) => {
  const page = await openWebhooks(t)
  const logs = '**/api/http_log?*'
  const empty = ok({ data: [], total: 0 })
  await page.route(logs, (route) => route.fulfill(empty))
  await page.getByTitle('查看日志').click()
  await page.getByText('暂无日志数据').waitFor()
  await Promise.all([
    page.waitForResponse(logs),
    page.getByRole('link', { name: 'HTTP 日志' }).click(),
  ])

  let pending
  await page.route(
    logs,
    (route) => {
      pending = route
    },
    { times: 1 },
  )
  await Promise.all([page.waitForRequest(logs), page.goBack()])
  const refresh = page.waitForRequest(logs)
  await page.getByRole('button', { name: '刷新', exact: true }).click()
  assert.equal(new URL((await refresh).url()).searchParams.get('filter'), `webhook_id = ${id}`)
  await pending.fulfill(empty)
})

test('the handler editor fills the dialog width below the settings', async (t) => {
  const page = await openWebhooks(t)
  await page.route('**/api/webhook/*', (route) => route.fulfill(ok({ ...hook, handler: '' })))
  await page.getByTitle('编辑 Handler').click()
  const dialog = page.getByRole('dialog')
  const editor = dialog.locator('.monaco-editor').first()
  const width = await dialog.locator('.v-card').evaluate((card) => card.clientWidth)
  assert.equal(await editor.evaluate((el) => el.offsetWidth), width)
})

test('switching HTTP handler type keeps the settings field the same width', async (t) => {
  const page = await openWebhooks(t)
  await page.route('**/api/webhook/*', (route) =>
    route.fulfill(ok({ ...hook, handler: '', content_type: 'text/plain' })),
  )
  await page.getByTitle('编辑 Handler').click()
  const dialog = page.getByRole('dialog')
  const contentType = dialog.getByRole('textbox', { name: 'Content-Type' })
  const width = await contentType.evaluate((input) => input.offsetWidth)
  await dialog.locator('.v-select .v-field').click()
  await page.getByRole('option', { name: 'SCRIPT' }).click()
  const timeout = dialog.getByRole('spinbutton', { name: '脚本超时' })
  assert.equal(await timeout.evaluate((input) => input.offsetWidth), width)
})

test('switching DNS handler type keeps the selector the same width', async (t) => {
  const dns = { ...hook, protocol: 'DNS', address: `${slug}.example.com`, handler: '' }
  const page = await openWebhooks(t, dns)
  await page.route('**/api/webhook/*', (route) => route.fulfill(ok(dns)))
  await page.getByTitle('编辑 Handler').click()
  const dialog = page.getByRole('dialog')
  const selector = dialog.locator('.v-select .v-field')
  const width = await selector.evaluate((field) => field.offsetWidth)
  await selector.click()
  await page.getByRole('option', { name: 'SCRIPT' }).click()
  await dialog.getByRole('spinbutton', { name: '脚本超时' }).waitFor()
  assert.equal(await selector.evaluate((field) => field.offsetWidth), width)
})

test('a pending handler save locks the editor and its settings', async (t) => {
  const page = await openWebhooks(t)
  let pending
  await page.route('**/api/webhook/*', (route) => {
    if (route.request().method() === 'PATCH') pending = route
    else return route.fulfill(ok({ ...hook, handler: 'draft', content_type: 'text/plain' }))
  })
  await page.getByTitle('编辑 Handler').click()
  await page.getByRole('button', { name: '保存' }).click()
  const editor = page.locator('.v-dialog .monaco-editor .view-lines').first()
  await editor.click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.insertText('lost')
  assert.equal(await editor.innerText(), 'draft')
  assert.ok(await page.getByRole('textbox', { name: 'Content-Type' }).isDisabled())
  await pending.fulfill(ok(hook))
  await page.getByText('Handler 已保存').waitFor()
})

test('clearing a script timeout omits the field and reopens with a blank default', async (t) => {
  const page = await openWebhooks(t)
  const detail = { ...hook, handler_kind: 'SCRIPT', handler: '', timeout: 1500 }
  await page.route('**/api/webhook/*', (route) => {
    if (route.request().method() === 'PATCH') {
      detail.timeout = route.request().postDataJSON().timeout ?? 0
    }
    return route.fulfill(ok(detail))
  })
  const timeout = page.getByRole('spinbutton', { name: '脚本超时' })
  await page.getByTitle('编辑 Handler').click()
  assert.equal(await timeout.inputValue(), '1500')
  await timeout.fill('')
  const save = page.getByRole('button', { name: '保存' })
  assert.ok(await save.isEnabled())
  const request = page.waitForRequest((req) => req.method() === 'PATCH')
  await save.click()
  assert.equal(Object.hasOwn((await request).postDataJSON(), 'timeout'), false)
  await page.getByText('Handler 已保存').waitFor()
  await page.getByTitle('编辑 Handler').click()
  assert.equal(await timeout.inputValue(), '')
})

test('the admin can reach authentication management at 880px', async (t) => {
  const page = await openWebhooks(t)
  await page.route('**/api/user', (route) => route.fulfill(ok([])))
  await page.setViewportSize({ width: 880, height: 720 })
  await page.getByRole('button', { name: '导航菜单' }).click()
  await page.getByText('认证管理', { exact: true }).click()
  await page.waitForURL('**/#/auth/users')
})
