<script setup lang="ts">
import { useDebouncedSearch } from '@/composables/useDebouncedSearch'
import { Eye, Link2, LockOpen, Search } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ACTION_TONE, UButton, UEmpty, UIconButton, UInput, UNotice, UPagination, USelect, UTable, UTag, UValue } from '@/ui'
import type { TableColumn } from '@/ui'
import { getGuardRecordPage, getGuardRules } from '@/api/modules/guard'
import type { GuardDispositionTarget, GuardListRecord } from '@/api/modules/guard'
import { useRemoteData } from '@/composables/useRemoteData'
import { usePageScope, usePageState } from '@/composables/usePageCache'
import { useToast } from '@/composables/useToast'
import { useGuardState, actionLabel, guardOutcome, guardResultFilter, guardCategoryLabel, guardCoverageLabel, guardResultLabel, guardReasonLabel, guardRuleLabel, guardScanFailed, locateGuardSource, queueReason, remainingLabel, restrictionPaused, restrictionState, upstreamPolicyLabel } from './state'
import { dispositionLabel } from './useGuardDisposition'
import { t, formatDate, formatNumber } from '@/i18n'
import StatusText from '@/domain/shared/StatusText.vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'
import ListPanel from '@/patterns/ListPanel.vue'
import ListToolbar from '@/patterns/ListToolbar.vue'
import BulkBar from '@/patterns/BulkBar.vue'
import GuardRecordDialog from './GuardRecordDialog.vue'
import GuardDispositionDialog from './GuardDispositionDialog.vue'

/**
 * 事件处置页只列原始事件并允许提交，审查日志按请求只读展示，所属事件通过 push 进入事件页。
 * 打开的详情写入 `?record=<requestId>`：打开用 push、翻条用 replace，浏览器后退可关闭或恢复详情。
 */
const props = defineProps<{ eventsOnly?: boolean }>()
const state = useGuardState(), route = useRoute(), router = useRouter(), toast = useToast(), cacheKey = props.eventsOnly ? 'guard.events' : 'guard.records'
// guardListKey 在筛选变化时重建列表。只切换详情时沿用本次查询，避免列表和目录跟随翻条重新读取。
const listQuery = route.query
const processingStatus = usePageState(cacheKey + '.processing', props.eventsOnly ? 'pending' : '')
const restrictionFilter = usePageState(cacheKey + '.restriction', '')
// 深链表达完整的筛选意图：处置状态与限制状态一起按链接重置，不能叠加页面缓存里上一次深链留下的条件。
if (props.eventsOnly && (route.query.processingStatus || route.query.restriction)) {
  processingStatus.value = route.query.processingStatus === 'pending' || route.query.processingStatus === 'processed' ? route.query.processingStatus : ''
  restrictionFilter.value = route.query.restriction === 'active' ? 'active' : ''
}
const search = usePageState(cacheKey + '.search', ''), action = usePageState(cacheKey + '.action', ''), mode = usePageState(cacheKey + '.mode', ''), category = usePageState(cacheKey + '.category', '')
// 下钻筛选来自其他页面，以可清除的标签展示；清除时改写地址，列表按新地址重建。
const clientKeyId = typeof route.query.clientKeyId === 'string' ? route.query.clientKeyId : undefined
const ruleId = typeof route.query.ruleId === 'string' ? route.query.ruleId : undefined
const reviewResult = typeof route.query.reviewResult === 'string' ? route.query.reviewResult : undefined
// 统计下钻的平台只约束当前列表，不改写顶栏的全局范围。
const protocol = route.query.protocol === 'openai' || route.query.protocol === 'anthropic' ? route.query.protocol : undefined
const page = usePageState(cacheKey + '.page', 1), pageSize = usePageState(cacheKey + '.size', 20)
// 从所属事件返回时保留离开前的实际筛选和页码，不再次套用最初的下钻条件。
const source = props.eventsOnly ? undefined : state.eventSource()
if (source?.filters) {
  const filters = source.filters
  search.value = filters.search; action.value = filters.action; mode.value = filters.mode; category.value = filters.category
  page.value = filters.page; pageSize.value = filters.pageSize
} else {
  const filtered = route.query.processingStatus || route.query.restriction || clientKeyId || ruleId || reviewResult || protocol || typeof route.query.action === 'string' || route.query.upstreamPolicy === 'any'
  if (filtered || typeof route.query.q === 'string' || typeof route.query.requestId === 'string') {
    search.value = typeof route.query.q === 'string' ? route.query.q : typeof route.query.requestId === 'string' ? route.query.requestId : ''
    action.value = route.query.upstreamPolicy === 'any' ? 'upstream_rejected' : typeof route.query.action === 'string' ? route.query.action : ''
    mode.value = ''; category.value = ''; page.value = 1
  }
}
usePageScope(cacheKey, () => JSON.stringify([state.scope.value, protocol, listQuery.q, listQuery.requestId, listQuery.action, listQuery.upstreamPolicy, clientKeyId, ruleId, reviewResult, listQuery.start, listQuery.end, listQuery.at]), page)
const { query: searchQuery, submit: submitSearch } = useDebouncedSearch(search)
function goToEvent(id: string, record: string) {
  state.goToEvent(id, record, { search: searchQuery.value, action: action.value, mode: mode.value, category: category.value, page: page.value, pageSize: pageSize.value })
}
const recordRange = computed(() => {
  const query = { ...state.query.value, protocol: protocol ?? state.query.value.protocol }
  if (typeof listQuery.start === 'string' && typeof listQuery.end === 'string' && Number.isFinite(Date.parse(listQuery.start)) && Number.isFinite(Date.parse(listQuery.end)) && Date.parse(listQuery.start) < Date.parse(listQuery.end)) return { ...query, start: listQuery.start, end: listQuery.end }
  const at = typeof listQuery.at === 'string' ? Date.parse(listQuery.at) : NaN
  // 从历史请求定位审查记录时使用请求发生时间，不受管理页默认近 24 小时限制。
  return searchQuery.value === listQuery.q && Number.isFinite(at)
    ? { ...query, start: new Date(at - 1000).toISOString(), end: new Date(at + 1000).toISOString() } : query
})

