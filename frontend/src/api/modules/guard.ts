import request from '../request'
import type { RequestOptions } from '../request'

export interface PromptGuardConfig {
  enabled: boolean
  mode: 'observe' | 'enforce'
  localAction: 'warn' | 'block'
  threshold: number
  strictThreshold: number
  strictTerminalEnabled: boolean
  reviewEnabled: boolean
  reviewFailClosed: boolean
  reviewMaxConcurrent: number
  reviewRequestMode: 'chat_completions' | 'moderations'
  moderationThresholds: Record<string, number>
  scope: 'local_candidates' | 'all'
  reviewUrl: string
  reviewModel: string
  reviewApiKey?: string
  hasApiKey: boolean
  apiKeyCount: number
  state: 'disabled' | 'ready' | 'candidate_review_unavailable'
  timeoutSeconds: number
  confidenceThresholdBps: number
  maxTextChars: number
  disabledRules: string[]
  conversationLockEnabled: boolean
  conversationLockTtlHours: number
  learningEnabled: boolean
  learningModel: string
}

export interface GuardSettings { configRevision: number, config: PromptGuardConfig, retentionDays: number }
export type GuardAction = 'disabled' | 'allow' | 'warn' | 'block' | 'coverage_error' | 'unavailable' | 'cancelled'
export interface GuardHit {
  ruleId: string
  category: string
  origin: string
  source: string
  representation: string
  weight: number
  effectiveWeight: number
  signalOnly: boolean
  observationOnly: boolean
}
export interface GuardAssessment {
  policyVersion: string
  rulesVersion: string
  normalizationVersion: string
  mode: 'observe' | 'enforce'
  action: GuardAction
  wouldAction: GuardAction
  rawScore: number
  signalScore: number
  auditScore: number
  decisionScore: number
  categories: { category: string, rawScore: number, decisionScore: number, observationOnly: boolean }[]
  hits: GuardHit[]
  omittedHits: number
  coverage: 'complete' | 'text_only' | 'incomplete'
  reasonCode: string | null
  review: null | { result: string, confidenceBps: number | null, thresholdBps: number, evaluatedCategories: string[], inputChars: number, selectedBlocks: number, omittedBlocks: number, omittedChars: number, projection: string, redacted: boolean, requestMode: string, categoryScores: Record<string, number> }
  localMs: number
  totalMs: number
  evaluationCount: number
  reuseCount: number
  terminal: boolean
  upstreamPolicy: { code: string, recorded: boolean, lockApplied: boolean } | null
}
export interface GuardRecord {
  requestId: string
  startedAt: string
  startedAtDisplay: string | null
  clientKeyId: string
  /** Key 的当前名称；Key 已删除时为 null，界面回退显示 ID */
  clientKeyName: string | null
  protocol: string | null
  model: string | null
  outcome: string
  assessment: GuardAssessment | null
  workflow: GuardWorkflow
}
export type GuardDispositionAction = 'keep' | 'release' | 'resolve' | 'reopen'
export interface GuardWorkflow {
  eventRequestId: string
  followupCount: number
  needsReview: boolean
  status: 'not_required' | 'pending' | 'processed'
  revision: number
  conclusion: GuardDispositionAction | null
  reason: string | null
  actor: string | null
  handledAt: string | null
  restriction: null | { status: 'active' | 'released' | 'expired' | 'superseded', scope: 'session' | 'prompt' | 'session_and_prompt', reasonCode: string, lockedAt: string, expiresAt: string, lockId: number | null, revision: number | null }
}
export interface GuardDispositionTarget { requestId: string, revision: number, lockId?: number | null, lockRevision?: number | null }
export interface GuardDispositionHistory { revision: number, conclusion: GuardDispositionAction, reason: string, actor: string, handledAt: string }
export const disposeGuardRecords = (data: { targets: GuardDispositionTarget[], action: GuardDispositionAction, reason: string }, options: RequestOptions = {}) => request<{ processed: boolean }>({ url: '/api/admin/prompt-guard/records/disposition', method: 'POST', data, ...options })
export const getGuardDispositionHistory = (id: string, options: RequestOptions = {}) => request<GuardDispositionHistory[]>({ url: '/api/admin/prompt-guard/records/' + encodeURIComponent(id) + '/history', ...options })
export type GuardListRecord = Omit<GuardRecord, 'assessment' | 'workflow'> & { workflow: Pick<GuardWorkflow, 'eventRequestId' | 'followupCount' | 'needsReview' | 'status' | 'revision' | 'restriction'>, assessment: Pick<GuardAssessment, 'action' | 'wouldAction' | 'mode' | 'decisionScore' | 'coverage' | 'totalMs' | 'upstreamPolicy' | 'reasonCode'> & { categoryNames: string[] } | null }
export interface GuardPage {
  hourly: { start: string, allowed: number, warned: number, blocked: number, other: number }[]
  categories: { category: string, count: number }[]
  recordingHealth: { queuedItems: number, queuedBytes: number, droppedTotal: number, writeFailureTotal: number, persistedTotal: number } | null
  items: GuardListRecord[]
  summary: { total: number, recorded: number, missing: number, pending: number, activeRestrictions: number, allowed: number, blocked: number, warned: number, contentRejected: number, refusals: number, averageLocalMs: number | null, unavailable: number, coverageError: number, observed: number, observedHits: number, averageReviewMs: number | null, reviewFailures: number, cancelled: number, disabled: number, upstreamRejected: number, cyberPolicy: number }
  page: number
  pageSize: number
}
export interface GuardQuery {
  includeCharts?: boolean
  /** 只列原始处置事件，涵盖整个保留期 */
  eventsOnly?: boolean
  ruleId?: string
  start: string
  end: string
  page: number
  pageSize: number
  requestId?: string
  protocol?: string
  action?: string
  processingStatus?: 'pending' | 'processed'
  /** `any` 或具体上游拒绝码；省略时不筛选 */
  upstreamPolicy?: string
  clientKeyId?: string
  model?: string
  mode?: string
  category?: string
  policyVersion?: string
  reviewResult?: string
  minScore?: number
  maxScore?: number
  origin?: string
  /** 处置队列让仍生效的限制排在最前 */
  sort?: 'restricted_first'
  /** 只返回限制仍生效的原始事件 */
  restriction?: 'active'
}
export interface GuardPolicy {
  rulesRevision: number
  policyVersion: string
  rulesVersion: string
  normalizationVersion: string
  candidateThreshold: number
  localTerminationEnabled: boolean
  executingCategories: string[]
  observingCategories: string[]
  rules: { id: string, name?: string, summary?: string, category: string, pattern: string, weight: number, signalOnly: boolean, observationOnly: boolean, localTermination: boolean, sources: string[], intentRequired: boolean, enabled: boolean, source: 'builtin' | 'custom', allPatterns: string[], anyPatterns: string[], excludePatterns: string[], authorizationExcludePatterns: string[] }[]
}
export interface GuardRule {
  id: string
  /** 管理员填写的显示名称，不随界面语言翻译；空字符串表示未填写 */
  name: string
  summary: string
  pattern: string
  category: string
  weight: number
  strict: boolean
  signalOnly: boolean
  allPatterns: string[]
  anyPatterns: string[]
  excludePatterns: string[]
}
export interface GuardCandidate {
  id: number
  revision: number
  status: 'pending' | 'published' | 'dismissed' | 'disabled'
  source: string
  protocol: string
  evidenceCount: number
  evidence: string | null
  evidenceQuality: string
  rule: GuardRule | null
  rationale: string
  lastSeenAt: string
}
export interface GuardListQuery { page: number, pageSize: number, protocol?: string, status?: string, ruleId?: string }
export type GuardCandidateSummary = Omit<GuardCandidate, 'evidence' | 'rationale' | 'rule'> & { rationalePreview: string, rule: Pick<GuardRule, 'id' | 'name' | 'category' | 'weight'> | null }
export interface GuardCandidatePage { items: GuardCandidateSummary[], total: number, page: number, pageSize: number }
export interface GuardProfiles {
  /** 规则拦截不含被既有限制拦下的后续请求；策略拒绝只含 cyber_policy 与 content_policy_violation，模型拒答单列 */
  items: { key: string, client_key_name: string | null, protocol: string, requests: number, rule_blocked: number, restriction_blocked: number, warned: number, policy_rejections: number, refusals: number, maximum_score: number | null, last_triggered_at: string | null, last_triggered_at_display: string | null }[]
  total: number
  page: number
  pageSize: number
  windowDays: number
  observedAt: string
}
export interface GuardLocks {
  items: { id: number, revision: number, review_revision: number, client_key_id: string, client_key_name: string | null, protocol: string, request_id: string, scope: 'session' | 'prompt' | 'session_and_prompt', code: string, record_available: boolean, locked_at: string | null, expires_at: string, expires_at_display: string | null }[]
  total: number
  page: number
  pageSize: number
}
export function evaluateGuard(data: { text: string, origin: string }, options: RequestOptions = {}) {
  return request<GuardAssessment>({
    url: '/api/admin/prompt-guard/evaluate',
    method: 'POST',
    data,
    ...options,
  })
}
export const getGuardCandidates = (params: GuardListQuery, options: RequestOptions = {}) => request<GuardCandidatePage>({ url: '/api/admin/prompt-guard/candidates', params, ...options })
export const saveGuardCandidate = (data: { id: number, revision: number, rule: GuardRule, rationale: string }, options: RequestOptions = {}) => request<GuardCandidate>({ url: '/api/admin/prompt-guard/candidates/save', method: 'POST', data, ...options })
/** 已发布规则只改名称和说明；后端在同一事务内完成停用、更新与重新发布 */
export const updateGuardRuleMetadata = (data: { id: number, revision: number, name: string, summary: string }, options: RequestOptions = {}) => request<GuardCandidate>({ url: '/api/admin/prompt-guard/candidates/metadata', method: 'POST', data, ...options })
export const actOnGuardCandidate = (data: { id: number, revision: number, action: string }, options: RequestOptions = {}) => request<GuardCandidate>({ url: '/api/admin/prompt-guard/candidates/action', method: 'POST', data, ...options })
export interface GuardRuleStats { items: { ruleId: string, hits: number, blocked: number, observed: number }[], windowHours: number, observedAt: string }
export const getGuardRuleStats = (params: { protocol?: string }, options: RequestOptions = {}) => request<GuardRuleStats>({ url: '/api/admin/prompt-guard/rules/stats', params, ...options })
export const getGuardProfiles = (params: GuardListQuery, options: RequestOptions = {}) => request<GuardProfiles>({ url: '/api/admin/prompt-guard/profiles', params, ...options })
export const getGuardLocks = (params: GuardListQuery, options: RequestOptions = {}) => request<GuardLocks>({ url: '/api/admin/prompt-guard/locks', params, ...options })
export const releaseGuardLock = (data: { id: number, revision: number, request_id: string, review_revision: number, reason: string }, options: RequestOptions = {}) => request<{ released: boolean }>({ url: '/api/admin/prompt-guard/locks/release', method: 'POST', data, ...options })
export const getGuardSettings = (options: RequestOptions = {}) => request<GuardSettings>({ url: '/api/admin/prompt-guard/settings', ...options })
export const saveGuardSettings = (data: Pick<GuardSettings, 'configRevision' | 'config'>, options: RequestOptions = {}) => request<GuardSettings>({ url: '/api/admin/prompt-guard/settings/update', method: 'POST', data, ...options })
export type GuardRecordPage = Pick<GuardPage, 'items' | 'page' | 'pageSize' | 'recordingHealth'> & { total: number }
export const getGuardRecordPage = (params: GuardQuery, options: RequestOptions = {}) => request<GuardRecordPage>({ url: '/api/admin/prompt-guard/records/list', params, ...options })
export const getGuardRecords = (params: GuardQuery, options: RequestOptions = {}) => request<GuardPage>({ url: '/api/admin/prompt-guard/records', params, ...options })

export const getGuardRecord = (id: string, options: RequestOptions = {}) => request<GuardRecord>({ url: '/api/admin/prompt-guard/records/' + encodeURIComponent(id), ...options })

export interface GuardRulesQuery { page: number, pageSize: number, search?: string, category?: string, source?: string, enabled?: boolean }
export interface GuardRulesPage extends Omit<GuardPolicy, 'rules'> { configRevision: number, items: GuardPolicy['rules'], total: number, page: number, pageSize: number, categories: string[] }
export const getGuardRules = (params: GuardRulesQuery, options: RequestOptions = {}) => request<GuardRulesPage>({ url: '/api/admin/prompt-guard/rules', params, ...options })
export const getGuardCandidate = (id: number, options: RequestOptions = {}) => request<GuardCandidate>({ url: '/api/admin/prompt-guard/candidates/' + id, ...options })
