import type { RequestOptions } from '../request'
import type { AnalyticsMetadata } from './analytics'
import type { UsageRangeQuery } from './usage'
import request from '../request'

export type DashboardHealthStatus
  = 'future' | 'no_data' | 'unavailable' | 'unstable' | 'low_sample' | 'stable'

export interface DashboardHealthTimelinePoint {
  bucketStart: string
  time: string
  status: DashboardHealthStatus
  reliabilityDisplay: string
  successRequests: number
  failedRequests: number
  cancelledRequests: number
  incompleteRequests: number
  callerErrorRequests: number
}

export interface DashboardHealthTimeline {
  title: string
  description: string
  reliabilityDisplay: string
  status: DashboardHealthStatus
  successRequests: number
  failedRequests: number
  cancelledRequests: number
  incompleteRequests: number
  callerErrorRequests: number
  points: DashboardHealthTimelinePoint[]
}

export interface DashboardWireProfile {
  provider: string
  product: string
  version: string
  build?: string
  target: {
    osType: string
    osVersion: string
    arch: string
    terminal: string
  }
  userAgent: string
  attributes: Array<{ key: string, value: string }>
  verifiedAt?: string
  verifiedAtDisplay?: string
  release?: {
    status: 'unchecked' | 'aligned' | 'review_required' | 'check_failed'
    checkedAt?: string
    checkedAtDisplay?: string
    latestVersion?: string
    latestBuild?: string
    error?: string
  }
}

export interface DashboardPoolSummary {
  total: number
  normal: number
  quotaPaused: number
  quotaExhausted: number
  rateLimited: number
  disabled: number
  error: number
}

export interface DashboardCapacityInfo {
  maxConcurrentPerAccount: number
  totalSlots: number | null
  usedSlots: number | null
  availableSlots: number | null
}

export interface DashboardPoolAccount { id: string, name: string, provider: string, status: 'normal' | 'quota_paused' | 'quota_exhausted' | 'rate_limited' | 'disabled' | 'error' }

export interface DashboardRuntimeResponse {
  currentRates: { requestsPerMinute: number, tokensPerMinute: number | null }
  poolAccounts: DashboardPoolAccount[]
  asOf: string
  asOfDisplay: string
  healthTimeline: DashboardHealthTimeline
  wireProfiles: DashboardWireProfile[]
  poolSummary: DashboardPoolSummary
  capacityInfo: DashboardCapacityInfo
  rotationStrategy: string
}

export interface DashboardModelRank {
  model: string
  providers: string[]
  requestCount: number
  requestShare: number
  totalTokens: number
  estimatedCost: string | null
}
export function getDashboardModels(data: UsageRangeQuery, options: RequestOptions = {}) {
  return request<{ items: DashboardModelRank[], totalRequestCount: number, analytics: AnalyticsMetadata }>({ url: '/api/admin/dashboard/models', params: data, ...options })
}

export function getDashboardRuntime(data: UsageRangeQuery, options: RequestOptions = {}) {
  return request<DashboardRuntimeResponse>({ url: '/api/admin/dashboard/runtime', params: data, ...options })
}
export function getDashboardWireProfiles(options: RequestOptions = {}) {
  return request<Pick<DashboardRuntimeResponse, 'wireProfiles'>>({ url: '/api/admin/dashboard/wire-profiles', ...options })
}