// 详情与地址同步。deepLink 表示由地址直接打开（非本页列表点击），此时不参与列表翻条。
const routeRecord = computed(() => typeof route.query.record === 'string' ? route.query.record : typeof route.query.eventId === 'string' ? route.query.eventId : null)
const selected = ref<string | null>(routeRecord.value), position = ref(0), pendingPosition = ref<number | 'last' | null>(null)
// 浏览器返回时，只有本列表打开的详情可以继续翻条。外部深链不消费未知的上一页。
const localRecord = () => !!selected.value && router.options.history.state.guardListRecord === selected.value
const internalEvent = () => props.eventsOnly && !!selected.value && router.options.history.state.guardEvent === selected.value
const deepLink = ref(!!selected.value && !localRecord())
let openedHere = localRecord(), returning = false
watch(routeRecord, value => {
  if (value === selected.value) return
  selected.value = value
  pendingPosition.value = null
  openedHere = localRecord()
  deepLink.value = !!value && !localRecord()
})
watch(selected, (value, previous) => {
  if (value === routeRecord.value) return
  const query = { ...route.query, eventId: undefined, record: value ?? undefined }
  if (value && !previous) { openedHere = true; void router.push({ query, state: { guardListRecord: value } }) }
  else if (value) void router.replace({ query, state: { guardListRecord: value } })
  else if (openedHere) { openedHere = false; router.back() }
  else void router.replace({ query })
})
function close() {
  if (returning) return
  if (internalEvent()) { returning = true; state.returnFromEvent(); return }
  selected.value = null; pendingPosition.value = null; deepLink.value = false
}

