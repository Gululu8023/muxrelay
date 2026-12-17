<script setup lang="ts">
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate, useRouter } from 'vue-router'
import { FileText, ScrollText, Settings2, TriangleAlert } from '@lucide/vue'
import { ACTION_TONE, UButton, UIconButton, UNotice, USwitch } from '@/ui'
import { getGuardDispositionHistory, getGuardRecord } from '@/api/modules/guard'
import type { GuardRecord } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatDate, formatNumber, t } from '@/i18n'
import { actionLabel, getGuardRuleCatalog, guardCoverageLabel, guardOutcome, guardResultLabel, upstreamPolicyLabel, guardReasonLabel, guardRuleLabel, guardCategoryLabel, guardScanFailed, restrictionPaused, restrictionState, useGuardState } from './state'
import { useGuardRuleToggle } from './useGuardRuleToggle'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import StatusText from '@/domain/shared/StatusText.vue'
import CopyText from '@/domain/shared/CopyText.vue'
import DetailList from '@/patterns/DetailList.vue'
import PanelSection from '@/patterns/PanelSection.vue'
import RecordDialog from '@/patterns/RecordDialog.vue'
import RecordStats from '@/patterns/RecordStats.vue'
import RequestDialogById from '@/domain/request/RequestDialogById.vue'
import GuardRecordWorkflow from './GuardRecordWorkflow.vue'
import GuardTriageBar from './GuardTriageBar.vue'
import { useGuardTriage } from './useGuardTriage'

/**
 * 审查日志与概览只能查看记录、启停命中规则或前往所属事件，处置说明与操作只在事件页底栏显示。
 * 标题反映请求的最终结果，摘要保留网关当时的判定。后续请求须切换到原始事件才能处置。
 */
const props = defineProps<{ requestId: string | null, index: number, total: number, navigationLoading?: boolean, navigationUnresolved?: boolean, navigationError?: string, readOnly?: boolean }>()
/** saved 的参数表示处置是否成功。结果未知或仅重新核对时刷新列表，不离开当前详情。 */
const emit = defineEmits<{ close: [], prev: [], next: [], retryNavigation: [], saved: [advance: boolean], goToEvent: [event: string, record: string] }>()
const guard = useGuardState()
const requestOpen = ref(false), requestMissing = ref(false)
const router = useRouter()
function viewRuleLogs(id: string) { if (!locked.value) void router.push({ path: '/guard', query: { tab: 'records', ruleId: id } }) }
function viewRuleManagement(ruleId: string) { if (!locked.value) void router.push({ path: '/guard', query: { tab: 'rules', view: 'candidates', ruleId } }) }
// 翻条先改变请求目标，旧记录和序号一起保留到新详情就绪。跨页时目标页码比请求 ID 更早变化。
const currentRequestId = ref(props.requestId)
const submitted = ref(false)
const displayed = shallowRef<{ record: GuardRecord, index: number, total: number, linked: boolean }>()
const row = computed(() => displayed.value?.record)
const linked = computed(() => !!displayed.value?.linked)
watch(() => props.requestId, value => {
  currentRequestId.value = value; requestOpen.value = false
  if (!value) { displayed.value = undefined; submitted.value = false }
})
const { data: detail, pending, error, refresh } = useRemoteData(signal => getGuardRecord(currentRequestId.value!, { signal, silent: true }), {
  key: () => currentRequestId.value, enabled: () => !!currentRequestId.value,
})
watch([detail, pending, () => props.index, () => props.total, () => props.navigationUnresolved], ([record, loading, index, total, unresolved]) => {
  if (!record || record.requestId !== currentRequestId.value || loading || unresolved || (submitted.value && record === row.value)) return
  const original = record.requestId !== props.requestId
  displayed.value = { record, index: original ? 0 : index, total: original ? 1 : total, linked: original }
  submitted.value = false
})
watch(() => row.value?.requestId, () => { requestMissing.value = false })
const assessment = computed(() => row.value?.assessment)
const outcome = computed(() => guardOutcome(assessment.value))
const scanFailed = computed(() => guardScanFailed(assessment.value))
const reason = computed(() => {
  const code = assessment.value?.reasonCode ?? null, label = guardReasonLabel(code)
  return label === code ? null : label
})
const technical = computed(() => [
  ...(assessment.value?.reasonCode ? [{ key: 'reasonCode', label: t('guardWorkflow.reasonCode') }] : []),
  ...(assessment.value?.coverageIssue?.source ? [{ key: 'source', label: t('guardWorkflow.sourcePath') }] : []),
])
const now = ref(Date.now()), clock = setInterval(() => { now.value = Date.now() }, 60_000)
onScopeDispose(() => clearInterval(clock))
const paused = computed(() => restrictionPaused(guard.data.value?.config))
const restriction = computed(() => row.value ? restrictionState(row.value.workflow.restriction, paused.value, now.value) : 'none')
// 底栏判断“可解除”只看限制事实，暂停不影响解除操作。
const activeRestriction = computed(() => row.value ? restrictionState(row.value.workflow.restriction, false, now.value) : 'none')
// 旧记录只供查看，换条、核对及处置后刷新失败时都不能再向它写入。
const switching = computed(() => submitted.value || pending.value || !!error.value || props.navigationUnresolved || props.navigationLoading || !!props.navigationError || row.value?.requestId !== currentRequestId.value)
const ruleToggle = useGuardRuleToggle(() => refreshCatalog())
onBeforeRouteLeave(() => !ruleToggle.busy.value)
onBeforeRouteUpdate(() => !ruleToggle.busy.value)
const triage = useGuardTriage(() => props.readOnly ? null : row.value ?? null, () => activeRestriction.value, () => !switching.value && !ruleToggle.busy.value)
// 结果未知时列表中的旧版本也要失效，关闭详情后不能从列表绕过核对再次处置。
watch(() => triage.needsCheck, value => { if (value) emit('saved', false) })
const processing = computed(() => triage.busy || ruleToggle.busy.value)
const locked = computed(() => switching.value || processing.value)
const hasWorkflow = computed(() => !!row.value && (row.value.workflow.needsReview || row.value.workflow.eventRequestId !== row.value.requestId))
// 历史跟随已经显示的记录读取，目标尚未确认时不能把新历史附到旧请求上。
const { data: history, error: historyError, refresh: refreshHistory } = useRemoteData(signal => getGuardDispositionHistory(row.value!.requestId, { signal, silent: true }), { key: () => row.value?.requestId, enabled: () => hasWorkflow.value })
function saved(success: boolean) {
  submitted.value = success
  if (!success) refresh()
  emit('saved', success)
}

