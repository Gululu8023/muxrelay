import { computed, inject, nextTick, provide, ref, watch } from 'vue'
import type { InjectionKey, Ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { getGuardCandidates, getGuardRules, getGuardSettings } from '@/api/modules/guard'
import type { RequestOptions } from '@/api/request'
import { useScope } from '@/composables/useScope'
import { useRemoteData } from '@/composables/useRemoteData'
import { i18n, t } from '@/i18n'
import type { Tone } from '@/ui'
import type { GuardAction, GuardAssessment, GuardListRecord, GuardRecord, GuardSettings, GuardWorkflow } from '@/api/modules/guard'
const context: InjectionKey<ReturnType<typeof createGuardState>> = Symbol('guard')
type EventSource = {
  path: string, record: string,
  scroll?: { top: number, left: number, overview: number },
  filters?: { search: string, action: string, mode: string, category: string, page: number, pageSize: number }
}
export function createGuardState() {
  const { scope } = useScope(), asOf = ref(Date.now())
  const route = useRoute(), router = useRouter()
  const history = router.options.history
  // 从日志详情进入事件时复用详情的历史条目，返回目标始终是列表；复制 URL 不会带走来源。
  let source = history.state.guardOrigin as EventSource | undefined
  const listPath = () => router.resolve({ path: route.path, query: { ...route.query, record: undefined, eventId: undefined }, hash: route.hash }).fullPath
  function goToEvent(id: string, record: string, filters?: EventSource['filters']) {
    const table = document.getElementById('guard-source-' + record)?.closest('.u-table')
    const scroll = table ? { top: table.scrollTop, left: table.scrollLeft, overview: table.closest('.gd__body.is-scroll')?.scrollTop ?? 0 } : undefined
    source = { path: listPath(), record, filters, scroll }
    const replace = history.state.guardListRecord === record
    // 直接打开的日志详情没有本地列表历史，先把这一条变成列表。
    if (!replace && source.path !== route.fullPath) history.replace(source.path, { guardListRecord: null })
    void router.push({ path: '/guard', query: { tab: 'events', record: id }, replace, state: { guardEvent: id, guardOrigin: source, guardListRecord: null } })
  }
  function eventSource() {
    const value = source
    source = undefined
    return value?.path === route.fullPath ? value : undefined
  }
  function returnFromEvent() {
    source = history.state.guardOrigin as EventSource
    // 主动关闭后，浏览器前进也不应再打开已结束的事件详情。
    history.replace(listPath(), { guardEvent: null, guardOrigin: null, guardListRecord: null })
    router.back()
  }
  const settings = useRemoteData(signal => getGuardSettings({ signal, silent: true }), { cache: 'guard.settings', key: () => 'settings' })
  const query = computed(() => ({ start: new Date(asOf.value - 86400000).toISOString(), end: new Date(asOf.value).toISOString(), protocol: scope.value === 'all' ? undefined : scope.value }))
  function refresh() { asOf.value = Date.now(); settings.refresh() }
  const state = { ...settings, query, asOf, refresh, scope, goToEvent, eventSource, returnFromEvent, refreshRange: () => { asOf.value = Date.now() } }; provide(context, state); return state
}
/** 日志在表格内滚动，概览还有外层滚动区。直接从深链进入时可能没有来源位置。 */
export function locateGuardSource(data: Ref<unknown>, source?: EventSource) {
  if (!source) return
  const { record, scroll } = source
  const locate = () => {
    const row = document.getElementById('guard-source-' + record)
    if (!scroll) { row?.scrollIntoView({ block: 'nearest', inline: 'nearest' }); return }
    const table = row?.closest('.u-table') ?? document.querySelector('.gd__body .u-table')
    table?.scrollTo({ top: scroll.top, left: scroll.left })
    document.querySelector('.gd__body.is-scroll')?.scrollTo({ top: scroll.overview })
  }
  if (data.value) void nextTick(locate)
  else watch(data, locate, { once: true, flush: 'post' })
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

/** 最终结果包含上游拒绝，详情摘要仍单独显示网关当时的判定。 */
export function guardOutcome(assessment: GuardRecord['assessment'] | GuardListRecord['assessment'] | undefined) {
  const key = assessment?.upstreamPolicy ? 'upstream_rejected' : assessment?.action ?? 'missing'
  return { key, label: actionLabel(key), tone: key === 'upstream_rejected' ? 'danger' as const : actionTone[key] }
}
// 上游拒绝是转发后的最终结果，不是网关动作，筛选时不能同时限定 action。
export const guardResultFilter = (action?: string) => action === 'upstream_rejected' ? { upstreamPolicy: 'any' } : { action: action || undefined }

// 与 scan_failure 筛选一致，排除历史模型复审失败和限制状态查询错误。
const SCAN_FAILURES = new Set(['prompt_guard_settings_unavailable', 'prompt_guard_rules_unavailable', 'prompt_guard_scan_busy', 'prompt_guard_scan_unavailable', 'prompt_guard_unsupported_content'])
export const guardScanFailed = (value: GuardRecord['assessment'] | GuardListRecord['assessment'] | undefined) => value?.action === 'allow' && value.wouldAction === 'unavailable' && SCAN_FAILURES.has(value.reasonCode ?? '')
export function guardCoverageLabel(value: GuardAssessment | NonNullable<GuardListRecord['assessment']>) {
  if (guardScanFailed(value)) return t('console.guard.action.scan_failure')
  const kind = value.coverageIssue?.kind ?? '', judged = ['allow', 'warn', 'block'].includes(value.action)
  if (judged && ['decode_failed', 'decode_limit', 'decode_budget'].includes(kind)) return t('guardWorkflow.checkedOriginal')
  // 未识别的扩展字段和内容块仍会提取其中的文字参与检查，只是结构未被识别。
  if (judged && ['unknown_extension', 'unknown_block'].includes(kind)) return t('guardWorkflow.checkedUnrecognized')
  return t('console.guard.coverage.' + value.coverage)
}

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
/** 停用、观察模式或关闭会话限制时不执行限制；未到期的限制在恢复后继续生效。 */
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
type ReasonSource = { requestId: string, workflow: Pick<GuardWorkflow, 'eventRequestId' | 'needsReview' | 'restriction'>, assessment: { action: string, decisionScore: number, upstreamPolicy: { code: string } | null } | null }
/**
 * 事件来源由请求当时的事实决定，重新处置的说明不能覆盖网关拦截或上游拒绝。
 * 历史手动纳入的说明只在详情读取，列表不携带人工备注。
 */
export function queueReason(record: ReasonSource) {
  const { workflow, assessment } = record
  if (workflow.eventRequestId !== record.requestId) return { label: t('guardWorkflow.queueReasons.linked', { id: workflow.eventRequestId }) }
  if (!workflow.needsReview) return null
  const code = assessment?.upstreamPolicy?.code ?? workflow.restriction?.reasonCode
  if (code === 'cyber_policy' || code === 'content_policy_violation') return { label: t('guardWorkflow.queueReasons.upstream', { code }) }
  if (assessment && (assessment.action === 'block' || workflow.restriction?.reasonCode === 'local_policy')) return { label: t('guardWorkflow.queueReasons.blocked', { score: assessment.decisionScore }) }
  return { label: t('guardWorkflow.queueReasons.manual'), manual: true }
}
export function guardReasonLabel(value: string | null) {
  const key = 'guardLabels.reasons.' + value
  return value && i18n.global.te(key) ? t(key) : value
}
