export function formatScriptTimeout(item: { handler_kind: string; timeout: number }) {
  if (item.handler_kind !== 'SCRIPT') return '-'
  return item.timeout === 0 ? '服务端默认' : `${item.timeout} ms`
}