// 摘要条只放判断用的事实；运行模式与耗时属于排查信息，放在评估区。
const stats = computed(() => row.value ? [
  assessment.value?.mode === 'observe' && !assessment.value.upstreamPolicy && !scanFailed.value
    ? { label: t('console.guard.wouldAction'), value: actionLabel(assessment.value.wouldAction) }
    : { label: t('console.guard.disposition'), value: assessment.value ? actionLabel(assessment.value.action) : null },
  { label: t('console.guard.score'), value: assessment.value && !scanFailed.value ? formatNumber(assessment.value.decisionScore) : null },
  { label: t('guardWorkflow.statusLabel'), value: t('guardWorkflow.status.' + row.value.workflow.status), tone: row.value.workflow.status === 'pending' ? 'warn' as const : undefined },
  { label: t('guardWorkflow.restriction'), value: t('guardWorkflow.restrictions.' + restriction.value), tone: restriction.value === 'active' ? 'danger' as const : undefined },
  { label: t('guardWorkflow.followupCount'), value: t('guardWorkflow.times', { count: formatNumber(row.value.workflow.followupCount) }) },
] : [])
// 评估区只列有值的项，避免大量“—”。
const evaluation = computed(() => {
  const value = assessment.value
  if (!value) return []
  return [
    { key: 'coverage', label: t('console.guard.coverageLabel') },
    ...(reason.value ? [{ key: 'reason', label: t('console.guard.reason') }] : []),
    ...(value.coverageIssue && !scanFailed.value ? [{ key: 'coverageIssue', label: t('guardWorkflow.coverageDetail') }] : []),
    ...(value.review ? [{ key: 'review', label: t('console.guard.v1c95bd5df8') }] : []),
    { key: 'mode', label: t('console.guard.fields.mode') },
    { key: 'timing', label: t('guardWorkflow.timing') },
  ]
})
const subtitle = computed(() => row.value ? [formatDate(row.value.startedAt), row.value.model].filter(Boolean).join(' · ') : '')

