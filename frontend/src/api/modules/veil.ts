import request from '../request'
import type { RequestOptions } from '../request'
export interface VeilRule { id: string, typePrefix: string, enabled: boolean, priority: number, matcher: 'regex' | 'dictionary' | 'ip', pattern: string | null, wordCount: number | null }
export interface VeilHealth {
  ready: boolean
  revision: string
  rulesRevision: string | null
  ruleCount: number
  maxMappings: number
  keyFingerprint: string | null
  availableSlots: number
  mappingCount: number | null
  lastError: string | null
  lastErrorAt: string | null
  observedAt: string
  automaticEviction: boolean
  packs: { secrets: boolean, region: boolean } | null
  categories: Record<string, number>
  redactionOperations: number
  restorationOperations: number
  failedOperations: number
  processingMs: number
  rules: { source: 'builtin' | 'custom', allowlist: string[], items: VeilRule[], page: number, pageSize: number, total: number } | null
}
export function getVeilHealth(params: { page: number, pageSize: number, search?: string, enabled?: boolean, matcher?: VeilRule['matcher'] }, options: RequestOptions = {}) { return request<VeilHealth>({ params, url: '/api/admin/claude/privacy', method: 'GET', ...options }) }
export function getVeilStatus(options: RequestOptions = {}) { return request<Omit<VeilHealth, 'rules'>>({ url: '/api/admin/claude/privacy/status', ...options }) }
export function getVeilRules(params: { page: number, pageSize: number, search?: string, enabled?: boolean, matcher?: VeilRule['matcher'] }, options: RequestOptions = {}) { return request<VeilHealth['rules']>({ params, url: '/api/admin/claude/privacy/rules', ...options }) }
