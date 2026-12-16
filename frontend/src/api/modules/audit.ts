import request from '../request'
import type { RequestOptions } from '../request'

export type AuditResult = 'succeeded' | 'failed' | 'conflict'
export interface AuditQuery {
  page: number
  pageSize: number
  search?: string
  actor?: string
  action?: string
  entityKind?: string
  entityRef?: string
  requestId?: string
  result?: AuditResult
  start?: string
  end?: string
}
export interface AuditSummary {
  id: string
  actorKind: string
  actorRef: string
  requestId: string | null
  action: string
  entityKind: string
  entityRef: string
  /** 写入时的对象名称快照；早期记录或无名称对象为 null */
  entityLabel: string | null
  configRevision: number | null
  result: AuditResult
  sourceIp: string | null
  clientIp: string | null
  ipSource: string | null
  attemptedUsername: string | null
  changedFields: string[]
  createdAt: string
}
export interface AuditDetail extends AuditSummary {
  beforeValues: Record<string, unknown>
  afterValues: Record<string, unknown>
}
export interface AuditPage {
  items: AuditSummary[]
  entityKinds: string[]
  total: number
  page: number
  pageSize: number
}
export function getAuditEvents(params: AuditQuery, options: RequestOptions = {}) {
  return request<AuditPage>({ url: '/api/admin/audit', method: 'GET', params, ...options })
}
export function getAuditDetail(id: string, options: RequestOptions = {}) {
  return request<AuditDetail>({ url: `/api/admin/audit/${encodeURIComponent(id)}`, method: 'GET', ...options })
}
