import type { RequestOptions } from '../request'
import type { AnalyticsMetadata } from './analytics'
import { API_BASE_URL } from '../constants'
import request from '../request'

export interface UsageTokenDetails {
  inputTokens: number | null
  outputTokens: number | null
  cachedInputTokens: number | null
  cacheWriteInputTokens: number | null
  reasoningOutputTokens: number | null
  imageInputTokens: number | null
  imageOutputTokens: number | null
  totalTokens: number | null
  inputTokensDisplay: string
  outputTokensDisplay: string
  cachedInputTokensDisplay: string
  cacheWriteInputTokensDisplay: string
  reasoningOutputTokensDisplay: string
  imageInputTokensDisplay: string
  imageOutputTokensDisplay: string
  totalTokensDisplay: string
}

export interface UsageCacheWriteDetail {
  ttlSeconds: number
  inputTokens: number
}

export interface UsageCost {
  currency: string
  estimatedAmount: string
}

export interface UsageCostCoverage {
  known: number
  partial: number
  unknown: number
  notBillable: number
}

export interface UsageBilling {
  longContextBillingApplied: boolean | null
  recorded?: UsageRecordMetadata
  image?: {
    inputAmountDisplay: string
    cacheReadAmountDisplay: string
    inputPriceDisplay: string
    cacheReadPriceDisplay: string
  }
  inputAmountDisplay: string
  outputAmountDisplay: string
  cacheReadAmountDisplay: string
  cacheWriteAmountDisplay: string
  standardAmountDisplay: string
  totalAmountDisplay: string
  inputPriceDisplay: string
  outputPriceDisplay: string
  cacheReadPriceDisplay: string
  cacheWritePriceDisplay: string
  serviceTierDisplay: string
  multiplierDisplay: string
}

export interface UsageLatencyDetails {
  upstreamHeadersMs?: number
  upstreamResponseMs?: number
  upstreamApiOverheadMs?: number
  upstreamEngineMs?: number
  admissionDecisionMs?: number
  accountSelectionWaitMs?: number
  capacityUsedSlots?: number
  capacityTotalSlots?: number
  transportDecisionWaitMs?: number
  wsConnectMs?: number
  firstEventMs?: number
  firstReasoningMs?: number
  firstTextMs?: number
  openaiProcessingMs?: number
}

// Provider 私有观测字段；Core 字段由顶层 UsageRecord 提供，不再复制进 metadata。
export interface UsageRecordMetadata {
  [key: string]: unknown
}

export type UsageRecordStatus = 'success' | 'failed' | 'error' | 'all' | '4xx' | '429' | '5xx' | 'incomplete' | 'cancelled' | 'running' | 'abnormal'
export type UsageSort = 'time' | 'tokens' | 'cacheHitRate' | 'firstToken' | 'firstText' | 'latency' | 'cost'

export type UsageErrorOrigin = 'proxy' | 'upstream' | 'connection' | 'unknown'

export interface UsageErrorFacts {
  errorOrigin: UsageErrorOrigin
  errorCode: string | null
  errorKind: string | null
  websocketCloseCode: number | null
  continuationUnavailableReason: string | null
  upstreamConnectionExitReason: string | null
  recovered: boolean
}

export interface UsageListRecord extends UsageErrorFacts {
  aboveCostP95: boolean | null
  attemptCount: number
  clientApiKeyId: string
  costSource: string
  costAmount: string | null
  costCurrency: string | null
  logicalOutcome: string
  clientStatusCode: number | null
  upstreamStatusCode: number | null
  errorMessage: string | null
  clientApiKeyName: string | null
  id: string
  provider: string | null
  authenticationKind: string | null
  accountId: string | null
  accountEmail: string | null
  accountName: string | null
  accountNotes: string | null
  accountPlanType: string | null
  accountPlanTypeDisplay: string | null
  route: string
  model: string | null
  requestedModel: string | null
  upstreamModel: string | null
  serviceTier: string | null
  clientTransport: string
  upstreamTransport: string | null
  reasoningEffort: string | null
  thinkingMode: string | null
  speed: string | null
  thinkingBudgetTokens: number | null
  reasoningObserved: boolean | null
  reasoningPreset: string | null
  subagentKind: string | null
  compact: boolean
  ordinaryInputTokens?: number | null
  cacheWriteDetails: UsageCacheWriteDetail[]
  tokenDetails: UsageTokenDetails
  billing: UsageBilling | null
  latencyDetails: UsageLatencyDetails
  firstTokenLatencyMs: number | null
  latencyMs: number | null
  completedAt: string | null
  createdAt: string
  createdAtDisplay: string
  clientIp: string | null
  userAgent: string | null
}

