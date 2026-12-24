import request from '@/utils/request'
import type { CreateTokenRequest, IssuedToken, TokenInfo } from '@/types/token'

export function getTokens() {
  return request.get<TokenInfo[]>('/system/token')
}

export function createToken(data: CreateTokenRequest) {
  return request.post<IssuedToken>('/system/token', data)
}

export function deleteToken(tokenId: number) {
  return request.delete<boolean>('/system/token', { data: { token_id: tokenId } })
}