watch([searchQuery, action, mode, category, processingStatus, restrictionFilter, pageSize, () => state.scope.value], () => { page.value = 1; selected.value = null; pendingPosition.value = null }, { flush: 'sync' })
const { data, loading, pending, error, refresh } = useRemoteData(signal => getGuardRecordPage({ ...recordRange.value, page: page.value, pageSize: pageSize.value, requestId: searchQuery.value.trim() || undefined, ...guardResultFilter(action.value), eventsOnly: props.eventsOnly || undefined, processingStatus: props.eventsOnly ? (processingStatus.value || undefined) as 'pending' | 'processed' | undefined : undefined, restriction: props.eventsOnly && restrictionFilter.value === 'active' ? 'active' : undefined, sort: props.eventsOnly ? 'restricted_first' : undefined, clientKeyId, ruleId, reviewResult, mode: mode.value || undefined, category: category.value || undefined }, { signal, silent: true }), { cache: cacheKey, key: () => JSON.stringify([state.scope.value, protocol, searchQuery.value, action.value, processingStatus.value, restrictionFilter.value, clientKeyId, ruleId, reviewResult, mode.value, category.value, page.value, pageSize.value, listQuery.at, listQuery.start, listQuery.end]) })
const { data: catalog, error: catalogError } = useRemoteData(signal => getGuardRules({ page: 1, pageSize: 1 }, { signal, silent: true }), { cache: 'guard.catalog', key: () => 'categories' })
const rows = computed(() => data.value?.items.map(row => ({ ...row, id: row.requestId, result: guardOutcome(row.assessment) })) ?? [])
locateGuardSource(data, source)
const paused = computed(() => restrictionPaused(state.data.value?.config))
// 成功才离开详情。仅从本地待处置列表打开时，在刷新后的原位置继续，最后一条不回退到上一条。
function recordSaved(success: boolean) {
  if (success) {
    // 返回来源时切换页签会刷新统计和来源列表，不再读取即将卸载的事件页。
    if (internalEvent()) { close(); return }
    if (processingStatus.value === 'pending' && !deepLink.value) pendingPosition.value = position.value
    else close()
  }
  refresh(); state.refreshRange()
}
const total = ref(0)
// 缓存在注册监听前已恢复；立即同步详情总数，换页加载时仍保留上次总数。
watch(data, value => {
  if (!value) return
  total.value = value.total
  if (selected.value && !deepLink.value && pendingPosition.value === null) {
    const found = value.items.findIndex(row => row.requestId === selected.value)
    if (found >= 0) position.value = found
  }
}, { immediate: true })

// 列宽为基准宽度，合计控制在约 1000px 内，1280px 视口下不出现横向滚动。
const columns = computed<TableColumn[]>(() => props.eventsOnly ? [
  { key: 'startedAt', label: t('guardWorkflow.columns.triggeredAt'), width: '160px', nowrap: true, kind: 'time' },
  { key: 'key', label: t('console.guard.key'), width: '12%' },
  { key: 'model', label: t('console.guard.model'), width: '14%' },
  { key: 'reason', label: t('guardWorkflow.queueReasonTitle'), minWidth: '200px' },
  { key: 'restriction', label: t('guardWorkflow.restriction'), width: '180px' },
  { key: 'followups', label: t('guardWorkflow.followupCount'), width: '88px', kind: 'number' },
  { key: 'processing', label: t('guardWorkflow.statusLabel'), width: '96px' },
  { key: 'actions', label: '', width: '88px', kind: 'actions' },
] : [
  { key: 'startedAt', label: t('console.guard.time'), width: '160px', nowrap: true, kind: 'time' },
  { key: 'key', label: t('console.guard.key'), width: '10%' },
  { key: 'model', label: t('console.guard.model'), width: '13%' },
  { key: 'action', label: t('console.guard.disposition'), width: '140px' },
  { key: 'reason', label: t('console.guard.reason'), minWidth: '180px' },
  { key: 'score', label: t('console.guard.score'), hint: t('guardWorkflow.scoreHint'), width: '90px', kind: 'number' },
  { key: 'category', label: t('console.guard.ruleFields.category'), width: '9%' },
  { key: 'coverage', label: t('console.guard.coverageLabel'), width: '144px' },
  { key: 'event', label: t('guardWorkflow.columns.event'), width: '140px', align: 'center' },
])
function open(id: string) { deepLink.value = false; selected.value = id; position.value = rows.value.findIndex(row => row.requestId === id) }
function navigate(offset: number) {
  if (pending.value || pendingPosition.value !== null) return
  const target = position.value + offset
  if (target >= 0 && target < rows.value.length) { position.value = target; selected.value = rows.value[target]!.requestId }
  else if (offset < 0 && page.value > 1) { pendingPosition.value = 'last'; page.value-- }
  else if (offset > 0 && page.value * pageSize.value < (data.value?.total ?? 0)) { pendingPosition.value = 0; page.value++ }
}
watch([data, pending, error], ([value, busy, failed]) => {
  if (!value || busy || failed) return
  const maxPage = Math.max(1, Math.ceil(value.total / pageSize.value))
  // 末页可能随处置消失，修正页码时关闭详情，不能把上一页的首条当成下一条。
  if (page.value > maxPage) { if (pendingPosition.value !== null) close(); page.value = maxPage; return }
  if (pendingPosition.value !== null) {
    // 向前翻页时上一页可能已不足一页，取实际末条。处置后则只接受原位置的下一条。
    const index = pendingPosition.value === 'last' ? value.items.length - 1 : pendingPosition.value
    const next = value.items[index]
    if (!next || next.requestId === selected.value) { close(); return }
    position.value = index; pendingPosition.value = null; selected.value = next.requestId
  }
})