export interface UsageRecord extends UsageErrorFacts {
  routingScope: string
  routingGroupRefs: string[]
  routingGroupNamesSnapshot: string[]
  upstreamError: {
    code: string | null
    errorType: string | null
    message: string | null
    param: string | null
    closeReason: string | null
    lastEventType: string | null
  } | null
  retryAfterMs: number | null
  id: string
  requestId: string
  clientApiKeyId: string | null
  kind: string
  provider: string | null
  authenticationKind: string | null
  accountId: string | null
  accountEmail: string | null
  accountName: string | null
  route: string
  model: string | null
  requestedModel: string | null
  upstreamModel: string | null
  serviceTier: string | null
  statusCode: number | null
  clientTransport: string
  upstreamTransport: string | null
  upstreamSendState: string
  protocol: string
  httpVersion: string | null
  clientStatusCode: number | null
  upstreamStatusCode: number | null
  websocketPool: { kind: string } | null
  imageGenerationRequested: boolean
  imageGenerationSucceeded: boolean | null
  latencyDetails: UsageLatencyDetails | null
  attemptIndex: number | null
  attemptCount: number
  responseId: string | null
  upstreamRequestId: string | null
  latencyMs: number | null
  inputTokens: number | null
  outputTokens: number | null
  cachedInputTokens: number | null
  cacheWriteInputTokens: number | null
  reasoningOutputTokens: number | null
  imageInputTokens: number | null
  imageOutputTokens: number | null
  message: string
  metadata: UsageRecordMetadata
  completedAt: string | null
  createdAt: string
  createdAtDisplay: string
  clientIp: string | null
  userAgent: string | null
  reasoningEffort: string | null
  thinkingMode: string | null
  speed: string | null
  thinkingBudgetTokens: number | null
  reasoningObserved: boolean | null
  reasoningPreset: string | null
  compact: boolean | null
  requestKind: string | null
  subagentKind: string | null
  ordinaryInputTokens?: number | null
  cacheWriteDetails: UsageCacheWriteDetail[]
  tokenDetails: UsageTokenDetails
  billing: UsageBilling | null
  costs: UsageCost[]
  costCoverage: UsageCostCoverage
  firstTokenLatencyMs: number | null
  latencyMsDisplay: string
  logicalOutcome: string
}

export interface UsageAttempt {
  id: string
  attemptIndex: number
  trigger: string
  provider: string
  model: string | null
  transport: string
  sendState: string
  outcome: string
  downstreamCommitted: boolean | null
  statusCode: number | null
  providerErrorCode: string | null
  failureClass: string | null
  costEstimateStatus: string
  estimatedCostAmount: string | null
  estimatedCostCurrency: string | null
  inputTokens: number | null
  outputTokens: number | null
  cachedInputTokens: number | null
  totalTokens: number | null
  firstTokenMs: number | null
  latencyMs: number | null
  credentialName: string | null
  accountId: string | null
  accountName: string | null
  accountEmail: string | null
  authenticationKind: string | null
  startedAt: string
  completedAt: string | null
}

export type UsageOutboundContext = { kind: 'direct' } | { kind: 'proxy', endpoint: string }

export interface UsageBudgetWindowContext {
  limitUsd: string
  usedUsd: string | null
  windowStart: string | null
  windowEnd: string | null
  explicit: boolean | null
}

