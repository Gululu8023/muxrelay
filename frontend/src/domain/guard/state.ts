import { computed, inject, provide, ref } from 'vue'
import type { InjectionKey } from 'vue'
import { getGuardCandidates, getGuardRules, getGuardSettings } from '@/api/modules/guard'
import type { RequestOptions } from '@/api/request'
import { useScope } from '@/composables/useScope'
import { useRemoteData } from '@/composables/useRemoteData'
import { i18n, t } from '@/i18n'
import type { Tone } from '@/ui'
import type { GuardAction, GuardListRecord, GuardRecord, GuardSettings, GuardWorkflow } from '@/api/modules/guard'
const context: InjectionKey<ReturnType<typeof createGuardState>> = Symbol('guard')
export function createGuardState() {
  const { scope } = useScope(), asOf = ref(Date.now())
  const settings = useRemoteData(signal => getGuardSettings({ signal, silent: true }), { cache: 'guard.settings', key: () => 'settings' })
  const query = computed(() => ({ start: new Date(asOf.value - 86400000).toISOString(), end: new Date(asOf.value).toISOString(), protocol: scope.value === 'all' ? undefined : scope.value }))
  function refresh() { asOf.value = Date.now(); settings.refresh() }
  const state = { ...settings, query, asOf, refresh, scope, refreshRange: () => { asOf.value = Date.now() } }; provide(context, state); return state
}
/** 列表重建依据：筛选类参数变化时重建；详情参数 record 只控制弹窗，不能触发列表重新挂载。 */
export const guardListKey = (query: Record<string, unknown>) => JSON.stringify(Object.entries(query).filter(([key]) => key !== 'record' && key !== 'eventId').sort(([a], [b]) => a.localeCompare(b)))
/**
 * 待审核且已形成规则草稿的候选：只有证据、尚无草稿的候选打开后看不到可审核内容，不计入待办。
 * 候选按证据指纹去重，待审核项通常很少；这里读取前 100 条再过滤，超出部分不计入。
 */
export async function getPendingDrafts(protocol: string | undefined, options: RequestOptions) {
  const page = await getGuardCandidates({ page: 1, pageSize: 100, status: 'pending', protocol }, options)
  return page.items.filter(item => item.rule)
}
/** 历史命中可能指向已撤回的规则；必须读完整目录，分页期间版本变化时重新核对，不能把缺页当作撤回。 */
export async function getGuardRuleCatalog(options: RequestOptions) {
  const catalog = await getGuardRules({ page: 1, pageSize: 100 }, options)
  for (let page = 2; catalog.items.length < catalog.total; page++) {
    if (options.signal?.aborted) return catalog
    const next = await getGuardRules({ page, pageSize: catalog.pageSize }, options)
    if (next.rulesRevision !== catalog.rulesRevision || next.configRevision !== catalog.configRevision) throw new Error(t('console.guard.ruleChanged'))
    catalog.items.push(...next.items)
  }
  return catalog
}
export function useGuardState() { const value = inject(context); if (!value) throw new Error('Guard page provider required'); return value }
export const actionTone: Record<GuardAction | 'missing', Tone> = { disabled: 'neutral', allow: 'ok', warn: 'warn', block: 'danger', coverage_error: 'warn', unavailable: 'danger', cancelled: 'neutral', missing: 'neutral' }
export const actionLabel = (value: string | null | undefined) => t('console.guard.action.' + (value ?? 'missing'))

/** 与服务端主动入队条件一致；后续受限请求只能处置其原始事件。 */
export const canQueueGuardRecord = (record: GuardRecord | GuardListRecord) => record.outcome !== 'running' && !!record.assessment && record.assessment.action !== 'disabled' && record.workflow.eventRequestId === record.requestId && record.assessment.reasonCode !== 'prompt_guard_conversation_locked'

export function guardResultLabel(value: string) {
  const key = 'console.guard.reviewResults.' + value
  return i18n.global.te(key) ? t(key) : value
}
export function upstreamPolicyLabel(value: string) {
  const key = 'console.guard.upstreamPolicies.' + value
  return i18n.global.te(key) ? t(key) + ' · ' + value : value
}

export function guardCategoryLabel(value: string) {
  const key = 'guardLabels.categories.' + value
  return i18n.global.te(key) ? t(key) : value
}
export function guardRuleLabel(rule: { id: string, name?: string, source: string }) {
  const key = 'guardLabels.rules.' + rule.id
  return rule.source === 'builtin' && i18n.global.te(key) ? t(key) : rule.name || rule.id
}
/** 停用、观察模式或关闭重复请求限制时不执行限制；未到期的限制在恢复后继续生效。 */
export const restrictionPaused = (config: GuardSettings['config'] | undefined) => !!config && (!config.enabled || config.mode !== 'enforce' || !config.conversationLockEnabled)
/** 限制状态在读取时计算：界面停留期间跨过到期时间也按已到期展示；暂停只改变展示，不改变服务端事实。 */
export function restrictionState(restriction: GuardWorkflow['restriction'], paused: boolean, now = Date.now()) {
  if (!restriction) return 'none'
  if (restriction.status === 'active' && Date.parse(restriction.expiresAt) <= now) return 'expired'
  return restriction.status === 'active' && paused ? 'paused' : restriction.status
}
export function remainingLabel(expiresAt: string, now = Date.now()) {
  const minutes = Math.max(0, Math.ceil((Date.parse(expiresAt) - now) / 60_000))
  return minutes >= 60 ? t('guardWorkflow.remainingHours', { hours: Math.round(minutes / 60) }) : t('guardWorkflow.remaining', { minutes })
}
type ReasonSource = { requestId: string, workflow: Pick<GuardWorkflow, 'eventRequestId' | 'needsReview' | 'restriction'>, assessment: { action: string, decisionScore: number, upstreamPolicy: { code: string } | null, categoryNames?: string[], categories?: { category: string }[] } | null }
/**
 * 纳入核查原因：列表与详情同一口径。顺序为后续请求、上游策略拒绝、本地规则拦截，其余视为管理员手动纳入；
 * 手动纳入的说明只在详情读取，列表不携带人工备注。
 */
export function queueReasonLabel(record: ReasonSource) {
  const { workflow, assessment } = record
  if (workflow.eventRequestId !== record.requestId) return t('guardWorkflow.queueReasons.linked', { id: workflow.eventRequestId })
  if (!workflow.needsReview) return null
  const code = assessment?.upstreamPolicy?.code ?? workflow.restriction?.reasonCode
  if (code === 'cyber_policy' || code === 'content_policy_violation') return t('guardWorkflow.queueReasons.upstream', { code })
  const category = assessment?.categoryNames?.[0] ?? assessment?.categories?.[0]?.category
  if (assessment && (assessment.action === 'block' || workflow.restriction?.reasonCode === 'local_policy')) return t(category ? 'guardWorkflow.queueReasons.local' : 'guardWorkflow.queueReasons.localNoCategory', { category: category ? guardCategoryLabel(category) : '', score: assessment.decisionScore })
  return t('guardWorkflow.queueReasons.manual')
}
export function guardReasonLabel(value: string | null) {
  const key = 'guardLabels.reasons.' + value
  return value && i18n.global.te(key) ? t(key) : value
}
