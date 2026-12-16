import type { TableColumn, Tone } from '@/ui'
import type { UsageExecutionContext, UsageListRecord, UsageOutboundContext, UsageOverviewHealth, UsageRecord, UsageSort } from '@/api/modules/usage'
import { formatNumber, i18n, t } from '@/i18n'
import { fmtMs, fmtPercent } from '@/utils/format'

export const DEFAULT_REQUEST_COLUMNS = ['time', 'result', 'model', 'transport', 'key', 'platform', 'account', 'plan', 'tokens', 'cacheHitRate', 'latency', 'cost']
export function requestColumns(): TableColumn[] {
  const widths: Record<string, string> = { time: '172px', result: '112px', endpoint: '170px', transport: '104px', key: '130px', platform: '84px', plan: '96px', ip: '120px', ua: '180px', id: '110px', tokens: '136px', cacheHitRate: '100px', latency: '128px', cost: '96px' }
  return ['time', 'result', 'error', 'model', 'endpoint', 'transport', 'key', 'platform', 'account', 'plan', 'ip', 'ua', 'id', 'tokens', 'cacheHitRate', 'firstToken', 'firstText', 'latency', 'cost', 'attempts'].map(key => ({
    key, label: t(key === 'latency' ? 'console.dashboard.tabs.latency' : 'console.requests.columns.' + key), sortable: ['time', 'tokens', 'cacheHitRate', 'firstToken', 'firstText', 'latency', 'cost'].includes(key),
    kind: ['tokens', 'cacheHitRate', 'firstToken', 'firstText', 'latency', 'cost', 'attempts'].includes(key) ? 'number' : key === 'time' ? 'time' : ['transport','platform','plan'].includes(key) ? 'tag' : 'text',
    width: widths[key], minWidth: key === 'model' ? '240px' : key === 'account' ? '220px' : key === 'error' ? '280px' : undefined,
  }))
}
export type RequestSort = UsageSort
// 历史记录只使用请求快照。OAuth 列表优先展示完整邮箱，详情与逐次尝试优先展示名称。
export function requestAccountLabel(row: { accountName: string | null, accountEmail: string | null, accountId?: string | null }, preferEmail = false) {
  const name = row.accountName?.trim(), email = row.accountEmail?.trim()
  return (preferEmail ? email || name : name || email) || row.accountId || undefined
}
// 只认调度器明确记录的本地账号池错误；429 和缺少 accountId 都不能证明账号池耗尽。
export function accountPoolFailure(record: Pick<UsageListRecord, 'errorKind'> | null | undefined) {
  if (record?.errorKind === 'account_pool_quota_exhausted') return 'quota'
  if (record?.errorKind === 'account_pool_unavailable') return 'unavailable'
  return null
}
export function accountPoolHint(record: Pick<UsageListRecord, 'errorKind'> | null | undefined) {
  const failure = accountPoolFailure(record)
  return failure ? t('console.requests.accountPool.' + failure + 'Hint') : null
}
// 账本已将 Anthropic 普通输入和缓存读写归一化为总输入；缓存是子集，不能再次相加。
export function cacheRate(row: UsageListRecord) {
  const { inputTokens, cachedInputTokens } = row.tokenDetails
  return inputTokens !== null && inputTokens > 0 && cachedInputTokens !== null ? cachedInputTokens / inputTokens : null
}
export function outcomeTone(value: string): Tone {
  return value === 'succeeded' ? 'ok' : value === 'failed' ? 'danger' : value === 'incomplete' ? 'warn' : 'neutral'
}
export function outcomeLabel(value: string) {
  return ['succeeded', 'failed', 'incomplete', 'cancelled', 'running'].includes(value) ? t('console.requests.outcomes.' + value) : value
}
export const percent = (value: number | null | undefined) => value == null ? '—' : fmtPercent(value * 100)
export const milliseconds = (value: number | null | undefined) => value == null ? '—' : fmtMs(value)
export const count = (value: number | null | undefined) => value == null ? '—' : formatNumber(value)

export function outboundLabel(outbound: UsageOutboundContext | null | undefined) {
  return outbound == null ? t('console.requests.history.notRecorded') : outbound.kind === 'direct' ? t('console.requests.history.direct') : outbound.endpoint
}

export function requestTimingRows(record: Pick<UsageRecord, 'latencyDetails' | 'firstTokenLatencyMs' | 'attemptCount'>, context?: UsageExecutionContext) {
  const attempt = context?.attempts[record.attemptCount]
  // 既有选号计时累计各次尝试；新队列观测只匹配末次，不用部分采集的和冒充全量。
  // 排队是所属阶段的子集；各观测起点不同，不相加构造总耗时。
  const values = {
    ...record.latencyDetails,
    firstTokenLatencyMs: record.firstTokenLatencyMs,
    gatewayPreparationMs: context?.admission?.gatewayPreparationMs,
    keyQueueWaitMs: context?.admission?.keyQueueWaitMs,
    lastAccountSelectionMs: attempt?.accountSelectionMs,
    lastAccountQueueWaitMs: attempt?.accountQueueWaitMs,
  }
  const keys = ['gatewayPreparationMs', 'keyQueueWaitMs', 'admissionDecisionMs', 'accountSelectionWaitMs', 'lastAccountSelectionMs', 'lastAccountQueueWaitMs', 'transportDecisionWaitMs', 'wsConnectMs', 'upstreamHeadersMs', 'firstEventMs', 'firstReasoningMs', 'firstTokenLatencyMs', 'firstTextMs', 'upstreamResponseMs', 'upstreamApiOverheadMs', 'upstreamEngineMs', 'openaiProcessingMs'] as const
  return keys.map(key => ({ key, label: t('console.requests.timings.' + key), value: values[key] }))
}

/** 请求失败率只统计成功、失败和流中断，包含调用方错误，排除取消及进行中请求。
 * 服务可用性另由后端健康指标计算，不与此口径混用。
 */
export function requestFailureRate(health: UsageOverviewHealth | null | undefined) {
  if (!health) return null
  const failed = health.failedRequests + health.incompleteRequests
  const completed = health.successRequests + failed
  return completed ? failed / completed : null
}

// 自有枚举提供本地名称，未知诊断值保留原文，避免丢失可检索的上游信息。
export function requestEnumLabel(group: 'transports' | 'origins' | 'attemptTriggers' | 'failureKinds', value: string | null | undefined) {
  if (value == null) return '—'
  const key = 'console.requests.' + group + '.' + value
  return i18n.global.te(key) ? t(key) : value
}
