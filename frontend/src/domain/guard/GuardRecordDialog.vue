<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { FileText, ScrollText, Settings2, TriangleAlert } from '@lucide/vue'
import { ACTION_TONE, UButton, UIconButton, UNotice, USwitch } from '@/ui'
import { getGuardDispositionHistory, getGuardRecord } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatDate, formatNumber, t } from '@/i18n'
import { actionLabel, actionTone, canQueueGuardRecord, getGuardRuleCatalog, guardResultLabel, upstreamPolicyLabel, guardReasonLabel, guardRuleLabel, guardCategoryLabel, restrictionPaused, restrictionState, useGuardState } from './state'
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
import GuardTriageForm from './GuardTriageForm.vue'
import { useGuardTriage } from './useGuardTriage'

/**
 * 审查记录详情。版面顺序固定：摘要条、核查信息、提示、来源与评估、上游策略、命中规则、核查历史、人工核查，翻条时结构不变。
 * 人工核查放在依据之后、紧贴底栏，先看完证据再下结论。
 * 能在当前页完成的操作不跳页：启停命中规则、查看请求记录（叠加弹窗）、切换到原始事件均在弹窗内完成；
 * 规则日志与已撤回规则的管理入口使用 push 下钻，后退可回到本详情。
 */
const props = defineProps<{ requestId: string | null, index: number, total: number, navigationLoading?: boolean, navigationError?: string, readOnly?: boolean }>()
/** saved 的参数表示是否完成了一次处置；仅重新核对时为 false，列表据此决定是否前进到下一条待核查。 */
const emit = defineEmits<{ close: [], prev: [], next: [], retryNavigation: [], saved: [advance: boolean] }>()
const guard = useGuardState()
const requestOpen = ref(false), requestMissing = ref(false)
const router = useRouter()
function viewRuleLogs(id: string) { if (!processing.value) void router.push({ path: '/guard', query: { tab: 'records', ruleId: id } }) }
function viewRuleManagement(ruleId: string) { if (!processing.value) void router.push({ path: '/guard', query: { tab: 'rules', view: 'candidates', ruleId } }) }
const currentRequestId = ref(props.requestId)
// 审查日志默认只读；用户选择处置后在弹窗内切换为可处置，换条时恢复只读。
const manage = ref(false)
watch(() => props.requestId, value => { currentRequestId.value = value; manage.value = false; requestOpen.value = false })
// 请求记录是否存在只对当前展示的记录有效，切换记录后重新判断。
watch(currentRequestId, () => { requestMissing.value = false })
const linked = computed(() => currentRequestId.value !== props.requestId)
const { data: row, pending, error, refresh } = useRemoteData(signal => currentRequestId.value ? getGuardRecord(currentRequestId.value, { signal, silent: true }) : Promise.resolve(null))
const assessment = computed(() => row.value?.assessment)
const now = ref(Date.now()), clock = setInterval(() => { now.value = Date.now() }, 60_000)
onScopeDispose(() => clearInterval(clock))
const paused = computed(() => restrictionPaused(guard.data.value?.config))
const restriction = computed(() => row.value ? restrictionState(row.value.workflow.restriction, paused.value, now.value) : 'none')
// 底栏判断“可解除”只看限制事实，暂停不影响解除操作。
const activeRestriction = computed(() => row.value ? restrictionState(row.value.workflow.restriction, false, now.value) : 'none')
// 人工核查状态由正文分区与底栏共用；提交期间锁住翻条、关闭和其他操作。
const triage = useGuardTriage(() => row.value ?? null, () => activeRestriction.value, () => !pending.value && !error.value && row.value?.requestId === currentRequestId.value)
// 结果未知时列表中的旧版本也要失效，关闭详情后不能从列表绕过核对再次处置。
watch(() => triage.needsCheck, value => { if (value) emit('saved', false) })
const processing = computed(() => triage.busy)
const hasWorkflow = computed(() => !!row.value && (row.value.workflow.needsReview || row.value.workflow.eventRequestId !== row.value.requestId))
const { data: history, error: historyError, refresh: refreshHistory } = useRemoteData(signal => currentRequestId.value ? getGuardDispositionHistory(currentRequestId.value, { signal, silent: true }) : Promise.resolve([]), { enabled: () => hasWorkflow.value })
function saved(advance: boolean) { refresh(); refreshHistory(); emit('saved', advance) }
// 无需核查的原始记录没有限制可改，底栏直接提供完成核查与稍后跟进，省去“处置此事件”这一步。
const directTriage = computed(() => !!row.value && !row.value.workflow.needsReview && canQueueGuardRecord(row.value))
const actionable = computed(() => !props.readOnly || manage.value || directTriage.value)
const canManage = computed(() => !!row.value && (row.value.workflow.needsReview || row.value.workflow.eventRequestId !== row.value.requestId || canQueueGuardRecord(row.value)))
function startManage() {
  if (!row.value) return
  if (row.value.workflow.eventRequestId !== row.value.requestId) currentRequestId.value = row.value.workflow.eventRequestId
  manage.value = true
}

