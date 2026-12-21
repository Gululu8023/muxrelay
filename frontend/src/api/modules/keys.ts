import type { RequestOptions } from '../request'
import type { AccountGroupRef } from './groups'
import request from '../request'

export type ProviderProfiles = Record<string, Record<string, unknown>>
export interface KeyAvailability { kind: 'ok' | 'limited' | 'disabled', reasons: string[], resumesAt: string | null }
export interface KeyBudgetLimits {
  weeklyLimitUsd: string
  thirtyDayLimitUsd: string
  lifetimeLimitUsd: string
}
export interface KeyBudget extends KeyBudgetLimits {
  weeklyUsedUsd: string
  weeklyWindowExplicit: boolean
  weeklyResetsAt: string | null
  thirtyDayUsedUsd: string
  thirtyDayResetsAt: string | null
  lifetimeUsedUsd: string
  lifetimeStartedAt: string | null
}
export type BudgetPeriod = 'weekly' | 'thirtyDay' | 'lifetime' | 'all'
export interface ApiKey extends KeyBudget {
  availability: KeyAvailability
  id: string
  name: string
  label: string | null
  prefix: string
  enabled: boolean
  groups: AccountGroupRef[]
  providerKinds: string[]
  providerRequestProfileOverrides: ProviderProfiles
  maxConcurrency: number
  requestsPerMinute: number
  liveConcurrency: number | null
  today: {
    requests: number
    costUsd: string | null
    unknownCostCount: number
    pendingCount: number
    contributionCount: number
    hasMissingContributionCost: boolean
  } | null
  lastUsedAt: string | null
  createdAt: string
  updatedAt: string
}
export interface KeyPage {
  items: ApiKey[]
  page: number
  pageSize: number
  total: number
  asOf: string
}
export interface KeyWrite extends KeyBudgetLimits {
  name: string
  label: string | null
  groupIds: string[]
  maxConcurrency: number
  requestsPerMinute: number
}
export type KeyAction = 'enable' | 'disable' | 'delete' | 'reset-budget'
export interface KeyBatchChanges extends Partial<Omit<KeyWrite, 'name' | 'label'>> {
  enabled?: boolean
  providerRequestProfileOverrides?: Record<string, Record<string, unknown> | null>
  installationSeed?: string
}
export function batchUpdateApiKeys(data: KeyBatchChanges & { ids: string[], expectedUpdatedAt: Record<string, string> }, options: RequestOptions = {}) {
  return request<{ updated: number, configRevision: number }>({ url: '/api/admin/client-keys/batch-update', method: 'POST', data, ...options })
}
export function getApiKeys(params: {
  page: number, pageSize: number, groupId?: string, search?: string, enabled?: boolean, nearLimit?: boolean, availability?: KeyAvailability['kind'],
  sortBy?: 'name' | 'enabled' | 'createdAt' | 'lastUsedAt', sortDirection?: 'asc' | 'desc',
}, options: RequestOptions = {}) {
  return request<KeyPage>({ url: '/api/admin/client-keys', params, ...options })
}
export function getApiKey(id: string, options: RequestOptions = {}) {
  return request<ApiKey>({ url: '/api/admin/client-keys/detail', params: { id }, ...options })
}
export function revealApiKey(id: string, options: RequestOptions = {}) {
  return request<{ id: string, plaintextKey: string }>({ url: '/api/admin/client-keys/reveal', params: { id }, ...options })
}
export function createApiKey(data: KeyWrite & { customKey?: string, providerRequestProfileOverrides: ProviderProfiles }, options: RequestOptions = {}) {
  return request<{ id: string, prefix: string, plaintextKey: string }>({ url: '/api/admin/client-keys/create', method: 'POST', data, ...options })
}
export function updateApiKey(data: KeyWrite & { id: string, expectedUpdatedAt: string, providerRequestProfileOverrides: Record<string, Record<string, unknown> | null> }, options: RequestOptions = {}) {
  return request<{ id: string }>({ url: '/api/admin/client-keys/update', method: 'POST', data, ...options })
}
export function mutateApiKey(action: KeyAction, id: string, options: RequestOptions = {}, period: BudgetPeriod = 'weekly') {
  return request<{ id: string }>({
    url: `/api/admin/client-keys/${action}`, method: 'POST',
    data: action === 'reset-budget' ? { id, period } : { id }, ...options,
  })
}

export type KeyUsageMetric = 'costUsd' | 'tokens' | 'requests'
export type KeyStatisticsPeriod = '7d' | '30d'
export interface KeyUsageTotals {
  requests: number
  tokens: number | null
  costUsd: string | null
  hasMissingCost: boolean
  hasEstimatedCost: boolean
}
export interface KeyModelRow {
  model: string
  totals: KeyUsageTotals
  activeDays: number
  peakRequests: number
}
export interface KeyStatistics {
  budget: KeyBudget
  dates: string[]
  asOf: number
  totals: KeyUsageTotals
  modelCount: number
  series: { model: string | null, points: { date: string, value: string | null }[] }[]
  models?: { items: KeyModelRow[], total: number, page: number, pageSize: number }
}
export function getKeyStatistics(params: { id: string, period: KeyStatisticsPeriod, metric: KeyUsageMetric, asOf: number, includeModels?: boolean, pageSize?: number }, options: RequestOptions = {}) {
  return request<KeyStatistics>({ url: '/api/admin/client-keys/statistics', params, ...options })
}
export function getKeyModelTotals(params: { id: string, period: KeyStatisticsPeriod, asOf: number, page: number, pageSize: number, sortBy: KeyUsageMetric }, options: RequestOptions = {}) {
  return request<{ items: KeyModelRow[], total: number, page: number, pageSize: number }>({ url: '/api/admin/client-keys/statistics/models', params, ...options })
}
