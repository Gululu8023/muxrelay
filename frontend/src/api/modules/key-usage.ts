import type { RequestOptions } from '../request'
import type { ApiKey } from './keys'
import type { TokenObservations, UsageCacheWriteDetail } from './usage'
import request from '../request'

export interface AnalyticsMetadata {
  coverageStart: string | null
  coverageEnd: string | null
  generatedAt: string
  lagSeconds: number
  state: 'ready' | 'building' | 'lagging' | 'stale'
}
export interface KeyUsageConfig {
  name: string
  plaintextKey: string
  providerKinds: string[]
  claudePublicUrl: string
}
export interface KeyUsageMetrics {
  successRequests: number
  failedRequests: number
  incompleteRequests: number
  successRate: number | null
  requests: number
  inputTokens: number | null
  outputTokens: number | null
  cachedInputTokens: number | null
  cacheWriteInputTokens: number | null
  reasoningOutputTokens: number | null
  totalTokens: number | null
  tokenObservations: TokenObservations
  cachedTokenRate: number | null
  firstTextP50Ms: number | null
  firstTextP95Ms: number | null
  firstTextP99Ms: number | null
  firstTextCount: number
  tokensIncomplete: boolean
  costUsd: string | null
  costIncomplete: boolean
}
export type KeyUsageBudget = Pick<ApiKey, 'availability' | 'liveConcurrency' | 'enabled' | 'name' | 'prefix' | 'providerKinds' | 'maxConcurrency' | 'requestsPerMinute' | 'dailyLimitUsd' | 'dailyUsedUsd' | 'dailyResetsAt' | 'dailyWindowExplicit' | 'weeklyWindowExplicit' | 'weeklyLimitUsd' | 'weeklyUsedUsd' | 'weeklyResetsAt'>
export type KeyHealthStatus = 'future' | 'no_data' | 'unavailable' | 'unstable' | 'low_sample' | 'stable'
interface KeyHealthCounts {
  successRequests: number
  failedRequests: number
  cancelledRequests: number
  incompleteRequests: number
  callerErrorRequests: number
}
export interface KeyUsageOverview {
  analytics: AnalyticsMetadata
  asOf: string
  startTime: string
  endTime: string
  key: KeyUsageBudget
  summary: KeyUsageMetrics
  trend: (KeyUsageMetrics & { time: string, bucketSeconds: number, label: string })[]
  healthTimeline: KeyHealthCounts & {
    status: KeyHealthStatus
    points: (KeyHealthCounts & { bucketStart: string, time: string, status: KeyHealthStatus })[]
  }
}
export type KeyUsageRecordKind = 'success' | 'error' | 'all'
export type KeyTokenField = 'inputTokens' | 'outputTokens' | 'cachedInputTokens' | 'cacheWriteInputTokens' | 'reasoningOutputTokens' | 'imageInputTokens' | 'imageOutputTokens' | 'totalTokens'
export interface KeyUsageRecord {
  failureReason: 'interrupted' | 'budget' | 'policy' | 'rate_limit' | 'invalid_request' | 'timeout' | 'unavailable' | null
  provider: string | null
  id: string
  createdAt: string
  completedAt: string | null
  model: string | null
  route: string | null
  reasoningEffort: string | null
  thinkingMode: string | null
  thinkingBudgetTokens: number | null
  reasoningObserved: boolean | null
  clientTransport: string | null
  upstreamTransport: string | null
  tokenDetails: Record<KeyTokenField, number | null> | null
  ordinaryInputTokens?: number | null
  cacheWriteDetails: UsageCacheWriteDetail[]
  costAmount: string | null
  costCurrency: string | null
  costSource: string
  latencyMs: number | null
  firstTokenLatencyMs: number | null
  latencyDetails: { firstEventMs: number | null, firstReasoningMs: number | null, firstTextMs?: number | null }
  clientIp: string | null
  userAgent: string | null
  status: 'success' | 'error' | 'incomplete' | 'cancelled' | 'running' | 'unknown'
  statusCode: number | null
}
export type KeyUsageRecordSummary = Pick<KeyUsageRecord, 'failureReason' | 'provider' | 'id' | 'createdAt' | 'completedAt' | 'model' | 'status' | 'statusCode' | 'costAmount' | 'costCurrency' | 'costSource' | 'firstTokenLatencyMs' | 'latencyMs'> & { totalTokens: number | null, firstTextLatencyMs: number | null }
export interface KeyUsagePage {
  items: KeyUsageRecordSummary[]
  currentPage: number
  pageSize: number
  total: number
}
export interface KeyUsageQuery {
  period: 'today' | '7d' | '30d'
  asOf: number
  model?: string
}
export function getKeyUsageOverview(params: KeyUsageQuery, options: RequestOptions = {}) {
  return request<KeyUsageOverview>({ url: '/api/key-usage/overview', params, ...options })
}
export function getKeyUsageConfig(options: RequestOptions = {}) {
  return request<KeyUsageConfig>({ url: '/api/key-usage/config', ...options })
}
export function getKeyUsageRecords(params: KeyUsageQuery & { kind: KeyUsageRecordKind, currentPage: number, pageSize: number }, options: RequestOptions = {}) {
  return request<KeyUsagePage>({ url: '/api/key-usage/records', params, ...options })
}
export function getKeyUsageRecord(params: Omit<KeyUsageQuery, 'model'> & { id: string }, options: RequestOptions = {}) {
  return request<KeyUsageRecord>({ url: '/api/key-usage/records/detail', params, ...options })
}
export function getKeyUsageVersion(options: RequestOptions = {}) {
  return request<{ version: string, gitSha: string }>({ url: '/api/key-usage/version', ...options })
}