// 下钻筛选标签：显示名称而非 ID；清除时用 replace，不在历史中留下中间状态。
const filterTags = computed(() => [
  ...(protocol ? [{ param: 'protocol', label: t('console.guard.profileColumns.protocol'), value: protocol === 'openai' ? 'OpenAI' : 'Anthropic' }] : []),
  ...(clientKeyId ? [{ param: 'clientKeyId', label: t('console.guard.key'), value: rows.value[0]?.clientKeyName ?? clientKeyId }] : []),
  ...(ruleId ? [{ param: 'ruleId', label: t('console.guard.candidateColumns.rule'), value: guardRuleLabel({ id: ruleId, source: 'builtin' }) }] : []),
  ...(reviewResult ? [{ param: 'reviewResult', label: t('console.guard.v1c95bd5df8'), value: guardResultLabel(reviewResult) }] : []),
])
function clearFilter(param: string) { void router.replace({ query: { ...route.query, [param]: undefined } }) }

const releasing = ref<GuardListRecord | null>(null)
const releaseTargets = computed<GuardDispositionTarget[]>(() => releasing.value?.workflow.restriction ? [{ requestId: releasing.value.workflow.eventRequestId, revision: releasing.value.workflow.revision, lockId: releasing.value.workflow.restriction.lockId, lockRevision: releasing.value.workflow.restriction.revision }] : [])
function released() { releasing.value = null; toast.push(t('console.guard.released'), 'success'); refresh(); state.refreshRange() }