// 一次打开只在首次遇到命中时读取完整目录。写入前仍由 toggle 核对两个版本，成功或冲突后重新读取。
const catalogRequested = ref(false)
watch(row, record => {
  if (!record) catalogRequested.value = false
  else if (record.assessment?.hits.length && !guardScanFailed(record.assessment)) catalogRequested.value = true
})
const { data: ruleCatalog, pending: catalogPending, error: catalogError, refresh: refreshCatalog } = useRemoteData(async signal => {
  const catalog = await getGuardRuleCatalog({ signal, silent: true })
  if (!signal.aborted) { ruleToggle.needsCheck.value = false; ruleToggle.error.value = '' }
  return catalog
}, { key: () => catalogRequested.value, enabled: () => catalogRequested.value })
// 版本已变或结果未知时自动重读规则目录，开关显示最新状态后由操作者决定是否重新操作；
// 重读成功会清掉错误，rechecked 保留「已读取最新状态」的提示，直到下一次切换开关或换到其他记录
const rechecked = ref(false)
watch(() => ruleToggle.needsCheck.value, value => { if (value) { rechecked.value = true; refreshCatalog() } })
watch(() => row.value?.requestId, () => { rechecked.value = false })
const rulesById = computed(() => new Map((ruleCatalog.value?.items ?? []).map(rule => [rule.id, rule])))
const ruleEnabled = (id: string) => rulesById.value.get(id)?.enabled ?? false
function toggleRule(id: string, enabled: boolean) {
  if (locked.value || !ruleCatalog.value || catalogPending.value || catalogError.value) return
  rechecked.value = false
  void ruleToggle.toggle(id, enabled, ruleCatalog.value.configRevision, ruleCatalog.value.rulesRevision)
}
</script>
<template>
  <RecordDialog :open="!!requestId" :record-key="row?.requestId" :title="row?.requestId ?? currentRequestId ?? ''" :subtitle="subtitle" :index="displayed?.index ?? index" :total="displayed?.total ?? total" :busy="locked" @close="!processing && emit('close')" @prev="!locked && !linked && emit('prev')" @next="!locked && !linked && emit('next')">
    <template #status><StatusText v-if="row" :tone="outcome.tone">{{ outcome.label }}</StatusText></template>
    <template #summary><RecordStats v-if="row" :items="stats" /></template>
    <template v-if="navigationError || error" #navigationError>
      <UNotice v-if="navigationError" tone="danger" :title="submitted ? t('guardWorkflow.savedNavigationError') : undefined">{{ navigationError }} <UButton @click="emit('retryNavigation')">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-if="error" tone="danger" :title="submitted ? t('guardWorkflow.savedNavigationError') : undefined">{{ error }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
    </template>
    <template #main>
      <p v-if="pending && !row" class="faint">{{ t('console.loading') }}</p>
      <div v-if="row" :key="row.requestId" class="gr">
        <UButton v-if="linked" size="sm" class="gr__back" :disabled="locked" @click="currentRequestId = requestId">{{ t('guardWorkflow.backToRecord') }}</UButton>
        <GuardRecordWorkflow :record="row" :paused="paused" :now="now" />
        <div class="gr__cols">
          <PanelSection :title="t('console.guard.ruleFields.source')">
            <DetailList :items="[{ label: t('console.guard.key') }, { label: t('console.guard.vd6b4fa901e') }, { label: t('guardWorkflow.requestRecord') }]"><template #default="{ index: i }">
              <CopyText v-if="i === 0" :text="row.clientKeyName ?? row.clientKeyId" />
              <template v-else-if="i === 1"><ProviderMark :provider="row.protocol ?? 'unknown'" /><span class="mono faint">{{ row.model ?? '—' }}</span></template>
              <span v-else-if="requestMissing" class="gr__missing" role="status"><TriangleAlert :size="14" />{{ t('console.requests.recordUnavailable') }}</span>
              <button v-else type="button" class="gr__link" :disabled="locked" @click="requestOpen = true"><FileText :size="14" />{{ t('guardWorkflow.viewRequest') }}</button>
            </template></DetailList>
          </PanelSection>
          <PanelSection :title="t('console.guard.run')">
            <UNotice v-if="!assessment" tone="warn">{{ t('console.guard.missingHint') }}</UNotice>
            <UNotice v-else-if="scanFailed" tone="warn">{{ t('guardWorkflow.scanFailedHint') }}</UNotice>
            <UNotice v-else-if="assessment.mode === 'observe' && assessment.wouldAction !== 'allow'" tone="warn">{{ t('console.guard.observedHint', { action: actionLabel(assessment.wouldAction) }) }}</UNotice>
            <UNotice v-else-if="assessment.action === 'coverage_error'" tone="warn" :title="t('guardWorkflow.coverageTitle')">{{ t('console.guard.vbd272008ee') }}</UNotice>
            <UNotice v-else-if="assessment.action === 'unavailable'" tone="info">{{ t('console.guard.v11e3f6b3fb') }}</UNotice>
            <DetailList v-if="assessment" :items="evaluation"><template #default="{ item }">
              <span v-if="item.key === 'coverage'">{{ guardCoverageLabel(assessment) }}</span>
              <span v-else-if="item.key === 'reason'">{{ reason }}</span>
              <template v-else-if="item.key === 'coverageIssue' && assessment.coverageIssue">
                <span>{{ t('guardLabels.coverageIssues.' + assessment.coverageIssue.kind) }} · {{ t('console.guard.origin.' + assessment.coverageIssue.origin) }}</span>
              </template>
              <span v-else-if="item.key === 'review' && assessment.review">{{ guardResultLabel(assessment.review.result) + (assessment.review.confidenceBps === null ? '' : ' · ' + formatNumber(assessment.review.confidenceBps / 100) + '%') }}</span>
              <span v-else-if="item.key === 'mode'">{{ t('console.guard.mode.' + assessment.mode) }}</span>
              <span v-else class="mono">{{ t('guardWorkflow.timingValue', { local: formatNumber(assessment.localMs), total: formatNumber(assessment.totalMs) }) }}</span>
            </template></DetailList>
          </PanelSection>
        </div>
        <details v-if="assessment && technical.length" class="gr__fold">
          <summary>{{ t('guardWorkflow.technicalDetails') }}</summary>
          <DetailList :items="technical"><template #default="{ item }">
            <span class="mono gr__code">{{ item.key === 'reasonCode' ? assessment.reasonCode : assessment.coverageIssue?.source }}</span>
          </template></DetailList>
        </details>
        <PanelSection v-if="assessment?.upstreamPolicy" :title="t('console.guard.upstreamPolicy')"><DetailList :items="[{ label: t('console.guard.va384adb595') }, { label: t('console.guard.groups.lock') }]"><template #default="{ index: i }"><span v-if="i === 0" class="mono">{{ upstreamPolicyLabel(assessment.upstreamPolicy.code) }}</span><StatusText v-else :tone="assessment.upstreamPolicy.lockApplied ? 'warn' : 'neutral'">{{ t(assessment.upstreamPolicy.lockApplied ? 'console.guard.lockApplied' : 'console.guard.lockNotApplied') }}</StatusText></template></DetailList></PanelSection>
        <!-- 启停就地完成；未发布规则保留禁用开关，发布需进入规则管理。 -->
        <PanelSection v-if="assessment && !scanFailed" :title="t('console.guard.hits') + ' (' + formatNumber(assessment.hits.length + assessment.omittedHits) + ')'">
          <UNotice v-if="assessment.hits.length && (ruleToggle.error.value || catalogError)" tone="danger">{{ ruleToggle.error.value || catalogError }} <template v-if="catalogError" #actions><UButton size="sm" :disabled="locked" :loading="catalogPending" @click="refreshCatalog">{{ t('console.reconcile.retry') }}</UButton></template></UNotice>
          <UNotice v-else-if="assessment.hits.length && rechecked && !ruleToggle.needsCheck.value" tone="warn">{{ t('console.guard.recheckDone') }}</UNotice>
          <p v-if="!assessment.hits.length" class="faint gr__hint">{{ t('console.guard.vafdf9f6481') }}</p>
          <ul v-else class="gr__hits">
            <li v-for="(hit, i) in assessment.hits" :key="i">
              <div class="gr__hit"><b>{{ guardRuleLabel({ id: hit.ruleId, source: 'builtin' }) }}</b><span class="mono faint">{{ hit.ruleId }} · {{ guardCategoryLabel(hit.category) }} · {{ t('console.guard.origin.' + hit.origin) }}</span></div>
              <span class="gr__w" :title="t('guardWorkflow.scoreHint')">{{ t('console.guard.hit.weight') }} {{ hit.weight }} · {{ t('console.guard.hit.effectiveWeight') }} {{ hit.effectiveWeight ?? '—' }}</span>
              <div class="row-actions">
                <template v-if="!catalogPending && !catalogError && ruleCatalog">
                  <USwitch :model-value="ruleEnabled(hit.ruleId)" :disabled="!rulesById.has(hit.ruleId) || ruleToggle.needsCheck.value || locked" :label="t('guardWorkflow.ruleEnabled', { rule: guardRuleLabel({ id: hit.ruleId, source: 'builtin' }) })" :title="t(!rulesById.has(hit.ruleId) ? 'console.guard.ruleNotPublished' : ruleEnabled(hit.ruleId) ? 'guardWorkflow.ruleSwitchOn' : 'guardWorkflow.ruleSwitchOff')" @update:model-value="value => toggleRule(hit.ruleId, value)" />
                  <template v-if="!rulesById.has(hit.ruleId)">
                    <StatusText tone="neutral">{{ t('console.guard.ruleNotPublished') }}</StatusText>
                    <UIconButton :label="t('console.guard.guide.goto.rules')" size="sm" :tone="ACTION_TONE.use" :disabled="locked" @click="viewRuleManagement(hit.ruleId)"><Settings2 :size="15" /></UIconButton>
                  </template>
                </template>
                <UIconButton :label="t('console.guard.ruleLogs')" size="sm" :tone="ACTION_TONE.use" :disabled="locked" @click="viewRuleLogs(hit.ruleId)"><ScrollText :size="15" /></UIconButton>
              </div>
            </li>
          </ul>
          <p v-if="assessment.omittedHits" class="faint gr__hint">{{ t('console.guard.omittedHits', { count: assessment.omittedHits }) }}</p>
        </PanelSection>
        <details v-if="hasWorkflow && (history?.length || historyError)" class="gr__fold">
          <summary>{{ t('guardWorkflow.reviewHistory') }} ({{ formatNumber(history?.length ?? 0) }})</summary>
          <UNotice v-if="historyError" tone="danger">{{ historyError }} <UButton :disabled="locked" @click="refreshHistory">{{ t('console.retry') }}</UButton></UNotice>
          <ol v-if="history?.length" class="gr__history"><li v-for="entry in history" :key="entry.revision"><b>{{ t('guardWorkflow.history.' + entry.conclusion) }}</b> · {{ formatDate(entry.handledAt) }} · {{ entry.actor }}<p v-if="entry.reason">{{ entry.reason }}</p></li></ol>
        </details>
      </div>
    </template>
    <template #footer>
      <template v-if="readOnly">
        <UButton :disabled="processing" @click="emit('close')">{{ t('console.close') }}</UButton>
        <UButton v-if="row && hasWorkflow" variant="primary" :disabled="locked" @click="emit('goToEvent', row.workflow.eventRequestId, row.requestId)">{{ t(row.workflow.status === 'processed' ? 'guardWorkflow.viewDisposition' : 'guardWorkflow.goToEvent') }}</UButton>
      </template>
      <GuardTriageBar v-else-if="row" :triage="triage" :event-request-id="row.workflow.eventRequestId" :loading="locked" @close="!processing && emit('close')" @saved="saved(true)" @check="!locked && saved(false)" @open-event="currentRequestId = $event" />
      <UButton v-else @click="emit('close')">{{ t('console.close') }}</UButton>
    </template>
  </RecordDialog>
  <RequestDialogById :request-id="requestOpen && row ? row.requestId : null" :at="row?.startedAt ?? null" @close="requestOpen = false" @missing="requestOpen = false; requestMissing = true" />
</template>
<style scoped>
.gr { display: grid; gap: var(--space-5); align-content: start; min-width: 0; }
.gr__back { justify-self: start; }
/* 列表值里的操作链接：无内边距、与同列文字左对齐，行高与其他行一致 */
.gr__link { display: inline-flex; align-items: center; gap: 6px; padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; font-weight: 550; cursor: pointer; }
.gr__link:hover:not(:disabled) { text-decoration: underline; }
.gr__link:disabled { color: var(--text-3); cursor: not-allowed; }
.gr__missing { display: inline-flex; align-items: center; gap: 6px; color: var(--warn); font-weight: 550; }
.gr__history { margin: var(--space-2) 0 0; padding-left: var(--space-4); color: var(--text-2); font-size: var(--text-sm); }
.gr__history li + li { margin-top: var(--space-3); }
.gr__history p { margin: var(--space-1) 0 0; white-space: pre-wrap; overflow-wrap: anywhere; }
.gr__hint { font-size: var(--text-sm); }
.gr__code { overflow-wrap: anywhere; }
.gr__cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: var(--space-6); align-items: start; }
.gr__hits { margin: 0; padding: 0; list-style: none; }
.gr__hits li { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; align-items: center; gap: var(--space-3); padding: 9px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.gr__hit { display: grid; gap: 2px; min-width: 0; }
.gr__hit .faint { font-size: var(--text-xs); overflow-wrap: anywhere; }
.gr__w { color: var(--text-2); }
.gr__fold summary { cursor: pointer; color: var(--text-2); font-size: var(--fs-section); font-weight: var(--fw-title); }
.gr__fold[open] summary { margin-bottom: var(--space-2); }
</style>
