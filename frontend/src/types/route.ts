export type PatternKind = 'PLAIN' | 'REGEX'
export type HandlerKind = 'STATIC' | 'SCRIPT' | 'NONE'

export interface RouteForm {
  pattern_kind: PatternKind
  pattern: string
  priority: number
  timeout?: number
  catalog: string
  handler_kind: HandlerKind
  handler: string
  write_log: boolean
  comment: string
}

export interface Route extends RouteForm {
  id: number
  timeout: number
  create_time: string
}