export interface UsageAdmissionContext {
  observedAt: string
  keyQueueWaitMs: number
  gatewayPreparationMs: number | null
  budget: {
    daily?: UsageBudgetWindowContext
    weekly: UsageBudgetWindowContext
    thirtyDay?: UsageBudgetWindowContext
    lifetime?: UsageBudgetWindowContext
  } | null
}

export interface UsageAttemptContext {
  outbound: UsageOutboundContext | null
  accountSelectionMs: number | null
  accountQueueWaitMs: number | null
}

/** 请求时保存的观测；旧记录缺失时不能以当前资源状态补齐。 */
export interface UsageExecutionContext {
  configRevision: number | null
  admission: UsageAdmissionContext | null
  attempts: Record<string, UsageAttemptContext>
}

export type UsageRecordDetail = UsageRecord & {
  executionContext?: UsageExecutionContext
  attempts: UsageAttempt[]
  /** 尝试列表是否完整；best-effort 下恒为 false。 */
  attemptsComplete: boolean
}

export interface UsageRecordsResponse {
  items: UsageListRecord[]
  currentPage: number
  pageSize: number
  total: number
}

export interface UsageOverviewHealthPoint {
  featureCounts: Record<string, number>
  bucket: string
  label: string
  totalRequests: number
  successRequests: number
  failedRequests: number
  cancelledRequests: number
  incompleteRequests: number
  callerErrorRequests: number
  errorRate: number | null
}

export interface UsageOverviewHealth {
  featureCounts: Record<string, number>
  totalRequests: number
  successRequests: number
  failedRequests: number
  cancelledRequests: number
  incompleteRequests: number
  callerErrorRequests: number
  successRate: number | null
  completionRate: number
  points: UsageOverviewHealthPoint[]
}

export interface UsageOverviewLoad {
  averageConcurrency: number
  peakConcurrency: number
  admissionDecisionP95Ms: number | null
  accountSelectionWaitP95Ms: number | null
}

export interface UsageOverviewPerformanceMetrics {
  latencyP50Ms: number | null
  latencyP95Ms: number | null
  latencyP99Ms: number | null
  firstTokenP50Ms: number | null
  firstTokenP95Ms: number | null
  firstTokenP99Ms: number | null
  firstTextP50Ms: number | null
  firstTextP95Ms: number | null
  firstTextP99Ms: number | null
  firstTextCount: number
  outputThroughputP10: number | null
  outputThroughputP50: number | null
  outputThroughputP90: number | null
  load: UsageOverviewLoad
}

export interface UsageOverviewPerformancePoint extends UsageOverviewPerformanceMetrics {
  bucket: string
  label: string
}

export interface UsageOverviewPerformance extends UsageOverviewPerformanceMetrics {
  points: UsageOverviewPerformancePoint[]
}

export interface TokenObservations { input: number, output: number, cachedInput: number, cacheWriteInput: number, reasoningOutput: number, total: number }

export interface UsageOverviewCostPoint {
  tokenObservations: TokenObservations
  bucket: string
  label: string
  inputTokens: number
  outputTokens: number
  cachedInputTokens: number
  cacheWriteInputTokens: number
  reasoningOutputTokens: number
  totalTokens: number
  estimatedCost: string | null
  standardCost: string | null
  noCacheCost: string | null
  cacheSavings: string | null
  cachedTokenRate: number | null
  cacheHitRequestRate: number | null
}

export interface UsageOverviewCost {
  tokenObservations: TokenObservations
  costs: UsageCost[]
  estimatedCost: string | null
  standardCost: string | null
  noCacheCost: string | null
  cacheSavings: string | null
  tierPremium: string | null
  costPerRequest: string | null
  costPerSuccessfulRequest: string | null
  tokensPerRequest: number
  cachedTokenRate: number | null
  cacheHitRequestRate: number | null
  inputTokens: number
  outputTokens: number
  cachedInputTokens: number
  cacheWriteInputTokens: number
  reasoningOutputTokens: number
  totalTokens: number
  points: UsageOverviewCostPoint[]
  coverage: UsageCostCoverage
}

