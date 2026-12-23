import request from '@/utils/request'
import type { Protocol, Webhook, WebhookDetail, WebhookHandler } from '@/types/webhook'

export function getWebhooks() {
  return request.get<Webhook[]>('/webhook')
}

export function createWebhook(protocol: Protocol, ttl?: number) {
  return request.post<Webhook>('/webhook', { protocol, ttl })
}

export function getWebhook(id: string) {
  return request.get<WebhookDetail>(`/webhook/${id}`)
}

export function updateWebhook(id: string, data: WebhookHandler) {
  return request.patch<Webhook>(`/webhook/${id}`, data)
}

export function deleteWebhook(id: string) {
  return request.delete<boolean>(`/webhook/${id}`)
}