// 仅事件页可批量处置本页待处置且无有效限制的原始事件，暂停不改变限制的有效期。
const checked = ref(new Set<string>())
// 刷新中及失败时列表可能还显示上次成功的快照，不能用其版本再次处置。
const stale = computed(() => pending.value || !!error.value)
const batchable = (row: GuardListRecord) => !!props.eventsOnly && !stale.value && row.workflow.needsReview && row.workflow.status === 'pending' && row.workflow.eventRequestId === row.requestId && restrictionState(row.workflow.restriction, false) !== 'active'
const checkable = computed(() => rows.value.filter(batchable))
const allChecked = computed(() => checkable.value.length > 0 && checkable.value.every(row => checked.value.has(row.id)))
const someChecked = computed(() => checkable.value.some(row => checked.value.has(row.id)))
function toggleChecked(id: string) { if (!checked.value.delete(id)) checked.value.add(id) }
function toggleAllChecked() { const remove = allChecked.value; for (const row of checkable.value) { if (remove) checked.value.delete(row.id); else checked.value.add(row.id) } }
// 列表数据变化（翻页、筛选、刷新）后旧 revision 不再可信，清空勾选。
watch(data, () => checked.value.clear())
const checkedRows = computed(() => checkable.value.filter(row => checked.value.has(row.id)))
const batchTargets = ref<GuardDispositionTarget[]>([]), batchOutcomes = ref<string[]>([])
function startBatch() {
  if (!checkedRows.value.length) return
  batchOutcomes.value = checkedRows.value.map(row => row.result.key)
  batchTargets.value = checkedRows.value.map(row => ({ requestId: row.requestId, revision: row.workflow.revision }))
}
function batchSaved() { batchTargets.value = []; checked.value.clear(); toast.push(t('guardWorkflow.history.resolve'), 'success'); refresh(); state.refreshRange() }
</script>
<template>
  <UNotice v-if="state.data.value && !state.data.value.config.enabled && data?.total" tone="info">{{ t('guardWorkflow.disabledHistory') }}</UNotice>
  <UNotice v-if="eventsOnly && paused" tone="info">{{ t('guardWorkflow.pausedHint') }}</UNotice>
  <UNotice v-if="error || catalogError" tone="danger">{{ error || catalogError }} <UButton @click="refresh">{{ t('console.retry') }}</UButton></UNotice>
  <ListPanel>
    <template #toolbar><ListToolbar>
      <template #filters>
        <template v-if="eventsOnly">
          <USelect v-model="processingStatus" :options="['', 'pending', 'processed'].map(value => ({ value, label: value ? t('guardWorkflow.status.' + value) : t('guardWorkflow.allEvents') }))" :aria-label="t('guardWorkflow.statusLabel')" />
          <USelect v-model="restrictionFilter" :options="['', 'active'].map(value => ({ value, label: value ? t('guardWorkflow.restrictionFilter.active') : t('guardWorkflow.restrictionFilter.all') }))" :aria-label="t('guardWorkflow.restriction')" />
        </template>
        <UInput v-model="search" @keydown.enter="submitSearch" :placeholder="t('console.guard.requestId')" :aria-label="t('console.guard.requestId')" mono clearable><template #icon><Search :size="14" /></template></UInput>
        <template v-if="!eventsOnly">
          <USelect v-model="action" :options="['', 'block', 'upstream_rejected', 'warn', 'allow', 'scan_failure', 'coverage_error', 'unavailable', 'cancelled', 'review_failure', 'triggered', 'missing'].map(value => ({ value, label: value === 'block' ? t('console.guard.metrics.blocked') : value ? actionLabel(value) : t('console.guard.allActions') }))" :aria-label="t('console.guard.disposition')" />
          <USelect v-model="mode" :options="['', 'enforce', 'observe'].map(value => ({ value, label: value ? t('console.guard.mode.' + value) : t('console.guard.allModes') }))" :aria-label="t('console.guard.fields.mode')" />
        </template>
        <USelect v-model="category" :options="[{ label: t('console.guard.allCategories'), value: '' }, ...(catalog?.categories ?? []).map(value => ({ value, label: guardCategoryLabel(value) }))]" :aria-label="t('console.guard.ruleFields.category')" />
      </template>
      <template v-if="filterTags.length" #actions><UTag v-for="tag in filterTags" :key="tag.param" :label="tag.label" :value="tag.value" @remove="clearFilter(tag.param)" /></template>
    </ListToolbar></template>
    <template v-if="eventsOnly && checked.size" #bulk>
      <BulkBar :count="checked.size" @clear="checked.clear()">
        <UButton size="sm" variant="primary" :disabled="!checkedRows.length" @click="startBatch">{{ t('guardWorkflow.actions.resolve') }}</UButton>
      </BulkBar>
    </template>
    <UTable :columns="columns" :rows="rows" :loading="loading"
      v-bind="eventsOnly ? { selectable: true, selected: checked, allSelected: allChecked, someSelected: someChecked, rowSelectable: batchable, onToggle: toggleChecked, onToggleAll: toggleAllChecked } : {}"
      @row-click="row => open(row.requestId)">
      <template #cell-startedAt="{ row }"><span :id="'guard-source-' + row.requestId" class="mono muted">{{ formatDate(row.startedAt) }}</span></template>
      <template #cell-key="{ row }">{{ row.clientKeyName ?? row.clientKeyId }}</template>
      <template #cell-model="{ row }"><span class="grs__model"><ProviderMark :provider="row.protocol ?? 'unknown'" :label="false" :size="14" bare /><span class="mono">{{ row.model ?? '—' }}</span></span></template>
      <template #cell-reason="{ row }">
        <div v-if="eventsOnly" class="grs__stack"><span>{{ queueReason(row)?.label }}</span><span v-if="row.assessment && (row.assessment.coverage !== 'complete' || guardScanFailed(row.assessment))" class="grs__warn">{{ guardCoverageLabel(row.assessment) }}</span></div>
        <div v-else class="grs__stack"><UValue :value="guardReasonLabel(row.assessment?.reasonCode ?? null)" /><span v-if="row.assessment?.upstreamPolicy" class="faint">{{ upstreamPolicyLabel(row.assessment.upstreamPolicy.code) }}</span></div>
      </template>
      <template #cell-restriction="{ row }"><div class="grs__stack"><StatusText :tone="restrictionState(row.workflow.restriction, paused) === 'active' ? 'danger' : 'neutral'">{{ t('guardWorkflow.restrictions.' + restrictionState(row.workflow.restriction, paused)) }}</StatusText><span v-if="row.workflow.restriction && restrictionState(row.workflow.restriction, false) === 'active'" class="faint">{{ remainingLabel(row.workflow.restriction.expiresAt) }}</span></div></template>
      <template #cell-followups="{ row }"><span class="mono">{{ formatNumber(row.workflow.followupCount) }}</span></template>
      <template #cell-processing="{ row }"><StatusText :tone="row.workflow.status === 'pending' ? 'warn' : 'neutral'">{{ t('guardWorkflow.status.' + row.workflow.status) }}</StatusText></template>
      <template #cell-actions="{ row }"><div class="row-actions grs__actions" @click.stop>
        <UIconButton v-if="restrictionState(row.workflow.restriction, false) === 'active'" :label="dispositionLabel('release', row.workflow.status === 'pending')" size="sm" :tone="ACTION_TONE.toggle" :disabled="stale" @click="releasing = row"><LockOpen :size="15" /></UIconButton>
        <UIconButton :label="t('guardWorkflow.viewDetail')" size="sm" @click="open(row.requestId)"><Eye :size="15" /></UIconButton>
      </div></template>
      <template #cell-action="{ row }"><div class="grs__stack"><StatusText :tone="row.result.tone">{{ row.result.label }}</StatusText><span v-if="row.assessment?.mode === 'observe'" class="faint grs__small">{{ t('console.guard.mode.observe') }}<template v-if="row.assessment.wouldAction !== 'allow' && !guardScanFailed(row.assessment)"> · {{ t('console.guard.observedHint', { action: actionLabel(row.assessment.wouldAction) }) }}</template></span></div></template>
      <template #cell-score="{ row }"><span class="mono">{{ row.assessment && !guardScanFailed(row.assessment) ? formatNumber(row.assessment.decisionScore) : '—' }}</span></template>
      <template #cell-category="{ row }"><UValue :value="row.assessment?.categoryNames.map(guardCategoryLabel).join(', ') || null" :unknown-hint="t('console.guard.v692bf9768a')" /></template>
      <template #cell-coverage="{ row }"><span :class="row.assessment?.coverage === 'complete' && !guardScanFailed(row.assessment) ? 'muted' : 'grs__warn'">{{ row.assessment ? guardCoverageLabel(row.assessment) : '—' }}</span></template>
      <template #cell-event="{ row }">
        <button v-if="row.workflow.needsReview || row.workflow.eventRequestId !== row.requestId" type="button" class="grs__event" :title="t(row.workflow.status === 'processed' ? 'guardWorkflow.viewDisposition' : 'guardWorkflow.goToEvent')" @keydown.enter.stop @click.stop="goToEvent(row.workflow.eventRequestId, row.requestId)">
          <template v-if="row.workflow.eventRequestId !== row.requestId">{{ t('guardWorkflow.followupRequest') }}<Link2 :size="15" /></template>
          <template v-else>{{ t('guardWorkflow.status.' + row.workflow.status) }}</template>
        </button>
      </template>
      <template #empty><UEmpty :title="eventsOnly && processingStatus === 'pending' ? t('guardWorkflow.noPending') : t('console.guard.noRecords')" :hint="t(eventsOnly || filterTags.length ? 'guardWorkflow.filteredEmpty' : 'guardWorkflow.emptyHint')" /></template>
    </UTable>
    <template #footer><UPagination v-model:page="page" v-model:page-size="pageSize" :total="data?.total ?? 0" :disabled="pending" /></template>
  </ListPanel>
  <GuardRecordDialog :request-id="selected" :read-only="!eventsOnly" :index="deepLink ? 0 : (page - 1) * pageSize + position" :total="deepLink ? 1 : total" :navigation-loading="pending" :navigation-unresolved="pendingPosition !== null" :navigation-error="error" @retry-navigation="refresh" @go-to-event="goToEvent" @close="close" @prev="navigate(-1)" @next="navigate(1)" @saved="recordSaved" />
  <GuardDispositionDialog v-if="eventsOnly" :targets="releaseTargets" action="release" :pending-review="releasing?.workflow.status === 'pending'" :snapshot="data" :pending="pending" :check-error="error" :context="releasing ? [releasing.clientKeyName ?? releasing.clientKeyId, releasing.protocol, releasing.workflow.restriction ? t('guardWorkflow.scopes.' + releasing.workflow.restriction.scope) : ''].filter(Boolean).join(' · ') : undefined" @close="releasing = null" @saved="released" @check="recordSaved(false)" />
  <GuardDispositionDialog v-if="eventsOnly" :targets="batchTargets" action="resolve" :snapshot="data" :pending="pending" :check-error="error" :outcomes="batchOutcomes" @close="batchTargets = []" @saved="batchSaved" @check="recordSaved(false)" />
</template>
<style scoped>
.grs__stack { display: grid; gap: 2px; min-width: 0; }
/* 平台图标与模型名是一个整体：去掉图标占位方块，间距收紧 */
.grs__model { display: inline-flex; align-items: center; gap: 6px; min-width: 0; }
.grs__small { font-size: var(--text-xs); }
.grs__warn { color: var(--warn); font-size: var(--text-xs); }
.grs__actions { justify-content: flex-end; }
.grs__event { display: inline-flex; align-items: center; gap: 4px; border: 0; background: none; color: var(--accent-text); font: inherit; cursor: pointer; }
.grs__event:hover { text-decoration: underline; }
</style>