export interface UsageErrorReason { source: UsageErrorOrigin, code: string, count: number, accounts: number, keys: number, trend: number[] }

export interface UsageInsightsOverviewResponse {
  errorReasons: UsageErrorReason[]
  comparison: { requestsPercent: number | null, tokensPercent: number | null, costPercent: number | null, successPoints: number | null, firstTokenPercent: number | null, firstTextPercent: number | null, cachePoints: number | null } | null
  rangeStart: string
  rangeEnd: string
  analytics: AnalyticsMetadata
  granularity: string
  health: UsageOverviewHealth
  performance: UsageOverviewPerformance
  cost: UsageOverviewCost
}

export type UsagePerformanceMetric = 'latency' | 'firstToken' | 'firstText' | 'throughput' | 'load'
export type UsageCostMetric = 'cost' | 'savings' | 'cache'

export interface UsageMetricSeries<S, P = S> {
  summary: S
  points: { bucket: string, label: string, requestCount: number, value: P }[]
}

interface UsageLatencyPercentiles {
  p50Ms: number | null
  p95Ms: number | null
  p99Ms: number | null
}

type UsageCostSummary = Pick<UsageOverviewCost, 'estimatedCost' | 'cacheSavings' | 'tierPremium' | 'costPerSuccessfulRequest' | 'coverage'> & { cacheSavingsRequestCount: number }

interface UsageMetricData {
  health: UsageOverviewHealth
  latency: UsageMetricSeries<UsageLatencyPercentiles>
  firstToken: UsageMetricSeries<UsageLatencyPercentiles>
  firstText: UsageMetricSeries<UsageLatencyPercentiles>
  throughput: UsageMetricSeries<{ p10: number | null, p50: number | null, p90: number | null }>
  load: UsageMetricSeries<UsageOverviewLoad>
  cost: UsageMetricSeries<UsageCostSummary, { estimatedCost: string | null, noCacheCost: string | null }>
  savings: UsageMetricSeries<UsageCostSummary, string | null>
  cache: UsageMetricSeries<UsageCostSummary, { inputTokens: number, cachedTokenRate: number | null, cacheHitRequestRate: number | null }>
}

export type UsageMetricResponse<M extends keyof UsageMetricData> = {
  [K in M]: { analytics: AnalyticsMetadata, granularity: string, metric: K, data: UsageMetricData[K] }
}[M]

export type UsageDiagnosticSort = 'name' | 'requestCount' | 'errorCount' | 'firstToken' | 'firstText' | 'latencyP95' | 'retryCount' | 'cost'

export interface UsageDiagnosticItem {
  providers: string[]
  costShare: number | null
  averageFirstTokenMs: number | null
  averageFirstTextMs: number | null
  firstTextP95Ms: number | null
  firstTextCount: number
  key: string
  name: string
  authenticationKind: string | null
  accountPlanType: string | null
  accountPlanTypeDisplay: string | null
  requestCount: number
  successCount: number
  errorCount: number
  errorRate: number | null
  requestShare: number
  averageLatencyMs: number | null
  latencyP95Ms: number | null
  firstTokenP95Ms: number | null
  nonCompletionCount: number
  nonCompletionRate: number
  retryCount: number
  retryRate: number
  estimatedCost: string | null
  attemptCount: number
  totalTokens: number
}

export interface UsageDiagnosticsResponse {
  totalGroups: number
  currentPage: number
  pageSize: number
  totalRequestCount: number
  totalEstimatedCost: string | null
  analytics: AnalyticsMetadata
  dimension: string
  items: UsageDiagnosticItem[]
}

// 请求参数类型：仅定义 API 边界的形状，调用方不依赖显式声明。
export interface UsageRangeQuery {
  startTime?: string
  endTime?: string
  period?: 'today' | 'yesterday' | 'week'
  asOf?: number
  provider?: string
}

interface PageQuery {
  currentPage: number
  pageSize: number
}

