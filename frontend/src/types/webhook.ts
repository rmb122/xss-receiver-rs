export type Protocol = 'HTTP' | 'DNS'
export type WebhookHandlerKind = 'STATIC' | 'SCRIPT'

export interface Webhook {
  id: number
  protocol: Protocol
  address: string | null
  handler_kind: WebhookHandlerKind
  timeout: number
  content_type: string | null
  create_time: string
  expires_at: string
}

export interface WebhookDetail extends Webhook {
  handler: string
}

export interface WebhookHandler {
  handler_kind: WebhookHandlerKind
  handler: string
  timeout?: number
  content_type?: string
}
