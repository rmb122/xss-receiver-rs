import { after, before } from 'node:test'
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

export const ok = (payload) => ({ json: { code: 200, msg: null, payload } })

export async function openPage(t, user = { id: 1, username: 'admin' }) {
  const page = await browser.newPage({ baseURL: server.resolvedUrls.local[0] })
  t.after(() => page.close())
  await page.route('**/api/system/user/current', (route) => route.fulfill(ok(user)))
  return page
}