// 摘要条只放判断用的事实；运行模式与耗时属于排查信息，放在评估区。
const stats = computed(() => row.value ? [
  assessment.value?.mode === 'observe'
    ? { label: t('console.guard.wouldAction'), value: actionLabel(assessment.value.wouldAction) }
    : { label: t('console.guard.disposition'), value: assessment.value ? actionLabel(assessment.value.action) : null },
  { label: t('console.guard.score'), value: assessment.value ? formatNumber(assessment.value.decisionScore) : null },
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
    ...(value.reasonCode ? [{ key: 'reason', label: t('console.guard.reason') }] : []),
    ...(value.review ? [{ key: 'review', label: t('console.guard.v1c95bd5df8') }] : []),
    { key: 'mode', label: t('console.guard.fields.mode') },
    { key: 'timing', label: t('guardWorkflow.timing') },
  ]
})
const subtitle = computed(() => row.value ? [formatDate(row.value.startedAt), row.value.model].filter(Boolean).join(' · ') : '')

// 历史命中不代表规则仍已发布；目录读取完成前不允许以缓存状态切换，撤回规则走候选发布入口。
const ruleToggle = useGuardRuleToggle()
const { data: ruleCatalog, pending: catalogPending, error: catalogError, refresh: refreshCatalog } = useRemoteData(async signal => {
  void guard.asOf.value; void currentRequestId.value
  const catalog = await getGuardRuleCatalog({ signal, silent: true })
  if (!signal.aborted) { ruleToggle.needsCheck.value = false; ruleToggle.error.value = '' }
  return catalog
}, { key: () => currentRequestId.value, enabled: () => !!props.requestId && !!assessment.value })
// 版本已变或结果未知时自动重读规则目录，开关显示最新状态后由操作者决定是否重新操作；
// 重读成功会清掉错误，rechecked 保留「已读取最新状态」的提示，直到下一次切换开关或换到其他记录
const rechecked = ref(false)
watch(() => ruleToggle.needsCheck.value, value => { if (value) { rechecked.value = true; refreshCatalog() } })
watch(currentRequestId, () => { rechecked.value = false })
const rulesById = computed(() => new Map((ruleCatalog.value?.items ?? []).map(rule => [rule.id, rule])))
const ruleEnabled = (id: string) => rulesById.value.get(id)?.enabled ?? false
function toggleRule(id: string, enabled: boolean) { rechecked.value = false; if (ruleCatalog.value && !catalogPending.value && !catalogError.value) void ruleToggle.toggle(id, enabled, ruleCatalog.value.configRevision, ruleCatalog.value.rulesRevision) }
</script>
<template>
  <RecordDialog :open="!!requestId" :title="currentRequestId ?? ''" :subtitle="subtitle" :index="linked ? 0 : index" :total="linked ? 1 : total" :busy="navigationLoading || processing" @close="!processing && emit('close')" @prev="!processing && !linked && emit('prev')" @next="!processing && !linked && emit('next')">
    <template #status><StatusText v-if="row" :tone="actionTone[assessment?.action ?? 'missing']">{{ actionLabel(assessment?.action) }}</StatusText></template>
    <template #summary><RecordStats v-if="row" :items="stats" /></template>
    <template #main>
      <UNotice v-if="navigationError" tone="danger">{{ navigationError }} <UButton @click="emit('retryNavigation')">{{ t('console.retry') }}</UButton></UNotice>
      <UNotice v-if="error" tone="danger">{{ error }}</UNotice><UButton v-if="!row" :loading="pending" @click="refresh">{{ t('console.retry') }}</UButton>
      <div v-if="row" class="gr">
        <UButton v-if="linked" size="sm" class="gr__back" :disabled="processing" @click="currentRequestId = requestId">{{ t('guardWorkflow.backToRecord') }}</UButton>
        <GuardRecordWorkflow :key="row.requestId" :record="row" :paused="paused" :now="now" />
        <UNotice v-if="!assessment" tone="warn">{{ t('console.guard.missingHint') }}</UNotice>
        <UNotice v-else-if="row.workflow.needsReview" tone="info">{{ t('guardWorkflow.evidenceLimit') }}</UNotice>
        <UNotice v-if="assessment?.mode === 'observe' && assessment.wouldAction !== 'allow'" tone="warn">{{ t('console.guard.observedHint', { action: actionLabel(assessment.wouldAction) }) }}</UNotice>
        <UNotice v-else-if="assessment?.action === 'coverage_error'" tone="warn" :title="t('guardWorkflow.coverageTitle')">{{ t('console.guard.vbd272008ee') }}</UNotice>
        <UNotice v-else-if="assessment?.action === 'unavailable'" tone="info">{{ t('console.guard.v11e3f6b3fb') }}</UNotice>
        <div class="gr__cols">
          <PanelSection :title="t('console.guard.ruleFields.source')">
            <DetailList :items="[{ label: t('console.guard.key') }, { label: t('console.guard.vd6b4fa901e') }, { label: t('guardWorkflow.requestRecord') }]"><template #default="{ index: i }">
              <CopyText v-if="i === 0" :text="row.clientKeyName ?? row.clientKeyId" />
              <template v-else-if="i === 1"><ProviderMark :provider="row.protocol ?? 'unknown'" /><span class="mono faint">{{ row.model ?? '—' }}</span></template>
              <span v-else-if="requestMissing" class="gr__missing" role="status"><TriangleAlert :size="14" />{{ t('console.requests.recordUnavailable') }}</span>
              <button v-else type="button" class="gr__link" :disabled="processing" @click="requestOpen = true"><FileText :size="14" />{{ t('guardWorkflow.viewRequest') }}</button>
            </template></DetailList>
          </PanelSection>
          <PanelSection v-if="assessment" :title="t('console.guard.run')">
            <DetailList :items="evaluation"><template #default="{ item }">
              <span v-if="item.key === 'coverage'">{{ t('console.guard.coverage.' + assessment.coverage) }}</span>
              <template v-else-if="item.key === 'reason'"><span>{{ guardReasonLabel(assessment.reasonCode) }}</span><small class="mono faint">{{ assessment.reasonCode }}</small></template>
              <span v-else-if="item.key === 'review' && assessment.review">{{ guardResultLabel(assessment.review.result) + (assessment.review.confidenceBps === null ? '' : ' · ' + formatNumber(assessment.review.confidenceBps / 100) + '%') }}</span>
              <span v-else-if="item.key === 'mode'">{{ t('console.guard.mode.' + assessment.mode) }}</span>
              <span v-else class="mono">{{ t('guardWorkflow.timingValue', { local: formatNumber(assessment.localMs), total: formatNumber(assessment.totalMs) }) }}</span>
            </template></DetailList>
          </PanelSection>
        </div>
        <PanelSection v-if="assessment?.upstreamPolicy" :title="t('console.guard.upstreamPolicy')"><DetailList :items="[{ label: t('console.guard.va384adb595') }, { label: t('console.guard.groups.lock') }]"><template #default="{ index: i }"><span v-if="i === 0" class="mono">{{ upstreamPolicyLabel(assessment.upstreamPolicy.code) }}</span><StatusText v-else :tone="assessment.upstreamPolicy.lockApplied ? 'warn' : 'neutral'">{{ t(assessment.upstreamPolicy.lockApplied ? 'console.guard.lockApplied' : 'console.guard.lockNotApplied') }}</StatusText></template></DetailList></PanelSection>
        <!-- 启停就地完成；未发布规则保留禁用开关，发布需进入规则管理。 -->
        <PanelSection v-if="assessment" :title="t('console.guard.hits') + ' (' + formatNumber(assessment.hits.length + assessment.omittedHits) + ')'">
          <UNotice v-if="ruleToggle.error.value || catalogError" tone="danger">{{ ruleToggle.error.value || catalogError }} <template v-if="catalogError" #actions><UButton size="sm" :loading="catalogPending" @click="refreshCatalog">{{ t('console.reconcile.retry') }}</UButton></template></UNotice>
          <UNotice v-else-if="rechecked && !ruleToggle.needsCheck.value" tone="warn">{{ t('console.guard.recheckDone') }}</UNotice>
          <p v-if="!assessment.hits.length" class="faint gr__hint">{{ t('console.guard.vafdf9f6481') }}</p>
          <ul v-else class="gr__hits">
            <li v-for="(hit, i) in assessment.hits" :key="i">
              <div class="gr__hit"><b>{{ guardRuleLabel({ id: hit.ruleId, source: 'builtin' }) }}</b><span class="mono faint">{{ hit.ruleId }} · {{ guardCategoryLabel(hit.category) }} · {{ t('console.guard.origin.' + hit.origin) }}</span></div>
              <span class="gr__w mono">{{ t('console.guard.ruleFields.weight') }} {{ hit.weight }} / {{ hit.effectiveWeight }}</span>
              <div class="row-actions">
                <template v-if="!catalogPending && !catalogError && ruleCatalog">
                  <USwitch :model-value="ruleEnabled(hit.ruleId)" :disabled="!rulesById.has(hit.ruleId) || ruleToggle.busy.value || ruleToggle.needsCheck.value || processing" :label="t('guardWorkflow.ruleEnabled', { rule: guardRuleLabel({ id: hit.ruleId, source: 'builtin' }) })" :title="t(!rulesById.has(hit.ruleId) ? 'console.guard.ruleNotPublished' : ruleEnabled(hit.ruleId) ? 'guardWorkflow.ruleSwitchOn' : 'guardWorkflow.ruleSwitchOff')" @update:model-value="value => toggleRule(hit.ruleId, value)" />
                  <template v-if="!rulesById.has(hit.ruleId)">
                    <StatusText tone="neutral">{{ t('console.guard.ruleNotPublished') }}</StatusText>
                    <UIconButton :label="t('console.guard.guide.goto.rules')" size="sm" :tone="ACTION_TONE.use" :disabled="processing" @click="viewRuleManagement(hit.ruleId)"><Settings2 :size="15" /></UIconButton>
                  </template>
                </template>
                <UIconButton :label="t('console.guard.ruleLogs')" size="sm" :tone="ACTION_TONE.use" :disabled="processing" @click="viewRuleLogs(hit.ruleId)"><ScrollText :size="15" /></UIconButton>
              </div>
            </li>
          </ul>
          <p v-if="assessment.omittedHits" class="faint gr__hint">{{ t('console.guard.omittedHits', { count: assessment.omittedHits }) }}</p>
        </PanelSection>
        <details v-if="hasWorkflow && (history?.length || historyError)" class="gr__fold">
          <summary>{{ t('guardWorkflow.reviewHistory') }} ({{ formatNumber(history?.length ?? 0) }})</summary>
          <UNotice v-if="historyError" tone="danger">{{ historyError }} <UButton @click="refreshHistory">{{ t('console.retry') }}</UButton></UNotice>
          <ol v-if="history?.length" class="gr__history"><li v-for="entry in history" :key="entry.revision"><b>{{ t('guardWorkflow.history.' + entry.conclusion) }}</b> · {{ formatDate(entry.handledAt) }} · {{ entry.actor }}<p v-if="entry.reason">{{ entry.reason }}</p></li></ol>
        </details>
        <GuardTriageForm v-if="actionable && triage.actions.length" :triage="triage" />
      </div>
    </template>
    <template #footer>
      <template v-if="row && !actionable"><UButton @click="emit('close')">{{ t('console.close') }}</UButton><UButton v-if="canManage" variant="primary" @click="startManage">{{ t(row.workflow.eventRequestId !== row.requestId ? 'guardWorkflow.viewTrigger' : 'guardWorkflow.manageEvent') }}</UButton></template>
      <GuardTriageBar v-else-if="row" :triage="triage" :event-request-id="row.workflow.eventRequestId" :loading="pending" :stale="!!error" @close="!processing && emit('close')" @saved="saved(true)" @check="saved(false)" @open-event="currentRequestId = $event" />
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
.gr__cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: var(--space-6); align-items: start; }
.gr__hits { margin: 0; padding: 0; list-style: none; }
.gr__hits li { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; align-items: center; gap: var(--space-3); padding: 9px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.gr__hit { display: grid; gap: 2px; min-width: 0; }
.gr__hit .faint { font-size: var(--text-xs); overflow-wrap: anywhere; }
.gr__w { color: var(--text-2); }
.gr__fold summary { cursor: pointer; color: var(--text-2); font-size: var(--fs-section); font-weight: var(--fw-title); }
.gr__fold[open] summary { margin-bottom: var(--space-2); }
</style>
