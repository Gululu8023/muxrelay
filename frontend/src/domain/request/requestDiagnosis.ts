import type { RouteLocationRaw } from 'vue-router'
import type { UsageRecordDetail } from '@/api/modules/usage'
import { i18n, t } from '@/i18n'
import { guardReasonLabel } from '@/domain/guard/state'

export type FailureCategory = 'guard' | 'upstreamPolicy' | 'poolQuota' | 'poolUnavailable' | 'key' | 'accountAuth' | 'kind' | 'origin'
export interface FailureDiagnosis { category: FailureCategory, title: string, hint: string, action: { label: string, to: RouteLocationRaw } | null }

const POOL_UNAVAILABLE = new Set(['account_pool_unavailable', 'no_eligible_account', 'no_available_provider'])
const KEY_KINDS = new Set(['budget_exhausted', 'policy_denied'])
const AUTH_KINDS = new Set(['unauthorized', 'permission_denied'])
const UPSTREAM_POLICY = new Set(['cyber_policy', 'content_policy_violation'])
const QUOTA_CODES = new Set(['insufficient_quota', 'usage_limit_reached', 'quota_exhausted'])
const has = (key: string) => i18n.global.te(key)

/**
 * 按真实失败原因给出标题、处理建议与下一步，从上到下命中第一条即返回：
 * 审查拦截 → 上游策略拒绝 → 账号池额度耗尽 → 无可用账号 → 密钥限额或权限 → 账号认证 → 其他已知类型 → 按来源兜底。
 * 审查拦截会以上游错误形式返回客户端，记录的来源是“上游”，只能靠 prompt_guard_ 错误码识别，所以排在最前。
 * 跳转只在有明确下一步时给出；具体账号或密钥已在请求链路中有入口时，不为泛泛的“管理”再给按钮。
 */
export function diagnoseFailure(record: UsageRecordDetail): FailureDiagnosis {
  const codes = [record.errorCode, record.upstreamError?.code, record.attempts.at(-1)?.providerErrorCode].filter((code): code is string => !!code)
  // 网关把额度耗尽也归一化为 rate_limited；只用请求终态的原始 code/type 区分，避免采用较早尝试的错误。
  const quotaExhausted = [record.errorCode, record.upstreamError?.code, record.upstreamError?.errorType].some(code => !!code && QUOTA_CODES.has(code))
  const kind = record.errorKind === 'rate_limited' && quotaExhausted ? 'quota_exhausted' : record.errorKind ?? ''
  const guardCode = codes.find(code => code.startsWith('prompt_guard_'))
  if (guardCode) return {
    category: 'guard', title: t('console.requests.diagnosis.guardTitle', { reason: guardReasonLabel(guardCode) ?? guardCode }), hint: t('console.requests.diagnosis.guardHint'),
    action: { label: t('console.requests.diagnosis.actions.guard'), to: { path: '/guard', query: { tab: 'records', record: record.requestId, at: record.createdAt } } },
  }
  const policyCode = codes.find(code => UPSTREAM_POLICY.has(code))
  if (policyCode) return {
    category: 'upstreamPolicy', title: t('console.requests.diagnosis.upstreamPolicyTitle', { code: policyCode }), hint: t('console.requests.diagnosis.upstreamPolicyHint'),
    action: { label: t('console.requests.diagnosis.actions.guard'), to: { path: '/guard', query: { tab: 'records', record: record.requestId, at: record.createdAt } } },
  }
  if (kind === 'account_pool_quota_exhausted') return {
    category: 'poolQuota', title: t('console.requests.accountPool.quotaTitle'), hint: t('console.requests.accountPool.quotaHint'),
    action: { label: t('console.requests.diagnosis.actions.quotaAccounts'), to: { path: '/accounts', query: { status: 'quota_exhausted' } } },
  }
  if (POOL_UNAVAILABLE.has(kind)) return {
    category: 'poolUnavailable', title: t('console.requests.accountPool.unavailableTitle'), hint: t('console.requests.accountPool.unavailableHint'),
    action: { label: t('console.requests.diagnosis.actions.accounts'), to: { path: '/accounts' } },
  }
  if (KEY_KINDS.has(kind)) return {
    category: 'key', title: kindTitle(kind), hint: t('console.requests.diagnosis.hints.' + kind),
    action: record.clientApiKeyId ? { label: t('console.requests.diagnosis.actions.key'), to: { path: '/keys', query: { q: record.clientApiKeyId } } } : null,
  }
  if (AUTH_KINDS.has(kind) && record.accountId) return {
    category: 'accountAuth', title: t('console.requests.diagnosis.accountAuthTitle'), hint: t('console.requests.diagnosis.accountAuthHint'),
    action: { label: t('console.requests.diagnosis.actions.account'), to: { path: '/accounts', query: { q: record.accountId } } },
  }
  if (kind && has('console.requests.failureKinds.' + kind)) return {
    category: 'kind', title: kindTitle(kind), hint: has('console.requests.diagnosis.hints.' + kind) ? t('console.requests.diagnosis.hints.' + kind) : originHint(record.errorOrigin), action: null,
  }
  return { category: 'origin', title: t('console.requests.diagnosis.originTitles.' + (record.errorOrigin ?? 'unknown')), hint: originHint(record.errorOrigin), action: null }
}
const kindTitle = (kind: string) => t('console.requests.failureKinds.' + kind)
function originHint(origin: string | null | undefined) {
  if (origin === 'connection') return t('console.requests.v53084c6a2e')
  if (origin === 'upstream') return t('console.requests.vdff4925cc3')
  if (origin === 'proxy') return t('console.requests.v01e4fd6c72')
  return t('console.requests.v200f7ef243')
}