export type UsagePageQuery = UsageRangeQuery & PageQuery & {
  endpoint?: string
  requestId?: string
  search?: string
  accountId?: string
  clientApiKeyId?: string
  transport?: string
  retried?: boolean
  sort?: UsageSort
  direction?: 'asc' | 'desc'
  clientApiKeyName?: string
  accountSearch?: string
  model?: string
  status?: UsageRecordStatus
  errorCode?: string
  httpClass?: number
  errorOrigin?: UsageErrorOrigin
}

interface UsageDetailQuery {
  id: string
}

type UsageDiagnosticsQuery = UsageRangeQuery & { dimension: string, currentPage?: number, pageSize?: number, sort?: UsageDiagnosticSort, direction?: 'asc' | 'desc', model?: string, statusCode?: number }

type DiagnosticsDownloadParams = { requestId: string } | { errorId: string }

export function getUsageRecords(data: UsagePageQuery, options: RequestOptions = {}) {
  return request<UsageRecordsResponse>({
    url: '/api/admin/usage/records',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getUsageRecordDetail(data: UsageDetailQuery, options: RequestOptions = {}) {
  return request<UsageRecordDetail>({
    url: '/api/admin/usage/records/detail',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getUsageRecordInsightsOverview(data: UsageRangeQuery & { includeConcurrency?: boolean }, options: RequestOptions = {}) {
  return request<UsageInsightsOverviewResponse>({
    url: '/api/admin/usage/insights/overview',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getUsageRecordInsightsDiagnostics(data: UsageDiagnosticsQuery, options: RequestOptions = {}) {
  return request<UsageDiagnosticsResponse>({
    url: '/api/admin/usage/insights/diagnostics',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getUsageHealth(data: UsageRangeQuery, options: RequestOptions = {}) {
  return request<UsageMetricResponse<'health'>>({
    url: '/api/admin/usage/insights/health',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getUsagePerformance<M extends UsagePerformanceMetric>(data: UsageRangeQuery & { metric: M }, options: RequestOptions = {}) {
  return request<UsageMetricResponse<M>>({
    url: '/api/admin/usage/insights/performance',
    method: 'GET',
    params: data,
    ...options,
  })
}

export function getUsageCost<M extends UsageCostMetric>(data: UsageRangeQuery & { metric: M }, options: RequestOptions = {}) {
  return request<UsageMetricResponse<M>>({
    url: '/api/admin/usage/insights/cost',
    method: 'GET',
    params: data,
    ...options,
  })
}

/**
 * 运维错误：没有对应模型请求记录的错误（HTTP 入口鉴权 / 解码失败、执行会话前的拒绝、后台任务与内部失败）。
 * 只声明界面使用的字段；其余诊断字段保留在响应中，不在此补造。
 */
export interface OpsErrorRecord {
  id: string
  requestId: string | null
  clientApiKeyName: string | null
  operation: string
  route: string
  provider: string | null
  accountName: string | null
  accountEmail: string | null
  model: string | null
  clientStatusCode: number | null
  upstreamStatusCode: number | null
  failureClass: string
  providerErrorCode: string | null
  message: string
  errorDetails: string | null
  clientIp: string | null
  userAgent: string | null
  latencyMs: number | null
  metadata: { source: string, component: string }
  createdAt: string
}
export function getOpsErrors(data: UsageRangeQuery & PageQuery & { search?: string }, options: RequestOptions = {}) {
  return request<{ items: OpsErrorRecord[], currentPage: number, pageSize: number, total: number }>({ url: '/api/admin/operations/errors', method: 'GET', params: data, ...options })
}

export function getDiagnosticsDownloadUrl(data: DiagnosticsDownloadParams) {
  return `${API_BASE_URL}/api/admin/diagnostics/export?${new URLSearchParams(data)}`
}

export function getUsageClearBoundary(options: RequestOptions = {}) { return request<{ before: string }>({ url: '/api/admin/usage/records/clear', method: 'GET', ...options }) }
export function clearUsageRecords(before: string, options: RequestOptions = {}) { return request<{ deleted: number }>({ url: '/api/admin/usage/records/clear', method: 'POST', data: { before }, ...options }) }
